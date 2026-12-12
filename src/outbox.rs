//! Explicitly retained, retryable outbound direct and group messages.

use crate::{
    error::{AppError, Result},
    network,
    protocol::{Operation, Target, MAX_MESSAGE_BYTES},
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
struct Entry {
    version: u8,
    address: String,
    operation: Operation,
}

fn validate(entry: &Entry) -> Result<()> {
    if entry.version != 1 || entry.address.trim().is_empty() || entry.address.len() > 1024 {
        return Err(AppError::InvalidRequest);
    }
    let Operation::SendMessage { message } = &entry.operation else {
        return Err(AppError::InvalidRequest);
    };
    if message.identity.is_empty()
        || message.channel.is_empty()
        || message.sender.is_empty()
        || message.body.is_empty()
        || message.expects_reply && !matches!(message.target, Target::Participant { .. })
    {
        return Err(AppError::InvalidRequest);
    }
    // Leave ample space for the request envelope and its fixed correlation identifier.
    if serde_json::to_vec(&entry.operation)?.len() + 128 > MAX_MESSAGE_BYTES as usize {
        return Err(AppError::InvalidFrame);
    }
    Ok(())
}

pub fn stage(path: &Path, address: String, operation: Operation) -> Result<Value> {
    let entry = Entry {
        version: 1,
        address,
        operation,
    };
    validate(&entry)?;
    let bytes = serde_json::to_vec(&entry)?;
    if bytes.len() as u64 >= MAX_MESSAGE_BYTES + 2048 {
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
    Ok(json!({"state":"retained", "path":path, "acceptance":"unknown"}))
}

pub async fn send(path: PathBuf) -> Result<Value> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_MESSAGE_BYTES + 2048)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 >= MAX_MESSAGE_BYTES + 2048 {
        return Err(AppError::InvalidFrame);
    }
    let entry: Entry = serde_json::from_slice(&bytes)?;
    validate(&entry)?;
    let receipt = network::call(&entry.address, &entry.operation).await?;
    if !crate::protocol::valid_message_ack(&receipt) {
        return Err(AppError::Task(
            "invalid message receipt; acceptance unknown, retry the unchanged outbox file".into(),
        ));
    }
    Ok(json!({"state":"accepted", "receipt":receipt}))
}
