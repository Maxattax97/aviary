//! Store-bound durable inbox reservation and tracked outcomes.
mod effects;
mod tracks;
use super::Storage;
use crate::{
    error::{AppError, Result},
    protocol::{AgentEffectTarget, AgentWorkflowAction},
};
use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Sqlite, SqliteConnection, Transaction};

const BATCH_ITEMS: usize = 25;
const BATCH_BYTES: usize = 900 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Item {
    Correction {
        id: i64,
        decision_id: i64,
        recipient: String,
        text: String,
    },
    Message {
        id: i64,
        message: Value,
    },
    DecisionDeferred {
        decision_id: i64,
        requester: String,
        event_id: i64,
    },
    DecisionAnswered {
        decision_id: i64,
        requester: String,
        answer: Value,
    },
    DecisionSuperseded {
        decision_id: i64,
        requester: String,
        message_id: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        inbox_id: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        message: Option<Value>,
    },
    Reply {
        request_id: i64,
        requester: String,
        response_id: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        inbox_id: Option<i64>,
        message: Value,
    },
}

impl Item {
    fn track_target(&self) -> Option<(AgentEffectTarget, i64)> {
        match self {
            Self::Correction { .. } => None,
            Self::Message { id, .. } => Some((AgentEffectTarget::Message, *id)),
            Self::DecisionDeferred { decision_id, .. }
            | Self::DecisionAnswered { decision_id, .. }
            | Self::DecisionSuperseded { decision_id, .. } => {
                Some((AgentEffectTarget::Decision, *decision_id))
            }
            Self::Reply { request_id, .. } => Some((AgentEffectTarget::Reply, *request_id)),
        }
    }

    fn dispatch_target(&self) -> Option<(AgentEffectTarget, i64)> {
        match self {
            Self::DecisionAnswered { .. } | Self::Reply { .. } | Self::Message { .. } => {
                self.track_target()
            }
            _ => None,
        }
    }

    fn inbox_id(&self) -> Option<i64> {
        match self {
            Self::Message { id, .. } => Some(*id),
            Self::DecisionSuperseded { inbox_id, .. } | Self::Reply { inbox_id, .. } => *inbox_id,
            Self::Correction { .. }
            | Self::DecisionDeferred { .. }
            | Self::DecisionAnswered { .. } => None,
        }
    }
}

#[derive(Default)]
struct Batch {
    items: Vec<Item>,
    bytes: usize,
}

impl Batch {
    fn push(&mut self, item: Item) -> Result<bool> {
        let size = serde_json::to_vec(&item)?.len();
        if !self.items.is_empty()
            && (self.items.len() >= BATCH_ITEMS || self.bytes + size > BATCH_BYTES)
        {
            return Ok(false);
        }
        self.bytes += size;
        self.items.push(item);
        Ok(true)
    }
}

impl Storage {
    pub(super) async fn migrate_agent_effects(tx: &mut Transaction<'_, Sqlite>) -> Result<()> {
        for sql in [
            "CREATE TABLE IF NOT EXISTS agent_workflow_cancellations (
                participant TEXT NOT NULL, kind TEXT NOT NULL, record_id INTEGER NOT NULL,
                reason TEXT NOT NULL, PRIMARY KEY(participant,kind,record_id),
                FOREIGN KEY(participant) REFERENCES agent_workflow_streams(participant))",
            "CREATE TABLE IF NOT EXISTS agent_workflow_effects (
                participant TEXT NOT NULL, kind TEXT NOT NULL, record_id INTEGER NOT NULL,
                effect TEXT NOT NULL, disposition TEXT CHECK(disposition IN ('completed','held')),
                detail TEXT, PRIMARY KEY(participant,kind,record_id), UNIQUE(participant,effect),
                FOREIGN KEY(participant) REFERENCES agent_workflow_streams(participant))",
        ] {
            sqlx::query(sql).execute(&mut **tx).await?;
        }
        Ok(())
    }

    pub(super) async fn migrate_agent_tracks(tx: &mut Transaction<'_, Sqlite>) -> Result<()> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS agent_workflow_tracks (
                participant TEXT NOT NULL REFERENCES agent_workflow_streams(participant),
                kind TEXT NOT NULL CHECK(kind IN ('decision','reply')),
                record_id INTEGER NOT NULL CHECK(record_id > 0),
                requester TEXT NOT NULL,
                deferred_through INTEGER NOT NULL DEFAULT 0 CHECK(deferred_through >= 0),
                terminal INTEGER NOT NULL DEFAULT 0 CHECK(terminal IN (0,1)),
                PRIMARY KEY(participant,kind,record_id)
            )",
        )
        .execute(&mut **tx)
        .await?;
        sqlx::query(
            "CREATE INDEX IF NOT EXISTS agent_workflow_deferrals ON decision_events(request_id,id)",
        )
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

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
        Ok(json!({"store":id,"workflow_version":2}))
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
                | AgentWorkflowAction::ReserveV2
                | AgentWorkflowAction::AckCorrection { .. }
                | AgentWorkflowAction::DisableCorrections
                | AgentWorkflowAction::Track { .. }
                | AgentWorkflowAction::Cancel { .. }
                | AgentWorkflowAction::StartEffect { .. }
                | AgentWorkflowAction::FinishEffect { .. }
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
            let newest: i64 = sqlx::query_scalar("SELECT coalesce(max(id),0) FROM messages")
                .fetch_one(&mut *tx)
                .await?;
            if !(0..=newest).contains(&after) {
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

        let v2: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM agent_workflow_v2 WHERE participant=?)",
        )
        .bind(participant)
        .fetch_one(&mut *tx)
        .await?;
        if v2
            && matches!(
                action,
                AgentWorkflowAction::Reserve | AgentWorkflowAction::Pending
            )
        {
            return Err(AppError::Task("stream requires --corrections".into()));
        }
        let show_mode = v2
            && matches!(
                action,
                AgentWorkflowAction::Status | AgentWorkflowAction::Init { .. }
            );
        let mut result = match action {
            AgentWorkflowAction::Init { after } if initial != after => {
                return Err(AppError::IdentityConflict);
            }
            AgentWorkflowAction::Init { .. } | AgentWorkflowAction::Status => {
                let pending = pending(&mut tx, participant).await?;
                json!({"state": if pending.is_some() {"pending"} else {"idle"},
                    "cursor": cursor, "batch": pending.map(|(batch, _, _)| batch)})
            }
            AgentWorkflowAction::AckCorrection { batch, id } => {
                let recipient: String = sqlx::query_scalar(
                    "SELECT json_extract(j.value,'$.recipient')
                     FROM agent_workflow_batches b, json_each(b.items) j
                     WHERE b.participant=? AND b.id=? AND json_extract(j.value,'$.kind')='correction'
                       AND json_extract(j.value,'$.id')=?"
                ).bind(participant).bind(batch).bind(id).fetch_optional(&mut *tx).await?
                    .ok_or(AppError::RequestNotFound)?;
                Self::record_correction_ack(
                    &mut tx,
                    format!("workflow-{store}-correction-{id}"),
                    id,
                    recipient,
                )
                .await?
            }
            AgentWorkflowAction::DisableCorrections => {
                if pending(&mut tx, participant).await?.is_some() {
                    return Err(AppError::Task(
                        "reconcile pending batch before rollback".into(),
                    ));
                }
                sqlx::query("DELETE FROM agent_workflow_v2 WHERE participant=?")
                    .bind(participant)
                    .execute(&mut *tx)
                    .await?;
                json!({"state":"legacy","cursor":cursor})
            }
            AgentWorkflowAction::Pending | AgentWorkflowAction::PendingV2 => {
                if let Some((batch, through, payload)) = pending(&mut tx, participant).await? {
                    let items: Vec<Item> = serde_json::from_str(&payload)?;
                    batch_result(
                        &mut tx,
                        participant,
                        "replay",
                        batch,
                        cursor,
                        through,
                        &items,
                    )
                    .await?
                } else {
                    json!({"state":"idle","cursor":cursor})
                }
            }
            AgentWorkflowAction::Reserve => reserve(&mut tx, participant, cursor, false).await?,
            AgentWorkflowAction::ReserveV2 => {
                if !v2 {
                    sqlx::query("INSERT INTO agent_workflow_v2(participant) VALUES (?)")
                        .bind(participant)
                        .execute(&mut *tx)
                        .await?;
                }
                reserve(&mut tx, participant, cursor, true).await?
            }
            AgentWorkflowAction::Track { target, id } => {
                tracks::track(&mut tx, participant, target, id).await?
            }
            AgentWorkflowAction::Tracks { offset } => {
                tracks::list(&mut tx, participant, offset).await?
            }
            AgentWorkflowAction::Drain { after } => {
                effects::drain(&mut tx, participant, cursor, after).await?
            }
            AgentWorkflowAction::EffectStatus { target, id } => {
                effects::status(
                    &mut tx,
                    &effects::Target {
                        participant,
                        kind: target,
                        id,
                    },
                )
                .await?
            }
            AgentWorkflowAction::Cancel { target, id, reason } => {
                effects::cancel(
                    &mut tx,
                    &effects::Target {
                        participant,
                        kind: target,
                        id,
                    },
                    &reason,
                )
                .await?
            }
            AgentWorkflowAction::StartEffect {
                batch,
                target,
                id,
                effect,
                reviewed_through,
            } => {
                effects::start(
                    &mut tx,
                    &effects::Target {
                        participant,
                        kind: target,
                        id,
                    },
                    batch,
                    cursor,
                    &effect,
                    reviewed_through,
                )
                .await?
            }
            AgentWorkflowAction::FinishEffect {
                target,
                id,
                effect,
                disposition,
                detail,
            } => {
                effects::finish(
                    &mut tx,
                    &effects::Target {
                        participant,
                        kind: target,
                        id,
                    },
                    &effect,
                    disposition,
                    &detail,
                )
                .await?
            }
            AgentWorkflowAction::Ack { batch } => {
                acknowledge(&mut tx, participant, cursor, batch).await?
            }
        };
        let fields = result.as_object_mut().ok_or(AppError::InvalidFrame)?;
        if show_mode {
            fields.insert("corrections".into(), json!(true));
        }
        fields.insert("participant".into(), json!(participant));
        fields.insert("store".into(), json!(store));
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

async fn reserve(
    tx: &mut SqliteConnection,
    participant: &str,
    cursor: i64,
    fair: bool,
) -> Result<Value> {
    if let Some((batch, _, _)) = pending(tx, participant).await? {
        return Ok(json!({"state":"pending","batch":batch,"cursor":cursor}));
    }
    let mut contents = Batch::default();
    let mut through = cursor;
    if fair {
        // Generation advances only on a durable reservation. Even a full-size
        // record cannot monopolize the other three lanes across restarts.
        let generation: i64 =
            sqlx::query_scalar("SELECT generation FROM agent_workflow_streams WHERE participant=?")
                .bind(participant)
                .fetch_one(&mut *tx)
                .await?;
        for offset in 0..4 {
            match (generation % 4 + offset) % 4 {
                0 => through = fill_inbox(tx, participant, cursor, &mut contents).await?,
                1 => tracks::fill_decisions(tx, participant, Some(cursor), &mut contents).await?,
                2 => tracks::fill_replies(tx, participant, Some(cursor), &mut contents).await?,
                _ => fill_corrections(tx, participant, &mut contents).await?,
            }
            if !contents.items.is_empty() {
                break;
            }
        }
    } else {
        through = fill_inbox(tx, participant, cursor, &mut contents).await?;
        if contents.items.is_empty() {
            tracks::fill_decisions(tx, participant, None, &mut contents).await?;
            tracks::fill_replies(tx, participant, None, &mut contents).await?;
        }
    }
    let items = contents.items;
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
    .execute(&mut *tx)
    .await?;
    batch_result(tx, participant, "new", batch, cursor, through, &items).await
}

async fn batch_result(
    tx: &mut SqliteConnection,
    participant: &str,
    state: &str,
    batch: i64,
    cursor: i64,
    through: i64,
    items: &[Item],
) -> Result<Value> {
    let mut result =
        json!({"state":state,"batch":batch,"cursor":cursor,"through":through,"items":items});
    let cancellations = effects::cancellations(tx, participant, items).await?;
    if !cancellations.is_empty() {
        result
            .as_object_mut()
            .ok_or(AppError::InvalidFrame)?
            .insert("cancellations".into(), json!(cancellations));
    }
    Ok(result)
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
        let items: Vec<Item> = serde_json::from_str(&items)?;
        let inbox_ids: Vec<i64> = items.iter().filter_map(Item::inbox_id).collect();
        if items.is_empty()
            || through < cursor
            || inbox_ids.last().copied().unwrap_or(cursor) != through
        {
            return Err(AppError::InvalidFrame);
        }
        let unfinished: bool = sqlx::query_scalar(
            "SELECT EXISTS(
                 SELECT 1 FROM json_each(?2) item
                 LEFT JOIN message_recipient_state s
                   ON s.message_id=item.value AND s.participant=?1
                 WHERE coalesce(s.state,0) != 2
             )",
        )
        .bind(participant)
        .bind(serde_json::to_string(&inbox_ids)?)
        .fetch_one(&mut *tx)
        .await?;
        if unfinished {
            return Err(AppError::Task(
                "record handling for every message before acknowledging the batch".into(),
            ));
        }
        for item in &items {
            effects::ensure_settled(tx, participant, item).await?;
            tracks::acknowledge(tx, participant, item).await?;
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

async fn fill_inbox(
    tx: &mut SqliteConnection,
    participant: &str,
    cursor: i64,
    contents: &mut Batch,
) -> Result<i64> {
    let mut through = cursor;
    {
        let mut rows = sqlx::query_as::<
            _,
            (
                i64,
                String,
                Option<i64>,
                Option<String>,
                Option<i64>,
                Option<String>,
            ),
        >(
            "SELECT m.id,m.payload,rt.record_id,rt.requester,dt.record_id,dt.requester
             FROM message_recipients r JOIN messages m ON m.id=r.message_id
             LEFT JOIN message_responses mr ON mr.response_id=m.id
             LEFT JOIN agent_workflow_tracks rt ON rt.participant=r.participant
               AND rt.kind='reply' AND rt.record_id=mr.request_id AND rt.terminal=0
             LEFT JOIN message_followups f ON f.message_id=m.id AND f.source_kind='decision'
             LEFT JOIN requests d ON d.id=f.source_id
               AND json_extract(d.answer,'$.type')='superseded'
               AND json_extract(d.answer,'$.message_id')=m.id
             LEFT JOIN agent_workflow_tracks dt ON dt.participant=r.participant
               AND dt.kind='decision' AND dt.record_id=d.id AND dt.terminal=0
             LEFT JOIN message_recipient_state s ON s.participant=r.participant AND s.message_id=r.message_id
             WHERE r.participant=? AND r.message_id>? AND coalesce(s.state,0)!=2
             ORDER BY r.message_id LIMIT ?",
        )
        .bind(participant)
        .bind(cursor)
        .bind(BATCH_ITEMS as i64)
        .fetch(&mut *tx);
        while let Some((id, payload, reply_id, sender, decision_id, requester)) =
            rows.try_next().await?
        {
            let message: Value = serde_json::from_str(&payload)?;
            let item = match (reply_id.zip(sender), decision_id.zip(requester)) {
                (Some((request_id, requester)), None) => Item::Reply {
                    request_id,
                    requester,
                    response_id: id,
                    inbox_id: Some(id),
                    message,
                },
                (None, Some((decision_id, requester))) => Item::DecisionSuperseded {
                    decision_id,
                    requester,
                    message_id: id,
                    inbox_id: Some(id),
                    message: Some(message),
                },
                _ => Item::Message { id, message },
            };
            if !contents.push(item)? {
                break;
            }
            through = id;
        }
    }
    Ok(through)
}

async fn fill_corrections(
    tx: &mut SqliteConnection,
    participant: &str,
    contents: &mut Batch,
) -> Result<()> {
    // An acknowledged answer remains tracked for subsequent corrections.
    // Use the recipient receipt, never a global high-water mark: delegated
    // registration may arrive after newer corrections have been processed.
    let mut rows = sqlx::query_as::<_, (i64, i64, String, String)>(
        "SELECT c.id,c.decision_id,c.recipient,c.text FROM decision_corrections c
         WHERE c.acknowledged_at IS NULL AND (c.recipient=?1 OR EXISTS (
             SELECT 1 FROM agent_workflow_tracks t WHERE t.participant=?1
             AND t.kind='decision' AND t.record_id=c.decision_id))
         ORDER BY c.id LIMIT ?2",
    )
    .bind(participant)
    .bind(BATCH_ITEMS as i64)
    .fetch(tx);
    while let Some((id, decision_id, recipient, text)) = rows.try_next().await? {
        if !contents.push(Item::Correction {
            id,
            decision_id,
            recipient,
            text,
        })? {
            break;
        }
    }
    Ok(())
}
