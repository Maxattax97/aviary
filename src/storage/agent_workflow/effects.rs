//! Durable cancellation and one-time admission for external effects.
use super::{Batch, Item};
use crate::{
    error::{AppError, Result},
    protocol::{AgentEffectDisposition, AgentEffectTarget},
};
use futures_util::TryStreamExt;
use serde_json::{json, Value};
use sqlx::SqliteConnection;

pub(super) struct Target<'a> {
    pub participant: &'a str,
    pub kind: AgentEffectTarget,
    pub id: i64,
}

fn kind_name(kind: AgentEffectTarget) -> &'static str {
    match kind {
        AgentEffectTarget::Decision => "decision",
        AgentEffectTarget::Reply => "reply",
        AgentEffectTarget::Message => "message",
    }
}

async fn ensure_target(tx: &mut SqliteConnection, target: &Target<'_>) -> Result<()> {
    let exists: bool = if target.kind == AgentEffectTarget::Message {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM message_recipients WHERE participant=? AND message_id=?)",
        )
        .bind(target.participant)
        .bind(target.id)
        .fetch_one(tx)
        .await?
    } else {
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM agent_workflow_tracks WHERE participant=? AND kind=? AND record_id=?)")
            .bind(target.participant).bind(kind_name(target.kind)).bind(target.id).fetch_one(tx).await?
    };
    if !exists {
        return Err(AppError::RequestNotFound);
    }
    Ok(())
}

pub(super) async fn status(tx: &mut SqliteConnection, target: &Target<'_>) -> Result<Value> {
    ensure_target(tx, target).await?;
    let cancellation = cancellation(tx, target).await?;
    let saved = existing_effect(tx, target).await?;
    let state = match &saved {
        Some((_, disposition, _)) => disposition.as_deref().unwrap_or("uncertain"),
        None if cancellation.is_some() => "canceled",
        None => "unstarted",
    };
    Ok(json!({"state":state,"target":target.kind,"id":target.id,
        "cancellation":cancellation,"effect":saved.as_ref().map(|(id,_,_)|id),
        "detail":saved.as_ref().and_then(|(_,_,detail)|detail.as_deref())}))
}

pub(super) async fn cancel(
    tx: &mut SqliteConnection,
    target: &Target<'_>,
    reason: &str,
) -> Result<Value> {
    if reason.trim().is_empty() || reason.len() > 4_096 {
        return Err(AppError::InvalidRequest);
    }
    ensure_target(tx, target).await?;
    sqlx::query(
        "INSERT INTO agent_workflow_cancellations(participant,kind,record_id,reason)
        VALUES (?,?,?,?) ON CONFLICT(participant,kind,record_id) DO NOTHING",
    )
    .bind(target.participant)
    .bind(kind_name(target.kind))
    .bind(target.id)
    .bind(reason)
    .execute(&mut *tx)
    .await?;
    let saved = cancellation(tx, target)
        .await?
        .ok_or(AppError::InvalidFrame)?;
    if reason != saved {
        return Err(AppError::IdentityConflict);
    }
    Ok(json!({"state":"canceled","target":target.kind,"id":target.id,"reason":saved}))
}

async fn cancellation(tx: &mut SqliteConnection, target: &Target<'_>) -> Result<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT reason FROM agent_workflow_cancellations
         WHERE participant=? AND kind=? AND record_id=?",
    )
    .bind(target.participant)
    .bind(kind_name(target.kind))
    .bind(target.id)
    .fetch_optional(tx)
    .await?)
}

async fn existing_effect(
    tx: &mut SqliteConnection,
    target: &Target<'_>,
) -> Result<Option<(String, Option<String>, Option<String>)>> {
    Ok(sqlx::query_as(
        "SELECT effect,disposition,detail FROM agent_workflow_effects
         WHERE participant=? AND kind=? AND record_id=?",
    )
    .bind(target.participant)
    .bind(kind_name(target.kind))
    .bind(target.id)
    .fetch_optional(tx)
    .await?)
}

pub(super) async fn start(
    tx: &mut SqliteConnection,
    target: &Target<'_>,
    batch: i64,
    cursor: i64,
    effect: &str,
    reviewed_through: Option<i64>,
) -> Result<Value> {
    if batch <= 0 || target.id <= 0 || effect.trim().is_empty() || effect.len() > 256 {
        return Err(AppError::InvalidRequest);
    }
    if let Some((existing, disposition, detail)) = existing_effect(tx, target).await? {
        if effect != existing {
            return Err(AppError::IdentityConflict);
        }
        // Losing the response to the first start makes execution uncertain.
        // Neither an identical retry nor a later cancellation admits execution.
        return Ok(
            json!({"state":disposition.as_deref().unwrap_or("uncertain"),
            "effect":effect,"detail":detail,"cancellation":cancellation(tx, target).await?}),
        );
    }
    if let Some(reason) = cancellation(tx, target).await? {
        return Ok(json!({"state":"canceled","reason":reason}));
    }
    let saved: Option<String> = sqlx::query_scalar(
        "SELECT items FROM agent_workflow_batches WHERE participant=? AND id=? AND items IS NOT NULL",
    )
    .bind(target.participant)
    .bind(batch)
    .fetch_optional(&mut *tx)
    .await?;
    let batch_items: Vec<Item> = serde_json::from_str(&saved.ok_or(AppError::RequestNotFound)?)?;
    let item = batch_items
        .iter()
        .find(|item| item.dispatch_target() == Some((target.kind, target.id)))
        .ok_or(AppError::InvalidRequest)?;
    // Acknowledging a correction does not revive the original authorization.
    // Check inside the same write transaction as effect admission.
    if let Item::DecisionAnswered { decision_id, .. } = item {
        let correction: Option<i64> = sqlx::query_scalar(
            "SELECT max(c.id) FROM decision_corrections c
             JOIN agent_workflow_v2 v ON v.participant=? WHERE c.decision_id=?",
        )
        .bind(target.participant)
        .bind(decision_id)
        .fetch_one(&mut *tx)
        .await?;
        if let Some(id) = correction {
            return Ok(json!({"state":"corrected","correction_id":id}));
        }
    }
    let underlying_message = match item {
        Item::Message { id, .. } => Some(*id),
        Item::Reply { response_id, .. } => Some(*response_id),
        _ => None,
    };
    if let Some(id) = underlying_message {
        // A reply registered after ordinary inbox handling describes the same
        // message. Check its receipt even if it has no new inbox position.
        let handled: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM message_recipient_state WHERE participant=? AND message_id=? AND state=2)",
        ).bind(target.participant).bind(id).fetch_one(&mut *tx).await?;
        let linked_reason: Option<String> = sqlx::query_scalar(
            "SELECT c.reason FROM agent_workflow_cancellations c
             WHERE c.participant=?1 AND (
                (c.kind='message' AND c.record_id=?2)
                OR (c.kind='reply' AND c.record_id=(
                    SELECT request_id FROM message_responses WHERE response_id=?2
                ))
             ) ORDER BY c.kind LIMIT 1",
        )
        .bind(target.participant)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(reason) = linked_reason {
            return Ok(json!({"state":"canceled","reason":reason}));
        }
        if handled {
            return Ok(json!({"state":"handled"}));
        }
    }
    // The caller reviews the whole reserved batch. It may separately attest
    // a bounded drain through a later inbox ID, without marking those messages
    // handled before their effects. A subsequent arrival invalidates the fence.
    let reviewed = reviewed_through.unwrap_or(cursor);
    if reviewed < cursor {
        return Err(AppError::InvalidRequest);
    }
    if reviewed > cursor {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM message_recipients WHERE participant=? AND message_id=?)",
        )
        .bind(target.participant)
        .bind(reviewed)
        .fetch_one(&mut *tx)
        .await?;
        if !exists {
            return Err(AppError::InvalidRequest);
        }
    }
    let batch_inbox_ids: Vec<i64> = batch_items.iter().filter_map(Item::inbox_id).collect();
    let unhandled: bool = sqlx::query_scalar(
        "SELECT EXISTS(
             SELECT 1 FROM message_recipients r
             LEFT JOIN message_recipient_state s ON s.participant=r.participant AND s.message_id=r.message_id
             WHERE r.participant=?1 AND r.message_id>?2 AND coalesce(s.state,0)!=2
               AND NOT EXISTS(SELECT 1 FROM json_each(?3) i WHERE i.value=r.message_id)
         )",
    )
    .bind(target.participant)
    .bind(reviewed)
    .bind(serde_json::to_string(&batch_inbox_ids)?)
    .fetch_one(&mut *tx)
    .await?;
    if unhandled {
        return Ok(json!({"state":"inbox_pending"}));
    }
    let inserted = sqlx::query(
        "INSERT INTO agent_workflow_effects(participant,kind,record_id,effect)
        VALUES (?,?,?,?) ON CONFLICT DO NOTHING",
    )
    .bind(target.participant)
    .bind(kind_name(target.kind))
    .bind(target.id)
    .bind(effect)
    .execute(tx)
    .await?
    .rows_affected();
    if inserted != 1 {
        return Err(AppError::IdentityConflict);
    }
    Ok(json!({"state":"started","effect":effect}))
}

pub(super) async fn finish(
    tx: &mut SqliteConnection,
    target: &Target<'_>,
    effect: &str,
    disposition: AgentEffectDisposition,
    detail: &str,
) -> Result<Value> {
    if detail.trim().is_empty() || detail.len() > 4_096 {
        return Err(AppError::InvalidRequest);
    }
    let state = match disposition {
        AgentEffectDisposition::Completed => "completed",
        AgentEffectDisposition::Held => "held",
    };
    let (existing, saved, saved_detail) = existing_effect(tx, target)
        .await?
        .ok_or(AppError::RequestNotFound)?;
    if existing != effect
        || saved
            .as_ref()
            .is_some_and(|value| value != state || saved_detail.as_deref() != Some(detail))
    {
        return Err(AppError::IdentityConflict);
    }
    if saved.is_none() {
        sqlx::query(
            "UPDATE agent_workflow_effects SET disposition=?,detail=?
             WHERE participant=? AND kind=? AND record_id=?",
        )
        .bind(state)
        .bind(detail)
        .bind(target.participant)
        .bind(kind_name(target.kind))
        .bind(target.id)
        .execute(tx)
        .await?;
    }
    Ok(json!({"state":state,"effect":effect,"detail":detail}))
}

pub(super) async fn ensure_settled(
    tx: &mut SqliteConnection,
    participant: &str,
    item: &Item,
) -> Result<()> {
    if let Some((kind, id)) = item.dispatch_target() {
        let target = Target {
            participant,
            kind,
            id,
        };
        if existing_effect(tx, &target)
            .await?
            .is_some_and(|(_, state, _)| state.is_none())
        {
            return Err(AppError::Task(
                "reconcile the uncertain effect before acknowledging the batch".into(),
            ));
        }
    }
    Ok(())
}

pub(super) async fn cancellations(
    tx: &mut SqliteConnection,
    participant: &str,
    items: &[Item],
) -> Result<Vec<Value>> {
    let mut canceled = Vec::new();
    for item in items {
        if let Some((kind, id)) = item.track_target() {
            let target = Target {
                participant,
                kind,
                id,
            };
            if let Some(reason) = cancellation(tx, &target).await? {
                canceled.push(json!({"target":kind,"id":id,"reason":reason}));
            }
        }
    }
    Ok(canceled)
}

pub(super) async fn drain(
    tx: &mut SqliteConnection,
    participant: &str,
    cursor: i64,
    after: Option<i64>,
) -> Result<Value> {
    let after = after.unwrap_or(cursor);
    if after < cursor {
        return Err(AppError::InvalidRequest);
    }
    let mut through = after;
    let mut batch = Batch::default();
    let mut rows = sqlx::query_as::<_, (i64, String)>(
        "SELECT r.message_id,m.payload FROM message_recipients r JOIN messages m ON m.id=r.message_id
         LEFT JOIN message_recipient_state s ON s.participant=r.participant AND s.message_id=r.message_id
         WHERE r.participant=? AND r.message_id>? AND coalesce(s.state,0)!=2
         ORDER BY r.message_id LIMIT 26",
    )
    .bind(participant)
    .bind(after)
    .fetch(tx);
    let mut more = false;
    while let Some((id, payload)) = rows.try_next().await? {
        if !batch.push(Item::Message {
            id,
            message: serde_json::from_str(&payload)?,
        })? {
            more = true;
            break;
        }
        through = id;
    }
    Ok(json!({"items":batch.items,"more":more,"cursor":cursor,"through":through}))
}
