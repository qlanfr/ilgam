# 일감 (Ilgam)

메신저 대화, 회의 녹취록, 쌓인 파일을 요약과 일감 보드로 바꿔 주는 로컬 데스크톱 앱입니다.

대화를 붙여넣거나 캡처·녹음·PDF·문서가 든 폴더를 끌어다 놓으면, 고른 AI가 요약과 일감 제안(마감일·담당자 포함)을 만들어 줍니다. 제안을 확인하고 고친 뒤 칸반 보드와 캘린더에 등록합니다.

English: [README.md](README.md)

## 기능

- **보드와 캘린더.** 할 일 / 진행 중 / 완료 칸, 끌어서 상태 변경, 월간 보기, 검색, 담당자 필터.
- **프로젝트.** 일감·요약·캘린더를 프로젝트별로 봅니다.
- **AI 정리.** 글을 붙여넣거나 파일을 넣으면 요약, 주요 논의, 결정 사항, 일감 제안이 나옵니다. 확인하기 전에는 보드에 아무것도 들어가지 않습니다.
- **파일 개수 제한 없음.** 폴더는 하위 폴더까지 훑습니다. 이미지는 묶음으로 나눠 보내고, 실패한 파일은 목록으로 보여 주며 나머지로 정리합니다.
- **녹음.** OpenAI나 Gemini로 받아쓴 뒤, 고른 AI가 요약합니다.
- **바탕화면 위젯.** 지난 일감, 오늘, 7일 이내 마감을 보여 주는 작은 창입니다.
- **Claude 연결(MCP).** Claude 데스크톱 앱에서 일감을 조회·추가·수정할 수 있습니다.
- **4개 언어.** 한국어, 영어, 일본어, 중국어(간체). AI가 쓰는 요약과 일감도 고른 언어로 나옵니다.

지원 형식: `txt` `md` `csv` `docx` `pptx` `xlsx`, `png` `jpg` `webp` `gif` `bmp`, `pdf`, `mp3` `m4a` `wav` `mp4` 등.

## 설치

[Releases](https://github.com/qlanfr/ilgam/releases)에서 내 운영체제용 설치 파일을 받습니다.

코드 서명을 하지 않은 빌드라 처음 실행할 때 경고가 뜹니다.

- **Windows**: SmartScreen 경고에서 **추가 정보 → 실행**을 누릅니다.
- **macOS**: 앱을 우클릭해 **열기**를 누릅니다. 그래도 막히면 시스템 설정 → 개인정보 보호 및 보안에서 **그래도 열기**를 누릅니다.

## 처음 설정

1. **설정**에서 Claude, OpenAI, Gemini 중 하나의 API 키를 넣습니다. 하나만 있어도 됩니다.
2. 기본으로 쓸 AI를 고릅니다. 녹음 파일을 쓰려면 OpenAI나 Gemini 키가 필요합니다. Claude는 오디오를 받지 않습니다.
3. 기본 모델을 내 계정에서 쓸 수 없으면 설정에서 모델 이름을 바꿉니다.

AI 사용 요금은 각 AI 회사에 직접 냅니다. 이미지 1,000장이면 요청이 100번쯤 나갑니다.

## 내 데이터

- 일감·프로젝트·요약은 내 컴퓨터의 SQLite 파일에 저장됩니다.
  - Windows: `%APPDATA%\com.formicslab.ilgam\ilgam.db`
  - macOS: `~/Library/Application Support/com.formicslab.ilgam/ilgam.db`
- API 키는 데이터베이스가 아니라 운영체제의 보안 저장소(Windows 자격 증명 관리자, macOS 키체인)에 저장됩니다.
- 일감 서버, 계정, 사용 통계 수집이 없습니다.
- AI 정리를 실행하면 넣은 글과 파일이 고른 AI 회사(Anthropic, OpenAI, Google)로 전송됩니다. 그 내용에는 각 회사의 데이터 정책이 적용됩니다. 그 외에는 아무 데도 보내지 않습니다.

## 제한

- PDF는 20MB, 문서는 50MB, 이미지는 80MB까지입니다.
- OpenAI 받아쓰기는 25MB까지입니다. 더 긴 녹음은 Gemini를 쓰세요.
- `xlsx`는 글자 셀만 읽고 숫자 셀은 빠집니다.
- 컴퓨터 간 동기화는 없습니다.

## Claude 데스크톱 앱에 연결

일감은 로컬 MCP 서버로도 동작해서, Claude가 일감을 조회·추가·수정할 수 있습니다. 삭제는 열어 두지 않았습니다.

1. Claude에서 설정 → 개발자 → 설정 편집으로 `claude_desktop_config.json`을 엽니다.
2. `mcpServers` 안에 `ilgam` 항목을 추가합니다. 경로는 내 컴퓨터의 일감 실행 파일 위치로 씁니다.

macOS:

```json
{
  "mcpServers": {
    "ilgam": {
      "command": "/Applications/Ilgam.app/Contents/MacOS/ilgam",
      "args": ["--mcp"]
    }
  }
}
```

Windows (일감이 설치된 폴더를 씁니다. 바로가기 우클릭 → 파일 위치 열기):

```json
{
  "mcpServers": {
    "ilgam": {
      "command": "C:\\path\\to\\ilgam.exe",
      "args": ["--mcp"]
    }
  }
}
```

3. Claude를 완전히 종료했다가 다시 켭니다.

그다음 일반 채팅에서 "일감에서 이번 주 마감인 거 보여줘", "내일 오후 3시 거래처 전화 일감으로 넣어줘"처럼 말하면 됩니다.

### Slack, Discord, Jira 등 다른 도구

일감이 이 서비스들에 직접 연결하지는 않습니다. Claude 앱에 해당 서비스의 커넥터가 붙어 있으면, Claude가 같은 채팅에서 그쪽을 읽고 일감에 써 줍니다. 일감 쪽에서 따로 설정할 것은 없습니다.

- "슬랙 #기획 채널 이번 주 대화에서 할 일 뽑아서 일감에 넣어줘"
- "이번 달 마감인 내 Jira 이슈를 일감 런칭 프로젝트에 넣어줘"
- "일감에서 이번 주 마감인 일감을 Jira 이슈로 만들어줘"

쓸 수 있는 커넥터는 Claude 요금제와 워크스페이스에 따라 다릅니다. 커넥터가 없으면 대화를 내보내거나 복사해서 **AI 정리**에 붙여넣으면 됩니다.

## 소스에서 빌드

[Rust](https://rustup.rs), Node.js, 운영체제별 [Tauri 준비물](https://tauri.app/start/prerequisites/)이 필요합니다.

```sh
cd src-tauri
cargo test --lib
cd ..
npx @tauri-apps/cli@2 build
```

화면(`ui/`)은 빌드 단계가 없는 HTML·CSS·JavaScript이고, Rust 백엔드는 `src-tauri/src/`에 있습니다.

브라우저에서 예시 데이터로 화면만 보려면 `ui/` 폴더를 정적 파일 서버로 열고 `index.html`을 엽니다. 주소 뒤에 `?lang=en`, `?lang=ja`, `?lang=zh`를 붙이면 언어별로 볼 수 있습니다.

### 번역

화면 문구는 모두 [ui/i18n.js](ui/i18n.js)에 있습니다. 한국어 원문이 열쇠이고, 영어·일본어·중국어 번역이 옆에 붙어 있습니다. 번역 수정 제안을 환영합니다.

## 라이선스

[MIT](LICENSE)
