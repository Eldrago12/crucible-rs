use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use crucible_core::{Resource, ResourceKind, ResourceMeta, ResourceStatus};
use rusqlite::{params, Connection, OptionalExtension};

/// SQLite-backed store for desired spec + observed status, keyed by
/// (kind, name). A single file is enough for a local control plane; this
/// is the thing to swap for DynamoDB if this ever runs anywhere but a
/// laptop.
#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}

impl Store {
    pub fn open(path: &str) -> Result<Self> {
        let conn = Connection::open(path).context("opening sqlite database")?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS resources (
                kind              TEXT NOT NULL,
                name              TEXT NOT NULL,
                generation        INTEGER NOT NULL,
                resource_version  TEXT NOT NULL,
                created_at        TEXT NOT NULL,
                deleted_at        TEXT,
                spec              TEXT NOT NULL,
                status            TEXT NOT NULL,
                PRIMARY KEY (kind, name)
            )",
            [],
        )?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)) })
    }

    /// Insert or update a resource's desired spec, bumping `generation` so
    /// the reconciler picks it up. Preserves status/created_at on update.
    pub fn apply(&self, kind: ResourceKind, name: &str, spec: serde_json::Value) -> Result<Resource> {
        let conn = self.conn.lock().unwrap();
        let existing: Option<(u64, String, String, String)> = conn
            .query_row(
                "SELECT generation, created_at, status, resource_version FROM resources WHERE kind = ?1 AND name = ?2",
                params![kind.as_str(), name],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;

        let now = chrono::Utc::now();
        let (generation, created_at, status_json) = match existing {
            Some((gen, created_at, status_json, _)) => (gen + 1, created_at, status_json),
            None => (1u64, now.to_rfc3339(), serde_json::to_string(&ResourceStatus::default())?),
        };
        let resource_version = uuid::Uuid::new_v4().to_string();
        let spec_json = serde_json::to_string(&spec)?;

        conn.execute(
            "INSERT INTO resources (kind, name, generation, resource_version, created_at, deleted_at, spec, status)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, ?7)
             ON CONFLICT(kind, name) DO UPDATE SET
                generation = excluded.generation,
                resource_version = excluded.resource_version,
                spec = excluded.spec",
            params![kind.as_str(), name, generation, resource_version, created_at, spec_json, status_json],
        )?;

        self.get_locked(&conn, kind, name)?.context("resource vanished after apply")
    }

    pub fn get(&self, kind: ResourceKind, name: &str) -> Result<Option<Resource>> {
        let conn = self.conn.lock().unwrap();
        self.get_locked(&conn, kind, name)
    }

    fn get_locked(&self, conn: &Connection, kind: ResourceKind, name: &str) -> Result<Option<Resource>> {
        conn.query_row(
            "SELECT generation, resource_version, created_at, deleted_at, spec, status
             FROM resources WHERE kind = ?1 AND name = ?2",
            params![kind.as_str(), name],
            |row| {
                let generation: u64 = row.get(0)?;
                let resource_version: String = row.get(1)?;
                let created_at: String = row.get(2)?;
                let deleted_at: Option<String> = row.get(3)?;
                let spec: String = row.get(4)?;
                let status: String = row.get(5)?;
                Ok((generation, resource_version, created_at, deleted_at, spec, status))
            },
        )
        .optional()?
        .map(|(generation, resource_version, created_at, deleted_at, spec, status)| {
            Ok(Resource {
                kind,
                metadata: ResourceMeta {
                    name: name.to_string(),
                    generation,
                    resource_version,
                    created_at: chrono::DateTime::parse_from_rfc3339(&created_at)?.with_timezone(&chrono::Utc),
                    deleted_at: deleted_at
                        .map(|d| chrono::DateTime::parse_from_rfc3339(&d).map(|dt| dt.with_timezone(&chrono::Utc)))
                        .transpose()?,
                },
                spec: serde_json::from_str(&spec)?,
                status: serde_json::from_str(&status)?,
            })
        })
        .transpose()
    }

    pub fn list(&self, kind: ResourceKind) -> Result<Vec<Resource>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT name FROM resources WHERE kind = ?1")?;
        let names: Vec<String> = stmt
            .query_map(params![kind.as_str()], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        drop(stmt);
        names
            .into_iter()
            .filter_map(|name| self.get_locked(&conn, kind, &name).transpose())
            .collect()
    }

    /// Mark a resource for deletion; the reconciler runs `finalize` and
    /// then calls `remove` once teardown succeeds.
    pub fn mark_deleted(&self, kind: ResourceKind, name: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE resources SET deleted_at = ?3 WHERE kind = ?1 AND name = ?2",
            params![kind.as_str(), name, chrono::Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn remove(&self, kind: ResourceKind, name: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM resources WHERE kind = ?1 AND name = ?2", params![kind.as_str(), name])?;
        Ok(())
    }

    pub fn update_status(&self, kind: ResourceKind, name: &str, status: &ResourceStatus) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE resources SET status = ?3 WHERE kind = ?1 AND name = ?2",
            params![kind.as_str(), name, serde_json::to_string(status)?],
        )?;
        Ok(())
    }

    /// All resources across every known kind, for the reconcile loop and
    /// drift-resync sweeps.
    pub fn list_all(&self) -> Result<Vec<Resource>> {
        let mut out = Vec::new();
        for kind in [ResourceKind::S3Bucket, ResourceKind::DynamoTable, ResourceKind::IamRole] {
            out.extend(self.list(kind)?);
        }
        Ok(out)
    }
}
