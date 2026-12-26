//! Provider-neutral CLI for a supervised agent stream.
use std::{io::Write, time::Duration};

use clap::Subcommand;
use serde_json::Value;

use crate::{
    error::{AppError, Result},
    network,
    protocol::{AgentTrackKind, AgentWorkflowAction, Operation},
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
    Pending,
    /// Reserve a newly available batch and return it once as JSON.
    Wait {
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
    let action = match command {
        Command::Store => return Err(AppError::InvalidRequest),
        Command::Init { after } => AgentWorkflowAction::Init { after },
        Command::Status => AgentWorkflowAction::Status,
        Command::Pending => AgentWorkflowAction::Pending,
        Command::Track { target, id } => AgentWorkflowAction::Track { target, id },
        Command::Tracks { offset } => AgentWorkflowAction::Tracks { offset },
        Command::Ack { batch } => AgentWorkflowAction::Ack { batch },
        Command::Wait { announce_presence } => {
            let operation = Operation::AgentWorkflow {
                store,
                participant: participant.clone(),
                action: AgentWorkflowAction::Reserve,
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
