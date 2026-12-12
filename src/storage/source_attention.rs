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

    pub(super) async fn source_attention_page(&self, offset: usize) -> Result<Value> {
        let sql_offset = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let mut rows = sqlx::query_as::<_, (String, i64, i64, i64, Option<bool>, Option<String>, Option<i64>)>(r#"
WITH all_sources AS (
 SELECT json_extract(payload,'$.sender') AS source, 1 AS messages, 0 AS decisions, 0 AS notices FROM messages
 UNION ALL SELECT json_extract(payload,'$.agent'), 0, 1, 0 FROM requests
 UNION ALL SELECT json_extract(payload,'$.agent'), 0, 0, 1 FROM completion_notices
 UNION ALL SELECT source, 0, 0, 0 FROM source_feedback
), counts AS (
 SELECT source, SUM(messages) AS messages, SUM(decisions) AS decisions, SUM(notices) AS notices
 FROM all_sources WHERE source IS NOT NULL AND source <> '' GROUP BY source
)
SELECT c.source,c.messages,c.decisions,c.notices,f.unhelpful,f.note,f.recorded_at
FROM counts c LEFT JOIN source_feedback f ON f.id=(SELECT id FROM source_feedback WHERE source=c.source ORDER BY id DESC LIMIT 1)
ORDER BY c.messages DESC,c.source LIMIT 101 OFFSET ?
"#).bind(sql_offset).fetch(&self.pool);
        let mut page = PageBuilder::new(offset);
        let mut count = 0;
        while let Some((source, messages, decisions, notices, unhelpful, note, recorded_at)) =
            rows.try_next().await?
        {
            let feedback = unhelpful.map(
                |unhelpful| json!({"unhelpful":unhelpful,"note":note,"recorded_at":recorded_at}),
            );
            if count == 100 || !page.push(json!({"source":source,"messages":messages,"decisions":decisions,"notices":notices,"feedback":feedback}))? {
                return Ok(page.finish("sources", true));
            }
            count += 1;
        }
        Ok(page.finish("sources", false))
    }
}
