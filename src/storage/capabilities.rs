//! Durable, self-reported participant and group capability declarations.

use super::{PageBuilder, Storage};
use crate::{
    error::{AppError, Result},
    protocol::CapabilityKind,
};
use futures_util::TryStreamExt;
use serde_json::{json, Value};
use std::collections::HashSet;

impl Storage {
    pub(super) async fn publish_capabilities(
        &self,
        identity: String,
        kind: CapabilityKind,
        name: String,
        capabilities: Vec<String>,
    ) -> Result<Value> {
        if identity.trim().is_empty()
            || identity.len() > 256
            || name.trim().is_empty()
            || name.len() > 256
            || capabilities.len() > 64
            || capabilities
                .iter()
                .any(|value| value.trim().is_empty() || value.len() > 128)
            || capabilities.iter().collect::<HashSet<_>>().len() != capabilities.len()
        {
            return Err(AppError::InvalidRequest);
        }
        let kind_name = match kind {
            CapabilityKind::Participant => "participant",
            CapabilityKind::Group => "group",
        };
        let payload =
            serde_json::to_string(&json!({"kind":kind,"name":name,"capabilities":capabilities}))?;
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query("INSERT INTO submission_keys(identity,kind,payload) VALUES (?, 'capability_report', ?) ON CONFLICT(identity) DO NOTHING")
            .bind(&identity).bind(&payload).execute(&mut *tx).await?.rows_affected() == 1;
        let id = if inserted {
            if kind == CapabilityKind::Group {
                let exists: bool =
                    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM channels WHERE name=?)")
                        .bind(&name)
                        .fetch_one(&mut *tx)
                        .await?;
                if !exists {
                    return Err(AppError::InvalidRequest);
                }
            }
            let id = sqlx::query(
                "INSERT INTO capability_reports(identity,kind,name,capabilities) VALUES (?,?,?,?)",
            )
            .bind(&identity)
            .bind(kind_name)
            .bind(&name)
            .bind(serde_json::to_string(&capabilities)?)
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
            Self::retry_id(&mut tx, &identity, "capability_report", &payload).await?
        };
        let reported_at: i64 =
            sqlx::query_scalar("SELECT reported_at FROM capability_reports WHERE id=?")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        tx.commit().await?;
        Ok(
            json!({"id":id,"kind":kind_name,"name":name,"capabilities":capabilities,"reported_at":reported_at}),
        )
    }

    pub(super) async fn discover_capabilities(
        &self,
        capability: String,
        offset: usize,
    ) -> Result<Value> {
        if capability.trim().is_empty() || capability.len() > 128 {
            return Err(AppError::InvalidRequest);
        }
        let sql_offset = i64::try_from(offset).map_err(|_| AppError::InvalidRequest)?;
        let mut rows = sqlx::query_as::<_, (String, String, i64)>("SELECT r.kind,r.name,r.reported_at FROM capability_reports r WHERE r.id=(SELECT id FROM capability_reports WHERE kind=r.kind AND name=r.name ORDER BY id DESC LIMIT 1) AND EXISTS (SELECT 1 FROM json_each(r.capabilities) WHERE value=?) ORDER BY r.kind,r.name LIMIT 101 OFFSET ?")
            .bind(&capability).bind(sql_offset).fetch(&self.pool);
        let mut page = PageBuilder::new(offset);
        let mut count = 0;
        while let Some((kind, name, reported_at)) = rows.try_next().await? {
            if count == 100 || !page.push(json!({"kind":kind,"name":name,"reported_at":reported_at,"availability":"unknown"}))? {
                return Ok(page.finish("matches", true));
            }
            count += 1;
        }
        Ok(page.finish("matches", false))
    }
}
