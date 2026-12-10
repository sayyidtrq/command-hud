use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub status: String,
    pub priority: i32,
    pub shortcut_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AuditEntry {
    pub id: i64,
    pub source: String,
    pub action_name: String,
    pub payload: Option<String>,
    pub outcome: String,
    pub created_at: i64,
}

pub struct Store {
    conn: Mutex<Connection>,
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn init_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        r#"
        PRAGMA journal_mode = WAL;
        PRAGMA busy_timeout = 5000;
        PRAGMA foreign_keys = ON;

        CREATE TABLE IF NOT EXISTS tasks (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            title       TEXT NOT NULL,
            status      TEXT NOT NULL CHECK (status IN ('open', 'doing', 'done')) DEFAULT 'open',
            priority    INTEGER NOT NULL DEFAULT 1,
            shortcut_id TEXT,
            created_at  INTEGER NOT NULL,
            updated_at  INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS action_audit (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            source      TEXT NOT NULL CHECK (source IN ('ui', 'hotkey', 'mcp')),
            action_name TEXT NOT NULL,
            payload     TEXT,
            outcome     TEXT NOT NULL,
            created_at  INTEGER NOT NULL
        );
        "#,
    )
    .map_err(|e| format!("Failed initializing SQLite schema: {e}"))
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| format!("Failed opening SQLite DB: {e}"))?;
        init_schema(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("Failed opening in-memory DB: {e}"))?;
        init_schema(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn list_tasks(&self, status_filter: Option<&str>) -> Result<Vec<Task>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut tasks = Vec::new();

        if let Some(status) = status_filter {
            let mut stmt = conn
                .prepare(
                    "SELECT id, title, status, priority, shortcut_id, created_at, updated_at
                     FROM tasks
                     WHERE status = ?1
                     ORDER BY priority DESC, created_at DESC",
                )
                .map_err(|e| format!("Query prepare failed: {e}"))?;
            let rows = stmt
                .query_map(params![status], map_task)
                .map_err(|e| format!("Query execution failed: {e}"))?;
            for row in rows {
                tasks.push(row.map_err(|e| format!("Row read failed: {e}"))?);
            }
        } else {
            let mut stmt = conn
                .prepare(
                    "SELECT id, title, status, priority, shortcut_id, created_at, updated_at
                     FROM tasks
                     ORDER BY CASE status WHEN 'doing' THEN 0 WHEN 'open' THEN 1 ELSE 2 END,
                              priority DESC, created_at DESC",
                )
                .map_err(|e| format!("Query prepare failed: {e}"))?;
            let rows = stmt
                .query_map([], map_task)
                .map_err(|e| format!("Query execution failed: {e}"))?;
            for row in rows {
                tasks.push(row.map_err(|e| format!("Row read failed: {e}"))?);
            }
        }

        Ok(tasks)
    }

    pub fn count_active_tasks(&self) -> Result<i64, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.query_row(
            "SELECT COUNT(*) FROM tasks WHERE status IN ('open', 'doing')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Count query failed: {e}"))
    }

    pub fn add_task(
        &self,
        title: &str,
        priority: Option<i32>,
        shortcut_id: Option<&str>,
    ) -> Result<Task, String> {
        let clean_title = title.trim();
        if clean_title.is_empty() {
            return Err("Task title cannot be empty.".to_string());
        }
        let prio = priority.unwrap_or(1).clamp(0, 2);
        let now = now_unix_ms();

        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO tasks (title, status, priority, shortcut_id, created_at, updated_at)
             VALUES (?1, 'open', ?2, ?3, ?4, ?4)",
            params![clean_title, prio, shortcut_id, now],
        )
        .map_err(|e| format!("Failed inserting task: {e}"))?;

        let id = conn.last_insert_rowid();
        Ok(Task {
            id,
            title: clean_title.to_string(),
            status: "open".to_string(),
            priority: prio,
            shortcut_id: shortcut_id.map(|s| s.to_string()),
            created_at: now,
            updated_at: now,
        })
    }

    pub fn update_task_status(&self, id: i64, status: &str) -> Result<Task, String> {
        if !matches!(status, "open" | "doing" | "done") {
            return Err(format!(
                "Invalid status '{status}'. Expected one of: open, doing, done."
            ));
        }
        let now = now_unix_ms();
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let updated = conn
            .execute(
                "UPDATE tasks SET status = ?1, updated_at = ?2 WHERE id = ?3",
                params![status, now, id],
            )
            .map_err(|e| format!("Failed updating task: {e}"))?;

        if updated == 0 {
            return Err(format!("Task id {id} not found."));
        }

        conn.query_row(
            "SELECT id, title, status, priority, shortcut_id, created_at, updated_at FROM tasks WHERE id = ?1",
            params![id],
            map_task,
        )
        .map_err(|e| format!("Failed reloading task {id}: {e}"))
    }

    pub fn delete_task(&self, id: i64) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let deleted = conn
            .execute("DELETE FROM tasks WHERE id = ?1", params![id])
            .map_err(|e| format!("Failed deleting task: {e}"))?;
        Ok(deleted > 0)
    }

    pub fn log_audit(
        &self,
        source: &str,
        action_name: &str,
        payload: Option<&str>,
        outcome: &str,
    ) -> Result<(), String> {
        let valid_source = match source {
            "ui" | "hotkey" | "mcp" => source,
            _ => "ui",
        };
        let now = now_unix_ms();
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO action_audit (source, action_name, payload, outcome, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![valid_source, action_name, payload, outcome, now],
        )
        .map_err(|e| format!("Failed writing audit log: {e}"))?;
        Ok(())
    }

    pub fn list_audit(&self, limit: usize) -> Result<Vec<AuditEntry>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT id, source, action_name, payload, outcome, created_at
                 FROM action_audit
                 ORDER BY id DESC
                 LIMIT ?1",
            )
            .map_err(|e| format!("Audit query prepare failed: {e}"))?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 200) as i64], |row| {
                Ok(AuditEntry {
                    id: row.get(0)?,
                    source: row.get(1)?,
                    action_name: row.get(2)?,
                    payload: row.get(3)?,
                    outcome: row.get(4)?,
                    created_at: row.get(5)?,
                })
            })
            .map_err(|e| format!("Audit query failed: {e}"))?;

        let mut entries = Vec::new();
        for r in rows {
            entries.push(r.map_err(|e| format!("Audit row read failed: {e}"))?);
        }
        Ok(entries)
    }
}

fn map_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: row.get(0)?,
        title: row.get(1)?,
        status: row.get(2)?,
        priority: row.get(3)?,
        shortcut_id: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use super::Store;

    #[test]
    fn task_crud_and_active_count() {
        let store = Store::open_in_memory().expect("in-memory sqlite");
        assert_eq!(store.count_active_tasks().unwrap(), 0);

        let t1 = store.add_task("Fix auth race condition", Some(2), None).unwrap();
        let t2 = store.add_task("Write unit tests", Some(1), None).unwrap();
        assert_eq!(store.count_active_tasks().unwrap(), 2);

        let updated = store.update_task_status(t1.id, "done").unwrap();
        assert_eq!(updated.status, "done");
        assert_eq!(store.count_active_tasks().unwrap(), 1);

        assert!(store.update_task_status(t2.id, "invalid").is_err());
        assert!(store.delete_task(t2.id).unwrap());
        assert_eq!(store.count_active_tasks().unwrap(), 0);
    }

    #[test]
    fn audit_log_records_entries() {
        let store = Store::open_in_memory().expect("in-memory sqlite");
        store
            .log_audit("mcp", "add_task", Some("{\"title\":\"demo\"}"), "ok")
            .unwrap();
        let logs = store.list_audit(10).unwrap();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].source, "mcp");
        assert_eq!(logs[0].action_name, "add_task");
    }
}
