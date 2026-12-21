//! 파일·폴더 수집과 내용 추출. 개수 제한 없이 훑고, 무거운 파일은 필요할 때 읽는다.

use base64::Engine;
use serde::Serialize;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::io::Read;
use std::path::Path;

pub const CHUNK_CHARS: usize = 60_000;
const MAX_TEXT_BYTES: u64 = 50 * 1024 * 1024;
const MAX_XML_BYTES: u64 = 50 * 1024 * 1024;
const MAX_IMAGE_BYTES: u64 = 80 * 1024 * 1024;
const MAX_PDF_BYTES: u64 = 20 * 1024 * 1024;
const IMAGE_MAX_EDGE: u32 = 1568;

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Office,
    Image,
    Pdf,
    Audio,
}

#[derive(Clone, Serialize)]
pub struct FileInfo {
    pub path: String,
    pub name: String,
    pub kind: Kind,
    pub size: u64,
}

fn ext_of(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn classify(path: &Path) -> Option<Kind> {
    Some(match ext_of(path).as_str() {
        "txt" | "md" | "csv" | "tsv" | "json" | "log" | "srt" | "vtt" | "html" | "htm" | "xml"
        | "yaml" | "yml" => Kind::Text,
        "docx" | "pptx" | "xlsx" => Kind::Office,
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" => Kind::Image,
        "pdf" => Kind::Pdf,
        "mp3" | "m4a" | "wav" | "ogg" | "flac" | "aac" | "webm" | "mp4" | "mov" | "mpeg"
        | "mpga" => Kind::Audio,
        _ => return None,
    })
}

/// "img2" < "img10" 이 되도록 숫자 구간을 수로 비교한다.
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        s.push(c);
                        it.next();
                    }
                    s
                };
                let (na, nb) = (take(&mut ai), take(&mut bi));
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                let ord = x.to_lowercase().cmp(y.to_lowercase());
                if ord != Ordering::Equal {
                    return ord;
                }
                ai.next();
                bi.next();
            }
        }
    }
}

/// 파일과 폴더(하위 폴더 포함)를 훑어 지원 형식만 모은다. (목록, 건너뛴 개수)
pub fn scan(paths: &[String]) -> (Vec<FileInfo>, usize) {
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    let mut skipped = 0usize;
    for root in paths {
        for entry in walkdir::WalkDir::new(root).follow_links(false) {
            let Ok(entry) = entry else {
                skipped += 1;
                continue;
            };
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name.starts_with("~$") {
                continue;
            }
            let Some(kind) = classify(path) else {
                skipped += 1;
                continue;
            };
            let key = path.to_string_lossy().to_string();
            if !seen.insert(key.clone()) {
                continue;
            }
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            files.push(FileInfo { path: key, name, kind, size });
        }
    }
    files.sort_by(|a, b| natural_cmp(&a.path, &b.path));
    (files, skipped)
}

pub fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return encoding_rs::UTF_16LE.decode(bytes).0.into_owned();
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return encoding_rs::UTF_16BE.decode(bytes).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        // 옛 메신저 내보내기·메모장 파일은 CP949(EUC-KR)인 경우가 많다.
        Err(_) => encoding_rs::EUC_KR.decode(bytes).0.into_owned(),
    }
}

/// 태그를 걷어내고 문단 닫는 태그에서 줄을 바꾼다.
fn strip_xml(xml: &str, para_close: &str) -> String {
    let mut out = String::with_capacity(xml.len() / 4);
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        let after = &rest[lt + 1..];
        let Some(gt) = after.find('>') else {
            rest = "";
            break;
        };
        let tag = &after[..gt];
        let name = tag
            .split(|c: char| c.is_whitespace() || c == '/')
            .find(|s| !s.is_empty())
            .unwrap_or("");
        if tag.starts_with('/') && name == para_close {
            out.push('\n');
        } else if name == "w:tab" {
            out.push('\t');
        } else if name == "w:br" || name == "a:br" {
            out.push('\n');
        }
        rest = &after[gt + 1..];
    }
    out.push_str(rest);
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn zip_entry(archive: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let entry = archive.by_name(name).ok()?;
    let mut buf = Vec::new();
    entry.take(MAX_XML_BYTES).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn read_office(path: &Path, ext: &str) -> Result<String, String> {
    let bad = || "문서를 열 수 없습니다. 파일이 손상되었거나 암호가 걸려 있습니다.".to_string();
    let file = std::fs::File::open(path).map_err(|_| bad())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| bad())?;
    match ext {
        "docx" => zip_entry(&mut archive, "word/document.xml")
            .map(|x| strip_xml(&x, "w:p"))
            .ok_or_else(bad),
        "xlsx" => Ok(zip_entry(&mut archive, "xl/sharedStrings.xml")
            .map(|x| strip_xml(&x, "si"))
            .unwrap_or_default()),
        _ => {
            let mut slides: Vec<String> = archive
                .file_names()
                .filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml"))
                .map(str::to_string)
                .collect();
            slides.sort_by(|a, b| natural_cmp(a, b));
            let mut out = String::new();
            for (i, name) in slides.iter().enumerate() {
                if let Some(x) = zip_entry(&mut archive, name) {
                    out.push_str(&format!("--- 슬라이드 {} ---\n{}\n", i + 1, strip_xml(&x, "a:p")));
                }
            }
            Ok(out)
        }
    }
}

/// 텍스트·오피스 문서의 본문을 꺼낸다.
pub fn read_document(path: &Path, kind: Kind) -> Result<String, String> {
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if size > MAX_TEXT_BYTES {
        return Err("50MB가 넘는 문서는 건너뜁니다.".into());
    }
    if kind == Kind::Office {
        return read_office(path, &ext_of(path));
    }
    let bytes = std::fs::read(path).map_err(|_| "파일을 읽지 못했습니다.".to_string())?;
    Ok(decode(&bytes))
}

/// 긴 글을 줄 경계에서 CHUNK_CHARS 이하 조각으로 나눈다.
pub fn chunk_text(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut cur = String::new();
    let mut count = 0usize;
    for line in text.split_inclusive('\n') {
        let n = line.chars().count();
        if n > CHUNK_CHARS {
            // 줄바꿈 없는 초장문: 글자 수 기준으로 자른다.
            if !cur.is_empty() {
                chunks.push(std::mem::take(&mut cur));
                count = 0;
            }
            let chars: Vec<char> = line.chars().collect();
            for piece in chars.chunks(CHUNK_CHARS) {
                chunks.push(piece.iter().collect());
            }
            continue;
        }
        if count + n > CHUNK_CHARS && !cur.is_empty() {
            chunks.push(std::mem::take(&mut cur));
            count = 0;
        }
        cur.push_str(line);
        count += n;
    }
    if !cur.trim().is_empty() {
        chunks.push(cur);
    }
    chunks.retain(|c| !c.trim().is_empty());
    chunks
}

/// 이미지를 (mime, base64)로 읽는다. 크면 긴 변 1568px JPEG로 줄여 비용과 한도를 맞춘다.
pub fn load_image(path: &Path) -> Result<(String, String), String> {
    let unreadable = || "이미지를 읽을 수 없습니다.".to_string();
    let size = std::fs::metadata(path).map_err(|_| unreadable())?.len();
    if size > MAX_IMAGE_BYTES {
        return Err("80MB가 넘는 이미지는 건너뜁니다.".into());
    }
    let b64 = base64::engine::general_purpose::STANDARD;
    let (w, h) = image::image_dimensions(path).map_err(|_| unreadable())?;
    let passthrough = match ext_of(path).as_str() {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    };
    if let Some(mime) = passthrough {
        if w.max(h) <= IMAGE_MAX_EDGE && size <= 3_500_000 {
            let bytes = std::fs::read(path).map_err(|_| unreadable())?;
            return Ok((mime.to_string(), b64.encode(bytes)));
        }
    }
    let img = image::open(path).map_err(|_| unreadable())?;
    let img = if w.max(h) > IMAGE_MAX_EDGE {
        img.resize(IMAGE_MAX_EDGE, IMAGE_MAX_EDGE, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img.to_rgb8())
        .write_to(&mut buf, image::ImageFormat::Jpeg)
        .map_err(|_| unreadable())?;
    Ok(("image/jpeg".to_string(), b64.encode(buf.into_inner())))
}

pub fn load_pdf(path: &Path) -> Result<String, String> {
    let size = std::fs::metadata(path)
        .map_err(|_| "PDF를 읽을 수 없습니다.".to_string())?
        .len();
    if size > MAX_PDF_BYTES {
        return Err("20MB가 넘는 PDF는 건너뜁니다. 나눠서 넣어 주세요.".into());
    }
    let bytes = std::fs::read(path).map_err(|_| "PDF를 읽을 수 없습니다.".to_string())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut v = vec!["img10.png", "img2.png", "IMG1.png"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["IMG1.png", "img2.png", "img10.png"]);
    }

    #[test]
    fn chunks_keep_everything() {
        let line = "가나다라마바사 일정 확인\n";
        let text = line.repeat(20_000);
        let chunks = chunk_text(&text);
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|c| c.chars().count() <= CHUNK_CHARS));
        assert_eq!(chunks.concat(), text);
    }

    #[test]
    fn long_single_line_is_split() {
        let text = "a".repeat(CHUNK_CHARS * 2 + 5);
        let chunks = chunk_text(&text);
        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks.concat(), text);
    }

    #[test]
    fn decodes_cp949_and_utf16() {
        let (cp949, _, _) = encoding_rs::EUC_KR.encode("회의는 내일");
        assert_eq!(decode(&cp949), "회의는 내일");
        let mut utf16 = vec![0xFF, 0xFE];
        for u in "대화".encode_utf16() {
            utf16.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(decode(&utf16), "대화");
    }

    #[test]
    fn docx_xml_to_text() {
        let xml = "<w:p><w:pPr/><w:r><w:t>첫 줄 &amp; 끝</w:t></w:r></w:p><w:p><w:r><w:t>둘째</w:t></w:r></w:p>";
        assert_eq!(strip_xml(xml, "w:p"), "첫 줄 & 끝\n둘째\n");
    }

    #[test]
    fn classify_by_extension() {
        assert!(classify(Path::new("a.PNG")) == Some(Kind::Image));
        assert!(classify(Path::new("회의.m4a")) == Some(Kind::Audio));
        assert!(classify(Path::new("x.exe")).is_none());
    }
}
