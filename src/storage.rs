mod agent_workflow;
mod capabilities;
mod corrections;
mod delegation;
mod multi;
mod notice_order;
mod peer_exchange;
mod queue;
mod seen;
mod source_attention;
mod standing_approval;
mod timeline;

use std::time::Duration;

use futures_util::TryStreamExt;
use serde_json::{json, Value};
use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
    SqlitePool,
};

use crate::{
    error::{AppError, Result},
    protocol::{
        AnswerType, Channel, CompletionNotice, CustomAnswer, DecisionRequest,
        DeliveryRejectionReport, HistoryKind, HistorySection, Message, MessageReply, Operation,
        PendingRequest, SearchCursor, SuggestedAnswer, Target,
    },
};

// Bound the serialized payload collected for one page; a single lookahead
// record tells the client whether another offset is available.
struct PageBuilder {
    offset: usize,
    bytes: usize,
    items: Vec<Value>,
}

fn history_message(
    id: i64,
    payload: &str,
    reply_to: Option<i64>,
    source_kind: Option<String>,
    source_id: Option<i64>,
) -> Result<Value> {
    let mut item =
        json!({"id":id,"message":serde_json::from_str::<Value>(payload)?,"reply_to":reply_to});
    if let (Some(kind), Some(source_id)) = (source_kind, source_id) {
        item["source"] = json!({"kind":kind,"id":source_id});
        // Keep a near-limit historical message readable if the optional link
        // would exceed the bounded history response. get_followup retains it.
        if serde_json::to_vec(&item)?.len() + 1
            > crate::protocol::MAX_RESPONSE_BYTES as usize - 2048
        {
            item.as_object_mut()
                .ok_or(AppError::InvalidFrame)?
                .remove("source");
        }
    }
    Ok(item)
}

async fn message_audience(connection: &mut sqlx::SqliteConnection, id: i64) -> Result<i64> {
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM message_recipients WHERE message_id=?")
            .bind(id)
            .fetch_one(connection)
            .await?;
    if count <= 0 {
        return Err(AppError::InvalidFrame);
    }
    Ok(count)
}

struct IndependentWorkInput {
    identity: String,
    work_key: String,
    description: String,
    owners: Option<Vec<String>>,
    status: Option<String>,
    update: String,
    decision_id: Option<i64>,
}

impl PageBuilder {
    fn new(offset: usize) -> Self {
        Self {
            offset,
            bytes: 0,
            items: Vec::new(),
        }
    }
    fn push(&mut self, item: Value) -> Result<bool> {
        const PAGE_BYTES: usize = 900 * 1024;
        const MAX_ITEM_BYTES: usize = (crate::protocol::MAX_RESPONSE_BYTES as usize) - 2048;
        let size = serde_json::to_vec(&item)?.len() + 1;
        if !self.items.is_empty() && self.bytes.saturating_add(size) > PAGE_BYTES {
            return Ok(false);
        }
        if size > MAX_ITEM_BYTES {
            return Err(AppError::InvalidFrame);
        }
        self.bytes += size;
        self.items.push(item);
        Ok(true)
    }
    fn finish(self, field: &str, more: bool) -> Value {
        let next_offset = more.then(|| self.offset.saturating_add(self.items.len()));
        json!({field: self.items, "next_offset": next_offset})
    }
}

#[derive(Clone)]
pub struct Storage {
    pool: SqlitePool,
}

impl Storage {
    pub async fn open(path: &str) -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Full)
            .busy_timeout(Duration::from_secs(5));
        // SQLite can reject the initial journal-mode pragma immediately when
        // another opener is changing it, before busy_timeout can take effect.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        let pool = loop {
            match SqlitePoolOptions::new()
                .max_connections(5)
                .connect_with(options.clone())
                .await
            {
                Ok(pool) => break pool,
                Err(error)
                    if error
                        .as_database_error()
                        .and_then(|e| e.code())
                        .is_some_and(|code| code == "5" || code == "6")
                        && tokio::time::Instant::now() < deadline =>
                {
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
                Err(error) => return Err(error.into()),
            }
        };
        Self::migrate(&pool).await?;
        let storage = Self { pool };
        Ok(storage)
    }

    async fn migrate(pool: &SqlitePool) -> Result<()> {
        const CURRENT_SCHEMA_VERSION: i64 = 32;
        let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
        let version: i64 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&mut *tx)
            .await?;
        if version > CURRENT_SCHEMA_VERSION {
            return Err(AppError::Task(format!(
                "database schema version {version} is newer than supported version {CURRENT_SCHEMA_VERSION}"
            )));
        }
        if version < 1 {
            sqlx::query("CREATE TABLE IF NOT EXISTS requests (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, payload TEXT NOT NULL, answer TEXT)")
                .execute(&mut *tx).await?;
            sqlx::query("CREATE TABLE IF NOT EXISTS submission_keys (identity TEXT PRIMARY KEY, kind TEXT NOT NULL, payload TEXT NOT NULL, record_id INTEGER)").execute(&mut *tx).await?;
            sqlx::query("INSERT OR IGNORE INTO submission_keys (identity, kind, payload, record_id) SELECT identity, 'decision', payload, id FROM requests").execute(&mut *tx).await?;
            sqlx::query(
                "CREATE TABLE IF NOT EXISTS channels (name TEXT PRIMARY KEY, members TEXT NOT NULL)",
            )
            .execute(&mut *tx)
            .await?;
            sqlx::query("CREATE TABLE IF NOT EXISTS messages (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, payload TEXT NOT NULL)").execute(&mut *tx).await?;
            sqlx::query("CREATE TABLE IF NOT EXISTS message_recipients (message_id INTEGER NOT NULL, participant TEXT NOT NULL, PRIMARY KEY (message_id, participant), FOREIGN KEY (message_id) REFERENCES messages(id))").execute(&mut *tx).await?;
            sqlx::query("CREATE TABLE IF NOT EXISTS message_responses (request_id INTEGER PRIMARY KEY, response_id INTEGER NOT NULL UNIQUE, FOREIGN KEY (request_id) REFERENCES messages(id), FOREIGN KEY (response_id) REFERENCES messages(id))").execute(&mut *tx).await?;
            sqlx::query("CREATE TABLE IF NOT EXISTS request_attention (request_id INTEGER PRIMARY KEY, importance INTEGER, deferred INTEGER NOT NULL DEFAULT 0, FOREIGN KEY (request_id) REFERENCES requests(id))").execute(&mut *tx).await?;
            sqlx::query("CREATE TABLE IF NOT EXISTS completion_notices (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, payload TEXT NOT NULL, dismissed INTEGER NOT NULL DEFAULT 0)").execute(&mut *tx).await?;
            sqlx::query("CREATE TABLE IF NOT EXISTS decision_queue_clock (singleton INTEGER PRIMARY KEY CHECK(singleton = 1), position INTEGER NOT NULL)").execute(&mut *tx).await?;
            sqlx::query("CREATE TABLE IF NOT EXISTS decision_queue_positions (request_id INTEGER PRIMARY KEY, position INTEGER NOT NULL, version INTEGER NOT NULL DEFAULT 0, FOREIGN KEY(request_id) REFERENCES requests(id))").execute(&mut *tx).await?;
            sqlx::query("CREATE TABLE IF NOT EXISTS decision_events (id INTEGER PRIMARY KEY, request_id INTEGER NOT NULL, agent TEXT NOT NULL, kind TEXT NOT NULL, FOREIGN KEY(request_id) REFERENCES requests(id))").execute(&mut *tx).await?;
            sqlx::query(
                "INSERT OR IGNORE INTO decision_queue_clock(singleton, position) VALUES (1, 0)",
            )
            .execute(&mut *tx)
            .await?;
            sqlx::query("UPDATE decision_queue_clock SET position = MAX(position, COALESCE((SELECT MAX(position) FROM decision_queue_positions), 0)) WHERE singleton = 1")
                .execute(&mut *tx)
                .await?;
            sqlx::query("INSERT OR IGNORE INTO decision_queue_positions(request_id, position) SELECT r.id, (SELECT position FROM decision_queue_clock WHERE singleton = 1) + row_number() OVER (ORDER BY COALESCE(a.deferred, 0), r.id) FROM requests r LEFT JOIN request_attention a ON a.request_id = r.id")
                .execute(&mut *tx)
                .await?;
            sqlx::query("UPDATE decision_queue_clock SET position = COALESCE((SELECT MAX(position) FROM decision_queue_positions), 0) WHERE singleton = 1")
                .execute(&mut *tx)
                .await?;
            sqlx::query("PRAGMA user_version = 1")
                .execute(&mut *tx)
                .await?;
        }
        if version < 2 {
            sqlx::query("CREATE TABLE projects (id TEXT PRIMARY KEY, description TEXT NOT NULL DEFAULT '', status TEXT NOT NULL CHECK(status IN ('in_progress','blocked','completed')), priority INTEGER NOT NULL CHECK(priority BETWEEN 0 AND 5), created_at INTEGER NOT NULL DEFAULT (unixepoch()), updated_at INTEGER NOT NULL DEFAULT (unixepoch()))")
                .execute(&mut *tx).await?;
            sqlx::query("CREATE TABLE decision_projects (request_id INTEGER PRIMARY KEY REFERENCES requests(id), project_id TEXT NOT NULL REFERENCES projects(id))")
                .execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 2")
                .execute(&mut *tx)
                .await?;
        }
        if version < 3 {
            sqlx::query("CREATE TABLE IF NOT EXISTS shared_work (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, payload TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'available', claimant TEXT, generation INTEGER NOT NULL DEFAULT 0, result TEXT)").execute(&mut *tx).await?;
            sqlx::query("CREATE TABLE IF NOT EXISTS shared_work_actions (identity TEXT PRIMARY KEY, kind TEXT NOT NULL, payload TEXT NOT NULL, result TEXT NOT NULL)").execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 3")
                .execute(&mut *tx)
                .await?;
        }
        if version < 4 {
            sqlx::query("CREATE TABLE agent_status_reports (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, agent TEXT NOT NULL, status TEXT NOT NULL, reported_at INTEGER NOT NULL DEFAULT (unixepoch()))")
                .execute(&mut *tx).await?;
            sqlx::query(
                "CREATE INDEX agent_status_reports_latest ON agent_status_reports(agent, id DESC)",
            )
            .execute(&mut *tx)
            .await?;
            sqlx::query("PRAGMA user_version = 4")
                .execute(&mut *tx)
                .await?;
        }
        if version < 5 {
            sqlx::query("CREATE TABLE project_work_reports (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, project_id TEXT NOT NULL REFERENCES projects(id), owners TEXT NOT NULL, update_text TEXT NOT NULL, reported_at INTEGER NOT NULL DEFAULT (unixepoch()))")
                .execute(&mut *tx).await?;
            sqlx::query("CREATE INDEX project_work_reports_latest ON project_work_reports(project_id, id DESC)")
                .execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 5")
                .execute(&mut *tx)
                .await?;
        }
        if version < 6 {
            sqlx::query("CREATE TABLE message_recipient_state (message_id INTEGER NOT NULL, participant TEXT NOT NULL, state INTEGER NOT NULL CHECK(state IN (1,2)), PRIMARY KEY(message_id, participant), FOREIGN KEY(message_id, participant) REFERENCES message_recipients(message_id, participant))")
                .execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 6")
                .execute(&mut *tx)
                .await?;
        }
        if version < 7 {
            sqlx::query("CREATE TABLE message_handlings (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, message_id INTEGER NOT NULL, participant TEXT NOT NULL, reply_id INTEGER UNIQUE REFERENCES messages(id), UNIQUE(message_id,participant), FOREIGN KEY(message_id,participant) REFERENCES message_recipients(message_id,participant))")
                .execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 7")
                .execute(&mut *tx)
                .await?;
        }
        if version < 8 {
            sqlx::query("CREATE TABLE message_followups (message_id INTEGER PRIMARY KEY REFERENCES messages(id), source_kind TEXT NOT NULL CHECK(source_kind IN ('decision','notice')), source_id INTEGER NOT NULL)")
                .execute(&mut *tx).await?;
            sqlx::query(
                "CREATE INDEX message_followups_source ON message_followups(source_kind,source_id)",
            )
            .execute(&mut *tx)
            .await?;
            sqlx::query("PRAGMA user_version = 8")
                .execute(&mut *tx)
                .await?;
        }
        if version < 9 {
            sqlx::query("CREATE TABLE work_settings (singleton INTEGER PRIMARY KEY CHECK(singleton=1), policy TEXT NOT NULL CHECK(policy IN ('single','multiple')))").execute(&mut *tx).await?;
            sqlx::query("INSERT INTO work_settings(singleton,policy) VALUES (1,'single')")
                .execute(&mut *tx)
                .await?;
            sqlx::query("CREATE TABLE work_item_policy (work_id INTEGER PRIMARY KEY REFERENCES shared_work(id), policy TEXT NOT NULL CHECK(policy IN ('single','multiple')))").execute(&mut *tx).await?;
            sqlx::query("CREATE TABLE work_claims (work_id INTEGER NOT NULL REFERENCES shared_work(id), generation INTEGER NOT NULL, participant TEXT NOT NULL, state TEXT NOT NULL CHECK(state IN ('active','completed','released','recovered')), result TEXT, PRIMARY KEY(work_id,generation))").execute(&mut *tx).await?;
            sqlx::query("CREATE UNIQUE INDEX work_claims_live_participant ON work_claims(work_id,participant) WHERE state IN ('active','completed')").execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 9")
                .execute(&mut *tx)
                .await?;
        }
        if version < 10 {
            // Existing records have no reliable receipt time; do not invent one.
            sqlx::query("ALTER TABLE requests ADD COLUMN received_at INTEGER")
                .execute(&mut *tx)
                .await?;
            sqlx::query("ALTER TABLE completion_notices ADD COLUMN received_at INTEGER")
                .execute(&mut *tx)
                .await?;
            sqlx::query("PRAGMA user_version = 10")
                .execute(&mut *tx)
                .await?;
        }
        if version < 11 {
            sqlx::query("CREATE TABLE shared_work_reports (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, work_id INTEGER NOT NULL REFERENCES shared_work(id), owners TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('in_progress','blocked')), update_text TEXT NOT NULL, decision_id INTEGER REFERENCES requests(id), reported_at INTEGER NOT NULL DEFAULT (unixepoch()))").execute(&mut *tx).await?;
            sqlx::query(
                "CREATE INDEX shared_work_reports_latest ON shared_work_reports(work_id,id DESC)",
            )
            .execute(&mut *tx)
            .await?;
            sqlx::query("PRAGMA user_version = 11")
                .execute(&mut *tx)
                .await?;
        }
        if version < 12 {
            sqlx::query("CREATE TABLE independent_work_reports (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, work_key TEXT NOT NULL, description TEXT NOT NULL, owners TEXT, status TEXT CHECK(status IN ('in_progress','blocked','completed')), update_text TEXT NOT NULL, decision_id INTEGER REFERENCES requests(id), reported_at INTEGER NOT NULL DEFAULT (unixepoch()))").execute(&mut *tx).await?;
            sqlx::query("CREATE INDEX independent_work_reports_latest ON independent_work_reports(work_key,id DESC)").execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 12")
                .execute(&mut *tx)
                .await?;
        }
        if version < 13 {
            sqlx::query("CREATE TABLE resurfacing_policy (singleton INTEGER PRIMARY KEY CHECK(singleton=1), interval_seconds INTEGER, max_importance INTEGER NOT NULL)").execute(&mut *tx).await?;
            sqlx::query("INSERT INTO resurfacing_policy VALUES (1, NULL, 0)")
                .execute(&mut *tx)
                .await?;
            sqlx::query("CREATE TABLE resurfacing_anchors (request_id INTEGER PRIMARY KEY REFERENCES requests(id), anchor INTEGER NOT NULL)").execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 13")
                .execute(&mut *tx)
                .await?;
        }
        if version < 14 {
            sqlx::query("CREATE TABLE decision_corrections (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, decision_id INTEGER NOT NULL REFERENCES requests(id), recipient TEXT NOT NULL, text TEXT NOT NULL, created_at INTEGER NOT NULL DEFAULT (unixepoch()), acknowledged_at INTEGER)").execute(&mut *tx).await?;
            sqlx::query(
                "CREATE INDEX decision_corrections_recipient ON decision_corrections(recipient,id)",
            )
            .execute(&mut *tx)
            .await?;
            sqlx::query("CREATE INDEX decision_corrections_decision ON decision_corrections(decision_id,id)").execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 14")
                .execute(&mut *tx)
                .await?;
        }
        if version < 15 {
            sqlx::query("CREATE TABLE peer_followups (message_id INTEGER PRIMARY KEY REFERENCES messages(id), root_id INTEGER NOT NULL REFERENCES messages(id), parent_id INTEGER NOT NULL REFERENCES messages(id))").execute(&mut *tx).await?;
            sqlx::query("CREATE INDEX peer_followups_root ON peer_followups(root_id,message_id)")
                .execute(&mut *tx)
                .await?;
            sqlx::query("PRAGMA user_version = 15")
                .execute(&mut *tx)
                .await?;
        }
        if version < 16 {
            seen::migrate(&mut tx).await?;
            sqlx::query("PRAGMA user_version = 16")
                .execute(&mut *tx)
                .await?;
        }
        if version < 17 {
            sqlx::query("CREATE TABLE notice_order (notice_id INTEGER PRIMARY KEY REFERENCES completion_notices(id), position INTEGER NOT NULL CHECK(typeof(position)='integer'), version INTEGER NOT NULL DEFAULT 0 CHECK(typeof(version)='integer' AND version >= 0))").execute(&mut *tx).await?;
            sqlx::query("INSERT INTO notice_order(notice_id, position) SELECT id, id FROM completion_notices").execute(&mut *tx).await?;
            sqlx::query("CREATE INDEX notice_order_position ON notice_order(position)")
                .execute(&mut *tx)
                .await?;
            sqlx::query("CREATE TRIGGER notice_order_insert AFTER INSERT ON completion_notices BEGIN INSERT INTO notice_order(notice_id, position) VALUES (NEW.id, COALESCE((SELECT MAX(position) FROM notice_order), 0) + 1); END").execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 17")
                .execute(&mut *tx)
                .await?;
        }
        if version < 18 {
            // Older services do not understand supersession outcomes.
            sqlx::query("PRAGMA user_version = 18")
                .execute(&mut *tx)
                .await?;
        }
        if version < 19 {
            sqlx::query("CREATE TABLE capability_reports (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, kind TEXT NOT NULL CHECK(kind IN ('participant','group')), name TEXT NOT NULL, capabilities TEXT NOT NULL, reported_at INTEGER NOT NULL DEFAULT (unixepoch()))").execute(&mut *tx).await?;
            sqlx::query(
                "CREATE INDEX capability_reports_latest ON capability_reports(kind,name,id DESC)",
            )
            .execute(&mut *tx)
            .await?;
            sqlx::query("PRAGMA user_version = 19")
                .execute(&mut *tx)
                .await?;
        }
        if version < 20 {
            sqlx::query("CREATE TABLE source_feedback (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, source TEXT NOT NULL, unhelpful INTEGER NOT NULL CHECK(unhelpful IN (0,1)), note TEXT NOT NULL, recorded_at INTEGER NOT NULL DEFAULT (unixepoch()))").execute(&mut *tx).await?;
            sqlx::query("CREATE INDEX source_feedback_latest ON source_feedback(source,id DESC)")
                .execute(&mut *tx)
                .await?;
            sqlx::query("PRAGMA user_version = 20")
                .execute(&mut *tx)
                .await?;
        }
        if version < 21 {
            sqlx::query("CREATE TABLE timeline_records (sequence INTEGER PRIMARY KEY, kind TEXT NOT NULL CHECK(kind IN ('decision','message','notice')), record_id INTEGER NOT NULL, recorded_at INTEGER, UNIQUE(kind,record_id))").execute(&mut *tx).await?;
            sqlx::query("INSERT INTO timeline_records(kind,record_id,recorded_at) SELECT kind,id,NULL FROM (SELECT 'decision' AS kind,id FROM requests UNION ALL SELECT 'message',id FROM messages UNION ALL SELECT 'notice',id FROM completion_notices) ORDER BY kind,id").execute(&mut *tx).await?;
            for (name, table, kind) in [
                ("timeline_decision", "requests", "decision"),
                ("timeline_message", "messages", "message"),
                ("timeline_notice", "completion_notices", "notice"),
            ] {
                sqlx::query(&format!("CREATE TRIGGER {name} AFTER INSERT ON {table} BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at) VALUES ('{kind}',NEW.id,unixepoch()); END")).execute(&mut *tx).await?;
            }
            sqlx::query("PRAGMA user_version = 21")
                .execute(&mut *tx)
                .await?;
        }
        if version < 22 {
            for name in ["timeline_decision", "timeline_message", "timeline_notice"] {
                sqlx::query(&format!("DROP TRIGGER {name}"))
                    .execute(&mut *tx)
                    .await?;
            }
            sqlx::query("ALTER TABLE timeline_records RENAME TO timeline_records_v21")
                .execute(&mut *tx)
                .await?;
            sqlx::query("CREATE TABLE timeline_records (sequence INTEGER PRIMARY KEY, kind TEXT NOT NULL CHECK(kind IN ('decision','message','notice')), record_id INTEGER NOT NULL, recorded_at INTEGER, event_type TEXT NOT NULL CHECK(event_type IN ('created','answered','superseded','dismissed')), event_payload TEXT, UNIQUE(kind,record_id,event_type))").execute(&mut *tx).await?;
            sqlx::query("INSERT INTO timeline_records(sequence,kind,record_id,recorded_at,event_type) SELECT sequence,kind,record_id,recorded_at,'created' FROM timeline_records_v21").execute(&mut *tx).await?;
            sqlx::query("DROP TABLE timeline_records_v21")
                .execute(&mut *tx)
                .await?;
            for (name, table, kind) in [
                ("timeline_decision", "requests", "decision"),
                ("timeline_message", "messages", "message"),
                ("timeline_notice", "completion_notices", "notice"),
            ] {
                sqlx::query(&format!("CREATE TRIGGER {name} AFTER INSERT ON {table} BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type) VALUES ('{kind}',NEW.id,unixepoch(),'created'); END")).execute(&mut *tx).await?;
            }
            sqlx::query("CREATE TRIGGER timeline_answer AFTER UPDATE OF answer ON requests WHEN OLD.answer IS NULL AND NEW.answer IS NOT NULL BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_payload) VALUES ('decision',NEW.id,unixepoch(),CASE WHEN json_extract(NEW.answer,'$.type')='superseded' THEN 'superseded' ELSE 'answered' END,NEW.answer); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_dismiss AFTER UPDATE OF dismissed ON completion_notices WHEN OLD.dismissed=0 AND NEW.dismissed=1 BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type) VALUES ('notice',NEW.id,unixepoch(),'dismissed'); END").execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 22")
                .execute(&mut *tx)
                .await?;
        }
        if version < 23 {
            for name in [
                "timeline_decision",
                "timeline_message",
                "timeline_notice",
                "timeline_answer",
                "timeline_dismiss",
            ] {
                sqlx::query(&format!("DROP TRIGGER {name}"))
                    .execute(&mut *tx)
                    .await?;
            }
            sqlx::query("ALTER TABLE timeline_records RENAME TO timeline_records_v22")
                .execute(&mut *tx)
                .await?;
            sqlx::query("CREATE TABLE timeline_records (sequence INTEGER PRIMARY KEY, kind TEXT NOT NULL CHECK(kind IN ('decision','message','notice')), record_id INTEGER NOT NULL, recorded_at INTEGER, event_type TEXT NOT NULL CHECK(event_type IN ('created','answered','superseded','dismissed','correction_created','correction_acknowledged')), event_ref INTEGER NOT NULL DEFAULT 0, event_payload TEXT, UNIQUE(kind,record_id,event_type,event_ref))").execute(&mut *tx).await?;
            sqlx::query("INSERT INTO timeline_records(sequence,kind,record_id,recorded_at,event_type,event_payload) SELECT sequence,kind,record_id,recorded_at,event_type,event_payload FROM timeline_records_v22").execute(&mut *tx).await?;
            sqlx::query("DROP TABLE timeline_records_v22")
                .execute(&mut *tx)
                .await?;
            for (name, table, kind) in [
                ("timeline_decision", "requests", "decision"),
                ("timeline_message", "messages", "message"),
                ("timeline_notice", "completion_notices", "notice"),
            ] {
                sqlx::query(&format!("CREATE TRIGGER {name} AFTER INSERT ON {table} BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type) VALUES ('{kind}',NEW.id,unixepoch(),'created'); END")).execute(&mut *tx).await?;
            }
            sqlx::query("CREATE TRIGGER timeline_answer AFTER UPDATE OF answer ON requests WHEN OLD.answer IS NULL AND NEW.answer IS NOT NULL BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_payload) VALUES ('decision',NEW.id,unixepoch(),CASE WHEN json_extract(NEW.answer,'$.type')='superseded' THEN 'superseded' ELSE 'answered' END,NEW.answer); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_dismiss AFTER UPDATE OF dismissed ON completion_notices WHEN OLD.dismissed=0 AND NEW.dismissed=1 BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type) VALUES ('notice',NEW.id,unixepoch(),'dismissed'); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_correction AFTER INSERT ON decision_corrections BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_ref,event_payload) VALUES ('decision',NEW.decision_id,unixepoch(),'correction_created',NEW.id,json_object('correction_id',NEW.id,'recipient',NEW.recipient,'text',NEW.text)); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_correction_ack AFTER UPDATE OF acknowledged_at ON decision_corrections WHEN OLD.acknowledged_at IS NULL AND NEW.acknowledged_at IS NOT NULL BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_ref,event_payload) VALUES ('decision',NEW.decision_id,unixepoch(),'correction_acknowledged',NEW.id,json_object('correction_id',NEW.id,'recipient',NEW.recipient)); END").execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 23")
                .execute(&mut *tx)
                .await?;
        }
        if version < 24 {
            for name in [
                "timeline_decision",
                "timeline_message",
                "timeline_notice",
                "timeline_answer",
                "timeline_dismiss",
                "timeline_correction",
                "timeline_correction_ack",
            ] {
                sqlx::query(&format!("DROP TRIGGER {name}"))
                    .execute(&mut *tx)
                    .await?;
            }
            sqlx::query("ALTER TABLE timeline_records RENAME TO timeline_records_v23")
                .execute(&mut *tx)
                .await?;
            sqlx::query("CREATE TABLE timeline_records (sequence INTEGER PRIMARY KEY, kind TEXT NOT NULL CHECK(kind IN ('decision','message','notice')), record_id INTEGER NOT NULL, recorded_at INTEGER, event_type TEXT NOT NULL CHECK(event_type IN ('created','answered','superseded','dismissed','correction_created','correction_acknowledged','recipient_read','recipient_handled')), event_ref INTEGER NOT NULL DEFAULT 0, event_actor TEXT NOT NULL DEFAULT '', event_payload TEXT, UNIQUE(kind,record_id,event_type,event_ref,event_actor))").execute(&mut *tx).await?;
            sqlx::query("INSERT INTO timeline_records(sequence,kind,record_id,recorded_at,event_type,event_ref,event_payload) SELECT sequence,kind,record_id,recorded_at,event_type,event_ref,event_payload FROM timeline_records_v23").execute(&mut *tx).await?;
            sqlx::query("DROP TABLE timeline_records_v23")
                .execute(&mut *tx)
                .await?;
            for (name, table, kind) in [
                ("timeline_decision", "requests", "decision"),
                ("timeline_message", "messages", "message"),
                ("timeline_notice", "completion_notices", "notice"),
            ] {
                sqlx::query(&format!("CREATE TRIGGER {name} AFTER INSERT ON {table} BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type) VALUES ('{kind}',NEW.id,unixepoch(),'created'); END")).execute(&mut *tx).await?;
            }
            sqlx::query("CREATE TRIGGER timeline_answer AFTER UPDATE OF answer ON requests WHEN OLD.answer IS NULL AND NEW.answer IS NOT NULL BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_payload) VALUES ('decision',NEW.id,unixepoch(),CASE WHEN json_extract(NEW.answer,'$.type')='superseded' THEN 'superseded' ELSE 'answered' END,NEW.answer); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_dismiss AFTER UPDATE OF dismissed ON completion_notices WHEN OLD.dismissed=0 AND NEW.dismissed=1 BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type) VALUES ('notice',NEW.id,unixepoch(),'dismissed'); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_correction AFTER INSERT ON decision_corrections BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_ref,event_payload) VALUES ('decision',NEW.decision_id,unixepoch(),'correction_created',NEW.id,json_object('correction_id',NEW.id,'recipient',NEW.recipient,'text',NEW.text)); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_correction_ack AFTER UPDATE OF acknowledged_at ON decision_corrections WHEN OLD.acknowledged_at IS NULL AND NEW.acknowledged_at IS NOT NULL BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_ref,event_payload) VALUES ('decision',NEW.decision_id,unixepoch(),'correction_acknowledged',NEW.id,json_object('correction_id',NEW.id,'recipient',NEW.recipient)); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_recipient_insert AFTER INSERT ON message_recipient_state BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_actor,event_payload) VALUES ('message',NEW.message_id,unixepoch(),CASE WHEN NEW.state=1 THEN 'recipient_read' ELSE 'recipient_handled' END,NEW.participant,json_object('participant',NEW.participant)); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_recipient_update AFTER UPDATE OF state ON message_recipient_state WHEN NEW.state > OLD.state BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_actor,event_payload) VALUES ('message',NEW.message_id,unixepoch(),CASE WHEN NEW.state=1 THEN 'recipient_read' ELSE 'recipient_handled' END,NEW.participant,json_object('participant',NEW.participant)); END").execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 24")
                .execute(&mut *tx)
                .await?;
        }
        if version < 25 {
            sqlx::query("CREATE TABLE primary_objective (singleton INTEGER PRIMARY KEY CHECK(singleton=1), project_id TEXT REFERENCES projects(id), revision INTEGER NOT NULL DEFAULT 0)").execute(&mut *tx).await?;
            sqlx::query("INSERT INTO primary_objective(singleton,project_id) VALUES (1,NULL)")
                .execute(&mut *tx)
                .await?;
            seen::objective_migrate(&mut tx).await?;
            sqlx::query("PRAGMA user_version = 25")
                .execute(&mut *tx)
                .await?;
        }
        if version < 26 {
            sqlx::query("CREATE TABLE standing_approvals(id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, participant TEXT NOT NULL, action_class TEXT NOT NULL, report_back TEXT NOT NULL, granted_at INTEGER NOT NULL DEFAULT(unixepoch()), revoked_at INTEGER)").execute(&mut *tx).await?;
            sqlx::query("CREATE UNIQUE INDEX standing_approval_active_scope ON standing_approvals(participant,action_class) WHERE revoked_at IS NULL").execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 26")
                .execute(&mut *tx)
                .await?;
        }
        if version < 27 {
            sqlx::query("DROP TRIGGER IF EXISTS timeline_deferral")
                .execute(&mut *tx)
                .await?;
            for name in [
                "timeline_decision",
                "timeline_message",
                "timeline_notice",
                "timeline_answer",
                "timeline_dismiss",
                "timeline_correction",
                "timeline_correction_ack",
                "timeline_recipient_insert",
                "timeline_recipient_update",
            ] {
                sqlx::query(&format!("DROP TRIGGER {name}"))
                    .execute(&mut *tx)
                    .await?;
            }
            sqlx::query("ALTER TABLE timeline_records RENAME TO timeline_records_v26")
                .execute(&mut *tx)
                .await?;
            sqlx::query("CREATE TABLE timeline_records (sequence INTEGER PRIMARY KEY, kind TEXT NOT NULL CHECK(kind IN ('decision','message','notice')), record_id INTEGER NOT NULL, recorded_at INTEGER, event_type TEXT NOT NULL CHECK(event_type IN ('created','answered','superseded','dismissed','correction_created','correction_acknowledged','recipient_read','recipient_handled','deferred')), event_ref INTEGER NOT NULL DEFAULT 0, event_actor TEXT NOT NULL DEFAULT '', event_payload TEXT, UNIQUE(kind,record_id,event_type,event_ref,event_actor))").execute(&mut *tx).await?;
            sqlx::query("INSERT INTO timeline_records(sequence,kind,record_id,recorded_at,event_type,event_ref,event_actor,event_payload) SELECT sequence,kind,record_id,recorded_at,event_type,event_ref,event_actor,event_payload FROM timeline_records_v26").execute(&mut *tx).await?;
            sqlx::query("DROP TABLE timeline_records_v26")
                .execute(&mut *tx)
                .await?;
            for (name, table, kind) in [
                ("timeline_decision", "requests", "decision"),
                ("timeline_message", "messages", "message"),
                ("timeline_notice", "completion_notices", "notice"),
            ] {
                sqlx::query(&format!("CREATE TRIGGER {name} AFTER INSERT ON {table} BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type) VALUES ('{kind}',NEW.id,unixepoch(),'created'); END")).execute(&mut *tx).await?;
            }
            sqlx::query("CREATE TRIGGER timeline_answer AFTER UPDATE OF answer ON requests WHEN OLD.answer IS NULL AND NEW.answer IS NOT NULL BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_payload) VALUES ('decision',NEW.id,unixepoch(),CASE WHEN json_extract(NEW.answer,'$.type')='superseded' THEN 'superseded' ELSE 'answered' END,NEW.answer); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_dismiss AFTER UPDATE OF dismissed ON completion_notices WHEN OLD.dismissed=0 AND NEW.dismissed=1 BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type) VALUES ('notice',NEW.id,unixepoch(),'dismissed'); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_correction AFTER INSERT ON decision_corrections BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_ref,event_payload) VALUES ('decision',NEW.decision_id,unixepoch(),'correction_created',NEW.id,json_object('correction_id',NEW.id,'recipient',NEW.recipient,'text',NEW.text)); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_correction_ack AFTER UPDATE OF acknowledged_at ON decision_corrections WHEN OLD.acknowledged_at IS NULL AND NEW.acknowledged_at IS NOT NULL BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_ref,event_payload) VALUES ('decision',NEW.decision_id,unixepoch(),'correction_acknowledged',NEW.id,json_object('correction_id',NEW.id,'recipient',NEW.recipient)); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_recipient_insert AFTER INSERT ON message_recipient_state BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_actor,event_payload) VALUES ('message',NEW.message_id,unixepoch(),CASE WHEN NEW.state=1 THEN 'recipient_read' ELSE 'recipient_handled' END,NEW.participant,json_object('participant',NEW.participant)); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_recipient_update AFTER UPDATE OF state ON message_recipient_state WHEN NEW.state > OLD.state BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_actor,event_payload) VALUES ('message',NEW.message_id,unixepoch(),CASE WHEN NEW.state=1 THEN 'recipient_read' ELSE 'recipient_handled' END,NEW.participant,json_object('participant',NEW.participant)); END").execute(&mut *tx).await?;
            sqlx::query("CREATE TRIGGER timeline_deferral AFTER INSERT ON decision_events WHEN NEW.kind='deferred' BEGIN INSERT INTO timeline_records(kind,record_id,recorded_at,event_type,event_ref,event_payload) VALUES ('decision',NEW.request_id,unixepoch(),'deferred',NEW.id,json_object('event_id',NEW.id,'recipient',NEW.agent)); END").execute(&mut *tx).await?;
            sqlx::query("PRAGMA user_version = 27")
                .execute(&mut *tx)
                .await?;
        }
        if version < 28 {
            sqlx::query("ALTER TABLE message_followups RENAME TO legacy_message_followups")
                .execute(&mut *tx)
                .await?;
            sqlx::query("CREATE TABLE message_followups (message_id INTEGER PRIMARY KEY REFERENCES messages(id), source_kind TEXT NOT NULL CHECK(source_kind IN ('decision','notice','project_report')), source_id INTEGER NOT NULL)")
                .execute(&mut *tx).await?;
            sqlx::query("INSERT INTO message_followups SELECT message_id,source_kind,source_id FROM legacy_message_followups")
                .execute(&mut *tx).await?;
            sqlx::query("DROP TABLE legacy_message_followups")
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "CREATE INDEX message_followups_source ON message_followups(source_kind,source_id)",
            )
            .execute(&mut *tx)
            .await?;
            sqlx::query("PRAGMA user_version = 28")
                .execute(&mut *tx)
                .await?;
        }
        if version < 29 {
            Self::migrate_agent_workflow(&mut tx).await?;
            sqlx::query("PRAGMA user_version = 29")
                .execute(&mut *tx)
                .await?;
        }
        if version < 30 {
            Self::migrate_agent_tracks(&mut tx).await?;
            sqlx::query("PRAGMA user_version = 30")
                .execute(&mut *tx)
                .await?;
        }
        if version < 31 {
            Self::migrate_agent_effects(&mut tx).await?;
            sqlx::query("PRAGMA user_version = 31")
                .execute(&mut *tx)
                .await?;
        }
        if version < 32 {
            sqlx::query(
                "CREATE TABLE IF NOT EXISTS agent_workflow_v2 (
                participant TEXT PRIMARY KEY REFERENCES agent_workflow_streams(participant)
            )",
            )
            .execute(&mut *tx)
            .await?;
            sqlx::query("PRAGMA user_version = 32")
                .execute(&mut *tx)
                .await?;
        }
        Self::add_all_member(&mut tx, "operator").await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn handle(&self, operation: Operation) -> Result<Value> {
        match operation {
            Operation::SubscribeChanges
            | Operation::SubscribeInboxChanges { .. }
            | Operation::ListenerPresence { .. } => Err(AppError::InvalidRequest),
            Operation::ServiceInfo => Err(AppError::InvalidRequest),
            Operation::AgentWorkflowStore => self.agent_workflow_store().await,
            Operation::AgentWorkflow {
                store,
                participant,
                action,
            } => self.agent_workflow(&store, &participant, action).await,
            Operation::PublishCapabilities {
                identity,
                kind,
                name,
                capabilities,
            } => {
                self.publish_capabilities(identity, kind, name, capabilities)
                    .await
            }
            Operation::DiscoverCapabilities {
                capability, offset, ..
            } => self.discover_capabilities(capability, offset).await,
            Operation::SetSourceFeedback {
                identity,
                source,
                unhelpful,
                note,
            } => {
                self.set_source_feedback(identity, source, unhelpful, note)
                    .await
            }
            Operation::SourceAttentionPage { offset } => self.source_attention_page(offset).await,
            Operation::SourceRecordsPage { source, after } => {
                self.source_records_page(source, after).await
            }
            Operation::ReportDeliveryRejection { report } => {
                self.report_delivery_rejection(report).await
            }
            Operation::ActivityTimelinePage {
                kind,
                id,
                offset,
                include_transitions,
                include_corrections,
                include_recipient_states,
                include_deferrals,
            } => {
                self.activity_timeline_page(
                    kind,
                    id,
                    offset,
                    include_transitions,
                    include_corrections,
                    include_recipient_states,
                    include_deferrals,
                )
                .await
            }
            Operation::UnansweredMessagesPage { offset } => {
                self.unanswered_messages_page(offset).await
            }
            Operation::DelegateWork { delegation, .. } => self.delegate_work(delegation).await,
            Operation::RespondDelegation { response, .. } => {
                self.respond_delegation(response).await
            }
            Operation::OperatorSeenState { kind, id } => self.operator_seen_state(kind, id).await,
            Operation::OperatorReviewPage {
                after,
                attention_only,
            } => self.operator_review_page(after, attention_only).await,
            Operation::OperatorRecordSnapshot { kind, id } => {
                self.operator_record_snapshot(kind, id).await
            }
            Operation::MarkOperatorSeen { kind, id, revision } => {
                self.mark_operator_seen(kind, id, revision).await
            }
            Operation::Overview => self.overview().await,
            Operation::GrantStandingApproval {
                identity,
                participant,
                action_class,
                report_back,
            } => {
                self.grant_standing_approval(identity, participant, action_class, report_back)
                    .await
            }
            Operation::RevokeStandingApproval { identity, id } => {
                self.revoke_standing_approval(identity, id).await
            }
            Operation::CheckStandingApproval {
                participant,
                action_class,
            } => {
                self.check_standing_approval(participant, action_class)
                    .await
            }
            Operation::StandingApprovalsPage { offset } => {
                self.standing_approvals_page(offset).await
            }
            Operation::PrimaryObjective => self.primary_objective().await,
            Operation::SetPrimaryObjective {
                project_id,
                expected_revision,
            } => {
                self.set_primary_objective(project_id, expected_revision)
                    .await
            }
            Operation::ResurfacingPolicy => self.resurfacing_policy().await,
            Operation::SetResurfacingPolicy {
                interval_seconds,
                max_importance,
            } => {
                self.set_resurfacing_policy(interval_seconds, max_importance)
                    .await
            }
            Operation::ResurfacingPage { offset } => self.resurfacing_page(offset, None).await,
            Operation::GroupedResurfacingPage {
                offset,
                include_seen,
            } => {
                self.grouped_resurfacing_page(offset, None, include_seen)
                    .await
            }
            Operation::AcknowledgeResurfacing { id, identity } => {
                self.acknowledge_resurfacing(id, identity).await
            }
            Operation::DecisionCount => {
                let count: i64 =
                    sqlx::query_scalar("SELECT COUNT(*) FROM requests WHERE answer IS NULL")
                        .fetch_one(&self.pool)
                        .await?;
                Ok(json!({"count":count}))
            }
            Operation::Submit { request } => self.submit(request).await,
            Operation::SubmitProjectDecision {
                project_id,
                request,
            } => self.submit_decision(request, Some(project_id)).await,
            Operation::SendFollowup {
                identity,
                kind,
                source_id,
                recipient,
                body,
                ..
            } => {
                self.send_followup(
                    identity, kind, source_id, recipient, body, false, false, false,
                )
                .await
            }
            Operation::ProposeDecisionRevision {
                identity,
                decision_id,
                recipient,
                proposal,
                ..
            } => {
                proposal.validate()?;
                let body = format!(
                    "Aviary decision revision proposal v1:\n{}",
                    serde_json::to_string(&proposal)?
                );
                self.send_followup(
                    identity,
                    HistoryKind::Decision,
                    decision_id,
                    recipient,
                    body,
                    false,
                    true,
                    true,
                )
                .await
            }
            Operation::RequestClarification {
                identity,
                decision_id,
                recipient,
                body,
                ..
            } => {
                self.send_followup(
                    identity,
                    HistoryKind::Decision,
                    decision_id,
                    recipient,
                    body,
                    false,
                    true,
                    false,
                )
                .await
            }
            Operation::SupersedeDecision {
                identity,
                decision_id,
                recipient,
                body,
                ..
            } => {
                self.send_followup(
                    identity,
                    HistoryKind::Decision,
                    decision_id,
                    recipient,
                    body,
                    true,
                    false,
                    false,
                )
                .await
            }
            Operation::ReplyProjectReport {
                identity,
                report_id,
                recipient,
                body,
                ..
            } => {
                self.send_linked_followup(
                    identity,
                    "project_report",
                    report_id,
                    recipient,
                    body,
                    false,
                    false,
                    false,
                )
                .await
            }
            Operation::ProjectReportRepliesPage { report_id, offset } => {
                self.project_report_replies_page(report_id, offset).await
            }
            Operation::GetFollowup { id } => self.get_followup(id).await,
            Operation::SendPeerFollowup {
                identity,
                parent_id,
                sender,
                body,
                ..
            } => {
                self.send_peer_followup(identity, parent_id, sender, body)
                    .await
            }
            Operation::PeerExchangePage { id, offset } => self.peer_exchange_page(id, offset).await,
            Operation::CreateProject {
                id,
                description,
                status,
                priority,
            } => {
                self.save_project(id, description, status, priority, true)
                    .await
            }
            Operation::UpdateProject {
                id,
                description,
                status,
                priority,
            } => {
                self.save_project(id, description, status, priority, false)
                    .await
            }
            Operation::UpdateProjectIf {
                id,
                expected,
                replacement,
            } => self.update_project_if(id, expected, replacement).await,
            Operation::ListProjects => self.list_projects().await,
            Operation::ActiveProjectsPage { offset } => {
                self.project_page(offset, false, None, None, false).await
            }
            Operation::CompletedProjectsPage { offset } => {
                self.project_page(offset, true, None, None, false).await
            }
            Operation::SearchProjects {
                query,
                completed,
                offset,
            } => {
                if query.trim().is_empty() || query.chars().count() > 256 {
                    return Err(AppError::InvalidRequest);
                }
                let mut page = self
                    .project_page(offset, completed, Some(&query), None, false)
                    .await?;
                let object = page.as_object_mut().ok_or(AppError::InvalidFrame)?;
                object.insert("query".into(), json!(query));
                object.insert("completed".into(), json!(completed));
                Ok(page)
            }
            Operation::BlockedProjectsPage { query, offset } => {
                if query
                    .as_ref()
                    .is_some_and(|q| q.trim().is_empty() || q.chars().count() > 256)
                {
                    return Err(AppError::InvalidRequest);
                }
                let mut page = self
                    .project_page(offset, false, query.as_deref(), None, true)
                    .await?;
                page.as_object_mut()
                    .ok_or(AppError::InvalidFrame)?
                    .insert("query".into(), json!(query));
                Ok(page)
            }
            Operation::AttentionProjectsPage {
                as_of,
                stale_after,
                query,
                offset,
            } => {
                if as_of < 0
                    || stale_after <= 0
                    || query
                        .as_ref()
                        .is_some_and(|q| q.trim().is_empty() || q.chars().count() > 256)
                {
                    return Err(AppError::InvalidRequest);
                }
                let mut page = self
                    .project_page(
                        offset,
                        false,
                        query.as_deref(),
                        Some((as_of, stale_after)),
                        false,
                    )
                    .await?;
                let object = page.as_object_mut().ok_or(AppError::InvalidFrame)?;
                object.insert("as_of".into(), json!(as_of));
                object.insert("stale_after".into(), json!(stale_after));
                object.insert("query".into(), json!(query));
                Ok(page)
            }
            Operation::ReportProjectWork {
                identity,
                project_id,
                owners,
                update,
                author,
                result,
            } => {
                self.report_project_work(identity, project_id, owners, update, author, result)
                    .await
            }
            Operation::ReportAgentStatus {
                identity,
                agent,
                status,
            } => self.report_agent_status(identity, agent, status).await,
            Operation::ReportIndependentWork {
                identity,
                work_key,
                description,
                owners,
                status,
                update,
                decision_id,
            } => {
                self.report_independent_work(IndependentWorkInput {
                    identity,
                    work_key,
                    description,
                    owners,
                    status,
                    update,
                    decision_id,
                })
                .await
            }
            Operation::IndependentWorkPage { offset } => self.independent_work_page(offset).await,
            Operation::CompletedWorkPage {
                independent: true,
                offset,
            } => {
                self.independent_report_page(offset, true, None, false)
                    .await
            }
            Operation::CompletedWorkPage {
                independent: false,
                offset,
            } => self.shared_report_page(offset, true, None, false).await,
            Operation::AttentionWorkPage {
                independent,
                as_of,
                stale_after,
                offset,
            } => {
                if as_of < 0 || stale_after <= 0 {
                    return Err(AppError::InvalidRequest);
                }
                let filter = Some((as_of, stale_after));
                let mut page = if independent {
                    self.independent_report_page(offset, false, filter, false)
                        .await?
                } else {
                    self.shared_report_page(offset, false, filter, false)
                        .await?
                };
                let object = page.as_object_mut().ok_or(AppError::InvalidFrame)?;
                object.insert("independent".into(), json!(independent));
                object.insert("as_of".into(), json!(as_of));
                object.insert("stale_after".into(), json!(stale_after));
                Ok(page)
            }
            Operation::AttentionWorkStatePage {
                independent,
                offset,
            } => {
                let mut page = if independent {
                    self.independent_report_page(offset, false, None, true)
                        .await?
                } else {
                    self.shared_report_page(offset, false, None, true).await?
                };
                page.as_object_mut()
                    .ok_or(AppError::InvalidFrame)?
                    .insert("independent".into(), json!(independent));
                Ok(page)
            }
            Operation::AgentStatusPage { offset } => self.agent_status_page(offset).await,
            Operation::AssociateDecision { id, project_id } => {
                self.associate_decision(id, project_id).await
            }
            Operation::AssociateDecisionIf {
                id,
                expected_project_id,
                project_id,
            } => {
                self.associate_decision_if(id, expected_project_id, project_id)
                    .await
            }
            Operation::List => self.list(false).await,
            Operation::ListDeferred => self.list(true).await,
            Operation::ListPage {
                deferred,
                offset,
                include_newest,
            } => self.list_page(deferred, offset, include_newest).await,
            Operation::DecisionQueue { offset } => self.decision_queue(offset).await,
            Operation::GroupedDecisionQueue {
                offset,
                include_seen,
            } => self.grouped_decision_queue(offset, include_seen).await,
            Operation::FilteredGroupedDecisionQueue {
                max_importance,
                offset,
                include_seen,
            } => {
                self.filtered_grouped_decision_queue(offset, include_seen, max_importance)
                    .await
            }
            Operation::DecisionGroupPage {
                id,
                offset,
                include_seen,
            } => self.decision_group_page(id, offset, include_seen).await,
            Operation::DeferDecision { id, identity } => self.defer_decision(id, identity).await,
            Operation::SwapDecisions {
                first,
                first_version,
                second,
                second_version,
                identity,
            } => {
                self.swap_decisions(first, first_version, second, second_version, identity)
                    .await
            }
            Operation::DecisionEvents { agent, after } => self.decision_events(agent, after).await,
            Operation::DecisionStatus {
                id,
                after,
                include_supersession,
            } => self.decision_status(id, after, include_supersession).await,
            Operation::NoticesPage {
                include_dismissed,
                offset,
                include_seen,
                include_order,
            } => {
                self.notices_page(include_dismissed, offset, include_seen, include_order)
                    .await
            }
            Operation::SwapNotices {
                first,
                first_version,
                second,
                second_version,
                identity,
            } => {
                self.swap_notices(first, first_version, second, second_version, identity)
                    .await
            }
            Operation::SetImportance { id, importance } => {
                self.set_importance(id, importance).await
            }
            Operation::ClearImportance { id } => self.clear_importance(id).await,
            Operation::SetDeferred { id, deferred } => self.set_deferred(id, deferred).await,
            Operation::Get { id } => self.get(id).await,
            Operation::Answer { id, index } => self.answer(id, index).await,
            Operation::AnswerCustom { id, value } => self.answer_custom(id, value).await,
            Operation::SubmitCorrection {
                identity,
                decision_id,
                text,
            } => self.submit_correction(identity, decision_id, text).await,
            Operation::GetCorrection { id } => self.get_correction(id).await,
            Operation::CorrectionsPage { recipient, after } => {
                self.corrections_page(recipient, after).await
            }
            Operation::DecisionCorrectionsPage {
                decision_id,
                offset,
            } => self.decision_corrections_page(decision_id, offset).await,
            Operation::AcknowledgeCorrection {
                identity,
                id,
                participant,
            } => self.acknowledge_correction(identity, id, participant).await,
            Operation::CreateChannel { channel } => self.create_channel(channel).await,
            Operation::JoinAll { participant } => self.join_all(participant).await,
            Operation::SendMessage { message, .. } => self.send_message(message).await,
            Operation::SubmitWork { work } => self.submit_work(work).await,
            Operation::ReportSharedWork {
                identity,
                id,
                owners,
                status,
                update,
                decision_id,
            } => {
                self.report_shared_work(identity, id, owners, status, update, decision_id)
                    .await
            }
            Operation::SharedWorkReportsPage { offset } => {
                self.shared_work_reports_page(offset).await
            }
            Operation::SetWorkPolicy { policy } => self.set_work_policy(policy).await,
            Operation::GetWorkPolicy => self.get_work_policy().await,
            Operation::RecoverClaim {
                id,
                participant,
                generation,
                identity,
            } => {
                self.recover_claim(id, participant, generation, identity)
                    .await
            }
            Operation::WorkPage { offset } => self.work_page(offset).await,
            Operation::GetWork { id } => self.get_work(id).await,
            Operation::GetWorkSummary { id } => self.get_work_summary(id).await,
            Operation::WorkClaimsPage { id, after } => self.work_claims_page(id, after).await,
            Operation::ClaimWork {
                id,
                participant,
                identity,
            } => self.claim_work(id, participant, identity).await,
            Operation::ReleaseWork {
                id,
                participant,
                generation,
                identity,
            } => {
                self.release_work(id, participant, generation, identity, false)
                    .await
            }
            Operation::RecoverWork { id, identity } => self.recover_work(id, identity).await,
            Operation::ResolveWork {
                id,
                participant,
                generation,
                identity,
                result,
            } => {
                self.resolve_work(id, participant, generation, identity, result)
                    .await
            }
            Operation::Inbox { participant } => self.inbox(participant).await,
            Operation::SetMessageState {
                id,
                participant,
                state,
            } => self.set_message_state(id, participant, state).await,
            Operation::HandleMessage {
                identity,
                id,
                participant,
                reply,
                ..
            } => self.handle_message(identity, id, participant, reply).await,
            Operation::MessageState { id, participant } => {
                self.message_state(id, participant).await
            }
            Operation::MessageReceiptsPage { id, offset } => {
                self.message_receipts_page(id, offset).await
            }
            Operation::PendingInboxPage {
                participant,
                offset,
                include_seen,
            } => {
                self.pending_inbox_page(participant, offset, include_seen)
                    .await
            }
            Operation::InboxNext { participant, after } => {
                self.inbox_next(participant, after).await
            }
            Operation::InboxPage {
                participant,
                offset,
                include_seen,
                include_state,
            } => {
                self.inbox_page(participant, offset, include_seen, include_state)
                    .await
            }
            Operation::SearchMessages { query, after } => self.search_messages(query, after).await,
            Operation::SearchRecords { query, after } => self.search_records(query, after).await,
            Operation::ReplyMessage { reply, .. } => self.reply_message(reply).await,
            Operation::GetMessageResponse { id } => self.get_message_response(id).await,
            Operation::SubmitNotice { notice } => self.recover_legacy_notice(notice).await,
            Operation::DeliveryFailuresPage { offset } => self.delivery_failures_page(offset).await,
            Operation::ListNotices { include_dismissed } => {
                self.list_notices(include_dismissed).await
            }
            Operation::DismissNotice { id } => self.dismiss_notice(id).await,
            Operation::History { kind, id } => self.history(kind, id).await,
            Operation::HistoryPage {
                kind,
                id,
                section,
                offset,
                root_first,
            } => {
                self.history_page(kind, id, section, offset, root_first)
                    .await
            }
        }
    }

    async fn report_agent_status(
        &self,
        identity: String,
        agent: String,
        status: String,
    ) -> Result<Value> {
        if identity.trim().is_empty()
            || agent.trim().is_empty()
            || status.trim().is_empty()
            || identity.len() > 256
            || agent.len() > 256
            || status.len() > 4096
        {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(
            &json!({"identity": identity, "agent": agent, "status": status}),
        )?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys (identity, kind, payload) VALUES (?, 'agent_status', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        let id = if inserted {
            let id = sqlx::query(
                "INSERT INTO agent_status_reports(identity,agent,status) VALUES (?,?,?)",
            )
            .bind(&identity)
            .bind(&agent)
            .bind(&status)
            .execute(&mut *tx)
            .await?
            .last_insert_rowid();
            sqlx::query("UPDATE submission_keys SET record_id = ? WHERE identity = ?")
                .bind(id)
                .bind(&identity)
                .execute(&mut *tx)
                .await?;
            id
        } else {
            Self::retry_id(&mut tx, &identity, "agent_status", &payload).await?
        };
        let reported_at: i64 =
            sqlx::query_scalar("SELECT reported_at FROM agent_status_reports WHERE id = ?")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        tx.commit().await?;
        Ok(json!({"id":id,"agent":agent,"status":status,"reported_at":reported_at}))
    }

    async fn agent_status_page(&self, offset: usize) -> Result<Value> {
        let sql_offset = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let rows: Vec<(String, Option<String>, Option<i64>)> = sqlx::query_as(
            "WITH known(agent) AS (SELECT value FROM channels, json_each(channels.members) WHERE value != 'operator' UNION SELECT json_extract(payload, '$.agent') FROM requests UNION SELECT json_extract(payload, '$.agent') FROM completion_notices UNION SELECT agent FROM agent_status_reports UNION SELECT name FROM capability_reports WHERE kind='participant' UNION SELECT claimant FROM shared_work WHERE claimant IS NOT NULL UNION SELECT participant FROM work_claims UNION SELECT json_extract(payload, '$.participant') FROM shared_work_actions WHERE kind='claim' UNION SELECT value FROM project_work_reports, json_each(project_work_reports.owners) UNION SELECT value FROM shared_work_reports, json_each(shared_work_reports.owners) UNION SELECT value FROM independent_work_reports, json_each(independent_work_reports.owners)) SELECT known.agent, r.status, r.reported_at FROM known LEFT JOIN agent_status_reports r ON r.id = (SELECT id FROM agent_status_reports WHERE agent=known.agent ORDER BY id DESC LIMIT 1) WHERE known.agent IS NOT NULL AND known.agent != '' ORDER BY known.agent LIMIT 101 OFFSET ?")
            .bind(sql_offset).fetch_all(&self.pool).await?;
        let mut page = PageBuilder::new(offset);
        let mut more = false;
        for (index, (agent, status, reported_at)) in rows.into_iter().enumerate() {
            if index == 100
                || !page.push(json!({"agent":agent,"status":status,"reported_at":reported_at}))?
            {
                more = true;
                break;
            }
        }
        Ok(page.finish("agents", more))
    }

    async fn report_independent_work(&self, input: IndependentWorkInput) -> Result<Value> {
        let IndependentWorkInput {
            identity,
            work_key,
            description,
            owners,
            status,
            update,
            decision_id,
        } = input;
        if identity.trim().is_empty()
            || identity.len() > 256
            || work_key.trim().is_empty()
            || work_key.len() > 128
            || description.trim().is_empty()
            || description.len() > 4096
            || update.trim().is_empty()
            || update.len() > 4096
            || status
                .as_deref()
                .is_some_and(|value| !matches!(value, "in_progress" | "blocked" | "completed"))
            || decision_id.is_some_and(|id| id <= 0)
            || owners.as_ref().is_some_and(|owners| {
                owners.is_empty()
                    || owners.len() > 64
                    || owners
                        .iter()
                        .any(|owner| owner.trim().is_empty() || owner.len() > 256)
                    || owners
                        .iter()
                        .collect::<std::collections::HashSet<_>>()
                        .len()
                        != owners.len()
            })
        {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(
            &json!({"identity":identity,"work_key":work_key,"description":description,"owners":owners,"status":status,"update":update,"decision_id":decision_id}),
        )?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity,kind,payload) VALUES (?, 'independent_work_report', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        let id = if inserted {
            if let Some(decision) = decision_id {
                let exists: bool =
                    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM requests WHERE id=?)")
                        .bind(decision)
                        .fetch_one(&mut *tx)
                        .await?;
                if !exists {
                    return Err(AppError::RequestNotFound);
                }
            }
            let owners_json = owners.as_ref().map(serde_json::to_string).transpose()?;
            let id = sqlx::query("INSERT INTO independent_work_reports(identity,work_key,description,owners,status,update_text,decision_id) VALUES (?,?,?,?,?,?,?)")
                .bind(&identity).bind(&work_key).bind(&description).bind(owners_json).bind(&status).bind(&update).bind(decision_id).execute(&mut *tx).await?.last_insert_rowid();
            sqlx::query("UPDATE submission_keys SET record_id=? WHERE identity=?")
                .bind(id)
                .bind(&identity)
                .execute(&mut *tx)
                .await?;
            id
        } else {
            Self::retry_id(&mut tx, &identity, "independent_work_report", &payload).await?
        };
        let reported_at: i64 =
            sqlx::query_scalar("SELECT reported_at FROM independent_work_reports WHERE id=?")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        tx.commit().await?;
        Ok(
            json!({"id":id,"work_key":work_key,"description":description,"owners":owners,"status":status,"update":update,"decision_id":decision_id,"reported_at":reported_at}),
        )
    }

    async fn independent_work_page(&self, offset: usize) -> Result<Value> {
        self.independent_report_page(offset, false, None, false)
            .await
    }

    async fn independent_report_page(
        &self,
        offset: usize,
        completed: bool,
        attention: Option<(i64, i64)>,
        state_attention: bool,
    ) -> Result<Value> {
        let as_of = attention.map(|(now, _)| now);
        let cutoff = attention.map(|(now, threshold)| now.saturating_sub(threshold));
        let sql_offset = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let mut rows = sqlx::query_as::<_, (String,String,Option<String>,Option<String>,String,i64,Option<i64>)>("SELECT r.work_key,r.description,r.owners,r.status,r.update_text,r.reported_at,CASE WHEN d.answer IS NULL THEN d.id ELSE NULL END FROM independent_work_reports r LEFT JOIN requests d ON d.id=r.decision_id WHERE r.id=(SELECT id FROM independent_work_reports WHERE work_key=r.work_key ORDER BY id DESC LIMIT 1) AND COALESCE(r.status='completed',0)=? AND (? IS NULL OR r.reported_at IS NULL OR r.reported_at > ? OR r.reported_at <= ?) AND (? = 0 OR r.status IS NULL OR r.status='blocked') ORDER BY r.work_key LIMIT 101 OFFSET ?").bind(completed).bind(as_of).bind(as_of).bind(cutoff).bind(state_attention).bind(sql_offset).fetch(&self.pool);
        let mut page = PageBuilder::new(offset);
        let mut count = 0;
        while let Some((work_key, description, owners, status, update, reported_at, decision_id)) =
            rows.try_next().await?
        {
            let owners: Option<Vec<String>> = owners
                .map(|value| serde_json::from_str(&value))
                .transpose()?;
            if count == 100 || !page.push(json!({"work_key":work_key,"description":description,"owners":owners,"status":status,"update":update,"reported_at":reported_at,"pending_decision":decision_id}))? { return Ok(page.finish("items", true)); }
            count += 1;
        }
        Ok(page.finish("items", false))
    }

    async fn report_project_work(
        &self,
        identity: String,
        project_id: String,
        owners: Vec<String>,
        update: String,
        author: Option<String>,
        result: Option<String>,
    ) -> Result<Value> {
        if identity.trim().is_empty()
            || identity.len() > 256
            || project_id.trim().is_empty()
            || project_id.len() > 128
            || author
                .as_ref()
                .is_some_and(|value| value.trim().is_empty() || value.len() > 256)
            || result
                .as_ref()
                .is_some_and(|value| value.trim().is_empty() || value.len() > 4096)
            || update.trim().is_empty()
            || update.len() > 4096
            || owners.is_empty()
            || owners.len() > 64
            || owners
                .iter()
                .any(|owner| owner.trim().is_empty() || owner.len() > 256)
            || owners
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
                != owners.len()
        {
            return Err(AppError::InvalidRequest);
        }
        // Preserve the canonical payload of reports accepted by older services.
        let mut fields =
            json!({"identity":identity,"project_id":project_id,"owners":owners,"update":update});
        let fields = fields.as_object_mut().expect("report payload is an object");
        if let Some(author) = &author {
            fields.insert("author".into(), json!(author));
        }
        if let Some(result) = &result {
            fields.insert("result".into(), json!(result));
        }
        let payload = serde_json::to_string(&fields)?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys (identity, kind, payload) VALUES (?, 'project_work', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        let id = if inserted {
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?)")
                    .bind(&project_id)
                    .fetch_one(&mut *tx)
                    .await?;
            if !exists {
                return Err(AppError::RequestNotFound);
            }
            let id = sqlx::query("INSERT INTO project_work_reports(identity,project_id,owners,update_text) VALUES (?,?,?,?)")
                .bind(&identity).bind(&project_id).bind(serde_json::to_string(&owners)?).bind(&update)
                .execute(&mut *tx).await?.last_insert_rowid();
            sqlx::query("UPDATE submission_keys SET record_id = ? WHERE identity = ?")
                .bind(id)
                .bind(&identity)
                .execute(&mut *tx)
                .await?;
            id
        } else {
            Self::retry_id(&mut tx, &identity, "project_work", &payload).await?
        };
        let reported_at: i64 =
            sqlx::query_scalar("SELECT reported_at FROM project_work_reports WHERE id = ?")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        tx.commit().await?;
        fields.insert("id".into(), json!(id));
        fields.insert("reported_at".into(), json!(reported_at));
        fields.remove("identity");
        Ok(Value::Object(std::mem::take(fields)))
    }

    async fn save_project(
        &self,
        id: String,
        description: String,
        status: String,
        priority: u8,
        create: bool,
    ) -> Result<Value> {
        if id.trim().is_empty()
            || id.len() > 128
            || priority > 5
            || !matches!(status.as_str(), "in_progress" | "blocked" | "completed")
        {
            return Err(AppError::InvalidRequest);
        }
        let query = if create {
            "INSERT INTO projects(id,description,status,priority) VALUES(?,?,?,?)"
        } else {
            "UPDATE projects SET description=?,status=?,priority=?,updated_at=unixepoch() WHERE id=?"
        };
        let mut tx = self.pool.begin().await?;
        let result = if create {
            sqlx::query(query)
                .bind(&id)
                .bind(&description)
                .bind(&status)
                .bind(priority)
                .execute(&mut *tx)
                .await?
        } else {
            sqlx::query(query)
                .bind(&description)
                .bind(&status)
                .bind(priority)
                .bind(&id)
                .execute(&mut *tx)
                .await?
        };
        if !create && result.rows_affected() == 0 {
            return Err(AppError::RequestNotFound);
        }
        sqlx::query("UPDATE decision_queue_positions SET version=version+1 WHERE request_id IN (SELECT request_id FROM decision_projects WHERE project_id=?)")
            .bind(&id).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(json!({"id":id,"description":description,"status":status,"priority":priority}))
    }

    async fn update_project_if(
        &self,
        id: String,
        expected: crate::protocol::ProjectFields,
        replacement: crate::protocol::ProjectFields,
    ) -> Result<Value> {
        if id.trim().is_empty() || id.len() > 128 {
            return Err(AppError::InvalidRequest);
        }
        expected.validate()?;
        replacement.validate()?;
        if expected == replacement {
            return Err(AppError::InvalidRequest);
        }
        let mut tx = self.pool.begin().await?;
        let changed = sqlx::query("UPDATE projects SET description=?,status=?,priority=?,updated_at=unixepoch() WHERE id=? AND description=? AND status=? AND priority=?")
            .bind(&replacement.description).bind(&replacement.status).bind(replacement.priority)
            .bind(&id).bind(&expected.description).bind(&expected.status).bind(expected.priority)
            .execute(&mut *tx).await?.rows_affected();
        if changed == 0 {
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM projects WHERE id=?)")
                    .bind(&id)
                    .fetch_one(&mut *tx)
                    .await?;
            return Err(if exists {
                AppError::StaleProject
            } else {
                AppError::RequestNotFound
            });
        }
        sqlx::query("UPDATE decision_queue_positions SET version=version+1 WHERE request_id IN (SELECT request_id FROM decision_projects WHERE project_id=?)")
            .bind(&id).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(
            json!({"id":id,"description":replacement.description,"status":replacement.status,"priority":replacement.priority,"compared":true}),
        )
    }

    async fn list_projects(&self) -> Result<Value> {
        let rows: Vec<(String,String,String,i64,i64,i64,Option<String>,Option<String>,Option<i64>,Option<i64>)> = sqlx::query_as("SELECT p.id,p.description,p.status,p.priority,(SELECT COUNT(*) FROM decision_projects WHERE project_id=p.id),p.updated_at,w.owners,w.update_text,w.reported_at,(SELECT MIN(dp.request_id) FROM decision_projects dp JOIN requests r ON r.id=dp.request_id WHERE dp.project_id=p.id AND r.answer IS NULL) FROM projects p LEFT JOIN project_work_reports w ON w.id=(SELECT id FROM project_work_reports WHERE project_id=p.id ORDER BY id DESC LIMIT 1) ORDER BY CASE p.status WHEN 'blocked' THEN 0 WHEN 'in_progress' THEN 1 ELSE 2 END,p.priority DESC,p.id")
            .fetch_all(&self.pool).await?;
        let projects: Vec<Value> = rows.into_iter().map(|(id,description,status,priority,decision_count,updated_at,owners,update,reported_at,pending_decision)| -> Result<Value> {
            let owners = owners.map(|value| serde_json::from_str::<Vec<String>>(&value)).transpose()?;
            Ok(json!({"id":id,"description":description,"status":status,"priority":priority,"decision_count":decision_count,"updated_at":updated_at,"owners":owners,"latest_update":update,"reported_at":reported_at,"pending_decision":pending_decision}))
        }).collect::<Result<_>>()?;
        Ok(json!({"projects":projects}))
    }

    async fn project_page(
        &self,
        offset: usize,
        completed: bool,
        query: Option<&str>,
        attention: Option<(i64, i64)>,
        blocked_only: bool,
    ) -> Result<Value> {
        let as_of = attention.map(|(now, _)| now);
        let cutoff = attention.map(|(now, threshold)| now.saturating_sub(threshold));
        let sql_offset = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let mut rows = sqlx::query_as::<_, (String, String, String, i64, i64, i64, Option<String>, Option<String>, Option<i64>, Option<i64>, Option<String>, Option<String>, Option<i64>, Option<i64>)>(
            "SELECT p.id,p.description,p.status,p.priority,
                (SELECT COUNT(*) FROM decision_projects WHERE project_id=p.id),
                p.updated_at,w.owners,w.update_text,w.reported_at,
                (SELECT r.id FROM decision_projects dp JOIN requests r ON r.id=dp.request_id
                 JOIN decision_queue_positions q ON q.request_id=r.id
                 JOIN projects linked ON linked.id=dp.project_id
                 LEFT JOIN request_attention a ON a.request_id=r.id
                 WHERE dp.project_id=p.id AND r.answer IS NULL
                 ORDER BY COALESCE(a.importance,min(5,linked.priority + CASE WHEN linked.id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END)) DESC,
                          q.position,r.id LIMIT 1),
                final.payload, latest.payload, final_report.id, w.id
             FROM projects p
             LEFT JOIN project_work_reports w ON w.id=(SELECT id FROM project_work_reports WHERE project_id=p.id ORDER BY id DESC LIMIT 1)
             LEFT JOIN submission_keys latest ON latest.identity=w.identity
             LEFT JOIN project_work_reports final_report ON final_report.id=(
                 SELECT r.id FROM project_work_reports r JOIN submission_keys sk ON sk.identity=r.identity
                 WHERE r.project_id=p.id AND json_type(sk.payload,'$.result')='text' ORDER BY r.id DESC LIMIT 1)
             LEFT JOIN submission_keys final ON final.identity=final_report.identity
             WHERE (p.status='completed') = ? AND (? IS NULL OR instr(lower(p.id),lower(?)) > 0 OR instr(lower(p.description),lower(?)) > 0)
               AND (? IS NULL OR w.reported_at IS NULL OR w.reported_at > ? OR w.reported_at <= ?)
               AND (? = 0 OR p.status='blocked')
             ORDER BY p.priority DESC,p.id LIMIT 101 OFFSET ?"
        ).bind(completed).bind(query).bind(query).bind(query).bind(as_of).bind(as_of).bind(cutoff).bind(blocked_only).bind(sql_offset).fetch(&self.pool);
        let mut page = PageBuilder::new(offset);
        let mut count = 0;
        while let Some((
            id,
            description,
            status,
            priority,
            decision_count,
            updated_at,
            owners,
            update,
            reported_at,
            pending_decision,
            final_report,
            latest_report,
            final_report_id,
            latest_report_id,
        )) = rows.try_next().await?
        {
            let owners = owners
                .map(|value| serde_json::from_str::<Vec<String>>(&value))
                .transpose()?;
            let final_report: Option<Value> = final_report
                .as_deref()
                .map(serde_json::from_str)
                .transpose()?;
            let latest_report: Option<Value> = latest_report
                .as_deref()
                .map(serde_json::from_str)
                .transpose()?;
            if count == 100 || !page.push(json!({"id":id,"description":description,"status":status,"priority":priority,"decision_count":decision_count,"updated_at":updated_at,"owners":owners,"latest_update":update,"reported_at":reported_at,"pending_decision":pending_decision,
                "latest_report_id": latest_report_id,
                "final_report_id": final_report_id,
                "report_author": latest_report.as_ref().and_then(|report| report.get("author")),
                "final_result": final_report.as_ref().and_then(|report| report.get("result")),
                "result_author": final_report.as_ref().and_then(|report| report.get("author"))}))? {
                return Ok(page.finish("projects", true));
            }
            count += 1;
        }
        Ok(page.finish("projects", false))
    }

    async fn associate_decision(&self, id: i64, project_id: Option<String>) -> Result<Value> {
        if id <= 0 {
            return Err(AppError::InvalidRequest);
        }
        let mut tx = self.pool.begin().await?;
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM requests WHERE id=?)")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        if !exists {
            return Err(AppError::RequestNotFound);
        }
        if let Some(ref project) = project_id {
            let project_exists: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM projects WHERE id=?)")
                    .bind(project)
                    .fetch_one(&mut *tx)
                    .await?;
            if !project_exists {
                return Err(AppError::RequestNotFound);
            }
            sqlx::query("INSERT INTO decision_projects(request_id,project_id) VALUES(?,?) ON CONFLICT(request_id) DO UPDATE SET project_id=excluded.project_id").bind(id).bind(project).execute(&mut *tx).await?;
        } else {
            sqlx::query("DELETE FROM decision_projects WHERE request_id=?")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("UPDATE decision_queue_positions SET version=version+1 WHERE request_id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(json!({"id":id,"project_id":project_id}))
    }

    async fn associate_decision_if(
        &self,
        id: i64,
        expected_project_id: Option<String>,
        project_id: Option<String>,
    ) -> Result<Value> {
        if id <= 0
            || expected_project_id == project_id
            || expected_project_id
                .as_ref()
                .is_some_and(|value| value.trim().is_empty() || value.len() > 128)
            || project_id
                .as_ref()
                .is_some_and(|value| value.trim().is_empty() || value.len() > 128)
        {
            return Err(AppError::InvalidRequest);
        }
        let mut tx = self.pool.begin().await?;
        // Acquire the write lock and compare the association in the same statement.
        // This also serializes concurrent legacy association writers.
        let matched = sqlx::query("UPDATE requests SET id=id WHERE id=? AND (SELECT project_id FROM decision_projects WHERE request_id=?) IS ?")
            .bind(id).bind(id).bind(&expected_project_id).execute(&mut *tx).await?.rows_affected();
        if matched == 0 {
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM requests WHERE id=?)")
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
            return Err(if exists {
                AppError::StaleAssociation
            } else {
                AppError::RequestNotFound
            });
        }
        if let Some(ref project) = project_id {
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM projects WHERE id=?)")
                    .bind(project)
                    .fetch_one(&mut *tx)
                    .await?;
            if !exists {
                return Err(AppError::RequestNotFound);
            }
            sqlx::query("INSERT INTO decision_projects(request_id,project_id) VALUES(?,?) ON CONFLICT(request_id) DO UPDATE SET project_id=excluded.project_id")
                .bind(id).bind(project).execute(&mut *tx).await?;
        } else {
            sqlx::query("DELETE FROM decision_projects WHERE request_id=?")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("UPDATE decision_queue_positions SET version=version+1 WHERE request_id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(json!({"id":id,"project_id":project_id,"compared":true}))
    }

    async fn overview(&self) -> Result<Value> {
        // One statement makes all three counts part of the same SQLite snapshot.
        let (decisions, messages, notices): (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM requests WHERE answer IS NULL), \
             (SELECT COUNT(*) FROM message_recipients WHERE participant = 'operator'), \
             (SELECT COUNT(*) FROM completion_notices WHERE dismissed = 0)",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(json!({"decisions": decisions, "messages": messages, "notices": notices}))
    }

    async fn submit(&self, request: DecisionRequest) -> Result<Value> {
        self.submit_decision(request, None).await
    }

    async fn submit_decision(
        &self,
        request: DecisionRequest,
        project_id: Option<String>,
    ) -> Result<Value> {
        request.validate()?;
        if project_id
            .as_ref()
            .is_some_and(|id| id.trim().is_empty() || id.len() > 128)
        {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(&request)?;
        let submission_payload = match &project_id {
            Some(project_id) => {
                serde_json::to_string(&json!({"project_id":project_id,"request":request}))?
            }
            None => payload.clone(),
        };

        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys (identity, kind, payload) VALUES (?, 'decision', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&request.identity).bind(&submission_payload).execute(&mut *tx).await?.rows_affected() == 1;
        let id = if inserted {
            let result = sqlx::query(
                "INSERT INTO requests (identity, payload, received_at) VALUES (?, ?, unixepoch())",
            )
            .bind(&request.identity)
            .bind(&payload)
            .execute(&mut *tx)
            .await?;
            let id = result.last_insert_rowid();
            if let Some(project_id) = project_id.as_deref() {
                let assigned = sqlx::query("INSERT INTO decision_projects(request_id,project_id) SELECT ?,id FROM projects WHERE id=?")
                    .bind(id).bind(project_id).execute(&mut *tx).await?;
                if assigned.rows_affected() == 0 {
                    return Err(AppError::RequestNotFound);
                }
            }
            Self::enqueue_decision(&mut tx, id).await?;
            sqlx::query("UPDATE submission_keys SET record_id = ? WHERE identity = ?")
                .bind(id)
                .bind(&request.identity)
                .execute(&mut *tx)
                .await?;
            id
        } else {
            Self::retry_id(&mut tx, &request.identity, "decision", &submission_payload).await?
        };
        tx.commit().await?;
        Ok(json!({"id": id}))
    }

    async fn retry_id(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        identity: &str,
        kind: &str,
        payload: &str,
    ) -> Result<i64> {
        let (existing_kind, existing_payload, id): (String, String, Option<i64>) = sqlx::query_as(
            "SELECT kind, payload, record_id FROM submission_keys WHERE identity = ?",
        )
        .bind(identity)
        .fetch_one(&mut **tx)
        .await?;
        if existing_kind != kind || existing_payload != payload {
            return Err(AppError::IdentityConflict);
        }
        id.ok_or(AppError::IdentityConflict)
    }

    async fn report_delivery_rejection(&self, report: DeliveryRejectionReport) -> Result<Value> {
        report.validate()?;
        // JSON string quoting preserves each supplied field unambiguously and keeps controls safe.
        let result = format!(
            "Recipient: {}\nSubmission identity: {}\nContext: {}\nReported rejection: {}",
            serde_json::to_string(&report.recipient)?,
            serde_json::to_string(&report.submission_identity)?,
            serde_json::to_string(&report.context)?,
            serde_json::to_string(&report.reason)?,
        );
        self.submit_notice(CompletionNotice {
            identity: report.identity,
            agent: report.sender,
            work: "Reported delivery rejection".into(),
            result,
            priority: None,
            activity: None,
        })
        .await
    }

    #[cfg(test)]
    pub(crate) async fn seed_legacy_notice(&self, fields: Value) -> Result<Value> {
        self.submit_notice(serde_json::from_value(fields)?).await
    }

    async fn recover_legacy_notice(&self, notice: CompletionNotice) -> Result<Value> {
        let mut tx = self.pool.begin().await?;
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM submission_keys WHERE identity=?)")
                .bind(&notice.identity)
                .fetch_one(&mut *tx)
                .await?;
        if !exists {
            return Err(AppError::NoticesRetired);
        }
        let payload = serde_json::to_string(&notice)?;
        let id = Self::retry_id(&mut tx, &notice.identity, "notice", &payload).await?;
        tx.commit().await?;
        Ok(json!({"id":id}))
    }

    async fn delivery_failures_page(&self, offset: usize) -> Result<Value> {
        let sql_offset = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let mut rows = sqlx::query_as::<_, (i64, String, bool, Option<i64>)>(
            "SELECT id,payload,dismissed,received_at FROM completion_notices
             WHERE json_extract(payload,'$.work')='Reported delivery rejection'
             AND json_extract(payload,'$.result') LIKE 'Recipient: %'
             ORDER BY id DESC LIMIT 101 OFFSET ?",
        )
        .bind(sql_offset)
        .fetch(&self.pool);
        let mut page = PageBuilder::new(offset);
        let mut count = 0;
        while let Some((id, payload, dismissed, received_at)) = rows.try_next().await? {
            if count == 100 || !page.push(json!({"id":id,"notice":serde_json::from_str::<CompletionNotice>(&payload)?,"dismissed":dismissed,"received_at":received_at}))? {
                return Ok(page.finish("notices", true));
            }
            count += 1;
        }
        Ok(page.finish("notices", false))
    }

    async fn submit_notice(&self, notice: CompletionNotice) -> Result<Value> {
        if notice.identity.is_empty()
            || notice.agent.is_empty()
            || notice.work.is_empty()
            || notice.result.is_empty()
            || notice.priority.is_some_and(|priority| priority > 5)
        {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(&notice)?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys (identity, kind, payload) VALUES (?, 'notice', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&notice.identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        let id = if inserted {
            let id =
                sqlx::query("INSERT INTO completion_notices (identity, payload, received_at) VALUES (?, ?, unixepoch())")
                    .bind(&notice.identity)
                    .bind(&payload)
                    .execute(&mut *tx)
                    .await?
                    .last_insert_rowid();
            sqlx::query("UPDATE submission_keys SET record_id = ? WHERE identity = ?")
                .bind(id)
                .bind(&notice.identity)
                .execute(&mut *tx)
                .await?;
            id
        } else {
            Self::retry_id(&mut tx, &notice.identity, "notice", &payload).await?
        };
        tx.commit().await?;
        Ok(json!({"id": id}))
    }

    async fn ensure_notice_order(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        include_dismissed: bool,
    ) -> Result<()> {
        let missing: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM completion_notices n LEFT JOIN notice_order o ON o.notice_id=n.id WHERE (? OR n.dismissed=0) AND o.notice_id IS NULL)")
            .bind(include_dismissed).fetch_one(&mut **tx).await?;
        if missing {
            return Err(AppError::NoticeOrderIncomplete);
        }
        Ok(())
    }

    async fn list_notices(&self, include_dismissed: bool) -> Result<Value> {
        let mut tx = self.pool.begin().await?;
        Self::ensure_notice_order(&mut tx, include_dismissed).await?;
        let rows: Vec<(i64, String, bool, Option<i64>)> = sqlx::query_as("SELECT n.id, n.payload, n.dismissed, n.received_at FROM completion_notices n JOIN notice_order o ON o.notice_id=n.id WHERE ? OR n.dismissed = 0 ORDER BY json_extract(n.payload, '$.priority') DESC, o.position, n.id")
            .bind(include_dismissed).fetch_all(&mut *tx).await?;
        let notices = rows.into_iter().map(|(id, payload, dismissed, received_at)| -> Result<Value> { Ok(json!({"id":id, "notice":serde_json::from_str::<CompletionNotice>(&payload)?, "dismissed":dismissed, "received_at":received_at})) }).collect::<Result<Vec<_>>>()?;
        tx.commit().await?;
        Ok(json!({"notices":notices}))
    }

    async fn dismiss_notice(&self, id: i64) -> Result<Value> {
        let result = sqlx::query("UPDATE completion_notices SET dismissed = 1 WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        if result.rows_affected() == 0 {
            return Err(AppError::RequestNotFound);
        }
        Ok(json!({"id":id, "dismissed":true}))
    }

    async fn action_retry(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        identity: &str,
        kind: &str,
        payload: &str,
    ) -> Result<Option<Value>> {
        let reserved: Option<(String, String)> =
            sqlx::query_as("SELECT kind,payload FROM submission_keys WHERE identity=?")
                .bind(identity)
                .fetch_optional(&mut **tx)
                .await?;
        if let Some((reserved_kind, reserved_payload)) = reserved {
            if reserved_kind != format!("work_{kind}") || reserved_payload != payload {
                return Err(AppError::IdentityConflict);
            }
        }
        let old: Option<(String, String, String)> = sqlx::query_as(
            "SELECT kind, payload, result FROM shared_work_actions WHERE identity = ?",
        )
        .bind(identity)
        .fetch_optional(&mut **tx)
        .await?;
        match old {
            Some((k, p, r)) if k == kind && p == payload => Ok(Some(serde_json::from_str(&r)?)),
            Some(_) => Err(AppError::IdentityConflict),
            None => Ok(None),
        }
    }

    async fn reserve_work_action(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        identity: &str,
        kind: &str,
        payload: &str,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO submission_keys(identity,kind,payload,record_id) VALUES (?, ?, ?, NULL)",
        )
        .bind(identity)
        .bind(format!("work_{kind}"))
        .bind(payload)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    async fn submit_work(&self, work: crate::protocol::SharedWork) -> Result<Value> {
        if work.identity.is_empty() || work.body.is_empty() || work.activity.as_deref() == Some("")
        {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(&work)?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity,kind,payload) VALUES (?,'shared_work',?) ON CONFLICT(identity) DO NOTHING").bind(&work.identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        if !inserted {
            let id = Self::retry_id(&mut tx, &work.identity, "shared_work", &payload).await?;
            tx.commit().await?;
            return Ok(json!({"id":id}));
        }
        let id = sqlx::query("INSERT INTO shared_work(identity,payload) VALUES (?,?)")
            .bind(&work.identity)
            .bind(&payload)
            .execute(&mut *tx)
            .await?
            .last_insert_rowid();
        sqlx::query("INSERT INTO work_item_policy(work_id,policy) SELECT ?,policy FROM work_settings WHERE singleton=1")
            .bind(id).execute(&mut *tx).await?;
        sqlx::query("UPDATE submission_keys SET record_id=? WHERE identity=?")
            .bind(id)
            .bind(&work.identity)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(json!({"id":id}))
    }

    async fn report_shared_work(
        &self,
        identity: String,
        id: i64,
        owners: Vec<String>,
        status: String,
        update: String,
        decision_id: Option<i64>,
    ) -> Result<Value> {
        if identity.trim().is_empty()
            || identity.len() > 256
            || id <= 0
            || !matches!(status.as_str(), "in_progress" | "blocked")
            || update.trim().is_empty()
            || update.len() > 4096
            || owners.is_empty()
            || owners.len() > 64
            || owners
                .iter()
                .any(|owner| owner.trim().is_empty() || owner.len() > 256)
            || owners
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
                != owners.len()
            || decision_id.is_some_and(|decision| decision <= 0)
        {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(
            &json!({"identity":identity,"work_id":id,"owners":owners,"status":status,"update":update,"decision_id":decision_id}),
        )?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity,kind,payload) VALUES (?, 'shared_work_report', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        let report_id = if inserted {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM shared_work WHERE id=? AND status!='resolved')",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            if !exists {
                return Err(AppError::RequestNotFound);
            }
            if let Some(decision) = decision_id {
                let exists: bool =
                    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM requests WHERE id=?)")
                        .bind(decision)
                        .fetch_one(&mut *tx)
                        .await?;
                if !exists {
                    return Err(AppError::RequestNotFound);
                }
            }
            let report = sqlx::query("INSERT INTO shared_work_reports(identity,work_id,owners,status,update_text,decision_id) VALUES (?,?,?,?,?,?)")
                .bind(&identity).bind(id).bind(serde_json::to_string(&owners)?).bind(&status).bind(&update).bind(decision_id).execute(&mut *tx).await?.last_insert_rowid();
            sqlx::query("UPDATE submission_keys SET record_id=? WHERE identity=?")
                .bind(report)
                .bind(&identity)
                .execute(&mut *tx)
                .await?;
            report
        } else {
            Self::retry_id(&mut tx, &identity, "shared_work_report", &payload).await?
        };
        let reported_at: i64 =
            sqlx::query_scalar("SELECT reported_at FROM shared_work_reports WHERE id=?")
                .bind(report_id)
                .fetch_one(&mut *tx)
                .await?;
        tx.commit().await?;
        Ok(
            json!({"id":report_id,"work_id":id,"owners":owners,"status":status,"update":update,"decision_id":decision_id,"reported_at":reported_at}),
        )
    }

    async fn shared_work_reports_page(&self, offset: usize) -> Result<Value> {
        self.shared_report_page(offset, false, None, false).await
    }

    async fn shared_report_page(
        &self,
        offset: usize,
        completed: bool,
        attention: Option<(i64, i64)>,
        state_attention: bool,
    ) -> Result<Value> {
        let as_of = attention.map(|(now, _)| now);
        let cutoff = attention.map(|(now, threshold)| now.saturating_sub(threshold));
        let sql_offset = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let mut rows = sqlx::query_as::<_, (i64, String, Option<String>, Option<String>, Option<String>, Option<i64>, Option<i64>)>("SELECT w.id,w.payload,r.owners,
            CASE WHEN w.status='resolved' THEN 'completed' ELSE r.status END,
            CASE WHEN w.status='resolved' THEN COALESCE(w.result,
                (SELECT group_concat(participant || ': ' || result, char(10))
                 FROM (SELECT participant,result FROM work_claims WHERE work_id=w.id AND state='completed' ORDER BY generation)))
                ELSE r.update_text END,r.reported_at,CASE WHEN d.answer IS NULL THEN d.id ELSE NULL END
            FROM shared_work w LEFT JOIN shared_work_reports r ON r.id=(SELECT id FROM shared_work_reports WHERE work_id=w.id ORDER BY id DESC LIMIT 1)
            LEFT JOIN requests d ON d.id=r.decision_id WHERE (w.status='resolved')=? AND (? IS NULL OR r.reported_at IS NULL OR r.reported_at > ? OR r.reported_at <= ?) AND (? = 0 OR r.status IS NULL OR r.status='blocked') ORDER BY w.id LIMIT 101 OFFSET ?").bind(completed).bind(as_of).bind(as_of).bind(cutoff).bind(state_attention).bind(sql_offset).fetch(&self.pool);
        let mut page = PageBuilder::new(offset);
        let mut count = 0;
        while let Some((id, payload, owners, status, update, reported_at, decision_id)) =
            rows.try_next().await?
        {
            let work: crate::protocol::SharedWork = serde_json::from_str(&payload)?;
            let owners: Option<Vec<String>> = owners
                .map(|value| serde_json::from_str(&value))
                .transpose()?;
            if count == 100 || !page.push(json!({"id":id,"body":work.body,"owners":owners,"status":status,"update":update,"reported_at":reported_at,"pending_decision":decision_id}))? { return Ok(page.finish("items", true)); }
            count += 1;
        }
        Ok(page.finish("items", false))
    }

    async fn work_page(&self, offset: usize) -> Result<Value> {
        let rows: Vec<(i64,String,String,Option<String>,i64,String)> = sqlx::query_as("SELECT w.id,w.payload,w.status,w.claimant,w.generation,COALESCE(p.policy,'single') FROM shared_work w LEFT JOIN work_item_policy p ON p.work_id=w.id WHERE w.status != 'resolved' ORDER BY w.id LIMIT 101 OFFSET ?").bind(i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?).fetch_all(&self.pool).await?;
        let more = rows.len() > 100;
        let items: Vec<Value> = rows.into_iter().take(100).map(|(id,payload,status,claimant,generation,policy)| {
            let work: crate::protocol::SharedWork = serde_json::from_str(&payload).expect("stored shared work payload is valid JSON");
            let preview: String = work.body.chars().take(160).collect();
            json!({"id":id,"identity":work.identity,"preview":preview,"status":status,"claimant":claimant,"generation":generation,"policy":policy})
        }).collect();
        Ok(json!({"items":items,"next_offset":if more {Some(offset+100)} else {None}}))
    }

    async fn get_work(&self, id: i64) -> Result<Value> {
        if self.is_multiple_work(id).await? {
            return self.get_multi_work(id).await;
        }
        let row: Option<(String, String, Option<String>, i64, Option<String>)> = sqlx::query_as(
            "SELECT payload,status,claimant,generation,result FROM shared_work WHERE id=?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        let (payload, status, claimant, generation, result) =
            row.ok_or(AppError::InvalidRequest)?;
        Ok(
            json!({"id":id,"work":serde_json::from_str::<Value>(&payload)?,"policy":"single","status":status,"claimant":claimant,"generation":generation,"result":result}),
        )
    }

    async fn claim_work(&self, id: i64, participant: String, identity: String) -> Result<Value> {
        if self.is_multiple_work(id).await? {
            return self.claim_multi_work(id, participant, identity).await;
        }
        if identity.is_empty() || participant.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let op = json!({"id":id,"participant":participant});
        let p = op.to_string();
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        if let Some(mut v) = Self::action_retry(&mut tx, &identity, "claim", &p).await? {
            let current: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM shared_work WHERE id=? AND status='claimed' AND claimant=? AND generation=? )")
                .bind(id).bind(&participant).bind(v["generation"].as_i64().unwrap_or(-1))
                .fetch_one(&mut *tx).await?;
            v["current"] = json!(current);
            tx.commit().await?;
            return Ok(v);
        }
        Self::reserve_work_action(&mut tx, &identity, "claim", &p).await?;
        let row: Option<(String, i64)> =
            sqlx::query_as("SELECT status,generation FROM shared_work WHERE id=?")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        let (status, generation) = row.ok_or(AppError::InvalidRequest)?;
        if status != "available" {
            return Err(AppError::IdentityConflict);
        }
        let generation = generation + 1;
        sqlx::query("UPDATE shared_work SET status='claimed',claimant=?,generation=? WHERE id=? AND status='available'").bind(&participant).bind(generation).bind(id).execute(&mut *tx).await?;
        let v = json!({"id":id,"participant":participant,"generation":generation,"current":true});
        sqlx::query("INSERT INTO shared_work_actions VALUES (?, 'claim', ?, ?)")
            .bind(identity)
            .bind(p)
            .bind(v.to_string())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(v)
    }

    async fn release_work(
        &self,
        id: i64,
        participant: String,
        generation: i64,
        identity: String,
        recovery: bool,
    ) -> Result<Value> {
        if self.is_multiple_work(id).await? {
            if recovery {
                return Err(AppError::InvalidRequest);
            }
            return self
                .release_multi_work(id, participant, generation, identity)
                .await;
        }
        if identity.is_empty() || participant.is_empty() && !recovery {
            return Err(AppError::InvalidRequest);
        }
        let op = json!({"id":id,"participant":participant,"generation":generation});
        let p = op.to_string();
        let kind = if recovery { "recover" } else { "release" };
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        if let Some(v) = Self::action_retry(&mut tx, &identity, kind, &p).await? {
            tx.commit().await?;
            return Ok(v);
        }
        Self::reserve_work_action(&mut tx, &identity, kind, &p).await?;
        let where_clause = if recovery {
            "status='claimed'"
        } else {
            "status='claimed' AND claimant=? AND generation=?"
        };
        let query = if recovery {
            format!("UPDATE shared_work SET status='available',claimant=NULL WHERE id=? AND {where_clause}")
        } else {
            format!("UPDATE shared_work SET status='available',claimant=NULL WHERE id=? AND {where_clause}")
        };
        let mut q = sqlx::query(&query).bind(id);
        if !recovery {
            q = q.bind(participant).bind(generation)
        }
        if q.execute(&mut *tx).await?.rows_affected() != 1 {
            return Err(AppError::IdentityConflict);
        }
        let v = json!({"id":id,"released":true});
        sqlx::query("INSERT INTO shared_work_actions VALUES (?, ?, ?, ?)")
            .bind(identity)
            .bind(kind)
            .bind(p)
            .bind(v.to_string())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(v)
    }
    async fn recover_work(&self, id: i64, identity: String) -> Result<Value> {
        self.release_work(id, String::new(), 0, identity, true)
            .await
    }
    async fn resolve_work(
        &self,
        id: i64,
        participant: String,
        generation: i64,
        identity: String,
        result: String,
    ) -> Result<Value> {
        if self.is_multiple_work(id).await? {
            return self
                .resolve_multi_work(id, participant, generation, identity, result)
                .await;
        }
        if identity.is_empty() || participant.is_empty() || result.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let op = json!({"id":id,"participant":participant,"generation":generation,"result":result});
        let p = op.to_string();
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        if let Some(v) = Self::action_retry(&mut tx, &identity, "resolve", &p).await? {
            tx.commit().await?;
            return Ok(v);
        }
        Self::reserve_work_action(&mut tx, &identity, "resolve", &p).await?;
        let changed=sqlx::query("UPDATE shared_work SET status='resolved',result=? WHERE id=? AND status='claimed' AND claimant=? AND generation=?").bind(&result).bind(id).bind(&participant).bind(generation).execute(&mut *tx).await?.rows_affected();
        if changed != 1 {
            return Err(AppError::IdentityConflict);
        }
        let v = json!({"id":id,"resolved":true});
        sqlx::query("INSERT INTO shared_work_actions VALUES (?, 'resolve', ?, ?)")
            .bind(identity)
            .bind(p)
            .bind(v.to_string())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(v)
    }

    // Callers hold a write transaction so startup, enrollment, and message
    // acceptance observe an ordered sequence of membership changes.
    async fn add_all_member(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        participant: &str,
    ) -> Result<()> {
        let existing: Option<String> =
            sqlx::query_scalar("SELECT members FROM channels WHERE name='all'")
                .fetch_optional(&mut **tx)
                .await?;
        let mut members: Vec<String> = match existing {
            Some(json) => serde_json::from_str(&json)?,
            None => Vec::new(),
        };
        if !members.iter().any(|member| member == participant) {
            members.push(participant.to_owned());
            members.sort();
            sqlx::query("INSERT INTO channels(name, members) VALUES ('all', ?) ON CONFLICT(name) DO UPDATE SET members=excluded.members")
                .bind(serde_json::to_string(&members)?)
                .execute(&mut **tx)
                .await?;
        }
        Ok(())
    }

    async fn join_all(&self, participant: String) -> Result<Value> {
        if participant.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        Self::add_all_member(&mut tx, &participant).await?;
        tx.commit().await?;
        Ok(json!({"channel":"all","participant":participant}))
    }

    async fn create_channel(&self, mut channel: Channel) -> Result<Value> {
        if channel.name.is_empty()
            || channel.members.is_empty()
            || channel.members.iter().any(String::is_empty)
        {
            return Err(AppError::InvalidRequest);
        }
        channel.members.sort();
        if channel
            .members
            .windows(2)
            .any(|pair| pair.first() == pair.get(1))
        {
            return Err(AppError::InvalidRequest);
        }
        let members = serde_json::to_string(&channel.members)?;
        sqlx::query(
            "INSERT INTO channels (name, members) VALUES (?, ?) ON CONFLICT(name) DO NOTHING",
        )
        .bind(&channel.name)
        .bind(&members)
        .execute(&self.pool)
        .await?;
        let existing: String = sqlx::query_scalar("SELECT members FROM channels WHERE name = ?")
            .bind(&channel.name)
            .fetch_one(&self.pool)
            .await?;
        if existing != members {
            return Err(AppError::IdentityConflict);
        }
        Ok(json!({"channel": channel}))
    }

    async fn send_followup(
        &self,
        identity: String,
        kind: HistoryKind,
        source_id: i64,
        recipient: String,
        body: String,
        supersede: bool,
        clarification: bool,
        proposal: bool,
    ) -> Result<Value> {
        let source_kind = match kind {
            HistoryKind::Decision => "decision",
            HistoryKind::Notice => "notice",
            HistoryKind::Message => return Err(AppError::InvalidRequest),
        };
        self.send_linked_followup(
            identity,
            source_kind,
            source_id,
            recipient,
            body,
            supersede,
            clarification,
            proposal,
        )
        .await
    }

    async fn send_linked_followup(
        &self,
        identity: String,
        source_kind: &str,
        source_id: i64,
        recipient: String,
        body: String,
        supersede: bool,
        clarification: bool,
        proposal: bool,
    ) -> Result<Value> {
        let source_query = match source_kind {
            "decision" => "SELECT payload FROM requests WHERE id=?",
            "notice" => "SELECT payload FROM completion_notices WHERE id=?",
            "project_report" => "SELECT sk.payload FROM project_work_reports r JOIN submission_keys sk ON sk.identity=r.identity WHERE r.id=?",
            _ => return Err(AppError::InvalidRequest),
        };
        if identity.trim().is_empty()
            || source_id <= 0
            || recipient.trim().is_empty()
            || body.trim().is_empty()
        {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(
            &json!({"identity":identity,"kind":source_kind,"source_id":source_id,"recipient":recipient,"body":body}),
        )?;
        let mut tx = self.pool.begin().await?;
        let submission_kind = if supersede {
            "supersede_followup"
        } else if proposal {
            "decision_revision_proposal"
        } else if clarification {
            "decision_clarification"
        } else {
            "followup"
        };
        let inserted = sqlx::query("INSERT INTO submission_keys(identity,kind,payload) VALUES (?, ?, ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&identity).bind(submission_kind).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        if !inserted {
            let id = Self::retry_id(&mut tx, &identity, submission_kind, &payload).await?;
            let audience_size = message_audience(&mut tx, id).await?;
            tx.commit().await?;
            return Ok(
                json!({"id":id,"audience_size":audience_size,"listener_presence":"unknown"}),
            );
        }
        if clarification {
            let answer: Option<(Option<String>,)> =
                sqlx::query_as("SELECT answer FROM requests WHERE id=?")
                    .bind(source_id)
                    .fetch_optional(&mut *tx)
                    .await?;
            if answer.ok_or(AppError::RequestNotFound)?.0.is_some() {
                return Err(AppError::AlreadyAnswered);
            }
        }
        let source: Option<String> = sqlx::query_scalar(source_query)
            .bind(source_id)
            .fetch_optional(&mut *tx)
            .await?;
        let source: Value = serde_json::from_str(&source.ok_or(AppError::RequestNotFound)?)?;
        let author_field = if source_kind == "project_report" {
            "author"
        } else {
            "agent"
        };
        if source.get(author_field).and_then(Value::as_str) != Some(recipient.as_str()) {
            return Err(AppError::InvalidRequest);
        }
        let members: Option<String> =
            sqlx::query_scalar("SELECT members FROM channels WHERE name='all'")
                .fetch_optional(&mut *tx)
                .await?;
        let members: Vec<String> = serde_json::from_str(&members.ok_or(AppError::InvalidRequest)?)?;
        if !members.iter().any(|member| member == "operator") || !members.contains(&recipient) {
            return Err(AppError::InvalidRequest);
        }
        let message = Message {
            identity: identity.clone(),
            channel: "all".into(),
            sender: "operator".into(),
            target: Target::Participant {
                name: recipient.clone(),
            },
            body,
            expects_reply: clarification,
            context: None,
            activity: source
                .get("activity")
                .and_then(Value::as_str)
                .map(str::to_owned),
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
        sqlx::query(
            "INSERT INTO message_followups(message_id,source_kind,source_id) VALUES (?,?,?)",
        )
        .bind(id)
        .bind(source_kind)
        .bind(source_id)
        .execute(&mut *tx)
        .await?;
        if supersede {
            let outcome = json!({"type":"superseded", "message_id":id}).to_string();
            let updated = sqlx::query("UPDATE requests SET answer=? WHERE id=? AND answer IS NULL")
                .bind(outcome)
                .bind(source_id)
                .execute(&mut *tx)
                .await?;
            if updated.rows_affected() != 1 {
                return Err(AppError::AlreadyAnswered);
            }
        }
        sqlx::query("UPDATE submission_keys SET record_id=? WHERE identity=?")
            .bind(id)
            .bind(&identity)
            .execute(&mut *tx)
            .await?;
        let audience_size = message_audience(&mut tx, id).await?;
        tx.commit().await?;
        Ok(json!({"id":id,"audience_size":audience_size,"listener_presence":"unknown"}))
    }

    async fn project_report_replies_page(&self, report_id: i64, offset: usize) -> Result<Value> {
        if report_id <= 0 {
            return Err(AppError::InvalidRequest);
        }
        let sql_offset = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let mut rows = sqlx::query_as::<_, (i64, String)>(
            "SELECT m.id,m.payload FROM message_followups f JOIN messages m ON m.id=f.message_id
             WHERE f.source_kind='project_report' AND f.source_id=? ORDER BY m.id LIMIT 101 OFFSET ?"
        ).bind(report_id).bind(sql_offset).fetch(&self.pool);
        let mut page = PageBuilder::new(offset);
        let mut count = 0;
        while let Some((id, payload)) = rows.try_next().await? {
            if count == 100
                || !page
                    .push(json!({"id":id,"message":serde_json::from_str::<Message>(&payload)?}))?
            {
                return Ok(page.finish("messages", true));
            }
            count += 1;
        }
        Ok(page.finish("messages", false))
    }

    async fn get_followup(&self, id: i64) -> Result<Value> {
        if id <= 0 {
            return Err(AppError::InvalidRequest);
        }
        let (kind, source_id): (String, i64) = sqlx::query_as(
            "SELECT source_kind,source_id FROM message_followups WHERE message_id=?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(AppError::RequestNotFound)?;
        Ok(json!({"id":id,"source":{"kind":kind,"id":source_id}}))
    }

    async fn unanswered_messages_page(&self, offset: usize) -> Result<Value> {
        let sql_offset = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let mut rows = sqlx::query_as::<_, (i64, String)>("SELECT m.id, m.payload FROM messages m WHERE json_extract(m.payload, '$.expects_reply') = 1 AND json_extract(m.payload, '$.target.kind') = 'participant' AND NOT EXISTS (SELECT 1 FROM message_responses r WHERE r.request_id=m.id) ORDER BY m.id LIMIT 101 OFFSET ?")
            .bind(sql_offset).fetch(&self.pool);
        let mut page = PageBuilder::new(offset);
        let mut count = 0;
        while let Some((id, payload)) = rows.try_next().await? {
            if count == 100 || !page.push(json!({"id":id, "message":serde_json::from_str::<Message>(&payload)?, "state":"awaiting_response"}))? {
                return Ok(page.finish("messages", true));
            }
            count += 1;
        }
        Ok(page.finish("messages", false))
    }

    async fn send_message(&self, message: Message) -> Result<Value> {
        if message.identity.is_empty()
            || message.channel.is_empty()
            || message.sender.is_empty()
            || message.body.is_empty()
        {
            return Err(AppError::InvalidRequest);
        }
        if message.expects_reply && !matches!(message.target, Target::Participant { .. }) {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(&message)?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys (identity, kind, payload) VALUES (?, 'message', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&message.identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        if !inserted {
            let id = Self::retry_id(&mut tx, &message.identity, "message", &payload).await?;
            let audience_size: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM message_recipients WHERE message_id=?")
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
            tx.commit().await?;
            return Ok(
                json!({"id":id,"audience_size":audience_size,"listener_presence":"unknown"}),
            );
        }
        let members: Option<String> =
            sqlx::query_scalar("SELECT members FROM channels WHERE name = ?")
                .bind(&message.channel)
                .fetch_optional(&mut *tx)
                .await?;
        let members: Vec<String> = serde_json::from_str(&members.ok_or(AppError::InvalidRequest)?)?;
        if !members.contains(&message.sender) {
            return Err(AppError::InvalidRequest);
        }
        let recipients: Vec<String> = match &message.target {
            Target::Participant { name } if members.contains(name) => vec![name.clone()],
            Target::Group => members
                .into_iter()
                .filter(|member| member != &message.sender)
                .collect(),
            _ => return Err(AppError::InvalidRequest),
        };
        if recipients.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let audience_size = recipients.len();
        let id = sqlx::query("INSERT INTO messages (identity, payload) VALUES (?, ?)")
            .bind(&message.identity)
            .bind(&payload)
            .execute(&mut *tx)
            .await?
            .last_insert_rowid();
        for recipient in recipients {
            sqlx::query("INSERT INTO message_recipients (message_id, participant) VALUES (?, ?)")
                .bind(id)
                .bind(recipient)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("UPDATE submission_keys SET record_id = ? WHERE identity = ?")
            .bind(id)
            .bind(&message.identity)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(json!({"id":id,"audience_size":audience_size,"listener_presence":"unknown"}))
    }

    async fn reply_message(&self, reply: MessageReply) -> Result<Value> {
        if reply.identity.is_empty() || reply.sender.is_empty() || reply.body.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(&reply)?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys (identity, kind, payload) VALUES (?, 'response', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&reply.identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        if !inserted {
            let response_id =
                Self::retry_id(&mut tx, &reply.identity, "response", &payload).await?;
            let audience_size = message_audience(&mut tx, response_id).await?;
            tx.commit().await?;
            return Ok(
                json!({"id":response_id,"request_id":reply.request_id,"audience_size":audience_size,"listener_presence":"unknown"}),
            );
        }
        let original: Option<String> =
            sqlx::query_scalar("SELECT payload FROM messages WHERE id = ?")
                .bind(reply.request_id)
                .fetch_optional(&mut *tx)
                .await?;
        let original: Message = serde_json::from_str(&original.ok_or(AppError::RequestNotFound)?)?;
        if !original.expects_reply
            || !matches!(&original.target, Target::Participant { name } if name == &reply.sender)
        {
            return Err(AppError::InvalidRequest);
        }
        let responded: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM message_responses WHERE request_id = ?)",
        )
        .bind(reply.request_id)
        .fetch_one(&mut *tx)
        .await?;
        if responded {
            return Err(AppError::AlreadyAnswered);
        }
        let response = Message {
            identity: reply.identity.clone(),
            channel: original.channel,
            sender: reply.sender,
            target: Target::Participant {
                name: original.sender.clone(),
            },
            body: reply.body,
            expects_reply: false,
            context: original.context,
            activity: original.activity,
        };
        let response_payload = serde_json::to_string(&response)?;
        let id = sqlx::query("INSERT INTO messages (identity, payload) VALUES (?, ?)")
            .bind(&reply.identity)
            .bind(response_payload)
            .execute(&mut *tx)
            .await?
            .last_insert_rowid();
        sqlx::query("INSERT INTO message_recipients (message_id, participant) VALUES (?, ?)")
            .bind(id)
            .bind(original.sender)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO message_responses (request_id, response_id) VALUES (?, ?)")
            .bind(reply.request_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE submission_keys SET record_id = ? WHERE identity = ?")
            .bind(id)
            .bind(reply.identity)
            .execute(&mut *tx)
            .await?;
        let audience_size = message_audience(&mut tx, id).await?;
        tx.commit().await?;
        Ok(
            json!({"id":id,"request_id":reply.request_id,"audience_size":audience_size,"listener_presence":"unknown"}),
        )
    }

    async fn get_message_response(&self, id: i64) -> Result<Value> {
        let original: Option<String> =
            sqlx::query_scalar("SELECT payload FROM messages WHERE id = ?")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
        let original: Message = serde_json::from_str(&original.ok_or(AppError::RequestNotFound)?)?;
        if !original.expects_reply {
            return Err(AppError::InvalidRequest);
        }
        let response: Option<(i64, String)> = sqlx::query_as("SELECT m.id, m.payload FROM message_responses r JOIN messages m ON m.id = r.response_id WHERE r.request_id = ?").bind(id).fetch_optional(&self.pool).await?;
        let response = response.map(|(response_id, payload)| -> Result<Value> { Ok(json!({"id": response_id, "message": serde_json::from_str::<Message>(&payload)?})) }).transpose()?;
        Ok(json!({"id": id, "response": response}))
    }

    async fn history(&self, kind: HistoryKind, id: i64) -> Result<Value> {
        // One read transaction gives all sections the same SQLite snapshot.
        let mut tx = self.pool.begin().await?;
        let (table, root_kind) = match kind {
            HistoryKind::Decision => ("requests", "decision"),
            HistoryKind::Message => ("messages", "message"),
            HistoryKind::Notice => ("completion_notices", "notice"),
        };
        let root_payload: Option<String> =
            sqlx::query_scalar(&format!("SELECT payload FROM {table} WHERE id = ?"))
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        let root: Value = serde_json::from_str(&root_payload.ok_or(AppError::RequestNotFound)?)?;
        let activity = root
            .get("activity")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty());
        let decisions: Vec<(i64, String, Option<String>)> = sqlx::query_as("SELECT id, payload, answer FROM requests WHERE (id = ? AND ? = 'decision') OR (id=(SELECT source_id FROM message_followups WHERE message_id=? AND source_kind='decision') AND ?='message') OR (id=(SELECT f.source_id FROM messages x LEFT JOIN message_responses mr ON mr.response_id=x.id LEFT JOIN message_handlings mh ON mh.reply_id=x.id JOIN message_followups f ON f.message_id=COALESCE(mr.request_id,mh.message_id) WHERE x.id=? AND f.source_kind='decision') AND ?='message') OR (? IS NOT NULL AND json_extract(payload, '$.activity') = ?) ORDER BY id")
            .bind(id).bind(root_kind).bind(id).bind(root_kind).bind(id).bind(root_kind).bind(activity).bind(activity).fetch_all(&mut *tx).await?;
        let decisions = decisions.into_iter().map(|(id, payload, answer)| -> Result<Value> {
            let answer = answer.map(|value| serde_json::from_str::<Value>(&value)).transpose()?;
            Ok(json!({"id":id, "request":serde_json::from_str::<Value>(&payload)?, "answer":answer}))
        }).collect::<Result<Vec<_>>>()?;
        let messages: Vec<(i64, String, Option<i64>, Option<String>, Option<i64>)> = sqlx::query_as("SELECT m.id, m.payload, COALESCE(r.request_id,h.message_id), f.source_kind, f.source_id FROM messages m LEFT JOIN message_responses r ON r.response_id = m.id LEFT JOIN message_handlings h ON h.reply_id=m.id LEFT JOIN message_followups f ON f.message_id=m.id WHERE (m.id = ? AND ? = 'message') OR (COALESCE(r.request_id,h.message_id) = ? AND ? = 'message') OR (m.id = COALESCE((SELECT request_id FROM message_responses WHERE response_id = ?),(SELECT message_id FROM message_handlings WHERE reply_id = ?)) AND ? = 'message') OR (m.id IN (SELECT message_id FROM message_followups WHERE source_kind=? AND source_id=?)) OR (COALESCE(r.request_id,h.message_id) IN (SELECT message_id FROM message_followups WHERE source_kind=? AND source_id=?)) OR (? IS NOT NULL AND json_extract(m.payload, '$.activity') = ?) ORDER BY m.id")
            .bind(id).bind(root_kind).bind(id).bind(root_kind).bind(id).bind(id).bind(root_kind).bind(root_kind).bind(id).bind(root_kind).bind(id).bind(activity).bind(activity).fetch_all(&mut *tx).await?;
        let messages = messages
            .into_iter()
            .map(|(id, payload, reply_to, source_kind, source_id)| {
                history_message(id, &payload, reply_to, source_kind, source_id)
            })
            .collect::<Result<Vec<_>>>()?;
        let notices: Vec<(i64, String, bool)> = sqlx::query_as("SELECT id, payload, dismissed FROM completion_notices WHERE (id = ? AND ? = 'notice') OR (id=(SELECT source_id FROM message_followups WHERE message_id=? AND source_kind='notice') AND ?='message') OR (id=(SELECT f.source_id FROM messages x LEFT JOIN message_responses mr ON mr.response_id=x.id LEFT JOIN message_handlings mh ON mh.reply_id=x.id JOIN message_followups f ON f.message_id=COALESCE(mr.request_id,mh.message_id) WHERE x.id=? AND f.source_kind='notice') AND ?='message') OR (? IS NOT NULL AND json_extract(payload, '$.activity') = ?) ORDER BY id")
            .bind(id).bind(root_kind).bind(id).bind(root_kind).bind(id).bind(root_kind).bind(activity).bind(activity).fetch_all(&mut *tx).await?;
        let outcomes = notices.into_iter().map(|(id, payload, dismissed)| -> Result<Value> {
            Ok(json!({"id":id, "notice":serde_json::from_str::<Value>(&payload)?, "dismissed":dismissed}))
        }).collect::<Result<Vec<_>>>()?;
        tx.commit().await?;
        Ok(
            json!({"root":{"kind":root_kind,"id":id}, "activity":activity, "decisions":decisions, "messages":messages, "outcomes":outcomes}),
        )
    }

    async fn history_page(
        &self,
        kind: HistoryKind,
        id: i64,
        section: HistorySection,
        offset: usize,
        root_first: bool,
    ) -> Result<Value> {
        // Resolve the root and the selected section in the same read snapshot.
        let mut tx = self.pool.begin().await?;
        let (table, root_kind) = match kind {
            HistoryKind::Decision => ("requests", "decision"),
            HistoryKind::Message => ("messages", "message"),
            HistoryKind::Notice => ("completion_notices", "notice"),
        };
        let root_payload: Option<String> =
            sqlx::query_scalar(&format!("SELECT payload FROM {table} WHERE id = ?"))
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        let root: Value = serde_json::from_str(&root_payload.ok_or(AppError::RequestNotFound)?)?;
        let activity = root
            .get("activity")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty());
        let field = match section {
            HistorySection::Decisions => "decisions",
            HistorySection::Messages => "messages",
            HistorySection::Outcomes => "outcomes",
        };
        let mut page = PageBuilder::new(offset);
        let more = if let Ok(sql_offset) = i64::try_from(offset) {
            match section {
                HistorySection::Decisions => {
                    let mut rows = sqlx::query_as::<_, (i64, String, Option<String>)>("SELECT id, payload, answer FROM requests WHERE (id = ? AND ? = 'decision') OR (id=(SELECT source_id FROM message_followups WHERE message_id=? AND source_kind='decision') AND ?='message') OR (id=(SELECT f.source_id FROM messages x LEFT JOIN message_responses mr ON mr.response_id=x.id LEFT JOIN message_handlings mh ON mh.reply_id=x.id JOIN message_followups f ON f.message_id=COALESCE(mr.request_id,mh.message_id) WHERE x.id=? AND f.source_kind='decision') AND ?='message') OR (? IS NOT NULL AND json_extract(payload, '$.activity') = ?) ORDER BY CASE WHEN ? AND ? = 'decision' AND id = ? THEN 0 ELSE 1 END, id LIMIT -1 OFFSET ?")
                        .bind(id).bind(root_kind).bind(id).bind(root_kind).bind(id).bind(root_kind).bind(activity).bind(activity).bind(root_first).bind(root_kind).bind(id).bind(sql_offset).fetch(&mut *tx);
                    loop {
                        match rows.try_next().await? {
                            Some((id, payload, answer)) => {
                                let answer = answer
                                    .map(|value| serde_json::from_str::<Value>(&value))
                                    .transpose()?;
                                let item = json!({"id":id,"request":serde_json::from_str::<Value>(&payload)?,"answer":answer});
                                if !page.push(item)? {
                                    break true;
                                }
                            }
                            None => break false,
                        }
                    }
                }
                HistorySection::Messages => {
                    let mut rows = sqlx::query_as::<_, (i64, String, Option<i64>, Option<String>, Option<i64>)>("SELECT m.id, m.payload, COALESCE(r.request_id,h.message_id), f.source_kind, f.source_id FROM messages m LEFT JOIN message_responses r ON r.response_id = m.id LEFT JOIN message_handlings h ON h.reply_id=m.id LEFT JOIN message_followups f ON f.message_id=m.id WHERE (m.id = ? AND ? = 'message') OR (COALESCE(r.request_id,h.message_id) = ? AND ? = 'message') OR (m.id = COALESCE((SELECT request_id FROM message_responses WHERE response_id = ?),(SELECT message_id FROM message_handlings WHERE reply_id = ?)) AND ? = 'message') OR (m.id IN (SELECT message_id FROM message_followups WHERE source_kind=? AND source_id=?)) OR (COALESCE(r.request_id,h.message_id) IN (SELECT message_id FROM message_followups WHERE source_kind=? AND source_id=?)) OR (? IS NOT NULL AND json_extract(m.payload, '$.activity') = ?) ORDER BY CASE WHEN ? AND ? = 'message' AND m.id = ? THEN 0 ELSE 1 END, m.id LIMIT -1 OFFSET ?")
                        .bind(id).bind(root_kind).bind(id).bind(root_kind).bind(id).bind(id).bind(root_kind).bind(root_kind).bind(id).bind(root_kind).bind(id).bind(activity).bind(activity).bind(root_first).bind(root_kind).bind(id).bind(sql_offset).fetch(&mut *tx);
                    loop {
                        match rows.try_next().await? {
                            Some((id, payload, reply_to, source_kind, source_id)) => {
                                let item = history_message(
                                    id,
                                    &payload,
                                    reply_to,
                                    source_kind,
                                    source_id,
                                )?;
                                if !page.push(item)? {
                                    break true;
                                }
                            }
                            None => break false,
                        }
                    }
                }
                HistorySection::Outcomes => {
                    let mut rows = sqlx::query_as::<_, (i64, String, bool)>("SELECT id, payload, dismissed FROM completion_notices WHERE (id = ? AND ? = 'notice') OR (id=(SELECT source_id FROM message_followups WHERE message_id=? AND source_kind='notice') AND ?='message') OR (id=(SELECT f.source_id FROM messages x LEFT JOIN message_responses mr ON mr.response_id=x.id LEFT JOIN message_handlings mh ON mh.reply_id=x.id JOIN message_followups f ON f.message_id=COALESCE(mr.request_id,mh.message_id) WHERE x.id=? AND f.source_kind='notice') AND ?='message') OR (? IS NOT NULL AND json_extract(payload, '$.activity') = ?) ORDER BY CASE WHEN ? AND ? = 'notice' AND id = ? THEN 0 ELSE 1 END, id LIMIT -1 OFFSET ?")
                        .bind(id).bind(root_kind).bind(id).bind(root_kind).bind(id).bind(root_kind).bind(activity).bind(activity).bind(root_first).bind(root_kind).bind(id).bind(sql_offset).fetch(&mut *tx);
                    loop {
                        match rows.try_next().await? {
                            Some((id, payload, dismissed)) => {
                                let item = json!({"id":id,"notice":serde_json::from_str::<Value>(&payload)?,"dismissed":dismissed});
                                if !page.push(item)? {
                                    break true;
                                }
                            }
                            None => break false,
                        }
                    }
                }
            }
        } else {
            false
        };
        tx.commit().await?;
        let mut result = page.finish(field, more);
        let object = result.as_object_mut().ok_or(AppError::InvalidFrame)?;
        object.insert("section".into(), json!(field));
        object.insert("id".into(), json!(id));
        Ok(result)
    }

    async fn handle_message(
        &self,
        identity: String,
        id: i64,
        participant: String,
        reply: Option<String>,
    ) -> Result<Value> {
        if identity.trim().is_empty()
            || identity.len() > 256
            || id <= 0
            || participant.is_empty()
            || reply.as_ref().is_some_and(|text| text.trim().is_empty())
        {
            return Err(AppError::InvalidRequest);
        }
        let payload = serde_json::to_string(
            &json!({"identity":identity,"id":id,"participant":participant,"reply":reply}),
        )?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity,kind,payload) VALUES (?, 'message_handling', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        if !inserted {
            let handling_id =
                Self::retry_id(&mut tx, &identity, "message_handling", &payload).await?;
            let reply_id: Option<i64> =
                sqlx::query_scalar("SELECT reply_id FROM message_handlings WHERE id=?")
                    .bind(handling_id)
                    .fetch_one(&mut *tx)
                    .await?;
            tx.commit().await?;
            return Ok(
                json!({"id":id,"participant":participant,"state":"handled","reply_id":reply_id}),
            );
        }
        let original: Option<String> = sqlx::query_scalar("SELECT m.payload FROM messages m JOIN message_recipients r ON r.message_id=m.id WHERE m.id=? AND r.participant=?")
            .bind(id).bind(&participant).fetch_optional(&mut *tx).await?;
        let original: Message = serde_json::from_str(&original.ok_or(AppError::RequestNotFound)?)?;
        let already: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM message_handlings WHERE message_id=? AND participant=?)",
        )
        .bind(id)
        .bind(&participant)
        .fetch_one(&mut *tx)
        .await?;
        if already {
            return Err(AppError::AlreadyAnswered);
        }
        let reply_id = if let Some(body) = reply {
            if original.expects_reply {
                let responded: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM message_responses WHERE request_id=?)",
                )
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
                if responded {
                    return Err(AppError::AlreadyAnswered);
                }
            }
            let message = Message {
                identity: identity.clone(),
                channel: original.channel,
                sender: participant.clone(),
                target: Target::Participant {
                    name: original.sender.clone(),
                },
                body,
                expects_reply: false,
                context: original.context,
                activity: original.activity,
            };
            let reply_id = sqlx::query("INSERT INTO messages(identity,payload) VALUES (?,?)")
                .bind(&identity)
                .bind(serde_json::to_string(&message)?)
                .execute(&mut *tx)
                .await?
                .last_insert_rowid();
            sqlx::query("INSERT INTO message_recipients(message_id,participant) VALUES (?,?)")
                .bind(reply_id)
                .bind(&original.sender)
                .execute(&mut *tx)
                .await?;
            if original.expects_reply {
                sqlx::query("INSERT INTO message_responses(request_id,response_id) VALUES (?,?)")
                    .bind(id)
                    .bind(reply_id)
                    .execute(&mut *tx)
                    .await?;
            }
            Some(reply_id)
        } else {
            None
        };
        let handling_id = sqlx::query("INSERT INTO message_handlings(identity,message_id,participant,reply_id) VALUES (?,?,?,?)")
            .bind(&identity).bind(id).bind(&participant).bind(reply_id).execute(&mut *tx).await?.last_insert_rowid();
        sqlx::query("INSERT INTO message_recipient_state(message_id,participant,state) VALUES (?,?,2) ON CONFLICT(message_id,participant) DO UPDATE SET state=2")
            .bind(id).bind(&participant).execute(&mut *tx).await?;
        sqlx::query("UPDATE submission_keys SET record_id=? WHERE identity=?")
            .bind(handling_id)
            .bind(&identity)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(json!({"id":id,"participant":participant,"state":"handled","reply_id":reply_id}))
    }

    pub(crate) async fn observed_recipient_count(
        &self,
        id: i64,
        participants: &[String],
    ) -> Result<i64> {
        if participants.is_empty() {
            return Ok(0);
        }
        let mut query = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
            "SELECT COUNT(*) FROM message_recipients WHERE message_id = ",
        );
        query.push_bind(id).push(" AND participant IN (");
        let mut separated = query.separated(", ");
        for participant in participants {
            separated.push_bind(participant);
        }
        separated.push_unseparated(")");
        Ok(query
            .build_query_scalar::<i64>()
            .fetch_one(&self.pool)
            .await?)
    }

    async fn set_message_state(
        &self,
        id: i64,
        participant: String,
        state: String,
    ) -> Result<Value> {
        let requested = match state.as_str() {
            "read" => 1,
            "handled" => 2,
            _ => return Err(AppError::InvalidRequest),
        };
        if id <= 0 || participant.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let mut tx = self.pool.begin().await?;
        let result = sqlx::query("INSERT INTO message_recipient_state(message_id,participant,state) SELECT message_id,participant,? FROM message_recipients WHERE message_id=? AND participant=? ON CONFLICT(message_id,participant) DO UPDATE SET state=MAX(state,excluded.state)")
            .bind(requested).bind(id).bind(&participant).execute(&mut *tx).await?;
        if result.rows_affected() == 0 {
            return Err(AppError::RequestNotFound);
        }
        let effective: i64 = sqlx::query_scalar(
            "SELECT state FROM message_recipient_state WHERE message_id=? AND participant=?",
        )
        .bind(id)
        .bind(&participant)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(
            json!({"id":id,"participant":participant,"state":if effective == 2 { "handled" } else { "read" }}),
        )
    }

    async fn message_state(&self, id: i64, participant: String) -> Result<Value> {
        if id <= 0 || participant.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let state: Option<i64> = sqlx::query_scalar("SELECT COALESCE(s.state,0) FROM message_recipients r LEFT JOIN message_recipient_state s ON s.message_id=r.message_id AND s.participant=r.participant WHERE r.message_id=? AND r.participant=?")
            .bind(id).bind(&participant).fetch_optional(&self.pool).await?;
        let state = match state.ok_or(AppError::RequestNotFound)? {
            0 => "unread",
            1 => "read",
            2 => "handled",
            _ => return Err(AppError::InvalidFrame),
        };
        Ok(json!({"id":id,"participant":participant,"state":state}))
    }

    async fn message_receipts_page(&self, id: i64, offset: usize) -> Result<Value> {
        if id <= 0 {
            return Err(AppError::InvalidRequest);
        }
        let sql_offset = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let mut tx = self.pool.begin().await?;
        let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM messages WHERE id=?)")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        if !exists {
            return Err(AppError::RequestNotFound);
        }
        let audience_size: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM message_recipients WHERE message_id=?")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        let mut page = PageBuilder::new(offset);
        let mut more = false;
        {
            let mut rows = sqlx::query_as::<_, (String, i64)>("SELECT r.participant,COALESCE(s.state,0) FROM message_recipients r LEFT JOIN message_recipient_state s ON s.message_id=r.message_id AND s.participant=r.participant WHERE r.message_id=? ORDER BY r.participant LIMIT 101 OFFSET ?")
                .bind(id).bind(sql_offset).fetch(&mut *tx);
            while let Some((participant, state)) = rows.try_next().await? {
                if page.items.len() == 100 {
                    more = true;
                    break;
                }
                let state = match state {
                    0 => "unacknowledged",
                    1 => "read",
                    2 => "handled",
                    _ => return Err(AppError::InvalidFrame),
                };
                if !page.push(json!({"participant":participant,"state":state}))? {
                    more = true;
                    break;
                }
            }
        }
        tx.commit().await?;
        let mut result = page.finish("recipients", more);
        let object = result.as_object_mut().expect("page result is an object");
        object.insert("id".into(), json!(id));
        object.insert("audience_size".into(), json!(audience_size));
        Ok(result)
    }

    async fn pending_inbox_page(
        &self,
        participant: String,
        offset: usize,
        include_seen: bool,
    ) -> Result<Value> {
        if participant.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let sql_offset = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let show_seen = include_seen && participant == "operator";
        let mut page = PageBuilder::new(offset);
        let mut rows = sqlx::query_as::<_, (i64, String, i64, Option<i64>, Option<i64>)>("SELECT m.id,m.payload,COALESCE(s.state,0),v.revision,v.seen_revision FROM messages m JOIN message_recipients r ON r.message_id=m.id LEFT JOIN message_recipient_state s ON s.message_id=r.message_id AND s.participant=r.participant LEFT JOIN operator_record_revisions v ON v.kind='message' AND v.record_id=m.id WHERE r.participant=? AND COALESCE(s.state,0)<2 ORDER BY m.id LIMIT -1 OFFSET ?")
            .bind(participant).bind(sql_offset).fetch(&self.pool);
        while let Some((id, payload, state, revision, seen_revision)) = rows.try_next().await? {
            let mut item = json!({"id":id,"message":serde_json::from_str::<Message>(&payload)?,"state":if state == 1 { "read" } else { "unread" }});
            if show_seen {
                if let Some(revision) = revision {
                    item["operator_seen"] =
                        json!({"revision":revision,"seen_revision":seen_revision});
                }
            }
            if !page.push(item)? {
                return Ok(page.finish("messages", true));
            }
        }
        Ok(page.finish("messages", false))
    }

    async fn inbox_next(&self, participant: String, after: i64) -> Result<Value> {
        if participant.is_empty() || after < 0 {
            return Err(AppError::InvalidRequest);
        }
        let row: Option<(i64, String)> = sqlx::query_as("SELECT m.id, m.payload FROM messages m JOIN message_recipients r ON r.message_id = m.id WHERE r.participant = ? AND m.id > ? ORDER BY m.id LIMIT 1")
            .bind(participant).bind(after).fetch_optional(&self.pool).await?;
        let message = row
            .map(|(id, payload)| -> Result<Value> {
                Ok(json!({"id": id, "message": serde_json::from_str::<Message>(&payload)?}))
            })
            .transpose()?;
        Ok(json!({"message": message}))
    }

    async fn inbox_page(
        &self,
        participant: String,
        offset: usize,
        include_seen: bool,
        include_state: bool,
    ) -> Result<Value> {
        if participant.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let mut page = PageBuilder::new(offset);
        let Ok(sql_offset) = i64::try_from(offset) else {
            return Ok(page.finish("messages", false));
        };
        let show_seen = include_seen && participant == "operator";
        let mut rows = sqlx::query_as::<_, (i64, String, Option<i64>, Option<i64>, i64)>("SELECT m.id, m.payload, s.revision, s.seen_revision, COALESCE(rs.state,0) FROM messages m JOIN message_recipients r ON r.message_id = m.id LEFT JOIN operator_record_revisions s ON s.kind='message' AND s.record_id=m.id LEFT JOIN message_recipient_state rs ON rs.message_id=r.message_id AND rs.participant=r.participant WHERE r.participant = ? ORDER BY m.id LIMIT -1 OFFSET ?")
            .bind(participant).bind(sql_offset).fetch(&self.pool);
        while let Some((id, payload, revision, seen_revision, state)) = rows.try_next().await? {
            let mut item = json!({"id":id, "message":serde_json::from_str::<Message>(&payload)?});
            if include_state {
                item["recipient_state"] = json!(match state {
                    0 => "unread",
                    1 => "read",
                    2 => "handled",
                    _ => return Err(AppError::InvalidFrame),
                });
            }
            if show_seen {
                if let Some(revision) = revision {
                    item["operator_seen"] =
                        json!({"revision":revision,"seen_revision":seen_revision});
                }
            }
            if !page.push(item)? {
                return Ok(page.finish("messages", true));
            }
        }
        Ok(page.finish("messages", false))
    }

    async fn search_records(&self, query: String, after: Option<SearchCursor>) -> Result<Value> {
        if query.trim().is_empty()
            || query.chars().count() > 256
            || after.is_some_and(|cursor| cursor.id <= 0)
        {
            return Err(AppError::InvalidRequest);
        }
        let rank = after.map_or(-1_i64, |cursor| i64::from(cursor.kind.rank()));
        let id = after.map_or(0, |cursor| cursor.id);
        let mut rows: Vec<(i64, i64, String, String, String)> = sqlx::query_as(
            "SELECT kind, id, sender, body, context FROM (
               SELECT 0 AS kind, id, substr(json_extract(payload,'$.agent'),1,160) AS sender,
                 substr(json_extract(payload,'$.question'),1,160) AS body,
                 substr(coalesce(json_extract(payload,'$.context'),''),1,160) AS context
               FROM requests WHERE instr(lower(json_extract(payload,'$.agent')),lower(?1))>0
                 OR instr(lower(json_extract(payload,'$.question')),lower(?1))>0
                 OR instr(lower(coalesce(json_extract(payload,'$.explanation'),'')),lower(?1))>0
                 OR instr(lower(coalesce(json_extract(payload,'$.context'),'')),lower(?1))>0
                 OR instr(lower(coalesce(json_extract(payload,'$.action_detail'),'')),lower(?1))>0
                 OR instr(lower(coalesce(json_extract(payload,'$.activity'),'')),lower(?1))>0
                 OR instr(lower(coalesce(json_extract(payload,'$.reason'),'')),lower(?1))>0
                 OR EXISTS (SELECT 1 FROM json_each(json_extract(payload,'$.options')) WHERE instr(lower(value),lower(?1))>0)
                 OR instr(lower(coalesce(json_extract(answer,'$.value'),'')),lower(?1))>0
               UNION ALL
               SELECT 1, id, substr(json_extract(payload,'$.sender'),1,160),
                 substr(json_extract(payload,'$.body'),1,160),
                 substr(coalesce(json_extract(payload,'$.context'),''),1,160)
               FROM messages WHERE instr(lower(json_extract(payload,'$.sender')),lower(?1))>0
                 OR instr(lower(json_extract(payload,'$.body')),lower(?1))>0
                 OR instr(lower(coalesce(json_extract(payload,'$.context'),'')),lower(?1))>0
                 OR instr(lower(coalesce(json_extract(payload,'$.activity'),'')),lower(?1))>0
               UNION ALL
               SELECT 2, id, substr(json_extract(payload,'$.agent'),1,160),
                 substr(json_extract(payload,'$.work'),1,160),
                 substr(json_extract(payload,'$.result'),1,160)
               FROM completion_notices WHERE instr(lower(json_extract(payload,'$.agent')),lower(?1))>0
                 OR instr(lower(json_extract(payload,'$.work')),lower(?1))>0
                 OR instr(lower(json_extract(payload,'$.result')),lower(?1))>0
                 OR instr(lower(coalesce(json_extract(payload,'$.activity'),'')),lower(?1))>0
             ) WHERE kind > ?2 OR (kind = ?2 AND id > ?3) ORDER BY kind,id LIMIT 26",
        ).bind(&query).bind(rank).bind(id).fetch_all(&self.pool).await?;
        let more = rows.len() > 25;
        if more {
            rows.pop();
        }
        let kind = |value| match value {
            0 => Ok(HistoryKind::Decision),
            1 => Ok(HistoryKind::Message),
            2 => Ok(HistoryKind::Notice),
            _ => Err(AppError::InvalidFrame),
        };
        let next_after = if more {
            rows.last()
                .map(|row| -> Result<SearchCursor> {
                    Ok(SearchCursor {
                        kind: kind(row.0)?,
                        id: row.1,
                    })
                })
                .transpose()?
        } else {
            None
        };
        let items = rows.into_iter().map(|(rank, id, sender, body, context)| -> Result<Value> {
            Ok(json!({"kind": kind(rank)?, "id": id, "sender": sender, "body": body, "context": context}))
        }).collect::<Result<Vec<_>>>()?;
        Ok(json!({"items": items, "next_after": next_after}))
    }

    async fn search_messages(&self, query: String, after: i64) -> Result<Value> {
        if query.trim().is_empty() || query.chars().count() > 256 || after < 0 {
            return Err(AppError::InvalidRequest);
        }
        // Keyset pagination avoids duplicate earlier records when new messages arrive.
        // Return short previews, never the potentially near-limit message payloads.
        let mut rows: Vec<(i64, String, String, String)> = sqlx::query_as(
            "SELECT id, substr(json_extract(payload, '$.sender'), 1, 160), \
             substr(json_extract(payload, '$.body'), 1, 160), \
             substr(coalesce(json_extract(payload, '$.context'), ''), 1, 160) \
             FROM messages WHERE id > ? AND (\
             instr(lower(json_extract(payload, '$.body')), lower(?)) > 0 OR \
             instr(lower(json_extract(payload, '$.sender')), lower(?)) > 0 OR \
             instr(lower(coalesce(json_extract(payload, '$.context'), '')), lower(?)) > 0 OR \
             instr(lower(coalesce(json_extract(payload, '$.activity'), '')), lower(?)) > 0) \
             ORDER BY id LIMIT 26",
        )
        .bind(after)
        .bind(&query)
        .bind(&query)
        .bind(&query)
        .bind(&query)
        .fetch_all(&self.pool)
        .await?;
        let more = rows.len() > 25;
        if more {
            rows.pop();
        }
        let next_after = if more {
            rows.last().map(|row| row.0)
        } else {
            None
        };
        let items: Vec<Value> = rows.into_iter().map(|(id, sender, body, context)| {
            json!({"id": id, "sender": sender, "body": body, "context": context})
        }).collect();
        Ok(json!({"messages": items, "next_after": next_after}))
    }

    async fn notices_page(
        &self,
        include_dismissed: bool,
        offset: usize,
        include_seen: bool,
        include_order: bool,
    ) -> Result<Value> {
        let mut page = PageBuilder::new(offset);
        let Ok(sql_offset) = i64::try_from(offset) else {
            return Ok(page.finish("notices", false));
        };
        let mut tx = self.pool.begin().await?;
        Self::ensure_notice_order(&mut tx, include_dismissed).await?;
        let mut rows = sqlx::query_as::<_, (i64, String, bool, Option<i64>, Option<i64>, Option<i64>, i64)>("SELECT n.id, n.payload, n.dismissed, n.received_at, s.revision, s.seen_revision, o.version FROM completion_notices n LEFT JOIN operator_record_revisions s ON s.kind='notice' AND s.record_id=n.id JOIN notice_order o ON o.notice_id=n.id WHERE ? OR n.dismissed = 0 ORDER BY json_extract(n.payload, '$.priority') DESC, o.position, n.id LIMIT -1 OFFSET ?")
            .bind(include_dismissed).bind(sql_offset).fetch(&mut *tx);
        let mut more = false;
        while let Some((
            id,
            payload,
            dismissed,
            received_at,
            revision,
            seen_revision,
            order_version,
        )) = rows.try_next().await?
        {
            let mut item = json!({"id":id, "notice":serde_json::from_str::<CompletionNotice>(&payload)?, "dismissed":dismissed, "received_at":received_at});
            if include_seen {
                if let Some(revision) = revision {
                    item["operator_seen"] =
                        json!({"revision":revision,"seen_revision":seen_revision});
                }
            }
            if include_order {
                item["order_version"] = json!(order_version);
            }
            if !page.push(item)? {
                more = true;
                break;
            }
        }
        drop(rows);
        tx.commit().await?;
        Ok(page.finish("notices", more))
    }

    async fn list_page(
        &self,
        deferred: bool,
        offset: usize,
        include_newest: bool,
    ) -> Result<Value> {
        let mut page = PageBuilder::new(offset);
        let mut tx = self.pool.begin().await?;
        let newest_id: Option<i64> = if include_newest {
            sqlx::query_scalar("SELECT MAX(id) FROM requests")
                .fetch_one(&mut *tx)
                .await?
        } else {
            None
        };
        let mut more = false;
        if let Ok(sql_offset) = i64::try_from(offset) {
            let mut rows = sqlx::query_as::<_, (i64, String, Option<i64>, bool, Option<String>, Option<i64>, Option<i64>)>("SELECT r.id, r.payload, COALESCE(a.importance, min(5, COALESCE(p.priority,json_extract(r.payload,'$.importance'),0) + CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END)), COALESCE(a.deferred, 0), dp.project_id, p.priority, r.received_at FROM requests r LEFT JOIN request_attention a ON a.request_id = r.id LEFT JOIN decision_projects dp ON dp.request_id=r.id LEFT JOIN projects p ON p.id=dp.project_id WHERE r.answer IS NULL AND COALESCE(a.deferred, 0) = ? ORDER BY COALESCE(a.importance, min(5, COALESCE(p.priority,json_extract(r.payload,'$.importance'),0) + CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END)) DESC, r.id LIMIT -1 OFFSET ?")
            .bind(deferred).bind(sql_offset).fetch(&mut *tx);
            while let Some((
                id,
                payload,
                override_value,
                deferred,
                project_id,
                project_priority,
                received_at,
            )) = rows.try_next().await?
            {
                let request: DecisionRequest = serde_json::from_str(&payload)?;
                let importance = override_value
                    .map(|value| value as u8)
                    .or(project_priority.map(|value| value as u8))
                    .unwrap_or(request.importance);
                let item = serde_json::to_value(PendingRequest {
                    id,
                    received_at,
                    request,
                    importance,
                    deferred,
                    pending_count: None,
                    total_count: None,
                    due_count: None,
                    project_id,
                    project_description: None,
                    operator_seen: None,
                })?;
                if !page.push(item)? {
                    more = true;
                    break;
                }
            }
        }
        tx.commit().await?;
        let mut result = page.finish("requests", more);
        if include_newest {
            result
                .as_object_mut()
                .ok_or(AppError::InvalidFrame)?
                .insert("newest_id".into(), json!(newest_id));
        }
        Ok(result)
    }

    async fn inbox(&self, participant: String) -> Result<Value> {
        if participant.is_empty() {
            return Err(AppError::InvalidRequest);
        }
        let rows: Vec<(i64, String)> = sqlx::query_as("SELECT m.id, m.payload FROM messages m JOIN message_recipients r ON r.message_id = m.id WHERE r.participant = ? ORDER BY m.id")
            .bind(participant).fetch_all(&self.pool).await?;
        let messages = rows
            .into_iter()
            .map(|(id, payload)| -> Result<Value> {
                Ok(json!({"id": id, "message": serde_json::from_str::<Message>(&payload)?}))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(json!({"messages": messages}))
    }

    async fn list(&self, deferred: bool) -> Result<Value> {
        let rows: Vec<(i64, String, Option<i64>, bool, Option<String>, Option<i64>, Option<i64>)> = sqlx::query_as("SELECT r.id, r.payload, COALESCE(a.importance, min(5, COALESCE(p.priority,json_extract(r.payload,'$.importance'),0) + CASE WHEN dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1) THEN 1 ELSE 0 END)), COALESCE(a.deferred, 0), dp.project_id, p.priority, r.received_at FROM requests r LEFT JOIN request_attention a ON a.request_id = r.id LEFT JOIN decision_projects dp ON dp.request_id=r.id LEFT JOIN projects p ON p.id=dp.project_id WHERE r.answer IS NULL AND COALESCE(a.deferred, 0) = ?")
            .bind(deferred).fetch_all(&self.pool).await?;
        let mut requests = rows
            .into_iter()
            .map(
                |(
                    id,
                    payload,
                    override_value,
                    deferred,
                    project_id,
                    project_priority,
                    received_at,
                )|
                 -> Result<PendingRequest> {
                    let request: DecisionRequest = serde_json::from_str(&payload)?;
                    let importance = override_value
                        .map(|value| value as u8)
                        .or(project_priority.map(|value| value as u8))
                        .unwrap_or(request.importance);
                    Ok(PendingRequest {
                        id,
                        received_at,
                        request,
                        importance,
                        deferred,
                        pending_count: None,
                        total_count: None,
                        due_count: None,
                        project_id,
                        project_description: None,
                        operator_seen: None,
                    })
                },
            )
            .collect::<Result<Vec<_>>>()?;
        requests.sort_by_key(|item| (std::cmp::Reverse(item.importance), item.id));
        Ok(json!({"requests": requests}))
    }

    async fn set_importance(&self, id: i64, importance: u8) -> Result<Value> {
        if importance > 5 {
            return Err(AppError::InvalidRequest);
        }
        let mut tx = self.pool.begin().await?;
        let result = sqlx::query("INSERT INTO request_attention (request_id, importance) SELECT id, ? FROM requests WHERE id = ? AND answer IS NULL ON CONFLICT(request_id) DO UPDATE SET importance = excluded.importance")
            .bind(importance).bind(id).execute(&mut *tx).await?;
        if result.rows_affected() == 0 {
            return Err(AppError::RequestNotFound);
        }
        sqlx::query(
            "UPDATE decision_queue_positions SET version = version + 1 WHERE request_id = ?",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(json!({"id": id, "importance": importance}))
    }

    async fn clear_importance(&self, id: i64) -> Result<Value> {
        let mut tx = self.pool.begin().await?;
        let result = sqlx::query("UPDATE request_attention SET importance=NULL WHERE request_id=? AND EXISTS(SELECT 1 FROM requests WHERE id=? AND answer IS NULL)")
            .bind(id).bind(id).execute(&mut *tx).await?;
        if result.rows_affected() == 0 {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM requests WHERE id=? AND answer IS NULL)",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            if !exists {
                return Err(AppError::RequestNotFound);
            }
        }
        let (project_priority, submitted, boosted): (Option<i64>, String, bool) = sqlx::query_as("SELECT p.priority,r.payload,COALESCE(dp.project_id=(SELECT project_id FROM primary_objective WHERE singleton=1),0) FROM requests r LEFT JOIN decision_projects dp ON dp.request_id=r.id LEFT JOIN projects p ON p.id=dp.project_id WHERE r.id=? AND r.answer IS NULL")
            .bind(id).fetch_optional(&mut *tx).await?.ok_or(AppError::RequestNotFound)?;
        sqlx::query("UPDATE decision_queue_positions SET version=version+1 WHERE request_id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        let request: DecisionRequest = serde_json::from_str(&submitted)?;
        let importance = project_priority
            .map(|value| value as u8)
            .unwrap_or(request.importance)
            .saturating_add(u8::from(boosted))
            .min(5);
        Ok(json!({"id":id,"importance":importance,"inherited":true}))
    }

    async fn set_deferred(&self, id: i64, deferred: bool) -> Result<Value> {
        let mut tx = self.pool.begin().await?;
        let result = sqlx::query("INSERT INTO request_attention (request_id, deferred) SELECT id, ? FROM requests WHERE id = ? AND answer IS NULL ON CONFLICT(request_id) DO UPDATE SET deferred = excluded.deferred")
            .bind(deferred).bind(id).execute(&mut *tx).await?;
        if result.rows_affected() == 0 {
            return Err(AppError::RequestNotFound);
        }
        sqlx::query(
            "UPDATE decision_queue_positions SET version = version + 1 WHERE request_id = ?",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(json!({"id": id, "deferred": deferred}))
    }

    async fn get(&self, id: i64) -> Result<Value> {
        let row: Option<(Option<String>,)> =
            sqlx::query_as("SELECT answer FROM requests WHERE id = ?")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
        let answer = row
            .ok_or(AppError::RequestNotFound)?
            .0
            .map(|answer| serde_json::from_str::<Value>(&answer))
            .transpose()?;
        if answer
            .as_ref()
            .is_some_and(|answer| answer.get("type").and_then(Value::as_str) == Some("superseded"))
        {
            return Err(AppError::DecisionSuperseded);
        }
        Ok(json!({"id": id, "answer": answer}))
    }

    async fn answer(&self, id: i64, index: usize) -> Result<Value> {
        let row: Option<(String, Option<String>)> =
            sqlx::query_as("SELECT payload, answer FROM requests WHERE id = ?")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
        let (payload, existing_answer) = row.ok_or(AppError::RequestNotFound)?;
        if existing_answer.is_some() {
            return Err(AppError::AlreadyAnswered);
        }
        let request: DecisionRequest = serde_json::from_str(&payload)?;
        let value = request
            .options
            .get(index)
            .ok_or(AppError::InvalidOption)?
            .clone();
        let answer = serde_json::to_string(&SuggestedAnswer {
            answer_type: AnswerType::Suggested,
            index,
            value,
        })?;

        self.store_answer(id, answer).await
    }

    async fn answer_custom(&self, id: i64, value: String) -> Result<Value> {
        if value.is_empty() {
            return Err(AppError::InvalidOption);
        }
        let answer = serde_json::to_string(&CustomAnswer {
            answer_type: AnswerType::Custom,
            value,
        })?;
        self.store_answer(id, answer).await
    }

    async fn store_answer(&self, id: i64, answer: String) -> Result<Value> {
        // The conditional write is atomic even when multiple clients answer at once.
        let result = sqlx::query("UPDATE requests SET answer = ? WHERE id = ? AND answer IS NULL")
            .bind(answer)
            .bind(id)
            .execute(&self.pool)
            .await?;
        if result.rows_affected() != 1 {
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM requests WHERE id = ?)")
                    .bind(id)
                    .fetch_one(&self.pool)
                    .await?;
            return Err(if exists {
                AppError::AlreadyAnswered
            } else {
                AppError::RequestNotFound
            });
        }
        Ok(json!({"id": id}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Operation;

    #[tokio::test]
    async fn conditional_project_association_serializes_and_rolls_back(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory = std::env::temp_dir().join(format!(
            "aviary-association-conditional-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory)?;
        let storage = Storage::open(
            directory
                .join("state.sqlite")
                .to_str()
                .ok_or("invalid path")?,
        )
        .await?;
        for project in ["one", "two"] {
            storage.handle(serde_json::from_value(json!({"op":"create_project","id":project,"description":project,"status":"in_progress","priority":1}))?).await?;
        }
        let id = storage.handle(serde_json::from_value(json!({"op":"submit","request":{"identity":"conditional-association","agent":"agent","question":"Proceed?","options":[]}}))?).await?["id"].as_i64().ok_or("decision id")?;
        assert!(serde_json::from_value::<Operation>(
            json!({"op":"associate_decision_if","id":id,"project_id":"one"})
        )
        .is_err());
        assert!(serde_json::from_value::<Operation>(
            json!({"op":"associate_decision_if","id":id,"expected_project_id":null})
        )
        .is_err());
        let op = |expected: Value, target: Value| json!({"op":"associate_decision_if","id":id,"expected_project_id":expected,"project_id":target});
        assert!(storage
            .handle(serde_json::from_value(op(Value::Null, Value::Null))?)
            .await
            .is_err());
        let (one, two) = tokio::join!(
            storage.handle(serde_json::from_value(op(Value::Null, json!("one")))?),
            storage.handle(serde_json::from_value(op(Value::Null, json!("two")))?)
        );
        assert_ne!(one.is_ok(), two.is_ok());
        let error = if one.is_err() { one.err() } else { two.err() }.ok_or("missing error")?;
        assert!(matches!(error, AppError::StaleAssociation));
        let current: String =
            sqlx::query_scalar("SELECT project_id FROM decision_projects WHERE request_id=?")
                .bind(id)
                .fetch_one(&storage.pool)
                .await?;
        let version: i64 =
            sqlx::query_scalar("SELECT version FROM decision_queue_positions WHERE request_id=?")
                .bind(id)
                .fetch_one(&storage.pool)
                .await?;
        assert!(storage
            .handle(serde_json::from_value(op(
                json!(current),
                json!("missing")
            ))?)
            .await
            .is_err());
        sqlx::query("CREATE TRIGGER reject_association_version BEFORE UPDATE OF version ON decision_queue_positions BEGIN SELECT RAISE(ABORT, 'injected'); END").execute(&storage.pool).await?;
        assert!(storage
            .handle(serde_json::from_value(op(json!(current), Value::Null))?)
            .await
            .is_err());
        let restored: String =
            sqlx::query_scalar("SELECT project_id FROM decision_projects WHERE request_id=?")
                .bind(id)
                .fetch_one(&storage.pool)
                .await?;
        let after: i64 =
            sqlx::query_scalar("SELECT version FROM decision_queue_positions WHERE request_id=?")
                .bind(id)
                .fetch_one(&storage.pool)
                .await?;
        assert_eq!(restored, current);
        assert_eq!(after, version);
        sqlx::query("DROP TRIGGER reject_association_version")
            .execute(&storage.pool)
            .await?;
        let detached = storage
            .handle(serde_json::from_value(op(json!(current), Value::Null))?)
            .await?;
        assert_eq!(detached["id"], id);
        assert_eq!(detached["project_id"], Value::Null);
        assert_eq!(detached["compared"], true);
        let associated: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM decision_projects WHERE request_id=?")
                .bind(id)
                .fetch_one(&storage.pool)
                .await?;
        assert_eq!(associated, 0);
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn conditional_project_updates_reject_stale_and_roll_back_atomically(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-project-conditional-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let storage = Storage::open(path.to_str().ok_or("invalid path")?).await?;
        storage.handle(serde_json::from_value(json!({"op":"create_project","id":"p","description":"before","status":"in_progress","priority":1}))?).await?;
        let id = storage.handle(serde_json::from_value(json!({"op":"submit","request":{"identity":"conditional-decision","agent":"agent","question":"Proceed?","options":[]}}))?).await?["id"].as_i64().ok_or("decision id")?;
        storage.associate_decision(id, Some("p".into())).await?;
        let before: i64 =
            sqlx::query_scalar("SELECT version FROM decision_queue_positions WHERE request_id=?")
                .bind(id)
                .fetch_one(&storage.pool)
                .await?;
        let expected = json!({"description":"before","status":"in_progress","priority":1});
        let noop =
            json!({"op":"update_project_if","id":"p","expected":expected,"replacement":expected});
        assert!(storage.handle(serde_json::from_value(noop)?).await.is_err());
        let a = json!({"op":"update_project_if","id":"p","expected":expected,"replacement":{"description":"one","status":"blocked","priority":4}});
        let b = json!({"op":"update_project_if","id":"p","expected":expected,"replacement":{"description":"two","status":"completed","priority":3}});
        let (one, two) = tokio::join!(
            storage.handle(serde_json::from_value(a)?),
            storage.handle(serde_json::from_value(b)?)
        );
        assert_ne!(one.is_ok(), two.is_ok());
        let failure =
            if one.is_err() { one.err() } else { two.err() }.ok_or("missing stale result")?;
        assert!(matches!(failure, AppError::StaleProject));
        let current: (String, String, i64) =
            sqlx::query_as("SELECT description,status,priority FROM projects WHERE id='p'")
                .fetch_one(&storage.pool)
                .await?;
        let after: i64 =
            sqlx::query_scalar("SELECT version FROM decision_queue_positions WHERE request_id=?")
                .bind(id)
                .fetch_one(&storage.pool)
                .await?;
        assert_eq!(after, before + 1);
        sqlx::query("CREATE TRIGGER reject_conditional_version BEFORE UPDATE OF version ON decision_queue_positions BEGIN SELECT RAISE(ABORT, 'injected'); END").execute(&storage.pool).await?;
        let failing = json!({"op":"update_project_if","id":"p","expected":{"description":current.0,"status":current.1,"priority":current.2},"replacement":{"description":"rollback","status":"blocked","priority":2}});
        assert!(storage
            .handle(serde_json::from_value(failing)?)
            .await
            .is_err());
        let restored: (String, String, i64) =
            sqlx::query_as("SELECT description,status,priority FROM projects WHERE id='p'")
                .fetch_one(&storage.pool)
                .await?;
        assert_eq!(restored, current);
        let after_failure: i64 =
            sqlx::query_scalar("SELECT version FROM decision_queue_positions WHERE request_id=?")
                .bind(id)
                .fetch_one(&storage.pool)
                .await?;
        assert_eq!(after_failure, after);
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn attention_work_filters_latest_reports_before_pagination(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-attention-work-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let storage = Storage::open(path.to_str().ok_or("invalid path")?).await?;
        sqlx::query("INSERT INTO independent_work_reports(identity,work_key,description,status,update_text,reported_at) VALUES(?,?,?,?,?,?)")
            .bind("older-stale").bind("fresh-000").bind("old").bind("blocked").bind("old").bind(900_i64).execute(&storage.pool).await?;
        for n in 0..101 {
            let id = format!("fresh-{n:03}");
            sqlx::query("INSERT INTO independent_work_reports(identity,work_key,description,status,update_text,reported_at) VALUES(?,?,?,?,?,?)")
                .bind(format!("i-{n}")).bind(&id).bind("fresh").bind("in_progress").bind("working").bind(991_i64).execute(&storage.pool).await?;
            let payload = json!({"identity":id,"body":"shared"}).to_string();
            let work_id = sqlx::query("INSERT INTO shared_work(identity,payload) VALUES (?,?)")
                .bind(&id)
                .bind(payload)
                .execute(&storage.pool)
                .await?
                .last_insert_rowid();
            sqlx::query("INSERT INTO shared_work_reports(identity,work_id,owners,status,update_text,reported_at) VALUES(?,?,?,?,?,?)")
                .bind(format!("s-{n}")).bind(work_id).bind("[]").bind("in_progress").bind("working").bind(991_i64).execute(&storage.pool).await?;
        }
        for (key, status, timestamp) in [
            ("stale", "blocked", 990_i64),
            ("future", "in_progress", 1001),
            ("finished", "completed", 900),
        ] {
            sqlx::query("INSERT INTO independent_work_reports(identity,work_key,description,status,update_text,reported_at) VALUES(?,?,?,?,?,?)")
                .bind(format!("i-{key}")).bind(key).bind(key).bind(status).bind("report").bind(timestamp).execute(&storage.pool).await?;
        }
        sqlx::query("INSERT INTO shared_work(identity,payload) VALUES (?,?)")
            .bind("unknown")
            .bind(json!({"identity":"unknown","body":"unreported"}).to_string())
            .execute(&storage.pool)
            .await?;
        let operation = |independent| {
            serde_json::from_value(
                json!({"op":"attention_work_page","independent":independent,"as_of":1000,"stale_after":10}),
            )
        };
        let independent = storage.handle(operation(true)?).await?;
        assert_eq!(independent["items"].as_array().ok_or("items")?.len(), 2);
        assert_eq!(independent["items"][0]["work_key"], "future");
        assert_eq!(independent["items"][1]["work_key"], "stale");
        assert_eq!(independent["independent"], true);
        let shared = storage.handle(operation(false)?).await?;
        assert_eq!(shared["items"].as_array().ok_or("items")?.len(), 1);
        assert_eq!(shared["items"][0]["body"], "unreported");
        assert!(shared["items"][0]["reported_at"].is_null());
        sqlx::query("INSERT INTO independent_work_reports(identity,work_key,description,status,update_text,reported_at) VALUES(?,?,?,?,?,?)")
            .bind("unknown-state").bind("unknown-state").bind("work").bind(Option::<String>::None).bind("reported").bind(991_i64).execute(&storage.pool).await?;
        let blocked_id = sqlx::query("INSERT INTO shared_work(identity,payload) VALUES (?,?)")
            .bind("blocked-shared")
            .bind(json!({"identity":"blocked-shared","body":"blocked"}).to_string())
            .execute(&storage.pool)
            .await?
            .last_insert_rowid();
        sqlx::query("INSERT INTO shared_work_reports(identity,work_id,owners,status,update_text,reported_at) VALUES(?,?,?,?,?,?)")
            .bind("blocked-report").bind(blocked_id).bind("[]").bind("blocked").bind("reported").bind(991_i64).execute(&storage.pool).await?;
        let independent_states = storage
            .handle(serde_json::from_value(
                json!({"op":"attention_work_state_page","independent":true}),
            )?)
            .await?;
        assert_eq!(
            independent_states["items"].as_array().ok_or("items")?.len(),
            2
        );
        assert_eq!(independent_states["items"][0]["work_key"], "stale");
        assert_eq!(independent_states["items"][1]["work_key"], "unknown-state");
        let shared_states = storage
            .handle(serde_json::from_value(
                json!({"op":"attention_work_state_page","independent":false}),
            )?)
            .await?;
        assert_eq!(shared_states["items"].as_array().ok_or("items")?.len(), 2);
        assert_eq!(shared_states["items"][0]["body"], "unreported");
        assert_eq!(shared_states["items"][1]["body"], "blocked");
        assert!(storage
            .handle(serde_json::from_value(
                json!({"op":"attention_work_page","independent":true,"as_of":1000,"stale_after":0})
            )?)
            .await
            .is_err());
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn attention_projects_filter_before_pagination_and_keep_unknowns(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-attention-projects-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let storage = Storage::open(path.to_str().ok_or("invalid path")?).await?;
        for n in 0..101 {
            let id = format!("fresh-{n:03}");
            storage.handle(serde_json::from_value(json!({"op":"create_project","id":id,"description":"fresh","status":"in_progress","priority":5}))?).await?;
            sqlx::query("INSERT INTO project_work_reports(identity,project_id,owners,update_text,reported_at) VALUES(?,?,?, ?,?)")
                .bind(format!("report-{n}")).bind(id).bind("[]").bind("fresh").bind(991_i64).execute(&storage.pool).await?;
        }
        for n in 0..103 {
            storage.handle(serde_json::from_value(json!({"op":"create_project","id":format!("unknown-{n:03}"),"description":"needle","status":"blocked","priority":1}))?).await?;
        }
        for (id, state, timestamp) in [
            ("boundary", "blocked", 990_i64),
            ("future", "blocked", 1001),
            ("finished", "completed", 900),
        ] {
            storage.handle(serde_json::from_value(json!({"op":"create_project","id":id,"description":"needle","status":state,"priority":2}))?).await?;
            sqlx::query("INSERT INTO project_work_reports(identity,project_id,owners,update_text,reported_at) VALUES(?,?,?, ?,?)")
                .bind(format!("report-{id}")).bind(id).bind("[]").bind("report").bind(timestamp).execute(&storage.pool).await?;
        }
        let operation = |offset| {
            serde_json::from_value(
                json!({"op":"attention_projects_page","as_of":1000,"stale_after":10,"query":null,"offset":offset}),
            )
        };
        let first = storage.handle(operation(0)?).await?;
        assert_eq!(first["projects"].as_array().ok_or("projects")?.len(), 100);
        assert_eq!(first["next_offset"], 100);
        assert_eq!(first["projects"][0]["id"], "boundary");
        assert_eq!(first["projects"][1]["id"], "future");
        let second = storage.handle(operation(100)?).await?;
        assert_eq!(second["projects"].as_array().ok_or("projects")?.len(), 5);
        assert!(second["next_offset"].is_null());
        assert_eq!(first["as_of"], 1000);
        assert_eq!(first["stale_after"], 10);
        let searched = storage.handle(serde_json::from_value(json!({"op":"attention_projects_page","as_of":1000,"stale_after":10,"query":"boundary"}))?).await?;
        assert_eq!(searched["projects"].as_array().ok_or("projects")?.len(), 1);
        assert_eq!(searched["projects"][0]["id"], "boundary");
        let blocked = |offset| {
            serde_json::from_value(
                json!({"op":"blocked_projects_page","query":null,"offset":offset}),
            )
        };
        let first_blocked = storage.handle(blocked(0)?).await?;
        assert_eq!(
            first_blocked["projects"]
                .as_array()
                .ok_or("projects")?
                .len(),
            100
        );
        assert_eq!(first_blocked["projects"][0]["id"], "boundary");
        let last_blocked = storage.handle(blocked(100)?).await?;
        assert_eq!(
            last_blocked["projects"].as_array().ok_or("projects")?.len(),
            5
        );
        assert!(last_blocked["next_offset"].is_null());
        let searched_blocked = storage
            .handle(serde_json::from_value(
                json!({"op":"blocked_projects_page","query":"boundary"}),
            )?)
            .await?;
        assert_eq!(
            searched_blocked["projects"]
                .as_array()
                .ok_or("projects")?
                .len(),
            1
        );
        assert!(storage
            .handle(serde_json::from_value(
                json!({"op":"blocked_projects_page","query":"  "})
            )?)
            .await
            .is_err());
        assert!(storage
            .handle(serde_json::from_value(
                json!({"op":"attention_projects_page","as_of":-1,"stale_after":10})
            )?)
            .await
            .is_err());
        assert!(storage
            .handle(serde_json::from_value(
                json!({"op":"attention_projects_page","as_of":1000,"stale_after":0})
            )?)
            .await
            .is_err());
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn project_search_filters_before_pagination_and_preserves_scope(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-project-search-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let storage = Storage::open(path.to_str().ok_or("invalid path")?).await?;
        for n in 0..105 {
            storage.handle(serde_json::from_value(json!({"op":"create_project","id":format!("noise-{n:03}"),"description":"other","status":"in_progress","priority":5}))?).await?;
            storage.handle(serde_json::from_value(json!({"op":"create_project","id":format!("match-{n:03}"),"description":"Needle_%","status":"in_progress","priority":1}))?).await?;
        }
        storage.handle(serde_json::from_value(json!({"op":"create_project","id":"completed-match","description":"Needle_%","status":"completed","priority":2}))?).await?;
        let search = |offset| {
            serde_json::from_value(
                json!({"op":"search_projects","query":"NEEDLE_%","completed":false,"offset":offset}),
            )
        };
        let first = storage.handle(search(0)?).await?;
        assert_eq!(first["query"], "NEEDLE_%");
        assert_eq!(first["completed"], false);
        assert_eq!(
            first["projects"]
                .as_array()
                .ok_or("missing projects")?
                .len(),
            100
        );
        assert_eq!(first["projects"][0]["id"], "match-000");
        assert_eq!(first["next_offset"], 100);
        let second = storage.handle(search(100)?).await?;
        assert_eq!(
            second["projects"]
                .as_array()
                .ok_or("missing projects")?
                .len(),
            5
        );
        assert!(second["next_offset"].is_null());
        let completed = storage
            .handle(serde_json::from_value(
                json!({"op":"search_projects","query":"needle_%","completed":true}),
            )?)
            .await?;
        assert_eq!(completed["projects"][0]["id"], "completed-match");
        let by_id = storage
            .handle(serde_json::from_value(
                json!({"op":"search_projects","query":"MATCH-104"}),
            )?)
            .await?;
        assert_eq!(by_id["projects"][0]["id"], "match-104");
        assert!(storage
            .handle(serde_json::from_value(
                json!({"op":"search_projects","query":"  "})
            )?)
            .await
            .is_err());
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn revision_proposal_retains_content_and_retry_after_answer(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-proposal-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let storage = Storage::open(path.to_str().ok_or("invalid path")?).await?;
        storage.join_all("agent".into()).await?;
        let root = storage.handle(serde_json::from_value(json!({"op":"submit","request":{"identity":"original-proposal-test","agent":"agent","question":"Old?","context":"Original context","options":["old option"]}}))?).await?["id"].as_i64().ok_or("missing id")?;
        let proposal = json!({"question":"New?","explanation":"Why","context":"New context","action_detail":"Inspect","options":["yes","no"],"recommendation":1,"reason":"Safer"});
        let operation = json!({"op":"propose_decision_revision","identity":"proposal-test","decision_id":root,"recipient":"agent","proposal":proposal});
        let receipt = storage
            .handle(serde_json::from_value(operation.clone())?)
            .await?;
        let message_id = receipt["id"].as_i64().ok_or("missing message id")?;
        let inbox = storage.inbox("agent".into()).await?;
        let message = &inbox["messages"][0]["message"];
        let body = message["body"].as_str().ok_or("missing body")?;
        let content: Value = serde_json::from_str(
            body.strip_prefix("Aviary decision revision proposal v1:\n")
                .ok_or("missing marker")?,
        )?;
        assert_eq!(content, proposal);
        assert_eq!(message["expects_reply"], true);
        let wrong_kind = json!({"op":"request_clarification","identity":"proposal-test","decision_id":root,"recipient":"agent","body":body});
        assert!(storage
            .handle(serde_json::from_value(wrong_kind)?)
            .await
            .is_err());
        assert_eq!(
            storage.get_followup(message_id).await?["source"]["id"],
            root
        );
        storage.answer(root, 0).await?;
        assert_eq!(
            storage
                .handle(serde_json::from_value(operation.clone())?)
                .await?["id"],
            message_id
        );
        let mut conflict = operation.clone();
        conflict["proposal"]["question"] = json!("changed");
        assert!(storage
            .handle(serde_json::from_value(conflict)?)
            .await
            .is_err());
        let mut late = operation;
        late["identity"] = json!("proposal-too-late");
        assert!(storage.handle(serde_json::from_value(late)?).await.is_err());
        let original: String = sqlx::query_scalar("SELECT payload FROM requests WHERE id=?")
            .bind(root)
            .fetch_one(&storage.pool)
            .await?;
        let original: Value = serde_json::from_str(&original)?;
        assert_eq!(original["question"], "Old?");
        assert_eq!(original["context"], "Original context");
        let failed_root = storage.handle(serde_json::from_value(json!({"op":"submit","request":{"identity":"proposal-rollback-root","agent":"agent","question":"Rollback?","options":[]}}))?).await?["id"].as_i64().ok_or("missing root")?;
        sqlx::query("CREATE TRIGGER fail_proposal_link BEFORE INSERT ON message_followups BEGIN SELECT RAISE(ABORT, 'injected'); END").execute(&storage.pool).await?;
        let failed = json!({"op":"propose_decision_revision","identity":"proposal-rollback","decision_id":failed_root,"recipient":"agent","proposal":proposal});
        assert!(storage
            .handle(serde_json::from_value(failed.clone())?)
            .await
            .is_err());
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM submission_keys WHERE identity='proposal-rollback'",
        )
        .fetch_one(&storage.pool)
        .await?;
        assert_eq!(count, 0);
        sqlx::query("DROP TRIGGER fail_proposal_link")
            .execute(&storage.pool)
            .await?;
        assert!(storage
            .handle(serde_json::from_value(failed)?)
            .await
            .is_ok());
        for n in 0..8 {
            let request = json!({"op":"submit","request":{"identity":format!("race-root-{n}"),"agent":"agent","question":"Race?","options":["yes"]}});
            let id = storage.handle(serde_json::from_value(request)?).await?["id"]
                .as_i64()
                .ok_or("missing id")?;
            let action = json!({"op":"propose_decision_revision","identity":format!("race-proposal-{n}"),"decision_id":id,"recipient":"agent","proposal":proposal});
            let (proposed, answered) = tokio::join!(
                storage.handle(serde_json::from_value(action.clone())?),
                storage.answer(id, 0)
            );
            assert!(answered.is_ok());
            let count: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM submission_keys WHERE identity=?")
                    .bind(format!("race-proposal-{n}"))
                    .fetch_one(&storage.pool)
                    .await?;
            assert_eq!(count, i64::from(proposed.is_ok()));
            if let Ok(accepted) = proposed {
                assert_eq!(
                    storage.handle(serde_json::from_value(action)?).await?["id"],
                    accepted["id"]
                );
            }
        }
        storage.pool.close().await;
        let reopened = Storage::open(path.to_str().ok_or("invalid path")?).await?;
        assert_eq!(
            reopened.get_followup(message_id).await?["source"]["id"],
            root
        );
        assert_eq!(
            reopened.inbox("agent".into()).await?["messages"][0]["id"],
            message_id
        );
        reopened.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[test]
    fn near_limit_history_preserves_message_when_source_does_not_fit() -> Result<()> {
        let limit = crate::protocol::MAX_RESPONSE_BYTES as usize - 2048;
        let base = json!({"body": "x".repeat(limit - 60)}).to_string();
        let item = history_message(1, &base, None, Some("decision".into()), Some(2))?;
        assert_eq!(item["id"], 1);
        assert!(item.get("source").is_none());
        let mut page = PageBuilder::new(0);
        assert!(page.push(item)?);
        Ok(())
    }

    #[tokio::test]
    async fn missing_seen_metadata_does_not_hide_retained_records(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory = std::env::temp_dir().join(format!(
            "aviary-missing-seen-records-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        for operation in [
            json!({"op":"create_channel","channel":{"name":"team","members":["agent","operator"]}}),
            json!({"op":"submit","request":{"identity":"missing-seen-decision","agent":"agent","question":"Review","options":[]}}),
            json!({"op":"send_message","message":{"identity":"missing-seen-message","channel":"team","sender":"agent","target":{"kind":"participant","name":"operator"},"body":"message"}}),
        ] {
            storage.handle(serde_json::from_value(operation)?).await?;
        }
        storage.seed_legacy_notice(json!({"identity":"missing-seen-notice","agent":"agent","work":"work","result":"done"})).await?;
        let decision: i64 =
            sqlx::query_scalar("SELECT id FROM requests WHERE identity='missing-seen-decision'")
                .fetch_one(&storage.pool)
                .await?;
        let notice: i64 = sqlx::query_scalar(
            "SELECT id FROM completion_notices WHERE identity='missing-seen-notice'",
        )
        .fetch_one(&storage.pool)
        .await?;
        let message: i64 =
            sqlx::query_scalar("SELECT id FROM messages WHERE identity='missing-seen-message'")
                .fetch_one(&storage.pool)
                .await?;
        let received: i64 = sqlx::query_scalar("SELECT received_at FROM requests WHERE id=?")
            .bind(decision)
            .fetch_one(&storage.pool)
            .await?;
        storage.set_resurfacing_policy(Some(1), 5).await?;
        sqlx::query("DELETE FROM operator_record_revisions WHERE (kind='decision' AND record_id=?) OR (kind='notice' AND record_id=?) OR (kind='message' AND record_id=?)")
            .bind(decision).bind(notice).bind(message).execute(&storage.pool).await?;
        let queue = storage.grouped_decision_queue(0, true).await?;
        let grouped = storage.decision_group_page(decision, 0, true).await?;
        let resurfacing = storage
            .grouped_resurfacing_page(0, Some(received + 1), true)
            .await?;
        let notices = storage.notices_page(false, 0, true, true).await?;
        let inbox = storage.inbox_page("operator".into(), 0, true, true).await?;
        let pending = storage
            .pending_inbox_page("operator".into(), 0, true)
            .await?;
        for (page, field, id) in [
            (&queue, "requests", decision),
            (&grouped, "members", decision),
            (&resurfacing, "requests", decision),
            (&notices, "notices", notice),
            (&inbox, "messages", message),
            (&pending, "messages", message),
        ] {
            let items = page[field].as_array().ok_or("missing page")?;
            assert_eq!(items.len(), 1, "{page}");
            assert_eq!(items[0]["id"], id);
            assert!(items[0].get("operator_seen").is_none(), "{page}");
        }
        assert_eq!(inbox["messages"][0]["recipient_state"], "unread");
        assert_eq!(pending["messages"][0]["state"], "unread");
        for (kind, id) in [
            (HistoryKind::Decision, decision),
            (HistoryKind::Notice, notice),
            (HistoryKind::Message, message),
        ] {
            assert!(storage.operator_seen_state(kind, id).await.is_err());
            assert!(storage.mark_operator_seen(kind, id, 1).await.is_err());
        }
        for attention_only in [false, true] {
            assert!(
                matches!(storage.operator_review_page(None, attention_only).await, Err(AppError::Task(ref message)) if message.contains("metadata incomplete"))
            );
        }
        storage.pool.close().await;
        let reopened = Storage::open(database).await?;
        assert_eq!(
            reopened
                .inbox_page("operator".into(), 0, true, true)
                .await?["messages"][0]["id"],
            message
        );
        reopened.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn inspection_review_reports_missing_metadata_at_its_page(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-review-missing-page-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let mut ids = Vec::new();
        for index in 0..26 {
            let receipt = storage.handle(serde_json::from_value(json!({"op":"submit","request":{"identity":format!("review-page-{index}"),"agent":"agent","question":"Review","options":[]}}))?).await?;
            ids.push(receipt["id"].as_i64().ok_or("id")?);
        }
        sqlx::query("DELETE FROM operator_record_revisions WHERE kind='decision' AND record_id=?")
            .bind(ids[25])
            .execute(&storage.pool)
            .await?;
        for attention_only in [false, true] {
            let first = storage.operator_review_page(None, attention_only).await?;
            assert_eq!(first["items"].as_array().ok_or("items")?.len(), 25);
            assert_eq!(first["next_after"]["id"], ids[24]);
            let cursor = crate::protocol::SearchCursor {
                kind: HistoryKind::Decision,
                id: ids[24],
            };
            assert!(
                matches!(storage.operator_review_page(Some(cursor), attention_only).await, Err(AppError::Task(ref message)) if message.contains("metadata incomplete"))
            );
        }
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn inspection_review_pages_mixed_records_and_filters_seen(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-review-mixed-pages-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let mut ids = Vec::new();
        for index in 0..26 {
            let receipt = storage.handle(serde_json::from_value(json!({"op":"submit","request":{"identity":format!("mixed-review-{index}"),"agent":"agent","question":"Review","options":[]}}))?).await?;
            ids.push(receipt["id"].as_i64().ok_or("decision id")?);
        }
        storage.handle(serde_json::from_value(json!({"op":"create_channel","channel":{"name":"team","members":["a","b","operator"]}}))?).await?;
        let visible = storage.handle(serde_json::from_value(json!({"op":"send_message","message":{"identity":"mixed-visible","channel":"team","sender":"a","target":{"kind":"participant","name":"operator"},"body":"visible"}}))?).await?["id"].as_i64().ok_or("visible id")?;
        let hidden = storage.handle(serde_json::from_value(json!({"op":"send_message","message":{"identity":"mixed-hidden","channel":"team","sender":"a","target":{"kind":"participant","name":"b"},"body":"hidden"}}))?).await?["id"].as_i64().ok_or("hidden id")?;
        let notice = storage
            .seed_legacy_notice(
                json!({"identity":"mixed-notice","agent":"a","work":"work","result":"done"}),
            )
            .await?["id"]
            .as_i64()
            .ok_or("notice id")?;
        storage
            .mark_operator_seen(HistoryKind::Decision, ids[0], 1)
            .await?;
        storage
            .mark_operator_seen(HistoryKind::Decision, ids[1], 1)
            .await?;
        storage.set_importance(ids[1], 3).await?;
        let first = storage.operator_review_page(None, false).await?;
        assert_eq!(first["items"].as_array().ok_or("first page")?.len(), 25);
        assert_eq!(first["items"][0]["state"], "seen");
        assert_eq!(first["items"][1]["state"], "changed");
        assert_eq!(first["next_after"], json!({"kind":"decision","id":ids[24]}));
        let cursor = crate::protocol::SearchCursor {
            kind: HistoryKind::Decision,
            id: ids[24],
        };
        let second = storage.operator_review_page(Some(cursor), false).await?;
        let pairs = second["items"]
            .as_array()
            .ok_or("second page")?
            .iter()
            .map(|item| {
                (
                    item["kind"].as_str().expect("kind"),
                    item["id"].as_i64().expect("id"),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            pairs,
            vec![
                ("decision", ids[25]),
                ("message", visible),
                ("notice", notice)
            ]
        );
        assert!(!pairs.contains(&("message", hidden)));
        assert!(second["next_after"].is_null());
        let filtered = storage.operator_review_page(None, true).await?;
        assert_eq!(filtered["attention_filter_applied"], true);
        assert_eq!(filtered["items"][0]["id"], ids[1]);
        assert_eq!(filtered["items"][0]["state"], "changed");
        assert!(filtered["items"]
            .as_array()
            .ok_or("filtered items")?
            .iter()
            .all(|item| item["state"] != "seen"));
        assert_eq!(
            filtered["items"].as_array().ok_or("filtered items")?.len(),
            25
        );
        assert_eq!(
            filtered["next_after"],
            json!({"kind":"decision","id":ids[25]})
        );
        let cursor = crate::protocol::SearchCursor {
            kind: HistoryKind::Decision,
            id: ids[25],
        };
        let rest = storage.operator_review_page(Some(cursor), true).await?;
        assert_eq!(rest["items"].as_array().ok_or("rest")?.len(), 2);
        assert_eq!(rest["items"][0]["id"], visible);
        assert_eq!(rest["items"][1]["id"], notice);
        assert!(rest["next_after"].is_null());
        storage.pool.close().await;
        let reopened = Storage::open(database).await?;
        assert_eq!(
            reopened.operator_review_page(Some(cursor), true).await?,
            rest
        );
        reopened.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn inbox_cursor_replays_addressed_arrivals_after_storage_reopen(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-inbox-cursor-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        storage
            .handle(serde_json::from_value(
                json!({"op":"create_channel","channel":{"name":"team","members":["a","b","c"]}}),
            )?)
            .await?;
        let mut ids = Vec::new();
        for (identity, target) in [
            ("first", json!({"kind":"participant","name":"b"})),
            ("unrelated", json!({"kind":"participant","name":"c"})),
            ("group", json!({"kind":"group"})),
            ("last", json!({"kind":"participant","name":"b"})),
        ] {
            let response = storage.handle(serde_json::from_value(json!({"op":"send_message","message":{"identity":identity,"channel":"team","sender":"a","target":target,"body":identity}}))?).await?;
            ids.push(response["id"].as_i64().ok_or("missing message id")?);
        }
        assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
        // A recipient may handle the group message before a restarted waiter
        // resumes from its earlier durable position. State is independent of
        // the ordered replay cursor and of the other recipient.
        storage
            .set_message_state(ids[2], "b".into(), "handled".into())
            .await?;
        storage.pool.close().await;
        let reopened = Storage::open(database).await?;
        for (cursor, expected) in [
            (0, ids[0]),
            (ids[0], ids[2]),
            (ids[0], ids[2]),
            (ids[2], ids[3]),
        ] {
            assert_eq!(
                reopened.inbox_next("b".into(), cursor).await?["message"]["id"],
                expected
            );
        }
        assert_eq!(
            reopened.message_state(ids[2], "b".into()).await?["state"],
            "handled"
        );
        assert_eq!(
            reopened.message_state(ids[2], "c".into()).await?["state"],
            "unread"
        );
        assert!(reopened.inbox_next("b".into(), ids[3]).await?["message"].is_null());
        assert_eq!(
            reopened.inbox_next("c".into(), ids[0]).await?["message"]["id"],
            ids[1]
        );
        assert!(matches!(
            reopened.inbox_next("b".into(), -1).await,
            Err(AppError::InvalidRequest)
        ));
        reopened.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn known_agent_status_includes_documented_sources_without_duplicates(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-known-agent-sources-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        for operation in [
            json!({"op":"create_channel","channel":{"name":"team","members":["operator","channel-only","overlap"]}}),
            json!({"op":"submit","request":{"identity":"known-decision","agent":"request-only","question":"Review?","options":[]}}),
            json!({"op":"create_project","id":"known-project","description":"work","status":"in_progress","priority":1}),
            json!({"op":"report_project_work","identity":"known-work","project_id":"known-project","owners":["project-only","overlap"],"update":"working"}),
            json!({"op":"report_agent_status","identity":"known-status","agent":"report-only","status":"ready"}),
            json!({"op":"report_agent_status","identity":"known-overlap","agent":"overlap","status":"busy"}),
            json!({"op":"publish_capabilities","identity":"known-cap","kind":"participant","name":"capability-only","capabilities":["build"]}),
            json!({"op":"publish_capabilities","identity":"known-cap-withdrawn","kind":"participant","name":"capability-only","capabilities":[]}),
            json!({"op":"publish_capabilities","identity":"known-group-cap","kind":"group","name":"team","capabilities":["build"]}),
        ] {
            storage.handle(serde_json::from_value(operation)?).await?;
        }
        let work = serde_json::from_value(json!({"identity":"known-shared","body":"work"}))?;
        let work_id = storage.submit_work(work).await?["id"]
            .as_i64()
            .ok_or("missing work id")?;
        let claim = storage
            .claim_work(work_id, "past-claimant".into(), "known-claim".into())
            .await?;
        storage
            .release_work(
                work_id,
                "past-claimant".into(),
                claim["generation"].as_i64().ok_or("generation")?,
                "known-release".into(),
                false,
            )
            .await?;
        let active = storage
            .claim_work(
                work_id,
                "active-claimant".into(),
                "known-active-claim".into(),
            )
            .await?;
        assert_eq!(active["current"], true);
        storage.set_work_policy("multiple".into()).await?;
        let multi = storage
            .submit_work(serde_json::from_value(
                json!({"identity":"known-multi","body":"work"}),
            )?)
            .await?["id"]
            .as_i64()
            .ok_or("multi work id")?;
        let multi_claim = storage
            .claim_work(multi, "multi-claimant".into(), "known-multi-claim".into())
            .await?;
        storage
            .release_work(
                multi,
                "multi-claimant".into(),
                multi_claim["generation"].as_i64().ok_or("generation")?,
                "known-multi-release".into(),
                false,
            )
            .await?;
        storage
            .report_shared_work(
                "known-shared-report".into(),
                work_id,
                vec!["shared-only".into(), "overlap".into()],
                "in_progress".into(),
                "working".into(),
                None,
            )
            .await?;
        storage.handle(serde_json::from_value(json!({"op":"report_independent_work","identity":"known-independent","work_key":"independent","description":"work","owners":["independent-only","overlap"],"status":"in_progress","update":"working"}))?).await?;
        // Historical owners remain known even after later reports replace or omit them.
        storage
            .report_shared_work(
                "known-shared-later".into(),
                work_id,
                vec!["overlap".into()],
                "in_progress".into(),
                "continuing".into(),
                None,
            )
            .await?;
        storage.handle(serde_json::from_value(json!({"op":"report_independent_work","identity":"known-independent-later","work_key":"independent","description":"work","update":"continuing"}))?).await?;
        let expected = storage.agent_status_page(0).await?;
        let agents = expected["agents"].as_array().ok_or("missing agent page")?;
        assert_eq!(
            agents
                .iter()
                .map(|item| item["agent"].as_str().expect("agent label"))
                .collect::<Vec<_>>(),
            vec![
                "active-claimant",
                "capability-only",
                "channel-only",
                "independent-only",
                "multi-claimant",
                "overlap",
                "past-claimant",
                "project-only",
                "report-only",
                "request-only",
                "shared-only"
            ]
        );
        for item in agents {
            let agent = item["agent"].as_str().ok_or("missing agent label")?;
            match agent {
                "overlap" | "report-only" => {
                    assert!(item["reported_at"].as_i64().is_some());
                    assert_eq!(
                        item["status"],
                        if agent == "overlap" { "busy" } else { "ready" }
                    );
                }
                _ => assert!(item["status"].is_null() && item["reported_at"].is_null()),
            }
        }
        storage.pool.close().await;
        let reopened = Storage::open(database).await?;
        assert_eq!(reopened.agent_status_page(0).await?, expected);
        reopened.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn work_owner_status_pages_preserve_all_labels_and_reports(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-status-owner-pages-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let work = serde_json::from_value(json!({"identity":"page-shared","body":"work"}))?;
        let id = storage.submit_work(work).await?["id"]
            .as_i64()
            .ok_or("missing work id")?;
        let shared: Vec<String> = (0..60).map(|i| format!("agent-{i:03}")).collect();
        storage
            .report_shared_work(
                "page-report".into(),
                id,
                shared,
                "in_progress".into(),
                "working".into(),
                None,
            )
            .await?;
        let independent: Vec<String> = (55..105).map(|i| format!("agent-{i:03}")).collect();
        storage.handle(serde_json::from_value(json!({"op":"report_independent_work","identity":"page-independent","work_key":"pages","description":"work","owners":independent,"update":"working"}))?).await?;
        storage.handle(serde_json::from_value(json!({"op":"report_agent_status","identity":"page-status","agent":"agent-104","status":"ready"}))?).await?;
        let first = storage.agent_status_page(0).await?;
        let second = storage.agent_status_page(100).await?;
        assert_eq!(
            first["agents"]
                .as_array()
                .ok_or("missing first page")?
                .len(),
            100
        );
        assert_eq!(first["next_offset"], 100);
        assert_eq!(
            second["agents"]
                .as_array()
                .ok_or("missing second page")?
                .len(),
            5
        );
        assert!(second["next_offset"].is_null());
        let labels: Vec<_> = first["agents"]
            .as_array()
            .ok_or("missing first page")?
            .iter()
            .chain(second["agents"].as_array().ok_or("missing second page")?)
            .map(|item| item["agent"].as_str().expect("agent label").to_owned())
            .collect();
        assert_eq!(
            labels,
            (0..105)
                .map(|i| format!("agent-{i:03}"))
                .collect::<Vec<_>>()
        );
        assert_eq!(second["agents"][4]["status"], "ready");
        assert!(second["agents"][4]["reported_at"].as_i64().is_some());
        storage.pool.close().await;
        let reopened = Storage::open(database).await?;
        assert_eq!(reopened.agent_status_page(0).await?, first);
        assert_eq!(reopened.agent_status_page(100).await?, second);
        reopened.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn agent_status_uses_report_order_when_clock_moves_backward(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-status-clock-order-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let first = json!({"op":"report_agent_status","identity":"clock-status-1","agent":"alpha","status":"building"});
        let original = storage
            .handle(serde_json::from_value(first.clone())?)
            .await?;
        let second = json!({"op":"report_agent_status","identity":"clock-status-2","agent":"alpha","status":"blocked"});
        let latest = storage.handle(serde_json::from_value(second)?).await?;
        // Force a clock rollback independent of how quickly the two reports ran.
        sqlx::query("UPDATE agent_status_reports SET reported_at = CASE id WHEN ? THEN 200 ELSE 100 END WHERE id IN (?, ?)")
            .bind(original["id"].as_i64().ok_or("missing first id")?)
            .bind(original["id"].as_i64().ok_or("missing first id")?)
            .bind(latest["id"].as_i64().ok_or("missing second id")?)
            .execute(&storage.pool).await?;
        storage.pool.close().await;
        let storage = Storage::open(database).await?;
        let agents = storage.agent_status_page(0).await?;
        assert_eq!(
            agents["agents"],
            json!([{ "agent":"alpha", "status":"blocked", "reported_at":100 }])
        );
        let retry = storage
            .handle(serde_json::from_value(first.clone())?)
            .await?;
        assert_eq!(retry["id"], original["id"]);
        assert_eq!(retry["reported_at"], 200);
        let mut conflict = first;
        conflict["status"] = json!("changed");
        assert!(matches!(
            storage.handle(serde_json::from_value(conflict)?).await,
            Err(AppError::IdentityConflict)
        ));
        assert_eq!(storage.agent_status_page(0).await?, agents);
        sqlx::query("UPDATE agent_status_reports SET reported_at = 100 WHERE id = ?")
            .bind(original["id"].as_i64().ok_or("missing first id")?)
            .execute(&storage.pool)
            .await?;
        assert_eq!(storage.agent_status_page(0).await?, agents);
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn single_claim_recovery_rejects_a_replacement_and_retries_safely(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory = std::env::temp_dir().join(format!(
            "aviary-single-targeted-recovery-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let id = storage
            .submit_work(serde_json::from_value(
                json!({"identity":"target-work","body":"work"}),
            )?)
            .await?["id"]
            .as_i64()
            .ok_or("work id")?;
        let first = storage
            .claim_work(id, "a".into(), "target-claim-a".into())
            .await?["generation"]
            .as_i64()
            .ok_or("first generation")?;
        storage
            .release_work(id, "a".into(), first, "target-release-a".into(), false)
            .await?;
        let second = storage
            .claim_work(id, "b".into(), "target-claim-b".into())
            .await?["generation"]
            .as_i64()
            .ok_or("second generation")?;
        assert!(matches!(
            storage
                .recover_claim(id, "a".into(), first, "target-stale".into())
                .await,
            Err(AppError::IdentityConflict)
        ));
        let retained = storage.get_work(id).await?;
        assert_eq!(retained["claimant"], "b");
        assert_eq!(retained["generation"], second);
        sqlx::query("CREATE TRIGGER fail_targeted_recovery BEFORE INSERT ON shared_work_actions WHEN NEW.kind='recover_claim' BEGIN SELECT RAISE(ABORT, 'injected'); END")
            .execute(&storage.pool).await?;
        assert!(storage
            .recover_claim(id, "b".into(), second, "target-recover".into())
            .await
            .is_err());
        assert_eq!(storage.get_work(id).await?, retained);
        sqlx::query("DROP TRIGGER fail_targeted_recovery")
            .execute(&storage.pool)
            .await?;
        let receipt = storage
            .recover_claim(id, "b".into(), second, "target-recover".into())
            .await?;
        assert_eq!(receipt, json!({"id":id,"released":true}));
        let third = storage
            .claim_work(id, "c".into(), "target-claim-c".into())
            .await?["generation"]
            .as_i64()
            .ok_or("third generation")?;
        storage.pool.close().await;
        let reopened = Storage::open(database).await?;
        assert_eq!(
            reopened
                .recover_claim(id, "b".into(), second, "target-recover".into())
                .await?,
            receipt
        );
        assert!(matches!(
            reopened
                .recover_claim(id, "c".into(), third, "target-recover".into())
                .await,
            Err(AppError::IdentityConflict)
        ));
        let current = reopened.get_work(id).await?;
        assert_eq!(current["claimant"], "c");
        assert_eq!(current["generation"], third);
        reopened.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn concurrent_single_recovery_never_releases_replacement(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory = std::env::temp_dir().join(format!(
            "aviary-single-recovery-race-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        for round in 0..8 {
            let id = storage
                .submit_work(serde_json::from_value(
                    json!({"identity":format!("race-work-{round}"),"body":"work"}),
                )?)
                .await?["id"]
                .as_i64()
                .ok_or("work id")?;
            let generation = storage
                .claim_work(id, "a".into(), format!("race-claim-a-{round}"))
                .await?["generation"]
                .as_i64()
                .ok_or("generation")?;
            let recovery_id = format!("race-recover-{round}");
            let (recovery, (release, replacement)) = tokio::join!(
                storage.recover_claim(id, "a".into(), generation, recovery_id.clone()),
                async {
                    let release = storage
                        .release_work(
                            id,
                            "a".into(),
                            generation,
                            format!("race-release-{round}"),
                            false,
                        )
                        .await;
                    let replacement = storage
                        .claim_work(id, "b".into(), format!("race-claim-b-{round}"))
                        .await;
                    (release, replacement)
                }
            );
            assert_ne!(
                recovery.is_ok(),
                release.is_ok(),
                "exactly one action must retire the old claim"
            );
            if let Err(error) = release {
                assert!(matches!(error, AppError::IdentityConflict), "{error}");
            }
            let replacement = replacement?;
            let replacement_generation = replacement["generation"]
                .as_i64()
                .ok_or("replacement generation")?;
            match recovery {
                Ok(receipt) => assert_eq!(
                    storage
                        .recover_claim(id, "a".into(), generation, recovery_id)
                        .await?,
                    receipt
                ),
                Err(AppError::IdentityConflict) => assert!(matches!(
                    storage
                        .recover_claim(id, "a".into(), generation, recovery_id)
                        .await,
                    Err(AppError::IdentityConflict)
                )),
                Err(error) => return Err(error.into()),
            }
            let current = storage.get_work(id).await?;
            assert_eq!(current["claimant"], "b");
            assert_eq!(current["generation"], replacement_generation);
        }
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn shared_work_actions_retry_after_storage_reopen_in_both_policies(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        async fn reopen_and_retry(
            storage: Storage,
            database: &str,
            action: Value,
            conflict: Value,
        ) -> std::result::Result<(Storage, Value), Box<dyn std::error::Error>> {
            let receipt = storage
                .handle(serde_json::from_value(action.clone())?)
                .await?;
            let id = receipt["id"].as_i64().ok_or("missing work id")?;
            storage.pool.close().await;
            let storage = Storage::open(database).await?;
            assert_eq!(
                storage.handle(serde_json::from_value(action)?).await?,
                receipt
            );
            let before = storage.get_work(id).await?;
            assert!(matches!(
                storage.handle(serde_json::from_value(conflict)?).await,
                Err(AppError::IdentityConflict)
            ));
            assert_eq!(storage.get_work(id).await?, before);
            Ok((storage, receipt))
        }

        let directory =
            std::env::temp_dir().join(format!("aviary-work-action-reopen-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let mut storage = Storage::open(database).await?;
        for policy in ["single", "multiple"] {
            storage.set_work_policy(policy.into()).await?;
            let submission = json!({"op":"submit_work","work":{"identity":format!("{policy}-work"),"body":"work"}});
            let conflict = json!({"op":"submit_work","work":{"identity":format!("{policy}-work"),"body":"changed"}});
            let (next, receipt) = reopen_and_retry(storage, database, submission, conflict).await?;
            storage = next;
            let id = receipt["id"].as_i64().ok_or("missing work id")?;

            let claim = json!({"op":"claim_work","id":id,"participant":"agent","identity":format!("{policy}-claim")});
            let conflict = json!({"op":"claim_work","id":id,"participant":"other","identity":format!("{policy}-claim")});
            let (next, receipt) = reopen_and_retry(storage, database, claim, conflict).await?;
            storage = next;
            let generation = receipt["generation"].as_i64().ok_or("missing generation")?;
            let recovery = if policy == "single" {
                json!({"op":"recover_work","id":id,"identity":format!("{policy}-recover")})
            } else {
                json!({"op":"recover_claim","id":id,"participant":"agent","generation":generation,"identity":format!("{policy}-recover")})
            };
            let mut conflict = recovery.clone();
            if policy == "single" {
                conflict["id"] = json!(id + 1);
            } else {
                conflict["participant"] = json!("other");
            }
            let (next, _) = reopen_and_retry(storage, database, recovery, conflict).await?;
            storage = next;

            let receipt = storage
                .claim_work(id, "agent".into(), format!("{policy}-claim-release"))
                .await?;
            let generation = receipt["generation"].as_i64().ok_or("missing generation")?;
            let release = json!({"op":"release_work","id":id,"participant":"agent","generation":generation,"identity":format!("{policy}-release")});
            let mut conflict = release.clone();
            conflict["participant"] = json!("other");
            let (next, _) = reopen_and_retry(storage, database, release, conflict).await?;
            storage = next;

            let receipt = storage
                .claim_work(id, "agent".into(), format!("{policy}-claim-resolve"))
                .await?;
            let generation = receipt["generation"].as_i64().ok_or("missing generation")?;
            let resolve = json!({"op":"resolve_work","id":id,"participant":"agent","generation":generation,"identity":format!("{policy}-resolve"),"result":"done"});
            let mut conflict = resolve.clone();
            conflict["result"] = json!("changed");
            let (next, _) = reopen_and_retry(storage, database, resolve, conflict).await?;
            storage = next;
            assert_eq!(storage.get_work(id).await?["status"], "resolved");
        }
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn concurrent_recovery_and_replacement_preserve_other_claims(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-concurrent-recovery-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        storage.set_work_policy("multiple".into()).await?;
        let mut retained = Vec::new();
        for iteration in 0..16 {
            let work = serde_json::from_value(
                json!({"identity":format!("concurrent-work-{iteration}"),"body":"work"}),
            )?;
            let id = storage.submit_work(work).await?["id"]
                .as_i64()
                .ok_or("missing work id")?;
            let first = storage
                .claim_work(id, "a".into(), format!("claim-a-{iteration}"))
                .await?;
            let second = storage
                .claim_work(id, "b".into(), format!("claim-b-{iteration}"))
                .await?;
            let generation = first["generation"].as_i64().ok_or("missing generation")?;
            let recovery_id = format!("recover-a-{iteration}");
            let replacement_id = format!("claim-c-{iteration}");
            let (recovery, replacement) = tokio::join!(
                storage.recover_claim(id, "a".into(), generation, recovery_id.clone()),
                storage.claim_work(id, "c".into(), replacement_id.clone())
            );
            let recovery = recovery?;
            let replacement = replacement?;
            assert_eq!(
                storage
                    .recover_claim(id, "a".into(), generation, recovery_id)
                    .await?,
                recovery
            );
            assert_eq!(
                storage.claim_work(id, "c".into(), replacement_id).await?,
                replacement
            );
            assert_ne!(replacement["generation"], first["generation"]);
            assert!(matches!(
                storage
                    .resolve_work(
                        id,
                        "a".into(),
                        generation,
                        format!("stale-{iteration}"),
                        "done".into()
                    )
                    .await,
                Err(AppError::IdentityConflict)
            ));
            let item = storage.get_work(id).await?;
            let claims = item["claims"].as_array().ok_or("missing claims")?;
            assert!(claims.iter().any(|claim| claim["participant"] == "b"
                && claim["state"] == "active"
                && claim["generation"] == second["generation"]));
            assert!(claims.iter().any(|claim| claim["participant"] == "c"
                && claim["state"] == "active"
                && claim["generation"] == replacement["generation"]));
            assert!(storage.work_page(0).await?["items"]
                .as_array()
                .ok_or("missing page")?
                .iter()
                .any(|work| work["id"] == id));
            retained.push((id, item));
        }
        storage.pool.close().await;
        let reopened = Storage::open(database).await?;
        for (id, item) in retained {
            assert_eq!(reopened.get_work(id).await?, item);
        }
        reopened.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn recovering_one_claim_preserves_other_claims_and_discovery(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-recover-claim-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        storage.set_work_policy("multiple".into()).await?;
        let work = serde_json::from_value(json!({"identity":"recovery-work","body":"work"}))?;
        let id = storage.submit_work(work).await?["id"]
            .as_i64()
            .ok_or("missing work id")?;
        let first = storage.claim_work(id, "a".into(), "claim-a".into()).await?;
        let second = storage.claim_work(id, "b".into(), "claim-b".into()).await?;
        let generation = first["generation"].as_i64().ok_or("missing generation")?;
        storage
            .recover_claim(id, "a".into(), generation, "recover-a".into())
            .await?;
        let retried = storage.claim_work(id, "b".into(), "claim-b".into()).await?;
        assert_eq!(retried, second);
        let page = storage.work_page(0).await?;
        assert!(page["items"]
            .as_array()
            .ok_or("missing work page")?
            .iter()
            .any(|item| item["id"] == id && item["status"] == "claimed"));
        let replacement = storage.claim_work(id, "c".into(), "claim-c".into()).await?;
        assert_ne!(replacement["generation"], generation);
        assert!(matches!(
            storage
                .resolve_work(id, "a".into(), generation, "stale-a".into(), "done".into())
                .await,
            Err(AppError::IdentityConflict)
        ));
        let claims = storage.get_work(id).await?["claims"]
            .as_array()
            .ok_or("missing claims")?
            .clone();
        assert!(claims
            .iter()
            .any(|claim| claim["participant"] == "b" && claim["state"] == "active"));
        assert!(claims
            .iter()
            .any(|claim| claim["participant"] == "c" && claim["state"] == "active"));
        let second_generation = second["generation"].as_i64().ok_or("missing generation")?;
        let replacement_generation = replacement["generation"]
            .as_i64()
            .ok_or("missing generation")?;
        let partial = storage
            .resolve_work(
                id,
                "b".into(),
                second_generation,
                "finish-b".into(),
                "finished".into(),
            )
            .await?;
        assert_eq!(partial["resolved"], false);
        let recovery = storage
            .recover_claim(id, "c".into(), replacement_generation, "recover-c".into())
            .await?;
        assert_eq!(recovery["resolved"], true);
        let resolved = storage.get_work(id).await?;
        assert_eq!(resolved["status"], "resolved");
        assert!(resolved["claims"]
            .as_array()
            .ok_or("missing claims")?
            .iter()
            .any(|claim| {
                claim["participant"] == "b"
                    && claim["state"] == "completed"
                    && claim["result"] == "finished"
            }));
        assert!(matches!(
            storage
                .claim_work(id, "late".into(), "late-claim".into())
                .await,
            Err(AppError::IdentityConflict)
        ));
        assert!(matches!(
            storage
                .release_work(
                    id,
                    "c".into(),
                    replacement_generation,
                    "late-release".into(),
                    false
                )
                .await,
            Err(AppError::IdentityConflict)
        ));
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[test]
    fn oversized_lookahead_does_not_hide_previous_page() -> Result<()> {
        let mut page = PageBuilder::new(0);
        assert!(page.push(json!({"id": 1}))?);
        let oversized = json!({"data": "x".repeat(crate::protocol::MAX_RESPONSE_BYTES as usize)});
        assert!(!page.push(oversized.clone())?);
        let result = page.finish("items", true);
        assert_eq!(result["items"][0]["id"], 1);
        assert_eq!(result["next_offset"], 1);
        assert!(matches!(
            PageBuilder::new(1).push(oversized),
            Err(AppError::InvalidFrame)
        ));
        Ok(())
    }

    #[tokio::test]
    async fn independent_work_reports_preserve_unknowns_and_completion(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-independent-work-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let decision: DecisionRequest = serde_json::from_value(
            json!({"identity":"independent-decision","agent":"a","question":"Continue?","options":[]}),
        )?;
        let decision_id = storage.submit(decision).await?["id"]
            .as_i64()
            .ok_or("missing decision id")?;
        let first = json!({"op":"report_independent_work","identity":"independent-1","work_key":"research","description":"Research","update":"Started","decision_id":decision_id});
        let first_result = storage
            .handle(serde_json::from_value(first.clone())?)
            .await?;
        let page = storage.independent_work_page(0).await?;
        assert!(page["items"][0]["status"].is_null() && page["items"][0]["owners"].is_null());
        assert_eq!(page["items"][0]["pending_decision"], decision_id);
        let blocked = json!({"op":"report_independent_work","identity":"independent-2","work_key":"research","description":"Research","owners":["a","b"],"status":"blocked","update":"Waiting","decision_id":decision_id});
        storage.handle(serde_json::from_value(blocked)?).await?;
        assert_eq!(
            storage
                .handle(serde_json::from_value(first.clone())?)
                .await?,
            first_result
        );
        assert_eq!(
            storage.independent_work_page(0).await?["items"][0]["status"],
            "blocked"
        );
        let mut conflict = first.clone();
        conflict["update"] = json!("changed");
        assert!(storage
            .handle(serde_json::from_value(conflict)?)
            .await
            .is_err());
        storage.pool.close().await;
        let storage = Storage::open(database).await?;
        assert_eq!(
            storage.independent_work_page(0).await?["items"][0]["owners"],
            json!(["a", "b"])
        );
        storage.answer_custom(decision_id, "done".into()).await?;
        assert!(storage.independent_work_page(0).await?["items"][0]["pending_decision"].is_null());
        storage.handle(serde_json::from_value(json!({"op":"report_independent_work","identity":"independent-3","work_key":"research","description":"Research","status":"completed","update":"Finished"}))?).await?;
        assert!(storage.independent_work_page(0).await?["items"]
            .as_array()
            .ok_or("missing items")?
            .is_empty());
        assert_eq!(
            storage.handle(serde_json::from_value(first)?).await?,
            first_result
        );
        assert!(storage.independent_work_page(0).await?["items"]
            .as_array()
            .ok_or("missing items")?
            .is_empty());
        let invalid = json!({"op":"report_independent_work","identity":"reopen","work_key":"research","description":"Research","owners":[],"status":"in_progress","update":"Again"});
        assert!(storage
            .handle(serde_json::from_value(invalid)?)
            .await
            .is_err());
        let reopen = json!({"op":"report_independent_work","identity":"reopen","work_key":"research","description":"Research","owners":["a"],"status":"in_progress","update":"Again"});
        storage.handle(serde_json::from_value(reopen)?).await?;
        assert_eq!(
            storage.independent_work_page(0).await?["items"][0]["status"],
            "in_progress"
        );
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn independent_work_pages_exclude_completed_latest_reports(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-independent-pages-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let mut tx = storage.pool.begin().await?;
        for number in 0..102 {
            let key = format!("work-{number:03}");
            let identity = format!("report-{number:03}");
            sqlx::query("INSERT INTO independent_work_reports(identity,work_key,description,status,update_text) VALUES (?,?,?,'in_progress','started')")
                .bind(identity).bind(key).bind("work").execute(&mut *tx).await?;
        }
        sqlx::query("INSERT INTO independent_work_reports(identity,work_key,description,status,update_text) VALUES ('completed','work-050','work','completed','done')").execute(&mut *tx).await?;
        tx.commit().await?;
        let first = storage.independent_work_page(0).await?;
        let first_items = first["items"].as_array().ok_or("missing items")?;
        assert_eq!(first_items.len(), 100);
        assert_eq!(first["next_offset"], 100);
        assert!(first_items
            .iter()
            .all(|item| item["work_key"] != "work-050"));
        let second = storage.independent_work_page(100).await?;
        let second_items = second["items"].as_array().ok_or("missing items")?;
        assert_eq!(second_items.len(), 1);
        assert_eq!(
            second_items.first().ok_or("missing last item")?["work_key"],
            "work-101"
        );
        assert!(second["next_offset"].is_null());
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn independent_work_insertion_moves_item_across_page_boundary(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory = std::env::temp_dir().join(format!(
            "aviary-independent-boundary-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let storage = Storage::open(path.to_str().ok_or("database path is not UTF-8")?).await?;
        let mut tx = storage.pool.begin().await?;
        for number in 0..100 {
            let key = format!("m-{number:03}");
            sqlx::query("INSERT INTO independent_work_reports(identity,work_key,description,status,update_text) VALUES (?,?,?,'in_progress','started')")
                .bind(format!("report-{number:03}")).bind(key).bind("work").execute(&mut *tx).await?;
        }
        tx.commit().await?;
        let before = storage.independent_work_page(0).await?;
        assert_eq!(before["items"][99]["work_key"], "m-099");
        assert!(before["next_offset"].is_null());
        sqlx::query("INSERT INTO independent_work_reports(identity,work_key,description,status,update_text) VALUES ('inserted','a-new','work','in_progress','started')")
            .execute(&storage.pool).await?;
        let first = storage.independent_work_page(0).await?;
        assert_eq!(first["next_offset"], 100);
        assert_eq!(first["items"][99]["work_key"], "m-098");
        let second = storage.independent_work_page(100).await?;
        assert_eq!(second["items"][0]["work_key"], "m-099");
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn shared_work_reports_are_durable_and_not_inferred_from_claims(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-shared-report-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let work = serde_json::from_value(json!({"identity":"report-work","body":"Investigate"}))?;
        let id = storage.submit_work(work).await?["id"]
            .as_i64()
            .ok_or("missing work id")?;
        let decision = serde_json::from_value(
            json!({"identity":"report-decision","agent":"a","question":"Proceed?","options":[]}),
        )?;
        let decision_id = storage.submit(decision).await?["id"]
            .as_i64()
            .ok_or("missing decision id")?;
        let claim = storage
            .claim_work(id, "a".into(), "report-claim".into())
            .await?;
        let generation = claim["generation"].as_i64().ok_or("missing generation")?;
        let unknown = storage.shared_work_reports_page(0).await?;
        assert!(unknown["items"][0]["owners"].is_null() && unknown["items"][0]["status"].is_null());
        let first = storage
            .report_shared_work(
                "report-1".into(),
                id,
                vec!["a".into(), "b".into()],
                "blocked".into(),
                "Waiting".into(),
                Some(decision_id),
            )
            .await?;
        let second = storage
            .report_shared_work(
                "report-2".into(),
                id,
                vec!["a".into()],
                "in_progress".into(),
                "Continuing".into(),
                Some(decision_id),
            )
            .await?;
        assert_ne!(first["id"], second["id"]);
        assert_eq!(
            storage
                .report_shared_work(
                    "report-1".into(),
                    id,
                    vec!["a".into(), "b".into()],
                    "blocked".into(),
                    "Waiting".into(),
                    Some(decision_id)
                )
                .await?,
            first
        );
        assert!(storage
            .report_shared_work(
                "report-1".into(),
                id,
                vec!["a".into()],
                "blocked".into(),
                "Changed".into(),
                None
            )
            .await
            .is_err());
        assert!(storage
            .report_shared_work(
                "missing".into(),
                id,
                vec!["a".into()],
                "blocked".into(),
                "Waiting".into(),
                Some(99999)
            )
            .await
            .is_err());
        storage.pool.close().await;
        let storage = Storage::open(database).await?;
        let page = storage.shared_work_reports_page(0).await?;
        assert_eq!(page["items"][0]["update"], "Continuing");
        assert_eq!(page["items"][0]["pending_decision"], decision_id);
        storage.answer_custom(decision_id, "done".into()).await?;
        assert!(
            storage.shared_work_reports_page(0).await?["items"][0]["pending_decision"].is_null()
        );
        storage
            .resolve_work(
                id,
                "a".into(),
                generation,
                "report-resolve".into(),
                "done".into(),
            )
            .await?;
        assert!(storage.shared_work_reports_page(0).await?["items"]
            .as_array()
            .ok_or("missing items")?
            .is_empty());
        assert_eq!(
            storage
                .report_shared_work(
                    "report-1".into(),
                    id,
                    vec!["a".into(), "b".into()],
                    "blocked".into(),
                    "Waiting".into(),
                    Some(decision_id)
                )
                .await?,
            first
        );
        assert!(storage
            .report_shared_work(
                "new-after-resolution".into(),
                id,
                vec!["a".into()],
                "in_progress".into(),
                "late".into(),
                None
            )
            .await
            .is_err());
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn failed_shared_work_report_rolls_back_retry_identity(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory = std::env::temp_dir().join(format!(
            "aviary-shared-report-rollback-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let work = serde_json::from_value(json!({"identity":"rollback-work","body":"Work"}))?;
        let id = storage.submit_work(work).await?["id"]
            .as_i64()
            .ok_or("missing work id")?;
        sqlx::query("CREATE TRIGGER reject_shared_report BEFORE INSERT ON shared_work_reports BEGIN SELECT RAISE(ABORT,'forced report failure'); END").execute(&storage.pool).await?;
        assert!(storage
            .report_shared_work(
                "rollback-report".into(),
                id,
                vec!["a".into()],
                "blocked".into(),
                "Waiting".into(),
                None
            )
            .await
            .is_err());
        let keys: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM submission_keys WHERE identity='rollback-report'",
        )
        .fetch_one(&storage.pool)
        .await?;
        assert_eq!(keys, 0);
        assert!(storage.shared_work_reports_page(0).await?["items"][0]["status"].is_null());
        sqlx::query("DROP TRIGGER reject_shared_report")
            .execute(&storage.pool)
            .await?;
        let report = storage
            .report_shared_work(
                "rollback-report".into(),
                id,
                vec!["a".into()],
                "blocked".into(),
                "Waiting".into(),
                None,
            )
            .await?;
        assert!(report["id"].is_i64());
        assert_eq!(
            storage.shared_work_reports_page(0).await?["items"][0]["status"],
            "blocked"
        );
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn version_ten_upgrade_retains_claimed_work(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-v10-upgrade-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let work = serde_json::from_value(json!({"identity":"upgrade-work","body":"existing"}))?;
        let id = storage.submit_work(work).await?["id"]
            .as_i64()
            .ok_or("missing work id")?;
        let claim = storage
            .claim_work(id, "agent".into(), "upgrade-claim".into())
            .await?;
        sqlx::query("DROP TABLE independent_work_reports")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE shared_work_reports")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE decision_corrections")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE resurfacing_anchors")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE resurfacing_policy")
            .execute(&storage.pool)
            .await?;
        seen::remove_for_legacy_fixture(&storage.pool).await?;
        sqlx::query("DROP TABLE peer_followups")
            .execute(&storage.pool)
            .await?;
        sqlx::query("PRAGMA user_version = 10")
            .execute(&storage.pool)
            .await?;
        storage.pool.close().await;
        let storage = Storage::open(database).await?;
        let retained = storage.get_work(id).await?;
        assert_eq!(retained["claimant"], "agent");
        assert_eq!(retained["generation"], claim["generation"]);
        let page = storage.shared_work_reports_page(0).await?;
        assert_eq!(page["items"][0]["body"], "existing");
        assert!(page["items"][0]["owners"].is_null());
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn version_eleven_upgrade_retains_shared_reports(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-v11-upgrade-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let work = serde_json::from_value(json!({"identity":"v11-work","body":"existing"}))?;
        let id = storage.submit_work(work).await?["id"]
            .as_i64()
            .ok_or("missing work id")?;
        let report = storage
            .report_shared_work(
                "v11-report".into(),
                id,
                vec!["a".into()],
                "blocked".into(),
                "Waiting".into(),
                None,
            )
            .await?;
        sqlx::query("DROP TABLE independent_work_reports")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE decision_corrections")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE resurfacing_anchors")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE resurfacing_policy")
            .execute(&storage.pool)
            .await?;
        seen::remove_for_legacy_fixture(&storage.pool).await?;
        sqlx::query("DROP TABLE peer_followups")
            .execute(&storage.pool)
            .await?;
        sqlx::query("PRAGMA user_version = 11")
            .execute(&storage.pool)
            .await?;
        storage.pool.close().await;
        let storage = Storage::open(database).await?;
        assert_eq!(
            storage.shared_work_reports_page(0).await?["items"][0]["update"],
            "Waiting"
        );
        assert_eq!(
            storage
                .report_shared_work(
                    "v11-report".into(),
                    id,
                    vec!["a".into()],
                    "blocked".into(),
                    "Waiting".into(),
                    None
                )
                .await?,
            report
        );
        assert!(storage.independent_work_page(0).await?["items"]
            .as_array()
            .ok_or("missing items")?
            .is_empty());
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn shared_work_report_pages_are_bounded_and_cover_active_items(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-shared-report-pages-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let mut tx = storage.pool.begin().await?;
        for number in 0..101 {
            let identity = format!("page-work-{number}");
            let payload = json!({"identity":identity,"body":format!("Work {number}")}).to_string();
            sqlx::query("INSERT INTO shared_work(identity,payload) VALUES (?,?)")
                .bind(identity)
                .bind(payload)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        let first = storage.shared_work_reports_page(0).await?;
        assert_eq!(first["items"].as_array().ok_or("missing items")?.len(), 100);
        assert_eq!(first["next_offset"], 100);
        let second = storage.shared_work_reports_page(100).await?;
        assert_eq!(second["items"].as_array().ok_or("missing items")?.len(), 1);
        assert!(second["next_offset"].is_null());
        assert_ne!(first["items"][99]["id"], second["items"][0]["id"]);
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn project_update_rolls_back_if_queue_version_update_fails(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("aviary-project-atomic-{nonce}"));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let storage = Storage::open(path.to_str().ok_or("invalid path")?).await?;
        storage
            .save_project("p".into(), "before".into(), "in_progress".into(), 1, true)
            .await?;
        let request = serde_json::from_value(
            json!({"identity":"project-atomic","agent":"a","question":"Proceed?","options":[]}),
        )?;
        let id = storage.submit(request).await?["id"]
            .as_i64()
            .ok_or("decision id")?;
        storage.associate_decision(id, Some("p".into())).await?;
        let before: i64 =
            sqlx::query_scalar("SELECT version FROM decision_queue_positions WHERE request_id=?")
                .bind(id)
                .fetch_one(&storage.pool)
                .await?;
        sqlx::query("CREATE TRIGGER reject_queue_version BEFORE UPDATE OF version ON decision_queue_positions BEGIN SELECT RAISE(ABORT, 'injected'); END").execute(&storage.pool).await?;
        assert!(storage
            .save_project("p".into(), "after".into(), "blocked".into(), 5, false)
            .await
            .is_err());
        let project: (String, String, i64) =
            sqlx::query_as("SELECT description,status,priority FROM projects WHERE id='p'")
                .fetch_one(&storage.pool)
                .await?;
        assert_eq!(project, ("before".into(), "in_progress".into(), 1));
        let version: i64 =
            sqlx::query_scalar("SELECT version FROM decision_queue_positions WHERE request_id=?")
                .bind(id)
                .fetch_one(&storage.pool)
                .await?;
        assert_eq!(version, before);
        sqlx::query("DROP TRIGGER reject_queue_version")
            .execute(&storage.pool)
            .await?;
        storage
            .save_project("p".into(), "after".into(), "blocked".into(), 5, false)
            .await?;
        let version: i64 =
            sqlx::query_scalar("SELECT version FROM decision_queue_positions WHERE request_id=?")
                .bind(id)
                .fetch_one(&storage.pool)
                .await?;
        assert_eq!(version, before + 1);
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn resurfacing_preserves_pending_records_and_retry_anchor(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-resurfacing-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let request: DecisionRequest = serde_json::from_value(
            json!({"identity":"resurface-request","agent":"a","question":"Proceed?","options":[]}),
        )?;
        let id = storage.submit(request).await?["id"]
            .as_i64()
            .ok_or("missing id")?;
        sqlx::query("UPDATE requests SET received_at=100 WHERE id=?")
            .bind(id)
            .execute(&storage.pool)
            .await?;
        assert!(storage.resurfacing_page(0, Some(1000)).await?["requests"]
            .as_array()
            .ok_or("missing requests")?
            .is_empty());
        storage.set_resurfacing_policy(Some(60), 0).await?;
        assert_eq!(
            storage.resurfacing_page(0, Some(159)).await?["next_due_seconds"],
            1
        );
        assert_eq!(
            storage.resurfacing_page(0, Some(99)).await?["unknown_anchors"],
            1
        );
        assert_eq!(
            storage.resurfacing_page(0, Some(99)).await?["next_due_seconds"],
            1
        );
        assert_eq!(
            storage.resurfacing_page(0, Some(100)).await?["next_due_seconds"],
            60
        );
        assert!(storage.resurfacing_page(0, Some(160)).await?["next_due_seconds"].is_null());
        assert!(storage.resurfacing_page(0, Some(159)).await?["requests"]
            .as_array()
            .ok_or("missing requests")?
            .is_empty());
        assert_eq!(
            storage.resurfacing_page(0, Some(160)).await?["requests"][0]["id"],
            id
        );
        assert!(storage.resurfacing_page(0, Some(99)).await?["requests"]
            .as_array()
            .ok_or("missing requests")?
            .is_empty());
        storage.set_resurfacing_policy(Some(60), 0).await?;
        storage
            .acknowledge_resurfacing(id, "resurface-ack".into())
            .await?;
        let anchor: i64 =
            sqlx::query_scalar("SELECT anchor FROM resurfacing_anchors WHERE request_id=?")
                .bind(id)
                .fetch_one(&storage.pool)
                .await?;
        sqlx::query("UPDATE resurfacing_anchors SET anchor=? WHERE request_id=?")
            .bind(anchor - 1)
            .bind(id)
            .execute(&storage.pool)
            .await?;
        storage
            .acknowledge_resurfacing(id, "resurface-ack".into())
            .await?;
        let retained: i64 =
            sqlx::query_scalar("SELECT anchor FROM resurfacing_anchors WHERE request_id=?")
                .bind(id)
                .fetch_one(&storage.pool)
                .await?;
        assert_eq!(retained, anchor - 1);
        assert!(storage
            .acknowledge_resurfacing(id + 1, "resurface-ack".into())
            .await
            .is_err());
        assert!(
            storage.resurfacing_page(0, Some(retained + 59)).await?["requests"]
                .as_array()
                .ok_or("missing requests")?
                .is_empty()
        );
        assert_eq!(
            storage.resurfacing_page(0, Some(retained + 60)).await?["requests"][0]["id"],
            id
        );
        storage.defer_decision(id, "resurface-defer".into()).await?;
        let deferred_anchor: i64 =
            sqlx::query_scalar("SELECT anchor FROM resurfacing_anchors WHERE request_id=?")
                .bind(id)
                .fetch_one(&storage.pool)
                .await?;
        assert!(storage
            .resurfacing_page(0, Some(deferred_anchor + 59))
            .await?["requests"]
            .as_array()
            .ok_or("missing requests")?
            .is_empty());
        storage.defer_decision(id, "resurface-defer".into()).await?;
        assert_eq!(
            storage
                .resurfacing_page(0, Some(deferred_anchor + 60))
                .await?["requests"][0]["id"],
            id
        );
        storage.pool.close().await;
        let storage = Storage::open(database).await?;
        assert_eq!(storage.resurfacing_policy().await?["interval_seconds"], 60);
        assert_eq!(
            storage
                .resurfacing_page(0, Some(deferred_anchor + 60))
                .await?["requests"][0]["id"],
            id
        );
        assert!(storage.get(id).await?["answer"].is_null());
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn grouped_resurfacing_counts_due_members_without_changing_others(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-grouped-resurfacing-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let mut ids = Vec::new();
        for (index, received) in [100, 120, 100, 90].into_iter().enumerate() {
            let request: DecisionRequest = serde_json::from_value(
                json!({"identity":format!("group-resurface-{index}"),"agent":format!("agent-{index}"),"question":"Review?","options":[],"importance":if index == 2 {4} else {0}}),
            )?;
            let id = storage.submit(request).await?["id"]
                .as_i64()
                .ok_or("missing id")?;
            sqlx::query("UPDATE requests SET received_at=? WHERE id=?")
                .bind(received)
                .bind(id)
                .execute(&storage.pool)
                .await?;
            ids.push(id);
        }
        let first = *ids.first().ok_or("missing first")?;
        let second = *ids.get(1).ok_or("missing second")?;
        let answered = *ids.get(3).ok_or("missing answered")?;
        storage.answer_custom(answered, "done".into()).await?;
        storage.set_resurfacing_policy(Some(60), 0).await?;
        let page = storage
            .grouped_resurfacing_page(0, Some(160), false)
            .await?;
        assert_eq!(page["requests"][0]["id"], first);
        assert!(page["requests"][0].get("operator_seen").is_none());
        let revision = storage
            .operator_seen_state(HistoryKind::Decision, first)
            .await?["revision"]
            .as_i64()
            .ok_or("revision")?;
        storage
            .mark_operator_seen(HistoryKind::Decision, first, revision)
            .await?;
        let seen_page = storage.grouped_resurfacing_page(0, Some(160), true).await?;
        assert_eq!(
            seen_page["requests"][0]["operator_seen"]["seen_revision"],
            revision
        );
        assert_eq!(
            (
                page["requests"][0]["due_count"].as_i64(),
                page["requests"][0]["pending_count"].as_i64(),
                page["requests"][0]["total_count"].as_i64()
            ),
            (Some(1), Some(3), Some(4))
        );
        assert_eq!(page["next_due_seconds"], 20);
        let due = storage
            .grouped_resurfacing_page(0, Some(180), false)
            .await?;
        assert_eq!(due["requests"][0]["due_count"], 2);
        assert_eq!(
            storage.resurfacing_page(0, Some(180)).await?["requests"]
                .as_array()
                .ok_or("missing requests")?
                .len(),
            2
        );
        storage
            .acknowledge_resurfacing(first, "group-resurface-ack".into())
            .await?;
        storage
            .acknowledge_resurfacing(first, "group-resurface-ack".into())
            .await?;
        let remaining = storage
            .grouped_resurfacing_page(0, Some(180), false)
            .await?;
        assert_eq!(remaining["requests"][0]["id"], second);
        let remaining_seen = storage.grouped_resurfacing_page(0, Some(180), true).await?;
        assert_eq!(remaining_seen["requests"][0]["id"], second);
        assert!(remaining_seen["requests"][0]["operator_seen"]["seen_revision"].is_null());
        assert_eq!(remaining["requests"][0]["due_count"], 1);
        assert!(storage.get(first).await?["answer"].is_null());
        assert!(storage.get(second).await?["answer"].is_null());
        storage.pool.close().await;
        let storage = Storage::open(database).await?;
        let restored = storage
            .grouped_resurfacing_page(0, Some(180), false)
            .await?;
        assert_eq!(restored["requests"][0]["id"], second);
        assert_eq!(restored["requests"][0]["due_count"], 1);
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn grouped_resurfacing_pages_bound_large_distinct_groups(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-resurfacing-pages-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        for index in 0..3 {
            let request: DecisionRequest = serde_json::from_value(
                json!({"identity":format!("due-page-{index}"),"agent":"a","question":format!("Question {index}"),"options":[],"context":"x".repeat(350_000)}),
            )?;
            let id = storage.submit(request).await?["id"]
                .as_i64()
                .ok_or("missing id")?;
            sqlx::query("UPDATE requests SET received_at=100 WHERE id=?")
                .bind(id)
                .execute(&storage.pool)
                .await?;
        }
        storage.set_resurfacing_policy(Some(60), 0).await?;
        let first = storage
            .grouped_resurfacing_page(0, Some(160), false)
            .await?;
        assert_eq!(
            first["requests"]
                .as_array()
                .ok_or("missing requests")?
                .len(),
            2
        );
        assert_eq!(first["next_offset"], 2);
        let second = storage
            .grouped_resurfacing_page(2, Some(160), false)
            .await?;
        assert_eq!(
            second["requests"]
                .as_array()
                .ok_or("missing requests")?
                .len(),
            1
        );
        assert!(second["next_offset"].is_null());
        assert_ne!(first["requests"][0]["id"], second["requests"][0]["id"]);
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn version_thirteen_upgrade_preserves_answer_and_enables_corrections(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-correction-upgrade-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let request: DecisionRequest = serde_json::from_value(
            json!({"identity":"upgrade-correction-decision","agent":"a","question":"Proceed?","options":[]}),
        )?;
        let id = storage.submit(request.clone()).await?["id"]
            .as_i64()
            .ok_or("missing id")?;
        storage.answer_custom(id, "original".into()).await?;
        sqlx::query("DROP TABLE decision_corrections")
            .execute(&storage.pool)
            .await?;
        seen::remove_for_legacy_fixture(&storage.pool).await?;
        sqlx::query("DROP TABLE peer_followups")
            .execute(&storage.pool)
            .await?;
        sqlx::query("PRAGMA user_version = 13")
            .execute(&storage.pool)
            .await?;
        storage.pool.close().await;
        let storage = Storage::open(database).await?;
        assert_eq!(storage.submit(request).await?["id"], id);
        assert_eq!(storage.get(id).await?["answer"]["value"], "original");
        let correction = storage
            .submit_correction("upgrade-correction".into(), id, "revised".into())
            .await?;
        let correction_id = correction["id"].as_i64().ok_or("missing correction")?;
        assert_eq!(
            storage.get_correction(correction_id).await?["original_answer"]["value"],
            "original"
        );
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn receipt_times_survive_retries_and_restart(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-receipt-times-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let decision: DecisionRequest = serde_json::from_value(
            json!({"identity":"receipt-decision","agent":"a","question":"Proceed?","options":[]}),
        )?;
        let notice: CompletionNotice = serde_json::from_value(
            json!({"identity":"receipt-notice","agent":"a","work":"work","result":"done"}),
        )?;
        let decision_id = storage.submit(decision.clone()).await?["id"]
            .as_i64()
            .ok_or("missing id")?;
        let notice_id = storage.submit_notice(notice.clone()).await?["id"]
            .as_i64()
            .ok_or("missing id")?;
        let decision_time: Option<i64> =
            sqlx::query_scalar("SELECT received_at FROM requests WHERE id=?")
                .bind(decision_id)
                .fetch_one(&storage.pool)
                .await?;
        let notice_time: Option<i64> =
            sqlx::query_scalar("SELECT received_at FROM completion_notices WHERE id=?")
                .bind(notice_id)
                .fetch_one(&storage.pool)
                .await?;
        assert!(decision_time.is_some() && notice_time.is_some());
        sqlx::query("UPDATE requests SET received_at=100 WHERE id=?")
            .bind(decision_id)
            .execute(&storage.pool)
            .await?;
        sqlx::query("UPDATE completion_notices SET received_at=101 WHERE id=?")
            .bind(notice_id)
            .execute(&storage.pool)
            .await?;
        assert_eq!(storage.submit(decision).await?["id"], decision_id);
        assert_eq!(storage.submit_notice(notice).await?["id"], notice_id);
        storage.pool.close().await;
        let storage = Storage::open(database).await?;
        assert_eq!(
            storage.list_page(false, 0, false).await?["requests"][0]["received_at"],
            100
        );
        assert_eq!(
            storage.decision_queue(0).await?["requests"][0]["received_at"],
            100
        );
        assert_eq!(
            storage.notices_page(false, 0, false, false).await?["notices"][0]["received_at"],
            101
        );
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn version_nine_upgrade_preserves_decisions_and_notices(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-v9-upgrade-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let decision = serde_json::from_value(
            json!({"identity":"v9-d","agent":"a","question":"Old?","options":[]}),
        )?;
        let notice = serde_json::from_value(
            json!({"identity":"v9-n","agent":"a","work":"Old work","result":"done"}),
        )?;
        storage.submit(decision).await?;
        storage.submit_notice(notice).await?;
        // Construct the immediately preceding schema, including its real data.
        seen::remove_for_legacy_fixture(&storage.pool).await?;
        sqlx::query("ALTER TABLE requests DROP COLUMN received_at")
            .execute(&storage.pool)
            .await?;
        sqlx::query("ALTER TABLE completion_notices DROP COLUMN received_at")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE independent_work_reports")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE shared_work_reports")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE decision_corrections")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE resurfacing_anchors")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE resurfacing_policy")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE peer_followups")
            .execute(&storage.pool)
            .await?;
        sqlx::query("PRAGMA user_version = 9")
            .execute(&storage.pool)
            .await?;
        storage.pool.close().await;
        let upgraded = Storage::open(database).await?;
        let decisions = upgraded.list_page(false, 0, false).await?;
        let notices = upgraded.notices_page(false, 0, false, false).await?;
        assert_eq!(decisions["requests"][0]["request"]["identity"], "v9-d");
        assert!(decisions["requests"][0]["received_at"].is_null());
        assert_eq!(notices["notices"][0]["notice"]["identity"], "v9-n");
        assert!(notices["notices"][0]["received_at"].is_null());
        upgraded.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn receipt_migration_rolls_back_if_second_column_fails(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory =
            std::env::temp_dir().join(format!("aviary-v10-rollback-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        let decision = serde_json::from_value(
            json!({"identity":"rollback-d","agent":"a","question":"Retain?","options":[]}),
        )?;
        storage.submit(decision).await?;
        // Leave the notice column in place so the second ALTER fails.
        seen::remove_for_legacy_fixture(&storage.pool).await?;
        sqlx::query("ALTER TABLE requests DROP COLUMN received_at")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE decision_corrections")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE resurfacing_anchors")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE resurfacing_policy")
            .execute(&storage.pool)
            .await?;
        sqlx::query("DROP TABLE peer_followups")
            .execute(&storage.pool)
            .await?;
        sqlx::query("PRAGMA user_version = 9")
            .execute(&storage.pool)
            .await?;
        storage.pool.close().await;
        assert!(Storage::open(database).await.is_err());
        let inspect = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(SqliteConnectOptions::new().filename(database))
            .await?;
        let version: i64 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&inspect)
            .await?;
        let column: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pragma_table_info('requests') WHERE name='received_at'",
        )
        .fetch_one(&inspect)
        .await?;
        let retained: i64 =
            sqlx::query_scalar("SELECT count(*) FROM requests WHERE identity='rollback-d'")
                .fetch_one(&inspect)
                .await?;
        assert_eq!((version, column, retained), (9, 0, 1));
        inspect.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn pooled_connections_use_wal_and_full_synchronous(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory = std::env::temp_dir().join(format!("aviary-pragmas-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let database_path = directory.join("state.sqlite");
        let database = database_path.to_str().ok_or("database path is not UTF-8")?;
        // Start with a pre-existing database in rollback-journal mode.
        let original = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(database)
                    .create_if_missing(true)
                    .journal_mode(SqliteJournalMode::Delete)
                    .synchronous(SqliteSynchronous::Off),
            )
            .await?;
        sqlx::query("CREATE TABLE preserved (value TEXT NOT NULL)")
            .execute(&original)
            .await?;
        sqlx::query("INSERT INTO preserved (value) VALUES ('existing')")
            .execute(&original)
            .await?;
        original.close().await;

        for _ in 0..2 {
            let storage = Storage::open(database).await?;
            // Hold all five simultaneously so the pool must initialize five
            // distinct connections rather than reusing one checked connection.
            let mut connections = Vec::new();
            for _ in 0..5 {
                connections.push(storage.pool.acquire().await?);
            }
            for connection in &mut connections {
                let journal: String = sqlx::query_scalar("PRAGMA journal_mode")
                    .fetch_one(&mut **connection)
                    .await?;
                let synchronous: i64 = sqlx::query_scalar("PRAGMA synchronous")
                    .fetch_one(&mut **connection)
                    .await?;
                let value: String = sqlx::query_scalar("SELECT value FROM preserved")
                    .fetch_one(&mut **connection)
                    .await?;
                assert_eq!(journal.to_lowercase(), "wal");
                assert_eq!(synchronous, 2); // SQLite FULL
                assert_eq!(value, "existing");
            }
            drop(connections);
            storage.pool.close().await;
        }
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn opens_existing_prototype_database(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory = std::env::temp_dir().join(format!("aviary-legacy-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let database_path = directory.join("legacy.sqlite");
        let options = SqliteConnectOptions::new()
            .filename(&database_path)
            .create_if_missing(true);
        let legacy_pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await?;
        sqlx::query("CREATE TABLE requests (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, payload TEXT NOT NULL, answer TEXT)")
            .execute(&legacy_pool).await?;
        sqlx::query("CREATE TABLE completion_notices (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, payload TEXT NOT NULL, dismissed INTEGER NOT NULL DEFAULT 0)")
            .execute(&legacy_pool).await?;
        let notice_payload =
            r#"{"identity":"legacy-notice","agent":"agent","work":"old","result":"done"}"#;
        sqlx::query("INSERT INTO completion_notices(identity,payload) VALUES ('legacy-notice', ?)")
            .bind(notice_payload)
            .execute(&legacy_pool)
            .await?;
        let payload = r#"{"identity":"legacy","agent":"agent","question":"Proceed?","options":["Yes"],"recommendation":0,"reason":"Ready"}"#;
        sqlx::query(
            "INSERT INTO requests (id, identity, payload, answer) VALUES (7, 'legacy', ?, NULL)",
        )
        .bind(payload)
        .execute(&legacy_pool)
        .await?;
        legacy_pool.close().await;

        let storage =
            Storage::open(database_path.to_str().ok_or("database path is not UTF-8")?).await?;
        let retained_decision: (i64, String, String) =
            sqlx::query_as("SELECT id,identity,payload FROM requests WHERE id=7")
                .fetch_one(&storage.pool)
                .await?;
        assert_eq!(retained_decision, (7, "legacy".into(), payload.into()));
        let retained_notice: (String, String) = sqlx::query_as(
            "SELECT identity,payload FROM completion_notices WHERE identity='legacy-notice'",
        )
        .fetch_one(&storage.pool)
        .await?;
        assert_eq!(
            retained_notice,
            ("legacy-notice".into(), notice_payload.into())
        );
        let requests = storage.handle(Operation::List).await?;
        assert_eq!(requests["requests"][0]["id"], 7);
        assert!(requests["requests"][0]["received_at"].is_null());
        let notices = storage.notices_page(false, 0, false, false).await?;
        assert!(notices["notices"][0]["received_at"].is_null());
        storage
            .handle(Operation::Answer { id: 7, index: 0 })
            .await?;
        let response = storage.handle(Operation::Get { id: 7 }).await?;
        assert_eq!(response["answer"]["value"], "Yes");
        storage.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn concurrent_openers_apply_legacy_migration_once(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("aviary-concurrent-migration-{nonce}"));
        std::fs::create_dir_all(&directory)?;
        let database_path = directory.join("legacy.sqlite");
        let database = database_path.to_str().ok_or("database path is not UTF-8")?;
        let legacy = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(database)
                    .create_if_missing(true),
            )
            .await?;
        sqlx::query("CREATE TABLE requests (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, payload TEXT NOT NULL, answer TEXT)")
            .execute(&legacy).await?;
        let payload = r#"{"identity":"legacy-race","agent":"agent","question":"Proceed?","options":["Yes"],"recommendation":0,"reason":"Ready"}"#;
        sqlx::query("INSERT INTO requests (id, identity, payload) VALUES (12, 'legacy-race', ?)")
            .bind(payload)
            .execute(&legacy)
            .await?;
        legacy.close().await;

        let (first, second) = tokio::join!(Storage::open(database), Storage::open(database));
        let first = first?;
        let second = second?;
        let version: i64 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&first.pool)
            .await?;
        let keys: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM submission_keys WHERE identity = 'legacy-race'",
        )
        .fetch_one(&first.pool)
        .await?;
        let positions: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM decision_queue_positions WHERE request_id = 12",
        )
        .fetch_one(&second.pool)
        .await?;
        assert_eq!(version, 32);
        assert_eq!(keys, 1);
        assert_eq!(positions, 1);
        let (a, b) = tokio::join!(first.join_all("a".into()), second.join_all("b".into()));
        a?;
        b?;
        first
            .create_channel(Channel {
                name: "all".into(),
                members: vec!["operator".into(), "a".into(), "b".into()],
            })
            .await?;
        first.pool.close().await;
        second.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn failed_migration_rolls_back_schema_and_version(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("aviary-migration-rollback-{nonce}"));
        std::fs::create_dir_all(&directory)?;
        let database_path = directory.join("legacy.sqlite");
        let database = database_path.to_str().ok_or("database path is not UTF-8")?;
        let legacy = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(database)
                    .create_if_missing(true),
            )
            .await?;
        sqlx::query("CREATE TABLE requests (id INTEGER PRIMARY KEY, identity TEXT NOT NULL UNIQUE, payload TEXT NOT NULL, answer TEXT)")
            .execute(&legacy).await?;
        sqlx::query("CREATE TABLE submission_keys (identity TEXT PRIMARY KEY, kind TEXT NOT NULL, payload TEXT NOT NULL, record_id INTEGER)")
            .execute(&legacy).await?;
        let payload = r#"{"identity":"legacy-rollback","agent":"agent","question":"Proceed?","options":["Yes"],"recommendation":0,"reason":"Ready"}"#;
        sqlx::query(
            "INSERT INTO requests (id, identity, payload) VALUES (13, 'legacy-rollback', ?)",
        )
        .bind(payload)
        .execute(&legacy)
        .await?;
        sqlx::query("CREATE TRIGGER reject_backfill BEFORE INSERT ON submission_keys BEGIN SELECT RAISE(ABORT, 'forced migration failure'); END")
            .execute(&legacy)
            .await?;
        legacy.close().await;

        assert!(Storage::open(database).await.is_err());
        let check = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(SqliteConnectOptions::new().filename(database))
            .await?;
        let version: i64 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&check)
            .await?;
        let channels: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'channels'",
        )
        .fetch_one(&check)
        .await?;
        assert_eq!(version, 0);
        assert_eq!(channels, 0);
        sqlx::query("DROP TRIGGER reject_backfill")
            .execute(&check)
            .await?;
        check.close().await;

        let recovered = Storage::open(database).await?;
        let request_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM requests WHERE id = 13")
            .fetch_one(&recovered.pool)
            .await?;
        assert_eq!(request_count, 1);
        recovered.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }
    #[tokio::test]
    async fn handled_followup_reply_links_history_in_both_directions(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let directory = std::env::temp_dir().join(format!(
            "aviary-handled-followup-history-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("state.sqlite");
        let database = path.to_str().ok_or("database path is not UTF-8")?;
        let storage = Storage::open(database).await?;
        storage
            .handle(serde_json::from_value(
                json!({"op":"join_all","participant":"agent"}),
            )?)
            .await?;
        let decision = storage.handle(serde_json::from_value(json!({"op":"submit","request":{"identity":"hist-d","agent":"agent","question":"Question","options":[]}}))?).await?["id"].as_i64().ok_or("decision id")?;
        let notice = storage
            .seed_legacy_notice(
                json!({"identity":"hist-n","agent":"agent","work":"Work","result":"Done"}),
            )
            .await?["id"]
            .as_i64()
            .ok_or("notice id")?;
        let mut links = Vec::new();
        for (kind, source_id, name) in [
            (HistoryKind::Decision, decision, "decision"),
            (HistoryKind::Notice, notice, "notice"),
        ] {
            let followup = storage.handle(serde_json::from_value(json!({"op":"send_followup","identity":format!("hist-{name}-followup"),"kind":name,"source_id":source_id,"recipient":"agent","body":"Followup"}))?).await?["id"].as_i64().ok_or("followup id")?;
            let handling = json!({"op":"handle_message","identity":format!("hist-{name}-handling"),"id":followup,"participant":"agent","reply":"Handled"});
            let receipt = storage
                .handle(serde_json::from_value(handling.clone())?)
                .await?;
            let reply = receipt["reply_id"].as_i64().ok_or("reply id")?;
            links.push((kind, source_id, reply));
            assert_eq!(
                storage.handle(serde_json::from_value(handling)?).await?,
                receipt
            );
            for (root_kind, root_id) in [
                (kind, source_id),
                (HistoryKind::Message, followup),
                (HistoryKind::Message, reply),
            ] {
                let timeline = storage
                    .activity_timeline_page(root_kind, root_id, 0, false, false, false, false)
                    .await?;
                let items = timeline["items"].as_array().ok_or("timeline items")?;
                assert_eq!(items.len(), 3, "{timeline}");
                assert!(
                    items
                        .iter()
                        .any(|item| item["kind"] == name && item["record"]["id"] == source_id),
                    "{timeline}"
                );
                assert!(
                    items
                        .iter()
                        .any(|item| item["kind"] == "message" && item["record"]["id"] == followup),
                    "{timeline}"
                );
                assert!(
                    items
                        .iter()
                        .any(|item| item["kind"] == "message" && item["record"]["id"] == reply),
                    "{timeline}"
                );
            }
            for history in [
                storage.history(kind, source_id).await?,
                storage.history(HistoryKind::Message, reply).await?,
            ] {
                let source_field = if name == "decision" {
                    "decisions"
                } else {
                    "outcomes"
                };
                assert!(
                    history[source_field]
                        .as_array()
                        .ok_or("history source")?
                        .iter()
                        .any(|item| item["id"] == source_id),
                    "{history}"
                );
                assert!(
                    history["messages"]
                        .as_array()
                        .ok_or("history messages")?
                        .iter()
                        .any(|item| item["id"] == reply),
                    "{history}"
                );
            }
            let section = if name == "decision" {
                HistorySection::Decisions
            } else {
                HistorySection::Outcomes
            };
            let source_page = storage
                .history_page(HistoryKind::Message, reply, section, 0, false)
                .await?;
            let source_field = if name == "decision" {
                "decisions"
            } else {
                "outcomes"
            };
            assert!(
                source_page[source_field]
                    .as_array()
                    .ok_or("source page")?
                    .iter()
                    .any(|item| item["id"] == source_id),
                "{source_page}"
            );
            let message_page = storage
                .history_page(kind, source_id, HistorySection::Messages, 0, false)
                .await?;
            assert!(
                message_page["messages"]
                    .as_array()
                    .ok_or("message page")?
                    .iter()
                    .any(|item| item["id"] == reply),
                "{message_page}"
            );
        }
        storage.pool.close().await;
        let reopened = Storage::open(database).await?;
        for (kind, source_id, reply) in links {
            let page = reopened
                .history_page(kind, source_id, HistorySection::Messages, 0, false)
                .await?;
            assert!(page["messages"]
                .as_array()
                .ok_or("reopened messages")?
                .iter()
                .any(|item| item["id"] == reply));
        }
        reopened.pool.close().await;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }
}
