//! Durable, revision-checked ordering of open completion notices.

use super::Storage;
use crate::error::{AppError, Result};
use serde_json::{json, Value};

impl Storage {
    pub(super) async fn swap_notices(
        &self,
        first: i64,
        first_version: i64,
        second: i64,
        second_version: i64,
        identity: String,
    ) -> Result<Value> {
        if first <= 0
            || second <= 0
            || first == second
            || first_version < 0
            || second_version < 0
            || identity.is_empty()
        {
            return Err(AppError::InvalidRequest);
        }
        let payload =
            serde_json::to_string(&json!({"first": first, "first_version": first_version,
            "second": second, "second_version": second_version}))?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity, kind, payload) VALUES (?, 'swap_notices', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        if inserted {
            let read = |id| {
                sqlx::query_as::<_, (i64, i64, Option<i64>)>(
                "SELECT o.position, o.version, json_extract(n.payload, '$.priority') FROM completion_notices n JOIN notice_order o ON o.notice_id=n.id WHERE n.id=? AND n.dismissed=0"
            ).bind(id)
            };
            let a = read(first)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::StaleQueue)?;
            let b = read(second)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or(AppError::StaleQueue)?;
            if a.1 != first_version || b.1 != second_version || a.2 != b.2 {
                return Err(AppError::StaleQueue);
            }
            if a.1 == i64::MAX || b.1 == i64::MAX {
                return Err(AppError::Task("notice order revision exhausted".into()));
            }
            sqlx::query("UPDATE notice_order SET position=CASE notice_id WHEN ? THEN ? ELSE ? END, version=version+1 WHERE notice_id IN (?, ?)")
                .bind(first).bind(b.0).bind(a.0).bind(first).bind(second).execute(&mut *tx).await?;
            sqlx::query("UPDATE submission_keys SET record_id=? WHERE identity=?")
                .bind(first)
                .bind(&identity)
                .execute(&mut *tx)
                .await?;
        } else {
            Self::retry_id(&mut tx, &identity, "swap_notices", &payload).await?;
        }
        tx.commit().await?;
        Ok(json!({"first": first, "second": second}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn migration_failure_rolls_back_and_retains_notices(
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("aviary-notice-migration-{nonce}"));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("state.sqlite");
        let path = path.to_str().ok_or("non-UTF-8 path")?;
        let db = Storage::open(path).await?;
        let notice = serde_json::from_value(
            json!({"identity":"retained-notice","agent":"a","work":"w","result":"r"}),
        )?;
        let id = db.submit_notice(notice).await?["id"]
            .as_i64()
            .ok_or("missing id")?;
        sqlx::query("DROP TRIGGER IF EXISTS timeline_recipient_insert")
            .execute(&db.pool)
            .await?;
        sqlx::query("DROP TRIGGER IF EXISTS timeline_recipient_update")
            .execute(&db.pool)
            .await?;
        sqlx::query("DROP TRIGGER IF EXISTS timeline_correction")
            .execute(&db.pool)
            .await?;
        sqlx::query("DROP TRIGGER IF EXISTS timeline_correction_ack")
            .execute(&db.pool)
            .await?;
        sqlx::query("DROP TRIGGER timeline_answer")
            .execute(&db.pool)
            .await?;
        sqlx::query("DROP TRIGGER timeline_dismiss")
            .execute(&db.pool)
            .await?;
        sqlx::query("DROP TRIGGER timeline_decision")
            .execute(&db.pool)
            .await?;
        sqlx::query("DROP TRIGGER timeline_message")
            .execute(&db.pool)
            .await?;
        sqlx::query("DROP TRIGGER timeline_notice")
            .execute(&db.pool)
            .await?;
        sqlx::query("DROP TABLE timeline_records")
            .execute(&db.pool)
            .await?;
        sqlx::query("DROP TABLE source_feedback")
            .execute(&db.pool)
            .await?;
        sqlx::query("DROP TABLE capability_reports")
            .execute(&db.pool)
            .await?;
        sqlx::query("DROP TRIGGER notice_order_insert")
            .execute(&db.pool)
            .await?;
        sqlx::query("DROP TABLE notice_order")
            .execute(&db.pool)
            .await?;
        super::super::seen::remove_objective_for_legacy_fixture(&db.pool).await?;
        sqlx::query("PRAGMA user_version=16")
            .execute(&db.pool)
            .await?;
        sqlx::query("CREATE TABLE notice_order(blocker INTEGER)")
            .execute(&db.pool)
            .await?;
        db.pool.close().await;
        assert!(Storage::open(path).await.is_err());
        let check = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(path))
            .await?;
        let version: i64 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&check)
            .await?;
        let retained: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM completion_notices WHERE id=? AND identity='retained-notice'",
        )
        .bind(id)
        .fetch_one(&check)
        .await?;
        assert_eq!((version, retained), (16, 1));
        sqlx::query("DROP TABLE notice_order")
            .execute(&check)
            .await?;
        check.close().await;
        let db = Storage::open(path).await?;
        assert_eq!(
            db.notices_page(false, 0, false, true).await?["notices"][0]["id"],
            id
        );
        db.pool.close().await;
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
