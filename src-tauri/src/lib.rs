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
    /// 불러 둔 받아쓰기 모델 (모델 id, 엔진). 한 번 불러오면 다음 조각부터 바로 쓴다.
    pub whisper: Mutex<Option<(String, Arc<stt::Engine>)>>,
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
    /// 녹음 파일을 받아쓸 때 먼저 쓸 AI(openai, gemini). transcriber가 "local"이어도 그 전에 고른 쪽을 기억한다.
    /// 화면에 알려 주기만 하는 값이다. 저장은 save_settings가 transcriber를 보고 한다.
    #[serde(default)]
    pub cloud_transcriber: String,
    /// 이 컴퓨터에서 받아쓸 때 쓸 모델(small, turbo)
    #[serde(default)]
    pub local_model: String,
    /// 이 컴퓨터에서 받아쓸 말: 빈 문자열(화면 언어와 같게), auto(자동 감지), ko, en, ja, zh
    #[serde(default)]
    pub local_lang: String,
    /// 이 컴퓨터에서 받아쓸 수 있는 모델 파일이 있는지. 고른 모델이 없어도 받아 둔 다른 모델이 있으면 true다.
    #[serde(default)]
    pub has_local_model: bool,
    /// 지금 마이크 받아쓰기에 쓰이는 엔진: "local"(이 컴퓨터), "cloud"(OpenAI·Gemini), "none"(지금은 받아쓸 수 없음)
    #[serde(default)]
    pub stt_engine: String,
    /// 받아쓰기 모델만 받으면 이 컴퓨터에서 받아쓸 수 있는 상태인지
    #[serde(default)]
    pub stt_need_model: bool,
    /// 이 컴퓨터에서 받아쓰기 엔진을 돌릴 수 없는 이유(화면에 보일 문구). 돌릴 수 있으면 빈 문자열.
    #[serde(default)]
    pub stt_local_reason: String,
}

pub const LANGS: [&str; 4] = ["ko", "en", "ja", "zh"];

/// "이 컴퓨터에서 받아쓸 말" 설정으로 올바른 값인지.
fn local_lang_ok(l: &str) -> bool {
    l.is_empty() || l == "auto" || LANGS.contains(&l)
}

/// 이 컴퓨터에서 받아쓸 때 엔진에 알려 줄 언어. 따로 고르지 않았으면 화면 언어를 따른다.
/// 화면은 영어로 쓰면서 회의는 한국어로 하는 사람도 있어 따로 고를 수 있게 했다. 틀린 언어를 알려 주면 엉뚱한 글이 나온다.
fn dictation_lang(local_lang: &str, ui_lang: &str) -> String {
    match (local_lang, ui_lang) {
        ("", "") => "ko",
        ("", ui) => ui,
        (chosen, _) => chosen,
    }
    .to_string()
}

/// 녹음 파일을 받아쓸 때 먼저 쓸 AI. "녹음 받아쓰기"가 "이 컴퓨터"이면 그 전에 고른 쪽을 쓴다.
/// 이 컴퓨터에서는 마이크로 말한 것만 받아쓸 수 있고, 녹음 파일은 언제나 OpenAI나 Gemini가 받아쓰기 때문이다.
fn cloud_choice(c: &Connection) -> String {
    ["transcriber", "cloud_transcriber"]
        .iter()
        .filter_map(|k| db::get_setting(c, k))
        .find(|v| v == "openai" || v == "gemini")
        .unwrap_or_else(|| "openai".to_string())
}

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
        cloud_transcriber: cloud_choice(c),
        local_model: db::get_setting(c, "local_model").filter(|m| stt::model(m).is_some()).unwrap_or_else(|| "small".to_string()),
        local_lang: db::get_setting(c, "local_lang").filter(|l| local_lang_ok(l)).unwrap_or_default(),
        // 아래 네 값은 settings_view가 채운다.
        has_local_model: false,
        stt_engine: String::new(),
        stt_need_model: false,
        stt_local_reason: String::new(),
    }
}

/// 설정에 지금 마이크 받아쓰기가 어떻게 되는지(쓸 수 있는 모델이 있는지, 어느 엔진을 쓰는지)까지 채워 화면에 돌려준다.
/// 엔진은 transcribe_chunk와 같은 규칙(decide)으로 정하므로, 화면이 알려 주는 것과 실제 동작이 같다.
/// "녹음 받아쓰기"를 읽지 못했으면 기본값(OpenAI)을 보여 주지 않고 오류로 알린다. 화면이 받은 값을 그대로 다시 저장하면
/// "이 컴퓨터"를 고른 것이 OpenAI로 바뀌어 버리기 때문이다.
fn settings_view(c: &Connection, models: &stt::ModelDirs) -> Result<Settings, String> {
    let mut s = mic_settings(c)?;
    let reason = stt::unsupported();
    s.has_local_model = usable_model(&s.local_model, |m| models.find(m).is_some()).is_some();
    let pick = decide(&s.transcriber, s.has_openai_key || s.has_gemini_key, s.has_local_model, reason.is_none());
    s.stt_engine = pick.engine().to_string();
    s.stt_need_model = pick == Pick::NeedModel;
    s.stt_local_reason = reason.unwrap_or("").to_string();
    Ok(s)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    settings_view(&conn(&state), &state.models)
}

/// 저장할 모델 이름이 올바른지. 화자 구분 모델 이름만은 비워 둘 수 있다(비우면 화자를 구분하지 않는다).
fn model_name_ok(key: &str, name: &str) -> bool {
    (key == "openai_diarize_model" && name.is_empty()) || ai::valid_model(name)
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
    if !["openai", "gemini", "local"].contains(&settings.transcriber.as_str())
        || stt::model(&settings.local_model).is_none()
        || !local_lang_ok(&settings.local_lang)
    {
        return Err("받아쓰기 설정 값이 올바르지 않습니다.".into());
    }
    let models = [
        ("claude_model", &settings.claude_model),
        ("openai_model", &settings.openai_model),
        ("openai_transcribe_model", &settings.openai_transcribe_model),
        ("openai_diarize_model", &settings.openai_diarize_model),
        ("gemini_model", &settings.gemini_model),
    ];
    for (key, m) in models {
        if !model_name_ok(key, m.trim()) {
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
    // "이 컴퓨터"로 바꾸면 지금까지 고른 AI가 지워지므로, 덮어쓰기 전에 따로 적어 둔다.
    db::set_setting(&c, "cloud_transcriber", &cloud_choice(&c)).map_err(db_err)?;
    db::set_setting(&c, "transcriber", &settings.transcriber).map_err(db_err)?;
    db::set_setting(&c, "local_model", &settings.local_model).map_err(db_err)?;
    db::set_setting(&c, "local_lang", &settings.local_lang).map_err(db_err)?;
    for (k, m) in models {
        db::set_setting(&c, k, m.trim()).map_err(db_err)?;
    }
    if !settings.lang.is_empty() {
        db::set_setting(&c, "lang", &settings.lang).map_err(db_err)?;
        let _ = app.emit("lang-changed", &settings.lang);
    }
    settings_view(&c, &state.models)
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

/// 윈도우 스토어판(MSIX)의 실행 별칭. 실제 exe가 있는 폴더는 이름에 버전이 들어 있어 업데이트할 때마다 바뀐다.
/// 그래서 Claude 앱에는 늘 같은 자리에 있는 이 별칭을 적게 한다. 스토어판이 아니면 None.
#[cfg(windows)]
fn store_alias() -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentPackageFamilyName(len: *mut u32, name: *mut u16) -> i32;
    }
    let mut name = [0u16; 128]; // 이름은 64자를 넘지 않는다
    let mut len = name.len() as u32;
    // 패키지로 설치한 앱이 아니면 0이 아닌 값(APPMODEL_ERROR_NO_PACKAGE)이 온다.
    if unsafe { GetCurrentPackageFamilyName(&mut len, name.as_mut_ptr()) } != 0 {
        return None;
    }
    let family = String::from_utf16_lossy(&name[..(len as usize).saturating_sub(1)]); // len에는 끝의 0도 들어 있다
    Some(format!(r"{}\Microsoft\WindowsApps\{family}\ilgam.exe", std::env::var("LOCALAPPDATA").ok()?))
}
#[cfg(not(windows))]
fn store_alias() -> Option<String> {
    None
}

#[tauri::command]
fn app_info(app: AppHandle) -> AppInfo {
    let exe = store_alias()
        .or_else(|| std::env::current_exe().ok()?.to_str().map(|s| s.trim_start_matches(r"\\?\").to_string()))
        .unwrap_or_default();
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
    // 내려받는 동안에는 화면을 막아 둔다(app.js의 installUpdate). 네트워크가 멈춰도 끝없이 기다리지 않고 오류로 끝나게 한다.
    app.updater_builder()
        .configure_client(|c| c.connect_timeout(Duration::from_secs(20)).read_timeout(Duration::from_secs(60)))
        .build()
        .map_err(fail)?
        .check()
        .await
        .map_err(fail)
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

/// OpenAI와 Gemini 중 받아쓰기에 쓸 쪽: 설정에서 고른 쪽에 키가 없으면 다른 쪽을 쓴다.
fn pick_transcriber(s: &Settings) -> Option<AiConfig> {
    let make = |p: &str| {
        key_get(p).map(|key| AiConfig {
            provider: p.to_string(),
            model: if p == "openai" { s.openai_transcribe_model.clone() } else { s.gemini_model.clone() },
            key,
        })
    };
    let (first, second) = if s.cloud_transcriber == "gemini" { ("gemini", "openai") } else { ("openai", "gemini") };
    make(first).or_else(|| make(second))
}

enum SttEngine {
    Cloud(AiConfig),
    Local(&'static stt::Model),
}

const NO_ENGINE: &str = "받아쓰기를 쓰려면 설정에서 이 컴퓨터용 받아쓰기 모델을 받거나 OpenAI 또는 Gemini 키를 입력해 주세요.";
const NEED_MODEL: &str = "이 컴퓨터용 받아쓰기 모델이 없습니다. 모델을 받은 뒤 다시 시도해 주세요.";
const LOCAL_ONLY: &str = "이 컴퓨터에서 받아쓰도록 설정되어 있어 녹음을 보내지 않았습니다.";

/// 마이크 받아쓰기를 어디서 할지 정한 결과.
#[derive(Debug, PartialEq, Clone, Copy)]
enum Pick {
    /// 이 컴퓨터에서 받아쓴다.
    Local,
    /// OpenAI나 Gemini에 보내 받아쓴다.
    Cloud,
    /// 받아쓰기 모델만 받으면 이 컴퓨터에서 받아쓸 수 있다.
    NeedModel,
    /// "이 컴퓨터"를 골랐는데 이 컴퓨터에서는 받아쓰기 엔진을 돌릴 수 없다.
    Unsupported,
    /// 키도 없고 이 컴퓨터에서 받아쓰기 엔진을 돌릴 수도 없다.
    Nothing,
}

impl Pick {
    /// 설정 화면에 알려 주는 이름. 지금 받아쓸 수 없는 경우는 모두 "none"이다.
    fn engine(self) -> &'static str {
        match self {
            Pick::Local => "local",
            Pick::Cloud => "cloud",
            Pick::NeedModel | Pick::Unsupported | Pick::Nothing => "none",
        }
    }
}

/// 마이크 받아쓰기를 어디서 할지 정한다. 키체인이나 파일을 보지 않고 받은 값만으로 정한다.
/// - transcriber: 설정의 "녹음 받아쓰기" 값(openai, gemini, local)
/// - cloud_key: OpenAI나 Gemini 키가 저장되어 있는지
/// - local_model: 쓸 수 있는 이 컴퓨터용 모델 파일이 있는지
/// - local_ok: 이 컴퓨터에서 받아쓰기 엔진을 돌릴 수 있는지
///
/// "이 컴퓨터"(local)를 골랐으면 키가 있든, 모델이 없든, 엔진을 돌릴 수 없든 Cloud가 되지 않는다.
/// 마이크 소리를 밖으로 보내지 않겠다는 선택이므로, 안 되면 다른 곳으로 보내는 대신 안 된다고 알린다.
fn decide(transcriber: &str, cloud_key: bool, local_model: bool, local_ok: bool) -> Pick {
    // 이 컴퓨터에서 받아쓸 수 있는 형편. 엔진을 돌릴 수 없으면 None.
    let local = match (local_ok, local_model) {
        (true, true) => Some(Pick::Local),
        (true, false) => Some(Pick::NeedModel),
        (false, _) => None,
    };
    if transcriber == "local" {
        local.unwrap_or(Pick::Unsupported)
    } else if cloud_key {
        Pick::Cloud
    } else {
        local.unwrap_or(Pick::Nothing)
    }
}

/// 쓸 수 있는 이 컴퓨터용 모델. 고른 모델을 받아 두었으면 그것을, 아니면 받아 둔 다른 모델을 쓴다.
/// 고품질 모델을 골랐지만 기본 모델만 받아 둔 사용자도 이 컴퓨터에서 받아쓸 수 있게 하려는 것이다.
/// ready는 그 모델의 파일이 준비되어 있는지 알려 주는 함수.
fn usable_model(chosen: &str, ready: impl Fn(&stt::Model) -> bool) -> Option<&'static stt::Model> {
    stt::model(chosen).filter(|&m| ready(m)).or_else(|| stt::MODELS.iter().find(|&m| ready(m)))
}

/// 설정에 저장된 "녹음 받아쓰기" 값. 고른 적이 없으면 None, 읽지 못했으면 오류다.
/// db::get_setting은 읽지 못한 것도 "값 없음"으로 돌려주므로 여기서는 쓰지 않는다.
fn chosen_transcriber(c: &Connection) -> Result<Option<String>, String> {
    use rusqlite::OptionalExtension;
    let v: Option<String> = c
        .query_row("SELECT value FROM settings WHERE key=?1", ["transcriber"], |r| r.get(0))
        .optional()
        .map_err(db_err)?;
    Ok(v.filter(|t| !t.is_empty()))
}

/// 마이크 소리를 다루는 명령(transcribe_chunk, transcribe_recording)이 쓰는 설정.
/// load_settings는 읽지 못한 값을 기본값으로 채우는데, "녹음 받아쓰기"의 기본값은 OpenAI다. 그대로 쓰면 "이 컴퓨터"를 고른
/// 사용자의 소리가 읽기 오류 한 번에 밖으로 나갈 수 있어서, 이 값만은 읽지 못하면 받아쓰지 않고 오류로 끝낸다.
fn mic_settings(c: &Connection) -> Result<Settings, String> {
    let chosen = chosen_transcriber(c)?;
    let mut s = load_settings(c);
    if let Some(t) = chosen {
        s.transcriber = t;
    }
    Ok(s)
}

/// 마이크 조각 하나를 받아쓸 때 쓰는 설정.
/// local_only는 그 조각을 녹음할 때 이 컴퓨터에서 받아쓰고 있었는지다. 받아쓰기가 밀린 사이에 설정을 OpenAI나 Gemini로 바꿔도
/// 그때 한 말은 밖으로 보내지 않는다.
fn chunk_settings(c: &Connection, local_only: bool) -> Result<Settings, String> {
    let mut s = mic_settings(c)?;
    if local_only {
        s.transcriber = "local".into();
    }
    Ok(s)
}

/// 마이크 받아쓰기에 쓸 엔진. 지금 받아쓸 수 없으면 사용자에게 보일 이유를 돌려준다.
fn pick_engine(s: &Settings, models: &stt::ModelDirs) -> Result<SttEngine, String> {
    let model = usable_model(&s.local_model, |m| models.find(m).is_some());
    // "이 컴퓨터"를 골랐으면 AI 키는 꺼내 보지도 않는다.
    let cloud = if s.transcriber == "local" { None } else { pick_transcriber(s) };
    let reason = stt::unsupported();
    match decide(&s.transcriber, cloud.is_some(), model.is_some(), reason.is_none()) {
        Pick::Local => model.map(SttEngine::Local).ok_or_else(|| NEED_MODEL.to_string()),
        Pick::Cloud => cloud.map(SttEngine::Cloud).ok_or_else(|| NO_ENGINE.to_string()),
        Pick::NeedModel => Err(NEED_MODEL.into()),
        Pick::Unsupported => Err(reason.unwrap_or(NO_ENGINE).into()),
        Pick::Nothing => Err(NO_ENGINE.into()),
    }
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
                let file = dirs.find(m).ok_or_else(|| NEED_MODEL.to_string())?;
                Arc::new(stt::load(&file, &dirs.user)?)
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
async fn transcribe_chunk(state: State<'_, AppState>, wav: String, local_only: bool) -> Result<String, String> {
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
    let s = chunk_settings(&conn(&state), local_only)?;
    match pick_engine(&s, &state.models)? {
        SttEngine::Cloud(cfg) => {
            let http = state.http.clone();
            ai::transcribe_wav(&http, &cfg, bytes).await
        }
        SttEngine::Local(m) => {
            transcribe_local(&state, m, bytes, dictation_lang(&s.local_lang, &s.lang)).await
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

/// 오래 걸리는 일(work)을 기다리면서 0.3초마다 취소했는지 본다. 취소했으면 하던 일을 버리고 None을 돌려준다.
/// 네트워크가 멈춰 아무것도 오지 않을 때도 "취소"가 바로 듣게 하려는 것이다.
async fn or_cancel<T>(cancel: &AtomicBool, work: impl std::future::Future<Output = T>) -> Option<T> {
    let mut work = std::pin::pin!(work);
    while !cancel.load(Ordering::Relaxed) {
        if let Ok(out) = tokio::time::timeout(Duration::from_millis(300), work.as_mut()).await {
            return Some(out);
        }
    }
    None
}

/// 앱이 갑자기 꺼져 폴더에 남은 파일을 치운다. leftover는 치울 파일의 이름인지 알려 주는 함수.
fn clean_leftovers(dir: &std::path::Path, leftover: impl Fn(&str) -> bool) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        if e.file_name().to_str().is_some_and(&leftover) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
/// 받다 만 모델 파일의 이름 끝
const PART: &str = ".part";
/// 0.3.0까지 화자를 구분할 때 임시 폴더에 쓰던 녹음 파일의 이름 앞. 지금은 디스크에 쓰지 않지만, 예전 버전이 남긴 것이 있을 수 있다.
const OLD_RECORDING: &str = "ilgam-rec-";

/// 임시 파일을 범위를 벗어날 때 지운다.
struct TempFile(std::path::PathBuf);
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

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
    let mut res = or_cancel(cancel, http.get(stt::url(m)).send()).await.ok_or(DL_CANCELLED)?.map_err(net)?;
    if !res.status().is_success() {
        return Err(format!("모델을 내려받지 못했습니다. (HTTP {})", res.status().as_u16()));
    }
    let part = TempFile(dir.join(format!("{}{PART}", m.file)));
    let mut file = std::fs::File::create(&part.0).map_err(disk)?;
    let mut hash = Sha256::new();
    let (mut done, mut told) = (0u64, 0u64);
    while let Some(chunk) = or_cancel(cancel, res.chunk()).await.ok_or(DL_CANCELLED)?.map_err(net)? {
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
    // 이 컴퓨터에서 엔진을 돌릴 수 없으면 받아도 쓸 수 없으니, 아무것도 받지 않고 이유를 알린다.
    if let Some(why) = stt::unsupported() {
        return Err(why.to_string());
    }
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

/// 넘긴 글 목록. 기다리는 글이 먼저, Claude 앱이 정리를 끝낸 글(done)이 그 뒤에 오고, 각각 새로 넘긴 글이 먼저다.
/// 정리가 끝난 글도 사용자가 지울 때까지 남아 있다.
#[tauri::command]
fn list_notes(state: State<'_, AppState>) -> Result<Vec<db::Note>, String> {
    db::list_notes(&conn(&state)).map_err(db_err)
}

/// AI 정리 입력 칸에 쓰던 글. 화면이 잠깐씩 저장해 두고(save_draft), 앱을 켤 때 되살린다.
#[tauri::command]
fn get_draft(state: State<'_, AppState>) -> String {
    db::get_setting(&conn(&state), db::DRAFT).unwrap_or_default()
}

#[tauri::command]
fn save_draft(state: State<'_, AppState>, text: String) -> Result<(), String> {
    db::set_setting(&conn(&state), db::DRAFT, &text).map(|_| ()).map_err(db_err)
}

/// 넘긴 글을 입력 칸으로 되가져온다. 입력 칸에 있던 글(draft) 뒤에 이어 붙인 글을 돌려주고, 쓰던 글로도 저장한다.
/// 아직 기다리는 글이면 목록에서 빠지고(넘긴 것을 거둔다), 정리가 끝난 글은 목록에 그대로 남는다.
#[tauri::command]
fn take_note(state: State<'_, AppState>, id: i64, draft: String) -> Result<String, String> {
    db::take_note(&conn(&state), id, &draft)
        .map_err(db_err)?
        .ok_or_else(|| "넘긴 글을 찾지 못했습니다.".to_string())
}

#[tauri::command]
fn delete_note(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    db::delete_note(&conn(&state), id).map(|_| ()).map_err(db_err)
}

/// 전체 녹음을 보내 화자를 구분할 AI. "이 컴퓨터"에서 받아쓰도록 해 두었으면 키가 있어도 보내지 않는다.
fn recording_engine(s: &Settings) -> Result<AiConfig, String> {
    if s.transcriber == "local" {
        return Err(LOCAL_ONLY.into());
    }
    pick_transcriber(s).ok_or_else(|| "받아쓰기에 쓸 OpenAI 또는 Gemini 키가 없습니다. 설정에서 키를 입력해 주세요.".to_string())
}

/// 마이크로 녹음한 전체 녹음(base64)을 화자를 구분해 다시 받아 적는다. 녹음을 멈춘 뒤 한 번 부른다.
/// 녹음은 메모리에서 바로 보내고 디스크에 쓰지 않는다. 그래서 중간에 앱을 닫아도 녹음이 남지 않는다.
#[tauri::command]
async fn transcribe_recording(state: State<'_, AppState>, audio: String, mime: String) -> Result<String, String> {
    use base64::Engine;
    let bad = || "녹음이 올바르지 않습니다.".to_string();
    // 받은 녹음을 풀어 보기 전에, 보내도 되는지와 어디로 보낼지부터 정한다.
    let s = mic_settings(&conn(&state))?;
    let cfg = recording_engine(&s)?;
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
    let http = state.http.clone();
    ai::transcribe_bytes(&http, &cfg, bytes, ext, &s.openai_diarize_model, &s.lang).await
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
                    // 창이 보이지 않는데 마이크가 켜져 있으면 안 되므로, 녹음 중이면 화면이 멈추게 한다.
                    let _ = window.emit("main-hidden", ());
                }
            }
            // 위젯을 Alt+F4로 닫아도 위젯의 닫기 단추와 같게, 숨겨 둔 본 창을 다시 보여 준다. 그러지 않으면 창 하나 없이 앱만 돈다.
            WindowEvent::CloseRequested { .. } if window.label() == "widget" => show_main_window(window.app_handle()),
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
            // 받는 도중에 꺼져 남은 모델 조각과, 예전 버전이 임시 폴더에 남긴 녹음을 치운다.
            // 모델 폴더는 새로 받기 시작하기 전에 끝내고, 파일이 많을 수 있는 임시 폴더는 앱이 뜨는 것을 막지 않게 따로 돌린다.
            clean_leftovers(&dir.join("models"), |n| n.ends_with(PART));
            std::thread::spawn(|| clean_leftovers(&std::env::temp_dir(), |n| n.starts_with(OLD_RECORDING)));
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
            get_draft,
            save_draft,
            save_note,
            list_notes,
            take_note,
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
    #[ignore] // 시험 브랜치에서만: 설치된 패키지 안에서 실행해 별칭 경로를 본다
    fn print_store_alias() {
        println!("ALIAS=[{}]", store_alias().unwrap_or_default());
    }

    #[test]
    fn an_app_that_is_not_from_the_store_has_no_alias() {
        assert_eq!(store_alias(), None);
    }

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

    /// 마이크 받아쓰기 엔진 규칙표의 모든 줄: (받아쓰기 설정, 키 있음, 모델 있음, 엔진을 돌릴 수 있음) → 결과
    #[test]
    fn dictation_engine_follows_the_rule_table() {
        let table = [
            // "이 컴퓨터"를 골랐을 때: 키가 있든 없든 결과가 같고, Cloud는 없다.
            ("local", false, true, true, Pick::Local),
            ("local", true, true, true, Pick::Local),
            ("local", false, false, true, Pick::NeedModel),
            ("local", true, false, true, Pick::NeedModel),
            ("local", false, true, false, Pick::Unsupported),
            ("local", true, true, false, Pick::Unsupported),
            ("local", false, false, false, Pick::Unsupported),
            ("local", true, false, false, Pick::Unsupported),
            // OpenAI나 Gemini를 골랐을 때: 키가 있으면 그쪽을 쓴다.
            ("openai", true, true, true, Pick::Cloud),
            ("openai", true, false, true, Pick::Cloud),
            ("openai", true, true, false, Pick::Cloud),
            ("openai", true, false, false, Pick::Cloud),
            // 키가 없으면 이 컴퓨터에서 받아쓰고, 그것도 안 되면 무엇이 모자란지 알린다.
            ("openai", false, true, true, Pick::Local),
            ("openai", false, false, true, Pick::NeedModel),
            ("openai", false, true, false, Pick::Nothing),
            ("openai", false, false, false, Pick::Nothing),
        ];
        for (transcriber, cloud_key, local_model, local_ok, expect) in table {
            let case = format!("{transcriber}, 키 {cloud_key}, 모델 {local_model}, 엔진 {local_ok}");
            let pick = decide(transcriber, cloud_key, local_model, local_ok);
            assert_eq!(pick, expect, "{case}");
            // Gemini를 골랐을 때도 OpenAI를 골랐을 때와 같다.
            if transcriber == "openai" {
                assert_eq!(decide("gemini", cloud_key, local_model, local_ok), expect, "gemini: {case}");
            }
            // 받아쓸 수 없을 때 화면에 알릴 까닭은 "모델을 받으면 된다"와 "이 컴퓨터에서는 엔진을 돌릴 수 없다" 중 하나뿐이다.
            match pick {
                Pick::NeedModel => assert!(local_ok, "{case}"),
                Pick::Unsupported | Pick::Nothing => assert!(!local_ok, "{case}"),
                Pick::Local | Pick::Cloud => {}
            }
        }
    }

    /// "이 컴퓨터"를 골랐으면 키가 있어도, 모델이 없어도, 엔진을 돌릴 수 없어도 마이크 소리를 AI 서버로 보내지 않는다.
    #[test]
    fn this_computer_never_sends_the_microphone_to_the_cloud() {
        for cloud_key in [false, true] {
            for local_model in [false, true] {
                for local_ok in [false, true] {
                    let case = format!("키 {cloud_key}, 모델 {local_model}, 엔진 {local_ok}");
                    let pick = decide("local", cloud_key, local_model, local_ok);
                    assert_ne!(pick, Pick::Cloud, "{case}");
                    assert_ne!(pick.engine(), "cloud", "{case}");
                    // 키가 있고 없고는 결과를 바꾸지 않는다.
                    assert_eq!(pick, decide("local", !cloud_key, local_model, local_ok), "{case}");
                }
            }
        }
    }

    /// 화면에는 지금 쓰이는 엔진만 알려 준다. 받아쓸 수 없는 경우는 모두 "none"이다.
    #[test]
    fn settings_name_the_engine_the_microphone_uses() {
        assert_eq!(Pick::Local.engine(), "local");
        assert_eq!(Pick::Cloud.engine(), "cloud");
        for pick in [Pick::NeedModel, Pick::Unsupported, Pick::Nothing] {
            assert_eq!(pick.engine(), "none", "{pick:?}");
        }
    }

    /// 고른 모델을 받아 두었으면 그것을, 아니면 받아 둔 다른 모델을 쓴다.
    #[test]
    fn another_downloaded_model_is_used_when_the_chosen_one_is_missing() {
        let id = |m: Option<&'static stt::Model>| m.map(|m| m.id);
        assert_eq!(id(usable_model("small", |_| true)), Some("small"));
        assert_eq!(id(usable_model("turbo", |_| true)), Some("turbo"));
        assert_eq!(id(usable_model("turbo", |m| m.id == "small")), Some("small"));
        assert_eq!(id(usable_model("small", |m| m.id == "turbo")), Some("turbo"));
        assert_eq!(id(usable_model("small", |_| false)), None);
        // 모르는 이름이 저장되어 있어도 받아 둔 모델을 쓴다.
        assert_eq!(id(usable_model("", |m| m.id == "turbo")), Some("turbo"));
    }

    /// "녹음 받아쓰기" 설정을 읽지 못한 것을 "고른 적 없음"(기본값 OpenAI)으로 넘기지 않고 오류로 알린다.
    #[test]
    fn unreadable_dictation_setting_is_an_error_not_the_default() {
        let c = Connection::open_in_memory().unwrap();
        // 설정 표가 없어 읽을 수 없는 경우
        assert_eq!(chosen_transcriber(&c), Err(DB_ERROR.to_string()));
        c.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
        assert_eq!(chosen_transcriber(&c), Ok(None));
        db::set_setting(&c, "transcriber", "local").unwrap();
        assert_eq!(chosen_transcriber(&c), Ok(Some("local".to_string())));
        db::set_setting(&c, "transcriber", "").unwrap();
        assert_eq!(chosen_transcriber(&c), Ok(None));
    }

    /// 이 컴퓨터에서 받아쓰던 조각은 처리하기 전에 설정이 OpenAI로 바뀌어도 이 컴퓨터에서 받아쓴다.
    #[test]
    fn speech_recorded_for_this_computer_stays_here_after_the_setting_changes() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
        db::set_setting(&c, "transcriber", "openai").unwrap();
        assert_eq!(chunk_settings(&c, false).unwrap().transcriber, "openai");
        assert_eq!(chunk_settings(&c, true).unwrap().transcriber, "local");
    }

    /// "이 컴퓨터"를 골랐으면 조각도 전체 녹음도 AI로 보낼 길이 없다. 명령이 쓰는 함수를 저장된 설정부터 그대로 따라가 본다.
    #[test]
    fn this_computer_has_no_way_to_send_a_chunk_or_a_recording() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
        db::set_setting(&c, "transcriber", "local").unwrap();
        // 받아 둔 모델이 없어도(그래서 받아쓸 수 없어도) AI로 넘어가지 않고 이유를 알린다.
        let nowhere = stt::ModelDirs { user: std::path::PathBuf::from("no-such-folder"), bundled: None };
        for local_only in [false, true] {
            assert!(pick_engine(&chunk_settings(&c, local_only).unwrap(), &nowhere).is_err());
        }
        assert_eq!(recording_engine(&mic_settings(&c).unwrap()).err().as_deref(), Some(LOCAL_ONLY));
        assert_eq!(settings_view(&c, &nowhere).unwrap().stt_engine, "none");
        // 설정을 읽지 못하면 기본값(OpenAI)으로 넘어가지 않고 오류로 끝난다. 화면에 보여 주는 설정도 마찬가지다.
        c.execute_batch("DROP TABLE settings;").unwrap();
        assert!(mic_settings(&c).is_err());
        assert!(settings_view(&c, &nowhere).is_err());
    }

    /// 아무 응답이 없는 일을 기다리는 중에도 취소가 바로 듣고, 끝난 일의 결과는 그대로 돌려준다.
    #[test]
    fn cancelling_works_while_the_network_is_silent() {
        tauri::async_runtime::block_on(async {
            let cancel = Arc::new(AtomicBool::new(false));
            assert_eq!(or_cancel(&cancel, async { 7 }).await, Some(7));
            let later = cancel.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(100));
                later.store(true, Ordering::Relaxed);
            });
            let from = std::time::Instant::now();
            assert_eq!(or_cancel(&cancel, std::future::pending::<()>()).await, None);
            assert!(from.elapsed() < Duration::from_secs(5));
        });
    }

    /// 앱이 꺼지면서 남은 파일만 치우고 다른 파일은 건드리지 않는다.
    #[test]
    fn only_leftover_files_are_cleaned_up() {
        let dir = std::env::temp_dir().join(format!("ilgam-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["model.bin", "model.bin.part", "ilgam-rec-1-2.webm", "other.webm"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        clean_leftovers(&dir, |n| n.ends_with(PART));
        clean_leftovers(&dir, |n| n.starts_with(OLD_RECORDING));
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(left, ["model.bin", "other.webm"]);
        clean_leftovers(&dir, |_| true); // 없는 폴더여도 괜찮다
    }

    /// 이 컴퓨터에서 받아쓸 말: 따로 고르면 그것을, 아니면 화면 언어를 쓴다.
    #[test]
    fn dictation_language_follows_the_screen_unless_chosen() {
        assert_eq!(dictation_lang("", "ja"), "ja");
        assert_eq!(dictation_lang("ko", "en"), "ko");
        assert_eq!(dictation_lang("auto", "en"), "auto");
        // 화면 언어를 아직 정하지 않았으면 한국어로 본다.
        assert_eq!(dictation_lang("", ""), "ko");
        for l in ["", "auto", "ko", "en", "ja", "zh"] {
            assert!(local_lang_ok(l), "{l}");
        }
        for l in ["fr", "AUTO", "ko "] {
            assert!(!local_lang_ok(l), "{l}");
        }
    }

    /// "이 컴퓨터"를 골라도 녹음 파일을 받아쓸 AI는 그 전에 고른 쪽으로 남는다.
    #[test]
    fn choosing_this_computer_keeps_the_ai_for_audio_files() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
        // save_settings가 하는 순서 그대로: 지금까지 고른 AI를 적어 둔 뒤 새 값으로 바꾼다.
        let choose = |t: &str| {
            db::set_setting(&c, "cloud_transcriber", &cloud_choice(&c)).unwrap();
            db::set_setting(&c, "transcriber", t).unwrap();
            cloud_choice(&c)
        };
        assert_eq!(cloud_choice(&c), "openai");
        assert_eq!(choose("gemini"), "gemini");
        assert_eq!(choose("local"), "gemini");
        // "이 컴퓨터"인 채로 다른 설정을 다시 저장해도 그대로다.
        assert_eq!(choose("local"), "gemini");
        assert_eq!(choose("openai"), "openai");
        assert_eq!(choose("local"), "openai");
    }

    /// 화자 구분 모델 이름만 비워 둘 수 있다(비우면 화자 구분을 끈다). 다른 모델 이름은 비울 수 없다.
    #[test]
    fn only_the_speaker_model_name_may_be_left_empty() {
        assert!(model_name_ok("openai_diarize_model", ""));
        assert!(model_name_ok("openai_diarize_model", "gpt-4o-transcribe-diarize"));
        assert!(!model_name_ok("openai_diarize_model", "이름"));
        for key in ["claude_model", "openai_model", "openai_transcribe_model", "gemini_model"] {
            assert!(!model_name_ok(key, ""), "{key}");
            assert!(model_name_ok(key, "model-1.5_x"), "{key}");
            assert!(!model_name_ok(key, "a/b"), "{key}");
        }
    }
}
