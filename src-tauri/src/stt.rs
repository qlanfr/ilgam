//! 이 컴퓨터 안에서 도는 받아쓰기(whisper.cpp). API 키가 필요 없고 소리가 밖으로 나가지 않는다.
//! 모델 파일은 처음 한 번 내려받아 앱 데이터 폴더의 models 아래에 둔다.

use std::path::{Path, PathBuf};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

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

    /// 쓸 수 있는 모델 파일의 경로. 내려받은 것을 먼저 본다.
    pub fn find(&self, m: &Model) -> Option<PathBuf> {
        if ready(&self.user, m) {
            return Some(path(&self.user, m));
        }
        self.bundled.as_deref().filter(|dir| ready(dir, m)).map(|dir| path(dir, m))
    }
}

pub fn load(p: &Path) -> Result<WhisperContext, String> {
    let p = p.to_str().ok_or("받아쓰기 모델 경로를 읽지 못했습니다.")?;
    WhisperContext::new_with_params(p, WhisperContextParameters::default())
        .map_err(|_| "받아쓰기 모델을 불러오지 못했습니다. 설정에서 모델을 지우고 다시 받아 주세요.".to_string())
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

/// 표본을 글로 받아 적는다. 말소리가 없으면 빈 문자열. 오래 걸리므로 블로킹 스레드에서 부른다.
pub fn transcribe(ctx: &WhisperContext, mut samples: Vec<f32>, lang: &str) -> Result<String, String> {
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
    let mut out = String::new();
    for seg in state.as_iter() {
        let text = seg.to_str_lossy().map_err(fail)?;
        let text = text.trim();
        // 말이 없는 구간에 붙는 표시([BLANK_AUDIO], (음악) 등)는 버린다.
        if text.is_empty() || (text.starts_with('[') && text.ends_with(']')) || (text.starts_with('(') && text.ends_with(')')) {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(text);
    }
    Ok(out)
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

    /// 실제 모델과 실제 말소리로 받아쓰기가 되는지 본다. 모델 파일(약 190MB)이 필요해 평소에는 건너뛰고
    /// 빌드 서버에서만 돌린다:
    /// ILGAM_TEST_MODEL_DIR=<모델 폴더> ILGAM_TEST_WAV=<16kHz 모노 WAV> ILGAM_TEST_EXPECT=<낱말,낱말> [ILGAM_TEST_LANG=en]
    /// cargo test --lib -- --ignored real_speech --nocapture
    #[test]
    #[ignore = "모델 파일과 음성 샘플이 필요하다"]
    fn real_speech_is_transcribed() {
        let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} 환경 변수가 필요합니다"));
        let dirs = ModelDirs { user: PathBuf::from(var("ILGAM_TEST_MODEL_DIR")), bundled: None };
        let model_path = dirs.find(&MODELS[0]).expect("모델 파일이 없거나 크기가 다릅니다");
        let pcm = pcm_from_any_wav(&std::fs::read(var("ILGAM_TEST_WAV")).expect("음성 파일을 읽지 못했습니다"));
        let seconds = pcm.len() as f32 / 16000.0;
        // 앱 화면이 보내는 것과 같은 형식으로 다시 싸서, 실제 명령과 같은 길(wav_samples → transcribe)을 지나게 한다.
        let samples = wav_samples(&wav(16000, &pcm)).expect("앱 형식 WAV로 읽혀야 합니다");
        let lang = std::env::var("ILGAM_TEST_LANG").unwrap_or_else(|_| "en".to_string());
        let ctx = load(&model_path).expect("모델을 불러오지 못했습니다");
        let started = std::time::Instant::now();
        let text = transcribe(&ctx, samples, &lang).expect("받아쓰기에 실패했습니다");
        let took = started.elapsed().as_secs_f32();
        println!("받아쓴 글({lang}, {seconds:.1}초 분량, {took:.1}초 걸림): {text}");
        let lower = text.to_lowercase();
        for word in var("ILGAM_TEST_EXPECT").split(',').map(str::trim).filter(|w| !w.is_empty()) {
            assert!(lower.contains(&word.to_lowercase()), "받아쓴 글에 '{word}'가 없습니다: {text}");
        }
        // 같은 모델을 다시 써도(앱은 불러온 모델을 계속 쓴다) 되는지, 무음에서는 무엇이 나오는지 기록해 둔다.
        let silent = transcribe(&ctx, vec![0.0; 16000 * 3], &lang).expect("무음 받아쓰기에 실패했습니다");
        println!("무음 3초 결과: {silent:?}");
    }
}
