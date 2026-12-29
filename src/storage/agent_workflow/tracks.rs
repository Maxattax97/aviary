use super::{Batch, Item, BATCH_ITEMS};
use crate::{
    error::{AppError, Result},
    protocol::AgentTrackKind,
};
use futures_util::TryStreamExt;
use serde_json::{json, Value};
use sqlx::SqliteConnection;

const TRACK_PAGE_ITEMS: usize = 100;

fn kind_name(kind: AgentTrackKind) -> &'static str {
    match kind {
        AgentTrackKind::Decision => "decision",
        AgentTrackKind::Reply => "reply",
    }
}

pub(super) async fn track(
    tx: &mut SqliteConnection,
    participant: &str,
    target: AgentTrackKind,
    id: i64,
) -> Result<Value> {
    if id <= 0 {
        return Err(AppError::InvalidRequest);
    }
    let requester: String = match target {
        AgentTrackKind::Decision => {
            sqlx::query_scalar("SELECT json_extract(payload,'$.agent') FROM requests WHERE id=?")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::RequestNotFound)?
        }
        AgentTrackKind::Reply => {
            let (requester, expects_reply): (String, bool) = sqlx::query_as(
                "SELECT json_extract(payload,'$.sender'), coalesce(json_extract(payload,'$.expects_reply'),0)
                 FROM messages WHERE id=?",
            )
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::RequestNotFound)?;
            if !expects_reply {
                return Err(AppError::InvalidRequest);
            }
            requester
        }
    };
    let kind = kind_name(target);
    sqlx::query("INSERT INTO agent_workflow_tracks(participant,kind,record_id,requester) VALUES (?,?,?,?) ON CONFLICT(participant,kind,record_id) DO NOTHING")
        .bind(participant).bind(kind).bind(id).bind(&requester).execute(tx).await?;
    Ok(json!({"state":"tracked","target":target,"id":id,"requester":requester}))
}

pub(super) async fn list(
    tx: &mut SqliteConnection,
    participant: &str,
    offset: usize,
) -> Result<Value> {
    let start = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
    type TrackRecord = (
        String,
        i64,
        String,
        i64,
        bool,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let mut rows: Vec<TrackRecord> = sqlx::query_as(
        "SELECT t.kind,t.record_id,t.requester,t.deferred_through,t.terminal,c.reason,e.effect,e.disposition,e.detail
         FROM agent_workflow_tracks t
         LEFT JOIN agent_workflow_cancellations c ON c.participant=t.participant AND c.kind=t.kind AND c.record_id=t.record_id
         LEFT JOIN agent_workflow_effects e ON e.participant=t.participant AND e.kind=t.kind AND e.record_id=t.record_id
         WHERE t.participant=? ORDER BY t.kind,t.record_id LIMIT ? OFFSET ?",
    )
    .bind(participant)
    .bind(TRACK_PAGE_ITEMS as i64 + 1)
    .bind(start)
    .fetch_all(tx)
    .await?;
    let next = (rows.len() > TRACK_PAGE_ITEMS).then_some(offset.saturating_add(TRACK_PAGE_ITEMS));
    rows.truncate(TRACK_PAGE_ITEMS);
    let tracks: Vec<_> = rows
        .into_iter()
        .map(|(target, id, requester, deferred_through, terminal, cancellation, effect, state, detail)| {
            let effect = effect.map(|id| json!({"id":id,"state":state.as_deref().unwrap_or("uncertain"),"detail":detail}));
            json!({"target":target,"id":id,"requester":requester,"deferred_through":deferred_through,
                "terminal_acknowledged":terminal,"cancellation":cancellation,"effect":effect})
        })
        .collect();
    Ok(json!({"tracks":tracks,"next_offset":next}))
}

pub(super) async fn fill_decisions(
    tx: &mut SqliteConnection,
    participant: &str,
    cursor: Option<i64>,
    batch: &mut Batch,
) -> Result<()> {
    {
        let mut rows = sqlx::query_as::<_, (i64, String, Option<String>, Option<i64>)>(
            "SELECT t.record_id,t.requester,r.answer,
                    (SELECT MIN(e.id) FROM decision_events e
                      WHERE e.request_id=t.record_id AND e.id>t.deferred_through) AS next_deferral
             FROM agent_workflow_tracks t JOIN requests r ON r.id=t.record_id
             WHERE t.participant=? AND t.kind='decision' AND t.terminal=0
               AND (r.answer IS NOT NULL OR next_deferral IS NOT NULL)
               AND (?2 IS NULL OR NOT EXISTS (
                 SELECT 1 FROM message_recipients mr
                 LEFT JOIN message_recipient_state s ON s.participant=mr.participant AND s.message_id=mr.message_id
                 WHERE mr.participant=?1 AND mr.message_id=json_extract(r.answer,'$.message_id')
                   AND mr.message_id>?2 AND coalesce(s.state,0)!=2))
             ORDER BY t.record_id LIMIT ?3",
        )
        .bind(participant)
        .bind(cursor)
        .bind(BATCH_ITEMS as i64)
        .fetch(&mut *tx);
        while let Some((decision_id, requester, answer, deferral)) = rows.try_next().await? {
            let item = if let Some(answer) = answer {
                let value: Value = serde_json::from_str(&answer)?;
                if value.get("type").and_then(Value::as_str) == Some("superseded") {
                    let message_id = value
                        .get("message_id")
                        .and_then(Value::as_i64)
                        .filter(|id| *id > 0)
                        .ok_or(AppError::InvalidFrame)?;
                    Item::DecisionSuperseded {
                        decision_id,
                        requester,
                        message_id,
                        inbox_id: None,
                        message: None,
                    }
                } else {
                    Item::DecisionAnswered {
                        decision_id,
                        requester,
                        answer: value,
                    }
                }
            } else {
                Item::DecisionDeferred {
                    decision_id,
                    requester,
                    event_id: deferral.ok_or(AppError::InvalidFrame)?,
                }
            };
            if !batch.push(item)? {
                return Ok(());
            }
        }
    }
    Ok(())
}

pub(super) async fn fill_replies(
    tx: &mut SqliteConnection,
    participant: &str,
    cursor: Option<i64>,
    batch: &mut Batch,
) -> Result<()> {
    let mut rows = sqlx::query_as::<_, (i64, String, i64, String)>(
        "SELECT t.record_id,t.requester,r.response_id,m.payload
         FROM agent_workflow_tracks t JOIN message_responses r ON r.request_id=t.record_id
         JOIN messages m ON m.id=r.response_id
         WHERE t.participant=? AND t.kind='reply' AND t.terminal=0
           AND (?2 IS NULL OR NOT EXISTS (
             SELECT 1 FROM message_recipients mr
             LEFT JOIN message_recipient_state s ON s.participant=mr.participant AND s.message_id=mr.message_id
             WHERE mr.participant=?1 AND mr.message_id=m.id AND m.id>?2 AND coalesce(s.state,0)!=2))
         ORDER BY t.record_id LIMIT ?3",
    )
    .bind(participant)
    .bind(cursor)
    .bind(BATCH_ITEMS as i64)
    .fetch(tx);
    while let Some((request_id, requester, response_id, payload)) = rows.try_next().await? {
        if !batch.push(Item::Reply {
            request_id,
            requester,
            response_id,
            inbox_id: None,
            message: serde_json::from_str(&payload)?,
        })? {
            break;
        }
    }
    Ok(())
}

pub(super) async fn acknowledge(
    tx: &mut SqliteConnection,
    participant: &str,
    item: &Item,
) -> Result<()> {
    let (kind, id) = match item {
        Item::Correction { id, recipient, .. } => {
            let confirmed: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM decision_corrections WHERE id=? AND recipient=? AND acknowledged_at IS NOT NULL)"
            ).bind(id).bind(recipient).fetch_one(tx).await?;
            if !confirmed {
                return Err(AppError::Task(
                    "acknowledge each correction before batch acknowledgment".into(),
                ));
            }
            return Ok(());
        }
        Item::Message { .. } => return Ok(()),
        Item::DecisionDeferred {
            decision_id,
            event_id,
            ..
        } => {
            sqlx::query(
                "UPDATE agent_workflow_tracks SET deferred_through=max(deferred_through,?)
                 WHERE participant=? AND kind='decision' AND record_id=?",
            )
            .bind(event_id)
            .bind(participant)
            .bind(decision_id)
            .execute(tx)
            .await?;
            return Ok(());
        }
        Item::DecisionAnswered { decision_id, .. }
        | Item::DecisionSuperseded { decision_id, .. } => ("decision", decision_id),
        Item::Reply { request_id, .. } => ("reply", request_id),
    };
    sqlx::query("UPDATE agent_workflow_tracks SET terminal=1 WHERE participant=? AND kind=? AND record_id=?")
        .bind(participant).bind(kind).bind(id).execute(tx).await?;
    Ok(())
}
