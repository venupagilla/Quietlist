use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension, Result};

use super::model::{
    now_timestamp, AppSettings, OpacityPreset, Priority, Task, ThemeMode, WidgetSize,
};

const APP_DIR_NAME: &str = "DesktopTodoWidget";
const DB_FILE_NAME: &str = "tasks.db";

/// SQLite-backed offline store using WAL mode.
pub struct TaskStore {
    conn: Connection,
}

impl TaskStore {
    /// Returns the default database path: `%APPDATA%/DesktopTodoWidget/tasks.db`.
    pub fn default_db_path() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join(APP_DIR_NAME).join(DB_FILE_NAME)
    }

    /// Opens (or creates) the SQLite database at the given path and applies schema migrations.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        let conn = Connection::open(path)?;
        let store = Self { conn };
        store.configure_and_migrate()?;
        Ok(store)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self { conn };
        store.configure_and_migrate()?;
        Ok(store)
    }

    fn table_columns(&self, table: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(&format!("PRAGMA table_info({table})"))?;
        let names = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(Result::ok)
            .collect();
        Ok(names)
    }

    fn configure_and_migrate(&self) -> Result<()> {
        self.conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            PRAGMA busy_timeout = 3000;

            CREATE TABLE IF NOT EXISTS tasks (
                id             INTEGER PRIMARY KEY AUTOINCREMENT,
                title          TEXT    NOT NULL,
                completed      INTEGER NOT NULL DEFAULT 0,
                priority       INTEGER NOT NULL DEFAULT 0,
                due_date       TEXT,
                scheduled_time TEXT,
                sort_order     INTEGER NOT NULL DEFAULT 0,
                archived       INTEGER NOT NULL DEFAULT 0,
                created_at     TEXT    NOT NULL,
                completed_at   TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_tasks_due_date ON tasks (due_date);
            CREATE INDEX IF NOT EXISTS idx_tasks_completed ON tasks (completed);

            CREATE TABLE IF NOT EXISTS settings (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            ",
        )?;

        let cols = self.table_columns("tasks")?;
        if !cols.iter().any(|c| c == "sort_order") {
            self.conn.execute(
                "ALTER TABLE tasks ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
            self.conn
                .execute("UPDATE tasks SET sort_order = id WHERE sort_order = 0", [])?;
        }
        if !cols.iter().any(|c| c == "scheduled_time") {
            self.conn
                .execute("ALTER TABLE tasks ADD COLUMN scheduled_time TEXT", [])?;
        }
        if !cols.iter().any(|c| c == "archived") {
            self.conn.execute(
                "ALTER TABLE tasks ADD COLUMN archived INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }

        Ok(())
    }

    fn next_top_sort_order(&self) -> Result<i64> {
        let min_order: Option<i64> = self
            .conn
            .query_row("SELECT MIN(sort_order) FROM tasks", [], |r| r.get(0))?;
        Ok(min_order.unwrap_or(1) - 1)
    }

    /// Inserts a new task at the top of the list. Rejects empty titles by returning `Ok(None)`.
    pub fn add_task(
        &self,
        title: &str,
        priority: Priority,
        due_date: Option<&str>,
        scheduled_time: Option<&str>,
    ) -> Result<Option<Task>> {
        let trimmed = title.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let created_at = now_timestamp();
        let sort_order = self.next_top_sort_order()?;
        self.conn.execute(
            "INSERT INTO tasks (title, completed, priority, due_date, scheduled_time, sort_order, archived, created_at)
             VALUES (?1, 0, ?2, ?3, ?4, ?5, 0, ?6)",
            params![trimmed, priority.as_i32(), due_date, scheduled_time, sort_order, created_at],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(Some(Task {
            id,
            title: trimmed.to_string(),
            completed: false,
            priority,
            due_date: due_date.map(ToOwned::to_owned),
            scheduled_time: scheduled_time.map(ToOwned::to_owned),
            sort_order,
            archived: false,
            created_at,
            completed_at: None,
        }))
    }

    /// Restores a previously deleted task (used for undo delete).
    pub fn restore_task(&self, task: &Task) -> Result<()> {
        self.conn.execute(
            "INSERT INTO tasks (id, title, completed, priority, due_date, scheduled_time, sort_order, archived, created_at, completed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
               title = excluded.title,
               completed = excluded.completed,
               priority = excluded.priority,
               due_date = excluded.due_date,
               scheduled_time = excluded.scheduled_time,
               sort_order = excluded.sort_order,
               archived = excluded.archived,
               completed_at = excluded.completed_at",
            params![
                task.id,
                task.title,
                task.completed as i32,
                task.priority.as_i32(),
                task.due_date,
                task.scheduled_time,
                task.sort_order,
                task.archived as i32,
                task.created_at,
                task.completed_at,
            ],
        )?;
        Ok(())
    }

    fn query_tasks(&self, where_clause: &str) -> Result<Vec<Task>> {
        let sql = format!(
            "SELECT id, title, completed, priority, due_date, scheduled_time, sort_order, archived, created_at, completed_at
             FROM tasks
             {where_clause}
             ORDER BY completed ASC, sort_order ASC, id DESC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], |row| {
            let completed_int: i32 = row.get(2)?;
            let priority_int: i32 = row.get(3)?;
            let archived_int: i32 = row.get(7)?;
            Ok(Task {
                id: row.get(0)?,
                title: row.get(1)?,
                completed: completed_int != 0,
                priority: Priority::from_i32(priority_int),
                due_date: row.get(4)?,
                scheduled_time: row.get(5)?,
                sort_order: row.get(6)?,
                archived: archived_int != 0,
                created_at: row.get(8)?,
                completed_at: row.get(9)?,
            })
        })?;
        rows.collect()
    }

    /// Fetches all active (non-archived) tasks ordered by incomplete first, then manual `sort_order`.
    pub fn list_all(&self) -> Result<Vec<Task>> {
        self.query_tasks("WHERE archived = 0")
    }

    /// Fetches archived tasks (history).
    pub fn list_archived(&self) -> Result<Vec<Task>> {
        self.query_tasks("WHERE archived = 1")
    }

    /// Toggles a task's completion state.
    pub fn toggle_task(&self, id: i64) -> Result<Option<bool>> {
        let current: Option<i32> = self
            .conn
            .query_row("SELECT completed FROM tasks WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?;
        let Some(flag) = current else {
            return Ok(None);
        };
        let next = flag == 0;
        let completed_at = if next { Some(now_timestamp()) } else { None };
        self.conn.execute(
            "UPDATE tasks SET completed = ?1, completed_at = ?2 WHERE id = ?3",
            params![next as i32, completed_at, id],
        )?;
        Ok(Some(next))
    }

    pub fn update_title(&self, id: i64, new_title: &str) -> Result<bool> {
        let trimmed = new_title.trim();
        if trimmed.is_empty() {
            return Ok(false);
        }
        let changed = self.conn.execute(
            "UPDATE tasks SET title = ?1 WHERE id = ?2",
            params![trimmed, id],
        )?;
        Ok(changed > 0)
    }

    pub fn update_priority(&self, id: i64, priority: Priority) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE tasks SET priority = ?1 WHERE id = ?2",
            params![priority.as_i32(), id],
        )?;
        Ok(changed > 0)
    }

    /// Moves a single task to the top of the incomplete list.
    pub fn move_to_top(&self, id: i64) -> Result<bool> {
        let top = self.next_top_sort_order()?;
        let changed = self.conn.execute(
            "UPDATE tasks SET sort_order = ?1 WHERE id = ?2",
            params![top, id],
        )?;
        Ok(changed > 0)
    }

    /// Persists a new manual ordering for the given task IDs (index 0 = top).
    pub fn reorder_tasks(&self, ordered_ids: &[i64]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for (idx, id) in ordered_ids.iter().enumerate() {
            tx.execute(
                "UPDATE tasks SET sort_order = ?1 WHERE id = ?2",
                params![idx as i64, id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Archives all completed active tasks so history is preserved while the card stays clean.
    pub fn archive_completed(&self) -> Result<usize> {
        let changed = self.conn.execute(
            "UPDATE tasks SET archived = 1 WHERE completed = 1 AND archived = 0",
            [],
        )?;
        Ok(changed)
    }

    /// Carries over unfinished tasks scheduled before `today` onto `today`.
    pub fn rollover_overdue_tasks(&self, today: NaiveDate) -> Result<usize> {
        let today_str = today.format("%Y-%m-%d").to_string();
        let changed = self.conn.execute(
            "UPDATE tasks
             SET due_date = ?1
             WHERE completed = 0 AND archived = 0 AND due_date IS NOT NULL AND due_date < ?1",
            params![today_str],
        )?;
        Ok(changed)
    }

    pub fn delete_task(&self, id: i64) -> Result<bool> {
        let changed = self.conn.execute("DELETE FROM tasks WHERE id = ?1", [id])?;
        Ok(changed > 0)
    }

    /// Renders a clean Markdown snapshot of active and archived tasks.
    pub fn export_markdown(&self) -> Result<String> {
        let active = self.list_all()?;
        let archived = self.list_archived()?;
        let mut out = format!("# Quietlist Tasks ({})\n\n", Local::now().format("%Y-%m-%d"));

        out.push_str("## Active\n");
        if active.is_empty() {
            out.push_str("- *(none)*\n");
        } else {
            for t in active {
                let box_ch = if t.completed { "x" } else { " " };
                let meta = match (&t.scheduled_time, t.priority) {
                    (Some(tm), Priority::None) => format!(" ({tm})"),
                    (Some(tm), p) => format!(" ({tm}, {})", p.label()),
                    (None, Priority::None) => String::new(),
                    (None, p) => format!(" ({})", p.label()),
                };
                out.push_str(&format!("- [{box_ch}] {}{meta}\n", t.title));
            }
        }

        if !archived.is_empty() {
            out.push_str("\n## Archived\n");
            for t in archived {
                out.push_str(&format!("- [x] {}\n", t.title));
            }
        }

        Ok(out)
    }

    fn get_setting(&self, key: &str) -> Result<Option<String>> {
        self.conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
    }

    fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn load_settings(&self) -> Result<AppSettings> {
        let pos_x = self
            .get_setting("pos_x")?
            .and_then(|v| v.parse::<f32>().ok());
        let pos_y = self
            .get_setting("pos_y")?
            .and_then(|v| v.parse::<f32>().ok());
        let locked = self
            .get_setting("locked")?
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let theme = self
            .get_setting("theme")?
            .map(|v| ThemeMode::from_str_value(&v))
            .unwrap_or_default();
        let opacity = self
            .get_setting("opacity")?
            .map(|v| OpacityPreset::from_str_value(&v))
            .unwrap_or_default();
        let size = self
            .get_setting("size")?
            .map(|v| WidgetSize::from_str_value(&v))
            .unwrap_or_default();
        let rollover = self
            .get_setting("rollover")?
            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
            .unwrap_or(true);
        Ok(AppSettings {
            pos_x,
            pos_y,
            locked,
            theme,
            opacity,
            size,
            rollover,
        })
    }

    pub fn save_position(&self, x: f32, y: f32) -> Result<()> {
        self.set_setting("pos_x", &format!("{x:.1}"))?;
        self.set_setting("pos_y", &format!("{y:.1}"))?;
        Ok(())
    }

    pub fn save_locked(&self, locked: bool) -> Result<()> {
        self.set_setting("locked", if locked { "1" } else { "0" })
    }

    pub fn save_theme(&self, theme: ThemeMode) -> Result<()> {
        self.set_setting("theme", theme.as_str())
    }

    pub fn save_opacity(&self, opacity: OpacityPreset) -> Result<()> {
        self.set_setting("opacity", opacity.as_str())
    }

    pub fn save_size(&self, size: WidgetSize) -> Result<()> {
        self.set_setting("size", size.as_str())
    }

    pub fn save_rollover(&self, rollover: bool) -> Result<()> {
        self.set_setting("rollover", if rollover { "1" } else { "0" })
    }
}
