//! Bounded cross-kind timeline using durable service receipt timestamps.
use super::{history_message, PageBuilder, Storage};
use crate::{
    error::{AppError, Result},
    protocol::HistoryKind,
};
use futures_util::TryStreamExt;
use serde_json::{json, Value};

impl Storage {
    pub(super) async fn activity_timeline_page(
        &self,
        kind: HistoryKind,
        id: i64,
        offset: usize,
        include_transitions: bool,
        include_corrections: bool,
        include_recipient_states: bool,
        include_deferrals: bool,
    ) -> Result<Value> {
        if id <= 0
            || ((include_corrections || include_recipient_states || include_deferrals)
                && !include_transitions)
        {
            return Err(AppError::InvalidRequest);
        }
        let offset = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let mut tx = self.pool.begin().await?;
        let (table, root_kind) = match kind {
            HistoryKind::Decision => ("requests", "decision"),
            HistoryKind::Message => ("messages", "message"),
            HistoryKind::Notice => ("completion_notices", "notice"),
        };
        let root: Option<String> =
            sqlx::query_scalar(&format!("SELECT payload FROM {table} WHERE id=?"))
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        let root: Value = serde_json::from_str(&root.ok_or(AppError::RequestNotFound)?)?;
        let activity = root
            .get("activity")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());
        // Match the same direct links as the existing history sections, even without activity.
        let mut rows = sqlx::query_as::<_, (i64, Option<i64>, String, i64, String, Option<String>, Option<i64>, Option<String>, Option<i64>, String, Option<String>)>(r#"
WITH exchange_root AS (
 SELECT CASE WHEN ?1='message' THEN COALESCE(
   (SELECT root_id FROM peer_followups WHERE message_id=?2),
   (SELECT f.root_id FROM message_responses x JOIN peer_followups f ON f.message_id=x.request_id WHERE x.response_id=?2),
   (SELECT request_id FROM message_responses WHERE response_id=?2),
   ?2) END AS id
)
SELECT * FROM (
SELECT t.sequence,t.recorded_at,t.kind,t.record_id,r.payload,r.answer,NULL,NULL,NULL,t.event_type,t.event_payload
FROM timeline_records t JOIN requests r ON t.kind='decision' AND t.record_id=r.id
WHERE (t.kind=?1 AND r.id=?2)
   OR (?1='message' AND r.id=(SELECT source_id FROM message_followups WHERE message_id=?2 AND source_kind='decision'))
   OR (?1='message' AND r.id=(SELECT f.source_id FROM messages x LEFT JOIN message_responses mr ON mr.response_id=x.id LEFT JOIN message_handlings mh ON mh.reply_id=x.id JOIN message_followups f ON f.message_id=COALESCE(mr.request_id,mh.message_id) WHERE x.id=?2 AND f.source_kind='decision'))
   OR (?3 IS NOT NULL AND json_extract(r.payload,'$.activity')=?3)
UNION ALL
SELECT t.sequence,t.recorded_at,t.kind,t.record_id,m.payload,NULL,COALESCE(r.request_id,h.message_id),f.source_kind,f.source_id,t.event_type,t.event_payload
FROM timeline_records t JOIN messages m ON t.kind='message' AND t.record_id=m.id
LEFT JOIN message_responses r ON r.response_id=m.id LEFT JOIN message_handlings h ON h.reply_id=m.id LEFT JOIN message_followups f ON f.message_id=m.id
WHERE (t.kind=?1 AND m.id=?2)
   OR (?1='message' AND COALESCE(r.request_id,h.message_id)=?2)
   OR (?1='message' AND m.id=COALESCE((SELECT request_id FROM message_responses WHERE response_id=?2),(SELECT message_id FROM message_handlings WHERE reply_id=?2)))
   OR m.id IN (SELECT message_id FROM message_followups WHERE source_kind=?1 AND source_id=?2)
   OR COALESCE(r.request_id,h.message_id) IN (SELECT message_id FROM message_followups WHERE source_kind=?1 AND source_id=?2)
   OR (?1='message' AND (
        m.id=(SELECT id FROM exchange_root)
        OR m.id IN (SELECT message_id FROM peer_followups WHERE root_id=(SELECT id FROM exchange_root))
        OR m.id IN (SELECT response_id FROM message_responses WHERE request_id=(SELECT id FROM exchange_root)
                    OR request_id IN (SELECT message_id FROM peer_followups WHERE root_id=(SELECT id FROM exchange_root)))
   ))
   OR (?3 IS NOT NULL AND json_extract(m.payload,'$.activity')=?3)
UNION ALL
SELECT t.sequence,t.recorded_at,t.kind,t.record_id,n.payload,CAST(n.dismissed AS TEXT),NULL,NULL,NULL,t.event_type,t.event_payload
FROM timeline_records t JOIN completion_notices n ON t.kind='notice' AND t.record_id=n.id
WHERE (t.kind=?1 AND n.id=?2)
   OR (?1='message' AND n.id=(SELECT source_id FROM message_followups WHERE message_id=?2 AND source_kind='notice'))
   OR (?1='message' AND n.id=(SELECT f.source_id FROM messages x LEFT JOIN message_responses mr ON mr.response_id=x.id LEFT JOIN message_handlings mh ON mh.reply_id=x.id JOIN message_followups f ON f.message_id=COALESCE(mr.request_id,mh.message_id) WHERE x.id=?2 AND f.source_kind='notice'))
   OR (?3 IS NOT NULL AND json_extract(n.payload,'$.activity')=?3)
) WHERE (?5 OR event_type='created') AND (?6 OR event_type NOT IN ('correction_created','correction_acknowledged')) AND (?7 OR event_type NOT IN ('recipient_read','recipient_handled')) AND (?8 OR event_type != 'deferred') ORDER BY recorded_at IS NOT NULL, recorded_at, sequence LIMIT 101 OFFSET ?4
"#).bind(root_kind).bind(id).bind(activity).bind(offset).bind(include_transitions).bind(include_corrections).bind(include_recipient_states).bind(include_deferrals).fetch(&mut *tx);
        let mut page =
            PageBuilder::new(usize::try_from(offset).map_err(|_| AppError::InvalidRequest)?);
        let mut count = 0;
        let mut more = false;
        while let Some((
            sequence,
            recorded_at,
            item_kind,
            record_id,
            payload,
            extra,
            reply_to,
            source_kind,
            source_id,
            event_type,
            event_payload,
        )) = rows.try_next().await?
        {
            if count == 100 {
                more = true;
                break;
            }
            let record = if event_type == "deferred" && item_kind == "decision" {
                let deferral: Value =
                    serde_json::from_str(&event_payload.ok_or(AppError::InvalidFrame)?)?;
                json!({"id":record_id,"deferral":deferral})
            } else if matches!(event_type.as_str(), "recipient_read" | "recipient_handled")
                && item_kind == "message"
            {
                let state: Value =
                    serde_json::from_str(&event_payload.ok_or(AppError::InvalidFrame)?)?;
                json!({"id":record_id,"recipient_state":state})
            } else if matches!(
                event_type.as_str(),
                "correction_created" | "correction_acknowledged"
            ) && item_kind == "decision"
            {
                let correction: Value =
                    serde_json::from_str(&event_payload.ok_or(AppError::InvalidFrame)?)?;
                json!({"id":record_id,"correction":correction})
            } else if matches!(event_type.as_str(), "answered" | "superseded")
                && item_kind == "decision"
            {
                let answer: Value =
                    serde_json::from_str(&event_payload.ok_or(AppError::InvalidFrame)?)?;
                json!({"id":record_id,"answer":answer})
            } else if event_type == "dismissed" && item_kind == "notice" {
                json!({"id":record_id,"dismissed":true})
            } else if event_type == "created" {
                match item_kind.as_str() {
                    "decision" => {
                        json!({"id":record_id,"request":serde_json::from_str::<Value>(&payload)?,"answer":extra.map(|v| serde_json::from_str::<Value>(&v)).transpose()?})
                    }
                    "message" => {
                        history_message(record_id, &payload, reply_to, source_kind, source_id)?
                    }
                    "notice" => {
                        json!({"id":record_id,"notice":serde_json::from_str::<Value>(&payload)?,"dismissed":extra.as_deref()==Some("1")})
                    }
                    _ => return Err(AppError::InvalidFrame),
                }
            } else {
                return Err(AppError::InvalidFrame);
            };
            let mut item = json!({"sequence":sequence,"recorded_at":recorded_at,"kind":item_kind,"record":record});
            if include_transitions {
                item["event_type"] = json!(event_type);
            }
            if !page.push(item)? {
                more = true;
                break;
            }
            count += 1;
        }
        drop(rows);
        tx.commit().await?;
        let mut result = page.finish("items", more);
        let object = result.as_object_mut().ok_or(AppError::InvalidFrame)?;
        object.insert("id".into(), json!(id));
        object.insert("kind".into(), json!(root_kind));
        if include_transitions {
            object.insert("includes_transitions".into(), json!(true));
        }
        if include_corrections {
            object.insert("includes_corrections".into(), json!(true));
        }
        if include_recipient_states {
            object.insert("includes_recipient_states".into(), json!(true));
        }
        if include_deferrals {
            object.insert("includes_deferrals".into(), json!(true));
        }
        Ok(result)
    }
}
