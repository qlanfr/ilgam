use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

pub const STATUSES: [&str; 3] = ["todo", "doing", "done"];
pub const PRIORITIES: [&str; 3] = ["high", "medium", "low"];

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch(
        "PRAGMA busy_timeout=5000;
         PRAGMA journal_mode=WAL;
         PRAGMA foreign_keys=ON;
         CREATE TABLE IF NOT EXISTS projects (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            created_at TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS docs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL,
            kind TEXT NOT NULL,
            title TEXT NOT NULL,
            result_json TEXT NOT NULL,
            source_label TEXT NOT NULL DEFAULT '',
            provider TEXT NOT NULL DEFAULT '',
            file_count INTEGER NOT NULL DEFAULT 0,
            failed_json TEXT NOT NULL DEFAULT '[]',
            accepted INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS tasks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            title TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT 'todo',
            priority TEXT NOT NULL DEFAULT 'medium',
            assignee TEXT NOT NULL DEFAULT '',
            start_date TEXT,
            due_date TEXT,
            due_time TEXT,
            doc_id INTEGER REFERENCES docs(id) ON DELETE SET NULL,
            project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_tasks_due ON tasks(due_date);
         CREATE TABLE IF NOT EXISTS notes (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL,
            kind TEXT NOT NULL,
            title TEXT NOT NULL,
            body TEXT NOT NULL,
            created_at TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    )?;
    // 예전 자료 종류 이름('kakao')을 지금 이름('chat')으로 맞춘다.
    conn.execute("UPDATE docs SET kind='chat' WHERE kind='kakao'", [])?;
    Ok(conn)
}

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

#[derive(Serialize)]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub description: String,
    pub status: String,
    pub priority: String,
    pub assignee: String,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub due_time: Option<String>,
    pub doc_id: Option<i64>,
    pub project_id: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
}

fn default_status() -> String {
    "todo".into()
}
fn default_priority() -> String {
    "medium".into()
}

#[derive(Deserialize)]
pub struct TaskInput {
    #[serde(default)]
    pub id: Option<i64>,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default = "default_priority")]
    pub priority: String,
    #[serde(default)]
    pub assignee: String,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub due_time: Option<String>,
    #[serde(default)]
    pub project_id: Option<i64>,
}

fn clean_date(v: &mut Option<String>, label: &str) -> Result<(), String> {
    match v.as_deref().map(str::trim) {
        None | Some("") => *v = None,
        Some(s) => {
            chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .map_err(|_| format!("{label} 형식이 올바르지 않습니다."))?;
            *v = Some(s.to_string());
        }
    }
    Ok(())
}

impl TaskInput {
    pub fn validate(&mut self) -> Result<(), String> {
        self.title = self.title.trim().to_string();
        if self.title.is_empty() {
            return Err("제목을 입력해 주세요.".into());
        }
        if self.title.chars().count() > 200 {
            return Err("제목은 200자 이내로 입력해 주세요.".into());
        }
        if self.description.chars().count() > 20_000 {
            return Err("설명이 너무 깁니다.".into());
        }
        self.assignee = self.assignee.trim().chars().take(60).collect();
        if !STATUSES.contains(&self.status.as_str()) {
            return Err("상태 값이 올바르지 않습니다.".into());
        }
        if !PRIORITIES.contains(&self.priority.as_str()) {
            return Err("우선순위 값이 올바르지 않습니다.".into());
        }
        clean_date(&mut self.start_date, "시작일")?;
        clean_date(&mut self.due_date, "마감일")?;
        match self.due_time.as_deref().map(str::trim) {
            None | Some("") => self.due_time = None,
            Some(s) => {
                chrono::NaiveTime::parse_from_str(s, "%H:%M")
                    .map_err(|_| "시간 형식이 올바르지 않습니다.".to_string())?;
                self.due_time = Some(s.to_string());
            }
        }
        Ok(())
    }
}

fn row_task(r: &Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get(0)?,
        title: r.get(1)?,
        description: r.get(2)?,
        status: r.get(3)?,
        priority: r.get(4)?,
        assignee: r.get(5)?,
        start_date: r.get(6)?,
        due_date: r.get(7)?,
        due_time: r.get(8)?,
        doc_id: r.get(9)?,
        project_id: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
    })
}

const TASK_COLS: &str = "id,title,description,status,priority,assignee,start_date,due_date,due_time,doc_id,project_id,created_at,updated_at";

pub fn list_tasks(c: &Connection) -> rusqlite::Result<Vec<Task>> {
    let mut st = c.prepare(&format!(
        "SELECT {TASK_COLS} FROM tasks ORDER BY due_date IS NULL, due_date, due_time IS NULL, due_time, id"
    ))?;
    let rows = st.query_map([], row_task)?;
    rows.collect()
}

pub fn get_task(c: &Connection, id: i64) -> rusqlite::Result<Option<Task>> {
    c.query_row(
        &format!("SELECT {TASK_COLS} FROM tasks WHERE id=?1"),
        [id],
        row_task,
    )
    .optional()
}

/// 새 일감은 INSERT, id가 있으면 UPDATE. 저장된 id를 돌려준다.
pub fn save_task(c: &Connection, t: &TaskInput, doc_id: Option<i64>) -> rusqlite::Result<i64> {
    let ts = now();
    match t.id {
        Some(id) => {
            c.execute(
                "UPDATE tasks SET title=?1,description=?2,status=?3,priority=?4,assignee=?5,
                 start_date=?6,due_date=?7,due_time=?8,project_id=?9,updated_at=?10 WHERE id=?11",
                params![
                    t.title, t.description, t.status, t.priority, t.assignee, t.start_date,
                    t.due_date, t.due_time, t.project_id, ts, id
                ],
            )?;
            Ok(id)
        }
        None => {
            c.execute(
                "INSERT INTO tasks (title,description,status,priority,assignee,start_date,due_date,due_time,doc_id,project_id,created_at,updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11)",
                params![
                    t.title, t.description, t.status, t.priority, t.assignee, t.start_date,
                    t.due_date, t.due_time, doc_id, t.project_id, ts
                ],
            )?;
            Ok(c.last_insert_rowid())
        }
    }
}

pub fn set_status(c: &Connection, id: i64, status: &str) -> rusqlite::Result<usize> {
    c.execute(
        "UPDATE tasks SET status=?1, updated_at=?2 WHERE id=?3",
        params![status, now(), id],
    )
}

pub fn delete_task(c: &Connection, id: i64) -> rusqlite::Result<usize> {
    c.execute("DELETE FROM tasks WHERE id=?1", [id])
}

#[derive(Serialize)]
pub struct Doc {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub result: Value,
    pub source_label: String,
    pub provider: String,
    pub file_count: i64,
    pub failed: Value,
    pub accepted: bool,
    pub created_at: String,
    pub task_count: i64,
    pub project_id: Option<i64>,
}

fn row_doc(r: &Row) -> rusqlite::Result<Doc> {
    let result: String = r.get(3)?;
    let failed: String = r.get(7)?;
    Ok(Doc {
        id: r.get(0)?,
        kind: r.get(1)?,
        title: r.get(2)?,
        result: serde_json::from_str(&result).unwrap_or(Value::Null),
        source_label: r.get(4)?,
        provider: r.get(5)?,
        file_count: r.get(6)?,
        failed: serde_json::from_str(&failed).unwrap_or(Value::Null),
        accepted: r.get::<_, i64>(8)? != 0,
        created_at: r.get(9)?,
        task_count: r.get(10)?,
        project_id: r.get(11)?,
    })
}

const DOC_SELECT: &str = "SELECT d.id,d.kind,d.title,d.result_json,d.source_label,d.provider,d.file_count,
    d.failed_json,d.accepted,d.created_at,(SELECT COUNT(*) FROM tasks t WHERE t.doc_id=d.id),d.project_id FROM docs d";

pub fn list_docs(c: &Connection) -> rusqlite::Result<Vec<Doc>> {
    let mut st = c.prepare(&format!("{DOC_SELECT} ORDER BY d.id DESC"))?;
    let rows = st.query_map([], row_doc)?;
    rows.collect()
}

pub fn get_doc(c: &Connection, id: i64) -> rusqlite::Result<Option<Doc>> {
    c.query_row(&format!("{DOC_SELECT} WHERE d.id=?1"), [id], row_doc)
        .optional()
}

pub struct NewDoc<'a> {
    pub kind: &'a str,
    pub title: &'a str,
    pub result: &'a Value,
    pub source_label: &'a str,
    pub provider: &'a str,
    pub file_count: i64,
    pub failed: &'a Value,
    pub project_id: Option<i64>,
}

pub fn insert_doc(c: &Connection, d: &NewDoc) -> rusqlite::Result<i64> {
    c.execute(
        "INSERT INTO docs (kind,title,result_json,source_label,provider,file_count,failed_json,created_at,project_id)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            d.kind,
            d.title,
            d.result.to_string(),
            d.source_label,
            d.provider,
            d.file_count,
            d.failed.to_string(),
            now(),
            d.project_id
        ],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn mark_accepted(c: &Connection, id: i64) -> rusqlite::Result<usize> {
    c.execute("UPDATE docs SET accepted=1 WHERE id=?1", [id])
}

pub fn update_doc_result(c: &Connection, id: i64, title: &str, result: &Value) -> rusqlite::Result<usize> {
    c.execute("UPDATE docs SET title=?1, result_json=?2 WHERE id=?3", params![title, result.to_string(), id])
}

pub fn delete_doc(c: &Connection, id: i64) -> rusqlite::Result<usize> {
    c.execute("DELETE FROM docs WHERE id=?1", [id])
}

/// Claude 앱에 정리를 맡기려고 넘겨 둔 글. 정리가 끝나면 지운다.
#[derive(Serialize)]
pub struct Note {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub chars: i64,
    pub preview: String,
    pub created_at: String,
    pub project_id: Option<i64>,
}

pub fn insert_note(c: &Connection, kind: &str, title: &str, body: &str, project_id: Option<i64>) -> rusqlite::Result<i64> {
    c.execute(
        "INSERT INTO notes (kind,title,body,created_at,project_id) VALUES (?1,?2,?3,?4,?5)",
        params![kind, title, body, now(), project_id],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn list_notes(c: &Connection) -> rusqlite::Result<Vec<Note>> {
    let mut st = c.prepare("SELECT id,kind,title,LENGTH(body),SUBSTR(body,1,200),created_at,project_id FROM notes ORDER BY id DESC")?;
    let rows = st.query_map([], |r| {
        Ok(Note {
            id: r.get(0)?,
            kind: r.get(1)?,
            title: r.get(2)?,
            chars: r.get(3)?,
            preview: r.get(4)?,
            created_at: r.get(5)?,
            project_id: r.get(6)?,
        })
    })?;
    rows.collect()
}

/// (종류, 제목, 본문, 프로젝트)
pub fn get_note(c: &Connection, id: i64) -> rusqlite::Result<Option<(String, String, String, Option<i64>)>> {
    c.query_row("SELECT kind,title,body,project_id FROM notes WHERE id=?1", [id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
    })
    .optional()
}

pub fn delete_note(c: &Connection, id: i64) -> rusqlite::Result<usize> {
    c.execute("DELETE FROM notes WHERE id=?1", [id])
}

pub fn get_setting(c: &Connection, key: &str) -> Option<String> {
    c.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0))
        .optional()
        .ok()
        .flatten()
}

pub fn set_setting(c: &Connection, key: &str, value: &str) -> rusqlite::Result<usize> {
    c.execute(
        "INSERT INTO settings (key,value) VALUES (?1,?2)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, value],
    )
}

#[derive(Serialize)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub open_count: i64,
}

pub fn list_projects(c: &Connection) -> rusqlite::Result<Vec<Project>> {
    let mut st = c.prepare(
        "SELECT p.id,p.name,(SELECT COUNT(*) FROM tasks t WHERE t.project_id=p.id AND t.status<>'done')
         FROM projects p ORDER BY p.name COLLATE NOCASE",
    )?;
    let rows = st.query_map([], |r| {
        Ok(Project { id: r.get(0)?, name: r.get(1)?, open_count: r.get(2)? })
    })?;
    rows.collect()
}

pub fn project_exists(c: &Connection, id: i64) -> bool {
    c.query_row("SELECT 1 FROM projects WHERE id=?1", [id], |_| Ok(()))
        .optional()
        .ok()
        .flatten()
        .is_some()
}

pub fn project_name_taken(c: &Connection, name: &str, except: Option<i64>) -> bool {
    c.query_row(
        "SELECT 1 FROM projects WHERE name=?1 COLLATE NOCASE AND id<>?2",
        params![name, except.unwrap_or(-1)],
        |_| Ok(()),
    )
    .optional()
    .ok()
    .flatten()
    .is_some()
}

pub fn save_project(c: &Connection, id: Option<i64>, name: &str) -> rusqlite::Result<i64> {
    match id {
        Some(id) => {
            c.execute("UPDATE projects SET name=?1 WHERE id=?2", params![name, id])?;
            Ok(id)
        }
        None => {
            c.execute("INSERT INTO projects (name,created_at) VALUES (?1,?2)", params![name, now()])?;
            Ok(c.last_insert_rowid())
        }
    }
}

/// 프로젝트만 지운다. 속한 일감과 기록은 '미분류'로 남는다(ON DELETE SET NULL).
pub fn delete_project(c: &Connection, id: i64) -> rusqlite::Result<usize> {
    c.execute("DELETE FROM projects WHERE id=?1", [id])
}
