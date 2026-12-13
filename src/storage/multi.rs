use serde_json::{json, Value};
use sqlx::{Sqlite, Transaction};

use super::{PageBuilder, Storage};
use crate::error::{AppError, Result};
use futures_util::TryStreamExt;

impl Storage {
    pub(super) async fn get_work_summary(&self, id: i64) -> Result<Value> {
        let row: Option<(String, String, String)> = sqlx::query_as(
            "SELECT w.payload,w.status,COALESCE(p.policy,'single') FROM shared_work w LEFT JOIN work_item_policy p ON p.work_id=w.id WHERE w.id=?",
        ).bind(id).fetch_optional(&self.pool).await?;
        let (payload, status, policy) = row.ok_or(AppError::InvalidRequest)?;
        Ok(
            json!({"id":id,"work":serde_json::from_str::<Value>(&payload)?,"status":status,"policy":policy}),
        )
    }
    pub(super) async fn work_claims_page(&self, id: i64, after: i64) -> Result<Value> {
        if id <= 0 || after < 0 {
            return Err(AppError::InvalidRequest);
        }
        let mut tx = self.pool.begin().await?;
        let row: Option<(String, String, Option<String>, i64, Option<String>)> = sqlx::query_as(
            "SELECT COALESCE(p.policy,'single'),w.status,w.claimant,w.generation,w.result FROM shared_work w LEFT JOIN work_item_policy p ON p.work_id=w.id WHERE w.id=?",
        ).bind(id).fetch_optional(&mut *tx).await?;
        let (policy, status, claimant, generation, result) = row.ok_or(AppError::InvalidRequest)?;
        let mut page = PageBuilder::new(0);
        let mut next_after = None;
        if policy == "single" {
            if generation > after && matches!(status.as_str(), "claimed" | "resolved") {
                page.push(json!({"participant":claimant,"generation":generation,"state":if status == "claimed" {"active"} else {"completed"},"result":result}))?;
            }
        } else {
            let mut rows = sqlx::query_as::<_, (String, i64, String, Option<String>)>(
                "SELECT participant,generation,state,result FROM work_claims WHERE work_id=? AND generation>? ORDER BY generation LIMIT 101",
            ).bind(id).bind(after).fetch(&mut *tx);
            let mut last = None;
            let mut count = 0;
            while let Some((participant, generation, state, result)) = rows.try_next().await? {
                if count == 100 || !page.push(json!({"participant":participant,"generation":generation,"state":state,"result":result}))? {
                    next_after = last;
                    break;
                }
                last = Some(generation);
                count += 1;
            }
            drop(rows);
        }
        tx.commit().await?;
        Ok(
            json!({"id":id,"policy":policy,"status":status,"claims":page.items,"next_after":next_after,"history_complete":policy == "multiple"}),
        )
    }
    pub(super) async fn set_work_policy(&self, policy: String) -> Result<Value> {
        if !matches!(policy.as_str(), "single" | "multiple") {
            return Err(AppError::InvalidRequest);
        }
        sqlx::query("UPDATE work_settings SET policy=? WHERE singleton=1")
            .bind(&policy)
            .execute(&self.pool)
            .await?;
        Ok(json!({"policy":policy}))
    }

    pub(super) async fn get_work_policy(&self) -> Result<Value> {
        let policy: String =
            sqlx::query_scalar("SELECT policy FROM work_settings WHERE singleton=1")
                .fetch_one(&self.pool)
                .await?;
        Ok(json!({"policy":policy}))
    }

    pub(super) async fn is_multiple_work(&self, id: i64) -> Result<bool> {
        let policy: Option<String> = sqlx::query_scalar("SELECT COALESCE((SELECT policy FROM work_item_policy WHERE work_id=shared_work.id),'single') FROM shared_work WHERE id=?")
            .bind(id).fetch_optional(&self.pool).await?;
        Ok(policy.as_deref() == Some("multiple"))
    }

    pub(super) async fn get_multi_work(&self, id: i64) -> Result<Value> {
        let mut tx = self.pool.begin().await?;
        let (payload, status): (String, String) =
            sqlx::query_as("SELECT payload,status FROM shared_work WHERE id=?")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::InvalidRequest)?;
        let rows: Vec<(String,i64,String,Option<String>)> = sqlx::query_as("SELECT participant,generation,state,result FROM work_claims WHERE work_id=? ORDER BY generation")
            .bind(id).fetch_all(&mut *tx).await?;
        let claims: Vec<Value> = rows.into_iter().map(|(participant,generation,state,result)| json!({"participant":participant,"generation":generation,"state":state,"result":result})).collect();
        tx.commit().await?;
        Ok(
            json!({"id":id,"work":serde_json::from_str::<Value>(&payload)?,"policy":"multiple","status":status,"claims":claims}),
        )
    }

    pub(super) async fn claim_multi_work(
        &self,
        id: i64,
        participant: String,
        identity: String,
    ) -> Result<Value> {
        if participant.is_empty() || identity.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let payload = json!({"id":id,"participant":participant}).to_string();
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        if let Some(mut receipt) = Self::action_retry(&mut tx, &identity, "claim", &payload).await?
        {
            let generation = receipt
                .get("generation")
                .and_then(Value::as_i64)
                .ok_or(AppError::InvalidFrame)?;
            let current: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM work_claims WHERE work_id=? AND participant=? AND generation=? AND state='active')")
                .bind(id).bind(&participant).bind(generation).fetch_one(&mut *tx).await?;
            receipt["current"] = json!(current);
            tx.commit().await?;
            return Ok(receipt);
        }
        Self::reserve_work_action(&mut tx, &identity, "claim", &payload).await?;
        let row: Option<(String, i64)> =
            sqlx::query_as("SELECT status,generation FROM shared_work WHERE id=?")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        let (status, generation) = row.ok_or(AppError::InvalidRequest)?;
        let frozen: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM work_claims WHERE work_id=? AND state='completed')",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        let duplicate: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM work_claims WHERE work_id=? AND participant=? AND state IN ('active','completed'))")
            .bind(id).bind(&participant).fetch_one(&mut *tx).await?;
        if status == "resolved" || frozen || duplicate {
            return Err(AppError::IdentityConflict);
        }
        let generation = generation.checked_add(1).ok_or(AppError::InvalidRequest)?;
        sqlx::query(
            "INSERT INTO work_claims(work_id,generation,participant,state) VALUES (?,?,?,'active')",
        )
        .bind(id)
        .bind(generation)
        .bind(&participant)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE shared_work SET status='claimed',generation=? WHERE id=?")
            .bind(generation)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let receipt =
            json!({"id":id,"participant":participant,"generation":generation,"current":true});
        sqlx::query("INSERT INTO shared_work_actions VALUES (?, 'claim', ?, ?)")
            .bind(identity)
            .bind(payload)
            .bind(receipt.to_string())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(receipt)
    }

    pub(super) async fn release_multi_work(
        &self,
        id: i64,
        participant: String,
        generation: i64,
        identity: String,
    ) -> Result<Value> {
        self.end_multi_claim(id, participant, generation, identity, None, false)
            .await
    }
    pub(super) async fn recover_claim(
        &self,
        id: i64,
        participant: String,
        generation: i64,
        identity: String,
    ) -> Result<Value> {
        if !self.is_multiple_work(id).await? {
            return self
                .recover_single_claim(id, participant, generation, identity)
                .await;
        }
        self.end_multi_claim(id, participant, generation, identity, None, true)
            .await
    }

    async fn recover_single_claim(
        &self,
        id: i64,
        participant: String,
        generation: i64,
        identity: String,
    ) -> Result<Value> {
        if id <= 0 || participant.is_empty() || generation <= 0 || identity.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let payload =
            json!({"id":id,"participant":participant,"generation":generation}).to_string();
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        if let Some(receipt) =
            Self::action_retry(&mut tx, &identity, "recover_claim", &payload).await?
        {
            tx.commit().await?;
            return Ok(receipt);
        }
        Self::reserve_work_action(&mut tx, &identity, "recover_claim", &payload).await?;
        let changed = sqlx::query("UPDATE shared_work SET status='available',claimant=NULL WHERE id=? AND status='claimed' AND claimant=? AND generation=?")
            .bind(id).bind(&participant).bind(generation).execute(&mut *tx).await?.rows_affected();
        if changed != 1 {
            return Err(AppError::IdentityConflict);
        }
        let receipt = json!({"id":id,"released":true});
        sqlx::query("INSERT INTO shared_work_actions VALUES (?, 'recover_claim', ?, ?)")
            .bind(identity)
            .bind(payload)
            .bind(receipt.to_string())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(receipt)
    }
    pub(super) async fn resolve_multi_work(
        &self,
        id: i64,
        participant: String,
        generation: i64,
        identity: String,
        result: String,
    ) -> Result<Value> {
        if result.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        self.end_multi_claim(id, participant, generation, identity, Some(result), false)
            .await
    }

    async fn end_multi_claim(
        &self,
        id: i64,
        participant: String,
        generation: i64,
        identity: String,
        result: Option<String>,
        recovery: bool,
    ) -> Result<Value> {
        if id <= 0 || participant.is_empty() || generation <= 0 || identity.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let kind = if result.is_some() {
            "resolve"
        } else if recovery {
            "recover_claim"
        } else {
            "release"
        };
        let payload = if let Some(value) = &result {
            json!({"id":id,"participant":participant,"generation":generation,"result":value})
                .to_string()
        } else {
            json!({"id":id,"participant":participant,"generation":generation}).to_string()
        };
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        if let Some(receipt) = Self::action_retry(&mut tx, &identity, kind, &payload).await? {
            tx.commit().await?;
            return Ok(receipt);
        }
        Self::reserve_work_action(&mut tx, &identity, kind, &payload).await?;
        let state = if result.is_some() {
            "completed"
        } else if recovery {
            "recovered"
        } else {
            "released"
        };
        let changed = sqlx::query("UPDATE work_claims SET state=?,result=? WHERE work_id=? AND participant=? AND generation=? AND state='active' AND EXISTS(SELECT 1 FROM shared_work WHERE id=? AND status != 'resolved')")
            .bind(state).bind(&result).bind(id).bind(&participant).bind(generation).bind(id).execute(&mut *tx).await?.rows_affected();
        if changed != 1 {
            return Err(AppError::IdentityConflict);
        }
        let resolved = Self::reconcile_multi(&mut tx, id).await?;
        let receipt = if result.is_some() {
            json!({"id":id,"resolved":resolved})
        } else {
            json!({"id":id,"released":true,"resolved":resolved})
        };
        sqlx::query("INSERT INTO shared_work_actions VALUES (?,?,?,?)")
            .bind(identity)
            .bind(kind)
            .bind(payload)
            .bind(receipt.to_string())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(receipt)
    }

    async fn reconcile_multi(tx: &mut Transaction<'_, Sqlite>, id: i64) -> Result<bool> {
        let (active, completed): (i64,i64) = sqlx::query_as("SELECT COALESCE(SUM(state='active'),0),COALESCE(SUM(state='completed'),0) FROM work_claims WHERE work_id=?")
            .bind(id).fetch_one(&mut **tx).await?;
        let resolved = active == 0 && completed > 0;
        let state = if resolved {
            "resolved"
        } else if active > 0 {
            "claimed"
        } else {
            "available"
        };
        sqlx::query("UPDATE shared_work SET status=? WHERE id=?")
            .bind(state)
            .bind(id)
            .execute(&mut **tx)
            .await?;
        Ok(resolved)
    }
}
