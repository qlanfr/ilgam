//! Claude / OpenAI / Gemini 공통 호출 계층. 모두 raw HTTP.

use reqwest::{Client, RequestBuilder};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

pub const PROVIDERS: [&str; 3] = ["claude", "openai", "gemini"];

#[derive(Clone)]
pub struct AiConfig {
    pub provider: String,
    pub model: String,
    pub key: String,
}

pub enum Part {
    Text(String),
    Image { mime: String, data: String },
    Pdf { name: String, data: String },
}

struct AiError {
    message: String,
    retryable: bool,
}

impl AiError {
    fn fatal(m: impl Into<String>) -> Self {
        AiError { message: m.into(), retryable: false }
    }
}

/// 모델 이름은 URL 경로에 들어가므로 허용 문자만 통과시킨다.
pub fn valid_model(m: &str) -> bool {
    !m.is_empty()
        && m.len() <= 80
        && m.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

async fn send(req: RequestBuilder) -> Result<Value, AiError> {
    let resp = req.send().await.map_err(|e| AiError {
        message: if e.is_timeout() {
            "AI 응답 시간이 초과되었습니다.".into()
        } else {
            "AI 서버에 연결하지 못했습니다. 네트워크를 확인해 주세요.".into()
        },
        retryable: true,
    })?;
    let status = resp.status();
    let text = resp.text().await.map_err(|_| AiError {
        message: "AI 응답을 읽지 못했습니다.".into(),
        retryable: true,
    })?;
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !status.is_success() {
        let detail: String = v
            .pointer("/error/message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .take(300)
            .collect();
        let code = status.as_u16();
        let head = match code {
            401 | 403 => "API 키가 올바르지 않거나 권한이 없습니다.",
            404 => "모델 이름을 찾을 수 없습니다. 설정의 모델 이름을 확인해 주세요.",
            413 => "요청이 너무 큽니다.",
            429 => "요청 한도를 초과했습니다.",
            _ => "AI 요청이 실패했습니다.",
        };
        return Err(AiError {
            message: format!("{head} (HTTP {code}) {detail}").trim().to_string(),
            retryable: matches!(code, 408 | 429 | 500 | 502 | 503 | 504 | 529),
        });
    }
    Ok(v)
}

/// 텍스트/이미지/PDF를 보내고 모델의 텍스트 응답을 받는다. 일시 오류는 재시도한다.
pub async fn generate(
    http: &Client,
    cfg: &AiConfig,
    system: &str,
    parts: &[Part],
    json_mode: bool,
) -> Result<String, String> {
    let mut delay = 2u64;
    let mut last = String::new();
    for attempt in 0..4 {
        let res = match cfg.provider.as_str() {
            "claude" => claude(http, cfg, system, parts).await,
            "openai" => openai(http, cfg, system, parts, json_mode).await,
            "gemini" => gemini(http, cfg, system, parts, json_mode).await,
            _ => Err(AiError::fatal("지원하지 않는 AI입니다.")),
        };
        match res {
            Ok(t) => return Ok(t),
            Err(e) => {
                last = e.message;
                if !e.retryable || attempt == 3 {
                    break;
                }
                tokio::time::sleep(Duration::from_secs(delay)).await;
                delay *= 3;
            }
        }
    }
    Err(last)
}

// ---------- Claude (Messages API) ----------

/// 서버 측 refusal fallback을 지원하는 모델.
const CLAUDE_FALLBACK_MODELS: [&str; 5] = [
    "claude-fable-5-2",
    "claude-fable-5-1",
    "claude-opus-5-5",
    "claude-opus-5",
    "claude-sonnet-5-5",
];

async fn claude(http: &Client, cfg: &AiConfig, system: &str, parts: &[Part]) -> Result<String, AiError> {
    let content: Vec<Value> = parts
        .iter()
        .map(|p| match p {
            Part::Text(t) => json!({"type": "text", "text": t}),
            Part::Image { mime, data } => json!({
                "type": "image",
                "source": {"type": "base64", "media_type": mime, "data": data}
            }),
            Part::Pdf { data, .. } => json!({
                "type": "document",
                "source": {"type": "base64", "media_type": "application/pdf", "data": data}
            }),
        })
        .collect();
    let mut body = json!({
        "model": cfg.model,
        "max_tokens": 16000,
        "system": system,
        "messages": [{"role": "user", "content": content}]
    });
    let mut req = http
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", &cfg.key)
        .header("anthropic-version", "2026-10-21");
    if CLAUDE_FALLBACK_MODELS.contains(&cfg.model.as_str()) {
        body["fallbacks"] = json!("default");
        req = req.header("anthropic-beta", "server-side-fallback-2026-07-01");
    }
    let v = send(req.json(&body)).await?;
    match v.get("stop_reason").and_then(Value::as_str) {
        Some("refusal") => return Err(AiError::fatal("AI가 이 내용의 처리를 거절했습니다.")),
        Some("max_tokens") => {
            return Err(AiError::fatal("AI 응답이 너무 길어 중간에 잘렸습니다. 입력을 나눠서 시도해 주세요."))
        }
        _ => {}
    }
    let text: String = v
        .get("content")
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default();
    if text.trim().is_empty() {
        return Err(AiError::fatal("AI가 빈 응답을 돌려주었습니다."));
    }
    Ok(text)
}

// ---------- OpenAI (Responses API) ----------

async fn openai(
    http: &Client,
    cfg: &AiConfig,
    system: &str,
    parts: &[Part],
    json_mode: bool,
) -> Result<String, AiError> {
    let content: Vec<Value> = parts
        .iter()
        .map(|p| match p {
            Part::Text(t) => json!({"type": "input_text", "text": t}),
            Part::Image { mime, data } => json!({
                "type": "input_image",
                "image_url": format!("data:{mime};base64,{data}")
            }),
            Part::Pdf { name, data } => json!({
                "type": "input_file",
                "filename": name,
                "file_data": format!("data:application/pdf;base64,{data}")
            }),
        })
        .collect();
    let mut body = json!({
        "model": cfg.model,
        "instructions": system,
        "input": [{"role": "user", "content": content}]
    });
    if json_mode {
        body["text"] = json!({"format": {"type": "json_object"}});
    }
    let v = send(
        http.post("https://api.openai.com/v1/responses")
            .bearer_auth(&cfg.key)
            .json(&body),
    )
    .await?;
    let mut text = String::new();
    for item in v.get("output").and_then(Value::as_array).into_iter().flatten() {
        for c in item.get("content").and_then(Value::as_array).into_iter().flatten() {
            match c.get("type").and_then(Value::as_str) {
                Some("output_text") => text.push_str(c.get("text").and_then(Value::as_str).unwrap_or("")),
                Some("refusal") => return Err(AiError::fatal("AI가 이 내용의 처리를 거절했습니다.")),
                _ => {}
            }
        }
    }
    if text.trim().is_empty() {
        return Err(AiError::fatal("AI가 빈 응답을 돌려주었습니다."));
    }
    Ok(text)
}

// ---------- Gemini (generateContent) ----------

const GEMINI_BASE: &str = "https://generativelanguage.googleapis.com";

fn gemini_text(v: &Value) -> Result<String, AiError> {
    if let Some(reason) = v.pointer("/promptFeedback/blockReason").and_then(Value::as_str) {
        return Err(AiError::fatal(format!("AI가 이 내용의 처리를 거절했습니다. ({reason})")));
    }
    let text: String = v
        .pointer("/candidates/0/content/parts")
        .and_then(Value::as_array)
        .map(|ps| {
            ps.iter()
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default();
    if text.trim().is_empty() {
        return Err(AiError::fatal("AI가 빈 응답을 돌려주었습니다."));
    }
    Ok(text)
}

async fn gemini(
    http: &Client,
    cfg: &AiConfig,
    system: &str,
    parts: &[Part],
    json_mode: bool,
) -> Result<String, AiError> {
    let ps: Vec<Value> = parts
        .iter()
        .map(|p| match p {
            Part::Text(t) => json!({"text": t}),
            Part::Image { mime, data } => json!({"inline_data": {"mime_type": mime, "data": data}}),
            Part::Pdf { data, .. } => {
                json!({"inline_data": {"mime_type": "application/pdf", "data": data}})
            }
        })
        .collect();
    let mut body = json!({
        "system_instruction": {"parts": [{"text": system}]},
        "contents": [{"role": "user", "parts": ps}]
    });
    if json_mode {
        body["generationConfig"] = json!({"responseMimeType": "application/json"});
    }
    let url = format!("{GEMINI_BASE}/v1beta/models/{}:generateContent", cfg.model);
    let v = send(http.post(url).header("x-goog-api-key", &cfg.key).json(&body)).await?;
    gemini_text(&v)
}

// ---------- 음성 전사 (OpenAI / Gemini 전용) ----------

const TRANSCRIBE_PROMPT: &str = "이 녹음을 들리는 그대로 받아 적어 주세요. 요약하지 말고 전체를 적습니다. \
화자가 구분되면 '화자1:', '화자2:'처럼 줄 앞에 표시하고, 전사문 외의 설명은 쓰지 않습니다.";

pub fn audio_mime(ext: &str) -> &'static str {
    match ext {
        "mp3" | "mpeg" | "mpga" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "aac" => "audio/aac",
        "webm" => "audio/webm",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        _ => "application/octet-stream",
    }
}

pub async fn transcribe(http: &Client, cfg: &AiConfig, path: &Path) -> Result<String, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let res = match cfg.provider.as_str() {
        "openai" => {
            if size > 25 * 1024 * 1024 {
                return Err("OpenAI 전사는 25MB까지만 됩니다. 설정에서 전사 엔진을 Gemini로 바꿔 주세요.".into());
            }
            if matches!(ext.as_str(), "aac" | "mov") {
                return Err("OpenAI 전사가 지원하지 않는 형식입니다. 전사 엔진을 Gemini로 바꿔 주세요.".into());
            }
            transcribe_openai(http, cfg, path, &ext).await
        }
        "gemini" => {
            if size > 1024 * 1024 * 1024 {
                return Err("1GB가 넘는 녹음은 처리할 수 없습니다.".into());
            }
            transcribe_gemini(http, cfg, path, &ext).await
        }
        _ => return Err("음성 전사는 OpenAI 또는 Gemini에서만 됩니다.".into()),
    };
    res.map_err(|e| e.message)
}

async fn read_bytes(path: &Path) -> Result<Vec<u8>, AiError> {
    let p = path.to_path_buf();
    tokio::task::spawn_blocking(move || std::fs::read(p))
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or_else(|| AiError::fatal("녹음 파일을 읽지 못했습니다."))
}

/// 마이크 받아쓰기용: 메모리에 있는 짧은 WAV 조각을 받아 적는다. 말소리가 없으면 빈 문자열.
pub async fn transcribe_wav(http: &Client, cfg: &AiConfig, bytes: Vec<u8>) -> Result<String, String> {
    let res = match cfg.provider.as_str() {
        "openai" => openai_transcription(http, cfg, bytes, "wav").await,
        "gemini" => {
            use base64::Engine;
            let body = json!({
                "contents": [{"role": "user", "parts": [
                    {"text": LIVE_PROMPT},
                    {"inline_data": {"mime_type": "audio/wav", "data": base64::engine::general_purpose::STANDARD.encode(&bytes)}}
                ]}]
            });
            let url = format!("{GEMINI_BASE}/v1beta/models/{}:generateContent", cfg.model);
            match send(http.post(url).header("x-goog-api-key", &cfg.key).json(&body)).await {
                // 말소리가 없으면 Gemini는 아무것도 돌려주지 않는다. 오류가 아니다.
                Ok(v) => Ok(gemini_text(&v).unwrap_or_default()),
                Err(e) => Err(e),
            }
        }
        _ => return Err("음성 전사는 OpenAI 또는 Gemini에서만 됩니다.".into()),
    };
    res.map(|t| t.trim().to_string()).map_err(|e| e.message)
}

const LIVE_PROMPT: &str = "이 짧은 녹음을 들리는 그대로, 말한 언어 그대로 받아 적어 주세요. \
전사문만 출력하고 설명은 쓰지 않습니다. 말소리가 없으면 아무것도 출력하지 않습니다.";

async fn transcribe_openai(http: &Client, cfg: &AiConfig, path: &Path, ext: &str) -> Result<String, AiError> {
    let bytes = read_bytes(path).await?;
    openai_transcription(http, cfg, bytes, ext).await
}

async fn openai_transcription(http: &Client, cfg: &AiConfig, bytes: Vec<u8>, ext: &str) -> Result<String, AiError> {
    let file = reqwest::multipart::Part::bytes(bytes)
        .file_name(format!("audio.{ext}"))
        .mime_str(audio_mime(ext))
        .map_err(|_| AiError::fatal("녹음 파일 형식을 알 수 없습니다."))?;
    let form = reqwest::multipart::Form::new()
        .text("model", cfg.model.clone())
        .part("file", file);
    let v = send(
        http.post("https://api.openai.com/v1/audio/transcriptions")
            .bearer_auth(&cfg.key)
            .multipart(form),
    )
    .await?;
    Ok(v.get("text").and_then(Value::as_str).unwrap_or("").to_string())
}

async fn transcribe_gemini(http: &Client, cfg: &AiConfig, path: &Path, ext: &str) -> Result<String, AiError> {
    let mime = audio_mime(ext);
    let bytes = read_bytes(path).await?;
    // 1) Files API 재개형 업로드 시작
    let start = http
        .post(format!("{GEMINI_BASE}/upload/v1beta/files"))
        .header("x-goog-api-key", &cfg.key)
        .header("X-Goog-Upload-Protocol", "resumable")
        .header("X-Goog-Upload-Command", "start")
        .header("X-Goog-Upload-Header-Content-Length", bytes.len().to_string())
        .header("X-Goog-Upload-Header-Content-Type", mime)
        .json(&json!({"file": {"display_name": "recording"}}))
        .send()
        .await
        .map_err(|_| AiError::fatal("Gemini에 녹음을 올리지 못했습니다."))?;
    if !start.status().is_success() {
        return Err(AiError::fatal(format!(
            "Gemini 업로드를 시작하지 못했습니다. (HTTP {})",
            start.status().as_u16()
        )));
    }
    let upload_url = start
        .headers()
        .get("x-goog-upload-url")
        .and_then(|h| h.to_str().ok())
        .map(str::to_string)
        .ok_or_else(|| AiError::fatal("Gemini 업로드 주소를 받지 못했습니다."))?;
    // 2) 본문 전송
    let info = send(
        http.post(upload_url)
            .header("X-Goog-Upload-Offset", "0")
            .header("X-Goog-Upload-Command", "upload, finalize")
            .body(bytes),
    )
    .await?;
    let name = info.pointer("/file/name").and_then(Value::as_str).unwrap_or("").to_string();
    let uri = info.pointer("/file/uri").and_then(Value::as_str).unwrap_or("").to_string();
    let mut state = info.pointer("/file/state").and_then(Value::as_str).unwrap_or("ACTIVE").to_string();
    if uri.is_empty() {
        return Err(AiError::fatal("Gemini 업로드 결과를 확인하지 못했습니다."));
    }
    // 3) 처리 완료 대기 (최대 5분)
    let mut waited = 0;
    while state == "PROCESSING" && waited < 150 && !name.is_empty() {
        tokio::time::sleep(Duration::from_secs(2)).await;
        waited += 1;
        let f = send(
            http.get(format!("{GEMINI_BASE}/v1beta/{name}"))
                .header("x-goog-api-key", &cfg.key),
        )
        .await?;
        state = f.get("state").and_then(Value::as_str).unwrap_or("ACTIVE").to_string();
    }
    if state != "ACTIVE" {
        return Err(AiError::fatal("Gemini가 녹음 파일을 처리하지 못했습니다."));
    }
    // 4) 전사 요청
    let body = json!({
        "contents": [{"role": "user", "parts": [
            {"text": TRANSCRIBE_PROMPT},
            {"file_data": {"mime_type": mime, "file_uri": uri}}
        ]}]
    });
    let url = format!("{GEMINI_BASE}/v1beta/models/{}:generateContent", cfg.model);
    let v = send(http.post(url).header("x-goog-api-key", &cfg.key).json(&body)).await?;
    gemini_text(&v)
}
