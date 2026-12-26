//! Store-bound durable inbox reservation and acknowledgment.
use super::Storage;
use crate::{
    error::{AppError, Result},
    protocol::AgentWorkflowAction,
};
use futures_util::TryStreamExt;
use serde_json::{json, Value};
use sqlx::{Sqlite, SqliteConnection, Transaction};

const BATCH_ITEMS: usize = 25;
const BATCH_BYTES: usize = 900 * 1024;

impl Storage {
    pub(super) async fn migrate_agent_workflow(tx: &mut Transaction<'_, Sqlite>) -> Result<()> {
        // Historical downgrade fixtures may leave additive tables in place.
        for sql in [
            "CREATE TABLE IF NOT EXISTS agent_workflow_store (singleton INTEGER PRIMARY KEY CHECK(singleton = 1), id TEXT NOT NULL)",
            "INSERT OR IGNORE INTO agent_workflow_store VALUES (1, lower(hex(randomblob(16))))",
            "CREATE TABLE IF NOT EXISTS agent_workflow_streams (participant TEXT PRIMARY KEY, initial_cursor INTEGER NOT NULL CHECK(initial_cursor >= 0), cursor INTEGER NOT NULL CHECK(cursor >= initial_cursor), generation INTEGER NOT NULL DEFAULT 0)",
            "CREATE TABLE IF NOT EXISTS agent_workflow_batches (participant TEXT NOT NULL REFERENCES agent_workflow_streams(participant), id INTEGER NOT NULL, through_id INTEGER NOT NULL, items TEXT, PRIMARY KEY(participant, id))",
            "CREATE UNIQUE INDEX IF NOT EXISTS agent_workflow_one_pending ON agent_workflow_batches(participant) WHERE items IS NOT NULL",
        ] {
            sqlx::query(sql).execute(&mut **tx).await?;
        }
        Ok(())
    }

    pub(super) async fn agent_workflow_store(&self) -> Result<Value> {
        let id: String = sqlx::query_scalar("SELECT id FROM agent_workflow_store")
            .fetch_one(&self.pool)
            .await?;
        Ok(json!({"store":id}))
    }

    pub(super) async fn agent_workflow(
        &self,
        store: &str,
        participant: &str,
        action: AgentWorkflowAction,
    ) -> Result<Value> {
        if participant.trim().is_empty() || participant.len() > 256 || store.len() != 32 {
            return Err(AppError::InvalidRequest);
        }
        let writes = matches!(
            action,
            AgentWorkflowAction::Init { .. }
                | AgentWorkflowAction::Reserve
                | AgentWorkflowAction::Ack { .. }
        );
        let mut tx = if writes {
            self.pool.begin_with("BEGIN IMMEDIATE").await?
        } else {
            self.pool.begin().await?
        };
        let actual: String = sqlx::query_scalar("SELECT id FROM agent_workflow_store")
            .fetch_one(&mut *tx)
            .await?;
        if store != actual {
            return Err(AppError::Task("agent workflow store changed".into()));
        }
        if let AgentWorkflowAction::Init { after } = action {
            if after < 0 {
                return Err(AppError::InvalidRequest);
            }
            sqlx::query("INSERT INTO agent_workflow_streams(participant,initial_cursor,cursor) VALUES (?,?,?) ON CONFLICT(participant) DO NOTHING")
                .bind(participant).bind(after).bind(after).execute(&mut *tx).await?;
        }
        let (initial, cursor): (i64, i64) = sqlx::query_as(
            "SELECT initial_cursor,cursor FROM agent_workflow_streams WHERE participant=?",
        )
        .bind(participant)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::Task("agent workflow is not initialized".into()))?;

        let mut result = match action {
            AgentWorkflowAction::Init { after } if initial != after => {
                return Err(AppError::IdentityConflict);
            }
            AgentWorkflowAction::Init { .. } | AgentWorkflowAction::Status => {
                let pending = pending(&mut tx, participant).await?;
                json!({"state": if pending.is_some() {"pending"} else {"idle"},
                    "cursor": cursor, "batch": pending.map(|(batch, _, _)| batch)})
            }
            AgentWorkflowAction::Pending => {
                if let Some((batch, through, payload)) = pending(&mut tx, participant).await? {
                    let items: Value = serde_json::from_str(&payload)?;
                    json!({"state":"replay","batch":batch,"cursor":cursor,"through":through,"items":items})
                } else {
                    json!({"state":"idle","cursor":cursor})
                }
            }
            AgentWorkflowAction::Reserve => reserve(&mut tx, participant, cursor).await?,
            AgentWorkflowAction::Ack { batch } => {
                acknowledge(&mut tx, participant, cursor, batch).await?
            }
        };
        result["participant"] = json!(participant);
        result["store"] = json!(store);
        tx.commit().await?;
        Ok(result)
    }
}

async fn pending(
    tx: &mut SqliteConnection,
    participant: &str,
) -> Result<Option<(i64, i64, String)>> {
    Ok(sqlx::query_as(
        "SELECT id,through_id,items FROM agent_workflow_batches
         WHERE participant=? AND items IS NOT NULL",
    )
    .bind(participant)
    .fetch_optional(tx)
    .await?)
}

async fn reserve(tx: &mut SqliteConnection, participant: &str, cursor: i64) -> Result<Value> {
    if let Some((batch, _, _)) = pending(tx, participant).await? {
        return Ok(json!({"state":"pending","batch":batch,"cursor":cursor}));
    }
    let mut items = Vec::new();
    let mut through = cursor;
    let mut bytes = 0;
    {
        let mut rows = sqlx::query_as::<_, (i64, String)>(
            "SELECT m.id,m.payload FROM message_recipients r JOIN messages m ON m.id=r.message_id
             WHERE r.participant=? AND r.message_id>? ORDER BY r.message_id LIMIT ?",
        )
        .bind(participant)
        .bind(cursor)
        .bind(BATCH_ITEMS as i64)
        .fetch(&mut *tx);
        while let Some((id, payload)) = rows.try_next().await? {
            let message: Value = serde_json::from_str(&payload)?;
            let item = json!({"kind":"message","id":id,"message":message});
            let size = serde_json::to_vec(&item)?.len();
            if !items.is_empty() && bytes + size > BATCH_BYTES {
                break;
            }
            bytes += size;
            through = id;
            items.push(item);
        }
    }
    if items.is_empty() {
        return Ok(json!({"state":"idle","cursor":cursor}));
    }
    let batch: i64 = sqlx::query_scalar(
        "UPDATE agent_workflow_streams SET generation=generation+1 WHERE participant=? RETURNING generation",
    )
    .bind(participant)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO agent_workflow_batches(participant,id,through_id,items) VALUES (?,?,?,?)",
    )
    .bind(participant)
    .bind(batch)
    .bind(through)
    .bind(serde_json::to_string(&items)?)
    .execute(tx)
    .await?;
    Ok(json!({"state":"new","batch":batch,"cursor":cursor,"through":through,"items":items}))
}

async fn acknowledge(
    tx: &mut SqliteConnection,
    participant: &str,
    cursor: i64,
    batch: i64,
) -> Result<Value> {
    if batch <= 0 {
        return Err(AppError::InvalidRequest);
    }
    let (through, items): (i64, Option<String>) = sqlx::query_as(
        "SELECT through_id,items FROM agent_workflow_batches WHERE participant=? AND id=?",
    )
    .bind(participant)
    .bind(batch)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::RequestNotFound)?;
    if let Some(items) = items {
        if through <= cursor {
            return Err(AppError::InvalidFrame);
        }
        let unfinished: bool = sqlx::query_scalar(
            "SELECT EXISTS(
                 SELECT 1 FROM json_each(?2) item
                 LEFT JOIN message_recipient_state s
                   ON s.message_id=json_extract(item.value,'$.id') AND s.participant=?1
                 WHERE coalesce(s.state,0) != 2
             )",
        )
        .bind(participant)
        .bind(items)
        .fetch_one(&mut *tx)
        .await?;
        if unfinished {
            return Err(AppError::Task(
                "record handling for every message before acknowledging the batch".into(),
            ));
        }
        sqlx::query("UPDATE agent_workflow_streams SET cursor=? WHERE participant=?")
            .bind(through)
            .bind(participant)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE agent_workflow_batches SET items=NULL WHERE participant=? AND id=?")
            .bind(participant)
            .bind(batch)
            .execute(tx)
            .await?;
    }
    Ok(json!({"state":"acknowledged","batch":batch,"through":through}))
}
