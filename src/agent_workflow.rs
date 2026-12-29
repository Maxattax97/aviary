//! Provider-neutral CLI for a supervised agent stream.
use std::{io::Write, time::Duration};

use clap::Subcommand;
use serde_json::Value;

use crate::{
    error::{AppError, Result},
    network,
    protocol::{
        AgentEffectDisposition, AgentEffectTarget, AgentTrackKind, AgentWorkflowAction, Operation,
    },
};

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Read the store ID to pin in the supervisor's configuration.
    Store,
    /// Initialize a participant stream at its last processed inbox ID.
    Init {
        #[arg(long, default_value_t = 0)]
        after: i64,
    },
    /// Read the checkpoint and pending batch ID.
    Status,
    /// Recover the exact pending batch explicitly after an interruption.
    Pending {
        /// Replay a correction-aware reservation.
        #[arg(long)]
        corrections: bool,
    },
    /// Return an idle stream to legacy waits after transferring correction coverage.
    DisableCorrections,
    /// Confirm a reviewed correction for its retained recipient before batch ack.
    AckCorrection { batch: i64, id: i64 },
    /// Reserve a newly available batch and return it once as JSON.
    Wait {
        /// Persistently opt into fair inbox, decision, reply and correction batches.
        #[arg(long)]
        corrections: bool,
        /// Announce the connection as a participant inbox listener.
        #[arg(long)]
        announce_presence: bool,
    },
    /// Register a decision or the ID of a message requesting a reply.
    Track {
        #[arg(value_enum)]
        target: AgentTrackKind,
        id: i64,
    },
    /// Inspect registered decisions and replies, including delegated requesters.
    Tracks {
        #[arg(long, default_value_t = 0)]
        offset: usize,
    },
    /// Read a bounded page of unhandled inbox work while a batch is pending.
    Drain {
        #[arg(long)]
        after: Option<i64>,
    },
    /// Record a durable stop for a tracked request.
    Cancel {
        #[arg(value_enum)]
        target: AgentEffectTarget,
        id: i64,
        #[arg(long)]
        reason: String,
    },
    /// Reconcile a durable cancellation or effect receipt.
    EffectStatus {
        #[arg(value_enum)]
        target: AgentEffectTarget,
        id: i64,
    },
    /// Check the inbox and cancellation state, then reserve an effect once.
    StartEffect {
        batch: i64,
        #[arg(value_enum)]
        target: AgentEffectTarget,
        id: i64,
        #[arg(long)]
        effect: String,
        /// Last inbox ID from a complete drain that the caller reviewed.
        #[arg(long)]
        reviewed_through: Option<i64>,
    },
    /// Record the verified result of a started effect or an explicit hold.
    FinishEffect {
        #[arg(value_enum)]
        target: AgentEffectTarget,
        id: i64,
        #[arg(long)]
        effect: String,
        #[arg(long, value_enum)]
        disposition: AgentEffectDisposition,
        #[arg(long)]
        detail: String,
    },
    /// Acknowledge an entire handled batch, retrying by the same batch ID.
    Ack { batch: i64 },
}

pub(crate) async fn run(
    address: &str,
    participant: String,
    store: Option<String>,
    command: Command,
) -> Result<()> {
    if matches!(command, Command::Store) {
        return output(network::call(address, &Operation::AgentWorkflowStore).await?);
    }
    let store = store.ok_or_else(|| AppError::Task("pin the service store with --store".into()))?;
    if matches!(
        command,
        Command::Wait {
            corrections: true,
            ..
        } | Command::Pending { corrections: true }
            | Command::AckCorrection { .. }
            | Command::DisableCorrections
    ) {
        check_version(address, &store).await?;
    }
    let action = match command {
        Command::Store => return Err(AppError::InvalidRequest),
        Command::Init { after } => AgentWorkflowAction::Init { after },
        Command::Status => AgentWorkflowAction::Status,
        Command::Pending { corrections: true } => AgentWorkflowAction::PendingV2,
        Command::Pending { corrections: false } => AgentWorkflowAction::Pending,
        Command::AckCorrection { batch, id } => AgentWorkflowAction::AckCorrection { batch, id },
        Command::DisableCorrections => AgentWorkflowAction::DisableCorrections,
        Command::Track { target, id } => AgentWorkflowAction::Track { target, id },
        Command::Tracks { offset } => AgentWorkflowAction::Tracks { offset },
        Command::Drain { after } => AgentWorkflowAction::Drain { after },
        Command::Cancel { target, id, reason } => {
            AgentWorkflowAction::Cancel { target, id, reason }
        }
        Command::EffectStatus { target, id } => AgentWorkflowAction::EffectStatus { target, id },
        Command::StartEffect {
            batch,
            target,
            id,
            effect,
            reviewed_through,
        } => AgentWorkflowAction::StartEffect {
            batch,
            target,
            id,
            effect,
            reviewed_through,
        },
        Command::FinishEffect {
            target,
            id,
            effect,
            disposition,
            detail,
        } => AgentWorkflowAction::FinishEffect {
            target,
            id,
            effect,
            disposition,
            detail,
        },
        Command::Ack { batch } => AgentWorkflowAction::Ack { batch },
        Command::Wait {
            announce_presence,
            corrections,
        } => {
            let operation = Operation::AgentWorkflow {
                store,
                participant: participant.clone(),
                action: if corrections {
                    AgentWorkflowAction::ReserveV2
                } else {
                    AgentWorkflowAction::Reserve
                },
            };
            return output(wait(address, &participant, announce_presence, &operation).await?);
        }
    };
    output(
        network::call(
            address,
            &Operation::AgentWorkflow {
                store,
                participant,
                action,
            },
        )
        .await?,
    )
}

fn output(result: Value) -> Result<()> {
    writeln!(std::io::stdout().lock(), "{result}")?;
    Ok(())
}

// Older servers can discard an unknown action without a reply. Probe with
// their existing read operation before entering a retrying wait.
async fn check_version(address: &str, store: &str) -> Result<()> {
    let capabilities =
        network::call_with_timeout(address, &Operation::AgentWorkflowStore, 2_000).await?;
    if capabilities.get("store").and_then(Value::as_str) != Some(store) {
        return Err(AppError::Task("agent workflow store changed".into()));
    }
    if capabilities.get("workflow_version").and_then(Value::as_u64) != Some(2) {
        return Err(AppError::Task(
            "service lacks correction-aware workflow v2".into(),
        ));
    }
    Ok(())
}

async fn wait(
    address: &str,
    participant: &str,
    announce_presence: bool,
    reserve: &Operation,
) -> Result<Value> {
    let (_watch, mut changes) = if announce_presence {
        network::watch_inbox_changes(address, participant)
    } else {
        network::watch_changes(address)
    };
    loop {
        // Do not read idle state before the subscription is armed. Mark this
        // revision consumed before the read so a concurrent hint remains visible.
        while !changes.borrow_and_update().connected {
            changes
                .changed()
                .await
                .map_err(|_| AppError::Task("change subscription closed".into()))?;
        }
        // A daemon can disappear after the request was written. Bound this
        // attempt so a re-armed subscription can reconcile promptly.
        match network::call_with_timeout(address, reserve, 2_000).await {
            Ok(value) => match value.get("state").and_then(Value::as_str) {
                Some("new" | "pending") => return Ok(value),
                Some("idle") => {}
                _ => return Err(AppError::InvalidFrame),
            },
            Err(AppError::Timeout | AppError::Zmq(_)) => {
                if let Operation::AgentWorkflow {
                    store,
                    action: AgentWorkflowAction::ReserveV2,
                    ..
                } = reserve
                {
                    match check_version(address, store).await {
                        Ok(()) | Err(AppError::Timeout | AppError::Zmq(_)) => {}
                        Err(error) => return Err(error),
                    }
                }
                // Back off only on transport failure. If the reservation
                // committed, its pending batch survives the retry.
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
            Err(error) => return Err(error),
        }
        changes
            .changed()
            .await
            .map_err(|_| AppError::Task("change subscription closed".into()))?;
    }
}
