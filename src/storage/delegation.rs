//! Structured delegation carried by durable direct messages.

use super::Storage;
use crate::{
    error::{AppError, Result},
    protocol::{DelegationRequest, DelegationResponse, Message, MessageReply, Target},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DelegationContext {
    kind: String,
    version: u8,
    work_key: String,
    capability: String,
}

fn valid(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max
}

impl Storage {
    pub(super) async fn delegate_work(&self, delegation: DelegationRequest) -> Result<Value> {
        if !valid(&delegation.identity, 256)
            || !valid(&delegation.channel, 256)
            || !valid(&delegation.sender, 256)
            || !valid(&delegation.recipient, 256)
            || delegation.sender == delegation.recipient
            || !valid(&delegation.work_key, 128)
            || !valid(&delegation.capability, 128)
            || !valid(&delegation.task, 64 * 1024)
        {
            return Err(AppError::InvalidRequest);
        }
        let context = DelegationContext {
            kind: "delegation_request".into(),
            version: 1,
            work_key: delegation.work_key,
            capability: delegation.capability,
        };
        self.send_message(Message {
            identity: delegation.identity,
            channel: delegation.channel,
            sender: delegation.sender,
            target: Target::Participant {
                name: delegation.recipient,
            },
            body: delegation.task,
            expects_reply: true,
            context: Some(serde_json::to_string(&context)?),
            activity: None,
        })
        .await
    }

    pub(super) async fn respond_delegation(&self, response: DelegationResponse) -> Result<Value> {
        if !valid(&response.identity, 256)
            || !valid(&response.sender, 256)
            || response.request_id <= 0
            || !valid(&response.work_key, 128)
            || !valid(&response.result, 64 * 1024)
        {
            return Err(AppError::InvalidRequest);
        }
        let payload: Option<String> =
            sqlx::query_scalar("SELECT payload FROM messages WHERE id = ?")
                .bind(response.request_id)
                .fetch_optional(&self.pool)
                .await?;
        let original: Message = serde_json::from_str(&payload.ok_or(AppError::RequestNotFound)?)?;
        let context = original
            .context
            .as_deref()
            .and_then(|v| serde_json::from_str::<DelegationContext>(v).ok());
        if !matches!(context, Some(c) if c.kind == "delegation_request" && c.version == 1 && c.work_key == response.work_key && valid(&c.capability, 128))
        {
            return Err(AppError::InvalidRequest);
        }
        let body = serde_json::to_string(&json!({"kind":"delegation_response", "version":1,
            "work_key":response.work_key, "status":response.status, "result":response.result}))?;
        self.reply_message(MessageReply {
            identity: response.identity,
            request_id: response.request_id,
            sender: response.sender,
            body,
        })
        .await
    }
}
