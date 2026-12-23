mod ai;
mod db;
mod ingest;
mod job;
mod mcp;
mod stt;

use ai::AiConfig;
use db::TaskInput;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

pub struct AppState {
    pub db: Mutex<Connection>,
    pub http: reqwest::Client,
    pub job: Mutex<Option<(String, Arc<AtomicBool>)>>,
    /// 이 컴퓨터에서 받아쓰는 모델 파일을 두는 폴더
    pub models: stt::ModelDirs,
    /// 불러 둔 받아쓰기 모델 (모델 id, 컨텍스트). 한 번 불러오면 다음 조각부터 바로 쓴다.
    pub whisper: Mutex<Option<(String, Arc<whisper_rs::WhisperContext>)>>,
    /// 내려받는 중인 모델 (모델 id, 취소 깃발)
    pub model_dl: Mutex<Option<(String, Arc<AtomicBool>)>>,
}

const DB_ERROR: &str = "데이터를 저장하거나 불러오는 중 오류가 발생했습니다.";

fn conn<'a>(state: &'a State<'_, AppState>) -> MutexGuard<'a, Connection> {
    state.db.lock().unwrap_or_else(|e| e.into_inner())
}

/// 내부 오류 내용은 콘솔에만 남기고 사용자에게는 일반 메시지를 준다.
fn db_err(e: rusqlite::Error) -> String {
    eprintln!("db error: {e}");
    DB_ERROR.to_string()
}

/// 일감이 바뀌면 조금 뒤 모든 창(본 창·위젯)에 알려 다시 불러오게 한다.
fn changed(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(150)).await;
        let _ = app.emit("tasks-changed", ());
    });
}

// ---------- 프로젝트 ----------

#[tauri::command]
fn list_projects(state: State<'_, AppState>) -> Result<Vec<db::Project>, String> {
    db::list_projects(&conn(&state)).map_err(db_err)
}

#[tauri::command]
fn save_project(app: AppHandle, state: State<'_, AppState>, id: Option<i64>, name: String) -> Result<i64, String> {
    changed(&app);
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("프로젝트 이름을 입력해 주세요.".into());
    }
    if name.chars().count() > 40 {
        return Err("프로젝트 이름은 40자 이내로 입력해 주세요.".into());
    }
    let c = conn(&state);
    if db::project_name_taken(&c, &name, id) {
        return Err("같은 이름의 프로젝트가 이미 있습니다.".into());
    }
    db::save_project(&c, id, &name).map_err(db_err)
}

#[tauri::command]
fn delete_project(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    changed(&app);
    db::delete_project(&conn(&state), id).map(|_| ()).map_err(db_err)
}

fn check_project(c: &Connection, id: Option<i64>) -> Result<(), String> {
    match id {
        Some(id) if !db::project_exists(c, id) => Err("프로젝트를 찾을 수 없습니다.".into()),
        _ => Ok(()),
    }
}

// ---------- 일감 ----------

#[tauri::command]
fn list_tasks(state: State<'_, AppState>) -> Result<Vec<db::Task>, String> {
    db::list_tasks(&conn(&state)).map_err(db_err)
}

#[tauri::command]
fn save_task(app: AppHandle, state: State<'_, AppState>, mut task: TaskInput) -> Result<db::Task, String> {
    changed(&app);
    task.validate()?;
    let c = conn(&state);
    check_project(&c, task.project_id)?;
    let id = db::save_task(&c, &task, None).map_err(db_err)?;
    db::get_task(&c, id)
        .map_err(db_err)?
        .ok_or_else(|| "일감을 찾을 수 없습니다.".to_string())
}

#[tauri::command]
fn set_task_status(app: AppHandle, state: State<'_, AppState>, id: i64, status: String) -> Result<(), String> {
    changed(&app);
    if !db::STATUSES.contains(&status.as_str()) {
        return Err("상태 값이 올바르지 않습니다.".into());
    }
    db::set_status(&conn(&state), id, &status).map(|_| ()).map_err(db_err)
}

#[tauri::command]
fn delete_task(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    changed(&app);
    db::delete_task(&conn(&state), id).map(|_| ()).map_err(db_err)
}

// ---------- 정리 기록 ----------

#[tauri::command]
fn list_docs(state: State<'_, AppState>) -> Result<Vec<db::Doc>, String> {
    db::list_docs(&conn(&state)).map_err(db_err)
}

#[tauri::command]
fn delete_doc(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    db::delete_doc(&conn(&state), id).map(|_| ()).map_err(db_err)
}

/// 글 안의 화자 표시(예: "화자 A")를 이름으로 바꾼다. "화자 A1", "화자 AB"처럼 더 긴 표시는 건드리지 않는다.
fn replace_label(text: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(from) {
        let after = &rest[i + from.len()..];
        out.push_str(&rest[..i]);
        if after.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) {
            out.push_str(from);
        } else {
            out.push_str(to);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

fn rename_in_value(v: &mut serde_json::Value, pairs: &[(String, String)]) {
    match v {
        serde_json::Value::String(s) => {
            for (from, to) in pairs {
                if s.contains(from.as_str()) {
                    *s = replace_label(s, from, to);
                }
            }
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(|x| rename_in_value(x, pairs)),
        serde_json::Value::Object(o) => o.values_mut().for_each(|x| rename_in_value(x, pairs)),
        _ => {}
    }
}

#[derive(Deserialize)]
struct SpeakerName {
    from: String,
    to: String,
}

/// 정리 결과에 나온 화자 표시를 사용자가 적은 이름으로 한 번에 바꿔 저장한다.
#[tauri::command]
fn rename_speakers(state: State<'_, AppState>, doc: i64, names: Vec<SpeakerName>) -> Result<db::Doc, String> {
    let bad = || "바꿀 이름이 올바르지 않습니다.".to_string();
    if names.is_empty() || names.len() > 30 {
        return Err(bad());
    }
    let mut pairs = Vec::new();
    for n in &names {
        let (from, to) = (n.from.trim(), n.to.trim());
        if from.is_empty() || to.is_empty() || from.chars().count() > 30 || to.chars().count() > 60 || to.chars().any(char::is_control) {
            return Err(bad());
        }
        pairs.push((from.to_string(), to.to_string()));
    }
    let c = conn(&state);
    let mut d = db::get_doc(&c, doc).map_err(db_err)?.ok_or_else(|| "정리 기록을 찾지 못했습니다.".to_string())?;
    let mut title = serde_json::Value::String(d.title.clone());
    rename_in_value(&mut title, &pairs);
    rename_in_value(&mut d.result, &pairs);
    d.title = title.as_str().unwrap_or(&d.title).to_string();
    db::update_doc_result(&c, doc, &d.title, &d.result).map_err(db_err)?;
    Ok(d)
}

/// 사용자가 검토해 고른 제안만 일감으로 등록한다. 전부 성공하거나 전부 취소된다.
#[tauri::command]
fn accept_tasks(app: AppHandle, state: State<'_, AppState>, doc: i64, mut tasks: Vec<TaskInput>) -> Result<usize, String> {
    changed(&app);
    if tasks.len() > 2000 {
        return Err("한 번에 등록할 수 있는 일감 수를 넘었습니다.".into());
    }
    for t in tasks.iter_mut() {
        t.id = None;
        t.validate()?;
    }
    let mut c = conn(&state);
    let project_id = db::get_doc(&c, doc)
        .map_err(db_err)?
        .ok_or_else(|| "정리 기록을 찾을 수 없습니다.".to_string())?
        .project_id;
    let tx = c.transaction().map_err(db_err)?;
    for t in tasks.iter_mut() {
        t.project_id = project_id;
        db::save_task(&tx, t, Some(doc)).map_err(db_err)?;
    }
    db::mark_accepted(&tx, doc).map_err(db_err)?;
    tx.commit().map_err(db_err)?;
    Ok(tasks.len())
}

// ---------- 설정 · API 키 ----------

const KEY_SERVICE: &str = "ilgam";

fn key_get(provider: &str) -> Option<String> {
    keyring::Entry::new(KEY_SERVICE, &format!("{provider}_api_key"))
        .ok()?
        .get_password()
        .ok()
        .filter(|k| !k.is_empty())
}

fn key_set(provider: &str, value: &str) -> Result<(), String> {
    let fail = |_| "API 키를 이 컴퓨터의 보안 저장소에 저장하지 못했습니다.".to_string();
    let entry = keyring::Entry::new(KEY_SERVICE, &format!("{provider}_api_key")).map_err(fail)?;
    if value.is_empty() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(fail(e)),
        }
    } else {
        entry.set_password(value).map_err(fail)
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Settings {
    pub provider: String,
    pub transcriber: String,
    pub claude_model: String,
    pub openai_model: String,
    pub openai_transcribe_model: String,
    /// OpenAI 화자 구분 받아쓰기 모델. 비어 있으면 화자 구분을 하지 않는다.
    #[serde(default)]
    pub openai_diarize_model: String,
    pub gemini_model: String,
    /// 화면·AI 결과 언어(ko, en, ja, zh). 아직 정하지 않았으면 빈 문자열.
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub has_claude_key: bool,
    #[serde(default)]
    pub has_openai_key: bool,
    #[serde(default)]
    pub has_gemini_key: bool,
    /// 이 컴퓨터에서 받아쓸 때 쓸 모델(small, turbo)
    #[serde(default)]
    pub local_model: String,
    /// 고른 모델을 이미 내려받았는지
    #[serde(default)]
    pub has_local_model: bool,
}

pub const LANGS: [&str; 4] = ["ko", "en", "ja", "zh"];

fn load_settings(c: &Connection) -> Settings {
    let get = |k: &str, d: &str| db::get_setting(c, k).filter(|v| !v.is_empty()).unwrap_or_else(|| d.to_string());
    Settings {
        provider: get("provider", "claude"),
        transcriber: get("transcriber", "openai"),
        claude_model: get("claude_model", "claude-opus-5-5"),
        openai_model: get("openai_model", "gpt-6.3-astra"),
        openai_transcribe_model: get("openai_transcribe_model", "gpt-transcribe"),
        // 빈 값은 "화자 구분 끔"이라 그대로 둔다. 한 번도 저장한 적이 없을 때만 기본값을 쓴다.
        openai_diarize_model: db::get_setting(c, "openai_diarize_model").unwrap_or_else(|| "gpt-4o-transcribe-diarize".to_string()),
        gemini_model: get("gemini_model", "gemini-3.8-flash"),
        lang: db::get_setting(c, "lang").filter(|l| LANGS.contains(&l.as_str())).unwrap_or_default(),
        has_claude_key: key_get("claude").is_some(),
        has_openai_key: key_get("openai").is_some(),
        has_gemini_key: key_get("gemini").is_some(),
        local_model: db::get_setting(c, "local_model").filter(|m| stt::model(m).is_some()).unwrap_or_else(|| "small".to_string()),
        has_local_model: false,
    }
}

/// 설정에 "고른 모델을 받아 두었는지"까지 채워 화면에 돌려준다.
fn settings_view(c: &Connection, models: &stt::ModelDirs) -> Settings {
    let mut s = load_settings(c);
    s.has_local_model = stt::model(&s.local_model).is_some_and(|m| models.find(m).is_some());
    s
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    Ok(settings_view(&conn(&state), &state.models))
}

/// 키 값: 생략(null)이면 그대로 두고, 빈 문자열이면 지우고, 값이 있으면 바꾼다.
#[derive(Deserialize, Default)]
pub struct KeyInput {
    #[serde(default)]
    pub claude: Option<String>,
    #[serde(default)]
    pub openai: Option<String>,
    #[serde(default)]
    pub gemini: Option<String>,
}

#[tauri::command]
fn save_settings(app: AppHandle, state: State<'_, AppState>, settings: Settings, keys: KeyInput) -> Result<Settings, String> {
    if !settings.lang.is_empty() && !LANGS.contains(&settings.lang.as_str()) {
        return Err("언어 값이 올바르지 않습니다.".into());
    }
    if !ai::PROVIDERS.contains(&settings.provider.as_str()) {
        return Err("기본 AI 값이 올바르지 않습니다.".into());
    }
    if !["openai", "gemini", "local"].contains(&settings.transcriber.as_str()) || stt::model(&settings.local_model).is_none() {
        return Err("받아쓰기 설정 값이 올바르지 않습니다.".into());
    }
    let models = [
        ("claude_model", &settings.claude_model),
        ("openai_model", &settings.openai_model),
        ("openai_transcribe_model", &settings.openai_transcribe_model),
        ("openai_diarize_model", &settings.openai_diarize_model),
        ("gemini_model", &settings.gemini_model),
    ];
    for (_, m) in models {
        if !ai::valid_model(m.trim()) {
            return Err("모델 이름에는 영문, 숫자, '.', '-', '_'만 쓸 수 있습니다.".into());
        }
    }
    for (provider, value) in [("claude", &keys.claude), ("openai", &keys.openai), ("gemini", &keys.gemini)] {
        if let Some(v) = value {
            let v = v.trim();
            if v.len() > 400 || v.chars().any(|c| c.is_whitespace() || c.is_control()) {
                return Err("API 키 형식이 올바르지 않습니다.".into());
            }
            key_set(provider, v)?;
        }
    }
    let c = conn(&state);
    db::set_setting(&c, "provider", &settings.provider).map_err(db_err)?;
    db::set_setting(&c, "transcriber", &settings.transcriber).map_err(db_err)?;
    db::set_setting(&c, "local_model", &settings.local_model).map_err(db_err)?;
    for (k, m) in models {
        db::set_setting(&c, k, m.trim()).map_err(db_err)?;
    }
    if !settings.lang.is_empty() {
        db::set_setting(&c, "lang", &settings.lang).map_err(db_err)?;
        let _ = app.emit("lang-changed", &settings.lang);
    }
    Ok(settings_view(&c, &state.models))
}

/// 화면 언어만 바꾼다(첫 실행 때 OS 언어를 기록하는 데도 쓴다).
#[tauri::command]
fn set_lang(app: AppHandle, state: State<'_, AppState>, lang: String) -> Result<(), String> {
    if !LANGS.contains(&lang.as_str()) {
        return Err("언어 값이 올바르지 않습니다.".into());
    }
    db::set_setting(&conn(&state), "lang", &lang).map_err(db_err)?;
    let _ = app.emit("lang-changed", &lang);
    Ok(())
}

fn provider_label(p: &str) -> &'static str {
    match p {
        "claude" => "Claude",
        "openai" => "OpenAI",
        _ => "Gemini",
    }
}

// ---------- 앱 정보 · 업데이트 · 후원 ----------
const REPO_URL: &str = "https://github.com/qlanfr/ilgam";
/// 후원 페이지 주소. 비어 있으면 후원 버튼이 보이지 않는다.
const SPONSOR_URL: &str = "";
/// 스토어용 빌드는 스토어가 업데이트하므로 앱 안의 자동 업데이트를 쓰지 않는다.
const UPDATER_ON: bool = !cfg!(feature = "store");

fn sponsor_url() -> &'static str {
    if cfg!(feature = "no-sponsor") { "" } else { SPONSOR_URL }
}

#[derive(Serialize)]
struct AppInfo {
    version: String,
    updater: bool,
    sponsor: bool,
    /// 이 앱 실행 파일의 경로. Claude 앱 연결 설정에 그대로 넣는다.
    exe: String,
}

#[tauri::command]
fn app_info(app: AppHandle) -> AppInfo {
    let exe = std::env::current_exe().ok().and_then(|p| p.to_str().map(|s| s.trim_start_matches(r"\\?\").to_string())).unwrap_or_default();
    AppInfo { version: app.package_info().version.to_string(), updater: UPDATER_ON, sponsor: !sponsor_url().is_empty(), exe }
}

#[derive(Serialize)]
struct UpdateInfo {
    version: String,
}

async fn find_update(app: &AppHandle) -> Result<Option<tauri_plugin_updater::Update>, String> {
    use tauri_plugin_updater::UpdaterExt;
    if !UPDATER_ON {
        return Ok(None);
    }
    let fail = |_| "업데이트를 확인하지 못했습니다. 인터넷 연결을 확인해 주세요.".to_string();
    app.updater().map_err(fail)?.check().await.map_err(fail)
}

/// 새 버전이 있으면 그 버전을 돌려준다. 내려받지는 않는다.
#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    Ok(find_update(&app).await?.map(|u| UpdateInfo { version: u.version }))
}

/// 새 버전을 내려받아 설치하고 앱을 다시 시작한다. 사용자가 버튼을 눌렀을 때만 부른다.
#[tauri::command]
async fn install_update(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if state.job.lock().map(|j| j.is_some()).unwrap_or(false) {
        return Err("분석이 끝난 뒤에 업데이트해 주세요.".into());
    }
    let Some(update) = find_update(&app).await? else {
        return Ok(());
    };
    let progress = app.clone();
    let mut done: u64 = 0;
    update
        .download_and_install(
            move |chunk, total| {
                done += chunk as u64;
                let _ = progress.emit("update-progress", json!({ "done": done, "total": total }));
            },
            || {},
        )
        .await
        .map_err(|_| "업데이트를 설치하지 못했습니다. 잠시 뒤에 다시 시도해 주세요.".to_string())?;
    app.restart()
}

/// 정해 둔 주소만 기본 브라우저로 연다. 화면에서 임의의 주소를 넘길 수 없다.
#[tauri::command]
fn open_link(app: AppHandle, kind: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let url = match kind.as_str() {
        "repo" => REPO_URL,
        "sponsor" if !sponsor_url().is_empty() => sponsor_url(),
        _ => return Err("링크를 열지 못했습니다.".into()),
    };
    app.opener().open_url(url, None::<&str>).map_err(|_| "링크를 열지 못했습니다.".to_string())
}

/// 받아쓰기 엔진: 설정에서 고른 쪽에 키가 없으면 다른 쪽을 쓴다.
fn pick_transcriber(s: &Settings) -> Option<AiConfig> {
    let make = |p: &str| {
        key_get(p).map(|key| AiConfig {
            provider: p.to_string(),
            model: if p == "openai" { s.openai_transcribe_model.clone() } else { s.gemini_model.clone() },
            key,
        })
    };
    let (first, second) = if s.transcriber == "gemini" { ("gemini", "openai") } else { ("openai", "gemini") };
    make(first).or_else(|| make(second))
}

enum SttEngine {
    Cloud(AiConfig),
    Local(&'static stt::Model),
}

const NO_ENGINE: &str = "받아쓰기를 쓰려면 설정에서 이 컴퓨터용 받아쓰기 모델을 받거나 OpenAI 또는 Gemini 키를 입력해 주세요.";

/// 마이크 받아쓰기 엔진: 설정에서 "이 컴퓨터"를 골랐고 모델이 있으면 그것을, 아니면 키가 있는 AI를, 그것도 없으면 받아 둔 모델을 쓴다.
fn pick_engine(s: &Settings, models: &stt::ModelDirs) -> Option<SttEngine> {
    let local = stt::model(&s.local_model).filter(|m| models.find(m).is_some());
    if s.transcriber == "local" {
        if let Some(m) = local {
            return Some(SttEngine::Local(m));
        }
    }
    pick_transcriber(s).map(SttEngine::Cloud).or(local.map(SttEngine::Local))
}

/// 이 컴퓨터에서 받아쓴다. 모델을 처음 불러올 때는 몇 초 걸린다.
async fn transcribe_local(state: &State<'_, AppState>, m: &'static stt::Model, wav: Vec<u8>, lang: String) -> Result<String, String> {
    let samples = stt::wav_samples(&wav).ok_or_else(|| "녹음 조각이 올바르지 않습니다.".to_string())?;
    let cached = {
        let guard = state.whisper.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().filter(|(id, _)| id == m.id).map(|(_, ctx)| ctx.clone())
    };
    let dirs = state.models.clone();
    let (ctx, text) = tauri::async_runtime::spawn_blocking(move || {
        let ctx = match cached {
            Some(ctx) => ctx,
            None => {
                let file = dirs.find(m).ok_or_else(|| NO_ENGINE.to_string())?;
                Arc::new(stt::load(&file)?)
            }
        };
        let text = stt::transcribe(&ctx, samples, &lang)?;
        Ok::<_, String>((ctx, text))
    })
    .await
    .map_err(|_| "이 컴퓨터에서 받아쓰지 못했습니다.".to_string())??;
    *state.whisper.lock().unwrap_or_else(|e| e.into_inner()) = Some((m.id.to_string(), ctx));
    Ok(text)
}

/// 마이크로 녹음한 짧은 조각(16kHz 모노 WAV, base64)을 글로 받아 적는다.
#[tauri::command]
async fn transcribe_chunk(state: State<'_, AppState>, wav: String) -> Result<String, String> {
    use base64::Engine;
    let bad = || "녹음 조각이 올바르지 않습니다.".to_string();
    // 10초 조각은 약 320KB다. 넉넉히 잡아도 4MB를 넘으면 받지 않는다.
    if wav.len() > 6 * 1024 * 1024 {
        return Err(bad());
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(wav.as_bytes()).map_err(|_| bad())?;
    if bytes.len() < 44 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad());
    }
    let s = load_settings(&conn(&state));
    match pick_engine(&s, &state.models).ok_or_else(|| NO_ENGINE.to_string())? {
        SttEngine::Cloud(cfg) => {
            let http = state.http.clone();
            ai::transcribe_wav(&http, &cfg, bytes).await
        }
        SttEngine::Local(m) => {
            let lang = if s.lang.is_empty() { "ko".to_string() } else { s.lang.clone() };
            transcribe_local(&state, m, bytes, lang).await
        }
    }
}

// ---------- 이 컴퓨터용 받아쓰기 모델 ----------

#[derive(Serialize)]
struct LocalModel {
    id: &'static str,
    size: u64,
    ready: bool,
    /// 앱에 함께 들어 있는 모델(스토어판). 지울 수 없다.
    bundled: bool,
    downloading: bool,
}

#[tauri::command]
fn local_models(state: State<'_, AppState>) -> Vec<LocalModel> {
    let busy = state.model_dl.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(id, _)| id.clone());
    stt::MODELS
        .iter()
        .map(|m| LocalModel {
            id: m.id,
            size: m.size,
            ready: state.models.find(m).is_some(),
            bundled: state.models.is_bundled(m),
            downloading: busy.as_deref() == Some(m.id),
        })
        .collect()
}

const DL_CANCELLED: &str = "모델 받기를 취소했습니다.";

async fn fetch_model(app: &AppHandle, dir: &std::path::Path, m: &'static stt::Model, cancel: &AtomicBool) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    use std::io::Write;
    let net = |_| "모델을 내려받지 못했습니다. 인터넷 연결을 확인하고 다시 시도해 주세요.".to_string();
    let disk = |_| "모델 파일을 저장하지 못했습니다. 디스크 공간을 확인해 주세요.".to_string();
    std::fs::create_dir_all(dir).map_err(disk)?;
    // 수백 MB라 전체 시간 제한은 두지 않고, 연결과 무응답만 제한한다.
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .build()
        .map_err(net)?;
    let mut res = http.get(stt::url(m)).send().await.map_err(net)?;
    if !res.status().is_success() {
        return Err(format!("모델을 내려받지 못했습니다. (HTTP {})", res.status().as_u16()));
    }
    let part = TempFile(dir.join(format!("{}.part", m.file)));
    let mut file = std::fs::File::create(&part.0).map_err(disk)?;
    let mut hash = Sha256::new();
    let (mut done, mut told) = (0u64, 0u64);
    while let Some(chunk) = res.chunk().await.map_err(net)? {
        if cancel.load(Ordering::Relaxed) {
            return Err(DL_CANCELLED.into());
        }
        done += chunk.len() as u64;
        if done > m.size {
            break;
        }
        hash.update(&chunk);
        file.write_all(&chunk).map_err(disk)?;
        if done - told >= 2 * 1024 * 1024 {
            told = done;
            let _ = app.emit("model-progress", json!({"id": m.id, "done": done, "total": m.size}));
        }
    }
    file.flush().map_err(disk)?;
    drop(file);
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if done != m.size || digest != m.sha256 {
        return Err("내려받은 모델 파일이 올바르지 않습니다. 다시 시도해 주세요.".into());
    }
    std::fs::rename(&part.0, stt::path(dir, m)).map_err(disk)
}

/// 받아쓰기 모델을 내려받는다. 진행 상황은 model-progress 이벤트로 알린다.
#[tauri::command]
async fn download_model(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    let m = stt::model(&id).ok_or_else(|| "받아쓰기 설정 값이 올바르지 않습니다.".to_string())?;
    if state.models.find(m).is_some() {
        return Ok(());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut busy = state.model_dl.lock().unwrap_or_else(|e| e.into_inner());
        if busy.is_some() {
            return Err("이미 모델을 받는 중입니다.".into());
        }
        *busy = Some((m.id.to_string(), cancel.clone()));
    }
    let out = fetch_model(&app, &state.models.user, m, &cancel).await;
    *state.model_dl.lock().unwrap_or_else(|e| e.into_inner()) = None;
    out
}

#[tauri::command]
fn cancel_model_download(state: State<'_, AppState>) {
    if let Some((_, cancel)) = state.model_dl.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        cancel.store(true, Ordering::Relaxed);
    }
}

#[tauri::command]
fn delete_model(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let m = stt::model(&id).ok_or_else(|| "받아쓰기 설정 값이 올바르지 않습니다.".to_string())?;
    {
        let mut loaded = state.whisper.lock().unwrap_or_else(|e| e.into_inner());
        if loaded.as_ref().is_some_and(|(loaded_id, _)| loaded_id == m.id) {
            *loaded = None;
        }
    }
    match std::fs::remove_file(stt::path(&state.models.user, m)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("모델 파일을 지우지 못했습니다. 받아쓰기를 멈춘 뒤 다시 시도해 주세요.".into()),
    }
}

// ---------- Claude 앱에 넘길 글 ----------

/// 붙여넣었거나 받아쓴 글을 Claude 앱이 가져가 정리하도록 맡겨 둔다.
#[tauri::command]
fn save_note(state: State<'_, AppState>, kind: String, text: String, project: Option<i64>) -> Result<i64, String> {
    let text = text.trim();
    if !["auto", "chat", "transcript"].contains(&kind.as_str()) {
        return Err("자료 종류 값이 올바르지 않습니다.".into());
    }
    if text.is_empty() {
        return Err("넘길 글이 없습니다.".into());
    }
    if text.len() > 4 * 1024 * 1024 {
        return Err("글이 너무 깁니다. 나눠서 넘겨 주세요.".into());
    }
    let first = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let mut title: String = first.chars().take(60).collect();
    if first.chars().count() > 60 {
        title.push('…');
    }
    let c = conn(&state);
    let project = project.filter(|id| db::project_exists(&c, *id));
    db::insert_note(&c, &kind, &title, text, project).map_err(db_err)
}

#[tauri::command]
fn list_notes(state: State<'_, AppState>) -> Result<Vec<db::Note>, String> {
    db::list_notes(&conn(&state)).map_err(db_err)
}

#[tauri::command]
fn delete_note(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    db::delete_note(&conn(&state), id).map(|_| ()).map_err(db_err)
}

/// 임시 파일을 범위를 벗어날 때 지운다.
struct TempFile(std::path::PathBuf);
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// 마이크로 녹음한 전체 녹음(base64)을 화자를 구분해 다시 받아 적는다. 녹음을 멈춘 뒤 한 번 부른다.
#[tauri::command]
async fn transcribe_recording(state: State<'_, AppState>, audio: String, mime: String) -> Result<String, String> {
    use base64::Engine;
    let bad = || "녹음이 올바르지 않습니다.".to_string();
    // 원본 48MB(base64로 64MB)까지 받는다. 32kbps 녹음으로 3시간쯤이다.
    if audio.len() > 64 * 1024 * 1024 {
        return Err("녹음이 너무 길어 화자를 구분하지 못했습니다.".into());
    }
    let ext = if mime.contains("webm") {
        "webm"
    } else if mime.contains("mp4") {
        "m4a"
    } else if mime.contains("ogg") {
        "ogg"
    } else {
        return Err(bad());
    };
    let bytes = base64::engine::general_purpose::STANDARD.decode(audio.as_bytes()).map_err(|_| bad())?;
    if bytes.len() < 1000 {
        return Err(bad());
    }
    let (cfg, diarize) = {
        let s = load_settings(&conn(&state));
        let cfg = pick_transcriber(&s)
            .ok_or_else(|| "받아쓰기에 쓸 OpenAI 또는 Gemini 키가 없습니다. 설정에서 키를 입력해 주세요.".to_string())?;
        (cfg, s.openai_diarize_model)
    };
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let file = TempFile(std::env::temp_dir().join(format!("ilgam-rec-{}-{stamp}.{ext}", std::process::id())));
    std::fs::write(&file.0, &bytes).map_err(|_| "녹음을 임시로 저장하지 못했습니다.".to_string())?;
    drop(bytes);
    let http = state.http.clone();
    ai::transcribe(&http, &cfg, &file.0, &diarize).await
}

/// 이번 분석에 쓸 AI와 받아쓰기 엔진을 정한다. 키가 없으면 여기서 바로 알려 준다.
fn resolve(c: &Connection, provider: Option<&str>) -> Result<job::Resolved, String> {
    let s = load_settings(c);
    let provider = provider.unwrap_or(&s.provider).to_string();
    if !ai::PROVIDERS.contains(&provider.as_str()) {
        return Err("지원하지 않는 AI입니다.".into());
    }
    let key = key_get(&provider)
        .ok_or_else(|| format!("{} API 키가 없습니다. 설정에서 키를 입력해 주세요.", provider_label(&provider)))?;
    let model = match provider.as_str() {
        "claude" => s.claude_model.clone(),
        "openai" => s.openai_model.clone(),
        _ => s.gemini_model.clone(),
    };
    Ok(job::Resolved {
        ai: AiConfig { provider, model, key },
        transcriber: pick_transcriber(&s),
        diarize_model: s.openai_diarize_model.clone(),
        lang: if s.lang.is_empty() { "ko".into() } else { s.lang.clone() },
    })
}

// ---------- 분석 작업 ----------

#[derive(Serialize)]
struct ScanResult {
    total: usize,
    text: usize,
    image: usize,
    pdf: usize,
    audio: usize,
    skipped: usize,
    bytes: u64,
}

/// 끌어다 놓은 파일·폴더에 지원 형식이 몇 개 들어 있는지 센다.
#[tauri::command]
async fn scan_paths(paths: Vec<String>) -> Result<ScanResult, String> {
    let (files, skipped) = tokio::task::spawn_blocking(move || ingest::scan(&paths))
        .await
        .map_err(|_| "파일 목록을 읽지 못했습니다.".to_string())?;
    let count = |k: &[ingest::Kind]| files.iter().filter(|f| k.contains(&f.kind)).count();
    Ok(ScanResult {
        total: files.len(),
        text: count(&[ingest::Kind::Text, ingest::Kind::Office]),
        image: count(&[ingest::Kind::Image]),
        pdf: count(&[ingest::Kind::Pdf]),
        audio: count(&[ingest::Kind::Audio]),
        skipped,
        bytes: files.iter().map(|f| f.size).sum(),
    })
}

#[tauri::command]
async fn start_analysis(app: AppHandle, state: State<'_, AppState>, input: job::JobInput) -> Result<String, String> {
    if input.text.trim().is_empty() && input.paths.is_empty() {
        return Err("정리할 내용을 붙여넣거나 파일을 넣어 주세요.".into());
    }
    if !["auto", "chat", "transcript"].contains(&input.kind.as_str()) {
        return Err("자료 종류가 올바르지 않습니다.".into());
    }
    let resolved = {
        let c = conn(&state);
        check_project(&c, input.project_id)?;
        resolve(&c, input.provider.as_deref())?
    };
    let job_id = format!("job-{}", chrono::Utc::now().timestamp_millis());
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut slot = state.job.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            return Err("이미 분석이 진행 중입니다.".into());
        }
        *slot = Some((job_id.clone(), cancel.clone()));
    }
    let id = job_id.clone();
    tauri::async_runtime::spawn(async move {
        let res = job::run(app.clone(), id.clone(), input, resolved, cancel).await;
        *app.state::<AppState>().job.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let _ = match res {
            Ok(out) => app.emit("job-done", json!({"job_id": id, "doc_id": out.doc_id, "failed": out.failed})),
            Err(message) => app.emit("job-error", json!({"job_id": id, "message": message})),
        };
    });
    Ok(job_id)
}

#[tauri::command]
fn cancel_analysis(state: State<'_, AppState>) -> Result<(), String> {
    if let Some((_, cancel)) = state.job.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        cancel.store(true, Ordering::Relaxed);
    }
    Ok(())
}

// ---------- 바탕화면 위젯 ----------

fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn setting(app: &AppHandle, key: &str) -> Option<String> {
    let state = app.state::<AppState>();
    let c = state.db.lock().unwrap_or_else(|e| e.into_inner());
    db::get_setting(&c, key)
}

fn set_setting(app: &AppHandle, key: &str, value: &str) {
    let state = app.state::<AppState>();
    let c = state.db.lock().unwrap_or_else(|e| e.into_inner());
    let _ = db::set_setting(&c, key, value);
}

fn open_widget(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window("widget").is_some() {
        return Ok(());
    }
    let pinned = setting(app, "widget_pin").as_deref() != Some("0");
    let w = tauri::WebviewWindowBuilder::new(app, "widget", tauri::WebviewUrl::App("widget.html".into()))
        .title("일감 위젯")
        .inner_size(320.0, 460.0)
        .min_inner_size(260.0, 220.0)
        .decorations(false)
        .skip_taskbar(true)
        .always_on_top(pinned)
        .build()
        .map_err(|_| "위젯을 열지 못했습니다.".to_string())?;
    // 지난번 위치가 지금 연결된 모니터 안에 있을 때만 그 자리로 옮긴다.
    let pos = setting(app, "widget_pos").and_then(|v| {
        let (x, y) = v.split_once(',')?;
        Some((x.parse::<i32>().ok()?, y.parse::<i32>().ok()?))
    });
    if let Some((x, y)) = pos {
        let visible = w.available_monitors().unwrap_or_default().iter().any(|m| {
            let (p, s) = (m.position(), m.size());
            x >= p.x && y >= p.y && x < p.x + s.width as i32 - 80 && y < p.y + s.height as i32 - 80
        });
        if visible {
            let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
        }
    }
    Ok(())
}

#[tauri::command]
fn widget_is_open(app: AppHandle) -> bool {
    app.get_webview_window("widget").is_some()
}

/// 위젯을 켜거나 끈다. 켜진 상태면 true.
#[tauri::command]
async fn toggle_widget(app: AppHandle) -> Result<bool, String> {
    if let Some(w) = app.get_webview_window("widget") {
        set_setting(&app, "widget_open", "0");
        // 본 창이 숨겨져 있으면 앱이 사라진 것처럼 보이므로 다시 보여 준다.
        show_main_window(&app);
        let _ = w.close();
        return Ok(false);
    }
    open_widget(&app)?;
    set_setting(&app, "widget_open", "1");
    Ok(true)
}

#[tauri::command]
fn widget_pin(app: AppHandle, pinned: Option<bool>) -> bool {
    if let Some(p) = pinned {
        set_setting(&app, "widget_pin", if p { "1" } else { "0" });
        if let Some(w) = app.get_webview_window("widget") {
            let _ = w.set_always_on_top(p);
        }
    }
    setting(&app, "widget_pin").as_deref() != Some("0")
}

#[tauri::command]
async fn show_main(app: AppHandle) -> Result<(), String> {
    show_main_window(&app);
    Ok(())
}

pub fn run() {
    // `ilgam --mcp`: 창 없이 Claude 같은 AI 앱과 표준 입출력으로 통신한다.
    if std::env::args().any(|a| a == "--mcp") {
        return mcp::serve();
    }
    let mut builder = tauri::Builder::default();
    // 이미 켜져 있을 때 아이콘을 또 누르면 새로 띄우지 않고 기존 창을 보여 준다.
    // 맥 앱스토어판은 샌드박스가 이 플러그인의 소켓(/tmp)을 막고, 맥이 앱 중복 실행을 직접 막아 주므로 뺀다.
    if !(cfg!(feature = "store") && cfg!(target_os = "macos")) {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main_window(app)));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .on_window_event(|window, event| match event {
            // 위젯이 켜져 있으면 본 창은 닫지 않고 숨겨서 위젯이 계속 떠 있게 한다.
            WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
                if window.app_handle().get_webview_window("widget").is_some() {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
            WindowEvent::Moved(pos) if window.label() == "widget" => {
                set_setting(window.app_handle(), "widget_pos", &format!("{},{}", pos.x, pos.y));
            }
            _ => {}
        })
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db = db::open(&dir.join("ilgam.db"))?;
            let http = reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(20))
                .timeout(Duration::from_secs(600))
                .build()?;
            app.manage(AppState {
                db: Mutex::new(db),
                http,
                job: Mutex::new(None),
                models: stt::ModelDirs {
                    user: dir.join("models"),
                    bundled: app.path().resource_dir().ok().map(|d| d.join("models")),
                },
                whisper: Mutex::new(None),
                model_dl: Mutex::new(None),
            });
            if setting(app.handle(), "widget_open").as_deref() == Some("1") {
                let _ = open_widget(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_projects,
            save_project,
            delete_project,
            list_tasks,
            save_task,
            set_task_status,
            delete_task,
            list_docs,
            delete_doc,
            accept_tasks,
            rename_speakers,
            get_settings,
            save_settings,
            set_lang,
            scan_paths,
            start_analysis,
            transcribe_chunk,
            transcribe_recording,
            local_models,
            download_model,
            cancel_model_download,
            delete_model,
            save_note,
            list_notes,
            delete_note,
            cancel_analysis,
            widget_is_open,
            toggle_widget,
            widget_pin,
            show_main,
            app_info,
            check_update,
            install_update,
            open_link,
        ])
        .run(tauri::generate_context!())
        .expect("앱을 시작하지 못했습니다");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaker_labels_are_renamed_everywhere_but_longer_labels_are_kept() {
        let mut v = json!({
            "summary": "화자 A가 견적서를 맡았다. 화자 A1과 화자 AB는 다른 사람이다.",
            "tasks": [{"title": "견적서 보내기", "assignee": "화자 A", "evidence": "화자 B: 화자 A님이 해 주세요"}],
            "count": 2
        });
        let pairs = vec![("화자 A".to_string(), "김대리".to_string()), ("화자 B".to_string(), "박 과장".to_string())];
        rename_in_value(&mut v, &pairs);
        assert_eq!(v["summary"], "김대리가 견적서를 맡았다. 화자 A1과 화자 AB는 다른 사람이다.");
        assert_eq!(v["tasks"][0]["assignee"], "김대리");
        assert_eq!(v["tasks"][0]["evidence"], "박 과장: 김대리님이 해 주세요");
        assert_eq!(v["count"], 2);
    }
}
