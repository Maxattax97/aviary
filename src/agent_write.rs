//! Native agent submissions with a reusable outbox and receipt checkpoint.

use std::{
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use clap::{Args, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    error::{AppError, Result},
    network, outbox,
    protocol::{
        AgentTrackKind, AgentWorkflowAction, DecisionRequest, Message, MessageReply, Operation,
        Target, MAX_MESSAGE_BYTES, MAX_RESPONSE_BYTES,
    },
};

#[derive(Args)]
#[group(skip)]
pub(crate) struct Delivery {
    address: String,
    participant: String,
    /// New local path for this submission. Keep it for recovery.
    #[arg(long)]
    outbox: PathBuf,
    /// Stable submission identity. Generates a new one when omitted.
    #[arg(long)]
    identity: Option<String>,
    /// Pin the service store for native tracking.
    #[arg(long, conflicts_with = "bridge")]
    store: Option<String>,
    /// Hand off tracking explicitly to a compatible external consumer.
    #[arg(long)]
    bridge: bool,
    /// Participant that owns decision or requested-reply tracking.
    #[arg(long)]
    track_as: Option<String>,
}

#[derive(Args)]
#[group(skip)]
pub(crate) struct Ask {
    #[arg(long, required_unless_present = "question_stdin")]
    question: Option<String>,
    #[arg(long, conflicts_with = "question")]
    question_stdin: bool,
    #[arg(long)]
    project: Option<String>,
    #[arg(long)]
    explanation: Option<String>,
    #[arg(long)]
    context: Option<String>,
    #[arg(long)]
    action_detail: Option<String>,
    #[arg(long)]
    activity: Option<String>,
    #[arg(long = "option")]
    options: Vec<String>,
    #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(u8).range(0..=5))]
    importance: u8,
    /// Zero-based position of the recommended option.
    #[arg(long, requires = "reason")]
    recommend: Option<usize>,
    #[arg(long)]
    reason: Option<String>,
}

#[derive(Args)]
#[group(skip)]
pub(crate) struct Send {
    #[arg(long)]
    channel: String,
    #[arg(long, required_unless_present = "group")]
    to: Option<String>,
    #[arg(long, conflicts_with = "to")]
    group: bool,
    #[arg(long, required_unless_present = "body_stdin")]
    body: Option<String>,
    #[arg(long, conflicts_with = "body")]
    body_stdin: bool,
    #[arg(long, requires = "to", conflicts_with = "group")]
    expect_reply: bool,
    #[arg(long)]
    context: Option<String>,
    #[arg(long)]
    activity: Option<String>,
}

#[derive(Args)]
#[group(skip)]
pub(crate) struct Reply {
    #[arg(value_parser = clap::value_parser!(i64).range(1..))]
    request_id: i64,
    #[arg(long, required_unless_present_any = ["body_stdin", "handle"])]
    body: Option<String>,
    #[arg(long, conflicts_with = "body")]
    body_stdin: bool,
    /// Mark the addressed message handled atomically, with an optional reply.
    #[arg(long)]
    handle: bool,
}

#[derive(Args)]
#[group(skip)]
pub(crate) struct Update {
    #[arg(long, required_unless_present = "update_stdin")]
    update: Option<String>,
    #[arg(long, conflicts_with = "update")]
    update_stdin: bool,
}

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum WorkStatus {
    #[value(name = "in_progress")]
    InProgress,
    Blocked,
    Completed,
}

impl WorkStatus {
    fn label(self) -> String {
        match self {
            Self::InProgress => "in_progress",
            Self::Blocked => "blocked",
            Self::Completed => "completed",
        }
        .into()
    }
}

#[derive(Subcommand)]
pub(crate) enum Report {
    /// Report the participant's current status.
    Agent {
        #[command(flatten)]
        delivery: Delivery,
        #[arg(long, required_unless_present = "status_stdin")]
        status: Option<String>,
        #[arg(long, conflicts_with = "status")]
        status_stdin: bool,
    },
    /// Report progress or a result for an existing project.
    Project {
        #[command(flatten)]
        delivery: Delivery,
        project_id: String,
        #[arg(long = "owner", required = true)]
        owners: Vec<String>,
        #[command(flatten)]
        update: Update,
        #[arg(long)]
        result: Option<String>,
    },
    /// Report progress on an existing shared work item.
    Shared {
        #[command(flatten)]
        delivery: Delivery,
        #[arg(value_parser = clap::value_parser!(i64).range(1..))]
        id: i64,
        #[arg(long = "owner", required = true)]
        owners: Vec<String>,
        #[arg(long, value_parser = ["in_progress", "blocked"])]
        status: String,
        #[command(flatten)]
        update: Update,
        #[arg(long, value_parser = clap::value_parser!(i64).range(1..))]
        decision: Option<i64>,
    },
    /// Report work outside a project or shared work item.
    Independent {
        #[command(flatten)]
        delivery: Delivery,
        work_key: String,
        #[arg(long)]
        description: String,
        #[arg(long = "owner")]
        owners: Vec<String>,
        #[arg(long, value_enum)]
        status: Option<WorkStatus>,
        #[command(flatten)]
        update: Update,
        #[arg(long, value_parser = clap::value_parser!(i64).range(1..))]
        decision: Option<i64>,
    },
}

pub(crate) enum Command {
    Ask(Ask),
    Send(Send),
    Reply(Reply),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Owner {
    participant: String,
    store: Option<String>,
    track_as: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Accepted {
    retained: Value,
    receipt: Value,
}

fn validate_label(label: &str) -> Result<()> {
    if label.trim().is_empty() || label.len() > 256 {
        return Err(AppError::InvalidRequest);
    }
    Ok(())
}

fn text(literal: Option<String>, stdin: bool, limit: u64) -> Result<String> {
    let value = if stdin {
        let mut bytes = Vec::new();
        io::stdin().lock().take(limit + 1).read_to_end(&mut bytes)?;
        String::from_utf8(bytes).map_err(|_| AppError::Task("stdin must be valid UTF-8".into()))?
    } else {
        literal.ok_or(AppError::InvalidRequest)?
    };
    if value.len() as u64 > limit {
        return Err(AppError::InvalidFrame);
    }
    if value.trim().is_empty() {
        return Err(AppError::InvalidRequest);
    }
    Ok(value)
}

fn generated_identity() -> Result<String> {
    let mut random = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut random)?;
    let random = random
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok(format!("agent-{random}"))
}

fn retention_fields(operation: &Operation) -> Result<(&str, Option<&str>, Option<AgentTrackKind>)> {
    let fields = match operation {
        Operation::Submit { request } | Operation::SubmitProjectDecision { request, .. } => (
            &request.identity,
            Some(&request.agent),
            Some(AgentTrackKind::Decision),
        ),
        Operation::SendMessage { message, .. } => (
            &message.identity,
            Some(&message.sender),
            message.expects_reply.then_some(AgentTrackKind::Reply),
        ),
        Operation::ReplyMessage { reply, .. } => (&reply.identity, Some(&reply.sender), None),
        Operation::HandleMessage {
            identity,
            participant,
            ..
        }
        | Operation::ReportAgentStatus {
            identity,
            agent: participant,
            ..
        } => (identity, Some(participant), None),
        Operation::ReportProjectWork {
            identity, author, ..
        } => (identity, author.as_ref(), None),
        Operation::ReportSharedWork { identity, .. }
        | Operation::ReportIndependentWork { identity, .. } => (identity, None, None),
        _ => return Err(AppError::InvalidRequest),
    };
    Ok((fields.0, fields.1.map(String::as_str), fields.2))
}

impl Owner {
    fn validate(&self, operation: &Operation) -> Result<()> {
        let (identity, actor, target) = retention_fields(operation)?;
        validate_label(identity)?;
        validate_label(&self.participant)?;
        if actor.is_some_and(|actor| actor != self.participant)
            || target.is_some() != self.track_as.is_some()
            || self.store.as_ref().is_some_and(|store| {
                store.len() != 32 || !store.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
        {
            return Err(AppError::InvalidRequest);
        }
        if let Some(label) = &self.track_as {
            validate_label(label)?;
        }
        Ok(())
    }
}

impl Command {
    fn operation(self, identity: String, participant: String) -> Result<Operation> {
        Ok(match self {
            Self::Ask(args) => {
                if args.options.iter().any(|option| option.trim().is_empty())
                    || args
                        .reason
                        .as_ref()
                        .is_some_and(|reason| reason.trim().is_empty())
                {
                    return Err(AppError::InvalidRequest);
                }
                let request = DecisionRequest {
                    identity,
                    agent: participant,
                    question: text(args.question, args.question_stdin, MAX_MESSAGE_BYTES)?,
                    explanation: args.explanation,
                    context: args.context,
                    action_detail: args.action_detail,
                    activity: args.activity,
                    options: args.options,
                    importance: args.importance,
                    recommendation: args.recommend,
                    reason: args.reason,
                };
                match args.project {
                    Some(project_id) => Operation::SubmitProjectDecision {
                        request,
                        project_id,
                    },
                    None => Operation::Submit { request },
                }
            }
            Self::Send(args) => {
                validate_label(&args.channel)?;
                let target = match args.to {
                    Some(name) => {
                        validate_label(&name)?;
                        Target::Participant { name }
                    }
                    None => Target::Group,
                };
                Operation::SendMessage {
                    message: Message {
                        identity,
                        channel: args.channel,
                        sender: participant,
                        target,
                        body: text(args.body, args.body_stdin, MAX_MESSAGE_BYTES)?,
                        expects_reply: args.expect_reply,
                        context: args.context,
                        activity: args.activity,
                    },
                    observe_listener: false,
                }
            }
            Self::Reply(args) => {
                let body = if args.body.is_some() || args.body_stdin {
                    Some(text(args.body, args.body_stdin, MAX_MESSAGE_BYTES)?)
                } else {
                    None
                };
                if args.handle {
                    Operation::HandleMessage {
                        identity,
                        id: args.request_id,
                        participant,
                        reply: body,
                        observe_listener: false,
                    }
                } else {
                    Operation::ReplyMessage {
                        reply: MessageReply {
                            identity,
                            request_id: args.request_id,
                            sender: participant,
                            body: body.ok_or(AppError::InvalidRequest)?,
                        },
                        observe_listener: false,
                    }
                }
            }
        })
    }
}

impl Update {
    fn text(self) -> Result<String> {
        text(self.update, self.update_stdin, 4096)
    }
}

impl Report {
    pub(crate) async fn run(self) -> Result<()> {
        let (delivery, operation) = match self {
            Self::Agent {
                mut delivery,
                status,
                status_stdin,
            } => {
                let operation = Operation::ReportAgentStatus {
                    identity: delivery.take_identity()?,
                    agent: delivery.participant.clone(),
                    status: text(status, status_stdin, 4096)?,
                };
                (delivery, operation)
            }
            Self::Project {
                mut delivery,
                project_id,
                owners,
                update,
                result,
            } => {
                let operation = Operation::ReportProjectWork {
                    identity: delivery.take_identity()?,
                    project_id,
                    owners,
                    update: update.text()?,
                    author: Some(delivery.participant.clone()),
                    result,
                };
                (delivery, operation)
            }
            Self::Shared {
                mut delivery,
                id,
                owners,
                status,
                update,
                decision,
            } => {
                let operation = Operation::ReportSharedWork {
                    identity: delivery.take_identity()?,
                    id,
                    owners,
                    status,
                    update: update.text()?,
                    decision_id: decision,
                };
                (delivery, operation)
            }
            Self::Independent {
                mut delivery,
                work_key,
                description,
                owners,
                status,
                update,
                decision,
            } => {
                let operation = Operation::ReportIndependentWork {
                    identity: delivery.take_identity()?,
                    work_key,
                    description,
                    owners: (!owners.is_empty()).then_some(owners),
                    status: status.map(WorkStatus::label),
                    update: update.text()?,
                    decision_id: decision,
                };
                (delivery, operation)
            }
        };
        persist_and_deliver(delivery, operation).await
    }
}

impl Delivery {
    fn take_identity(&mut self) -> Result<String> {
        match self.identity.take() {
            Some(identity) => Ok(identity),
            None => generated_identity(),
        }
    }
}

pub(crate) async fn run(mut delivery: Delivery, command: Command) -> Result<()> {
    let identity = delivery.take_identity()?;
    let operation = command.operation(identity, delivery.participant.clone())?;
    persist_and_deliver(delivery, operation).await
}

async fn persist_and_deliver(delivery: Delivery, operation: Operation) -> Result<()> {
    let (_, _, target) = retention_fields(&operation)?;
    let track_as = match target {
        Some(_) if delivery.store.is_some() || delivery.bridge => Some(
            delivery
                .track_as
                .unwrap_or_else(|| delivery.participant.clone()),
        ),
        Some(_) => {
            return Err(AppError::Task(
                "pin the service store with --store or select --bridge".into(),
            ))
        }
        None if delivery.track_as.is_some() || delivery.bridge => {
            return Err(AppError::Task(
                "--track-as and --bridge require an expected outcome".into(),
            ));
        }
        None => None,
    };
    let owner = Owner {
        participant: delivery.participant,
        store: delivery.store,
        track_as,
    };
    owner.validate(&operation)?;
    if receipt_path(&delivery.outbox).symlink_metadata().is_ok() {
        return Err(AppError::Task("outbox receipt already exists".into()));
    }
    let entry = outbox::retain(&delivery.outbox, delivery.address, operation, Some(owner))?;
    deliver(&delivery.outbox, entry, false).await
}

pub(crate) async fn resume(path: &Path, bridge: bool) -> Result<()> {
    deliver(path, outbox::load(path)?, bridge).await
}

fn receipt_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".receipt");
    name.into()
}

async fn check_store(address: &str, expected: &str) -> Result<()> {
    let store = network::call(address, &Operation::AgentWorkflowStore).await?;
    if store.get("store").and_then(Value::as_str) != Some(expected) {
        return Err(AppError::Task("agent workflow store changed".into()));
    }
    Ok(())
}

const RECEIPT_LIMIT: u64 = MAX_MESSAGE_BYTES + MAX_RESPONSE_BYTES + 4096;

fn cached_receipt(path: &Path, retained: &Value, operation: &Operation) -> Result<Option<Value>> {
    match outbox::read::<Accepted>(path, RECEIPT_LIMIT) {
        Ok(accepted)
            if &accepted.retained == retained
                && outbox::valid_receipt(operation, &accepted.receipt) =>
        {
            Ok(Some(accepted.receipt))
        }
        Ok(_) => Err(AppError::Task(
            "outbox receipt does not match the retained submission".into(),
        )),
        Err(AppError::Io(error)) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn receipt_id(operation: &Operation, receipt: &Value) -> Result<i64> {
    let field = match operation {
        Operation::HandleMessage { reply: Some(_), .. } => "reply_id",
        _ => "id",
    };
    receipt
        .get(field)
        .and_then(Value::as_i64)
        .ok_or(AppError::InvalidFrame)
}

type ResultFields = serde_json::Map<String, Value>;

fn emit(result: &ResultFields) -> Result<()> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, result)?;
    writeln!(stdout)?;
    Ok(())
}

fn unaccepted(result: &mut ResultFields, error: AppError) -> Result<()> {
    if matches!(
        &error,
        AppError::Remote(message)
            if matches!(message.as_str(), "invalid request" | "identity conflict" | "request not found" | "request already answered")
    ) {
        result.insert("acceptance".into(), json!("rejected"));
    }
    result.insert("error".into(), json!(error.to_string()));
    emit(result)?;
    Err(error)
}

async fn deliver(path: &Path, entry: outbox::Entry, bridge: bool) -> Result<()> {
    let owner = entry
        .agent
        .as_ref()
        .ok_or_else(|| AppError::Task("outbox has no native agent metadata".into()))?;
    owner.validate(&entry.operation)?;
    let (identity, _, target) = retention_fields(&entry.operation)?;
    let tracking = owner.track_as.as_ref().zip(target);
    let mut result = ResultFields::new();
    result.insert("acceptance".into(), json!("unknown"));
    result.insert("address".into(), json!(entry.address));
    result.insert("participant".into(), json!(owner.participant));
    result.insert("identity".into(), json!(identity));
    result.insert("outbox".into(), json!(path));
    result.insert(
        "tracking".into(),
        json!(if tracking.is_some() {
            "required"
        } else {
            "not_requested"
        }),
    );
    if let Some((label, target)) = tracking {
        result.insert("track_as".into(), json!(label));
        result.insert("track_target".into(), json!(target));
    }
    let receipt_path = receipt_path(path);
    let retained = serde_json::to_value(&entry)?;
    let cached = match cached_receipt(&receipt_path, &retained, &entry.operation) {
        Ok(cached) => cached,
        Err(error) => return unaccepted(&mut result, error),
    };
    if bridge && (tracking.is_none() || cached.is_none()) {
        return Err(AppError::Task(
            "--bridge on resume requires an accepted decision or reply request".into(),
        ));
    }
    let already_cached = cached.is_some();
    let receipt = if let Some(receipt) = cached {
        receipt
    } else {
        if let Some(store) = &owner.store {
            if let Err(error) = check_store(&entry.address, store).await {
                result.insert("error".into(), json!(error.to_string()));
                emit(&result)?;
                return Err(error);
            }
        }
        match outbox::request(&entry).await {
            Ok(receipt) => receipt,
            Err(error) => return unaccepted(&mut result, error),
        }
    };
    let id = receipt_id(&entry.operation, &receipt)?;
    result.insert("acceptance".into(), json!("accepted"));
    result.insert("id".into(), json!(id));
    result.insert("receipt".into(), receipt.clone());
    if !already_cached {
        if let Err(error) = outbox::publish(
            &receipt_path,
            &Accepted {
                retained: retained.clone(),
                receipt,
            },
            RECEIPT_LIMIT,
        ) {
            let same_id = matches!(cached_receipt(&receipt_path, &retained, &entry.operation),
                Ok(Some(saved)) if receipt_id(&entry.operation, &saved).ok() == Some(id));
            if !same_id {
                result.insert(
                    "error".into(),
                    json!(format!("could not persist the acceptance receipt: {error}")),
                );
                emit(&result)?;
                return Err(error);
            }
        }
    }

    if let Some((label, target)) = tracking {
        if let Some(store) = owner.store.as_ref().filter(|_| !bridge) {
            let track = network::call(
                &entry.address,
                &Operation::AgentWorkflow {
                    store: store.clone(),
                    participant: label.clone(),
                    action: AgentWorkflowAction::Track { target, id },
                },
            )
            .await;
            match track {
                Ok(tracked)
                    if tracked.get("state").and_then(Value::as_str) == Some("tracked")
                        && tracked.get("id").and_then(Value::as_i64) == Some(id)
                        && tracked.get("target") == Some(&json!(target))
                        && tracked.get("requester").and_then(Value::as_str)
                            == Some(owner.participant.as_str())
                        && tracked.get("participant").and_then(Value::as_str)
                            == Some(label.as_str())
                        && tracked.get("store").and_then(Value::as_str) == Some(store.as_str()) =>
                {
                    result.insert("tracking".into(), json!("registered"));
                }
                other => {
                    let detail = match other {
                        Ok(_) => "invalid tracking receipt".into(),
                        Err(error) => error.to_string(),
                    };
                    result.insert("error".into(), json!(detail));
                    emit(&result)?;
                    return Err(AppError::Task(detail));
                }
            }
        } else {
            result.insert("tracking".into(), json!("bridge"));
        }
    }
    emit(&result)
}
