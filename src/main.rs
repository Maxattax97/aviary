//! Aviary service, command-line client, and operator terminal interface.

mod agent_workflow;
mod agent_write;
mod build_info;
mod client;
mod error;
mod keybindings;
mod network;
mod outbox;
mod proposal;
mod protocol;
mod startup;
mod storage;

use std::io::{self, Read};

use clap::{Parser, Subcommand};
use error::{AppError, Result};
use protocol::Operation;
use tracing_subscriber::EnvFilter;

const DEFAULT_ADDRESS: &str = "127.0.0.1:7432";
fn parse_operation(argument: &str) -> Result<Operation> {
    if argument != "-" {
        return Ok(serde_json::from_str(argument)?);
    }
    let mut input = Vec::new();
    io::stdin()
        .lock()
        .take(protocol::MAX_MESSAGE_BYTES + 1)
        .read_to_end(&mut input)?;
    if input.len() > protocol::MAX_MESSAGE_BYTES as usize {
        return Err(AppError::InvalidFrame);
    }
    Ok(serde_json::from_slice(&input)?)
}

#[derive(Parser)]
#[command(version, about = "Communication for operators and agents")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Start the communication service.
    Serve {
        database: Option<String>,
        #[arg(default_value = DEFAULT_ADDRESS)]
        address: String,
        #[arg(long, hide = true)]
        ready: bool,
    },
    /// Open the operator interface.
    #[command(name = "tui")]
    Terminal {
        address: Option<String>,
        /// Start or reuse a local service on an explicit loopback address.
        #[arg(long, conflicts_with = "address")]
        local_address: Option<std::net::SocketAddr>,
        /// Mark a project update stale after this many seconds (provisional default: 3600).
        #[arg(long, default_value_t = 3600, value_parser = clap::value_parser!(u64).range(1..))]
        stale_after: u64,
    },
    /// Send a JSON operation, or read it from standard input with -.
    Call { address: String, operation: String },
    /// Enroll a participant in the default all group.
    JoinAll {
        address: String,
        participant: String,
    },
    /// Retain a message locally before attempting delivery.
    OutboxStage {
        path: std::path::PathBuf,
        address: String,
        operation: String,
    },
    /// Retry a retained message against its original service.
    OutboxSend { path: std::path::PathBuf },
    /// Inspect a retained linked revision proposal for a participant.
    InspectProposal {
        address: String,
        participant: String,
        id: i64,
    },
    /// Wait for a decision.
    Wait {
        address: String,
        id: i64,
        #[arg(long, default_value_t = 0)]
        after_event: i64,
    },
    /// Stream change hints and connection state for durable-state reconciliation.
    Watch { address: String },
    /// Print the bundled agent skill or its operation reference.
    Skill {
        /// Print the bundled operation reference instead of the skill.
        #[arg(long)]
        reference: bool,
    },
    /// Print the default local database and log paths without creating them.
    Paths,
    /// Print this executable's build identity and, optionally, the service's.
    BuildInfo {
        /// Query the service at this address; missing build data is reported as unknown.
        #[arg(long)]
        service: Option<String>,
    },
    /// Print the offline legacy-data transition guide.
    DataTransition,
    /// Consume a store-bound, durable agent workflow.
    AgentWorkflow {
        address: String,
        participant: String,
        #[arg(long)]
        store: Option<String>,
        #[command(subcommand)]
        command: agent_workflow::Command,
    },
    /// Submit a decision and register its outcome for tracking.
    Ask {
        #[command(flatten)]
        delivery: agent_write::Delivery,
        #[command(flatten)]
        ask: agent_write::Ask,
    },
    /// Send a direct or group message.
    Send {
        #[command(flatten)]
        delivery: agent_write::Delivery,
        #[command(flatten)]
        send: agent_write::Send,
    },
    /// Reply to or handle an addressed message.
    Reply {
        #[command(flatten)]
        delivery: agent_write::Delivery,
        #[command(flatten)]
        reply: agent_write::Reply,
    },
    /// Report agent status, project work, shared work, or independent work.
    Report {
        #[command(subcommand)]
        report: agent_write::Report,
    },
    /// Resume a retained native write or register its previously accepted ID.
    AgentWriteResume {
        path: std::path::PathBuf,
        /// Hand an already accepted outcome to an external consumer.
        #[arg(long)]
        bridge: bool,
    },
    /// Wait for a message response.
    WaitMessage { address: String, id: i64 },
    /// Wait for the next retained message addressed to a participant.
    WaitInbox {
        address: String,
        participant: String,
        #[arg(long, default_value_t = 0)]
        after: i64,
        /// Advertise a connection-scoped inbox listener on a compatible service.
        #[arg(long)]
        announce_presence: bool,
    },
    /// Wait for the next retained correction addressed to a participant.
    WaitCorrection {
        address: String,
        participant: String,
        #[arg(long, default_value_t = 0)]
        after: i64,
    },
}

impl Command {
    async fn run(self) -> Result<()> {
        match self {
            Self::Serve {
                database,
                address,
                ready,
            } => {
                let database = match database {
                    Some(database) => database,
                    None => startup::prepare_default_paths()?
                        .database
                        .into_os_string()
                        .into_string()
                        .map_err(|_| AppError::Task("default database path is not UTF-8".into()))?,
                };
                network::serve(&database, &address, ready).await
            }
            Self::Terminal {
                address,
                local_address,
                stale_after,
            } => {
                let address = match address {
                    Some(address) => address,
                    None => {
                        let address = local_address
                            .map_or_else(|| DEFAULT_ADDRESS.to_owned(), |value| value.to_string());
                        startup::ensure_local(&address).await?;
                        address
                    }
                };
                client::terminal(&address, stale_after).await
            }
            Self::Call { address, operation } => {
                let response = network::call(&address, &parse_operation(&operation)?).await?;
                println!("{response}");
                Ok(())
            }
            Self::OutboxStage {
                path,
                address,
                operation,
            } => {
                println!(
                    "{}",
                    outbox::stage(&path, address, parse_operation(&operation)?)?
                );
                Ok(())
            }
            Self::OutboxSend { path } => {
                println!("{}", outbox::send(path).await?);
                Ok(())
            }
            Self::InspectProposal {
                address,
                participant,
                id,
            } => {
                if id <= 0 {
                    return Err(AppError::InvalidRequest);
                }
                let history = network::call(
                    &address,
                    &Operation::HistoryPage {
                        kind: protocol::HistoryKind::Message,
                        id,
                        section: protocol::HistorySection::Messages,
                        offset: 0,
                        root_first: true,
                    },
                )
                .await?;
                let item = history
                    .get("messages")
                    .and_then(serde_json::Value::as_array)
                    .and_then(|messages| messages.first())
                    .ok_or(AppError::InvalidFrame)?;
                let item: protocol::InboxItem = serde_json::from_value(item.clone())?;
                if item.id != id {
                    return Err(AppError::InvalidFrame);
                }
                let (id, proposal) = proposal::parse(item, &participant)?;
                let source = network::call(&address, &Operation::GetFollowup { id }).await?;
                let inspected = proposal::with_source(id, proposal, &source)?;
                let decision_id = inspected
                    .get("decision_id")
                    .and_then(serde_json::Value::as_i64)
                    .ok_or(AppError::InvalidFrame)?;
                let original = network::call(
                    &address,
                    &Operation::HistoryPage {
                        kind: protocol::HistoryKind::Decision,
                        id: decision_id,
                        section: protocol::HistorySection::Decisions,
                        offset: 0,
                        root_first: true,
                    },
                )
                .await?;
                println!(
                    "{}",
                    proposal::with_original(inspected, &participant, &original)?
                );
                Ok(())
            }
            Self::JoinAll {
                address,
                participant,
            } => {
                println!(
                    "{}",
                    network::call(&address, &Operation::JoinAll { participant }).await?
                );
                Ok(())
            }
            Self::Wait {
                address,
                id,
                after_event,
            } => client::wait_for_answer(&address, id, after_event).await,
            Self::Watch { address } => client::watch(&address).await,
            Self::Skill { reference } => {
                let text = if reference {
                    include_str!("../docs/cli.md")
                } else {
                    include_str!("../skills/aviary/SKILL.md")
                };
                print!("{text}");
                Ok(())
            }
            Self::Paths => {
                println!("{}", serde_json::to_string(&startup::default_paths()?)?);
                Ok(())
            }
            Self::BuildInfo { service } => {
                let mut output = serde_json::json!({"client": build_info::current()});
                if let Some(address) = service {
                    match network::call_with_timeout(&address, &Operation::ServiceInfo, 2_000).await
                    {
                        Ok(info)
                            if info.get("service").and_then(serde_json::Value::as_str)
                                == Some("aviary") =>
                        {
                            output["service"] = info
                                .get("build")
                                .and_then(build_info::from_service)
                                .map_or(serde_json::Value::Null, |build| serde_json::json!(build));
                        }
                        Ok(_) => {
                            output["service"] = serde_json::Value::Null;
                            output["service_error"] = "unrecognized service".into();
                        }
                        Err(error) => {
                            output["service"] = serde_json::Value::Null;
                            output["service_error"] = error.to_string().into();
                        }
                    }
                }
                println!("{output}");
                Ok(())
            }
            Self::DataTransition => {
                print!("{}", include_str!("../docs/data-transition.md"));
                Ok(())
            }
            Self::AgentWorkflow {
                address,
                participant,
                store,
                command,
            } => agent_workflow::run(&address, participant, store, command).await,
            Self::Ask { delivery, ask } => {
                agent_write::run(delivery, agent_write::Command::Ask(ask)).await
            }
            Self::Send { delivery, send } => {
                agent_write::run(delivery, agent_write::Command::Send(send)).await
            }
            Self::Reply { delivery, reply } => {
                agent_write::run(delivery, agent_write::Command::Reply(reply)).await
            }
            Self::Report { report } => report.run().await,
            Self::AgentWriteResume { path, bridge } => agent_write::resume(&path, bridge).await,
            Self::WaitMessage { address, id } => {
                client::wait_for_message_response(&address, id).await
            }
            Self::WaitInbox {
                address,
                participant,
                after,
                announce_presence,
            } => client::wait_for_inbox(&address, &participant, after, announce_presence).await,
            Self::WaitCorrection {
                address,
                participant,
                after,
            } => client::wait_for_correction(&address, &participant, after).await,
        }
    }
}

#[tokio::main]
async fn main() {
    let log_filter = match EnvFilter::try_from_default_env() {
        Ok(filter) => filter,
        Err(_) => EnvFilter::new("info"),
    };
    tracing_subscriber::fmt()
        .with_env_filter(log_filter)
        .with_writer(std::io::stderr)
        .init();

    if let Err(error) = Cli::parse().command.run().await {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_preserves_positional_commands_and_checks_arguments() {
        let cli = Cli::try_parse_from(["aviary", "serve"]).expect("default service arguments");
        assert!(
            matches!(cli.command, Command::Serve { database: None, address, ready: false } if address == DEFAULT_ADDRESS)
        );
        let cli = Cli::try_parse_from(["aviary", "serve", "legacy.sqlite"])
            .expect("explicit service database");
        assert!(
            matches!(cli.command, Command::Serve { database: Some(database), .. } if database == "legacy.sqlite")
        );
        let cli =
            Cli::try_parse_from(["aviary", "call", DEFAULT_ADDRESS, "-"]).expect("stdin operation");
        assert!(matches!(cli.command, Command::Call { operation, .. } if operation == "-"));
        let cli =
            Cli::try_parse_from(["aviary", "inspect-proposal", DEFAULT_ADDRESS, "agent", "7"])
                .expect("proposal arguments");
        assert!(
            matches!(cli.command, Command::InspectProposal { participant, id: 7, .. } if participant == "agent")
        );
        assert!(Cli::try_parse_from([
            "aviary",
            "inspect-proposal",
            DEFAULT_ADDRESS,
            "agent",
            "bad"
        ])
        .is_err());
        assert!(Cli::try_parse_from(["aviary", "wait", DEFAULT_ADDRESS, "bad"]).is_err());
        assert!(Cli::try_parse_from(["aviary", "tui", DEFAULT_ADDRESS, "extra"]).is_err());
        let cli = Cli::try_parse_from(["aviary", "tui"]).expect("automatic local terminal");
        assert!(matches!(
            cli.command,
            Command::Terminal {
                address: None,
                local_address: None,
                stale_after: 3600
            }
        ));
        assert!(Cli::try_parse_from([
            "aviary",
            "tui",
            DEFAULT_ADDRESS,
            "--local-address",
            DEFAULT_ADDRESS
        ])
        .is_err());
        assert!(Cli::try_parse_from(["aviary", "tui", "--stale-after", "0"]).is_err());
    }
}
