# 윈도우 배포: Microsoft Store 등록과 무료 코드 서명

설치 파일을 그대로 올리는 방식(EXE/MSI)은 유료 인증서로 서명해야만 받아 줍니다. MSIX 패키지는 스토어가 대신 서명하므로 인증서도 등록비도 필요 없습니다. 그래서 스토어에는 MSIX로 올리고, GitHub에는 지금처럼 설치 파일을 올립니다.

## 1. 직접 하셔야 하는 것

1. **개발자 계정**: `https://storedeveloper.microsoft.com` → 시작 → **회사 계정**(무료) → 로그인 → 화면 순서대로 진행합니다. 회사의 정식 이름과 주소, 회사 도메인 이메일(Gmail은 안 됩니다), D-U-N-S 번호나 사업자 등록 서류가 필요합니다. 서류로 확인하면 3~5영업일쯤 걸립니다.
   - 서류는 12개월 안에 발급된 것이어야 합니다. 더 오래된 등록 서류는 보조 서류도 함께 냅니다.
   - 계정 이메일은 `support@` 같은 공용 주소가 아니라 본인의 업무용 주소로 합니다.
   - 고객용 연락처로 전화번호, 실제 주소, 이메일을 넣어야 하고, 스토어에 보일 수 있습니다. 보여도 되는 것으로 넣습니다.
   - 개인 계정은 나중에 회사 계정으로 바꿀 수 없으니 처음부터 회사 계정으로 만듭니다. 국가 목록에 한국이 있는지는 확인하지 못했습니다. 없으면 거기서 멈추면 됩니다.
2. **이름 예약**: Partner Center → Apps and games → New product → **MSIX or PWA app** → `Ilgam`. 예약하고 3개월 안에 쓰지 않으면 풀립니다.
3. **값 등록**: Product management → **Product identity**에 나오는 값을 글자 하나 다르지 않게 복사해 저장소 변수로 넣습니다. 비밀값이 아닙니다.

```powershell
gh variable set MSIX_IDENTITY_NAME --repo qlanfr/ilgam --body "Package/Identity/Name 값"
```

```powershell
gh variable set MSIX_PUBLISHER --repo qlanfr/ilgam --body "Package/Identity/Publisher 값 (CN=으로 시작)"
```

```powershell
gh variable set MSIX_PUBLISHER_DISPLAY_NAME --repo qlanfr/ilgam --body "Package/Properties/PublisherDisplayName 값"
```

예약한 이름이 `Ilgam`이 아니면 `MSIX_DISPLAY_NAME`도 넣습니다.

## 2. 패키지 만들기

Actions → **윈도우 스토어(MSIX) 빌드** → Run workflow → 끝나면 Artifacts의 `ilgam-store-msix`를 받아 **압축을 풀고**, 안에 든 `.msix`를 Partner Center의 Packages 화면에 올립니다. 서명하지 않은 파일이 맞습니다.

- 스토어 버전은 앱 버전의 첫 숫자에 1을 더한 값입니다(0.3.1 → 1.3.1.0). 스토어는 0으로 시작하는 버전을 받지 않습니다.
- 받아쓰기 모델이 들어 있어 약 190MB입니다.
- 앱 안의 자동 업데이트는 꺼져 있고, 스토어가 업데이트합니다.
- 워크플로는 시험용으로 서명한 사본을 빌드 서버에 설치해, Claude 앱이 쓰는 실행 별칭으로 연결(MCP) 모드가 도는지 확인합니다. 마이크, 창, 위젯은 확인하지 못하니 올리기 전에 직접 봐야 합니다.

## 3. Partner Center에 넣을 값

| 칸 | 값 |
|---|---|
| 가격 | 무료 |
| 시장(Markets) | **중국(China)만 해제**하고 나머지는 그대로 |
| 카테고리 | Productivity |
| 개인정보 처리방침 | https://formicslab.com/ilgam/privacy.html |
| 웹사이트 | https://github.com/qlanfr/ilgam |
| 지원 연락처 | support@formicslab.com |
| 지원 전화번호와 주소 | Partner Center에 직접 입력(프랑스에 배포하는 회사 계정에 필요). 이 파일에는 적지 않습니다 |
| This product incorporates generative AI features | 선택 |
| 스토어 밖에서 구매 | 선택하지 않음(후원 링크를 넣기 전까지) |
| 연령 등급 | 설문에 직접 답합니다. 앱에는 폭력·도박·광고·사용자끼리의 소통이 없습니다 |
| 스크린샷 | `store/screenshots/en`, `store/screenshots/ko` (2880×1800, 4장씩) |
| 스토어 로고 (1:1) | `store/windows-logo-300.png` (300×300) |

**runFullTrust 사유** (Submission options → Restricted capabilities)

```
Ilgam is a classic Win32 desktop application (a Rust executable that hosts the Microsoft Edge WebView2 control), packaged with MSIX for Store distribution. It is not a UWP app and cannot run in an AppContainer, so it declares runFullTrust to run its packaged desktop executable (ilgam.exe) at medium integrity as the signed-in user. Full trust is used only for ordinary desktop-app behaviour: (1) creating its windows with Win32 and WebView2; (2) reading files and folders that the user picks or drops onto the window; (3) storing the user's own AI-provider API key in Windows Credential Manager; (4) keeping its SQLite database in the app's data folder; (5) letting the user start the same executable through its app execution alias as a local, stdio-only helper (ilgam.exe --mcp) for AI assistant apps installed on the same PC. The app does not request elevation, does not install drivers or services, does not change system settings, and does not download or execute code.
```

**심사 메모** (Notes for certification)

```
- No account or sign-in is needed. The board, calendar, projects, widget and on-device dictation work without any key and without a network connection.
- AI summary and recording transcription are optional and use the user's own API key. To test them, open Settings, paste the key below into the matching field and press Save settings, then open AI summary, paste any chat text and press "Summarize and extract tasks".
  Test API key (provider: ______): ______
- Dictation runs on the device with the bundled Whisper model (models\ggml-small-q5_1.bin). It needs a CPU with AVX2. If an OpenAI or Gemini key is saved and "This computer" is not chosen in Settings, dictation uses that service instead. The first use shows a microphone permission prompt.
- "ilgam.exe --mcp" (app execution alias) runs the same executable as a standard-input/standard-output helper for desktop AI apps. It opens no window and no network port.
- The app declares runFullTrust because it is a packaged Win32 app; see the justification.
```

시험용 키는 한도를 낮게 건 임시 키를 새로 만들어 Partner Center에만 직접 넣고, 심사가 끝나면 폐기합니다. 이 파일에는 적지 않습니다.

**영어 설명**

```
Requires the Microsoft Edge WebView2 Runtime, which is part of Windows 11.
AI summaries use live generative AI through your own API key from Anthropic, OpenAI or Google; the material you choose is sent to that provider. To report AI output that is wrong or inappropriate, write to support@formicslab.com.

Ilgam turns messy input into a schedule you can act on.

Paste a group chat. Drop a meeting recording. Drag in a folder of screenshots, documents and PDFs. Ilgam reads it with the AI service you choose and gives you a short summary and a list of suggested tasks, each with a due date, an assignee and the line it came from. You check them, edit them, and add the ones you want.

WHAT YOU CAN DO
• Summarize chats, meeting notes and recordings into key points, decisions and tasks
• Drop any number of files and folders: text, Word, PowerPoint, Excel, images, PDFs and audio
• Dictate with the microphone. Speech is turned into text on your PC with no API key; if you save an OpenAI or Gemini key, that service transcribes it unless you choose "This computer" in Settings
• Hand notes to the Claude app, which can summarize them and add the tasks
• Manage tasks on a board with To do, In progress and Done
• See due dates on a monthly calendar, and keep work separate by project
• Keep a small widget window on top with what is due today and this week

YOUR DATA STAYS WITH YOU
• No account, no server, no ads, no tracking
• Tasks and summaries are stored only on your PC, and API keys in Windows Credential Manager
• Material is sent to an AI service only when you run an AI feature, directly from your PC with your own key

The board, calendar, projects, widget and on-device dictation work without a key. On-device dictation needs a CPU with AVX2. English, Korean, Japanese and Simplified Chinese. Open source under the MIT license.
```

**한국어 설명**

```
Windows 11에 들어 있는 Microsoft Edge WebView2 런타임이 필요합니다.
AI 정리는 Anthropic, OpenAI, Google 중 직접 고른 회사의 생성형 AI를 본인 API 키로 씁니다. 넣은 자료는 그 회사로 전송됩니다. 잘못되거나 부적절한 AI 결과는 support@formicslab.com으로 알려 주세요.

일감은 정리되지 않은 대화와 자료를 실행할 수 있는 일정으로 바꿔 줍니다.

단체 대화를 붙여넣거나, 회의 녹음 파일을 넣거나, 스크린샷·문서·PDF가 든 폴더를 통째로 끌어다 놓으세요. 직접 고른 AI가 읽고 짧은 요약과 할 일 제안을 만듭니다. 제안마다 마감일, 담당자, 근거가 된 문장이 붙어 있어서 확인하고 고친 뒤 필요한 것만 등록하면 됩니다.

할 수 있는 일
• 메신저 대화, 회의록, 녹음을 주요 논의·결정 사항·할 일로 정리
• 파일과 폴더를 개수 제한 없이 넣기: 텍스트, 워드, 파워포인트, 엑셀, 이미지, PDF, 오디오
• 마이크로 말하면 글로 받아쓰기. API 키 없이 내 PC 안에서 처리합니다. OpenAI나 Gemini 키를 저장하면 설정에서 "이 컴퓨터"를 고르지 않는 한 그 회사가 받아씁니다
• 글을 Claude 앱에 넘겨 요약과 할 일 등록 맡기기
• 할 일 / 진행 중 / 완료 보드로 일감 관리
• 월간 캘린더로 마감 확인, 프로젝트별로 나눠 관리
• 오늘과 이번 주 마감을 보여 주는 작은 위젯 창

데이터는 내 PC에만
• 계정, 서버, 광고, 추적이 없습니다
• 일감과 정리 기록은 내 PC에만, API 키는 Windows 자격 증명 관리자에 저장됩니다
• AI 기능을 실행할 때만, 넣은 자료가 내 키로 AI 회사에 직접 전송됩니다

보드, 캘린더, 프로젝트, 위젯, 내 PC에서 받아쓰기는 키 없이도 쓸 수 있습니다. 내 PC에서 받아쓰려면 AVX2를 지원하는 CPU가 필요합니다. 한국어, 영어, 일본어, 중국어(간체)를 지원하고, MIT 라이선스로 공개된 오픈소스입니다.
```

## 4. 스토어판의 자료가 저장되는 곳

빌드 서버에서 두 판을 차례로 설치해 확인한 결과입니다.

- **설치 파일로 쓰던 PC에 스토어판을 설치**: 쓰던 일감이 그대로 보입니다. 두 판이 같은 폴더(`%APPDATA%\com.formicslab.ilgam`)를 쓰고, 스토어판을 제거해도 자료가 남습니다.
- **스토어판만 쓰는 PC**: 자료가 `%LOCALAPPDATA%\Packages\<패키지 이름>\LocalCache\Roaming\com.formicslab.ilgam`에 생깁니다. 스토어판을 제거하면 윈도우가 이 폴더도 지웁니다. 나중에 설치 파일을 깔면 서로 다른 자료를 보게 되니 두 판을 같이 쓰지 않습니다.

**제출하기 전에**: 회사 사이트의 처리방침이 `docs/privacy.html`과 같은 내용인지 확인합니다. 스토어는 처리방침이 최신이고 저장 방식을 정확히 적었는지 봅니다. 위의 저장 위치와 제거할 때 지워진다는 점이 들어 있어야 합니다.

**스토어에 나온 뒤에**: 설치 파일로 쓰던 사람에게 알립니다: 스토어판으로 옮길 때 설치판을 제거하되 "앱 데이터 삭제"는 고르지 않습니다. Claude 앱의 연결 경로는 스토어판의 설정 화면에 나오는 것으로 바꿉니다.

## 5. GitHub 설치 파일의 무료 서명 (SignPath Foundation)

조건은 대부분 맞습니다(MIT, 공개 저장소, GitHub에서 빌드). 다만 신청서에 **사용 실적(Reputation)** 이 필수 항목이고 거절되면 다시 신청할 수 있는지가 나와 있지 않습니다. 스토어 등록 주소, 별 수, 다운로드 수처럼 확인할 수 있는 링크가 생긴 뒤에 신청하는 것을 권합니다.

신청은 `https://signpath.org/apply`에서 직접 합니다(이름, 회사 이메일, 동의 두 가지가 들어갑니다).

| 칸 | 답변 |
|---|---|
| Project Name | Ilgam |
| Repository URL, Homepage URL | https://github.com/qlanfr/ilgam |
| Download URL | https://github.com/qlanfr/ilgam/releases |
| Privacy Policy URL | https://formicslab.com/ilgam/privacy.html |
| Tagline | A local desktop app that turns chat logs, meeting transcripts and piles of files into a summary and a task board. |
| Category | Productivity |
| Reputation | 확인할 수 있는 링크만: 스토어 등록 주소, 별·다운로드 수, 소개 글 |
| Maintainer Type | For-profit company or corporate-backed project |
| Build System | GitHub Actions |

Description:

```
Ilgam is a desktop app for Windows and macOS that runs on the user's computer. You paste a conversation or drop a folder of screenshots, recordings, PDFs and documents; the AI provider you choose, with your own API key, returns a summary and a list of suggested tasks with due dates and assignees. You review them and add them to a kanban board and calendar. Dictation can run on the computer without a key. Tasks and summaries are stored in a local database; there is no server, account or telemetry. The project is MIT licensed and every release is built from the public repository by GitHub Actions on GitHub-hosted runners.
```

승인되면 README에 "Code signing policy" 절을 넣고(그 전에는 넣지 않습니다), 릴리스마다 SignPath 화면에서 서명 요청을 승인합니다. 서명해도 처음 몇 주는 SmartScreen 경고가 남을 수 있습니다.
