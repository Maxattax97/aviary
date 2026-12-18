//! Interpret a linked revision proposal without mutating the source decision.

use serde_json::{json, Value};

use crate::{
    error::{AppError, Result},
    protocol::{DecisionProposal, DecisionRequest, InboxItem, Target},
};

const PREFIX: &str = "Aviary decision revision proposal v1:\n";

pub(crate) fn parse(item: InboxItem, participant: &str) -> Result<(i64, DecisionProposal)> {
    if participant.trim().is_empty()
        || item.id <= 0
        || item.message.sender != "operator"
        || !item.message.expects_reply
        || !matches!(&item.message.target, Target::Participant { name } if name == participant)
    {
        return Err(AppError::InvalidRequest);
    }
    let body = item
        .message
        .body
        .strip_prefix(PREFIX)
        .ok_or(AppError::InvalidRequest)?;
    let proposal: DecisionProposal = serde_json::from_str(body)?;
    proposal.validate()?;
    Ok((item.id, proposal))
}

pub(crate) fn with_source(id: i64, proposal: DecisionProposal, source: &Value) -> Result<Value> {
    if source.get("id").and_then(Value::as_i64) != Some(id)
        || source.pointer("/source/kind").and_then(Value::as_str) != Some("decision")
    {
        return Err(AppError::InvalidFrame);
    }
    let decision_id = source
        .pointer("/source/id")
        .and_then(Value::as_i64)
        .filter(|value| *value > 0)
        .ok_or(AppError::InvalidFrame)?;
    Ok(json!({"message_id":id,"decision_id":decision_id,"proposal":proposal}))
}

pub(crate) fn with_original(
    mut inspected: Value,
    participant: &str,
    history: &Value,
) -> Result<Value> {
    let id = inspected
        .get("decision_id")
        .and_then(Value::as_i64)
        .ok_or(AppError::InvalidFrame)?;
    let original = history
        .get("decisions")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .ok_or(AppError::InvalidFrame)?;
    if original.get("id").and_then(Value::as_i64) != Some(id)
        || !original
            .get("answer")
            .is_some_and(|answer| answer.is_null() || answer.is_object())
    {
        return Err(AppError::InvalidFrame);
    }
    let request: DecisionRequest = serde_json::from_value(
        original
            .get("request")
            .cloned()
            .ok_or(AppError::InvalidFrame)?,
    )?;
    request.validate()?;
    if request.agent != participant {
        return Err(AppError::InvalidFrame);
    }
    let object = inspected.as_object_mut().ok_or(AppError::InvalidFrame)?;
    object.insert("original".into(), original.clone());
    Ok(inspected)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> Result<InboxItem> {
        Ok(serde_json::from_value(
            json!({"id":7,"message":{"identity":"p","sender":"operator","channel":"all","target":{"kind":"participant","name":"agent"},"expects_reply":true,"body":"Aviary decision revision proposal v1:\n{\"question\":\"Change?\",\"explanation\":null,\"context\":\"original\",\"action_detail\":null,\"options\":[\"yes\",\"no\"],\"recommendation\":1,\"reason\":\"review\"}"}}),
        )?)
    }

    #[test]
    fn proposal_requires_target_valid_content_and_matching_decision_source() -> Result<()> {
        let (id, proposal) = parse(item()?, "agent")?;
        assert_eq!(proposal.question, "Change?");
        assert_eq!(proposal.recommendation, Some(1));
        let response = with_source(
            id,
            proposal.clone(),
            &json!({"id":7,"source":{"kind":"decision","id":8}}),
        )?;
        assert_eq!(response["decision_id"], 8);
        let original = json!({"decisions":[{"id":8,"request":{"identity":"i","agent":"agent","question":"Old?","options":["yes"]},"answer":null}]});
        let inspected = with_original(response.clone(), "agent", &original)?;
        assert_eq!(inspected["original"]["request"]["question"], "Old?");
        assert!(with_original(response.clone(), "other", &original).is_err());
        assert!(with_original(response, "agent", &json!({"decisions":[{"id":9}]})).is_err());
        assert!(parse(item()?, "other").is_err());
        let mut bad = item()?;
        bad.message.expects_reply = false;
        assert!(parse(bad, "agent").is_err());
        let mut bad = item()?;
        bad.message.body = bad
            .message
            .body
            .replace("\"recommendation\":1", "\"recommendation\":3");
        assert!(parse(bad, "agent").is_err());
        assert!(with_source(
            id,
            proposal.clone(),
            &json!({"id":8,"source":{"kind":"decision","id":8}})
        )
        .is_err());
        assert!(with_source(
            id,
            proposal,
            &json!({"id":7,"source":{"kind":"message","id":8}})
        )
        .is_err());
        Ok(())
    }
    #[tokio::test]
    async fn retained_proposal_is_inspectable_without_mutating_source(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        use crate::protocol::{HistoryKind, HistorySection, Operation};
        use crate::storage::Storage;
        let directory =
            std::env::temp_dir().join(format!("aviary-inspect-proposal-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let database = directory.join("state.sqlite");
        let storage = Storage::open(database.to_str().ok_or("invalid path")?).await?;
        storage
            .handle(serde_json::from_value(
                json!({"op":"join_all","participant":"agent"}),
            )?)
            .await?;
        let root = storage.handle(serde_json::from_value(json!({"op":"submit","request":{"identity":"inspect-original","agent":"agent","question":"Old?","options":["yes"]}}))?).await?["id"].as_i64().ok_or("missing decision")?;
        let message = storage.handle(serde_json::from_value(json!({"op":"propose_decision_revision","identity":"inspect-proposal","decision_id":root,"recipient":"agent","proposal":{"question":"New?","explanation":null,"context":null,"action_detail":null,"options":["yes"],"recommendation":null,"reason":null}}))?).await?["id"].as_i64().ok_or("missing message")?;
        let history = storage
            .handle(Operation::HistoryPage {
                kind: HistoryKind::Message,
                id: message,
                section: HistorySection::Messages,
                offset: 0,
                root_first: true,
            })
            .await?;
        let item: InboxItem = serde_json::from_value(history["messages"][0].clone())?;
        assert_eq!(item.id, message);
        let (id, proposal) = parse(item, "agent")?;
        let source = storage.handle(Operation::GetFollowup { id }).await?;
        let inspected = with_source(id, proposal, &source)?;
        let original = storage
            .handle(Operation::HistoryPage {
                kind: HistoryKind::Decision,
                id: root,
                section: HistorySection::Decisions,
                offset: 0,
                root_first: true,
            })
            .await?;
        let inspected = with_original(inspected, "agent", &original)?;
        assert_eq!(inspected["decision_id"], root);
        assert_eq!(inspected["proposal"]["question"], "New?");
        assert_eq!(inspected["original"]["request"]["question"], "Old?");
        assert!(inspected["original"]["answer"].is_null());
        assert!(storage
            .handle(serde_json::from_value(json!({"op":"get","id":root}))?)
            .await?["answer"]
            .is_null());
        storage.handle(serde_json::from_value(json!({"op":"reply_message","reply":{"identity":"inspect-reply","request_id":message,"sender":"agent","body":"Reviewing"}}))?).await?;
        assert_eq!(
            storage
                .handle(serde_json::from_value(
                    json!({"op":"get_message_response","id":message})
                )?)
                .await?["response"]["message"]["body"],
            "Reviewing"
        );
        storage
            .handle(serde_json::from_value(
                json!({"op":"answer","id":root,"index":0}),
            )?)
            .await?;
        let answered = storage
            .handle(Operation::HistoryPage {
                kind: HistoryKind::Decision,
                id: root,
                section: HistorySection::Decisions,
                offset: 0,
                root_first: true,
            })
            .await?;
        let reread = with_original(inspected, "agent", &answered)?;
        assert_eq!(reread["original"]["answer"]["value"], "yes");
        drop(storage);
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }
}
