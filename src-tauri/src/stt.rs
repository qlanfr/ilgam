//! 이 컴퓨터 안에서 도는 받아쓰기(whisper.cpp). API 키가 필요 없고 소리가 밖으로 나가지 않는다.
//! 모델 파일은 처음 한 번 내려받아 앱 데이터 폴더의 models 아래에 둔다.

use std::os::raw::c_int;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperVadContext, WhisperVadContextParams, WhisperVadParams,
};

pub struct Model {
    pub id: &'static str,
    pub file: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// huggingface.co/ggerganov/whisper.cpp 의 양자화 모델. 크기와 해시는 내려받은 파일 검증에 쓴다.
pub const MODELS: [Model; 2] = [
    Model {
        id: "small",
        file: "ggml-small-q5_1.bin",
        size: 190_085_487,
        sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
    },
    Model {
        id: "turbo",
        file: "ggml-large-v3-turbo-q5_0.bin",
        size: 574_041_195,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
    },
];

const BASE_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";

pub fn model(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

pub fn url(m: &Model) -> String {
    format!("{BASE_URL}/{}", m.file)
}

pub fn path(dir: &Path, m: &Model) -> PathBuf {
    dir.join(m.file)
}

/// 다 받은 모델인지. 내려받을 때 해시를 확인한 뒤에야 이 이름으로 바꾸므로 여기서는 크기만 본다.
pub fn ready(dir: &Path, m: &Model) -> bool {
    std::fs::metadata(path(dir, m)).map(|f| f.is_file() && f.len() == m.size).unwrap_or(false)
}

/// 모델을 찾는 곳: 사용자가 내려받은 폴더와, 스토어판처럼 앱에 함께 들어 있는 폴더.
#[derive(Clone)]
pub struct ModelDirs {
    pub user: PathBuf,
    pub bundled: Option<PathBuf>,
}

impl ModelDirs {
    pub fn is_bundled(&self, m: &Model) -> bool {
        self.bundled.as_deref().is_some_and(|dir| ready(dir, m))
    }

    /// 쓸 수 있는 모델 파일의 경로. 앱에 함께 들어 있는 것이 있으면 그것을 쓰고, 없을 때만 내려받은 것을 쓴다.
    /// 앱 안의 파일은 서명된 앱의 일부지만, 내려받은 폴더의 파일은 다른 프로그램이 바꿔 놓을 수 있어서다.
    pub fn find(&self, m: &Model) -> Option<PathBuf> {
        if let Some(dir) = self.bundled.as_deref().filter(|dir| ready(dir, m)) {
            return Some(path(dir, m));
        }
        ready(&self.user, m).then(|| path(&self.user, m))
    }
}

/// 말소리가 있는 구간을 찾는 작은 모델(Silero VAD v5.1.2, MIT, 약 0.9MB).
/// Whisper는 말이 없는 소리에서도 "감사합니다." 같은 글을 지어내므로, 말소리가 있을 때만 그 부분을 받아쓴다.
/// 빌드할 때 파일이 있으면 앱에 들어간다(build.rs, scripts/get-vad-model.sh). 없으면 이 기능 없이 빌드된다.
const VAD_FILE: &str = "ggml-silero-v5.1.2.bin";
#[cfg(ilgam_vad)]
static VAD_MODEL: &[u8] = include_bytes!("../resources/vad/ggml-silero-v5.1.2.bin");
#[cfg(not(ilgam_vad))]
static VAD_MODEL: &[u8] = &[];

/// 이 확률을 넘는 소리를 말소리로 본다.
const VAD_THRESHOLD: f32 = 0.5;
/// 이보다 짧은 소리(ms)는 말로 치지 않는다. "네" 같은 짧은 대답도 잡히도록 기본값(250)보다 짧게 둔다.
const VAD_MIN_SPEECH_MS: c_int = 100;
/// 찾은 말소리 앞뒤로 남겨 두는 여유(표본 수, 0.4초). 말의 첫소리와 끝소리가 잘리지 않게 한다.
const VAD_PAD: usize = 6_400;

/// 불러 둔 받아쓰기 모델과 말소리 감지 모델.
pub struct Engine {
    whisper: WhisperContext,
    /// 준비하지 못했으면 None이고, 그때는 걸러 내지 않고 받은 소리를 모두 받아쓴다.
    vad: Option<Mutex<WhisperVadContext>>,
}

/// 이 컴퓨터에서 받아쓰기 엔진을 돌릴 수 없으면 그 이유(사용자에게 보일 문구).
/// 엔진은 정해 둔 CPU 기준과 운영체제에 맞춰 빌드되어 있어, 맞지 않는 컴퓨터에서 돌리면 오류도 없이 앱이 통째로 죽는다.
/// 한 번만 알아보고 그 뒤로는 같은 답을 준다.
pub fn unsupported() -> Option<&'static str> {
    static REASON: OnceLock<Option<&'static str>> = OnceLock::new();
    *REASON.get_or_init(|| cpu_problem().or_else(os_problem))
}

/// x86용 엔진은 SSE4.2, AVX, AVX2, BMI2, FMA, F16C 명령어를 쓴다(.cargo/config.toml의 GGML_NATIVE=OFF일 때 ggml이 정하는 기준).
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn cpu_problem() -> Option<&'static str> {
    let ok = std::is_x86_feature_detected!("sse4.2")
        && std::is_x86_feature_detected!("avx")
        && std::is_x86_feature_detected!("avx2")
        && std::is_x86_feature_detected!("bmi2")
        && std::is_x86_feature_detected!("fma")
        && std::is_x86_feature_detected!("f16c");
    if ok {
        None
    } else {
        Some("이 컴퓨터의 CPU에는 받아쓰기에 필요한 기능(AVX2)이 없어 이 컴퓨터에서 받아쓸 수 없습니다. 설정에서 OpenAI나 Gemini를 고르고 키를 넣으면 받아쓸 수 있습니다.")
    }
}

#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
fn cpu_problem() -> Option<&'static str> {
    None
}

/// 맥용 엔진은 행렬 곱셈을 Accelerate의 새 BLAS 함수(cblas_sgemm$NEWLAPACK$ILP64)에 맡기는데, 이 함수는 macOS 13.3부터 있다.
/// 그보다 오래된 macOS에서는 부르는 순간 앱이 죽으므로, 함수가 있는지부터 찾아본다.
#[cfg(target_os = "macos")]
fn os_problem() -> Option<&'static str> {
    use std::os::raw::{c_char, c_void};
    extern "C" {
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }
    // <dlfcn.h>의 RTLD_DEFAULT: 이 프로그램에 올라와 있는 모든 라이브러리에서 찾는다.
    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    const SGEMM: &[u8] = b"cblas_sgemm$NEWLAPACK$ILP64\0";
    // 이름은 0으로 끝나는 문자열이고, dlsym은 찾아보기만 한다.
    let found = unsafe { dlsym(RTLD_DEFAULT, SGEMM.as_ptr().cast()) };
    if found.is_null() {
        Some("이 컴퓨터에서 받아쓰려면 macOS 13.3 이상이 필요합니다. 설정에서 OpenAI나 Gemini를 고르고 키를 넣으면 지금도 받아쓸 수 있습니다.")
    } else {
        None
    }
}

#[cfg(not(target_os = "macos"))]
fn os_problem() -> Option<&'static str> {
    None
}

/// 받아쓰기 모델을 불러온다. vad_dir은 말소리 감지 모델을 풀어 둘 폴더(쓸 수 있는 곳).
/// 이 컴퓨터에서 엔진을 돌릴 수 없으면 모델을 건드리지 않고 그 이유를 돌려준다.
pub fn load(model: &Path, vad_dir: &Path) -> Result<Engine, String> {
    if let Some(why) = unsupported() {
        return Err(why.to_string());
    }
    let p = model.to_str().ok_or("받아쓰기 모델 경로를 읽지 못했습니다.")?;
    let whisper = WhisperContext::new_with_params(p, WhisperContextParameters::default())
        .map_err(|_| "받아쓰기 모델을 불러오지 못했습니다. 설정에서 모델을 지우고 다시 받아 주세요.".to_string())?;
    Ok(Engine { whisper, vad: load_vad(vad_dir).map(Mutex::new) })
}

/// 앱에 들어 있는 말소리 감지 모델을 dir에 풀어 두고 불러온다. 같은 파일이 이미 있으면 그대로 쓴다.
fn load_vad(dir: &Path) -> Option<WhisperVadContext> {
    if VAD_MODEL.is_empty() {
        return None;
    }
    let file = dir.join(VAD_FILE);
    if !std::fs::read(&file).is_ok_and(|b| b == VAD_MODEL) {
        std::fs::create_dir_all(dir).ok()?;
        // 쓰다 끊겨도 반쪽 파일이 남지 않게 다른 이름으로 쓴 뒤 이름을 바꾼다.
        let tmp = dir.join(format!("{VAD_FILE}.tmp"));
        std::fs::write(&tmp, VAD_MODEL).ok()?;
        std::fs::rename(&tmp, &file).ok()?;
    }
    WhisperVadContext::new(file.to_str()?, WhisperVadContextParams::default()).ok()
}

/// 말소리가 있는 범위(표본 위치)를 찾는다. 말이 없으면 Some(None), 감지에 실패하면 None.
fn speech_range(vad: &mut WhisperVadContext, samples: &[f32]) -> Option<Option<(usize, usize)>> {
    let mut params = WhisperVadParams::default();
    params.set_threshold(VAD_THRESHOLD);
    params.set_min_speech_duration(VAD_MIN_SPEECH_MS);
    let segs = vad.segments_from_samples(params, samples).ok()?;
    let n = segs.num_segments();
    if n <= 0 {
        return Some(None);
    }
    // 구간의 시작과 끝은 1/100초 단위로 온다(16kHz에서 1/100초는 표본 160개).
    let at = |cs: f32| (cs.max(0.0) as f64 * 160.0) as usize;
    let start = at(segs.get_segment_start_timestamp(0)?).saturating_sub(VAD_PAD);
    let end = at(segs.get_segment_end_timestamp(n - 1)?).saturating_add(VAD_PAD).min(samples.len());
    if start >= end {
        return None;
    }
    Some(Some((start, end)))
}

impl Engine {
    fn speech_range(&self, samples: &[f32]) -> Option<Option<(usize, usize)>> {
        let mut vad = self.vad.as_ref()?.lock().unwrap_or_else(|e| e.into_inner());
        speech_range(&mut vad, samples)
    }
}

/// 16kHz 모노 16비트 WAV(앱 화면이 만든 형식)를 Whisper가 받는 표본으로 바꾼다.
pub fn wav_samples(bytes: &[u8]) -> Option<Vec<f32>> {
    let u16_at = |o: usize| u16::from_le_bytes([bytes[o], bytes[o + 1]]);
    let u32_at = |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
    if bytes.len() < 44 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" || &bytes[12..16] != b"fmt " || &bytes[36..40] != b"data" {
        return None;
    }
    // PCM, 1채널, 16000Hz, 16비트
    if u16_at(20) != 1 || u16_at(22) != 1 || u32_at(24) != 16000 || u16_at(34) != 16 {
        return None;
    }
    let data = &bytes[44..];
    Some(data.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect())
}

/// Whisper로 받아쓴 구간별 글.
fn recognize(ctx: &WhisperContext, mut samples: Vec<f32>, lang: &str) -> Result<Vec<String>, String> {
    let fail = |_| "이 컴퓨터에서 받아쓰지 못했습니다.".to_string();
    // whisper.cpp는 1초보다 짧은 소리를 받지 않아 조금 넉넉히 무음을 덧붙인다.
    if samples.len() < 17_600 {
        samples.resize(17_600, 0.0);
    }
    let mut state = ctx.create_state().map_err(fail)?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
    params.set_n_threads(threads as i32);
    params.set_language(Some(lang));
    params.set_translate(false);
    params.set_no_context(true);
    params.set_no_timestamps(true);
    params.set_suppress_blank(true);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_special(false);
    params.set_print_timestamps(false);
    state.full(params, &samples).map_err(fail)?;
    let mut out = Vec::new();
    for seg in state.as_iter() {
        out.push(seg.to_str_lossy().map_err(fail)?.trim().to_string());
    }
    Ok(out)
}

/// 구간별 글을 이어 붙인다. 말이 없는 구간에 붙는 표시([BLANK_AUDIO], (음악) 등)는 버린다.
fn join_text(segs: &[String]) -> String {
    let mut out = String::new();
    for text in segs {
        let marker = (text.starts_with('[') && text.ends_with(']')) || (text.starts_with('(') && text.ends_with(')'));
        if text.is_empty() || marker {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(text);
    }
    out
}

/// 표본을 글로 받아 적는다. 말소리가 없으면 빈 문자열. 오래 걸리므로 블로킹 스레드에서 부른다.
/// lang은 ko 같은 언어 코드이거나 auto(들어 보고 알아낸다. 조각마다 한 번 더 들어야 해서 그만큼 느리다).
pub fn transcribe(engine: &Engine, samples: Vec<f32>, lang: &str) -> Result<String, String> {
    if samples.is_empty() {
        return Ok(String::new());
    }
    let samples = match engine.speech_range(&samples) {
        // 말소리가 없으면 Whisper를 돌리지 않는다. 지어낸 글을 막고 시간도 아낀다.
        Some(None) => return Ok(String::new()),
        Some(Some((start, end))) => samples[start..end].to_vec(),
        None => samples,
    };
    Ok(join_text(&recognize(&engine.whisper, samples, lang)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, samples: &[i16]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + samples.len() as u32 * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(samples.len() as u32 * 2).to_le_bytes());
        for s in samples {
            b.extend_from_slice(&s.to_le_bytes());
        }
        b
    }

    #[test]
    fn wav_is_read_only_in_the_expected_format() {
        let s = wav_samples(&wav(16000, &[0, 16384, -32768])).unwrap();
        assert_eq!(s, vec![0.0, 0.5, -1.0]);
        assert!(wav_samples(&wav(44100, &[0, 1])).is_none());
        assert!(wav_samples(b"RIFF").is_none());
        assert!(wav_samples(&[0u8; 64]).is_none());
    }

    #[test]
    fn models_are_known_and_distinct() {
        assert!(model("small").is_some() && model("turbo").is_some() && model("x").is_none());
        assert!(MODELS.iter().all(|m| m.sha256.len() == 64 && url(m).starts_with("https://huggingface.co/")));
        let dir = std::env::temp_dir().join("ilgam-no-such-models-dir");
        assert!(!ready(&dir, &MODELS[0]));
        let dirs = ModelDirs { user: dir.clone(), bundled: Some(dir) };
        assert!(dirs.find(&MODELS[0]).is_none() && !dirs.is_bundled(&MODELS[0]));
    }

    /// 앱에 함께 들어 있는 모델이 있으면 내려받은 것보다 먼저 쓰고, 없을 때만 내려받은 것을 쓴다.
    #[test]
    fn bundled_model_is_used_before_the_downloaded_one() {
        let m = Model { id: "test", file: "ilgam-test-model.bin", size: 3, sha256: "" };
        let base = std::env::temp_dir().join(format!("ilgam-model-dirs-{}", std::process::id()));
        let (user, bundled) = (base.join("user"), base.join("bundled"));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&bundled).unwrap();
        let dirs = ModelDirs { user: user.clone(), bundled: Some(bundled.clone()) };
        assert_eq!(dirs.find(&m), None);
        std::fs::write(path(&user, &m), b"abc").unwrap();
        assert_eq!(dirs.find(&m), Some(path(&user, &m)));
        assert!(!dirs.is_bundled(&m));
        std::fs::write(path(&bundled, &m), b"xyz").unwrap();
        assert_eq!(dirs.find(&m), Some(path(&bundled, &m)));
        assert!(dirs.is_bundled(&m));
        // 크기가 다른 파일은 없는 것으로 친다.
        std::fs::write(path(&bundled, &m), b"xy").unwrap();
        assert_eq!(dirs.find(&m), Some(path(&user, &m)));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 엔진을 쓸 수 있는지는 한 번만 알아보고 그 뒤로는 같은 답을 준다. 답이 무엇인지는 컴퓨터마다 달라 여기서는 따지지 않는다.
    #[test]
    fn support_check_gives_the_same_answer_every_time() {
        assert_eq!(unsupported(), unsupported());
    }

    /// 어떤 WAV든(fmt와 data 사이에 LIST 같은 덩어리가 끼어 있어도) 16kHz 모노 16비트면 표본을 꺼낸다. 시험 전용.
    fn pcm_from_any_wav(bytes: &[u8]) -> Vec<i16> {
        assert!(bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE", "WAV 파일이 아닙니다");
        let u16_at = |p: usize| u16::from_le_bytes([bytes[p], bytes[p + 1]]);
        let u32_at = |p: usize| u32::from_le_bytes([bytes[p], bytes[p + 1], bytes[p + 2], bytes[p + 3]]);
        let mut o = 12;
        let mut fmt_seen = false;
        while o + 8 <= bytes.len() {
            let size = u32_at(o + 4) as usize;
            let body = o + 8;
            match &bytes[o..o + 4] {
                b"fmt " => {
                    assert!(body + 16 <= bytes.len(), "fmt 덩어리가 잘렸습니다");
                    assert_eq!(
                        (u16_at(body), u16_at(body + 2), u32_at(body + 4), u16_at(body + 14)),
                        (1, 1, 16000, 16),
                        "16kHz 모노 16비트 PCM이어야 합니다"
                    );
                    fmt_seen = true;
                }
                b"data" => {
                    assert!(fmt_seen, "fmt 덩어리가 data보다 앞에 있어야 합니다");
                    let end = body.saturating_add(size).min(bytes.len());
                    return bytes[body..end].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
                }
                _ => {}
            }
            o = body.saturating_add(size).saturating_add(size & 1);
        }
        panic!("data 덩어리가 없습니다");
    }

    #[test]
    fn any_wav_reader_skips_extra_chunks() {
        // jfk.wav처럼 fmt와 data 사이에 LIST 덩어리가 있는 파일
        let plain = wav(16000, &[1, -2, 3]);
        let mut with_list = plain[..36].to_vec();
        with_list.extend_from_slice(b"LIST");
        with_list.extend_from_slice(&3u32.to_le_bytes());
        with_list.extend_from_slice(&[b'a', b'b', b'c', 0]); // 홀수 길이 뒤의 채움 바이트
        with_list.extend_from_slice(&plain[36..]);
        assert_eq!(pcm_from_any_wav(&with_list), vec![1, -2, 3]);
        assert_eq!(pcm_from_any_wav(&plain), vec![1, -2, 3]);
        // 앱 화면이 보내는 형식에는 그런 덩어리가 없어서 wav_samples는 이 파일을 받지 않는다.
        assert!(wav_samples(&with_list).is_none());
    }

    #[test]
    fn markers_and_blanks_are_dropped() {
        let join = |segs: &[&str]| join_text(&segs.iter().map(|s| s.to_string()).collect::<Vec<String>>());
        assert_eq!(
            join(&["회의를 시작하겠습니다.", "[BLANK_AUDIO]", "(음악)", "", "다음 안건입니다."]),
            "회의를 시작하겠습니다. 다음 안건입니다."
        );
        assert_eq!(join(&["(water running)"]), "");
        assert_eq!(join(&[]), "");
    }

    /// 시험용 잡음: 정해진 씨앗으로 만든 고른 분포의 흰 잡음(매번 같은 값). rms는 대략 amp / 1.73.
    fn noise(n: usize, amp: f32) -> Vec<f32> {
        let mut x: u32 = 0x1234_5678;
        (0..n)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((x >> 8) as f32 / 8_388_608.0 - 1.0) * amp
            })
            .collect()
    }

    /// 10초 무음 속에 '딱' 하는 짧은 소리(5ms)가 여섯 번 있는 소리.
    /// 화면 쪽 무음 판정(조각 전체 rms 0.003)은 넘어서 받아쓰기까지 오지만 말은 없다.
    fn clicks() -> Vec<f32> {
        let mut v = vec![0.0f32; 16000 * 10];
        for k in 0..6 {
            let at = 16000 * (k + 1) + 4000;
            for (i, s) in noise(80, 0.8).into_iter().enumerate() {
                v[at + i] = s;
            }
        }
        v
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len().max(1) as f32).sqrt()
    }

    /// 말이 없는 소리들.
    fn quiet_sounds() -> Vec<(&'static str, Vec<f32>)> {
        vec![
            ("무음 3초", vec![0.0; 16000 * 3]),
            ("무음 10초", vec![0.0; 16000 * 10]),
            ("약한 잡음 10초", noise(16000 * 10, 0.0087)),
            ("잡음 10초", noise(16000 * 10, 0.035)),
            ("무음 속 딱 소리", clicks()),
        ]
    }

    /// 빌드 서버에서는 말소리 감지 모델이 반드시 앱에 들어가야 한다(ILGAM_REQUIRE_VAD=1).
    #[test]
    fn vad_model_is_built_in_when_required() {
        if std::env::var_os("ILGAM_REQUIRE_VAD").is_some() {
            assert_eq!(VAD_MODEL.len(), 885_098, "말소리 감지 모델이 빌드에 들어가지 않았습니다");
        }
    }

    /// 말이 없는 소리에서는 말소리 구간이 나오지 않아야 한다. 받아쓰기 모델 없이도 도는 시험.
    #[cfg(ilgam_vad)]
    #[test]
    fn no_speech_is_found_in_silence_noise_and_clicks() {
        // 엔진을 실제로 돌리는 시험이라, 돌릴 수 없는 컴퓨터(기준에 못 미치는 CPU의 개발용 PC 등)에서는 건너뛴다. 그대로 돌리면 시험 프로그램이 죽는다.
        // 빌드 서버가 엔진을 돌릴 수 있는지는 real_speech_is_transcribed가 따로 확인한다.
        if let Some(why) = unsupported() {
            eprintln!("건너뜀: {why}");
            return;
        }
        let dir = std::env::temp_dir().join(format!("ilgam-vad-unit-{}", std::process::id()));
        let mut vad = load_vad(&dir).expect("말소리 감지 모델을 불러오지 못했습니다");
        // 두 번째에는 풀어 둔 파일을 그대로 쓴다.
        assert!(load_vad(&dir).is_some());
        assert!(rms(&clicks()) > 0.003, "딱 소리는 화면 쪽 무음 판정을 넘어야 시험의 뜻이 있다");
        for (name, samples) in quiet_sounds() {
            assert_eq!(speech_range(&mut vad, &samples), Some(None), "{name}에서 말소리를 찾았습니다");
        }
        assert_eq!(speech_range(&mut vad, &[0.0; 100]), Some(None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 실제 모델과 실제 말소리로 받아쓰기가 되는지, 말이 없는 소리에서는 글이 나오지 않는지 본다.
    /// 모델 파일(약 190MB)이 필요해 평소에는 건너뛰고 빌드 서버에서만 돌린다:
    /// ILGAM_TEST_MODEL_DIR=<모델 폴더> ILGAM_TEST_WAV=<16kHz 모노 WAV> ILGAM_TEST_EXPECT=<낱말,낱말> [ILGAM_TEST_LANG=en]
    /// cargo test --lib -- --ignored real_speech --nocapture
    #[test]
    #[ignore = "모델 파일과 음성 샘플이 필요하다"]
    fn real_speech_is_transcribed() {
        // 이 시험은 빌드 서버에서만 돌고, 빌드 서버는 엔진을 돌릴 수 있는 컴퓨터여야 한다.
        assert_eq!(unsupported(), None, "이 컴퓨터에서는 받아쓰기 엔진을 돌릴 수 없다고 나옵니다");
        let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} 환경 변수가 필요합니다"));
        let dirs = ModelDirs { user: PathBuf::from(var("ILGAM_TEST_MODEL_DIR")), bundled: None };
        let model_path = dirs.find(&MODELS[0]).expect("모델 파일이 없거나 크기가 다릅니다");
        let pcm = pcm_from_any_wav(&std::fs::read(var("ILGAM_TEST_WAV")).expect("음성 파일을 읽지 못했습니다"));
        // 앱 화면이 보내는 것과 같은 형식으로 다시 싸서, 실제 명령과 같은 길(wav_samples → transcribe)을 지나게 한다.
        let speech = wav_samples(&wav(16000, &pcm)).expect("앱 형식 WAV로 읽혀야 합니다");
        let lang = std::env::var("ILGAM_TEST_LANG").unwrap_or_else(|_| "en".to_string());
        let expect: Vec<String> = var("ILGAM_TEST_EXPECT").split(',').map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect();
        let vad_dir = std::env::temp_dir().join(format!("ilgam-vad-real-{}", std::process::id()));
        let engine = load(&model_path, &vad_dir).expect("모델을 불러오지 못했습니다");
        assert!(engine.vad.is_some(), "말소리 감지 모델을 준비하지 못했습니다");

        // 한 가지 소리를 받아쓰고, 판단 근거(크기, 말소리일 확률, 찾은 범위, 걸린 시간)를 함께 적어 둔다.
        let run = |name: &str, samples: Vec<f32>| -> String {
            let stats = {
                let mut vad = engine.vad.as_ref().unwrap().lock().unwrap();
                vad.detect_speech(&samples).expect("말소리 감지에 실패했습니다");
                let p = vad.probabilities();
                let over = |t: f32| 100.0 * p.iter().filter(|v| **v >= t).count() as f32 / p.len().max(1) as f32;
                let max = p.iter().cloned().fold(0.0f32, f32::max);
                let line = format!("말소리 확률 최대 {max:.2}, 0.5 이상 {:.0}%, 0.3 이상 {:.0}%", over(0.5), over(0.3));
                line
            };
            let range = engine.speech_range(&samples).map(|r| r.map(|(a, b)| (a as f32 / 16000.0, b as f32 / 16000.0)));
            let (level, seconds) = (rms(&samples), samples.len() as f32 / 16000.0);
            let started = std::time::Instant::now();
            let text = transcribe(&engine, samples, &lang).expect("받아쓰기에 실패했습니다");
            let took = started.elapsed().as_secs_f32();
            println!("[{lang}] {name} ({seconds:.1}초, 크기 {level:.4}): {stats}, 범위 {range:?}, {took:.1}초 걸림 → {text:?}");
            text
        };

        let level = rms(&speech);
        let scaled = |gain: f32| speech.iter().map(|s| s * gain).collect::<Vec<f32>>();
        // 말소리보다 10dB 작은 흰 잡음을 섞는다(rms 0.316배, 고른 분포라 진폭은 그 1.732배).
        let noisy: Vec<f32> = speech.iter().zip(noise(speech.len(), level * 0.316 * 1.732)).map(|(s, n)| s + n).collect();
        let mut tail = speech.clone();
        tail.resize(speech.len() + 16000 * 8, 0.0);
        // (이름, 소리, 반드시 받아써야 하는지)
        let with_speech: Vec<(&str, Vec<f32>, bool)> = vec![
            ("말소리", speech.clone(), true),
            ("작은 말소리(0.1배)", scaled(0.1), true),
            ("아주 작은 말소리(0.03배)", scaled(0.03), false),
            ("잡음 섞인 말소리(10dB)", noisy, true),
            ("말 뒤 침묵 8초", tail, true),
        ];
        // 한 경우에서 멈추지 않고 모두 돌려 본 뒤, 틀린 경우를 한꺼번에 알린다.
        let mut failed: Vec<String> = Vec::new();
        for (name, samples, must) in with_speech {
            let text = run(name, samples).to_lowercase();
            let missing: Vec<&String> = expect.iter().filter(|w| !text.contains(w.as_str())).collect();
            if must && !missing.is_empty() {
                failed.push(format!("{name}: 받아쓴 글에 {missing:?} 가 없습니다 ({text:?})"));
            }
        }
        // 언어를 알려 주지 않아도("자동 감지" 설정) 같은 말을 알아듣는지 본다.
        // 빌드 서버는 잠깐씩 느려지므로, 얼마나 더 걸리는지는 번갈아 두 번 재서 비교한다.
        for _ in 0..2 {
            let time = |lang: &str| {
                let started = std::time::Instant::now();
                let text = transcribe(&engine, speech.clone(), lang).expect("받아쓰기에 실패했습니다").to_lowercase();
                (started.elapsed().as_secs_f32(), text)
            };
            let (known, _) = time(&lang);
            let (took, auto) = time("auto");
            println!("[auto] 말소리: {took:.1}초 걸림 (언어를 알려 주면 {known:.1}초) → {auto:?}");
            if let Some(w) = expect.iter().find(|w| !auto.contains(w.as_str())) {
                failed.push(format!("언어 자동 감지: 받아쓴 글에 {w:?} 가 없습니다 ({auto:?})"));
            }
        }
        for (name, samples) in quiet_sounds() {
            // 말소리 감지 없이 Whisper만 쓰면 무엇이 나오는지도 적어 둔다.
            let alone = join_text(&recognize(&engine.whisper, samples.clone(), &lang).expect("받아쓰기에 실패했습니다"));
            println!("[{lang}] {name}: Whisper만 쓰면 → {alone:?}");
            let text = run(name, samples);
            if !text.is_empty() {
                failed.push(format!("{name}: 말이 없는데 {text:?} 가 나왔습니다"));
            }
        }
        let _ = std::fs::remove_dir_all(&vad_dir);
        assert!(failed.is_empty(), "받아쓰기 시험 실패: {failed:#?}");
    }
}
