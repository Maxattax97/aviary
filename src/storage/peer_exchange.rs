//! Linked follow-up requests within a direct peer exchange.
use super::{message_audience, PageBuilder, Storage};
use crate::{
    error::{AppError, Result},
    protocol::{Message, Target},
};
use futures_util::TryStreamExt;
use serde_json::{json, Value};
use sqlx::SqliteConnection;

// A response belongs to the same exchange as the request it answers. A
// follow-up stores its root explicitly, so resolving a parent is bounded.
async fn exchange_root(connection: &mut SqliteConnection, id: i64) -> Result<(i64, Message)> {
    if id <= 0 {
        return Err(AppError::InvalidRequest);
    }
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM messages WHERE id=?)")
        .bind(id)
        .fetch_one(&mut *connection)
        .await?;
    if !exists {
        return Err(AppError::RequestNotFound);
    }
    let request_id: i64 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT request_id FROM message_responses WHERE response_id=?), ?)",
    )
    .bind(id)
    .bind(id)
    .fetch_one(&mut *connection)
    .await?;
    let root_id: i64 = sqlx::query_scalar(
        "SELECT COALESCE((SELECT root_id FROM peer_followups WHERE message_id=?), ?)",
    )
    .bind(request_id)
    .bind(request_id)
    .fetch_one(&mut *connection)
    .await?;
    let payload: String = sqlx::query_scalar("SELECT payload FROM messages WHERE id=?")
        .bind(root_id)
        .fetch_one(&mut *connection)
        .await?;
    let root: Message = serde_json::from_str(&payload)?;
    if !root.expects_reply
        || !matches!(&root.target, Target::Participant { name } if !name.is_empty() && name != &root.sender)
    {
        return Err(AppError::InvalidRequest);
    }
    Ok((root_id, root))
}

impl Storage {
    pub(super) async fn send_peer_followup(
        &self,
        identity: String,
        parent_id: i64,
        sender: String,
        body: String,
    ) -> Result<Value> {
        if identity.trim().is_empty()
            || parent_id <= 0
            || sender.trim().is_empty()
            || body.trim().is_empty()
        {
            return Err(AppError::InvalidRequest);
        }
        let payload =
            serde_json::to_string(&json!({"parent_id":parent_id,"sender":sender,"body":body}))?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity,kind,payload) VALUES (?, 'peer_followup', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        if !inserted {
            let id = Self::retry_id(&mut tx, &identity, "peer_followup", &payload).await?;
            let (root_id, parent_id): (i64, i64) =
                sqlx::query_as("SELECT root_id,parent_id FROM peer_followups WHERE message_id=?")
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
            let audience_size = message_audience(&mut tx, id).await?;
            tx.commit().await?;
            return Ok(
                json!({"id":id,"root_id":root_id,"parent_id":parent_id,"audience_size":audience_size,"listener_presence":"unknown"}),
            );
        }
        let (root_id, root) = exchange_root(&mut tx, parent_id).await?;
        let Target::Participant { name: peer } = root.target else {
            return Err(AppError::InvalidRequest);
        };
        let recipient = if sender == root.sender {
            peer
        } else if sender == peer {
            root.sender
        } else {
            return Err(AppError::InvalidRequest);
        };
        let message = Message {
            identity: identity.clone(),
            channel: root.channel,
            sender,
            target: Target::Participant {
                name: recipient.clone(),
            },
            body,
            expects_reply: true,
            context: root.context,
            activity: root.activity,
        };
        let id = sqlx::query("INSERT INTO messages(identity,payload) VALUES (?,?)")
            .bind(&identity)
            .bind(serde_json::to_string(&message)?)
            .execute(&mut *tx)
            .await?
            .last_insert_rowid();
        sqlx::query("INSERT INTO message_recipients(message_id,participant) VALUES (?,?)")
            .bind(id)
            .bind(recipient)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO peer_followups(message_id,root_id,parent_id) VALUES (?,?,?)")
            .bind(id)
            .bind(root_id)
            .bind(parent_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE submission_keys SET record_id=? WHERE identity=?")
            .bind(id)
            .bind(identity)
            .execute(&mut *tx)
            .await?;
        let audience_size = message_audience(&mut tx, id).await?;
        tx.commit().await?;
        Ok(
            json!({"id":id,"root_id":root_id,"parent_id":parent_id,"audience_size":audience_size,"listener_presence":"unknown"}),
        )
    }

    pub(super) async fn peer_exchange_page(&self, id: i64, offset: usize) -> Result<Value> {
        let mut connection = self.pool.acquire().await?;
        let (root_id, _) = exchange_root(&mut connection, id).await?;
        let offset_i64 = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let mut rows = sqlx::query_as::<_, (i64, String, String, Option<i64>)>(
            "SELECT m.id,m.payload,'root',NULL FROM messages m WHERE m.id=? \
             UNION ALL SELECT m.id,m.payload,'followup',f.parent_id FROM peer_followups f JOIN messages m ON m.id=f.message_id WHERE f.root_id=? \
             UNION ALL SELECT m.id,m.payload,'response',r.request_id FROM message_responses r JOIN messages m ON m.id=r.response_id WHERE r.request_id=? OR r.request_id IN (SELECT message_id FROM peer_followups WHERE root_id=?) \
             ORDER BY 1 LIMIT -1 OFFSET ?")
            .bind(root_id).bind(root_id).bind(root_id).bind(root_id).bind(offset_i64).fetch(&mut *connection);
        let mut page = PageBuilder::new(offset);
        let mut more = false;
        while let Some((id, payload, kind, parent_id)) = rows.try_next().await? {
            let message: Message = serde_json::from_str(&payload)?;
            if !page.push(json!({"id":id,"kind":kind,"parent_id":parent_id,"message":message}))? {
                more = true;
                break;
            }
        }
        let mut result = page.finish("messages", more);
        result["root_id"] = json!(root_id);
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{Channel, MessageReply};

    #[tokio::test]
    async fn linked_exchange_survives_retry_rollback_and_restart(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("aviary-peer-exchange-{nonce}"));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("state.sqlite");
        let path = path.to_str().ok_or("invalid path")?;
        let db = Storage::open(path).await?;
        db.create_channel(Channel {
            name: "peers".into(),
            members: vec!["a".into(), "b".into(), "c".into()],
        })
        .await?;
        let root = db
            .send_message(Message {
                identity: "root".into(),
                channel: "peers".into(),
                sender: "a".into(),
                target: Target::Participant { name: "b".into() },
                body: "question".into(),
                expects_reply: true,
                context: Some("context".into()),
                activity: Some("work".into()),
            })
            .await?["id"]
            .as_i64()
            .ok_or("root")?;
        let answer = db
            .reply_message(MessageReply {
                identity: "answer".into(),
                request_id: root,
                sender: "b".into(),
                body: "answer".into(),
            })
            .await?["id"]
            .as_i64()
            .ok_or("answer")?;
        // Recreate the immediately preceding schema with retained V1 records.
        super::super::seen::remove_for_legacy_fixture(&db.pool).await?;
        sqlx::query("DROP TABLE peer_followups")
            .execute(&db.pool)
            .await?;
        sqlx::query("PRAGMA user_version=14")
            .execute(&db.pool)
            .await?;
        db.pool.close().await;
        let db = Storage::open(path).await?;
        assert_eq!(
            db.get_message_response(root).await?["response"]["id"],
            answer
        );
        let mut ordinary = Message {
            identity: "ordinary".into(),
            channel: "peers".into(),
            sender: "a".into(),
            target: Target::Participant { name: "b".into() },
            body: "notice".into(),
            expects_reply: false,
            context: None,
            activity: None,
        };
        let ordinary_id = db.send_message(ordinary.clone()).await?["id"]
            .as_i64()
            .ok_or("ordinary")?;
        assert!(db
            .send_peer_followup(
                "ordinary-child".into(),
                ordinary_id,
                "a".into(),
                "invalid".into()
            )
            .await
            .is_err());
        ordinary.identity = "group".into();
        ordinary.target = Target::Group;
        let group_id = db.send_message(ordinary).await?["id"]
            .as_i64()
            .ok_or("group")?;
        assert!(db
            .send_peer_followup("group-child".into(), group_id, "a".into(), "invalid".into())
            .await
            .is_err());
        assert!(db
            .send_peer_followup("invalid".into(), answer, "c".into(), "bad".into())
            .await
            .is_err());
        let follow = db
            .send_peer_followup("invalid".into(), answer, "b".into(), "clarify".into())
            .await?;
        let follow_id = follow["id"].as_i64().ok_or("follow-up")?;
        assert_eq!(follow["root_id"], root);
        assert_eq!(follow["parent_id"], answer);
        assert_eq!(
            db.send_peer_followup("invalid".into(), answer, "b".into(), "clarify".into())
                .await?,
            follow
        );
        assert!(db
            .send_peer_followup("invalid".into(), answer, "b".into(), "different".into())
            .await
            .is_err());
        let reply = db
            .reply_message(MessageReply {
                identity: "second-answer".into(),
                request_id: follow_id,
                sender: "a".into(),
                body: "detail".into(),
            })
            .await?["id"]
            .as_i64()
            .ok_or("second answer")?;
        let page = db.peer_exchange_page(reply, 0).await?;
        let messages = page["messages"].as_array().ok_or("messages")?;
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[2]["message"]["context"], "context");
        assert_eq!(messages[2]["message"]["target"]["name"], "a");
        assert_eq!(messages[3]["parent_id"], follow_id);
        sqlx::query("CREATE TRIGGER fail_peer BEFORE INSERT ON peer_followups BEGIN SELECT RAISE(ABORT, 'failure'); END").execute(&db.pool).await?;
        assert!(db
            .send_peer_followup("rollback".into(), root, "a".into(), "branch".into())
            .await
            .is_err());
        sqlx::query("DROP TRIGGER fail_peer")
            .execute(&db.pool)
            .await?;
        let branch = db
            .send_peer_followup("rollback".into(), root, "a".into(), "branch".into())
            .await?;
        db.pool.close().await;
        let db = Storage::open(path).await?;
        assert_eq!(
            db.send_peer_followup("rollback".into(), root, "a".into(), "branch".into())
                .await?,
            branch
        );
        assert_eq!(
            db.peer_exchange_page(follow_id, 0).await?["messages"]
                .as_array()
                .ok_or("messages")?
                .len(),
            5
        );
        for index in 0..3 {
            db.send_peer_followup(
                format!("large-{index}"),
                root,
                "a".into(),
                "x".repeat(350_000),
            )
            .await?;
        }
        let mut offset = 0;
        let mut ids = Vec::new();
        loop {
            let page = db.peer_exchange_page(root, offset).await?;
            for item in page["messages"].as_array().ok_or("messages")? {
                ids.push(item["id"].as_i64().ok_or("message id")?);
            }
            match page["next_offset"].as_u64() {
                Some(next) => offset = usize::try_from(next)?,
                None => break,
            }
        }
        assert_eq!(ids.len(), 8);
        assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
        db.pool.close().await;
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
