//! Durable ordering and requester-visible decision events.

use super::{PageBuilder, Storage};
use crate::{
    error::{AppError, Result},
    protocol::DecisionRequest,
};
use futures_util::TryStreamExt;
use serde_json::{json, Value};
use sqlx::{Sqlite, Transaction};

// Exclude routing identity and priority, but include all decision content.
// Build an ordered JSON value so old payload field ordering is immaterial.
const GROUP_KEY: &str = "json_array(json_extract(r.payload,'$.question'), json(json_extract(r.payload,'$.options')), json_extract(r.payload,'$.explanation'), json_extract(r.payload,'$.context'), json_extract(r.payload,'$.action_detail'), json_extract(r.payload,'$.activity'), json_extract(r.payload,'$.recommendation'), json_extract(r.payload,'$.reason'), (SELECT project_id FROM decision_projects WHERE request_id=r.id))";

fn fit_project_context(item: &mut Value) -> Result<()> {
    if serde_json::to_vec(item)?.len() + 1 > crate::protocol::MAX_RESPONSE_BYTES as usize - 2048 {
        item.as_object_mut()
            .ok_or(AppError::InvalidFrame)?
            .remove("project_description");
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn oversized_project_context_is_omitted_without_losing_the_request() -> Result<()> {
    let mut item = json!({"id": 7, "project_id": "release", "project_description": "x".repeat(2000), "payload": "y".repeat(crate::protocol::MAX_RESPONSE_BYTES as usize - 3000)});
    fit_project_context(&mut item)?;
    assert_eq!(item["id"], 7);
    assert_eq!(item["project_id"], "release");
    assert!(item.get("project_description").is_none());
    let mut page = PageBuilder::new(0);
    assert!(page.push(item)?);
    Ok(())
}

impl Storage {
    pub(super) async fn primary_objective(&self) -> Result<Value> {
        let (project_id, revision): (Option<String>, i64) =
            sqlx::query_as("SELECT project_id,revision FROM primary_objective WHERE singleton=1")
                .fetch_one(&self.pool)
                .await?;
        Ok(json!({"project_id":project_id,"revision":revision}))
    }

    pub(super) async fn set_primary_objective(
        &self,
        project_id: Option<String>,
        expected_revision: i64,
    ) -> Result<Value> {
        if expected_revision < 0 {
            return Err(AppError::InvalidRequest);
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        if let Some(id) = &project_id {
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM projects WHERE id=?)")
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
            if !exists {
                return Err(AppError::InvalidRequest);
            }
        }
        let (old, revision): (Option<String>, i64) =
            sqlx::query_as("SELECT project_id,revision FROM primary_objective WHERE singleton=1")
                .fetch_one(&mut *tx)
                .await?;
        if revision != expected_revision {
            return Err(AppError::StaleQueue);
        }
        if old != project_id {
            sqlx::query(
                "UPDATE primary_objective SET project_id=?,revision=revision+1 WHERE singleton=1",
            )
            .bind(&project_id)
            .execute(&mut *tx)
            .await?;
            sqlx::query("UPDATE decision_queue_positions SET version=version+1 WHERE request_id IN (SELECT request_id FROM decision_projects WHERE project_id=? OR project_id=?)").bind(&old).bind(&project_id).execute(&mut *tx).await?;
            sqlx::query("UPDATE operator_record_revisions SET revision=revision+1 WHERE kind='decision' AND record_id IN (SELECT dp.request_id FROM decision_projects dp JOIN projects p ON p.id=dp.project_id LEFT JOIN request_attention a ON a.request_id=dp.request_id WHERE (dp.project_id=? OR dp.project_id=?) AND p.priority<5 AND a.importance IS NULL)").bind(&old).bind(&project_id).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(json!({"project_id":project_id,"revision": revision + i64::from(old != project_id)}))
    }

    pub(super) async fn resurfacing_policy(&self) -> Result<Value> {
        let (interval, maximum): (Option<i64>, i64) = sqlx::query_as(
            "SELECT interval_seconds, max_importance FROM resurfacing_policy WHERE singleton=1",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(json!({"interval_seconds": interval, "max_importance": maximum}))
    }

    pub(super) async fn set_resurfacing_policy(
        &self,
        interval: Option<i64>,
        maximum: u8,
    ) -> Result<Value> {
        if interval.is_some_and(|value| value <= 0) || maximum > 5 {
            return Err(AppError::InvalidRequest);
        }
        sqlx::query(
            "UPDATE resurfacing_policy SET interval_seconds=?, max_importance=? WHERE singleton=1",
        )
        .bind(interval)
        .bind(maximum)
        .execute(&self.pool)
        .await?;
        self.resurfacing_policy().await
    }

    pub(super) async fn resurfacing_page(&self, offset: usize, now: Option<i64>) -> Result<Value> {
        self.resurfacing_page_inner(offset, now, false, false).await
    }

    pub(super) async fn grouped_resurfacing_page(
        &self,
        offset: usize,
        now: Option<i64>,
        include_seen: bool,
    ) -> Result<Value> {
        self.resurfacing_page_inner(offset, now, true, include_seen)
            .await
    }

    async fn resurfacing_page_inner(
        &self,
        offset: usize,
        now: Option<i64>,
        grouped: bool,
        include_seen: bool,
    ) -> Result<Value> {
        let mut tx = self.pool.begin().await?;
        let now = match now {
            Some(now) => now,
            None => {
                sqlx::query_scalar("SELECT unixepoch()")
                    .fetch_one(&mut *tx)
                    .await?
            }
        };
        let (interval, maximum): (Option<i64>, i64) = sqlx::query_as(
            "SELECT interval_seconds, max_importance FROM resurfacing_policy WHERE singleton=1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let (unknown, next, future): (i64, Option<i64>, Option<i64>) = sqlx::query_as("SELECT COUNT(*) FILTER (WHERE anchor IS NULL OR anchor > ?), MIN(CASE WHEN anchor IS NOT NULL AND anchor <= ? AND ? - anchor < ? THEN ? - (? - anchor) END), MIN(CASE WHEN anchor > ? THEN anchor END) FROM (SELECT COALESCE(ra.anchor, r.received_at) AS anchor FROM requests r LEFT JOIN request_attention a ON a.request_id=r.id LEFT JOIN decision_projects dp ON dp.request_id=r.id LEFT JOIN projects pr ON pr.id=dp.project_id LEFT JOIN resurfacing_anchors ra ON ra.request_id=r.id WHERE r.answer IS NULL AND COALESCE(a.importance, min(5, COALESCE(pr.priority,json_extract(r.payload,'$.importance'),0) + CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END)) <= ?)")
            .bind(now).bind(now).bind(now).bind(interval).bind(interval).bind(now).bind(now).bind(maximum).fetch_one(&mut *tx).await?;
        let future = future
            .zip(interval)
            .and_then(|(anchor, _)| anchor.checked_sub(now));
        let next = match (next, future) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        };
        let mut page = PageBuilder::new(offset);
        let mut more = false;
        if let Ok(offset) = i64::try_from(offset) {
            if grouped {
                let sql = format!("WITH keyed AS (SELECT r.id,r.payload,r.received_at,dp.project_id,CASE WHEN length(pr.description)>256 THEN substr(pr.description,1,256)||'…' ELSE pr.description END AS project_description,COALESCE(a.importance, min(5, COALESCE(pr.priority,json_extract(r.payload,'$.importance'),0) + CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END)) AS importance,COALESCE(ra.anchor,r.received_at) AS anchor,(r.answer IS NULL) AS is_pending, CASE WHEN policy.interval_seconds IS NOT NULL AND r.answer IS NULL AND COALESCE(a.importance, min(5, COALESCE(pr.priority,json_extract(r.payload,'$.importance'),0) + CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END))<=policy.max_importance AND COALESCE(ra.anchor,r.received_at) IS NOT NULL AND COALESCE(ra.anchor,r.received_at)<=? AND ?-COALESCE(ra.anchor,r.received_at)>=policy.interval_seconds THEN 1 ELSE 0 END AS is_due,{GROUP_KEY} AS group_key FROM requests r LEFT JOIN request_attention a ON a.request_id=r.id LEFT JOIN decision_projects dp ON dp.request_id=r.id LEFT JOIN projects pr ON pr.id=dp.project_id LEFT JOIN resurfacing_anchors ra ON ra.request_id=r.id CROSS JOIN resurfacing_policy policy WHERE policy.singleton=1), ranked AS (SELECT *,SUM(is_due) OVER (PARTITION BY group_key) AS due_count,SUM(is_pending) OVER (PARTITION BY group_key) AS pending_count,COUNT(*) OVER (PARTITION BY group_key) AS total_count,ROW_NUMBER() OVER (PARTITION BY group_key ORDER BY is_due DESC,anchor,id) AS rank FROM keyed) SELECT q.id,q.payload,q.importance,q.anchor,q.received_at,q.project_id,q.project_description,q.due_count,q.pending_count,q.total_count,s.revision,s.seen_revision FROM ranked q LEFT JOIN operator_record_revisions s ON s.kind='decision' AND s.record_id=q.id WHERE q.rank=1 AND q.is_due=1 ORDER BY q.anchor,q.id LIMIT -1 OFFSET ?");
                let mut rows = sqlx::query_as::<
                    _,
                    (
                        i64,
                        String,
                        i64,
                        i64,
                        Option<i64>,
                        Option<String>,
                        Option<String>,
                        i64,
                        i64,
                        i64,
                        Option<i64>,
                        Option<i64>,
                    ),
                >(&sql)
                .bind(now)
                .bind(now)
                .bind(offset)
                .fetch(&mut *tx);
                while let Some((
                    id,
                    payload,
                    importance,
                    anchor,
                    received_at,
                    project_id,
                    project_description,
                    due_count,
                    pending_count,
                    total_count,
                    revision,
                    seen_revision,
                )) = rows.try_next().await?
                {
                    let request: DecisionRequest = serde_json::from_str(&payload)?;
                    let mut item = json!({"id":id,"request":request,"importance":importance,"anchor":anchor,"received_at":received_at,"project_id":project_id,"project_description":project_description,"deferred":false,"due_count":due_count,"pending_count":pending_count,"total_count":total_count});
                    if include_seen {
                        if let Some(revision) = revision {
                            item["operator_seen"] =
                                json!({"revision":revision,"seen_revision":seen_revision});
                        }
                    }
                    fit_project_context(&mut item)?;
                    if !page.push(item)? {
                        more = true;
                        break;
                    }
                }
            } else {
                let mut rows = sqlx::query_as::<_, (i64, String, i64, i64, Option<i64>, Option<String>)>("SELECT r.id, r.payload, COALESCE(a.importance, min(5, COALESCE(pr.priority,json_extract(r.payload,'$.importance'),0) + CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END)), COALESCE(ra.anchor, r.received_at), r.received_at, dp.project_id FROM requests r LEFT JOIN request_attention a ON a.request_id=r.id LEFT JOIN decision_projects dp ON dp.request_id=r.id LEFT JOIN projects pr ON pr.id=dp.project_id LEFT JOIN resurfacing_anchors ra ON ra.request_id=r.id CROSS JOIN resurfacing_policy policy WHERE policy.singleton=1 AND policy.interval_seconds IS NOT NULL AND r.answer IS NULL AND COALESCE(a.importance, min(5, COALESCE(pr.priority,json_extract(r.payload,'$.importance'),0) + CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END)) <= policy.max_importance AND COALESCE(ra.anchor, r.received_at) IS NOT NULL AND COALESCE(ra.anchor, r.received_at) <= ? AND ? - COALESCE(ra.anchor, r.received_at) >= policy.interval_seconds ORDER BY COALESCE(ra.anchor, r.received_at), r.id LIMIT -1 OFFSET ?")
                .bind(now).bind(now).bind(offset).fetch(&mut *tx);
                while let Some((id, payload, importance, anchor, received_at, project_id)) =
                    rows.try_next().await?
                {
                    let request: DecisionRequest = serde_json::from_str(&payload)?;
                    if !page.push(json!({"id": id, "request": request, "importance": importance, "anchor": anchor, "received_at": received_at, "project_id": project_id, "deferred": false}))? { more = true; break; }
                }
            }
        }
        tx.commit().await?;
        let mut result = page.finish("requests", more);
        let object = result.as_object_mut().ok_or(AppError::InvalidFrame)?;
        object.insert("interval_seconds".into(), json!(interval));
        object.insert("max_importance".into(), json!(maximum));
        object.insert("unknown_anchors".into(), json!(unknown));
        object.insert("next_due_seconds".into(), json!(next));
        Ok(result)
    }

    pub(super) async fn acknowledge_resurfacing(&self, id: i64, identity: String) -> Result<Value> {
        if id <= 0 || identity.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(&json!({"id": id}))?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity, kind, payload) VALUES (?, 'acknowledge_resurfacing', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        if inserted {
            let result = sqlx::query("INSERT INTO resurfacing_anchors(request_id, anchor) SELECT r.id, unixepoch() FROM requests r LEFT JOIN request_attention a ON a.request_id=r.id LEFT JOIN decision_projects dp ON dp.request_id=r.id LEFT JOIN projects pr ON pr.id=dp.project_id LEFT JOIN resurfacing_anchors ra ON ra.request_id=r.id CROSS JOIN resurfacing_policy policy WHERE r.id=? AND r.answer IS NULL AND policy.singleton=1 AND policy.interval_seconds IS NOT NULL AND COALESCE(a.importance, min(5, COALESCE(pr.priority,json_extract(r.payload,'$.importance'),0) + CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END)) <= policy.max_importance AND COALESCE(ra.anchor, r.received_at) IS NOT NULL AND COALESCE(ra.anchor, r.received_at) <= unixepoch() AND unixepoch() - COALESCE(ra.anchor, r.received_at) >= policy.interval_seconds ON CONFLICT(request_id) DO UPDATE SET anchor=excluded.anchor")
                .bind(id).execute(&mut *tx).await?;
            if result.rows_affected() != 1 {
                return Err(AppError::InvalidRequest);
            }
            sqlx::query("UPDATE submission_keys SET record_id=? WHERE identity=?")
                .bind(id)
                .bind(&identity)
                .execute(&mut *tx)
                .await?;
        } else {
            Self::retry_id(&mut tx, &identity, "acknowledge_resurfacing", &payload).await?;
        }
        tx.commit().await?;
        Ok(json!({"id": id}))
    }
    pub(super) async fn enqueue_decision(tx: &mut Transaction<'_, Sqlite>, id: i64) -> Result<()> {
        let position = Self::next_position(tx).await?;
        sqlx::query("INSERT INTO decision_queue_positions(request_id, position) VALUES (?, ?)")
            .bind(id)
            .bind(position)
            .execute(&mut **tx)
            .await?;
        Ok(())
    }

    async fn next_position(tx: &mut Transaction<'_, Sqlite>) -> Result<i64> {
        let position: i64 = sqlx::query_scalar("UPDATE decision_queue_clock SET position = position + 1 WHERE singleton = 1 RETURNING position").fetch_one(&mut **tx).await?;
        Ok(position)
    }

    pub(super) async fn decision_queue(&self, offset: usize) -> Result<Value> {
        let missing: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM requests r LEFT JOIN decision_queue_positions p ON p.request_id = r.id WHERE r.answer IS NULL AND p.request_id IS NULL)")
            .fetch_one(&self.pool).await?;
        if missing {
            return Err(AppError::QueueIndexIncomplete);
        }
        let mut page = PageBuilder::new(offset);
        let mut more = false;
        if let Ok(offset) = i64::try_from(offset) {
            let mut rows = sqlx::query_as::<_, (i64, String, i64, i64, i64, Option<String>, Option<i64>)>("SELECT r.id, r.payload, COALESCE(a.importance, min(5, COALESCE(pr.priority,json_extract(r.payload,'$.importance'),0) + CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END)), p.position, p.version, dp.project_id, r.received_at FROM requests r JOIN decision_queue_positions p ON p.request_id = r.id LEFT JOIN request_attention a ON a.request_id = r.id LEFT JOIN decision_projects dp ON dp.request_id=r.id LEFT JOIN projects pr ON pr.id=dp.project_id WHERE r.answer IS NULL ORDER BY 3 DESC, p.position, r.id LIMIT -1 OFFSET ?").bind(offset).fetch(&self.pool);
            while let Some((id, payload, importance, position, version, project_id, received_at)) =
                rows.try_next().await?
            {
                let request: DecisionRequest = serde_json::from_str(&payload)?;
                if !page.push(json!({"id": id, "request": request, "importance": importance, "position": position, "version": version, "deferred": false, "project_id": project_id, "received_at": received_at}))? { more = true; break; }
            }
        }
        let newest: Option<i64> = sqlx::query_scalar("SELECT MAX(id) FROM requests")
            .fetch_one(&self.pool)
            .await?;
        let mut result = page.finish("requests", more);
        result
            .as_object_mut()
            .ok_or(AppError::InvalidFrame)?
            .insert("newest_id".into(), json!(newest));
        Ok(result)
    }

    pub(super) async fn grouped_decision_queue(
        &self,
        offset: usize,
        include_seen: bool,
    ) -> Result<Value> {
        self.grouped_decision_queue_inner(offset, include_seen, i64::MAX)
            .await
    }

    pub(super) async fn filtered_grouped_decision_queue(
        &self,
        offset: usize,
        include_seen: bool,
        max_importance: u8,
    ) -> Result<Value> {
        if max_importance > 5 {
            return Err(AppError::InvalidRequest);
        }
        self.grouped_decision_queue_inner(offset, include_seen, i64::from(max_importance))
            .await
    }

    async fn grouped_decision_queue_inner(
        &self,
        offset: usize,
        include_seen: bool,
        max_importance: i64,
    ) -> Result<Value> {
        let mut tx = self.pool.begin().await?;
        let missing: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM requests r LEFT JOIN decision_queue_positions p ON p.request_id=r.id WHERE r.answer IS NULL AND p.request_id IS NULL)").fetch_one(&mut *tx).await?;
        if missing {
            return Err(AppError::QueueIndexIncomplete);
        }
        let mut page = PageBuilder::new(offset);
        let mut more = false;
        if let Ok(offset) = i64::try_from(offset) {
            let sql = format!("WITH keyed AS (SELECT r.id, r.payload, (r.answer IS NULL) AS is_pending, COALESCE(a.importance, min(5, COALESCE(pr.priority,json_extract(r.payload,'$.importance'),0) + CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END)) AS importance, p.position, p.version, dp.project_id, r.received_at, CASE WHEN length(pr.description)>256 THEN substr(pr.description,1,256)||'…' ELSE pr.description END AS project_description, {GROUP_KEY} AS group_key FROM requests r LEFT JOIN decision_queue_positions p ON p.request_id=r.id LEFT JOIN request_attention a ON a.request_id=r.id LEFT JOIN decision_projects dp ON dp.request_id=r.id LEFT JOIN projects pr ON pr.id=dp.project_id), ranked AS (SELECT *, SUM(is_pending) OVER (PARTITION BY group_key) AS pending_count, COUNT(*) OVER (PARTITION BY group_key) AS total_count, ROW_NUMBER() OVER (PARTITION BY group_key ORDER BY (is_pending=1 AND importance<=?) DESC, is_pending DESC, importance DESC, position, id) AS rank FROM keyed) SELECT q.id,q.payload,q.importance,q.position,q.version,q.project_id,q.received_at,q.project_description,q.pending_count,q.total_count,s.revision,s.seen_revision FROM ranked q LEFT JOIN operator_record_revisions s ON s.kind='decision' AND s.record_id=q.id WHERE q.rank=1 AND q.is_pending=1 AND q.importance<=? ORDER BY q.importance DESC,q.position,q.id LIMIT -1 OFFSET ?");
            let mut rows = sqlx::query_as::<
                _,
                (
                    i64,
                    String,
                    i64,
                    i64,
                    i64,
                    Option<String>,
                    Option<i64>,
                    Option<String>,
                    i64,
                    i64,
                    Option<i64>,
                    Option<i64>,
                ),
            >(&sql)
            .bind(max_importance)
            .bind(max_importance)
            .bind(offset)
            .fetch(&mut *tx);
            while let Some((
                id,
                payload,
                importance,
                position,
                version,
                project_id,
                received_at,
                project_description,
                pending_count,
                total_count,
                revision,
                seen_revision,
            )) = rows.try_next().await?
            {
                let request: DecisionRequest = serde_json::from_str(&payload)?;
                let mut item = json!({"id":id,"request":request,"importance":importance,"position":position,"version":version,"project_id":project_id,"project_description":project_description,"received_at":received_at,"deferred":false,"pending_count":pending_count,"total_count":total_count});
                if include_seen {
                    if let Some(revision) = revision {
                        item["operator_seen"] =
                            json!({"revision":revision,"seen_revision":seen_revision});
                    }
                }
                fit_project_context(&mut item)?;
                if !page.push(item)? {
                    more = true;
                    break;
                }
            }
        }
        let newest: Option<i64> = sqlx::query_scalar("SELECT MAX(id) FROM requests")
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        let mut result = page.finish("requests", more);
        result
            .as_object_mut()
            .ok_or(AppError::InvalidFrame)?
            .insert("newest_id".into(), json!(newest));
        Ok(result)
    }

    pub(super) async fn decision_group_page(
        &self,
        id: i64,
        offset: usize,
        include_seen: bool,
    ) -> Result<Value> {
        if id <= 0 {
            return Err(AppError::InvalidRequest);
        }
        let mut tx = self.pool.begin().await?;
        let root_sql = format!("SELECT {GROUP_KEY} FROM requests r WHERE r.id=?");
        let key: String = sqlx::query_scalar(&root_sql)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::RequestNotFound)?;
        let mut page = PageBuilder::new(offset);
        let mut more = false;
        if let Ok(offset) = i64::try_from(offset) {
            let sql = format!("SELECT r.id,r.payload,r.answer,r.received_at,s.revision,s.seen_revision FROM requests r LEFT JOIN operator_record_revisions s ON s.kind='decision' AND s.record_id=r.id WHERE {GROUP_KEY}=? ORDER BY r.id LIMIT -1 OFFSET ?");
            let mut rows = sqlx::query_as::<
                _,
                (
                    i64,
                    String,
                    Option<String>,
                    Option<i64>,
                    Option<i64>,
                    Option<i64>,
                ),
            >(&sql)
            .bind(key)
            .bind(offset)
            .fetch(&mut *tx);
            while let Some((member_id, payload, answer, received_at, revision, seen_revision)) =
                rows.try_next().await?
            {
                let request: DecisionRequest = serde_json::from_str(&payload)?;
                let answer = answer
                    .map(|answer| serde_json::from_str::<Value>(&answer))
                    .transpose()?;
                let mut item = json!({"id":member_id,"request":request,"answer":answer,"received_at":received_at});
                if include_seen {
                    if let Some(revision) = revision {
                        item["operator_seen"] =
                            json!({"revision":revision,"seen_revision":seen_revision});
                    }
                }
                if !page.push(item)? {
                    more = true;
                    break;
                }
            }
        }
        tx.commit().await?;
        let mut result = page.finish("members", more);
        result
            .as_object_mut()
            .ok_or(AppError::InvalidFrame)?
            .insert("id".into(), json!(id));
        Ok(result)
    }

    pub(super) async fn defer_decision(&self, id: i64, identity: String) -> Result<Value> {
        if id <= 0 || identity.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(&json!({"id": id}))?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity, kind, payload) VALUES (?, 'defer_decision', ?) ON CONFLICT(identity) DO NOTHING").bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        let event = if inserted {
            let request: Option<(String,)> =
                sqlx::query_as("SELECT payload FROM requests WHERE id = ? AND answer IS NULL")
                    .bind(id)
                    .fetch_optional(&mut *tx)
                    .await?;
            let request: DecisionRequest =
                serde_json::from_str(&request.ok_or(AppError::RequestNotFound)?.0)?;
            let position = Self::next_position(&mut tx).await?;
            let updated = sqlx::query("UPDATE decision_queue_positions SET position = ?, version = version + 1 WHERE request_id = ?").bind(position).bind(id).execute(&mut *tx).await?;
            if updated.rows_affected() != 1 {
                return Err(AppError::RequestNotFound);
            }
            sqlx::query("INSERT INTO resurfacing_anchors(request_id, anchor) VALUES (?, unixepoch()) ON CONFLICT(request_id) DO UPDATE SET anchor=excluded.anchor")
                .bind(id).execute(&mut *tx).await?;
            let event = sqlx::query(
                "INSERT INTO decision_events(request_id, agent, kind) VALUES (?, ?, 'deferred')",
            )
            .bind(id)
            .bind(&request.agent)
            .execute(&mut *tx)
            .await?
            .last_insert_rowid();
            sqlx::query("UPDATE submission_keys SET record_id = ? WHERE identity = ?")
                .bind(event)
                .bind(&identity)
                .execute(&mut *tx)
                .await?;
            event
        } else {
            Self::retry_id(&mut tx, &identity, "defer_decision", &payload).await?
        };
        tx.commit().await?;
        Ok(json!({"id": id, "event_id": event}))
    }

    pub(super) async fn swap_decisions(
        &self,
        first: i64,
        first_version: i64,
        second: i64,
        second_version: i64,
        identity: String,
    ) -> Result<Value> {
        if first <= 0
            || second <= 0
            || first == second
            || first_version < 0
            || second_version < 0
            || identity.is_empty()
        {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(
            &json!({"first": first, "first_version": first_version, "second": second, "second_version": second_version}),
        )?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity, kind, payload) VALUES (?, 'swap_decisions', ?) ON CONFLICT(identity) DO NOTHING").bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        if inserted {
            let read = |id| {
                sqlx::query_as::<_, (i64, i64, i64)>("SELECT p.position, p.version, COALESCE(a.importance, min(5, COALESCE(pr.priority,json_extract(r.payload,'$.importance'),0) + CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END)) FROM requests r JOIN decision_queue_positions p ON p.request_id = r.id LEFT JOIN request_attention a ON a.request_id = r.id LEFT JOIN decision_projects dp ON dp.request_id=r.id LEFT JOIN projects pr ON pr.id=dp.project_id WHERE r.id = ? AND r.answer IS NULL").bind(id)
            };
            let a = read(first)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::StaleQueue)?;
            let b = read(second)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::StaleQueue)?;
            if a.1 != first_version || b.1 != second_version || a.2 != b.2 {
                return Err(AppError::StaleQueue);
            }
            sqlx::query("UPDATE decision_queue_positions SET position = CASE request_id WHEN ? THEN ? ELSE ? END, version = version + 1 WHERE request_id IN (?, ?)").bind(first).bind(b.0).bind(a.0).bind(first).bind(second).execute(&mut *tx).await?;
            sqlx::query("UPDATE submission_keys SET record_id = ? WHERE identity = ?")
                .bind(first)
                .bind(&identity)
                .execute(&mut *tx)
                .await?;
        } else {
            Self::retry_id(&mut tx, &identity, "swap_decisions", &payload).await?;
        }
        tx.commit().await?;
        Ok(json!({"first": first, "second": second}))
    }

    pub(super) async fn decision_status(
        &self,
        id: i64,
        after: i64,
        include_supersession: bool,
    ) -> Result<Value> {
        if id <= 0 || after < 0 {
            return Err(AppError::InvalidRequest);
        }
        let row: Option<(Option<String>, Option<i64>)> = sqlx::query_as("SELECT r.answer, (SELECT MIN(e.id) FROM decision_events e WHERE e.request_id = r.id AND e.id > ?) FROM requests r WHERE r.id = ?")
            .bind(after).bind(id).fetch_optional(&self.pool).await?;
        let (answer, event) = row.ok_or(AppError::RequestNotFound)?;
        let answer = answer
            .map(|value| serde_json::from_str::<Value>(&value))
            .transpose()?;
        if let Some(outcome) = answer
            .as_ref()
            .filter(|answer| answer.get("type").and_then(Value::as_str) == Some("superseded"))
        {
            if !include_supersession {
                return Err(AppError::DecisionSuperseded);
            }
            let message_id = outcome
                .get("message_id")
                .and_then(Value::as_i64)
                .filter(|id| *id > 0)
                .ok_or(AppError::InvalidFrame)?;
            return Ok(
                json!({"id":id,"answer":null,"deferred_event":null,"superseded_message_id":message_id}),
            );
        }
        Ok(json!({"id": id, "answer": answer, "deferred_event": event}))
    }

    pub(super) async fn decision_events(&self, agent: String, after: i64) -> Result<Value> {
        if agent.is_empty() || after < 0 {
            return Err(AppError::InvalidRequest);
        }
        let mut page = PageBuilder::new(0);
        let mut more = false;
        let mut last = after;
        let mut rows = sqlx::query_as::<_, (i64, i64, String)>("SELECT id, request_id, kind FROM decision_events WHERE agent = ? AND id > ? ORDER BY id").bind(agent).bind(after).fetch(&self.pool);
        while let Some((id, request_id, kind)) = rows.try_next().await? {
            if !page.push(json!({"id": id, "request_id": request_id, "kind": kind}))? {
                more = true;
                break;
            }
            last = id;
        }
        let mut result = page.finish("events", false);
        let object = result.as_object_mut().ok_or(AppError::InvalidFrame)?;
        object.remove("next_offset");
        object.insert(
            "next_after".into(),
            json!(if more { Some(last) } else { None }),
        );
        Ok(result)
    }
}

#[cfg(test)]
mod deferral_criteria_tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[tokio::test]
    async fn repeated_deferral_with_intervening_arrival_preserves_retry_identity(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        async fn call(storage: &Storage, operation: Value) -> Result<Value> {
            storage.handle(serde_json::from_value(operation)?).await
        }
        async fn ids(
            storage: &Storage,
        ) -> std::result::Result<Vec<i64>, Box<dyn std::error::Error>> {
            let page = call(storage, json!({"op": "decision_queue"})).await?;
            page["requests"]
                .as_array()
                .ok_or("missing queue")?
                .iter()
                .map(|item| item["id"].as_i64().ok_or_else(|| "missing id".into()))
                .collect()
        }
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let directory =
            std::env::temp_dir().join(format!("aviary-deferral-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let mut storage = Storage::open(database).await?;
        let submit = |identity: &str| {
            json!({"op":"submit", "request":{
                "identity":identity, "agent":"requester", "question":"Proceed?", "options":[], "importance":3
            }})
        };
        let first = call(&storage, submit("first")).await?["id"]
            .as_i64()
            .ok_or("first id")?;
        let second = call(&storage, submit("second")).await?["id"]
            .as_i64()
            .ok_or("second id")?;
        let once = json!({"op":"defer_decision", "id":first, "identity":"defer-once"});
        let twice = json!({"op":"defer_decision", "id":first, "identity":"defer-twice"});
        let first_receipt = call(&storage, once.clone()).await?;
        assert_eq!(ids(&storage).await?, vec![second, first]);
        let third = call(&storage, submit("third")).await?["id"]
            .as_i64()
            .ok_or("third id")?;
        assert_eq!(ids(&storage).await?, vec![second, first, third]);
        let second_receipt = call(&storage, twice.clone()).await?;
        assert_ne!(first_receipt["event_id"], second_receipt["event_id"]);
        assert_eq!(ids(&storage).await?, vec![second, third, first]);
        assert_eq!(call(&storage, once.clone()).await?, first_receipt);
        assert_eq!(call(&storage, twice.clone()).await?, second_receipt);
        assert_eq!(ids(&storage).await?, vec![second, third, first]);
        assert!(call(&storage, json!({"op":"get", "id":first})).await?["answer"].is_null());
        let events = call(
            &storage,
            json!({"op":"decision_events", "agent":"requester"}),
        )
        .await?;
        let entries = events["events"].as_array().ok_or("missing events")?;
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0]["id"], first_receipt["event_id"]);
        assert_eq!(entries[1]["id"], second_receipt["event_id"]);
        assert!(entries
            .iter()
            .all(|event| event["request_id"] == first && event["kind"] == "deferred"));
        storage.pool.close().await;
        storage = Storage::open(database).await?;
        assert_eq!(ids(&storage).await?, vec![second, third, first]);
        assert_eq!(call(&storage, once).await?, first_receipt);
        assert_eq!(call(&storage, twice).await?, second_receipt);
        assert_eq!(
            call(
                &storage,
                json!({"op":"decision_events", "agent":"requester"})
            )
            .await?,
            events
        );
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }
}
