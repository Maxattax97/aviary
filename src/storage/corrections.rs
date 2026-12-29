//! Durable, explicitly linked corrections to decision answers.

use super::{PageBuilder, Storage};
use crate::{
    error::{AppError, Result},
    protocol::DecisionRequest,
};
use futures_util::TryStreamExt;
use serde_json::{json, Value};

type CorrectionRow = (i64, String, i64, String, String, i64, Option<i64>, String);

fn correction_value(row: CorrectionRow) -> Result<Value> {
    let (id, identity, decision_id, recipient, text, created_at, acknowledged_at, original) = row;
    Ok(
        json!({"id":id,"identity":identity,"decision_id":decision_id,"recipient":recipient,
        "text":text,"created_at":created_at,"acknowledged_at":acknowledged_at,
        "original_answer":serde_json::from_str::<Value>(&original)?}),
    )
}

impl Storage {
    pub(super) async fn submit_correction(
        &self,
        identity: String,
        decision_id: i64,
        text: String,
    ) -> Result<Value> {
        if identity.trim().is_empty()
            || identity.len() > 256
            || decision_id <= 0
            || text.trim().is_empty()
        {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(&json!({"decision_id":decision_id,"text":text}))?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity,kind,payload) VALUES (?, 'decision_correction', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        let id = if inserted {
            let row: Option<(String, Option<String>)> =
                sqlx::query_as("SELECT payload,answer FROM requests WHERE id=?")
                    .bind(decision_id)
                    .fetch_optional(&mut *tx)
                    .await?;
            let (request, answer) = row.ok_or(AppError::RequestNotFound)?;
            let answer = answer.ok_or(AppError::InvalidRequest)?;
            let answer: Value = serde_json::from_str(&answer)?;
            if answer.get("type").and_then(Value::as_str) == Some("superseded") {
                return Err(AppError::InvalidRequest);
            }
            let request: DecisionRequest = serde_json::from_str(&request)?;
            let id = sqlx::query("INSERT INTO decision_corrections(identity,decision_id,recipient,text) VALUES (?,?,?,?)")
                .bind(&identity).bind(decision_id).bind(&request.agent).bind(&text).execute(&mut *tx).await?.last_insert_rowid();
            sqlx::query("UPDATE submission_keys SET record_id=? WHERE identity=?")
                .bind(id)
                .bind(&identity)
                .execute(&mut *tx)
                .await?;
            id
        } else {
            Self::retry_id(&mut tx, &identity, "decision_correction", &payload).await?
        };
        tx.commit().await?;
        Ok(json!({"id":id,"decision_id":decision_id}))
    }

    pub(super) async fn get_correction(&self, id: i64) -> Result<Value> {
        if id <= 0 {
            return Err(AppError::InvalidRequest);
        }
        let row: Option<CorrectionRow> = sqlx::query_as("SELECT c.id,c.identity,c.decision_id,c.recipient,c.text,c.created_at,c.acknowledged_at,r.answer FROM decision_corrections c JOIN requests r ON r.id=c.decision_id WHERE c.id=?")
            .bind(id).fetch_optional(&self.pool).await?;
        correction_value(row.ok_or(AppError::RequestNotFound)?)
    }

    pub(super) async fn corrections_page(&self, recipient: String, after: i64) -> Result<Value> {
        if recipient.is_empty() || after < 0 {
            return Err(AppError::InvalidRequest);
        }
        let mut page = PageBuilder::new(0);
        let mut last = after;
        let mut more = false;
        let mut rows = sqlx::query_as::<_, CorrectionRow>("SELECT c.id,c.identity,c.decision_id,c.recipient,c.text,c.created_at,c.acknowledged_at,r.answer FROM decision_corrections c JOIN requests r ON r.id=c.decision_id WHERE c.recipient=? AND c.id>? ORDER BY c.id")
            .bind(recipient).bind(after).fetch(&self.pool);
        while let Some(row) = rows.try_next().await? {
            let id = row.0;
            if !page.push(correction_value(row)?)? {
                more = true;
                break;
            }
            last = id;
        }
        let mut result = page.finish("corrections", false);
        let object = result.as_object_mut().ok_or(AppError::InvalidFrame)?;
        object.remove("next_offset");
        object.insert(
            "next_after".into(),
            json!(if more { Some(last) } else { None }),
        );
        Ok(result)
    }

    pub(super) async fn decision_corrections_page(
        &self,
        decision_id: i64,
        offset: usize,
    ) -> Result<Value> {
        if decision_id <= 0 {
            return Err(AppError::InvalidRequest);
        }
        let mut tx = self.pool.begin().await?;
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM requests WHERE id=?)")
            .bind(decision_id)
            .fetch_one(&mut *tx)
            .await?;
        if !exists {
            return Err(AppError::RequestNotFound);
        }
        let mut page = PageBuilder::new(offset);
        let mut more = false;
        if let Ok(offset) = i64::try_from(offset) {
            let mut rows = sqlx::query_as::<_, CorrectionRow>("SELECT c.id,c.identity,c.decision_id,c.recipient,c.text,c.created_at,c.acknowledged_at,r.answer FROM decision_corrections c JOIN requests r ON r.id=c.decision_id WHERE c.decision_id=? ORDER BY c.id LIMIT -1 OFFSET ?")
                .bind(decision_id).bind(offset).fetch(&mut *tx);
            while let Some(row) = rows.try_next().await? {
                if !page.push(correction_value(row)?)? {
                    more = true;
                    break;
                }
            }
        }
        tx.commit().await?;
        let mut result = page.finish("corrections", more);
        result
            .as_object_mut()
            .ok_or(AppError::InvalidFrame)?
            .insert("decision_id".into(), json!(decision_id));
        Ok(result)
    }

    pub(super) async fn acknowledge_correction(
        &self,
        identity: String,
        id: i64,
        participant: String,
    ) -> Result<Value> {
        let mut tx = self.pool.begin().await?;
        let receipt = Self::record_correction_ack(&mut tx, identity, id, participant).await?;
        tx.commit().await?;
        Ok(receipt)
    }

    pub(super) async fn record_correction_ack(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        identity: String,
        id: i64,
        participant: String,
    ) -> Result<Value> {
        if identity.trim().is_empty() || identity.len() > 256 || id <= 0 || participant.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(&json!({"id":id,"participant":participant}))?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity,kind,payload) VALUES (?, 'correction_ack', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&identity).bind(&payload).execute(&mut **tx).await?.rows_affected() == 1;
        let acknowledged_at: i64 = if inserted {
            let acknowledged: Option<i64> = sqlx::query_scalar("UPDATE decision_corrections SET acknowledged_at=COALESCE(acknowledged_at,unixepoch()) WHERE id=? AND recipient=? RETURNING acknowledged_at")
                .bind(id).bind(&participant).fetch_optional(&mut **tx).await?;
            let acknowledged = acknowledged.ok_or(AppError::RequestNotFound)?;
            sqlx::query("UPDATE submission_keys SET record_id=? WHERE identity=?")
                .bind(id)
                .bind(&identity)
                .execute(&mut **tx)
                .await?;
            acknowledged
        } else {
            Self::retry_id(tx, &identity, "correction_ack", &payload).await?;
            sqlx::query_scalar(
                "SELECT acknowledged_at FROM decision_corrections WHERE id=? AND recipient=?",
            )
            .bind(id)
            .bind(&participant)
            .fetch_one(&mut **tx)
            .await?
        };
        Ok(json!({"id":id,"acknowledged_at":acknowledged_at}))
    }
}
