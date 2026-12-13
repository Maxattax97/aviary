//! Revision and monotonic operator-inspection markers.
use super::{PageBuilder, Storage};
use crate::{
    error::{AppError, Result},
    protocol::HistoryKind,
};
use futures_util::TryStreamExt;
use serde_json::{json, Value};
use sqlx::SqliteConnection;

impl Storage {
    pub(super) async fn operator_review_page(
        &self,
        after: Option<crate::protocol::SearchCursor>,
        attention_only: bool,
    ) -> Result<Value> {
        if after.is_some_and(|cursor| cursor.id <= 0) {
            return Err(AppError::InvalidRequest);
        }
        let rank = after.map_or(-1, |cursor| i64::from(cursor.kind.rank()));
        let after_id = after.map_or(0, |cursor| cursor.id);
        let mut tx = self.pool.begin().await?;
        let mut rows = sqlx::query_as::<_, (String, i64, String, String, Option<i64>, Option<i64>)>(r#"
WITH records AS (
 SELECT 'decision' AS kind,d.id AS record_id,json_extract(d.payload,'$.agent') AS source,substr(json_extract(d.payload,'$.question'),1,160) AS preview,v.revision,v.seen_revision,0 AS rank
 FROM requests d LEFT JOIN operator_record_revisions v ON v.kind='decision' AND v.record_id=d.id
 UNION ALL
 SELECT 'message',m.id,json_extract(m.payload,'$.sender'),substr(json_extract(m.payload,'$.body'),1,160),v.revision,v.seen_revision,1
 FROM messages m JOIN message_recipients r ON r.message_id=m.id AND r.participant='operator' LEFT JOIN operator_record_revisions v ON v.kind='message' AND v.record_id=m.id
 UNION ALL
 SELECT 'notice',n.id,json_extract(n.payload,'$.agent'),substr(json_extract(n.payload,'$.work'),1,160),v.revision,v.seen_revision,2
 FROM completion_notices n LEFT JOIN operator_record_revisions v ON v.kind='notice' AND v.record_id=n.id
)
SELECT kind,record_id,source,preview,revision,seen_revision FROM records
WHERE (rank > ?1 OR (rank = ?1 AND record_id > ?2))
 AND (?3 = 0 OR revision IS NULL OR seen_revision IS NULL OR seen_revision < revision)
ORDER BY rank,record_id LIMIT 26
"#).bind(rank).bind(after_id).bind(attention_only).fetch(&mut *tx);
        let mut page = PageBuilder::new(0);
        let mut count = 0;
        let mut last = None;
        let mut more = false;
        while let Some((kind, id, source, preview, revision, seen_revision)) =
            rows.try_next().await?
        {
            if count == 25 {
                more = true;
                break;
            }
            let revision = revision.ok_or_else(|| {
                AppError::Task("inspection metadata incomplete; review unavailable".into())
            })?;
            let state = match seen_revision {
                None => "unseen",
                Some(seen) if seen == revision => "seen",
                Some(_) => "changed",
            };
            if !page.push(json!({"kind":kind,"id":id,"sender":source,"body":preview,"context":state,"state":state,"revision":revision,"seen_revision":seen_revision}))? {
                more = true;
                break;
            }
            last = Some(json!({"kind":kind,"id":id}));
            count += 1;
        }
        drop(rows);
        tx.commit().await?;
        let mut result = json!({"items":page.items,"next_after":if more { last } else { None }});
        if attention_only {
            result["attention_filter_applied"] = json!(true);
        }
        Ok(result)
    }
}

pub(super) async fn migrate(connection: &mut SqliteConnection) -> Result<()> {
    for statement in [
        "CREATE TABLE operator_record_revisions(kind TEXT NOT NULL, record_id INTEGER NOT NULL, revision INTEGER NOT NULL CHECK(typeof(revision)='integer' AND revision>0), seen_revision INTEGER CHECK(seen_revision IS NULL OR (typeof(seen_revision)='integer' AND seen_revision>0 AND seen_revision<=revision)), PRIMARY KEY(kind,record_id))",
        "INSERT INTO operator_record_revisions(kind,record_id,revision) SELECT 'decision',id,1 FROM requests UNION ALL SELECT 'message',id,1 FROM messages UNION ALL SELECT 'notice',id,1 FROM completion_notices",
        "CREATE TRIGGER seen_decision_insert AFTER INSERT ON requests BEGIN INSERT INTO operator_record_revisions(kind,record_id,revision) VALUES('decision',NEW.id,1); END",
        "CREATE TRIGGER seen_message_insert AFTER INSERT ON messages BEGIN INSERT INTO operator_record_revisions(kind,record_id,revision) VALUES('message',NEW.id,1); END",
        "CREATE TRIGGER seen_notice_insert AFTER INSERT ON completion_notices BEGIN INSERT INTO operator_record_revisions(kind,record_id,revision) VALUES('notice',NEW.id,1); END",
        "CREATE TRIGGER seen_decision_update AFTER UPDATE OF payload,answer,received_at ON requests WHEN OLD.payload IS NOT NEW.payload OR OLD.answer IS NOT NEW.answer OR OLD.received_at IS NOT NEW.received_at BEGIN UPDATE operator_record_revisions SET revision=revision+1 WHERE kind='decision' AND record_id=NEW.id; END",
        "CREATE TRIGGER seen_message_update AFTER UPDATE OF payload ON messages WHEN OLD.payload IS NOT NEW.payload BEGIN UPDATE operator_record_revisions SET revision=revision+1 WHERE kind='message' AND record_id=NEW.id; END",
        "CREATE TRIGGER seen_notice_update AFTER UPDATE OF payload,dismissed,received_at ON completion_notices WHEN OLD.payload IS NOT NEW.payload OR OLD.dismissed IS NOT NEW.dismissed OR OLD.received_at IS NOT NEW.received_at BEGIN UPDATE operator_record_revisions SET revision=revision+1 WHERE kind='notice' AND record_id=NEW.id; END",
        "CREATE TRIGGER seen_attention_insert AFTER INSERT ON request_attention WHEN NEW.deferred != 0 OR COALESCE(NEW.importance,(SELECT p.priority FROM decision_projects dp JOIN projects p ON p.id=dp.project_id WHERE dp.request_id=NEW.request_id),(SELECT json_extract(payload,'$.importance') FROM requests WHERE id=NEW.request_id),0) IS NOT COALESCE((SELECT p.priority FROM decision_projects dp JOIN projects p ON p.id=dp.project_id WHERE dp.request_id=NEW.request_id),(SELECT json_extract(payload,'$.importance') FROM requests WHERE id=NEW.request_id),0) BEGIN UPDATE operator_record_revisions SET revision=revision+1 WHERE kind='decision' AND record_id=NEW.request_id; END",
        "CREATE TRIGGER seen_attention_update AFTER UPDATE OF importance,deferred ON request_attention WHEN OLD.deferred IS NOT NEW.deferred OR COALESCE(OLD.importance,(SELECT p.priority FROM decision_projects dp JOIN projects p ON p.id=dp.project_id WHERE dp.request_id=NEW.request_id),(SELECT json_extract(payload,'$.importance') FROM requests WHERE id=NEW.request_id),0) IS NOT COALESCE(NEW.importance,(SELECT p.priority FROM decision_projects dp JOIN projects p ON p.id=dp.project_id WHERE dp.request_id=NEW.request_id),(SELECT json_extract(payload,'$.importance') FROM requests WHERE id=NEW.request_id),0) BEGIN UPDATE operator_record_revisions SET revision=revision+1 WHERE kind='decision' AND record_id=NEW.request_id; END",
        "CREATE TRIGGER seen_attention_delete AFTER DELETE ON request_attention WHEN OLD.deferred != 0 OR COALESCE(OLD.importance,(SELECT p.priority FROM decision_projects dp JOIN projects p ON p.id=dp.project_id WHERE dp.request_id=OLD.request_id),(SELECT json_extract(payload,'$.importance') FROM requests WHERE id=OLD.request_id),0) IS NOT COALESCE((SELECT p.priority FROM decision_projects dp JOIN projects p ON p.id=dp.project_id WHERE dp.request_id=OLD.request_id),(SELECT json_extract(payload,'$.importance') FROM requests WHERE id=OLD.request_id),0) BEGIN UPDATE operator_record_revisions SET revision=revision+1 WHERE kind='decision' AND record_id=OLD.request_id; END",
        "CREATE TRIGGER seen_project_link_insert AFTER INSERT ON decision_projects BEGIN UPDATE operator_record_revisions SET revision=revision+1 WHERE kind='decision' AND record_id=NEW.request_id; END",
        "CREATE TRIGGER seen_project_link_update AFTER UPDATE OF project_id ON decision_projects WHEN OLD.project_id IS NOT NEW.project_id BEGIN UPDATE operator_record_revisions SET revision=revision+1 WHERE kind='decision' AND record_id=NEW.request_id; END",
        "CREATE TRIGGER seen_project_link_delete AFTER DELETE ON decision_projects BEGIN UPDATE operator_record_revisions SET revision=revision+1 WHERE kind='decision' AND record_id=OLD.request_id; END",
        "CREATE TRIGGER seen_project_priority AFTER UPDATE OF priority ON projects WHEN OLD.priority IS NOT NEW.priority BEGIN UPDATE operator_record_revisions SET revision=revision+1 WHERE kind='decision' AND record_id IN (SELECT dp.request_id FROM decision_projects dp LEFT JOIN request_attention a ON a.request_id=dp.request_id WHERE dp.project_id=NEW.id AND a.importance IS NULL); END",
    ] { sqlx::query(statement).execute(&mut *connection).await?; }
    Ok(())
}

// Update legacy attention triggers to compare the weighted inherited value.
pub(super) async fn objective_migrate(connection: &mut SqliteConnection) -> Result<()> {
    for name in [
        "seen_attention_insert",
        "seen_attention_update",
        "seen_attention_delete",
    ] {
        let sql: String =
            sqlx::query_scalar("SELECT sql FROM sqlite_master WHERE type='trigger' AND name=?")
                .bind(name)
                .fetch_one(&mut *connection)
                .await?;
        let mut updated = sql;
        for row in ["NEW", "OLD"] {
            let before = format!("(SELECT p.priority FROM decision_projects dp JOIN projects p ON p.id=dp.project_id WHERE dp.request_id={row}.request_id)");
            let after = format!("(SELECT min(5,p.priority+CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END) FROM decision_projects dp JOIN projects p ON p.id=dp.project_id WHERE dp.request_id={row}.request_id)");
            updated = updated.replace(&before, &after);
        }
        sqlx::query(&format!("DROP TRIGGER {name}"))
            .execute(&mut *connection)
            .await?;
        sqlx::query(&updated).execute(&mut *connection).await?;
    }
    Ok(())
}

fn kind_name(kind: HistoryKind) -> &'static str {
    match kind {
        HistoryKind::Decision => "decision",
        HistoryKind::Message => "message",
        HistoryKind::Notice => "notice",
    }
}

impl Storage {
    pub(super) async fn operator_record_snapshot(
        &self,
        kind: HistoryKind,
        id: i64,
    ) -> Result<Value> {
        if id <= 0 {
            return Err(AppError::InvalidRequest);
        }
        let name = kind_name(kind);
        let mut tx = self.pool.begin().await?;
        let record = match kind {
            HistoryKind::Decision => {
                let row: Option<(String, Option<String>, Option<i64>, i64, i64, Option<String>)> = sqlx::query_as("SELECT r.payload,r.answer,r.received_at,COALESCE(a.importance,min(5,COALESCE(p.priority,json_extract(r.payload,'$.importance'),0)+CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END)),COALESCE(a.deferred,0),dp.project_id FROM requests r LEFT JOIN request_attention a ON a.request_id=r.id LEFT JOIN decision_projects dp ON dp.request_id=r.id LEFT JOIN projects p ON p.id=dp.project_id WHERE r.id=?")
                    .bind(id).fetch_optional(&mut *tx).await?;
                let (payload, answer, received_at, importance, deferred, project_id) =
                    row.ok_or(AppError::RequestNotFound)?;
                json!({"request":serde_json::from_str::<Value>(&payload)?,"answer":answer.map(|a| serde_json::from_str::<Value>(&a)).transpose()?,"received_at":received_at,"importance":importance,"deferred":deferred != 0,"project_id":project_id})
            }
            HistoryKind::Message => {
                let payload: Option<String> = sqlx::query_scalar("SELECT m.payload FROM messages m JOIN message_recipients r ON r.message_id=m.id AND r.participant='operator' WHERE m.id=?")
                    .bind(id).fetch_optional(&mut *tx).await?;
                json!({"message":serde_json::from_str::<Value>(&payload.ok_or(AppError::RequestNotFound)?)?})
            }
            HistoryKind::Notice => {
                let row: Option<(String, i64, Option<i64>)> = sqlx::query_as(
                    "SELECT payload,dismissed,received_at FROM completion_notices WHERE id=?",
                )
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
                let (payload, dismissed, received_at) = row.ok_or(AppError::RequestNotFound)?;
                json!({"notice":serde_json::from_str::<Value>(&payload)?,"dismissed":dismissed != 0,"received_at":received_at})
            }
        };
        let (revision,seen): (i64,Option<i64>) = sqlx::query_as("SELECT revision,seen_revision FROM operator_record_revisions WHERE kind=? AND record_id=?")
            .bind(name).bind(id).fetch_one(&mut *tx).await?;
        tx.commit().await?;
        Ok(
            json!({"kind":name,"id":id,"record":record,"revision":revision,"seen_revision":seen,"state":if seen.is_none() { "unseen" } else if seen == Some(revision) { "seen" } else { "changed" }}),
        )
    }

    pub(super) async fn operator_seen_state(&self, kind: HistoryKind, id: i64) -> Result<Value> {
        if id <= 0 {
            return Err(AppError::InvalidRequest);
        }
        let name = kind_name(kind);
        let row: Option<(i64, Option<i64>)> = sqlx::query_as("SELECT revision,seen_revision FROM operator_record_revisions WHERE kind=? AND record_id=? AND (? != 'message' OR EXISTS(SELECT 1 FROM message_recipients WHERE message_id=? AND participant='operator'))")
            .bind(name).bind(id).bind(name).bind(id).fetch_optional(&self.pool).await?;
        let (revision, seen) = row.ok_or(AppError::RequestNotFound)?;
        Ok(
            json!({"kind":name,"id":id,"revision":revision,"seen_revision":seen,"state":if seen.is_none() { "unseen" } else if seen == Some(revision) { "seen" } else { "changed" }}),
        )
    }

    pub(super) async fn mark_operator_seen(
        &self,
        kind: HistoryKind,
        id: i64,
        revision: i64,
    ) -> Result<Value> {
        if id <= 0 || revision <= 0 {
            return Err(AppError::InvalidRequest);
        }
        let name = kind_name(kind);
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query("UPDATE operator_record_revisions SET seen_revision=MAX(COALESCE(seen_revision,0),?) WHERE kind=? AND record_id=? AND revision>=? AND (? != 'message' OR EXISTS(SELECT 1 FROM message_recipients WHERE message_id=? AND participant='operator'))")
            .bind(revision).bind(name).bind(id).bind(revision).bind(name).bind(id).execute(&mut *tx).await?.rows_affected();
        if updated == 0 {
            return Err(AppError::InvalidRequest);
        }
        let (current, seen): (i64,i64) = sqlx::query_as("SELECT revision,seen_revision FROM operator_record_revisions WHERE kind=? AND record_id=?")
            .bind(name).bind(id).fetch_one(&mut *tx).await?;
        tx.commit().await?;
        Ok(
            json!({"kind":name,"id":id,"revision":current,"seen_revision":seen,"state":if seen==current { "seen" } else { "changed" }}),
        )
    }
}

#[cfg(test)]
pub(super) async fn remove_objective_for_legacy_fixture(pool: &sqlx::SqlitePool) -> Result<()> {
    sqlx::query("DROP TRIGGER IF EXISTS timeline_deferral")
        .execute(pool)
        .await?;
    sqlx::query("DROP TABLE standing_approvals")
        .execute(pool)
        .await?;
    let mut definitions = Vec::new();
    for name in [
        "seen_attention_insert",
        "seen_attention_update",
        "seen_attention_delete",
    ] {
        let mut sql: String =
            sqlx::query_scalar("SELECT sql FROM sqlite_master WHERE type='trigger' AND name=?")
                .bind(name)
                .fetch_one(pool)
                .await?;
        for row in ["NEW", "OLD"] {
            let weighted = format!("(SELECT min(5,p.priority+CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END) FROM decision_projects dp JOIN projects p ON p.id=dp.project_id WHERE dp.request_id={row}.request_id)");
            let original = format!("(SELECT p.priority FROM decision_projects dp JOIN projects p ON p.id=dp.project_id WHERE dp.request_id={row}.request_id)");
            sql = sql.replace(&weighted, &original);
        }
        sqlx::query(&format!("DROP TRIGGER {name}"))
            .execute(pool)
            .await?;
        definitions.push(sql);
    }
    sqlx::query("DROP TABLE primary_objective")
        .execute(pool)
        .await?;
    for sql in definitions {
        sqlx::query(&sql).execute(pool).await?;
    }
    Ok(())
}

#[cfg(test)]
pub(super) async fn remove_for_legacy_fixture(pool: &sqlx::SqlitePool) -> Result<()> {
    remove_objective_for_legacy_fixture(pool).await?;
    sqlx::query("DROP TRIGGER IF EXISTS timeline_recipient_insert")
        .execute(pool)
        .await?;
    sqlx::query("DROP TRIGGER IF EXISTS timeline_recipient_update")
        .execute(pool)
        .await?;
    sqlx::query("DROP TRIGGER IF EXISTS timeline_correction")
        .execute(pool)
        .await?;
    sqlx::query("DROP TRIGGER IF EXISTS timeline_correction_ack")
        .execute(pool)
        .await?;
    sqlx::query("DROP TRIGGER timeline_answer")
        .execute(pool)
        .await?;
    sqlx::query("DROP TRIGGER timeline_dismiss")
        .execute(pool)
        .await?;
    sqlx::query("DROP TRIGGER timeline_decision")
        .execute(pool)
        .await?;
    sqlx::query("DROP TRIGGER timeline_message")
        .execute(pool)
        .await?;
    sqlx::query("DROP TRIGGER timeline_notice")
        .execute(pool)
        .await?;
    sqlx::query("DROP TABLE timeline_records")
        .execute(pool)
        .await?;
    sqlx::query("DROP TABLE source_feedback")
        .execute(pool)
        .await?;
    sqlx::query("DROP TABLE capability_reports")
        .execute(pool)
        .await?;
    sqlx::query("DROP TRIGGER notice_order_insert")
        .execute(pool)
        .await?;
    sqlx::query("DROP TABLE notice_order").execute(pool).await?;
    let triggers: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type='trigger' AND name LIKE 'seen_%'",
    )
    .fetch_all(pool)
    .await?;
    for trigger in triggers {
        sqlx::query(&format!(
            "DROP TRIGGER \"{}\"",
            trigger.replace('"', "\"\"")
        ))
        .execute(pool)
        .await?;
    }
    sqlx::query("DROP TABLE operator_record_revisions")
        .execute(pool)
        .await?;
    Ok(())
}

#[cfg(test)]
#[path = "../../examples/seen_model/rule.rs"]
mod seen_model;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{Channel, Message, Target};

    #[tokio::test]
    async fn seen_model_matches_sqlite() -> std::result::Result<(), Box<dyn std::error::Error>> {
        use super::seen_model::{mark, LIMIT};
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("aviary-seen-model-{nonce}"));
        std::fs::create_dir(&directory)?;
        let path = directory.join("state.sqlite");
        let db = Storage::open(path.to_str().ok_or("invalid path")?).await?;
        let request = serde_json::from_value(
            json!({"identity":"model","agent":"a","question":"Proceed?","options":[]}),
        )?;
        let id = db.submit(request).await?["id"]
            .as_i64()
            .ok_or("missing id")?;
        let kind = HistoryKind::Decision;
        for current in 1..=LIMIT {
            for seen in 0..=current {
                for incoming in 0..=current + 1 {
                    // Seed each precondition independently, including never seen.
                    sqlx::query("UPDATE operator_record_revisions SET revision=?, seen_revision=NULLIF(?,0) WHERE kind='decision' AND record_id=?")
                        .bind(current).bind(seen).bind(id).execute(&db.pool).await?;
                    let result = db.mark_operator_seen(kind, id, incoming.into()).await;
                    let expected = mark(current, seen, incoming);
                    let stored = db.operator_seen_state(kind, id).await?;
                    let case = (current, seen, incoming);
                    match expected {
                        Some(_) => assert_eq!(result?, stored, "{case:?}"),
                        None => {
                            assert!(matches!(result, Err(AppError::InvalidRequest)), "{case:?}")
                        }
                    }
                    let after = expected.unwrap_or(seen);
                    assert_eq!(stored["revision"], current, "{case:?}");
                    assert_eq!(
                        stored["seen_revision"],
                        json!((after != 0).then_some(after)),
                        "{case:?}"
                    );
                }
            }
        }
        db.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn failed_seen_migration_rolls_back_and_retains_records(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("aviary-seen-migration-{nonce}"));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let path = path.to_str().ok_or("invalid path")?;
        let db = Storage::open(path).await?;
        let request =
            json!({"identity":"seen-legacy","agent":"a","question":"Retain?","options":[]});
        let id = db.submit(serde_json::from_value(request.clone())?).await?["id"]
            .as_i64()
            .ok_or("id")?;
        remove_for_legacy_fixture(&db.pool).await?;
        sqlx::query("PRAGMA user_version=15")
            .execute(&db.pool)
            .await?;
        sqlx::query(
            "CREATE TRIGGER seen_decision_insert AFTER INSERT ON requests BEGIN SELECT 1; END",
        )
        .execute(&db.pool)
        .await?;
        db.pool.close().await;
        assert!(Storage::open(path).await.is_err());
        let check = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(path))
            .await?;
        let version: i64 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&check)
            .await?;
        let table_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='operator_record_revisions'").fetch_one(&check).await?;
        let retained: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM requests WHERE id=? AND identity='seen-legacy'",
        )
        .bind(id)
        .fetch_one(&check)
        .await?;
        assert_eq!((version, table_count, retained), (15, 0, 1));
        sqlx::query("DROP TRIGGER seen_decision_insert")
            .execute(&check)
            .await?;
        check.close().await;
        let db = Storage::open(path).await?;
        assert_eq!(db.submit(serde_json::from_value(request)?).await?["id"], id);
        assert_eq!(
            db.operator_seen_state(HistoryKind::Decision, id).await?["state"],
            "unseen"
        );
        db.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn deferral_and_answer_change_only_their_decision_revision(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("aviary-seen-mutations-{nonce}"));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let db = Storage::open(path.to_str().ok_or("invalid path")?).await?;
        let first = db
            .submit(serde_json::from_value(
                json!({"identity":"seen-first","agent":"a","question":"Q1","options":[]}),
            )?)
            .await?["id"]
            .as_i64()
            .ok_or("first")?;
        let second = db
            .submit(serde_json::from_value(
                json!({"identity":"seen-second","agent":"b","question":"Q2","options":[]}),
            )?)
            .await?["id"]
            .as_i64()
            .ok_or("second")?;
        db.mark_operator_seen(HistoryKind::Decision, first, 1)
            .await?;
        db.mark_operator_seen(HistoryKind::Decision, second, 1)
            .await?;
        db.set_deferred(first, true).await?;
        assert_eq!(
            db.operator_record_snapshot(HistoryKind::Decision, first)
                .await?["record"]["deferred"],
            true
        );
        assert_eq!(
            db.operator_seen_state(HistoryKind::Decision, first).await?["revision"],
            2
        );
        db.set_deferred(first, true).await?;
        assert_eq!(
            db.operator_seen_state(HistoryKind::Decision, first).await?["revision"],
            2
        );
        assert_eq!(
            db.operator_seen_state(HistoryKind::Decision, second)
                .await?["state"],
            "seen"
        );
        db.answer_custom(first, "done".into()).await?;
        assert_eq!(
            db.operator_seen_state(HistoryKind::Decision, first).await?["revision"],
            3
        );
        assert_eq!(
            db.operator_record_snapshot(HistoryKind::Decision, first)
                .await?["record"]["answer"]["value"],
            "done"
        );
        assert_eq!(
            db.operator_seen_state(HistoryKind::Decision, second)
                .await?["revision"],
            1
        );
        db.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn concurrent_snapshots_pair_priority_with_revision(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("aviary-seen-snapshot-{nonce}"));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let db = Storage::open(path.to_str().ok_or("invalid path")?).await?;
        let request = serde_json::from_value(
            json!({"identity":"snapshot-race","agent":"a","question":"Review?","options":[],"importance":1}),
        )?;
        let id = db.submit(request).await?["id"].as_i64().ok_or("id")?;
        let writer = db.clone();
        let task = tokio::spawn(async move {
            for index in 0..100 {
                writer
                    .set_importance(id, if index % 2 == 0 { 2 } else { 1 })
                    .await?;
                tokio::task::yield_now().await;
            }
            Ok::<(), crate::error::AppError>(())
        });
        for _ in 0..200 {
            let snapshot = db
                .operator_record_snapshot(HistoryKind::Decision, id)
                .await?;
            let revision = snapshot["revision"].as_i64().ok_or("revision")?;
            let expected = if revision % 2 == 0 { 2 } else { 1 };
            assert_eq!(
                snapshot["record"]["importance"], expected,
                "snapshot {snapshot}"
            );
            tokio::task::yield_now().await;
        }
        task.await??;
        let final_snapshot = db
            .operator_record_snapshot(HistoryKind::Decision, id)
            .await?;
        assert_eq!(final_snapshot["revision"], 101);
        assert_eq!(final_snapshot["record"]["importance"], 1);
        db.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn revisions_and_delayed_marks_survive_restart(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("aviary-seen-{nonce}"));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let path = path.to_str().ok_or("invalid path")?;
        let db = Storage::open(path).await?;
        let request = serde_json::from_value(
            json!({"identity":"seen-request","agent":"a","question":"Proceed?","options":[],"importance":1}),
        )?;
        let id = db.submit(request).await?["id"].as_i64().ok_or("id")?;
        remove_for_legacy_fixture(&db.pool).await?;
        sqlx::query("PRAGMA user_version=15")
            .execute(&db.pool)
            .await?;
        db.pool.close().await;
        let db = Storage::open(path).await?;
        let kind = HistoryKind::Decision;
        let snapshot = db.operator_record_snapshot(kind, id).await?;
        assert_eq!(snapshot["record"]["importance"], 1);
        assert_eq!(snapshot["revision"], 1);
        assert_eq!(db.operator_seen_state(kind, id).await?["state"], "unseen");
        assert_eq!(db.mark_operator_seen(kind, id, 1).await?["state"], "seen");
        db.set_importance(id, 1).await?;
        assert_eq!(db.operator_seen_state(kind, id).await?["revision"], 1);
        db.set_importance(id, 2).await?;
        let newer = db.operator_record_snapshot(kind, id).await?;
        assert_eq!(newer["record"]["importance"], 2);
        assert_eq!(newer["revision"], 2);
        let legacy = db.grouped_decision_queue(0, false).await?;
        assert!(legacy["requests"][0].get("operator_seen").is_none());
        let page = db.grouped_decision_queue(0, true).await?;
        assert_eq!(page["requests"][0]["importance"], 2);
        assert_eq!(page["requests"][0]["operator_seen"]["revision"], 2);
        assert_eq!(page["requests"][0]["operator_seen"]["seen_revision"], 1);
        let legacy_group = db.decision_group_page(id, 0, false).await?;
        assert!(legacy_group["members"][0].get("operator_seen").is_none());
        let group = db.decision_group_page(id, 0, true).await?;
        assert_eq!(group["members"][0]["operator_seen"]["revision"], 2);
        assert_eq!(group["members"][0]["operator_seen"]["seen_revision"], 1);
        assert_eq!(db.operator_seen_state(kind, id).await?["state"], "changed");
        assert_eq!(
            db.mark_operator_seen(kind, id, 1).await?["state"],
            "changed"
        );
        assert!(db.mark_operator_seen(kind, id, 99).await.is_err());
        assert_eq!(db.mark_operator_seen(kind, id, 2).await?["state"], "seen");
        assert_eq!(
            db.mark_operator_seen(kind, id, 1).await?["seen_revision"],
            2
        );
        db.save_project("p".into(), "project".into(), "in_progress".into(), 3, true)
            .await?;
        db.associate_decision(id, Some("p".into())).await?;
        let linked = db.operator_seen_state(kind, id).await?["revision"]
            .as_i64()
            .ok_or("revision")?;
        db.save_project(
            "p".into(),
            "description only".into(),
            "blocked".into(),
            4,
            false,
        )
        .await?;
        assert_eq!(db.operator_seen_state(kind, id).await?["revision"], linked);
        db.clear_importance(id).await?;
        let unmasked = db.operator_seen_state(kind, id).await?["revision"]
            .as_i64()
            .ok_or("revision")?;
        assert!(unmasked > linked);
        db.save_project(
            "p".into(),
            "description only".into(),
            "blocked".into(),
            5,
            false,
        )
        .await?;
        assert_eq!(
            db.operator_seen_state(kind, id).await?["revision"],
            unmasked + 1
        );
        db.create_channel(Channel {
            name: "team".into(),
            members: vec!["a".into(), "operator".into()],
        })
        .await?;
        let message = db
            .send_message(Message {
                identity: "seen-message".into(),
                channel: "team".into(),
                sender: "a".into(),
                target: Target::Participant {
                    name: "operator".into(),
                },
                body: "hello".into(),
                expects_reply: false,
                context: None,
                activity: None,
            })
            .await?["id"]
            .as_i64()
            .ok_or("message")?;
        let legacy = db.inbox_page("operator".into(), 0, false, false).await?;
        assert!(legacy["messages"][0].get("operator_seen").is_none());
        let page = db.inbox_page("operator".into(), 0, true, false).await?;
        assert_eq!(page["messages"][0]["operator_seen"]["revision"], 1);
        assert_eq!(
            db.mark_operator_seen(HistoryKind::Message, message, 1)
                .await?["state"],
            "seen"
        );
        assert_eq!(
            db.operator_record_snapshot(HistoryKind::Message, message)
                .await?["record"]["message"]["body"],
            "hello"
        );
        let notice = serde_json::from_value(
            json!({"identity":"seen-notice","agent":"a","work":"work","result":"done"}),
        )?;
        let notice_id = db.submit_notice(notice).await?["id"]
            .as_i64()
            .ok_or("notice")?;
        let page = db.notices_page(false, 0, true, false).await?;
        assert_eq!(page["notices"][0]["operator_seen"]["revision"], 1);
        let legacy = db.notices_page(false, 0, false, false).await?;
        assert!(legacy["notices"][0].get("operator_seen").is_none());
        assert_eq!(
            db.mark_operator_seen(HistoryKind::Notice, notice_id, 1)
                .await?["state"],
            "seen"
        );
        db.dismiss_notice(notice_id).await?;
        assert_eq!(
            db.operator_record_snapshot(HistoryKind::Notice, notice_id)
                .await?["record"]["dismissed"],
            true
        );
        assert_eq!(
            db.operator_seen_state(HistoryKind::Notice, notice_id)
                .await?["state"],
            "changed"
        );
        db.pool.close().await;
        let db = Storage::open(path).await?;
        assert_eq!(db.operator_seen_state(kind, id).await?["state"], "changed");
        assert_eq!(
            db.operator_seen_state(HistoryKind::Message, message)
                .await?["state"],
            "seen"
        );
        sqlx::query(
            "UPDATE operator_record_revisions SET revision=? WHERE kind='decision' AND record_id=?",
        )
        .bind(i64::MAX)
        .bind(id)
        .execute(&db.pool)
        .await?;
        assert!(db.set_importance(id, 0).await.is_err());
        assert_eq!(
            db.operator_record_snapshot(kind, id).await?["record"]["importance"],
            5
        );
        assert_eq!(
            db.operator_seen_state(kind, id).await?["revision"],
            i64::MAX
        );
        db.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }
}
