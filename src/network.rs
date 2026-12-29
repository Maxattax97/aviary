use crate::{
    error::{AppError, Result},
    protocol::{Operation, MAX_MESSAGE_BYTES, MAX_RESPONSE_BYTES},
    storage::Storage,
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    fs::{self, File, OpenOptions},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::sync::watch;
use zeromq::{
    DealerSocket, RouterSocket, Socket, SocketEvent, SocketOptions, SocketRecv, SocketSend,
    ZmqError, ZmqMessage,
};

const VERSION: u32 = 2;
const TIMEOUT_MS: i32 = 10_000;
const MAX_SUBSCRIBERS: usize = 256;

#[derive(Debug)]
struct DatabaseLock(File);

impl Drop for DatabaseLock {
    fn drop(&mut self) {
        // SAFETY: the descriptor is owned by this guard and remains open here.
        // Explicit unlock also releases the shared open-file-description lock
        // if a concurrently forked child briefly inherited the descriptor.
        let _ = unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) };
    }
}

fn lock_database(path: &str) -> Result<DatabaseLock> {
    let database_path = canonical_database_path(Path::new(path))?;
    match fs::metadata(&database_path) {
        Ok(metadata) if metadata.nlink() > 1 => {
            return Err(AppError::Task(format!(
                "database has multiple hard links; refusing to lock it: {}",
                database_path.display()
            )));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let mut lock_name: OsString = database_path
        .file_name()
        .ok_or_else(|| AppError::Task("database path has no file name".into()))?
        .to_owned();
    lock_name.push(".lock");
    let lock_path = database_path.with_file_name(lock_name);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&lock_path)?;
    // SAFETY: flock operates on the sidecar descriptor and does not retain
    // the pointer or access Rust memory. Keep it open for service life.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = std::io::Error::last_os_error();
        return if error.kind() == std::io::ErrorKind::WouldBlock {
            Err(AppError::Task(format!(
                "database is already in use by another service: {}",
                database_path.display()
            )))
        } else {
            Err(AppError::Task(format!(
                "cannot lock database sidecar {}: {error}",
                lock_path.display()
            )))
        };
    }
    Ok(DatabaseLock(file))
}

fn canonical_database_path(path: &Path) -> Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if fs::symlink_metadata(path).is_ok() {
                return Err(error.into());
            }
            let parent = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            let file_name = path
                .file_name()
                .ok_or_else(|| AppError::Task("database path has no file name".into()))?;
            Ok(fs::canonicalize(parent)?.join(file_name))
        }
        Err(error) => Err(error.into()),
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestEnvelope {
    version: u32,
    correlation: String,
    operation: Operation,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ResponseEnvelope {
    version: u32,
    correlation: String,
    result: Value,
}

pub async fn call(address: &str, operation: &Operation) -> Result<Value> {
    call_with_timeout(address, operation, TIMEOUT_MS).await
}
pub async fn call_with_timeout(
    address: &str,
    operation: &Operation,
    timeout_ms: i32,
) -> Result<Value> {
    let request = serde_json::to_vec(&RequestEnvelope {
        version: VERSION,
        correlation: "1".into(),
        operation: serde_json::from_value(serde_json::to_value(operation)?)?,
    })?;
    if request.len() > MAX_MESSAGE_BYTES as usize {
        return Err(AppError::InvalidFrame);
    }
    let duration = Duration::from_millis(timeout_ms.max(0) as u64);
    let mut options = SocketOptions::default();
    options.message_limits(
        MAX_RESPONSE_BYTES as usize,
        MAX_RESPONSE_BYTES as usize + 4096,
        2,
    );
    let mut socket = DealerSocket::with_options(options);
    tokio::time::timeout(duration, socket.connect(&format!("tcp://{address}")))
        .await
        .map_err(|_| AppError::Timeout)??;
    tokio::time::timeout(duration, socket.send(ZmqMessage::from(request)))
        .await
        .map_err(|_| AppError::Timeout)??;
    let response = tokio::time::timeout(duration, socket.recv())
        .await
        .map_err(|_| AppError::Timeout)??;
    let frames = response.into_vec();
    if frames.len() != 1 {
        return Err(AppError::InvalidFrame);
    }
    let frame = frames.first().ok_or(AppError::InvalidFrame)?;
    if frame.len() > MAX_RESPONSE_BYTES as usize {
        return Err(AppError::InvalidFrame);
    }
    let response: ResponseEnvelope = serde_json::from_slice(frame)?;
    if response.version != VERSION || response.correlation != "1" {
        return Err(AppError::InvalidFrame);
    }
    if let Some(error) = response.result.get("error").and_then(Value::as_str) {
        return Err(AppError::Remote(error.to_owned()));
    }
    Ok(response.result)
}

/// A change subscription is a hint; reconnect requires a durable-state read.
#[derive(Clone, Copy, Default)]
pub struct ChangeState {
    pub connected: bool,
    pub revision: u64,
}
pub struct ChangeWatch(tokio::task::JoinHandle<()>);
impl Drop for ChangeWatch {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub fn watch_changes(address: &str) -> (ChangeWatch, watch::Receiver<ChangeState>) {
    watch_changes_for(address, None)
}

pub fn watch_inbox_changes(
    address: &str,
    participant: &str,
) -> (ChangeWatch, watch::Receiver<ChangeState>) {
    watch_changes_for(address, Some(participant.to_owned()))
}

fn watch_changes_for(
    address: &str,
    participant: Option<String>,
) -> (ChangeWatch, watch::Receiver<ChangeState>) {
    let address = address.to_owned();
    let (sender, receiver) = watch::channel(ChangeState::default());
    let task = tokio::spawn(async move {
        let mut reported_disconnected = false;
        loop {
            if let Err(error) = watch_connection(&address, &sender, participant.as_deref()).await {
                tracing::debug!(%error, "change subscription disconnected");
            }
            if sender.borrow().connected || !reported_disconnected {
                sender.send_modify(|state| state.connected = false);
                reported_disconnected = true;
            }
            // Reconnect after a failed connection; no state reads are polled.
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
    (ChangeWatch(task), receiver)
}

async fn watch_connection(
    address: &str,
    changes: &watch::Sender<ChangeState>,
    participant: Option<&str>,
) -> Result<()> {
    let mut options = SocketOptions::default();
    options.message_limits(
        MAX_RESPONSE_BYTES as usize,
        MAX_RESPONSE_BYTES as usize + 4096,
        2,
    );
    let mut socket = DealerSocket::with_options(options);
    let mut monitor = socket.monitor();
    let timeout = Duration::from_millis(TIMEOUT_MS as u64);
    tokio::time::timeout(timeout, socket.connect(&format!("tcp://{address}")))
        .await
        .map_err(|_| AppError::Timeout)??;
    let request = serde_json::to_vec(&RequestEnvelope {
        version: VERSION,
        correlation: "subscribe".into(),
        operation: participant.map_or(Operation::SubscribeChanges, |participant| {
            Operation::SubscribeInboxChanges {
                participant: participant.to_owned(),
            }
        }),
    })?;
    tokio::time::timeout(timeout, socket.send(ZmqMessage::from(request)))
        .await
        .map_err(|_| AppError::Timeout)??;
    let response = tokio::time::timeout(timeout, socket.recv())
        .await
        .map_err(|_| AppError::Timeout)??;
    let frames = response.into_vec();
    if frames.len() != 1 {
        return Err(AppError::InvalidFrame);
    }
    let response: ResponseEnvelope =
        serde_json::from_slice(frames.first().ok_or(AppError::InvalidFrame)?)?;
    if response.version != VERSION
        || response.correlation != "subscribe"
        || response.result.get("watching").and_then(Value::as_bool) != Some(true)
    {
        return Err(AppError::InvalidFrame);
    }
    changes.send_modify(|state| {
        state.connected = true;
        state.revision = state.revision.wrapping_add(1);
    });
    loop {
        tokio::select! {
            message = socket.recv() => {
                let frames = message?.into_vec();
                if frames.len() != 1 { return Err(AppError::InvalidFrame); }
                let response: ResponseEnvelope = serde_json::from_slice(frames.first().ok_or(AppError::InvalidFrame)?)?;
                if response.version != VERSION || response.correlation != "event" || response.result.get("changed").and_then(Value::as_bool) != Some(true) { return Err(AppError::InvalidFrame); }
                changes.send_modify(|state| state.revision = state.revision.wrapping_add(1));
            }
            event = monitor.next() => {
                if matches!(event, None | Some(SocketEvent::Disconnected(_))) { return Err(AppError::Task("change subscription disconnected".into())); }
            }
        }
    }
}

pub async fn serve(database_path: &str, address: &str, ready: bool) -> Result<()> {
    let mut interrupt = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let mut options = SocketOptions::default();
    options.message_limits(
        MAX_MESSAGE_BYTES as usize,
        MAX_MESSAGE_BYTES as usize + 4096,
        2,
    );
    let mut socket = RouterSocket::with_options(options);
    let mut monitor = socket.monitor();
    let mut subscribers: HashSet<bytes::Bytes> = HashSet::new();
    let mut inbox_subscribers: HashMap<bytes::Bytes, String> = HashMap::new();
    let mut used_peers: HashSet<bytes::Bytes> = HashSet::new();
    let mut saturated_subscribers: HashSet<bytes::Bytes> = HashSet::new();
    socket.bind(&format!("tcp://{address}")).await?;
    // Acquire the listener before opening the database: a competing service
    // must not initialize a different database after losing the bind race.
    let _database_lock = lock_database(database_path)?;
    let storage = Storage::open(database_path).await?;
    let database = std::fs::canonicalize(database_path)?
        .to_string_lossy()
        .into_owned();
    tracing::info!(%address, "service listening");
    if ready {
        use std::io::Write as _;
        println!("READY");
        std::io::stdout().flush()?;
    }
    let mut stopping = false;
    loop {
        let message = tokio::select! {
            _ = interrupt.recv() => break,
            _ = terminate.recv() => break,
            event = monitor.next() => {
                if let Some(SocketEvent::Disconnected(peer)) = event {
                    subscribers.retain(|identity| identity.as_ref() != peer.as_ref());
                    inbox_subscribers.retain(|identity, _| identity.as_ref() != peer.as_ref());
                    used_peers.retain(|identity| identity.as_ref() != peer.as_ref());
                    saturated_subscribers.retain(|identity| identity.as_ref() != peer.as_ref());
                }
                continue;
            }
            result = socket.recv() => result?,
        };
        let frames = message.into_vec();
        if frames.len() != 2 {
            continue;
        }
        let Some(identity) = frames.first() else {
            continue;
        };
        // Subscribers are receive-only after their initial acknowledgment.
        // This keeps ordinary replies out of their bounded outbound queue.
        if subscribers.contains(identity) {
            continue;
        }
        if used_peers.len() >= 1024 {
            used_peers.retain(|peer| socket.has_peer(peer.as_ref()));
        }
        // A subscription is accepted only as the first message on its peer;
        // otherwise old replies could occupy the queue when hints coalesce.
        let fresh = used_peers.insert(identity.clone());
        let Some(frame) = frames.get(1) else {
            continue;
        };
        if frame.len() > MAX_MESSAGE_BYTES as usize {
            continue;
        }
        let Ok(request) = serde_json::from_slice::<RequestEnvelope>(frame) else {
            continue;
        };
        let observe_handling_reply = matches!(
            &request.operation,
            Operation::HandleMessage {
                observe_listener: true,
                reply: Some(_),
                ..
            }
        );
        let observe_discovery = matches!(
            &request.operation,
            Operation::DiscoverCapabilities {
                observe_listener: true,
                ..
            }
        );
        let observe_listener = matches!(
            &request.operation,
            Operation::SendMessage {
                observe_listener: true,
                ..
            } | Operation::SendFollowup {
                observe_listener: true,
                ..
            } | Operation::ReplyProjectReport {
                observe_listener: true,
                ..
            } | Operation::ProposeDecisionRevision {
                observe_listener: true,
                ..
            } | Operation::RequestClarification {
                observe_listener: true,
                ..
            } | Operation::SupersedeDecision {
                observe_listener: true,
                ..
            } | Operation::SendPeerFollowup {
                observe_listener: true,
                ..
            } | Operation::ReplyMessage {
                observe_listener: true,
                ..
            } | Operation::DelegateWork {
                observe_listener: true,
                ..
            } | Operation::RespondDelegation {
                observe_listener: true,
                ..
            } | Operation::HandleMessage {
                observe_listener: true,
                ..
            }
        );
        let inbox_participant = match &request.operation {
            Operation::SubscribeInboxChanges { participant } => Some(participant.clone()),
            _ => None,
        };
        let subscribing = matches!(
            &request.operation,
            Operation::SubscribeChanges | Operation::SubscribeInboxChanges { .. }
        );
        let mutation = matches!(
            &request.operation,
            Operation::Submit { .. }
                | Operation::SubmitProjectDecision { .. }
                | Operation::AgentWorkflow {
                    action: crate::protocol::AgentWorkflowAction::Track { .. }
                        | crate::protocol::AgentWorkflowAction::AckCorrection { .. },
                    ..
                }
                | Operation::PublishCapabilities { .. }
                | Operation::DelegateWork { .. }
                | Operation::RespondDelegation { .. }
                | Operation::GrantStandingApproval { .. }
                | Operation::RevokeStandingApproval { .. }
                | Operation::SetPrimaryObjective { .. }
                | Operation::SetResurfacingPolicy { .. }
                | Operation::AcknowledgeResurfacing { .. }
                | Operation::SetImportance { .. }
                | Operation::ClearImportance { .. }
                | Operation::SetDeferred { .. }
                | Operation::DeferDecision { .. }
                | Operation::SwapDecisions { .. }
                | Operation::SwapNotices { .. }
                | Operation::Answer { .. }
                | Operation::AnswerCustom { .. }
                | Operation::SubmitCorrection { .. }
                | Operation::AcknowledgeCorrection { .. }
                | Operation::CreateChannel { .. }
                | Operation::JoinAll { .. }
                | Operation::SendMessage { .. }
                | Operation::SendFollowup { .. }
                | Operation::ReplyProjectReport { .. }
                | Operation::RequestClarification { .. }
                | Operation::ProposeDecisionRevision { .. }
                | Operation::SupersedeDecision { .. }
                | Operation::SendPeerFollowup { .. }
                | Operation::MarkOperatorSeen { .. }
                | Operation::SetMessageState { .. }
                | Operation::HandleMessage { .. }
                | Operation::SubmitWork { .. }
                | Operation::SetWorkPolicy { .. }
                | Operation::RecoverClaim { .. }
                | Operation::ClaimWork { .. }
                | Operation::ReleaseWork { .. }
                | Operation::RecoverWork { .. }
                | Operation::ResolveWork { .. }
                | Operation::ReplyMessage { .. }
                | Operation::SetSourceFeedback { .. }
                | Operation::ReportDeliveryRejection { .. }
                | Operation::SubmitNotice { .. }
                | Operation::DismissNotice { .. }
                | Operation::CreateProject { .. }
                | Operation::UpdateProject { .. }
                | Operation::UpdateProjectIf { .. }
                | Operation::ReportProjectWork { .. }
                | Operation::ReportSharedWork { .. }
                | Operation::ReportIndependentWork { .. }
                | Operation::ReportAgentStatus { .. }
                | Operation::AssociateDecision { .. }
                | Operation::AssociateDecisionIf { .. }
        );
        tracing::debug!("processing request");
        let result = if !matches!(request.version, 1 | VERSION)
            || request.correlation.is_empty()
            || request.correlation.len() > 128
        {
            Err(AppError::InvalidFrame)
        } else if matches!(&request.operation, Operation::ServiceInfo) {
            Ok(
                json!({"service":"aviary", "protocol":VERSION, "database":database, "pid":std::process::id(), "build":crate::build_info::current()}),
            )
        } else if let Operation::ListenerPresence { participant } = &request.operation {
            if participant.trim().is_empty() || participant.len() > 256 {
                Err(AppError::InvalidRequest)
            } else {
                inbox_subscribers.retain(|peer, _| socket.has_peer(peer.as_ref()));
                let observed = inbox_subscribers.values().any(|label| label == participant);
                Ok(
                    json!({"participant": participant, "presence": if observed { "observed" } else { "unknown" }}),
                )
            }
        } else if subscribing {
            if subscribers.len() >= MAX_SUBSCRIBERS {
                subscribers.retain(|identity| socket.has_peer(identity.as_ref()));
                saturated_subscribers.retain(|identity| subscribers.contains(identity));
                inbox_subscribers.retain(|identity, _| subscribers.contains(identity));
            }
            if request.version != VERSION
                || inbox_participant.as_ref().is_some_and(|participant| {
                    participant.trim().is_empty() || participant.len() > 256
                })
                || !fresh
                || (subscribers.len() >= MAX_SUBSCRIBERS && !subscribers.contains(identity))
            {
                Err(AppError::InvalidRequest)
            } else {
                Ok(json!({"watching": true}))
            }
        } else {
            let work = storage.handle(request.operation);
            tokio::pin!(work);
            tokio::select! {
                result = &mut work => result,
                _ = interrupt.recv() => { tracing::info!("shutdown requested"); stopping = true; work.await },
                _ = terminate.recv() => { tracing::info!("shutdown requested"); stopping = true; work.await }
            }
        };
        let accepted = result.is_ok();
        let result = match result {
            Ok(mut value) => {
                if observe_discovery {
                    inbox_subscribers.retain(|peer, _| socket.has_peer(peer.as_ref()));
                    if let Some(matches) = value.get_mut("matches").and_then(Value::as_array_mut) {
                        for item in matches {
                            let observed =
                                item.get("kind").and_then(Value::as_str) == Some("participant")
                                    && item.get("name").and_then(Value::as_str).is_some_and(
                                        |name| {
                                            inbox_subscribers.values().any(|label| label == name)
                                        },
                                    );
                            if let Some(object) = item.as_object_mut() {
                                object.insert(
                                    "listener_observation".into(),
                                    json!(if observed { "observed" } else { "unknown" }),
                                );
                            }
                        }
                    }
                }
                if observe_listener {
                    inbox_subscribers.retain(|peer, _| socket.has_peer(peer.as_ref()));
                    let labels: HashSet<String> = inbox_subscribers.values().cloned().collect();
                    let labels: Vec<String> = labels.into_iter().collect();
                    let id = value
                        .get(if observe_handling_reply {
                            "reply_id"
                        } else {
                            "id"
                        })
                        .and_then(Value::as_i64);
                    let audience = if observe_handling_reply {
                        Some(1)
                    } else {
                        value.get("audience_size").and_then(Value::as_u64)
                    };
                    let count = if let (Some(id), Some(audience)) = (id, audience) {
                        match tokio::time::timeout(
                            Duration::from_millis(500),
                            storage.observed_recipient_count(id, &labels),
                        )
                        .await
                        {
                            Ok(Ok(count)) if count >= 0 && (count as u64) <= audience => {
                                Some(count)
                            }
                            Ok(Ok(_)) => None,
                            Ok(Err(error)) => {
                                tracing::warn!(%error, "listener observation unavailable after commit");
                                None
                            }
                            Err(_) => {
                                tracing::warn!("listener observation timed out after commit");
                                None
                            }
                        }
                    } else {
                        None
                    };
                    if let Some(object) = value.as_object_mut() {
                        object.insert(
                            "listener_observation".into(),
                            json!(if count.is_some_and(|n| n > 0) {
                                "observed"
                            } else {
                                "unknown"
                            }),
                        );
                        if let Some(count) = count {
                            object.insert("listener_observed_recipients".into(), json!(count));
                        }
                    }
                }
                value
            }
            Err(error) => {
                if matches!(error, AppError::Database(_) | AppError::Io(_)) {
                    tracing::warn!(%error, "request failed");
                }
                json!({"error": error.to_string()})
            }
        };
        let version = if request.version == VERSION {
            VERSION
        } else {
            1
        };
        let mut response = serde_json::to_vec(&ResponseEnvelope {
            version,
            correlation: request.correlation.clone(),
            result,
        })?;
        let max = if version == 1 {
            MAX_MESSAGE_BYTES
        } else {
            MAX_RESPONSE_BYTES
        };
        if response.len() > max as usize {
            response = serde_json::to_vec(&ResponseEnvelope {
                version,
                correlation: request.correlation,
                result: json!({"error":"response too large"}),
            })?;
        }
        let mut reply = ZmqMessage::from(identity.clone());
        reply.push_back(bytes::Bytes::from(response));
        let sent = socket.try_send(reply).await;
        if sent.is_err() {
            tracing::debug!("reply dropped: peer queue full");
        }
        if subscribing && accepted && sent.is_ok() {
            subscribers.insert(identity.clone());
            if let Some(participant) = inbox_participant {
                inbox_subscribers.insert(identity.clone(), participant);
            }
        }
        if mutation && accepted {
            let payload = serde_json::to_vec(&ResponseEnvelope {
                version: VERSION,
                correlation: "event".into(),
                result: json!({"changed": true}),
            })?;
            let mut disconnected = Vec::new();
            for subscriber in &subscribers {
                let mut notification = ZmqMessage::from(subscriber.clone());
                notification.push_back(bytes::Bytes::copy_from_slice(&payload));
                match socket.try_send(notification).await {
                    Ok(()) => {
                        saturated_subscribers.remove(subscriber);
                    }
                    Err(ZmqError::BufferFull(_)) => {
                        // A full queue already contains change hints, which
                        // cause a durable-state read after the subscriber catches up.
                        if saturated_subscribers.insert(subscriber.clone()) {
                            tracing::debug!("subscriber hint queue saturated; coalescing changes");
                        }
                    }
                    Err(_) => disconnected.push(subscriber.clone()),
                }
            }
            for subscriber in disconnected {
                subscribers.remove(&subscriber);
                inbox_subscribers.remove(&subscriber);
                saturated_subscribers.remove(&subscriber);
            }
        }
        if stopping {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::lock_database;
    use crate::storage::Storage;
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn temporary_directory() -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("aviary-lock-{nonce}"));
        fs::create_dir(&path).expect("create test directory");
        path
    }

    #[test]
    fn sidecar_lock_is_shared_by_canonical_and_symlink_paths() {
        let directory = temporary_directory();
        let database = directory.join("state.sqlite");
        let alias = directory.join("alias.sqlite");
        fs::write(&database, []).expect("create database");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&database, &alias).expect("create database symlink");

        let lock = lock_database(database.to_str().expect("UTF-8 path")).expect("first lock");
        let sidecar = directory.join("state.sqlite.lock");
        assert!(sidecar.exists());
        assert!(lock_database(alias.to_str().expect("UTF-8 alias")).is_err());
        drop(lock);
        let reopened =
            lock_database(alias.to_str().expect("UTF-8 alias")).unwrap_or_else(|error| {
                panic!("released sidecar lock could not be reacquired: {error}")
            });
        drop(reopened);
        fs::remove_dir_all(directory).expect("remove test directory");
    }

    #[test]
    fn dropping_lock_releases_even_if_descriptor_was_inherited() {
        let directory = temporary_directory();
        let database = directory.join("state.sqlite");
        let lock = lock_database(database.to_str().expect("UTF-8 path")).expect("first lock");
        let inherited = lock.0.try_clone().expect("duplicate lock descriptor");
        drop(lock);
        let reopened = lock_database(database.to_str().expect("UTF-8 path"))
            .expect("released lock must not be held by an inherited descriptor");
        drop(reopened);
        drop(inherited);
        fs::remove_dir_all(directory).expect("remove test directory");
    }

    #[test]
    fn refuses_database_with_multiple_hard_links() {
        let directory = temporary_directory();
        let database = directory.join("state.sqlite");
        let alias = directory.join("hardlink.sqlite");
        fs::write(&database, []).expect("create database");
        fs::hard_link(&database, alias).expect("create hard link");

        let error = lock_database(database.to_str().expect("UTF-8 path"))
            .expect_err("hard-linked database must be rejected");
        assert!(error.to_string().contains("multiple hard links"));
        assert!(!directory.join("state.sqlite.lock").exists());
        fs::remove_dir_all(directory).expect("remove test directory");
    }

    #[tokio::test]
    async fn sidecar_flock_does_not_block_sqlite_open() {
        let directory = temporary_directory();
        let database = directory.join("state.sqlite");
        let lock = lock_database(database.to_str().expect("UTF-8 path")).expect("sidecar lock");
        let storage = Storage::open(database.to_str().expect("UTF-8 path"))
            .await
            .expect("SQLite opens while the service sidecar is locked");
        drop(storage);
        drop(lock);
        fs::remove_dir_all(directory).expect("remove test directory");
    }
}
