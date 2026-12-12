//! Bounded source counts and explicit operator feedback.

use super::{PageBuilder, Storage};
use crate::error::{AppError, Result};
use futures_util::TryStreamExt;
use serde_json::{json, Value};

impl Storage {
    pub(super) async fn set_source_feedback(
        &self,
        identity: String,
        source: String,
        unhelpful: bool,
        note: String,
    ) -> Result<Value> {
        if identity.trim().is_empty()
            || identity.len() > 256
            || source.trim().is_empty()
            || source.len() > 256
            || note.len() > 4096
            || (unhelpful && note.trim().is_empty())
        {
            return Err(AppError::InvalidRequest);
        }
        let payload =
            serde_json::to_string(&json!({"source":source,"unhelpful":unhelpful,"note":note}))?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity,kind,payload) VALUES (?, 'source_feedback', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        let id = if inserted {
            let id = sqlx::query(
                "INSERT INTO source_feedback(identity,source,unhelpful,note) VALUES (?,?,?,?)",
            )
            .bind(&identity)
            .bind(&source)
            .bind(unhelpful)
            .bind(&note)
            .execute(&mut *tx)
            .await?
            .last_insert_rowid();
            sqlx::query("UPDATE submission_keys SET record_id=? WHERE identity=?")
                .bind(id)
                .bind(&identity)
                .execute(&mut *tx)
                .await?;
            id
        } else {
            Self::retry_id(&mut tx, &identity, "source_feedback", &payload).await?
        };
        let recorded_at: i64 =
            sqlx::query_scalar("SELECT recorded_at FROM source_feedback WHERE id=?")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        tx.commit().await?;
        Ok(
            json!({"id":id,"source":source,"unhelpful":unhelpful,"note":note,"recorded_at":recorded_at}),
        )
    }

    pub(super) async fn source_records_page(
        &self,
        source: String,
        after: Option<crate::protocol::SearchCursor>,
    ) -> Result<Value> {
        use crate::protocol::{HistoryKind, SearchCursor};
        if source.is_empty() || after.is_some_and(|cursor| cursor.id <= 0) {
            return Err(AppError::InvalidRequest);
        }
        let rank = after.map_or(-1_i64, |cursor| i64::from(cursor.kind.rank()));
        let id = after.map_or(0, |cursor| cursor.id);
        let mut rows: Vec<(i64, i64, String, String)> = sqlx::query_as(r#"
SELECT kind,id,body,context FROM (
 SELECT 0 AS kind,id,substr(json_extract(payload,'$.question'),1,160) AS body,substr(coalesce(json_extract(payload,'$.context'),''),1,160) AS context FROM requests WHERE json_extract(payload,'$.agent')=?1
 UNION ALL SELECT 1,id,substr(json_extract(payload,'$.body'),1,160),substr(coalesce(json_extract(payload,'$.context'),''),1,160) FROM messages WHERE json_extract(payload,'$.sender')=?1
 UNION ALL SELECT 2,id,substr(json_extract(payload,'$.work'),1,160),substr(coalesce(json_extract(payload,'$.result'),''),1,160) FROM completion_notices WHERE json_extract(payload,'$.agent')=?1
) WHERE kind > ?2 OR (kind = ?2 AND id > ?3) ORDER BY kind,id LIMIT 26
"#).bind(&source).bind(rank).bind(id).fetch_all(&self.pool).await?;
        let more = rows.len() > 25;
        if more {
            rows.pop();
        }
        let kind = |rank| match rank {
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
        let sender: String = source.chars().take(160).collect();
        let items = rows.into_iter().map(|(rank,id,body,context)| -> Result<Value> { Ok(json!({"kind":kind(rank)?,"id":id,"sender":sender,"body":body,"context":context})) }).collect::<Result<Vec<_>>>()?;
        Ok(json!({"source":source,"items":items,"next_after":next_after}))
    }

    pub(super) async fn source_attention_page(&self, offset: usize) -> Result<Value> {
        let sql_offset = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let mut rows = sqlx::query_as::<_, (String, i64, i64, i64, i64, i64, Option<bool>, Option<String>, Option<i64>)>(r#"
WITH all_sources AS (
 SELECT json_extract(m.payload,'$.sender') AS source, 1 AS messages, 0 AS decisions, 0 AS notices, t.recorded_at AS recorded_at, 1 AS record FROM messages m LEFT JOIN timeline_records t ON t.kind='message' AND t.record_id=m.id AND t.event_type='created'
 UNION ALL SELECT json_extract(r.payload,'$.agent'), 0, 1, 0, t.recorded_at, 1 FROM requests r LEFT JOIN timeline_records t ON t.kind='decision' AND t.record_id=r.id AND t.event_type='created'
 UNION ALL SELECT json_extract(n.payload,'$.agent'), 0, 0, 1, t.recorded_at, 1 FROM completion_notices n LEFT JOIN timeline_records t ON t.kind='notice' AND t.record_id=n.id AND t.event_type='created'
 UNION ALL SELECT source, 0, 0, 0, NULL, 0 FROM source_feedback
), counts AS (
 SELECT source, SUM(messages) AS messages, SUM(decisions) AS decisions, SUM(notices) AS notices,
 SUM(CASE WHEN record=1 AND recorded_at BETWEEN unixepoch()-86400 AND unixepoch() THEN 1 ELSE 0 END) AS recent,
 SUM(CASE WHEN record=1 AND (recorded_at IS NULL OR recorded_at > unixepoch()) THEN 1 ELSE 0 END) AS unknown_time
 FROM all_sources WHERE source IS NOT NULL AND source <> '' GROUP BY source
)
SELECT c.source,c.messages,c.decisions,c.notices,c.recent,c.unknown_time,f.unhelpful,f.note,f.recorded_at
FROM counts c LEFT JOIN source_feedback f ON f.id=(SELECT id FROM source_feedback WHERE source=c.source ORDER BY id DESC LIMIT 1)
ORDER BY c.recent DESC,c.messages DESC,c.source LIMIT 101 OFFSET ?
"#).bind(sql_offset).fetch(&self.pool);
        let mut page = PageBuilder::new(offset);
        let mut count = 0;
        while let Some((
            source,
            messages,
            decisions,
            notices,
            recent,
            unknown_time,
            unhelpful,
            note,
            recorded_at,
        )) = rows.try_next().await?
        {
            let feedback = unhelpful.map(
                |unhelpful| json!({"unhelpful":unhelpful,"note":note,"recorded_at":recorded_at}),
            );
            if count == 100 || !page.push(json!({"source":source,"messages":messages,"decisions":decisions,"notices":notices,"recent_24h":recent,"unknown_time":unknown_time,"feedback":feedback}))? {
                return Ok(page.finish("sources", true));
            }
            count += 1;
        }
        Ok(page.finish("sources", false))
    }
}
