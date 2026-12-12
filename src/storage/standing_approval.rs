//! Explicit, revocable standing-approval records; no action execution.
use super::{PageBuilder, Storage};
use crate::error::{AppError, Result};
use futures_util::TryStreamExt;
use serde_json::{json, Value};

fn valid_scope(participant: &str, action_class: &str) -> bool {
    !participant.trim().is_empty()
        && participant.len() <= 256
        && !action_class.trim().is_empty()
        && action_class.len() <= 256
}

impl Storage {
    pub(super) async fn grant_standing_approval(
        &self,
        identity: String,
        participant: String,
        action_class: String,
        report_back: String,
    ) -> Result<Value> {
        if identity.trim().is_empty()
            || identity.len() > 256
            || !valid_scope(&participant, &action_class)
            || report_back.trim().is_empty()
            || report_back.len() > 4096
        {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(
            &json!({"participant":participant,"action_class":action_class,"report_back":report_back}),
        )?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity,kind,payload) VALUES (?, 'standing_approval', ?) ON CONFLICT(identity) DO NOTHING").bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        let id = if inserted {
            let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM standing_approvals WHERE participant=? AND action_class=? AND revoked_at IS NULL)").bind(&participant).bind(&action_class).fetch_one(&mut *tx).await?;
            if exists {
                return Err(AppError::InvalidRequest);
            }
            let id = sqlx::query("INSERT INTO standing_approvals(identity,participant,action_class,report_back) VALUES (?,?,?,?)").bind(&identity).bind(&participant).bind(&action_class).bind(&report_back).execute(&mut *tx).await?.last_insert_rowid();
            sqlx::query("UPDATE submission_keys SET record_id=? WHERE identity=?")
                .bind(id)
                .bind(&identity)
                .execute(&mut *tx)
                .await?;
            id
        } else {
            Self::retry_id(&mut tx, &identity, "standing_approval", &payload).await?
        };
        tx.commit().await?;
        Ok(json!({"id":id,"outcome":"standing_approval_recorded"}))
    }

    pub(super) async fn revoke_standing_approval(
        &self,
        identity: String,
        id: i64,
    ) -> Result<Value> {
        if identity.trim().is_empty() || identity.len() > 256 || id <= 0 {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(&json!({"id":id}))?;
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity,kind,payload) VALUES (?, 'revoke_standing_approval', ?) ON CONFLICT(identity) DO NOTHING").bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        if inserted {
            let updated = sqlx::query("UPDATE standing_approvals SET revoked_at=unixepoch() WHERE id=? AND revoked_at IS NULL").bind(id).execute(&mut *tx).await?.rows_affected();
            if updated != 1 {
                return Err(AppError::InvalidRequest);
            }
            sqlx::query("UPDATE submission_keys SET record_id=? WHERE identity=?")
                .bind(id)
                .bind(&identity)
                .execute(&mut *tx)
                .await?;
        } else {
            Self::retry_id(&mut tx, &identity, "revoke_standing_approval", &payload).await?;
        }
        tx.commit().await?;
        Ok(json!({"id":id,"outcome":"standing_approval_revoked"}))
    }

    pub(super) async fn check_standing_approval(
        &self,
        participant: String,
        action_class: String,
    ) -> Result<Value> {
        if !valid_scope(&participant, &action_class) {
            return Err(AppError::InvalidRequest);
        }
        let row: Option<(i64, String)> = sqlx::query_as("SELECT id,report_back FROM standing_approvals WHERE participant=? AND action_class=? AND revoked_at IS NULL").bind(&participant).bind(&action_class).fetch_optional(&self.pool).await?;
        Ok(match row {
            Some((id, report_back)) => {
                json!({"outcome":"standing_approval","approval_id":id,"participant":participant,"action_class":action_class,"report_back":report_back})
            }
            None => json!({"outcome":"no_standing_approval"}),
        })
    }

    pub(super) async fn standing_approvals_page(&self, offset: usize) -> Result<Value> {
        let offset_i64 = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let mut rows = sqlx::query_as::<_, (i64,String,String,String,String,i64,Option<i64>)>("SELECT id,identity,participant,action_class,report_back,granted_at,revoked_at FROM standing_approvals ORDER BY id LIMIT -1 OFFSET ?").bind(offset_i64).fetch(&self.pool);
        let mut page = PageBuilder::new(offset);
        let mut count = 0;
        while let Some((
            id,
            identity,
            participant,
            action_class,
            report_back,
            granted_at,
            revoked_at,
        )) = rows.try_next().await?
        {
            if count == 100 || !page.push(json!({"id":id,"identity":identity,"participant":participant,"action_class":action_class,"report_back":report_back,"granted_at":granted_at,"revoked_at":revoked_at}))? { return Ok(page.finish("approvals", true)); }
            count += 1;
        }
        Ok(page.finish("approvals", false))
    }
}
