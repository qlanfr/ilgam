use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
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
            created_at TEXT NOT NULL,
            done_at TEXT
         );
         CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    )?;
    // 예전 자료 종류 이름('kakao')을 지금 이름('chat')으로 맞춘다.
    conn.execute("UPDATE docs SET kind='chat' WHERE kind='kakao'", [])?;
    // 0.3.0이 만든 notes 표에는 정리가 끝난 때를 적는 done_at 칸이 없다. 없으면 더한다.
    add_note_done_at(&conn)?;
    Ok(conn)
}

/// notes 표에 done_at 칸이 있는지.
fn note_has_done_at(c: &Connection) -> rusqlite::Result<bool> {
    c.prepare("SELECT 1 FROM pragma_table_info('notes') WHERE name='done_at'")?.exists([])
}

/// 예전 버전이 만든 notes 표에 done_at 칸을 더한다. 넘겨 둔 글은 그대로 남고, 모두 아직 정리되지 않은 글이 된다.
fn add_note_done_at(c: &Connection) -> rusqlite::Result<()> {
    if note_has_done_at(c)? {
        return Ok(());
    }
    match c.execute("ALTER TABLE notes ADD COLUMN done_at TEXT", []) {
        Ok(_) => Ok(()),
        // 앱과 연결 모드(ilgam --mcp)가 같은 때에 처음 열면 다른 쪽이 먼저 더했을 수 있다. 칸이 생겼으면 된 것이다.
        Err(e) => {
            if note_has_done_at(c)? {
                Ok(())
            } else {
                Err(e)
            }
        }
    }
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

/// Claude 앱에 정리를 맡기려고 넘겨 둔 글. 정리가 끝나도 지우지 않고 끝난 때(done_at)만 적어 둔다.
/// 글을 지우는 것은 사용자가 앱에서 직접 한다(delete_note, take_note).
#[derive(Serialize)]
pub struct Note {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub chars: i64,
    pub preview: String,
    pub created_at: String,
    pub project_id: Option<i64>,
    /// 정리가 끝났는지. false면 Claude 앱이 가져가기를 기다리는 글이다.
    pub done: bool,
}

pub fn insert_note(c: &Connection, kind: &str, title: &str, body: &str, project_id: Option<i64>) -> rusqlite::Result<i64> {
    c.execute(
        "INSERT INTO notes (kind,title,body,created_at,project_id) VALUES (?1,?2,?3,?4,?5)",
        params![kind, title, body, now(), project_id],
    )?;
    Ok(c.last_insert_rowid())
}

/// 넘긴 글 전부. 기다리는 글이 먼저, 정리가 끝난 글이 그 뒤에 오고, 각각 새로 넘긴 글이 먼저다.
pub fn list_notes(c: &Connection) -> rusqlite::Result<Vec<Note>> {
    let mut st = c.prepare(
        "SELECT id,kind,title,LENGTH(body),SUBSTR(body,1,200),created_at,project_id,done_at IS NOT NULL
         FROM notes ORDER BY done_at IS NOT NULL, id DESC",
    )?;
    let rows = st.query_map([], |r| {
        Ok(Note {
            id: r.get(0)?,
            kind: r.get(1)?,
            title: r.get(2)?,
            chars: r.get(3)?,
            preview: r.get(4)?,
            created_at: r.get(5)?,
            project_id: r.get(6)?,
            done: r.get(7)?,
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

/// 넘긴 글에 정리가 끝났다고 적는다. 글은 지우지 않는다.
/// 바뀐 줄 수를 돌려준다. 그 id의 글이 없거나 이미 정리가 끝난 글이면 0이다.
pub fn finish_note(c: &Connection, id: i64) -> rusqlite::Result<usize> {
    c.execute("UPDATE notes SET done_at=?1 WHERE id=?2 AND done_at IS NULL", params![now(), id])
}

/// AI 정리 입력 칸에 쓰던 글을 저장해 두는 설정 이름. 앱을 껐다 켜거나 갑자기 꺼져도 글이 남는다.
pub const DRAFT: &str = "inbox_draft";

/// 넘긴 글을 입력 칸으로 되가져온다. 입력 칸에 있던 글(draft) 뒤에 본문 전체를 붙인 글을 돌려준다. 그 id의 글이 없으면 None.
/// 아직 기다리는 글이면 넘긴 것을 거두는 셈이라 목록에서 지우고, 정리가 끝난 글은 그대로 둔다.
/// 이어 붙인 글을 쓰던 글로 저장하는 것과 지우는 것을 한 트랜잭션으로 묶어, 그 사이 앱이 꺼져도 글이 어느 한쪽에는 남게 한다.
pub fn take_note(c: &Connection, id: i64, draft: &str) -> rusqlite::Result<Option<String>> {
    let tx = Transaction::new_unchecked(c, TransactionBehavior::Immediate)?;
    let body: Option<String> = tx.query_row("SELECT body FROM notes WHERE id=?1", [id], |r| r.get(0)).optional()?;
    let Some(body) = body else { return Ok(None) };
    let text = if draft.trim().is_empty() { body } else { format!("{}\n\n{body}", draft.trim_end()) };
    set_setting(&tx, DRAFT, &text)?;
    tx.execute("DELETE FROM notes WHERE id=?1 AND done_at IS NULL", [id])?;
    tx.commit()?;
    Ok(Some(text))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Connection {
        open(Path::new(":memory:")).unwrap()
    }

    /// 정리를 끝내도 글은 지워지지 않고 끝났다는 표시만 남는다.
    #[test]
    fn finishing_a_note_marks_it_and_keeps_the_text() {
        let c = mem();
        let id = insert_note(&c, "transcript", "주간 회의", "회의 원문", None).unwrap();
        assert!(!list_notes(&c).unwrap()[0].done);
        assert_eq!(finish_note(&c, id).unwrap(), 1);
        let notes = list_notes(&c).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!((notes[0].id, notes[0].done, notes[0].chars, notes[0].preview.as_str()), (id, true, 5, "회의 원문"));
        let (kind, title, body, project_id) = get_note(&c, id).unwrap().unwrap();
        assert_eq!((kind.as_str(), title.as_str(), body.as_str(), project_id), ("transcript", "주간 회의", "회의 원문", None));
        // 이미 끝난 글과 없는 글에는 아무것도 바뀌지 않는다.
        assert_eq!(finish_note(&c, id).unwrap(), 0);
        assert_eq!(finish_note(&c, id + 1).unwrap(), 0);
        assert_eq!(list_notes(&c).unwrap().len(), 1);
    }

    /// 도로 꺼내면 본문 전체를 돌려준다. 기다리던 글은 목록에서 빠지고, 정리가 끝난 글과 다른 글은 그대로 남는다.
    #[test]
    fn taking_a_note_returns_the_whole_text_and_removes_only_a_waiting_note() {
        let c = mem();
        // 목록의 미리보기(200자)보다 훨씬 긴 글도 전체를 돌려준다.
        let long = "가나다\n".repeat(2000);
        let waiting = insert_note(&c, "chat", "기다리는 글", &long, None).unwrap();
        let finished = insert_note(&c, "transcript", "끝난 글", "끝난 글의 원문", None).unwrap();
        let other = insert_note(&c, "chat", "남는 글", "남는 글의 원문", None).unwrap();
        finish_note(&c, finished).unwrap();
        assert_eq!(take_note(&c, waiting, "").unwrap().as_deref(), Some(long.as_str()));
        // 목록에서 빠진 글은 입력 칸에만 있으므로, 앱이 꺼져도 남도록 쓰던 글로 저장되어 있다.
        assert_eq!(get_setting(&c, DRAFT).as_deref(), Some(long.as_str()));
        // 입력 칸에 있던 글은 앞에 그대로 남는다.
        assert_eq!(take_note(&c, finished, "쓰던 글\n").unwrap().as_deref(), Some("쓰던 글\n\n끝난 글의 원문"));
        assert_eq!(get_setting(&c, DRAFT).as_deref(), Some("쓰던 글\n\n끝난 글의 원문"));
        // 기다리던 글은 없어졌고, 정리가 끝난 글은 몇 번을 꺼내도 남아 있다. 없는 글을 꺼내도 쓰던 글은 그대로다.
        assert_eq!(take_note(&c, waiting, "다른 글").unwrap(), None);
        assert_eq!(get_setting(&c, DRAFT).as_deref(), Some("쓰던 글\n\n끝난 글의 원문"));
        assert_eq!(take_note(&c, finished, " ").unwrap().as_deref(), Some("끝난 글의 원문"));
        let left: Vec<(i64, bool)> = list_notes(&c).unwrap().iter().map(|n| (n.id, n.done)).collect();
        assert_eq!(left, vec![(other, false), (finished, true)]);
        // 없는 글을 꺼내려 한 뒤에도 트랜잭션이 열린 채 남지 않는다.
        assert!(c.is_autocommit());
    }

    /// 목록은 기다리는 글이 먼저, 정리가 끝난 글이 그 뒤에 오고, 각각 새로 넘긴 글이 먼저다.
    #[test]
    fn notes_are_listed_waiting_first_then_finished_newest_first() {
        let c = mem();
        let ids: Vec<i64> = (1..=5).map(|i| insert_note(&c, "chat", &format!("글 {i}"), "본문", None).unwrap()).collect();
        // 넷째 글을 먼저, 둘째 글을 나중에 끝낸다. 끝낸 순서가 아니라 넘긴 순서를 따른다.
        finish_note(&c, ids[3]).unwrap();
        finish_note(&c, ids[1]).unwrap();
        let listed: Vec<(i64, bool)> = list_notes(&c).unwrap().iter().map(|n| (n.id, n.done)).collect();
        assert_eq!(listed, vec![(ids[4], false), (ids[2], false), (ids[0], false), (ids[3], true), (ids[1], true)]);
    }

    /// 0.3.0이 만든 DB에서 넘긴 글과 관계있는 부분. notes 표에 done_at 칸이 없다.
    const DB_0_3_0: &str = "PRAGMA journal_mode=WAL;
         CREATE TABLE projects (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            created_at TEXT NOT NULL
         );
         CREATE TABLE notes (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL,
            kind TEXT NOT NULL,
            title TEXT NOT NULL,
            body TEXT NOT NULL,
            created_at TEXT NOT NULL
         );
         INSERT INTO projects (name,created_at) VALUES ('런칭','2026-12-23 09:00:00');
         INSERT INTO notes (project_id,kind,title,body,created_at) VALUES (1,'transcript','주간 회의','회의 원문','2026-12-23 10:00:00');";

    /// 예전 버전이 만든 DB 파일을 열면 notes 표에 done_at 칸이 생기고, 넘겨 둔 글은 기다리는 글로 그대로 남는다.
    #[test]
    fn old_databases_get_the_done_column() {
        let dir = std::env::temp_dir().join(format!("ilgam-db-upgrade-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // 0.3.0: notes 표는 있지만 done_at 칸이 없다.
        let file = dir.join("0.3.0.db");
        {
            let old = Connection::open(&file).unwrap();
            old.execute_batch(DB_0_3_0).unwrap();
            assert!(!note_has_done_at(&old).unwrap());
        }
        {
            let c = open(&file).unwrap();
            assert!(note_has_done_at(&c).unwrap());
            let notes = list_notes(&c).unwrap();
            assert_eq!(notes.len(), 1);
            assert_eq!((notes[0].title.as_str(), notes[0].project_id, notes[0].done), ("주간 회의", Some(1), false));
            assert_eq!(get_note(&c, notes[0].id).unwrap().unwrap().2, "회의 원문");
            assert_eq!(finish_note(&c, notes[0].id).unwrap(), 1);
            // 앱과 연결 모드(ilgam --mcp)는 같은 파일을 함께 연다. 칸이 이미 있으면 그대로 두고, 끝났다는 표시도 남아 있다.
            let again = open(&file).unwrap();
            let notes = list_notes(&again).unwrap();
            assert_eq!((notes.len(), notes[0].done), (1, true));
            let id = insert_note(&again, "chat", "새 글", "새 원문", None).unwrap();
            assert_eq!(list_notes(&c).unwrap()[0].id, id);
        }

        // 0.2.0: notes 표가 아예 없다.
        let file = dir.join("0.2.0.db");
        {
            let old = Connection::open(&file).unwrap();
            old.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL); INSERT INTO settings (key,value) VALUES ('lang','ja');").unwrap();
        }
        {
            let c = open(&file).unwrap();
            assert!(note_has_done_at(&c).unwrap());
            assert_eq!(get_setting(&c, "lang").as_deref(), Some("ja"));
            let id = insert_note(&c, "chat", "새 글", "새 원문", None).unwrap();
            assert_eq!(finish_note(&c, id).unwrap(), 1);
            assert!(list_notes(&c).unwrap()[0].done);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
