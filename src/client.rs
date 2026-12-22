use std::{
    cell::Cell,
    io::{self, Read, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use crossterm::{
    cursor::{SetCursorStyle, Show},
    event::{
        DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event, EventStream, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
        MouseEventKind,
    },
    execute, terminal,
};
use futures_util::StreamExt;
use ratatui::{
    backend::{Backend, CrosstermBackend},
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame, Terminal,
};
use tokio::{
    sync::{mpsc, Notify},
    time,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::{
    error::Result,
    network,
    protocol::{
        DecisionProposal, HistoryKind, HistorySection, InboxItem, InboxPage, Message, MessageReply,
        NoticeItem, NoticePage, Operation, PendingRequest, RequestPage, SearchCursor, SharedWork,
        Target,
    },
};

const READ_TIMEOUT_MS: i32 = 1_000;

fn rejection(error: &crate::error::AppError) -> bool {
    matches!(error, crate::error::AppError::Remote(message)
        if matches!(message.as_str(), "invalid request" | "identity conflict" | "request not found" | "request already answered" | "invalid option"))
}

async fn submit_checked(address: &str, operation: &Operation) -> Result<serde_json::Value> {
    let response = network::call(address, operation).await?;
    let id = response.get("id").and_then(serde_json::Value::as_i64);
    let valid = match operation {
        Operation::SendMessage { .. } => crate::protocol::valid_message_ack(&response),
        Operation::SendFollowup { .. }
        | Operation::ReplyProjectReport { .. }
        | Operation::SupersedeDecision { .. }
        | Operation::RequestClarification { .. }
        | Operation::ProposeDecisionRevision { .. } => {
            crate::protocol::valid_message_ack(&response)
        }
        Operation::SubmitCorrection { decision_id, .. } => {
            id.is_some_and(|id| id > 0)
                && response
                    .get("decision_id")
                    .and_then(serde_json::Value::as_i64)
                    == Some(*decision_id)
        }
        Operation::SubmitWork { .. } => id.is_some_and(|id| id > 0),
        Operation::SetSourceFeedback {
            source,
            unhelpful,
            note,
            ..
        } => {
            id.is_some_and(|id| id > 0)
                && response.get("source").and_then(serde_json::Value::as_str) == Some(source)
                && response
                    .get("unhelpful")
                    .and_then(serde_json::Value::as_bool)
                    == Some(*unhelpful)
                && response.get("note").and_then(serde_json::Value::as_str) == Some(note)
        }
        Operation::ReplyMessage { reply, .. } => {
            crate::protocol::valid_message_ack(&response)
                && response
                    .get("request_id")
                    .and_then(serde_json::Value::as_i64)
                    == Some(reply.request_id)
        }
        Operation::Answer { id: expected, .. } | Operation::AnswerCustom { id: expected, .. } => {
            id == Some(*expected)
        }
        Operation::DeferDecision { id: expected, .. } => {
            id == Some(*expected)
                && response
                    .get("event_id")
                    .and_then(serde_json::Value::as_i64)
                    .is_some_and(|id| id > 0)
        }
        Operation::AcknowledgeResurfacing { id: expected, .. } => id == Some(*expected),
        Operation::GrantStandingApproval { .. } => {
            id.is_some_and(|id| id > 0)
                && response.get("outcome").and_then(serde_json::Value::as_str)
                    == Some("standing_approval_recorded")
        }
        Operation::RevokeStandingApproval { id: expected, .. } => {
            id == Some(*expected)
                && response.get("outcome").and_then(serde_json::Value::as_str)
                    == Some("standing_approval_revoked")
        }
        Operation::SetPrimaryObjective {
            project_id,
            expected_revision,
        } => {
            response.get("project_id") == Some(&serde_json::json!(project_id))
                && response
                    .get("revision")
                    .and_then(serde_json::Value::as_i64)
                    .is_some_and(|revision| {
                        revision == *expected_revision
                            || revision == expected_revision.saturating_add(1)
                    })
        }
        Operation::SetImportance {
            id: expected,
            importance,
        } => {
            id == Some(*expected)
                && response
                    .get("importance")
                    .and_then(serde_json::Value::as_u64)
                    == Some(u64::from(*importance))
        }
        Operation::HandleMessage {
            id: expected,
            participant,
            reply,
            ..
        } => {
            id == Some(*expected)
                && response
                    .get("participant")
                    .and_then(serde_json::Value::as_str)
                    == Some(participant)
                && response.get("state").and_then(serde_json::Value::as_str) == Some("handled")
                && match reply {
                    Some(_) => response
                        .get("reply_id")
                        .and_then(serde_json::Value::as_i64)
                        .is_some_and(|id| id > 0),
                    None => response
                        .get("reply_id")
                        .is_some_and(serde_json::Value::is_null),
                }
        }
        Operation::SetMessageState {
            id: expected,
            participant,
            state,
        } => {
            id == Some(*expected)
                && response
                    .get("participant")
                    .and_then(serde_json::Value::as_str)
                    == Some(participant)
                && match (
                    state.as_str(),
                    response.get("state").and_then(serde_json::Value::as_str),
                ) {
                    ("read", Some("read" | "handled")) | ("handled", Some("handled")) => true,
                    _ => false,
                }
        }
        Operation::DismissNotice { id: expected } => {
            id == Some(*expected)
                && response
                    .get("dismissed")
                    .and_then(serde_json::Value::as_bool)
                    == Some(true)
        }
        _ => false,
    };
    if valid {
        Ok(response)
    } else {
        Err(crate::error::AppError::InvalidFrame)
    }
}

pub async fn watch(address: &str) -> Result<()> {
    let (_watch, mut changes) = network::watch_changes(address);
    while changes.changed().await.is_ok() {
        let state = *changes.borrow_and_update();
        println!(
            "{}",
            serde_json::json!({"connected": state.connected, "revision": state.revision})
        );
        io::stdout().flush()?;
    }
    Err(crate::error::AppError::Task(
        "change subscription closed".into(),
    ))
}

pub async fn wait_for_answer(address: &str, id: i64, after: i64) -> Result<()> {
    let (_watch, mut changes) = network::watch_changes(address);
    loop {
        let response = network::call(
            address,
            &Operation::DecisionStatus {
                id,
                after,
                include_supersession: true,
            },
        )
        .await?;
        if response.get("id").and_then(serde_json::Value::as_i64) != Some(id) {
            return Err(crate::error::AppError::InvalidFrame);
        }
        let answer = response
            .get("answer")
            .ok_or(crate::error::AppError::InvalidFrame)?;
        let event = response
            .get("deferred_event")
            .ok_or(crate::error::AppError::InvalidFrame)?;
        if let Some(superseded) = response.get("superseded_message_id") {
            let message_id = superseded
                .as_i64()
                .filter(|id| *id > 0)
                .ok_or(crate::error::AppError::InvalidFrame)?;
            if !answer.is_null() || !event.is_null() {
                return Err(crate::error::AppError::InvalidFrame);
            }
            println!(
                "{}",
                serde_json::json!({"id":id,"superseded_message_id":message_id})
            );
            return Ok(());
        }
        if !answer.is_null() {
            println!("{}", serde_json::json!({"id": id, "answer": answer}));
            return Ok(());
        }
        if let Some(event_id) = event.as_i64().filter(|event_id| *event_id > 0) {
            println!(
                "{}",
                serde_json::json!({"id": id, "answer": null, "deferred_event": event_id})
            );
            return Ok(());
        }
        if !event.is_null() {
            return Err(crate::error::AppError::InvalidFrame);
        }
        changes
            .changed()
            .await
            .map_err(|_| crate::error::AppError::Task("change subscription closed".into()))?;
        if !changes.borrow_and_update().connected {
            return Err(crate::error::AppError::Task(
                "live updates disconnected".into(),
            ));
        }
    }
}

pub async fn wait_for_inbox(
    address: &str,
    participant: &str,
    after: i64,
    announce_presence: bool,
) -> Result<()> {
    let (_watch, mut changes) = if announce_presence {
        network::watch_inbox_changes(address, participant)
    } else {
        network::watch_changes(address)
    };
    loop {
        let response = network::call(
            address,
            &Operation::InboxNext {
                participant: participant.to_owned(),
                after,
            },
        )
        .await?;
        let value = response
            .get("message")
            .ok_or(crate::error::AppError::InvalidFrame)?;
        if !value.is_null() {
            let item: InboxItem = serde_json::from_value(value.clone())?;
            if item.id <= after {
                return Err(crate::error::AppError::InvalidFrame);
            }
            println!("{value}");
            return Ok(());
        }
        changes
            .changed()
            .await
            .map_err(|_| crate::error::AppError::Task("change subscription closed".into()))?;
        if !changes.borrow_and_update().connected {
            return Err(crate::error::AppError::Task(
                "live updates disconnected".into(),
            ));
        }
    }
}

pub async fn wait_for_correction(address: &str, recipient: &str, after: i64) -> Result<()> {
    let (_watch, mut changes) = network::watch_changes(address);
    loop {
        let response = network::call(
            address,
            &Operation::CorrectionsPage {
                recipient: recipient.to_owned(),
                after,
            },
        )
        .await?;
        let corrections = response
            .get("corrections")
            .and_then(serde_json::Value::as_array)
            .ok_or(crate::error::AppError::InvalidFrame)?;
        if let Some(correction) = corrections.first() {
            if correction
                .get("id")
                .and_then(serde_json::Value::as_i64)
                .is_none_or(|id| id <= after)
                || correction
                    .get("recipient")
                    .and_then(serde_json::Value::as_str)
                    != Some(recipient)
                || correction
                    .get("decision_id")
                    .and_then(serde_json::Value::as_i64)
                    .is_none_or(|id| id <= 0)
                || correction
                    .get("text")
                    .and_then(serde_json::Value::as_str)
                    .is_none_or(str::is_empty)
                || !correction
                    .get("original_answer")
                    .is_some_and(serde_json::Value::is_object)
            {
                return Err(crate::error::AppError::InvalidFrame);
            }
            println!("{correction}");
            return Ok(());
        }
        changes
            .changed()
            .await
            .map_err(|_| crate::error::AppError::Task("change subscription closed".into()))?;
        if !changes.borrow_and_update().connected {
            return Err(crate::error::AppError::Task(
                "live updates disconnected".into(),
            ));
        }
    }
}

pub async fn wait_for_message_response(address: &str, id: i64) -> Result<()> {
    let (_watch, mut changes) = network::watch_changes(address);
    loop {
        let response = network::call(address, &Operation::GetMessageResponse { id }).await?;
        if response.get("id").and_then(serde_json::Value::as_i64) != Some(id) {
            return Err(crate::error::AppError::InvalidFrame);
        }
        let value = response
            .get("response")
            .ok_or(crate::error::AppError::InvalidFrame)?;
        if !value.is_null() {
            println!("{response}");
            return Ok(());
        }
        changes
            .changed()
            .await
            .map_err(|_| crate::error::AppError::Task("change subscription closed".into()))?;
        if !changes.borrow_and_update().connected {
            return Err(crate::error::AppError::Task(
                "live updates disconnected".into(),
            ));
        }
    }
}

async fn fetch_decision_count(address: &str) -> Result<u64> {
    let value =
        network::call_with_timeout(address, &Operation::DecisionCount, READ_TIMEOUT_MS).await?;
    value
        .get("count")
        .and_then(serde_json::Value::as_u64)
        .ok_or(crate::error::AppError::InvalidFrame)
}

async fn fetch_requests(
    address: &str,
    offset: usize,
    max_importance: Option<u8>,
) -> Result<RequestPage> {
    let operation = match max_importance {
        Some(max_importance) => Operation::FilteredGroupedDecisionQueue {
            max_importance,
            offset,
            include_seen: true,
        },
        None => Operation::GroupedDecisionQueue {
            offset,
            include_seen: true,
        },
    };
    let page: RequestPage = serde_json::from_value(
        network::call_with_timeout(address, &operation, READ_TIMEOUT_MS).await?,
    )?;
    for request in &page.requests {
        request.request.validate()?;
        if max_importance.is_some_and(|maximum| request.importance > maximum) {
            return Err(crate::error::AppError::InvalidFrame);
        }
        if request.operator_seen.as_ref().is_some_and(|seen| {
            seen.revision <= 0
                || seen
                    .seen_revision
                    .is_some_and(|value| value <= 0 || value > seen.revision)
        }) {
            return Err(crate::error::AppError::InvalidFrame);
        }
        if request.pending_count.is_none_or(|count| count == 0) {
            return Err(crate::error::AppError::InvalidFrame);
        }
        if request
            .total_count
            .zip(request.pending_count)
            .is_none_or(|(total, pending)| total < pending)
        {
            return Err(crate::error::AppError::InvalidFrame);
        }
    }
    if page.next_offset.is_some_and(|next| next <= offset) {
        return Err(crate::error::AppError::InvalidFrame);
    }
    Ok(page)
}

#[derive(serde::Deserialize)]
struct ResurfacingPage {
    #[serde(flatten)]
    page: RequestPage,
    interval_seconds: Option<u64>,
    max_importance: u8,
    unknown_anchors: u64,
    next_due_seconds: Option<u64>,
}

enum FetchedRequests {
    Normal(RequestPage),
    Resurfacing(ResurfacingPage, Instant),
}

async fn fetch_resurfacing(address: &str, offset: usize) -> Result<ResurfacingPage> {
    let page: ResurfacingPage = serde_json::from_value(
        network::call_with_timeout(
            address,
            &Operation::GroupedResurfacingPage {
                offset,
                include_seen: true,
            },
            READ_TIMEOUT_MS,
        )
        .await?,
    )?;
    if page.interval_seconds == Some(0)
        || page.max_importance > 5
        || page.next_due_seconds == Some(0)
        || page.page.next_offset.is_some_and(|next| next <= offset)
    {
        return Err(crate::error::AppError::InvalidFrame);
    }
    for request in &page.page.requests {
        request.request.validate()?;
        if !valid_operator_seen(request.operator_seen.as_ref()) {
            return Err(crate::error::AppError::InvalidFrame);
        }
        if request
            .due_count
            .zip(request.pending_count)
            .zip(request.total_count)
            .is_none_or(|((due, pending), total)| due == 0 || due > pending || pending > total)
        {
            return Err(crate::error::AppError::InvalidFrame);
        }
    }
    Ok(page)
}

async fn fetch_notices(address: &str, offset: usize) -> Result<NoticePage> {
    let page: NoticePage = serde_json::from_value(
        network::call_with_timeout(
            address,
            &Operation::DeliveryFailuresPage { offset },
            READ_TIMEOUT_MS,
        )
        .await?,
    )?;
    if page.next_offset.is_some_and(|next| next <= offset) {
        return Err(crate::error::AppError::InvalidFrame);
    }
    if page
        .notices
        .iter()
        .any(|item| !valid_operator_seen(item.operator_seen.as_ref()))
    {
        return Err(crate::error::AppError::InvalidFrame);
    }
    Ok(page)
}

async fn fetch_operator_inbox(address: &str, offset: usize, pending: bool) -> Result<InboxPage> {
    if pending {
        let mut response = network::call_with_timeout(
            address,
            &Operation::PendingInboxPage {
                participant: "operator".into(),
                offset,
                include_seen: true,
            },
            READ_TIMEOUT_MS,
        )
        .await?;
        let items = response
            .get_mut("messages")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or(crate::error::AppError::InvalidFrame)?;
        for item in items {
            let object = item
                .as_object_mut()
                .ok_or(crate::error::AppError::InvalidFrame)?;
            let state = object
                .remove("state")
                .ok_or(crate::error::AppError::InvalidFrame)?;
            if !matches!(state.as_str(), Some("unread" | "read")) {
                return Err(crate::error::AppError::InvalidFrame);
            }
            object.insert("recipient_state".into(), state);
        }
        let page: InboxPage = serde_json::from_value(response)?;
        if page.next_offset.is_some_and(|next| next <= offset)
            || page
                .messages
                .iter()
                .any(|item| !valid_operator_seen(item.operator_seen.as_ref()))
        {
            return Err(crate::error::AppError::InvalidFrame);
        }
        return Ok(page);
    }
    let page: InboxPage = serde_json::from_value(
        network::call_with_timeout(
            address,
            &Operation::InboxPage {
                participant: "operator".into(),
                offset,
                include_seen: true,
                include_state: true,
            },
            READ_TIMEOUT_MS,
        )
        .await?,
    )?;
    if page.next_offset.is_some_and(|next| next <= offset) {
        return Err(crate::error::AppError::InvalidFrame);
    }
    if page
        .messages
        .iter()
        .any(|item| !valid_operator_seen(item.operator_seen.as_ref()))
    {
        return Err(crate::error::AppError::InvalidFrame);
    }
    Ok(page)
}

fn valid_operator_seen(seen: Option<&crate::protocol::OperatorSeen>) -> bool {
    seen.is_none_or(|seen| {
        seen.revision > 0
            && seen
                .seen_revision
                .is_none_or(|value| value > 0 && value <= seen.revision)
    })
}

async fn mark_seen_checked(
    address: &str,
    kind: HistoryKind,
    id: i64,
    revision: i64,
) -> Result<serde_json::Value> {
    let expected_kind = match kind {
        HistoryKind::Decision => "decision",
        HistoryKind::Message => "message",
        HistoryKind::Notice => "notice",
    };
    let response =
        network::call(address, &Operation::MarkOperatorSeen { kind, id, revision }).await?;
    let current = response.get("revision").and_then(serde_json::Value::as_i64);
    let seen = response
        .get("seen_revision")
        .and_then(serde_json::Value::as_i64);
    let state = response.get("state").and_then(serde_json::Value::as_str);
    if response.get("id").and_then(serde_json::Value::as_i64) != Some(id)
        || response.get("kind").and_then(serde_json::Value::as_str) != Some(expected_kind)
        || current.zip(seen).is_none_or(|(current, seen)| {
            seen < revision
                || seen > current
                || state != Some(if seen == current { "seen" } else { "changed" })
        })
    {
        return Err(crate::error::AppError::InvalidFrame);
    }
    Ok(response)
}

fn seen_label(seen: Option<&crate::protocol::OperatorSeen>, unavailable: bool) -> &'static str {
    if unavailable {
        return "?";
    }
    seen.map_or("?", |seen| match seen.seen_revision {
        None => "unseen",
        Some(value) if value == seen.revision => "seen",
        Some(_) => "changed",
    })
}

struct HistoryResult {
    items: Vec<serde_json::Value>,
    next_offset: Option<usize>,
    audience_size: Option<u64>,
    operator_seen: Option<crate::protocol::OperatorSeen>,
}

fn history_section(index: usize) -> (HistorySection, &'static str) {
    match index {
        0 => (HistorySection::Decisions, "decisions"),
        1 => (HistorySection::Messages, "messages"),
        _ => (HistorySection::Outcomes, "outcomes"),
    }
}

async fn fetch_history(
    address: &str,
    kind: HistoryKind,
    id: i64,
    section: usize,
    offset: usize,
    root_first: bool,
) -> Result<HistoryResult> {
    if section == 5 {
        let response = network::call_with_timeout(
            address,
            &Operation::ActivityTimelinePage {
                kind,
                id,
                offset,
                include_transitions: true,
                include_corrections: true,
                include_recipient_states: true,
                include_deferrals: true,
            },
            READ_TIMEOUT_MS,
        )
        .await?;
        let expected_kind = match kind {
            HistoryKind::Decision => "decision",
            HistoryKind::Message => "message",
            HistoryKind::Notice => "notice",
        };
        if response.get("id").and_then(serde_json::Value::as_i64) != Some(id)
            || response.get("kind").and_then(serde_json::Value::as_str) != Some(expected_kind)
        {
            return Err(crate::error::AppError::InvalidFrame);
        }
        if response
            .get("includes_transitions")
            .and_then(serde_json::Value::as_bool)
            != Some(true)
        {
            return Err(crate::error::AppError::Task(
                "Timeline outcomes unavailable; upgrade the service".into(),
            ));
        }
        if response
            .get("includes_corrections")
            .and_then(serde_json::Value::as_bool)
            != Some(true)
        {
            return Err(crate::error::AppError::Task(
                "Timeline corrections unavailable; upgrade the service".into(),
            ));
        }
        if response
            .get("includes_recipient_states")
            .and_then(serde_json::Value::as_bool)
            != Some(true)
        {
            return Err(crate::error::AppError::Task(
                "Timeline recipient states unavailable; upgrade the service".into(),
            ));
        }
        if response
            .get("includes_deferrals")
            .and_then(serde_json::Value::as_bool)
            != Some(true)
        {
            return Err(crate::error::AppError::Task(
                "Timeline deferrals unavailable; upgrade the service".into(),
            ));
        }
        let items = response
            .get("items")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .ok_or(crate::error::AppError::InvalidFrame)?;
        let next_offset: Option<usize> = serde_json::from_value(
            response
                .get("next_offset")
                .cloned()
                .ok_or(crate::error::AppError::InvalidFrame)?,
        )?;
        if items.len() > 100
            || next_offset.is_some_and(|next| {
                items.is_empty() || offset.checked_add(items.len()) != Some(next)
            })
            || items.iter().any(|item| {
                let valid_time = item
                    .get("recorded_at")
                    .is_some_and(|time| time.is_null() || time.as_i64().is_some());
                let valid_kind = matches!(
                    item.get("kind").and_then(serde_json::Value::as_str),
                    Some("decision" | "message" | "notice")
                );
                let record = item.get("record");
                let kind_name = item.get("kind").and_then(serde_json::Value::as_str);
                let valid_record = match (
                    item.get("event_type").and_then(serde_json::Value::as_str),
                    kind_name,
                ) {
                    (Some("created"), Some("decision")) => record
                        .and_then(|r| r.get("request"))
                        .is_some_and(serde_json::Value::is_object),
                    (Some("created"), Some("message")) => record
                        .and_then(|r| r.get("message"))
                        .is_some_and(serde_json::Value::is_object),
                    (Some("created"), Some("notice")) => record
                        .and_then(|r| r.get("notice"))
                        .is_some_and(serde_json::Value::is_object),
                    (Some("deferred"), Some("decision")) => {
                        record.and_then(|r| r.get("deferral")).is_some_and(|d| {
                            d.get("event_id")
                                .and_then(serde_json::Value::as_i64)
                                .is_some_and(|id| id > 0)
                                && d.get("recipient")
                                    .and_then(serde_json::Value::as_str)
                                    .is_some_and(|name| !name.is_empty())
                        })
                    }
                    (Some("answered"), Some("decision")) => {
                        record.and_then(|r| r.get("answer")).is_some_and(|answer| {
                            matches!(
                                answer.get("type").and_then(serde_json::Value::as_str),
                                Some("suggested" | "custom")
                            ) && answer
                                .get("value")
                                .and_then(serde_json::Value::as_str)
                                .is_some()
                        })
                    }
                    (Some("superseded"), Some("decision")) => {
                        record.and_then(|r| r.get("answer")).is_some_and(|answer| {
                            answer.get("type").and_then(serde_json::Value::as_str)
                                == Some("superseded")
                                && answer
                                    .get("message_id")
                                    .and_then(serde_json::Value::as_i64)
                                    .is_some_and(|id| id > 0)
                        })
                    }
                    (Some("correction_created"), Some("decision")) => record
                        .and_then(|r| r.get("correction"))
                        .is_some_and(|correction| {
                            correction
                                .get("correction_id")
                                .and_then(serde_json::Value::as_i64)
                                .is_some_and(|id| id > 0)
                                && correction
                                    .get("recipient")
                                    .and_then(serde_json::Value::as_str)
                                    .is_some_and(|v| !v.is_empty())
                                && correction
                                    .get("text")
                                    .and_then(serde_json::Value::as_str)
                                    .is_some_and(|v| !v.is_empty())
                        }),
                    (Some("correction_acknowledged"), Some("decision")) => record
                        .and_then(|r| r.get("correction"))
                        .is_some_and(|correction| {
                            correction
                                .get("correction_id")
                                .and_then(serde_json::Value::as_i64)
                                .is_some_and(|id| id > 0)
                                && correction
                                    .get("recipient")
                                    .and_then(serde_json::Value::as_str)
                                    .is_some_and(|v| !v.is_empty())
                        }),
                    (Some("recipient_read" | "recipient_handled"), Some("message")) => record
                        .and_then(|r| r.get("recipient_state"))
                        .and_then(|state| state.get("participant"))
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|participant| !participant.is_empty()),
                    (Some("dismissed"), Some("notice")) => {
                        record
                            .and_then(|r| r.get("dismissed"))
                            .and_then(serde_json::Value::as_bool)
                            == Some(true)
                    }
                    _ => false,
                };
                !valid_time
                    || !valid_kind
                    || item
                        .get("sequence")
                        .and_then(serde_json::Value::as_i64)
                        .is_none_or(|n| n <= 0)
                    || record
                        .and_then(|r| r.get("id"))
                        .and_then(serde_json::Value::as_i64)
                        .is_none_or(|n| n <= 0)
                    || !valid_record
            })
        {
            return Err(crate::error::AppError::InvalidFrame);
        }
        return Ok(HistoryResult {
            items,
            next_offset,
            audience_size: None,
            operator_seen: None,
        });
    }
    if section == 4 {
        let response = network::call_with_timeout(
            address,
            &Operation::OperatorRecordSnapshot { kind, id },
            READ_TIMEOUT_MS,
        )
        .await?;
        let expected_kind = match kind {
            HistoryKind::Decision => "decision",
            HistoryKind::Message => "message",
            HistoryKind::Notice => "notice",
        };
        if response.get("id").and_then(serde_json::Value::as_i64) != Some(id)
            || response.get("kind").and_then(serde_json::Value::as_str) != Some(expected_kind)
        {
            return Err(crate::error::AppError::InvalidFrame);
        }
        let seen = crate::protocol::OperatorSeen {
            revision: response
                .get("revision")
                .and_then(serde_json::Value::as_i64)
                .ok_or(crate::error::AppError::InvalidFrame)?,
            seen_revision: serde_json::from_value(
                response
                    .get("seen_revision")
                    .cloned()
                    .ok_or(crate::error::AppError::InvalidFrame)?,
            )?,
        };
        if !valid_operator_seen(Some(&seen)) {
            return Err(crate::error::AppError::InvalidFrame);
        }
        let record = response
            .get("record")
            .filter(|value| value.is_object())
            .cloned()
            .ok_or(crate::error::AppError::InvalidFrame)?;
        match kind {
            HistoryKind::Decision => {
                let request: crate::protocol::DecisionRequest = serde_json::from_value(
                    record
                        .get("request")
                        .cloned()
                        .ok_or(crate::error::AppError::InvalidFrame)?,
                )?;
                request.validate()?;
                if record
                    .get("importance")
                    .and_then(serde_json::Value::as_u64)
                    .is_none_or(|value| value > 5)
                    || record
                        .get("deferred")
                        .and_then(serde_json::Value::as_bool)
                        .is_none()
                    || record.get("answer").is_none()
                {
                    return Err(crate::error::AppError::InvalidFrame);
                }
            }
            HistoryKind::Message => {
                let message: Message = serde_json::from_value(
                    record
                        .get("message")
                        .cloned()
                        .ok_or(crate::error::AppError::InvalidFrame)?,
                )?;
                if !matches!(message.target, Target::Participant { ref name } if name == "operator")
                    && !matches!(message.target, Target::Group)
                {
                    return Err(crate::error::AppError::InvalidFrame);
                }
            }
            HistoryKind::Notice => {
                let _: crate::protocol::CompletionNotice = serde_json::from_value(
                    record
                        .get("notice")
                        .cloned()
                        .ok_or(crate::error::AppError::InvalidFrame)?,
                )?;
                if record
                    .get("dismissed")
                    .and_then(serde_json::Value::as_bool)
                    .is_none()
                {
                    return Err(crate::error::AppError::InvalidFrame);
                }
            }
        }
        return Ok(HistoryResult {
            items: vec![record],
            next_offset: None,
            audience_size: None,
            operator_seen: Some(seen),
        });
    }
    if section == 3 && kind == HistoryKind::Decision {
        let response = network::call_with_timeout(
            address,
            &Operation::DecisionCorrectionsPage {
                decision_id: id,
                offset,
            },
            READ_TIMEOUT_MS,
        )
        .await?;
        if response
            .get("decision_id")
            .and_then(serde_json::Value::as_i64)
            != Some(id)
        {
            return Err(crate::error::AppError::InvalidFrame);
        }
        let items = response
            .get("corrections")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .ok_or(crate::error::AppError::InvalidFrame)?;
        let next_offset: Option<usize> = serde_json::from_value(
            response
                .get("next_offset")
                .cloned()
                .ok_or(crate::error::AppError::InvalidFrame)?,
        )?;
        if next_offset
            .is_some_and(|next| items.is_empty() || offset.checked_add(items.len()) != Some(next))
            || items.iter().any(|item| {
                item.get("id")
                    .and_then(serde_json::Value::as_i64)
                    .is_none_or(|value| value <= 0)
                    || item.get("decision_id").and_then(serde_json::Value::as_i64) != Some(id)
                    || item
                        .get("recipient")
                        .and_then(serde_json::Value::as_str)
                        .is_none_or(str::is_empty)
                    || item
                        .get("text")
                        .and_then(serde_json::Value::as_str)
                        .is_none_or(str::is_empty)
                    || item
                        .get("original_answer")
                        .and_then(|value| value.get("value"))
                        .and_then(serde_json::Value::as_str)
                        .is_none()
                    || item
                        .get("acknowledged_at")
                        .is_none_or(|value| !value.is_null() && value.as_i64().is_none())
            })
        {
            return Err(crate::error::AppError::InvalidFrame);
        }
        return Ok(HistoryResult {
            items,
            next_offset,
            audience_size: None,
            operator_seen: None,
        });
    }
    if section == 3 && kind == HistoryKind::Message {
        let response = network::call_with_timeout(
            address,
            &Operation::MessageReceiptsPage { id, offset },
            READ_TIMEOUT_MS,
        )
        .await?;
        if response.get("id").and_then(serde_json::Value::as_i64) != Some(id) {
            return Err(crate::error::AppError::InvalidFrame);
        }
        let audience_size = response
            .get("audience_size")
            .and_then(serde_json::Value::as_u64)
            .ok_or(crate::error::AppError::InvalidFrame)?;
        let items = response
            .get("recipients")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .ok_or(crate::error::AppError::InvalidFrame)?;
        let next_offset: Option<usize> = serde_json::from_value(
            response
                .get("next_offset")
                .cloned()
                .ok_or(crate::error::AppError::InvalidFrame)?,
        )?;
        if items.len() > 100
            || next_offset.is_some_and(|next| {
                items.is_empty()
                    || offset.checked_add(items.len()) != Some(next)
                    || u64::try_from(next).map_or(true, |next| next >= audience_size)
            })
            || items.iter().any(|item| {
                item.get("participant")
                    .and_then(serde_json::Value::as_str)
                    .is_none_or(str::is_empty)
                    || !matches!(
                        item.get("state").and_then(serde_json::Value::as_str),
                        Some("read" | "handled" | "unacknowledged")
                    )
            })
        {
            return Err(crate::error::AppError::InvalidFrame);
        }
        return Ok(HistoryResult {
            items,
            next_offset,
            audience_size: Some(audience_size),
            operator_seen: None,
        });
    }
    let (section, field) = history_section(section);
    let mut response = network::call_with_timeout(
        address,
        &Operation::HistoryPage {
            kind,
            id,
            section,
            offset,
            root_first,
        },
        READ_TIMEOUT_MS,
    )
    .await?;
    if response.get("id").and_then(serde_json::Value::as_i64) != Some(id)
        || response.get("section").and_then(serde_json::Value::as_str) != Some(field)
    {
        return Err(crate::error::AppError::InvalidFrame);
    }
    let object = response
        .as_object_mut()
        .ok_or(crate::error::AppError::InvalidFrame)?;
    let items = serde_json::from_value(
        object
            .remove(field)
            .ok_or(crate::error::AppError::InvalidFrame)?,
    )?;
    let next_offset: Option<usize> = serde_json::from_value(
        object
            .remove("next_offset")
            .ok_or(crate::error::AppError::InvalidFrame)?,
    )?;
    if next_offset.is_some_and(|next| next <= offset) {
        return Err(crate::error::AppError::InvalidFrame);
    }
    Ok(HistoryResult {
        items,
        next_offset,
        audience_size: None,
        operator_seen: None,
    })
}

#[derive(Default)]
struct HistoryLookup {
    kind: Option<HistoryKind>,
    id: String,
    cursor: usize,
    selection_anchor: Option<usize>,
    invalid: bool,
}

#[derive(serde::Deserialize)]
struct SearchItem {
    kind: HistoryKind,
    id: i64,
    sender: String,
    body: String,
    context: String,
}

#[derive(serde::Deserialize)]
struct SearchPage {
    items: Vec<SearchItem>,
    next_after: Option<SearchCursor>,
}

#[derive(serde::Deserialize)]
struct OverviewCounts {
    decisions: u64,
}

#[derive(serde::Deserialize)]
struct ProjectRecord {
    id: String,
    description: String,
    status: String,
    priority: u8,
    decision_count: u64,
    owners: Option<Vec<String>>,
    latest_update: Option<String>,
    reported_at: Option<i64>,
    pending_decision: Option<i64>,
    final_result: Option<String>,
    result_author: Option<String>,
    report_author: Option<String>,
    latest_report_id: Option<i64>,
    final_report_id: Option<i64>,
}

impl ProjectRecord {
    fn reply_source(&self, result: bool) -> Option<(i64, &str)> {
        if result {
            Some((self.final_report_id?, self.result_author.as_deref()?))
        } else {
            Some((self.latest_report_id?, self.report_author.as_deref()?))
        }
    }
}

#[derive(serde::Deserialize)]
struct PrimaryObjective {
    project_id: Option<String>,
    revision: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkFreshness {
    Fresh,
    Stale,
    Unknown,
}

fn wrapped_selection(current: usize, count: usize, forward: bool) -> usize {
    if count == 0 {
        return 0;
    }
    let current = current.min(count - 1);
    if forward {
        if current == count - 1 {
            0
        } else {
            current + 1
        }
    } else if current == 0 {
        count - 1
    } else {
        current - 1
    }
}

fn work_freshness(reported_at: Option<i64>, now: Option<i64>, stale_after: u64) -> WorkFreshness {
    match reported_at
        .zip(now)
        .and_then(|(reported, now)| now.checked_sub(reported))
    {
        Some(age) if age >= 0 => {
            if u64::try_from(age).is_ok_and(|age| age >= stale_after) {
                WorkFreshness::Stale
            } else {
                WorkFreshness::Fresh
            }
        }
        _ => WorkFreshness::Unknown,
    }
}

fn current_unix_time() -> Option<i64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|time| i64::try_from(time.as_secs()).ok())
}

fn timestamp_with_offset(timestamp: i64, offset: i64) -> Option<String> {
    if offset.unsigned_abs() > 86_340 || offset % 60 != 0 {
        return None;
    }
    let adjusted: libc::time_t = timestamp.checked_add(offset)?.try_into().ok()?;
    let mut calendar = std::mem::MaybeUninit::<libc::tm>::uninit();
    // gmtime_r writes the caller-owned buffer and reports conversion failure.
    if unsafe { libc::gmtime_r(&adjusted, calendar.as_mut_ptr()) }.is_null() {
        return None;
    }
    let calendar = unsafe { calendar.assume_init() };
    let year = calendar.tm_year.checked_add(1900)?;
    if !(0..=9999).contains(&year) {
        return None;
    }
    let sign = if offset < 0 { '-' } else { '+' };
    let minutes = offset.unsigned_abs() / 60;
    Some(format!(
        "{year:04}-{:02}-{:02} {:02}:{:02}:{:02} {sign}{:02}:{:02}",
        calendar.tm_mon + 1,
        calendar.tm_mday,
        calendar.tm_hour,
        calendar.tm_min,
        calendar.tm_sec,
        minutes / 60,
        minutes % 60
    ))
}

fn local_offset(timestamp: i64) -> Option<i64> {
    let raw: libc::time_t = timestamp.try_into().ok()?;
    let mut calendar = std::mem::MaybeUninit::<libc::tm>::uninit();
    // localtime_r computes the offset for this instant, including DST.
    if unsafe { libc::localtime_r(&raw, calendar.as_mut_ptr()) }.is_null() {
        return None;
    }
    let calendar = unsafe { calendar.assume_init() };
    Some(calendar.tm_gmtoff as i64)
}

fn format_receipt_time(timestamp: i64) -> Option<String> {
    format_receipt_time_with_offset(timestamp, local_offset(timestamp))
}

fn format_receipt_time_with_offset(timestamp: i64, offset: Option<i64>) -> Option<String> {
    offset
        .and_then(|offset| timestamp_with_offset(timestamp, offset))
        .or_else(|| timestamp_with_offset(timestamp, 0))
}

fn human_duration(seconds: i64) -> String {
    let days = seconds / 86_400;
    let hours = seconds % 86_400 / 3_600;
    let minutes = seconds % 3_600 / 60;
    let seconds = seconds % 60;
    if days > 0 {
        format!("{days}d {hours}h {minutes}m {seconds}s")
    } else if hours > 0 {
        format!("{hours}h {minutes}m {seconds}s")
    } else if minutes > 0 {
        format!("{minutes}m {seconds}s")
    } else {
        format!("{seconds}s")
    }
}

fn receipt_labels(received_at: Option<i64>, now: Option<i64>) -> (String, String) {
    let received = received_at
        .and_then(format_receipt_time)
        .unwrap_or_else(|| "unknown".into());
    let age = received_at
        .zip(now)
        .and_then(|(received, now)| now.checked_sub(received))
        .filter(|age| *age >= 0)
        .map_or_else(|| "unknown".into(), human_duration);
    (received, age)
}

fn project_detail_lines(project: &ProjectRecord, width: usize) -> Vec<String> {
    let owners = project
        .owners
        .as_ref()
        .map(|owners| {
            owners
                .iter()
                .map(|owner| safe(owner))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_else(|| "unknown".into());
    let update = project
        .latest_update
        .as_ref()
        .map_or_else(|| "unknown".to_owned(), |value| safe(value));
    let time = project
        .reported_at
        .and_then(format_receipt_time)
        .unwrap_or_else(|| "unknown".to_owned());
    let decision = project
        .pending_decision
        .map_or_else(|| "none".to_owned(), |id| format!("#{id}"));
    let mut detail = format!("Project: {}\n{}\nOwners: {owners}\nLatest update: {update}\nPending decision: {decision}\nReported: {time}\nAssociated decisions: {}", safe(&project.id), safe(&project.description), project.decision_count);
    if project.status == "completed" || project.final_result.is_some() {
        let result = project
            .final_result
            .as_deref()
            .map_or_else(|| "unreported".into(), safe_multiline);
        let author = project
            .result_author
            .as_deref()
            .map_or_else(|| "unknown".into(), safe);
        detail = format!("Final result: {result}\nReported by: {author}\n{detail}");
    }
    detail
        .lines()
        .flat_map(|line| {
            wrap_visible(line, width.max(1))
                .into_iter()
                .map(|(text, _)| text)
        })
        .collect()
}

fn project_row(project: &ProjectRecord, selected: bool, freshness: &str, width: usize) -> String {
    let status = match project.status.as_str() {
        "in_progress" => "in progress",
        "blocked" => "blocked",
        other => other,
    };
    let suffix = format!(" — {} · {freshness}", safe(status));
    let prefix = format!(
        "{}{:^8} ",
        if selected { ">" } else { " " },
        project.priority
    );
    let available = width.saturating_sub(
        UnicodeWidthStr::width(prefix.as_str()) + UnicodeWidthStr::width(suffix.as_str()),
    );
    let id = safe(&project.id);
    let mut visible = String::new();
    if UnicodeWidthStr::width(id.as_str()) <= available {
        visible.push_str(&id);
    } else if available > 0 {
        for grapheme in id.graphemes(true) {
            if UnicodeWidthStr::width(visible.as_str()) + UnicodeWidthStr::width(grapheme)
                >= available
            {
                break;
            }
            visible.push_str(grapheme);
        }
        visible.push('…');
    }
    format!("{prefix}{visible}{suffix}")
}

fn project_description_row(description: &str, width: usize) -> String {
    let text = safe(description);
    let indent = " ".repeat(width.min(10));
    let available = width.saturating_sub(indent.len());
    if UnicodeWidthStr::width(text.as_str()) <= available {
        return format!("{indent}{text}");
    }
    let mut result = String::new();
    let budget = available.saturating_sub(1);
    let mut used = 0;
    for grapheme in text.graphemes(true) {
        let cells = UnicodeWidthStr::width(grapheme);
        if used + cells > budget {
            break;
        }
        result.push_str(grapheme);
        used += cells;
    }
    if available > 0 {
        result.push('…');
    }
    format!("{indent}{result}")
}

#[derive(serde::Deserialize)]
struct ActiveProjectsPage {
    projects: Vec<ProjectRecord>,
    next_offset: Option<usize>,
}

async fn fetch_active_projects(address: &str) -> Result<Vec<ProjectRecord>> {
    fetch_projects(address, false).await
}

async fn fetch_projects(address: &str, completed: bool) -> Result<Vec<ProjectRecord>> {
    let mut projects = Vec::new();
    let mut offset = 0;
    for _ in 0..1000 {
        let operation = if completed {
            Operation::CompletedProjectsPage { offset }
        } else {
            Operation::ActiveProjectsPage { offset }
        };
        let page: ActiveProjectsPage = serde_json::from_value(
            network::call_with_timeout(address, &operation, READ_TIMEOUT_MS).await?,
        )?;
        projects.extend(page.projects);
        match page.next_offset {
            Some(next) if next > offset => offset = next,
            Some(_) => return Err(crate::error::AppError::InvalidFrame),
            None => {
                // Pages are independent snapshots; retain only one copy if an
                // insertion moves a project across an offset while reading.
                projects.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
                let mut seen = std::collections::HashSet::new();
                projects.retain(|project| seen.insert(project.id.clone()));
                return Ok(projects);
            }
        }
    }
    Err(crate::error::AppError::InvalidFrame)
}

#[derive(Default)]
struct ProjectsPane {
    area: Cell<Option<Rect>>,
    records: Vec<ProjectRecord>,
    selected_id: Option<String>,
    focused: bool,
    completed: bool,
    dirty: bool,
    loading: bool,
    error: Option<String>,
    filter_edit: bool,
    filter: String,
    detail_scroll: usize,
}

impl ProjectsPane {
    fn visible(&self) -> Vec<&ProjectRecord> {
        let query = self.filter.to_lowercase();
        self.records
            .iter()
            .filter(|project| {
                project.id.to_lowercase().contains(&query)
                    || project.description.to_lowercase().contains(&query)
            })
            .collect()
    }

    fn selected<'a>(&self, visible: &[&'a ProjectRecord]) -> Option<(usize, &'a ProjectRecord)> {
        let index = visible
            .iter()
            .position(|project| Some(project.id.as_str()) == self.selected_id.as_deref())
            .unwrap_or(0);
        visible.get(index).map(|project| (index, *project))
    }

    fn move_selection(&mut self, forward: bool, freshness_filter: Option<(u64, WorkFreshness)>) {
        let visible = self.visible();
        let Some((index, _)) = self.selected(&visible) else {
            return;
        };
        let next = if let Some((threshold, wanted)) = freshness_filter {
            let now = current_unix_time();
            visible
                .iter()
                .cycle()
                .skip(index + 1)
                .take(visible.len())
                .find(|project| work_freshness(project.reported_at, now, threshold) == wanted)
                .copied()
        } else {
            visible
                .get(wrapped_selection(index, visible.len(), forward))
                .copied()
        };
        if let Some(project) = next {
            self.selected_id = Some(project.id.clone());
            self.detail_scroll = 0;
        }
    }

    fn move_to_blocked(&mut self) {
        let visible = self.visible();
        let Some((index, _)) = self.selected(&visible) else {
            return;
        };
        let next = visible
            .iter()
            .cycle()
            .skip(index + 1)
            .take(visible.len())
            .find(|project| project.status == "blocked")
            .copied();
        if let Some(project) = next {
            self.selected_id = Some(project.id.clone());
            self.detail_scroll = 0;
        }
    }

    fn render(
        &self,
        frame: &mut ratatui::Frame<'_>,
        area: Rect,
        stale_after: u64,
        disconnected: bool,
    ) {
        let now = current_unix_time();
        let freshness =
            |project: &ProjectRecord| work_freshness(project.reported_at, now, stale_after);
        let stale = self
            .records
            .iter()
            .filter(|project| freshness(project) == WorkFreshness::Stale)
            .count();
        let unknown = self
            .records
            .iter()
            .filter(|project| freshness(project) == WorkFreshness::Unknown)
            .count();
        let name = if self.completed {
            "Completed projects".into()
        } else if disconnected || self.error.is_some() || self.loading && self.records.is_empty() {
            "Projects".into()
        } else {
            format!("Projects · {stale} stale · {unknown} unknown")
        };
        let title = if self.focused {
            format!("[{name}]")
        } else {
            format!("P focus · {name}")
        };
        let label = if disconnected {
            Some("Unavailable: disconnected")
        } else if self.error.is_some() {
            Some("Unavailable · P then R retries")
        } else if self.loading && self.records.is_empty() {
            Some("Loading projects…")
        } else {
            None
        };
        let visible = self.visible();
        let selected = self.selected(&visible);
        let mut lines = Vec::new();
        if let Some(label) = label {
            lines.push(Line::from(label));
        } else if let Some((index, project)) = selected {
            let width = usize::from(area.width.saturating_sub(2));
            let fresh_label = |project: &ProjectRecord| match freshness(project) {
                WorkFreshness::Fresh => "fresh",
                WorkFreshness::Stale => "stale",
                WorkFreshness::Unknown if project.reported_at.is_none() => "unreported",
                WorkFreshness::Unknown => "unknown",
            };
            let row = |project: &ProjectRecord, selected| {
                project_row(
                    project,
                    selected,
                    if self.completed {
                        "result"
                    } else {
                        fresh_label(project)
                    },
                    width,
                )
            };
            if self.focused {
                lines.push(Line::from(row(project, true)));
                lines.push(Line::from(if self.filter_edit {
                    format!("Find project: {}", safe(&self.filter))
                } else {
                    "s stale · u unknown · c completed · /".into()
                }));
                let detail_capacity = usize::from(area.height.saturating_sub(5));
                let detail = project_detail_lines(project, width);
                let start = self
                    .detail_scroll
                    .min(detail.len().saturating_sub(detail_capacity));
                lines.extend(
                    detail
                        .into_iter()
                        .skip(start)
                        .take(detail_capacity)
                        .map(Line::from),
                );
                let actions = match (
                    self.completed,
                    project.reply_source(self.completed).is_some(),
                ) {
                    (false, true) => "b blocked · r reply · Enter · P back",
                    (false, false) => "b blocked · Enter decision · P back",
                    (true, true) => "PgUp/Dn · Enter decision · r reply · P back",
                    (true, false) => "PgUp/Dn · Enter decision · P back",
                };
                lines.push(Line::from(actions));
            } else if area.width < 70 {
                lines.push(Line::from(row(project, true)));
            } else {
                for (position, project) in visible
                    .iter()
                    .enumerate()
                    .skip(index.saturating_sub(1))
                    .take(3)
                {
                    lines.push(Line::from(row(project, position == index)));
                }
            }
        } else if self.filter_edit {
            lines.push(Line::from(format!("Find project: {}", safe(&self.filter))));
        } else if self.focused {
            lines.push(Line::from("No matching projects · / find · c switch"));
        } else {
            lines.push(Line::from("No active projects"));
        }
        frame.render_widget(
            Paragraph::new(lines).block(Block::default().borders(Borders::ALL).title(title)),
            area,
        );
    }
}

#[derive(serde::Deserialize)]
struct AgentStatus {
    agent: String,
    status: Option<String>,
    reported_at: Option<i64>,
}

#[derive(serde::Deserialize)]
struct AgentStatusPage {
    agents: Vec<AgentStatus>,
    next_offset: Option<usize>,
}

#[derive(serde::Deserialize)]
struct SharedWorkReport {
    id: i64,
    #[serde(default)]
    independent_key: Option<String>,
    body: String,
    owners: Option<Vec<String>>,
    status: Option<String>,
    update: Option<String>,
    reported_at: Option<i64>,
    pending_decision: Option<i64>,
}

#[derive(serde::Deserialize)]
struct SharedWorkReportPage {
    items: Vec<SharedWorkReport>,
    next_offset: Option<usize>,
}

#[derive(serde::Deserialize)]
struct IndependentWorkReport {
    work_key: String,
    description: String,
    owners: Option<Vec<String>>,
    status: Option<String>,
    update: String,
    reported_at: i64,
    pending_decision: Option<i64>,
}

#[derive(serde::Deserialize)]
struct IndependentWorkReportPage {
    items: Vec<IndependentWorkReport>,
    next_offset: Option<usize>,
}

fn shared_work_summary(
    work: &SharedWorkReport,
    now: Option<i64>,
    stale_after: u64,
    width: usize,
) -> String {
    let freshness = match work_freshness(work.reported_at, now, stale_after) {
        WorkFreshness::Fresh => "fresh",
        WorkFreshness::Stale => "stale",
        WorkFreshness::Unknown => "unknown",
    };
    let status = work
        .status
        .as_deref()
        .map(safe)
        .unwrap_or_else(|| "unknown".into());
    let key = work
        .independent_key
        .as_ref()
        .map_or_else(|| format!("#{}", work.id), |key| format!("@{}", safe(key)));
    let text = format!("{status} · {freshness} {key} {}", safe(&work.body));
    if UnicodeWidthStr::width(text.as_str()) <= width {
        return text;
    }
    let budget = width.saturating_sub(1);
    let mut used = 0;
    let mut result = String::new();
    for grapheme in text.graphemes(true) {
        let cells = UnicodeWidthStr::width(grapheme);
        if used + cells > budget {
            break;
        }
        result.push_str(grapheme);
        used += cells;
    }
    if width > 0 {
        result.push('…');
    }
    result
}

fn shared_work_detail_text(work: &SharedWorkReport) -> String {
    let owners = work
        .owners
        .as_ref()
        .map(|owners| {
            owners
                .iter()
                .map(|owner| safe(owner))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_else(|| "unknown".into());
    let update = work
        .update
        .as_ref()
        .map_or_else(|| "unknown".into(), |value| safe(value));
    let time = work
        .reported_at
        .and_then(format_receipt_time)
        .unwrap_or_else(|| "unknown".into());
    let decision = work
        .pending_decision
        .map_or_else(|| "none reported or pending".into(), |id| format!("#{id}"));
    format!("{}\nOwners: {owners}\nLatest update: {update}\nReported: {time}\nPending decision: {decision}", safe(&work.body))
}

fn shared_work_detail_lines(work: &SharedWorkReport, width: usize) -> Vec<String> {
    wrap_visible(&shared_work_detail_text(work), width.max(1))
        .into_iter()
        .map(|(text, _)| text)
        .collect()
}

fn display_shared_work<B: Backend>(
    screen: &mut Terminal<B>,
    view: &mut View,
    now: Option<i64>,
) -> Result<()> {
    let area = screen.size()?;
    let Some(overview) = view.overview.as_mut() else {
        return Ok(());
    };
    let detail_lines = overview
        .shared
        .as_ref()
        .and_then(|page| page.items.get(overview.shared_selected))
        .map(|work| {
            wrap_visible(
                &shared_work_detail_text(work),
                usize::from(area.width).max(1),
            )
        })
        .unwrap_or_default();
    if !detail_lines.is_empty() {
        let capacity = (area.height.saturating_sub(10) / 2).max(1);
        let detail_height = area.height.saturating_sub(3).saturating_sub(capacity);
        overview.shared_wheel_max.set(
            detail_lines
                .len()
                .saturating_sub(usize::from(detail_height)),
        );
        let width = usize::from(area.width).max(1);
        let (old_width, anchor, old_scroll) = overview.shared_detail_anchor;
        let moved = overview.shared_detail_scroll != old_scroll;
        let scroll = if old_width != 0 && old_width != width && !moved {
            detail_lines
                .iter()
                .rposition(|(_, start)| *start <= anchor)
                .unwrap_or(0)
        } else {
            overview.shared_detail_scroll
        }
        .min(
            detail_lines
                .len()
                .saturating_sub(usize::from(detail_height)),
        );
        let next_anchor = if old_width == 0 || moved {
            detail_lines.get(scroll).map_or(0, |(_, start)| *start)
        } else {
            anchor
        };
        overview.shared_detail_scroll = scroll;
        overview.shared_detail_anchor = (width, next_anchor, scroll);
    }
    let overview = view
        .overview
        .as_ref()
        .expect("shared overview remains present");
    let selection_area = Rect::new(0, 0, area.width, area.height);
    view.rendered = Some(draw_with_selection_area(
        screen,
        view.mouse_selection.clone(),
        selection_area,
        |frame| {
            let areas = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(1),
                    Constraint::Min(1),
                    Constraint::Length(2),
                ])
                .split(frame.area());
            let header = *areas.first().expect("overview layout has a header");
            let body = *areas.get(1).expect("overview layout has a body");
            let footer = *areas.get(2).expect("overview layout has a footer");
            let more = !view.connection_unavailable
                && !overview.loading
                && !overview.dirty
                && overview.shared_error.is_none()
                && overview
                    .shared
                    .as_ref()
                    .is_some_and(|page| page.next_offset.is_some());
            let title = match (
                overview.completed_work_mode,
                overview.independent_mode,
                more,
            ) {
                (true, true, _) => "Completed independent work",
                (true, false, _) => "Completed shared work",
                (false, true, true) => "In-flight independent work · more pages",
                (false, true, false) => "In-flight independent work",
                (false, false, true) => "In-flight shared work · more pages",
                (false, false, false) => "In-flight shared work",
            };
            let title = if overview.attention_work_state {
                format!("Blocked/unknown · {title}")
            } else if overview.attention_work.is_some() {
                format!("Stale/unknown snapshot · {title}")
            } else {
                title.to_owned()
            };
            frame.render_widget(Paragraph::new(title), header);
            let message = if view.connection_unavailable {
                Some("Unavailable: live connection disconnected.".to_owned())
            } else if overview.loading || overview.dirty {
                Some(
                    if overview.shared_wrap_scan.is_some() {
                        "Finding last work item; press any key to stop."
                    } else if overview.shared_selection_scan.is_some() {
                        "Finding selected work; press any key to stop."
                    } else {
                        "Loading work..."
                    }
                    .to_owned(),
                )
            } else if let Some(error) = &overview.shared_error {
                Some(format!("Unavailable: {}. R retries.", safe(error)))
            } else if overview.shared.is_none() {
                Some("Loading work...".to_owned())
            } else {
                None
            };
            if let Some(message) = message {
                frame.render_widget(Paragraph::new(message).wrap(Wrap { trim: false }), body);
            } else if let Some(page) = &overview.shared {
                if page.items.is_empty() {
                    frame.render_widget(Paragraph::new("No in-flight work on this page."), body);
                } else {
                    let capacity = usize::from(frame.area().height.saturating_sub(10) / 2).max(1);
                    let panes = Layout::default()
                        .direction(Direction::Vertical)
                        .constraints([
                            Constraint::Length(u16::try_from(capacity).unwrap_or(u16::MAX)),
                            Constraint::Min(1),
                        ])
                        .split(body);
                    let list = *panes.first().expect("work layout has a list");
                    let detail = *panes.get(1).expect("work layout has a detail pane");
                    let lines = page
                        .items
                        .iter()
                        .enumerate()
                        .skip(overview.shared_scroll)
                        .take(capacity)
                        .map(|(index, work)| {
                            let prefix = if index == overview.shared_selected {
                                "> "
                            } else {
                                "  "
                            };
                            Line::from(format!(
                                "{prefix}{}",
                                shared_work_summary(
                                    work,
                                    now,
                                    view.stale_after,
                                    usize::from(list.width).saturating_sub(2)
                                )
                            ))
                        })
                        .collect::<Vec<_>>();
                    frame.render_widget(Paragraph::new(lines), list);
                    if page.items.get(overview.shared_selected).is_some() {
                        let lines = detail_lines
                            .iter()
                            .skip(overview.shared_detail_scroll)
                            .take(usize::from(detail.height))
                            .map(|(line, _)| Line::from(line.as_str()))
                            .collect::<Vec<_>>();
                        frame.render_widget(Paragraph::new(lines), detail);
                    }
                }
            }
            frame.render_widget(
                Paragraph::new(
                    "j/k · PgUp/Dn · H decision · B state\nt age · n/b pages · c completed · q",
                ),
                footer,
            );
        },
    )?);
    Ok(())
}

fn agent_status_lines(page: &AgentStatusPage, width: usize) -> Vec<String> {
    agent_status_lines_at(page, width, current_unix_time())
}

fn agent_status_lines_at(page: &AgentStatusPage, width: usize, now: Option<i64>) -> Vec<String> {
    page.agents
        .iter()
        .flat_map(|agent| agent_status_record_lines(agent, width, now))
        .collect()
}

fn agent_status_record_lines(agent: &AgentStatus, width: usize, now: Option<i64>) -> Vec<String> {
    let text = match (&agent.status, agent.reported_at) {
        (Some(status), Some(time)) => {
            let (reported, age) = receipt_labels(Some(time), now);
            format!(
                "{}: age {} · {}\n  Reported: {}",
                safe(&agent.agent),
                age,
                safe(status),
                reported
            )
        }
        (Some(status), None) => {
            format!(
                "{}: age unknown · {}\n  Reported: unknown",
                safe(&agent.agent),
                safe(status)
            )
        }
        _ => format!("{}: unknown (no status report)", safe(&agent.agent)),
    };
    wrap_visible(&text, width.max(1))
        .into_iter()
        .map(|(line, _)| line)
        .collect()
}

fn agent_scroll_after_refresh(
    old: &AgentStatusPage,
    new: &AgentStatusPage,
    width: usize,
    scroll: usize,
    now: Option<i64>,
) -> usize {
    if scroll == 0 {
        return 0;
    }
    let mut start = 0;
    for agent in &old.agents {
        let count = agent_status_record_lines(agent, width, now).len();
        if scroll < start + count {
            let mut new_start = 0;
            for candidate in &new.agents {
                let new_count = agent_status_record_lines(candidate, width, now).len();
                if candidate.agent == agent.agent {
                    return new_start + (scroll - start).min(new_count.saturating_sub(1));
                }
                new_start += new_count;
            }
            break;
        }
        start += count;
    }
    scroll.min(
        agent_status_lines_at(new, width, now)
            .len()
            .saturating_sub(1),
    )
}

fn agent_scroll_anchor(
    page: &AgentStatusPage,
    width: usize,
    scroll: usize,
    now: Option<i64>,
) -> Option<(String, usize)> {
    if scroll == 0 {
        return None;
    }
    let mut start = 0;
    for agent in &page.agents {
        let count = agent_status_record_lines(agent, width, now).len();
        if scroll < start + count {
            return Some((agent.agent.clone(), scroll - start));
        }
        start += count;
    }
    None
}

#[derive(Default)]
struct OverviewView {
    service_build: Option<(String, Option<String>, String)>,
    build_mode: bool,
    counts: Option<OverviewCounts>,
    projects: Option<Vec<ProjectRecord>>,
    objective: Option<PrimaryObjective>,
    counts_error: Option<String>,
    agent_error: Option<String>,
    // Project failures do not invalidate the counts, agent or work views.
    error: Option<String>,
    dirty: bool,
    loading: bool,
    project_mode: bool,
    project_selected: usize,
    project_missing_id: Option<String>,
    project_review_required: bool,
    project_scroll: usize,
    project_detail_scroll: usize,
    agent_mode: bool,
    agent_offset: usize,
    agent_previous: Vec<usize>,
    agent_scroll: usize,
    agent_loaded_offset: Option<usize>,
    agent_selection_scan: Option<AgentSelectionScan>,
    agents: Option<AgentStatusPage>,
    shared_mode: bool,
    completed_work_mode: bool,
    attention_work: Option<(i64, i64)>,
    attention_work_state: bool,
    waiting_mode: bool,
    sources_mode: bool,
    approval_mode: bool,
    approvals: Option<ApprovalPage>,
    approval_offset: usize,
    approval_previous: Vec<usize>,
    approval_selected: usize,
    approval_scroll: usize,
    approval_max: Cell<usize>,
    approval_error: Option<String>,
    approval_confirmation: Option<ApprovalRecord>,
    approval_selection_scan: Option<ApprovalSelectionScan>,
    sources: Option<SourcePage>,
    waiting_offset: usize,
    waiting_previous: Vec<usize>,
    waiting_selected: usize,
    waiting_scroll: usize,
    waiting_wheel_max: Cell<usize>,
    waiting: Option<WaitingPage>,
    waiting_error: Option<String>,
    waiting_selection_scan: Option<WaitingSelectionScan>,
    independent_mode: bool,
    shared_offset: usize,
    shared_previous: Vec<usize>,
    shared_selected: usize,
    shared_scroll: usize,
    shared_detail_scroll: usize,
    shared_wheel_max: Cell<usize>,
    shared_detail_anchor: (usize, usize, usize),
    shared: Option<SharedWorkReportPage>,
    shared_error: Option<String>,
    shared_epoch: u64,
    shared_select_last: bool,
    shared_wrap_scan: Option<usize>,
    shared_selection_scan: Option<WorkSelectionScan>,
}

struct WorkSelectionScan {
    key: (i64, Option<String>),
    original_offset: usize,
    original_previous: Vec<usize>,
    previous: Vec<usize>,
    second_pass: bool,
    pages_seen: usize,
}

#[derive(Clone, PartialEq, Eq)]
enum WaitingSelectionKey {
    Message(i64),
    Source(String),
}

struct WaitingSelectionScan {
    key: WaitingSelectionKey,
    original_offset: usize,
    original_previous: Vec<usize>,
    previous: Vec<usize>,
    pages_seen: usize,
    second_pass: bool,
}

struct ApprovalSelectionScan {
    id: i64,
    original_offset: usize,
    original_previous: Vec<usize>,
    previous: Vec<usize>,
    pages_seen: usize,
    second_pass: bool,
}

struct AgentSelectionScan {
    agent: String,
    line: usize,
    original_offset: usize,
    original_previous: Vec<usize>,
    previous: Vec<usize>,
    pages_seen: usize,
    second_pass: bool,
}

impl OverviewView {
    fn update_approval_page(&mut self, page: ApprovalPage) {
        if let Some(mut scan) = self.approval_selection_scan.take() {
            scan.pages_seen += 1;
            if let Some(position) = page.approvals.iter().position(|item| item.id == scan.id) {
                self.approval_selected = position;
                self.approval_previous = scan.previous;
                self.approvals = Some(page);
                self.approval_error = None;
                return;
            }
            if let Some(next) = page
                .next_offset
                .filter(|next| *next > self.approval_offset)
                .filter(|_| scan.pages_seen < 1000)
            {
                scan.previous.push(self.approval_offset);
                self.approval_offset = next;
            } else if !scan.second_pass && scan.pages_seen < 1000 {
                scan.second_pass = true;
                scan.previous.clear();
                self.approval_offset = 0;
            } else {
                self.approval_offset = scan.original_offset;
                self.approval_previous = scan.original_previous;
                self.approval_error =
                    Some("Selected approval could not be located; R retries, c resets".into());
                return;
            }
            self.approval_selection_scan = Some(scan);
            self.shared_epoch = self.shared_epoch.wrapping_add(1);
            self.dirty = true;
            return;
        }
        let selected = self
            .approvals
            .as_ref()
            .and_then(|old| old.approvals.get(self.approval_selected))
            .map(|item| item.id);
        if let Some(id) = selected {
            if let Some(position) = page.approvals.iter().position(|item| item.id == id) {
                self.approval_selected = position;
            } else {
                self.approval_selection_scan = Some(ApprovalSelectionScan {
                    id,
                    original_offset: self.approval_offset,
                    original_previous: self.approval_previous.clone(),
                    previous: Vec::new(),
                    pages_seen: 0,
                    second_pass: false,
                });
                self.approval_offset = 0;
                self.shared_epoch = self.shared_epoch.wrapping_add(1);
                self.dirty = true;
                return;
            }
        } else {
            self.approval_selected = self
                .approval_selected
                .min(page.approvals.len().saturating_sub(1));
        }
        self.approvals = Some(page);
        self.approval_error = None;
    }

    fn fail_approval_selection(&mut self, error: String) {
        if let Some(scan) = self.approval_selection_scan.take() {
            self.approval_offset = scan.original_offset;
            self.approval_previous = scan.original_previous;
        }
        self.approval_error = Some(error);
    }

    fn update_waiting_selection(
        &mut self,
        selected: Option<WaitingSelectionKey>,
        keys: &[WaitingSelectionKey],
        next: Option<usize>,
    ) -> bool {
        if let Some(mut scan) = self.waiting_selection_scan.take() {
            scan.pages_seen += 1;
            if let Some(position) = keys.iter().position(|key| key == &scan.key) {
                self.waiting_selected = position;
                self.waiting_previous = scan.previous;
                self.waiting_error = None;
                return true;
            }
            if let Some(next) = next
                .filter(|next| *next > self.waiting_offset)
                .filter(|_| scan.pages_seen < 1000)
            {
                scan.previous.push(self.waiting_offset);
                self.waiting_offset = next;
            } else if !scan.second_pass && scan.pages_seen < 1000 {
                scan.second_pass = true;
                scan.previous.clear();
                self.waiting_offset = 0;
            } else {
                self.waiting_offset = scan.original_offset;
                self.waiting_previous = scan.original_previous;
                self.waiting_error =
                    Some("Selected item could not be located; R retries, c resets".into());
                return false;
            }
            self.waiting_selection_scan = Some(scan);
            self.shared_epoch = self.shared_epoch.wrapping_add(1);
            self.dirty = true;
            return false;
        }
        if let Some(key) = selected {
            if let Some(position) = keys.iter().position(|item| item == &key) {
                self.waiting_selected = position;
            } else {
                self.waiting_selection_scan = Some(WaitingSelectionScan {
                    key,
                    original_offset: self.waiting_offset,
                    original_previous: self.waiting_previous.clone(),
                    previous: Vec::new(),
                    pages_seen: 0,
                    second_pass: false,
                });
                self.waiting_offset = 0;
                self.shared_epoch = self.shared_epoch.wrapping_add(1);
                self.dirty = true;
                return false;
            }
        } else {
            self.waiting_selected = self.waiting_selected.min(keys.len().saturating_sub(1));
        }
        self.waiting_error = None;
        true
    }

    fn fail_waiting_selection(&mut self, error: String) {
        if let Some(scan) = self.waiting_selection_scan.take() {
            self.waiting_offset = scan.original_offset;
            self.waiting_previous = scan.original_previous;
        }
        self.waiting_error = Some(error);
    }

    fn update_agents(&mut self, agents: AgentStatusPage, width: usize, now: Option<i64>) {
        if !self.agent_mode {
            self.cancel_agent_scan();
        }
        if let Some(mut scan) = self.agent_selection_scan.take() {
            scan.pages_seen += 1;
            let mut start = 0;
            for agent in &agents.agents {
                let count = agent_status_record_lines(agent, width, now).len();
                if agent.agent == scan.agent {
                    self.agent_scroll = start + scan.line.min(count.saturating_sub(1));
                    self.agent_previous = scan.previous;
                    self.agents = Some(agents);
                    self.agent_loaded_offset = Some(self.agent_offset);
                    self.agent_error = None;
                    return;
                }
                start += count;
            }
            if let Some(next) = agents
                .next_offset
                .filter(|next| *next > self.agent_offset)
                .filter(|_| scan.pages_seen < 1000)
            {
                scan.previous.push(self.agent_offset);
                self.agent_offset = next;
            } else if !scan.second_pass && scan.pages_seen < 1000 {
                scan.second_pass = true;
                scan.previous.clear();
                self.agent_offset = 0;
            } else {
                self.agent_offset = scan.original_offset;
                self.agent_previous = scan.original_previous;
                self.agent_error =
                    Some("Selected agent could not be located; R retries, c resets".into());
                return;
            }
            self.agent_selection_scan = Some(scan);
            self.shared_epoch = self.shared_epoch.wrapping_add(1);
            self.dirty = true;
            return;
        }
        if self.agent_mode && self.agent_loaded_offset == Some(self.agent_offset) {
            if let Some((agent, line)) = self
                .agents
                .as_ref()
                .and_then(|old| agent_scroll_anchor(old, width, self.agent_scroll, now))
            {
                if !agents.agents.iter().any(|item| item.agent == agent) {
                    self.agent_selection_scan = Some(AgentSelectionScan {
                        agent,
                        line,
                        original_offset: self.agent_offset,
                        original_previous: self.agent_previous.clone(),
                        previous: Vec::new(),
                        pages_seen: 0,
                        second_pass: false,
                    });
                    self.agent_offset = 0;
                    self.shared_epoch = self.shared_epoch.wrapping_add(1);
                    self.dirty = true;
                    return;
                }
            }
        }
        self.agent_scroll = if self.agent_loaded_offset == Some(self.agent_offset) {
            self.agents.as_ref().map_or(0, |old| {
                agent_scroll_after_refresh(old, &agents, width, self.agent_scroll, now)
            })
        } else {
            0
        };
        self.agents = Some(agents);
        self.agent_loaded_offset = Some(self.agent_offset);
        self.agent_error = None;
    }

    fn cancel_agent_scan(&mut self) {
        if let Some(scan) = self.agent_selection_scan.take() {
            self.agent_offset = scan.original_offset;
            self.agent_previous = scan.original_previous;
        }
    }

    fn fail_agent_selection(&mut self, error: String) {
        self.cancel_agent_scan();
        self.agent_error = Some(error);
    }

    fn accept_agent_fetch(
        &mut self,
        epoch: u64,
        result: Result<AgentStatusPage>,
        width: usize,
        now: Option<i64>,
    ) {
        if self.shared_epoch != epoch {
            self.dirty = true;
            return;
        }
        match result {
            Ok(agents) => self.update_agents(agents, width, now),
            Err(error) => self.fail_agent_selection(error.to_string()),
        }
    }

    fn invalidate_work_fetch(&mut self) {
        if let Some(scan) = self
            .agent_selection_scan
            .as_mut()
            .filter(|_| self.agent_mode)
        {
            scan.previous.clear();
            scan.pages_seen = 0;
            scan.second_pass = false;
            self.agent_offset = 0;
        }
        if let Some(scan) = self
            .approval_selection_scan
            .as_mut()
            .filter(|_| self.approval_mode)
        {
            scan.previous.clear();
            scan.pages_seen = 0;
            scan.second_pass = false;
            self.approval_offset = 0;
        }
        if let Some(scan) = self
            .waiting_selection_scan
            .as_mut()
            .filter(|_| self.waiting_mode)
        {
            scan.previous.clear();
            scan.pages_seen = 0;
            scan.second_pass = false;
            self.waiting_offset = 0;
        }
        self.cancel_selection_scan();
        if self.shared_wrap_scan.take().is_some() {
            self.shared_previous.clear();
            self.load_work_page(0, false);
        } else {
            self.shared_epoch = self.shared_epoch.wrapping_add(1);
        }
        self.dirty = true;
    }
    fn cancel_selection_scan(&mut self) -> bool {
        let Some(scan) = self.shared_selection_scan.take() else {
            return false;
        };
        self.shared_offset = scan.original_offset;
        self.shared_previous = scan.original_previous;
        self.shared_epoch = self.shared_epoch.wrapping_add(1);
        self.dirty = true;
        true
    }
    fn update_projects(&mut self, projects: Vec<ProjectRecord>) {
        let recovering_missing = self.project_missing_id.is_some();
        let selected = self.project_missing_id.clone().or_else(|| {
            self.projects.as_ref().and_then(|old| {
                old.iter()
                    .filter(|project| project.status != "completed")
                    .nth(self.project_selected)
                    .map(|project| project.id.clone())
            })
        });
        let active: Vec<_> = projects
            .iter()
            .filter(|project| project.status != "completed")
            .collect();
        let position = selected
            .as_ref()
            .and_then(|id| active.iter().position(|project| &project.id == id));
        if selected.is_some() && position.is_none() {
            self.project_detail_scroll = 0;
            self.project_missing_id = selected;
            self.project_review_required = true;
        } else if position.is_some() && recovering_missing {
            self.project_missing_id = None;
            self.project_review_required = false;
        }
        self.project_selected =
            position.unwrap_or_else(|| self.project_selected.min(active.len().saturating_sub(1)));
        let capacity = usize::from(
            terminal::size()
                .map(|(_, rows)| rows)
                .unwrap_or(24)
                .saturating_sub(13)
                / 2,
        )
        .max(1);
        self.project_scroll = self.project_scroll.min(self.project_selected).max(
            self.project_selected
                .saturating_sub(capacity.saturating_sub(1)),
        );
        self.projects = Some(projects);
    }
    fn open_work_kind(&mut self, independent: bool) -> Action {
        if self.shared_mode && self.independent_mode == independent {
            self.shared_mode = false;
            return Action::Redraw;
        }
        self.shared_mode = true;
        self.completed_work_mode = false;
        self.attention_work = None;
        self.attention_work_state = false;
        self.waiting_mode = false;
        self.shared_epoch = self.shared_epoch.wrapping_add(1);
        self.independent_mode = independent;
        self.agent_mode = false;
        self.project_mode = false;
        self.shared_offset = 0;
        self.shared_previous.clear();
        self.shared_selected = 0;
        self.shared_scroll = 0;
        self.shared_detail_scroll = 0;
        self.shared_detail_anchor = (0, 0, 0);
        self.shared = None;
        self.shared_error = None;
        self.shared_select_last = false;
        self.shared_wrap_scan = None;
        self.shared_selection_scan = None;
        self.dirty = true;
        Action::LoadOverview
    }
    fn load_work_page(&mut self, offset: usize, select_last: bool) {
        self.shared_selection_scan = None;
        self.shared_epoch = self.shared_epoch.wrapping_add(1);
        self.shared_offset = offset;
        self.shared_select_last = select_last;
        self.shared = None;
        self.shared_selected = 0;
        self.shared_scroll = 0;
        self.shared_detail_scroll = 0;
        self.shared_detail_anchor = (0, 0, 0);
        self.dirty = true;
    }
    fn update_shared(&mut self, result: Result<SharedWorkReportPage>) {
        if let Some(mut scan) = self.shared_selection_scan.take() {
            match result {
                Ok(page) => {
                    scan.pages_seen += 1;
                    if let Some(position) = page.items.iter().position(|item| {
                        (item.id, &item.independent_key) == (scan.key.0, &scan.key.1)
                    }) {
                        self.shared_selected = position;
                        self.shared_previous = scan.previous;
                        self.shared_scroll = position;
                        self.shared = Some(page);
                        self.shared_error = None;
                    } else if let Some(next) = page.next_offset {
                        if scan.pages_seen >= 1000 {
                            self.shared_offset = scan.original_offset;
                            self.shared_previous = scan.original_previous;
                            self.shared_error = Some(
                                "Selection search stopped after 1000 pages; press R to retry"
                                    .into(),
                            );
                        } else {
                            scan.previous.push(self.shared_offset);
                            self.shared_offset = next;
                            self.shared_epoch = self.shared_epoch.wrapping_add(1);
                            self.shared_selection_scan = Some(scan);
                            self.dirty = true;
                        }
                    } else if !scan.second_pass && scan.pages_seen < 1000 {
                        // Offset pages are independent snapshots. A concurrent
                        // deletion can move the target into a page already
                        // scanned, even if a change hint is missed. Retry once
                        // from the start before reporting an uncertain result.
                        scan.second_pass = true;
                        scan.previous.clear();
                        self.shared_offset = 0;
                        self.shared_epoch = self.shared_epoch.wrapping_add(1);
                        self.shared_selection_scan = Some(scan);
                        self.dirty = true;
                    } else {
                        self.shared_offset = scan.original_offset;
                        self.shared_previous = scan.original_previous;
                        self.shared_error =
                            Some("Selected work could not be located; R retries, q returns".into());
                    }
                }
                Err(error) => {
                    self.shared_offset = scan.original_offset;
                    self.shared_previous = scan.original_previous;
                    self.shared_error = Some(error.to_string());
                }
            }
            return;
        }
        if let Ok(page) = &result {
            let selected = self
                .shared
                .as_ref()
                .and_then(|old| old.items.get(self.shared_selected))
                .map(|item| (item.id, item.independent_key.clone()));
            if !self.shared_select_last
                && self.shared_wrap_scan.is_none()
                && selected.as_ref().is_some_and(|key| {
                    !page
                        .items
                        .iter()
                        .any(|item| (item.id, &item.independent_key) == (key.0, &key.1))
                })
                && (self.shared_offset != 0 || page.next_offset.is_some())
            {
                let key = selected.expect("checked selected key");
                let next = page.next_offset;
                let original_offset = self.shared_offset;
                let original_previous = self.shared_previous.clone();
                let mut scan = WorkSelectionScan {
                    key,
                    original_offset,
                    original_previous,
                    previous: Vec::new(),
                    second_pass: false,
                    pages_seen: 1,
                };
                if original_offset == 0 {
                    scan.previous.push(0);
                    self.shared_offset = next.expect("checked next page");
                } else {
                    self.shared_offset = 0;
                }
                self.shared_epoch = self.shared_epoch.wrapping_add(1);
                self.shared_selection_scan = Some(scan);
                self.shared_error = None;
                self.dirty = true;
                return;
            }
        }
        match result {
            Ok(page) if page.items.is_empty() && self.shared_offset > 0 => {
                self.shared_wrap_scan = None;
                self.shared_select_last = false;
                self.shared_offset = self.shared_previous.pop().unwrap_or(0);
                self.shared_selected = 0;
                self.shared_scroll = 0;
                self.shared_detail_scroll = 0;
                self.shared_detail_anchor = (0, 0, 0);
                self.shared = None;
                self.shared_error = None;
                self.dirty = true;
            }
            Ok(page) => {
                let selected_id = self
                    .shared
                    .as_ref()
                    .and_then(|old| old.items.get(self.shared_selected))
                    .map(|item| (item.id, item.independent_key.clone()));
                self.shared_selected = if self.shared_select_last {
                    page.items.len().saturating_sub(1)
                } else {
                    selected_id
                        .as_ref()
                        .and_then(|key| {
                            page.items.iter().position(|item| {
                                (item.id, &item.independent_key) == (key.0, &key.1)
                            })
                        })
                        .unwrap_or(0)
                };
                self.shared_select_last = false;
                if selected_id
                    != page
                        .items
                        .get(self.shared_selected)
                        .map(|item| (item.id, item.independent_key.clone()))
                {
                    self.shared_detail_scroll = 0;
                    self.shared_detail_anchor = (0, 0, 0);
                }
                let capacity = usize::from(
                    terminal::size()
                        .map(|(_, h)| h)
                        .unwrap_or(24)
                        .saturating_sub(10)
                        / 2,
                )
                .max(1);
                self.shared_scroll = self.shared_scroll.min(self.shared_selected).max(
                    self.shared_selected
                        .saturating_sub(capacity.saturating_sub(1)),
                );
                let next = page.next_offset;
                self.shared = Some(page);
                self.shared_error = None;
                if let Some(scanned) = self.shared_wrap_scan {
                    if let Some(next) = next {
                        if scanned >= 999 {
                            self.shared_wrap_scan = None;
                            self.shared_error =
                                Some("Last-page search stopped after 1000 pages".into());
                        } else {
                            self.shared_wrap_scan = Some(scanned + 1);
                            self.shared_previous.push(self.shared_offset);
                            self.load_work_page(next, true);
                        }
                    } else {
                        self.shared_wrap_scan = None;
                    }
                }
            }
            Err(error) => {
                self.shared_wrap_scan = None;
                self.shared_select_last = false;
                self.shared_error = Some(error.to_string());
            }
        }
    }
    fn accept_shared_fetch(
        &mut self,
        epoch: u64,
        independent: bool,
        offset: usize,
        result: Result<SharedWorkReportPage>,
    ) {
        if self.shared_epoch == epoch
            && self.independent_mode == independent
            && self.shared_offset == offset
        {
            self.update_shared(result);
        } else if self.shared_error.is_none() {
            self.dirty = true;
        }
    }
}

#[derive(serde::Deserialize)]
struct WaitingItem {
    id: i64,
    message: Message,
    state: String,
}

#[derive(serde::Deserialize)]
struct WaitingPage {
    messages: Vec<WaitingItem>,
    next_offset: Option<usize>,
}

#[derive(serde::Deserialize)]
struct SourceFeedback {
    unhelpful: bool,
    note: String,
}

#[derive(serde::Deserialize)]
struct SourceItem {
    source: String,
    messages: u64,
    decisions: u64,
    notices: u64,
    recent_24h: Option<u64>,
    unknown_time: Option<u64>,
    feedback: Option<SourceFeedback>,
}

#[derive(serde::Deserialize)]
struct SourcePage {
    sources: Vec<SourceItem>,
    next_offset: Option<usize>,
}

#[derive(Clone, serde::Deserialize)]
struct ApprovalRecord {
    id: i64,
    participant: String,
    action_class: String,
    report_back: String,
    granted_at: i64,
    revoked_at: Option<i64>,
}

struct ApprovalGrantDraft {
    identity: String,
    fields: [String; 3],
    stage: usize,
    cursor: usize,
    selection_anchor: Option<usize>,
    review_page: usize,
    error: Option<String>,
    rejected: bool,
    confirm_discard: bool,
}

impl ApprovalGrantDraft {
    fn new() -> io::Result<Self> {
        let identity = Composer::with_identity("tui-grant-")?.fields[0].clone();
        Ok(Self {
            identity,
            fields: Default::default(),
            stage: 0,
            cursor: 0,
            selection_anchor: None,
            review_page: 0,
            error: None,
            rejected: false,
            confirm_discard: false,
        })
    }
    fn operation(&self) -> Operation {
        Operation::GrantStandingApproval {
            identity: self.identity.clone(),
            participant: self.fields[0].clone(),
            action_class: self.fields[1].clone(),
            report_back: self.fields[2].clone(),
        }
    }
    fn pages(&self) -> Vec<String> {
        let mut pages = Vec::new();
        let mut page = String::new();
        for (label, value) in [
            ("Participant: ", &self.fields[0]),
            ("\nAction class: ", &self.fields[1]),
            ("\nReport back: ", &self.fields[2]),
            ("\nIdentity: ", &self.identity),
        ] {
            let label_tokens = label.chars().map(|ch| ch.to_string());
            let value_tokens = value.chars().map(|ch| {
                if ch == ' ' {
                    "\\x20".to_owned()
                } else if !ch.is_ascii() {
                    ch.escape_unicode().to_string()
                } else {
                    ch.escape_debug().to_string()
                }
            });
            for token in label_tokens.chain(value_tokens) {
                if page.len() + token.len() > 96 {
                    pages.push(std::mem::take(&mut page));
                }
                page.push_str(&token);
            }
        }
        if !page.is_empty() {
            pages.push(page);
        }
        pages
    }
    fn insert(&mut self, text: &str) {
        if self.stage >= 3 || self.error.is_some() || self.confirm_discard {
            return;
        }
        let field = &mut self.fields[self.stage];
        let old = (field.clone(), self.cursor, self.selection_anchor);
        insert_draft(field, &mut self.cursor, &mut self.selection_anchor, text);
        let limit = if self.stage == 2 { 4096 } else { 256 };
        if field.len() > limit {
            *field = old.0;
            self.cursor = old.1;
            self.selection_anchor = old.2;
        }
    }
}

#[derive(serde::Deserialize)]
struct ApprovalPage {
    approvals: Vec<ApprovalRecord>,
    next_offset: Option<usize>,
}

type OverviewFetch = (
    Result<OverviewCounts>,
    Result<Vec<ProjectRecord>>,
    Option<PrimaryObjective>,
    Result<AgentStatusPage>,
    Result<SharedWorkReportPage>,
    Option<Result<WaitingPage>>,
    Option<Result<SourcePage>>,
    Option<Result<ApprovalPage>>,
    Option<(String, Option<String>, String)>,
    bool,
    usize,
);

fn decode_work_page(
    value: serde_json::Value,
    independent: bool,
    offset: usize,
) -> Result<SharedWorkReportPage> {
    let page: SharedWorkReportPage = if independent {
        let page: IndependentWorkReportPage = serde_json::from_value(value)?;
        SharedWorkReportPage {
            items: page
                .items
                .into_iter()
                .map(|item| SharedWorkReport {
                    id: 0,
                    independent_key: Some(item.work_key),
                    body: item.description,
                    owners: item.owners,
                    status: item.status,
                    update: Some(item.update),
                    reported_at: Some(item.reported_at),
                    pending_decision: item.pending_decision,
                })
                .collect(),
            next_offset: page.next_offset,
        }
    } else {
        serde_json::from_value(value)?
    };
    if page.next_offset.is_some_and(|next| next <= offset) {
        return Err(crate::error::AppError::InvalidFrame);
    }
    Ok(page)
}

fn decode_attention_work_page(
    value: serde_json::Value,
    independent: bool,
    offset: usize,
    as_of: i64,
    stale_after: i64,
) -> Result<SharedWorkReportPage> {
    if as_of < 0
        || stale_after <= 0
        || value
            .get("independent")
            .and_then(serde_json::Value::as_bool)
            != Some(independent)
        || value.get("as_of").and_then(serde_json::Value::as_i64) != Some(as_of)
        || value.get("stale_after").and_then(serde_json::Value::as_i64) != Some(stale_after)
        || value.get("next_offset").is_none()
    {
        return Err(crate::error::AppError::InvalidFrame);
    }
    let page = decode_work_page(value, independent, offset)?;
    if page.items.len() > 100
        || page.next_offset.is_some_and(|next| {
            page.items.is_empty() || offset.checked_add(page.items.len()) != Some(next)
        })
        || page.items.iter().any(|item| {
            let key_valid = if independent {
                item.independent_key
                    .as_deref()
                    .is_some_and(|key| !key.is_empty())
            } else {
                item.id > 0
            };
            !key_valid
                || item
                    .status
                    .as_deref()
                    .is_some_and(|state| !matches!(state, "blocked" | "in_progress"))
                || work_freshness(item.reported_at, Some(as_of), stale_after as u64)
                    == WorkFreshness::Fresh
        })
    {
        return Err(crate::error::AppError::InvalidFrame);
    }
    Ok(page)
}

fn decode_attention_state_work_page(
    value: serde_json::Value,
    independent: bool,
    offset: usize,
) -> Result<SharedWorkReportPage> {
    if value
        .get("independent")
        .and_then(serde_json::Value::as_bool)
        != Some(independent)
        || value.get("next_offset").is_none()
    {
        return Err(crate::error::AppError::InvalidFrame);
    }
    let page = decode_work_page(value, independent, offset)?;
    if page.items.len() > 100
        || page.next_offset.is_some_and(|next| {
            page.items.is_empty() || offset.checked_add(page.items.len()) != Some(next)
        })
        || page.items.iter().any(|item| {
            let key_valid = if independent {
                item.independent_key
                    .as_deref()
                    .is_some_and(|key| !key.is_empty())
            } else {
                item.id > 0
            };
            !key_valid
                || item
                    .status
                    .as_deref()
                    .is_some_and(|state| state != "blocked")
        })
    {
        return Err(crate::error::AppError::InvalidFrame);
    }
    Ok(page)
}

struct WorkReportView {
    offset: usize,
    independent: bool,
    completed: bool,
    attention: Option<(i64, i64)>,
    state_attention: bool,
}

async fn fetch_overview(
    address: &str,
    agent_offset: usize,
    work: WorkReportView,
    waiting_offset: Option<usize>,
    sources_mode: bool,
    approval_offset: Option<usize>,
) -> OverviewFetch {
    let agent_operation = Operation::AgentStatusPage {
        offset: agent_offset,
    };
    let WorkReportView {
        offset: shared_offset,
        independent,
        completed,
        attention,
        state_attention,
    } = work;
    let shared_operation = if state_attention {
        Operation::AttentionWorkStatePage {
            independent,
            offset: shared_offset,
        }
    } else if let Some((as_of, stale_after)) = attention {
        Operation::AttentionWorkPage {
            independent,
            as_of,
            stale_after,
            offset: shared_offset,
        }
    } else if completed {
        Operation::CompletedWorkPage {
            independent,
            offset: shared_offset,
        }
    } else if independent {
        Operation::IndependentWorkPage {
            offset: shared_offset,
        }
    } else {
        Operation::SharedWorkReportsPage {
            offset: shared_offset,
        }
    };
    let (counts, projects, objective, agents, shared, waiting, sources, approvals, identity) = tokio::join!(
        network::call_with_timeout(address, &Operation::Overview, READ_TIMEOUT_MS),
        fetch_active_projects(address),
        network::call_with_timeout(address, &Operation::PrimaryObjective, READ_TIMEOUT_MS),
        network::call_with_timeout(address, &agent_operation, READ_TIMEOUT_MS),
        network::call_with_timeout(address, &shared_operation, READ_TIMEOUT_MS),
        async {
            if let Some(offset) = waiting_offset.filter(|_| !sources_mode) {
                Some(
                    network::call_with_timeout(
                        address,
                        &Operation::UnansweredMessagesPage { offset },
                        READ_TIMEOUT_MS,
                    )
                    .await
                    .and_then(|value| {
                        let page: WaitingPage = serde_json::from_value(value)?;
                        if page.next_offset.is_some_and(|next| next <= offset)
                            || page.messages.iter().any(|item| {
                                item.id <= 0
                                    || item.state != "awaiting_response"
                                    || !item.message.expects_reply
                                    || !matches!(item.message.target, Target::Participant { .. })
                            })
                        {
                            return Err(crate::error::AppError::InvalidFrame);
                        }
                        Ok(page)
                    }),
                )
            } else {
                None
            }
        },
        async {
            if let Some(offset) = waiting_offset.filter(|_| sources_mode) {
                Some(
                    network::call_with_timeout(
                        address,
                        &Operation::SourceAttentionPage { offset },
                        READ_TIMEOUT_MS,
                    )
                    .await
                    .and_then(|value| {
                        let page: SourcePage = serde_json::from_value(value)?;
                        if page.next_offset.is_some_and(|next| next <= offset)
                            || page.sources.iter().any(|item| item.source.is_empty())
                        {
                            return Err(crate::error::AppError::InvalidFrame);
                        }
                        Ok(page)
                    }),
                )
            } else {
                None
            }
        },
        async {
            if let Some(offset) = approval_offset {
                Some(
                    network::call_with_timeout(
                        address,
                        &Operation::StandingApprovalsPage { offset },
                        READ_TIMEOUT_MS,
                    )
                    .await
                    .and_then(|value| {
                        let page: ApprovalPage = serde_json::from_value(value)?;
                        if page.next_offset.is_some_and(|next| next <= offset)
                            || page.approvals.iter().any(|item| {
                                item.id <= 0
                                    || item.participant.trim().is_empty()
                                    || item.action_class.trim().is_empty()
                                    || item.report_back.trim().is_empty()
                            })
                        {
                            return Err(crate::error::AppError::InvalidFrame);
                        }
                        Ok(page)
                    }),
                )
            } else {
                None
            }
        },
        network::call_with_timeout(address, &Operation::ServiceInfo, READ_TIMEOUT_MS)
    );
    let counts = counts.and_then(|value| Ok(serde_json::from_value(value)?));
    let agents = agents.and_then(|agents| {
        let agents: AgentStatusPage = serde_json::from_value(agents)?;
        if agents.next_offset.is_some_and(|next| next <= agent_offset) {
            return Err(crate::error::AppError::InvalidFrame);
        }
        Ok(agents)
    });
    let shared = shared.and_then(|value| {
        if state_attention {
            decode_attention_state_work_page(value, independent, shared_offset)
        } else {
            match attention {
                Some((as_of, stale_after)) => decode_attention_work_page(
                    value,
                    independent,
                    shared_offset,
                    as_of,
                    stale_after,
                ),
                None => decode_work_page(value, independent, shared_offset),
            }
        }
    });
    let identity = identity.ok().and_then(|info| {
        if info.get("service").and_then(serde_json::Value::as_str) != Some("aviary") {
            return None;
        }
        let build = info
            .get("build")
            .and_then(crate::build_info::from_service)?;
        Some((
            build.version.to_owned(),
            build.revision.map(str::to_owned),
            build.source_state.to_owned(),
        ))
    });
    (
        counts,
        projects,
        objective
            .ok()
            .and_then(|value| serde_json::from_value::<PrimaryObjective>(value).ok())
            .filter(|objective| objective.revision >= 0),
        agents,
        shared,
        waiting,
        sources,
        approvals,
        identity,
        independent,
        shared_offset,
    )
}

#[derive(Default)]
struct SearchView {
    query: String,
    source_exact: Option<String>,
    operator_review: bool,
    review_attention_only: bool,
    cursor: usize,
    selection_anchor: Option<usize>,
    editing: bool,
    loading: bool,
    after: Option<SearchCursor>,
    previous: Vec<Option<SearchCursor>>,
    page: Option<SearchPage>,
    selected: usize,
    error: Option<String>,
    select_last: bool,
    wrap_scan: Option<usize>,
    refresh_target: Option<SearchCursor>,
    refresh_pages: usize,
}

impl SearchView {
    fn accept_page(&mut self, page: SearchPage) -> Option<SearchCursor> {
        self.loading = false;
        if let Some(target) = self.refresh_target {
            if let Some(position) = page
                .items
                .iter()
                .position(|item| item.kind == target.kind && item.id == target.id)
            {
                self.selected = position;
                self.refresh_target = None;
                self.refresh_pages = 0;
                self.select_last = false;
                self.page = Some(page);
                self.error = None;
                return None;
            }
            if self.operator_review && self.review_attention_only {
                self.refresh_target = None;
                self.refresh_pages = 0;
                self.selected = 0;
                self.select_last = false;
                self.page = Some(page);
                self.error = None;
                return None;
            }
            let after_target = page
                .items
                .last()
                .is_some_and(|item| (item.kind.rank(), item.id) < (target.kind.rank(), target.id));
            if after_target && self.refresh_pages < 999 {
                if let Some(next) = page.next_after {
                    self.previous.push(self.after);
                    self.after = Some(next);
                    self.refresh_pages += 1;
                    self.page = Some(page);
                    self.loading = true;
                    return Some(next);
                }
            }
            self.refresh_target = None;
            self.refresh_pages = 0;
            self.page = Some(page);
            self.error =
                Some("Selected result moved or no longer matches; press R to retry".into());
            return None;
        }
        if self.wrap_scan.is_some() && page.items.is_empty() {
            self.wrap_scan = None;
            self.page = None;
            self.error = Some("Search changed during last-page traversal; press R to retry".into());
            return None;
        }
        self.selected = if self.select_last {
            page.items.len().saturating_sub(1)
        } else {
            0
        };
        self.select_last = false;
        let next = page.next_after;
        self.page = Some(page);
        self.error = None;
        if let Some(scanned) = self.wrap_scan {
            if let Some(next) = next {
                if scanned >= 999 {
                    self.wrap_scan = None;
                    self.error = Some("Last-page search stopped after 1000 pages".into());
                } else {
                    self.wrap_scan = Some(scanned + 1);
                    self.previous.push(self.after);
                    self.after = Some(next);
                    self.select_last = true;
                    self.loading = true;
                    return Some(next);
                }
            } else {
                self.wrap_scan = None;
            }
        }
        None
    }
}

#[derive(serde::Deserialize)]
struct GroupMember {
    id: i64,
    request: crate::protocol::DecisionRequest,
    answer: Option<serde_json::Value>,
    #[serde(default)]
    operator_seen: Option<crate::protocol::OperatorSeen>,
}

#[derive(serde::Deserialize)]
struct GroupPage {
    id: i64,
    members: Vec<GroupMember>,
    next_offset: Option<usize>,
}

struct GroupView {
    id: i64,
    offset: usize,
    previous: Vec<usize>,
    selected: usize,
    page: Option<GroupPage>,
    loading: bool,
    needs_load: bool,
    epoch: u64,
    error: Option<String>,
    select_last: bool,
    wrap_scan: Option<usize>,
}

impl GroupView {
    fn load(&mut self, offset: usize, select_last: bool) {
        self.offset = offset;
        self.select_last = select_last;
        self.page = None;
        self.loading = true;
        self.needs_load = true;
        self.epoch = self.epoch.wrapping_add(1);
    }

    fn accept_page(&mut self, page: GroupPage) {
        if self.wrap_scan.is_some() && page.members.is_empty() {
            self.wrap_scan = None;
            self.loading = false;
            self.page = None;
            self.error = Some("Group changed during last-page search; press R to retry".into());
            return;
        }
        let selected_id = self
            .page
            .as_ref()
            .and_then(|old| old.members.get(self.selected))
            .map(|member| member.id);
        self.selected = if self.select_last {
            page.members.len().saturating_sub(1)
        } else {
            selected_id
                .and_then(|id| page.members.iter().position(|member| member.id == id))
                .unwrap_or(0)
        };
        self.select_last = false;
        let next = page.next_offset;
        self.page = Some(page);
        self.error = None;
        self.loading = false;
        if let Some(scanned) = self.wrap_scan {
            if let Some(next) = next {
                if scanned >= 999 {
                    self.wrap_scan = None;
                    self.error = Some("Last-page search stopped after 1000 pages".into());
                } else {
                    self.wrap_scan = Some(scanned + 1);
                    self.previous.push(self.offset);
                    self.load(next, true);
                }
            } else {
                self.wrap_scan = None;
            }
        }
    }
}

async fn fetch_group(address: &str, id: i64, offset: usize) -> Result<GroupPage> {
    let page: GroupPage = serde_json::from_value(
        network::call_with_timeout(
            address,
            &Operation::DecisionGroupPage {
                id,
                offset,
                include_seen: true,
            },
            READ_TIMEOUT_MS,
        )
        .await?,
    )?;
    if page.id != id
        || page.next_offset.is_some_and(|next| next <= offset)
        || page.members.iter().any(|member| {
            member.id <= 0
                || member.request.validate().is_err()
                || !valid_operator_seen(member.operator_seen.as_ref())
        })
    {
        return Err(crate::error::AppError::InvalidFrame);
    }
    Ok(page)
}

struct SuspendedAnswer {
    request: PendingRequest,
    text: String,
    cursor: usize,
    selection_anchor: Option<usize>,
    offset: usize,
    previous: Vec<usize>,
    scroll: usize,
    anchor: (usize, usize, usize),
    follow_answer: bool,
}

async fn fetch_search(
    address: &str,
    query: String,
    after: Option<SearchCursor>,
    source_exact: Option<String>,
    operator_review: bool,
    review_attention_only: bool,
) -> Result<SearchPage> {
    let operation = match (&source_exact, operator_review) {
        (_, true) => Operation::OperatorReviewPage {
            after,
            attention_only: review_attention_only,
        },
        (Some(source), false) => Operation::SourceRecordsPage {
            source: source.clone(),
            after,
        },
        (None, false) => Operation::SearchRecords { query, after },
    };
    let value = network::call_with_timeout(address, &operation, READ_TIMEOUT_MS).await?;
    if operator_review
        && review_attention_only
        && value
            .get("attention_filter_applied")
            .and_then(serde_json::Value::as_bool)
            != Some(true)
    {
        return Err(crate::error::AppError::Task(
            "Inspection filter unavailable; upgrade the service".into(),
        ));
    }
    if source_exact.as_ref().is_some_and(|source| {
        value.get("source").and_then(serde_json::Value::as_str) != Some(source.as_str())
    }) {
        return Err(crate::error::AppError::InvalidFrame);
    }
    if operator_review
        && value
            .get("items")
            .and_then(serde_json::Value::as_array)
            .is_none_or(|items| {
                items.iter().any(|item| {
                    let revision = item.get("revision").and_then(serde_json::Value::as_i64);
                    let seen = item.get("seen_revision");
                    let state = item.get("state").and_then(serde_json::Value::as_str);
                    let valid = revision.is_some_and(|revision| {
                        revision > 0
                            && match seen {
                                Some(value) if value.is_null() => state == Some("unseen"),
                                Some(value) => value.as_i64().is_some_and(|seen| {
                                    seen > 0
                                        && seen <= revision
                                        && state
                                            == Some(if seen == revision {
                                                "seen"
                                            } else {
                                                "changed"
                                            })
                                }),
                                None => false,
                            }
                    });
                    !valid || item.get("context").and_then(serde_json::Value::as_str) != state
                })
            })
    {
        return Err(crate::error::AppError::InvalidFrame);
    }
    let page: SearchPage = serde_json::from_value(value)?;
    if let Some(source) = &source_exact {
        let expected: String = source.chars().take(160).collect();
        if page.items.iter().any(|item| item.sender != expected) {
            return Err(crate::error::AppError::InvalidFrame);
        }
    }
    let key = |item: &SearchItem| (item.kind.rank(), item.id);
    if page.items.len() > 25
        || page.items.iter().any(|item| {
            item.id <= 0
                || (operator_review
                    && !matches!(item.context.as_str(), "unseen" | "seen" | "changed"))
                || (operator_review && review_attention_only && item.context == "seen")
                || after.is_some_and(|cursor| key(item) <= (cursor.kind.rank(), cursor.id))
        })
        || page.items.windows(2).any(|pair| {
            pair.first()
                .zip(pair.last())
                .is_some_and(|(a, b)| key(a) >= key(b))
        })
        || page.next_after.is_some_and(|next| {
            page.items
                .last()
                .is_none_or(|item| item.id != next.id || item.kind != next.kind)
        })
    {
        return Err(crate::error::AppError::InvalidFrame);
    }
    Ok(page)
}

struct HistoryView {
    kind: HistoryKind,
    id: i64,
    root_first: bool,
    section: usize,
    offset: usize,
    previous: Vec<usize>,
    items: Vec<serde_json::Value>,
    audience_size: Option<u64>,
    operator_seen: Option<crate::protocol::OperatorSeen>,
    next_offset: Option<usize>,
    scroll: Cell<usize>,
    anchor: Cell<(usize, usize, usize)>,
    max_scroll: Cell<usize>,
    loading: bool,
    needs_load: bool,
    error: Option<String>,
    preparing_correction: bool,
    correction_error: Option<String>,
}
impl HistoryView {
    fn new(kind: HistoryKind, id: i64) -> Self {
        Self {
            kind,
            id,
            root_first: kind == HistoryKind::Notice,
            section: if kind == HistoryKind::Notice { 2 } else { 0 },
            offset: 0,
            previous: Vec::new(),
            items: Vec::new(),
            audience_size: None,
            operator_seen: None,
            next_offset: None,
            scroll: Cell::new(0),
            anchor: Cell::new((0, 0, 0)),
            max_scroll: Cell::new(0),
            loading: true,
            needs_load: true,
            error: None,
            preparing_correction: false,
            correction_error: None,
        }
    }
    fn reply_target(&self) -> Option<String> {
        if self.kind != HistoryKind::Message || self.loading || self.error.is_some() {
            return None;
        }
        let root = self
            .items
            .iter()
            .find(|item| item.get("id").and_then(serde_json::Value::as_i64) == Some(self.id))?;
        let payload = root.get("message")?;
        let message: Message = serde_json::from_value(payload.clone()).ok()?;
        if message.expects_reply
            && matches!(message.target, Target::Participant {ref name} if name == "operator")
        {
            Some(message.sender)
        } else {
            None
        }
    }

    fn reload(&mut self) {
        self.offset = 0;
        self.items.clear();
        self.audience_size = None;
        self.operator_seen = None;
        self.next_offset = None;
        self.scroll.set(0);
        self.anchor.set((0, 0, 0));
        self.max_scroll.set(0);
        self.loading = true;
        self.needs_load = true;
        self.error = None;
    }
}

// Crossterm emits indexed-color SGR even for its named basic colors. Convert
// only the two accents used by this interface to their eight-color equivalents.
// Buffer through flush so a sequence split across Write calls is still intact.
struct BasicColorWriter<W> {
    inner: W,
    pending: Vec<u8>,
}
impl<W: Write> Write for BasicColorWriter<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.pending.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        let mut result = Vec::with_capacity(self.pending.len());
        let mut pos = 0;
        while pos < self.pending.len() {
            let rest = &self.pending[pos..];
            let mut replaced = false;
            for (indexed, basic) in [
                (b"\x1b[38;5;6".as_slice(), b"\x1b[36".as_slice()),
                (b"\x1b[38;5;3".as_slice(), b"\x1b[33".as_slice()),
                (b"\x1b[38;5;11".as_slice(), b"\x1b[33".as_slice()),
            ] {
                if rest.starts_with(indexed) && matches!(rest.get(indexed.len()), Some(b'm' | b';'))
                {
                    result.extend_from_slice(basic);
                    pos += indexed.len();
                    replaced = true;
                    break;
                }
            }
            if !replaced {
                result.push(self.pending[pos]);
                pos += 1;
            }
        }
        self.inner.write_all(&result)?;
        self.pending.clear();
        self.inner.flush()
    }
}

// Restore the terminal and stop the input thread on every ordinary exit path.
struct TerminalGuard {
    input: Option<tokio::task::JoinHandle<()>>,
}
impl Drop for TerminalGuard {
    fn drop(&mut self) {
        if let Some(input) = &self.input {
            input.abort();
        }
        let _ = execute!(
            io::stdout(),
            DisableBracketedPaste,
            DisableMouseCapture,
            terminal::LeaveAlternateScreen,
            SetCursorStyle::DefaultUserShape,
            Show
        );
        let _ = terminal::disable_raw_mode();
        let _ = io::stdout().flush();
    }
}

async fn tmux_output(args: &[&str]) -> Result<String> {
    let mut command = tokio::process::Command::new("tmux");
    command.args(args).kill_on_drop(true);
    let output = time::timeout(Duration::from_secs(2), command.output())
        .await
        .map_err(|_| crate::error::AppError::Task("tmux did not respond".into()))??;
    if !output.status.success() {
        return Err(crate::error::AppError::Task(
            "tmux target unavailable; check the reference and session".into(),
        ));
    }
    String::from_utf8(output.stdout).map_err(|_| crate::error::AppError::InvalidFrame)
}

async fn open_tmux_workspace(context: &str) -> Result<()> {
    let reference = if context.starts_with("tmux-pane:") {
        context
    } else {
        let mut references = context
            .lines()
            .filter_map(|line| line.strip_prefix("aviary-workspace="));
        let reference = references.next().ok_or_else(|| {
            crate::error::AppError::Task("no supported workspace reference in context".into())
        })?;
        if references.next().is_some() {
            return Err(crate::error::AppError::Task(
                "multiple workspace references are ambiguous".into(),
            ));
        }
        reference
    };
    let mut fields = reference.split(':');
    let prefix = fields.next();
    let start = fields.next();
    let pane = fields.next();
    let pid = fields.next();
    let digits = |value: &str| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit());
    if prefix != Some("tmux-pane")
        || fields.next().is_some()
        || !start.is_some_and(digits)
        || !pid.is_some_and(digits)
        || !pane
            .and_then(|pane| pane.strip_prefix('%'))
            .is_some_and(digits)
    {
        return Err(crate::error::AppError::Task(
            "unsupported workspace reference; expected tmux-pane:<server-start>:%<pane>:<pane-pid>"
                .into(),
        ));
    }
    let source = std::env::var("TMUX_PANE").map_err(|_| {
        crate::error::AppError::Task("open Aviary inside the source tmux session".into())
    })?;
    if !source.strip_prefix('%').is_some_and(digits) || std::env::var_os("TMUX").is_none() {
        return Err(crate::error::AppError::Task(
            "current tmux session unavailable".into(),
        ));
    }
    let clients = tmux_output(&["list-clients", "-F", "#{client_tty}\t#{pane_id}"]).await?;
    let clients: Vec<_> = clients
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(tty, active)| tty.starts_with("/dev/") && *active == source)
        .collect();
    let [(client_tty, _)] = clients.as_slice() else {
        return Err(crate::error::AppError::Task(
            "workspace navigation requires exactly one tmux client viewing Aviary".into(),
        ));
    };
    let panes = tmux_output(&[
        "list-panes",
        "-s",
        "-t",
        &source,
        "-F",
        "#{pane_id}\t#{pane_pid}\t#{start_time}",
    ])
    .await?;
    let target = pane.expect("validated pane reference");
    let found = panes.lines().any(|line| {
        let mut parts = line.split('\t');
        parts.next() == Some(target)
            && parts.next() == pid
            && parts.next() == start
            && parts.next().is_none()
    });
    if !found {
        return Err(crate::error::AppError::Task(
            "workspace unavailable or not in the current tmux session".into(),
        ));
    }
    tmux_output(&["switch-client", "-c", client_tty, "-t", target]).await?;
    Ok(())
}

fn spawn_terminal_input(sender: mpsc::Sender<io::Result<Event>>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut events = EventStream::new();
        while let Some(event) = events.next().await {
            if sender.send(event).await.is_err() {
                break;
            }
        }
    })
}

async fn edit_in_external_editor(
    draft: &str,
    interrupt: &mut tokio::signal::unix::Signal,
    terminate: &mut tokio::signal::unix::Signal,
) -> (io::Result<String>, bool) {
    let mut interrupted = false;
    let result = edit_in_external_editor_inner(draft, interrupt, terminate, &mut interrupted).await;
    (result, interrupted)
}

async fn transcribe_draft(
    interrupt: &mut tokio::signal::unix::Signal,
    terminate: &mut tokio::signal::unix::Signal,
) -> (io::Result<String>, bool) {
    use tokio::io::AsyncReadExt;
    let setup = async {
        let executable = std::env::var_os("AVIARY_TRANSCRIBER")
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "set AVIARY_TRANSCRIBER to an executable",
                )
            })?;
        let child = tokio::process::Command::new(executable)
            .stdin(Stdio::inherit())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()?;
        Ok::<_, io::Error>(child)
    }
    .await;
    let mut child = match setup {
        Ok(child) => child,
        Err(error) => return (Err(error), false),
    };
    let Some(stdout) = child.stdout.take() else {
        return (
            Err(io::Error::other("transcriber output unavailable")),
            false,
        );
    };
    let operation = async {
        let mut bytes = Vec::new();
        stdout
            .take(crate::protocol::MAX_MESSAGE_BYTES + 1)
            .read_to_end(&mut bytes)
            .await?;
        if bytes.len() as u64 > crate::protocol::MAX_MESSAGE_BYTES {
            return Err(io::Error::other("transcription exceeds 1 MiB"));
        }
        if !child.wait().await?.success() {
            return Err(io::Error::other("transcriber canceled or failed"));
        }
        String::from_utf8(bytes).map_err(|_| io::Error::other("transcription is not UTF-8"))
    };
    tokio::select! {
        result = operation => (result, false),
        _ = interrupt.recv() => (Err(io::Error::new(io::ErrorKind::Interrupted, "transcription interrupted")), true),
        _ = terminate.recv() => (Err(io::Error::new(io::ErrorKind::Interrupted, "transcription terminated")), true),
    }
}

async fn edit_in_external_editor_inner(
    draft: &str,
    interrupt: &mut tokio::signal::unix::Signal,
    terminate: &mut tokio::signal::unix::Signal,
    interrupted: &mut bool,
) -> io::Result<String> {
    use std::os::unix::fs::OpenOptionsExt;
    let editor = std::env::var_os("VISUAL")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("EDITOR").filter(|v| !v.is_empty()))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "set VISUAL or EDITOR to an executable",
            )
        })?;
    let mut random = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    let name = random
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let path = std::env::temp_dir().join(format!("aviary-draft-{name}"));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    let result = async {
        file.write_all(draft.as_bytes())?;
        drop(file);
        let mut child = tokio::process::Command::new(editor)
            .arg(&path)
            .kill_on_drop(true)
            .spawn()?;
        let status = tokio::select! {
            result = child.wait() => result?,
            _ = interrupt.recv() => {
                *interrupted = true;
                let _ = child.kill().await;
                return Err(io::Error::new(io::ErrorKind::Interrupted, "editor interrupted"));
            }
            _ = terminate.recv() => {
                *interrupted = true;
                let _ = child.kill().await;
                return Err(io::Error::new(io::ErrorKind::Interrupted, "editor terminated"));
            }
        };
        if !status.success() {
            return Err(io::Error::other("editor canceled or exited unsuccessfully"));
        }
        let mut bytes = Vec::new();
        std::fs::File::open(&path)?
            .take(crate::protocol::MAX_MESSAGE_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > crate::protocol::MAX_MESSAGE_BYTES {
            return Err(io::Error::other("edited draft exceeds 1 MiB"));
        }
        String::from_utf8(bytes).map_err(|_| io::Error::other("edited draft is not UTF-8"))
    }
    .await;
    let cleanup = std::fs::remove_file(&path);
    match (result, cleanup) {
        (Ok(text), Ok(())) => Ok(text),
        (Err(error), _) | (Ok(_), Err(error)) => Err(error),
    }
}

#[derive(Default)]
struct Composer {
    reply_to: Option<i64>,
    handle_reply: bool,
    followup: Option<(HistoryKind, i64)>,
    project_reply: Option<i64>,
    supersede: bool,
    clarification: bool,
    proposal: Option<ProposalDraft>,
    correction: Option<CorrectionTarget>,
    source_feedback: Option<(String, bool)>,
    shared_work: bool,
    stage: usize,
    review_page: usize,
    fields: [String; 4],
    error: Option<String>,
    cursor: usize,
    selection_anchor: Option<usize>,
    confirm_discard: bool,
    target_draft: Option<String>,
    target_edit_field: usize,
    routing_review: bool,
    target_cursor: usize,
    target_selection_anchor: Option<usize>,
    destination_review: Option<usize>,
}

struct ProposalDraft {
    fields: [String; 7],
    stage: usize,
    review_page: usize,
    validation_error: Option<String>,
}

impl ProposalDraft {
    fn new(request: &crate::protocol::DecisionRequest) -> serde_json::Result<Self> {
        Ok(Self {
            fields: [
                request.question.clone(),
                serde_json::to_string(&request.explanation)?,
                serde_json::to_string(&request.context)?,
                serde_json::to_string(&request.action_detail)?,
                serde_json::to_string(&request.options)?,
                serde_json::to_string(&request.recommendation)?,
                serde_json::to_string(&request.reason)?,
            ],
            stage: 0,
            review_page: 0,
            validation_error: None,
        })
    }
    fn proposal(&self) -> std::result::Result<DecisionProposal, String> {
        let parse = |i: usize| {
            serde_json::from_str::<serde_json::Value>(&self.fields[i]).map_err(|e| e.to_string())
        };
        let proposal = DecisionProposal {
            question: self.fields[0].clone(),
            explanation: serde_json::from_value(parse(1)?).map_err(|e| e.to_string())?,
            context: serde_json::from_value(parse(2)?).map_err(|e| e.to_string())?,
            action_detail: serde_json::from_value(parse(3)?).map_err(|e| e.to_string())?,
            options: serde_json::from_value(parse(4)?).map_err(|e| e.to_string())?,
            recommendation: serde_json::from_value(parse(5)?).map_err(|e| e.to_string())?,
            reason: serde_json::from_value(parse(6)?).map_err(|e| e.to_string())?,
        };
        proposal.validate().map_err(|e| e.to_string())?;
        Ok(proposal)
    }
}

struct CorrectionTarget {
    decision_id: i64,
    recipient: String,
    original: String,
}

async fn fetch_correction_target(address: &str, decision_id: i64) -> Result<CorrectionTarget> {
    let result = fetch_history(address, HistoryKind::Decision, decision_id, 0, 0, true).await?;
    let root = result
        .items
        .first()
        .filter(|item| item.get("id").and_then(serde_json::Value::as_i64) == Some(decision_id))
        .ok_or(crate::error::AppError::InvalidFrame)?;
    let recipient = root
        .get("request")
        .and_then(|request| request.get("agent"))
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or(crate::error::AppError::InvalidFrame)?;
    let answer = root
        .get("answer")
        .ok_or(crate::error::AppError::InvalidFrame)?;
    if answer.is_null() {
        return Err(crate::error::AppError::Task(
            "Decision has no answer to correct".into(),
        ));
    }
    let original = answer
        .get("value")
        .and_then(serde_json::Value::as_str)
        .ok_or(crate::error::AppError::InvalidFrame)?;
    Ok(CorrectionTarget {
        decision_id,
        recipient: recipient.into(),
        original: original.into(),
    })
}

impl Composer {
    fn named_destination(&self) -> Option<&str> {
        if let Some((source, _)) = &self.source_feedback {
            Some(source)
        } else if let Some(target) = &self.correction {
            Some(&target.recipient)
        } else if self.shared_work || self.fields[2].is_empty() {
            None
        } else {
            Some(&self.fields[2])
        }
    }
    fn destination_pages(&self) -> Vec<String> {
        let reviewed = if self.routing_review {
            format!(
                "Identity: {}\nChannel: {}\nRecipient: {}",
                self.fields[0],
                self.fields[1],
                if self.fields[2].is_empty() {
                    "(group)"
                } else {
                    &self.fields[2]
                }
            )
        } else {
            self.named_destination().unwrap_or("").to_owned()
        };
        let escaped: String = reviewed
            .chars()
            .map(|ch| {
                if ch == ' ' {
                    "\\x20".to_owned()
                } else if !ch.is_ascii() {
                    ch.escape_unicode().to_string()
                } else {
                    ch.escape_debug().to_string()
                }
            })
            .collect();
        // The escaped form is ASCII. Keep each page small enough for the
        // minimum supported 40x12 terminal, including status and controls;
        // a fixed size also keeps page boundaries stable across resize.
        const RECIPIENT_PAGE_CHARS: usize = 114;
        if escaped.is_empty() {
            return vec![String::new()];
        }
        let chars: Vec<char> = escaped.chars().collect();
        chars
            .chunks(RECIPIENT_PAGE_CHARS)
            .map(|page| page.iter().collect())
            .collect()
    }
    fn instruction() -> io::Result<Self> {
        Self::with_identity("tui-")
    }
    fn followup(kind: HistoryKind, id: i64, agent: String) -> io::Result<Self> {
        let mut composer = Self::with_identity("tui-followup-")?;
        composer.followup = Some((kind, id));
        composer.fields[2] = agent;
        Ok(composer)
    }
    fn project_reply(id: i64, author: &str) -> io::Result<Self> {
        let mut composer = Self::with_identity("tui-project-reply-")?;
        composer.project_reply = Some(id);
        composer.fields[2] = author.to_owned();
        Ok(composer)
    }
    fn has_followup(&self) -> bool {
        self.followup.is_some() || self.project_reply.is_some()
    }
    fn correction(target: CorrectionTarget) -> io::Result<Self> {
        let mut composer = Self::with_identity("tui-correction-")?;
        composer.correction = Some(target);
        Ok(composer)
    }
    fn source_feedback(source: String, unhelpful: bool) -> io::Result<Self> {
        let mut composer = Self::with_identity("tui-source-feedback-")?;
        composer.source_feedback = Some((source, unhelpful));
        Ok(composer)
    }
    fn source_feedback_operation(&self) -> Option<Operation> {
        let (source, unhelpful) = self.source_feedback.as_ref()?;
        let note = &self.fields[3];
        if source.trim().is_empty()
            || source.len() > 256
            || note.len() > 4096
            || (*unhelpful && note.trim().is_empty())
        {
            return None;
        }
        Some(Operation::SetSourceFeedback {
            identity: self.fields[0].clone(),
            source: source.clone(),
            unhelpful: *unhelpful,
            note: note.clone(),
        })
    }
    fn shared_work() -> io::Result<Self> {
        let mut composer = Self::with_identity("tui-work-")?;
        composer.shared_work = true;
        Ok(composer)
    }
    fn with_identity(prefix: &str) -> io::Result<Self> {
        let mut random = [0u8; 16];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
        let identity = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        Ok(Self {
            fields: [
                format!("{prefix}{identity}"),
                "all".into(),
                String::new(),
                String::new(),
            ],
            ..Self::default()
        })
    }
    fn work(&self) -> Option<SharedWork> {
        if !self.shared_work || self.fields[0].is_empty() || self.fields[3].is_empty() {
            return None;
        }
        Some(SharedWork {
            identity: self.fields[0].clone(),
            body: self.fields[3].clone(),
            context: None,
            activity: None,
        })
    }
    fn review_stage(&self) -> usize {
        if self.reply_to.is_some() {
            2
        } else {
            1
        }
    }
    fn editing_field(&self) -> usize {
        if self.reply_to.is_some() {
            self.stage
        } else {
            3
        }
    }
    fn reply(&self) -> Option<MessageReply> {
        let request_id = self.reply_to?;
        let identity = self.fields.first()?.clone();
        let body = self.fields.get(1)?.clone();
        if identity.is_empty() || body.is_empty() {
            return None;
        }
        Some(MessageReply {
            identity,
            request_id,
            sender: "operator".into(),
            body,
        })
    }
    fn followup_operation(&self) -> Option<Operation> {
        let [identity, _, recipient, body] = &self.fields;
        if identity.is_empty()
            || recipient.is_empty()
            || (self.proposal.is_none() && body.trim().is_empty())
        {
            return None;
        }
        if let Some(report_id) = self.project_reply {
            return Some(Operation::ReplyProjectReport {
                identity: identity.clone(),
                report_id,
                recipient: recipient.clone(),
                body: body.clone(),
                observe_listener: true,
            });
        }
        let (kind, source_id) = self.followup?;
        if let Some(draft) = &self.proposal {
            return Some(Operation::ProposeDecisionRevision {
                identity: identity.clone(),
                decision_id: source_id,
                recipient: recipient.clone(),
                proposal: draft.proposal().ok()?,
                observe_listener: true,
            });
        }
        if self.clarification {
            if kind != HistoryKind::Decision {
                return None;
            }
            return Some(Operation::RequestClarification {
                identity: identity.clone(),
                decision_id: source_id,
                recipient: recipient.clone(),
                body: body.clone(),
                observe_listener: true,
            });
        }
        if self.supersede {
            if kind != HistoryKind::Decision {
                return None;
            }
            return Some(Operation::SupersedeDecision {
                identity: identity.clone(),
                decision_id: source_id,
                recipient: recipient.clone(),
                body: body.clone(),
                observe_listener: true,
            });
        }
        Some(Operation::SendFollowup {
            identity: identity.clone(),
            kind,
            source_id,
            recipient: recipient.clone(),
            body: body.clone(),
            observe_listener: true,
        })
    }
    fn correction_operation(&self) -> Option<Operation> {
        let target = self.correction.as_ref()?;
        let [identity, _, _, text] = &self.fields;
        if identity.is_empty() || text.trim().is_empty() {
            return None;
        }
        Some(Operation::SubmitCorrection {
            identity: identity.clone(),
            decision_id: target.decision_id,
            text: text.clone(),
        })
    }
    fn message(&self) -> Option<Message> {
        let [identity, channel, target, body] = &self.fields;
        if identity.is_empty() || channel.is_empty() || body.is_empty() {
            return None;
        }
        Some(Message {
            identity: identity.clone(),
            channel: channel.clone(),
            sender: "operator".into(),
            target: if target.is_empty() {
                Target::Group
            } else {
                Target::Participant {
                    name: target.clone(),
                }
            },
            body: body.clone(),
            expects_reply: false,
            context: None,
            activity: None,
        })
    }
}

#[derive(Default)]
struct Arrivals {
    seen: bool,
    highest_id: i64,
    pending: bool,
}

#[derive(Clone)]
struct RenderedScreen {
    area: Rect,
    cells: Vec<String>,
}

impl RenderedScreen {
    fn capture(buffer: &Buffer, area: Rect) -> Self {
        let mut cells =
            Vec::with_capacity(usize::from(area.width).saturating_mul(usize::from(area.height)));
        let bottom = area.y.saturating_add(area.height);
        let right = area.x.saturating_add(area.width);
        let mut y = area.y;
        while y < bottom {
            let mut x = area.x;
            while x < right {
                let symbol = buffer
                    .cell(Position::new(x, y))
                    .map_or("", |cell| cell.symbol());
                cells.push(symbol.to_owned());
                x = x.saturating_add(1);
            }
            y = y.saturating_add(1);
        }
        Self { area, cells }
    }

    fn symbol(&self, x: u16, y: u16) -> Option<&str> {
        if !self.area.contains(Position::new(x, y)) || self.area.width == 0 {
            return None;
        }
        let row = usize::from(y.saturating_sub(self.area.y));
        let column = usize::from(x.saturating_sub(self.area.x));
        let index = row
            .saturating_mul(usize::from(self.area.width))
            .saturating_add(column);
        self.cells.get(index).map(String::as_str)
    }

    fn clamp_position(&self, position: Position) -> Option<Position> {
        if self.area.width == 0 || self.area.height == 0 {
            return None;
        }
        let right = self.area.x.saturating_add(self.area.width - 1);
        let bottom = self.area.y.saturating_add(self.area.height - 1);
        Some(Position::new(
            position.x.clamp(self.area.x, right),
            position.y.clamp(self.area.y, bottom),
        ))
    }

    fn text_between(&self, first: Position, last: Position) -> String {
        let (start, end) = if position_before(first, last) {
            (first, last)
        } else {
            (last, first)
        };
        if self.symbol(start.x, start.y).is_none() || self.symbol(end.x, end.y).is_none() {
            return String::new();
        }

        let right = self
            .area
            .x
            .saturating_add(self.area.width.saturating_sub(1));
        let mut result = String::new();
        let mut y = start.y;
        while y <= end.y {
            let first_x = if y == start.y { start.x } else { self.area.x };
            let last_x = if y == end.y { end.x } else { right };
            let mut line = String::new();
            let mut x = first_x;
            while x <= last_x {
                if let Some(symbol) = self.symbol(x, y) {
                    line.push_str(symbol);
                }
                if x == u16::MAX {
                    break;
                }
                x += 1;
            }
            result.push_str(line.trim_matches(' '));
            if y != end.y {
                result.push('\n');
            }
            if y == u16::MAX {
                break;
            }
            y += 1;
        }
        result
    }
}

fn position_before(first: Position, last: Position) -> bool {
    first.y < last.y || (first.y == last.y && first.x <= last.x)
}

#[derive(Clone)]
struct MouseStart {
    position: Position,
    modifiers: KeyModifiers,
    screen: Option<RenderedScreen>,
}

#[derive(Clone)]
struct MouseSelection {
    start: Position,
    end: Position,
    screen: RenderedScreen,
}

fn apply_mouse_selection(frame: &mut Frame<'_>, selection: Option<&MouseSelection>) {
    let Some(selection) = selection else {
        return;
    };
    let (start, end) = if position_before(selection.start, selection.end) {
        (selection.start, selection.end)
    } else {
        (selection.end, selection.start)
    };
    let area = selection.screen.area;
    let right = area.x.saturating_add(area.width.saturating_sub(1));
    let mut y = start.y;
    while y <= end.y {
        let first_x = if y == start.y { start.x } else { area.x };
        let last_x = if y == end.y { end.x } else { right };
        let mut x = first_x;
        while x <= last_x {
            if let Some(cell) = frame.buffer_mut().cell_mut(Position::new(x, y)) {
                cell.set_style(Style::default().add_modifier(Modifier::REVERSED));
            }
            if x == u16::MAX {
                break;
            }
            x += 1;
        }
        if y == u16::MAX {
            break;
        }
        y += 1;
    }
}

fn draw_with_selection<B: Backend, F>(
    screen: &mut Terminal<B>,
    selection: Option<MouseSelection>,
    draw: F,
) -> Result<RenderedScreen>
where
    F: FnOnce(&mut Frame<'_>),
{
    let size = screen.size()?;
    let area = Rect::new(0, 0, size.width, size.height);
    draw_with_selection_area(screen, selection, area, draw)
}

fn draw_with_selection_area<B: Backend, F>(
    screen: &mut Terminal<B>,
    selection: Option<MouseSelection>,
    area: Rect,
    draw: F,
) -> Result<RenderedScreen>
where
    F: FnOnce(&mut Frame<'_>),
{
    let frame = screen.draw(|frame| {
        draw(frame);
        apply_mouse_selection(frame, selection.as_ref());
    })?;
    Ok(RenderedScreen::capture(frame.buffer, area))
}

enum ClipboardResult {
    System,
    TerminalRequest(String),
}

fn copy_with_command(name: &str, args: &[&str], text: &str) -> io::Result<bool> {
    let mut child = match Command::new(name)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("clipboard command has no stdin"))?;
    let write_result = stdin.write_all(text.as_bytes());
    drop(stdin);
    let result = child.wait_with_output()?;
    write_result?;
    if result.status.success() {
        Ok(true)
    } else {
        Err(io::Error::other(format!(
            "{name} exited with {}",
            result.status
        )))
    }
}

fn copy_to_clipboard(text: &str) -> io::Result<ClipboardResult> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        match copy_with_command("wl-copy", &[], text) {
            Ok(true) => return Ok(ClipboardResult::System),
            Ok(false) => {}
            Err(_) => {}
        }
    }
    if std::env::var_os("DISPLAY").is_some() {
        for (name, args) in [
            ("xclip", &["-selection", "clipboard", "-in"][..]),
            ("xsel", &["--clipboard", "--input"][..]),
        ] {
            match copy_with_command(name, args, text) {
                Ok(true) => return Ok(ClipboardResult::System),
                Ok(false) => {}
                Err(_) => {}
            }
        }
    }

    let encoded = BASE64.encode(text.as_bytes());
    Ok(ClipboardResult::TerminalRequest(format!(
        "\x1b]52;c;{encoded}\x07"
    )))
}

fn send_terminal_clipboard_request(request: &str) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    stdout.write_all(request.as_bytes())?;
    stdout.flush()
}

fn queue_detail_content_area(area: Rect, footer_height: u16) -> Rect {
    if area.width < 40 || area.height < 12 {
        return Rect::default();
    }
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(footer_height),
        ])
        .split(area);
    let panes = if area.width >= 70 {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(35), Constraint::Percentage(65)])
            .split(sections[1])
    } else {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(4), Constraint::Min(3)])
            .split(sections[1])
    };
    let pane = panes[1];
    Rect::new(
        pane.x.saturating_add(1),
        pane.y.saturating_add(1),
        pane.width.saturating_sub(2),
        pane.height.saturating_sub(2),
    )
}
impl Arrivals {
    fn observe(&mut self, newest: Option<i64>) -> bool {
        let newest = newest.unwrap_or(0);
        let changed = self.seen && newest > self.highest_id && !self.pending;
        if self.seen && newest > self.highest_id {
            self.pending = true;
        }
        self.highest_id = self.highest_id.max(newest);
        self.seen = true;
        changed
    }
}

struct View {
    keybindings: crate::keybindings::KeyBindings,
    wrap_scan: Option<(WrapQueue, usize)>,
    request_review_required: bool,
    inbox_review_required: bool,
    notice_review_required: bool,
    stale_after: u64,
    resurfacing: bool,
    resurfacing_policy: Option<(Option<u64>, u8, u64)>,
    resurfacing_retry: Option<(i64, String)>,
    approval_retry: Option<(i64, String)>,
    approval_submitting: bool,
    grant_submitting: bool,
    approval_grant: Option<ApprovalGrantDraft>,
    decision_count: Option<u64>,
    rendered: Option<RenderedScreen>,
    mouse_start: Option<MouseStart>,
    mouse_selection: Option<MouseSelection>,
    help: bool,
    help_page: usize,
    help_max: Cell<usize>,
    page_size: usize,
    requests: Vec<PendingRequest>,
    request_offset: usize,
    request_previous: Vec<usize>,
    request_next: Option<usize>,
    request_loaded: bool,
    request_selection_scan: Option<(i64, usize)>,
    request_filter: Option<u8>,
    filter_edit: bool,
    request_select_last: Option<bool>,
    arrivals: Arrivals,
    composer: Option<Composer>,
    suspended_instruction: Option<Composer>,
    suspended_answer: Option<SuspendedAnswer>,
    status: Option<String>,
    status_expires: Option<Instant>,
    connection_unavailable: bool,
    poll_error: Option<String>,
    poll_summary: Option<String>,
    busy: bool,
    list_focus: bool,
    detail_scroll: Cell<usize>,
    inbox_scroll: Cell<usize>,
    notice_scroll: Cell<usize>,
    detail_anchor: Cell<(usize, usize, usize)>,
    inbox_anchor: Cell<(usize, usize, usize)>,
    notice_anchor: Cell<(usize, usize, usize)>,
    detail_max: Cell<usize>,
    detail_actual: Cell<usize>,
    detail_page_step: Cell<usize>,
    follow_answer: bool,
    history: Option<HistoryView>,
    history_lookup: Option<HistoryLookup>,
    search: Option<SearchView>,
    group: Option<GroupView>,
    overview: Option<OverviewView>,
    projects_pane: ProjectsPane,
    notices: Vec<NoticeItem>,
    notice_view: bool,
    notice_loaded: bool,
    notice_offset: usize,
    notice_previous: Vec<usize>,
    notice_next: Option<usize>,
    notice_select_last: Option<bool>,
    notice_fallback_id: Option<i64>,
    notice_selection_scan: Option<(i64, usize)>,
    notice_reenter_id: Option<i64>,
    inbox_view: bool,
    inbox_pending: bool,
    inbox_loaded: bool,
    inbox_offset: usize,
    inbox_previous: Vec<usize>,
    inbox_next: Option<usize>,
    inbox_select_last: Option<bool>,
    inbox_selection_scan: Option<(i64, usize)>,
    inbox_reenter_id: Option<i64>,
    inbox: Vec<InboxItem>,
    inbox_current: usize,
    inbox_page: usize,
    notice_current: usize,
    notice_page: usize,
    current: usize,
    defer_retry: Option<(i64, String)>,
    priority_edit: bool,
    detail_page: Option<usize>,
    detail_option: Option<usize>,
    selected: Option<usize>,
    editing: bool,
    custom: String,
    custom_cursor: usize,
    custom_selection_anchor: Option<usize>,
    draft_request_missing: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WrapQueue {
    Decisions,
    Inbox,
    Notices,
}

const FINDING_DECISION: &str = "Finding selected decision; press any key to stop";
const FINDING_NOTICE: &str = "Finding selected notice; press any key to stop";
const FINDING_MESSAGE: &str = "Finding selected message; press any key to stop";

impl View {
    fn open_history(&mut self, kind: HistoryKind, id: i64) {
        self.history_lookup = None;
        let mut history = HistoryView::new(kind, id);
        if kind == HistoryKind::Message
            || self.search.is_some()
            || self.group.is_some()
            || self.overview.is_some()
        {
            history.section = match kind {
                HistoryKind::Decision => 0,
                HistoryKind::Message => 1,
                HistoryKind::Notice => 2,
            };
            history.root_first = true;
        }
        self.history = Some(history);
    }
    fn mouse(&mut self, mouse: MouseEvent, width: u16, height: u16) -> Action {
        if self.approval_grant.is_some() {
            return Action::None;
        }
        match mouse.kind {
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                self.mouse_scroll(mouse, width, height)
            }
            MouseEventKind::Down(MouseButton::Left) => {
                self.mouse_selection = None;
                let position = Position::new(mouse.column, mouse.row);
                self.mouse_start = Some(MouseStart {
                    position,
                    modifiers: mouse.modifiers,
                    screen: self
                        .rendered
                        .clone()
                        .filter(|screen| screen.symbol(position.x, position.y).is_some()),
                });
                Action::None
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                let Some(start) = &self.mouse_start else {
                    return Action::None;
                };
                let Some(screen) = start.screen.clone() else {
                    return Action::None;
                };
                let Some(end) = screen.clamp_position(Position::new(mouse.column, mouse.row))
                else {
                    return Action::None;
                };
                self.mouse_selection = Some(MouseSelection {
                    start: start.position,
                    end,
                    screen,
                });
                Action::Redraw
            }
            MouseEventKind::Up(MouseButton::Left) => {
                let start = self.mouse_start.take();
                if let Some(selection) = self.mouse_selection.take() {
                    let text = selection
                        .screen
                        .text_between(selection.start, selection.end);
                    if text.is_empty() {
                        Action::Redraw
                    } else {
                        Action::CopySelection(text)
                    }
                } else if let Some(start) = start {
                    self.mouse_click(
                        MouseEvent {
                            kind: MouseEventKind::Down(MouseButton::Left),
                            column: start.position.x,
                            row: start.position.y,
                            modifiers: start.modifiers,
                        },
                        width,
                        height,
                    )
                } else {
                    Action::None
                }
            }
            _ => Action::None,
        }
    }

    fn route_mouse(&mut self, mouse: MouseEvent, width: u16, height: u16) -> Action {
        let queue_scan = self.selection_scan_active()
            && self.history.is_none()
            && self.overview.is_none()
            && self.group.is_none()
            && self.search.is_none()
            && self.composer.is_none()
            && !self.help;
        if !queue_scan {
            if let Some(action) = self.cancel_navigation_scan() {
                return action;
            }
        }
        self.mouse(mouse, width, height)
    }

    fn mouse_scroll(&mut self, mouse: MouseEvent, width: u16, height: u16) -> Action {
        if self.overview.is_none()
            && self.history.is_none()
            && self.composer.is_none()
            && self.search.is_none()
            && self.group.is_none()
            && !self.help
            && self
                .projects_pane
                .area
                .get()
                .is_some_and(|area| area.contains(Position::new(mouse.column, mouse.row)))
        {
            let forward = mouse.kind == MouseEventKind::ScrollDown;
            self.projects_pane.move_selection(forward, None);
            return Action::Redraw;
        }
        const SCROLL_STEP: usize = 3;

        let down = match mouse.kind {
            MouseEventKind::ScrollDown => true,
            MouseEventKind::ScrollUp => false,
            _ => return Action::None,
        };

        if width < 40 || height < 12 || mouse.column >= width {
            return Action::None;
        }
        if self.help {
            if mouse.row < 2 || mouse.row >= height {
                return Action::None;
            }
            let current = self.help_page.min(self.help_max.get());
            let next = if down {
                current.saturating_add(SCROLL_STEP).min(self.help_max.get())
            } else {
                current.saturating_sub(SCROLL_STEP)
            };
            if next == current {
                return Action::None;
            }
            self.help_page = next;
            self.mouse_start = None;
            self.mouse_selection = None;
            return Action::Redraw;
        }
        if let Some(search) = &mut self.search {
            if self.busy
                || search.editing
                || search.loading
                || search.error.is_some()
                || search.wrap_scan.is_some()
                || mouse.row < 2
                || mouse.row >= height.saturating_sub(2)
            {
                return Action::None;
            }
            let len = search.page.as_ref().map_or(0, |page| page.items.len());
            if len == 0 {
                return Action::None;
            }
            let current = search.selected.min(len.saturating_sub(1));
            let next = if down {
                current
                    .saturating_add(SCROLL_STEP)
                    .min(len.saturating_sub(1))
            } else {
                current.saturating_sub(SCROLL_STEP)
            };
            if next == current {
                return Action::None;
            }
            search.selected = next;
            self.mouse_start = None;
            self.mouse_selection = None;
            return Action::Redraw;
        }

        if self.busy
            || self.composer.is_some()
            || self.suspended_instruction.is_some()
            || self.editing
            || self.priority_edit
            || self.filter_edit
            || self.history_lookup.is_some()
            || self.group.is_some()
        {
            return Action::None;
        }
        if let Some(overview) = &mut self.overview {
            if self.connection_unavailable
                || overview.loading
                || overview.dirty
                || overview.build_mode
                || mouse.row < if overview.shared_mode { 1 } else { 2 }
                || mouse.row >= height.saturating_sub(2)
            {
                return Action::None;
            }
            let advance = |current: usize, max: usize| {
                if down {
                    current.saturating_add(SCROLL_STEP).min(max)
                } else {
                    current.min(max).saturating_sub(SCROLL_STEP)
                }
            };
            let waiting_item = if overview.sources_mode {
                overview
                    .sources
                    .as_ref()
                    .and_then(|page| page.sources.get(overview.waiting_selected))
                    .is_some()
            } else {
                overview
                    .waiting
                    .as_ref()
                    .and_then(|page| page.messages.get(overview.waiting_selected))
                    .is_some()
            };
            let changed =
                if overview.waiting_mode && overview.waiting_error.is_none() && waiting_item {
                    let next = advance(overview.waiting_scroll, overview.waiting_wheel_max.get());
                    let changed = next != overview.waiting_scroll;
                    overview.waiting_scroll = next;
                    changed
                } else if overview.agent_mode && overview.agent_error.is_none() {
                    let capacity = usize::from(height.saturating_sub(8)).max(1);
                    let max = overview.agents.as_ref().map_or(0, |page| {
                        agent_status_lines(page, usize::from(width))
                            .len()
                            .saturating_sub(capacity)
                    });
                    let next = advance(overview.agent_scroll, max);
                    let changed = next != overview.agent_scroll;
                    overview.agent_scroll = next;
                    changed
                } else if overview.shared_mode
                    && overview.shared_error.is_none()
                    && overview.shared_wrap_scan.is_none()
                    && overview.shared_selection_scan.is_none()
                {
                    let capacity = usize::from(height.saturating_sub(10) / 2).max(1);
                    if usize::from(mouse.row) < capacity + 1 {
                        let count = overview.shared.as_ref().map_or(0, |page| page.items.len());
                        if count == 0 {
                            false
                        } else {
                            let next = advance(overview.shared_selected, count - 1);
                            let changed = next != overview.shared_selected;
                            if changed {
                                overview.shared_selected = next;
                                overview.shared_detail_scroll = 0;
                                overview.shared_detail_anchor = (0, 0, 0);
                                overview.shared_scroll = overview
                                    .shared_scroll
                                    .min(next)
                                    .max(next.saturating_sub(capacity.saturating_sub(1)));
                            }
                            changed
                        }
                    } else if overview
                        .shared
                        .as_ref()
                        .and_then(|page| page.items.get(overview.shared_selected))
                        .is_some()
                    {
                        let next = advance(
                            overview.shared_detail_scroll,
                            overview.shared_wheel_max.get(),
                        );
                        let changed = next != overview.shared_detail_scroll;
                        overview.shared_detail_scroll = next;
                        changed
                    } else {
                        false
                    }
                } else if overview.project_mode && overview.error.is_none() {
                    let active: Vec<_> =
                        overview
                            .projects
                            .as_ref()
                            .map_or_else(Vec::new, |projects| {
                                projects
                                    .iter()
                                    .filter(|p| p.status != "completed")
                                    .collect()
                            });
                    let capacity = usize::from(height.saturating_sub(13) / 2).max(1);
                    let shown = active
                        .len()
                        .saturating_sub(overview.project_scroll)
                        .min(capacity);
                    if usize::from(mouse.row) < 3 + shown * 2 {
                        if active.is_empty() {
                            false
                        } else {
                            let next = advance(overview.project_selected, active.len() - 1);
                            let changed = next != overview.project_selected;
                            if changed {
                                overview.project_selected = next;
                                overview.project_missing_id = None;
                                overview.project_detail_scroll = 0;
                                overview.project_scroll = overview
                                    .project_scroll
                                    .min(next)
                                    .max(next.saturating_sub(capacity.saturating_sub(1)));
                            }
                            changed
                        }
                    } else if let Some(project) = active.get(overview.project_selected) {
                        let max = project_detail_lines(project, usize::from(width))
                            .len()
                            .saturating_sub(capacity);
                        let next = advance(overview.project_detail_scroll, max);
                        let changed = next != overview.project_detail_scroll;
                        overview.project_detail_scroll = next;
                        changed
                    } else {
                        false
                    }
                } else {
                    false
                };
            return if changed {
                self.mouse_start = None;
                self.mouse_selection = None;
                Action::Redraw
            } else {
                Action::None
            };
        }
        if self.busy
            || self.composer.is_some()
            || self.suspended_instruction.is_some()
            || self.editing
            || self.priority_edit
            || self.filter_edit
            || self.history_lookup.is_some()
            || self.group.is_some()
            || self.overview.is_some()
            || width < 40
            || height < 12
        {
            return Action::None;
        }

        if let Some(history) = &self.history {
            if mouse.row == 0 || mouse.row >= height.saturating_sub(2) {
                return Action::None;
            }
            let current = history.scroll.get();
            let max = history.max_scroll.get();
            let next = if down {
                current.saturating_add(SCROLL_STEP).min(max)
            } else {
                current.saturating_sub(SCROLL_STEP)
            };
            if next == current {
                return Action::None;
            }
            history.scroll.set(next);
            self.mouse_start = None;
            self.mouse_selection = None;
            return Action::Redraw;
        }

        if let Some(page) = self.detail_page {
            if mouse.row <= 1 || mouse.row >= height.saturating_sub(2) {
                return Action::None;
            }
            let max_page = self
                .current()
                .map(|request| {
                    detail_pages(&request.request, self.detail_option)
                        .len()
                        .saturating_sub(1)
                })
                .unwrap_or(0);
            let next = if down {
                page.saturating_add(1).min(max_page)
            } else {
                page.saturating_sub(1)
            };
            if next == page {
                return Action::None;
            }
            self.detail_page = Some(next);
            self.mouse_start = None;
            self.mouse_selection = None;
            return Action::Redraw;
        }

        if self.selection_scan_active() {
            return Action::None;
        }

        let has_refresh = self.connection_unavailable
            || if width < 60 {
                self.poll_summary.is_some()
            } else {
                self.poll_error.is_some()
            };
        let has_status = self.busy
            || self.status.is_some()
            || self.suspended_instruction.is_some()
            || self.suspended_answer.is_some();
        let footer_height = 2
            + u16::from(has_refresh && (has_status || self.draft_request_missing))
            + u16::from(self.draft_request_missing && has_status);
        let content_height = height.saturating_sub(1 + footer_height);
        if mouse.row <= 1 || mouse.row >= content_height {
            return Action::None;
        }

        let horizontal = width >= 70;
        let list_width = if horizontal { width * 35 / 100 } else { width };
        let list_height = if horizontal {
            content_height.saturating_sub(1)
        } else {
            4
        };
        let list_pane = if horizontal {
            mouse.column > 0
                && mouse.column < list_width.saturating_sub(1)
                && mouse.row < content_height
        } else {
            mouse.column > 0
                && mouse.column < width.saturating_sub(1)
                && mouse.row > 1
                && mouse.row < list_height
        };
        let detail_pane = if horizontal {
            mouse.column > list_width
                && mouse.column < width.saturating_sub(1)
                && mouse.row < content_height
        } else {
            mouse.column > 0
                && mouse.column < width.saturating_sub(1)
                && mouse.row > list_height + 1
        };

        if self.list_focus {
            if !list_pane {
                return Action::None;
            }
            let len = if self.inbox_view {
                self.inbox.len()
            } else if self.notice_view {
                self.notices.len()
            } else {
                self.requests.len()
            };
            if len == 0 {
                return Action::None;
            }
            let current = self.selected_index().min(len.saturating_sub(1));
            let next = if down {
                current
                    .saturating_add(SCROLL_STEP)
                    .min(len.saturating_sub(1))
            } else {
                current.saturating_sub(SCROLL_STEP)
            };
            if next == current {
                return Action::None;
            }
            if self.inbox_view {
                self.inbox_current = next;
                self.inbox_page = 0;
            } else if self.notice_view {
                self.notice_current = next;
                self.notice_page = 0;
            } else {
                self.current = next;
                self.reset_selection();
            }
            self.mouse_start = None;
            self.mouse_selection = None;
            return Action::Redraw;
        }

        if !detail_pane {
            return Action::None;
        }
        let current = self.detail_actual.get();
        let max = self.detail_max.get();
        let next = if down {
            current.saturating_add(SCROLL_STEP).min(max)
        } else {
            current.saturating_sub(SCROLL_STEP)
        };
        if next == current {
            return Action::None;
        }
        if self.inbox_view {
            self.inbox_scroll.set(next);
        } else if self.notice_view {
            self.notice_scroll.set(next);
        } else {
            self.detail_scroll.set(next);
            self.follow_answer = false;
        }
        self.mouse_start = None;
        self.mouse_selection = None;
        Action::Redraw
    }

    fn mouse_click(&mut self, mouse: MouseEvent, width: u16, height: u16) -> Action {
        if !matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
            || self.busy
            || self.composer.is_some()
            || self.suspended_instruction.is_some()
            || self.editing
            || self.priority_edit
            || self.filter_edit
            || self.history.is_some()
            || self.group.is_some()
            || self.history_lookup.is_some()
            || self.search.is_some()
            || self.overview.is_some()
            || self.help
            || self.detail_page.is_some()
            || width < 40
            || height < 12
        {
            return Action::None;
        }
        let x = mouse.column;
        let y = mouse.row;
        if y == 0 {
            return Action::None;
        }
        if self
            .projects_pane
            .area
            .get()
            .is_some_and(|area| area.contains(Position::new(x, y)))
        {
            self.projects_pane.focused = true;
            return Action::Redraw;
        }
        if self.selection_scan_active() {
            return Action::None;
        }
        let has_refresh = self.connection_unavailable
            || if width < 60 {
                self.poll_summary.is_some()
            } else {
                self.poll_error.is_some()
            };
        let has_status = self.busy
            || self.status.is_some()
            || self.suspended_instruction.is_some()
            || self.suspended_answer.is_some();
        let footer_height = 2
            + u16::from(has_refresh && (has_status || self.draft_request_missing))
            + u16::from(self.draft_request_missing && has_status);
        let content_height = height.saturating_sub(1 + footer_height);
        if y == 1 || y > content_height {
            return Action::None;
        }
        let horizontal = width >= 70;
        let list_width = if horizontal { width * 35 / 100 } else { width };
        let list_height = if horizontal { content_height } else { 4 };
        let in_list = if horizontal {
            x < list_width
        } else {
            y < 1 + list_height
        };
        if in_list {
            self.list_focus = true;
            if y >= 2 && y < 1 + list_height.saturating_sub(1) {
                let rows = if self.inbox_view {
                    self.inbox.len()
                } else if self.notice_view {
                    self.notices.len()
                } else {
                    self.requests.len()
                };
                let row_index = usize::from(y.saturating_sub(2));
                let capacity = usize::from(list_height.saturating_sub(3)).max(1);
                let start = self
                    .selected_index()
                    .saturating_sub(capacity.saturating_sub(1));
                let selected = (start + row_index).min(rows.saturating_sub(1));
                if rows > 0 && selected < rows {
                    if self.inbox_view {
                        self.inbox_current = selected;
                    } else if self.notice_view {
                        self.notice_current = selected;
                    } else {
                        self.current = selected;
                        self.reset_selection();
                    }
                }
            }
        } else {
            self.list_focus = false;
        }
        Action::Redraw
    }

    fn selection_scan_active(&self) -> bool {
        if self.inbox_view {
            self.inbox_selection_scan.is_some()
        } else if self.notice_view {
            self.notice_selection_scan.is_some()
        } else {
            self.request_selection_scan.is_some()
        }
    }

    fn selection_review_required(&self) -> bool {
        if self.inbox_view {
            self.inbox_review_required
        } else if self.notice_view {
            self.notice_review_required
        } else {
            self.request_review_required
        }
    }

    fn clear_selection_search_status(&mut self, message: &str) {
        if self.status.as_deref() == Some(message) {
            self.status = None;
            self.status_expires = None;
        }
    }

    fn show_decision_recovery_status(&mut self) {
        if !self.inbox_view && !self.notice_view {
            if self.request_selection_scan.is_some() {
                self.status = Some(FINDING_DECISION.into());
                self.status_expires = None;
            } else if self.request_review_required {
                self.status =
                    Some("Selected decision not found; review selection and press Enter".into());
                self.status_expires = None;
            }
        }
    }

    fn toggle_notices(&mut self) {
        if self.inbox_view {
            self.inbox_view = false;
            self.notice_view = true;
        } else {
            self.notice_view = !self.notice_view;
        }
        if self.notice_view && self.notice_selection_scan.is_some() {
            self.status = Some(FINDING_NOTICE.into());
            self.status_expires = None;
        } else if self.notice_view && self.notice_loaded {
            self.notice_reenter_id = self.notices.get(self.notice_current).map(|item| item.id);
            self.notice_loaded = false;
        }
        self.show_decision_recovery_status();
    }

    fn toggle_inbox(&mut self) {
        if self.notice_view {
            self.notice_view = false;
            self.inbox_view = true;
        } else {
            self.inbox_view = !self.inbox_view;
        }
        if self.inbox_view && self.inbox_selection_scan.is_some() {
            self.status = Some(FINDING_MESSAGE.into());
            self.status_expires = None;
        } else if self.inbox_view && self.inbox_loaded {
            self.inbox_reenter_id = self.inbox.get(self.inbox_current).map(|item| item.id);
            self.inbox_loaded = false;
            self.inbox_page = 0;
        }
        self.show_decision_recovery_status();
    }

    fn selected_index(&self) -> usize {
        if self.inbox_view {
            self.inbox_current
        } else if self.notice_view {
            self.notice_current
        } else {
            self.current
        }
    }

    fn new() -> Self {
        Self {
            keybindings: crate::keybindings::KeyBindings::default(),
            wrap_scan: None,
            request_review_required: false,
            inbox_review_required: false,
            notice_review_required: false,
            stale_after: 3600,
            resurfacing: false,
            resurfacing_policy: None,
            resurfacing_retry: None,
            approval_retry: None,
            approval_submitting: false,
            grant_submitting: false,
            approval_grant: None,
            decision_count: None,
            rendered: None,
            mouse_start: None,
            mouse_selection: None,
            help: false,
            help_page: 0,
            help_max: Cell::new(0),
            page_size: detail_page_size(),
            requests: Vec::new(),
            request_offset: 0,
            request_previous: Vec::new(),
            request_next: None,
            request_loaded: false,
            request_selection_scan: None,
            request_filter: None,
            filter_edit: false,
            request_select_last: None,
            arrivals: Arrivals::default(),
            composer: None,
            suspended_instruction: None,
            suspended_answer: None,
            status: None,
            status_expires: None,
            connection_unavailable: false,
            poll_error: None,
            poll_summary: None,
            busy: false,
            list_focus: false,
            detail_scroll: Cell::new(0),
            inbox_scroll: Cell::new(0),
            notice_scroll: Cell::new(0),
            detail_anchor: Cell::new((0, 0, 0)),
            inbox_anchor: Cell::new((0, 0, 0)),
            notice_anchor: Cell::new((0, 0, 0)),
            detail_max: Cell::new(0),
            detail_actual: Cell::new(0),
            detail_page_step: Cell::new(1),
            follow_answer: true,
            history: None,
            history_lookup: None,
            search: None,
            group: None,
            overview: None,
            projects_pane: ProjectsPane {
                dirty: true,
                ..ProjectsPane::default()
            },
            notices: Vec::new(),
            notice_view: false,
            notice_loaded: false,
            notice_offset: 0,
            notice_previous: Vec::new(),
            notice_next: None,
            notice_select_last: None,
            notice_fallback_id: None,
            notice_selection_scan: None,
            notice_reenter_id: None,
            inbox_view: false,
            inbox_pending: false,
            inbox_loaded: false,
            inbox_offset: 0,
            inbox_previous: Vec::new(),
            inbox_next: None,
            inbox_select_last: None,
            inbox_selection_scan: None,
            inbox_reenter_id: None,
            inbox: Vec::new(),
            inbox_current: 0,
            inbox_page: 0,
            notice_current: 0,
            notice_page: 0,
            current: 0,
            defer_retry: None,
            priority_edit: false,
            detail_page: None,
            detail_option: None,
            selected: None,
            editing: false,
            custom: String::new(),
            custom_cursor: 0,
            custom_selection_anchor: None,
            draft_request_missing: false,
        }
    }
    fn current(&self) -> Option<&PendingRequest> {
        self.requests.get(self.current)
    }
    fn resize_pages(&mut self, new_size: usize) {
        let old_size = self.page_size;
        let remap = |page: &mut usize| *page = page.saturating_mul(old_size) / new_size;
        if let Some(page) = &mut self.detail_page {
            remap(page);
        }
        if let Some(composer) = &mut self.composer {
            remap(&mut composer.review_page);
        }
        remap(&mut self.inbox_page);
        remap(&mut self.notice_page);
        self.page_size = new_size;
    }
    fn reset_selection(&mut self) {
        self.detail_scroll.set(0);
        self.detail_anchor.set((0, 0, 0));
        self.follow_answer = true;
        self.selected = self.current().map(|_| 0);
        self.editing = false;
        self.priority_edit = false;
        self.detail_page = None;
        self.detail_option = None;
        self.custom.clear();
        self.custom_cursor = 0;
        self.custom_selection_anchor = None;
        self.draft_request_missing = false;
    }
    fn update(&mut self, requests: Vec<PendingRequest>) -> bool {
        // Keep the request and draft visible if a concurrent change removes it
        // from this queue. Submitting it can still fail; never silently retarget it.
        if self.editing
            && self
                .current()
                .is_some_and(|current| !requests.iter().any(|r| r.id == current.id))
        {
            let changed = !self.draft_request_missing;
            self.draft_request_missing = true;
            return changed;
        }
        let missing_changed = std::mem::take(&mut self.draft_request_missing);
        if self.requests == requests {
            return missing_changed;
        }
        let previous = self.current().map(|r| r.id);
        self.current = previous
            .and_then(|id| requests.iter().position(|r| r.id == id))
            .unwrap_or(0);
        let changed = previous != requests.get(self.current).map(|r| r.id);
        self.requests = requests;
        if changed {
            self.reset_selection();
        }
        true
    }
    fn reset_request_page(&mut self) {
        self.request_selection_scan = None;
        self.request_offset = 0;
        self.request_previous.clear();
        self.request_next = None;
        self.request_loaded = false;
        self.request_select_last = None;
        self.update(Vec::new());
    }
    fn restart_resurfacing_page(&mut self) {
        let selected = self.request_selection_scan.map(|(id, _)| id).or_else(|| {
            self.request_loaded
                .then(|| self.current().map(|item| item.id))
                .flatten()
        });
        if self.wrap_scan.take().is_some() {
            self.status = Some("Last-page search stopped; queue changed".into());
        }
        if self.request_offset != 0 || selected.is_some() {
            self.request_loaded = false;
        }
        self.request_offset = 0;
        self.request_previous.clear();
        self.request_next = None;
        self.request_select_last = None;
        self.request_selection_scan = selected.map(|id| (id, 0));
        if selected.is_some() {
            self.status = Some(FINDING_DECISION.into());
            self.status_expires = None;
        }
    }
    fn update_request_page(&mut self, page: RequestPage) -> bool {
        let arrival_changed = !self.resurfacing && self.arrivals.observe(page.newest_id);
        if arrival_changed {
            self.arrivals.pending = false;
            if self.status.is_none() || self.status_expires.is_some() {
                self.status = Some("New decision received".into());
                self.status_expires = Some(Instant::now() + Duration::from_secs(4));
            }
        }
        if let Some((id, pages)) = self.request_selection_scan {
            if page.requests.iter().any(|item| item.id == id) {
                self.request_selection_scan = None;
                if let Some(index) = self.requests.iter().position(|item| item.id == id) {
                    self.current = index;
                }
                self.update(page.requests);
                if let Some(index) = self.requests.iter().position(|item| item.id == id) {
                    if index != self.current {
                        self.current = index;
                        self.reset_selection();
                    }
                }
                self.request_next = page.next_offset;
                self.request_loaded = true;
                self.request_select_last = None;
                self.clear_selection_search_status(FINDING_DECISION);
                return true;
            }
            if let Some(next) = page.next_offset.filter(|next| *next > self.request_offset) {
                if pages < 999 {
                    self.request_previous.push(self.request_offset);
                    self.request_offset = next;
                    self.request_selection_scan = Some((id, pages + 1));
                    return true;
                }
            }
            self.reset_request_page();
            self.request_review_required = true;
            if !self.inbox_view && !self.notice_view {
                self.status =
                    Some("Selected decision not found; review selection and press Enter".into());
                self.status_expires = None;
            }
            return true;
        }
        if self.request_loaded
            && !self.editing
            && !matches!(self.wrap_scan, Some((WrapQueue::Decisions, _)))
        {
            if let Some(id) = self.current().map(|item| item.id) {
                if !page.requests.iter().any(|item| item.id == id) {
                    self.request_selection_scan = Some((id, 0));
                    self.request_offset = 0;
                    self.request_previous.clear();
                    self.request_next = None;
                    self.request_loaded = false;
                    self.request_select_last = None;
                    if !self.inbox_view && !self.notice_view {
                        self.status = Some(FINDING_DECISION.into());
                        self.status_expires = None;
                    }
                    return true;
                }
            }
        }
        if !self.editing && page.requests.is_empty() && self.request_offset > 0 {
            self.request_offset = self.request_previous.pop().unwrap_or(0);
            self.request_loaded = false;
            self.request_select_last = Some(true);
            self.update(Vec::new());
            self.request_next = None;
            return true;
        }
        let was_loaded = self.request_loaded;
        let next_changed = self.request_next != page.next_offset;
        let changed = self.update(page.requests);
        if self.draft_request_missing {
            return changed || arrival_changed;
        }
        if let Some(last) = self.request_select_last.take() {
            self.current = if last {
                self.requests.len().saturating_sub(1)
            } else {
                0
            };
            self.reset_selection();
        }
        self.request_next = page.next_offset;
        self.request_loaded = true;
        changed || next_changed || !was_loaded || arrival_changed
    }
    fn update_notices(&mut self, page: NoticePage) -> bool {
        if let Some(id) = self.notice_reenter_id.take() {
            if let Some(index) = page.notices.iter().position(|item| item.id == id) {
                self.notice_current = index;
                self.notices = page.notices;
                self.notice_next = page.next_offset;
                self.notice_loaded = true;
                self.notice_select_last = None;
                return true;
            }
            self.notice_selection_scan = Some((id, 0));
            self.notice_offset = 0;
            self.notice_previous.clear();
            self.notice_next = None;
            self.notice_loaded = false;
            self.notice_select_last = None;
            self.notice_fallback_id = None;
            if self.notice_view {
                self.status = Some(FINDING_NOTICE.into());
                self.status_expires = None;
            }
            return true;
        }
        if let Some((id, pages)) = self.notice_selection_scan {
            if let Some(index) = page.notices.iter().position(|item| item.id == id) {
                self.notice_selection_scan = None;
                self.notice_current = index;
                self.notices = page.notices;
                self.notice_next = page.next_offset;
                self.notice_loaded = true;
                self.notice_select_last = None;
                self.clear_selection_search_status(FINDING_NOTICE);
                return true;
            }
            if let Some(next) = page.next_offset.filter(|next| *next > self.notice_offset) {
                if pages < 999 {
                    self.notice_previous.push(self.notice_offset);
                    self.notice_offset = next;
                    self.notice_selection_scan = Some((id, pages + 1));
                    return true;
                }
            }
            // Independent page snapshots may shift during the search. Report
            // uncertainty before displaying a replacement selection.
            self.notice_selection_scan = None;
            self.reset_notice_page();
            self.notice_review_required = true;
            if self.notice_view {
                self.status =
                    Some("Selected notice not found; review selection and press Enter".into());
                self.status_expires = None;
            }
            return true;
        }
        if self.notice_loaded
            && !page.notices.is_empty()
            && !matches!(self.wrap_scan, Some((WrapQueue::Notices, _)))
        {
            if let Some(id) = self
                .notices
                .get(self.notice_current)
                .map(|notice| notice.id)
            {
                if !page.notices.iter().any(|notice| notice.id == id) {
                    self.notice_selection_scan = Some((id, 0));
                    self.notice_offset = 0;
                    self.notice_previous.clear();
                    self.notice_next = None;
                    self.notice_loaded = false;
                    self.notice_select_last = None;
                    self.notice_fallback_id = None;
                    if self.notice_view {
                        self.status = Some(FINDING_NOTICE.into());
                        self.status_expires = None;
                    }
                    return true;
                }
            }
        }
        // Dismissals on earlier pages can move the end before this offset.
        if page.notices.is_empty() && self.notice_offset > 0 {
            self.notice_fallback_id = self
                .notices
                .get(self.notice_current)
                .map(|item| item.id)
                .or(self.notice_fallback_id);
            self.notice_offset = self.notice_previous.pop().unwrap_or(0);
            self.notice_loaded = false;
            self.notice_select_last = Some(true);
            self.notices.clear();
            self.notice_next = None;
            return true;
        }
        // A larger concurrent removal can move the selected notice past more
        // than one page. Continue toward the start before choosing a fallback.
        if self
            .notice_fallback_id
            .is_some_and(|id| !page.notices.iter().any(|notice| notice.id == id))
            && self.notice_offset > 0
        {
            self.notice_offset = self.notice_previous.pop().unwrap_or(0);
            self.notice_loaded = false;
            self.notice_next = None;
            return true;
        }
        let changed = !self.notice_loaded
            || self.notices != page.notices
            || self.notice_next != page.next_offset;
        let previous = self.notices.get(self.notice_current).map(|item| item.id);
        let fallback_id = self.notice_fallback_id.take();
        let fallback =
            fallback_id.and_then(|id| page.notices.iter().position(|item| item.id == id));
        if (fallback_id.is_some() && fallback.is_none())
            || (self.notice_loaded && previous.is_some() && page.notices.is_empty())
        {
            self.notice_review_required = true;
            if self.notice_view {
                self.status =
                    Some("Selected notice not found; review selection and press Enter".into());
                self.status_expires = None;
            }
        }
        let current = match (fallback, self.notice_select_last.take()) {
            (Some(index), _) => index,
            (None, Some(true)) => page.notices.len().saturating_sub(1),
            (None, Some(false)) => 0,
            (None, None) => previous
                .and_then(|id| page.notices.iter().position(|item| item.id == id))
                .unwrap_or(0),
        };
        if previous != page.notices.get(current).map(|item| item.id) {
            self.notice_page = 0;
            self.notice_scroll.set(0);
            self.notice_anchor.set((0, 0, 0));
        }
        self.notice_current = current;
        self.notices = page.notices;
        self.notice_next = page.next_offset;
        self.notice_loaded = true;
        changed
    }
    fn reset_notice_page(&mut self) {
        self.notice_offset = 0;
        self.notice_previous.clear();
        self.notice_loaded = false;
        self.notice_select_last = Some(false);
        self.notice_fallback_id = None;
        self.notice_selection_scan = None;
        self.notice_reenter_id = None;
        self.notice_current = 0;
        self.notice_page = 0;
    }
    fn update_inbox(&mut self, page: InboxPage) -> bool {
        if let Some(id) = self.inbox_reenter_id.take() {
            if let Some(index) = page.messages.iter().position(|item| item.id == id) {
                self.inbox_current = index;
                self.inbox = page.messages;
                self.inbox_next = page.next_offset;
                self.inbox_loaded = true;
                self.inbox_select_last = None;
                return true;
            }
            self.inbox_selection_scan = Some((id, 0));
            self.inbox_offset = 0;
            self.inbox_previous.clear();
            self.inbox_next = None;
            self.inbox_loaded = false;
            self.inbox_select_last = None;
            self.status = Some(FINDING_MESSAGE.into());
            self.status_expires = None;
            return true;
        }
        if let Some((id, pages)) = self.inbox_selection_scan {
            if let Some(index) = page.messages.iter().position(|item| item.id == id) {
                self.inbox_selection_scan = None;
                self.inbox_current = index;
                self.inbox = page.messages;
                self.inbox_next = page.next_offset;
                self.inbox_loaded = true;
                self.inbox_select_last = None;
                self.clear_selection_search_status(FINDING_MESSAGE);
                return true;
            }
            if let Some(next) = page.next_offset.filter(|next| *next > self.inbox_offset) {
                if pages < 999 {
                    self.inbox_previous.push(self.inbox_offset);
                    self.inbox_offset = next;
                    self.inbox_selection_scan = Some((id, pages + 1));
                    return true;
                }
            }
            self.reset_inbox_selection_scan();
            self.inbox_review_required = true;
            self.status =
                Some("Selected message not found; review selection and press Enter".into());
            return true;
        }
        if self.inbox_view
            && self.inbox_loaded
            && !matches!(self.wrap_scan, Some((WrapQueue::Inbox, _)))
        {
            if let Some(id) = self.inbox.get(self.inbox_current).map(|message| message.id) {
                if !page.messages.iter().any(|message| message.id == id) {
                    self.inbox_selection_scan = Some((id, 0));
                    self.inbox_offset = 0;
                    self.inbox_previous.clear();
                    self.inbox_next = None;
                    self.inbox_loaded = false;
                    self.inbox_select_last = None;
                    self.status = Some(FINDING_MESSAGE.into());
                    self.status_expires = None;
                    return true;
                }
            }
        }
        if self.inbox_pending && page.messages.is_empty() && self.inbox_offset > 0 {
            self.inbox_offset = self.inbox_previous.pop().unwrap_or(0);
            self.inbox.clear();
            self.inbox_next = None;
            self.inbox_current = 0;
            self.inbox_page = 0;
            self.inbox_loaded = false;
            self.inbox_select_last = Some(true);
            return true;
        }
        let first_load = !self.inbox_loaded;
        let changed =
            first_load || self.inbox != page.messages || self.inbox_next != page.next_offset;
        let previous = self.inbox.get(self.inbox_current).map(|item| item.id);
        let current = match self.inbox_select_last.take() {
            Some(true) => page.messages.len().saturating_sub(1),
            Some(false) => 0,
            None => previous
                .and_then(|id| page.messages.iter().position(|item| item.id == id))
                .unwrap_or(0),
        };
        if previous != page.messages.get(current).map(|item| item.id) {
            self.inbox_page = 0;
            self.inbox_scroll.set(0);
            self.inbox_anchor.set((0, 0, 0));
        }
        self.inbox_current = current;
        self.inbox = page.messages;
        self.inbox_next = page.next_offset;
        self.inbox_loaded = true;
        changed
    }
    fn reset_inbox_selection_scan(&mut self) {
        self.inbox_selection_scan = None;
        self.inbox_reenter_id = None;
        self.inbox_offset = 0;
        self.inbox_previous.clear();
        self.inbox_next = None;
        self.inbox_loaded = false;
        self.inbox_select_last = Some(false);
        self.inbox_current = 0;
        self.inbox_page = 0;
    }
    fn refresh_after_handled_message(&mut self, response: &serde_json::Value) {
        if self.inbox_pending
            && response
                .get("participant")
                .and_then(serde_json::Value::as_str)
                == Some("operator")
            && response.get("state").and_then(serde_json::Value::as_str) == Some("handled")
            && self.inbox.get(self.inbox_current).is_some_and(|item| {
                response.get("id").and_then(serde_json::Value::as_i64) == Some(item.id)
            })
        {
            // Removal from the unhandled view is the expected result of this
            // acknowledged action, not an unexpected page shift.
            self.reset_inbox_selection_scan();
        }
    }
    // A page is an independent snapshot. Bound traversal and stop on an error
    // or a shifted-away page rather than implying a complete snapshot.
    fn advance_wrap_scan(&mut self, success: bool) -> bool {
        let Some((kind, pages)) = self.wrap_scan else {
            return false;
        };
        let loaded = match kind {
            WrapQueue::Decisions => self.request_loaded,
            WrapQueue::Inbox => self.inbox_loaded,
            WrapQueue::Notices => self.notice_loaded,
        };
        if !success || !loaded {
            self.wrap_scan = None;
            self.status = Some("Last-page search stopped; refresh and retry".into());
            return false;
        }
        let next = match kind {
            WrapQueue::Decisions => self.request_next,
            WrapQueue::Inbox => self.inbox_next,
            WrapQueue::Notices => self.notice_next,
        };
        let Some(next) = next else {
            self.wrap_scan = None;
            self.status = None;
            return false;
        };
        if pages >= 999 {
            self.wrap_scan = None;
            self.status = Some("Last-page search stopped after 1000 pages".into());
            return false;
        }
        self.wrap_scan = Some((kind, pages + 1));
        match kind {
            WrapQueue::Decisions => {
                self.request_previous.push(self.request_offset);
                self.request_offset = next;
                self.request_loaded = false;
                self.request_select_last = Some(true);
            }
            WrapQueue::Inbox => {
                self.inbox_previous.push(self.inbox_offset);
                self.inbox_offset = next;
                self.inbox_loaded = false;
                self.inbox_select_last = Some(true);
            }
            WrapQueue::Notices => {
                self.notice_previous.push(self.notice_offset);
                self.notice_offset = next;
                self.notice_loaded = false;
                self.notice_select_last = Some(true);
            }
        }
        true
    }
    fn cancel_wrap_scan(&mut self, message: &str) -> Option<Action> {
        let (kind, _) = self.wrap_scan.take()?;
        self.status = Some(message.into());
        let action = match kind {
            WrapQueue::Decisions => {
                self.request_offset = 0;
                self.request_previous.clear();
                self.request_loaded = false;
                self.request_select_last = Some(false);
                Action::ReloadRequests
            }
            WrapQueue::Inbox => {
                self.inbox_offset = 0;
                self.inbox_previous.clear();
                self.inbox_loaded = false;
                self.inbox_select_last = Some(false);
                Action::ReloadInbox
            }
            WrapQueue::Notices => {
                self.reset_notice_page();
                Action::ReloadNotices
            }
        };
        Some(action)
    }
    fn cancel_navigation_scan(&mut self) -> Option<Action> {
        if self.request_selection_scan.is_some()
            && !self.inbox_view
            && !self.notice_view
            && self.history.is_none()
            && !self.help
            && !self.filter_edit
            && !self.priority_edit
            && self.detail_page.is_none()
        {
            self.reset_request_page();
            self.request_review_required = true;
            self.status =
                Some("Decision search cancelled; review selection and press Enter".into());
            return Some(Action::ReloadRequests);
        }
        if self.inbox_selection_scan.is_some()
            && self.inbox_view
            && self.history.is_none()
            && !self.help
        {
            self.reset_inbox_selection_scan();
            self.inbox_review_required = true;
            self.status = Some("Message search cancelled; review selection and press Enter".into());
            return Some(Action::ReloadInbox);
        }
        if self.notice_selection_scan.is_some()
            && self.notice_view
            && self.history.is_none()
            && !self.help
        {
            self.reset_notice_page();
            self.notice_review_required = true;
            self.status = Some("Notice search cancelled; review selection and press Enter".into());
            return Some(Action::ReloadNotices);
        }
        if let Some(action) = self.cancel_wrap_scan("Last-page search cancelled") {
            return Some(action);
        }
        if let Some(group) = &mut self.group {
            if group.wrap_scan.take().is_some() {
                group.previous.clear();
                group.load(0, false);
                return Some(Action::LoadGroup);
            }
        }
        if let Some(search) = &mut self.search {
            if search.wrap_scan.take().is_some() {
                search.after = None;
                search.previous.clear();
                search.select_last = false;
                search.selected = 0;
                search.loading = true;
                return Some(Action::LoadSearch(search.query.clone(), None));
            }
        }
        if let Some(overview) = &mut self.overview {
            // Do not consume input intended for a view layered over the scan.
            if self.history.is_none() && !self.help && overview.cancel_selection_scan() {
                overview.dirty = false;
                overview.shared_error = Some("Selection search cancelled; press R to retry".into());
                return Some(Action::Redraw);
            }
            if overview.shared_wrap_scan.take().is_some() {
                overview.shared_previous.clear();
                overview.load_work_page(0, false);
                return Some(Action::LoadOverview);
            }
        }
        None
    }

    fn retry_failed_selection_scan(&mut self, key: KeyEvent) -> Option<Action> {
        if key.code != KeyCode::Char('R')
            || key.modifiers != KeyModifiers::NONE
            || (!self.connection_unavailable && self.poll_error.is_none())
            || self.help
            || self.busy
            || self.history.is_some()
            || self.composer.is_some()
            || self.group.is_some()
            || self.overview.is_some()
            || self.search.is_some()
            || self.history_lookup.is_some()
            || self.editing
            || self.priority_edit
            || self.filter_edit
            || self.detail_page.is_some()
        {
            return None;
        }
        let action = if self.inbox_view && self.inbox_selection_scan.is_some() {
            Action::ReloadInbox
        } else if self.notice_view && self.notice_selection_scan.is_some() {
            Action::ReloadNotices
        } else if !self.inbox_view && !self.notice_view && self.request_selection_scan.is_some() {
            Action::ReloadRequests
        } else {
            return None;
        };
        if self.connection_unavailable {
            self.status = Some("Connection unavailable; selection search retained".into());
            self.status_expires = None;
            Some(Action::Redraw)
        } else {
            self.status = Some("Retrying selection search".into());
            self.status_expires = None;
            Some(action)
        }
    }
    // Presentation position maps back to the original suggestion index; custom is last.
    fn choices(&self) -> Vec<usize> {
        let Some(pending) = self.current() else {
            return Vec::new();
        };
        let mut indices = Vec::with_capacity(pending.request.options.len());
        if let Some(index) = pending.request.recommendation {
            indices.push(index);
        }
        indices.extend(
            (0..pending.request.options.len())
                .filter(|index| Some(*index) != pending.request.recommendation),
        );
        indices
    }
    // Paste is data, never a series of keypresses that could submit a draft.
    fn paste(&mut self, text: &str) -> Action {
        if self.help || self.busy {
            return Action::None;
        }
        if let Some(draft) = &mut self.approval_grant {
            draft.insert(text);
            return Action::Redraw;
        }
        if let Some(action) = self.cancel_navigation_scan() {
            return action;
        }
        if let Some(composer) = &mut self.composer {
            if composer.error.is_some()
                || composer.confirm_discard
                || composer.destination_review.is_some()
            {
                return Action::None;
            }
            if let Some(draft) = &mut composer.proposal {
                if draft.stage < 7 {
                    insert_draft(
                        &mut draft.fields[draft.stage],
                        &mut composer.cursor,
                        &mut composer.selection_anchor,
                        text,
                    );
                }
                return Action::Redraw;
            }
            if let Some(target) = &mut composer.target_draft {
                let filtered: String = text.chars().filter(|c| !c.is_control()).collect();
                if !filtered.is_empty() {
                    insert_draft(
                        target,
                        &mut composer.target_cursor,
                        &mut composer.target_selection_anchor,
                        &filtered,
                    );
                }
                return Action::Redraw;
            }
            if composer.reply_to.is_none() {
                let body = &mut composer.fields[3];
                insert_draft(
                    body,
                    &mut composer.cursor,
                    &mut composer.selection_anchor,
                    text,
                );
                return Action::Redraw;
            }
            if composer.stage < composer.review_stage() {
                let index = composer.editing_field();
                if let Some(field) = composer.fields.get_mut(index) {
                    insert_draft(
                        field,
                        &mut composer.cursor,
                        &mut composer.selection_anchor,
                        text,
                    );
                    return Action::Redraw;
                }
            }
            return Action::None;
        }
        if let Some(lookup) = &mut self.history_lookup {
            if lookup.kind.is_some() {
                let digits: String = text.chars().filter(char::is_ascii_digit).collect();
                if !digits.is_empty() {
                    insert_draft(
                        &mut lookup.id,
                        &mut lookup.cursor,
                        &mut lookup.selection_anchor,
                        &digits,
                    );
                }
                lookup.invalid = false;
                return Action::Redraw;
            }
            return Action::None;
        }
        if let Some(search) = &mut self.search {
            if search.editing && !search.loading {
                insert_search(search, text);
                return Action::Redraw;
            }
            return Action::None;
        }
        if self.editing {
            delete_selection(
                &mut self.custom,
                &mut self.custom_cursor,
                &mut self.custom_selection_anchor,
            );
            let at = self
                .custom
                .grapheme_indices(true)
                .nth(self.custom_cursor)
                .map(|(i, _)| i)
                .unwrap_or(self.custom.len());
            self.custom.insert_str(at, text);
            self.custom_cursor = self.custom[..at + text.len()].graphemes(true).count();
            return Action::Redraw;
        }
        Action::None
    }
    fn project_pane_key(&mut self, key: KeyEvent) -> Option<Action> {
        let pane = &mut self.projects_pane;
        if pane.filter_edit {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => pane.filter_edit = false,
                KeyCode::Backspace => {
                    pane.filter.pop();
                }
                KeyCode::Char(c)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    pane.filter.push(c);
                }
                _ => return Some(Action::None),
            }
            pane.detail_scroll = 0;
            return Some(Action::Redraw);
        }
        if key.code == KeyCode::Char('P') {
            pane.focused = !pane.focused;
            if !pane.focused && pane.completed {
                pane.completed = false;
                pane.records.clear();
                pane.dirty = true;
                pane.filter.clear();
            }
            return Some(Action::Redraw);
        }
        if !pane.focused {
            return None;
        }
        let mut action = Action::Redraw;
        match key.code {
            KeyCode::Esc => {
                return self.project_pane_key(KeyEvent::new(KeyCode::Char('P'), KeyModifiers::NONE))
            }
            KeyCode::Char('q' | '?') => return None,
            KeyCode::Up | KeyCode::Char('k') => pane.move_selection(false, None),
            KeyCode::Down | KeyCode::Char('j') => pane.move_selection(true, None),
            KeyCode::Char('s') if !pane.completed => {
                pane.move_selection(true, Some((self.stale_after, WorkFreshness::Stale)))
            }
            KeyCode::Char('u') if !pane.completed => {
                pane.move_selection(true, Some((self.stale_after, WorkFreshness::Unknown)))
            }
            KeyCode::Char('b') if !pane.completed => pane.move_to_blocked(),
            KeyCode::Char('c') => {
                pane.completed = !pane.completed;
                pane.records.clear();
                pane.selected_id = None;
                pane.filter.clear();
                pane.detail_scroll = 0;
                pane.dirty = true;
            }
            KeyCode::Char('/') => pane.filter_edit = true,
            KeyCode::PageDown => pane.detail_scroll = pane.detail_scroll.saturating_add(1),
            KeyCode::PageUp => pane.detail_scroll = pane.detail_scroll.saturating_sub(1),
            KeyCode::Char('R') if pane.error.is_some() => pane.dirty = true,
            KeyCode::Char('r')
                if !self.connection_unavailable
                    && pane.error.is_none()
                    && self.suspended_instruction.is_none() =>
            {
                let visible = pane.visible();
                let Some((id, author)) = pane
                    .selected(&visible)
                    .and_then(|(_, project)| project.reply_source(pane.completed))
                else {
                    return Some(Action::None);
                };
                match Composer::project_reply(id, author) {
                    Ok(composer) => {
                        self.composer = Some(composer);
                        self.status = None;
                    }
                    Err(error) => {
                        self.status = Some(format!("Cannot create reply identity: {error}"))
                    }
                }
            }
            KeyCode::Enter | KeyCode::Char('H')
                if !self.connection_unavailable && pane.error.is_none() =>
            {
                let visible = pane.visible();
                let Some(id) = pane
                    .selected(&visible)
                    .and_then(|(_, project)| project.pending_decision)
                else {
                    return Some(Action::None);
                };
                if key.code == KeyCode::Char('H') || self.suspended_answer.is_some() {
                    return Some(Action::OpenHistory(HistoryKind::Decision, id));
                }
                pane.focused = false;
                if pane.completed {
                    pane.completed = false;
                    pane.records.clear();
                    pane.filter.clear();
                    pane.dirty = true;
                }
                if let Some(index) = self
                    .requests
                    .iter()
                    .position(|item| item.id == id)
                    .filter(|_| !self.resurfacing)
                {
                    self.current = index;
                    self.reset_selection();
                } else {
                    self.resurfacing = false;
                    self.request_filter = None;
                    self.reset_request_page();
                    self.request_selection_scan = Some((id, 0));
                    action = Action::ReloadRequests;
                }
            }
            _ => return Some(Action::None),
        }
        Some(action)
    }

    fn key(&mut self, key: KeyEvent) -> Action {
        if key.kind != KeyEventKind::Press {
            return Action::None;
        }
        let navigation = !self.help
            && !self.busy
            && !self.editing
            && !self.priority_edit
            && !self.filter_edit
            && self.composer.is_none()
            && self.history.is_none()
            && self.history_lookup.is_none()
            && self.search.is_none()
            && self.group.is_none()
            && self.overview.is_none()
            && self.detail_page.is_none();
        let key = if navigation {
            match self.keybindings.translate(
                key,
                !self.inbox_view && !self.notice_view,
                self.resurfacing,
                self.inbox_view,
            ) {
                Some(key) => key,
                None => return Action::None,
            }
        } else {
            key
        };
        self.mouse_start = None;
        self.mouse_selection = None;
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Action::Quit;
        }
        if matches!(key.code, KeyCode::Char('x' | 'w'))
            && key.modifiers.contains(KeyModifiers::CONTROL)
            && !self.help
        {
            let composer_body = self.composer.as_ref().is_some_and(|composer| {
                composer.error.is_none()
                    && composer
                        .proposal
                        .as_ref()
                        .is_none_or(|draft| draft.stage < 7)
                    && !composer.confirm_discard
                    && composer.target_draft.is_none()
                    && composer.destination_review.is_none()
                    && !composer.routing_review
                    && (composer.reply_to.is_none() || composer.stage == 1)
            });
            if composer_body || (self.editing && self.composer.is_none()) {
                return if key.code == KeyCode::Char('x') {
                    Action::ExternalEditor
                } else {
                    Action::TranscribeDraft
                };
            }
        }

        if let Some(action) = self.retry_failed_selection_scan(key) {
            return action;
        }
        if let Some(action) = self.cancel_navigation_scan() {
            return action;
        }
        if self.priority_edit
            && self.request_selection_scan.is_some()
            && matches!(key.code, KeyCode::Char('0'..='5'))
        {
            self.status =
                Some("Decision is still being located; wait before changing importance".into());
            return Action::Redraw;
        }
        if navigation
            && key.modifiers == KeyModifiers::NONE
            && key.code == KeyCode::Char('c')
            && !self.inbox_view
            && !self.notice_view
            && self.request_review_required
            && self.request_loaded
            && self.current().is_some()
        {
            // Inspection is safe before review, but must not mark the
            // replacement as seen implicitly.
            self.detail_option = None;
            self.detail_page = Some(0);
            return Action::OpenDecisionDetail(None);
        }
        if navigation && key.modifiers == KeyModifiers::NONE {
            let (review, ready, selected, action) = if self.inbox_view {
                (
                    &mut self.inbox_review_required,
                    self.inbox_loaded,
                    !self.inbox.is_empty(),
                    matches!(key.code, KeyCode::Char('D' | 'A' | 'r' | 'S' | 'H' | 'O'))
                        || (key.code == KeyCode::Char('R')
                            && self.poll_error.is_none()
                            && !self.connection_unavailable),
                )
            } else if self.notice_view {
                (
                    &mut self.notice_review_required,
                    self.notice_loaded,
                    !self.notices.is_empty(),
                    matches!(key.code, KeyCode::Char('d' | 'f' | 'S')),
                )
            } else {
                (
                    &mut self.request_review_required,
                    self.request_loaded,
                    !self.requests.is_empty(),
                    matches!(
                        key.code,
                        KeyCode::Char(
                            'f' | 'C'
                                | 'X'
                                | 'Z'
                                | 'd'
                                | 'p'
                                | 'a'
                                | 'A'
                                | 'U'
                                | 'S'
                                | 'H'
                                | 'G'
                                | 'O'
                        )
                    ),
                )
            };
            if *review {
                if key.code == KeyCode::Enter {
                    if ready && selected {
                        *review = false;
                        self.status =
                            Some("Selection reviewed; action requires a separate key".into());
                    } else {
                        self.status = Some("No loaded selection to review".into());
                    }
                    self.status_expires = None;
                    return Action::Redraw;
                }
                if action {
                    self.status =
                        Some("Review the current selection and press Enter before acting".into());
                    self.status_expires = None;
                    return Action::Redraw;
                }
            }
        }
        if self.help {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('?'))
                || (key.code == KeyCode::Char('g') && key.modifiers.contains(KeyModifiers::CONTROL))
            {
                self.help = false;
                return Action::Redraw;
            }
            match key.code {
                KeyCode::Char('j') | KeyCode::Down | KeyCode::Right => {
                    self.help_page = self
                        .help_page
                        .min(self.help_max.get())
                        .saturating_add(1)
                        .min(self.help_max.get())
                }
                KeyCode::Char('k') | KeyCode::Up | KeyCode::Left => {
                    self.help_page = self.help_page.min(self.help_max.get()).saturating_sub(1)
                }
                _ => return Action::None,
            }
            return Action::Redraw;
        }
        if (key.code == KeyCode::Char('g') && key.modifiers.contains(KeyModifiers::CONTROL))
            || (key.code == KeyCode::Char('?')
                && self.composer.is_none()
                && self.approval_grant.is_none()
                && !self.editing
                && self.history_lookup.is_none()
                && !self.search.as_ref().is_some_and(|search| search.editing))
        {
            self.help = true;
            self.help_page = 0;
            return Action::Redraw;
        }
        if key.code == KeyCode::Char('n')
            && key.modifiers.contains(KeyModifiers::CONTROL)
            && (self.editing
                || self.composer.as_ref().is_some_and(|c| {
                    c.target_draft.is_none() && (c.reply_to.is_none() || c.stage == 1)
                }))
        {
            return self.paste("\n");
        }
        if let Some(draft) = &mut self.approval_grant {
            if draft.confirm_discard {
                if key.code == KeyCode::Char('y') {
                    self.approval_grant = None;
                } else if matches!(key.code, KeyCode::Esc | KeyCode::Char('n')) {
                    draft.confirm_discard = false;
                }
                return Action::Redraw;
            }
            if draft.error.is_some() {
                match key.code {
                    KeyCode::Esc => {
                        draft.confirm_discard = true;
                        return Action::Redraw;
                    }
                    KeyCode::Enter if !draft.rejected && !self.connection_unavailable => {
                        return Action::Submit(draft.operation())
                    }
                    _ => return Action::None,
                }
            }
            if draft.stage == 3 {
                let last = draft.pages().len().saturating_sub(1);
                match key.code {
                    KeyCode::Esc => {
                        draft.stage = 2;
                        draft.cursor = draft.fields[2].graphemes(true).count();
                        draft.selection_anchor = None;
                    }
                    KeyCode::Char('n') | KeyCode::Right if draft.review_page < last => {
                        draft.review_page += 1
                    }
                    KeyCode::Char('p') | KeyCode::Left if draft.review_page > 0 => {
                        draft.review_page -= 1
                    }
                    KeyCode::Enter if draft.review_page < last => draft.review_page += 1,
                    KeyCode::Enter if !self.connection_unavailable => {
                        return Action::Submit(draft.operation())
                    }
                    _ => return Action::None,
                }
                return Action::Redraw;
            }
            match key.code {
                KeyCode::Esc if draft.stage == 0 => {
                    self.approval_grant = None;
                    return Action::Redraw;
                }
                KeyCode::Esc => {
                    draft.stage -= 1;
                    draft.cursor = draft.fields[draft.stage].graphemes(true).count();
                    draft.selection_anchor = None;
                }
                KeyCode::Enter if !draft.fields[draft.stage].trim().is_empty() => {
                    draft.stage += 1;
                    draft.cursor = 0;
                    draft.selection_anchor = None;
                    draft.review_page = 0;
                }
                KeyCode::Char(c)
                    if !c.is_control()
                        && !key
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    draft.insert(&c.to_string())
                }
                _ => edit_draft_key(
                    &mut draft.fields[draft.stage],
                    &mut draft.cursor,
                    &mut draft.selection_anchor,
                    key,
                ),
            }
            return Action::Redraw;
        }
        if let Some(composer) = &mut self.composer {
            if let Some(draft) = &mut composer.proposal {
                if composer.confirm_discard {
                    if key.code == KeyCode::Char('y') {
                        self.composer = None;
                    } else {
                        composer.confirm_discard = false;
                    }
                    return Action::Redraw;
                }
                if composer.error.is_some() {
                    return match key.code {
                        KeyCode::Esc => {
                            composer.confirm_discard = true;
                            Action::Redraw
                        }
                        KeyCode::Enter
                            if !self.connection_unavailable
                                && !composer
                                    .error
                                    .as_deref()
                                    .is_some_and(|e| e.starts_with("Rejected:")) =>
                        {
                            composer
                                .followup_operation()
                                .map_or(Action::None, Action::SendFollowup)
                        }
                        _ => Action::None,
                    };
                }
                if draft.stage == 7 {
                    let last = proposal_review_pages(
                        draft,
                        &composer.fields,
                        composer.followup.map(|(_, id)| id),
                    )
                    .len()
                    .saturating_sub(1);
                    match key.code {
                        KeyCode::Esc => {
                            draft.stage = 6;
                            composer.cursor = draft.fields[6].graphemes(true).count();
                            composer.selection_anchor = None;
                        }
                        KeyCode::Char('p') | KeyCode::Left => {
                            draft.review_page = draft.review_page.saturating_sub(1)
                        }
                        KeyCode::Char('n') | KeyCode::Right | KeyCode::Enter
                            if draft.review_page < last =>
                        {
                            draft.review_page += 1
                        }
                        KeyCode::Enter if !self.connection_unavailable => {
                            return composer
                                .followup_operation()
                                .map_or(Action::None, Action::SendFollowup)
                        }
                        _ => return Action::None,
                    }
                    return Action::Redraw;
                }
                match key.code {
                    KeyCode::Esc if draft.stage == 0 => {
                        self.composer = None;
                        return Action::Redraw;
                    }
                    KeyCode::Esc => {
                        draft.stage -= 1;
                        composer.cursor = draft.fields[draft.stage].graphemes(true).count();
                        composer.selection_anchor = None;
                    }
                    KeyCode::Enter => {
                        if draft.stage == 6 {
                            match draft.proposal() {
                                Ok(proposal) => {
                                    let operation = Operation::ProposeDecisionRevision {
                                        identity: composer.fields[0].clone(),
                                        decision_id: composer
                                            .followup
                                            .map(|(_, id)| id)
                                            .unwrap_or_default(),
                                        recipient: composer.fields[2].clone(),
                                        proposal,
                                        observe_listener: true,
                                    };
                                    match serde_json::to_vec(&operation) {
                                        Ok(bytes) if bytes.len() + 128 <= crate::protocol::MAX_MESSAGE_BYTES as usize => {
                                            draft.stage = 7;
                                            draft.review_page = 0;
                                            draft.validation_error = None;
                                        }
                                        _ => draft.validation_error = Some("Proposal exceeds the request size limit; shorten a field".into()),
                                    }
                                }
                                Err(error) => draft.validation_error = Some(error),
                            }
                        } else {
                            draft.stage += 1;
                            composer.cursor = draft.fields[draft.stage].graphemes(true).count();
                            composer.selection_anchor = None;
                            draft.validation_error = None;
                        }
                    }
                    _ => edit_draft_key(
                        &mut draft.fields[draft.stage],
                        &mut composer.cursor,
                        &mut composer.selection_anchor,
                        key,
                    ),
                }
                return Action::Redraw;
            }
            if composer.reply_to.is_none() {
                if key.code == KeyCode::Char('o')
                    && key.modifiers.contains(KeyModifiers::CONTROL)
                    && !composer.shared_work
                    && composer.correction.is_none()
                    && composer.source_feedback.is_none()
                {
                    self.suspended_instruction = self.composer.take();
                    return Action::Redraw;
                }
                if composer.confirm_discard {
                    if key.code == KeyCode::Char('y') {
                        self.composer = None;
                    } else {
                        composer.confirm_discard = false;
                    }
                    return Action::Redraw;
                }
                if let Some(target) = &mut composer.target_draft {
                    match key.code {
                        KeyCode::Esc => composer.target_draft = None,
                        KeyCode::Enter if !target.trim().is_empty() => {
                            composer.fields[composer.target_edit_field] = target.clone();
                            composer.target_draft = None;
                        }
                        KeyCode::Char('d')
                            if key.modifiers.contains(KeyModifiers::CONTROL)
                                && composer.target_edit_field == 2 =>
                        {
                            composer.fields[2].clear();
                            composer.target_draft = None;
                        }
                        _ => edit_draft_key(
                            target,
                            &mut composer.target_cursor,
                            &mut composer.target_selection_anchor,
                            key,
                        ),
                    }
                    return Action::Redraw;
                }
                if let Some(page) = composer.destination_review {
                    match key.code {
                        KeyCode::Esc | KeyCode::Char('q') => composer.destination_review = None,
                        KeyCode::Down | KeyCode::Right | KeyCode::Char('j') => {
                            let last = composer.destination_pages().len().saturating_sub(1);
                            composer.destination_review = Some(page.saturating_add(1).min(last));
                        }
                        KeyCode::Up | KeyCode::Left | KeyCode::Char('k') => {
                            composer.destination_review = Some(page.saturating_sub(1))
                        }
                        _ => {}
                    }
                    return Action::Redraw;
                }
                match key.code {
                    KeyCode::Esc if composer.error.is_some() => composer.confirm_discard = true,
                    KeyCode::Esc => self.composer = None,
                    KeyCode::Char('t')
                        if key.modifiers.contains(KeyModifiers::CONTROL)
                            && !composer.shared_work
                            && !composer.has_followup()
                            && composer.correction.is_none()
                            && composer.source_feedback.is_none()
                            && composer.error.is_none() =>
                    {
                        composer.target_edit_field = 2;
                        composer.target_draft = Some(composer.fields[2].clone());
                        composer.target_cursor = composer.fields[2].graphemes(true).count();
                        composer.target_selection_anchor = None;
                    }
                    KeyCode::Char('y') | KeyCode::Char('b')
                        if key.modifiers.contains(KeyModifiers::CONTROL)
                            && !composer.shared_work
                            && !composer.has_followup()
                            && composer.correction.is_none()
                            && composer.source_feedback.is_none()
                            && composer.error.is_none() =>
                    {
                        let field = if key.code == KeyCode::Char('y') { 0 } else { 1 };
                        composer.target_edit_field = field;
                        composer.target_draft = Some(composer.fields[field].clone());
                        composer.target_cursor = composer.fields[field].graphemes(true).count();
                        composer.target_selection_anchor = None;
                    }
                    KeyCode::Char('p')
                        if key.modifiers.contains(KeyModifiers::CONTROL)
                            && !composer.shared_work
                            && !composer.has_followup()
                            && composer.correction.is_none()
                            && composer.source_feedback.is_none() =>
                    {
                        composer.routing_review = true;
                        composer.destination_review = Some(0);
                    }
                    KeyCode::Char('r')
                        if key.modifiers.contains(KeyModifiers::CONTROL)
                            && composer.named_destination().is_some() =>
                    {
                        composer.routing_review = false;
                        composer.destination_review = Some(0);
                    }
                    KeyCode::Enter => {
                        if composer.source_feedback.is_some() {
                            if let Some(operation) = composer.source_feedback_operation() {
                                return Action::SendCorrection(operation);
                            }
                        } else if let Some(work) = composer.work() {
                            return Action::SendWork(work);
                        } else if composer.correction.is_some() {
                            if let Some(operation) = composer.correction_operation() {
                                return Action::SendCorrection(operation);
                            }
                        } else if composer.has_followup() {
                            if let Some(operation) = composer.followup_operation() {
                                return Action::SendFollowup(operation);
                            }
                        } else if let Some(message) = composer.message() {
                            return Action::SendInstruction(message);
                        }
                    }
                    _ if composer.error.is_none() => {
                        edit_draft_key(
                            &mut composer.fields[3],
                            &mut composer.cursor,
                            &mut composer.selection_anchor,
                            key,
                        );
                    }
                    _ => {}
                }
                return Action::Redraw;
            }
            match key.code {
                KeyCode::Esc => {
                    self.composer = None;
                    return Action::Redraw;
                }
                KeyCode::Char('j') | KeyCode::Down | KeyCode::Right
                    if composer.stage == composer.review_stage() =>
                {
                    let last = composer_pages(composer).len().saturating_sub(1);
                    composer.review_page = (composer.review_page + 1).min(last);
                }
                KeyCode::Char('k') | KeyCode::Up | KeyCode::Left
                    if composer.stage == composer.review_stage() =>
                {
                    composer.review_page = composer.review_page.saturating_sub(1);
                }
                KeyCode::Enter if composer.stage == composer.review_stage() => {
                    if composer.reply_to.is_some() {
                        if let Some(reply) = composer.reply() {
                            return if composer.handle_reply {
                                Action::HandleReply(reply)
                            } else {
                                Action::SendReply(reply)
                            };
                        }
                    } else if let Some(work) = composer.work() {
                        return Action::SendWork(work);
                    } else if let Some(message) = composer.message() {
                        return Action::SendInstruction(message);
                    }
                }
                KeyCode::Enter => {
                    let valid = composer
                        .fields
                        .get(composer.editing_field())
                        .is_some_and(|field| !field.is_empty());
                    if valid {
                        composer.stage += 1;
                        composer.cursor = 0;
                        composer.selection_anchor = None;
                        composer.error = None;
                    }
                }
                _ if composer.stage < composer.review_stage() && composer.error.is_none() => {
                    let index = composer.editing_field();
                    if let Some(field) = composer.fields.get_mut(index) {
                        edit_draft_key(
                            field,
                            &mut composer.cursor,
                            &mut composer.selection_anchor,
                            key,
                        );
                    }
                }
                _ => {}
            }
            return Action::Redraw;
        }
        if let Some(lookup) = &mut self.history_lookup {
            match key.code {
                KeyCode::Esc => self.history_lookup = None,
                KeyCode::Char('d') if lookup.kind.is_none() => {
                    lookup.kind = Some(HistoryKind::Decision)
                }
                KeyCode::Char('m') if lookup.kind.is_none() => {
                    lookup.kind = Some(HistoryKind::Message)
                }
                KeyCode::Char('n') if lookup.kind.is_none() => {
                    lookup.kind = Some(HistoryKind::Notice)
                }
                KeyCode::Enter => {
                    if let (Some(kind), Ok(id)) = (lookup.kind, lookup.id.parse::<i64>()) {
                        if id > 0 {
                            return Action::OpenHistory(kind, id);
                        }
                    }
                    lookup.invalid = true;
                }
                KeyCode::Char('0'..='9')
                | KeyCode::Left
                | KeyCode::Right
                | KeyCode::Home
                | KeyCode::End
                | KeyCode::Backspace
                | KeyCode::Delete
                    if lookup.kind.is_some() =>
                {
                    edit_draft_key(
                        &mut lookup.id,
                        &mut lookup.cursor,
                        &mut lookup.selection_anchor,
                        key,
                    );
                    lookup.invalid = false;
                }
                KeyCode::Char('a' | 'e')
                    if lookup.kind.is_some() && key.modifiers.contains(KeyModifiers::CONTROL) =>
                {
                    edit_draft_key(
                        &mut lookup.id,
                        &mut lookup.cursor,
                        &mut lookup.selection_anchor,
                        key,
                    );
                    lookup.invalid = false;
                }
                _ => return Action::None,
            }
            return Action::Redraw;
        }
        if let Some(history) = &mut self.history {
            match key.code {
                KeyCode::Char('r')
                    if self.suspended_instruction.is_none() && !self.connection_unavailable =>
                {
                    if let Some(sender) = history.reply_target() {
                        let mut composer = Composer {
                            reply_to: Some(history.id),
                            ..Composer::default()
                        };
                        composer.fields[2] = sender;
                        self.composer = Some(composer);
                        self.status = None;
                        return Action::Redraw;
                    }
                    return Action::None;
                }
                KeyCode::Char('O')
                    if matches!(history.kind, HistoryKind::Message | HistoryKind::Decision)
                        && !self.connection_unavailable
                        && !history.loading
                        && history.error.is_none() =>
                {
                    return Action::OpenHistoryWorkspace(history.kind, history.id);
                }
                KeyCode::Char('q') | KeyCode::Esc | KeyCode::Char('H') => {
                    return Action::CloseHistory
                }
                KeyCode::Char('V') => {
                    history.section = 4;
                    history.previous.clear();
                    history.reload();
                    return Action::LoadHistory;
                }
                KeyCode::Char('S')
                    if history.section == 4
                        && !history.loading
                        && history.error.is_none()
                        && !self.connection_unavailable =>
                {
                    if let Some(seen) = &history.operator_seen {
                        return Action::MarkSeen(history.kind, history.id, seen.revision);
                    }
                    return Action::None;
                }
                KeyCode::Char(c @ '1'..='3') => {
                    history.section = (c as usize) - ('1' as usize);
                    history.offset = 0;
                    history.previous.clear();
                    history.reload();
                    return Action::LoadHistory;
                }
                KeyCode::Char('5') => {
                    history.section = 5;
                    history.previous.clear();
                    history.reload();
                    return Action::LoadHistory;
                }
                KeyCode::Char('4')
                    if matches!(history.kind, HistoryKind::Message | HistoryKind::Decision) =>
                {
                    history.section = 3;
                    history.previous.clear();
                    history.reload();
                    return Action::LoadHistory;
                }
                KeyCode::Char('C')
                    if history.kind == HistoryKind::Decision && !history.preparing_correction =>
                {
                    if self.suspended_instruction.is_some() {
                        history.correction_error = Some("Resume the held instruction first".into());
                        return Action::Redraw;
                    }
                    return Action::PrepareCorrection(history.id);
                }
                KeyCode::Char('R') => {
                    history.loading = true;
                    history.needs_load = true;
                    history.error = None;
                    return Action::LoadHistory;
                }
                KeyCode::Home => history.scroll.set(0),
                KeyCode::End => history.scroll.set(history.max_scroll.get()),
                KeyCode::Char('j') | KeyCode::Down | KeyCode::PageDown | KeyCode::Char(']') => {
                    let current = history.scroll.get();
                    let max = history.max_scroll.get();
                    if (current >= max || key.code == KeyCode::Char(']'))
                        && history.next_offset.is_some()
                        && !history.loading
                    {
                        history.previous.push(history.offset);
                        history.offset = history.next_offset.unwrap_or(history.offset);
                        history.items.clear();
                        history.scroll.set(0);
                        history.anchor.set((0, 0, 0));
                        history.loading = true;
                        history.needs_load = true;
                        history.error = None;
                        return Action::LoadHistory;
                    }
                    let step = if key.code == KeyCode::PageDown {
                        usize::from(
                            terminal::size()
                                .map(|(_, h)| h)
                                .unwrap_or(24)
                                .saturating_sub(3),
                        )
                        .max(1)
                    } else {
                        1
                    };
                    history.scroll.set(current.saturating_add(step).min(max));
                }
                KeyCode::Char('k') | KeyCode::Up | KeyCode::PageUp | KeyCode::Char('[') => {
                    let current = history.scroll.get();
                    if (current == 0 || key.code == KeyCode::Char('['))
                        && !history.previous.is_empty()
                        && !history.loading
                    {
                        history.offset = history.previous.pop().unwrap_or(0);
                        history.items.clear();
                        history.scroll.set(usize::MAX);
                        history.anchor.set((0, 0, 0));
                        history.loading = true;
                        history.needs_load = true;
                        history.error = None;
                        return Action::LoadHistory;
                    }
                    let step = if key.code == KeyCode::PageUp {
                        usize::from(
                            terminal::size()
                                .map(|(_, h)| h)
                                .unwrap_or(24)
                                .saturating_sub(3),
                        )
                        .max(1)
                    } else {
                        1
                    };
                    history.scroll.set(current.saturating_sub(step));
                }
                _ => return Action::None,
            }
            return Action::Redraw;
        }
        if let Some(group) = &mut self.group {
            return match key.code {
                KeyCode::Char('S')
                    if !group.loading && group.error.is_none() && !self.connection_unavailable =>
                {
                    group
                        .page
                        .as_ref()
                        .and_then(|page| page.members.get(group.selected))
                        .and_then(|member| {
                            member.operator_seen.as_ref().map(|seen| {
                                Action::MarkSeen(HistoryKind::Decision, member.id, seen.revision)
                            })
                        })
                        .unwrap_or(Action::None)
                }
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('G') => Action::CloseGroup,
                KeyCode::Char('R') => {
                    group.previous.clear();
                    group.selected = 0;
                    group.load(0, false);
                    Action::LoadGroup
                }
                KeyCode::Down | KeyCode::Char('j') if !group.loading => {
                    if let Some(page) = &group.page {
                        if group.selected + 1 < page.members.len() {
                            group.selected += 1;
                        } else if let Some(next) = page.next_offset {
                            group.previous.push(group.offset);
                            group.load(next, false);
                            return Action::LoadGroup;
                        } else if !page.members.is_empty() {
                            if group.offset > 0 {
                                group.previous.clear();
                                group.load(0, false);
                                return Action::LoadGroup;
                            }
                            group.selected = 0;
                        }
                    }
                    Action::Redraw
                }
                KeyCode::Up | KeyCode::Char('k') if !group.loading => {
                    if group.selected > 0 {
                        group.selected -= 1;
                    } else if let Some(previous) = group.previous.pop() {
                        group.load(previous, true);
                        return Action::LoadGroup;
                    } else if let Some(page) = &group.page {
                        if !page.members.is_empty() {
                            if let Some(next) = page.next_offset {
                                group.previous.push(group.offset);
                                group.wrap_scan = Some(0);
                                group.load(next, true);
                                return Action::LoadGroup;
                            }
                            group.selected = page.members.len() - 1;
                        }
                    }
                    Action::Redraw
                }
                KeyCode::Char('n') if !group.loading => {
                    if let Some(next) = group.page.as_ref().and_then(|page| page.next_offset) {
                        group.previous.push(group.offset);
                        group.selected = 0;
                        group.load(next, false);
                        Action::LoadGroup
                    } else {
                        Action::None
                    }
                }
                KeyCode::Char('b') if !group.loading => {
                    if let Some(previous) = group.previous.pop() {
                        group.selected = 0;
                        group.load(previous, false);
                        Action::LoadGroup
                    } else {
                        Action::None
                    }
                }
                KeyCode::Enter if !group.loading => group
                    .page
                    .as_ref()
                    .and_then(|page| page.members.get(group.selected))
                    .map_or(Action::None, |member| {
                        Action::OpenHistory(HistoryKind::Decision, member.id)
                    }),
                _ => Action::None,
            };
        }
        let search_active = self.search.is_some();
        if let Some(overview) = self.overview.as_mut().filter(|_| !search_active) {
            if overview.agent_selection_scan.is_some()
                && matches!(
                    key.code,
                    KeyCode::Esc
                        | KeyCode::Char('a' | 'p' | 's' | 'i' | 'w' | 'z' | 'P' | 'q' | 'v')
                )
            {
                overview.cancel_agent_scan();
                overview.shared_epoch = overview.shared_epoch.wrapping_add(1);
                overview.dirty = true;
            }
            if overview.project_mode
                && overview.project_review_required
                && !overview.loading
                && !overview.dirty
                && overview.error.is_none()
                && !self.connection_unavailable
            {
                match key.code {
                    KeyCode::Enter => {
                        overview.project_missing_id = None;
                        overview.project_review_required = false;
                        self.status = Some(
                            "Project selection reviewed; action requires a separate key".into(),
                        );
                        self.status_expires = None;
                        return Action::Redraw;
                    }
                    KeyCode::Char('o' | 'H') => {
                        self.status = Some(
                            "Review the project selection and press Enter before acting".into(),
                        );
                        self.status_expires = None;
                        return Action::Redraw;
                    }
                    _ => {}
                }
            }
            if overview.approval_mode {
                if overview.approval_confirmation.is_some() {
                    match key.code {
                        KeyCode::PageDown => {
                            overview.approval_scroll = overview
                                .approval_scroll
                                .saturating_add(4)
                                .min(overview.approval_max.get());
                            return Action::Redraw;
                        }
                        KeyCode::PageUp => {
                            overview.approval_scroll = overview
                                .approval_scroll
                                .min(overview.approval_max.get())
                                .saturating_sub(4);
                            return Action::Redraw;
                        }
                        KeyCode::Esc => {
                            overview.approval_confirmation = None;
                            return Action::Redraw;
                        }
                        KeyCode::Enter
                            if !self.connection_unavailable
                                && !overview.loading
                                && !overview.dirty
                                && overview.approval_error.is_none() =>
                        {
                            let Some(item) = overview.approval_confirmation.take() else {
                                return Action::None;
                            };
                            let identity = match Composer::with_identity("tui-revoke-") {
                                Ok(composer) => composer.fields[0].clone(),
                                Err(error) => {
                                    self.status = Some(format!("Cannot create identity: {error}"));
                                    return Action::Redraw;
                                }
                            };
                            self.approval_retry = Some((item.id, identity.clone()));
                            return Action::Submit(Operation::RevokeStandingApproval {
                                identity,
                                id: item.id,
                            });
                        }
                        _ => return Action::None,
                    }
                }
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('P') => {
                        overview.approval_mode = false;
                        overview.shared_epoch = overview.shared_epoch.wrapping_add(1);
                        return Action::Redraw;
                    }
                    KeyCode::Char('R') if !overview.loading => {
                        overview.dirty = true;
                        return Action::LoadOverview;
                    }
                    KeyCode::Char('c')
                        if overview.approval_error.is_some() && !overview.loading =>
                    {
                        overview.approval_offset = 0;
                        overview.approval_previous.clear();
                        overview.approval_selected = 0;
                        overview.approval_scroll = 0;
                        overview.approvals = None;
                        overview.approval_error = None;
                        overview.approval_selection_scan = None;
                        overview.shared_epoch = overview.shared_epoch.wrapping_add(1);
                        overview.dirty = true;
                        return Action::LoadOverview;
                    }
                    KeyCode::Char('g')
                        if self.approval_retry.is_none()
                            && !self.connection_unavailable
                            && !overview.loading
                            && !overview.dirty
                            && overview.approval_error.is_none() =>
                    {
                        match ApprovalGrantDraft::new() {
                            Ok(draft) => self.approval_grant = Some(draft),
                            Err(error) => {
                                self.status = Some(format!("Cannot create identity: {error}"))
                            }
                        }
                        return Action::Redraw;
                    }
                    KeyCode::Char('r')
                        if self.approval_retry.is_some() && !self.connection_unavailable =>
                    {
                        let (id, identity) = self.approval_retry.as_ref().expect("retry checked");
                        return Action::Submit(Operation::RevokeStandingApproval {
                            identity: identity.clone(),
                            id: *id,
                        });
                    }
                    KeyCode::Char('r')
                        if !self.connection_unavailable
                            && !overview.loading
                            && !overview.dirty
                            && overview.approval_error.is_none() =>
                    {
                        if let Some(item) = overview
                            .approvals
                            .as_ref()
                            .and_then(|page| page.approvals.get(overview.approval_selected))
                            .filter(|item| item.revoked_at.is_none())
                        {
                            overview.approval_confirmation = Some(item.clone());
                            overview.approval_scroll = 0;
                            return Action::Redraw;
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j')
                        if !overview.loading
                            && !overview.dirty
                            && overview.approval_error.is_none() =>
                    {
                        let count = overview
                            .approvals
                            .as_ref()
                            .map_or(0, |page| page.approvals.len());
                        overview.approval_selected = overview
                            .approval_selected
                            .saturating_add(1)
                            .min(count.saturating_sub(1));
                        overview.approval_scroll = 0;
                        return Action::Redraw;
                    }
                    KeyCode::Up | KeyCode::Char('k')
                        if !overview.loading
                            && !overview.dirty
                            && overview.approval_error.is_none() =>
                    {
                        overview.approval_selected = overview.approval_selected.saturating_sub(1);
                        overview.approval_scroll = 0;
                        return Action::Redraw;
                    }
                    KeyCode::PageDown => {
                        overview.approval_scroll = overview
                            .approval_scroll
                            .saturating_add(4)
                            .min(overview.approval_max.get());
                        return Action::Redraw;
                    }
                    KeyCode::PageUp => {
                        overview.approval_scroll = overview
                            .approval_scroll
                            .min(overview.approval_max.get())
                            .saturating_sub(4);
                        return Action::Redraw;
                    }
                    KeyCode::Char('n') if !overview.loading && !overview.dirty => {
                        if let Some(next) = overview
                            .approvals
                            .as_ref()
                            .and_then(|page| page.next_offset)
                        {
                            overview.approval_previous.push(overview.approval_offset);
                            overview.approval_offset = next;
                            overview.approval_selected = 0;
                            overview.approval_scroll = 0;
                            overview.approvals = None;
                            overview.shared_epoch = overview.shared_epoch.wrapping_add(1);
                            overview.dirty = true;
                            return Action::LoadOverview;
                        }
                    }
                    KeyCode::Char('b') if !overview.loading && !overview.dirty => {
                        if let Some(previous) = overview.approval_previous.pop() {
                            overview.approval_offset = previous;
                            overview.approval_selected = 0;
                            overview.approval_scroll = 0;
                            overview.approvals = None;
                            overview.shared_epoch = overview.shared_epoch.wrapping_add(1);
                            overview.dirty = true;
                            return Action::LoadOverview;
                        }
                    }
                    _ => {}
                }
                return Action::None;
            }
            return match key.code {
                KeyCode::Char('O')
                    if overview.waiting_mode
                        && !overview.sources_mode
                        && !self.connection_unavailable
                        && !overview.loading
                        && !overview.dirty
                        && overview.waiting_error.is_none() =>
                {
                    overview
                        .waiting
                        .as_ref()
                        .and_then(|page| page.messages.get(overview.waiting_selected))
                        .map_or(Action::None, |item| {
                            Action::OpenWorkspace(item.message.context.clone().unwrap_or_default())
                        })
                }
                KeyCode::Char('H')
                    if overview.waiting_mode
                        && !overview.sources_mode
                        && !self.connection_unavailable
                        && !overview.loading
                        && !overview.dirty
                        && overview.waiting_error.is_none() =>
                {
                    overview
                        .waiting
                        .as_ref()
                        .and_then(|page| page.messages.get(overview.waiting_selected))
                        .map_or(Action::None, |item| {
                            Action::OpenHistory(HistoryKind::Message, item.id)
                        })
                }
                KeyCode::Char('H')
                    if !overview.waiting_mode
                        && !self.connection_unavailable
                        && !overview.loading
                        && !overview.dirty =>
                {
                    let decision = if overview.shared_mode && overview.shared_error.is_none() {
                        overview
                            .shared
                            .as_ref()
                            .and_then(|page| page.items.get(overview.shared_selected))
                            .and_then(|item| item.pending_decision)
                    } else if overview.project_mode && overview.error.is_none() {
                        overview
                            .projects
                            .as_ref()
                            .and_then(|projects| {
                                projects
                                    .iter()
                                    .filter(|project| project.status != "completed")
                                    .nth(overview.project_selected)
                            })
                            .and_then(|project| project.pending_decision)
                    } else {
                        None
                    };
                    decision.map_or(Action::None, |id| {
                        Action::OpenHistory(HistoryKind::Decision, id)
                    })
                }
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('v') => {
                    self.overview = None;
                    Action::CloseOverview
                }
                KeyCode::Char('P') => {
                    overview.approval_mode = true;
                    overview.waiting_mode = false;
                    overview.build_mode = false;
                    overview.agent_mode = false;
                    overview.project_mode = false;
                    overview.shared_mode = false;
                    overview.approval_offset = 0;
                    overview.approval_previous.clear();
                    overview.approval_selected = 0;
                    overview.approval_scroll = 0;
                    overview.approvals = None;
                    overview.approval_error = None;
                    overview.approval_selection_scan = None;
                    overview.shared_epoch = overview.shared_epoch.wrapping_add(1);
                    overview.dirty = true;
                    Action::LoadOverview
                }
                KeyCode::Char('a') => {
                    overview.waiting_mode = false;
                    overview.build_mode = false;
                    overview.agent_mode = !overview.agent_mode;
                    overview.project_mode = false;
                    overview.shared_mode = false;
                    Action::Redraw
                }
                KeyCode::Char('s') => {
                    overview.build_mode = false;
                    overview.open_work_kind(false)
                }
                KeyCode::Char('i') => {
                    overview.build_mode = false;
                    overview.open_work_kind(true)
                }
                KeyCode::Char('B') if overview.shared_mode && !overview.completed_work_mode => {
                    overview.attention_work_state = !overview.attention_work_state;
                    overview.attention_work = None;
                    overview.shared_previous.clear();
                    overview.shared_error = None;
                    overview.load_work_page(0, false);
                    Action::LoadOverview
                }
                KeyCode::Char('t') if overview.shared_mode && !overview.completed_work_mode => {
                    overview.attention_work_state = false;
                    if overview.attention_work.is_some() {
                        overview.attention_work = None;
                    } else {
                        match (current_unix_time(), i64::try_from(self.stale_after)) {
                            (Some(now), Ok(threshold)) if threshold > 0 => {
                                overview.attention_work = Some((now, threshold))
                            }
                            _ => {
                                self.status = Some(
                                    "Cannot filter work: invalid clock or age threshold".into(),
                                );
                                return Action::Redraw;
                            }
                        }
                    }
                    overview.shared_previous.clear();
                    overview.shared_error = None;
                    overview.load_work_page(0, false);
                    Action::LoadOverview
                }
                KeyCode::Char('c') if overview.shared_mode => {
                    overview.completed_work_mode = !overview.completed_work_mode;
                    overview.attention_work = None;
                    overview.attention_work_state = false;
                    overview.shared_previous.clear();
                    overview.shared_error = None;
                    overview.load_work_page(0, false);
                    Action::LoadOverview
                }
                KeyCode::Char('w') | KeyCode::Char('z') => {
                    let sources_mode = key.code == KeyCode::Char('z');
                    overview.waiting_mode =
                        !overview.waiting_mode || overview.sources_mode != sources_mode;
                    overview.sources_mode = sources_mode;
                    overview.build_mode = false;
                    overview.agent_mode = false;
                    overview.project_mode = false;
                    overview.shared_mode = false;
                    overview.shared_epoch = overview.shared_epoch.wrapping_add(1);
                    overview.waiting_offset = 0;
                    overview.waiting_previous.clear();
                    overview.waiting_selected = 0;
                    overview.waiting_scroll = 0;
                    overview.waiting = None;
                    overview.sources = None;
                    overview.waiting_error = None;
                    overview.waiting_selection_scan = None;
                    overview.dirty = true;
                    Action::LoadOverview
                }
                KeyCode::Enter
                    if overview.waiting_mode
                        && overview.sources_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.waiting_error.is_none()
                        && !self.connection_unavailable =>
                {
                    if let Some(item) = overview
                        .sources
                        .as_ref()
                        .and_then(|page| page.sources.get(overview.waiting_selected))
                    {
                        let source = item.source.clone();
                        self.search = Some(SearchView {
                            query: source.clone(),
                            source_exact: Some(source.clone()),
                            loading: true,
                            ..SearchView::default()
                        });
                        Action::LoadSearch(source, None)
                    } else {
                        Action::None
                    }
                }
                KeyCode::Char('c')
                    if overview.waiting_mode
                        && overview.waiting_error.is_some()
                        && !overview.loading =>
                {
                    overview.waiting_offset = 0;
                    overview.waiting_previous.clear();
                    overview.waiting_selected = 0;
                    overview.waiting_scroll = 0;
                    overview.waiting = None;
                    overview.sources = None;
                    overview.waiting_error = None;
                    overview.waiting_selection_scan = None;
                    overview.shared_epoch = overview.shared_epoch.wrapping_add(1);
                    overview.dirty = true;
                    Action::LoadOverview
                }
                KeyCode::Char('c')
                    if overview.agent_mode
                        && overview.agent_error.is_some()
                        && !overview.loading =>
                {
                    overview.cancel_agent_scan();
                    overview.agent_offset = 0;
                    overview.agent_previous.clear();
                    overview.agent_scroll = 0;
                    overview.agent_loaded_offset = None;
                    overview.agents = None;
                    overview.agent_error = None;
                    overview.shared_epoch = overview.shared_epoch.wrapping_add(1);
                    overview.dirty = true;
                    Action::LoadOverview
                }
                KeyCode::Char('f') | KeyCode::Char('x')
                    if overview.waiting_mode
                        && overview.sources_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.waiting_error.is_none()
                        && !self.connection_unavailable =>
                {
                    if let Some(item) = overview
                        .sources
                        .as_ref()
                        .and_then(|page| page.sources.get(overview.waiting_selected))
                    {
                        match Composer::source_feedback(
                            item.source.clone(),
                            key.code == KeyCode::Char('f'),
                        ) {
                            Ok(composer) => self.composer = Some(composer),
                            Err(error) => {
                                self.status =
                                    Some(format!("Cannot create feedback identity: {error}"))
                            }
                        }
                        Action::Redraw
                    } else {
                        Action::None
                    }
                }
                KeyCode::Char('n')
                    if overview.waiting_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.waiting_error.is_none()
                        && !self.connection_unavailable =>
                {
                    if let Some(next) = if overview.sources_mode {
                        overview.sources.as_ref().and_then(|page| page.next_offset)
                    } else {
                        overview.waiting.as_ref().and_then(|page| page.next_offset)
                    } {
                        overview.waiting_previous.push(overview.waiting_offset);
                        overview.waiting_offset = next;
                        overview.waiting = None;
                        overview.sources = None;
                        overview.waiting_selected = 0;
                        overview.waiting_scroll = 0;
                        overview.shared_epoch = overview.shared_epoch.wrapping_add(1);
                        overview.dirty = true;
                        Action::LoadOverview
                    } else {
                        Action::None
                    }
                }
                KeyCode::Char('b')
                    if overview.waiting_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.waiting_error.is_none()
                        && !self.connection_unavailable =>
                {
                    if let Some(previous) = overview.waiting_previous.pop() {
                        overview.waiting_offset = previous;
                        overview.waiting = None;
                        overview.sources = None;
                        overview.waiting_selected = 0;
                        overview.waiting_scroll = 0;
                        overview.shared_epoch = overview.shared_epoch.wrapping_add(1);
                        overview.dirty = true;
                        Action::LoadOverview
                    } else {
                        Action::None
                    }
                }
                KeyCode::Down | KeyCode::Char('j')
                    if overview.waiting_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.waiting_error.is_none()
                        && !self.connection_unavailable =>
                {
                    let count = if overview.sources_mode {
                        overview
                            .sources
                            .as_ref()
                            .map_or(0, |page| page.sources.len())
                    } else {
                        overview
                            .waiting
                            .as_ref()
                            .map_or(0, |page| page.messages.len())
                    };
                    overview.waiting_selected =
                        wrapped_selection(overview.waiting_selected, count, true);
                    overview.waiting_scroll = 0;
                    Action::Redraw
                }
                KeyCode::Up | KeyCode::Char('k')
                    if overview.waiting_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.waiting_error.is_none()
                        && !self.connection_unavailable =>
                {
                    let count = if overview.sources_mode {
                        overview
                            .sources
                            .as_ref()
                            .map_or(0, |page| page.sources.len())
                    } else {
                        overview
                            .waiting
                            .as_ref()
                            .map_or(0, |page| page.messages.len())
                    };
                    overview.waiting_selected =
                        wrapped_selection(overview.waiting_selected, count, false);
                    overview.waiting_scroll = 0;
                    Action::Redraw
                }
                KeyCode::PageDown
                    if overview.waiting_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.waiting_error.is_none() =>
                {
                    overview.waiting_scroll = overview.waiting_scroll.saturating_add(4);
                    Action::Redraw
                }
                KeyCode::PageUp
                    if overview.waiting_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.waiting_error.is_none() =>
                {
                    overview.waiting_scroll = overview.waiting_scroll.saturating_sub(4);
                    Action::Redraw
                }
                KeyCode::Char('b')
                    if !overview.waiting_mode
                        && !overview.shared_mode
                        && !overview.agent_mode
                        && !overview.project_mode =>
                {
                    overview.build_mode = !overview.build_mode;
                    Action::Redraw
                }
                KeyCode::Char('n')
                    if overview.shared_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.shared_error.is_none()
                        && !self.connection_unavailable =>
                {
                    if let Some(next) = overview.shared.as_ref().and_then(|page| page.next_offset) {
                        overview.shared_previous.push(overview.shared_offset);
                        overview.load_work_page(next, false);
                        Action::LoadOverview
                    } else {
                        Action::None
                    }
                }
                KeyCode::Char('b')
                    if overview.shared_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.shared_error.is_none()
                        && !self.connection_unavailable =>
                {
                    if let Some(previous) = overview.shared_previous.pop() {
                        overview.load_work_page(previous, false);
                        Action::LoadOverview
                    } else {
                        Action::None
                    }
                }
                KeyCode::Down | KeyCode::Char('j')
                    if overview.shared_mode
                        && !overview.loading
                        && !overview.dirty
                        && !self.connection_unavailable
                        && overview.shared_error.is_none() =>
                {
                    let count = overview.shared.as_ref().map_or(0, |page| page.items.len());
                    let previous = overview.shared_selected;
                    if overview.shared_selected + 1 < count {
                        overview.shared_selected += 1;
                    } else if let Some(next) =
                        overview.shared.as_ref().and_then(|page| page.next_offset)
                    {
                        overview.shared_previous.push(overview.shared_offset);
                        overview.load_work_page(next, false);
                        return Action::LoadOverview;
                    } else if count > 0 {
                        if overview.shared_offset > 0 {
                            overview.shared_previous.clear();
                            overview.load_work_page(0, false);
                            return Action::LoadOverview;
                        }
                        overview.shared_selected = 0;
                    }
                    if previous != overview.shared_selected {
                        overview.shared_detail_scroll = 0;
                        overview.shared_detail_anchor = (0, 0, 0);
                    }
                    let capacity = usize::from(
                        terminal::size()
                            .map(|(_, h)| h)
                            .unwrap_or(24)
                            .saturating_sub(10)
                            / 2,
                    )
                    .max(1);
                    overview.shared_scroll = overview
                        .shared_selected
                        .saturating_sub(capacity.saturating_sub(1));
                    Action::Redraw
                }
                KeyCode::Up | KeyCode::Char('k')
                    if overview.shared_mode
                        && !overview.loading
                        && !overview.dirty
                        && !self.connection_unavailable
                        && overview.shared_error.is_none() =>
                {
                    let previous = overview.shared_selected;
                    if overview.shared_selected > 0 {
                        overview.shared_selected -= 1;
                    } else if let Some(previous) = overview.shared_previous.pop() {
                        overview.load_work_page(previous, true);
                        return Action::LoadOverview;
                    } else if let Some(page) = &overview.shared {
                        if !page.items.is_empty() {
                            if let Some(next) = page.next_offset {
                                overview.shared_previous.push(overview.shared_offset);
                                overview.shared_wrap_scan = Some(0);
                                overview.load_work_page(next, true);
                                return Action::LoadOverview;
                            }
                            overview.shared_selected = page.items.len() - 1;
                        }
                    }
                    if previous != overview.shared_selected {
                        overview.shared_detail_scroll = 0;
                        overview.shared_detail_anchor = (0, 0, 0);
                    }
                    let capacity = usize::from(
                        terminal::size()
                            .map(|(_, h)| h)
                            .unwrap_or(24)
                            .saturating_sub(10)
                            / 2,
                    )
                    .max(1);
                    overview.shared_scroll =
                        overview.shared_scroll.min(overview.shared_selected).max(
                            overview
                                .shared_selected
                                .saturating_sub(capacity.saturating_sub(1)),
                        );
                    Action::Redraw
                }
                KeyCode::PageDown
                    if overview.shared_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.shared_error.is_none()
                        && !self.connection_unavailable =>
                {
                    if let Some(work) = overview
                        .shared
                        .as_ref()
                        .and_then(|page| page.items.get(overview.shared_selected))
                    {
                        let width = usize::from(terminal::size().map(|(w, _)| w).unwrap_or(80));
                        let last = shared_work_detail_lines(work, width)
                            .len()
                            .saturating_sub(1);
                        overview.shared_detail_scroll =
                            overview.shared_detail_scroll.saturating_add(4).min(last);
                    }
                    Action::Redraw
                }
                KeyCode::PageUp
                    if overview.shared_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.shared_error.is_none()
                        && !self.connection_unavailable =>
                {
                    overview.shared_detail_scroll = overview.shared_detail_scroll.saturating_sub(4);
                    Action::Redraw
                }
                KeyCode::Char('n')
                    if overview.agent_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.agent_error.is_none()
                        && !self.connection_unavailable =>
                {
                    if let Some(next) = overview.agents.as_ref().and_then(|page| page.next_offset) {
                        overview.agent_previous.push(overview.agent_offset);
                        overview.agent_offset = next;
                        overview.agent_scroll = 0;
                        overview.dirty = true;
                        Action::LoadOverview
                    } else {
                        Action::None
                    }
                }
                KeyCode::Char('b')
                    if overview.agent_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.agent_error.is_none()
                        && !self.connection_unavailable =>
                {
                    if let Some(previous) = overview.agent_previous.pop() {
                        overview.agent_offset = previous;
                        overview.agent_scroll = 0;
                        overview.dirty = true;
                        Action::LoadOverview
                    } else {
                        Action::None
                    }
                }
                KeyCode::Down | KeyCode::Char('j')
                    if overview.agent_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.agent_error.is_none()
                        && !self.connection_unavailable =>
                {
                    let width = usize::from(terminal::size().map(|(w, _)| w).unwrap_or(80));
                    let len = overview
                        .agents
                        .as_ref()
                        .map_or(0, |page| agent_status_lines(page, width).len());
                    overview.agent_scroll = overview
                        .agent_scroll
                        .saturating_add(1)
                        .min(len.saturating_sub(1));
                    Action::Redraw
                }
                KeyCode::Up | KeyCode::Char('k')
                    if overview.agent_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.agent_error.is_none()
                        && !self.connection_unavailable =>
                {
                    overview.agent_scroll = overview.agent_scroll.saturating_sub(1);
                    Action::Redraw
                }
                KeyCode::Char('o')
                    if overview.project_mode
                        && !self.connection_unavailable
                        && !overview.loading
                        && !overview.dirty
                        && overview.error.is_none() =>
                {
                    overview
                        .objective
                        .as_ref()
                        .and_then(|objective| {
                            let selected = overview.projects.as_ref().and_then(|projects| {
                                projects
                                    .iter()
                                    .filter(|project| project.status != "completed")
                                    .nth(overview.project_selected)
                            });
                            let target = match selected {
                                Some(project)
                                    if objective.project_id.as_deref()
                                        != Some(project.id.as_str()) =>
                                {
                                    Some(project.id.clone())
                                }
                                _ => None,
                            };
                            if selected.is_none() && objective.project_id.is_none() {
                                None
                            } else {
                                Some(Action::Submit(Operation::SetPrimaryObjective {
                                    project_id: target,
                                    expected_revision: objective.revision,
                                }))
                            }
                        })
                        .unwrap_or(Action::None)
                }
                KeyCode::Char('p') if !overview.project_mode => {
                    overview.waiting_mode = false;
                    overview.build_mode = false;
                    overview.agent_mode = false;
                    overview.shared_mode = false;
                    overview.project_mode = true;
                    Action::Redraw
                }
                KeyCode::Char('p') => {
                    overview.project_mode = false;
                    Action::Redraw
                }
                KeyCode::Down | KeyCode::Char('j')
                    if overview.project_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.error.is_none()
                        && !self.connection_unavailable =>
                {
                    let count = overview.projects.as_ref().map_or(0, |projects| {
                        projects
                            .iter()
                            .filter(|project| project.status != "completed")
                            .count()
                    });
                    let next = wrapped_selection(overview.project_selected, count, true);
                    if next != overview.project_selected {
                        overview.project_missing_id = None;
                    }
                    overview.project_selected = next;
                    overview.project_detail_scroll = 0;
                    let capacity = usize::from(
                        terminal::size()
                            .map(|(_, rows)| rows)
                            .unwrap_or(24)
                            .saturating_sub(13)
                            / 2,
                    )
                    .max(1);
                    overview.project_scroll = overview
                        .project_selected
                        .saturating_sub(capacity.saturating_sub(1));
                    Action::Redraw
                }
                KeyCode::Up | KeyCode::Char('k')
                    if overview.project_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.error.is_none()
                        && !self.connection_unavailable =>
                {
                    let count = overview.projects.as_ref().map_or(0, |projects| {
                        projects
                            .iter()
                            .filter(|project| project.status != "completed")
                            .count()
                    });
                    let next = wrapped_selection(overview.project_selected, count, false);
                    if next != overview.project_selected {
                        overview.project_missing_id = None;
                    }
                    overview.project_selected = next;
                    overview.project_detail_scroll = 0;
                    let capacity = usize::from(
                        terminal::size()
                            .map(|(_, rows)| rows)
                            .unwrap_or(24)
                            .saturating_sub(13)
                            / 2,
                    )
                    .max(1);
                    overview.project_scroll =
                        overview.project_scroll.min(overview.project_selected).max(
                            overview
                                .project_selected
                                .saturating_sub(capacity.saturating_sub(1)),
                        );
                    Action::Redraw
                }
                KeyCode::PageDown
                    if overview.project_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.error.is_none()
                        && !self.connection_unavailable =>
                {
                    if let Some(project) = overview.projects.as_ref().and_then(|projects| {
                        projects
                            .iter()
                            .filter(|project| project.status != "completed")
                            .nth(overview.project_selected)
                    }) {
                        let width = usize::from(terminal::size().map(|(w, _)| w).unwrap_or(80));
                        let last = project_detail_lines(project, width).len().saturating_sub(1);
                        overview.project_detail_scroll =
                            overview.project_detail_scroll.saturating_add(4).min(last);
                    }
                    Action::Redraw
                }
                KeyCode::PageUp
                    if overview.project_mode
                        && !overview.loading
                        && !overview.dirty
                        && overview.error.is_none()
                        && !self.connection_unavailable =>
                {
                    overview.project_detail_scroll =
                        overview.project_detail_scroll.saturating_sub(4);
                    Action::Redraw
                }
                KeyCode::Char('R') if !overview.loading => {
                    overview.dirty = true;
                    Action::LoadOverview
                }
                _ => Action::None,
            };
        }
        if let Some(search) = &mut self.search {
            if key.code == KeyCode::Esc {
                self.search = None;
                return Action::CloseSearch;
            }
            if search.loading {
                return Action::None;
            }
            if search.editing {
                match key.code {
                    KeyCode::Enter if !search.query.trim().is_empty() => {
                        search.after = None;
                        search.previous.clear();
                        search.editing = false;
                        search.loading = true;
                        search.error = None;
                        return Action::LoadSearch(search.query.clone(), None);
                    }
                    KeyCode::Char(c)
                        if !c.is_control()
                            && !key
                                .modifiers
                                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                    {
                        insert_search(search, &c.to_string());
                    }
                    _ => edit_draft_key(
                        &mut search.query,
                        &mut search.cursor,
                        &mut search.selection_anchor,
                        key,
                    ),
                }
            } else {
                match key.code {
                    KeyCode::Char('e') => {
                        search.source_exact = None;
                        search.operator_review = false;
                        search.review_attention_only = false;
                        search.editing = true;
                        search.refresh_target = None;
                        search.refresh_pages = 0;
                        search.cursor = search.query.graphemes(true).count();
                        search.selection_anchor = None;
                    }
                    KeyCode::Char('u') if search.operator_review => {
                        search.review_attention_only = !search.review_attention_only;
                        search.after = None;
                        search.previous.clear();
                        search.selected = 0;
                        search.refresh_target = None;
                        search.refresh_pages = 0;
                        search.error = None;
                        search.loading = true;
                        return Action::LoadSearch(search.query.clone(), None);
                    }
                    KeyCode::Char('R') if search.error.is_some() => {
                        search.loading = true;
                        search.select_last = false;
                        return Action::LoadSearch(search.query.clone(), search.after);
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        let len = search.page.as_ref().map_or(0, |page| page.items.len());
                        if search.selected + 1 < len {
                            search.selected += 1;
                        } else if let Some(next) =
                            search.page.as_ref().and_then(|page| page.next_after)
                        {
                            search.previous.push(search.after);
                            search.after = Some(next);
                            search.select_last = false;
                            search.loading = true;
                            return Action::LoadSearch(search.query.clone(), Some(next));
                        } else if len > 0 {
                            if search.after.is_some() {
                                search.after = None;
                                search.previous.clear();
                                search.select_last = false;
                                search.loading = true;
                                return Action::LoadSearch(search.query.clone(), None);
                            }
                            search.selected = 0;
                        }
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        if search.selected > 0 {
                            search.selected -= 1;
                        } else if let Some(previous) = search.previous.pop() {
                            search.after = previous;
                            search.select_last = true;
                            search.loading = true;
                            return Action::LoadSearch(search.query.clone(), previous);
                        } else if let Some(page) = &search.page {
                            if !page.items.is_empty() {
                                if let Some(next) = page.next_after {
                                    search.previous.push(search.after);
                                    search.after = Some(next);
                                    search.select_last = true;
                                    search.wrap_scan = Some(0);
                                    search.loading = true;
                                    return Action::LoadSearch(search.query.clone(), Some(next));
                                }
                                search.selected = page.items.len() - 1;
                            }
                        }
                    }
                    KeyCode::Char('n') if search.error.is_none() => {
                        if let Some(next) = search.page.as_ref().and_then(|page| page.next_after) {
                            search.previous.push(search.after);
                            search.after = Some(next);
                            search.selected = 0;
                            search.select_last = false;
                            search.loading = true;
                            return Action::LoadSearch(search.query.clone(), Some(next));
                        }
                    }
                    KeyCode::Char('p') => {
                        if let Some(previous) = search.previous.pop() {
                            search.after = previous;
                            search.selected = 0;
                            search.select_last = false;
                            search.loading = true;
                            return Action::LoadSearch(search.query.clone(), previous);
                        }
                    }
                    KeyCode::Enter if search.error.is_none() => {
                        if let Some(item) = search
                            .page
                            .as_ref()
                            .and_then(|page| page.items.get(search.selected))
                        {
                            return Action::OpenHistory(item.kind, item.id);
                        }
                    }
                    _ => return Action::None,
                }
            }
            return Action::Redraw;
        }
        if self.filter_edit {
            let filter = match key.code {
                KeyCode::Esc => {
                    self.filter_edit = false;
                    return Action::Redraw;
                }
                KeyCode::Char('a') => None,
                KeyCode::Char(c @ '0'..='5') => Some(c as u8 - b'0'),
                _ => return Action::None,
            };
            self.filter_edit = false;
            if self.request_filter == filter {
                return Action::Redraw;
            }
            self.request_filter = filter;
            self.reset_request_page();
            return Action::ReloadRequests;
        }
        if key.code == KeyCode::Char('F')
            && !self.inbox_view
            && !self.notice_view
            && !self.resurfacing
            && !self.editing
            && !self.priority_edit
            && self.detail_page.is_none()
        {
            if self.suspended_answer.is_some() {
                self.status = Some("Resume or discard the held answer before filtering".into());
            } else {
                self.filter_edit = true;
            }
            return Action::Redraw;
        }
        if key.code == KeyCode::Char('o')
            && key.modifiers.contains(KeyModifiers::CONTROL)
            && !self.editing
        {
            if let Some(draft) = self.suspended_answer.take() {
                self.inbox_view = false;
                self.notice_view = false;
                self.requests = vec![draft.request];
                self.current = 0;
                self.request_offset = draft.offset;
                self.request_previous = draft.previous;
                self.request_next = None;
                self.request_select_last = None;
                self.request_loaded = true;
                self.selected = Some(self.choices().len());
                self.custom = draft.text;
                self.custom_cursor = draft.cursor.min(self.custom.graphemes(true).count());
                self.custom_selection_anchor = draft.selection_anchor;
                self.editing = true;
                self.list_focus = false;
                self.detail_page = None;
                self.detail_option = None;
                self.priority_edit = false;
                self.follow_answer = draft.follow_answer;
                self.detail_scroll.set(draft.scroll);
                self.detail_anchor.set(draft.anchor);
                self.draft_request_missing = true;
                if self.status.as_deref() == Some("Answer draft held; Ctrl-O resumes it") {
                    self.status = None;
                }
                return Action::ReloadRequests;
            }
        }
        if navigation && !self.inbox_view && !self.notice_view {
            if let Some(action) = self.project_pane_key(key) {
                return action;
            }
        }
        if key.code == KeyCode::Char('v')
            && !self.editing
            && !self.priority_edit
            && self.detail_page.is_none()
        {
            self.overview = Some(OverviewView {
                dirty: true,
                ..OverviewView::default()
            });
            return Action::LoadOverview;
        }
        if key.code == KeyCode::Char('r')
            && !self.inbox_view
            && !self.notice_view
            && !self.editing
            && !self.priority_edit
            && self.detail_page.is_none()
        {
            if self.suspended_answer.is_some() {
                self.status =
                    Some("Resume or discard the held answer before switching queues".into());
                return Action::Redraw;
            }
            return Action::ToggleResurfacing;
        }
        if key.code == KeyCode::Char('/')
            && !self.editing
            && !self.priority_edit
            && self.detail_page.is_none()
        {
            self.search = Some(SearchView {
                editing: true,
                ..SearchView::default()
            });
            return Action::Redraw;
        }
        if key.code == KeyCode::Char('!')
            && !self.editing
            && !self.priority_edit
            && self.detail_page.is_none()
        {
            self.search = Some(SearchView {
                operator_review: true,
                loading: true,
                ..SearchView::default()
            });
            return Action::LoadSearch(String::new(), None);
        }
        if key.code == KeyCode::Char('R')
            && self.poll_error.is_some()
            && !self.editing
            && !self.priority_edit
            && self.detail_page.is_none()
        {
            return Action::ReloadRequests;
        }
        let mut key = key;
        let queue_view = self.inbox_view
            || self.notice_view
            || (self.detail_page.is_none() && !self.editing && !self.priority_edit);
        let wrapping_list_key = queue_view
            && ((self.list_focus
                && matches!(
                    key.code,
                    KeyCode::Char('j' | 'k') | KeyCode::Up | KeyCode::Down
                ))
                || matches!(
                    key.code,
                    KeyCode::Char('h' | 'l') | KeyCode::Left | KeyCode::Right
                ));
        if queue_view && key.code == KeyCode::Tab {
            self.list_focus = !self.list_focus;
            return Action::Redraw;
        }
        if queue_view && self.list_focus {
            key.code = match key.code {
                KeyCode::Char('j') | KeyCode::Down => KeyCode::Right,
                KeyCode::Char('k') | KeyCode::Up => KeyCode::Left,
                other => other,
            };
            if !self.inbox_view
                && !self.notice_view
                && matches!(key.code, KeyCode::Enter | KeyCode::Char('1'..='9'))
            {
                return Action::None;
            }
        }
        if queue_view
            && matches!(
                key.code,
                KeyCode::Left | KeyCode::Right | KeyCode::Char('h' | 'l')
            )
        {
            if self.inbox_view {
                self.inbox_scroll.set(0);
                self.inbox_anchor.set((0, 0, 0));
            } else if self.notice_view {
                self.notice_scroll.set(0);
                self.notice_anchor.set((0, 0, 0));
            } else {
                self.detail_scroll.set(0);
                self.detail_anchor.set((0, 0, 0));
                self.follow_answer = true;
            }
        }
        if queue_view && !self.list_focus && matches!(key.code, KeyCode::PageUp | KeyCode::PageDown)
        {
            let step = self.detail_page_step.get().max(1);
            let current = self.detail_actual.get();
            let next = if key.code == KeyCode::PageUp {
                current.saturating_sub(step)
            } else {
                current.saturating_add(step).min(self.detail_max.get())
            };
            if self.inbox_view {
                self.inbox_scroll.set(next);
            } else if self.notice_view {
                self.notice_scroll.set(next);
            } else {
                self.detail_scroll.set(next);
                self.follow_answer = false;
            }
            return Action::Redraw;
        }
        if !self.editing && !self.priority_edit && self.detail_page.is_none() {
            match key.code {
                KeyCode::Char('i') if self.inbox_view => return Action::ToggleInbox,
                KeyCode::Char('E') => return Action::ToggleNotices,
                KeyCode::Char('m') => {
                    if let Some(draft) = self.suspended_instruction.take() {
                        self.composer = Some(draft);
                    } else {
                        match Composer::instruction() {
                            Ok(composer) => {
                                self.composer = Some(composer);
                                self.status = None;
                                self.status_expires = None;
                            }
                            Err(error) => {
                                self.status_expires = None;
                                self.status =
                                    Some(format!("Cannot create instruction identity: {error}"));
                            }
                        }
                    }
                    return Action::Redraw;
                }
                _ => {}
            }
        }
        if self.inbox_view {
            match key.code {
                KeyCode::Char('O')
                    if self.inbox_loaded
                        && !self.connection_unavailable
                        && self.poll_error.is_none() =>
                {
                    if let Some(item) = self.inbox.get(self.inbox_current) {
                        return Action::OpenWorkspace(
                            item.message.context.clone().unwrap_or_default(),
                        );
                    }
                    return Action::None;
                }
                KeyCode::Char('U') => {
                    self.inbox_reenter_id = None;
                    self.inbox_pending = !self.inbox_pending;
                    self.inbox_offset = 0;
                    self.inbox_previous.clear();
                    self.inbox_next = None;
                    self.inbox.clear();
                    self.inbox_current = 0;
                    self.inbox_page = 0;
                    self.inbox_loaded = false;
                    self.inbox_select_last = None;
                    return Action::ReloadInbox;
                }
                KeyCode::Char(state @ ('R' | 'D'))
                    if self.inbox_loaded
                        && !self.connection_unavailable
                        && self.poll_error.is_none() =>
                {
                    if let Some(item) = self.inbox.get(self.inbox_current) {
                        return Action::Submit(Operation::SetMessageState {
                            id: item.id,
                            participant: "operator".into(),
                            state: if state == 'R' { "read" } else { "handled" }.into(),
                        });
                    }
                    return Action::None;
                }
                KeyCode::Char('S') if self.inbox_loaded => {
                    if !self.connection_unavailable && self.poll_error.is_none() {
                        if let Some(item) = self.inbox.get(self.inbox_current) {
                            if let Some(seen) = &item.operator_seen {
                                return Action::MarkSeen(
                                    HistoryKind::Message,
                                    item.id,
                                    seen.revision,
                                );
                            }
                        }
                    }
                    self.status = Some("Seen state unavailable; refresh before marking".into());
                    return Action::Redraw;
                }
                KeyCode::Char('i') | KeyCode::Char('q') | KeyCode::Esc => {
                    return Action::ToggleInbox
                }
                KeyCode::Char('g') => {
                    self.history_lookup = Some(HistoryLookup::default());
                }
                KeyCode::Char('H') if self.inbox_loaded => {
                    if let Some(item) = self.inbox.get(self.inbox_current) {
                        return Action::OpenHistory(HistoryKind::Message, item.id);
                    }
                }
                KeyCode::Char('A') if self.inbox_loaded && self.suspended_instruction.is_none() => {
                    if let Some(item) = self.inbox.get(self.inbox_current) {
                        let mut composer = Composer {
                            reply_to: Some(item.id),
                            handle_reply: true,
                            ..Composer::default()
                        };
                        composer.fields[2] = item.message.sender.clone();
                        self.composer = Some(composer);
                        self.status = None;
                    }
                }
                KeyCode::Char('r') if self.inbox_loaded && self.suspended_instruction.is_none() => {
                    if let Some(item) = self.inbox.get(self.inbox_current) {
                        if item.message.expects_reply
                            && matches!(&item.message.target, Target::Participant { name } if name == "operator")
                        {
                            let mut composer = Composer {
                                reply_to: Some(item.id),
                                ..Composer::default()
                            };
                            if let Some(target) = composer.fields.get_mut(2) {
                                *target = item.message.sender.clone();
                            }
                            self.composer = Some(composer);
                            self.status = None;
                        }
                    }
                }
                KeyCode::Char('h') | KeyCode::Left if self.inbox_loaded => {
                    if self.inbox_current == 0 {
                        if let Some(previous) = self.inbox_previous.pop() {
                            self.inbox_offset = previous;
                            self.inbox_loaded = false;
                            self.inbox_select_last = Some(true);
                            self.inbox_page = 0;
                            return Action::ReloadInbox;
                        }
                        if wrapping_list_key
                            && self.inbox_offset == 0
                            && !self.inbox.is_empty()
                            && self.inbox_next.is_some()
                        {
                            self.wrap_scan = Some((WrapQueue::Inbox, 0));
                            self.status =
                                Some("Finding last inbox item; press any key to stop".into());
                            self.status_expires = None;
                            self.inbox_previous.push(self.inbox_offset);
                            self.inbox_offset = self.inbox_next.expect("checked next inbox page");
                            self.inbox_loaded = false;
                            self.inbox_select_last = Some(true);
                            return Action::ReloadInbox;
                        }
                        if wrapping_list_key
                            && self.inbox_offset == 0
                            && self.inbox_next.is_none()
                            && !self.inbox.is_empty()
                        {
                            self.inbox_current = self.inbox.len() - 1;
                            self.inbox_page = 0;
                        }
                    } else {
                        self.inbox_current -= 1;
                        self.inbox_page = 0;
                    }
                }
                KeyCode::Char('l') | KeyCode::Right if self.inbox_loaded => {
                    if self.inbox_current + 1 < self.inbox.len() {
                        self.inbox_current += 1;
                        self.inbox_page = 0;
                    } else if let Some(next) = self.inbox_next {
                        self.inbox_previous.push(self.inbox_offset);
                        self.inbox_offset = next;
                        self.inbox_loaded = false;
                        self.inbox_select_last = Some(false);
                        self.inbox_page = 0;
                        return Action::ReloadInbox;
                    } else if wrapping_list_key && !self.inbox.is_empty() {
                        if self.inbox_offset > 0 {
                            self.inbox_offset = 0;
                            self.inbox_previous.clear();
                            self.inbox_loaded = false;
                            self.inbox_select_last = Some(false);
                            self.inbox_page = 0;
                            return Action::ReloadInbox;
                        }
                        self.inbox_current = 0;
                        self.inbox_page = 0;
                    }
                }
                KeyCode::Char('j') | KeyCode::Down => {
                    self.inbox_scroll.set(
                        self.detail_actual
                            .get()
                            .saturating_add(1)
                            .min(self.detail_max.get()),
                    );
                }
                KeyCode::Char('k') | KeyCode::Up => {
                    self.inbox_scroll
                        .set(self.detail_actual.get().saturating_sub(1));
                }
                _ => return Action::None,
            }
            return Action::Redraw;
        }
        if self.notice_view {
            match key.code {
                KeyCode::Char('S') if self.notice_loaded => {
                    if !self.connection_unavailable && self.poll_error.is_none() {
                        if let Some(item) = self.notices.get(self.notice_current) {
                            if let Some(seen) = &item.operator_seen {
                                return Action::MarkSeen(
                                    HistoryKind::Notice,
                                    item.id,
                                    seen.revision,
                                );
                            }
                        }
                    }
                    self.status = Some("Seen state unavailable; refresh before marking".into());
                    return Action::Redraw;
                }
                KeyCode::Char('E') | KeyCode::Char('q') | KeyCode::Esc => {
                    return Action::ToggleNotices
                }
                KeyCode::Char('h') | KeyCode::Left if self.notice_loaded => {
                    if self.notice_current == 0 {
                        if let Some(previous) = self.notice_previous.pop() {
                            self.notice_offset = previous;
                            self.notice_loaded = false;
                            self.notice_select_last = Some(true);
                            self.notice_page = 0;
                            return Action::ReloadNotices;
                        }
                        if wrapping_list_key
                            && self.notice_offset == 0
                            && !self.notices.is_empty()
                            && self.notice_next.is_some()
                        {
                            self.wrap_scan = Some((WrapQueue::Notices, 0));
                            self.status = Some("Finding last notice; press any key to stop".into());
                            self.status_expires = None;
                            self.notice_previous.push(self.notice_offset);
                            self.notice_offset =
                                self.notice_next.expect("checked next notice page");
                            self.notice_loaded = false;
                            self.notice_select_last = Some(true);
                            return Action::ReloadNotices;
                        }
                        if wrapping_list_key
                            && self.notice_offset == 0
                            && self.notice_next.is_none()
                            && !self.notices.is_empty()
                        {
                            self.notice_current = self.notices.len() - 1;
                            self.notice_page = 0;
                        }
                    } else {
                        self.notice_current -= 1;
                        self.notice_page = 0;
                    }
                }
                KeyCode::Char('l') | KeyCode::Right if self.notice_loaded => {
                    if self.notice_current + 1 < self.notices.len() {
                        self.notice_current += 1;
                        self.notice_page = 0;
                    } else if let Some(next) = self.notice_next {
                        self.notice_previous.push(self.notice_offset);
                        self.notice_offset = next;
                        self.notice_loaded = false;
                        self.notice_select_last = Some(false);
                        self.notice_page = 0;
                        return Action::ReloadNotices;
                    } else if wrapping_list_key && !self.notices.is_empty() {
                        if self.notice_offset > 0 {
                            self.reset_notice_page();
                            return Action::ReloadNotices;
                        }
                        self.notice_current = 0;
                        self.notice_page = 0;
                    }
                }
                KeyCode::Char('j') | KeyCode::Down if self.notice_loaded => {
                    self.notice_scroll.set(
                        self.detail_actual
                            .get()
                            .saturating_add(1)
                            .min(self.detail_max.get()),
                    );
                }
                KeyCode::Char('k') | KeyCode::Up if self.notice_loaded => {
                    self.notice_scroll
                        .set(self.detail_actual.get().saturating_sub(1));
                }
                KeyCode::Char('d') if self.notice_loaded => {
                    if let Some(notice) = self.notices.get(self.notice_current) {
                        return Action::Submit(Operation::DismissNotice { id: notice.id });
                    }
                }
                KeyCode::Char('d') => {
                    self.status = Some("Notices loading; retry dismissal when ready".into());
                }
                KeyCode::Char('f')
                    if self.notice_loaded && self.suspended_instruction.is_none() =>
                {
                    if let Some(notice) = self.notices.get(self.notice_current) {
                        match Composer::followup(
                            HistoryKind::Notice,
                            notice.id,
                            notice.notice.agent.clone(),
                        ) {
                            Ok(composer) => self.composer = Some(composer),
                            Err(error) => {
                                self.status =
                                    Some(format!("Cannot create follow-up identity: {error}"))
                            }
                        }
                    }
                }
                _ => return Action::None,
            }
            return Action::Redraw;
        }
        if let Some(page) = self.detail_page {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('c') | KeyCode::Char('o') => {
                    self.detail_page = None
                }
                KeyCode::Char('j') | KeyCode::Down | KeyCode::Right => {
                    let max_page = self
                        .current()
                        .map(|r| {
                            detail_pages(&r.request, self.detail_option)
                                .len()
                                .saturating_sub(1)
                        })
                        .unwrap_or(0);
                    self.detail_page = Some((page + 1).min(max_page));
                }
                KeyCode::Char('k') | KeyCode::Up | KeyCode::Left => {
                    self.detail_page = Some(page.saturating_sub(1))
                }
                _ => return Action::None,
            }
            return Action::Redraw;
        }
        if self.priority_edit {
            match key.code {
                KeyCode::Esc => {
                    self.priority_edit = false;
                    return Action::Redraw;
                }
                KeyCode::Char(c @ '0'..='5') => {
                    if let Some(request) = self.current() {
                        return Action::Submit(Operation::SetImportance {
                            id: request.id,
                            importance: c as u8 - b'0',
                        });
                    }
                }
                _ => {}
            }
            return Action::None;
        }
        if self.editing {
            match key.code {
                KeyCode::Char('o') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    if let Some(request) = self.current().cloned() {
                        self.suspended_answer = Some(SuspendedAnswer {
                            request,
                            text: std::mem::take(&mut self.custom),
                            cursor: self.custom_cursor,
                            selection_anchor: self.custom_selection_anchor.take(),
                            offset: self.request_offset,
                            previous: self.request_previous.clone(),
                            scroll: self.detail_scroll.get(),
                            anchor: self.detail_anchor.get(),
                            follow_answer: self.follow_answer,
                        });
                        self.editing = false;
                        if self.draft_request_missing {
                            return Action::ReloadRequests;
                        }
                    }
                }
                KeyCode::Esc => {
                    self.editing = false;
                    self.custom_selection_anchor = None;
                    if self.draft_request_missing {
                        return Action::ReloadRequests;
                    }
                }
                KeyCode::Backspace => {
                    if delete_selection(
                        &mut self.custom,
                        &mut self.custom_cursor,
                        &mut self.custom_selection_anchor,
                    ) {
                        return Action::Redraw;
                    }
                    if self.custom_cursor > 0 {
                        let start = self
                            .custom
                            .grapheme_indices(true)
                            .nth(self.custom_cursor - 1)
                            .map(|(i, _)| i)
                            .unwrap_or(0);
                        let end = self
                            .custom
                            .grapheme_indices(true)
                            .nth(self.custom_cursor)
                            .map(|(i, _)| i)
                            .unwrap_or(self.custom.len());
                        self.custom.replace_range(start..end, "");
                        self.custom_cursor -= 1;
                    }
                }
                KeyCode::Left | KeyCode::Right => move_horizontal(
                    &mut self.custom_cursor,
                    &mut self.custom_selection_anchor,
                    self.custom.graphemes(true).count(),
                    key.code == KeyCode::Right,
                    key.modifiers.contains(KeyModifiers::SHIFT),
                ),
                KeyCode::Home | KeyCode::Char('a')
                    if key.code == KeyCode::Home
                        || key.modifiers.contains(KeyModifiers::CONTROL) =>
                {
                    let next = line_boundary(
                        self.custom.graphemes(true).map(|g| g == "\n"),
                        self.custom_cursor,
                        false,
                    );
                    move_selection(
                        &mut self.custom_cursor,
                        &mut self.custom_selection_anchor,
                        next,
                        key.modifiers.contains(KeyModifiers::SHIFT),
                    );
                }
                KeyCode::End | KeyCode::Char('e')
                    if key.code == KeyCode::End
                        || key.modifiers.contains(KeyModifiers::CONTROL) =>
                {
                    let next = line_boundary(
                        self.custom.graphemes(true).map(|g| g == "\n"),
                        self.custom_cursor,
                        true,
                    );
                    move_selection(
                        &mut self.custom_cursor,
                        &mut self.custom_selection_anchor,
                        next,
                        key.modifiers.contains(KeyModifiers::SHIFT),
                    );
                }
                KeyCode::Delete => {
                    if delete_selection(
                        &mut self.custom,
                        &mut self.custom_cursor,
                        &mut self.custom_selection_anchor,
                    ) {
                        return Action::Redraw;
                    }
                    let count = self.custom.graphemes(true).count();
                    if self.custom_cursor < count {
                        let start = self
                            .custom
                            .grapheme_indices(true)
                            .nth(self.custom_cursor)
                            .map(|(i, _)| i)
                            .unwrap_or(self.custom.len());
                        let end = self
                            .custom
                            .grapheme_indices(true)
                            .nth(self.custom_cursor + 1)
                            .map(|(i, _)| i)
                            .unwrap_or(self.custom.len());
                        self.custom.replace_range(start..end, "");
                    }
                }
                KeyCode::Enter if !self.custom.is_empty() => {
                    if let Some(request) = self.current() {
                        return Action::Submit(Operation::AnswerCustom {
                            id: request.id,
                            value: self.custom.clone(),
                        });
                    }
                }
                KeyCode::Char(c)
                    if !c.is_control()
                        && !key
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    delete_selection(
                        &mut self.custom,
                        &mut self.custom_cursor,
                        &mut self.custom_selection_anchor,
                    );
                    let at = self
                        .custom
                        .grapheme_indices(true)
                        .nth(self.custom_cursor)
                        .map(|(i, _)| i)
                        .unwrap_or(self.custom.len());
                    self.custom.insert(at, c);
                    self.custom_cursor = self.custom[..at + c.len_utf8()].graphemes(true).count();
                }
                _ => {}
            }
            return Action::Redraw;
        }
        if key.code == KeyCode::Char('O')
            && self.request_loaded
            && !self.connection_unavailable
            && self.poll_error.is_none()
        {
            if let Some(request) = self.current() {
                return Action::OpenWorkspace(request.request.context.clone().unwrap_or_default());
            }
        }
        if matches!(key.code, KeyCode::Char('f' | 'X' | 'C' | 'Z'))
            && self.suspended_instruction.is_none()
            && (!matches!(key.code, KeyCode::Char('X' | 'C' | 'Z'))
                || (self.request_loaded && !self.connection_unavailable))
        {
            if let Some(request) = self.current() {
                match Composer::followup(
                    HistoryKind::Decision,
                    request.id,
                    request.request.agent.clone(),
                ) {
                    Ok(mut composer) => {
                        composer.supersede = key.code == KeyCode::Char('X');
                        composer.clarification = key.code == KeyCode::Char('C');
                        if key.code == KeyCode::Char('Z') {
                            match ProposalDraft::new(&request.request) {
                                Ok(draft) => {
                                    composer.cursor = draft.fields[0].graphemes(true).count();
                                    composer.proposal = Some(draft);
                                }
                                Err(error) => {
                                    self.status = Some(format!("Cannot prepare proposal: {error}"));
                                    return Action::Redraw;
                                }
                            }
                        }
                        self.composer = Some(composer);
                    }
                    Err(error) => {
                        self.status = Some(format!("Cannot create follow-up identity: {error}"))
                    }
                }
                return Action::Redraw;
            }
        }
        if matches!(key.code, KeyCode::Char('q') | KeyCode::Esc)
            && self
                .suspended_instruction
                .as_ref()
                .is_some_and(|draft| draft.error.is_some())
        {
            self.composer = self.suspended_instruction.take();
            if let Some(composer) = &mut self.composer {
                composer.confirm_discard = true;
            }
            return Action::Redraw;
        }
        if key.code == KeyCode::Char('g') {
            self.history_lookup = Some(HistoryLookup::default());
            return Action::Redraw;
        }
        if key.code == KeyCode::Char('w') {
            match Composer::shared_work() {
                Ok(composer) => {
                    self.composer = Some(composer);
                    self.status = None;
                    self.status_expires = None;
                }
                Err(error) => {
                    self.status_expires = None;
                    self.status = Some(format!("Cannot create shared-work identity: {error}"));
                }
            }
            return Action::Redraw;
        }
        if key.code == KeyCode::Char('U') {
            if let Some((id, identity)) = &self.defer_retry {
                return Action::Submit(Operation::DeferDecision {
                    id: *id,
                    identity: identity.clone(),
                });
            }
        }
        if key.code == KeyCode::Char('A') {
            if let Some((id, identity)) = &self.resurfacing_retry {
                return Action::Submit(Operation::AcknowledgeResurfacing {
                    id: *id,
                    identity: identity.clone(),
                });
            }
        }
        if !self.request_loaded {
            return if key.code == KeyCode::Char('q') {
                if self.resurfacing {
                    Action::ToggleResurfacing
                } else {
                    Action::Quit
                }
            } else {
                Action::None
            };
        }
        if key.code == KeyCode::Enter && !self.list_focus && !self.follow_answer {
            self.follow_answer = true;
            return Action::Redraw;
        }
        let choices = self.choices();
        let Some(request) = self.current() else {
            return if key.code == KeyCode::Char('q') {
                if self.resurfacing {
                    Action::ToggleResurfacing
                } else {
                    Action::Quit
                }
            } else {
                Action::None
            };
        };
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => {
                if self.resurfacing {
                    Action::ToggleResurfacing
                } else {
                    Action::Quit
                }
            }
            KeyCode::Char('h') | KeyCode::Left => {
                if !self.request_loaded {
                    return Action::None;
                }
                if self.current == 0 {
                    if let Some(previous) = self.request_previous.pop() {
                        self.request_offset = previous;
                        self.request_loaded = false;
                        self.request_select_last = Some(true);
                        return Action::ReloadRequests;
                    }
                    if wrapping_list_key
                        && self.request_offset == 0
                        && !self.requests.is_empty()
                        && self.request_next.is_some()
                    {
                        self.wrap_scan = Some((WrapQueue::Decisions, 0));
                        self.status = Some("Finding last decision; press any key to stop".into());
                        self.status_expires = None;
                        self.request_previous.push(self.request_offset);
                        self.request_offset =
                            self.request_next.expect("checked next decision page");
                        self.request_loaded = false;
                        self.request_select_last = Some(true);
                        return Action::ReloadRequests;
                    }
                    if wrapping_list_key
                        && self.request_offset == 0
                        && self.request_next.is_none()
                        && !self.requests.is_empty()
                    {
                        self.current = self.requests.len() - 1;
                        self.reset_selection();
                        return Action::Redraw;
                    }
                    return Action::None;
                }
                self.current -= 1;
                self.reset_selection();
                Action::Redraw
            }
            KeyCode::Char('l') | KeyCode::Right => {
                if !self.request_loaded {
                    return Action::None;
                }
                if self.current + 1 >= self.requests.len() {
                    if let Some(next) = self.request_next {
                        self.request_previous.push(self.request_offset);
                        self.request_offset = next;
                        self.request_loaded = false;
                        self.request_select_last = Some(false);
                        return Action::ReloadRequests;
                    }
                    if wrapping_list_key && !self.requests.is_empty() {
                        if self.request_offset > 0 {
                            self.request_offset = 0;
                            self.request_previous.clear();
                            self.request_loaded = false;
                            self.request_select_last = Some(false);
                            return Action::ReloadRequests;
                        }
                        self.current = 0;
                        self.reset_selection();
                        return Action::Redraw;
                    }
                    return Action::None;
                }
                self.current += 1;
                self.reset_selection();
                Action::Redraw
            }
            KeyCode::Char('H') => Action::OpenHistory(HistoryKind::Decision, request.id),
            KeyCode::Char('G') => Action::OpenGroup(request.id),
            KeyCode::Char('a') if self.resurfacing => {
                let id = request.id;
                let identity = match &self.resurfacing_retry {
                    Some((pending, identity)) if *pending == id => identity.clone(),
                    Some(_) => {
                        self.status = Some(
                            "Unconfirmed acknowledgment: A retries the previous action".into(),
                        );
                        return Action::Redraw;
                    }
                    None => match Composer::instruction() {
                        Ok(composer) => composer.fields[0].clone(),
                        Err(error) => {
                            self.status =
                                Some(format!("Cannot create acknowledgment identity: {error}"));
                            return Action::Redraw;
                        }
                    },
                };
                self.resurfacing_retry = Some((id, identity.clone()));
                Action::Submit(Operation::AcknowledgeResurfacing { id, identity })
            }
            KeyCode::Char('d') => {
                let id = request.id;
                let identity = match &self.defer_retry {
                    Some((pending, identity)) if *pending == id => identity.clone(),
                    Some(_) => {
                        self.status =
                            Some("Unconfirmed deferral: U retries the previous action".into());
                        return Action::Redraw;
                    }
                    None => match Composer::instruction() {
                        Ok(composer) => composer.fields[0].clone(),
                        Err(error) => {
                            self.status = Some(format!("Cannot create deferral identity: {error}"));
                            return Action::Redraw;
                        }
                    },
                };
                self.defer_retry = Some((id, identity.clone()));
                Action::Submit(Operation::DeferDecision { id, identity })
            }
            KeyCode::Char('c') => {
                let mark = if self.connection_unavailable || self.poll_error.is_some() {
                    None
                } else {
                    request
                        .operator_seen
                        .as_ref()
                        .map(|seen| (request.id, seen.revision))
                };
                self.detail_option = None;
                self.detail_page = Some(0);
                Action::OpenDecisionDetail(mark)
            }
            KeyCode::Char('o') => {
                if let Some(index) = self
                    .selected
                    .and_then(|position| choices.get(position))
                    .copied()
                {
                    self.detail_option = Some(index);
                    self.detail_page = Some(0);
                    Action::Redraw
                } else {
                    Action::None
                }
            }
            KeyCode::Char('p') => {
                self.priority_edit = true;
                Action::Redraw
            }
            KeyCode::Char('j') | KeyCode::Down => {
                self.follow_answer = true;
                self.selected = Some(
                    self.selected
                        .map_or(0, |i| wrapped_selection(i, choices.len() + 1, true)),
                );
                Action::Redraw
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.follow_answer = true;
                self.selected = Some(
                    self.selected
                        .map_or(0, |i| wrapped_selection(i, choices.len() + 1, false)),
                );
                Action::Redraw
            }
            KeyCode::Char(c @ '1'..='9') => {
                let position = c as usize - '1' as usize;
                if position <= choices.len() {
                    self.follow_answer = true;
                    self.selected = Some(position);
                    Action::Redraw
                } else {
                    Action::None
                }
            }
            KeyCode::Enter => match self.selected {
                Some(position) if position == choices.len() => {
                    if self.suspended_answer.is_some() {
                        self.status = Some("Answer draft held; Ctrl-O resumes it".into());
                        self.status_expires = None;
                    } else {
                        self.editing = true;
                    }
                    Action::Redraw
                }
                Some(position) => match choices.get(position) {
                    Some(index) => Action::Submit(Operation::Answer {
                        id: request.id,
                        index: *index,
                    }),
                    None => Action::None,
                },
                None => Action::None,
            },
            _ => Action::None,
        }
    }
}
enum Action {
    None,
    Redraw,
    CopySelection(String),
    ExternalEditor,
    TranscribeDraft,
    OpenWorkspace(String),
    OpenHistoryWorkspace(HistoryKind, i64),
    Quit,
    ReloadRequests,
    ToggleResurfacing,
    ToggleInbox,
    ReloadInbox,
    ToggleNotices,
    ReloadNotices,
    OpenDecisionDetail(Option<(i64, i64)>),
    MarkSeen(HistoryKind, i64, i64),
    OpenHistory(HistoryKind, i64),
    CloseHistory,
    LoadHistory,
    PrepareCorrection(i64),
    OpenGroup(i64),
    LoadGroup,
    CloseGroup,
    LoadSearch(String, Option<SearchCursor>),
    CloseSearch,
    LoadOverview,
    CloseOverview,
    SendInstruction(Message),
    SendFollowup(Operation),
    SendCorrection(Operation),
    SendWork(SharedWork),
    SendReply(MessageReply),
    HandleReply(MessageReply),
    Submit(Operation),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SubmissionKind {
    Composed,
    Notice,
    Defer,
    ResurfacingAck,
    Answer,
    Importance,
    Other,
}

impl SubmissionKind {
    fn for_operation(operation: &Operation) -> Self {
        match operation {
            Operation::DismissNotice { .. } => Self::Notice,
            Operation::DeferDecision { .. } => Self::Defer,
            Operation::AcknowledgeResurfacing { .. } => Self::ResurfacingAck,
            Operation::Answer { .. } | Operation::AnswerCustom { .. } => Self::Answer,
            Operation::SetImportance { .. } => Self::Importance,
            _ => Self::Other,
        }
    }
}

impl View {
    fn finish_queue_submission(&mut self, kind: SubmissionKind, response: &serde_json::Value) {
        self.refresh_after_handled_message(response);
        match kind {
            SubmissionKind::Answer | SubmissionKind::ResurfacingAck => {
                self.reset_selection();
                self.reset_request_page();
            }
            SubmissionKind::Importance => self.priority_edit = false,
            SubmissionKind::Notice => self.reset_notice_page(),
            _ => {}
        }
    }
}

pub async fn terminal(address: &str, stale_after: u64) -> Result<()> {
    let keybindings = crate::keybindings::KeyBindings::load()?;
    // Register handlers before entering raw mode, so ordinary termination
    // signals return through the terminal guard instead of leaving raw mode set.
    let mut interrupt = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    terminal::enable_raw_mode()?;
    let (sender, mut receiver) = mpsc::channel(256);
    let mut guard = TerminalGuard {
        input: Some(spawn_terminal_input(sender.clone())),
    };
    let (clipboard_sender, mut clipboard_results) =
        mpsc::unbounded_channel::<io::Result<ClipboardResult>>();
    let (_watch, mut changes) = network::watch_changes(address);
    let refresh_trigger = Notify::new();
    let overview_trigger = Notify::new();
    let group_trigger = Notify::new();
    refresh_trigger.notify_one();
    execute!(
        io::stdout(),
        terminal::EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste,
        SetCursorStyle::SteadyBlock
    )?;
    let mut view = View::new();
    view.keybindings = keybindings;
    view.stale_after = stale_after;
    let mut freshness_tick = time::interval(Duration::from_secs(1));
    freshness_tick.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
    let mut screen = Terminal::new(CrosstermBackend::new(BasicColorWriter {
        inner: io::stdout(),
        pending: Vec::new(),
    }))?;
    screen.clear()?;
    let mut generation = 0u64;
    let mut refresh: Option<tokio::task::JoinHandle<_>> = None;
    let mut submission: Option<
        tokio::task::JoinHandle<(SubmissionKind, Result<serde_json::Value>)>,
    > = None;
    let mut resurfacing_deadline: Option<Instant> = None;
    let mut history_task: Option<tokio::task::JoinHandle<_>> = None;
    let mut correction_target_task: Option<
        tokio::task::JoinHandle<(i64, Result<CorrectionTarget>)>,
    > = None;
    let mut search_task: Option<tokio::task::JoinHandle<Result<SearchPage>>> = None;
    let mut overview_task: Option<tokio::task::JoinHandle<(u64, OverviewFetch)>> = None;
    let mut projects_task = None::<tokio::task::JoinHandle<(bool, Result<Vec<ProjectRecord>>)>>;
    let mut group_task: Option<tokio::task::JoinHandle<_>> = None;
    let mut seen_task: Option<tokio::task::JoinHandle<Result<serde_json::Value>>> = None;
    let mut workspace_task: Option<tokio::task::JoinHandle<Result<()>>> = None;
    display(&mut screen, &mut view)?;
    loop {
        let status_deadline = view.status_expires;
        tokio::select! {
            result = async { match workspace_task.as_mut() { Some(task) => task.await, None => std::future::pending().await } }, if workspace_task.is_some() => {
                workspace_task = None;
                view.busy = false;
                view.status = Some(match result {
                    Ok(Ok(())) => "Opened tmux workspace".into(),
                    Ok(Err(error)) => format!("Workspace unavailable: {error}"),
                    Err(error) => format!("Workspace unavailable: {error}"),
                });
                view.status_expires = None;
                display(&mut screen, &mut view)?;
            }
            result = async { match seen_task.as_mut() { Some(task) => task.await, None => std::future::pending().await } }, if seen_task.is_some() => {
                seen_task = None;
                let result = result.map_err(|error| crate::error::AppError::Task(error.to_string()))?;
                match result {
                    Ok(response) if response.get("state").and_then(serde_json::Value::as_str) == Some("changed") => {
                        view.status = Some("Seen state: record changed; inspect the latest version".into());
                        view.status_expires = None;
                    }
                    Err(error) => {
                        view.status = Some(format!("Seen state unconfirmed: {error}; reopen details or press S to retry"));
                        view.status_expires = None;
                    }
                    _ => {}
                }
                if let Some(history) = &mut view.history {
                    if history.section == 4 && !view.connection_unavailable {
                        generation = generation.wrapping_add(1);
                        history.loading = true;
                        history.needs_load = true;
                    }
                }
                if let Some(group) = &mut view.group {
                    if !view.connection_unavailable {
                        group.epoch = group.epoch.wrapping_add(1);
                        group.loading = true;
                        group.needs_load = true;
                        group_trigger.notify_one();
                    }
                }
                refresh_trigger.notify_one();
                display(&mut screen, &mut view)?;
            }
            _ = async { if let Some(deadline) = resurfacing_deadline { time::sleep_until(deadline.into()).await } else { std::future::pending().await } }, if view.resurfacing && view.request_selection_scan.is_none() && !view.editing && !view.help && !view.inbox_view && !view.notice_view && view.history.is_none() && view.group.is_none() && view.overview.is_none() && view.search.is_none() && view.composer.is_none() && resurfacing_deadline.is_some() => {
                resurfacing_deadline = None;
                generation = generation.wrapping_add(1);
                view.restart_resurfacing_page();
                refresh_trigger.notify_one();
            }
            _ = freshness_tick.tick(), if !view.help && (view.overview.as_ref().is_some_and(|overview| overview.project_mode || overview.shared_mode || overview.agent_mode) || (view.overview.is_none() && view.history.is_none() && view.composer.is_none())) => {
                display(&mut screen, &mut view)?;
            }
            _ = async { if let Some(deadline) = status_deadline { time::sleep_until(deadline.into()).await } else { std::future::pending().await } }, if status_deadline.is_some() => {
                if view.status_expires.is_some_and(|deadline| Instant::now() >= deadline) {
                    view.status = None;
                    view.status_expires = None;
                    display(&mut screen, &mut view)?;
                }
            }
            _ = interrupt.recv() => return Ok(()),
            _ = terminate.recv() => return Ok(()),
            result = clipboard_results.recv() => {
                if let Some(result) = result {
                    view.status = Some(match result {
                        Ok(ClipboardResult::System) => "Copied selection to system clipboard".into(),
                        Ok(ClipboardResult::TerminalRequest(request)) => match send_terminal_clipboard_request(&request) {
                            Ok(()) => "Clipboard request sent to terminal".into(),
                            Err(error) => format!("Clipboard request failed: {error}"),
                        },
                        Err(error) => format!("Clipboard copy failed: {error}"),
                    });
                    view.status_expires = Some(Instant::now() + Duration::from_secs(4));
                    display(&mut screen, &mut view)?;
                }
            }
            _ = std::future::ready(()), if view.projects_pane.dirty && !view.connection_unavailable && projects_task.is_none() => {
                let pane = &mut view.projects_pane;
                pane.dirty = false;
                pane.loading = true;
                let address = address.to_owned();
                let completed = pane.completed;
                projects_task = Some(tokio::spawn(async move { (completed, fetch_projects(&address, completed).await) }));
            }
            result = async { match projects_task.as_mut() { Some(task) => task.await, None => std::future::pending().await } }, if projects_task.is_some() => {
                projects_task = None;
                let (completed, result) = result.map_err(|error| crate::error::AppError::Task(error.to_string()))?;
                let pane = &mut view.projects_pane;
                pane.loading = false;
                if pane.completed == completed && !pane.dirty {
                    match result {
                        Ok(records) => {
                            if pane.selected_id.is_none() {
                                pane.selected_id = records.first().map(|project| project.id.clone());
                            }
                            pane.records = records;
                            pane.error = None;
                        }
                        Err(error) => pane.error = Some(error.to_string()),
                    }
                }
                display(&mut screen, &mut view)?;
            }
            changed = changes.changed() => {
                if changed.is_err() { return Err(crate::error::AppError::Task("change subscription closed".into())); }
                let state = *changes.borrow_and_update();
                let was_unavailable = view.connection_unavailable;
                view.connection_unavailable = !state.connected;
                view.projects_pane.dirty = true;
                if view.cancel_wrap_scan(if state.connected {
                        "Last-page search stopped; queue may have changed"
                    } else {
                        "Last-page search stopped; connection unavailable"
                    }).is_some() {
                    generation = generation.wrapping_add(1);
                }
                if !state.connected { view.decision_count = None; }
                if !state.connected && view.resurfacing { view.resurfacing_policy = None; resurfacing_deadline = None; }
                if let Some(group) = &mut view.group {
                    group.epoch = group.epoch.wrapping_add(1);
                    group.offset = 0;
                    group.previous.clear();
                    group.wrap_scan = None;
                    group.select_last = false;
                    group.needs_load = state.connected;
                    group.loading = state.connected;
                    if !state.connected { group.error = Some("Connection unavailable".into()); }
                    if state.connected { group_trigger.notify_one(); }
                }
                let mut search_scan_stopped = false;
                if let Some(search) = view.search.as_mut().filter(|search| search.wrap_scan.is_some()) {
                    search_scan_stopped = true;
                    search.wrap_scan = None;
                    search.after = None;
                    search.previous.clear();
                    search.select_last = false;
                    search.loading = false;
                    search.page = None;
                    search.error = Some("Search may have changed; press R to retry".into());
                    if let Some(task) = search_task.take() { task.abort(); }
                }
                if let Some(search) = view.search.as_mut().filter(|search| !search.editing) {
                    if !search.loading && search.refresh_target.is_none() {
                        search.refresh_target = search.page.as_ref().and_then(|page| page.items.get(search.selected)).map(|item| SearchCursor { kind: item.kind, id: item.id });
                        search.refresh_pages = 0;
                    }
                    if let Some(task) = search_task.take() { task.abort(); }
                    if state.connected {
                        search.loading = true;
                        search.error = None;
                        let address = address.to_owned();
                        let query = search.query.clone();
                        let source = search.source_exact.clone();
                        let review = search.operator_review;
                        let attention = search.review_attention_only;
                        let after = search.after;
                        search_task = Some(tokio::spawn(async move { fetch_search(&address, query, after, source, review, attention).await }));
                    } else {
                        search.loading = false;
                        search.error = Some("Connection unavailable; reconnect or press R to retry".into());
                    }
                }
                if let Some(history) = &mut view.history {
                    generation = generation.wrapping_add(1);
                    history.loading = state.connected;
                    history.needs_load = state.connected;
                    history.error = if state.connected { None } else { Some("Connection unavailable".into()) };
                }
                if state.connected && view.resurfacing && !view.editing && !view.help && view.history.is_none() && view.group.is_none() && view.overview.is_none() && view.search.is_none() && view.composer.is_none() {
                    resurfacing_deadline = None;
                    view.restart_resurfacing_page();
                    generation = generation.wrapping_add(1);
                }
                if let Some(overview) = &mut view.overview {
                    overview.service_build = None;
                    overview.invalidate_work_fetch();
                    if state.connected { overview_trigger.notify_one(); }
                }
                if state.connected { refresh_trigger.notify_one(); }
                if search_scan_stopped || was_unavailable != view.connection_unavailable { display(&mut screen, &mut view)?; }
            }
            _ = overview_trigger.notified(), if view.overview.as_ref().is_some_and(|overview| overview.dirty) && overview_task.is_none() => {
                if let Some(overview) = &mut view.overview {
                    overview.dirty = false;
                    overview.loading = true;
                    let address = address.to_owned();
                    let offset = overview.agent_offset;
                    let work = WorkReportView {
                        offset: overview.shared_offset,
                        independent: overview.independent_mode,
                        completed: overview.completed_work_mode,
                        attention: overview.attention_work,
                        state_attention: overview.attention_work_state,
                    };
                    let epoch = overview.shared_epoch;
                    let waiting_offset = overview.waiting_mode.then_some(overview.waiting_offset);
                    let sources_mode = overview.sources_mode;
                    let approval_offset = overview.approval_mode.then_some(overview.approval_offset);
                    overview_task = Some(tokio::spawn(async move { (epoch, fetch_overview(&address, offset, work, waiting_offset, sources_mode, approval_offset).await) }));
                    display(&mut screen, &mut view)?;
                }
            }
            _ = group_trigger.notified(), if view.group.as_ref().is_some_and(|group| group.needs_load) && group_task.is_none() => {
                if let Some(group) = &mut view.group {
                    group.needs_load = false;
                    group.loading = true;
                    let (id, offset, epoch) = (group.id, group.offset, group.epoch);
                    let address = address.to_owned();
                    group_task = Some(tokio::spawn(async move { (id, offset, epoch, fetch_group(&address, id, offset).await) }));
                    display(&mut screen, &mut view)?;
                }
            }
            _ = refresh_trigger.notified(), if !view.help && ((view.history.as_ref().is_some_and(|history| history.needs_load) && history_task.is_none()) || (view.history.is_none() && view.group.is_none() && view.composer.is_none() && refresh.is_none() && submission.is_none())) => {
                if let Some(history) = &mut view.history {
                    history.needs_load = false;
                    let (kind, id, section, offset, root_first) = (history.kind, history.id, history.section, history.offset, history.root_first);
                    let address = address.to_owned();
                    let started = generation;
                    history_task = Some(tokio::spawn(async move { (started, (kind, id, section, offset, root_first), fetch_history(&address, kind, id, section, offset, root_first).await) }));
                } else {
                    let address = address.to_owned();
                    let request_offset = view.request_offset;
                    let request_filter = view.request_filter;
                    let inbox_view = view.inbox_view;
                    let inbox_offset = view.inbox_offset;
                    let inbox_pending = view.inbox_pending;
                    let notice_offset = view.notice_offset;
                    let resurfacing = view.resurfacing;
                    let current_generation = generation;
                    refresh = Some(tokio::spawn(async move {
                        let result = tokio::join!(
                            async {
                                if resurfacing {
                                    let started = Instant::now();
                                    fetch_resurfacing(&address, request_offset).await.map(|page| FetchedRequests::Resurfacing(page, started))
                                } else {
                                    fetch_requests(&address, request_offset, request_filter).await.map(FetchedRequests::Normal)
                                }
                            },
                            fetch_notices(&address, notice_offset),
                            async { if inbox_view { Some(fetch_operator_inbox(&address, inbox_offset, inbox_pending).await) } else { None } },
                            fetch_decision_count(&address),
                        );
                        (current_generation, inbox_view, result)
                    }));
                }
            }
            result = async {
                match refresh.as_mut() {
                    Some(task) => task.await,
                    None => std::future::pending().await,
                }
            }, if refresh.is_some() => {
                refresh = None;
                let (started, inbox_view, refreshed) = result.map_err(|error| crate::error::AppError::Task(error.to_string()))?;
                // A refresh started before a queue switch or action must never
                // replace newer UI state with an obsolete snapshot.
                if started != generation || inbox_view != view.inbox_view || view.composer.is_some() || view.history.is_some() || view.group.is_some() || view.busy || view.help {
                    refresh_trigger.notify_one();
                    continue;
                }
                let (requests, notices, messages, count) = refreshed;
                let requests_ok = requests.is_ok();
                let notices_ok = notices.is_ok();
                let messages_ok = messages.as_ref().is_some_and(|result| result.is_ok());
                let mut errors = Vec::new();
                let mut changed = false;
                let next_count = match count {
                    Ok(count) => Some(count),
                    Err(error) => { errors.push(("decision count", error.to_string())); None }
                };
                let next_count = if view.connection_unavailable { None } else { next_count };
                if view.decision_count != next_count { view.decision_count = next_count; changed = true; }
                match requests {
                    Ok(FetchedRequests::Normal(page)) => changed |= view.update_request_page(page),
                    Ok(FetchedRequests::Resurfacing(page, started)) => {
                        let policy = Some((page.interval_seconds, page.max_importance, page.unknown_anchors));
                        if view.resurfacing_policy != policy { view.resurfacing_policy = policy; changed = true; }
                        resurfacing_deadline = page.next_due_seconds.and_then(|seconds| started.checked_add(Duration::from_secs(seconds)));
                        changed |= view.update_request_page(page.page);
                    },
                    Err(error) => {
                        if view.resurfacing { view.resurfacing_policy = None; resurfacing_deadline = None; }
                        errors.push(("decisions", error.to_string()));
                    },
                }
                match notices {
                    Ok(page) => changed |= view.update_notices(page),
                    Err(error) => errors.push(("notices", error.to_string())),
                }
                if let Some(messages) = messages {
                    match messages {
                        Ok(page) => changed |= view.update_inbox(page),
                        Err(error) => errors.push(("inbox", error.to_string())),
                    }
                }
                let scan_success = match view.wrap_scan.map(|(kind, _)| kind) {
                    Some(WrapQueue::Decisions) => requests_ok,
                    Some(WrapQueue::Inbox) => messages_ok,
                    Some(WrapQueue::Notices) => notices_ok,
                    None => false,
                };
                let scanning = view.wrap_scan.is_some();
                let scan_next = view.advance_wrap_scan(scan_success);
                if scanning { changed = true; }
                let summary = if errors.is_empty() { None } else { Some(format!("Refresh: {}", errors.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", "))) };
                let error = if errors.is_empty() { None } else { Some(format!("Refresh incomplete: {}; press R to retry", errors.iter().map(|(name, error)| format!("{name}: {error}")).collect::<Vec<_>>().join("; "))) };
                if view.poll_summary != summary { view.poll_summary = summary; changed = true; }
                if view.poll_error != error { view.poll_error = error; changed = true; }
                if changed { display(&mut screen, &mut view)?; }
                // A successful page can reveal that an offset has moved beyond
                // the end. Load the selected fallback page without a timer.
                if scan_next || (requests_ok && !view.request_loaded)
                    || (notices_ok && !view.notice_loaded)
                    || (messages_ok && !view.inbox_loaded) {
                    refresh_trigger.notify_one();
                }
            }
            result = async { match group_task.as_mut() { Some(task) => task.await, None => std::future::pending().await } }, if group_task.is_some() => {
                group_task = None;
                let (id, offset, epoch, result) = result.map_err(|error| crate::error::AppError::Task(error.to_string()))?;
                if let Some(group) = &mut view.group {
                    if group.id == id && group.offset == offset && group.epoch == epoch {
                        group.loading = false;
                        match result {
                            Ok(page) => {
                                group.accept_page(page);
                            }
                            Err(error) => { group.page = None; group.wrap_scan = None; group.error = Some(error.to_string()); }
                        }
                    }
                    if group.needs_load && !view.connection_unavailable { group_trigger.notify_one(); }
                    display(&mut screen, &mut view)?;
                }
            }
            result = async {
                match overview_task.as_mut() {
                    Some(task) => task.await,
                    None => std::future::pending().await,
                }
            }, if overview_task.is_some() => {
                overview_task = None;
                let (epoch, (counts, projects, objective, agents, shared, waiting, sources, approvals, identity, independent, shared_offset)) = result.map_err(|error| crate::error::AppError::Task(error.to_string()))?;
                if let Some(overview) = &mut view.overview {
                    overview.loading = false;
                    overview.objective = objective;
                    if overview.shared_epoch == epoch { overview.service_build = identity; }
                    match counts {
                        Ok(counts) => { overview.counts = Some(counts); overview.counts_error = None; }
                        Err(error) => { overview.counts = None; overview.counts_error = Some(error.to_string()); }
                    }
                    match projects {
                        Ok(projects) => { overview.update_projects(projects); overview.error = None; }
                        Err(error) => { overview.error = Some(error.to_string()); }
                    }
                    let width = usize::from(terminal::size().map(|(w, _)| w).unwrap_or(80));
                    overview.accept_agent_fetch(epoch, agents, width, current_unix_time());
                    if overview.shared_epoch == epoch && overview.waiting_mode {
                        if let Some(result) = waiting {
                            match result {
                                Ok(page) => {
                                    let selected = overview.waiting.as_ref().and_then(|old| old.messages.get(overview.waiting_selected)).map(|item| WaitingSelectionKey::Message(item.id));
                                    let keys = page.messages.iter().map(|item| WaitingSelectionKey::Message(item.id)).collect::<Vec<_>>();
                                    if overview.update_waiting_selection(selected, &keys, page.next_offset) { overview.waiting = Some(page); }
                                }
                                Err(error) => { overview.fail_waiting_selection(error.to_string()); }
                            }
                        }
                    }
                    if overview.shared_epoch == epoch && overview.waiting_mode && overview.sources_mode {
                        if let Some(result) = sources {
                            match result {
                                Ok(page) => {
                                    let selected = overview.sources.as_ref().and_then(|old| old.sources.get(overview.waiting_selected)).map(|item| WaitingSelectionKey::Source(item.source.clone()));
                                    let keys = page.sources.iter().map(|item| WaitingSelectionKey::Source(item.source.clone())).collect::<Vec<_>>();
                                    if overview.update_waiting_selection(selected, &keys, page.next_offset) { overview.sources = Some(page); }
                                }
                                Err(error) => { overview.fail_waiting_selection(error.to_string()); }
                            }
                        }
                    }
                    if overview.shared_epoch == epoch && overview.approval_mode {
                        if let Some(result) = approvals {
                            match result {
                                Ok(page) => {
                                    overview.update_approval_page(page);
                                }
                                Err(error) => { overview.fail_approval_selection(error.to_string()); }
                            }
                        }
                    }
                    overview.accept_shared_fetch(epoch, independent, shared_offset, shared);
                    if overview.dirty && !view.connection_unavailable { overview_trigger.notify_one(); }
                    display(&mut screen, &mut view)?;
                }
            }
            result = async {
                match search_task.as_mut() {
                    Some(task) => task.await,
                    None => std::future::pending().await,
                }
            }, if search_task.is_some() => {
                search_task = None;
                let result = result.map_err(|error| crate::error::AppError::Task(error.to_string()))?;
                if let Some(search) = &mut view.search {
                    match result {
                        Ok(page) => {
                            if search.operator_review && search.review_attention_only && page.items.is_empty() && search.after.is_some() {
                                search.after = None;
                                search.previous.clear();
                                search.selected = 0;
                                search.refresh_target = None;
                                search.refresh_pages = 0;
                                search.loading = true;
                                let address = address.to_owned();
                                search_task = Some(tokio::spawn(async move { fetch_search(&address, String::new(), None, None, true, true).await }));
                                display(&mut screen, &mut view)?;
                                continue;
                            }
                            if let Some(next) = search.accept_page(page) {
                                let address = address.to_owned();
                                let query = search.query.clone();
                                let source = search.source_exact.clone();
                                let review = search.operator_review;
                                let attention = search.review_attention_only;
                                search_task = Some(tokio::spawn(async move { fetch_search(&address, query, Some(next), source, review, attention).await }));
                            }
                        }
                        Err(error) => { search.loading = false; search.wrap_scan = None; search.page = None; search.error = Some(error.to_string()); }
                    }
                    display(&mut screen, &mut view)?;
                }
            }
            result = async {
                match history_task.as_mut() {
                    Some(task) => task.await,
                    None => std::future::pending().await,
                }
            }, if history_task.is_some() => {
                history_task = None;
                let (started, request, result) = result.map_err(|error| crate::error::AppError::Task(error.to_string()))?;
                if started == generation {
                    if let Some(history) = &mut view.history {
                        if history.needs_load || request != (history.kind, history.id, history.section, history.offset, history.root_first) {
                            history.needs_load = true;
                            refresh_trigger.notify_one();
                            continue;
                        }
                        history.loading = false;
                        match result {
                            Ok(page) => {
                                history.items = page.items;
                                history.next_offset = page.next_offset;
                                history.audience_size = page.audience_size;
                                history.operator_seen = page.operator_seen;
                                history.error = None;
                            }
                            Err(error) => { history.error = Some(error.to_string()); }
                        }
                        display(&mut screen, &mut view)?;
                    }
                }
                if view.history.as_ref().is_some_and(|history| history.needs_load) { refresh_trigger.notify_one(); }
            }
            result = async { match correction_target_task.as_mut() { Some(task) => task.await, None => std::future::pending().await } }, if correction_target_task.is_some() => {
                correction_target_task = None;
                let (id, result) = result.map_err(|error| crate::error::AppError::Task(error.to_string()))?;
                if let Some(history) = &mut view.history {
                    if history.kind == HistoryKind::Decision && history.id == id && history.preparing_correction {
                        history.preparing_correction = false;
                        match result {
                            Ok(target) => match Composer::correction(target) {
                                Ok(composer) => view.composer = Some(composer),
                                Err(error) => history.correction_error = Some(format!("Cannot create correction identity: {error}")),
                            },
                            Err(error) => history.correction_error = Some(error.to_string()),
                        }
                        display(&mut screen, &mut view)?;
                    }
                }
            }
            result = async {
                match submission.as_mut() {
                    Some(task) => task.await,
                    None => std::future::pending().await,
                }
            }, if submission.is_some() => {
                submission = None;
                view.busy = false;
                view.status_expires = None;
                let (kind, result) = result.map_err(|error| crate::error::AppError::Task(error.to_string()))?;
                let is_instruction = kind == SubmissionKind::Composed;
                let is_notice = kind == SubmissionKind::Notice;
                let is_defer = kind == SubmissionKind::Defer;
                let is_resurfacing_ack = kind == SubmissionKind::ResurfacingAck;
                if view.grant_submitting {
                    view.grant_submitting = false;
                    match result {
                        Ok(_) => { view.approval_grant = None; view.status = Some("Standing approval recorded".into()); }
                        Err(error) => { if let Some(draft) = &mut view.approval_grant { draft.rejected = rejection(&error); draft.error = Some(if draft.rejected { format!("Rejected: {error}") } else { format!("Unconfirmed: {error}") }); } }
                    }
                    if let Some(overview) = &mut view.overview { overview.dirty = true; overview_trigger.notify_one(); }
                } else if view.approval_submitting {
                    view.approval_submitting = false;
                    match result {
                        Ok(_) => { view.approval_retry = None; view.status = Some("Standing approval revoked".into()); }
                        Err(error) if rejection(&error) => { view.approval_retry = None; view.status = Some(format!("Rejected: {error}; inspect current state")); }
                        Err(error) => { view.status = Some(format!("Unconfirmed: {error}; r retries the same revocation")); }
                    }
                    if let Some(overview) = &mut view.overview { overview.dirty = true; overview_trigger.notify_one(); }
                } else if is_instruction {
                    match result {
                        Ok(response) => {
                            let label = if view.composer.as_ref().is_some_and(|composer| composer.handle_reply) { "Handling reply" } else if view.composer.as_ref().is_some_and(|composer| composer.source_feedback.is_some()) { "Source feedback" } else if view.composer.as_ref().is_some_and(|composer| composer.correction.is_some()) { "Correction" } else if view.composer.as_ref().is_some_and(|composer| composer.reply_to.is_some()) { "Reply" } else if view.composer.as_ref().is_some_and(|composer| composer.shared_work) { "Shared work" } else if view.composer.as_ref().is_some_and(|composer| composer.supersede) { "Superseding message" } else if view.composer.as_ref().is_some_and(|composer| composer.proposal.is_some()) { "Revision proposal" } else if view.composer.as_ref().is_some_and(|composer| composer.clarification) { "Clarification request" } else if view.composer.as_ref().is_some_and(|composer| composer.has_followup()) { "Follow-up" } else { "Instruction" };
                            let feedback = if matches!(label, "Instruction" | "Reply" | "Follow-up" | "Superseding message" | "Clarification request" | "Revision proposal") {
                                let audience = response.get("audience_size").and_then(serde_json::Value::as_u64).map_or_else(|| "unknown".to_owned(), |n| n.to_string());
                                let named = label != "Instruction" || view.composer.as_ref().is_some_and(|composer| composer.fields.get(2).is_some_and(|recipient| !recipient.is_empty()));
                                let count = response.get("listener_observed_recipients").and_then(serde_json::Value::as_u64);
                                let valid_count = count.zip(response.get("audience_size").and_then(serde_json::Value::as_u64)).is_some_and(|(count, audience)| count > 0 && count <= audience);
                                let observed = response.get("listener_observation").and_then(serde_json::Value::as_str) == Some("observed");
                                let listener = if observed && named && (valid_count || count.is_none()) { "listener connection observed".to_owned() } else if observed && !named && valid_count { format!("audience listener labels: {}", count.expect("validated listener count")) } else { "listener presence unknown".to_owned() };
                                format!("{label} sent · audience {audience} · {listener}")
                            } else if label == "Handling reply" {
                                if response.get("listener_observation").and_then(serde_json::Value::as_str) == Some("observed") && response.get("listener_observed_recipients").and_then(serde_json::Value::as_u64) == Some(1) { "Message handled and reply sent · listener connection observed".into() } else { "Message handled and reply sent · listener presence unknown".into() }
                            } else if label == "Correction" { "Correction recorded; check receipt status".into() } else { format!("{label} sent") };
                            if label == "Handling reply" { view.refresh_after_handled_message(&response); }
                            view.composer = None;
                            if label == "Correction" { if let Some(history) = &mut view.history { history.section = 3; history.previous.clear(); history.reload(); } }
                            view.status = Some(feedback);
                            view.status_expires = Some(Instant::now() + Duration::from_secs(4));
                        }
                        Err(error) => { if let Some(composer) = &mut view.composer {
                            composer.error = Some(match error {
                                crate::error::AppError::Remote(message) if matches!(message.as_str(), "invalid request" | "identity conflict" | "request not found" | "request already answered" | "invalid option") => {
                                    if composer.reply_to.is_none() && !composer.shared_work && composer.correction.is_none() && composer.source_feedback.is_none() && !composer.has_followup() && message == "invalid request" {
                                        format!("Rejected: {message}. Ensure the selected channel includes operator and the selected recipient(s).")
                                    } else { format!("Rejected: {message}") }
                                },
                                other => format!("Unconfirmed: {other}; it may have been accepted."),
                            });
                        } }
                    }
                } else {
                    match result {
                        Ok(response) => { if is_defer { view.defer_retry = None; } if is_resurfacing_ack { view.resurfacing_retry = None; } view.finish_queue_submission(kind, &response); view.status = Some(if is_notice { "Notice dismissed".into() } else if is_defer { "Decision deferred; notice recorded".into() } else if is_resurfacing_ack { "Resurfacing acknowledged; decision remains pending".into() } else if response.get("participant").and_then(serde_json::Value::as_str) == Some("operator") && response.get("state").and_then(serde_json::Value::as_str).is_some_and(|state| matches!(state, "read" | "handled")) { format!("Message recorded as {}", response["state"].as_str().expect("validated message state")) } else { "Action accepted".into() }); view.status_expires = Some(Instant::now() + Duration::from_secs(4));  }
                        Err(error) => { if is_defer && rejection(&error) { view.defer_retry = None; } if is_resurfacing_ack && rejection(&error) { view.resurfacing_retry = None; } view.status = Some(if rejection(&error) { format!("Rejected: {error}; inspect current state") } else if is_defer { format!("Unconfirmed deferral: {error}; U retries the same action") } else if is_resurfacing_ack { format!("Unconfirmed acknowledgment: {error}; A retries the same action") } else { format!("Unconfirmed: {error}; check state before retry") }); }
                    }
                }
                display(&mut screen, &mut view)?;
                refresh_trigger.notify_one();
            }
            event = receiver.recv() => {
                let Some(event) = event else { return Ok(()); };
                let action = match event? {
                    Event::Key(key) => {
                        let too_small = terminal::size().is_ok_and(|(w, h)| w < 40 || h < 12);
                        if too_small
                            && !(key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)) {
                            continue;
                        }
                        if view.busy {
                            if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                                return Ok(());
                            }
                            continue;
                        }
                        view.key(key)
                    }
                    Event::Mouse(mouse) => {
                        if view.busy { continue; }
                        let (width, height) = terminal::size().unwrap_or((0, 0));
                        view.route_mouse(mouse, width, height)
                    }
                    Event::Paste(text) => {
                        if terminal::size().is_ok_and(|(w, h)| w < 40 || h < 12) { continue; }
                        view.paste(&text)
                    }
                    Event::Resize(width, height) => { view.mouse_start = None; view.mouse_selection = None; view.resize_pages(page_size_for(width, height)); display(&mut screen, &mut view)?; continue; },
                    _ => continue,
                };
                match action {
                    Action::None => {},
                    Action::Redraw => display(&mut screen, &mut view)?,
                    Action::OpenDecisionDetail(mark) => {
                        display(&mut screen, &mut view)?;
                        if let Some((id, revision)) = mark {
                            if seen_task.is_some() {
                                view.status = Some("Seen update pending; reopen details to retry".into());
                                view.status_expires = None;
                            } else {
                                view.status = None;
                                let address = address.to_owned();
                                seen_task = Some(tokio::spawn(async move { mark_seen_checked(&address, HistoryKind::Decision, id, revision).await }));
                            }
                        }
                    },
                    Action::MarkSeen(kind, id, revision) => {
                        if seen_task.is_some() {
                            view.status = Some("Seen update pending; press S again to retry".into());
                            view.status_expires = None;
                        } else {
                            view.status = None;
                            let address = address.to_owned();
                            seen_task = Some(tokio::spawn(async move { mark_seen_checked(&address, kind, id, revision).await }));
                        }
                        display(&mut screen, &mut view)?;
                    },
                    Action::OpenHistoryWorkspace(kind, id) => {
                        view.busy = true;
                        view.status = None;
                        let address = address.to_owned();
                        workspace_task = Some(tokio::spawn(async move {
                            let page = fetch_history(&address, kind, id, if kind == HistoryKind::Decision { 0 } else { 1 }, 0, true).await?;
                            let root = page.items.first().filter(|item| item.get("id").and_then(serde_json::Value::as_i64) == Some(id))
                                .ok_or_else(|| crate::error::AppError::Task("root record unavailable; upgrade the service or retry".into()))?;
                            let context = match kind {
                                HistoryKind::Decision => serde_json::from_value::<crate::protocol::DecisionRequest>(root.get("request").cloned().ok_or(crate::error::AppError::InvalidFrame)?)?.context,
                                HistoryKind::Message => serde_json::from_value::<Message>(root.get("message").cloned().ok_or(crate::error::AppError::InvalidFrame)?)?.context,
                                HistoryKind::Notice => return Err(crate::error::AppError::InvalidFrame),
                            };
                            open_tmux_workspace(context.as_deref().unwrap_or("")).await
                        }));
                        display(&mut screen, &mut view)?;
                    },
                    Action::OpenWorkspace(reference) => {
                        view.busy = true;
                        view.status = None;
                        workspace_task = Some(tokio::spawn(async move { open_tmux_workspace(&reference).await }));
                        display(&mut screen, &mut view)?;
                    },
                    Action::TranscribeDraft => {
                        if let Some(input) = guard.input.take() { input.abort(); let _ = input.await; }
                        while receiver.try_recv().is_ok() {}
                        execute!(io::stdout(), DisableBracketedPaste, DisableMouseCapture, terminal::LeaveAlternateScreen, SetCursorStyle::DefaultUserShape, Show)?;
                        terminal::disable_raw_mode()?;
                        let (transcribed, interrupted) = transcribe_draft(&mut interrupt, &mut terminate).await;
                        if interrupted { return Ok(()); }
                        terminal::enable_raw_mode()?;
                        execute!(io::stdout(), terminal::EnterAlternateScreen, EnableMouseCapture, EnableBracketedPaste, SetCursorStyle::SteadyBlock)?;
                        guard.input = Some(spawn_terminal_input(sender.clone()));
                        screen.clear()?;
                        match transcribed {
                            Ok(text) if text.is_empty() => {
                                view.status = Some("Transcription returned no text; draft unchanged".into());
                            }
                            Ok(text) => {
                                let current_len = if let Some(composer) = &view.composer {
                                    if let Some(draft) = &composer.proposal { draft.fields[draft.stage].len() } else { composer.fields[if composer.reply_to.is_some() { 1 } else { 3 }].len() }
                                } else { view.custom.len() };
                                if current_len.saturating_add(text.len()) as u64 > crate::protocol::MAX_MESSAGE_BYTES {
                                    view.status = Some("Transcription did not update draft: draft exceeds 1 MiB".into());
                                } else {
                                    view.paste(&text);
                                    view.status = Some("Transcription inserted; review draft".into());
                                }
                            }
                            Err(error) => view.status = Some(format!("Transcription did not update draft: {error}")),
                        }
                        view.status_expires = None;
                        display(&mut screen, &mut view)?;
                    },
                    Action::ExternalEditor => {
                        let draft = if let Some(composer) = &view.composer {
                            if let Some(proposal) = &composer.proposal { proposal.fields[proposal.stage].clone() } else { let field = if composer.reply_to.is_some() { 1 } else { 3 }; composer.fields[field].clone() }
                        } else { view.custom.clone() };
                        if let Some(input) = guard.input.take() { input.abort(); let _ = input.await; }
                        while receiver.try_recv().is_ok() {}
                        execute!(io::stdout(), DisableBracketedPaste, DisableMouseCapture, terminal::LeaveAlternateScreen, SetCursorStyle::DefaultUserShape, Show)?;
                        terminal::disable_raw_mode()?;
                        let (edited, interrupted) = edit_in_external_editor(&draft, &mut interrupt, &mut terminate).await;
                        if interrupted { return Ok(()); }
                        terminal::enable_raw_mode()?;
                        execute!(io::stdout(), terminal::EnterAlternateScreen, EnableMouseCapture, EnableBracketedPaste, SetCursorStyle::SteadyBlock)?;
                        guard.input = Some(spawn_terminal_input(sender.clone()));
                        screen.clear()?;
                        match edited {
                            Ok(text) => {
                                if let Some(composer) = &mut view.composer {
                                    if let Some(proposal) = &mut composer.proposal {
                                        proposal.fields[proposal.stage] = text;
                                        composer.cursor = proposal.fields[proposal.stage].graphemes(true).count();
                                    } else {
                                        let field = if composer.reply_to.is_some() { 1 } else { 3 };
                                        composer.fields[field] = text;
                                        composer.cursor = composer.fields[field].graphemes(true).count();
                                    }
                                    composer.selection_anchor = None;
                                } else {
                                    view.custom = text;
                                    view.custom_cursor = view.custom.graphemes(true).count();
                                    view.custom_selection_anchor = None;
                                }
                                view.status = Some("Editor returned; draft updated".into());
                            }
                            Err(error) => view.status = Some(format!("Editor did not update draft: {error}")),
                        }
                        view.status_expires = None;
                        display(&mut screen, &mut view)?;
                    },
                    Action::CopySelection(text) => {
                        view.status = Some("Copying selection to clipboard".into());
                        view.status_expires = None;
                        let sender = clipboard_sender.clone();
                        if let Err(error) = std::thread::Builder::new()
                            .name("aviary-clipboard".into())
                            .spawn(move || {
                                let _ = sender.send(copy_to_clipboard(&text));
                            })
                        {
                            view.status = Some(format!("Clipboard copy failed: {error}"));
                            view.status_expires = Some(Instant::now() + Duration::from_secs(4));
                        }
                        display(&mut screen, &mut view)?;
                    }
                    Action::Quit => return Ok(()),
                    Action::OpenHistory(kind, id) => {
                        if let Some(task) = correction_target_task.take() { task.abort(); }
                        if view.status.as_deref().is_some_and(|status| status.starts_with("Workspace ") || status == "Opened tmux workspace") { view.status = None; }
                        generation = generation.wrapping_add(1);
                        view.open_history(kind, id);
                        display(&mut screen, &mut view)?; refresh_trigger.notify_one();
                    },
                    Action::CloseHistory => {
                        if let Some(task) = correction_target_task.take() { task.abort(); }
                        generation = generation.wrapping_add(1);
                        view.history = None;
                        display(&mut screen, &mut view)?; refresh_trigger.notify_one();
                    },
                    Action::LoadHistory => {
                        generation = generation.wrapping_add(1);
                        display(&mut screen, &mut view)?; refresh_trigger.notify_one();
                    },
                    Action::PrepareCorrection(id) => {
                        if let Some(history) = &mut view.history {
                            history.preparing_correction = true;
                            history.correction_error = None;
                        }
                        let address = address.to_owned();
                        correction_target_task = Some(tokio::spawn(async move { (id, fetch_correction_target(&address, id).await) }));
                        display(&mut screen, &mut view)?;
                    },
                    Action::OpenGroup(id) => {
                        generation = generation.wrapping_add(1);
                        view.group = Some(GroupView { id, offset: 0, previous: Vec::new(), selected: 0, page: None, loading: true, needs_load: true, epoch: 0, error: None, select_last: false, wrap_scan: None });
                        group_trigger.notify_one();
                        display(&mut screen, &mut view)?;
                    },
                    Action::LoadGroup => {
                        group_trigger.notify_one();
                        display(&mut screen, &mut view)?;
                    },
                    Action::CloseGroup => {
                        if let Some(task) = group_task.take() { task.abort(); }
                        view.group = None;
                        generation = generation.wrapping_add(1);
                        display(&mut screen, &mut view)?;
                        refresh_trigger.notify_one();
                    },
                    Action::LoadSearch(query, after) => {
                        if let Some(task) = search_task.take() { task.abort(); }
                        let address = address.to_owned();
                        let source = view.search.as_ref().and_then(|search| search.source_exact.clone());
                        let review = view.search.as_ref().is_some_and(|search| search.operator_review);
                        let attention = view.search.as_ref().is_some_and(|search| search.review_attention_only);
                        search_task = Some(tokio::spawn(async move { fetch_search(&address, query, after, source, review, attention).await }));
                        display(&mut screen, &mut view)?;
                    },
                    Action::CloseSearch => {
                        if let Some(task) = search_task.take() { task.abort(); }
                        display(&mut screen, &mut view)?;
                        refresh_trigger.notify_one();
                    },
                    Action::LoadOverview => {
                        overview_trigger.notify_one();
                        display(&mut screen, &mut view)?;
                    },
                    Action::CloseOverview => {
                        if let Some(task) = overview_task.take() { task.abort(); }
                        display(&mut screen, &mut view)?;
                        refresh_trigger.notify_one();
                    },
                    Action::ToggleNotices => {
                        generation = generation.wrapping_add(1);
                        view.toggle_notices();
                        display(&mut screen, &mut view)?; refresh_trigger.notify_one();
                    },
                    Action::ReloadNotices => {
                        generation = generation.wrapping_add(1);
                        display(&mut screen, &mut view)?; refresh_trigger.notify_one();
                    },
                    Action::ToggleInbox => {
                        generation = generation.wrapping_add(1);
                        view.toggle_inbox();
                        display(&mut screen, &mut view)?;
                        refresh_trigger.notify_one();
                    },
                    Action::ReloadInbox => {
                        generation = generation.wrapping_add(1);
                        display(&mut screen, &mut view)?;
                        refresh_trigger.notify_one();
                    },
                    Action::ReloadRequests => {
                        generation = generation.wrapping_add(1);
                        display(&mut screen, &mut view)?;
                        refresh_trigger.notify_one();
                    },
                    Action::ToggleResurfacing => {
                        if view.suspended_answer.is_some() {
                            view.status = Some("Resume or discard the held answer before switching queues".into());
                            display(&mut screen, &mut view)?;
                            continue;
                        }
                        generation = generation.wrapping_add(1);
                        view.resurfacing = !view.resurfacing;
                        view.resurfacing_policy = None;
                        resurfacing_deadline = None;
                        view.reset_request_page();
                        display(&mut screen, &mut view)?;
                        refresh_trigger.notify_one();
                    },
                    Action::SendInstruction(message) => {
                        generation = generation.wrapping_add(1);
                        if let Some(composer) = &mut view.composer { composer.error = None; }
                        view.busy = true;
                        display(&mut screen, &mut view)?;
                        let address = address.to_owned();
                        submission = Some(tokio::spawn(async move {
                            (SubmissionKind::Composed, submit_checked(&address, &Operation::SendMessage { message, observe_listener: true }).await)
                        }));
                    },
                    Action::SendFollowup(operation) => {
                        generation = generation.wrapping_add(1);
                        if let Some(composer) = &mut view.composer { composer.error = None; }
                        view.busy = true;
                        display(&mut screen, &mut view)?;
                        let address = address.to_owned();
                        submission = Some(tokio::spawn(async move {
                            (SubmissionKind::Composed, submit_checked(&address, &operation).await)
                        }));
                    },
                    Action::SendCorrection(operation) => {
                        generation = generation.wrapping_add(1);
                        if let Some(composer) = &mut view.composer { composer.error = None; }
                        view.busy = true;
                        display(&mut screen, &mut view)?;
                        let address = address.to_owned();
                        submission = Some(tokio::spawn(async move {
                            (SubmissionKind::Composed, submit_checked(&address, &operation).await)
                        }));
                    },
                    Action::SendWork(work) => {
                        generation = generation.wrapping_add(1);
                        if let Some(composer) = &mut view.composer { composer.error = None; }
                        view.busy = true;
                        display(&mut screen, &mut view)?;
                        let address = address.to_owned();
                        submission = Some(tokio::spawn(async move {
                            (SubmissionKind::Composed, submit_checked(&address, &Operation::SubmitWork { work }).await)
                        }));
                    },
                    Action::HandleReply(reply) => {
                        generation = generation.wrapping_add(1);
                        if let Some(composer) = &mut view.composer { composer.error = None; }
                        view.busy = true;
                        display(&mut screen, &mut view)?;
                        let address = address.to_owned();
                        submission = Some(tokio::spawn(async move {
                            (SubmissionKind::Composed, submit_checked(&address, &Operation::HandleMessage { identity: reply.identity, id: reply.request_id, participant: reply.sender, reply: Some(reply.body), observe_listener: true }).await)
                        }));
                    },
                    Action::SendReply(reply) => {
                        generation = generation.wrapping_add(1);
                        if let Some(composer) = &mut view.composer { composer.error = None; }
                        view.busy = true;
                        display(&mut screen, &mut view)?;
                        let address = address.to_owned();
                        submission = Some(tokio::spawn(async move {
                            (SubmissionKind::Composed, submit_checked(&address, &Operation::ReplyMessage { reply, observe_listener: true }).await)
                        }));
                    },
                    Action::Submit(operation) => {
                        generation = generation.wrapping_add(1);
                        view.status = None;
                        view.busy = true;
                        display(&mut screen, &mut view)?;
                        let address = address.to_owned();
                        view.approval_submitting = matches!(&operation, Operation::RevokeStandingApproval { .. });
                        view.grant_submitting = matches!(&operation, Operation::GrantStandingApproval { .. });
                        let kind = SubmissionKind::for_operation(&operation);
                        submission = Some(tokio::spawn(async move {
                            (kind, submit_checked(&address, &operation).await)
                        }));
                    }
                }
            }
        }
    }
}

// Restrict preview lines conservatively to avoid wrapping wide characters.
// Full question and answer text remain available in their detail views.
fn preview(text: &str) -> String {
    let (width, _) = terminal::size().unwrap_or((80, 24));
    preview_at(text, width)
}

fn preview_at(text: &str, width: u16) -> String {
    let width = if width == 0 { 80 } else { width };
    let limit = (usize::from(width.saturating_sub(1)) / 2).max(1);
    let clean = safe(text);
    if clean.chars().count() <= limit {
        return clean;
    }
    let mut result: String = clean.chars().take(limit.saturating_sub(1)).collect();
    result.push('…');
    result
}

fn named_channel_destination_line(channel: &str, recipient: &str, width: u16) -> String {
    if channel == "all" {
        return named_destination_line(recipient, width);
    }
    format!(
        "Destination: {} · {}",
        preview_at(channel, width / 2),
        preview_at(recipient, width / 2)
    )
}

fn named_destination_line(recipient: &str, width: u16) -> String {
    let prefix = "Destination: all · ";
    let width = if width == 0 { 80 } else { width };
    let available = usize::from(width).saturating_sub(UnicodeWidthStr::width(prefix));
    let clean = safe(recipient);
    if UnicodeWidthStr::width(clean.as_str()) <= available {
        return format!("{prefix}{clean}");
    }
    let mut shown = String::new();
    let mut used = 0;
    for grapheme in clean.graphemes(true) {
        let cells = UnicodeWidthStr::width(grapheme);
        if used + cells > available.saturating_sub(1) {
            break;
        }
        shown.push_str(grapheme);
        used += cells;
    }
    if available > 0 {
        shown.push('…');
    }
    format!("{prefix}{shown}")
}

fn uncertain_discard_text(composer: &Composer, width: u16) -> String {
    let destination = if let Some((source, _)) = &composer.source_feedback {
        format!("source {}", preview_at(source, width))
    } else if let Some(target) = &composer.correction {
        format!(
            "decision #{} · {}",
            target.decision_id,
            preview_at(&target.recipient, width)
        )
    } else if composer.shared_work {
        "shared work queue all · service policy".to_owned()
    } else if composer.fields[2].is_empty() {
        format!("{} · group", preview_at(&composer.fields[1], width))
    } else {
        format!(
            "{} · {}",
            preview_at(&composer.fields[1], width / 2),
            preview_at(&composer.fields[2], width / 2)
        )
    };
    let label = if composer.source_feedback.is_some() {
        "source feedback"
    } else if composer.correction.is_some() {
        "correction"
    } else if composer.shared_work {
        "shared work"
    } else {
        "instruction"
    };
    let mut text = format!("Discard this uncertain {label}?\nDestination: {destination}\nID: {}\ny discards; any other key keeps it.", safe(&composer.fields[0]));
    if composer.named_destination().is_some() {
        text.push_str(if composer.source_feedback.is_some() {
            "\nKeep, then Ctrl-R for full source."
        } else {
            "\nKeep, then Ctrl-R for full recipient."
        });
    }
    text
}

fn refresh_notice(view: &View, width: u16) -> Option<String> {
    let error = view.poll_error.as_deref()?;
    if view.composer.is_some() || view.history_lookup.is_some() {
        // Keep a failed refresh visible without allowing its diagnostic text
        // to push an active editor and its destination out of the viewport.
        Some(preview_at(
            view.poll_summary.as_deref().unwrap_or(error),
            width,
        ))
    } else if width > 0 && width < 60 {
        Some(safe(view.poll_summary.as_deref().unwrap_or(error)))
    } else {
        Some(safe(error))
    }
}

// Called only for correction rows validated by fetch_history.
fn history_record_text(item: &serde_json::Value, kind: HistoryKind, fallback_id: i64) -> String {
    use std::fmt::Write as _;
    let id = item
        .get("id")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(fallback_id);
    let (label, payload_key) = match kind {
        HistoryKind::Decision => ("Decision", "request"),
        HistoryKind::Message => ("Message", "message"),
        HistoryKind::Notice => ("Notice", "notice"),
    };
    let payload = &item[payload_key];
    let field = |key: &str| {
        payload
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(safe_multiline)
    };
    let mut text = format!("{label} #{id}\n");
    let mut line = |label: &str, value: Option<String>| {
        if let Some(value) = value {
            let _ = writeln!(text, "{label}: {value}");
        }
    };
    line("Identity", field("identity"));
    match kind {
        HistoryKind::Decision => {
            line("From", field("agent"));
            line("Question", field("question"));
            line("Explanation", field("explanation"));
            line("Context", field("context"));
            line(
                "Action details (escaped)",
                payload
                    .get("action_detail")
                    .and_then(serde_json::Value::as_str)
                    .map(|s| s.escape_debug().to_string()),
            );
            if let Some(options) = payload.get("options").and_then(serde_json::Value::as_array) {
                for (index, option) in options.iter().enumerate() {
                    line(
                        &format!("Option {}", index + 1),
                        option.as_str().map(safe_multiline),
                    );
                }
            }
            line(
                "Recommended option",
                payload
                    .get("recommendation")
                    .and_then(serde_json::Value::as_u64)
                    .map(|index| index.saturating_add(1).to_string()),
            );
            line("Recommendation reason", field("reason"));
        }
        HistoryKind::Message => {
            line("From", field("sender"));
            line("Channel", field("channel"));
            let target = &payload["target"];
            let destination = match target.get("kind").and_then(serde_json::Value::as_str) {
                Some("participant") => target
                    .get("name")
                    .and_then(serde_json::Value::as_str)
                    .map(safe),
                Some("group") => Some("group".to_owned()),
                _ => Some("unknown".to_owned()),
            };
            line("To", destination);
            if let Some(source) = item.get("source") {
                let kind = source.get("kind").and_then(serde_json::Value::as_str);
                let id = source.get("id").and_then(serde_json::Value::as_i64);
                if let (Some(kind @ ("decision" | "notice")), Some(id)) =
                    (kind, id.filter(|id| *id > 0))
                {
                    line("Linked source", Some(format!("{kind} #{id}")));
                }
            }
            line("Message", field("body"));
            line("Context", field("context"));
            line(
                "Expects reply",
                payload
                    .get("expects_reply")
                    .and_then(serde_json::Value::as_bool)
                    .map(|value| if value { "yes" } else { "no" }.to_owned()),
            );
        }
        HistoryKind::Notice => {
            line("From", field("agent"));
            line("Work", field("work"));
            line("Result", field("result"));
            line(
                "Priority",
                payload
                    .get("priority")
                    .and_then(serde_json::Value::as_u64)
                    .map(|value| value.to_string()),
            );
        }
    }
    line("Activity", field("activity"));
    line(
        "Received",
        item.get("received_at")
            .and_then(serde_json::Value::as_i64)
            .and_then(format_receipt_time),
    );
    if kind == HistoryKind::Decision {
        line(
            "Importance",
            item.get("importance")
                .or_else(|| payload.get("importance"))
                .and_then(serde_json::Value::as_u64)
                .map(|value| value.to_string()),
        );
        line(
            "Project",
            item.get("project_id")
                .and_then(serde_json::Value::as_str)
                .map(safe),
        );
        let answer = match item.get("answer") {
            Some(value) if value.is_null() => "pending".to_owned(),
            Some(value)
                if value.get("type").and_then(serde_json::Value::as_str) == Some("superseded") =>
            {
                value
                    .get("message_id")
                    .and_then(serde_json::Value::as_i64)
                    .map_or_else(
                        || "superseded (message unavailable)".to_owned(),
                        |id| format!("superseded by message #{id}"),
                    )
            }
            Some(value) => value
                .get("value")
                .and_then(serde_json::Value::as_str)
                .map_or_else(|| "unavailable".to_owned(), safe_multiline),
            None => "unavailable".to_owned(),
        };
        line("Answer", Some(answer));
    }
    if kind == HistoryKind::Notice {
        line(
            "State",
            item.get("dismissed")
                .and_then(serde_json::Value::as_bool)
                .map(|dismissed| if dismissed { "dismissed" } else { "open" }.to_owned()),
        );
    }
    if kind == HistoryKind::Message {
        if let Some(source) = item.get("source").filter(|source| {
            source.get("kind").and_then(serde_json::Value::as_str) == Some("project_report")
        }) {
            line(
                "Project report",
                source
                    .get("id")
                    .and_then(serde_json::Value::as_i64)
                    .map(|id| format!("#{id}")),
            );
        }
        line(
            "Reply to message",
            item.get("reply_to")
                .and_then(serde_json::Value::as_i64)
                .map(|id| format!("#{id}")),
        );
    }
    text.trim_end().to_owned()
}

fn correction_history_text(item: &serde_json::Value) -> String {
    let id = item["id"].as_i64().expect("validated correction has an id");
    let recipient = item["recipient"]
        .as_str()
        .expect("validated correction has a recipient");
    let text = item["text"]
        .as_str()
        .expect("validated correction has text");
    let original = item["original_answer"]["value"]
        .as_str()
        .expect("validated correction has an original answer");
    let receipt = item["acknowledged_at"].as_i64().map_or_else(
        || "unacknowledged (no receipt recorded)".to_owned(),
        |time| format!("acknowledged at Unix {time}"),
    );
    format!(
        "Correction #{id} · to {} · {receipt}\nOriginal: {}\nCorrection: {}",
        safe(recipient),
        safe_multiline(original),
        safe_multiline(text)
    )
}

fn preview_tail(text: &str) -> String {
    let clean = safe(text);
    let (width, _) = terminal::size().unwrap_or((80, 24));
    let width = if width == 0 { 80 } else { width };
    let limit = (usize::from(width.saturating_sub(1)) / 2).max(1);
    if clean.chars().count() <= limit {
        return clean;
    }
    let tail: String = clean
        .chars()
        .rev()
        .take(limit.saturating_sub(1))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("…{tail}")
}

fn selection_range(cursor: usize, anchor: Option<usize>) -> Option<(usize, usize)> {
    anchor
        .filter(|&anchor| anchor != cursor)
        .map(|anchor| (anchor.min(cursor), anchor.max(cursor)))
}

fn delete_selection(text: &mut String, cursor: &mut usize, anchor: &mut Option<usize>) -> bool {
    let Some((start, end)) = selection_range(*cursor, anchor.take()) else {
        return false;
    };
    let start_byte = text
        .grapheme_indices(true)
        .nth(start)
        .map_or(text.len(), |(i, _)| i);
    let end_byte = text
        .grapheme_indices(true)
        .nth(end)
        .map_or(text.len(), |(i, _)| i);
    text.replace_range(start_byte..end_byte, "");
    *cursor = text[..start_byte]
        .graphemes(true)
        .count()
        .min(text.graphemes(true).count());
    true
}

fn move_selection(cursor: &mut usize, anchor: &mut Option<usize>, next: usize, shift: bool) {
    if shift {
        anchor.get_or_insert(*cursor);
    } else {
        *anchor = None;
    }
    *cursor = next;
}

fn move_horizontal(
    cursor: &mut usize,
    anchor: &mut Option<usize>,
    count: usize,
    right: bool,
    shift: bool,
) {
    let next = if !shift {
        selection_range(*cursor, *anchor).map(|(start, end)| if right { end } else { start })
    } else {
        None
    }
    .unwrap_or_else(|| {
        if right {
            (*cursor + 1).min(count)
        } else {
            cursor.saturating_sub(1)
        }
    });
    move_selection(cursor, anchor, next, shift);
}

fn insert_search(search: &mut SearchView, text: &str) {
    let filtered: String = text.chars().filter(|c| !c.is_control()).collect();
    if filtered.is_empty() {
        return;
    }
    let mut query = search.query.clone();
    let mut cursor = search.cursor;
    let mut anchor = search.selection_anchor;
    delete_selection(&mut query, &mut cursor, &mut anchor);
    let room = 256usize.saturating_sub(query.chars().count());
    let accepted: String = filtered.chars().take(room).collect();
    if accepted.is_empty() {
        return;
    }
    insert_draft(&mut query, &mut cursor, &mut anchor, &accepted);
    search.query = query;
    search.cursor = cursor;
    search.selection_anchor = anchor;
}

fn insert_draft(text: &mut String, cursor: &mut usize, anchor: &mut Option<usize>, inserted: &str) {
    delete_selection(text, cursor, anchor);
    let at = text
        .grapheme_indices(true)
        .nth(*cursor)
        .map_or(text.len(), |(i, _)| i);
    text.insert_str(at, inserted);
    *cursor = text[..at + inserted.len()].graphemes(true).count();
}

fn edit_draft_key(
    text: &mut String,
    cursor: &mut usize,
    anchor: &mut Option<usize>,
    key: KeyEvent,
) {
    match key.code {
        KeyCode::Left | KeyCode::Right => move_horizontal(
            cursor,
            anchor,
            text.graphemes(true).count(),
            key.code == KeyCode::Right,
            key.modifiers.contains(KeyModifiers::SHIFT),
        ),
        KeyCode::Home | KeyCode::Char('a')
            if key.code == KeyCode::Home || key.modifiers.contains(KeyModifiers::CONTROL) =>
        {
            let next = line_boundary(text.graphemes(true).map(|g| g == "\n"), *cursor, false);
            move_selection(
                cursor,
                anchor,
                next,
                key.modifiers.contains(KeyModifiers::SHIFT),
            );
        }
        KeyCode::End | KeyCode::Char('e')
            if key.code == KeyCode::End || key.modifiers.contains(KeyModifiers::CONTROL) =>
        {
            let next = line_boundary(text.graphemes(true).map(|g| g == "\n"), *cursor, true);
            move_selection(
                cursor,
                anchor,
                next,
                key.modifiers.contains(KeyModifiers::SHIFT),
            );
        }
        KeyCode::Backspace | KeyCode::Delete => {
            if delete_selection(text, cursor, anchor) {
                return;
            }
            let count = text.graphemes(true).count();
            let start = if key.code == KeyCode::Backspace {
                cursor.saturating_sub(1)
            } else {
                *cursor
            };
            let end = if key.code == KeyCode::Backspace {
                *cursor
            } else {
                (*cursor + 1).min(count)
            };
            if start != end {
                *anchor = Some(start);
                *cursor = end;
                delete_selection(text, cursor, anchor);
            }
        }
        KeyCode::Char(c)
            if !c.is_control()
                && !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
        {
            insert_draft(text, cursor, anchor, &c.to_string());
        }
        _ => {}
    }
}

fn line_boundary(units: impl Iterator<Item = bool>, cursor: usize, end: bool) -> usize {
    let breaks: Vec<bool> = units.collect();
    let cursor = cursor.min(breaks.len());
    if end {
        breaks
            .iter()
            .skip(cursor)
            .position(|is_break| *is_break)
            .map_or(breaks.len(), |offset| cursor + offset)
    } else {
        breaks
            .iter()
            .take(cursor)
            .rposition(|is_break| *is_break)
            .map_or(0, |index| index + 1)
    }
}

fn preview_at_cursor(
    text: &str,
    cursor: usize,
    anchor: Option<usize>,
    width: u16,
) -> (String, usize, Vec<(usize, usize)>) {
    let graphemes: Vec<&str> = text.graphemes(true).collect();
    let width = if width == 0 { 80 } else { width };
    let limit = (usize::from(width.saturating_sub(1)) / 2).max(1);
    let cursor = cursor.min(graphemes.len());
    // Reserve one grapheme after the insertion point when it exists so the
    // block cursor covers that grapheme rather than an invented blank cell.
    let start = cursor.saturating_sub(limit.saturating_sub(2));
    let end = graphemes
        .len()
        .min(start.saturating_add(limit.saturating_sub(1)));
    let mut shown = String::new();
    if start > 0 {
        shown.push('…');
    }
    let mut selected = Vec::new();
    let mut cursor_offset = 0;
    for index in start..=end {
        if index == cursor {
            cursor_offset = shown.chars().count();
            if index == end {
                shown.push(' ');
            }
        }
        if index == end {
            break;
        }
        let before = shown.chars().count();
        shown.push_str(&display_draft_grapheme(graphemes[index]));
        if selection_range(cursor, anchor).is_some_and(|(lo, hi)| index >= lo && index < hi) {
            selected.push((before, shown.chars().count()));
        }
    }
    if end < graphemes.len() {
        shown.push('…');
    }
    (shown, cursor_offset, selected)
}

fn safe_draft(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c == '\n' {
                '↵'
            } else if c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect()
}

fn display_draft_grapheme(grapheme: &str) -> String {
    let clean = safe_draft(grapheme);
    if !clean.is_empty() && UnicodeWidthStr::width(clean.as_str()) == 0 {
        format!("◌{clean}")
    } else {
        clean
    }
}

fn draft_preview(
    text: &str,
    cursor: usize,
    anchor: Option<usize>,
    width: u16,
) -> (String, usize, Option<(usize, usize)>) {
    let capacity = usize::from(width.saturating_sub(4)).max(1) / 2;
    let start = cursor.saturating_sub(capacity.saturating_sub(1));
    let visible: String = text
        .graphemes(true)
        .skip(start)
        .take(capacity)
        .map(display_draft_grapheme)
        .collect();
    let before_cursor: String = text
        .graphemes(true)
        .skip(start)
        .take(cursor.saturating_sub(start))
        .map(display_draft_grapheme)
        .collect();
    let column = usize::from(start > 0) + UnicodeWidthStr::width(before_cursor.as_str());
    let selection = selection_range(cursor, anchor).and_then(|(lo, hi)| {
        let lo = lo.max(start);
        let hi = hi.min(start + capacity).min(text.graphemes(true).count());
        if lo >= hi {
            return None;
        }
        let before: String = text
            .graphemes(true)
            .skip(start)
            .take(lo - start)
            .map(display_draft_grapheme)
            .collect();
        let selected: String = text
            .graphemes(true)
            .skip(lo)
            .take(hi - lo)
            .map(display_draft_grapheme)
            .collect();
        let left = usize::from(start > 0) + UnicodeWidthStr::width(before.as_str());
        Some((left, left + UnicodeWidthStr::width(selected.as_str())))
    });
    let preview = format!(
        "{}{}{}",
        if start > 0 { "…" } else { "" },
        visible,
        if start + capacity < text.graphemes(true).count() {
            "…"
        } else {
            ""
        }
    );
    (preview, column, selection)
}

// Do not let remote content inject terminal control sequences.
fn safe(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}
// Preserve supplied paragraphs in detail views without emitting terminal controls.
fn safe_multiline(text: &str) -> String {
    text.chars()
        .map(|c| if c == '\n' || !c.is_control() { c } else { ' ' })
        .collect()
}
// Reserve rows for headers and controls, and allow two terminal columns per
// character so ordinary wide characters do not crowd the controls off screen.
fn detail_page_size() -> usize {
    let (width, height) = terminal::size().unwrap_or((80, 24));
    page_size_for(width, height)
}
fn page_size_for(width: u16, height: u16) -> usize {
    let width = if width == 0 { 80 } else { width };
    let height = if height == 0 { 24 } else { height };
    (usize::from(width.saturating_sub(1)) / 2)
        .max(1)
        .saturating_mul(usize::from(height.saturating_sub(6)).max(1))
        .clamp(1, 200)
}
fn detail_pages(request: &crate::protocol::DecisionRequest, option: Option<usize>) -> Vec<String> {
    let explanation = request.explanation.as_deref().unwrap_or("(none supplied)");
    let context = request.context.as_deref().unwrap_or("(none supplied)");
    let content = if let Some(index) = option {
        let answer = request.options.get(index).map(String::as_str).unwrap_or("");
        let reason = if request.recommendation == Some(index) {
            request.reason.as_deref().unwrap_or("")
        } else {
            ""
        };
        format!(
            "Answer: {}\nRecommendation reason: {}",
            safe_multiline(answer),
            safe_multiline(reason)
        )
    } else {
        let reason = request.reason.as_deref().unwrap_or("(none supplied)");
        let mut content = format!(
            "Agent: {}\nQuestion: {}\nExplanation: {}\nSupporting context: {}\nAgent reason/context: {}",
            safe(&request.agent),
            safe_multiline(&request.question),
            safe_multiline(explanation),
            safe_multiline(context),
            safe_multiline(reason)
        );
        if let Some(detail) = &request.action_detail {
            content.push_str(&format!(
                "\nAction details (escaped): {}",
                detail.escape_debug()
            ));
        }
        content
    };
    let chars: Vec<char> = content.chars().collect();
    chars
        .chunks(detail_page_size())
        .map(|part| part.iter().collect())
        .collect()
}
fn text_pages(text: &str) -> Vec<String> {
    let chars: Vec<char> = safe(text).chars().collect();
    if chars.is_empty() {
        return vec![String::new()];
    }
    chars
        .chunks(detail_page_size())
        .map(|part| part.iter().collect())
        .collect()
}
fn proposal_review_pages(
    draft: &ProposalDraft,
    fields: &[String; 4],
    source: Option<i64>,
) -> Vec<String> {
    let content = format!("Proposal (does not answer or change decision)\nDecision: #{}\nIdentity: {}\nRecipient: {}\nQuestion: {}\nExplanation JSON: {}\nContext JSON: {}\nAction detail JSON: {}\nOptions JSON: {}\nRecommendation JSON: {}\nReason JSON: {}", source.unwrap_or_default(), serde_json::json!(fields[0]), serde_json::json!(fields[2]), serde_json::json!(draft.fields[0]), draft.fields[1], draft.fields[2], draft.fields[3], draft.fields[4], draft.fields[5], draft.fields[6]);
    let mut pages = Vec::new();
    let mut page = String::new();
    for ch in content.chars() {
        let token = if !ch.is_ascii() {
            ch.escape_unicode().to_string()
        } else {
            ch.escape_debug().to_string()
        };
        if page.len() + token.len() > 96 {
            pages.push(std::mem::take(&mut page));
        }
        page.push_str(&token);
    }
    if !page.is_empty() {
        pages.push(page);
    }
    pages
}

fn composer_pages(composer: &Composer) -> Vec<String> {
    let [identity, channel, target, body] = &composer.fields;
    if let Some(request_id) = composer.reply_to {
        return text_pages(&format!(
            "Request: {request_id}   To: {}   Identity: {}   Reply: {}",
            safe(target),
            safe(identity),
            safe_draft(channel)
        ));
    }
    if composer.shared_work {
        let content = format!(
            "Identity: {}   Destination: shared work queue all (service policy)   Text: {}",
            safe(identity),
            safe(body)
        );
        let chars: Vec<char> = content.chars().collect();
        return chars
            .chunks(detail_page_size())
            .map(|part| part.iter().collect())
            .collect();
    }
    let content = format!(
        "Identity: {}   Channel: {}   To: {}   Text: {}",
        safe(identity),
        safe(channel),
        if target.is_empty() {
            "(group)".into()
        } else {
            safe(target)
        },
        safe(body)
    );
    let chars: Vec<char> = content.chars().collect();
    chars
        .chunks(detail_page_size())
        .map(|part| part.iter().collect())
        .collect()
}
fn inbox_pages(item: &InboxItem) -> Vec<String> {
    let message = &item.message;
    let content = format!(
        "From: {}   Work context: {}   Message: {}   Activity: {}",
        safe(&message.sender),
        safe(message.context.as_deref().unwrap_or("(none supplied)")),
        safe(&message.body),
        safe(message.activity.as_deref().unwrap_or("(none supplied)"))
    );
    text_pages(&content)
}
fn notice_pages(item: &NoticeItem) -> Vec<String> {
    let content = format!(
        "Agent: {}   Work: {}   Result: {}   Activity: {}",
        safe(&item.notice.agent),
        safe(&item.notice.work),
        safe(&item.notice.result),
        safe(item.notice.activity.as_deref().unwrap_or("(none supplied)"))
    );
    let chars: Vec<char> = content.chars().collect();
    chars
        .chunks(detail_page_size())
        .map(|part| part.iter().collect())
        .collect()
}
fn build_identity_text(
    client: &crate::build_info::BuildIdentity<'_>,
    service: Option<&(String, Option<String>, String)>,
) -> String {
    let (version, revision, state) = service.map_or(
        ("unknown", "unknown", "unknown"),
        |(version, revision, state)| {
            (
                version.as_str(),
                revision.as_deref().unwrap_or("unknown"),
                state.as_str(),
            )
        },
    );
    format!(
        "Client version: {}\nClient revision: {}\nClient source: {}\nService version: {}\nService revision: {}\nService source: {}",
        safe(client.version),
        safe(client.revision.unwrap_or("unknown")),
        safe(client.source_state),
        safe(version),
        safe(revision),
        safe(state)
    )
}

fn display<B: Backend>(screen: &mut Terminal<B>, view: &mut View) -> Result<()> {
    use std::fmt::Write as _;
    let mut output = String::new();
    macro_rules! println {
        ($($arg:tt)*) => {{ let _ = writeln!(&mut output, $($arg)*); }};
    }
    if view.help {
        let help = format!("Mouse: drag across text; release copies the selection
Decisions: h/l request; j/k or 1-9 choose; Enter confirms; {} Reply; {} clarify; Z propose revision; X supersede; {} workspace
{} filter decisions by maximum importance; 0-5 applies, a clears
G inspect grouped requesters; each answer targets only the displayed request
{} defer; U retry unconfirmed deferral; p importance; c context; o answer detail
{} resurfacing; a acknowledge due item; A retry unconfirmed acknowledgment
Tab focus; {} defers to queue bottom
P Projects; E delivery failures; {} instruction; w shared work
Instruction: Ctrl-T recipient; Ctrl-D group; Ctrl-Y identity; Ctrl-B channel; Ctrl-P routing; Ctrl-R recipient
{} overview; p projects; s shared work; i independent work; w awaiting responses; z sources; a agent status
P standing approvals: inspect and revoke explicitly
Projects: managed records with status and priority, possibly linked to decisions
Shared work: claimable queue items; multiple agents may contribute
Independent work: reported work outside projects and the shared queue
Work view: t stale/unknown age; B blocked/unknown status; toggle t off/on for a new clock snapshot
{} search retained records
Projects: P focus; b next blocked; s next stale; u next unknown; c completed; / find; r reply; Enter linked decision
Retained messages: search or lookup, then r to answer an addressed request
History: {} selected; {} lookup; 1-3 sections; 4 recipients/corrections; 5 timeline; V record; S seen
Decision history: C corrects the original answer without undoing it
↑↓ scroll; PgUp/PgDn; R retries failed reads; q returns
Instruction: Enter sends; Ctrl-N newline; Ctrl-X editor; Ctrl-W transcribe; Shift-arrows select
Reply: Enter continues/confirms; Esc cancels
Custom: Enter submits; Ctrl-X editor; Ctrl-W transcribe; Shift-arrows select; Ctrl-O suspends/resumes
? opens help outside text entry
! inspection states; Ctrl-G opens help anywhere; Ctrl-C quits", view.keybindings.label("linked_reply"), view.keybindings.label("clarify"), view.keybindings.label("workspace"), view.keybindings.label("filter"), view.keybindings.label("defer"), view.keybindings.label("resurfacing"), view.keybindings.label("defer"), view.keybindings.label("compose"), view.keybindings.label("overview"), view.keybindings.label("search"), view.keybindings.label("history"), view.keybindings.label("lookup"));
        view.rendered = Some(draw_with_selection(
            screen,
            view.mouse_selection.clone(),
            |frame| {
                let area = frame.area();
                let lines = wrap_visible(&help, usize::from(area.width).max(1));
                let height = usize::from(area.height.saturating_sub(2));
                let max_scroll = lines.len().saturating_sub(height);
                view.help_max.set(max_scroll);
                let scroll = view.help_page.min(max_scroll);
                let mut content = vec![
                    Line::from("Keyboard help · ↑↓ scroll · Esc closes"),
                    Line::from(""),
                ];
                content.extend(
                    lines
                        .iter()
                        .skip(scroll)
                        .take(height)
                        .map(|(line, _)| Line::from(line.as_str())),
                );
                frame.render_widget(Paragraph::new(content), area);
            },
        )?);
        return Ok(());
    }
    if let Some(draft) = &view.approval_grant {
        let width = screen.size()?.width;
        let mut cursor_column = None;
        let mut input_selection = None;
        if draft.confirm_discard {
            println!("Discard this grant draft?\r\nThe submission may have been accepted.\r\nY discards · N/Esc keeps it.");
        } else if draft.stage < 3 {
            let label = [
                "Participant (exact label)",
                "Action class (exact label)",
                "Report-back instruction",
            ][draft.stage];
            let (preview, column, highlighted) = draft_preview(
                &draft.fields[draft.stage],
                draft.cursor,
                draft.selection_anchor,
                width.saturating_sub(7),
            );
            println!("Grant standing approval\r\n{}\r\nValue: {}\r\n\r\nEnter continues · Esc back/cancel", label, preview);
            cursor_column = Some(7usize.saturating_add(column));
            input_selection = highlighted;
        } else {
            let pages = draft.pages();
            let page = draft.review_page.min(pages.len().saturating_sub(1));
            println!(
                "Review standing approval {}/{}\r\n{}",
                page + 1,
                pages.len(),
                pages.get(page).map(String::as_str).unwrap_or("")
            );
            if view.busy {
                println!("\r\nAction in progress; outcome unconfirmed.");
            } else if let Some(error) = &draft.error {
                println!("\r\n{}", safe(error));
                println!(
                    "{}",
                    if draft.rejected {
                        "Esc discards this rejected draft."
                    } else {
                        "Enter retries unchanged · Esc discards."
                    }
                );
            } else if view.connection_unavailable {
                println!("\r\nConnection unavailable; grant disabled.");
            } else if page + 1 < pages.len() {
                println!("\r\nEnter/n next · p previous · Esc edit");
            } else {
                println!("\r\nEnter grants · p previous · Esc edit");
            }
        }
        view.rendered = Some(draw_with_selection(
            screen,
            view.mouse_selection.clone(),
            |frame| {
                frame.render_widget(
                    Paragraph::new(output.as_str()).wrap(Wrap { trim: false }),
                    frame.area(),
                );
                if let Some((lo, hi)) = input_selection {
                    if lo < hi
                        && 7 + hi <= usize::from(frame.area().width)
                        && frame.area().height > 2
                    {
                        let area = frame.area();
                        frame.buffer_mut().set_style(
                            Rect::new(area.x + 7 + lo as u16, area.y + 2, (hi - lo) as u16, 1),
                            Style::default().add_modifier(Modifier::REVERSED),
                        );
                    }
                }
                if let Some(column) = cursor_column {
                    if column < usize::from(frame.area().width) && frame.area().height > 2 {
                        frame.set_cursor_position((
                            frame.area().x + column as u16,
                            frame.area().y + 2,
                        ));
                    }
                }
            },
        )?);
        return Ok(());
    }
    if view.busy {
        println!("Action in progress; outcome unconfirmed. Ctrl-C quits.\r");
    }
    if let Some(text) = refresh_notice(view, screen.size()?.width) {
        println!("{}\r", text);
    }
    if view.composer.is_some() {
        if let Some(status) = view
            .status
            .as_deref()
            .filter(|status| status.starts_with("Editor ") || status.starts_with("Transcription "))
        {
            println!("{}\r", safe(status));
        }
    }
    if view.suspended_instruction.is_some() {
        println!(
            "Instruction draft suspended; {} resumes from decisions.\r",
            view.keybindings.label("compose")
        );
    }
    if let Some(composer) = &view.composer {
        if let Some(draft) = &composer.proposal {
            if composer.confirm_discard {
                println!(
                    "Discard proposal draft? Outcome may be unknown. Y discards · N/Esc keeps."
                );
                return render(screen, view, &output);
            }
            if draft.stage < 7 {
                let label = [
                    "Question",
                    "Explanation (JSON string or null)",
                    "Context (JSON string or null)",
                    "Action detail (JSON string or null)",
                    "Options (JSON string array)",
                    "Recommendation (zero-based index or null)",
                    "Reason (JSON string or null)",
                ][draft.stage];
                let (visible, column, selected) = draft_preview(
                    &draft.fields[draft.stage],
                    composer.cursor,
                    composer.selection_anchor,
                    screen.size()?.width,
                );
                let row = output.lines().count() + 2;
                println!(
                    "Propose revision · linked decision #{}\r\n{}\r\n{}\r\nEnter next · Ctrl-X editor · Esc back",
                    composer.followup.map(|(_, id)| id).unwrap_or_default(),
                    label,
                    visible
                );
                if let Some(error) = &draft.validation_error {
                    println!("Invalid proposal: {}", safe(error));
                }
                return render_with_cursor(
                    screen,
                    view,
                    &output,
                    Some((row, column)),
                    selected.map(|(lo, hi)| (row, lo, hi)),
                );
            }
            let pages =
                proposal_review_pages(draft, &composer.fields, composer.followup.map(|(_, id)| id));
            let page = draft.review_page.min(pages.len().saturating_sub(1));
            println!(
                "Review proposal {}/{}\r\n{}",
                page + 1,
                pages.len(),
                pages[page]
            );
            if view.busy {
                println!("Sending; outcome unconfirmed.");
            } else if let Some(error) = &composer.error {
                println!(
                    "{}\r\n{}",
                    safe(error),
                    if error.starts_with("Rejected:") {
                        "Esc discards rejected proposal"
                    } else {
                        "Enter retries unchanged · Esc discards"
                    }
                );
            } else if page + 1 < pages.len() {
                println!("Enter/n next · p previous · Esc edit");
            } else {
                println!("Enter sends proposal · p previous · Esc edit");
            }
            return render(screen, view, &output);
        }
    }
    if let Some(composer) = &view.composer {
        if composer.reply_to.is_none() {
            if composer.confirm_discard {
                let width = screen.size()?.width;
                println!("{}", uncertain_discard_text(composer, width));
                return render(screen, view, &output);
            }
            if let Some(page) = composer.destination_review {
                let pages = composer.destination_pages();
                let page = page.min(pages.len().saturating_sub(1));
                let label = if composer.routing_review {
                    "Full routing and identity"
                } else if composer.source_feedback.is_some() {
                    "Full source"
                } else {
                    "Full recipient"
                };
                println!("{label} (escaped) · page {}/{}\r\n{}\r\nj/k pages · Esc/q returns (does not send)", page + 1, pages.len(), pages.get(page).map(String::as_str).unwrap_or(""));
                return render(screen, view, &output);
            }
            if let Some(target) = &composer.target_draft {
                let width = screen.size()?.width;
                let (visible, column, highlighted) = draft_preview(
                    target,
                    composer.target_cursor,
                    composer.target_selection_anchor,
                    width.saturating_sub(6),
                );
                let row = output.lines().count() + 1;
                let (title, hint) = match composer.target_edit_field {
                    0 => (
                        "Edit submission identity",
                        "Enter selects a nonempty identity; Esc cancels.",
                    ),
                    1 => (
                        "Edit channel",
                        "Enter selects a nonempty channel; Esc cancels.",
                    ),
                    _ => (
                        "Choose recipient",
                        "Enter selects a nonempty name; Ctrl-D selects group; Esc cancels.",
                    ),
                };
                println!("{title}\r\nName: {visible}\r\n{hint}");
                return render_with_cursor(
                    screen,
                    view,
                    &output,
                    (!view.busy).then_some((row, column + 6)),
                    highlighted.map(|(lo, hi)| (row, lo + 6, hi + 6)),
                );
            }
            let body = &composer.fields[3];
            let width = screen.size()?.width;
            let (visible, cursor_column, highlighted) =
                draft_preview(body, composer.cursor, composer.selection_anchor, width);
            let (title, destination, target) =
                if let Some((source, unhelpful)) = &composer.source_feedback {
                    (
                        if *unhelpful {
                            "Mark source unhelpful"
                        } else {
                            "Clear source feedback"
                        },
                        format!("Source: {}", preview_at(source, width)),
                        if *unhelpful {
                            "Enter a reason"
                        } else {
                            "Optional note"
                        }
                        .to_owned(),
                    )
                } else if let Some(correction) = &composer.correction {
                    (
                        "Correct answer (no rollback)",
                        format!(
                            "Decision #{} · to {}",
                            correction.decision_id,
                            preview_at(&correction.recipient, width)
                        ),
                        format!("Original: {}", preview_at(&correction.original, width)),
                    )
                } else if composer.shared_work {
                    (
                        "Compose shared work",
                        "Destination: shared work queue all · service policy".to_owned(),
                        "Claim policy is set by the service".to_owned(),
                    )
                } else if let Some(id) = composer.project_reply {
                    (
                        "Reply to project report",
                        named_destination_line(&composer.fields[2], width),
                        format!("Linked to project report #{id}"),
                    )
                } else if let Some((kind, id)) = composer.followup {
                    (
                        if composer.supersede {
                            "Supersede decision with message"
                        } else if composer.clarification {
                            "Request clarification"
                        } else {
                            "Compose follow-up"
                        },
                        named_destination_line(&composer.fields[2], width),
                        format!(
                            "Linked to {} #{id}",
                            if kind == HistoryKind::Decision {
                                "decision"
                            } else {
                                "notice"
                            }
                        ),
                    )
                } else {
                    (
                        "Compose instruction",
                        if composer.fields[2].is_empty() {
                            format!(
                                "Destination: {} · group",
                                preview_at(&composer.fields[1], width)
                            )
                        } else {
                            named_channel_destination_line(
                                &composer.fields[1],
                                &composer.fields[2],
                                width,
                            )
                        },
                        format!("Identity: {}", preview_at(&composer.fields[0], width)),
                    )
                };
            let body_row = output.lines().count() + 3;
            println!(
                "{title}\r\n{destination}\r\n{target}\r\n{visible}\r\n{}",
                if composer.supersede {
                    "Enter sends and resolves this decision; Ctrl-N newline; Ctrl-X editor; Esc discards."
                } else if composer.clarification {
                    "Enter asks for a reply without answering the decision; Esc discards."
                } else {
                    "Enter sends; Ctrl-N newline; Ctrl-X editor; ←/→ moves; Esc discards."
                }
            );
            if !composer.has_followup()
                && composer.correction.is_none()
                && composer.source_feedback.is_none()
                && !composer.shared_work
            {
                println!("Ctrl-T recipient · Ctrl-Y identity · Ctrl-B channel · Ctrl-P details");
            }
            if composer.named_destination().is_some() {
                println!(
                    "{}",
                    if composer.source_feedback.is_some() {
                        "Ctrl-R shows full source."
                    } else {
                        "Ctrl-R shows full recipient."
                    }
                );
            }
            if view.busy {
                println!("Sending — outcome unconfirmed.");
            }
            if let Some(error) = &composer.error {
                println!(
                    "{}\r\nDraft locked. Enter retries unchanged; Esc discards.",
                    safe(error)
                );
            }
            let cursor = if !view.busy && composer.error.is_none() {
                Some((body_row, cursor_column))
            } else {
                None
            };
            return render_with_cursor(
                screen,
                view,
                &output,
                cursor,
                highlighted.map(|(lo, hi)| (body_row, lo, hi)),
            );
        }
        if composer.stage < composer.review_stage() {
            let reply_labels = ["Retry identity (unique deployment-wide)", "Reply text"];
            let field = composer
                .fields
                .get(composer.editing_field())
                .expect("reply editing stage has a field");
            let width = screen.size()?.width;
            let (visible, column, highlighted) =
                draft_preview(field, composer.cursor, composer.selection_anchor, width);
            let body_row = output.lines().count() + 1;
            println!(
                "Compose reply: {}\r\n{visible}\r\nEnter continues; Ctrl-X edits reply text; Esc cancels.",
                reply_labels.get(composer.stage).unwrap_or(&"")
            );
            return render_with_cursor(
                screen,
                view,
                &output,
                (!view.busy).then_some((body_row, column)),
                highlighted.map(|(lo, hi)| (body_row, lo, hi)),
            );
        } else {
            let pages = composer_pages(composer);
            let page = composer.review_page.min(pages.len().saturating_sub(1));
            let title = if composer.handle_reply {
                "Review reply and mark handled"
            } else if composer.reply_to.is_some() {
                "Review reply"
            } else if composer.shared_work {
                "Review shared work"
            } else {
                "Review instruction"
            };
            println!("{}, page {}/{}\r\n{}\r\n\r\nj/k pages; Enter sends or retries unchanged; Esc cancels.", title, page + 1, pages.len(), pages.get(page).map(String::as_str).unwrap_or(""));
            if let Some(error) = &composer.error {
                println!("\r\n{}\r\nEnter retries unchanged with the same identity; Esc discards the draft.", safe(error));
            }
        }
        return render(screen, view, &output);
    }
    if let Some(lookup) = &view.history_lookup {
        let mut cursor = None;
        let mut selection = None;
        match lookup.kind {
            None => println!("History lookup: d decision, m message or n notice; Esc cancels."),
            Some(kind) => {
                let label = match kind {
                    HistoryKind::Decision => "decision",
                    HistoryKind::Message => "message",
                    HistoryKind::Notice => "notice",
                };
                let prefix = format!("History lookup: {label} ID: ");
                let width = screen.size()?.width;
                let (visible, column, selected) = draft_preview(
                    &lookup.id,
                    lookup.cursor,
                    lookup.selection_anchor,
                    width.saturating_sub(prefix.len() as u16),
                );
                let row = output.lines().count();
                let column = prefix.len() + column;
                println!("{prefix}{visible}\r\nEnter opens; Esc cancels.");
                cursor = Some((row, column));
                selection = selected.map(|(lo, hi)| (row, prefix.len() + lo, prefix.len() + hi));
            }
        }
        if lookup.invalid {
            println!("Enter a positive numeric ID.");
        }
        return render_with_cursor(screen, view, &output, cursor, selection);
    }
    if let Some(history) = &view.history {
        let section = if history.section == 5 {
            "timeline"
        } else if history.section == 4 {
            "record"
        } else if history.section == 3 {
            if history.kind == HistoryKind::Decision {
                "corrections"
            } else {
                "recipients"
            }
        } else {
            history_section(history.section).1
        };
        let content = history
            .items
            .iter()
            .map(|item| {
                if history.section == 5 {
                    let kind = match item.get("kind").and_then(serde_json::Value::as_str) {
                        Some("decision") => HistoryKind::Decision,
                        Some("message") => HistoryKind::Message,
                        _ => HistoryKind::Notice,
                    };
                    let time = item
                        .get("recorded_at")
                        .and_then(serde_json::Value::as_i64)
                        .map_or_else(
                            || "Legacy order and time unknown".to_owned(),
                            |time| {
                                let label = if item["event_type"].as_str() == Some("created") { "Service receipt time" } else { "Event recorded time" };
                                format!("{label}: {time} (Unix seconds)")
                            },
                        );
                    let record = &item["record"];
                    match item.get("event_type").and_then(serde_json::Value::as_str) {
                        Some("deferred") => {
                            let deferral = &record["deferral"];
                            format!("{time}\nDecision #{} deferred; requester notice recorded for {}.", record["id"].as_i64().expect("validated decision id"), safe(deferral["recipient"].as_str().expect("validated deferral recipient")))
                        }
                        Some("answered" | "superseded") => {
                            let id = record
                                .get("id")
                                .and_then(serde_json::Value::as_i64)
                                .unwrap_or(history.id);
                            let answer = &record["answer"];
                            if answer.get("type").and_then(serde_json::Value::as_str)
                                == Some("superseded")
                            {
                                let value = answer
                                    .get("message_id")
                                    .and_then(serde_json::Value::as_i64)
                                    .map_or_else(
                                        || "message unavailable".to_owned(),
                                        |id| format!("message #{id}"),
                                    );
                                format!("{time}\nDecision #{id} superseded by {value}")
                            } else {
                                let value = answer
                                    .get("value")
                                    .and_then(serde_json::Value::as_str)
                                    .map_or_else(|| "unavailable".to_owned(), safe_multiline);
                                format!("{time}\nDecision #{id} answered: {value}")
                            }
                        }
                        Some("correction_created") => {
                            let correction = &record["correction"];
                            format!("{time}\nCorrection #{} to {}\nText: {}", correction["correction_id"].as_i64().expect("validated correction id"), safe(correction["recipient"].as_str().expect("validated correction recipient")), safe_multiline(correction["text"].as_str().expect("validated correction text")))
                        }
                        Some("correction_acknowledged") => {
                            let correction = &record["correction"];
                            format!("{time}\nCorrection #{} acknowledged by {}\nAcknowledgment is a participant claim; action or rollback is not established.", correction["correction_id"].as_i64().expect("validated correction id"), safe(correction["recipient"].as_str().expect("validated correction recipient")))
                        }
                        Some("recipient_read" | "recipient_handled") => {
                            let participant = record["recipient_state"]["participant"].as_str().expect("validated recipient state participant");
                            let state = if item["event_type"].as_str() == Some("recipient_read") { "read" } else { "handled" };
                            format!("{time}\nMessage #{} · {} recorded as {state}\nRecipient state is a participant claim.", record["id"].as_i64().expect("validated message id"), safe(participant))
                        }
                        Some("dismissed") => format!(
                            "{time}\nNotice #{} dismissed",
                            record
                                .get("id")
                                .and_then(serde_json::Value::as_i64)
                                .unwrap_or(history.id)
                        ),
                        _ => format!(
                            "{time}\n{}\n(Current outcome state shown above.)",
                            history_record_text(record, kind, history.id)
                        ),
                    }
                } else if history.section == 3 && history.kind == HistoryKind::Decision {
                    correction_history_text(item)
                } else if history.section == 3 {
                    format!(
                        "{} · {}",
                        safe(
                            item.get("participant")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("")
                        ),
                        safe(
                            item.get("state")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("")
                        )
                    )
                } else {
                    let kind = if history.section == 4 {
                        history.kind
                    } else {
                        match history.section {
                            0 => HistoryKind::Decision,
                            1 => HistoryKind::Message,
                            _ => HistoryKind::Notice,
                        }
                    };
                    history_record_text(item, kind, history.id)
                }
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        let content = if history.section == 3
            && history.kind == HistoryKind::Message
            && !history.items.is_empty()
        {
            format!("Unacknowledged: no state recorded\n\n{content}")
        } else {
            content
        };
        view.rendered = Some(draw_with_selection(
            screen,
            view.mouse_selection.clone(),
            |frame| {
                let area = frame.area();
                let regions = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([
                        Constraint::Length(1),
                        Constraint::Min(1),
                        Constraint::Length(1),
                    ])
                    .split(area);
                let state = if history.loading {
                    "loading"
                } else if history.error.is_some() {
                    "unavailable"
                } else if history.next_offset.is_some() {
                    "more"
                } else {
                    "end"
                };
                let heading = if history.section == 4 && history.kind == HistoryKind::Message {
                    format!(
                        "History | record | {} | {state}",
                        seen_label(
                            history.operator_seen.as_ref(),
                            history.loading
                                || history.error.is_some()
                                || view.connection_unavailable
                        )
                    )
                } else if let Some(count) = history.audience_size {
                    format!("History | {section} | audience {count} | {state}")
                } else {
                    let root = match history.kind {
                        HistoryKind::Decision => "decision",
                        HistoryKind::Message => "message",
                        HistoryKind::Notice => "notice",
                    };
                    format!("History | {section} | {root} #{} | {state}", history.id)
                };
                frame.render_widget(Paragraph::new(heading), regions[0]);
                if history.loading {
                    frame.render_widget(Paragraph::new("Loading history..."), regions[1]);
                } else if let Some(error) = &history.error {
                    frame.render_widget(
                        Paragraph::new(format!("History unavailable: {}. R retries.", safe(error)))
                            .wrap(Wrap { trim: false }),
                        regions[1],
                    );
                } else if history.items.is_empty() {
                    frame.render_widget(Paragraph::new("No records in this section."), regions[1]);
                } else {
                    let width = usize::from(regions[1].width).max(1);
                    let lines = wrap_visible(&content, width);
                    let max = lines.len().saturating_sub(usize::from(regions[1].height));
                    let (old_width, anchor, old_scroll) = history.anchor.get();
                    let moved = history.scroll.get() != old_scroll;
                    let scroll = if old_width != 0 && old_width != width && !moved {
                        lines
                            .iter()
                            .rposition(|(_, start)| *start <= anchor)
                            .unwrap_or(0)
                    } else {
                        history.scroll.get()
                    }
                    .min(max);
                    history.scroll.set(scroll);
                    let next_anchor = if old_width == 0 || moved {
                        lines.get(scroll).map_or(0, |(_, start)| *start)
                    } else {
                        anchor
                    };
                    history.anchor.set((width, next_anchor, scroll));
                    history.max_scroll.set(max);
                    let visible = lines
                        .iter()
                        .skip(scroll)
                        .take(usize::from(regions[1].height))
                        .map(|(line, _)| Line::from(line.as_str()))
                        .collect::<Vec<_>>();
                    frame.render_widget(Paragraph::new(visible), regions[1]);
                }
                let footer = if let Some(status) = view.status.as_deref().filter(|status| {
                    status.starts_with("Workspace ")
                        || status.starts_with("Seen ")
                        || *status == "Opened tmux workspace"
                }) {
                    format!("{} · q", safe(status))
                } else if history.section == 4 {
                    "↑↓ scroll · S seen · 1-3 sections · q".to_owned()
                } else if history.preparing_correction {
                    "Loading original answer…".to_owned()
                } else if let Some(error) = &history.correction_error {
                    format!("{} · C retry · q", safe(error))
                } else if history.kind == HistoryKind::Decision {
                    "↑↓ scroll · 1-4 sections · 5 timeline · V record · C · O workspace · q".into()
                } else if history.kind == HistoryKind::Message {
                    if history.reply_target().is_some() {
                        "r Reply · ↑↓ scroll · 1-4 sections · 5 timeline · q".into()
                    } else {
                        "↑↓ scroll · 1-4 sections · 5 timeline · V record · O workspace · q".into()
                    }
                } else {
                    "↑↓ scroll · 1-3 sections · 5 timeline · V record · q".into()
                };
                frame.render_widget(Paragraph::new(footer), regions[2]);
            },
        )?);
        return Ok(());
    }
    if let Some(group) = &view.group {
        println!("Decision group #{}\r\n", group.id);
        if view.connection_unavailable {
            println!("Unavailable: connection disconnected.");
        } else if group.loading {
            if group.wrap_scan.is_some() {
                println!("Finding last requester; press any key to stop.");
            } else {
                println!("Loading requesters...");
            }
        } else if let Some(error) = &group.error {
            println!("Unavailable: {}\r\nR retries.", safe(error));
        } else if let Some(page) = &group.page {
            let capacity = usize::from(
                terminal::size()
                    .map_or(24, |(_, height)| height)
                    .saturating_sub(9),
            )
            .max(1);
            let start = group.selected.saturating_sub(capacity.saturating_sub(1));
            for (index, member) in page.members.iter().enumerate().skip(start).take(capacity) {
                let state = if member.answer.is_some() {
                    "answered"
                } else {
                    "pending"
                };
                let marker = if index == group.selected { ">" } else { " " };
                println!(
                    "{marker} #{} {} · {state}",
                    member.id,
                    preview(&member.request.agent)
                );
            }
            if let Some(member) = page.members.get(group.selected) {
                if let Some(answer) = &member.answer {
                    let value = answer
                        .get("value")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("(unavailable)");
                    println!("\r\nAnswer: {}", preview(value));
                }
            }
            if page.next_offset.is_some() {
                println!("More requesters available.");
            }
        }
        println!("\r\nj/k select · n/b pages · S seen · Enter history · q returns");
        return render(screen, view, &output);
    }
    if let Some(overview) = view.overview.as_ref().filter(|_| view.search.is_none()) {
        if overview.approval_mode {
            let more = if overview
                .approvals
                .as_ref()
                .is_some_and(|page| page.next_offset.is_some())
            {
                " · more pages"
            } else {
                ""
            };
            println!("Standing approvals{more}\r\n");
            if overview.approval_confirmation.is_some()
                && (view.connection_unavailable
                    || overview.loading
                    || overview.dirty
                    || overview.approval_error.is_some())
            {
                println!("Approval view unavailable or updating; confirmation disabled.");
            }
            if let Some(item) = overview.approval_confirmation.as_ref().or_else(|| {
                if view.connection_unavailable
                    || overview.loading
                    || overview.dirty
                    || overview.approval_error.is_some()
                {
                    None
                } else {
                    overview
                        .approvals
                        .as_ref()
                        .and_then(|page| page.approvals.get(overview.approval_selected))
                }
            }) {
                let escaped = |text: &str| {
                    text.chars()
                        .flat_map(char::escape_debug)
                        .collect::<String>()
                };
                let detail = format!("Approval #{} · {}\nParticipant: {}\nAction class: {}\nReport back: {}\nGranted (Unix): {}\nRevoked (Unix): {}", item.id, if item.revoked_at.is_some() { "revoked" } else { "active" }, escaped(&item.participant), escaped(&item.action_class), escaped(&item.report_back), item.granted_at, item.revoked_at.map_or_else(|| "no".into(), |value| value.to_string()));
                let width = usize::from(screen.size()?.width).max(1);
                let capacity = usize::from(screen.size()?.height.saturating_sub(9)).max(1);
                let lines = detail
                    .lines()
                    .flat_map(|line| wrap_visible(line, width).into_iter().map(|(text, _)| text))
                    .collect::<Vec<_>>();
                overview
                    .approval_max
                    .set(lines.len().saturating_sub(capacity));
                for line in lines
                    .iter()
                    .skip(overview.approval_scroll.min(overview.approval_max.get()))
                    .take(capacity)
                {
                    println!("{}", line);
                }
            } else if view.connection_unavailable {
                println!("Unavailable: live connection disconnected.");
            } else if overview.loading || overview.dirty {
                println!(
                    "{}",
                    if overview.approval_selection_scan.is_some() {
                        "Finding selected approval; P or q returns."
                    } else {
                        "Loading approvals..."
                    }
                );
            } else if let Some(error) = &overview.approval_error {
                println!("Unavailable: {} · R retries", safe(error));
            } else {
                println!("No approvals on this page.");
            }
            if view.busy {
                println!("Action in progress; outcome unconfirmed.");
            }
            if let Some((id, _)) = &view.approval_retry {
                if !view.busy {
                    println!("Unconfirmed revocation #{} · r retries unchanged", id);
                }
            }
            if let Some(status) = &view.status {
                println!("{}", safe(status));
            }
            if overview.approval_confirmation.is_some() {
                println!("\r\nRevoke this approval? Enter confirms · Esc cancels · PgUp/Dn scroll");
            } else {
                println!(
                    "\r\nj/k select · PgUp/Dn detail · n/b pages · g grant · r revoke · R refresh · P/q back"
                );
            }
            return render(screen, view, &output);
        }
        if overview.build_mode {
            let client = crate::build_info::current();
            println!("Build identities\r\n");
            let service = if view.connection_unavailable {
                None
            } else {
                overview.service_build.as_ref()
            };
            println!("{}", build_identity_text(&client, service));
            println!("\r\nb returns to overview; q returns to queue.");
            return render(screen, view, &output);
        }
        if overview.waiting_mode && overview.sources_mode {
            println!("Source activity · retained records\r\n");
            if view.connection_unavailable {
                println!("Unavailable: live connection disconnected.");
            } else if overview.loading || overview.dirty {
                println!(
                    "{}",
                    if overview.waiting_selection_scan.is_some() {
                        "Finding selected source; z returns."
                    } else {
                        "Loading sources..."
                    }
                );
            } else if let Some(error) = &overview.waiting_error {
                println!("Unavailable: {}\r\nR retries.", safe(error));
            } else if let Some(page) = &overview.sources {
                if let Some(item) = page.sources.get(overview.waiting_selected) {
                    println!(
                        "Source {} of {} on page",
                        overview.waiting_selected + 1,
                        page.sources.len()
                    );
                    let feedback = item.feedback.as_ref().map_or_else(
                        || "None recorded".to_owned(),
                        |f| {
                            format!(
                                "{}\nNote: {}",
                                if f.unhelpful {
                                    "Unhelpful (operator reported)"
                                } else {
                                    "Cleared (operator reported)"
                                },
                                safe_multiline(&f.note)
                            )
                        },
                    );
                    let recent = item.recent_24h.map_or_else(
                        || "Unavailable on this service".to_owned(),
                        |value| value.to_string(),
                    );
                    let unknown = item.unknown_time.map_or_else(
                        || "Unavailable on this service".to_owned(),
                        |value| value.to_string(),
                    );
                    let detail = format!("Source: {}\nMessages: {}\nDecisions: {}\nNotices: {}\nLast 24 hours: {}\nTime unknown or in future: {}\n\nFeedback: {}\n\nCounts are not quality judgments.", safe(&item.source), item.messages, item.decisions, item.notices, recent, unknown, feedback);
                    let width = usize::from(screen.size()?.width).max(1);
                    let capacity = usize::from(screen.size()?.height.saturating_sub(6)).max(1);
                    let lines = detail
                        .lines()
                        .flat_map(|line| {
                            wrap_visible(line, width).into_iter().map(|(text, _)| text)
                        })
                        .collect::<Vec<_>>();
                    overview
                        .waiting_wheel_max
                        .set(lines.len().saturating_sub(capacity));
                    let scroll = overview
                        .waiting_scroll
                        .min(overview.waiting_wheel_max.get());
                    for line in lines.iter().skip(scroll).take(capacity) {
                        println!("{}", line);
                    }
                } else {
                    println!("No sources on this page.");
                }
                if page.next_offset.is_some() {
                    println!("More sources available.");
                }
            }
            println!("\r\nj/k select · PgUp/Dn detail · n/b pages · Enter records · f mark · x clear · z returns · q closes");
            return render(screen, view, &output);
        }
        if overview.waiting_mode {
            println!("Awaiting responses\r\n");
            if let Some(status) = view.status.as_deref().filter(|status| {
                status.starts_with("Workspace ") || *status == "Opened tmux workspace"
            }) {
                println!("{}", safe(status));
            }
            if view.connection_unavailable {
                println!("Unavailable: live connection disconnected.");
            } else if overview.loading || overview.dirty {
                println!(
                    "{}",
                    if overview.waiting_selection_scan.is_some() {
                        "Finding selected message; w returns."
                    } else {
                        "Loading messages..."
                    }
                );
            } else if let Some(error) = &overview.waiting_error {
                println!("Unavailable: {}\r\nR retries.", safe(error));
            } else if let Some(page) = &overview.waiting {
                if let Some(item) = page.messages.get(overview.waiting_selected) {
                    let target = match &item.message.target {
                        Target::Participant { name } => safe(name),
                        Target::Group => "unknown".to_owned(),
                    };
                    println!(
                        "Message #{} · {} of {} on page",
                        item.id,
                        overview.waiting_selected + 1,
                        page.messages.len()
                    );
                    println!("No response recorded; delivery status unknown.");
                    let detail = format!(
                        "From: {}\nTo: {}\nChannel: {}\n\nMessage:\n{}\n\nContext:\n{}",
                        safe(&item.message.sender),
                        target,
                        safe(&item.message.channel),
                        safe_multiline(&item.message.body),
                        item.message
                            .context
                            .as_deref()
                            .map(safe_multiline)
                            .unwrap_or_else(|| "(none)".into())
                    );
                    let width = usize::from(screen.size()?.width).max(1);
                    let capacity = usize::from(screen.size()?.height.saturating_sub(7)).max(1);
                    let lines = detail
                        .lines()
                        .flat_map(|line| {
                            wrap_visible(line, width).into_iter().map(|(text, _)| text)
                        })
                        .collect::<Vec<_>>();
                    overview
                        .waiting_wheel_max
                        .set(lines.len().saturating_sub(capacity));
                    let scroll = overview
                        .waiting_scroll
                        .min(overview.waiting_wheel_max.get());
                    for line in lines.iter().skip(scroll).take(capacity) {
                        println!("{}", line);
                    }
                } else {
                    println!("No messages awaiting a response on this page.");
                }
                if page.next_offset.is_some() {
                    println!("More messages available.");
                }
            }
            println!(
                "\r\nj/k select · PgUp/Dn detail · n/b pages · H history · O workspace · w returns · q closes"
            );
            return render(screen, view, &output);
        }
        if overview.shared_mode {
            return display_shared_work(screen, view, current_unix_time());
        }
        if overview.agent_mode {
            println!("Agent status\r\n");
            if view.connection_unavailable {
                println!("Unavailable: live connection disconnected.");
            } else if overview.loading || overview.dirty {
                println!(
                    "{}",
                    if overview.agent_selection_scan.is_some() {
                        "Finding selected agent; a returns."
                    } else {
                        "Loading agent status..."
                    }
                );
            } else if let Some(error) = &overview.agent_error {
                println!("Unavailable: {}\r\nR retries.", safe(error));
            } else if let Some(page) = &overview.agents {
                if page.agents.is_empty() {
                    println!("No known agents on this page.");
                }
                let capacity = usize::from(
                    terminal::size()
                        .map(|(_, h)| h)
                        .unwrap_or(24)
                        .saturating_sub(8),
                )
                .max(1);
                let width = usize::from(terminal::size().map(|(w, _)| w).unwrap_or(80));
                for line in agent_status_lines(page, width)
                    .iter()
                    .skip(overview.agent_scroll)
                    .take(capacity)
                {
                    println!("{}", line);
                }
                if page.next_offset.is_some() {
                    println!("More agents available.");
                }
            }
            println!("\r\nj/k scroll · n/b pages · a returns · q closes.");
            return render(screen, view, &output);
        }
        if overview.project_mode {
            println!(
                "In-flight projects{}\r\n",
                if overview.project_review_required {
                    " · Review · Enter"
                } else {
                    ""
                }
            );
            if view.connection_unavailable {
                println!("Unavailable: live connection disconnected.");
            } else if overview.loading || overview.dirty {
                println!("Loading projects...");
            } else if let Some(error) = &overview.error {
                println!("Unavailable: {}\r\nR retries.", safe(error));
            } else if let Some(projects) = &overview.projects {
                let active: Vec<&ProjectRecord> = projects
                    .iter()
                    .filter(|project| project.status != "completed")
                    .collect();
                if active.is_empty() {
                    println!("No in-flight projects.");
                } else {
                    println!("Priority  Project / status / freshness");
                    let capacity = usize::from(
                        terminal::size()
                            .map(|(_, rows)| rows)
                            .unwrap_or(24)
                            .saturating_sub(13)
                            / 2,
                    )
                    .max(1);
                    for (index, project) in active
                        .iter()
                        .skip(overview.project_scroll)
                        .take(capacity)
                        .enumerate()
                    {
                        let absolute = overview.project_scroll + index;
                        let freshness = match work_freshness(
                            project.reported_at,
                            current_unix_time(),
                            view.stale_after,
                        ) {
                            WorkFreshness::Fresh => "fresh",
                            WorkFreshness::Stale => "stale",
                            WorkFreshness::Unknown => "unknown",
                        };
                        println!(
                            "{}",
                            project_row(
                                project,
                                absolute == overview.project_selected,
                                freshness,
                                usize::from(screen.size()?.width)
                            )
                        );
                        println!(
                            "{}",
                            project_description_row(
                                &project.description,
                                usize::from(screen.size()?.width)
                            )
                        );
                    }
                    if let Some(project) = active.get(overview.project_selected) {
                        println!("");
                        let width = usize::from(terminal::size().map(|(w, _)| w).unwrap_or(80));
                        for line in project_detail_lines(project, width)
                            .iter()
                            .skip(overview.project_detail_scroll)
                            .take(capacity)
                        {
                            println!("{}", line);
                        }
                    }
                }
            } else {
                println!("Loading projects...");
            }
            if let Some(objective) = overview.objective.as_ref().filter(|_| {
                !view.connection_unavailable
                    && !overview.loading
                    && !overview.dirty
                    && overview.error.is_none()
            }) {
                println!(
                    "Objective: {} (related decisions +1, unless overridden)",
                    objective
                        .project_id
                        .as_deref()
                        .map(safe)
                        .unwrap_or_else(|| "none".into())
                );
                println!("o sets/clears selected objective");
            }
            if view.busy {
                println!("Action in progress");
            } else if let Some(status) = &view.status {
                println!("{}", safe(status));
            }
            println!("\r\nj/k select · PgUp/PgDn details · H decision · p returns · q closes.");
            return render(screen, view, &output);
        }
        println!("Overview\r\n");
        println!("p Projects: managed work with status and priority");
        println!("s Shared work: claimable queue items");
        println!("i Independent work: reports outside projects and the queue");
        println!("w Awaiting responses: reply-expecting messages without a recorded response");
        println!("z Sources: retained activity counts and operator feedback");
        println!("P Standing approvals: inspect and revoke\r\n");
        if view.connection_unavailable {
            println!("Unavailable: live connection disconnected.");
        } else if overview.loading || overview.dirty {
            println!("Loading current counts...");
        } else if let Some(error) = &overview.counts_error {
            println!("Unavailable: {}\r\nR retries.", safe(error));
        } else if let Some(counts) = &overview.counts {
            println!("Pending decisions: {}", counts.decisions);

            println!("\r\nMessages include previously read items.");
        } else {
            println!("Loading current counts...");
        }
        println!("\r\np projects · s shared · i independent · w waiting · z sources · P approvals · a agents · b builds · q returns.");
        return render(screen, view, &output);
    }
    if let Some(search) = &view.search {
        view.rendered = Some(draw_with_selection(
            screen,
            view.mouse_selection.clone(),
            |frame| {
                let area = frame.area();
                let regions = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([
                        Constraint::Length(2),
                        Constraint::Min(1),
                        Constraint::Length(2),
                    ])
                    .split(area);
                let prefix = if search.operator_review && search.review_attention_only {
                    "Inspection states (unseen/changed): "
                } else if search.operator_review {
                    "Inspection states: "
                } else if search.source_exact.is_some() {
                    "Source records: "
                } else {
                    "Search records: "
                };
                let (visible, column, highlighted) = if search.editing {
                    draft_preview(
                        &search.query,
                        search.cursor,
                        search.selection_anchor,
                        area.width.saturating_sub(prefix.len() as u16),
                    )
                } else {
                    (safe(&search.query), 0, None)
                };
                let title = format!("{prefix}{visible}");
                frame.render_widget(Paragraph::new(title).wrap(Wrap { trim: false }), regions[0]);
                if search.editing && !search.loading {
                    if let Some((lo, hi)) = highlighted {
                        if prefix.len() + hi <= usize::from(area.width) && lo < hi {
                            frame.buffer_mut().set_style(
                                Rect::new(
                                    area.x + (prefix.len() + lo) as u16,
                                    area.y,
                                    (hi - lo) as u16,
                                    1,
                                ),
                                Style::default().add_modifier(Modifier::REVERSED),
                            );
                        }
                    }
                    if prefix.len() + column < usize::from(area.width) {
                        frame
                            .set_cursor_position((area.x + (prefix.len() + column) as u16, area.y));
                    }
                }
                if search.editing {
                    frame.render_widget(
                        Paragraph::new("Enter searches decisions, messages and notices."),
                        regions[1],
                    );
                } else if search.loading {
                    let message = if search.wrap_scan.is_some() {
                        "Finding last result; press any key to stop."
                    } else {
                        "Searching..."
                    };
                    frame.render_widget(Paragraph::new(message), regions[1]);
                } else if let Some(error) = &search.error {
                    frame.render_widget(
                        Paragraph::new(format!("Search unavailable: {}. R retries.", safe(error)))
                            .wrap(Wrap { trim: false }),
                        regions[1],
                    );
                } else if let Some(page) = &search.page {
                    if page.items.is_empty() {
                        frame.render_widget(
                            Paragraph::new("No matching records on this page."),
                            regions[1],
                        );
                    } else {
                        let height = usize::from(regions[1].height).max(1);
                        let start = search.selected.saturating_add(1).saturating_sub(height);
                        let rows = page
                            .items
                            .iter()
                            .enumerate()
                            .skip(start)
                            .take(height)
                            .map(|(index, item)| {
                                let selected = index == search.selected;
                                let label = match item.kind {
                                    HistoryKind::Decision => "Decision",
                                    HistoryKind::Message => "Message",
                                    HistoryKind::Notice => "Notice",
                                };
                                let line = format!(
                                    "{} {}{label} {}: {}{}",
                                    if selected { ">" } else { " " },
                                    if search.operator_review {
                                        format!("{} · ", safe(&item.context))
                                    } else {
                                        String::new()
                                    },
                                    safe(&item.sender),
                                    safe(&item.body),
                                    if search.operator_review {
                                        String::new()
                                    } else {
                                        format!(" {}", safe(&item.context))
                                    }
                                );
                                Line::from(Span::styled(
                                    line,
                                    if selected {
                                        Style::default()
                                            .fg(
                                                if std::env::var_os("NO_COLOR").is_none()
                                                    && std::env::var("TERM").ok().as_deref()
                                                        != Some("dumb")
                                                {
                                                    Color::Cyan
                                                } else {
                                                    Color::Reset
                                                },
                                            )
                                            .add_modifier(Modifier::BOLD)
                                    } else {
                                        Style::default()
                                    },
                                ))
                            })
                            .collect::<Vec<_>>();
                        frame.render_widget(Paragraph::new(rows), regions[1]);
                    }
                }
                frame.render_widget(
                    Paragraph::new(if search.editing {
                        "Enter search · Esc cancel"
                    } else if search.operator_review {
                        "↑↓ select · Enter open · n/p pages\nu unseen/changed · Esc close"
                    } else {
                        "↑↓ select · Enter open · n/p pages\ne edit · Esc close"
                    }),
                    regions[2],
                );
            },
        )?);
        return Ok(());
    }
    if view.inbox_view || view.notice_view || (view.detail_page.is_none() && !view.priority_edit) {
        return display_queue(screen, view);
    }
    if view.inbox_view {
        if let Some(status) = &view.status {
            println!("{}\r", safe(status));
        }
        if !view.inbox_loaded {
            println!("Loading operator inbox. i or q returns.");
        } else if let Some(item) = view.inbox.get(view.inbox_current) {
            let pages = inbox_pages(item);
            let page = view.inbox_page.min(pages.len().saturating_sub(1));
            let reply_hint = if item.message.expects_reply {
                format!("{} reply; ", view.keybindings.label("inbox_reply"))
            } else {
                String::new()
            };
            let position = view
                .inbox_offset
                .saturating_add(view.inbox_current)
                .saturating_add(1);
            let total = if view.inbox_next.is_some() {
                "?".into()
            } else {
                view.inbox_offset
                    .saturating_add(view.inbox.len())
                    .to_string()
            };
            println!(
                "Operator inbox {}/{} | message {} | page {}/{}\r\n{}\r\n\r\n{}? help; q returns.",
                position,
                total,
                item.id,
                page + 1,
                pages.len(),
                pages.get(page).map(String::as_str).unwrap_or(""),
                reply_hint
            );
        } else {
            println!("Operator inbox: no messages. ? help; q returns.");
        }
        return render(screen, view, &output);
    }
    if view.notice_view {
        if let Some(status) = &view.status {
            println!("{}\r", safe(status));
        }
        if !view.notice_loaded {
            println!("Loading delivery failures. E or q returns.");
        } else if let Some(notice) = view.notices.get(view.notice_current) {
            let pages = notice_pages(notice);
            let page = view.notice_page.min(pages.len().saturating_sub(1));
            let position = view
                .notice_offset
                .saturating_add(view.notice_current)
                .saturating_add(1);
            let total = if view.notice_next.is_some() {
                "?".into()
            } else {
                view.notice_offset
                    .saturating_add(view.notices.len())
                    .to_string()
            };
            println!("Delivery failure {}/{} | report {} | page {}/{}\r\n\r\n{}\r\n\r\nj/k pages; {} dismiss; ? help; q returns.", position, total, notice.id, page + 1, pages.len(), pages.get(page).map(String::as_str).unwrap_or(""), view.keybindings.label("dismiss"));
        } else {
            println!("No reported delivery failures. ? help; q returns.");
        }
        return render(screen, view, &output);
    }
    if let Some(status) = &view.status {
        println!("{}\r", safe(status));
    }
    if view.draft_request_missing {
        println!(
            "Request not on this queue page; draft retained. Check state before submitting.\r"
        );
    }
    if !view.request_loaded {
        println!("Loading requests. P projects; ? help; q quits.\r");
        return render(screen, view, &output);
    }
    if let Some(pending) = view.current() {
        let request = &pending.request;
        if let Some(page) = view.detail_page {
            let pages = detail_pages(request, view.detail_option);
            let page = page.min(pages.len().saturating_sub(1));
            println!(
                "Decision details, page {}/{}\r\n\r\n{}\r\n\r\nj/k pages; c, q or Esc returns.",
                page + 1,
                pages.len(),
                pages.get(page).map(String::as_str).unwrap_or("")
            );
            return render(screen, view, &output);
        }
        println!(
            "{} queue: {}/{}{} | importance {}{}\r\n{}\r\n{}\r",
            "Decisions",
            view.request_offset + view.current + 1,
            view.request_offset + view.requests.len(),
            if view.request_next.is_some() { "+" } else { "" },
            pending.importance,
            pending
                .project_id
                .as_deref()
                .map(|id| format!(" | project {id}"))
                .unwrap_or_default(),
            preview(&format!("Request {} from {}", pending.id, request.agent)),
            preview(&request.question)
        );
        if let Some(explanation) = &request.explanation {
            println!("{}\r", preview(&format!("Explanation: {explanation}")));
        }
        if request.recommendation.is_some() {
            println!(
                "{}\r",
                preview(&format!(
                    "Recommendation reason: {}",
                    request.reason.as_deref().unwrap_or("")
                ))
            );
        }
        let choices = view.choices();
        // Leave space for the queue header, explanation and help. Follow the
        // selection so a long list cannot scroll the selected choice away.
        let height = terminal::size().map(|(_, rows)| rows).unwrap_or(24);
        let height = if height == 0 { 24 } else { height };
        let capacity = usize::from(height).saturating_sub(10).max(1);
        let total = choices.len() + 1; // Custom answer is the last choice.
        let selected = view.selected.unwrap_or(0).min(total - 1);
        let start = selected.saturating_sub(capacity - 1);
        let end = start.saturating_add(capacity).min(total);
        for position in start..end {
            let selected_mark = if view.selected == Some(position) {
                ">"
            } else {
                " "
            };
            if let Some(index) = choices.get(position) {
                if let Some(option) = request.options.get(*index) {
                    let recommendation = if request.recommendation == Some(*index) {
                        "[recommended] "
                    } else {
                        ""
                    };
                    let line = format!(
                        "{} {}. {}{}",
                        selected_mark,
                        position + 1,
                        recommendation,
                        option
                    );
                    println!("{}\r", preview(&line));
                }
            } else {
                println!("{} {}. Custom answer\r", selected_mark, position + 1);
            }
        }
        if total > capacity {
            println!("Choices {}-{} of {}\r", start + 1, end, total);
        }
        if view.priority_edit {
            println!("\r\nSet importance 0-5; Esc cancels.");
        } else if view.editing {
            println!(
                "\r\nCustom answer: {}\r\nCtrl-R reviews; Ctrl-N newline; Enter submits; Esc cancels.",
                preview_tail(&view.custom)
            );
        } else {
            println!(
                "\r\nEnter confirms answer to {}; {} defers; p importance; ? help.",
                pending.id,
                view.keybindings.label("defer")
            );
        }
    } else {
        println!("No pending requests. P projects; ? help; q quits.");
    }
    render(screen, view, &output)
}

// Keep source character offsets for scroll anchors, styles, and the editor.
fn wrap_visible(text: &str, width: usize) -> Vec<(String, usize)> {
    wrap_detail(text, width, 0)
}

// Prefer breaking before a word in read-only prose. A long token still
// breaks at grapheme boundaries. The editable tail keeps cell-based wrapping.
fn wrap_detail(text: &str, width: usize, word_wrap_before: usize) -> Vec<(String, usize)> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut used = 0;
    let mut start = 0;
    let mut offset = 0;
    let mut boundary = None;
    let mut seen_word = false;
    let mut after_space = false;
    for grapheme in text.graphemes(true) {
        if grapheme == "\n" {
            lines.push((std::mem::take(&mut line), start));
            used = 0;
            offset += 1;
            start = offset;
            boundary = None;
            seen_word = false;
            after_space = false;
            continue;
        }
        let space = grapheme.chars().all(char::is_whitespace);
        if offset < word_wrap_before && !space && seen_word && after_space {
            boundary = Some((line.len(), used, offset));
        }
        let cells = UnicodeWidthStr::width(grapheme);
        if used + cells > width {
            if let Some((byte, prefix_width, next_start)) = boundary.take() {
                let rest = line.split_off(byte);
                lines.push((std::mem::replace(&mut line, rest), start));
                used -= prefix_width;
                start = next_start;
            }
            if used + cells > width && !line.is_empty() {
                lines.push((std::mem::take(&mut line), start));
                used = 0;
                start = offset;
            }
        }
        line.push_str(grapheme);
        used += cells;
        offset += grapheme.chars().count();
        seen_word |= !space;
        after_space = space;
    }
    lines.push((line, start));
    lines
}

fn is_selected_option_line(start: usize, selected_range: Option<(usize, usize)>) -> bool {
    selected_range
        .is_some_and(|(option_start, option_end)| start >= option_start && start < option_end)
}

fn append_property(text: &mut String, labels: &mut Vec<(usize, usize)>, label: &str, value: &str) {
    let padding = 11usize.saturating_sub(label.chars().count());
    text.push_str(&" ".repeat(padding));
    let start = text.chars().count();
    text.push_str(label);
    labels.push((start, start + label.chars().count()));
    text.push(' ');
    text.push_str(value);
    text.push('\n');
}

fn append_decision_section(
    text: &mut String,
    labels: &mut Vec<(usize, usize)>,
    label: &str,
    value: &str,
) {
    // Keep the source layout stable across pane resizes so scroll offsets
    // still identify the same text.
    const INLINE_SECTION_WIDTH: usize = 48;
    let block = value.contains('\n')
        || label.len() + 1 + UnicodeWidthStr::width(value) > INLINE_SECTION_WIDTH;
    if block && !text.ends_with("\n\n") {
        text.push('\n');
    }
    let start = text.chars().count();
    text.push_str(label);
    labels.push((start, start + label.len()));
    text.push(if block { '\n' } else { ' ' });
    text.push_str(value);
    text.push('\n');
    if block {
        text.push('\n');
    }
}

// Queue contents remain bounded to the current backend page. Page transitions
// still fetch asynchronously; the list never claims an exact total if more exist.
fn display_queue<B: Backend>(screen: &mut Terminal<B>, view: &mut View) -> Result<()> {
    display_queue_at(screen, view, current_unix_time())
}

fn display_queue_at<B: Backend>(
    screen: &mut Terminal<B>,
    view: &mut View,
    now: Option<i64>,
) -> Result<()> {
    let size = screen.size()?;
    view.projects_pane.area.set(None);
    let preview_width =
        queue_detail_content_area(Rect::new(0, 0, size.width, size.height), 2).width;
    let resurfacing_policy = match (view.connection_unavailable, view.resurfacing_policy) {
        (false, Some((Some(interval), maximum, unknown))) => format!("Policy: every {interval}s, importance ≤ {maximum}; {unknown} unknown/future time(s).\n"),
        (false, Some((None, _, _))) => "Policy: disabled. Configure with the CLI.\n".to_owned(),
        _ => "Policy: unavailable.\n".to_owned(),
    };
    let mut selected_option_range = None;
    let mut custom_cursor_offset = None;
    let mut decision_editor_start = usize::MAX;
    let mut custom_selection_ranges = Vec::new();
    let mut property_labels = Vec::new();
    let (title, list_title, detail_title, rows, selected, more, loaded, detail) = if view.inbox_view
    {
        let rows = view
            .inbox
            .iter()
            .map(|item| {
                format!(
                    "[{}] #{} {}",
                    seen_label(
                        item.operator_seen.as_ref(),
                        view.connection_unavailable || view.poll_error.is_some()
                    ),
                    item.id,
                    safe(&item.message.sender)
                )
            })
            .collect::<Vec<_>>();
        let item = view.inbox.get(view.inbox_current);
        let detail = item
            .map(|item| {
                let reply = if view.suspended_instruction.is_none() && item.message.expects_reply
                    && matches!(&item.message.target, Target::Participant { name } if name == "operator") { format!("{} reply · ", view.keybindings.label("inbox_reply")) } else { String::new() };
                format!(
                    "From: {}\nWork: {}\nMessage: {}\nActivity: {}\nRecipient state: {}\n\n{} read · {} handled · {} handle with reply · {} workspace · {reply}{} history",
                    safe(&item.message.sender),
                    safe(item.message.context.as_deref().unwrap_or("(none supplied)")),
                    safe(&item.message.body),
                    safe(
                        item.message
                            .activity
                            .as_deref()
                            .unwrap_or("(none supplied)")
                    ),
                    if view.connection_unavailable || view.poll_error.is_some() { "unknown" } else { match item.recipient_state { Some(crate::protocol::RecipientState::Unread) => "no state recorded", Some(crate::protocol::RecipientState::Read) => "read", Some(crate::protocol::RecipientState::Handled) => "handled", None => "unknown" } },
                    view.keybindings.label("inbox_read"),
                    view.keybindings.label("inbox_handle"),
                    view.keybindings.label("inbox_handle_reply"),
                    view.keybindings.label("workspace"),
                    view.keybindings.label("history")
                )
            })
            .unwrap_or_else(|| "No messages".into());
        (
            if view.inbox_pending {
                "Operator inbox · unhandled"
            } else {
                "Operator inbox"
            },
            "Messages",
            item.map(|i| format!("Message #{}", i.id))
                .unwrap_or_else(|| "Message".into()),
            rows,
            view.inbox_current,
            view.inbox_next.is_some(),
            view.inbox_loaded,
            detail,
        )
    } else if view.notice_view {
        let rows = view
            .notices
            .iter()
            .map(|item| {
                format!(
                    "#{} [priority {}] {}",
                    item.id,
                    item.notice
                        .priority
                        .map_or_else(|| "unspecified".into(), |value| value.to_string()),
                    safe(&item.notice.work)
                )
            })
            .collect::<Vec<_>>();
        let item = view.notices.get(view.notice_current);
        let detail = item
            .map(|item| {
                let (received, age) = receipt_labels(item.received_at, now);
                let priority = item
                    .notice
                    .priority
                    .map_or_else(|| "unspecified".into(), |value| value.to_string());
                let mut text = String::new();
                for (label, value) in [
                    ("From:", safe(&item.notice.agent)),
                    ("Work:", safe(&item.notice.work)),
                    ("Result:", safe(&item.notice.result)),
                    ("Priority:", priority),
                    (
                        "Activity:",
                        safe(item.notice.activity.as_deref().unwrap_or("(none supplied)")),
                    ),
                    ("Received:", received),
                    ("Age:", age),
                ] {
                    append_property(&mut text, &mut property_labels, label, &value);
                }
                text.push_str(&format!(
                    "\n{} dismiss notice #{}",
                    view.keybindings.label("dismiss"),
                    item.id
                ));
                text
            })
            .unwrap_or_else(|| "No reported delivery failures".into());
        (
            "Delivery failures",
            "Reports",
            item.map(|i| format!("Failure report #{}", i.id))
                .unwrap_or_else(|| "Failure report".into()),
            rows,
            view.notice_current,
            view.notice_next.is_some(),
            view.notice_loaded,
            detail,
        )
    } else {
        let rows = view
            .requests
            .iter()
            .map(|item| {
                format!(
                    "[{}] {}{}",
                    receipt_labels(item.received_at, now).1,
                    safe(&item.request.question),
                    item.total_count
                        .filter(|count| *count > 1)
                        .map_or_else(String::new, |_| " · group".into())
                )
            })
            .collect::<Vec<_>>();
        let item = view.current();
        let detail = item
            .map(|item| {
                let r = &item.request;
                let (received, age) = receipt_labels(item.received_at, now);
                let mut text = String::new();
                if let Some(total) = item.total_count.filter(|count| *count > 1) {
                    let due = item
                        .due_count
                        .map_or_else(String::new, |count| format!("{count} due · "));
                    let action = if view.resurfacing {
                        "Actions apply"
                    } else {
                        "Answer applies"
                    };
                    text.push_str(&format!(
                        "{due}{} pending of {total} · G inspect originals\n{action} to #{} only\n",
                        item.pending_count
                            .map_or_else(|| "?".into(), |count| count.to_string()),
                        item.id
                    ));
                }
                if view.resurfacing {
                    text = format!("{resurfacing_policy}a acknowledges · A retries\n{text}");
                }
                for (label, value) in [
                    (
                        "From:",
                        format!("{} (request #{})", safe(&r.agent), item.id),
                    ),
                    ("Question:", safe_multiline(&r.question)),
                    ("Importance:", item.importance.to_string()),
                    ("Received:", received),
                    ("Age:", age),
                ] {
                    append_property(&mut text, &mut property_labels, label, &value);
                }
                if let Some(project_id) = &item.project_id {
                    append_property(
                        &mut text,
                        &mut property_labels,
                        "Project:",
                        &safe(project_id),
                    );
                    append_property(
                        &mut text,
                        &mut property_labels,
                        "Project description:",
                        &item
                            .project_description
                            .as_deref()
                            .map_or_else(|| "unavailable".to_owned(), safe_multiline),
                    );
                }
                if let Some(explanation) = &r.explanation {
                    append_decision_section(
                        &mut text,
                        &mut property_labels,
                        "Explanation:",
                        &safe_multiline(explanation),
                    );
                }
                if let Some(context) = &r.context {
                    append_decision_section(
                        &mut text,
                        &mut property_labels,
                        "Context:",
                        &safe_multiline(context),
                    );
                }
                if let Some(detail) = &r.action_detail {
                    append_decision_section(
                        &mut text,
                        &mut property_labels,
                        "Action details (escaped):",
                        &detail.escape_debug().to_string(),
                    );
                }
                if let Some(reason) = &r.reason {
                    let label = if r.recommendation.is_some() {
                        "Recommendation reason:"
                    } else {
                        "Agent reason/context:"
                    };
                    append_decision_section(
                        &mut text,
                        &mut property_labels,
                        label,
                        &safe_multiline(reason),
                    );
                }
                text.push_str("Answers:\n");
                for (position, index) in view.choices().iter().enumerate() {
                    let option = r.options.get(*index).map(String::as_str).unwrap_or("");
                    let mark = if view.selected == Some(position) {
                        ">"
                    } else {
                        " "
                    };
                    let option_start = text.chars().count();
                    let recommendation = if r.recommendation == Some(*index) {
                        "[recommended] "
                    } else {
                        ""
                    };
                    text.push_str(&format!(
                        "{mark} {}. {recommendation}{}\n",
                        position + 1,
                        safe_multiline(option)
                    ));
                    if view.selected == Some(position) {
                        selected_option_range = Some((option_start, text.chars().count() - 1));
                    }
                }
                let mark = if view.selected == Some(view.choices().len()) {
                    ">"
                } else {
                    " "
                };
                let custom_start = text.chars().count();
                text.push_str(&format!(
                    "{mark} {}. Custom answer",
                    view.choices().len() + 1
                ));
                if view.editing {
                    decision_editor_start = custom_start;
                    text.push_str(": ");
                    let (preview, offset, selected) = preview_at_cursor(
                        &view.custom,
                        view.custom_cursor,
                        view.custom_selection_anchor,
                        preview_width,
                    );
                    let base = text.chars().count();
                    custom_cursor_offset = Some(base + offset);
                    custom_selection_ranges
                        .extend(selected.into_iter().map(|(lo, hi)| (base + lo, base + hi)));
                    text.push_str(&preview);
                }
                if view.selected == Some(view.choices().len()) {
                    selected_option_range = Some((custom_start, text.chars().count()));
                }
                text
            })
            .unwrap_or_else(|| {
                if view.resurfacing {
                    format!(
                        "{resurfacing_policy}No due decisions. {} returns to decisions.",
                        view.keybindings.label("resurfacing")
                    )
                } else {
                    "No decisions".into()
                }
            });
        (
            if view.resurfacing {
                "Resurfacing"
            } else {
                "Decisions"
            },
            if view.resurfacing {
                "Due decisions"
            } else {
                "Decisions"
            },
            item.map(|item| {
                if let Some(total) = item.total_count.filter(|count| *count > 1) {
                    let pending = item
                        .pending_count
                        .map_or_else(|| "?".into(), |count| count.to_string());
                    if let Some(due) = item.due_count {
                        format!("Decision #{} · {due} due/{pending} pending", item.id)
                    } else {
                        format!("Decision #{} · {pending} pending/{total} total", item.id)
                    }
                } else {
                    format!("Decision #{}", item.id)
                }
            })
            .unwrap_or_else(|| "Decision".into()),
            rows,
            view.current,
            view.request_next.is_some(),
            view.request_loaded,
            detail,
        )
    };
    let (rows, detail_title, detail) = if loaded {
        (rows, detail_title, detail)
    } else {
        property_labels.clear();
        (Vec::new(), list_title.to_string(), "Loading...".to_string())
    };
    let mut action_status = if view.filter_edit {
        Some("Filter decisions: 0–5 maximum · a all · Esc cancels".to_string())
    } else if view.busy {
        Some("Action in progress; outcome unconfirmed".to_string())
    } else if let Some(status) = &view.status {
        Some(
            if view.suspended_instruction.is_some() || view.suspended_answer.is_some() {
                format!("{status} · draft held")
            } else {
                status.clone()
            },
        )
    } else if view.suspended_instruction.is_some() {
        Some(format!(
            "Instruction draft suspended; {} resumes",
            view.keybindings.label("compose")
        ))
    } else if view.suspended_answer.is_some() {
        Some("Answer draft suspended; Ctrl-O resumes".to_string())
    } else {
        None
    };
    if view.draft_request_missing {
        let warning =
            "Request not on this queue page; draft retained. Check state before submitting.";
        if let Some(status) = &mut action_status {
            status.push('\n');
            status.push_str(warning);
        } else {
            action_status = Some(warning.to_string());
        }
    }
    if terminal::size().is_ok_and(|(width, _)| width < 60) {
        if let Some(status) = &mut action_status {
            if (status.contains(" sent · audience ")
                || status.starts_with("Message handled and reply sent"))
                && status.contains(" · listener presence unknown")
            {
                *status = status.replace(
                    " · listener presence unknown",
                    "\nListener presence: unknown",
                );
            } else if status.contains(" sent · audience ")
                && status.contains(" · audience listener labels:")
            {
                *status = status.replace(
                    " · audience listener labels:",
                    "\nAudience listener labels:",
                );
            } else if (status.contains(" sent · audience ")
                || status.starts_with("Message handled and reply sent"))
                && status.contains(" · listener connection observed")
            {
                *status = status.replace(
                    " · listener connection observed",
                    "\nListener connection: observed",
                );
            }
        }
    }
    let refresh_status = if view.connection_unavailable {
        Some("Live updates disconnected; reconnecting")
    } else if terminal::size().is_ok_and(|(w, _)| w < 60) {
        view.poll_summary.as_deref()
    } else {
        view.poll_error.as_deref()
    };
    let use_color = std::env::var_os("NO_COLOR").is_none()
        && std::env::var("TERM").ok().as_deref() != Some("dumb");
    let accent = if use_color { Color::Cyan } else { Color::Reset };
    let footer_height: u16 = if refresh_status.is_some() && action_status.is_some() {
        3
    } else {
        2
    };
    let footer_height = footer_height
        + action_status.as_ref().map_or(0, |status| {
            status.lines().count().saturating_sub(1).min(2) as u16
        });
    let selection_area =
        queue_detail_content_area(Rect::new(0, 0, size.width, size.height), footer_height);
    view.rendered = Some(draw_with_selection_area(
        screen,
        view.mouse_selection.clone(),
        selection_area,
        |frame| {
            let area = frame.area();
            if area.width < 40 || area.height < 12 {
                frame.render_widget(Paragraph::new("Resize terminal to at least 40 x 12"), area);
                return;
            }
            let sections = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(1),
                    Constraint::Min(1),
                    Constraint::Length(footer_height),
                ])
                .split(area);
            let filter = if !view.inbox_view && !view.notice_view && !view.resurfacing {
                view.request_filter
                    .map(|value| format!(" ≤{value}"))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let heading = if !view.inbox_view && !view.notice_view {
                format!("Aviary {title}{filter} | P Projects | ? help")
            } else {
                format!("Aviary {title}{filter} | ? help")
            };
            frame.render_widget(
                Paragraph::new(heading)
                    .style(Style::default().fg(accent).add_modifier(Modifier::BOLD)),
                sections[0],
            );
            let mut decision_area = sections[1];
            if !view.inbox_view
                && !view.notice_view
                && !view.editing
                && (view.projects_pane.focused
                    || !view.projects_pane.records.is_empty()
                    || view.projects_pane.error.is_some())
            {
                let project_height = if view.projects_pane.focused {
                    decision_area
                        .height
                        .saturating_sub(if area.width >= 70 { 3 } else { 1 })
                        .min(12)
                } else if area.width >= 70 {
                    5
                } else {
                    3
                };
                if project_height >= 3 && decision_area.height > project_height {
                    let project_area = Rect::new(
                        decision_area.x,
                        decision_area.bottom() - project_height,
                        decision_area.width,
                        project_height,
                    );
                    decision_area.height -= project_height;
                    view.projects_pane.area.set(Some(project_area));
                    view.projects_pane.render(
                        frame,
                        project_area,
                        view.stale_after,
                        view.connection_unavailable,
                    );
                }
            }
            let horizontal = area.width >= 70;
            let panes = if horizontal {
                Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Percentage(35), Constraint::Percentage(65)])
                    .split(decision_area)
            } else {
                Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([Constraint::Length(4), Constraint::Min(3)])
                    .split(decision_area)
            };
            let focus_style = Style::default().fg(accent).add_modifier(Modifier::BOLD);
            let list_title = if view.selection_review_required() {
                "Review · Enter"
            } else {
                list_title
            };
            let list_label = if view.list_focus {
                format!("[{list_title}]")
            } else {
                list_title.to_string()
            };
            let detail_label = if !view.list_focus {
                format!("[{detail_title}]")
            } else {
                detail_title.clone()
            };
            let height = usize::from(panes[0].height.saturating_sub(2));
            let capacity = height.saturating_sub(usize::from(!loaded || more)).max(1);
            let start = selected.saturating_sub(capacity.saturating_sub(1));
            let mut list = rows
                .iter()
                .enumerate()
                .skip(start)
                .take(capacity)
                .map(|(idx, row)| {
                    let text = format!("{} {}", if idx == selected { ">" } else { " " }, row);
                    if idx == selected {
                        Line::from(Span::styled(text, focus_style))
                    } else {
                        Line::from(text)
                    }
                })
                .collect::<Vec<_>>();
            if !loaded {
                list.push(Line::from("Loading..."));
            } else if more {
                list.push(Line::from("More available ↓"));
            }
            let list_block = Block::default()
                .borders(Borders::ALL)
                .title(list_label)
                .border_style(if view.list_focus {
                    focus_style
                } else {
                    Style::default()
                });
            frame.render_widget(Paragraph::new(list).block(list_block), panes[0]);
            let inner_width = usize::from(panes[1].width.saturating_sub(2)).max(1);
            let inner_height = usize::from(panes[1].height.saturating_sub(2)).max(1);
            view.detail_page_step.set(inner_height);
            let lines = if view.inbox_view || view.notice_view {
                wrap_visible(&detail, inner_width)
            } else {
                wrap_detail(&detail, inner_width, decision_editor_start)
            };
            let max_scroll = lines.len().saturating_sub(inner_height);
            let (saved_scroll, saved_anchor) = if view.inbox_view {
                (&view.inbox_scroll, &view.inbox_anchor)
            } else if view.notice_view {
                (&view.notice_scroll, &view.notice_anchor)
            } else {
                (&view.detail_scroll, &view.detail_anchor)
            };
            let (old_width, anchor, old_scroll) = saved_anchor.get();
            let moved = saved_scroll.get() != old_scroll;
            let mut scroll = if old_width != 0 && old_width != inner_width {
                lines
                    .iter()
                    .rposition(|(_, start)| *start <= anchor)
                    .unwrap_or(0)
            } else {
                saved_scroll.get()
            }
            .min(max_scroll);
            if !view.inbox_view && !view.notice_view && !view.list_focus && view.follow_answer {
                if let Some(answer_line) = lines
                    .iter()
                    .position(|(_, start)| is_selected_option_line(*start, selected_option_range))
                {
                    scroll = answer_line
                        .saturating_sub(inner_height.saturating_sub(2))
                        .min(max_scroll);
                }
            }
            saved_scroll.set(scroll);
            let next_anchor = if old_width == 0
                || moved
                || (!view.inbox_view && !view.notice_view && view.follow_answer)
            {
                lines.get(scroll).map_or(0, |(_, start)| *start)
            } else {
                anchor
            };
            saved_anchor.set((inner_width, next_anchor, scroll));
            view.detail_max.set(max_scroll);
            view.detail_actual.set(scroll);
            let continuation = match (scroll > 0, scroll < max_scroll) {
                (true, true) => " ↑↓",
                (true, false) => " ↑",
                (false, true) => " ↓",
                _ => "",
            };
            let detail_block = Block::default()
                .borders(Borders::ALL)
                .title(format!("{detail_label}{continuation}"))
                .border_style(if !view.list_focus {
                    focus_style
                } else {
                    Style::default()
                });
            let content = lines
                .iter()
                .skip(scroll)
                .take(inner_height)
                .map(|(line, start)| {
                    let selected_option_line =
                        is_selected_option_line(*start, selected_option_range);
                    if selected_option_line {
                        Line::from(Span::styled(line.as_str(), focus_style))
                    } else {
                        Line::from(line.as_str())
                    }
                })
                .collect::<Vec<_>>();
            frame.render_widget(Paragraph::new(content).block(detail_block), panes[1]);
            for (line_index, (line, start)) in
                lines.iter().enumerate().skip(scroll).take(inner_height)
            {
                let line_end = *start + line.chars().count();
                for (lo, hi) in &property_labels {
                    let left = (*lo).max(*start);
                    let right = (*hi).min(line_end);
                    if left >= right {
                        continue;
                    }
                    let prefix: String = line.chars().take(left - start).collect();
                    let label: String =
                        line.chars().skip(left - start).take(right - left).collect();
                    let column = UnicodeWidthStr::width(prefix.as_str());
                    let width = UnicodeWidthStr::width(label.as_str());
                    if width > 0 && column + width <= inner_width {
                        frame.buffer_mut().set_style(
                            Rect::new(
                                panes[1].x + 1 + column as u16,
                                panes[1].y + 1 + (line_index - scroll) as u16,
                                width as u16,
                                1,
                            ),
                            Style::default().add_modifier(Modifier::BOLD),
                        );
                    }
                }
                for (lo, hi) in &custom_selection_ranges {
                    let left = (*lo).max(*start);
                    let right = (*hi).min(line_end);
                    if left >= right {
                        continue;
                    }
                    let prefix: String = line.chars().take(left - start).collect();
                    let selected: String =
                        line.chars().skip(left - start).take(right - left).collect();
                    let column = UnicodeWidthStr::width(prefix.as_str());
                    let width = UnicodeWidthStr::width(selected.as_str());
                    if width > 0 && column + width <= inner_width {
                        frame.buffer_mut().set_style(
                            Rect::new(
                                panes[1].x + 1 + column as u16,
                                panes[1].y + 1 + (line_index - scroll) as u16,
                                width as u16,
                                1,
                            ),
                            Style::default().add_modifier(Modifier::REVERSED),
                        );
                    }
                }
            }
            if view.editing && !view.busy && !view.list_focus {
                if let Some(offset) = custom_cursor_offset {
                    if let Some(line_index) = lines.iter().rposition(|(_, start)| *start <= offset)
                    {
                        if line_index >= scroll && line_index < scroll + inner_height {
                            let (line, start) = &lines[line_index];
                            let prefix: String =
                                line.chars().take(offset.saturating_sub(*start)).collect();
                            let column = UnicodeWidthStr::width(prefix.as_str());
                            if column < inner_width {
                                frame.set_cursor_position((
                                    panes[1].x + 1 + column as u16,
                                    panes[1].y + 1 + (line_index - scroll) as u16,
                                ));
                            }
                        }
                    }
                }
            }
            let hint = if view.editing {
                "Enter submits · Ctrl-X editor · Ctrl-O suspends · Esc cancels".to_owned()
            } else if view.inbox_view || view.notice_view {
                let count = if view.connection_unavailable {
                    "unavailable".to_owned()
                } else {
                    view.decision_count
                        .map_or_else(|| "unavailable".to_owned(), |count| count.to_string())
                };
                if view.notice_view {
                    if view.notice_loaded
                        && !view.notices.is_empty()
                        && view.suspended_instruction.is_none()
                    {
                        format!(
                            "{} Reply · Decisions: {count} · S seen · {} dismiss · ?",
                            view.keybindings.label("linked_reply"),
                            view.keybindings.label("dismiss")
                        )
                    } else {
                        format!(
                            "Decisions: {count} · S seen · {} dismiss · ?",
                            view.keybindings.label("dismiss")
                        )
                    }
                } else {
                    format!(
                        "U {} · S seen · Decisions: {count} · ?",
                        if view.inbox_pending {
                            "all"
                        } else {
                            "unhandled"
                        }
                    )
                }
            } else if view.resurfacing {
                view.current().map_or_else(
                    || "r decisions · ?".to_owned(),
                    |item| {
                        format!(
                            "{}a/Enter #{} only · G · r · ?",
                            if view.suspended_instruction.is_none() {
                                format!("{} Reply · ", view.keybindings.label("linked_reply"))
                            } else {
                                String::new()
                            },
                            item.id
                        )
                    },
                )
            } else if let Some(item) = view
                .current()
                .filter(|item| item.total_count.is_some_and(|count| count > 1))
            {
                format!(
                    "{}Enter answers #{} only · G · ?",
                    if view.suspended_instruction.is_none() {
                        format!("{} Reply · ", view.keybindings.label("linked_reply"))
                    } else {
                        String::new()
                    },
                    item.id
                )
            } else {
                if view.current().is_some() && view.suspended_instruction.is_none() {
                    format!(
                        "{} Reply · {} clarify · Z propose · X supersede · Tab · Enter · ?",
                        view.keybindings.label("linked_reply"),
                        view.keybindings.label("clarify")
                    )
                } else {
                    "Tab focus · ↑↓ · Enter confirms · ?".to_owned()
                }
            };
            let action_lines = action_status
                .as_deref()
                .map(|status| status.lines().map(safe).collect::<Vec<_>>().join("\n"));
            let footer = match (refresh_status, action_lines.as_deref()) {
                (Some(refresh), Some(action)) => {
                    format!("{}\n{}\n{}", safe(refresh), action, hint)
                }
                (Some(refresh), None) => format!("{}\n{}", safe(refresh), hint),
                (None, Some(action)) => format!("{}\n{}", action, hint),
                (None, None) => format!("\n{hint}"),
            };
            frame.render_widget(Paragraph::new(footer), sections[2]);
        },
    )?);
    Ok(())
}

fn render<B: Backend>(screen: &mut Terminal<B>, view: &mut View, output: &str) -> Result<()> {
    render_with_cursor(screen, view, output, None, None)
}

#[cfg(test)]
fn wrapped_output_row(output: &str, row: usize, width: u16) -> Option<usize> {
    if width == 0 {
        return None;
    }
    let mut lines = output.lines();
    let mut visual_row = 0usize;
    for _ in 0..row {
        let line = lines.next()?.trim_end_matches('\r');
        visual_row = visual_row.checked_add(
            Paragraph::new(line)
                .wrap(Wrap { trim: false })
                .line_count(width)
                .max(1),
        )?;
    }
    let target = lines.next()?.trim_end_matches('\r');
    if Paragraph::new(target)
        .wrap(Wrap { trim: false })
        .line_count(width)
        > 1
    {
        return None;
    }
    Some(visual_row)
}

fn render_with_cursor<B: Backend>(
    screen: &mut Terminal<B>,
    view: &mut View,
    output: &str,
    cursor: Option<(usize, usize)>,
    selection: Option<(usize, usize, usize)>,
) -> Result<()> {
    // Mark the insertion grapheme while Ratatui wraps the text, then remove
    // the marker before drawing. This gives cursor and selection the same
    // word wrapping as the paragraph, including wide graphemes.
    let cursor_marker = Color::Rgb(1, 2, 3);
    let end_marker = Color::Rgb(1, 2, 4);
    let space_marker = Color::Rgb(1, 2, 5);
    let lines: Vec<Line<'_>> = output
        .lines()
        .enumerate()
        .map(|(row, line)| {
            let line = line.trim_end_matches('\r');
            if cursor.is_none_or(|(target, _)| target != row)
                && selection.is_none_or(|(target, _, _)| target != row)
            {
                return Line::from(line);
            }
            let mut column = 0;
            let mut spans = Vec::new();
            for grapheme in line.graphemes(true) {
                let width = UnicodeWidthStr::width(grapheme);
                let mut style = Style::default();
                if selection.is_some_and(|(target, lo, hi)| {
                    target == row && lo < column + width && column < hi
                }) {
                    style = style.add_modifier(Modifier::REVERSED);
                }
                let cursor_here = cursor.is_some_and(|(target, at)| target == row && at == column);
                let symbol = if grapheme == " " {
                    // Ratatui discards some wrap-boundary spaces, so reserve
                    // their cells while laying out the editable line.
                    style = style.bg(if cursor_here {
                        end_marker
                    } else {
                        space_marker
                    });
                    "\u{a0}"
                } else {
                    if cursor_here {
                        style = style.bg(cursor_marker);
                    }
                    grapheme
                };
                spans.push(Span::styled(symbol, style));
                column += width;
            }
            if cursor.is_some_and(|(target, at)| target == row && at == column) {
                // Reserve an actual cell for end-of-text, even at a wrap.
                spans.push(Span::styled("\u{a0}", Style::default().bg(end_marker)));
            }
            Line::from(spans)
        })
        .collect();
    view.rendered = Some(draw_with_selection(
        screen,
        view.mouse_selection.clone(),
        |frame| {
            frame.render_widget(
                Paragraph::new(lines).wrap(Wrap { trim: false }),
                frame.area(),
            );
            if cursor.is_some() || selection.is_some() {
                let area = frame.area();
                let mut position = None;
                for y in area.y..area.bottom() {
                    for x in area.x..area.right() {
                        if let Some(cell) = frame.buffer_mut().cell_mut((x, y)) {
                            if cell.bg == cursor_marker
                                || cell.bg == end_marker
                                || cell.bg == space_marker
                            {
                                if cell.bg != space_marker {
                                    position.get_or_insert((x, y));
                                }
                                if cell.bg != cursor_marker {
                                    cell.set_symbol(" ");
                                }
                                cell.set_bg(Color::Reset);
                            }
                        }
                    }
                }
                if let Some(position) = position {
                    frame.set_cursor_position(position);
                }
            }
        },
    )?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::DecisionRequest;

    #[test]
    fn long_recipient_keeps_editor_visible() -> Result<()> {
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
        let mut view = View::new();
        let output = format!("Compose instruction\n{}\nCtrl-T chooses recipient; group is default\nDRAFT\nEnter sends; Ctrl-N newline; ←/→ moves; Esc discards.\nCtrl-R shows full recipient.", named_destination_line(&"recipient".repeat(80), 40));
        render_with_cursor(&mut screen, &mut view, &output, Some((3, 2)), None)?;
        let lines = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>();
        let row = lines
            .iter()
            .position(|line| line.contains("DRAFT"))
            .expect("draft must remain visible");
        assert!(lines
            .iter()
            .any(|line| line.contains("Ctrl-R shows full recipient")));
        let column = lines[row].find("DRAFT").expect("draft column") + 2;
        assert_eq!(
            screen.backend_mut().get_cursor_position()?,
            (column as u16, row as u16).into()
        );
        Ok(())
    }

    #[test]
    fn destination_summary_fits_and_preserves_graphemes() {
        let prefix_width = UnicodeWidthStr::width("Destination: all · ");
        let available = 40 - prefix_width;
        let exact = "x".repeat(available);
        assert_eq!(
            named_destination_line(&exact, 40),
            format!("Destination: all · {exact}")
        );
        let truncated = named_destination_line(&(exact + "x"), 40);
        assert!(truncated.ends_with('…'));
        assert!(UnicodeWidthStr::width(truncated.as_str()) <= 40);
        let wide = named_destination_line(&"鳥e\u{301}".repeat(20), 40);
        assert!(wide.ends_with('…'));
        assert!(UnicodeWidthStr::width(wide.as_str()) <= 40);
        assert!(!wide.contains("e…"));
    }

    #[test]
    fn draft_previews_preserve_grapheme_positions_across_newlines() -> Result<()> {
        let text = "a\n\u{301}b";
        assert_eq!(text.graphemes(true).count(), 4);
        let (shown, offset, _) = preview_at_cursor(text, 3, None, 40);
        assert_eq!(shown.chars().nth(offset), Some('b'));
        let (shown, column, selection) = draft_preview(text, 2, Some(3), 40);
        assert_eq!(selection, Some((2, 3)));
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
        let mut view = View::new();
        render_with_cursor(&mut screen, &mut view, &shown, Some((0, column)), None)?;
        let cursor = screen.backend_mut().get_cursor_position()?;
        assert_eq!(
            screen
                .backend()
                .buffer()
                .cell(cursor)
                .expect("cursor cell")
                .symbol(),
            "◌\u{301}"
        );
        Ok(())
    }

    #[test]
    fn custom_answer_cursor_uses_visible_detail_width() -> Result<()> {
        for (width, height) in [(40, 12), (100, 24)] {
            for (marker, expected) in [("Z", "Z"), ("鳥", "鳥")] {
                let mut view = View::new();
                view.requests.push(request(None, 0));
                view.request_loaded = true;
                view.selected = Some(0);
                view.list_focus = false;
                view.editing = true;
                view.custom = format!("{}{marker}{}", "a".repeat(50), "b".repeat(50));
                view.custom_cursor = 50;
                let mut screen = Terminal::new(ratatui::backend::TestBackend::new(width, height))?;
                display_queue_at(&mut screen, &mut view, Some(100))?;
                let cursor = screen.backend_mut().get_cursor_position()?;
                let output = screen
                    .backend()
                    .buffer()
                    .content
                    .chunks(usize::from(width))
                    .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                    .collect::<Vec<_>>()
                    .join("\n");
                assert_eq!(
                    screen
                        .backend()
                        .buffer()
                        .cell(cursor)
                        .expect("custom cursor")
                        .symbol(),
                    expected,
                    "{width}x{height} cursor={cursor:?}\n{output}"
                );
                let graphemes: Vec<String> =
                    view.custom.graphemes(true).map(str::to_owned).collect();
                for position in [0, 1, 10, 49, 50, 51, 100, graphemes.len()] {
                    view.custom_cursor = position;
                    display_queue_at(&mut screen, &mut view, Some(100))?;
                    let cursor = screen.backend_mut().get_cursor_position()?;
                    let actual = screen
                        .backend()
                        .buffer()
                        .cell(cursor)
                        .expect("custom cursor")
                        .symbol();
                    let wanted = graphemes.get(position).map_or(" ", String::as_str);
                    assert_eq!(
                        actual, wanted,
                        "{width}x{height}, position {position}, cursor {cursor:?}"
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn actual_reply_and_lookup_use_drawing_surface_width() -> Result<()> {
        let text = format!("{}Z{}", "a".repeat(40), "b".repeat(40));
        let mut view = View::new();
        view.composer = Some(Composer {
            reply_to: Some(1),
            stage: 1,
            fields: ["identity".into(), text, String::new(), String::new()],
            cursor: 40,
            ..Composer::default()
        });
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
        display(&mut screen, &mut view)?;
        let cursor = screen.backend_mut().get_cursor_position()?;
        assert_eq!(
            screen
                .backend()
                .buffer()
                .cell(cursor)
                .expect("reply cursor")
                .symbol(),
            "Z"
        );
        view.composer = None;
        let digits = format!("{}9{}", "1".repeat(40), "2".repeat(40));
        view.history_lookup = Some(HistoryLookup {
            kind: Some(HistoryKind::Decision),
            id: digits,
            cursor: 40,
            ..HistoryLookup::default()
        });
        display(&mut screen, &mut view)?;
        let cursor = screen.backend_mut().get_cursor_position()?;
        assert_eq!(
            screen
                .backend()
                .buffer()
                .cell(cursor)
                .expect("lookup cursor")
                .symbol(),
            "9"
        );
        Ok(())
    }

    #[test]
    fn actual_destination_review_displays_each_complete_page() -> Result<()> {
        let destination: String = "ABCDEFG"
            .chars()
            .flat_map(|ch| std::iter::repeat_n(ch, 114))
            .collect();
        let mut view = View::new();
        view.composer = Some(Composer {
            fields: [
                "identity".into(),
                "all".into(),
                destination.clone(),
                "DRAFT".into(),
            ],
            destination_review: Some(0),
            ..Composer::default()
        });
        view.suspended_instruction = Some(Composer::default());
        view.poll_error = Some("refresh unavailable".into());
        view.poll_summary = Some("Refresh: decisions, notices".into());
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
        let mut observed = String::new();
        for page in 0..7 {
            view.composer.as_mut().expect("composer").destination_review = Some(page);
            display(&mut screen, &mut view)?;
            let rows = screen
                .backend()
                .buffer()
                .content
                .chunks(40)
                .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>();
            let heading = rows
                .iter()
                .position(|row| row.contains(&format!("page {}/7", page + 1)))
                .expect("page heading visible");
            let footer = rows
                .iter()
                .position(|row| row.contains("j/k pages"))
                .expect("review controls visible");
            let content = rows[heading + 1..footer]
                .iter()
                .map(|row| row.trim_end())
                .collect::<String>();
            assert_eq!(
                content.len(),
                114,
                "page {} was clipped: {rows:?}",
                page + 1
            );
            observed.push_str(&content);
            if page == 2 {
                screen.backend_mut().resize(80, 24);
                display(&mut screen, &mut view)?;
                let wide = screen
                    .backend()
                    .buffer()
                    .content
                    .chunks(80)
                    .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                    .collect::<Vec<_>>()
                    .join("\n");
                assert!(
                    wide.contains("page 3/7") && wide.contains(&"C".repeat(40)),
                    "{wide}"
                );
                screen.backend_mut().resize(40, 12);
                assert_eq!(
                    view.composer.as_ref().expect("composer").destination_review,
                    Some(2)
                );
            }
        }
        assert_eq!(observed, destination);
        Ok(())
    }

    #[test]
    fn actual_composer_display_keeps_long_destination_and_draft_accessible() -> Result<()> {
        let destination = "recipient".repeat(80);
        let mut view = View::new();
        view.composer = Some(Composer {
            fields: ["identity".into(), "all".into(), destination, "DRAFT".into()],
            cursor: 2,
            ..Composer::default()
        });
        view.suspended_instruction = Some(Composer::default());
        view.poll_error = Some("refresh unavailable".into());
        view.poll_summary = Some("Refresh: decisions, notices".into());
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
        display(&mut screen, &mut view)?;
        let rows = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>();
        assert!(rows.iter().any(|row| row.contains("DRAFT")), "{rows:?}");
        assert!(
            rows.iter()
                .any(|row| row.contains("Ctrl-R shows full recipient")),
            "{rows:?}"
        );
        let cursor = screen.backend_mut().get_cursor_position()?;
        assert_eq!(
            screen
                .backend()
                .buffer()
                .cell(cursor)
                .expect("cursor cell")
                .symbol(),
            "A"
        );
        Ok(())
    }

    #[test]
    fn refresh_diagnostic_cannot_obscure_an_active_composer() -> Result<()> {
        let mut view = View::new();
        view.poll_error = Some(format!("Refresh incomplete: {}", "detail".repeat(200)));
        view.poll_summary = Some("Refresh: decisions, notices".into());
        view.composer = Some(Composer::default());
        for width in [40, 80] {
            let notice = refresh_notice(&view, width).expect("refresh notice");
            assert!(notice.starts_with("Refresh:"));
            assert!(UnicodeWidthStr::width(notice.as_str()) < usize::from(width));
        }
        let notice = refresh_notice(&view, 40).expect("refresh notice");
        let output = format!("{notice}\nInstruction draft suspended; m resumes from decisions.\nCompose instruction\n{}\nCtrl-T chooses recipient; group is default\nDRAFT\nEnter sends; Ctrl-N newline; ←/→ moves; Esc discards.\nCtrl-R shows full recipient.", named_destination_line(&"recipient".repeat(80), 40));
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
        render_with_cursor(&mut screen, &mut view, &output, Some((5, 2)), None)?;
        let rows = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>();
        assert!(rows.iter().any(|row| row.contains("DRAFT")));
        assert!(rows
            .iter()
            .any(|row| row.contains("Ctrl-R shows full recipient")));
        let cursor = screen.backend_mut().get_cursor_position()?;
        assert_eq!(
            screen
                .backend()
                .buffer()
                .cell(cursor)
                .expect("cursor cell")
                .symbol(),
            "A"
        );
        view.composer = None;
        view.history_lookup = Some(HistoryLookup::default());
        assert!(
            UnicodeWidthStr::width(refresh_notice(&view, 80).expect("lookup notice").as_str()) < 80
        );
        view.history_lookup = None;
        assert_eq!(refresh_notice(&view, 80), view.poll_error);
        Ok(())
    }

    #[test]
    fn uncertain_long_recipient_discard_controls_remain_visible() -> Result<()> {
        let composer = Composer {
            fields: [
                format!("tui-{}", "f".repeat(32)),
                "all".into(),
                "recipient".repeat(80),
                "draft".into(),
            ],
            error: Some("outcome unknown".into()),
            confirm_discard: true,
            ..Composer::default()
        };
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
        let mut view = View::new();
        render_with_cursor(
            &mut screen,
            &mut view,
            &uncertain_discard_text(&composer, 40),
            None,
            None,
        )?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(output.contains("y discards"), "{output}");
        assert!(output.contains("Ctrl-R for full recipient"), "{output}");
        Ok(())
    }

    #[test]
    fn destination_review_preserves_draft_and_never_sends() {
        let destination = "recipient".repeat(80);
        let pages = Composer {
            fields: [
                "identity".into(),
                "all".into(),
                destination.clone(),
                "draft".into(),
            ],
            ..Composer::default()
        }
        .destination_pages();
        assert!(pages.len() > 1);
        assert_eq!(pages.concat(), destination);
        let escaped = Composer {
            fields: [
                "id".into(),
                "all".into(),
                "a b\\c\n鳥".into(),
                "draft".into(),
            ],
            ..Composer::default()
        };
        assert_eq!(
            escaped.destination_pages().concat(),
            "a\\x20b\\\\c\\n\\u{9ce5}"
        );
        let mut view = View::new();
        view.composer = Some(Composer {
            fields: [
                "identity".into(),
                "all".into(),
                destination.clone(),
                "draft".into(),
            ],
            cursor: 3,
            ..Composer::default()
        });
        assert!(matches!(
            view.key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL)),
            Action::Redraw
        ));
        assert_eq!(
            view.composer.as_ref().expect("composer").destination_review,
            Some(0)
        );
        assert!(matches!(view.key(key(KeyCode::Char('j'))), Action::Redraw));
        assert_eq!(
            view.composer.as_ref().expect("composer").destination_review,
            Some(1)
        );
        assert!(matches!(view.key(key(KeyCode::Enter)), Action::Redraw));
        assert!(matches!(view.paste("changed"), Action::None));
        assert!(matches!(view.key(key(KeyCode::Esc)), Action::Redraw));
        let composer = view.composer.as_ref().expect("composer");
        assert_eq!(composer.destination_review, None);
        assert_eq!(
            (
                composer.fields[2].as_str(),
                composer.fields[3].as_str(),
                composer.cursor
            ),
            (destination.as_str(), "draft", 3)
        );
        assert!(
            matches!(view.key(key(KeyCode::Enter)), Action::SendInstruction(message) if message.body == "draft" && matches!(&message.target, Target::Participant { name } if name == &destination))
        );
        let composer = view.composer.as_mut().expect("composer");
        composer.error = Some("outcome unknown".into());
        composer.confirm_discard = true;
        assert!(matches!(
            view.key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL)),
            Action::Redraw
        ));
        assert!(!view.composer.as_ref().expect("composer").confirm_discard);
        assert!(matches!(
            view.key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL)),
            Action::Redraw
        ));
        assert!(view
            .composer
            .as_ref()
            .expect("composer")
            .destination_review
            .is_some());
        assert!(matches!(view.key(key(KeyCode::Esc)), Action::Redraw));
        assert!(
            matches!(view.key(key(KeyCode::Enter)), Action::SendInstruction(message) if message.identity == "identity" && message.body == "draft" && matches!(&message.target, Target::Participant { name } if name == &destination))
        );
    }

    #[test]
    fn cursor_and_selection_follow_wrapped_input() -> Result<()> {
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(8, 12))?;
        let mut view = View::new();
        render_with_cursor(
            &mut screen,
            &mut view,
            "abcdefghijk\nfooter",
            Some((0, 10)),
            Some((0, 7, 11)),
        )?;
        let buffer = screen.backend().buffer();
        let position = buffer
            .content
            .iter()
            .position(|cell| cell.symbol() == "k")
            .expect("wrapped input visible");
        assert_eq!(
            screen.backend_mut().get_cursor_position()?,
            ((position % 8) as u16, (position / 8) as u16).into()
        );
        let buffer = screen.backend().buffer();
        assert!(buffer.content[position]
            .modifier
            .contains(Modifier::REVERSED));
        assert!(buffer
            .content
            .iter()
            .all(|cell| cell.bg != Color::Rgb(1, 2, 3)));
        render_with_cursor(
            &mut screen,
            &mut view,
            "abcdefgh\nfooter",
            Some((0, 8)),
            None,
        )?;
        assert_eq!(screen.backend_mut().get_cursor_position()?, (0, 1).into());
        for (text, column, symbol) in [("aa 鳥bb cc", 3, "鳥"), ("aa bb cc", 5, " ")] {
            render_with_cursor(&mut screen, &mut view, text, Some((0, column)), None)?;
            let position = screen.backend_mut().get_cursor_position()?;
            let cell = screen
                .backend()
                .buffer()
                .cell(position)
                .expect("cursor cell");
            assert_eq!(cell.symbol(), symbol, "text={text:?}");
        }
        for text in [
            "a bcdef gh ijk lmnop",
            "abcdefgh ij klmnop",
            "a   bcdef ghi",
        ] {
            let mut initial = None;
            for (column, expected) in text.chars().enumerate() {
                render_with_cursor(&mut screen, &mut view, text, Some((0, column)), None)?;
                let position = screen.backend_mut().get_cursor_position()?;
                let cell = screen
                    .backend()
                    .buffer()
                    .cell(position)
                    .expect("cursor cell");
                assert_eq!(
                    cell.symbol(),
                    expected.to_string(),
                    "text={text:?}, column={column}"
                );
                let shown = screen
                    .backend()
                    .buffer()
                    .content
                    .iter()
                    .map(|cell| cell.symbol())
                    .collect::<String>();
                if let Some(initial) = &initial {
                    assert_eq!(&shown, initial, "cursor movement changed layout: {text:?}");
                } else {
                    initial = Some(shown);
                }
                assert!(screen
                    .backend()
                    .buffer()
                    .content
                    .iter()
                    .all(|cell| !matches!(cell.bg, Color::Rgb(1, 2, 3..=5))));
            }
        }
        Ok(())
    }

    #[test]
    fn cursor_follows_wrapped_composer_header() -> Result<()> {
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
        let mut view = View::new();
        let output = "Compose instruction\nDestination: all · group\nCtrl-T chooses recipient; group is default\nA鳥\nEnter sends";
        render_with_cursor(
            &mut screen,
            &mut view,
            output,
            Some((3, 3)),
            Some((3, 0, 3)),
        )?;
        let row = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .position(|cells| {
                cells
                    .iter()
                    .map(|cell| cell.symbol())
                    .collect::<String>()
                    .contains("A鳥")
            })
            .expect("draft is visible");
        assert_eq!(
            screen.backend_mut().get_cursor_position()?,
            (3, row as u16).into()
        );
        assert!(screen.backend().buffer().content[row * 40]
            .modifier
            .contains(Modifier::REVERSED));
        let empty = "Compose instruction\nDestination: all · group\nCtrl-T chooses recipient; group is default\n\nEnter sends";
        render_with_cursor(&mut screen, &mut view, empty, Some((3, 0)), None)?;
        assert_eq!(screen.backend_mut().get_cursor_position()?, (0, 4).into());
        assert_eq!(wrapped_output_row(empty, 99, 40), None);
        assert_eq!(wrapped_output_row(empty, 3, 0), None);
        Ok(())
    }

    #[test]
    fn cursor_row_matches_rendered_wrapping_across_widths() -> Result<()> {
        for width in [8u16, 20, 40] {
            for header in [
                "short",
                "exactly eight",
                "many words with spaces before the input",
                "鳥鳥鳥 wide 👩‍💻 graphemes",
                "trailing spaces   ",
                "",
            ] {
                let mut screen = Terminal::new(ratatui::backend::TestBackend::new(width, 24))?;
                let mut view = View::new();
                let output = format!("{header}\nA鳥\nfooter");
                render_with_cursor(&mut screen, &mut view, &output, Some((1, 3)), None)?;
                let row = screen
                    .backend()
                    .buffer()
                    .content
                    .chunks(usize::from(width))
                    .position(|cells| {
                        cells
                            .iter()
                            .map(|cell| cell.symbol())
                            .collect::<String>()
                            .contains("A鳥")
                    })
                    .expect("draft is visible");
                assert_eq!(
                    screen.backend_mut().get_cursor_position()?,
                    (3, row as u16).into(),
                    "width={width}, header={header:?}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn build_identity_text_distinguishes_local_remote_and_unknown() {
        let client = crate::build_info::BuildIdentity {
            version: "1.0.0",
            revision: Some("aaa"),
            source_state: "dirty",
        };
        let remote = ("2.0.0".to_owned(), None, "unknown".to_owned());
        let display = build_identity_text(&client, Some(&remote));
        assert!(
            display.contains("Client version: 1.0.0") && display.contains("Client revision: aaa")
        );
        assert!(display.contains("Client source: dirty"));
        assert!(
            display.contains("Service version: 2.0.0")
                && display.contains("Service revision: unknown")
                && display.contains("Service source: unknown")
        );
        let missing = build_identity_text(&client, None);
        assert!(
            missing.contains("Service version: unknown")
                && missing.contains("Service revision: unknown")
        );
        let mut view = View::new();
        view.overview = Some(OverviewView::default());
        assert!(matches!(view.key(key(KeyCode::Char('b'))), Action::Redraw));
        assert!(view
            .overview
            .as_ref()
            .is_some_and(|overview| overview.build_mode));
    }

    #[test]
    fn message_ack_metadata_is_optional_but_validated() {
        use serde_json::json;
        assert!(crate::protocol::valid_message_ack(&json!({"id": 7})));
        assert!(crate::protocol::valid_message_ack(
            &json!({"id": 7, "audience_size": 2, "listener_presence": "unknown"})
        ));
        assert!(!crate::protocol::valid_message_ack(
            &json!({"id": 7, "audience_size": 0})
        ));
        assert!(!crate::protocol::valid_message_ack(
            &json!({"id": 7, "listener_presence": "listening"})
        ));
        assert!(!crate::protocol::valid_message_ack(&json!({"id": 0})));
    }

    #[test]
    fn agent_status_age_is_readable_and_does_not_invent_clock_values() -> Result<()> {
        let page: AgentStatusPage = serde_json::from_value(serde_json::json!({
            "agents": [
                {"agent":"alpha", "status":"building", "reported_at":90},
                {"agent":"beta", "status":"blocked", "reported_at":99},
                {"agent":"quiet", "status":null, "reported_at":null},
                {"agent":"future", "status":"working", "reported_at":101},
                {"agent":"legacy", "status":"waiting", "reported_at":null}
            ], "next_offset":null
        }))?;
        let text = agent_status_lines_at(&page, 40, Some(100)).join("\n");
        assert!(text.contains("alpha: age 10s · building"), "{text}");
        assert!(text.contains("beta: age 1s · blocked"), "{text}");
        assert!(text.contains("quiet: unknown (no status report)"), "{text}");
        assert!(text.contains("future: age unknown · working"), "{text}");
        assert!(
            text.contains("legacy: age unknown · waiting\n  Reported: unknown"),
            "{text}"
        );
        assert!(
            text.contains(&format!(
                "Reported: {}",
                format_receipt_time(90).expect("valid timestamp")
            )),
            "{text}"
        );
        let long: AgentStatusPage = serde_json::from_value(serde_json::json!({
            "agents":[{"agent":"alpha","status":format!("blocked {} END", "x".repeat(200)),"reported_at":90}],"next_offset":null
        }))?;
        let lines = agent_status_lines_at(&long, 40, Some(100));
        assert!(lines[0].contains("alpha: age 10s · blocked"));
        assert!(lines.join("").contains("END"));
        assert!(lines.join("").contains(&format!(
            "Reported: {}",
            format_receipt_time(90).expect("valid timestamp")
        )));
        Ok(())
    }

    #[tokio::test]
    async fn overview_selection_recovery_uses_real_storage_pages() -> Result<()> {
        let directory = std::env::temp_dir().join(format!(
            "aviary-overview-page-recovery-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path
            .to_str()
            .ok_or(crate::error::AppError::InvalidRequest)?;
        let storage = crate::storage::Storage::open(database).await?;
        for index in 0..101 {
            let operation = serde_json::from_value(
                serde_json::json!({"op":"set_source_feedback","identity":format!("source-feedback-{index}"),"source":format!("agent-{index:03}"),"unhelpful":true,"note":"Review"}),
            )?;
            storage.handle(operation).await?;
        }
        let original: SourcePage = serde_json::from_value(
            storage
                .handle(Operation::SourceAttentionPage { offset: 100 })
                .await?,
        )?;
        let target_source = original.sources[0].source.clone();
        assert_eq!(target_source, "agent-100");
        storage.seed_legacy_notice(serde_json::json!({"identity":"source-move","agent":target_source,"work":"work","result":"done"})).await?;
        let shifted: SourcePage = serde_json::from_value(
            storage
                .handle(Operation::SourceAttentionPage { offset: 100 })
                .await?,
        )?;
        let keys = shifted
            .sources
            .iter()
            .map(|item| WaitingSelectionKey::Source(item.source.clone()))
            .collect::<Vec<_>>();
        let mut overview = OverviewView {
            waiting_mode: true,
            sources_mode: true,
            waiting_offset: 100,
            waiting_previous: vec![0],
            sources: Some(original),
            ..OverviewView::default()
        };
        assert!(!overview.update_waiting_selection(
            Some(WaitingSelectionKey::Source(target_source.clone())),
            &keys,
            shifted.next_offset
        ));
        let first: SourcePage = serde_json::from_value(
            storage
                .handle(Operation::SourceAttentionPage {
                    offset: overview.waiting_offset,
                })
                .await?,
        )?;
        let keys = first
            .sources
            .iter()
            .map(|item| WaitingSelectionKey::Source(item.source.clone()))
            .collect::<Vec<_>>();
        assert!(overview.update_waiting_selection(None, &keys, first.next_offset));
        assert_eq!(
            first.sources[overview.waiting_selected].source,
            target_source
        );

        storage.handle(serde_json::from_value(serde_json::json!({"op":"create_channel","channel":{"name":"team","members":["a","b"]}}))?).await?;
        let mut ids = Vec::new();
        for index in 0..101 {
            let value = storage.handle(serde_json::from_value(serde_json::json!({"op":"send_message","message":{"identity":format!("waiting-{index}"),"channel":"team","sender":"a","target":{"kind":"participant","name":"b"},"body":"work","expects_reply":true}}))?).await?;
            ids.push(
                value["id"]
                    .as_i64()
                    .ok_or(crate::error::AppError::InvalidFrame)?,
            );
        }
        let original: WaitingPage = serde_json::from_value(
            storage
                .handle(Operation::UnansweredMessagesPage { offset: 100 })
                .await?,
        )?;
        let target_message = original.messages[0].id;
        storage.handle(serde_json::from_value(serde_json::json!({"op":"reply_message","reply":{"identity":"waiting-reply","request_id":ids[0],"sender":"b","body":"done"}}))?).await?;
        let shifted: WaitingPage = serde_json::from_value(
            storage
                .handle(Operation::UnansweredMessagesPage { offset: 100 })
                .await?,
        )?;
        let keys = shifted
            .messages
            .iter()
            .map(|item| WaitingSelectionKey::Message(item.id))
            .collect::<Vec<_>>();
        let mut overview = OverviewView {
            waiting_mode: true,
            waiting_offset: 100,
            waiting_previous: vec![0],
            waiting: Some(original),
            ..OverviewView::default()
        };
        assert!(!overview.update_waiting_selection(
            Some(WaitingSelectionKey::Message(target_message)),
            &keys,
            shifted.next_offset
        ));
        let first: WaitingPage = serde_json::from_value(
            storage
                .handle(Operation::UnansweredMessagesPage {
                    offset: overview.waiting_offset,
                })
                .await?,
        )?;
        let keys = first
            .messages
            .iter()
            .map(|item| WaitingSelectionKey::Message(item.id))
            .collect::<Vec<_>>();
        assert!(overview.update_waiting_selection(None, &keys, first.next_offset));
        assert_eq!(first.messages[overview.waiting_selected].id, target_message);
        drop(storage);
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[test]
    fn approval_selection_recovery_never_retargets_revocation() -> Result<()> {
        let page = |ids: &[i64], next: Option<usize>| -> Result<ApprovalPage> {
            Ok(serde_json::from_value(
                serde_json::json!({"approvals":ids.iter().map(|id| serde_json::json!({"id":id,"participant":"agent","action_class":format!("class-{id}"),"report_back":"report","granted_at":1,"revoked_at":null})).collect::<Vec<_>>(),"next_offset":next}),
            )?)
        };
        let mut overview = OverviewView {
            approval_mode: true,
            approval_offset: 100,
            approval_previous: vec![0],
            approvals: Some(page(&[7, 8], None)?),
            approval_selected: 1,
            ..OverviewView::default()
        };
        overview.update_approval_page(page(&[9], None)?);
        assert_eq!(overview.approval_offset, 0);
        assert!(overview.approval_selection_scan.is_some());
        overview.update_approval_page(page(&[7], Some(100))?);
        assert_eq!(overview.approval_offset, 100);
        overview.update_approval_page(page(&[8, 9], None)?);
        assert_eq!(
            overview.approvals.as_ref().expect("page").approvals[overview.approval_selected].id,
            8
        );
        assert_eq!(overview.approval_previous, vec![0]);
        overview.update_approval_page(page(&[9], None)?);
        overview.fail_approval_selection("page failed".into());
        assert_eq!(overview.approval_offset, 100);
        assert_eq!(overview.approval_error.as_deref(), Some("page failed"));
        overview.update_approval_page(page(&[9], None)?);
        overview.invalidate_work_fetch();
        overview.update_approval_page(page(&[9], None)?);
        overview.update_approval_page(page(&[9], None)?);
        assert!(overview
            .approval_error
            .as_deref()
            .is_some_and(|error| error.contains("c resets")));
        let mut view = View::new();
        overview.dirty = false;
        overview.approval_confirmation = overview
            .approvals
            .as_ref()
            .and_then(|page| page.approvals.get(overview.approval_selected))
            .cloned();
        view.overview = Some(overview);
        assert!(matches!(view.key(key(KeyCode::Enter)), Action::None));
        assert!(matches!(view.key(key(KeyCode::Esc)), Action::Redraw));
        assert!(matches!(view.key(key(KeyCode::Char('r'))), Action::None));
        assert!(view
            .overview
            .as_ref()
            .expect("overview")
            .approval_confirmation
            .is_none());
        assert!(matches!(
            view.key(key(KeyCode::Char('c'))),
            Action::LoadOverview
        ));
        let overview = view.overview.as_ref().expect("overview");
        assert_eq!(overview.approval_offset, 0);
        assert!(overview.approval_error.is_none());
        Ok(())
    }

    #[test]
    fn waiting_and_source_selection_recover_or_require_reset() {
        for target in [
            WaitingSelectionKey::Message(8),
            WaitingSelectionKey::Source("target".into()),
        ] {
            let other = match &target {
                WaitingSelectionKey::Message(_) => WaitingSelectionKey::Message(9),
                WaitingSelectionKey::Source(_) => WaitingSelectionKey::Source("other".into()),
            };
            let mut overview = OverviewView {
                waiting_mode: true,
                waiting_offset: 100,
                waiting_previous: vec![0],
                ..OverviewView::default()
            };
            assert!(!overview.update_waiting_selection(
                Some(target.clone()),
                std::slice::from_ref(&other),
                None
            ));
            assert_eq!(overview.waiting_offset, 0);
            assert!(!overview.update_waiting_selection(
                None,
                std::slice::from_ref(&other),
                Some(100)
            ));
            assert_eq!(overview.waiting_offset, 100);
            assert!(overview.update_waiting_selection(
                None,
                &[other.clone(), target.clone()],
                None
            ));
            assert_eq!(overview.waiting_selected, 1);
            assert_eq!(overview.waiting_previous, vec![0]);
            assert!(overview.waiting_selection_scan.is_none());

            assert!(!overview.update_waiting_selection(
                Some(target.clone()),
                std::slice::from_ref(&other),
                None
            ));
            overview.fail_waiting_selection("page failed".into());
            assert_eq!(overview.waiting_offset, 100);
            assert_eq!(overview.waiting_error.as_deref(), Some("page failed"));
            assert!(!overview.update_waiting_selection(
                Some(target.clone()),
                std::slice::from_ref(&other),
                None
            ));
            assert!(overview.waiting_selection_scan.is_some());
            overview.fail_waiting_selection("page failed".into());
            assert!(!overview.update_waiting_selection(
                Some(target.clone()),
                std::slice::from_ref(&other),
                None
            ));
            overview.invalidate_work_fetch();
            assert_eq!(overview.waiting_offset, 0);
            assert!(!overview.update_waiting_selection(None, std::slice::from_ref(&other), None));
            assert!(!overview.update_waiting_selection(None, std::slice::from_ref(&other), None));
            assert!(overview
                .waiting_error
                .as_deref()
                .is_some_and(|error| error.contains("c resets")));
            assert_eq!(overview.waiting_offset, 100);
            assert_eq!(overview.waiting_previous, vec![0]);
            let mut view = View::new();
            overview.dirty = false;
            overview.sources_mode = matches!(target, WaitingSelectionKey::Source(_));
            view.overview = Some(overview);
            if matches!(target, WaitingSelectionKey::Source(_)) {
                assert!(matches!(view.key(key(KeyCode::Char('f'))), Action::None));
                assert!(view.composer.is_none());
            } else {
                assert!(matches!(view.key(key(KeyCode::Char('H'))), Action::None));
                assert!(matches!(view.key(key(KeyCode::Char('O'))), Action::None));
            }
            assert!(matches!(
                view.key(key(KeyCode::Char('c'))),
                Action::LoadOverview
            ));
            let overview = view.overview.as_ref().expect("overview remains open");
            assert_eq!(overview.waiting_offset, 0);
            assert!(overview.waiting_error.is_none());
        }
    }

    #[tokio::test]
    async fn agent_status_recovery_uses_real_storage_pages() -> Result<()> {
        let directory =
            std::env::temp_dir().join(format!("aviary-agent-page-recovery-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path
            .to_str()
            .ok_or(crate::error::AppError::InvalidRequest)?;
        let storage = crate::storage::Storage::open(database).await?;
        for index in 0..101 {
            storage.handle(serde_json::from_value(serde_json::json!({"op":"report_agent_status","identity":format!("agent-report-{index}"),"agent":format!("agent-{index:03}"),"status":"working"}))?).await?;
        }
        let original: AgentStatusPage = serde_json::from_value(
            storage
                .handle(Operation::AgentStatusPage { offset: 0 })
                .await?,
        )?;
        assert_eq!(original.agents.len(), 100);
        let target = original.agents[99].agent.clone();
        let start = original.agents[..99]
            .iter()
            .map(|agent| agent_status_record_lines(agent, 80, Some(100)).len())
            .sum::<usize>();
        storage.handle(serde_json::from_value(serde_json::json!({"op":"report_agent_status","identity":"agent-report-new","agent":"agent-000a","status":"working"}))?).await?;
        let shifted: AgentStatusPage = serde_json::from_value(
            storage
                .handle(Operation::AgentStatusPage { offset: 0 })
                .await?,
        )?;
        let mut overview = OverviewView {
            agent_mode: true,
            agent_offset: 0,
            agent_loaded_offset: Some(0),
            agent_scroll: start + 1,
            agents: Some(original),
            ..OverviewView::default()
        };
        overview.update_agents(shifted, 80, Some(100));
        assert!(overview.agent_selection_scan.is_some());
        for _ in 0..3 {
            let page: AgentStatusPage = serde_json::from_value(
                storage
                    .handle(Operation::AgentStatusPage {
                        offset: overview.agent_offset,
                    })
                    .await?,
            )?;
            overview.update_agents(page, 80, Some(100));
            if overview.agent_selection_scan.is_none() {
                break;
            }
        }
        assert_eq!(overview.agent_offset, 100);
        assert_eq!(
            overview.agents.as_ref().expect("page").agents[0].agent,
            target
        );
        assert_eq!(overview.agent_scroll, 1);
        drop(storage);
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[test]
    fn agent_status_recovers_scrolled_label_across_pages() -> Result<()> {
        let page = |names: &[&str], next: Option<usize>| -> Result<AgentStatusPage> {
            Ok(serde_json::from_value(
                serde_json::json!({"agents":names.iter().map(|name| serde_json::json!({"agent":name,"status":"working","reported_at":90})).collect::<Vec<_>>(),"next_offset":next}),
            )?)
        };
        let old = page(&["alpha", "target"], None)?;
        let target_line = agent_status_record_lines(&old.agents[0], 40, Some(100)).len() + 1;
        let mut overview = OverviewView {
            agent_mode: true,
            agent_offset: 100,
            agent_loaded_offset: Some(100),
            agent_previous: vec![0],
            agent_scroll: target_line,
            agents: Some(old),
            ..OverviewView::default()
        };
        overview.update_agents(page(&["other"], None)?, 40, Some(100));
        assert_eq!(overview.agent_offset, 0);
        assert!(overview.agent_selection_scan.is_some());
        overview.update_agents(page(&["alpha"], Some(100))?, 40, Some(100));
        assert_eq!(overview.agent_offset, 100);
        overview.update_agents(page(&["target", "other"], None)?, 40, Some(100));
        assert_eq!(
            overview.agents.as_ref().expect("page").agents[0].agent,
            "target"
        );
        assert_eq!(overview.agent_scroll, 1);
        assert_eq!(overview.agent_previous, vec![0]);
        assert_eq!(overview.agent_loaded_offset, Some(100));
        let old_epoch = overview.shared_epoch;
        overview.shared_epoch = overview.shared_epoch.wrapping_add(1);
        overview.dirty = false;
        overview.accept_agent_fetch(old_epoch, Ok(page(&["obsolete"], None)?), 40, Some(100));
        assert!(overview.dirty);
        assert_eq!(
            overview.agents.as_ref().expect("page").agents[0].agent,
            "target"
        );
        overview.update_agents(page(&["other"], None)?, 40, Some(100));
        overview.fail_agent_selection("page failed".into());
        assert_eq!(overview.agent_offset, 100);
        assert_eq!(overview.agent_error.as_deref(), Some("page failed"));
        overview.update_agents(page(&["other"], None)?, 40, Some(100));
        overview.invalidate_work_fetch();
        overview.update_agents(page(&["other"], None)?, 40, Some(100));
        overview.update_agents(page(&["other"], None)?, 40, Some(100));
        assert!(overview
            .agent_error
            .as_deref()
            .is_some_and(|error| error.contains("c resets")));
        assert_eq!(overview.agent_offset, 100);
        overview.dirty = false;
        let mut view = View::new();
        view.overview = Some(overview);
        assert!(matches!(
            view.key(key(KeyCode::Char('c'))),
            Action::LoadOverview
        ));
        let overview = view.overview.as_ref().expect("overview");
        assert_eq!(overview.agent_offset, 0);
        assert!(overview.agent_error.is_none());
        Ok(())
    }

    #[test]
    fn agent_status_refresh_preserves_visible_agent_and_line() -> Result<()> {
        let old: AgentStatusPage = serde_json::from_value(serde_json::json!({
            "agents":[{"agent":"alpha","status":"ready","reported_at":90},
                      {"agent":"beta","status":"long status with enough text to wrap over several lines","reported_at":90}],
            "next_offset":null
        }))?;
        let new: AgentStatusPage = serde_json::from_value(serde_json::json!({
            "agents":[{"agent":"aardvark","status":null,"reported_at":null},
                      {"agent":"alpha","status":"a newly expanded status that wraps over several lines","reported_at":90},
                      {"agent":"beta","status":"short","reported_at":90}],
            "next_offset":null
        }))?;
        for width in [20, 80] {
            assert_eq!(
                agent_scroll_after_refresh(&old, &new, width, 0, Some(100)),
                0
            );
            let beta_start = agent_status_record_lines(&old.agents[0], width, Some(100)).len();
            let old_beta_count = agent_status_record_lines(&old.agents[1], width, Some(100)).len();
            let offset = old_beta_count.saturating_sub(1);
            let expected_start = new.agents[..2]
                .iter()
                .map(|agent| agent_status_record_lines(agent, width, Some(100)).len())
                .sum::<usize>();
            let new_beta_count = agent_status_record_lines(&new.agents[2], width, Some(100)).len();
            assert_eq!(
                agent_scroll_after_refresh(&old, &new, width, beta_start + offset, Some(100)),
                expected_start + offset.min(new_beta_count - 1)
            );
        }
        let mut overview = OverviewView {
            agent_offset: 100,
            agent_loaded_offset: Some(0),
            agent_scroll: 8,
            agents: Some(old),
            ..OverviewView::default()
        };
        overview.update_agents(new, 80, Some(100));
        assert_eq!(overview.agent_scroll, 0);
        assert_eq!(overview.agent_loaded_offset, Some(100));
        Ok(())
    }

    #[test]
    fn work_details_show_formatted_or_unknown_report_times() -> Result<()> {
        let mut project: ProjectRecord = serde_json::from_value(serde_json::json!({
            "id":"release", "description":"work", "status":"in_progress", "priority":1,
            "decision_count":0, "owners":null, "latest_update":null,
            "reported_at":100, "pending_decision":null
        }))?;
        let mut work: SharedWorkReport = serde_json::from_value(serde_json::json!({
            "id":1, "body":"work", "owners":null, "status":null, "update":null,
            "reported_at":100, "pending_decision":null
        }))?;
        let expected = format!(
            "Reported: {}",
            format_receipt_time(100).expect("valid timestamp")
        );
        assert!(project_detail_lines(&project, 80)
            .join("\n")
            .contains(&expected));
        assert!(shared_work_detail_text(&work).contains(&expected));
        project.reported_at = None;
        work.reported_at = Some(i64::MAX);
        assert!(project_detail_lines(&project, 80)
            .join("\n")
            .contains("Reported: unknown"));
        assert!(shared_work_detail_text(&work).contains("Reported: unknown"));
        Ok(())
    }

    #[test]
    fn project_rows_align_priority_and_keep_state_and_freshness_visible() -> Result<()> {
        let project: ProjectRecord = serde_json::from_value(serde_json::json!({
            "id":"long-project-identifier-123456", "description":"work", "status":"in_progress", "priority":5,
            "decision_count":0, "owners":null, "latest_update":null, "reported_at":100, "pending_decision":null
        }))?;
        let narrow = project_row(&project, true, "fresh", 40);
        assert!(narrow.starts_with(">   5"), "{narrow}");
        assert!(narrow.contains("in progress · fresh"), "{narrow}");
        assert!(!narrow.contains("priority"));
        assert!(UnicodeWidthStr::width(narrow.as_str()) <= 40);
        let wide = project_row(&project, false, "stale", 100);
        assert!(
            wide.contains(&project.id) && wide.contains("in progress · stale"),
            "{wide}"
        );
        assert!(project_detail_lines(&project, 40)
            .join("\n")
            .contains(&project.id));
        let projects: Vec<ProjectRecord> = serde_json::from_value(serde_json::json!([
            {"id":"one","description":"first","status":"in_progress","priority":5,"decision_count":0},
            {"id":"two","description":"second","status":"blocked","priority":2,"decision_count":0}
        ]))?;
        let mut view = View::new();
        view.overview = Some(OverviewView {
            project_mode: true,
            projects: Some(projects),
            ..OverviewView::default()
        });
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(100, 30))?;
        display(&mut screen, &mut view)?;
        let rendered = screen
            .backend()
            .buffer()
            .content
            .chunks(100)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(rendered.matches("Priority").count(), 1, "{rendered}");
        assert!(
            rendered.contains("one — in progress") && rendered.contains("two — blocked"),
            "{rendered}"
        );
        Ok(())
    }

    #[test]
    fn project_description_summary_fits_display_cells_without_splitting_graphemes() -> Result<()> {
        let short = "Cafe\u{301} 鳥";
        assert_eq!(
            project_description_row(short, 40),
            format!("          {short}")
        );
        let long = format!("{}e\u{301} tail", "鳥".repeat(30));
        let summary = project_description_row(&long, 40);
        assert!(UnicodeWidthStr::width(summary.as_str()) <= 40, "{summary}");
        assert!(summary.ends_with('…'), "{summary}");
        let accented = format!("{}e\u{301} tail", "鳥".repeat(14));
        let summary = project_description_row(&accented, 40);
        assert!(UnicodeWidthStr::width(summary.as_str()) <= 40, "{summary}");
        assert!(!summary.contains("e…"), "{summary}");
        let projects: Vec<ProjectRecord> = serde_json::from_value(serde_json::json!([
            {"id":"one","description":long,"status":"in_progress","priority":5,"decision_count":0},
            {"id":"two","description":"second","status":"blocked","priority":2,"decision_count":0}
        ]))?;
        let mut view = View::new();
        view.overview = Some(OverviewView {
            project_mode: true,
            projects: Some(projects),
            ..OverviewView::default()
        });
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 24))?;
        display(&mut screen, &mut view)?;
        let rendered = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            rendered.contains("two — blocked") && rendered.contains("Project: one"),
            "{rendered}"
        );
        Ok(())
    }

    #[test]
    fn freshness_boundary_and_unknown_clock_are_explicit() {
        assert_eq!(
            work_freshness(Some(100), Some(109), 10),
            WorkFreshness::Fresh
        );
        assert_eq!(
            work_freshness(Some(100), Some(110), 10),
            WorkFreshness::Stale
        );
        assert_eq!(
            work_freshness(Some(110), Some(110), 10),
            WorkFreshness::Fresh
        );
        assert_eq!(work_freshness(None, Some(110), 10), WorkFreshness::Unknown);
        assert_eq!(
            work_freshness(Some(111), Some(110), 10),
            WorkFreshness::Unknown
        );
        assert_eq!(work_freshness(Some(100), None, 10), WorkFreshness::Unknown);
    }

    fn request(recommendation: Option<usize>, count: usize) -> PendingRequest {
        PendingRequest {
            id: 42,
            received_at: None,
            importance: 0,
            deferred: false,
            pending_count: None,
            total_count: None,
            due_count: None,
            project_id: None,
            project_description: None,
            operator_seen: None,
            request: DecisionRequest {
                identity: "test".into(),
                agent: "agent".into(),
                question: "Choose".into(),
                explanation: None,
                context: None,
                action_detail: None,
                activity: None,
                options: (0..count).map(|i| format!("option {i}")).collect(),
                importance: 0,
                recommendation,
                reason: recommendation.map(|_| "reason".into()),
            },
        }
    }

    #[test]
    fn configured_linked_reply_is_contextual_and_keeps_editors_isolated() -> Result<()> {
        let mut view = View::new();
        view.keybindings = serde_json::from_value(serde_json::json!({"linked_reply":"F10"}))?;
        view.update_request_page(RequestPage {
            requests: vec![request(None, 0)],
            next_offset: None,
            newest_id: None,
        });
        let mut screen = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 24))?;
        let rendered = |screen: &Terminal<ratatui::backend::TestBackend>| {
            screen
                .backend()
                .buffer()
                .content
                .chunks(100)
                .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n")
        };
        display_queue_at(&mut screen, &mut view, Some(100))?;
        assert!(rendered(&screen).contains("F10 Reply"));
        assert!(matches!(view.key(key(KeyCode::Char('f'))), Action::None));
        view.key(key(KeyCode::F(10)));
        assert!(view.composer.as_ref().is_some_and(|c| c.followup.is_some()));
        view.composer = None;
        let notice: NoticePage = serde_json::from_value(serde_json::json!({
            "notices":[{"id":7,"notice":{"identity":"n7","agent":"agent","work":"work","result":"done"},"dismissed":false}],"next_offset":null
        }))?;
        view.notice_view = true;
        view.update_notices(notice);
        display_queue_at(&mut screen, &mut view, Some(100))?;
        assert!(rendered(&screen).contains("F10 Reply"));
        assert!(matches!(view.key(key(KeyCode::Char('f'))), Action::None));
        view.key(key(KeyCode::F(10)));
        assert!(view.composer.as_ref().is_some_and(|c| c.followup.is_some()));
        view.key(key(KeyCode::Char('x')));
        let fields = view
            .composer
            .as_ref()
            .expect("follow-up draft")
            .fields
            .clone();
        view.key(key(KeyCode::F(10)));
        assert_eq!(
            view.composer.as_ref().expect("follow-up draft").fields,
            fields
        );
        view.composer = None;
        view.notice_view = false;
        view.inbox_view = true;
        view.update_inbox(serde_json::from_value(serde_json::json!({"messages":[{
            "id":9,"message":{"identity":"m9","channel":"team","sender":"agent",
            "target":{"kind":"participant","name":"operator"},"body":"hello","expects_reply":true}
        }],"next_offset":null}))?);
        assert!(matches!(view.key(key(KeyCode::F(10))), Action::None));
        view.key(key(KeyCode::Char('r')));
        assert!(view
            .composer
            .as_ref()
            .is_some_and(|c| c.reply_to == Some(9)));
        assert_eq!(view.keybindings.label("linked_reply"), "F10");
        Ok(())
    }

    #[tokio::test]
    async fn proposal_editor_operation_round_trips_through_storage() -> Result<()> {
        use crate::storage::Storage;
        let directory =
            std::env::temp_dir().join(format!("aviary-editor-proposal-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let storage = Storage::open(path.to_str().expect("temporary path is UTF-8")).await?;
        storage
            .handle(serde_json::from_value(
                serde_json::json!({"op":"join_all","participant":"agent"}),
            )?)
            .await?;
        let mut pending = request(None, 2);
        pending.id = storage
            .handle(Operation::Submit {
                request: pending.request.clone(),
            })
            .await?["id"]
            .as_i64()
            .expect("decision id");
        let id = pending.id;
        let mut view = View::new();
        view.update_request_page(RequestPage {
            requests: vec![pending],
            next_offset: None,
            newest_id: None,
        });
        view.key(key(KeyCode::Char('Z')));
        view.paste(" revised");
        for _ in 0..7 {
            view.key(key(KeyCode::Enter));
        }
        let composer = view.composer.as_ref().expect("proposal draft");
        let draft = composer.proposal.as_ref().expect("proposal state");
        let page_count = proposal_review_pages(draft, &composer.fields, Some(id)).len();
        for _ in 1..page_count {
            view.key(key(KeyCode::Enter));
        }
        let operation = match view.key(key(KeyCode::Enter)) {
            Action::SendFollowup(op) => serde_json::to_value(op)?,
            _ => panic!("proposal should submit after review"),
        };
        let receipt = storage
            .handle(serde_json::from_value(operation.clone())?)
            .await?;
        let message_id = receipt["id"].as_i64().expect("message id");
        let inbox = storage
            .handle(serde_json::from_value(
                serde_json::json!({"op":"inbox","participant":"agent"}),
            )?)
            .await?;
        let message = &inbox["messages"][0]["message"];
        let body = message["body"].as_str().expect("proposal body");
        let proposal: serde_json::Value = serde_json::from_str(
            body.strip_prefix("Aviary decision revision proposal v1:\n")
                .expect("proposal marker"),
        )?;
        assert_eq!(proposal["question"], "Choose revised");
        assert_eq!(
            proposal["options"],
            serde_json::json!(["option 0", "option 1"])
        );
        let link = storage
            .handle(serde_json::from_value(
                serde_json::json!({"op":"get_followup","id":message_id}),
            )?)
            .await?;
        assert_eq!(link["source"]["id"], id);
        storage
            .handle(serde_json::from_value(
                serde_json::json!({"op":"answer","id":id,"index":0}),
            )?)
            .await?;
        assert_eq!(
            storage.handle(serde_json::from_value(operation)?).await?["id"],
            message_id
        );
        drop(storage);
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[test]
    fn proposal_editor_requires_full_review_and_retries_unchanged() -> Result<()> {
        let mut view = View::new();
        let original = request(None, 2);
        let id = original.id;
        view.update_request_page(RequestPage {
            requests: vec![original],
            next_offset: None,
            newest_id: None,
        });
        view.request_review_required = true;
        view.key(key(KeyCode::Char('Z')));
        assert!(view.composer.is_none());
        view.key(key(KeyCode::Enter));
        view.key(key(KeyCode::Char('Z')));
        assert!(view.composer.as_ref().is_some_and(|c| c.proposal.is_some()));
        for _ in 0..7 {
            assert!(matches!(view.key(key(KeyCode::Enter)), Action::Redraw));
        }
        let composer = view.composer.as_ref().expect("proposal draft");
        let draft = composer.proposal.as_ref().expect("proposal state");
        assert_eq!(draft.stage, 7);
        let pages = proposal_review_pages(draft, &composer.fields, Some(id));
        assert!(pages.concat().contains(&format!("Decision: #{id}")));
        assert!(pages.concat().contains("option 0"));
        let mut screen = ratatui::Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
        for index in 0..pages.len() {
            view.composer
                .as_mut()
                .expect("composer")
                .proposal
                .as_mut()
                .expect("proposal")
                .review_page = index;
            display(&mut screen, &mut view)?;
            let screen_text: String = screen
                .backend()
                .buffer()
                .content
                .iter()
                .map(|cell| cell.symbol())
                .collect();
            let compact_screen: String =
                screen_text.chars().filter(|c| !c.is_whitespace()).collect();
            let compact_page: String = pages[index]
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            assert!(
                compact_screen.contains(&compact_page),
                "review page {index} must fit the narrow screen"
            );
            assert!(screen_text.contains("Enter"));
        }
        view.composer
            .as_mut()
            .expect("composer")
            .proposal
            .as_mut()
            .expect("proposal")
            .review_page = 0;
        for _ in 1..pages.len() {
            assert!(matches!(view.key(key(KeyCode::Enter)), Action::Redraw));
        }
        let sent = match view.key(key(KeyCode::Enter)) {
            Action::SendFollowup(op) => serde_json::to_value(op)?,
            _ => panic!("final confirmation must submit"),
        };
        assert_eq!(sent["op"], "propose_decision_revision");
        assert_eq!(sent["decision_id"], id);
        assert_eq!(
            sent["proposal"]["options"],
            serde_json::json!(["option 0", "option 1"])
        );
        view.composer.as_mut().expect("proposal draft").error = Some("unconfirmed".into());
        view.paste("changed");
        let retry = match view.key(key(KeyCode::Enter)) {
            Action::SendFollowup(op) => serde_json::to_value(op)?,
            _ => panic!("retry must submit"),
        };
        assert_eq!(sent, retry);
        view.composer.as_mut().expect("proposal draft").error =
            Some("Rejected: request already answered".into());
        assert!(matches!(view.key(key(KeyCode::Enter)), Action::None));
        Ok(())
    }

    #[test]
    fn proposal_editor_rejects_invalid_fields_without_losing_draft() -> Result<()> {
        let mut view = View::new();
        view.update_request_page(RequestPage {
            requests: vec![request(None, 1)],
            next_offset: None,
            newest_id: None,
        });
        view.key(key(KeyCode::Char('Z')));
        let draft = view
            .composer
            .as_mut()
            .expect("composer")
            .proposal
            .as_mut()
            .expect("proposal");
        draft.fields[4] = "not an array".into();
        for _ in 0..7 {
            view.key(key(KeyCode::Enter));
        }
        let draft = view
            .composer
            .as_ref()
            .expect("composer")
            .proposal
            .as_ref()
            .expect("proposal");
        assert_eq!(draft.stage, 6);
        assert!(draft.validation_error.is_some());
        assert_eq!(draft.fields[4], "not an array");
        Ok(())
    }

    #[test]
    fn configured_clarify_is_contextual_and_preserves_draft() -> Result<()> {
        let mut view = View::new();
        view.keybindings = serde_json::from_value(serde_json::json!({"clarify":"F10"}))?;
        view.update_request_page(RequestPage {
            requests: vec![request(None, 0)],
            next_offset: None,
            newest_id: None,
        });
        let mut screen = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 24))?;
        display_queue_at(&mut screen, &mut view, Some(100))?;
        let rendered: String = screen
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(rendered.contains("F10 clarify"));
        assert!(matches!(view.key(key(KeyCode::Char('C'))), Action::None));
        view.key(key(KeyCode::F(10)));
        assert!(view.composer.as_ref().is_some_and(|c| c.clarification));
        view.key(key(KeyCode::Char('x')));
        let fields = view
            .composer
            .as_ref()
            .expect("clarification draft")
            .fields
            .clone();
        view.key(key(KeyCode::F(10)));
        assert_eq!(
            view.composer.as_ref().expect("clarification draft").fields,
            fields
        );
        view.composer = None;
        view.notice_view = true;
        assert!(matches!(view.key(key(KeyCode::F(10))), Action::None));
        Ok(())
    }

    #[test]
    fn configured_defer_and_dismiss_are_specific_to_their_queues() -> Result<()> {
        let mut view = View::new();
        view.keybindings =
            serde_json::from_value(serde_json::json!({"defer":"F11","dismiss":"F12"}))?;
        view.update_request_page(RequestPage {
            requests: vec![request(None, 0)],
            next_offset: None,
            newest_id: None,
        });
        assert!(matches!(view.key(key(KeyCode::Char('d'))), Action::None));
        assert!(matches!(view.key(key(KeyCode::F(12))), Action::None));
        assert!(matches!(
            view.key(key(KeyCode::F(11))),
            Action::Submit(Operation::DeferDecision { id: 42, .. })
        ));
        view.notice_view = true;
        view.update_notices(serde_json::from_value(serde_json::json!({"notices":[{
            "id":7,"notice":{"identity":"n7","agent":"a","work":"w","result":"done"},"dismissed":false
        }],"next_offset":null}))?);
        assert!(matches!(view.key(key(KeyCode::Char('d'))), Action::None));
        assert!(matches!(view.key(key(KeyCode::F(11))), Action::None));
        assert!(matches!(
            view.key(key(KeyCode::F(12))),
            Action::Submit(Operation::DismissNotice { id: 7 })
        ));
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(100, 24))?;
        display_queue_at(&mut screen, &mut view, Some(100))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(100)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(output.contains("F12 dismiss"), "{output}");
        view.keybindings = serde_json::from_value(serde_json::json!({"defer":"F11"}))?;
        assert!(matches!(
            view.key(key(KeyCode::Char('d'))),
            Action::Submit(Operation::DismissNotice { id: 7 })
        ));
        view.notice_view = false;
        view.keybindings = serde_json::from_value(serde_json::json!({"dismiss":"F12"}))?;
        assert!(matches!(
            view.key(key(KeyCode::Char('d'))),
            Action::Submit(Operation::DeferDecision { id: 42, .. })
        ));
        view.keybindings =
            serde_json::from_value(serde_json::json!({"defer":"F11","dismiss":"F12"}))?;
        view.editing = true;
        view.custom = "draft".into();
        view.key(key(KeyCode::F(11)));
        view.key(key(KeyCode::F(12)));
        assert_eq!(view.custom, "draft");
        assert!(view.editing);
        Ok(())
    }

    #[test]
    fn priority_filter_changes_and_clears_without_mutating_drafts() {
        let mut view = View::new();
        view.requests = vec![request(None, 1)];
        view.request_loaded = true;
        view.request_offset = 10;
        view.request_previous = vec![0];
        assert!(matches!(view.key(key(KeyCode::Char('F'))), Action::Redraw));
        assert!(view.filter_edit);
        assert!(matches!(
            view.key(key(KeyCode::Char('1'))),
            Action::ReloadRequests
        ));
        assert_eq!(view.request_filter, Some(1));
        assert!(
            view.request_offset == 0 && view.request_previous.is_empty() && !view.request_loaded
        );
        assert!(matches!(view.key(key(KeyCode::Char('F'))), Action::Redraw));
        assert!(matches!(
            view.key(key(KeyCode::Char('a'))),
            Action::ReloadRequests
        ));
        assert_eq!(view.request_filter, None);
        view.requests = vec![request(None, 0)];
        view.request_loaded = true;
        view.editing = true;
        view.custom = "draft".into();
        view.custom_cursor = 5;
        view.key(key(KeyCode::Char('F')));
        assert_eq!(view.custom, "draftF");
        assert!(view.editing && !view.filter_edit);
        view.key(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL));
        assert!(view.suspended_answer.is_some() && !view.editing);
        assert!(matches!(view.key(key(KeyCode::Char('F'))), Action::Redraw));
        assert!(!view.filter_edit && view.request_filter.is_none());
        view.key(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL));
        assert_eq!(view.custom, "draftF");
        assert_eq!(view.current().map(|item| item.id), Some(42));
    }

    #[test]
    fn history_marks_only_loaded_record_snapshot() {
        let mut view = View::new();
        view.history = Some(HistoryView::new(HistoryKind::Notice, 12));
        assert!(matches!(
            view.key(key(KeyCode::Char('V'))),
            Action::LoadHistory
        ));
        assert!(matches!(view.key(key(KeyCode::Char('S'))), Action::None));
        let history = view.history.as_mut().expect("history");
        history.loading = false;
        history.operator_seen = Some(crate::protocol::OperatorSeen {
            revision: 4,
            seen_revision: Some(2),
        });
        assert!(matches!(
            view.key(key(KeyCode::Char('S'))),
            Action::MarkSeen(HistoryKind::Notice, 12, 4)
        ));
        view.connection_unavailable = true;
        assert!(matches!(view.key(key(KeyCode::Char('S'))), Action::None));
    }

    #[test]
    fn group_marks_the_selected_original_only() -> Result<()> {
        let page: GroupPage = serde_json::from_value(serde_json::json!({"id":1,"members":[
            {"id":1,"request":{"identity":"a","agent":"a","question":"Q","options":[]},"answer":null,"operator_seen":{"revision":2,"seen_revision":1}},
            {"id":2,"request":{"identity":"b","agent":"b","question":"Q","options":[]},"answer":null,"operator_seen":{"revision":3,"seen_revision":null}}
        ],"next_offset":null}))?;
        let mut view = View::new();
        view.group = Some(GroupView {
            id: 1,
            offset: 0,
            previous: Vec::new(),
            selected: 1,
            page: Some(page),
            loading: false,
            needs_load: false,
            epoch: 0,
            error: None,
            select_last: false,
            wrap_scan: None,
        });
        assert!(matches!(
            view.key(key(KeyCode::Char('S'))),
            Action::MarkSeen(HistoryKind::Decision, 2, 3)
        ));
        view.connection_unavailable = true;
        assert!(matches!(view.key(key(KeyCode::Char('S'))), Action::None));
        Ok(())
    }

    #[test]
    fn group_navigation_wraps_across_pages_and_keeps_selection() -> Result<()> {
        let page = |ids: &[i64], next: Option<usize>| -> Result<GroupPage> {
            let members = ids.iter().map(|id| serde_json::json!({"id":id,"request":{"identity":format!("id{id}"),"agent":"a","question":"Q","options":[]},"answer":null})).collect::<Vec<_>>();
            Ok(serde_json::from_value(
                serde_json::json!({"id":1,"members":members,"next_offset":next}),
            )?)
        };
        let mut view = View::new();
        view.group = Some(GroupView {
            id: 1,
            offset: 0,
            previous: vec![],
            selected: 0,
            page: Some(page(&[], None)?),
            loading: false,
            needs_load: false,
            epoch: 0,
            error: None,
            select_last: false,
            wrap_scan: None,
        });
        assert!(matches!(view.key(key(KeyCode::Up)), Action::Redraw));
        assert_eq!(view.group.as_ref().expect("group").selected, 0);
        view.group.as_mut().expect("group").page = Some(page(&[1], None)?);
        assert!(matches!(view.key(key(KeyCode::Down)), Action::Redraw));
        assert_eq!(view.group.as_ref().expect("group").selected, 0);
        view.group.as_mut().expect("group").page = Some(page(&[1, 2], Some(2))?);
        assert!(matches!(view.key(key(KeyCode::Up)), Action::LoadGroup));
        let group = view.group.as_mut().expect("group");
        assert_eq!(group.offset, 2);
        group.accept_page(page(&[3, 4], Some(4))?);
        assert_eq!(group.offset, 4);
        assert!(group.loading && group.needs_load);
        group.accept_page(page(&[5, 6], None)?);
        assert_eq!(
            group
                .page
                .as_ref()
                .and_then(|p| p.members.get(group.selected))
                .map(|m| m.id),
            Some(6)
        );
        assert_eq!(group.previous, vec![0, 2]);
        assert!(group.wrap_scan.is_none());
        assert!(matches!(view.key(key(KeyCode::Down)), Action::LoadGroup));
        let group = view.group.as_mut().expect("group");
        assert_eq!(group.offset, 0);
        group.accept_page(page(&[1, 2], Some(2))?);
        assert!(matches!(view.key(key(KeyCode::Up)), Action::LoadGroup));
        let epoch = view.group.as_ref().expect("group").epoch;
        assert!(matches!(
            view.key(key(KeyCode::Char('?'))),
            Action::LoadGroup
        ));
        let group = view.group.as_ref().expect("group");
        assert_eq!(group.offset, 0);
        assert!(group.epoch > epoch && group.wrap_scan.is_none());
        let group = view.group.as_mut().expect("group");
        group.wrap_scan = Some(0);
        group.accept_page(page(&[], None)?);
        assert!(group.wrap_scan.is_none() && group.page.is_none());
        assert!(group
            .error
            .as_deref()
            .is_some_and(|error| error.contains("changed")));
        group.wrap_scan = Some(999);
        group.accept_page(page(&[1], Some(2))?);
        assert!(group.wrap_scan.is_none());
        assert!(group
            .error
            .as_deref()
            .is_some_and(|error| error.contains("1000 pages")));
        Ok(())
    }

    #[test]
    fn search_navigation_wraps_across_cursor_pages() {
        let cursor = |id| SearchCursor {
            kind: HistoryKind::Decision,
            id,
        };
        let page = |ids: &[i64], next: Option<SearchCursor>| SearchPage {
            items: ids
                .iter()
                .map(|id| SearchItem {
                    kind: HistoryKind::Decision,
                    id: *id,
                    sender: "agent".into(),
                    body: format!("item {id}"),
                    context: String::new(),
                })
                .collect(),
            next_after: next,
        };
        let mut view = View::new();
        view.search = Some(SearchView {
            query: "item".into(),
            page: Some(page(&[], None)),
            ..SearchView::default()
        });
        assert!(matches!(view.key(key(KeyCode::Up)), Action::Redraw));
        assert_eq!(view.search.as_ref().expect("search").selected, 0);
        view.search.as_mut().expect("search").page = Some(page(&[1, 2], Some(cursor(2))));
        assert!(matches!(view.key(key(KeyCode::Up)), Action::LoadSearch(_, Some(c)) if c.id == 2));
        let search = view.search.as_mut().expect("search");
        assert_eq!(
            search
                .accept_page(page(&[3, 4], Some(cursor(4))))
                .map(|c| c.id),
            Some(4)
        );
        assert!(search.loading);
        assert!(search.accept_page(page(&[5, 6], None)).is_none());
        assert_eq!(
            search
                .page
                .as_ref()
                .and_then(|p| p.items.get(search.selected))
                .map(|item| item.id),
            Some(6)
        );
        assert!(search.wrap_scan.is_none());
        assert!(matches!(
            view.key(key(KeyCode::Down)),
            Action::LoadSearch(_, None)
        ));
        view.search
            .as_mut()
            .expect("search")
            .accept_page(page(&[1, 2], Some(cursor(2))));
        assert!(matches!(
            view.key(key(KeyCode::Up)),
            Action::LoadSearch(_, Some(_))
        ));
        assert!(matches!(
            view.key(key(KeyCode::Char('?'))),
            Action::LoadSearch(_, None)
        ));
        let search = view.search.as_mut().expect("search");
        assert!(search.wrap_scan.is_none() && search.after.is_none() && search.loading);
        search.wrap_scan = Some(0);
        assert!(search.accept_page(page(&[], None)).is_none());
        assert!(search
            .error
            .as_deref()
            .is_some_and(|s| s.contains("changed")));
        search.wrap_scan = Some(999);
        assert!(search.accept_page(page(&[1], Some(cursor(1)))).is_none());
        assert!(search
            .error
            .as_deref()
            .is_some_and(|s| s.contains("1000 pages")));
    }

    #[test]
    fn paste_cancels_last_page_scans_without_editing() {
        let mut view = View::new();
        view.search = Some(SearchView {
            query: "original".into(),
            wrap_scan: Some(1),
            loading: true,
            ..SearchView::default()
        });
        assert!(
            matches!(view.paste("pasted"), Action::LoadSearch(query, None) if query == "original")
        );
        let search = view.search.as_ref().expect("search");
        assert_eq!(search.query, "original");
        assert!(search.wrap_scan.is_none() && search.loading);

        view.search = None;
        view.overview = Some(OverviewView {
            shared_mode: true,
            shared_offset: 20,
            shared_wrap_scan: Some(1),
            ..OverviewView::default()
        });
        assert!(matches!(view.paste("pasted"), Action::LoadOverview));
        let overview = view.overview.as_ref().expect("overview");
        assert!(overview.shared_wrap_scan.is_none() && overview.shared_offset == 0);

        view.overview = None;
        view.wrap_scan = Some((WrapQueue::Decisions, 1));
        view.request_offset = 20;
        assert!(matches!(view.paste("pasted"), Action::ReloadRequests));
        assert!(view.wrap_scan.is_none() && view.request_offset == 0);

        view.group = Some(GroupView {
            id: 1,
            offset: 20,
            previous: vec![0],
            selected: 0,
            page: None,
            loading: true,
            needs_load: false,
            epoch: 0,
            error: None,
            select_last: true,
            wrap_scan: Some(1),
        });
        assert!(matches!(view.paste("pasted"), Action::LoadGroup));
        let group = view.group.as_ref().expect("group");
        assert!(group.wrap_scan.is_none() && group.offset == 0 && group.needs_load);
    }

    #[test]
    fn single_page_search_wraps_without_opening_history() {
        let item = |id| SearchItem {
            kind: HistoryKind::Decision,
            id,
            sender: "agent".into(),
            body: format!("result {id}"),
            context: String::new(),
        };
        let mut view = View::new();
        view.search = Some(SearchView {
            page: Some(SearchPage {
                items: vec![item(1)],
                next_after: None,
            }),
            ..SearchView::default()
        });
        for code in [KeyCode::Up, KeyCode::Down] {
            assert!(matches!(view.key(key(code)), Action::Redraw));
            assert_eq!(view.search.as_ref().expect("search").selected, 0);
        }
        let search = view.search.as_mut().expect("search");
        search.page.as_mut().expect("page").items.push(item(2));
        assert!(matches!(view.key(key(KeyCode::Up)), Action::Redraw));
        let search = view.search.as_ref().expect("search");
        assert_eq!(
            search.page.as_ref().expect("page").items[search.selected].id,
            2
        );
        assert!(matches!(view.key(key(KeyCode::Down)), Action::Redraw));
        let search = view.search.as_ref().expect("search");
        assert_eq!(
            search.page.as_ref().expect("page").items[search.selected].id,
            1
        );
        assert!(matches!(
            view.key(key(KeyCode::Enter)),
            Action::OpenHistory(HistoryKind::Decision, 1)
        ));
    }

    #[test]
    fn decision_and_notice_queues_omit_seen_badges() -> Result<()> {
        for width in [40, 100] {
            for seen_revision in [None, Some(1), Some(2)] {
                for unavailable in [false, true] {
                    let mut view = View::new();
                    let mut item = request(None, 1);
                    item.operator_seen = Some(crate::protocol::OperatorSeen {
                        revision: 2,
                        seen_revision,
                    });
                    view.update(vec![item]);
                    view.request_loaded = true;
                    view.connection_unavailable = unavailable;
                    let mut screen = Terminal::new(ratatui::backend::TestBackend::new(width, 24))?;
                    display_queue_at(&mut screen, &mut view, Some(100))?;
                    let rendered = screen
                        .backend()
                        .buffer()
                        .content
                        .iter()
                        .map(|c| c.symbol())
                        .collect::<String>();
                    for badge in ["[U]", "[S]", "[C]", "[?]"] {
                        assert!(!rendered.contains(badge), "{rendered}");
                    }
                    view.notice_view = true;
                    view.notice_loaded = true;
                    view.notices.push(serde_json::from_value(serde_json::json!({"id":5,"notice":{"identity":"n","agent":"a","work":"work","result":"done"},"dismissed":false,"operator_seen":{"revision":2,"seen_revision":seen_revision}}))?);
                    display_queue_at(&mut screen, &mut view, Some(100))?;
                    let rendered = screen
                        .backend()
                        .buffer()
                        .content
                        .iter()
                        .map(|c| c.symbol())
                        .collect::<String>();
                    for badge in ["[unseen]", "[seen]", "[changed]", "[?]"] {
                        assert!(!rendered.contains(badge), "{rendered}");
                    }
                    assert!(rendered.contains("#5"), "{rendered}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn inbox_and_notice_mark_only_selected_snapshot() -> Result<()> {
        let mut view = View::new();
        view.inbox_view = true;
        view.inbox_loaded = true;
        view.inbox.push(serde_json::from_value(serde_json::json!({"id":9,"message":{"identity":"m","channel":"team","sender":"a","target":{"kind":"participant","name":"operator"},"body":"hello"},"operator_seen":{"revision":3,"seen_revision":null}}))?);
        assert!(matches!(
            view.key(key(KeyCode::Char('S'))),
            Action::MarkSeen(HistoryKind::Message, 9, 3)
        ));
        view.connection_unavailable = true;
        assert!(matches!(view.key(key(KeyCode::Char('S'))), Action::Redraw));
        view.connection_unavailable = false;
        view.inbox_view = false;
        view.notice_view = true;
        view.notice_loaded = true;
        view.notices.push(serde_json::from_value(serde_json::json!({"id":5,"notice":{"identity":"n","agent":"a","work":"work","result":"done"},"dismissed":false,"operator_seen":{"revision":2,"seen_revision":1}}))?);
        assert!(matches!(
            view.key(key(KeyCode::Char('S'))),
            Action::MarkSeen(HistoryKind::Notice, 5, 2)
        ));
        Ok(())
    }

    #[test]
    fn opening_decision_marks_only_the_displayed_revision() {
        let mut view = View::new();
        let mut item = request(None, 1);
        item.operator_seen = Some(crate::protocol::OperatorSeen {
            revision: 7,
            seen_revision: None,
        });
        view.update(vec![item]);
        view.request_loaded = true;
        assert!(matches!(
            view.key(key(KeyCode::Char('c'))),
            Action::OpenDecisionDetail(Some((42, 7)))
        ));
        view.detail_page = None;
        view.resurfacing = true;
        assert!(matches!(
            view.key(key(KeyCode::Char('c'))),
            Action::OpenDecisionDetail(Some((42, 7)))
        ));
        view.resurfacing = false;
        view.detail_page = None;
        view.connection_unavailable = true;
        assert!(matches!(
            view.key(key(KeyCode::Char('c'))),
            Action::OpenDecisionDetail(None)
        ));
        view.detail_page = None;
        view.connection_unavailable = false;
        view.poll_error = Some("unavailable".into());
        assert!(matches!(
            view.key(key(KeyCode::Char('c'))),
            Action::OpenDecisionDetail(None)
        ));
    }

    #[test]
    fn grouped_target_stays_visible_with_long_context_in_narrow_pane() -> Result<()> {
        let mut view = View::new();
        let mut item = request(None, 1);
        item.request.question = "Large group".into();
        item.request.context = Some("x".repeat(12_000));
        item.pending_count = Some(2);
        item.total_count = Some(2);
        view.update(vec![item]);
        view.request_loaded = true;
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
        display_queue_at(&mut screen, &mut view, Some(100))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(output.contains("Large group"), "{output}");
        assert!(output.contains("Decision #42"), "{output}");
        assert!(output.contains("Enter answers #42 only"), "{output}");
        view.resurfacing = true;
        view.resurfacing_policy = Some((Some(60), 0, 0));
        view.requests.first_mut().expect("group fixture").due_count = Some(1);
        display_queue_at(&mut screen, &mut view, Some(100))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(output.contains("Decision #42"), "{output}");
        assert!(output.contains("a/Enter #42 only"), "{output}");
        Ok(())
    }

    #[test]
    fn receipt_labels_advance_and_keep_unknown_times_explicit() {
        assert_eq!(receipt_labels(Some(100), Some(105)).1, "5s");
        assert_eq!(receipt_labels(Some(100), Some(112)).1, "12s");
        assert_eq!(receipt_labels(Some(100), Some(950)).1, "14m 10s");
        assert_eq!(receipt_labels(None, Some(112)).1, "unknown");
        assert_eq!(receipt_labels(Some(113), Some(112)).1, "unknown");
        assert_eq!(receipt_labels(Some(100), None).1, "unknown");
        assert_eq!(
            format_receipt_time_with_offset(0, Some(19_800)).as_deref(),
            Some("1970-01-01 05:30:00 +05:30")
        );
        assert_eq!(
            format_receipt_time_with_offset(0, Some(-18_000)).as_deref(),
            Some("1969-12-31 19:00:00 -05:00")
        );
        assert_eq!(
            format_receipt_time_with_offset(0, None).as_deref(),
            Some("1970-01-01 00:00:00 +00:00")
        );
        assert_eq!(
            format_receipt_time_with_offset(0, Some(31)).as_deref(),
            Some("1970-01-01 00:00:00 +00:00")
        );
        assert_eq!(human_duration(90_061), "1d 1h 1m 1s");
        assert!(format_receipt_time_with_offset(i64::MAX, None).is_none());
    }

    #[test]
    fn local_receipt_offset_tracks_daylight_saving() -> Result<()> {
        const CHILD: &str = "AVIARY_RECEIPT_TZ_TEST";
        if std::env::var_os(CHILD).is_some() {
            assert_eq!(
                format_receipt_time(1_767_225_600).as_deref(),
                Some("2025-12-31 19:00:00 -05:00")
            );
            assert_eq!(
                format_receipt_time(1_782_864_000).as_deref(),
                Some("2026-06-30 20:00:00 -04:00")
            );
            return Ok(());
        }
        let status = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "client::tests::local_receipt_offset_tracks_daylight_saving",
            ])
            .env(CHILD, "1")
            .env("TZ", "EST5EDT,M3.2.0/2,M11.1.0/2")
            .status()?;
        assert!(status.success());
        Ok(())
    }

    #[test]
    fn work_age_filter_preserves_page_snapshot_and_rejects_mismatches() -> Result<()> {
        let valid = serde_json::json!({"independent":false,"as_of":1000,"stale_after":10,"items":[{"id":3,"body":"unknown","owners":null,"status":null,"update":null,"reported_at":null,"pending_decision":null}],"next_offset":null});
        let page = decode_attention_work_page(valid.clone(), false, 0, 1000, 10)?;
        assert_eq!(page.items[0].id, 3);
        assert!(decode_attention_work_page(valid.clone(), true, 0, 1000, 10).is_err());
        assert!(decode_attention_work_page(valid.clone(), false, 0, 1001, 10).is_err());
        let mut fresh = valid.clone();
        fresh["items"][0]["reported_at"] = serde_json::json!(991);
        assert!(decode_attention_work_page(fresh, false, 0, 1000, 10).is_err());
        let mut view = View::new();
        view.overview = Some(OverviewView {
            shared_mode: true,
            ..OverviewView::default()
        });
        let old_epoch = view.overview.as_ref().expect("overview").shared_epoch;
        assert!(matches!(
            view.key(key(KeyCode::Char('t'))),
            Action::LoadOverview
        ));
        let overview = view.overview.as_mut().expect("overview");
        assert!(overview.attention_work.is_some());
        assert_ne!(overview.shared_epoch, old_epoch);
        overview.dirty = false;
        overview.accept_shared_fetch(old_epoch, false, 0, Ok(page));
        assert!(overview.shared.is_none());
        assert!(overview.dirty);
        overview.dirty = false;
        overview.shared = Some(decode_attention_work_page(valid, false, 0, 1000, 10)?);
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
        display_shared_work(&mut screen, &mut view, Some(1000))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(output.contains("Stale/unknown") && output.contains("t age"));
        assert!(matches!(
            view.key(key(KeyCode::Char('t'))),
            Action::LoadOverview
        ));
        assert!(view
            .overview
            .as_ref()
            .expect("overview")
            .attention_work
            .is_none());
        Ok(())
    }

    #[test]
    fn work_state_filter_shows_blocked_and_unknown_without_retargeting() -> Result<()> {
        let valid = serde_json::json!({"independent":false,"items":[{"id":5,"body":"blocked","owners":null,"status":"blocked","update":"waiting","reported_at":100,"pending_decision":null},{"id":6,"body":"unknown","owners":null,"status":null,"update":null,"reported_at":null,"pending_decision":null}],"next_offset":null});
        let page = decode_attention_state_work_page(valid.clone(), false, 0)?;
        assert_eq!(page.items.len(), 2);
        assert!(decode_attention_state_work_page(valid.clone(), true, 0).is_err());
        let mut invalid = valid.clone();
        invalid["items"][0]["status"] = serde_json::json!("in_progress");
        assert!(decode_attention_state_work_page(invalid, false, 0).is_err());
        let mut view = View::new();
        view.overview = Some(OverviewView {
            shared_mode: true,
            attention_work: Some((100, 10)),
            ..OverviewView::default()
        });
        let old_epoch = view.overview.as_ref().expect("overview").shared_epoch;
        assert!(matches!(
            view.key(key(KeyCode::Char('B'))),
            Action::LoadOverview
        ));
        let overview = view.overview.as_mut().expect("overview");
        assert!(overview.attention_work_state && overview.attention_work.is_none());
        assert_ne!(overview.shared_epoch, old_epoch);
        overview.dirty = false;
        overview.shared = Some(page);
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
        display_shared_work(&mut screen, &mut view, Some(100))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            output.contains("Blocked/unknown") && output.contains("B state"),
            "{output}"
        );
        assert!(matches!(
            view.key(key(KeyCode::Char('B'))),
            Action::LoadOverview
        ));
        assert!(
            !view
                .overview
                .as_ref()
                .expect("overview")
                .attention_work_state
        );
        Ok(())
    }

    #[test]
    fn project_pane_finds_unknown_age_and_distinguishes_future_from_unreported() -> Result<()> {
        use ratatui::backend::TestBackend;
        let record = |id: &str, reported_at: Option<i64>| -> Result<ProjectRecord> {
            Ok(serde_json::from_value(
                serde_json::json!({"id":id,"description":"work","status":"blocked","priority":1,"decision_count":0,"reported_at":reported_at}),
            )?)
        };
        let mut view = View::new();
        view.stale_after = 10;
        view.projects_pane.focused = true;
        view.projects_pane.records = vec![
            record("stale", Some(0))?,
            record("unreported", None)?,
            record("future", Some(i64::MAX))?,
        ];
        view.projects_pane.selected_id = Some("stale".into());
        assert!(matches!(
            view.project_pane_key(key(KeyCode::Char('u'))),
            Some(Action::Redraw)
        ));
        assert_eq!(
            view.projects_pane.selected_id.as_deref(),
            Some("unreported")
        );
        assert!(matches!(
            view.project_pane_key(key(KeyCode::Char('u'))),
            Some(Action::Redraw)
        ));
        assert_eq!(view.projects_pane.selected_id.as_deref(), Some("future"));
        let mut screen = Terminal::new(TestBackend::new(40, 12))?;
        screen.draw(|frame| view.projects_pane.render(frame, frame.area(), 10, false))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            output.contains("2 unknown") && output.contains("u unknown"),
            "{output}"
        );
        let future_row = output
            .lines()
            .find(|line| line.contains("future"))
            .ok_or(crate::error::AppError::InvalidFrame)?;
        assert!(
            future_row.contains("unknown") && !future_row.contains("unreported"),
            "{output}"
        );
        assert!(
            output.contains("c completed") && output.contains("b blocked"),
            "{output}"
        );
        assert!(matches!(
            view.project_pane_key(key(KeyCode::Char('b'))),
            Some(Action::Redraw)
        ));
        assert_eq!(view.projects_pane.selected_id.as_deref(), Some("stale"));
        assert!(matches!(
            view.project_pane_key(key(KeyCode::Char('u'))),
            Some(Action::Redraw)
        ));
        assert_eq!(
            view.projects_pane.selected_id.as_deref(),
            Some("unreported")
        );
        view.projects_pane.focused = false;
        screen.draw(|frame| view.projects_pane.render(frame, frame.area(), 10, false))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(output.contains("P focus"), "{output}");
        Ok(())
    }

    #[test]
    fn shared_work_overview_shows_report_freshness_and_pages() -> Result<()> {
        let page: SharedWorkReportPage = serde_json::from_value(serde_json::json!({"items":[
            {"id":1,"body":"Reported","owners":["a","b"],"status":"blocked","update":"Waiting","reported_at":100,"pending_decision":7},
            {"id":2,"body":"Unreported","owners":null,"status":null,"update":null,"reported_at":null,"pending_decision":null}
        ],"next_offset":2}))?;
        let reported = page.items.first().expect("reported fixture");
        assert!(shared_work_summary(reported, Some(109), 10, 38).contains("blocked · fresh"));
        assert!(shared_work_summary(reported, Some(110), 10, 38).contains("blocked · stale"));
        let long: SharedWorkReport = serde_json::from_value(
            serde_json::json!({"id":1,"body":"鳥".repeat(100),"owners":["a"],"status":"blocked","update":"Waiting","reported_at":100,"pending_decision":null}),
        )?;
        let narrow = shared_work_summary(&long, Some(110), 10, 38);
        assert!(narrow.starts_with("blocked · stale") && narrow.ends_with('…'));
        assert!(UnicodeWidthStr::width(narrow.as_str()) <= 38);
        let detail = shared_work_detail_lines(reported, 80).join("\n");
        assert!(
            detail.contains("Owners: a, b")
                && detail.contains("Latest update: Waiting")
                && detail.contains("Pending decision: #7")
        );
        let unknown = page.items.get(1).expect("unreported fixture");
        assert!(shared_work_summary(unknown, Some(110), 10, 38).contains("unknown · unknown"));
        assert!(shared_work_detail_lines(unknown, 80)
            .join("\n")
            .contains("Owners: unknown"));
        let mut view = View::new();
        view.overview = Some(OverviewView::default());
        assert!(matches!(
            view.key(key(KeyCode::Char('s'))),
            Action::LoadOverview
        ));
        let overview = view.overview.as_mut().expect("overview fixture");
        overview.shared = Some(page);
        overview.dirty = false;
        assert!(view
            .overview
            .as_ref()
            .is_some_and(|overview| overview.shared_mode));
        assert!(matches!(view.key(key(KeyCode::Char('j'))), Action::Redraw));
        assert_eq!(
            view.overview
                .as_ref()
                .map(|overview| overview.shared_selected),
            Some(1)
        );
        assert!(matches!(
            view.key(key(KeyCode::Char('n'))),
            Action::LoadOverview
        ));
        assert_eq!(
            view.overview
                .as_ref()
                .map(|overview| overview.shared_offset),
            Some(2)
        );
        let overview = view.overview.as_mut().expect("overview fixture");
        overview.dirty = false;
        overview.update_shared(Ok(serde_json::from_value(serde_json::json!({"items":[{"id":3,"body":"next","owners":null,"status":null,"update":null,"reported_at":null,"pending_decision":null}],"next_offset":null}))?));
        assert!(matches!(
            view.key(key(KeyCode::Char('b'))),
            Action::LoadOverview
        ));
        assert_eq!(
            view.overview
                .as_ref()
                .map(|overview| overview.shared_offset),
            Some(0)
        );
        Ok(())
    }

    #[test]
    fn cross_page_recovery_renders_the_same_selected_detail() -> Result<()> {
        use ratatui::backend::TestBackend;
        let selected = serde_json::json!({"id":2,"body":"line0\nline1\nline2\nline3\nREAD-POSITION\nline5\nline6","owners":null,"status":"blocked","update":"waiting","reported_at":100,"pending_decision":7});
        let other = |id| serde_json::json!({"id":id,"body":"other","owners":null,"status":null,"update":null,"reported_at":null,"pending_decision":null});
        let page = |items, next, offset| {
            decode_work_page(
                serde_json::json!({"items":items,"next_offset":next}),
                false,
                offset,
            )
        };
        let mut view = View::new();
        view.overview = Some(OverviewView {
            shared_mode: true,
            shared: Some(page(vec![other(1), selected.clone()], None::<usize>, 0)?),
            shared_selected: 1,
            shared_detail_scroll: 4,
            ..OverviewView::default()
        });
        let mut screen = Terminal::new(TestBackend::new(80, 24))?;
        display_shared_work(&mut screen, &mut view, Some(110))?;
        let render = |screen: &Terminal<TestBackend>| {
            screen
                .backend()
                .buffer()
                .content
                .chunks(80)
                .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert!(render(&screen).contains("READ-POSITION"));
        let overview = view.overview.as_mut().expect("overview");
        overview.update_shared(Ok(page(vec![other(3), other(1)], Some(2), 0)?));
        overview.dirty = false;
        overview.update_shared(Ok(page(vec![selected], None, 2)?));
        display_shared_work(&mut screen, &mut view, Some(110))?;
        let output = render(&screen);
        assert!(output.contains("READ-POSITION"), "{output}");
        assert!(output.contains("Pending decision: #7"), "{output}");
        assert!(matches!(
            view.key(key(KeyCode::Char('H'))),
            Action::OpenHistory(HistoryKind::Decision, 7)
        ));
        Ok(())
    }

    #[test]
    fn work_selection_scan_stops_at_page_limit() -> Result<()> {
        let page = |id: i64, next: Option<usize>, offset| {
            decode_work_page(
                serde_json::json!({"items":[{"id":id,"body":"work","owners":null,"status":null,"update":null,"reported_at":null,"pending_decision":null}],"next_offset":next}),
                false,
                offset,
            )
        };
        let mut overview = OverviewView {
            shared_mode: true,
            shared: Some(page(42, None, 0)?),
            shared_detail_scroll: 4,
            ..OverviewView::default()
        };
        overview.update_shared(Ok(page(1, Some(1), 0)?));
        for offset in 1..1000 {
            assert_eq!(overview.shared_offset, offset);
            overview.dirty = false;
            overview.update_shared(Ok(page(1, Some(offset + 1), offset)?));
        }
        assert!(overview.shared_selection_scan.is_none());
        assert_eq!(overview.shared_offset, 0);
        assert_eq!(overview.shared_detail_scroll, 4);
        assert!(overview
            .shared_error
            .as_deref()
            .is_some_and(|error| error.contains("1000 pages")));
        assert_eq!(
            overview.shared.as_ref().expect("retained page").items[0].id,
            42
        );

        // The retry shares the original 1000-page budget instead of starting
        // a new budget, including when the first pass ends early.
        let mut retry = OverviewView {
            shared_mode: true,
            shared: Some(page(42, None, 0)?),
            ..OverviewView::default()
        };
        retry.update_shared(Ok(page(1, Some(1), 0)?));
        retry.dirty = false;
        retry.update_shared(Ok(page(1, None, 1)?));
        assert_eq!(retry.shared_offset, 0);
        for offset in 0..998 {
            assert_eq!(retry.shared_offset, offset);
            retry.dirty = false;
            retry.update_shared(Ok(page(1, Some(offset + 1), offset)?));
        }
        assert!(retry.shared_selection_scan.is_none());
        assert!(retry
            .shared_error
            .as_deref()
            .is_some_and(|error| error.contains("1000 pages")));
        assert_eq!(
            retry.shared.as_ref().expect("retained page").items[0].id,
            42
        );
        Ok(())
    }

    #[test]
    fn background_work_selection_scan_does_not_consume_history_input() -> Result<()> {
        let page = |ids: &[i64], next: Option<usize>, offset| -> Result<SharedWorkReportPage> {
            let items = ids.iter().map(|id| serde_json::json!({"id":id,"body":"work","owners":null,"status":null,"update":null,"reported_at":null,"pending_decision":7})).collect::<Vec<_>>();
            decode_work_page(
                serde_json::json!({"items":items,"next_offset":next}),
                false,
                offset,
            )
        };
        let mut view = View::new();
        view.overview = Some(OverviewView {
            shared_mode: true,
            shared: Some(page(&[1, 2], None, 0)?),
            shared_selected: 1,
            shared_detail_scroll: 4,
            ..OverviewView::default()
        });
        view.open_history(HistoryKind::Decision, 7);
        let overview = view.overview.as_mut().expect("overview");
        overview.update_shared(Ok(page(&[0, 1], Some(2), 0)?));
        assert!(overview.shared_selection_scan.is_some());
        assert!(matches!(view.key(key(KeyCode::Esc)), Action::CloseHistory));
        let overview = view.overview.as_mut().expect("overview");
        assert!(overview.shared_selection_scan.is_some());
        overview.dirty = false;
        overview.update_shared(Ok(page(&[2], None, 2)?));
        assert_eq!(
            (
                overview.shared_offset,
                overview.shared_selected,
                overview.shared_detail_scroll
            ),
            (2, 0, 4)
        );
        Ok(())
    }

    #[test]
    fn work_refresh_recovers_selection_across_pages() -> Result<()> {
        for independent in [false, true] {
            let page = |ids: &[i64], next: Option<usize>, offset| -> Result<SharedWorkReportPage> {
                let items = ids.iter().map(|id| if independent {
                    serde_json::json!({"work_key":format!("work-{id}"),"description":"work","owners":null,"status":null,"update":"waiting","reported_at":100,"pending_decision":7})
                } else {
                    serde_json::json!({"id":id,"body":"work","owners":null,"status":null,"update":null,"reported_at":null,"pending_decision":7})
                }).collect::<Vec<_>>();
                decode_work_page(
                    serde_json::json!({"items":items,"next_offset":next}),
                    independent,
                    offset,
                )
            };
            let mut overview = OverviewView {
                independent_mode: independent,
                shared_mode: true,
                shared: Some(page(&[1, 2], None, 0)?),
                shared_selected: 1,
                shared_detail_scroll: 4,
                shared_detail_anchor: (1, 2, 3),
                ..OverviewView::default()
            };
            overview.update_shared(Ok(page(&[0, 1], Some(2), 0)?));
            assert_eq!(overview.shared_offset, 2);
            assert!(overview.dirty && overview.shared_selection_scan.is_some());
            overview.dirty = false;
            overview.update_shared(Ok(page(&[2], None, 2)?));
            assert_eq!((overview.shared_offset, overview.shared_selected), (2, 0));
            assert_eq!(overview.shared_previous, vec![0]);
            assert_eq!(overview.shared_detail_scroll, 4);
            assert_eq!(overview.shared_detail_anchor, (1, 2, 3));

            // A deletion before the selected item can move it to an earlier page.
            overview.update_shared(Ok(page(&[], None, 2)?));
            assert_eq!(overview.shared_offset, 0);
            overview.dirty = false;
            overview.update_shared(Ok(page(&[1, 2], None, 0)?));
            assert_eq!((overview.shared_offset, overview.shared_selected), (0, 1));
            assert_eq!(overview.shared_detail_scroll, 4);

            // A second pass handles movement back into an already-read page,
            // even when the change hint is not delivered to this client.
            overview.update_shared(Ok(page(&[0, 1], Some(2), 0)?));
            overview.dirty = false;
            overview.update_shared(Ok(page(&[], None, 2)?));
            assert_eq!(overview.shared_offset, 0);
            assert!(overview.shared_selection_scan.is_some() && overview.dirty);
            overview.dirty = false;
            overview.update_shared(Ok(page(&[1, 2], None, 0)?));
            assert_eq!((overview.shared_offset, overview.shared_selected), (0, 1));
            assert_eq!(overview.shared_detail_scroll, 4);

            // If both passes miss, retain the prior selection and report
            // uncertainty rather than silently choosing a stale fallback.
            overview.update_shared(Ok(page(&[0, 1], Some(2), 0)?));
            overview.dirty = false;
            overview.update_shared(Ok(page(&[3], None, 2)?));
            overview.dirty = false;
            overview.update_shared(Ok(page(&[0, 1], Some(2), 0)?));
            overview.dirty = false;
            overview.update_shared(Ok(page(&[3], None, 2)?));
            assert_eq!((overview.shared_offset, overview.shared_selected), (0, 1));
            assert_eq!(overview.shared_detail_scroll, 4);
            assert!(overview
                .shared_error
                .as_deref()
                .is_some_and(|error| error.contains("could not be located")));

            overview.shared_selected = 1;
            overview.shared_detail_scroll = 5;
            overview.update_shared(Ok(page(&[0], Some(2), 0)?));
            let epoch = overview.shared_epoch;
            overview.dirty = false;
            overview.update_shared(Err(crate::error::AppError::Task("read failed".into())));
            assert_eq!(overview.shared_offset, 0);
            assert_eq!(overview.shared_detail_scroll, 5);
            assert_eq!(overview.shared_error.as_deref(), Some("read failed"));
            overview.update_shared(Ok(page(&[0], Some(2), 0)?));
            assert!(overview.cancel_selection_scan());
            assert!(overview.shared_epoch > epoch);
            assert_eq!(overview.shared_offset, 0);

            // A cancelled in-flight response cannot replace or restart the view.
            overview.shared_error = Some("cancelled".into());
            overview.dirty = false;
            overview.accept_shared_fetch(epoch, independent, 2, Ok(page(&[1], None, 2)?));
            assert!(!overview.dirty);
            assert_eq!(overview.shared_error.as_deref(), Some("cancelled"));

            // A change hint during a scan invalidates its in-flight page and
            // restarts from the original selected page, retaining its detail.
            let mut changing = OverviewView {
                independent_mode: independent,
                shared_mode: true,
                shared: Some(page(&[1, 2], None, 0)?),
                shared_selected: 1,
                shared_detail_scroll: 4,
                ..OverviewView::default()
            };
            changing.update_shared(Ok(page(&[0, 1], Some(2), 0)?));
            let scan_epoch = changing.shared_epoch;
            changing.invalidate_work_fetch();
            assert_eq!(changing.shared_offset, 0);
            assert!(changing.shared_selection_scan.is_none() && changing.dirty);
            changing.accept_shared_fetch(scan_epoch, independent, 2, Ok(page(&[2], None, 2)?));
            assert_eq!(changing.shared_selected, 1);
            assert_eq!(changing.shared_detail_scroll, 4);
            assert!(changing.dirty);
            changing.dirty = false;
            changing.update_shared(Ok(page(&[0, 1], Some(2), 0)?));
            changing.dirty = false;
            changing.update_shared(Ok(page(&[2], None, 2)?));
            assert_eq!(
                (
                    changing.shared_offset,
                    changing.shared_selected,
                    changing.shared_detail_scroll
                ),
                (2, 0, 4)
            );
        }
        Ok(())
    }

    #[test]
    fn shared_work_refresh_handles_shift_and_failed_reads() -> Result<()> {
        let page = |ids: &[i64]| -> Result<SharedWorkReportPage> {
            let items = ids.iter().map(|id| serde_json::json!({"id":id,"body":"work","owners":null,"status":null,"update":null,"reported_at":null,"pending_decision":null})).collect::<Vec<_>>();
            Ok(serde_json::from_value(
                serde_json::json!({"items":items,"next_offset":null}),
            )?)
        };
        let mut overview = OverviewView {
            shared: Some(page(&[1, 2])?),
            shared_selected: 1,
            shared_detail_scroll: 4,
            ..OverviewView::default()
        };
        overview.update_shared(Ok(page(&[2, 3])?));
        assert_eq!(overview.shared_selected, 0);
        assert_eq!(overview.shared_detail_scroll, 4);
        overview.update_shared(Ok(page(&[3])?));
        assert_eq!(overview.shared_detail_scroll, 0);
        overview.shared_detail_scroll = 4;
        overview.update_shared(Err(crate::error::AppError::Task("read failed".into())));
        assert!(overview.shared.is_some());
        assert_eq!(overview.shared_error.as_deref(), Some("read failed"));
        overview.update_shared(Ok(page(&[2, 3])?));
        assert_eq!(overview.shared_selected, 1);
        assert_eq!(overview.shared_detail_scroll, 4);
        assert!(overview.shared_error.is_none());
        overview.shared_offset = 100;
        overview.shared_previous.push(0);
        overview.update_shared(Ok(page(&[])?));
        assert_eq!(overview.shared_offset, 0);
        assert!(overview.dirty && overview.shared_selection_scan.is_some());
        overview.dirty = false;
        overview.update_shared(Ok(page(&[2, 3])?));
        assert_eq!(overview.shared_selected, 1);
        assert!(overview.shared_selection_scan.is_none() && overview.shared_error.is_none());
        Ok(())
    }

    #[test]
    fn work_navigation_wraps_pages_and_preserves_selected_detail() -> Result<()> {
        for independent in [false, true] {
            let page = |start: i64, next: Option<usize>| -> Result<SharedWorkReportPage> {
                let items = (start..start + 2).map(|id| {
                    if independent {
                        serde_json::json!({"work_key":format!("work-{id}"),"description":format!("detail {id}"),"owners":null,"status":null,"update":"waiting","reported_at":100,"pending_decision":null})
                    } else {
                        serde_json::json!({"id":id,"body":format!("detail {id}"),"owners":null,"status":null,"update":"waiting","reported_at":100,"pending_decision":null})
                    }
                }).collect::<Vec<_>>();
                decode_work_page(
                    serde_json::json!({"items":items,"next_offset":next}),
                    independent,
                    start.saturating_sub(1) as usize,
                )
            };
            let mut view = View::new();
            view.overview = Some(OverviewView {
                shared_mode: true,
                independent_mode: independent,
                shared: Some(page(1, Some(2))?),
                ..OverviewView::default()
            });
            assert!(matches!(view.key(key(KeyCode::Up)), Action::LoadOverview));
            let overview = view.overview.as_mut().expect("overview");
            assert_eq!(overview.shared_offset, 2);
            overview.dirty = false;
            overview.update_shared(Ok(page(3, Some(4))?));
            assert_eq!(overview.shared_offset, 4);
            assert!(overview.dirty);
            overview.dirty = false;
            overview.update_shared(Ok(page(5, None)?));
            assert!(overview.shared_wrap_scan.is_none());
            let selected = overview
                .shared
                .as_ref()
                .and_then(|p| p.items.get(overview.shared_selected))
                .expect("selected work");
            assert!(shared_work_detail_lines(selected, 80)
                .join(" ")
                .contains("detail 6"));
            assert_eq!(overview.shared_previous, vec![0, 2]);
            assert!(matches!(view.key(key(KeyCode::Down)), Action::LoadOverview));
            let overview = view.overview.as_mut().expect("overview");
            assert_eq!(overview.shared_offset, 0);
            overview.dirty = false;
            overview.update_shared(Ok(page(1, Some(2))?));
            assert!(matches!(view.key(key(KeyCode::Up)), Action::LoadOverview));
            assert!(matches!(
                view.key(key(KeyCode::Char('?'))),
                Action::LoadOverview
            ));
            let overview = view.overview.as_ref().expect("overview");
            assert!(
                overview.shared_wrap_scan.is_none()
                    && overview.shared_offset == 0
                    && overview.dirty
            );
            let overview = view.overview.as_mut().expect("overview");
            overview.shared_wrap_scan = Some(0);
            overview.update_shared(Err(crate::error::AppError::Task("page failed".into())));
            assert!(overview.shared_wrap_scan.is_none() && overview.shared_error.is_some());
            overview.shared_wrap_scan = Some(999);
            overview.update_shared(Ok(page(1, Some(2))?));
            assert!(overview.shared_wrap_scan.is_none());
            assert!(overview
                .shared_error
                .as_deref()
                .is_some_and(|s| s.contains("1000 pages")));
        }
        Ok(())
    }

    #[test]
    fn single_page_work_wraps_and_keeps_matching_detail() -> Result<()> {
        for independent in [false, true] {
            let items = if independent {
                serde_json::json!([
                    {"work_key":"one","description":"detail one","owners":null,"status":null,"update":"waiting","reported_at":100,"pending_decision":null},
                    {"work_key":"two","description":"detail two","owners":null,"status":null,"update":"waiting","reported_at":100,"pending_decision":null}
                ])
            } else {
                serde_json::json!([
                    {"id":1,"body":"detail one","owners":null,"status":null,"update":"waiting","reported_at":100,"pending_decision":null},
                    {"id":2,"body":"detail two","owners":null,"status":null,"update":"waiting","reported_at":100,"pending_decision":null}
                ])
            };
            let mut page = decode_work_page(
                serde_json::json!({"items":items,"next_offset":null}),
                independent,
                0,
            )?;
            let second = page.items.pop().expect("second item");
            let mut view = View::new();
            view.overview = Some(OverviewView {
                shared_mode: true,
                independent_mode: independent,
                shared: Some(page),
                ..OverviewView::default()
            });
            for code in [KeyCode::Up, KeyCode::Down] {
                assert!(matches!(view.key(key(code)), Action::Redraw));
                assert_eq!(view.overview.as_ref().expect("overview").shared_selected, 0);
            }
            let overview = view.overview.as_mut().expect("overview");
            overview.shared.as_mut().expect("page").items.push(second);
            for (code, expected) in [(KeyCode::Up, "detail two"), (KeyCode::Down, "detail one")] {
                assert!(matches!(view.key(key(code)), Action::Redraw));
                let overview = view.overview.as_ref().expect("overview");
                let selected =
                    &overview.shared.as_ref().expect("page").items[overview.shared_selected];
                assert!(shared_work_detail_lines(selected, 80)
                    .join(" ")
                    .contains(expected));
            }
        }
        Ok(())
    }

    #[test]
    fn stale_work_fetch_cannot_replace_same_offset_after_restart() -> Result<()> {
        let page = |body: &str| -> Result<SharedWorkReportPage> {
            Ok(serde_json::from_value(
                serde_json::json!({"items":[{"id":1,"body":body,"owners":null,"status":null,"update":null,"reported_at":null,"pending_decision":null}],"next_offset":null}),
            )?)
        };
        let mut overview = OverviewView {
            shared_mode: true,
            ..OverviewView::default()
        };
        let old_epoch = overview.shared_epoch;
        overview.load_work_page(2, true);
        overview.load_work_page(0, false);
        overview.dirty = false;
        overview.shared = Some(page("current")?);
        overview.accept_shared_fetch(old_epoch, false, 0, Ok(page("stale")?));
        assert!(overview.dirty);
        assert_eq!(
            overview
                .shared
                .as_ref()
                .and_then(|p| p.items.first())
                .map(|w| w.body.as_str()),
            Some("current")
        );
        overview.dirty = false;
        overview.accept_shared_fetch(overview.shared_epoch, false, 0, Ok(page("fresh")?));
        assert_eq!(
            overview
                .shared
                .as_ref()
                .and_then(|p| p.items.first())
                .map(|w| w.body.as_str()),
            Some("fresh")
        );
        Ok(())
    }

    #[test]
    fn independent_work_view_preserves_keys_and_unknown_status() -> Result<()> {
        let value = serde_json::json!({"items":[
            {"work_key":"first","description":"Research","owners":null,"status":null,"update":"Started","reported_at":100,"pending_decision":null},
            {"work_key":"second","description":"Build","owners":["a"],"status":"blocked","update":"Waiting","reported_at":100,"pending_decision":7}
        ],"next_offset":2});
        let page = decode_work_page(value, true, 0)?;
        let first = page.items.first().expect("first fixture");
        assert!(shared_work_summary(first, Some(110), 10, 38).contains("unknown · stale @first"));
        assert!(shared_work_detail_lines(first, 80)
            .join("\n")
            .contains("Owners: unknown"));
        let mut view = View::new();
        view.overview = Some(OverviewView::default());
        assert!(matches!(
            view.key(key(KeyCode::Char('i'))),
            Action::LoadOverview
        ));
        let overview = view.overview.as_mut().expect("overview fixture");
        assert!(overview.shared_mode && overview.independent_mode);
        overview.shared = Some(page);
        overview.dirty = false;
        overview.shared_selected = 1;
        overview.shared_scroll = 1;
        view.stale_after = 10;
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
        display_shared_work(&mut screen, &mut view, Some(110))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            output.contains("In-flight independent work")
                && output.contains("blocked · stale @second")
                && output.contains("Pending decision: #7")
        );
        let overview = view.overview.as_mut().expect("overview fixture");
        let replacement = decode_work_page(
            serde_json::json!({"items":[{"work_key":"second","description":"Build","owners":["a"],"status":"blocked","update":"Waiting","reported_at":100,"pending_decision":7}],"next_offset":null}),
            true,
            0,
        )?;
        overview.update_shared(Ok(replacement));
        assert_eq!(overview.shared_selected, 0);
        assert_eq!(
            overview
                .shared
                .as_ref()
                .and_then(|page| page.items.first())
                .and_then(|work| work.independent_key.as_deref()),
            Some("second")
        );
        assert!(matches!(
            view.key(key(KeyCode::Char('s'))),
            Action::LoadOverview
        ));
        let overview = view.overview.as_ref().expect("overview fixture");
        assert!(!overview.independent_mode && overview.shared.is_none() && overview.dirty);
        assert!(
            decode_work_page(serde_json::json!({"items":[],"next_offset":2}), true, 2).is_err()
        );
        Ok(())
    }

    #[test]
    fn overview_opens_linked_decision_and_retains_position() -> Result<()> {
        let mut view = View::new();
        let page = decode_work_page(
            serde_json::json!({"items":[
            {"id":1,"body":"First","owners":null,"status":null,"update":null,"reported_at":null,"pending_decision":null},
            {"id":2,"body":"Second","owners":null,"status":"blocked","update":"Waiting","reported_at":100,"pending_decision":7}
        ],"next_offset":null}),
            false,
            0,
        )?;
        view.overview = Some(OverviewView {
            shared_mode: true,
            shared_selected: 1,
            shared_scroll: 1,
            shared_detail_scroll: 3,
            shared: Some(page),
            ..OverviewView::default()
        });
        let Action::OpenHistory(kind, id) = view.key(key(KeyCode::Char('H'))) else {
            panic!("linked decision should open history");
        };
        assert_eq!(id, 7);
        view.open_history(kind, id);
        let history = view.history.as_ref().expect("history opened");
        assert!(history.root_first && history.section == 0 && history.id == 7);
        let overview = view.overview.as_ref().expect("overview remains open");
        assert_eq!(
            (
                overview.shared_selected,
                overview.shared_scroll,
                overview.shared_detail_scroll
            ),
            (1, 1, 3)
        );
        let refreshed = decode_work_page(
            serde_json::json!({"items":[
                {"id":3,"body":"Inserted","owners":null,"status":null,"update":null,"reported_at":null,"pending_decision":null},
                {"id":1,"body":"First","owners":null,"status":null,"update":null,"reported_at":null,"pending_decision":null},
                {"id":2,"body":"Second","owners":null,"status":"blocked","update":"Waiting","reported_at":100,"pending_decision":7}
            ],"next_offset":null}),
            false,
            0,
        )?;
        let overview = view.overview.as_mut().expect("overview remains open");
        overview.update_shared(Ok(refreshed));
        assert_eq!(overview.shared_selected, 2);
        assert_eq!(overview.shared_detail_scroll, 3);
        assert_eq!(
            overview.shared.as_ref().expect("refreshed page").items[2].id,
            2
        );
        assert!(matches!(view.key(key(KeyCode::Esc)), Action::CloseHistory));
        view.history = None;
        assert!(matches!(
            view.key(key(KeyCode::Char('H'))),
            Action::OpenHistory(HistoryKind::Decision, 7)
        ));
        view.connection_unavailable = true;
        assert!(matches!(view.key(key(KeyCode::Char('H'))), Action::None));
        view.connection_unavailable = false;

        let independent = decode_work_page(
            serde_json::json!({"items":[{"work_key":"research","description":"Research","owners":null,"status":null,"update":"Waiting","reported_at":100,"pending_decision":9}],"next_offset":null}),
            true,
            0,
        )?;
        let overview = view.overview.as_mut().expect("overview remains open");
        overview.independent_mode = true;
        overview.shared_selected = 0;
        overview.shared = Some(independent);
        let Action::OpenHistory(kind, id) = view.key(key(KeyCode::Char('H'))) else {
            panic!("linked independent-work decision should open history");
        };
        assert_eq!(id, 9);
        view.open_history(kind, id);
        let refreshed = decode_work_page(
            serde_json::json!({"items":[
                {"work_key":"earlier","description":"Earlier","owners":null,"status":null,"update":"Inserted","reported_at":100,"pending_decision":null},
                {"work_key":"research","description":"Research","owners":null,"status":null,"update":"Waiting","reported_at":100,"pending_decision":9}
            ],"next_offset":null}),
            true,
            0,
        )?;
        let overview = view.overview.as_mut().expect("overview remains open");
        overview.shared_detail_scroll = 4;
        overview.update_shared(Ok(refreshed));
        assert_eq!(overview.shared_selected, 1);
        assert_eq!(overview.shared_detail_scroll, 4);
        assert!(matches!(view.key(key(KeyCode::Esc)), Action::CloseHistory));
        view.history = None;
        assert!(matches!(
            view.key(key(KeyCode::Char('H'))),
            Action::OpenHistory(HistoryKind::Decision, 9)
        ));

        let projects = |ids: &[(&str, Option<i64>)]| -> Result<Vec<ProjectRecord>> {
            Ok(serde_json::from_value(serde_json::json!(ids.iter().map(|(id, decision)| serde_json::json!({"id":id,"description":"work","status":"active","priority":1,"decision_count":0,"owners":null,"latest_update":null,"reported_at":null,"pending_decision":decision})).collect::<Vec<_>>()))?)
        };
        let overview = view.overview.as_mut().expect("overview remains open");
        overview.shared_mode = false;
        overview.project_mode = true;
        overview.update_projects(projects(&[("a", None), ("b", Some(8))])?);
        overview.project_selected = 1;
        overview.project_scroll = 1;
        overview.project_detail_scroll = 4;
        let Action::OpenHistory(kind, id) = view.key(key(KeyCode::Char('H'))) else {
            panic!("linked project decision should open history");
        };
        view.open_history(kind, id);
        let overview = view.overview.as_mut().expect("overview remains open");
        overview.update_projects(projects(&[("new", None), ("a", None), ("b", Some(8))])?);
        assert_eq!(
            (
                overview.project_selected,
                overview.project_scroll,
                overview.project_detail_scroll
            ),
            (2, 1, 4)
        );
        assert!(matches!(view.key(key(KeyCode::Esc)), Action::CloseHistory));
        view.history = None;
        assert!(matches!(
            view.key(key(KeyCode::Char('H'))),
            Action::OpenHistory(HistoryKind::Decision, 8)
        ));
        view.overview.as_mut().expect("overview remains open").error = Some("read failed".into());
        assert!(matches!(view.key(key(KeyCode::Char('j'))), Action::None));
        assert!(matches!(view.key(key(KeyCode::Char('H'))), Action::None));
        let overview = view.overview.as_mut().expect("overview remains open");
        overview.error = None;
        overview.update_projects(projects(&[("a", None)])?);
        assert_eq!(overview.project_detail_scroll, 0);
        assert!(matches!(view.key(key(KeyCode::Char('H'))), Action::Redraw));
        Ok(())
    }

    #[test]
    fn project_replacement_requires_review_and_can_recover_original() -> Result<()> {
        let projects = |ids: &[(&str, Option<i64>)]| -> Result<Vec<ProjectRecord>> {
            Ok(serde_json::from_value(serde_json::json!(ids.iter().map(|(id, decision)| serde_json::json!({"id":id,"description":"work","status":"in_progress","priority":1,"decision_count":0,"owners":null,"latest_update":null,"reported_at":null,"pending_decision":decision})).collect::<Vec<_>>()))?)
        };
        let mut view = View::new();
        let mut overview = OverviewView {
            project_mode: true,
            objective: Some(PrimaryObjective {
                project_id: None,
                revision: 3,
            }),
            ..OverviewView::default()
        };
        overview.update_projects(projects(&[("a", Some(1)), ("b", Some(2))])?);
        overview.project_selected = 1;
        overview.update_projects(projects(&[("a", Some(1))])?);
        assert_eq!(overview.project_missing_id.as_deref(), Some("b"));
        view.overview = Some(overview);
        for code in [KeyCode::Char('o'), KeyCode::Char('H')] {
            assert!(matches!(view.key(key(code)), Action::Redraw));
        }
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 24))?;
        display(&mut screen, &mut view)?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(output.contains("Review · Enter"), "{output}");
        let overview = view.overview.as_mut().expect("overview");
        overview.update_projects(projects(&[("a", Some(1)), ("b", Some(2))])?);
        assert!(overview.project_missing_id.is_none());
        assert_eq!(overview.project_selected, 1);
        assert!(matches!(
            view.key(key(KeyCode::Char('H'))),
            Action::OpenHistory(HistoryKind::Decision, 2)
        ));
        view.overview
            .as_mut()
            .expect("overview")
            .update_projects(projects(&[("a", Some(1)), ("c", Some(3))])?);
        assert!(matches!(view.key(key(KeyCode::Down)), Action::Redraw));
        let overview = view.overview.as_mut().expect("overview");
        assert!(overview.project_missing_id.is_none());
        assert!(overview.project_review_required);
        overview.update_projects(projects(&[("a", Some(1)), ("b", Some(2)), ("c", Some(3))])?);
        assert_eq!(overview.project_selected, 0);
        assert!(overview.project_review_required);
        assert!(matches!(view.key(key(KeyCode::Char('o'))), Action::Redraw));
        assert!(matches!(view.key(key(KeyCode::Enter)), Action::Redraw));
        assert!(
            matches!(view.key(key(KeyCode::Char('o'))), Action::Submit(Operation::SetPrimaryObjective { project_id: Some(ref id), expected_revision: 3 }) if id == "a")
        );
        let mut mouse_view = View::new();
        let mut overview = OverviewView {
            project_mode: true,
            ..OverviewView::default()
        };
        overview.update_projects(projects(&[("a", None), ("b", None), ("c", None)])?);
        overview.project_selected = 1;
        overview.update_projects(projects(&[("a", None), ("c", None)])?);
        mouse_view.overview = Some(overview);
        let wheel = MouseEvent {
            kind: MouseEventKind::ScrollUp,
            column: 2,
            row: 2,
            modifiers: KeyModifiers::NONE,
        };
        assert!(matches!(
            mouse_view.mouse_scroll(wheel, 100, 30),
            Action::Redraw
        ));
        let overview = mouse_view.overview.as_mut().expect("overview");
        overview.update_projects(projects(&[("a", None), ("b", None), ("c", None)])?);
        assert_eq!(overview.project_selected, 0);
        assert!(overview.project_review_required);
        assert!(overview.project_missing_id.is_none());
        Ok(())
    }

    #[test]
    fn shared_work_overview_fits_minimum_terminal() -> Result<()> {
        use ratatui::backend::TestBackend;
        let page: SharedWorkReportPage = serde_json::from_value(serde_json::json!({"items":[
            {"id":1,"body":"Build","owners":["a","b"],"status":"blocked","update":"Waiting","reported_at":100,"pending_decision":7}
        ],"next_offset":1}))?;
        let mut view = View::new();
        view.stale_after = 10;
        view.overview = Some(OverviewView {
            shared_mode: true,
            shared: Some(page),
            ..OverviewView::default()
        });
        let mut screen = Terminal::new(TestBackend::new(40, 12))?;
        display_shared_work(&mut screen, &mut view, Some(110))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        for expected in [
            "blocked · stale",
            "Owners: a, b",
            "Latest update: Waiting",
            "Pending decision: #7",
            "H decision",
            "n/b pages",
            "c completed",
        ] {
            assert!(output.contains(expected), "missing {expected:?}: {output}");
        }
        view.overview
            .as_mut()
            .expect("overview fixture")
            .shared_detail_scroll = 999;
        display_shared_work(&mut screen, &mut view, Some(110))?;
        assert_eq!(
            view.overview
                .as_ref()
                .expect("overview fixture")
                .shared_detail_scroll,
            0
        );
        view.connection_unavailable = true;
        display_shared_work(&mut screen, &mut view, Some(110))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(output.contains("Unavailable:"));
        assert!(!output.contains("blocked · stale"));
        assert!(!output.contains("more pages"));
        view.connection_unavailable = false;
        view.overview
            .as_mut()
            .expect("overview fixture")
            .shared_error = Some("read failed".into());
        display_shared_work(&mut screen, &mut view, Some(110))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(output.contains("Unavailable:"));
        assert!(!output.contains("blocked · stale"));
        assert!(matches!(view.key(key(KeyCode::Char('H'))), Action::None));
        Ok(())
    }

    #[test]
    fn shared_work_detail_keeps_position_across_resize_and_boundary_keys() -> Result<()> {
        use ratatui::backend::TestBackend;
        let page: SharedWorkReportPage = serde_json::from_value(serde_json::json!({"items":[
            {"id":1,"body":"A鳥🙂e\u{301}BCDEFGHIJ".repeat(150),"owners":["a"],"status":"blocked","update":"Waiting","reported_at":100,"pending_decision":null}
        ],"next_offset":null}))?;
        let mut view = View::new();
        view.overview = Some(OverviewView {
            shared_mode: true,
            shared: Some(page),
            ..OverviewView::default()
        });
        let mut screen = Terminal::new(TestBackend::new(40, 12))?;
        display_shared_work(&mut screen, &mut view, Some(110))?;
        view.overview
            .as_mut()
            .expect("overview fixture")
            .shared_detail_scroll = 10;
        display_shared_work(&mut screen, &mut view, Some(110))?;
        let original = view
            .overview
            .as_ref()
            .expect("overview fixture")
            .shared_detail_anchor;
        assert!(original.1 > 0);
        assert!(matches!(view.key(key(KeyCode::Char('j'))), Action::Redraw));
        assert_eq!(
            view.overview
                .as_ref()
                .expect("overview fixture")
                .shared_detail_scroll,
            original.2
        );
        screen.backend_mut().resize(80, 24);
        display_shared_work(&mut screen, &mut view, Some(110))?;
        let wide = view
            .overview
            .as_ref()
            .expect("overview fixture")
            .shared_detail_anchor;
        assert_eq!(wide.0, 80);
        assert_eq!(wide.1, original.1);
        let work = view
            .overview
            .as_ref()
            .and_then(|overview| overview.shared.as_ref())
            .and_then(|page| page.items.first())
            .expect("work fixture");
        let wrapped = wrap_visible(&shared_work_detail_text(work), 80);
        assert!(wrapped
            .get(wide.2)
            .is_some_and(|(_, start)| *start <= original.1));
        assert!(wrapped
            .get(wide.2 + 1)
            .is_none_or(|(_, start)| *start > original.1));
        screen.backend_mut().resize(40, 12);
        display_shared_work(&mut screen, &mut view, Some(110))?;
        let narrow = view
            .overview
            .as_ref()
            .expect("overview fixture")
            .shared_detail_anchor;
        assert_eq!(narrow.1, original.1);
        assert_eq!(narrow.2, original.2);
        Ok(())
    }

    #[test]
    fn queue_renders_receipt_age_and_count_at_controlled_times() -> Result<()> {
        use ratatui::backend::TestBackend;
        let mut screen = Terminal::new(TestBackend::new(100, 24))?;
        let mut view = View::new();
        let mut first = request(None, 0);
        first.operator_seen = Some(crate::protocol::OperatorSeen {
            revision: 2,
            seen_revision: Some(1),
        });
        first.received_at = Some(100);
        first.request.question = "First decision".into();
        first.request.action_detail = Some("echo hi\nnext".into());
        let mut second = request(None, 0);
        second.id = 43;
        second.received_at = Some(90);
        second.request.question = "Second decision".into();
        view.requests = vec![first, second];
        view.request_loaded = true;
        let rendered = |screen: &Terminal<TestBackend>| {
            screen
                .backend()
                .buffer()
                .content
                .chunks(100)
                .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n")
        };
        display_queue_at(&mut screen, &mut view, Some(105))?;
        let before = rendered(&screen);
        assert!(before.contains("[5s] First decision"));
        assert!(before.contains(&format!(
            "Received: {}",
            format_receipt_time(100).expect("timestamp")
        )));
        assert!(before.contains("Age: 5s"));
        assert!(before.contains("Action details (escaped): echo hi\\nnext"));
        display_queue_at(&mut screen, &mut view, Some(112))?;
        let after = rendered(&screen);
        assert!(after.contains("[12s] First decision"));
        assert!(after.contains("Age: 12s"));
        assert!(after.find("First decision") < after.find("Second decision"));
        assert_eq!(
            view.requests.iter().map(|item| item.id).collect::<Vec<_>>(),
            vec![42, 43]
        );
        assert!(
            detail_pages(&view.requests.first().expect("first fixture").request, None)
                .concat()
                .contains("Action details (escaped): echo hi\\nnext")
        );
        view.current = 1;
        display_queue_at(&mut screen, &mut view, Some(112))?;
        assert!(!rendered(&screen).contains("Action details"));

        view.notice_view = true;
        view.notice_loaded = true;
        view.decision_count = Some(2);
        view.notices = vec![serde_json::from_value(
            serde_json::json!({"id":1,"notice":{"identity":"n","agent":"a","work":"work","result":"done"},"dismissed":false,"received_at":100}),
        )?];
        display_queue_at(&mut screen, &mut view, Some(112))?;
        let notice = rendered(&screen);
        assert!(
            notice.contains(&format!(
                "Received: {}",
                format_receipt_time(100).expect("timestamp")
            )) && notice.contains("Age: 12s")
        );
        assert!(notice.contains("Priority: unspecified"));
        assert!(notice.contains("Decisions: 2"));
        view.notices
            .first_mut()
            .expect("fixture contains a notice")
            .notice
            .priority = Some(5);
        display_queue_at(&mut screen, &mut view, Some(112))?;
        assert!(rendered(&screen).contains("Priority: 5"));
        view.connection_unavailable = true;
        display_queue_at(&mut screen, &mut view, Some(112))?;
        assert!(rendered(&screen).contains("Decisions: unavailable"));
        view.notice_view = false;
        view.inbox_view = true;
        view.inbox_loaded = true;
        view.connection_unavailable = false;
        view.decision_count = Some(0);
        display_queue_at(&mut screen, &mut view, Some(112))?;
        assert!(rendered(&screen).contains("Decisions: 0"));
        Ok(())
    }
    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    #[test]
    fn standing_grant_review_preserves_escaped_scope_across_pages() {
        let mut draft = ApprovalGrantDraft::new().expect("identity");
        draft.fields = [
            format!("{} 雪", "a".repeat(80)),
            "push project".into(),
            "report\nback".into(),
        ];
        let pages = draft.pages();
        assert!(pages.len() > 1 && pages.iter().all(|page| page.len() <= 96));
        let joined = pages.concat();
        assert!(joined.contains("\\x20\\u{96ea}"));
        assert!(joined.contains("push\\x20project"));
        assert!(joined.contains("report\\nback"));
        for page in &pages {
            assert!(!page.ends_with('\\') && !page.ends_with("\\x") && !page.ends_with("\\u{"));
        }
    }

    #[test]
    fn standing_revocation_retry_keeps_confirmed_target() {
        let mut view = View::new();
        view.overview = Some(OverviewView {
            approval_mode: true,
            approvals: Some(ApprovalPage {
                approvals: vec![
                    ApprovalRecord {
                        id: 7,
                        participant: "agent".into(),
                        action_class: "push".into(),
                        report_back: "report".into(),
                        granted_at: 1,
                        revoked_at: None,
                    },
                    ApprovalRecord {
                        id: 8,
                        participant: "other".into(),
                        action_class: "read".into(),
                        report_back: "report".into(),
                        granted_at: 2,
                        revoked_at: None,
                    },
                ],
                next_offset: None,
            }),
            ..OverviewView::default()
        });
        assert!(matches!(view.key(key(KeyCode::Char('r'))), Action::Redraw));
        let (id, identity) = match view.key(key(KeyCode::Enter)) {
            Action::Submit(Operation::RevokeStandingApproval { id, identity }) => (id, identity),
            _ => panic!("expected confirmed revocation"),
        };
        assert_eq!(id, 7);
        assert!(matches!(view.key(key(KeyCode::Char('j'))), Action::Redraw));
        assert!(
            matches!(view.key(key(KeyCode::Char('r'))), Action::Submit(Operation::RevokeStandingApproval { id: 7, identity: ref retry }) if retry == &identity)
        );
        view.connection_unavailable = true;
        assert!(matches!(view.key(key(KeyCode::Char('r'))), Action::None));
    }

    #[test]
    fn resurfacing_acknowledgment_retries_the_original_target() {
        let mut view = View::new();
        view.resurfacing = true;
        view.request_loaded = true;
        view.requests = vec![request(None, 1)];
        let (id, identity) = match view.key(key(KeyCode::Char('a'))) {
            Action::Submit(Operation::AcknowledgeResurfacing { id, identity }) => (id, identity),
            _ => panic!("expected acknowledgment"),
        };
        view.requests.clear();
        match view.key(key(KeyCode::Char('A'))) {
            Action::Submit(Operation::AcknowledgeResurfacing {
                id: retry_id,
                identity: retry_identity,
            }) => {
                assert_eq!(retry_id, id);
                assert_eq!(retry_identity, identity);
            }
            _ => panic!("expected original acknowledgment retry"),
        }
    }

    #[test]
    fn resurfacing_refresh_keeps_a_still_visible_selection() {
        let mut view = View::new();
        view.resurfacing = true;
        view.request_loaded = true;
        let first = request(None, 1);
        let mut second = request(None, 1);
        second.id += 1;
        view.requests = vec![first.clone(), second.clone()];
        view.current = 1;
        view.restart_resurfacing_page();
        view.update_request_page(RequestPage {
            requests: vec![first, second.clone()],
            next_offset: None,
            newest_id: None,
        });
        assert_eq!(view.current().map(|request| request.id), Some(second.id));
    }

    #[test]
    fn resurfacing_refresh_recovers_selected_identity_after_page_shift() {
        let mut view = View::new();
        view.resurfacing = true;
        view.request_loaded = true;
        let selected = request(None, 1);
        let mut other = request(None, 1);
        other.id += 1;
        view.requests = vec![selected.clone()];
        view.request_offset = 10;
        view.request_previous = vec![0];
        view.detail_scroll.set(6);
        view.restart_resurfacing_page();
        assert!(!view.request_loaded);
        view.update_request_page(RequestPage {
            requests: vec![other],
            next_offset: Some(1),
            newest_id: None,
        });
        assert_eq!(view.request_offset, 1);
        assert!(!view.request_loaded);
        view.update_request_page(RequestPage {
            requests: vec![selected.clone()],
            next_offset: None,
            newest_id: None,
        });
        assert!(view.request_loaded);
        assert_eq!(view.current().map(|item| item.id), Some(selected.id));
        assert_eq!(view.detail_scroll.get(), 6);
        assert!(
            matches!(view.key(key(KeyCode::Char('a'))), Action::Submit(Operation::AcknowledgeResurfacing { id, .. }) if id == selected.id)
        );
    }

    #[test]
    fn paste_remains_data_and_locked_drafts_cannot_change() {
        let mut view = View::new();
        assert!(matches!(view.paste("m\n"), Action::None));
        view.composer = Some(Composer::instruction().expect("test identity"));
        assert!(matches!(view.paste("one\ntwo"), Action::Redraw));
        let composer = view.composer.as_mut().expect("draft");
        assert_eq!(composer.fields[3], "one\ntwo");
        composer.error = Some("unconfirmed".into());
        view.key(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT));
        assert!(matches!(view.paste("changed"), Action::None));
        view.key(key(KeyCode::Backspace));
        view.key(key(KeyCode::Delete));
        view.key(key(KeyCode::Char('x')));
        assert_eq!(view.composer.as_ref().expect("draft").fields[3], "one\ntwo");
        assert_eq!(
            line_boundary("one\ntwo".chars().map(|c| c == '\n'), 6, false),
            4
        );
        assert_eq!(
            line_boundary("one\ntwo".chars().map(|c| c == '\n'), 5, true),
            7
        );
    }

    #[test]
    fn primary_shortcuts_keep_retired_queues_closed_and_preserve_drafts() {
        let mut view = View::new();
        assert!(matches!(view.key(key(KeyCode::Char('i'))), Action::None));
        assert!(matches!(view.key(key(KeyCode::Char('n'))), Action::None));
        assert!(matches!(
            view.key(key(KeyCode::Char('E'))),
            Action::ToggleNotices
        ));
        assert!(matches!(view.key(key(KeyCode::Char('P'))), Action::Redraw));
        assert!(view.projects_pane.focused);
        view.key(key(KeyCode::Char('P')));
        view.key(key(KeyCode::Char('m')));
        for character in ['i', 'n', 'P', 'E'] {
            assert!(matches!(
                view.key(key(KeyCode::Char(character))),
                Action::Redraw
            ));
        }
        assert_eq!(
            view.composer
                .as_ref()
                .map(|composer| composer.fields[3].as_str()),
            Some("inPE")
        );
        assert!(!view.inbox_view && !view.notice_view && !view.projects_pane.focused);
    }

    #[test]
    fn uncertain_source_feedback_retry_preserves_identity_and_fields() {
        let mut composer =
            Composer::source_feedback("agent-a".into(), true).expect("random identity");
        composer.fields[3] = "Repeated requests".into();
        let identity = composer.fields[0].clone();
        composer.error = Some("Outcome unknown".into());
        let mut view = View::new();
        view.composer = Some(composer);
        view.key(key(KeyCode::Char('x')));
        match view.key(key(KeyCode::Enter)) {
            Action::SendCorrection(Operation::SetSourceFeedback {
                identity: actual,
                source,
                unhelpful,
                note,
            }) => {
                assert_eq!(actual, identity);
                assert_eq!(source, "agent-a");
                assert!(unhelpful);
                assert_eq!(note, "Repeated requests");
            }
            _ => panic!("expected unchanged source feedback retry"),
        }
    }

    #[test]
    fn uncertain_deferral_retry_retains_target_without_a_current_item() {
        let mut view = View::new();
        view.defer_retry = Some((42, "original-identity".into()));
        match view.key(key(KeyCode::Char('U'))) {
            Action::Submit(Operation::DeferDecision { id, identity }) => {
                assert_eq!(id, 42);
                assert_eq!(identity, "original-identity");
            }
            _ => panic!("expected the original deferral to be retried"),
        }
    }

    #[test]
    fn help_preserves_selection_and_text_entry() {
        let mut view = View::new();
        view.update(vec![request(Some(1), 2)]);
        view.request_loaded = true;
        view.composer = Some(Composer::default());
        view.key(key(KeyCode::Char('x')));
        view.key(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL));
        assert!(view.help);
        view.key(key(KeyCode::Char('z')));
        view.key(key(KeyCode::Esc));
        assert!(!view.help);
        assert_eq!(view.selected, Some(0));
        assert_eq!(view.current().map(|item| item.id), Some(42));
        assert_eq!(
            view.composer.as_ref().map(|c| c.fields[3].as_str()),
            Some("x")
        );
        view.key(key(KeyCode::Char('?')));
        assert_eq!(
            view.composer.as_ref().map(|c| c.fields[3].as_str()),
            Some("x?")
        );
    }

    #[test]
    fn linked_project_without_description_is_explicitly_unavailable() -> Result<()> {
        let mut view = View::new();
        let mut item = request(None, 0);
        item.project_id = Some("release".into());
        view.update(vec![item]);
        view.request_loaded = true;
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(100, 30))?;
        display_queue_at(&mut screen, &mut view, Some(100))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(100)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(output.contains("Project: release"), "{output}");
        assert!(
            output.contains("Project description: unavailable"),
            "{output}"
        );
        Ok(())
    }

    #[test]
    fn history_records_label_fields_and_sanitize_controls() {
        let message = serde_json::json!({"id": 4, "reply_to": 3, "message": {"sender":"agent", "channel":"all", "target":{"kind":"participant", "name":"operator"}, "body":"first\nsecond\u{1b}[31m"}});
        let text = history_record_text(&message, HistoryKind::Message, 1);
        assert!(text.contains("Message #4\nFrom: agent\nChannel: all\nTo: operator"));
        assert!(text.contains("Message: first\nsecond [31m"));
        assert!(text.contains("Reply to message: #3"));
        assert!(!text.contains('\u{1b}'));
        let decision = serde_json::json!({"request":{"agent":"a","question":"Choose","options":[]},"answer":null});
        assert!(
            history_record_text(&decision, HistoryKind::Decision, 9).contains("Answer: pending")
        );
        let notice = serde_json::json!({"id": 5, "notice":{"agent":"a","work":"Build","result":"Done"},"dismissed":true});
        assert!(history_record_text(&notice, HistoryKind::Notice, 1).contains("State: dismissed"));
    }

    #[test]
    fn decision_detail_shows_reason_without_recommendation() {
        let mut request = request(None, 2).request;
        request.reason = Some("Inspect the generated diff before applying it.".into());
        let detail = detail_pages(&request, None).concat();
        assert!(
            detail.contains("Agent reason/context: Inspect the generated diff before applying it.")
        );
    }

    #[test]
    fn instruction_requires_explicit_send_and_retains_identity_and_content() {
        let mut view = View::new();
        view.composer = Some(Composer::instruction().expect("random identity"));
        let first_id = view.composer.as_ref().expect("composer").fields[0].clone();
        assert_ne!(
            first_id,
            Composer::instruction().expect("random identity").fields[0]
        );
        for c in "Do work?".chars() {
            assert!(matches!(view.key(key(KeyCode::Char(c))), Action::Redraw));
        }
        for _ in 0..2 {
            assert!(
                matches!(view.key(key(KeyCode::Enter)), Action::SendInstruction(message)
                if message.identity == first_id && message.channel == "all"
                    && matches!(message.target, Target::Group) && message.body == "Do work?")
            );
        }
    }

    #[test]
    fn correction_retry_preserves_target_identity_and_text() {
        let mut view = View::new();
        view.composer = Some(
            Composer::correction(CorrectionTarget {
                decision_id: 42,
                recipient: "agent-a".into(),
                original: "yes".into(),
            })
            .expect("random identity"),
        );
        assert!(matches!(view.key(key(KeyCode::Enter)), Action::Redraw));
        for c in "revised".chars() {
            view.key(key(KeyCode::Char(c)));
        }
        let composer = view.composer.as_mut().expect("composer");
        let identity = composer.fields[0].clone();
        composer.error = Some("Unconfirmed".into());
        view.key(key(KeyCode::Char('x')));
        for _ in 0..2 {
            assert!(matches!(view.key(key(KeyCode::Enter)),
                Action::SendCorrection(Operation::SubmitCorrection { identity: ref actual, decision_id: 42, ref text })
                    if *actual == identity && text == "revised"));
        }
    }

    #[test]
    fn correction_history_distinguishes_receipt_and_sanitizes_content() {
        let mut item = serde_json::json!({
            "id": 7, "recipient": "agent\u{1b}[2J", "text": "new\u{1b}[1m",
            "original_answer": {"value": "old"}, "acknowledged_at": null
        });
        let pending = correction_history_text(&item);
        assert!(pending.contains("unacknowledged (no receipt recorded)"));
        assert!(pending.contains("Original: old"));
        assert!(pending.contains("Correction: new [1m"));
        assert!(!pending.contains('\u{1b}'));
        item["acknowledged_at"] = serde_json::json!(123);
        let acknowledged = correction_history_text(&item);
        assert!(acknowledged.contains("acknowledged at Unix 123"));
        assert!(!acknowledged.contains("unacknowledged"));
    }

    #[test]
    fn shared_work_composer_is_explicit_and_distinct_from_group_message() {
        let mut view = View::new();
        view.key(key(KeyCode::Char('w')));
        let identity = view.composer.as_ref().expect("shared-work composer").fields[0].clone();
        assert!(identity.starts_with("tui-work-"));
        for c in "Build release".chars() {
            assert!(matches!(view.key(key(KeyCode::Char(c))), Action::Redraw));
        }
        assert!(
            matches!(view.key(key(KeyCode::Enter)), Action::SendWork(work)
            if work.identity == identity && work.body == "Build release")
        );
        assert!(
            matches!(view.key(key(KeyCode::Enter)), Action::SendWork(work)
            if work.identity == identity && work.body == "Build release")
        );

        view.composer = None;
        view.key(key(KeyCode::Char('m')));
        assert!(view
            .composer
            .as_ref()
            .is_some_and(|composer| !composer.shared_work));
        assert_eq!(
            view.composer
                .as_ref()
                .map(|composer| composer.fields[1].as_str()),
            Some("all")
        );
    }

    #[test]
    fn instruction_editor_moves_and_deletes_graphemes() {
        let mut view = View::new();
        view.composer = Some(Composer::instruction().expect("test identity"));
        view.paste("Ae\u{301}👩‍💻鳥Z");
        view.key(key(KeyCode::Left));
        view.key(key(KeyCode::Left));
        view.key(key(KeyCode::Backspace));
        assert_eq!(
            view.composer.as_ref().expect("composer").fields[3],
            "Ae\u{301}鳥Z"
        );
        view.key(key(KeyCode::Left));
        view.key(key(KeyCode::Delete));
        assert_eq!(view.composer.as_ref().expect("composer").fields[3], "A鳥Z");
        view.paste("e\u{301}");
        assert!(
            matches!(view.key(key(KeyCode::Enter)), Action::SendInstruction(message) if message.body == "Ae\u{301}鳥Z")
        );
    }

    #[test]
    fn selection_replacement_and_suspension_preserve_target() -> Result<()> {
        use ratatui::backend::TestBackend;
        let mut view = View::new();
        view.requests.push(request(None, 0));
        view.request_loaded = true;
        view.selected = Some(0);
        view.editing = true;
        view.list_focus = false;
        view.paste("Ae\u{301}👩‍💻Z");
        let shift_left = KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT);
        view.key(shift_left);
        view.key(shift_left);
        let mut screen = Terminal::new(TestBackend::new(100, 24))?;
        display_queue_at(&mut screen, &mut view, None)?;
        assert!(screen
            .backend()
            .buffer()
            .content
            .iter()
            .any(|cell| cell.symbol() == "Z" && cell.modifier.contains(Modifier::REVERSED)));
        view.key(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL));
        view.key(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL));
        assert_eq!(
            selection_range(view.custom_cursor, view.custom_selection_anchor),
            Some((2, 4))
        );
        view.paste("X");
        assert!(
            matches!(view.key(key(KeyCode::Enter)), Action::Submit(Operation::AnswerCustom { id: 42, value }) if value == "Ae\u{301}X")
        );
        Ok(())
    }

    #[test]
    fn search_limit_allows_selection_replacement() {
        let mut search = SearchView {
            editing: true,
            ..SearchView::default()
        };
        insert_search(&mut search, &"a".repeat(256));
        assert_eq!(search.query.chars().count(), 256);
        insert_search(&mut search, "b");
        assert_eq!(search.query, "a".repeat(256));
        move_horizontal(
            &mut search.cursor,
            &mut search.selection_anchor,
            256,
            false,
            true,
        );
        insert_search(&mut search, "bc");
        assert_eq!(search.query.chars().count(), 256);
        assert!(search.query.ends_with('b'));
        move_horizontal(
            &mut search.cursor,
            &mut search.selection_anchor,
            256,
            false,
            true,
        );
        insert_search(&mut search, "\n");
        assert_eq!(
            selection_range(search.cursor, search.selection_anchor),
            Some((255, 256))
        );
    }

    #[test]
    fn unconfirmed_instruction_locks_content_and_requires_discard_confirmation() {
        let mut view = View::new();
        view.composer = Some(Composer::instruction().expect("random identity"));
        for c in "original".chars() {
            view.key(key(KeyCode::Char(c)));
        }
        let composer = view.composer.as_mut().expect("composer");
        let identity = composer.fields[0].clone();
        composer.error = Some("Unconfirmed".into());
        view.key(key(KeyCode::Backspace));
        view.key(key(KeyCode::Char('x')));
        assert!(matches!(view.key(key(KeyCode::Enter)),
            Action::SendInstruction(message) if message.identity == identity && message.body == "original"));
        view.key(key(KeyCode::Esc));
        assert!(view.composer.as_ref().expect("composer").confirm_discard);
        view.key(key(KeyCode::Char('n')));
        assert!(view.composer.is_some());
        view.key(key(KeyCode::Esc));
        view.key(key(KeyCode::Char('y')));
        assert!(view.composer.is_none());
    }

    #[test]
    fn suspended_instruction_resumes_with_identity_and_content() {
        let mut view = View::new();
        view.composer = Some(Composer::instruction().expect("random identity"));
        for c in "keep this".chars() {
            view.key(key(KeyCode::Char(c)));
        }
        let identity = view.composer.as_ref().expect("composer").fields[0].clone();
        view.composer.as_mut().expect("composer").error = Some("Unconfirmed".into());
        view.key(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL));
        assert!(view.composer.is_none());
        assert!(view.suspended_instruction.is_some());
        view.key(key(KeyCode::Char('m')));
        assert!(matches!(view.key(key(KeyCode::Enter)),
            Action::SendInstruction(message) if message.identity == identity && message.body == "keep this"));
    }

    #[test]
    fn wrapping_keeps_unicode_graphemes_intact_and_anchors_scalars() {
        let lines = wrap_visible("a👩‍💻e\u{301}鳥z", 3);
        assert_eq!(
            lines,
            vec![("a👩‍💻".into(), 0), ("e\u{301}鳥".into(), 4), ("z".into(), 7)]
        );
        assert_eq!(
            lines
                .iter()
                .map(|(line, _)| line.as_str())
                .collect::<String>(),
            "a👩‍💻e\u{301}鳥z"
        );
    }

    #[test]
    fn decision_prose_wraps_words_and_keeps_source_offsets() {
        let text = "  - alpha beta 鳥\n\n  run-me";
        let lines = wrap_detail(text, 12, usize::MAX);
        assert_eq!(
            lines,
            vec![
                ("  - alpha ".into(), 0),
                ("beta 鳥".into(), 10),
                (String::new(), 17),
                ("  run-me".into(), 18),
            ]
        );
        assert_eq!(
            wrap_detail("  exact draft", 8, 0),
            vec![("  exact ".into(), 0), ("draft".into(), 8)]
        );
        assert_eq!(
            wrap_detail("a longtoken", 5, usize::MAX),
            vec![("a ".into(), 0), ("longt".into(), 2), ("oken".into(), 7)]
        );
    }

    #[test]
    fn decision_paragraphs_preserve_lines_and_resize_anchor() -> Result<()> {
        use ratatui::backend::TestBackend;
        let mut item = request(None, 1);
        item.request.question = "First line\nSecond line".into();
        item.request.explanation = Some("Paragraph one\n\n- first bullet\n- second bullet\n> untrusted marker\n\u{1b}[31m literal\nAfter literal".into());
        item.request.options[0] = "Accept\nwith detail".into();
        let mut view = View::new();
        view.requests.push(item);
        view.request_loaded = true;
        view.selected = Some(0);
        view.list_focus = false;
        view.follow_answer = false;
        let mut screen = Terminal::new(TestBackend::new(100, 24))?;
        display_queue_at(&mut screen, &mut view, Some(100))?;
        let rows: Vec<String> = screen
            .backend()
            .buffer()
            .content
            .chunks(100)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect())
            .collect();
        let row_for = |needle: &str| {
            rows.iter()
                .position(|row| row.contains(needle))
                .expect("fixture text visible")
        };
        assert_eq!(row_for("Second line"), row_for("Question: First line") + 1);
        assert_eq!(row_for("Paragraph one"), row_for("Explanation:") + 1);
        assert_eq!(row_for("- first bullet"), row_for("Paragraph one") + 2);
        assert_eq!(row_for("- second bullet"), row_for("- first bullet") + 1);
        assert!(rows.iter().all(|row| !row.contains('\u{1b}')));
        let buffer_rows: Vec<_> = screen.backend().buffer().content.chunks(100).collect();
        let ordinary_row = row_for("Paragraph one");
        let ordinary_column = rows[ordinary_row]
            .find("Paragraph one")
            .expect("fixture column");
        let ordinary = &buffer_rows[ordinary_row][ordinary_column];
        for literal in ["> untrusted marker", "[31m literal", "After literal"] {
            let row_index = row_for(literal);
            let column = rows[row_index].find(literal).expect("fixture column");
            let cell = &buffer_rows[row_index][column];
            assert_eq!(
                (cell.fg, cell.bg, cell.modifier),
                (ordinary.fg, ordinary.bg, ordinary.modifier),
                "supplied text and subsequent content must retain ordinary styling"
            );
        }
        let selected_row = row_for("> 1. Accept");
        let selected_column = rows[selected_row]
            .find("> 1. Accept")
            .expect("selected column");
        assert!(buffer_rows[selected_row][selected_column]
            .modifier
            .contains(Modifier::BOLD));
        assert!(detail_pages(&view.requests[0].request, None)
            .concat()
            .contains("Paragraph one\n\n- first bullet"));
        view.detail_scroll.set(4);
        display_queue_at(&mut screen, &mut view, Some(100))?;
        let anchor = view.detail_anchor.get().1;
        screen.backend_mut().resize(40, 12);
        display_queue_at(&mut screen, &mut view, Some(100))?;
        assert_eq!(view.detail_anchor.get().1, anchor);
        view.follow_answer = true;
        display_queue_at(&mut screen, &mut view, Some(100))?;
        let rendered = screen
            .backend()
            .buffer()
            .content
            .chunks(40)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(rendered.contains("> 1. Accept"), "{rendered}");
        Ok(())
    }

    #[test]
    fn selected_option_style_covers_wrapped_unicode_lines_only() {
        let detail = "Answers:\n> 1. a long option with 鳥 and 👩‍💻\n  2. next option";
        let option_start = detail.find("> 1.").expect("selected option");
        let option_end = detail.find("\n  2.").expect("following option");
        let range = Some((
            detail[..option_start].chars().count(),
            detail[..option_end].chars().count(),
        ));
        let lines = wrap_visible(detail, 8);
        let selected = lines
            .iter()
            .filter(|(_, start)| is_selected_option_line(*start, range))
            .map(|(line, _)| line.as_str())
            .collect::<Vec<_>>();
        assert!(
            selected.len() > 2,
            "long option wraps across several rows: {selected:?}"
        );
        assert!(selected
            .first()
            .is_some_and(|line| line.starts_with("> 1.")));
        assert!(selected.iter().any(|line| line.contains("鳥")));
        assert!(selected.iter().any(|line| line.contains("👩‍💻")));
        assert!(!selected.iter().any(|line| line.contains("next option")));
        let next_start = detail[..detail.find("  2.").expect("next option")]
            .chars()
            .count();
        assert!(!is_selected_option_line(next_start, range));
    }

    #[test]
    fn basic_color_writer_handles_split_sequences_and_preserves_other_colors() {
        let mut writer = BasicColorWriter {
            inner: Vec::new(),
            pending: Vec::new(),
        };
        writer
            .write_all(b"before\x1b[38;5;")
            .expect("buffer first part");
        writer
            .write_all(b"6;49mcyan\x1b[38;5;3;49mwarning\x1b[38;5;11myellow\x1b[38;5;60m")
            .expect("buffer second part");
        writer.flush().expect("flush terminal output");
        assert_eq!(
            writer.inner,
            b"before\x1b[36;49mcyan\x1b[33;49mwarning\x1b[33myellow\x1b[38;5;60m"
        );
    }

    #[test]
    fn list_focus_moves_decisions_without_confirming() {
        let mut view = View::new();
        let first = request(Some(0), 2);
        let mut second = request(Some(0), 2);
        second.id = 43;
        view.update(vec![first, second]);
        view.request_loaded = true;
        view.key(key(KeyCode::Tab));
        assert!(view.list_focus);
        assert!(matches!(view.key(key(KeyCode::Enter)), Action::None));
        assert!(matches!(view.key(key(KeyCode::Down)), Action::Redraw));
        assert_eq!(view.current().map(|item| item.id), Some(43));
        view.key(key(KeyCode::Tab));
        assert!(matches!(
            view.key(key(KeyCode::Enter)),
            Action::Submit(Operation::Answer { id: 43, .. })
        ));
    }

    #[test]
    fn queue_list_wraps_known_boundaries_without_submitting() -> Result<()> {
        for kind in ["decision", "inbox", "notice"] {
            let mut view = View::new();
            view.list_focus = true;
            match kind {
                "decision" => {
                    let first = request(None, 0);
                    let mut second = request(None, 0);
                    second.id = 43;
                    second.request.question = "second decision".into();
                    view.update(vec![first, second]);
                    view.request_loaded = true;
                }
                "inbox" => {
                    view.inbox_view = true;
                    view.inbox_loaded = true;
                    for id in [1, 2] {
                        view.inbox.push(serde_json::from_value(serde_json::json!({"id":id,"message":{"identity":format!("m{id}"),"channel":"team","sender":"a","target":{"kind":"participant","name":"operator"},"body":format!("message {id}")}}))?);
                    }
                }
                "notice" => {
                    view.notice_view = true;
                    view.notice_loaded = true;
                    for id in [1, 2] {
                        view.notices.push(serde_json::from_value(serde_json::json!({"id":id,"notice":{"identity":format!("n{id}"),"agent":"a","work":format!("work {id}"),"result":"done"},"dismissed":false}))?);
                    }
                }
                _ => unreachable!(),
            }
            assert!(
                matches!(view.key(key(KeyCode::Up)), Action::Redraw),
                "{kind}"
            );
            assert_eq!(view.selected_index(), 1, "{kind}");
            let mut screen = Terminal::new(ratatui::backend::TestBackend::new(100, 24))?;
            display_queue_at(&mut screen, &mut view, Some(100))?;
            let output = screen
                .backend()
                .buffer()
                .content
                .chunks(100)
                .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n");
            let expected = match kind {
                "decision" => "Question: second decision",
                "inbox" => "Message: message 2",
                "notice" => "Work: work 2",
                _ => unreachable!(),
            };
            assert!(output.contains(expected), "{kind}: {output}");
            assert!(
                matches!(view.key(key(KeyCode::Down)), Action::Redraw),
                "{kind}"
            );
            assert_eq!(view.selected_index(), 0, "{kind}");
            // Horizontal navigation wraps at the same boundary.
            let action = view.key(key(KeyCode::Left));
            assert!(!matches!(action, Action::Submit(_)), "{kind}");
            assert_eq!(view.selected_index(), 1, "{kind}");
            view.list_focus = false;
            assert!(
                matches!(view.key(key(KeyCode::Right)), Action::Redraw),
                "{kind}"
            );
            assert_eq!(view.selected_index(), 0, "{kind}");
            assert!(
                matches!(view.key(key(KeyCode::Char('h'))), Action::Redraw),
                "{kind}"
            );
            assert_eq!(view.selected_index(), 1, "{kind}");
            assert!(!view.list_focus, "{kind}");
            view.list_focus = true;
            match kind {
                "decision" => {
                    view.request_offset = 20;
                    view.request_previous = vec![0];
                    view.current = 1;
                }
                "inbox" => {
                    view.inbox_offset = 20;
                    view.inbox_previous = vec![0];
                    view.inbox_current = 1;
                }
                "notice" => {
                    view.notice_offset = 20;
                    view.notice_previous = vec![0];
                    view.notice_current = 1;
                }
                _ => unreachable!(),
            }
            assert!(
                matches!(
                    view.key(key(KeyCode::Down)),
                    Action::ReloadRequests | Action::ReloadInbox | Action::ReloadNotices
                ),
                "{kind}"
            );
            match kind {
                "decision" => assert_eq!(
                    (
                        view.request_offset,
                        view.request_loaded,
                        view.request_select_last
                    ),
                    (0, false, Some(false))
                ),
                "inbox" => assert_eq!(
                    (view.inbox_offset, view.inbox_loaded, view.inbox_select_last),
                    (0, false, Some(false))
                ),
                "notice" => assert_eq!(
                    (
                        view.notice_offset,
                        view.notice_loaded,
                        view.notice_select_last
                    ),
                    (0, false, Some(false))
                ),
                _ => unreachable!(),
            }
        }
        Ok(())
    }

    #[test]
    fn reverse_queue_wrap_walks_pages_and_stops_on_failure_or_cancel() {
        let mut view = View::new();
        view.list_focus = true;
        view.update_request_page(RequestPage {
            requests: vec![request(None, 0)],
            next_offset: Some(1),
            newest_id: None,
        });
        assert!(matches!(view.key(key(KeyCode::Up)), Action::ReloadRequests));
        assert!(view.wrap_scan.is_some());
        assert_eq!(view.request_offset, 1);
        let mut middle = request(None, 0);
        middle.id = 43;
        view.update_request_page(RequestPage {
            requests: vec![middle],
            next_offset: Some(2),
            newest_id: None,
        });
        assert!(view.advance_wrap_scan(true));
        assert_eq!(view.request_offset, 2);
        let mut last = request(None, 0);
        last.id = 44;
        view.update_request_page(RequestPage {
            requests: vec![last],
            next_offset: None,
            newest_id: None,
        });
        assert!(!view.advance_wrap_scan(true));
        assert!(view.wrap_scan.is_none());
        assert_eq!(view.current().map(|item| item.id), Some(44));
        assert_eq!(view.request_previous, vec![0, 1]);

        view.wrap_scan = Some((WrapQueue::Decisions, 0));
        assert!(!view.advance_wrap_scan(false));
        assert!(view.wrap_scan.is_none());
        assert!(view
            .status
            .as_deref()
            .is_some_and(|s| s.contains("stopped")));
        view.wrap_scan = Some((WrapQueue::Decisions, 0));
        assert!(matches!(
            view.key(key(KeyCode::Char('?'))),
            Action::ReloadRequests
        ));
        assert!(view.wrap_scan.is_none());
        assert_eq!(
            (
                view.request_offset,
                view.request_loaded,
                view.request_select_last
            ),
            (0, false, Some(false))
        );
        assert!(view
            .status
            .as_deref()
            .is_some_and(|s| s.contains("cancelled")));
        view.request_loaded = true;
        view.request_next = Some(3);
        view.wrap_scan = Some((WrapQueue::Decisions, 999));
        assert!(!view.advance_wrap_scan(true));
        assert!(view.wrap_scan.is_none());
        assert!(view
            .status
            .as_deref()
            .is_some_and(|s| s.contains("1000 pages")));
    }

    #[test]
    fn notice_page_shift_retains_selected_item_before_dismissal() -> Result<()> {
        let notice = |id| serde_json::json!({"id":id,"notice":{"identity":format!("n{id}"),"agent":"a","work":format!("work {id}"),"result":"done"},"dismissed":false});
        let page = |ids: &[i64]| -> Result<NoticePage> {
            Ok(serde_json::from_value(
                serde_json::json!({"notices":ids.iter().map(|id| notice(*id)).collect::<Vec<_>>(),"next_offset":null}),
            )?)
        };
        let mut view = View::new();
        view.notice_view = true;
        view.notice_offset = 7;
        view.notice_previous.push(0);
        view.update_notices(page(&[8, 9, 10])?);
        view.notice_current = 1;
        view.update_notices(page(&[])?);
        assert!(!view.notice_loaded);
        assert!(!matches!(
            view.key(key(KeyCode::Char('d'))),
            Action::Submit(_)
        ));
        assert_eq!(
            view.status.as_deref(),
            Some("Notices loading; retry dismissal when ready")
        );
        view.update_notices(page(&[8, 9, 10])?);
        assert_eq!(view.notices[view.notice_current].id, 9);
        assert!(matches!(
            view.key(key(KeyCode::Char('d'))),
            Action::Submit(Operation::DismissNotice { id: 9 })
        ));
        Ok(())
    }

    #[test]
    fn notice_fallback_searches_multiple_prior_pages() -> Result<()> {
        let page = |ids: &[i64]| -> Result<NoticePage> {
            Ok(serde_json::from_value(serde_json::json!({
                "notices": ids.iter().map(|id| serde_json::json!({
                    "id": id, "notice": {"identity": format!("n{id}"),
                    "agent": "a", "work": "work", "result": "done"},
                    "dismissed": false
                })).collect::<Vec<_>>(), "next_offset": null
            }))?)
        };
        let mut view = View::new();
        view.notice_view = true;
        view.notice_offset = 20;
        view.notice_previous = vec![0, 10];
        view.update_notices(page(&[21, 22])?);
        view.notice_current = 1;
        view.update_notices(page(&[])?);
        view.update_notices(page(&[30, 31])?);
        assert_eq!(view.notice_offset, 0);
        assert!(!view.notice_loaded);
        assert!(!matches!(
            view.key(key(KeyCode::Char('d'))),
            Action::Submit(_)
        ));
        view.update_notices(page(&[22, 23])?);
        assert_eq!(view.notices[view.notice_current].id, 22);
        assert!(matches!(
            view.key(key(KeyCode::Char('d'))),
            Action::Submit(Operation::DismissNotice { id: 22 })
        ));
        Ok(())
    }

    #[test]
    fn notice_refresh_finds_selection_moved_to_another_nonempty_page() -> Result<()> {
        let page = |ids: &[i64], next: Option<usize>| -> Result<NoticePage> {
            Ok(serde_json::from_value(serde_json::json!({
                "notices": ids.iter().map(|id| serde_json::json!({
                    "id": id, "notice": {"identity": format!("n{id}"),
                    "agent": "a", "work": "work", "result": "done"},
                    "dismissed": false
                })).collect::<Vec<_>>(), "next_offset": next
            }))?)
        };
        for target in [1, 5] {
            let mut view = View::new();
            view.notice_view = true;
            view.notice_offset = 2;
            view.notice_previous = vec![0];
            view.update_notices(page(&[target, 3], Some(4))?);
            view.notice_scroll.set(7);
            view.update_notices(page(&[3, 4], Some(4))?);
            assert!(!view.notice_loaded);
            assert_eq!(view.notice_offset, 0);
            if target == 1 {
                view.update_notices(page(&[1, 2], Some(2))?);
            } else {
                view.update_notices(page(&[1, 2], Some(2))?);
                view.update_notices(page(&[3, 4], Some(4))?);
                view.update_notices(page(&[5, 6], None)?);
            }
            assert!(view.notice_loaded);
            assert_eq!(view.notices[view.notice_current].id, target);
            assert_eq!(view.notice_scroll.get(), 7);
            assert!(
                matches!(view.key(key(KeyCode::Char('d'))), Action::Submit(Operation::DismissNotice { id }) if id == target)
            );
        }
        let mut view = View::new();
        view.notice_view = true;
        view.update_notices(page(&[7], None)?);
        view.update_notices(page(&[8], None)?);
        assert!(matches!(
            view.key(key(KeyCode::Char('d'))),
            Action::ReloadNotices
        ));
        assert!(!view.notice_loaded);
        assert!(view.notice_selection_scan.is_none());
        view.update_notices(page(&[7], None)?);
        view.update_notices(page(&[8], None)?);
        view.update_notices(page(&[8], None)?);
        assert!(view.notice_selection_scan.is_none());
        assert!(!view.notice_loaded);
        assert!(view
            .status
            .as_deref()
            .is_some_and(|s| s.contains("not found")));
        view.update_notices(page(&[8], None)?);
        assert_eq!(view.notices[view.notice_current].id, 8);
        Ok(())
    }

    #[test]
    fn inbox_refresh_recovers_selected_message_before_handling() -> Result<()> {
        let page = |ids: &[i64], next: Option<usize>| -> Result<InboxPage> {
            Ok(serde_json::from_value(serde_json::json!({
                "messages": ids.iter().map(|id| serde_json::json!({
                    "id": id, "message": {"identity": format!("m{id}"),
                    "channel": "team", "sender": "a", "target":
                    {"kind": "participant", "name": "operator"}, "body": "hello"}
                })).collect::<Vec<_>>(), "next_offset": next
            }))?)
        };
        for target in [1, 5] {
            let mut view = View::new();
            view.inbox_view = true;
            view.inbox_pending = true;
            view.inbox_offset = 2;
            view.inbox_previous = vec![0];
            view.update_inbox(page(&[target, 3], Some(4))?);
            view.inbox_scroll.set(7);
            view.update_inbox(page(&[3, 4], Some(4))?);
            assert!(!view.inbox_loaded);
            assert_eq!(view.inbox_offset, 0);
            view.update_inbox(page(&[1, 2], Some(2))?);
            if target == 5 {
                view.update_inbox(page(&[3, 4], Some(4))?);
                view.update_inbox(page(&[5, 6], None)?);
            }
            assert!(view.inbox_loaded && view.inbox_pending);
            assert_eq!(view.inbox[view.inbox_current].id, target);
            assert_eq!(view.inbox_scroll.get(), 7);
            assert!(
                matches!(view.key(key(KeyCode::Char('D'))), Action::Submit(Operation::SetMessageState { id, .. }) if id == target)
            );
        }
        let mut view = View::new();
        view.inbox_view = true;
        view.update_inbox(page(&[7], None)?);
        view.update_inbox(page(&[], None)?);
        assert!(matches!(
            view.key(key(KeyCode::Char('D'))),
            Action::ReloadInbox
        ));
        assert!(!view.inbox_loaded && view.inbox_selection_scan.is_none());
        assert!(view.inbox_review_required);
        view.update_inbox(page(&[7], None)?);
        view.update_inbox(page(&[], None)?);
        view.update_inbox(page(&[], None)?);
        assert!(view
            .status
            .as_deref()
            .is_some_and(|s| s.contains("not found")));
        assert!(!view.inbox_loaded);
        Ok(())
    }

    #[test]
    fn queue_submission_preserves_unrelated_selections() -> Result<()> {
        assert!(matches!(
            SubmissionKind::for_operation(&Operation::Answer { id: 42, index: 0 }),
            SubmissionKind::Answer
        ));
        assert!(matches!(
            SubmissionKind::for_operation(&Operation::AnswerCustom {
                id: 42,
                value: "yes".into()
            }),
            SubmissionKind::Answer
        ));
        assert!(matches!(
            SubmissionKind::for_operation(&Operation::AcknowledgeResurfacing {
                id: 42,
                identity: "ack".into()
            }),
            SubmissionKind::ResurfacingAck
        ));
        assert!(matches!(
            SubmissionKind::for_operation(&Operation::DeferDecision {
                id: 42,
                identity: "defer".into()
            }),
            SubmissionKind::Defer
        ));
        assert!(matches!(
            SubmissionKind::for_operation(&Operation::SetImportance {
                id: 42,
                importance: 3
            }),
            SubmissionKind::Importance
        ));
        assert!(matches!(
            SubmissionKind::for_operation(&Operation::DismissNotice { id: 7 }),
            SubmissionKind::Notice
        ));
        let mut view = View::new();
        let mut second = request(None, 0);
        second.id = 43;
        view.update_request_page(RequestPage {
            requests: vec![request(None, 0), second],
            next_offset: Some(10),
            newest_id: Some(43),
        });
        view.current = 1;
        view.request_offset = 5;
        view.request_previous = vec![0];
        view.update_notices(serde_json::from_value(serde_json::json!({"notices":[
            {"id":7,"notice":{"identity":"n7","agent":"a","work":"w","result":"done"},"dismissed":false},
            {"id":8,"notice":{"identity":"n8","agent":"a","work":"w","result":"done"},"dismissed":false}
        ],"next_offset":null}))?);
        view.notice_current = 1;
        view.notice_offset = 4;
        view.notice_previous = vec![0];
        let operation = Operation::SetMessageState {
            id: 9,
            participant: "operator".into(),
            state: "read".into(),
        };
        view.finish_queue_submission(
            SubmissionKind::for_operation(&operation),
            &serde_json::json!({"id":9,"participant":"operator","state":"read"}),
        );
        assert_eq!(
            (view.request_offset, view.current().map(|item| item.id)),
            (5, Some(43))
        );
        assert_eq!(
            (view.notice_offset, view.notices[view.notice_current].id),
            (4, 8)
        );
        view.toggle_notices();
        assert_eq!(
            (view.notice_offset, view.notices[view.notice_current].id),
            (4, 8)
        );
        view.toggle_notices();
        view.priority_edit = true;
        view.finish_queue_submission(SubmissionKind::Importance, &serde_json::json!({}));
        assert!(!view.priority_edit);
        assert_eq!(view.current().map(|item| item.id), Some(43));
        view.finish_queue_submission(SubmissionKind::Defer, &serde_json::json!({}));
        assert_eq!(view.current().map(|item| item.id), Some(43));
        view.finish_queue_submission(SubmissionKind::Answer, &serde_json::json!({}));
        assert!(!view.request_loaded);
        assert_eq!(
            (view.notice_offset, view.notices[view.notice_current].id),
            (4, 8)
        );
        view.update_request_page(RequestPage {
            requests: vec![request(None, 0)],
            next_offset: None,
            newest_id: None,
        });
        view.finish_queue_submission(SubmissionKind::Notice, &serde_json::json!({}));
        assert_eq!(view.current().map(|item| item.id), Some(42));
        assert!(!view.notice_loaded);
        Ok(())
    }

    #[test]
    fn hidden_notice_refresh_recovers_original_selection() -> Result<()> {
        let page = |ids: &[i64], next| -> Result<NoticePage> {
            Ok(serde_json::from_value(
                serde_json::json!({"notices":ids.iter().map(|id| serde_json::json!({"id":id,"notice":{"identity":format!("n{id}"),"agent":"a","work":"w","result":"done"},"dismissed":false})).collect::<Vec<_>>(),"next_offset":next}),
            )?)
        };
        let mut view = View::new();
        view.notice_view = true;
        view.update_notices(page(&[7, 8], Some(2))?);
        view.notice_current = 1;
        view.notice_offset = 2;
        view.notice_previous = vec![0];
        view.toggle_notices();
        view.status = Some("Unrelated action completed".into());
        view.update_notices(page(&[9], None)?);
        assert_eq!(view.notice_selection_scan, Some((8, 0)));
        assert_eq!(view.status.as_deref(), Some("Unrelated action completed"));
        view.update_notices(page(&[7, 8], Some(2))?);
        assert_eq!(view.notices[view.notice_current].id, 8);
        view.toggle_notices();
        assert_eq!(view.notices[view.notice_current].id, 8);
        assert!(view.notice_selection_scan.is_none());
        assert!(!view.notice_loaded);
        assert!(matches!(view.key(key(KeyCode::Char('d'))), Action::Redraw));
        view.update_notices(page(&[7, 8], Some(2))?);
        assert!(view.notice_loaded);
        assert!(matches!(
            view.key(key(KeyCode::Char('d'))),
            Action::Submit(Operation::DismissNotice { id: 8 })
        ));
        view.toggle_notices();
        view.toggle_notices();
        view.update_notices(page(&[9], None)?);
        assert_eq!(view.notice_selection_scan, Some((8, 0)));
        assert!(!view.notice_loaded);
        view.update_notices(page(&[7, 8], None)?);
        assert_eq!(view.notices[view.notice_current].id, 8);
        assert!(view.notice_loaded);
        Ok(())
    }

    #[test]
    fn notice_reentry_keeps_pending_intent_without_resurrecting_dismissed_item() -> Result<()> {
        let page = |ids: &[i64]| -> Result<NoticePage> {
            Ok(serde_json::from_value(
                serde_json::json!({"notices":ids.iter().map(|id| serde_json::json!({"id":id,"notice":{"identity":format!("n{id}"),"agent":"a","work":"w","result":"done"},"dismissed":false})).collect::<Vec<_>>(),"next_offset":null}),
            )?)
        };
        let mut view = View::new();
        view.notice_view = true;
        view.update_notices(page(&[7, 8])?);
        view.notice_current = 1;
        view.toggle_notices();
        view.toggle_notices();
        assert_eq!(view.notice_reenter_id, Some(8));
        assert!(!view.notice_loaded);
        view.toggle_notices();
        view.toggle_notices();
        assert_eq!(view.notice_reenter_id, Some(8));
        view.update_notices(page(&[7, 8])?);
        assert_eq!(view.notices[view.notice_current].id, 8);
        view.finish_queue_submission(SubmissionKind::Notice, &serde_json::json!({}));
        assert!(!view.notice_loaded);
        view.toggle_notices();
        view.toggle_notices();
        assert!(view.notice_reenter_id.is_none());
        view.update_notices(page(&[7])?);
        assert!(view.notice_loaded);
        assert!(view.notice_selection_scan.is_none());
        assert!(!view.notice_review_required);
        assert_eq!(view.notices[view.notice_current].id, 7);
        Ok(())
    }

    #[test]
    fn acknowledged_handling_refreshes_only_the_selected_filtered_message() -> Result<()> {
        let page: InboxPage = serde_json::from_value(serde_json::json!({
            "messages": [{"id": 7, "message": {"identity": "m7",
            "channel": "team", "sender": "a", "target":
            {"kind": "participant", "name": "operator"}, "body": "hello"}}],
            "next_offset": null
        }))?;
        let mut view = View::new();
        view.inbox_view = true;
        view.inbox_pending = true;
        view.update_inbox(page);
        for receipt in [
            serde_json::json!({"id": 8, "participant": "operator", "state": "handled"}),
            serde_json::json!({"id": 7, "participant": "other", "state": "handled"}),
            serde_json::json!({"id": 7, "participant": "operator", "state": "read"}),
        ] {
            view.refresh_after_handled_message(&receipt);
            assert!(view.inbox_loaded);
        }
        view.refresh_after_handled_message(
            &serde_json::json!({"id": 7, "participant": "operator", "state": "handled"}),
        );
        assert!(!view.inbox_loaded);
        assert!(view.inbox_selection_scan.is_none());
        assert!(view.inbox_pending);
        Ok(())
    }

    #[test]
    fn handled_receipt_resets_hidden_or_reentering_pending_inbox() -> Result<()> {
        let page = || -> Result<InboxPage> {
            Ok(serde_json::from_value(serde_json::json!({
                "messages": [{"id": 7, "message": {"identity": "m7", "channel": "team",
                "sender": "a", "target": {"kind": "participant", "name": "operator"},
                "body": "hello"}}], "next_offset": null
            }))?)
        };
        let receipt = serde_json::json!({"id": 7, "participant": "operator", "state": "handled"});
        for reenter in [false, true] {
            let mut view = View::new();
            view.inbox_view = true;
            view.inbox_pending = true;
            view.update_inbox(page()?);
            view.toggle_inbox();
            if reenter {
                view.toggle_inbox();
                assert_eq!(view.inbox_reenter_id, Some(7));
            }
            view.refresh_after_handled_message(&receipt);
            assert!(!view.inbox_loaded);
            assert!(view.inbox_reenter_id.is_none());
            assert!(view.inbox_selection_scan.is_none());
            if !reenter {
                view.toggle_inbox();
            }
            view.update_inbox(serde_json::from_value(serde_json::json!({
                "messages": [], "next_offset": null
            }))?);
            assert!(view.inbox_loaded);
            assert!(!view.inbox_review_required);
        }
        let mut all = View::new();
        all.inbox_view = true;
        all.inbox_pending = false;
        all.update_inbox(page()?);
        all.toggle_inbox();
        all.refresh_after_handled_message(&receipt);
        assert!(all.inbox_loaded);
        Ok(())
    }

    #[test]
    fn reverse_inbox_and_notice_wrap_reaches_last_page() -> Result<()> {
        for is_inbox in [true, false] {
            let mut view = View::new();
            view.list_focus = true;
            let inbox_page = |id, next| -> Result<InboxPage> {
                Ok(serde_json::from_value(
                    serde_json::json!({"messages":[{"id":id,"message":{"identity":format!("m{id}"),"channel":"team","sender":"a","target":{"kind":"participant","name":"operator"},"body":"hello"}}],"next_offset":next}),
                )?)
            };
            let notice_page = |id, next| -> Result<NoticePage> {
                Ok(serde_json::from_value(
                    serde_json::json!({"notices":[{"id":id,"notice":{"identity":format!("n{id}"),"agent":"a","work":"work","result":"done"},"dismissed":false}],"next_offset":next}),
                )?)
            };
            if is_inbox {
                view.inbox_view = true;
                view.update_inbox(inbox_page(1, Some(1))?);
            } else {
                view.notice_view = true;
                view.update_notices(notice_page(1, Some(1))?);
            }
            assert!(matches!(
                view.key(key(KeyCode::Up)),
                Action::ReloadInbox | Action::ReloadNotices
            ));
            if is_inbox {
                view.update_inbox(inbox_page(2, Some(2))?);
            } else {
                view.update_notices(notice_page(2, Some(2))?);
            }
            assert!(view.advance_wrap_scan(true));
            if is_inbox {
                view.update_inbox(inbox_page(3, None)?);
            } else {
                view.update_notices(notice_page(3, None)?);
            }
            assert!(!view.advance_wrap_scan(true));
            assert!(view.wrap_scan.is_none());
            if is_inbox {
                assert_eq!(
                    view.inbox.get(view.inbox_current).map(|item| item.id),
                    Some(3)
                );
                assert_eq!(view.inbox_previous, vec![0, 1]);
            } else {
                assert_eq!(
                    view.notices.get(view.notice_current).map(|item| item.id),
                    Some(3)
                );
                assert_eq!(view.notice_previous, vec![0, 1]);
            }
        }
        Ok(())
    }

    #[test]
    fn recommendation_is_first_and_requires_enter() {
        let mut view = View::new();
        view.update(vec![request(Some(2), 3)]);
        view.request_loaded = true;
        assert_eq!(view.choices(), vec![2, 0, 1]);
        assert_eq!(view.selected, Some(0));
        assert!(matches!(
            view.key(key(KeyCode::Enter)),
            Action::Submit(Operation::Answer { id: 42, index: 2 })
        ));
        view.key(key(KeyCode::Char('2')));
        assert!(matches!(
            view.key(key(KeyCode::Enter)),
            Action::Submit(Operation::Answer { id: 42, index: 0 })
        ));
    }

    #[test]
    fn decision_choice_wrap_keeps_preview_and_does_not_submit() -> Result<()> {
        let mut view = View::new();
        view.update(vec![request(Some(1), 2)]);
        view.request_loaded = true;
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(80, 24))?;
        assert!(matches!(view.key(key(KeyCode::Up)), Action::Redraw));
        assert_eq!(view.selected, Some(2)); // Custom answer follows both choices.
        display_queue_at(&mut screen, &mut view, Some(100))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(80)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(output.contains("> 3. Custom answer"), "{output}");
        assert!(matches!(view.key(key(KeyCode::Down)), Action::Redraw));
        assert_eq!(view.selected, Some(0));
        display_queue_at(&mut screen, &mut view, Some(100))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(80)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(output.contains("> 1. [recommended] option 1"), "{output}");
        view.update(vec![request(None, 0)]);
        assert!(matches!(view.key(key(KeyCode::Up)), Action::Redraw));
        assert_eq!(view.selected, Some(0));
        assert!(matches!(view.key(key(KeyCode::Down)), Action::Redraw));
        assert_eq!(view.selected, Some(0));
        Ok(())
    }

    #[test]
    fn project_selection_wrap_handles_empty_single_and_multiple() -> Result<()> {
        let mut view = View::new();
        view.overview = Some(OverviewView::default());
        let overview = view.overview.as_mut().expect("overview");
        overview.project_mode = true;
        overview.projects = Some(Vec::new());
        assert!(matches!(view.key(key(KeyCode::Up)), Action::Redraw));
        assert_eq!(
            view.overview.as_ref().expect("overview").project_selected,
            0
        );
        let projects: Vec<ProjectRecord> = serde_json::from_value(serde_json::json!([
            {"id":"a", "description":"first", "status":"in_progress", "priority":0, "decision_count":0},
            {"id":"done", "description":"finished", "status":"completed", "priority":0, "decision_count":0},
            {"id":"b", "description":"last", "status":"blocked", "priority":0, "decision_count":0}
        ]))?;
        view.overview.as_mut().expect("overview").projects = Some(projects);
        assert!(matches!(view.key(key(KeyCode::Up)), Action::Redraw));
        assert_eq!(
            view.overview.as_ref().expect("overview").project_selected,
            1
        );
        assert!(matches!(view.key(key(KeyCode::Down)), Action::Redraw));
        assert_eq!(
            view.overview.as_ref().expect("overview").project_selected,
            0
        );
        view.overview
            .as_mut()
            .expect("overview")
            .projects
            .as_mut()
            .expect("projects")
            .truncate(1);
        assert!(matches!(view.key(key(KeyCode::Up)), Action::Redraw));
        assert_eq!(
            view.overview.as_ref().expect("overview").project_selected,
            0
        );
        Ok(())
    }

    #[test]
    fn recommendation_marker_identifies_only_actual_recommendation() -> Result<()> {
        let mut view = View::new();
        view.update(vec![request(Some(2), 3)]);
        view.request_loaded = true;
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(80, 24))?;
        display_queue_at(&mut screen, &mut view, Some(100))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(80)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!output.contains("Recommendation: first answer"));
        assert!(output.contains("Recommendation reason: reason"));
        assert!(output.contains("> 1. [recommended] option 2"));
        assert_eq!(output.matches("[recommended]").count(), 1);
        let mut long = request(Some(0), 1);
        long.request.options = vec!["long option ".repeat(20)];
        view.update(vec![long]);
        display_queue_at(&mut screen, &mut view, Some(100))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(80)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(output.contains("> 1. [recommended]"));
        let mut unrecommended = request(None, 2);
        unrecommended.request.reason = None;
        view.update(vec![unrecommended]);
        display_queue_at(&mut screen, &mut view, Some(100))?;
        let output = screen
            .backend()
            .buffer()
            .content
            .chunks(80)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(output.contains("> 1. option 0"));
        assert!(!output.contains("[recommended]") && !output.contains("Recommendation:"));
        Ok(())
    }

    #[test]
    fn detail_properties_align_and_only_ui_labels_are_emphasized() -> Result<()> {
        for width in [40, 100] {
            let mut view = View::new();
            let mut item = request(None, 1);
            item.request.agent = "agent".into();
            item.request.question = "value\nFrom: forged".into();
            item.request.explanation = Some("because".into());
            item.request.context = Some("context-value".into());
            item.importance = 3;
            view.update(vec![item]);
            view.request_loaded = true;
            let mut screen = Terminal::new(ratatui::backend::TestBackend::new(width, 40))?;
            display_queue_at(&mut screen, &mut view, Some(100))?;
            let rows = screen
                .backend()
                .buffer()
                .content
                .chunks(usize::from(width))
                .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>();
            let from_row = rows
                .iter()
                .position(|row| row.contains("From: agent"))
                .expect("sender row");
            let question_row = rows
                .iter()
                .position(|row| row.contains("Question: value"))
                .expect("question row");
            let forged_row = rows
                .iter()
                .rposition(|row| row.contains("From: forged"))
                .expect("supplied row");
            assert!(rows.iter().any(|row| row.contains("Importance: 3")));
            assert!(rows.iter().any(|row| row.contains("Explanation: because")));
            assert!(rows
                .iter()
                .any(|row| row.contains("Context: context-value")));
            assert_eq!(
                rows[from_row].find("agent"),
                rows[question_row].find("value")
            );
            let buffer = screen.backend().buffer();
            let label_column = rows[question_row].find("Question:").expect("label column");
            let forged_column = rows[forged_row].find("From:").expect("supplied column");
            assert!(
                buffer.content[question_row * usize::from(width) + label_column]
                    .modifier
                    .contains(Modifier::BOLD)
            );
            assert!(
                !buffer.content[forged_row * usize::from(width) + forged_column]
                    .modifier
                    .contains(Modifier::BOLD)
            );

            view.notice_view = true;
            view.notice_loaded = true;
            view.notices.push(serde_json::from_value(serde_json::json!({"id":1,"notice":{"identity":"n","agent":"agent","work":"work-value","result":"done-value"},"dismissed":false}))?);
            display_queue_at(&mut screen, &mut view, Some(100))?;
            let rows = screen
                .backend()
                .buffer()
                .content
                .chunks(usize::from(width))
                .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>();
            let work = rows
                .iter()
                .find(|row| row.contains("Work: work-value"))
                .expect("work row");
            let result = rows
                .iter()
                .find(|row| row.contains("Result: done-value"))
                .expect("result row");
            assert_eq!(work.find("work-value"), result.find("done-value"));
        }
        Ok(())
    }

    #[test]
    fn decision_properties_remain_reachable_in_minimum_layout() -> Result<()> {
        let mut item = request(None, 1);
        item.request.agent = "agent-unique".into();
        item.request.question = "question-unique".into();
        item.request.explanation = Some("explanation-unique".into());
        item.request.context = Some("context-unique".into());
        item.importance = 3;
        let mut view = View::new();
        view.update(vec![item]);
        view.request_loaded = true;
        view.follow_answer = false;
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
        display_queue_at(&mut screen, &mut view, Some(100))?;
        let max = view.detail_max.get();
        let mut observed = String::new();
        for offset in 0..=max {
            view.detail_scroll.set(offset);
            display_queue_at(&mut screen, &mut view, Some(100))?;
            for row in screen.backend().buffer().content.chunks(40) {
                observed.push_str(&row.iter().map(|cell| cell.symbol()).collect::<String>());
                observed.push('\n');
            }
        }
        for value in [
            "agent-unique",
            "question-unique",
            "Importance: 3",
            "explanation-unique",
            "context-unique",
        ] {
            assert!(observed.contains(value), "missing {value}: {observed}");
        }
        assert_eq!(view.requests[0].id, 42);
        assert!(!view.busy && !view.editing);
        Ok(())
    }

    #[test]
    fn page_keys_do_not_skip_detail_lines_in_narrow_or_wide_layouts() -> Result<()> {
        for (width, height) in [(40, 12), (100, 24)] {
            let mut item = request(None, 1);
            item.request.explanation = Some(
                (0..24)
                    .map(|index| format!("line-{index:02}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
            let mut view = View::new();
            view.update(vec![item]);
            view.request_loaded = true;
            view.list_focus = false;
            view.follow_answer = false;
            let mut screen = Terminal::new(ratatui::backend::TestBackend::new(width, height))?;
            let mut observed = String::new();
            loop {
                display_queue_at(&mut screen, &mut view, Some(100))?;
                for row in screen.backend().buffer().content.chunks(usize::from(width)) {
                    observed.push_str(&row.iter().map(|cell| cell.symbol()).collect::<String>());
                    observed.push('\n');
                }
                if view.detail_actual.get() == view.detail_max.get() {
                    break;
                }
                let previous = view.detail_actual.get();
                assert!(matches!(view.key(key(KeyCode::PageDown)), Action::Redraw));
                display_queue_at(&mut screen, &mut view, Some(100))?;
                assert!(view.detail_actual.get() > previous, "page did not advance");
            }
            for index in 0..24 {
                let line = format!("line-{index:02}");
                assert!(
                    observed.contains(&line),
                    "missing {line} at {width}x{height}"
                );
            }
            assert!(matches!(view.key(key(KeyCode::PageUp)), Action::Redraw));
            display_queue_at(&mut screen, &mut view, Some(100))?;
            assert!(view.detail_actual.get() < view.detail_max.get());
            assert!(!view.busy && !view.editing);
        }
        Ok(())
    }

    #[test]
    fn page_keys_use_visible_detail_height_in_inbox_and_notices() -> Result<()> {
        for kind in ["inbox", "notice"] {
            let mut view = View::new();
            view.list_focus = false;
            if kind == "inbox" {
                view.inbox_view = true;
                view.inbox_loaded = true;
                view.inbox.push(serde_json::from_value(serde_json::json!({
                    "id": 1,
                    "message": {"identity":"m", "channel":"team", "sender":"a",
                        "target":{"kind":"participant","name":"operator"}, "body":"x".repeat(500)}
                }))?);
            } else {
                view.notice_view = true;
                view.notice_loaded = true;
                view.notices.push(serde_json::from_value(serde_json::json!({
                    "id":1, "notice":{"identity":"n", "agent":"a", "work":"work", "result":"x".repeat(500)},
                    "dismissed":false
                }))?);
            }
            let mut screen = Terminal::new(ratatui::backend::TestBackend::new(40, 12))?;
            display_queue_at(&mut screen, &mut view, Some(100))?;
            assert_eq!(view.detail_page_step.get(), 3, "{kind}");
            assert!(
                view.detail_max.get() > view.detail_page_step.get(),
                "{kind}"
            );
            assert!(matches!(view.key(key(KeyCode::PageDown)), Action::Redraw));
            display_queue_at(&mut screen, &mut view, Some(100))?;
            assert_eq!(view.detail_actual.get(), 3, "{kind}");
            assert!(matches!(view.key(key(KeyCode::PageUp)), Action::Redraw));
            display_queue_at(&mut screen, &mut view, Some(100))?;
            assert_eq!(view.detail_actual.get(), 0, "{kind}");
            assert!(!view.busy && !view.editing);
        }
        Ok(())
    }

    #[test]
    fn no_recommendation_and_many_choices_can_reach_custom() {
        let mut view = View::new();
        view.update(vec![request(None, 12)]);
        view.request_loaded = true;
        assert_eq!(view.selected, Some(0));
        assert!(!view.editing && !view.busy);
        assert!(matches!(
            view.key(key(KeyCode::Enter)),
            Action::Submit(Operation::Answer { id: 42, index: 0 })
        ));
        for _ in 0..12 {
            view.key(key(KeyCode::Char('j')));
        }
        assert_eq!(view.selected, Some(12));
        assert!(matches!(view.key(key(KeyCode::Enter)), Action::Redraw));
        for c in "鳥 q".chars() {
            view.key(key(KeyCode::Char(c)));
        }
        assert!(
            matches!(view.key(key(KeyCode::Enter)), Action::Submit(Operation::AnswerCustom { id: 42, value }) if value == "鳥 q")
        );
    }

    #[test]
    fn empty_suggestions_preselect_custom_without_editing_or_submission() {
        let mut view = View::new();
        view.update(vec![request(None, 0)]);
        view.request_loaded = true;
        assert_eq!(view.selected, Some(0));
        assert!(!view.editing && !view.busy && view.custom.is_empty());
        assert!(matches!(view.key(key(KeyCode::Enter)), Action::Redraw));
        assert!(view.editing && view.custom.is_empty());
        assert!(matches!(view.key(key(KeyCode::Enter)), Action::Redraw));
    }

    #[test]
    fn custom_answer_cursor_edits_unicode_graphemes_at_boundaries() {
        let mut view = View::new();
        view.update(vec![request(None, 0)]);
        view.request_loaded = true;
        view.selected = Some(0);
        view.key(key(KeyCode::Enter));
        for c in "ae\u{301}c".chars() {
            view.key(key(KeyCode::Char(c)));
        }
        view.key(key(KeyCode::Left));
        view.key(key(KeyCode::Char('鳥')));
        assert_eq!(view.custom, "ae\u{301}鳥c");
        view.key(key(KeyCode::Left));
        view.key(key(KeyCode::Backspace));
        assert_eq!(view.custom, "a鳥c");
        view.key(key(KeyCode::Home));
        view.key(key(KeyCode::Backspace));
        view.key(key(KeyCode::Delete));
        assert_eq!(view.custom, "鳥c");
        view.key(key(KeyCode::End));
        view.key(key(KeyCode::Right));
        view.key(key(KeyCode::Delete));
        assert_eq!(view.custom, "鳥c");
        assert!(
            matches!(view.key(key(KeyCode::Enter)), Action::Submit(Operation::AnswerCustom { value, .. }) if value == "鳥c")
        );
    }

    #[test]
    fn page_shift_keeps_custom_draft_with_original_request() {
        let mut view = View::new();
        view.update_request_page(RequestPage {
            requests: vec![request(None, 0)],
            next_offset: None,
            newest_id: Some(42),
        });
        view.key(key(KeyCode::Char('j')));
        view.key(key(KeyCode::Enter));
        for c in "draft".chars() {
            view.key(key(KeyCode::Char(c)));
        }
        let mut other = request(None, 0);
        other.id = 43;
        view.update_request_page(RequestPage {
            requests: vec![other.clone()],
            next_offset: Some(1),
            newest_id: Some(43),
        });
        assert!(view.draft_request_missing);
        assert_eq!(view.current().map(|item| item.id), Some(42));
        assert!(
            matches!(view.key(key(KeyCode::Enter)), Action::Submit(Operation::AnswerCustom { id: 42, value }) if value == "draft")
        );
        view.key(key(KeyCode::Esc));
        view.update_request_page(RequestPage {
            requests: vec![other],
            next_offset: Some(1),
            newest_id: Some(43),
        });
        view.update_request_page(RequestPage {
            requests: vec![],
            next_offset: None,
            newest_id: Some(43),
        });
        let mut replacement = request(None, 0);
        replacement.id = 43;
        view.update_request_page(RequestPage {
            requests: vec![replacement],
            next_offset: None,
            newest_id: Some(43),
        });
        assert_eq!(view.current().map(|item| item.id), Some(43));
        assert!(!view.draft_request_missing);
    }

    #[test]
    fn unrelated_wrap_search_does_not_retarget_background_queues() -> Result<()> {
        let requests = |id| RequestPage {
            requests: vec![{
                let mut item = request(None, 0);
                item.id = id;
                item
            }],
            next_offset: None,
            newest_id: None,
        };
        let notices = |id| -> Result<NoticePage> {
            Ok(serde_json::from_value(serde_json::json!({
                "notices": [{"id": id, "notice": {"identity": format!("n{id}"), "agent": "a", "work": "w", "result": "done"}, "dismissed": false}],
                "next_offset": null
            }))?)
        };
        for queue in [WrapQueue::Inbox, WrapQueue::Notices] {
            let mut view = View::new();
            view.update_request_page(requests(7));
            view.inbox_view = queue == WrapQueue::Inbox;
            view.notice_view = queue == WrapQueue::Notices;
            view.wrap_scan = Some((queue, 2));
            view.update_request_page(requests(8));
            assert_eq!(view.request_selection_scan, Some((7, 0)));
            assert!(view.wrap_scan == Some((queue, 2)));
        }
        for queue in [WrapQueue::Decisions, WrapQueue::Inbox] {
            let mut view = View::new();
            view.update_notices(notices(7)?);
            view.inbox_view = queue == WrapQueue::Inbox;
            view.wrap_scan = Some((queue, 2));
            view.update_notices(notices(8)?);
            assert_eq!(view.notice_selection_scan, Some((7, 0)));
            assert!(view.wrap_scan == Some((queue, 2)));
        }
        Ok(())
    }

    #[test]
    fn hidden_decision_refresh_preserves_selection_and_other_status() {
        let page = |ids: &[i64], next| RequestPage {
            requests: ids
                .iter()
                .map(|id| {
                    let mut item = request(None, 0);
                    item.id = *id;
                    item
                })
                .collect(),
            next_offset: next,
            newest_id: None,
        };
        for inbox in [false, true] {
            let mut view = View::new();
            view.update_request_page(page(&[7, 8], None));
            view.current = 1;
            if inbox {
                view.toggle_inbox();
            } else {
                view.toggle_notices();
            }
            view.status = Some("Other queue status".into());
            view.update_request_page(page(&[7, 9], None));
            assert_eq!(view.request_selection_scan, Some((8, 0)));
            assert_eq!(view.status.as_deref(), Some("Other queue status"));
            view.update_request_page(page(&[7, 8], None));
            assert_eq!(view.current().map(|item| item.id), Some(8));
            assert_eq!(view.status.as_deref(), Some("Other queue status"));
            view.update_request_page(page(&[9], None));
            view.update_request_page(page(&[9], None));
            assert!(view.request_review_required);
            assert_eq!(view.status.as_deref(), Some("Other queue status"));
            if inbox {
                view.toggle_inbox();
            } else {
                view.toggle_notices();
            }
            assert!(view
                .status
                .as_deref()
                .is_some_and(|s| s.contains("review selection")));
        }
    }

    #[test]
    fn decision_refresh_recovers_selected_identity_across_pages() {
        let page = |ids: &[i64], next| RequestPage {
            requests: ids
                .iter()
                .map(|id| {
                    let mut item = request(None, 0);
                    item.id = *id;
                    item
                })
                .collect(),
            next_offset: next,
            newest_id: None,
        };
        for target in [1, 5] {
            let mut view = View::new();
            view.request_offset = 2;
            view.request_previous = vec![0];
            view.update_request_page(page(&[target, 3], Some(4)));
            view.detail_scroll.set(7);
            view.update_request_page(page(&[3, 4], Some(4)));
            assert!(!view.request_loaded);
            assert_eq!(view.request_offset, 0);
            // Even if stale selection state changes, recovery uses the
            // identity captured when the scan started.
            view.current = 1;
            view.update_request_page(page(&[1, 2], Some(2)));
            if target == 5 {
                view.update_request_page(page(&[3, 4], Some(4)));
                view.update_request_page(page(&[5, 6], None));
            }
            assert!(view.request_loaded);
            assert_eq!(view.current().map(|item| item.id), Some(target));
            assert_eq!(view.detail_scroll.get(), 7);
        }
        let mut view = View::new();
        view.update_request_page(page(&[7], None));
        view.update_request_page(page(&[8], None));
        assert!(matches!(
            view.key(key(KeyCode::Enter)),
            Action::ReloadRequests
        ));
        assert!(!view.request_loaded && view.request_selection_scan.is_none());
        assert!(view.request_review_required);
        view.update_request_page(page(&[7], None));
        view.detail_page = Some(0);
        view.update_request_page(page(&[8], None));
        assert!(matches!(view.key(key(KeyCode::Esc)), Action::Redraw));
        assert!(view.detail_page.is_none() && view.request_selection_scan.is_some());
        assert!(matches!(
            view.key(key(KeyCode::Enter)),
            Action::ReloadRequests
        ));
    }

    #[tokio::test]
    async fn queue_recovery_uses_real_bounded_storage_pages() -> Result<()> {
        let directory = std::env::temp_dir().join(format!(
            "aviary-selection-page-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("test clock after epoch")
                .as_nanos()
        ));
        std::fs::create_dir(&directory)?;
        let path = directory.join("state.sqlite");
        let storage =
            crate::storage::Storage::open(path.to_str().expect("temporary path is UTF-8")).await?;
        for number in 0..10 {
            let operation: Operation = serde_json::from_value(serde_json::json!({
                "op": "submit", "request": {"identity": format!("page-{number}"),
                "agent": "agent", "question": format!("Question {number}"),
                "options": [], "importance": 1, "context": "x".repeat(120_000)}
            }))?;
            storage.handle(operation).await?;
        }
        let read = |offset| Operation::GroupedDecisionQueue {
            offset,
            include_seen: true,
        };
        let first: RequestPage = serde_json::from_value(storage.handle(read(0)).await?)?;
        assert!(first.next_offset.is_some());
        let target = first.requests.last().expect("nonempty first page").id;
        let mut view = View::new();
        view.update_request_page(first);
        view.current = view.requests.len() - 1;
        storage
            .handle(serde_json::from_value(serde_json::json!({
                "op": "submit", "request": {"identity": "new-priority", "agent": "agent",
                "question": "Earlier priority", "options": [], "importance": 5,
                "context": "x".repeat(120_000)}
            }))?)
            .await?;
        let shifted: RequestPage = serde_json::from_value(storage.handle(read(0)).await?)?;
        assert!(!shifted.requests.iter().any(|item| item.id == target));
        view.update_request_page(shifted);
        assert!(!view.request_loaded);
        for _ in 0..10 {
            let page: RequestPage =
                serde_json::from_value(storage.handle(read(view.request_offset)).await?)?;
            view.update_request_page(page);
            if view.request_loaded {
                break;
            }
        }
        assert!(view.request_loaded);
        assert_eq!(view.current().map(|item| item.id), Some(target));
        assert!(matches!(view.key(key(KeyCode::Char('p'))), Action::Redraw));
        let Action::Submit(op @ Operation::SetImportance { id, importance: 4 }) =
            view.key(key(KeyCode::Char('4')))
        else {
            panic!("expected importance action")
        };
        assert_eq!(id, target);
        assert_eq!(storage.handle(op).await?["importance"], 4);
        for number in 0..10 {
            storage
                .seed_legacy_notice(serde_json::json!({"identity":format!("notice-{number}"),
                    "agent":"agent", "work":format!("Notice {number}"),
                    "result":"x".repeat(120_000), "priority":1}))
                .await?;
        }
        let notices = |offset| Operation::NoticesPage {
            include_dismissed: false,
            offset,
            include_seen: true,
            include_order: false,
        };
        let first: NoticePage = serde_json::from_value(storage.handle(notices(0)).await?)?;
        assert!(first.next_offset.is_some());
        let target_notice = first.notices.last().expect("nonempty notice page").id;
        view.notice_view = true;
        view.update_notices(first);
        view.notice_current = view.notices.len() - 1;
        storage
            .seed_legacy_notice(
                serde_json::json!({"identity":"notice-priority", "agent":"agent",
                "work":"Earlier notice", "result":"x".repeat(120_000), "priority":5}),
            )
            .await?;
        let shifted: NoticePage = serde_json::from_value(storage.handle(notices(0)).await?)?;
        assert!(!shifted.notices.iter().any(|item| item.id == target_notice));
        view.update_notices(shifted);
        for _ in 0..10 {
            let page: NoticePage =
                serde_json::from_value(storage.handle(notices(view.notice_offset)).await?)?;
            view.update_notices(page);
            if view.notice_loaded {
                break;
            }
        }
        assert_eq!(view.notices[view.notice_current].id, target_notice);
        let Action::Submit(op @ Operation::DismissNotice { id }) =
            view.key(key(KeyCode::Char('d')))
        else {
            panic!("expected dismissal")
        };
        assert_eq!(id, target_notice);
        assert_eq!(storage.handle(op).await?["dismissed"], true);

        storage
            .handle(serde_json::from_value(
                serde_json::json!({"op":"create_channel",
            "channel":{"name":"team", "members":["operator", "agent"]}}),
            )?)
            .await?;
        for number in 0..10 {
            storage.handle(serde_json::from_value(serde_json::json!({
                "op":"send_message", "message":{"identity":format!("message-{number}"),
                "channel":"team", "sender":"agent", "target":{"kind":"participant", "name":"operator"},
                "body":format!("Message {number} {}", "x".repeat(120_000))}
            }))?).await?;
        }
        let inbox = |offset| Operation::PendingInboxPage {
            participant: "operator".into(),
            offset,
            include_seen: true,
        };
        let decode = |mut value: serde_json::Value| -> Result<InboxPage> {
            for item in value["messages"].as_array_mut().expect("message array") {
                let object = item.as_object_mut().expect("message object");
                let state = object.remove("state").expect("recipient state");
                object.insert("recipient_state".into(), state);
            }
            Ok(serde_json::from_value(value)?)
        };
        let first = decode(storage.handle(inbox(0)).await?)?;
        let second_offset = first.next_offset.expect("inbox has multiple pages");
        let handled = first.messages[0].id;
        let second = decode(storage.handle(inbox(second_offset)).await?)?;
        let target_message = second.messages[0].id;
        view.notice_view = false;
        view.inbox_view = true;
        view.inbox_pending = true;
        view.inbox_offset = second_offset;
        view.inbox_previous = vec![0];
        view.update_inbox(second);
        storage
            .handle(Operation::SetMessageState {
                id: handled,
                participant: "operator".into(),
                state: "handled".into(),
            })
            .await?;
        let shifted = decode(storage.handle(inbox(second_offset)).await?)?;
        assert!(!shifted
            .messages
            .iter()
            .any(|item| item.id == target_message));
        view.update_inbox(shifted);
        for _ in 0..10 {
            let page = decode(storage.handle(inbox(view.inbox_offset)).await?)?;
            view.update_inbox(page);
            if view.inbox_loaded {
                break;
            }
        }
        assert_eq!(view.inbox[view.inbox_current].id, target_message);
        let Action::Submit(op @ Operation::SetMessageState { id, .. }) =
            view.key(key(KeyCode::Char('D')))
        else {
            panic!("expected handling action")
        };
        assert_eq!(id, target_message);
        assert_eq!(storage.handle(op).await?["state"], "handled");
        drop(storage);
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[test]
    fn completed_queue_search_preserves_unrelated_status() -> Result<()> {
        let mut view = View::new();
        view.status = Some("Review the current selection and press Enter before acting".into());
        view.request_selection_scan = Some((42, 0));
        view.update_request_page(RequestPage {
            requests: vec![request(None, 0)],
            next_offset: None,
            newest_id: None,
        });
        assert!(view
            .status
            .as_deref()
            .is_some_and(|status| status.starts_with("Review")));

        view.notice_selection_scan = Some((7, 0));
        view.update_notices(serde_json::from_value(serde_json::json!({"notices":[{
            "id":7,"notice":{"identity":"n7","agent":"a","work":"w","result":"done"},"dismissed":false
        }],"next_offset":null}))?);
        assert!(view
            .status
            .as_deref()
            .is_some_and(|status| status.starts_with("Review")));

        view.inbox_selection_scan = Some((9, 0));
        view.update_inbox(serde_json::from_value(serde_json::json!({"messages":[{
            "id":9,"message":{"identity":"m9","channel":"team","sender":"a", "target":{"kind":"participant","name":"operator"},"body":"hello"}
        }],"next_offset":null}))?);
        assert!(view
            .status
            .as_deref()
            .is_some_and(|status| status.starts_with("Review")));

        view.status = Some(FINDING_MESSAGE.into());
        view.inbox_selection_scan = Some((9, 0));
        view.update_inbox(serde_json::from_value(serde_json::json!({"messages":[{
            "id":9,"message":{"identity":"m9","channel":"team","sender":"a", "target":{"kind":"participant","name":"operator"},"body":"hello"}
        }],"next_offset":null}))?);
        assert!(view.status.is_none());
        Ok(())
    }

    #[test]
    fn mouse_does_not_retarget_a_queue_during_selection_recovery() {
        for queue in 0..3 {
            let mut view = View::new();
            view.list_focus = true;
            match queue {
                0 => view.request_selection_scan = Some((1, 0)),
                1 => {
                    view.inbox_view = true;
                    view.inbox_selection_scan = Some((1, 0));
                }
                _ => {
                    view.notice_view = true;
                    view.notice_selection_scan = Some((1, 0));
                }
            }
            let click = MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: 3,
                row: 3,
                modifiers: KeyModifiers::NONE,
            };
            let wheel = MouseEvent {
                kind: MouseEventKind::ScrollDown,
                ..click
            };
            assert!(matches!(view.mouse_click(click, 100, 30), Action::None));
            assert!(matches!(view.mouse_scroll(wheel, 100, 30), Action::None));
        }
    }

    #[test]
    fn mouse_dispatch_preserves_queue_search_during_view_switches() {
        let mut view = View::new();
        view.request_selection_scan = Some((42, 1));
        let wheel = MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 3,
            row: 3,
            modifiers: KeyModifiers::NONE,
        };
        assert!(matches!(view.route_mouse(wheel, 100, 30), Action::None));
        assert_eq!(view.request_selection_scan, Some((42, 1)));
        let click_header = |view: &mut View, notice: bool| {
            let inbox_x = 20;
            let column = if notice { inbox_x + 8 } else { inbox_x };
            let down = MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column,
                row: 0,
                modifiers: KeyModifiers::NONE,
            };
            let up = MouseEvent {
                kind: MouseEventKind::Up(MouseButton::Left),
                ..down
            };
            assert!(matches!(view.route_mouse(down, 100, 30), Action::None));
            view.route_mouse(up, 100, 30)
        };
        assert!(matches!(click_header(&mut view, true), Action::None));
        view.toggle_notices();
        assert_eq!(view.request_selection_scan, Some((42, 1)));
        view.notice_selection_scan = Some((7, 2));
        assert!(matches!(click_header(&mut view, false), Action::None));
        view.toggle_inbox();
        assert_eq!(view.notice_selection_scan, Some((7, 2)));
        view.inbox_selection_scan = Some((9, 3));
        assert!(matches!(click_header(&mut view, true), Action::None));
        view.toggle_notices();
        assert_eq!(view.inbox_selection_scan, Some((9, 3)));
        assert_eq!(view.notice_selection_scan, Some((7, 2)));
        let mut wrap = View::new();
        wrap.wrap_scan = Some((WrapQueue::Decisions, 0));
        assert!(matches!(
            wrap.route_mouse(wheel, 100, 30),
            Action::ReloadRequests
        ));
        assert!(wrap.wrap_scan.is_none());
    }

    #[test]
    fn inbox_reentry_recovers_identity_and_respects_filter_changes() -> Result<()> {
        let page = |ids: &[i64]| -> Result<InboxPage> {
            Ok(serde_json::from_value(serde_json::json!({
                "messages": ids.iter().map(|id| serde_json::json!({
                    "id": id, "message": {"identity": format!("m{id}"), "channel": "team",
                    "sender": "a", "target": {"kind": "participant", "name": "operator"},
                    "body": "hello", "expects_reply": true}
                })).collect::<Vec<_>>(), "next_offset": null
            }))?)
        };
        for pending in [false, true] {
            let mut view = View::new();
            view.inbox_view = true;
            view.inbox_pending = pending;
            view.update_inbox(page(&[7, 8])?);
            view.inbox_current = 1;
            view.toggle_inbox();
            view.toggle_inbox();
            assert_eq!(view.inbox_reenter_id, Some(8));
            assert!(!view.inbox_loaded);
            assert!(matches!(view.key(key(KeyCode::Char('D'))), Action::None));
            view.toggle_inbox();
            view.toggle_inbox();
            assert_eq!(view.inbox_reenter_id, Some(8));
            view.update_inbox(page(&[9])?);
            assert_eq!(view.inbox_selection_scan, Some((8, 0)));
            assert!(!view.inbox_loaded);
            view.update_inbox(page(&[7, 8])?);
            assert_eq!(view.inbox[view.inbox_current].id, 8);
            assert!(view.inbox_loaded);
            view.toggle_inbox();
            view.toggle_inbox();
            assert!(matches!(
                view.key(key(KeyCode::Char('U'))),
                Action::ReloadInbox
            ));
            assert!(view.inbox_reenter_id.is_none());
            view.update_inbox(page(&[9])?);
            assert_eq!(view.inbox[view.inbox_current].id, 9);
        }
        Ok(())
    }

    #[test]
    fn configured_workspace_key_preserves_queue_safety() -> Result<()> {
        let mut view = View::new();
        view.keybindings = serde_json::from_value(serde_json::json!({"workspace":"F6"}))?;
        let mut item = request(None, 0);
        item.id = 7;
        view.update_request_page(RequestPage {
            requests: vec![item],
            next_offset: None,
            newest_id: None,
        });
        assert!(matches!(view.key(key(KeyCode::Char('O'))), Action::None));
        assert!(matches!(
            view.key(key(KeyCode::F(6))),
            Action::OpenWorkspace(_)
        ));
        view.request_review_required = true;
        assert!(matches!(view.key(key(KeyCode::F(6))), Action::Redraw));
        view.request_review_required = false;
        view.inbox_view = true;
        view.update_inbox(serde_json::from_value(serde_json::json!({"messages":[{
            "id":9,"message":{"identity":"m9","channel":"team","sender":"a",
            "target":{"kind":"participant","name":"operator"},"body":"hello"}
        }],"next_offset":null}))?);
        assert!(matches!(
            view.key(key(KeyCode::F(6))),
            Action::OpenWorkspace(_)
        ));
        view.connection_unavailable = true;
        assert!(matches!(view.key(key(KeyCode::F(6))), Action::None));
        view.connection_unavailable = false;
        view.inbox_view = false;
        view.notice_view = true;
        assert!(matches!(view.key(key(KeyCode::F(6))), Action::None));
        Ok(())
    }

    #[test]
    fn configured_inbox_actions_keep_review_and_reply_semantics() -> Result<()> {
        let mut view = View::new();
        view.keybindings = serde_json::from_value(serde_json::json!({
            "inbox_reply":"F1", "inbox_handle":"F2", "inbox_handle_reply":"F3", "inbox_read":"F4", "inbox_filter":"F5"
        }))?;
        view.inbox_view = true;
        view.update_inbox(serde_json::from_value(serde_json::json!({"messages":[{
            "id":9,"message":{"identity":"m9","channel":"team","sender":"a", "target":{"kind":"participant","name":"operator"},"body":"hello","expects_reply":true}
        }],"next_offset":null}))?);
        view.inbox_review_required = true;
        assert!(matches!(view.key(key(KeyCode::F(2))), Action::Redraw));
        assert!(matches!(view.key(key(KeyCode::F(3))), Action::Redraw));
        assert!(matches!(view.key(key(KeyCode::F(1))), Action::Redraw));
        assert!(matches!(view.key(key(KeyCode::F(4))), Action::Redraw));
        assert!(view.composer.is_none());
        view.key(key(KeyCode::Enter));
        assert!(
            matches!(view.key(key(KeyCode::F(4))), Action::Submit(Operation::SetMessageState { id: 9, ref state, .. }) if state == "read")
        );
        assert!(
            matches!(view.key(key(KeyCode::Char('R'))), Action::Submit(Operation::SetMessageState { id: 9, ref state, .. }) if state == "read")
        );
        view.poll_error = Some("read failed".into());
        assert!(matches!(
            view.key(key(KeyCode::Char('R'))),
            Action::ReloadRequests
        ));
        view.poll_error = None;
        assert!(matches!(view.key(key(KeyCode::Char('D'))), Action::None));
        assert!(matches!(
            view.key(key(KeyCode::F(2))),
            Action::Submit(Operation::SetMessageState { id: 9, .. })
        ));
        view.key(key(KeyCode::F(3)));
        assert!(view
            .composer
            .as_ref()
            .is_some_and(|composer| composer.handle_reply));
        view.composer = None;
        view.key(key(KeyCode::F(1)));
        assert!(view
            .composer
            .as_ref()
            .is_some_and(|composer| !composer.handle_reply));
        view.composer = None;
        let mut screen = Terminal::new(ratatui::backend::TestBackend::new(120, 35))?;
        let rendered = |screen: &Terminal<ratatui::backend::TestBackend>| {
            screen
                .backend()
                .buffer()
                .content
                .chunks(120)
                .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n")
        };
        display(&mut screen, &mut view)?;
        let detail = rendered(&screen);
        assert!(detail.contains("F2 handled") && detail.contains("F3 handle with reply"));
        assert!(detail.contains("F1 reply"));
        assert!(detail.contains("F4 read"));
        assert!(matches!(view.key(key(KeyCode::Char('U'))), Action::None));
        assert!(matches!(view.key(key(KeyCode::F(5))), Action::ReloadInbox));
        assert!(view.inbox_pending);
        view.help = true;
        display(&mut screen, &mut view)?;
        let help = rendered(&screen);
        assert!(help.contains("Retained messages"));
        assert!(!help.contains("F5 toggles unhandled"));
        view.help = false;
        view.inbox_view = false;
        assert!(matches!(view.key(key(KeyCode::F(2))), Action::None));
        assert!(matches!(view.key(key(KeyCode::F(5))), Action::None));
        assert_eq!(view.keybindings.label("inbox_handle"), "F2");
        Ok(())
    }

    #[test]
    fn uncertain_selection_keeps_review_cue_when_status_changes() -> Result<()> {
        for queue in 0..3 {
            let mut view = View::new();
            match queue {
                0 => {
                    view.update_request_page(RequestPage {
                        requests: vec![request(None, 0)],
                        next_offset: None,
                        newest_id: None,
                    });
                    view.request_review_required = true;
                }
                1 => {
                    view.inbox_view = true;
                    view.update_inbox(serde_json::from_value(serde_json::json!({"messages":[{
                        "id":9,"message":{"identity":"m9","channel":"team","sender":"a", "target":{"kind":"participant","name":"operator"},"body":"hello"}
                    }],"next_offset":null}))?);
                    view.inbox_review_required = true;
                }
                _ => {
                    view.notice_view = true;
                    view.update_notices(serde_json::from_value(serde_json::json!({"notices":[{
                        "id":7,"notice":{"identity":"n7","agent":"a","work":"w","result":"done"},"dismissed":false
                    }],"next_offset":null}))?);
                    view.notice_review_required = true;
                }
            }
            view.status = Some("An unrelated operation completed".into());
            let original_views = (view.inbox_view, view.notice_view);
            view.inbox_view = queue != 1;
            view.notice_view = false;
            assert!(!view.selection_review_required());
            (view.inbox_view, view.notice_view) = original_views;
            for width in [40, 100] {
                let mut screen = Terminal::new(ratatui::backend::TestBackend::new(width, 24))?;
                display_queue_at(&mut screen, &mut view, Some(100))?;
                let output = screen
                    .backend()
                    .buffer()
                    .content
                    .chunks(usize::from(width))
                    .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                    .collect::<Vec<_>>()
                    .join("\n");
                assert!(output.contains("Review · Enter"), "{queue}: {output}");
                assert!(
                    output.contains("An unrelated operation completed"),
                    "{queue}: {output}"
                );
            }
            assert!(matches!(view.key(key(KeyCode::Enter)), Action::Redraw));
            assert!(!view.selection_review_required());
        }
        Ok(())
    }

    #[test]
    fn uncertain_replacement_requires_explicit_review_before_action() -> Result<()> {
        let mut view = View::new();
        view.update_request_page(RequestPage {
            requests: vec![request(None, 0)],
            next_offset: None,
            newest_id: None,
        });
        view.requests[0].operator_seen = Some(crate::protocol::OperatorSeen {
            revision: 7,
            seen_revision: None,
        });
        view.request_review_required = true;
        view.keybindings = serde_json::from_value(serde_json::json!({"history":"F5"}))?;
        for code in [KeyCode::F(5), KeyCode::Char('G'), KeyCode::Char('O')] {
            assert!(matches!(view.key(key(code)), Action::Redraw));
        }
        assert!(matches!(
            view.key(key(KeyCode::Char('c'))),
            Action::OpenDecisionDetail(None)
        ));
        assert!(view.request_review_required && view.detail_page.is_some());
        assert!(matches!(view.key(key(KeyCode::Esc)), Action::Redraw));
        assert!(view.request_review_required);
        assert!(matches!(view.key(key(KeyCode::Char('d'))), Action::Redraw));
        assert!(matches!(view.key(key(KeyCode::Enter)), Action::Redraw));
        assert!(matches!(
            view.key(key(KeyCode::Char('c'))),
            Action::OpenDecisionDetail(Some((42, 7)))
        ));
        assert!(matches!(view.key(key(KeyCode::Esc)), Action::Redraw));
        assert!(matches!(
            view.key(key(KeyCode::F(5))),
            Action::OpenHistory(HistoryKind::Decision, 42)
        ));
        assert!(matches!(
            view.key(key(KeyCode::Char('G'))),
            Action::OpenGroup(42)
        ));
        assert!(matches!(
            view.key(key(KeyCode::Char('d'))),
            Action::Submit(Operation::DeferDecision { id: 42, .. })
        ));

        view.notice_view = true;
        view.update_notices(serde_json::from_value(serde_json::json!({"notices":[{
            "id":7,"notice":{"identity":"n7","agent":"a","work":"w","result":"done"},"dismissed":false
        }],"next_offset":null}))?);
        view.notice_review_required = true;
        assert!(matches!(view.key(key(KeyCode::Char('d'))), Action::Redraw));
        assert!(matches!(view.key(key(KeyCode::Enter)), Action::Redraw));
        assert!(matches!(
            view.key(key(KeyCode::Char('d'))),
            Action::Submit(Operation::DismissNotice { id: 7 })
        ));

        view.notice_view = false;
        view.inbox_view = true;
        view.update_inbox(serde_json::from_value(serde_json::json!({"messages":[{
            "id":9,"message":{"identity":"m9","channel":"team","sender":"a", "target":{"kind":"participant","name":"operator"},"body":"hello"}
        }],"next_offset":null}))?);
        view.inbox_review_required = true;
        for code in [KeyCode::F(5), KeyCode::Char('O')] {
            assert!(matches!(view.key(key(code)), Action::Redraw));
        }
        assert!(matches!(view.key(key(KeyCode::Char('D'))), Action::Redraw));
        assert!(matches!(view.key(key(KeyCode::Enter)), Action::Redraw));
        assert!(matches!(
            view.key(key(KeyCode::F(5))),
            Action::OpenHistory(HistoryKind::Message, 9)
        ));
        assert!(matches!(
            view.key(key(KeyCode::Char('D'))),
            Action::Submit(Operation::SetMessageState { id: 9, .. })
        ));
        view.inbox_view = false;
        view.priority_edit = true;
        view.request_selection_scan = Some((42, 0));
        assert!(matches!(view.key(key(KeyCode::Char('4'))), Action::Redraw));
        assert!(view.priority_edit);
        Ok(())
    }

    #[test]
    fn failed_selection_search_retries_without_losing_its_target() {
        for queue in 0..3 {
            let mut view = View::new();
            view.poll_error = Some("page unavailable".into());
            match queue {
                0 => {
                    view.request_selection_scan = Some((42, 3));
                    view.request_offset = 12;
                }
                1 => {
                    view.inbox_view = true;
                    view.inbox_selection_scan = Some((42, 3));
                    view.inbox_offset = 12;
                }
                _ => {
                    view.notice_view = true;
                    view.notice_selection_scan = Some((42, 3));
                    view.notice_offset = 12;
                }
            }
            let action = view.key(key(KeyCode::Char('R')));
            assert!(matches!(
                (queue, action),
                (0, Action::ReloadRequests) | (1, Action::ReloadInbox) | (2, Action::ReloadNotices)
            ));
            view.connection_unavailable = true;
            assert!(matches!(view.key(key(KeyCode::Char('R'))), Action::Redraw));
            match queue {
                0 => assert_eq!(
                    (view.request_selection_scan, view.request_offset),
                    (Some((42, 3)), 12)
                ),
                1 => assert_eq!(
                    (view.inbox_selection_scan, view.inbox_offset),
                    (Some((42, 3)), 12)
                ),
                _ => assert_eq!(
                    (view.notice_selection_scan, view.notice_offset),
                    (Some((42, 3)), 12)
                ),
            }
        }
    }

    #[test]
    fn switching_views_preserves_in_progress_selection_searches() {
        let mut view = View::new();
        view.inbox_view = true;
        view.inbox_selection_scan = Some((42, 3));
        view.inbox_offset = 12;
        view.inbox_page = 2;
        view.toggle_notices();
        assert!(view.notice_view && !view.inbox_view);
        view.toggle_inbox();
        assert_eq!(
            (
                view.inbox_selection_scan,
                view.inbox_offset,
                view.inbox_page
            ),
            (Some((42, 3)), 12, 2)
        );
        view.notice_selection_scan = Some((7, 2));
        view.notice_offset = 8;
        view.toggle_notices();
        assert_eq!(
            (view.notice_selection_scan, view.notice_offset),
            (Some((7, 2)), 8)
        );
        view.toggle_inbox();
        view.toggle_notices();
        assert_eq!(
            (view.notice_selection_scan, view.notice_offset),
            (Some((7, 2)), 8)
        );
    }

    #[test]
    fn arrivals_show_transient_notification_without_clearing_draft() {
        let mut view = View::new();
        let page = |newest_id| RequestPage {
            requests: vec![request(None, 0)],
            next_offset: Some(1),
            newest_id,
        };
        view.update_request_page(page(Some(42)));
        view.key(key(KeyCode::Char('j')));
        view.key(key(KeyCode::Enter));
        view.key(key(KeyCode::Char('R')));
        view.update_request_page(page(Some(43)));
        assert_eq!(view.custom, "R");
        assert_eq!(view.status.as_deref(), Some("New decision received"));
        assert!(view.status_expires.is_some());
    }

    #[test]
    fn resizing_keeps_each_paged_view_at_its_prior_text_offset() {
        let mut view = View::new();
        view.page_size = 200;
        view.detail_page = Some(3);
        view.composer = Some(Composer {
            review_page: 3,
            ..Composer::default()
        });
        let history = HistoryView::new(HistoryKind::Decision, 42);
        history.scroll.set(3);
        view.history = Some(history);
        view.inbox_page = 3;
        view.notice_page = 3;
        view.resize_pages(114);
        assert_eq!(view.detail_page, Some(5));
        assert_eq!(view.composer.as_ref().map(|item| item.review_page), Some(5));
        assert_eq!(view.history.as_ref().map(|item| item.scroll.get()), Some(3));
        assert_eq!((view.inbox_page, view.notice_page), (5, 5));
    }

    #[test]
    fn controls_from_remote_content_are_not_emitted() {
        assert_eq!(safe("a\u{1b}[2J\nb"), "a [2J b");
    }
}
