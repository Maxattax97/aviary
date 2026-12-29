//! Explicitly retained, retryable outbound communications.

use crate::{
    error::{AppError, Result},
    network,
    protocol::{HistoryKind, Operation, Target, MAX_MESSAGE_BYTES},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry {
    version: u8,
    pub(crate) address: String,
    pub(crate) operation: Operation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) agent: Option<crate::agent_write::Owner>,
}

fn valid_text(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max
}

fn valid_owners(owners: &[String]) -> bool {
    !owners.is_empty()
        && owners.len() <= 64
        && owners.iter().all(|owner| valid_text(owner, 256))
        && owners
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
            == owners.len()
}

fn valid_message_state_receipt(
    receipt: &Value,
    id: i64,
    participant: &str,
    requested: &str,
) -> bool {
    receipt.get("id").and_then(Value::as_i64) == Some(id)
        && receipt.get("participant").and_then(Value::as_str) == Some(participant)
        && matches!(
            (requested, receipt.get("state").and_then(Value::as_str)),
            ("read", Some("read" | "handled")) | ("handled", Some("handled"))
        )
}

fn valid_source_feedback_receipt(
    receipt: &Value,
    source: &str,
    unhelpful: bool,
    note: &str,
) -> bool {
    receipt
        .get("id")
        .and_then(Value::as_i64)
        .is_some_and(|id| id > 0)
        && receipt.get("source").and_then(Value::as_str) == Some(source)
        && receipt.get("unhelpful").and_then(Value::as_bool) == Some(unhelpful)
        && receipt.get("note").and_then(Value::as_str) == Some(note)
        && receipt.get("recorded_at").and_then(Value::as_i64).is_some()
}

fn validate(entry: &Entry) -> Result<()> {
    if entry.version != 1 || entry.address.trim().is_empty() || entry.address.len() > 1024 {
        return Err(AppError::InvalidRequest);
    }
    match &entry.operation {
        Operation::SendMessage { message, .. } => {
            if message.identity.is_empty()
                || message.channel.is_empty()
                || message.sender.is_empty()
                || message.body.is_empty()
                || matches!(&message.target, Target::Participant { name } if name.is_empty())
                || message.expects_reply && !matches!(message.target, Target::Participant { .. })
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::Submit { request } => request.validate()?,
        Operation::SubmitProjectDecision {
            project_id,
            request,
        } => {
            request.validate()?;
            if !valid_text(project_id, 128) {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::DelegateWork { delegation, .. } => delegation.validate()?,
        Operation::RespondDelegation { response, .. } => response.validate()?,
        Operation::ReportDeliveryRejection { report } => report.validate()?,
        Operation::PublishCapabilities {
            identity,
            name,
            capabilities,
            ..
        } => {
            crate::protocol::validate_capability_report(identity, name, capabilities)?;
        }
        Operation::HandleMessage {
            identity,
            id,
            participant,
            reply,
            ..
        } => {
            if !valid_text(identity, 256)
                || *id <= 0
                || participant.is_empty()
                || reply.as_ref().is_some_and(|text| text.trim().is_empty())
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::SetMessageState {
            id,
            participant,
            state,
        } => {
            if *id <= 0 || participant.is_empty() || !matches!(state.as_str(), "read" | "handled") {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::SetSourceFeedback {
            identity,
            source,
            unhelpful,
            note,
        } => {
            if !valid_text(identity, 256)
                || !valid_text(source, 256)
                || note.len() > 4096
                || (*unhelpful && note.trim().is_empty())
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::ReportAgentStatus {
            identity,
            agent,
            status,
        } => {
            if !valid_text(identity, 256) || !valid_text(agent, 256) || !valid_text(status, 4096) {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::ReportProjectWork {
            identity,
            project_id,
            owners,
            update,
            author,
            result,
        } => {
            if !valid_text(identity, 256)
                || !valid_text(project_id, 128)
                || !valid_owners(owners)
                || !valid_text(update, 4096)
                || author.as_ref().is_some_and(|value| !valid_text(value, 256))
                || result
                    .as_ref()
                    .is_some_and(|value| !valid_text(value, 4096))
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::ReportSharedWork {
            identity,
            id,
            owners,
            status,
            update,
            decision_id,
        } => {
            if !valid_text(identity, 256)
                || *id <= 0
                || !valid_owners(owners)
                || !matches!(status.as_str(), "in_progress" | "blocked")
                || !valid_text(update, 4096)
                || decision_id.is_some_and(|id| id <= 0)
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::ReportIndependentWork {
            identity,
            work_key,
            description,
            owners,
            status,
            update,
            decision_id,
        } => {
            if !valid_text(identity, 256)
                || !valid_text(work_key, 128)
                || !valid_text(description, 4096)
                || owners.as_ref().is_some_and(|owners| !valid_owners(owners))
                || status.as_deref().is_some_and(|status| {
                    !matches!(status, "in_progress" | "blocked" | "completed")
                })
                || !valid_text(update, 4096)
                || decision_id.is_some_and(|id| id <= 0)
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::SubmitWork { work } => {
            if work.identity.is_empty()
                || work.body.is_empty()
                || work.activity.as_deref() == Some("")
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::ClaimWork {
            id,
            participant,
            identity,
        } => {
            if *id <= 0 || participant.is_empty() || identity.is_empty() {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::ReleaseWork {
            id,
            participant,
            generation,
            identity,
        }
        | Operation::RecoverClaim {
            id,
            participant,
            generation,
            identity,
        } => {
            if *id <= 0 || participant.is_empty() || *generation <= 0 || identity.is_empty() {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::RecoverWork { id, identity } => {
            if *id <= 0 || identity.is_empty() {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::ResolveWork {
            id,
            participant,
            generation,
            identity,
            result,
        } => {
            if *id <= 0
                || participant.is_empty()
                || *generation <= 0
                || identity.is_empty()
                || result.is_empty()
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::SubmitNotice { notice } => {
            if notice.identity.is_empty()
                || notice.agent.is_empty()
                || notice.work.is_empty()
                || notice.result.is_empty()
                || notice.priority.is_some_and(|p| p > 5)
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::SendFollowup {
            identity,
            kind,
            source_id,
            recipient,
            body,
            ..
        } => {
            if identity.trim().is_empty()
                || *kind == HistoryKind::Message
                || *source_id <= 0
                || recipient.trim().is_empty()
                || body.trim().is_empty()
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::ReplyProjectReport {
            identity,
            report_id,
            recipient,
            body,
            ..
        } => {
            if identity.trim().is_empty()
                || *report_id <= 0
                || recipient.trim().is_empty()
                || body.trim().is_empty()
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::ProposeDecisionRevision {
            identity,
            decision_id,
            recipient,
            proposal,
            ..
        } => {
            if identity.trim().is_empty() || *decision_id <= 0 || recipient.trim().is_empty() {
                return Err(AppError::InvalidRequest);
            }
            proposal.validate()?;
        }
        Operation::RequestClarification {
            identity,
            decision_id,
            recipient,
            body,
            ..
        } => {
            if identity.trim().is_empty()
                || *decision_id <= 0
                || recipient.trim().is_empty()
                || body.trim().is_empty()
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::SupersedeDecision {
            identity,
            decision_id,
            recipient,
            body,
            ..
        } => {
            if identity.trim().is_empty()
                || *decision_id <= 0
                || recipient.trim().is_empty()
                || body.trim().is_empty()
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::SendPeerFollowup {
            identity,
            parent_id,
            sender,
            body,
            ..
        } => {
            if identity.trim().is_empty()
                || *parent_id <= 0
                || sender.trim().is_empty()
                || body.trim().is_empty()
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::SubmitCorrection {
            identity,
            decision_id,
            text,
        } => {
            if identity.trim().is_empty()
                || identity.len() > 256
                || *decision_id <= 0
                || text.trim().is_empty()
            {
                return Err(AppError::InvalidRequest);
            }
        }
        Operation::ReplyMessage { reply, .. } => {
            if reply.identity.is_empty()
                || reply.request_id <= 0
                || reply.sender.is_empty()
                || reply.body.is_empty()
            {
                return Err(AppError::InvalidRequest);
            }
        }
        _ => return Err(AppError::InvalidRequest),
    }
    // Leave ample space for the request envelope and its fixed correlation identifier.
    if serde_json::to_vec(&entry.operation)?.len() + 128 > MAX_MESSAGE_BYTES as usize {
        return Err(AppError::InvalidFrame);
    }
    Ok(())
}

pub fn stage(path: &Path, address: String, operation: Operation) -> Result<Value> {
    retain(path, address, operation, None)?;
    Ok(json!({"state":"retained", "path":path, "acceptance":"unknown"}))
}

const ENTRY_LIMIT: u64 = MAX_MESSAGE_BYTES + 2048;

pub(crate) fn retain(
    path: &Path,
    address: String,
    operation: Operation,
    agent: Option<crate::agent_write::Owner>,
) -> Result<Entry> {
    let entry = Entry {
        version: 1,
        address,
        operation,
        agent,
    };
    validate(&entry)?;
    publish(path, &entry, ENTRY_LIMIT)?;
    Ok(entry)
}

pub(crate) fn publish(path: &Path, value: &impl Serialize, limit: u64) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    if bytes.len() as u64 >= limit {
        return Err(AppError::InvalidFrame);
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path.file_name().ok_or(AppError::InvalidRequest)?;
    // A hard link publishes only a fully written and synced entry and never replaces a file.
    let mut temp_name = name.to_os_string();
    temp_name.push(format!(".tmp-{}", std::process::id()));
    let temporary = parent.join(temp_name);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary)?;
    let result = (|| -> Result<()> {
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::hard_link(&temporary, path)?;
        File::open(parent)?.sync_all()?;
        Ok(())
    })();
    let cleanup = fs::remove_file(&temporary);
    result?;
    cleanup?;
    Ok(())
}

pub(crate) fn read<T: serde::de::DeserializeOwned>(path: &Path, limit: u64) -> Result<T> {
    let mut bytes = Vec::new();
    File::open(path)?.take(limit).read_to_end(&mut bytes)?;
    if bytes.len() as u64 >= limit {
        return Err(AppError::InvalidFrame);
    }
    Ok(serde_json::from_slice(&bytes)?)
}

pub(crate) fn load(path: &Path) -> Result<Entry> {
    let entry = read(path, ENTRY_LIMIT)?;
    validate(&entry)?;
    Ok(entry)
}

pub async fn send(path: PathBuf) -> Result<Value> {
    let entry = load(&path)?;
    if entry.agent.is_some() {
        return Err(AppError::Task(
            "resume this outbox with agent-write-resume".into(),
        ));
    }
    let receipt = request(&entry).await?;
    Ok(json!({"state":"accepted", "receipt":receipt}))
}

pub(crate) async fn request(entry: &Entry) -> Result<Value> {
    let receipt = network::call(&entry.address, &entry.operation).await?;
    if !valid_receipt(&entry.operation, &receipt) {
        return Err(AppError::Task(
            "invalid receipt; acceptance unknown, retry the unchanged outbox file".into(),
        ));
    }
    Ok(receipt)
}

pub(crate) fn valid_receipt(operation: &Operation, receipt: &Value) -> bool {
    let valid_report = |expected: Value| {
        receipt
            .get("id")
            .and_then(Value::as_i64)
            .is_some_and(|id| id > 0)
            && receipt.get("reported_at").and_then(Value::as_i64).is_some()
            && expected.as_object().is_some_and(|fields| {
                fields
                    .iter()
                    .all(|(key, value)| receipt.get(key) == Some(value))
            })
    };
    match operation {
        Operation::PublishCapabilities {
            kind,
            name,
            capabilities,
            ..
        } => valid_report(json!({"kind":kind,"name":name,"capabilities":capabilities})),
        Operation::HandleMessage {
            id,
            participant,
            reply,
            ..
        } => {
            receipt.get("id").and_then(Value::as_i64) == Some(*id)
                && receipt.get("participant").and_then(Value::as_str) == Some(participant.as_str())
                && receipt.get("state").and_then(Value::as_str) == Some("handled")
                && match reply {
                    Some(_) => receipt
                        .get("reply_id")
                        .and_then(Value::as_i64)
                        .is_some_and(|id| id > 0),
                    None => receipt.get("reply_id").is_some_and(Value::is_null),
                }
        }
        Operation::SetMessageState {
            id,
            participant,
            state,
        } => valid_message_state_receipt(receipt, *id, participant, state),
        Operation::SetSourceFeedback {
            source,
            unhelpful,
            note,
            ..
        } => valid_source_feedback_receipt(receipt, source, *unhelpful, note),
        Operation::ReportAgentStatus { agent, status, .. } => {
            valid_report(json!({"agent":agent,"status":status}))
        }
        Operation::ReportProjectWork {
            project_id,
            owners,
            update,
            author,
            result,
            ..
        } => {
            valid_report(json!({"project_id":project_id,"owners":owners,"update":update}))
                && author.as_ref().is_none_or(|value| {
                    receipt.get("author").and_then(Value::as_str) == Some(value)
                })
                && result.as_ref().is_none_or(|value| {
                    receipt.get("result").and_then(Value::as_str) == Some(value)
                })
        }
        Operation::ReportSharedWork {
            id,
            owners,
            status,
            update,
            decision_id,
            ..
        } => valid_report(
            json!({"work_id":id,"owners":owners,"status":status,"update":update,"decision_id":decision_id}),
        ),
        Operation::ReportIndependentWork {
            work_key,
            description,
            owners,
            status,
            update,
            decision_id,
            ..
        } => valid_report(
            json!({"work_key":work_key,"description":description,"owners":owners,"status":status,"update":update,"decision_id":decision_id}),
        ),
        Operation::SendMessage { .. }
        | Operation::DelegateWork { .. }
        | Operation::SendFollowup { .. }
        | Operation::ReplyProjectReport { .. }
        | Operation::SupersedeDecision { .. }
        | Operation::RequestClarification { .. }
        | Operation::ProposeDecisionRevision { .. } => crate::protocol::valid_message_ack(receipt),
        Operation::SendPeerFollowup { parent_id, .. } => {
            crate::protocol::valid_message_ack(receipt)
                && receipt.get("parent_id").and_then(Value::as_i64) == Some(*parent_id)
                && receipt
                    .get("root_id")
                    .and_then(Value::as_i64)
                    .is_some_and(|id| id > 0)
        }
        Operation::SubmitCorrection { decision_id, .. } => {
            receipt
                .get("id")
                .and_then(Value::as_i64)
                .is_some_and(|id| id > 0)
                && receipt.get("decision_id").and_then(Value::as_i64) == Some(*decision_id)
        }
        Operation::ClaimWork {
            id, participant, ..
        } => {
            receipt.get("id").and_then(Value::as_i64) == Some(*id)
                && receipt.get("participant").and_then(Value::as_str) == Some(participant.as_str())
                && receipt
                    .get("generation")
                    .and_then(Value::as_i64)
                    .is_some_and(|generation| generation > 0)
                && receipt.get("current").and_then(Value::as_bool).is_some()
        }
        Operation::ReleaseWork { id, .. }
        | Operation::RecoverWork { id, .. }
        | Operation::RecoverClaim { id, .. } => {
            receipt.get("id").and_then(Value::as_i64) == Some(*id)
                && receipt.get("released").and_then(Value::as_bool) == Some(true)
                && receipt.get("resolved").is_none_or(Value::is_boolean)
        }
        Operation::ResolveWork { id, .. } => {
            receipt.get("id").and_then(Value::as_i64) == Some(*id)
                && receipt.get("resolved").and_then(Value::as_bool).is_some()
        }
        Operation::RespondDelegation { response, .. } => {
            crate::protocol::valid_message_ack(receipt)
                && receipt.get("request_id").and_then(Value::as_i64) == Some(response.request_id)
        }
        Operation::ReplyMessage { reply, .. } => {
            crate::protocol::valid_message_ack(receipt)
                && receipt.get("request_id").and_then(Value::as_i64) == Some(reply.request_id)
        }
        Operation::Submit { .. }
        | Operation::SubmitProjectDecision { .. }
        | Operation::SubmitNotice { .. }
        | Operation::SubmitWork { .. }
        | Operation::ReportDeliveryRejection { .. } => receipt
            .get("id")
            .and_then(Value::as_i64)
            .is_some_and(|id| id > 0),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn retained_revision_proposal_recovers_same_message_after_answer_and_reopen(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-outbox-proposal-{}", std::process::id()));
        fs::create_dir_all(&directory)?;
        let path = directory.join("proposal.json");
        let database_path = directory.join("state.sqlite");
        let database = database_path.to_str().ok_or("database path")?;
        let storage = crate::storage::Storage::open(database).await?;
        storage
            .handle(serde_json::from_value(
                json!({"op":"join_all","participant":"agent"}),
            )?)
            .await?;
        let decision = storage.handle(serde_json::from_value(json!({"op":"submit","request":{"identity":"outbox-root","agent":"agent","question":"Original?","options":["yes"]}}))?).await?["id"].as_i64().ok_or("decision id")?;
        let operation: Operation = serde_json::from_value(
            json!({"op":"propose_decision_revision","identity":"retained-proposal","decision_id":decision,"recipient":"agent","proposal":{"question":"Revised? 鳥\nNext line","explanation":null,"context":"context","action_detail":null,"options":["yes","no"],"recommendation":1,"reason":"review"}}),
        )?;
        let expected = serde_json::to_value(&operation)?;
        let staged = stage(&path, "127.0.0.1:7432".into(), operation)?;
        assert_eq!(staged["acceptance"], "unknown");
        let bytes = fs::read(&path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o600);
        }
        let entry: Entry = serde_json::from_slice(&bytes)?;
        assert_eq!(serde_json::to_value(&entry.operation)?, expected);
        let first = storage.handle(entry.operation).await?;
        let id = first["id"].as_i64().ok_or("message id")?;
        storage
            .handle(serde_json::from_value(
                json!({"op":"answer","id":decision,"index":0}),
            )?)
            .await?;
        drop(storage);
        let reopened = crate::storage::Storage::open(database).await?;
        let retry: Entry = serde_json::from_slice(&fs::read(&path)?)?;
        assert_eq!(reopened.handle(retry.operation).await?["id"], id);
        assert_eq!(
            reopened
                .handle(serde_json::from_value(
                    json!({"op":"get_followup","id":id})
                )?)
                .await?["source"]["id"],
            decision
        );
        assert_eq!(fs::read(&path)?, bytes);
        let mut invalid = expected;
        invalid["identity"] = json!("invalid-proposal");
        invalid["proposal"]["recommendation"] = json!(9);
        let bad_path = directory.join("invalid.json");
        assert!(stage(
            &bad_path,
            "127.0.0.1:7432".into(),
            serde_json::from_value(invalid)?
        )
        .is_err());
        assert!(!bad_path.exists());
        drop(reopened);
        fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn retained_source_feedback_retry_does_not_replace_newer_feedback(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-outbox-feedback-{}", std::process::id()));
        fs::create_dir_all(&directory)?;
        let database_path = directory.join("state.sqlite");
        let database = database_path.to_str().ok_or("database path")?;
        let storage = crate::storage::Storage::open(database).await?;
        let operation = || Operation::SetSourceFeedback {
            identity: "feedback-1".into(),
            source: "agent-a".into(),
            unhelpful: true,
            note: "Duplicates".into(),
        };
        let path = directory.join("feedback.json");
        stage(&path, "127.0.0.1:7432".into(), operation())?;
        let bytes = fs::read(&path)?;
        let entry: Entry = serde_json::from_slice(&bytes)?;
        let first = storage.handle(entry.operation).await?;
        assert!(valid_source_feedback_receipt(
            &first,
            "agent-a",
            true,
            "Duplicates"
        ));
        assert!(!valid_source_feedback_receipt(
            &first,
            "agent-b",
            true,
            "Duplicates"
        ));
        assert!(!valid_source_feedback_receipt(
            &first,
            "agent-a",
            false,
            "Duplicates"
        ));
        storage
            .handle(Operation::SetSourceFeedback {
                identity: "feedback-2".into(),
                source: "agent-a".into(),
                unhelpful: false,
                note: "Resolved".into(),
            })
            .await?;
        drop(storage);
        let reopened = crate::storage::Storage::open(database).await?;
        assert_eq!(reopened.handle(operation()).await?, first);
        let page = reopened
            .handle(Operation::SourceAttentionPage { offset: 0 })
            .await?;
        let source = page["sources"]
            .as_array()
            .ok_or("sources")?
            .iter()
            .find(|item| item["source"] == "agent-a")
            .ok_or("source")?;
        assert_eq!(source["feedback"]["unhelpful"], false);
        assert_eq!(source["feedback"]["note"], "Resolved");
        assert_eq!(fs::read(&path)?, bytes);
        let invalid = directory.join("invalid.json");
        assert!(stage(
            &invalid,
            "127.0.0.1:7432".into(),
            Operation::SetSourceFeedback {
                identity: "invalid".into(),
                source: "agent-a".into(),
                unhelpful: true,
                note: " ".into()
            }
        )
        .is_err());
        assert!(!invalid.exists());
        drop(reopened);
        fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn retained_message_state_retries_monotonically_after_reopen(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory = std::env::temp_dir().join(format!(
            "aviary-outbox-message-state-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory)?;
        let database_path = directory.join("state.sqlite");
        let database = database_path.to_str().ok_or("database path")?;
        let storage = crate::storage::Storage::open(database).await?;
        storage
            .handle(serde_json::from_value(
                json!({"op":"create_channel","channel":{"name":"team","members":["a","b","c"]}}),
            )?)
            .await?;
        let id = storage.handle(serde_json::from_value(json!({"op":"send_message","message":{"identity":"state-message","channel":"team","sender":"a","target":{"kind":"group"},"body":"work"}}))?).await?["id"].as_i64().ok_or("message id")?;
        let path = directory.join("read.json");
        let operation = || Operation::SetMessageState {
            id,
            participant: "b".into(),
            state: "read".into(),
        };
        let staged = stage(&path, "127.0.0.1:7432".into(), operation())?;
        assert_eq!(staged["state"], "retained");
        let original = fs::read(&path)?;
        assert!(stage(&path, "127.0.0.1:7432".into(), operation()).is_err());
        assert_eq!(fs::read(&path)?, original);
        let entry: Entry = serde_json::from_slice(&original)?;
        validate(&entry)?;
        assert_eq!(
            serde_json::to_value(&entry.operation)?,
            serde_json::to_value(operation())?
        );
        let invalid = directory.join("invalid.json");
        assert!(stage(
            &invalid,
            "127.0.0.1:7432".into(),
            Operation::SetMessageState {
                id,
                participant: "b".into(),
                state: "unread".into()
            }
        )
        .is_err());
        assert!(!invalid.exists());
        let read = storage.handle(entry.operation).await?;
        assert!(valid_message_state_receipt(&read, id, "b", "read"));
        storage
            .handle(Operation::SetMessageState {
                id,
                participant: "b".into(),
                state: "handled".into(),
            })
            .await?;
        drop(storage);
        let reopened = crate::storage::Storage::open(database).await?;
        let retry = reopened.handle(operation()).await?;
        assert!(valid_message_state_receipt(&retry, id, "b", "read"));
        assert_eq!(retry["state"], "handled");
        assert!(!valid_message_state_receipt(&read, id, "b", "handled"));
        assert!(!valid_message_state_receipt(&retry, id + 1, "b", "read"));
        assert!(!valid_message_state_receipt(&retry, id, "c", "read"));
        let other = reopened
            .handle(Operation::MessageState {
                id,
                participant: "c".into(),
            })
            .await?;
        assert_eq!(other["state"], "unread");
        assert_eq!(fs::read(&path)?, original);
        drop(reopened);
        fs::remove_dir_all(directory)?;
        Ok(())
    }
}
