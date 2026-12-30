'use strict';
// 다국어: 한국어 원문을 열쇠로 쓰고, 영어·일본어·중국어(간체) 번역을 옆에 둔다.
// 번역이 없는 문구는 한국어 원문이 그대로 보인다.
// 백엔드(Rust)가 돌려주는 메시지는 한국어가 기준이며, 화면에 보여 줄 때 trMsg()로 옮긴다.
(() => {
  const LANGS = [['ko', '한국어'], ['en', 'English'], ['ja', '日本語'], ['zh', '简体中文']];
  const LOCALE = { ko: 'ko-KR', en: 'en-US', ja: 'ja-JP', zh: 'zh-CN' };
  const IDX = { en: 0, ja: 1, zh: 2 };
  // 영어 복수형: n이 1이면 one, 아니면 many
  const pl = (one, many) => (p) => (Number(p.n) === 1 ? one : many);

  // 한국어에서 열쇠와 보이는 글이 다른 항목
  const KO = { '@brand': '일감', '@projects': '프로젝트' };

  // 열쇠: [영어, 일본어, 중국어]
  const M = {
    // ----- 이 컴퓨터에서 받아쓰기, Claude 앱으로 넘기기 -----
    "이 컴퓨터 (API 키 없이)": ["This computer (no API key)", "このコンピューター（APIキー不要）", "本机（无需 API 密钥）"],
    "글을 일감에 맡겨 두면 Claude 앱이 가져가 요약하고 일감으로 등록합니다. API 키가 필요 없습니다.": ["Leave the text with Ilgam and the Claude app picks it up, summarizes it and adds the tasks. No API key needed.", "テキストを預けておくと、Claude アプリが取り出して要約し、タスクとして登録します。APIキーは不要です。", "把文字交给 Ilgam，Claude 应用会取走并总结，再登记为任务。无需 API 密钥。"],
    "Claude 앱으로 넘기기": ["Hand off to Claude app", "Claude アプリに渡す", "交给 Claude 应用"],
    "이 컴퓨터 안에서 받아 적습니다. 소리가 밖으로 나가지 않습니다.": ["Transcribed on this computer. Audio never leaves it.", "このコンピューター内で文字起こしします。音声は外に出ません。", "在本机上转写，声音不会传到外部。"],
    "마이크 받아쓰기를 쓰려면 받아쓰기 모델이나 API 키가 필요합니다.": ["Dictation needs a transcription model or an API key.", "マイク文字起こしには文字起こしモデルか APIキーが必要です。", "麦克风转写需要转写模型或 API 密钥。"],
    "설정 열기": ["Open settings", "設定を開く", "打开设置"],
    "API 키 없이 쓰는 중입니다. 글을 넘기면 Claude 앱이 요약하고 일감으로 등록합니다. 앱 안에서 바로 정리하거나 파일을 읽히려면 API 키가 필요합니다.": ["You are using Ilgam without an API key. Hand off the text and the Claude app summarizes it and adds the tasks. Summarizing inside this app, or reading files, needs an API key.", "APIキーなしで使用中です。テキストを渡すと Claude アプリが要約してタスクを登録します。このアプリ内で整理したりファイルを読ませたりするには APIキーが必要です。", "当前未使用 API 密钥。交出文字后，Claude 应用会总结并登记任务。若要在本应用内直接整理或读取文件，需要 API 密钥。"],
    "일감에 넘긴 글을 정리하고 할 일을 등록해줘": ["Summarize the notes I handed off in Ilgam and add the tasks", "Ilgam に渡したテキストを整理してタスクを登録して", "整理我交给 Ilgam 的文字并登记任务"],
    "Claude 앱에 넘긴 글 {n}개": [pl('{n} note handed off to the Claude app', '{n} notes handed off to the Claude app'), "Claude アプリに渡したテキスト {n}件", "已交给 Claude 应用的文字 {n} 条"],
    "요청 문장을 복사했습니다. Claude 앱에 붙여넣으세요.": ["Request copied. Paste it into the Claude app.", "依頼文をコピーしました。Claude アプリに貼り付けてください。", "已复制请求语句，请粘贴到 Claude 应用。"],
    "요청 문장 복사": ["Copy the request", "依頼文をコピー", "复制请求语句"],
    "Claude 앱에서 \"{q}\"라고 하면 가져가서 정리하고, 요약은 정리 기록에 저장합니다.": ["Say \"{q}\" in the Claude app. It picks these up, summarizes them and saves the summary in History.", "Claude アプリで「{q}」と伝えると、取り出して整理し、要約を整理履歴に保存します。", "在 Claude 应用中说“{q}”，它就会取走并整理，摘要会保存到整理记录中。"],
    "정리가 끝나도 원문은 여기에서 지울 때까지 이 컴퓨터에 남습니다.": ["The original text stays on this computer until you delete it here, even after it is summarized.", "整理が終わっても、ここで削除するまで原文はこのコンピューターに残ります。", "整理完成后，原文仍会保留在本机，直到您在这里删除。"],
    "Claude 앱에 넘긴 글": ["Notes handed off to the Claude app", "Claude アプリに渡したテキスト", "已交给 Claude 应用的文字"],
    "정리됨": ["Summarized", "整理済み", "已整理"],
    "다시 가져오기": ["Bring back", "入力欄に戻す", "取回"],
    "처음이라면 먼저 설정의 \"Claude 앱에 연결\"을 해 주세요. 연결해야 Claude 앱이 이 글을 볼 수 있습니다.": ["First time? Set up \"Connect to the Claude app\" in Settings first. Claude can only see these notes once it is connected.", "初めての場合は、先に設定の「Claude アプリに接続」を行ってください。接続すると Claude アプリがこのテキストを読めるようになります。", "如果是第一次使用，请先在设置中完成“连接 Claude 应用”。连接后 Claude 应用才能看到这些文字。"],
    "정리가 끝난 글 모두 보기 ({n}개)": ["Show all summarized notes ({n})", "整理済みのテキストをすべて表示（{n}件）", "显示全部已整理的文字（{n} 条）"],
    "넘기는 중…": ["Handing off…", "渡しています…", "正在交出…"],
    "넘긴 글을 찾지 못했습니다.": ["Could not find that note.", "渡したテキストが見つかりませんでした。", "找不到该文字。"],
    "파일은 API 키가 있어야 읽을 수 있습니다. 설정에서 키를 입력해 주세요.": ["Reading files needs an API key. Enter one in Settings.", "ファイルの読み込みには APIキーが必要です。設定でキーを入力してください。", "读取文件需要 API 密钥，请在设置中输入密钥。"],
    "{n}자": ["{n} characters", "{n}文字", "{n} 字"],
    "Claude 앱으로 넘겼습니다. Claude에서 정리를 요청하세요.": ["Handed off. Ask Claude to summarize it.", "Claude アプリに渡しました。Claude で整理を依頼してください。", "已交给 Claude 应用，请在 Claude 中请求整理。"],
    "이 컴퓨터에서 받아쓰기": ["Transcribe on this computer", "このコンピューターで文字起こし", "在本机转写"],
    "마이크 받아쓰기를 API 키 없이 이 컴퓨터 안에서 처리합니다. 소리는 밖으로 나가지 않습니다. 모델을 처음 한 번 내려받아야 하고, 화자 구분은 되지 않습니다.": ["Runs dictation on this computer with no API key. Audio never leaves it. The model is downloaded once, and speakers are not labeled.", "マイク文字起こしを APIキーなしでこのコンピューター内で処理します。音声は外に出ません。最初に一度モデルをダウンロードする必要があり、話者の区別はできません。", "无需 API 密钥，在本机完成麦克风转写，声音不会传到外部。首次需要下载模型，且不区分说话人。"],
    "마이크 받아쓰기를 API 키 없이 이 컴퓨터 안에서 처리합니다. 소리는 밖으로 나가지 않습니다. 화자 구분은 되지 않습니다.": ["Runs dictation on this computer with no API key. Audio never leaves it. Speakers are not labeled.", "マイク文字起こしを APIキーなしでこのコンピューター内で行います。音声は外に出ません。話者の区別はできません。", "无需 API 密钥，在本机上完成麦克风转写，声音不会传到外部。不区分说话人。"],
    "받아쓰기 모델": ["Transcription model", "文字起こしモデル", "转写模型"],
    "받아쓰기 모델을 받았습니다.": ["Transcription model downloaded.", "文字起こしモデルをダウンロードしました。", "已下载转写模型。"],
    "모델 받는 중": ["Downloading model", "モデルをダウンロード中", "正在下载模型"],
    "받는 중 {p}% · {a} / {b}MB": ["Downloading {p}% · {a} / {b} MB", "ダウンロード中 {p}% · {a} / {b}MB", "下载中 {p}% · {a} / {b}MB"],
    "다른 모델을 받는 중입니다.": ["Another model is downloading.", "別のモデルをダウンロード中です。", "正在下载另一个模型。"],
    "받아 둠": ["Downloaded", "ダウンロード済み", "已下载"],
    "모델 지우기": ["Delete model", "モデルを削除", "删除模型"],
    "아직 받지 않음": ["Not downloaded", "未ダウンロード", "尚未下载"],
    "모델 받기": ["Download model", "モデルをダウンロード", "下载模型"],
    "기본 · 약 190MB": ["Standard · about 190 MB", "標準 · 約190MB", "标准 · 约 190MB"],
    "고품질 · 약 570MB (느린 PC에서는 글이 늦게 올라옵니다)": ["High quality · about 570 MB (text arrives later on slower computers)", "高品質 · 約570MB（遅い PC では表示が遅れます）", "高质量 · 约 570MB（较慢的电脑上文字会延迟）"],
    "받아쓰기를 쓰려면 설정에서 이 컴퓨터용 받아쓰기 모델을 받거나 OpenAI 또는 Gemini 키를 입력해 주세요.": ["To use dictation, download the on-device transcription model in Settings or enter an OpenAI or Gemini key.", "文字起こしを使うには、設定でこのコンピューター用のモデルをダウンロードするか、OpenAI または Gemini のキーを入力してください。", "要使用转写，请在设置中下载本机转写模型，或输入 OpenAI 或 Gemini 密钥。"],
    "받아쓰기 설정 값이 올바르지 않습니다.": ["The transcription setting is not valid.", "文字起こしの設定値が正しくありません。", "转写设置值无效。"],
    "이 컴퓨터에서 받아쓰지 못했습니다.": ["Could not transcribe on this computer.", "このコンピューターで文字起こしできませんでした。", "无法在本机转写。"],
    "받아쓰기 모델을 불러오지 못했습니다. 설정에서 모델을 지우고 다시 받아 주세요.": ["Could not load the transcription model. Delete it in Settings and download it again.", "文字起こしモデルを読み込めませんでした。設定でモデルを削除して、もう一度ダウンロードしてください。", "无法加载转写模型。请在设置中删除模型后重新下载。"],
    "모델을 내려받지 못했습니다. 인터넷 연결을 확인하고 다시 시도해 주세요.": ["Could not download the model. Check your internet connection and try again.", "モデルをダウンロードできませんでした。インターネット接続を確認して、もう一度お試しください。", "无法下载模型。请检查网络连接后重试。"],
    "모델을 내려받지 못했습니다.": ["Could not download the model.", "モデルをダウンロードできませんでした。", "无法下载模型。"],
    "모델 파일을 저장하지 못했습니다. 디스크 공간을 확인해 주세요.": ["Could not save the model file. Check your disk space.", "モデルファイルを保存できませんでした。ディスクの空き容量を確認してください。", "无法保存模型文件。请检查磁盘空间。"],
    "모델 받기를 취소했습니다.": ["Model download cancelled.", "モデルのダウンロードをキャンセルしました。", "已取消下载模型。"],
    "내려받은 모델 파일이 올바르지 않습니다. 다시 시도해 주세요.": ["The downloaded model file is not valid. Please try again.", "ダウンロードしたモデルファイルが正しくありません。もう一度お試しください。", "下载的模型文件无效，请重试。"],
    "이미 모델을 받는 중입니다.": ["A model is already downloading.", "すでにモデルをダウンロード中です。", "已有模型正在下载。"],
    "모델 파일을 지우지 못했습니다. 받아쓰기를 멈춘 뒤 다시 시도해 주세요.": ["Could not delete the model file. Stop dictation and try again.", "モデルファイルを削除できませんでした。文字起こしを止めてから、もう一度お試しください。", "无法删除模型文件。请停止转写后重试。"],
    "자료 종류 값이 올바르지 않습니다.": ["The source type is not valid.", "資料の種類が正しくありません。", "资料类型无效。"],
    "넘길 글이 없습니다.": ["There is no text to hand off.", "渡すテキストがありません。", "没有可交出的文字。"],
    "글이 너무 깁니다. 나눠서 넘겨 주세요.": ["The text is too long. Hand it off in parts.", "テキストが長すぎます。分けて渡してください。", "文字过长，请分段交出。"],
    "앱에 포함됨": ["Included with the app", "アプリに同梱", "应用内置"],
    "처음 누르면 받아쓰기 모델(약 {mb}MB)을 한 번 받습니다.": ["The first time, the transcription model (about {mb} MB) is downloaded once.", "初回のみ、文字起こしモデル（約{mb}MB）をダウンロードします。", "首次使用时会下载一次转写模型（约 {mb}MB）。"],
    "받아쓰기 모델(약 {mb}MB)을 받을까요? 받은 뒤에는 이 컴퓨터 안에서 받아 적고, 소리가 밖으로 나가지 않습니다.": ["Download the transcription model (about {mb} MB)? After that, dictation runs on this computer and the audio never leaves it.", "文字起こしモデル（約{mb}MB）をダウンロードしますか？ダウンロード後はこのコンピューター内で文字起こしし、音声は外に出ません。", "要下载转写模型（约 {mb}MB）吗？下载后将在本机转写，声音不会传到外部。"],
    "이 컴퓨터용 받아쓰기 모델이 없습니다. 모델을 받은 뒤 다시 시도해 주세요.": ["The transcription model for this computer is missing. Download it and try again.", "このコンピューター用の文字起こしモデルがありません。モデルをダウンロードしてから、もう一度お試しください。", "本机没有转写模型。请下载模型后重试。"],
    "이 컴퓨터에서 받아쓰도록 설정되어 있어 녹음을 보내지 않았습니다.": ["Dictation is set to this computer, so the recording was not sent.", "このコンピューターで文字起こしする設定のため、録音は送信しませんでした。", "已设置为在本机转写，因此没有发送录音。"],
    "이 컴퓨터의 CPU에는 받아쓰기에 필요한 기능(AVX2)이 없어 이 컴퓨터에서 받아쓸 수 없습니다. 설정에서 OpenAI나 Gemini를 고르고 키를 넣으면 받아쓸 수 있습니다.": ["This computer's CPU lacks a feature that on-device dictation needs (AVX2). To dictate, choose OpenAI or Gemini in Settings and enter a key.", "このコンピューターの CPU には文字起こしに必要な機能（AVX2）がないため、このコンピューターでは文字起こしできません。設定で OpenAI か Gemini を選んでキーを入力すると使えます。", "本机的 CPU 缺少转写所需的功能（AVX2），无法在本机转写。在设置中选择 OpenAI 或 Gemini 并输入密钥后即可使用。"],
    "이 컴퓨터에서 받아쓰려면 macOS 13.3 이상이 필요합니다. 설정에서 OpenAI나 Gemini를 고르고 키를 넣으면 지금도 받아쓸 수 있습니다.": ["On-device dictation needs macOS 13.3 or later. To dictate now, choose OpenAI or Gemini in Settings and enter a key.", "このコンピューターで文字起こしするには macOS 13.3 以降が必要です。設定で OpenAI か Gemini を選んでキーを入力すると、今すぐ使えます。", "在本机转写需要 macOS 13.3 或更高版本。在设置中选择 OpenAI 或 Gemini 并输入密钥后，现在即可使用。"],
    "말하는 언어": ["Spoken language", "話す言語", "说话的语言"],
    "화면 언어와 같게": ["Same as the app language", "画面の言語と同じ", "与界面语言相同"],
    "자동 감지 (받아쓰는 시간이 두 배쯤)": ["Detect automatically (takes about twice as long)", "自動検出（文字起こしに約2倍の時間がかかります）", "自动检测（转写时间约为两倍）"],
    "받고 시작하기": ["Download and start", "ダウンロードして開始", "下载并开始"],
    // ----- Claude 앱에 연결 -----
    "Claude 데스크톱 앱 설정 파일({path})의 mcpServers에 아래 ilgam 항목을 추가해줘. 기존 내용은 그대로 두고, 고치기 전에 백업 파일을 만들어줘. 끝나면 Claude 앱을 완전히 종료했다가 다시 켜야 한다고 알려줘.": ["Add the ilgam entry below to mcpServers in the Claude desktop app config file ({path}). Keep everything already there, and make a backup file before you edit. When done, tell me to fully quit the Claude app and open it again.", "Claude デスクトップアプリの設定ファイル（{path}）の mcpServers に、下の ilgam の項目を追加して。既存の内容はそのまま残し、編集前にバックアップファイルを作って。終わったら、Claude アプリを完全に終了して再起動する必要があると教えて。", "请把下面的 ilgam 项添加到 Claude 桌面应用配置文件（{path}）的 mcpServers 中。保留已有内容，修改前先做备份。完成后提醒我需要完全退出 Claude 应用再重新打开。"],
    "복사했습니다.": ["Copied.", "コピーしました。", "已复制。"],
    "복사하지 못했습니다. 아래 내용을 직접 선택해 복사해 주세요.": ["Could not copy. Select the text below and copy it yourself.", "コピーできませんでした。下の内容を選択してコピーしてください。", "无法复制。请手动选中下面的内容复制。"],
    "Claude 앱에 연결": ["Connect to the Claude app", "Claude アプリに接続", "连接 Claude 应用"],
    "앱을 응용 프로그램 폴더로 옮긴 뒤 다시 열어 주세요. 지금은 임시 위치에서 실행 중이라, 이대로 연결하면 나중에 끊어집니다.": ["Move the app to the Applications folder and open it again. It is running from a temporary location, so a connection made now would stop working later.", "アプリを「アプリケーション」フォルダーに移してから、もう一度開いてください。今は一時的な場所で動いているため、このまま接続すると後で切れます。", "请将应用移到“应用程序”文件夹后重新打开。现在它在临时位置运行，此时建立的连接以后会失效。"],
    "연결하면 Claude 앱 채팅에서 일감을 조회·추가하고, 넘긴 글을 정리하게 할 수 있습니다. Claude 구독만 있으면 되고 API 키는 필요 없습니다.": ["Once connected, you can ask the Claude app to look up and add tasks and to summarize the notes you handed off. A Claude subscription is enough; no API key is needed.", "接続すると、Claude アプリのチャットからタスクの確認・追加や、渡したテキストの整理を頼めます。Claude のサブスクリプションだけで使え、APIキーは不要です。", "连接后，可以在 Claude 应用的对话中查询、添加任务，并整理交出的文字。只需 Claude 订阅，无需 API 密钥。"],
    "Claude 데스크톱 앱 → 설정 → 개발자 → 구성 편집을 눌러 설정 파일을 엽니다.": ["In the Claude desktop app, go to Settings → Developer → Edit Config to open the config file.", "Claude デスクトップアプリ → 設定 → 開発者 → 設定を編集 で設定ファイルを開きます。", "在 Claude 桌面应用中依次点击 设置 → 开发者 → 编辑配置，打开配置文件。"],
    "아래 내용을 붙여넣습니다. 이미 다른 연결이 있으면 mcpServers 안에 ilgam 부분만 추가합니다.": ["Paste the text below. If other servers are already there, add only the ilgam part inside mcpServers.", "下の内容を貼り付けます。すでに他の接続がある場合は、mcpServers の中に ilgam の部分だけを追加します。", "粘贴下面的内容。如果已有其他连接，只需在 mcpServers 中添加 ilgam 部分。"],
    "Claude 앱을 완전히 종료했다가 다시 켭니다.": ["Fully quit the Claude app and open it again.", "Claude アプリを完全に終了して、もう一度起動します。", "完全退出 Claude 应用后重新打开。"],
    "연결 설정": ["Connection config", "接続設定", "连接配置"],
    "설정 내용 복사": ["Copy config", "設定内容をコピー", "复制配置"],
    "Claude Code 명령 복사": ["Copy Claude Code command", "Claude Code コマンドをコピー", "复制 Claude Code 命令"],
    "설정 요청 프롬프트 복사": ["Copy setup prompt", "設定依頼プロンプトをコピー", "复制设置请求提示词"],
    "사용 예시 프롬프트 복사": ["Copy example prompt", "使用例プロンプトをコピー", "复制使用示例提示词"],
    "설정 요청 프롬프트는 파일을 고칠 수 있는 Claude(Claude Code, Cowork)에 붙여넣으면 대신 설정해 줍니다. 일반 채팅은 설정 파일을 고칠 수 없습니다.": ["Paste the setup prompt into a Claude that can edit files (Claude Code, Cowork) and it does the setup for you. Regular chat cannot edit the config file.", "設定依頼プロンプトは、ファイルを編集できる Claude（Claude Code、Cowork）に貼り付けると代わりに設定してくれます。通常のチャットでは設定ファイルを編集できません。", "把设置请求提示词粘贴到可以修改文件的 Claude（Claude Code、Cowork）中，它会替你完成设置。普通对话无法修改配置文件。"],
    // ----- 공통 -----
    '@brand': ['Ilgam', 'Ilgam', 'Ilgam'],
    '@projects': ['Projects', 'プロジェクト', '项目'],
    '일감 · AI 일정 관리': ['Ilgam · AI schedule manager', 'Ilgam · AI スケジュール管理', 'Ilgam · AI 日程管理'],
    '화면': ['Views', '画面', '页面'],
    '새 프로젝트 만들기': ['Create a new project', '新しいプロジェクトを作成', '创建新项目'],
    '여기에 놓으면 AI 정리에 추가됩니다': ['Drop here to add to AI summary', 'ここにドロップすると AI整理に追加されます', '拖放到此处即可添加到 AI 整理'],
    '할 일': ['To do', '未着手', '待办'],
    '진행 중': ['In progress', '進行中', '进行中'],
    '완료': ['Done', '完了', '已完成'],
    '높음': ['High', '高', '高'],
    '보통': ['Medium', '中', '中'],
    '낮음': ['Low', '低', '低'],
    '자동 판단': ['Auto-detect', '自動判定', '自动判断'],
    '메신저 대화': ['Chat messages', 'チャット', '聊天记录'],
    '회의 녹취록': ['Meeting transcript', '会議の文字起こし', '会议记录'],
    '보드': ['Board', 'ボード', '看板'],
    '캘린더': ['Calendar', 'カレンダー', '日历'],
    'AI 정리': ['AI summary', 'AI整理', 'AI 整理'],
    '정리 기록': ['History', '整理履歴', '整理记录'],
    '설정': ['Settings', '設定', '设置'],
    '요청을 처리하지 못했습니다.': ["Couldn't complete the request.", 'リクエストを処理できませんでした。', '无法处理请求。'],
    '미분류': ['No project', '未分類', '未分类'],
    '전체 프로젝트': ['All projects', 'すべてのプロジェクト', '全部项目'],
    '전체': ['All', 'すべて', '全部'],
    '오늘': ['Today', '今日', '今天'],
    'D-{d}': [(p) => (Number(p.d) === 1 ? 'Tomorrow' : '{d} days left'), (p) => (Number(p.d) === 1 ? '明日' : 'あと{d}日'), (p) => (Number(p.d) === 1 ? '明天' : '还剩 {d} 天')],
    '{d}일 지남': [(p) => (Number(p.d) === 1 ? '{d} day overdue' : '{d} days overdue'), '{d}日超過', '已逾期 {d} 天'],
    '끝나지 않은 일감': ['Open tasks', '未完了のタスク', '未完成的任务'],

    // ----- 보드 -----
    '{title}, {status}. 열어서 수정': ['{title}, {status}. Open to edit', '{title}、{status}。開いて編集', '{title}，{status}。打开编辑'],
    '우선순위 {p}': ['{p} priority', '優先度 {p}', '优先级 {p}'],
    '일감 없음': ['No tasks', 'タスクなし', '暂无任务'],
    '새 일감': ['New task', '新しいタスク', '新建任务'],
    '아직 일감이 없습니다. 직접 만들거나, 메신저 대화·녹취록을 넣어 한 번에 뽑아 보세요.': [
      'No tasks yet. Create one yourself, or drop in chat messages or a meeting transcript and pull them out in one go.',
      'まだタスクがありません。自分で作成するか、チャットや会議の文字起こしを入れてまとめて抽出しましょう。',
      '还没有任务。可以手动创建，也可以放入聊天记录或会议记录，一次性提取。'],
    'AI 정리로 가기': ['Go to AI summary', 'AI整理へ', '前往 AI 整理'],
    '일감 검색': ['Search tasks', 'タスクを検索', '搜索任务'],
    '담당자 전체': ['All assignees', '担当者すべて', '全部负责人'],
    '담당자': ['Assignee', '担当者', '负责人'],

    // ----- 캘린더 -----
    '{date}에 일감 추가': ['Add a task on {date}', '{date}にタスクを追加', '在 {date} 添加任务'],
    '+{n}개 더': ['+{n} more', '他 {n} 件', '还有 {n} 项'],
    '이전 달': ['Previous month', '前の月', '上个月'],
    '다음 달': ['Next month', '次の月', '下个月'],
    '마감일이 없는 일감 {n}개는 보드에서 볼 수 있습니다.': [
      pl('{n} task without a due date is on the board.', '{n} tasks without a due date are on the board.'),
      '期限のないタスク {n} 件はボードで確認できます。', '{n} 个没有截止日期的任务可在看板中查看。'],

    // ----- 일감·프로젝트 대화상자 -----
    '예: 견적서 보내기': ['e.g. Send the quote', '例: 見積書を送る', '例如：发送报价单'],
    '저장': ['Save', '保存', '保存'],
    '일감 만들기': ['Create task', 'タスクを作成', '创建任务'],
    '일감 수정': ['Edit task', 'タスクを編集', '编辑任务'],
    '제목': ['Title', 'タイトル', '标题'],
    '설명': ['Description', '説明', '说明'],
    '프로젝트': ['Project', 'プロジェクト', '项目'],
    '상태': ['Status', 'ステータス', '状态'],
    '우선순위': ['Priority', '優先度', '优先级'],
    '시작일': ['Start date', '開始日', '开始日期'],
    '마감일': ['Due date', '期限', '截止日期'],
    '마감 시간': ['Due time', '期限の時刻', '截止时间'],
    '삭제': ['Delete', '削除', '删除'],
    '정말 삭제': ['Confirm delete', '本当に削除', '确认删除'],
    '일감을 삭제했습니다.': ['Task deleted.', 'タスクを削除しました。', '已删除任务。'],
    '취소': ['Cancel', 'キャンセル', '取消'],
    '저장했습니다.': ['Saved.', '保存しました。', '已保存。'],
    '일감을 만들었습니다.': ['Task created.', 'タスクを作成しました。', '已创建任务。'],
    '예: 신제품 런칭': ['e.g. Product launch', '例: 新製品ローンチ', '例如：新品发布'],
    '이름 저장': ['Save name', '名前を保存', '保存名称'],
    '프로젝트 만들기': ['Create project', 'プロジェクトを作成', '创建项目'],
    '프로젝트 이름 바꾸기': ['Rename project', 'プロジェクト名を変更', '重命名项目'],
    '새 프로젝트': ['New project', '新しいプロジェクト', '新建项目'],
    '프로젝트 이름': ['Project name', 'プロジェクト名', '项目名称'],
    '프로젝트 삭제': ['Delete project', 'プロジェクトを削除', '删除项目'],
    '삭제 확인 · 일감은 미분류로 남습니다': ['Confirm · tasks stay with no project', '削除を確認 · タスクは未分類で残ります', '确认删除 · 任务将保留为未分类'],
    '프로젝트를 삭제했습니다.': ['Project deleted.', 'プロジェクトを削除しました。', '已删除项目。'],

    // ----- AI 정리 -----
    '파일 선택은 설치된 앱에서만 됩니다.': ['Picking files only works in the installed app.', 'ファイルの選択はインストールしたアプリでのみ使えます。', '只能在已安装的应用中选择文件。'],
    '준비 중': ['Getting ready', '準備中', '准备中'],
    'AI를 쓰려면 Claude, OpenAI, Gemini 중 하나의 API 키가 필요합니다.': [
      'To use AI you need an API key for Claude, OpenAI or Gemini.',
      'AI を使うには、Claude・OpenAI・Gemini のいずれかの API キーが必要です。',
      '使用 AI 需要 Claude、OpenAI 或 Gemini 其中之一的 API 密钥。'],
    '설정에서 키 입력': ['Add a key in Settings', '設定でキーを入力', '在设置中输入密钥'],
    '요약하고 일감 뽑기': ['Summarize and extract tasks', '要約してタスクを抽出', '总结并提取任务'],
    '메신저 내보내기 파일, 캡처 이미지, 녹음, PDF, 문서를 개수 제한 없이 넣을 수 있습니다. 폴더째 넣어도 됩니다.': [
      'Add chat exports, screenshots, recordings, PDFs and documents, with no limit on the number of files. Whole folders work too.',
      'チャットのエクスポート、スクリーンショット、録音、PDF、文書を件数の制限なく追加できます。フォルダごとでも大丈夫です。',
      '可以放入聊天导出文件、截图、录音、PDF 和文档，数量不限，也可以直接放入整个文件夹。'],
    '파일을 세는 중…': ['Counting files…', 'ファイルを数えています…', '正在统计文件…'],
    '파일 {n}개': [pl('{n} file', '{n} files'), 'ファイル {n} 件', '{n} 个文件'],
    '문서 {n}': [pl('{n} document', '{n} documents'), '文書 {n}', '文档 {n}'],
    '이미지 {n}': [pl('{n} image', '{n} images'), '画像 {n}', '图片 {n}'],
    'PDF {n}': [pl('{n} PDF', '{n} PDFs'), 'PDF {n}', 'PDF {n}'],
    '녹음 {n}': [pl('{n} recording', '{n} recordings'), '録音 {n}', '录音 {n}'],
    '지원하지 않는 형식 {n}개 제외': ['{n} unsupported skipped', '非対応の形式 {n} 件を除外', '已排除 {n} 个不支持的格式'],
    '자료 종류': ['Source type', '資料の種類', '资料类型'],
    '붙여넣기와 파일을 함께 넣어도 됩니다': ['You can paste text and add files together', '貼り付けとファイルは併用できます', '可以同时粘贴文字和添加文件'],
    '붙여넣을 내용': ['Text to paste', '貼り付ける内容', '要粘贴的内容'],
    '메신저 대화나 회의 녹취록을 그대로 붙여넣으세요.': [
      'Paste chat messages or a meeting transcript as they are.',
      'チャットや会議の文字起こしをそのまま貼り付けてください。',
      '直接粘贴聊天记录或会议记录即可。'],
    '파일·폴더를 창에 끌어다 놓기': ['Drag files or folders onto the window', 'ファイルやフォルダをウィンドウにドラッグ', '将文件或文件夹拖到窗口中'],
    '녹음 파일 받아쓰기는 OpenAI 또는 Gemini 키가 있어야 합니다.': [
      'Transcribing recordings needs an OpenAI or Gemini key.',
      '録音の文字起こしには OpenAI または Gemini のキーが必要です。',
      '录音转写需要 OpenAI 或 Gemini 密钥。'],
    '파일 선택': ['Choose files', 'ファイルを選択', '选择文件'],
    '폴더 선택': ['Choose folder', 'フォルダを選択', '选择文件夹'],
    '비우기': ['Clear', 'クリア', '清空'],
    '등록할 프로젝트': ['Add to project', '登録先プロジェクト', '添加到项目'],
    '사용할 AI': ['AI to use', '使用する AI', '使用的 AI'],
    '1/3 · 파일 읽기': ['1/3 · Reading files', '1/3 · ファイル読み込み', '1/3 · 读取文件'],
    '2/3 · AI 분석': ['2/3 · AI analysis', '2/3 · AI 分析', '2/3 · AI 分析'],
    '3/3 · 요약 통합': ['3/3 · Merging summaries', '3/3 · 要約の統合', '3/3 · 合并摘要'],
    '정리하는 중': ['Working on it', '整理中', '正在整理'],
    '진행률': ['Progress', '進捗', '进度'],
    '파일이 많으면 시간이 걸립니다. 다른 화면을 봐도 계속 진행됩니다.': [
      'Large batches take a while. It keeps going if you switch to another screen.',
      'ファイルが多いと時間がかかります。他の画面に移っても処理は続きます。',
      '文件较多时需要一些时间。切换到其他页面也会继续处理。'],
    '분석 취소': ['Cancel analysis', '分析をキャンセル', '取消分析'],
    '주요 논의': ['Key points', '主な議論', '主要讨论'],
    '결정 사항': ['Decisions', '決定事項', '决定事项'],
    '읽지 못한 항목 {n}개 — 나머지로 정리했습니다': [
      pl("{n} item couldn't be read — summarized the rest", "{n} items couldn't be read — summarized the rest"),
      '読み込めなかった項目 {n} 件 — 残りで整理しました', '有 {n} 项无法读取 — 已根据其余内容整理'],
    '읽지 못한 항목 {n}개': [pl("{n} item couldn't be read", "{n} items couldn't be read"), '読み込めなかった項目 {n} 件', '{n} 项无法读取'],
    '선택한 {n}개 일감 등록': [pl('Add {n} selected task', 'Add {n} selected tasks'), '選択した {n} 件のタスクを登録', '添加所选的 {n} 个任务'],
    '근거: {e}': ['Source: {e}', '根拠: {e}', '依据：{e}'],
    '일감 {n}개를 등록했습니다.': [pl('Added {n} task.', 'Added {n} tasks.'), 'タスク {n} 件を登録しました。', '已添加 {n} 个任务。'],
    '{title} 등록': ['Add {title}', '{title} を登録', '添加 {title}'],
    '일감 제목': ['Task title', 'タスクのタイトル', '任务标题'],
    'AI 정리 결과 확인': ['Review AI summary', 'AI整理の結果を確認', '确认 AI 整理结果'],
    '{ai}가 작성': ['Written by {ai}', '{ai} が作成', '由 {ai} 生成'],
    '일감 제안 {n}개': [pl('{n} suggested task', '{n} suggested tasks'), 'タスク候補 {n} 件', '{n} 个任务建议'],
    '{project}에 등록 · 고쳐서 등록할 수 있습니다': ['Goes to {project} · edit before adding', '{project} に登録 · 修正してから登録できます', '添加到 {project} · 可修改后再添加'],
    '이 자료에서는 해야 할 일을 찾지 못했습니다. 요약은 정리 기록에 저장됐습니다.': [
      'No tasks were found in this material. The summary is saved in History.',
      'この資料からはタスクが見つかりませんでした。要約は整理履歴に保存されています。',
      '这份资料中没有找到待办事项。摘要已保存到整理记录。'],
    '등록하지 않고 닫기': ['Close without adding', '登録せずに閉じる', '不添加并关闭'],
    '닫기': ['Close', '閉じる', '关闭'],
    '정리가 끝났습니다. 일감 제안을 확인해 주세요.': ['Done. Review the suggested tasks.', '整理が終わりました。タスク候補を確認してください。', '整理完成。请确认任务建议。'],
    '정리가 끝났습니다. AI 정리에서 일감 제안을 확인해 주세요.': ['Done. Check the suggested tasks in AI summary.', '整理が完了しました。AI整理でタスクの提案を確認してください。', '整理完成，请在 AI 整理中查看任务建议。'],
    '확인할 일감 제안': ['Suggested tasks to review', '確認するタスクの提案', '待确认的任务建议'],
    '붙여넣은 내용': ['Pasted text', '貼り付けた内容', '粘贴的内容'],
    '진행 중인 정리를 마친 뒤에 파일을 넣어 주세요.': ['Finish the current summary before adding files.', '進行中の整理が終わってからファイルを追加してください。', '请在当前整理完成后再添加文件。'],

    // ----- 마이크 받아쓰기 -----
    '마이크로 받아쓰기': ['Dictate with microphone', 'マイクで文字起こし', '用麦克风转写'],
    '받아쓰기 멈추기': ['Stop dictation', '文字起こしを停止', '停止转写'],
    '녹음 중': ['Recording', '録音中', '正在录音'],
    '받아 적지 못한 말이 있습니다({n}번, 한 번에 10초쯤). {why}': [pl("Some speech could not be transcribed ({n} part, about 10 seconds). {why}", "Some speech could not be transcribed ({n} parts, about 10 seconds each). {why}"), '文字起こしできなかった部分があります（{n}回、1回あたり約10秒）。{why}', '有部分讲话未能转写（{n} 段，每段约 10 秒）。{why}'],
    '말한 내용이 10초쯤 뒤에 위 칸에 올라옵니다.': ['What you say shows up in the box above about 10 seconds later.', '話した内容は約10秒後に上の欄に表示されます。', '说话内容约 10 秒后会出现在上方的输入框中。'],
    "말한 내용을 {ai}에 보내 글로 받아 적습니다.": ["What you say is sent to {ai} to be written down.", "話した内容を {ai} に送って文字起こしします。", "会把您说的内容发送到 {ai} 进行转写。"],
    "마이크 켜는 중…": ["Turning on the microphone…", "マイクをオンにしています…", "正在打开麦克风…"],
    "남은 말을 받아 적는 중…": ["Writing down the last words…", "残りの音声を文字起こし中…", "正在转写剩余内容…"],
    "마이크 연결이 끊겨 받아쓰기를 멈췄습니다.": ["The microphone was disconnected, so dictation stopped.", "マイクの接続が切れたため、文字起こしを停止しました。", "麦克风连接已断开，转写已停止。"],
    '마이크 받아쓰기는 OpenAI 또는 Gemini 키가 있어야 합니다.': ['Microphone dictation needs an OpenAI or Gemini key.', 'マイクの文字起こしには OpenAI または Gemini のキーが必要です。', '麦克风转写需要 OpenAI 或 Gemini 密钥。'],
    '이 환경에서는 마이크 녹음을 쓸 수 없습니다.': ["Microphone recording isn't available here.", 'この環境ではマイク録音を使えません。', '当前环境无法使用麦克风录音。'],
    '마이크를 쓸 수 없습니다. 마이크 연결과 권한을 확인해 주세요.': ["Can't use the microphone. Check that it is connected and allowed.", 'マイクを使えません。接続と権限を確認してください。', '无法使用麦克风，请检查连接和权限。'],
    '받아쓰지 못했습니다.': ["Couldn't transcribe that part.", '文字起こしできませんでした。', '无法转写。'],
    '녹음 조각이 올바르지 않습니다.': ['Invalid audio chunk.', '録音データが正しくありません。', '录音片段无效。'],
    '받아쓰기에 쓸 OpenAI 또는 Gemini 키가 없습니다. 설정에서 키를 입력해 주세요.': ['No OpenAI or Gemini key for transcription. Add one in Settings.', 'OpenAI または Gemini のキーがありません。設定でキーを入力してください。', '没有可用于转写的 OpenAI 或 Gemini 密钥，请在设置中输入。'],

    // ----- 마이크 화자 구분 -----
    '멈춘 뒤 화자 구분': ['Label speakers after stopping', '停止後に話者を区別', '停止后区分说话人'],
    '녹음을 멈추면 전체를 한 번 더 받아써서 화자 A, B로 구분합니다. 받아쓰기 요금이 한 번 더 듭니다.': ['When you stop, the whole recording is transcribed once more to label Speaker A, B. Transcription is charged a second time.', '停止すると録音全体をもう一度文字起こしして話者 A、B を区別します。文字起こし料金がもう一度かかります。', '停止后会将整段录音再转写一次以区分说话人 A、B。转写费用会再计一次。'],
    '화자를 구분하는 중…': ['Labeling speakers…', '話者を区別中…', '正在区分说话人…'],
    '화자를 구분한 글로 바꿨습니다.': ['Replaced with the speaker-labeled text.', '話者を区別した文章に置き換えました。', '已替换为区分说话人的文本。'],
    '글을 직접 고쳐서 화자 구분 결과로 바꾸지 않았습니다.': ['You edited the text, so it was not replaced with the speaker-labeled version.', '文章を直接編集したため、話者区別の結果には置き換えませんでした。', '你已手动修改文本，因此未替换为区分说话人的结果。'],
    '화자를 구분하지 못해 받아쓴 글을 그대로 둡니다.': ["Couldn't label speakers, so the dictated text is kept as is.", '話者を区別できなかったため、文字起こしをそのまま残します。', '无法区分说话人，保留原转写文本。'],
    '녹음이 올바르지 않습니다.': ['Invalid recording.', '録音データが正しくありません。', '录音无效。'],
    '녹음이 너무 길어 화자를 구분하지 못했습니다.': ['The recording is too long to label speakers.', '録音が長すぎて話者を区別できませんでした。', '录音过长，无法区分说话人。'],

    // ----- 화자 이름 -----
    '화자 이름': ['Speaker names', '話者の名前', '说话人姓名'],
    '목소리로 구분한 화자에 이름을 붙이면 요약과 일감 제안에 한 번에 반영됩니다.': ['Give each speaker a name and it is applied to the summary and the suggested tasks at once.', '声で区別した話者に名前を付けると、要約とタスク候補にまとめて反映されます。', '为按声音区分的说话人填写姓名后，会一次性应用到摘要和任务建议中。'],
    '이름': ['Name', '名前', '姓名'],
    '{label}의 이름': ['Name for {label}', '{label} の名前', '{label} 的姓名'],
    '이름 적용': ['Apply names', '名前を適用', '应用姓名'],
    '화자 이름을 바꿨습니다.': ['Speaker names updated.', '話者の名前を変更しました。', '已更改说话人姓名。'],
    '바꿀 이름이 올바르지 않습니다.': ['The names are not valid.', '名前が正しくありません。', '姓名无效。'],
    '정리 기록을 찾지 못했습니다.': ["Couldn't find that summary.", 'まとめが見つかりませんでした。', '找不到该整理记录。'],

    // ----- 업데이트 · 후원 -----
    '새 버전 {v} 설치': ['Install version {v}', 'バージョン {v} をインストール', '安装新版本 {v}'],
    '설치하면 앱이 다시 시작됩니다.': ['The app restarts after installing.', 'インストール後にアプリが再起動します。', '安装后应用会重新启动。'],
    '내려받는 중…': ['Downloading…', 'ダウンロード中…', '正在下载…'],
    '내려받는 중… {p}%': ['Downloading… {p}%', 'ダウンロード中… {p}%', '正在下载… {p}%'],
    '새 버전이 있습니다: {v}': ['A new version is available: {v}', '新しいバージョンがあります: {v}', '有新版本：{v}'],
    '최신 버전입니다.': ["You're on the latest version.", '最新バージョンです。', '已是最新版本。'],
    '녹음이나 분석이 끝난 뒤에 업데이트해 주세요.': ['Finish recording or the analysis before updating.', '録音や分析が終わってから更新してください。', '请在录音或分析结束后再更新。'],
    '일감 제안 확인을 마친 뒤에 업데이트해 주세요.': ['Finish reviewing the suggested tasks before updating.', 'タスク候補の確認を終えてから更新してください。', '请在确认完任务建议后再更新。'],
    '지금 설정으로는 받아쓸 수 없어 녹음을 멈췄습니다.': ['Recording stopped because dictation cannot run with the current settings.', '現在の設定では文字起こしできないため、録音を停止しました。', '当前设置无法转写，已停止录音。'],
    'AI 정리에 넣어 둔 파일이 있습니다. 앱이 다시 시작되면 목록이 비워지니, 정리하거나 비운 뒤에 업데이트해 주세요.': ['There are files in AI summary, and the list is cleared when the app restarts. Summarize or clear them, then update.', 'AI整理にファイルが入っています。アプリが再起動すると一覧が空になるため、整理するか空にしてから更新してください。', 'AI 整理中还有文件。应用重启后列表会被清空，请先整理或清空后再更新。'],
    '받아쓰기 모델을 다 받은 뒤에 업데이트해 주세요.': ['Wait until the transcription model finishes downloading, then update.', '文字起こしモデルのダウンロードが終わってから更新してください。', '请等转写模型下载完成后再更新。'],
    '내려받는 동안 잠시 기다려 주세요. 끝나면 앱이 다시 시작됩니다.': ['Please wait while it downloads. The app restarts when it is done.', 'ダウンロードが終わるまでお待ちください。完了するとアプリが再起動します。', '正在下载，请稍候。完成后应用会重新启动。'],
    '분석이 끝난 뒤에 업데이트해 주세요.': ['Finish the analysis before updating.', '分析が終わってから更新してください。', '请在分析结束后再更新。'],
    '앱 정보': ['About', 'アプリ情報', '关于'],
    '버전 {v}': ['Version {v}', 'バージョン {v}', '版本 {v}'],
    '업데이트 확인': ['Check for updates', '更新を確認', '检查更新'],
    '확인 중…': ['Checking…', '確認中…', '正在检查…'],
    '소스 코드 보기': ['View source code', 'ソースコードを見る', '查看源代码'],
    '후원하기': ['Sponsor', '支援する', '赞助'],
    '업데이트는 스토어에서 자동으로 설치됩니다.': ['Updates are installed by the store.', '更新はストアが自動でインストールします。', '更新由应用商店自动安装。'],
    '일감은 무료 오픈소스입니다. 도움이 됐다면 후원으로 응원해 주세요.': ['Ilgam is free and open source. If it helps you, consider sponsoring it.', 'Ilgam は無料のオープンソースです。役に立ったら支援をお願いします。', 'Ilgam 是免费的开源软件。如果对你有帮助，欢迎赞助支持。'],
    '일감은 무료 오픈소스입니다.': ['Ilgam is free and open source.', 'Ilgam は無料のオープンソースです。', 'Ilgam 是免费的开源软件。'],
    '업데이트를 확인하지 못했습니다. 인터넷 연결을 확인해 주세요.': ["Couldn't check for updates. Check your internet connection.", '更新を確認できませんでした。インターネット接続を確認してください。', '无法检查更新，请检查网络连接。'],
    '업데이트를 설치하지 못했습니다. 잠시 뒤에 다시 시도해 주세요.': ["Couldn't install the update. Try again in a moment.", '更新をインストールできませんでした。しばらくしてからもう一度お試しください。', '无法安装更新，请稍后再试。'],
    '링크를 열지 못했습니다.': ["Couldn't open the link.", 'リンクを開けませんでした。', '无法打开链接。'],

    // ----- 정리 기록 -----
    'AI로 정리한 요약이 여기에 쌓입니다.': ['Summaries made with AI collect here.', 'AI で整理した要約がここにたまります。', '用 AI 整理的摘要会保存在这里。'],
    '일감 제안 {n}개 확인': [pl('Review {n} suggested task', 'Review {n} suggested tasks'), 'タスク候補 {n} 件を確認', '查看 {n} 个任务建议'],
    '기록을 삭제했습니다. 등록한 일감은 남아 있습니다.': ['Record deleted. Tasks you added are kept.', '履歴を削除しました。登録したタスクは残ります。', '已删除记录。已添加的任务仍会保留。'],
    '등록한 일감 {n}개': [pl('{n} task added', '{n} tasks added'), '登録したタスク {n} 件', '已添加 {n} 个任务'],
    '주요 논의와 결정 사항 보기': ['Show key points and decisions', '主な議論と決定事項を表示', '查看主要讨论和决定事项'],
    '붙여넣기': ['Pasted text', '貼り付け', '粘贴内容'],
    '붙여넣기 + 파일 {n}개': [pl('Pasted text + {n} file', 'Pasted text + {n} files'), '貼り付け + ファイル {n} 件', '粘贴内容 + {n} 个文件'],

    // ----- 설정 -----
    '언어 (Language)': ['Language', '言語 (Language)', '语言 (Language)'],
    '화면과 AI가 쓰는 요약·일감의 언어입니다.': [
      'Used for the interface and for the summaries and tasks the AI writes.',
      '画面と、AI が書く要約・タスクの言語です。',
      '用于界面以及 AI 生成的摘要和任务。'],
    '저장됨 · 바꾸려면 새 키 입력': ['Saved · enter a new key to replace', '保存済み · 変更するには新しいキーを入力', '已保存 · 输入新密钥即可替换'],
    'API 키 붙여넣기': ['Paste API key', 'API キーを貼り付け', '粘贴 API 密钥'],
    '설정 저장': ['Save settings', '設定を保存', '保存设置'],
    '키 저장됨': ['Key saved', 'キー保存済み', '已保存密钥'],
    '키 없음': ['No key', 'キーなし', '无密钥'],
    'API 키': ['API key', 'API キー', 'API 密钥'],
    '모델 이름': ['Model name', 'モデル名', '模型名称'],
    '저장된 키 지우기': ['Remove saved key', '保存したキーを削除', '删除已保存的密钥'],
    '정말 지우기': ['Confirm remove', '本当に削除', '确认删除'],
    '{p} 키를 지웠습니다.': ['{p} key removed.', '{p} のキーを削除しました。', '已删除 {p} 密钥。'],
    '기본으로 쓸 AI': ['Default AI', '既定の AI', '默认 AI'],
    '녹음 받아쓰기': ['Transcription', '録音の文字起こし', '录音转写'],
    "마이크로 말한 내용을 어디서 받아쓸지 고릅니다. 녹음 파일은 OpenAI와 Gemini만 받아쓸 수 있습니다. 그래서 \"이 컴퓨터\"를 골라도 AI 정리에 넣은 녹음 파일은 키가 있는 쪽으로 보냅니다. 요약과 일감 추출은 어느 AI로든 됩니다.": ["Choose where dictation is transcribed. Only OpenAI and Gemini can transcribe recording files. Files you add in AI summary are sent to whichever has a key, even if you choose \"This computer\". Any AI can summarize and extract tasks.", "マイクで話した内容をどこで文字起こしするかを選びます。録音ファイルを文字起こしできるのは OpenAI と Gemini だけです。「このコンピューター」を選んでも、AI整理に入れた録音ファイルはキーがある方に送られます。要約とタスク抽出は、どの AI でもできます。", "选择在哪里转写麦克风说话内容。只有 OpenAI 和 Gemini 能转写录音文件。即使选择“本机”，添加到 AI 整理的录音文件也会发送到已有密钥的一方。摘要和任务提取可用任一 AI 完成。"],
    '받아쓰기 모델 이름': ['Transcription model name', '文字起こしモデル名', '转写模型名称'],
    '화자 구분 모델 이름': ['Speaker labeling model name', '話者分離モデル名', '说话人区分模型名称'],
    '녹음 파일을 받아쓸 때 말하는 사람을 화자 A, B로 구분합니다. 비워 두면 구분하지 않습니다. Gemini는 따로 설정하지 않아도 구분합니다.': ['Labels who is speaking (Speaker A, B) when transcribing recordings. Leave empty to turn it off. Gemini labels speakers without this setting.', '録音を文字起こしするとき、話している人を話者 A、B と区別します。空欄にすると区別しません。Gemini はこの設定なしで区別します。', '转写录音时将说话人区分为说话人 A、B。留空则不区分。Gemini 无需此设置即可区分。'],
    'API 키는 이 컴퓨터의 보안 저장소(Windows 자격 증명 관리자, macOS 키체인)에만 저장됩니다.': [
      "API keys are stored only in this computer's secure storage (Windows Credential Manager, macOS Keychain).",
      'API キーはこのコンピューターの安全な保管場所（Windows 資格情報マネージャー、macOS キーチェーン）にのみ保存されます。',
      'API 密钥仅保存在这台电脑的安全存储中（Windows 凭据管理器、macOS 钥匙串）。'],
    '설정을 저장했습니다.': ['Settings saved.', '設定を保存しました。', '已保存设置。'],

    // ----- 위젯 -----
    '바탕화면 위젯 끄기': ['Turn off desktop widget', 'デスクトップウィジェットをオフ', '关闭桌面小组件'],
    '바탕화면 위젯 켜기': ['Turn on desktop widget', 'デスクトップウィジェットをオン', '开启桌面小组件'],
    '위젯은 설치된 앱에서만 됩니다.': ['The widget only works in the installed app.', 'ウィジェットはインストールしたアプリでのみ使えます。', '小组件只能在已安装的应用中使用。'],
    '위젯을 켰습니다. 이 창을 닫아도 위젯은 남아 있습니다.': ['Widget is on. It stays even if you close this window.', 'ウィジェットをオンにしました。このウィンドウを閉じても残ります。', '已开启小组件。关闭此窗口后小组件仍会保留。'],
    '일감 위젯': ['Ilgam widget', 'Ilgam ウィジェット', 'Ilgam 小组件'],
    '항상 위에 고정됨 · 눌러서 해제': ['Always on top · click to unpin', '常に手前に固定中 · クリックで解除', '已置顶 · 点击取消'],
    '다른 창 위에 항상 고정': ['Keep on top of other windows', '他のウィンドウより常に手前に固定', '始终显示在其他窗口上方'],
    '{title} 완료': ['Mark {title} done', '{title} を完了', '完成 {title}'],
    '지난 일감': ['Overdue', '期限切れ', '已逾期'],
    '7일 이내': ['Next 7 days', '7日以内', '7 天内'],
    '7일 안에 마감인 일감이 없습니다.': ['Nothing due in the next 7 days.', '7日以内に期限のタスクはありません。', '7 天内没有到期的任务。'],
    '그 뒤 일정·날짜 없는 일감 {n}개': [pl('{n} more task later or undated', '{n} more tasks later or undated'), 'それ以降・日付なしのタスク {n} 件', '之后或无日期的任务 {n} 个'],
    '일감을 불러오지 못했습니다.': ["Couldn't load tasks.", 'タスクを読み込めませんでした。', '无法加载任务。'],
    '추가하지 못했습니다.': ["Couldn't add it.", '追加できませんでした。', '无法添加。'],
    '일감 앱 열기': ['Open Ilgam', 'Ilgam を開く', '打开 Ilgam'],
    '위젯 끄기': ['Turn off widget', 'ウィジェットをオフ', '关闭小组件'],
    '오늘 할 일 추가': ['Add a task for today', '今日のタスクを追加', '添加今天的任务'],
    '추가': ['Add', '追加', '添加'],
    '데이터를 불러오지 못했습니다.': ["Couldn't load your data.", 'データを読み込めませんでした。', '无法加载数据。'],
    '다시 시도': ['Try again', '再試行', '重试'],

    // ----- 백엔드 메시지 -----
    '데이터를 저장하거나 불러오는 중 오류가 발생했습니다.': ['Something went wrong while saving or loading data.', 'データの保存または読み込み中にエラーが発生しました。', '保存或加载数据时出错。'],
    '프로젝트 이름을 입력해 주세요.': ['Enter a project name.', 'プロジェクト名を入力してください。', '请输入项目名称。'],
    '프로젝트 이름은 40자 이내로 입력해 주세요.': ['Keep the project name within 40 characters.', 'プロジェクト名は40文字以内で入力してください。', '项目名称请控制在 40 个字符以内。'],
    '같은 이름의 프로젝트가 이미 있습니다.': ['A project with that name already exists.', '同じ名前のプロジェクトがすでにあります。', '已存在同名项目。'],
    '프로젝트를 찾을 수 없습니다.': ['Project not found.', 'プロジェクトが見つかりません。', '找不到该项目。'],
    '일감을 찾을 수 없습니다.': ['Task not found.', 'タスクが見つかりません。', '找不到该任务。'],
    '상태 값이 올바르지 않습니다.': ['Invalid status.', 'ステータスの値が正しくありません。', '状态值无效。'],
    '한 번에 등록할 수 있는 일감 수를 넘었습니다.': ['Too many tasks to add at once.', '一度に登録できるタスク数を超えました。', '超出了一次可添加的任务数量。'],
    '정리 기록을 찾을 수 없습니다.': ['Record not found.', '整理履歴が見つかりません。', '找不到该整理记录。'],
    'API 키를 이 컴퓨터의 보안 저장소에 저장하지 못했습니다.': ["Couldn't save the API key to this computer's secure storage.", 'API キーをこのコンピューターの安全な保管場所に保存できませんでした。', '无法将 API 密钥保存到这台电脑的安全存储中。'],
    '기본 AI 값이 올바르지 않습니다.': ['Invalid default AI.', '既定の AI の値が正しくありません。', '默认 AI 的值无效。'],
    '음성 받아쓰기는 OpenAI 또는 Gemini만 고를 수 있습니다.': ['Transcription can only use OpenAI or Gemini.', '文字起こしは OpenAI または Gemini のみ選べます。', '转写只能选择 OpenAI 或 Gemini。'],
    "모델 이름에는 영문, 숫자, '.', '-', '_'만 쓸 수 있습니다.": ["Model names can only contain letters, digits, '.', '-' and '_'.", "モデル名には英字、数字、'.'、'-'、'_' のみ使えます。", "模型名称只能包含英文字母、数字、'.'、'-' 和 '_'。"],
    'API 키 형식이 올바르지 않습니다.': ["That doesn't look like a valid API key.", 'API キーの形式が正しくありません。', 'API 密钥格式无效。'],
    '지원하지 않는 AI입니다.': ['Unsupported AI.', '対応していない AI です。', '不支持的 AI。'],
    '파일 목록을 읽지 못했습니다.': ["Couldn't read the file list.", 'ファイル一覧を読み込めませんでした。', '无法读取文件列表。'],
    '정리할 내용을 붙여넣거나 파일을 넣어 주세요.': ['Paste some text or add files first.', '整理する内容を貼り付けるか、ファイルを追加してください。', '请先粘贴内容或添加文件。'],
    '자료 종류가 올바르지 않습니다.': ['Invalid source type.', '資料の種類が正しくありません。', '资料类型无效。'],
    '이미 분석이 진행 중입니다.': ['An analysis is already running.', 'すでに分析が進行中です。', '已有分析正在进行。'],
    '위젯을 열지 못했습니다.': ["Couldn't open the widget.", 'ウィジェットを開けませんでした。', '无法打开小组件。'],
    '언어 값이 올바르지 않습니다.': ['Invalid language.', '言語の値が正しくありません。', '语言值无效。'],
    '제목을 입력해 주세요.': ['Enter a title.', 'タイトルを入力してください。', '请输入标题。'],
    '제목은 200자 이내로 입력해 주세요.': ['Keep the title within 200 characters.', 'タイトルは200文字以内で入力してください。', '标题请控制在 200 个字符以内。'],
    '설명이 너무 깁니다.': ['The description is too long.', '説明が長すぎます。', '说明过长。'],
    '우선순위 값이 올바르지 않습니다.': ['Invalid priority.', '優先度の値が正しくありません。', '优先级值无效。'],
    '시간 형식이 올바르지 않습니다.': ['Invalid time format.', '時刻の形式が正しくありません。', '时间格式无效。'],
    '{label} 형식이 올바르지 않습니다.': ['Invalid format: {label}.', '{label}の形式が正しくありません。', '{label}格式无效。'],
    'AI 응답 시간이 초과되었습니다.': ['The AI took too long to respond.', 'AI の応答がタイムアウトしました。', 'AI 响应超时。'],
    'AI 서버에 연결하지 못했습니다. 네트워크를 확인해 주세요.': ["Couldn't reach the AI server. Check your network.", 'AI サーバーに接続できませんでした。ネットワークを確認してください。', '无法连接 AI 服务器，请检查网络。'],
    'AI 응답을 읽지 못했습니다.': ["Couldn't read the AI response.", 'AI の応答を読み取れませんでした。', '无法读取 AI 的响应。'],
    'API 키가 올바르지 않거나 권한이 없습니다.': ['The API key is wrong or lacks permission.', 'API キーが正しくないか、権限がありません。', 'API 密钥不正确或没有权限。'],
    '모델 이름을 찾을 수 없습니다. 설정의 모델 이름을 확인해 주세요.': ['Model not found. Check the model name in Settings.', 'モデル名が見つかりません。設定のモデル名を確認してください。', '找不到该模型，请检查设置中的模型名称。'],
    '요청이 너무 큽니다.': ['The request is too large.', 'リクエストが大きすぎます。', '请求过大。'],
    '요청 한도를 초과했습니다.': ['Rate limit exceeded.', 'リクエストの上限を超えました。', '已超出请求限额。'],
    'AI 요청이 실패했습니다.': ['The AI request failed.', 'AI へのリクエストが失敗しました。', 'AI 请求失败。'],
    'AI가 이 내용의 처리를 거절했습니다.': ['The AI declined to process this content.', 'AI がこの内容の処理を拒否しました。', 'AI 拒绝处理此内容。'],
    'AI가 이 내용의 처리를 거절했습니다. ({reason})': ['The AI declined to process this content. ({reason})', 'AI がこの内容の処理を拒否しました。({reason})', 'AI 拒绝处理此内容。({reason})'],
    'AI 응답이 너무 길어 중간에 잘렸습니다. 입력을 나눠서 시도해 주세요.': ['The AI response was cut off because it was too long. Split the input and try again.', 'AI の応答が長すぎて途中で切れました。入力を分けて試してください。', 'AI 的响应过长被截断，请拆分输入后重试。'],
    'AI가 빈 응답을 돌려주었습니다.': ['The AI returned an empty response.', 'AI が空の応答を返しました。', 'AI 返回了空响应。'],
    "OpenAI는 25MB가 넘는 녹음을 받아쓰지 못합니다. Gemini 키를 넣고 설정의 '녹음 받아쓰기'를 Gemini로 바꿔 주세요.": ['OpenAI cannot transcribe recordings larger than 25 MB. Add a Gemini key and switch "Transcription" to Gemini in Settings.', 'OpenAI は 25MB を超える録音を文字起こしできません。Gemini のキーを入力し、設定の「録音の文字起こし」を Gemini に切り替えてください。', 'OpenAI 无法转写超过 25MB 的录音。请添加 Gemini 密钥，并在设置中将“录音转写”切换为 Gemini。'],
    "OpenAI가 받아쓰지 못하는 형식입니다. Gemini 키를 넣고 설정의 '녹음 받아쓰기'를 Gemini로 바꿔 주세요.": ['OpenAI cannot transcribe this format. Add a Gemini key and switch "Transcription" to Gemini in Settings.', 'OpenAI では文字起こしできない形式です。Gemini のキーを入力し、設定の「録音の文字起こし」を Gemini に切り替えてください。', 'OpenAI 无法转写此格式。请添加 Gemini 密钥，并在设置中将“录音转写”切换为 Gemini。'],
    '1GB가 넘는 녹음은 처리할 수 없습니다.': ["Recordings over 1 GB can't be processed.", '1GB を超える録音は処理できません。', '无法处理超过 1GB 的录音。'],
    '음성 전사는 OpenAI 또는 Gemini에서만 됩니다.': ['Transcription only works with OpenAI or Gemini.', '文字起こしは OpenAI または Gemini でのみ使えます。', '转写仅支持 OpenAI 或 Gemini。'],
    '녹음 파일을 읽지 못했습니다.': ["Couldn't read the recording.", '録音ファイルを読み込めませんでした。', '无法读取录音文件。'],
    '녹음 파일 형식을 알 수 없습니다.': ['Unknown recording format.', '録音ファイルの形式がわかりません。', '无法识别录音文件格式。'],
    'Gemini에 녹음을 올리지 못했습니다.': ["Couldn't upload the recording to Gemini.", '録音を Gemini にアップロードできませんでした。', '无法将录音上传到 Gemini。'],
    'Gemini 업로드를 시작하지 못했습니다.': ["Couldn't start the Gemini upload.", 'Gemini へのアップロードを開始できませんでした。', '无法开始上传到 Gemini。'],
    'Gemini 업로드 주소를 받지 못했습니다.': ["Didn't get an upload address from Gemini.", 'Gemini のアップロード先を取得できませんでした。', '未能获取 Gemini 上传地址。'],
    'Gemini 업로드 결과를 확인하지 못했습니다.': ["Couldn't confirm the Gemini upload.", 'Gemini へのアップロード結果を確認できませんでした。', '无法确认 Gemini 上传结果。'],
    'Gemini가 녹음 파일을 처리하지 못했습니다.': ["Gemini couldn't process the recording.", 'Gemini が録音ファイルを処理できませんでした。', 'Gemini 无法处理该录音文件。'],
    '문서를 열 수 없습니다. 파일이 손상되었거나 암호가 걸려 있습니다.': ["Can't open the document. It is damaged or password-protected.", '文書を開けません。ファイルが壊れているか、パスワードがかかっています。', '无法打开文档。文件已损坏或设有密码。'],
    '50MB가 넘는 문서는 건너뜁니다.': ['Documents over 50 MB are skipped.', '50MB を超える文書はスキップします。', '超过 50MB 的文档将被跳过。'],
    '파일을 읽지 못했습니다.': ["Couldn't read the file.", 'ファイルを読み込めませんでした。', '无法读取文件。'],
    '이미지를 읽을 수 없습니다.': ["Can't read the image.", '画像を読み込めません。', '无法读取图片。'],
    '80MB가 넘는 이미지는 건너뜁니다.': ['Images over 80 MB are skipped.', '80MB を超える画像はスキップします。', '超过 80MB 的图片将被跳过。'],
    'PDF를 읽을 수 없습니다.': ["Can't read the PDF.", 'PDF を読み込めません。', '无法读取 PDF。'],
    '20MB가 넘는 PDF는 건너뜁니다. 나눠서 넣어 주세요.': ['PDFs over 20 MB are skipped. Split the file and add the parts.', '20MB を超える PDF はスキップします。分割して追加してください。', '超过 20MB 的 PDF 将被跳过，请拆分后再添加。'],
    '분석을 취소했습니다.': ['Analysis cancelled.', '分析をキャンセルしました。', '已取消分析。'],
    'AI 응답을 해석하지 못했습니다.': ["Couldn't make sense of the AI response.", 'AI の応答を解釈できませんでした。', '无法解析 AI 的响应。'],
    '음성 파일은 OpenAI 또는 Gemini 키가 있어야 받아쓸 수 있습니다.': ['Recordings need an OpenAI or Gemini key to be transcribed.', '録音の文字起こしには OpenAI または Gemini のキーが必要です。', '录音需要 OpenAI 或 Gemini 密钥才能转写。'],
    '파일 읽는 중': ['Reading files', 'ファイルを読み込み中', '正在读取文件'],
    '읽을 수 있는 내용이 없습니다.': ['Nothing readable was found.', '読み取れる内容がありません。', '没有可读取的内容。'],
    'AI가 읽는 중': ['The AI is reading', 'AI が読み込み中', 'AI 正在阅读'],
    'AI 분석에 실패했습니다.': ['AI analysis failed.', 'AI 分析に失敗しました。', 'AI 分析失败。'],
    '분석 결과를 저장하지 못했습니다.': ["Couldn't save the result.", '分析結果を保存できませんでした。', '无法保存分析结果。'],
    '음성 받아쓰는 중: {name}': ['Transcribing: {name}', '文字起こし中: {name}', '正在转写：{name}'],
    '요약 {n}개를 하나로 합치는 중': ['Merging {n} summaries into one', '{n} 件の要約を1つに統合中', '正在将 {n} 份摘要合并为一份'],
    '{p} API 키가 없습니다. 설정에서 키를 입력해 주세요.': ['No {p} API key. Add one in Settings.', '{p} の API キーがありません。設定でキーを入力してください。', '没有 {p} API 密钥，请在设置中输入。'],
  };

  // 값이 끼어드는 백엔드 메시지. 구체적인 것부터 맞춰 본다.
  const TEMPLATES = [
    '{p} API 키가 없습니다. 설정에서 키를 입력해 주세요.',
    'AI가 이 내용의 처리를 거절했습니다. ({reason})',
    '음성 받아쓰는 중: {name}',
    '요약 {n}개를 하나로 합치는 중',
    '붙여넣기 + 파일 {n}개',
    '파일 {n}개',
    '{label} 형식이 올바르지 않습니다.',
  ].map((tpl) => {
    const names = [];
    const re = tpl.replace(/[.*+?^$()|[\]\\]/g, '\\$&').replace(/\{(\w+)\}/g, (m, k) => { names.push(k); return '(.+?)'; });
    return [new RegExp('^' + re + '$'), tpl, names];
  });

  const detect = () => {
    const code = (navigator.language || 'en').toLowerCase().slice(0, 2);
    return LOCALE[code] ? code : 'en';
  };
  const stored = () => { try { return localStorage.getItem('lang'); } catch { return null; } };
  const fromUrl = new URLSearchParams(location.search).get('lang'); // 브라우저 미리보기용
  let lang = [fromUrl, stored()].find((l) => LOCALE[l]) || detect();

  const fmt = (v) => (typeof v === 'number' ? v.toLocaleString(LOCALE[lang]) : String(v));

  /** 한국어 원문(열쇠)을 지금 언어로 옮긴다. {이름} 자리에 params 값을 넣는다. */
  function tr(key, params) {
    let v = lang === 'ko' ? KO[key] : M[key] && M[key][IDX[lang]];
    if (v == null) v = KO[key] != null ? KO[key] : key;
    if (typeof v === 'function') v = v(params || {});
    return params ? v.replace(/\{(\w+)\}/g, (m, k) => (k in params ? fmt(params[k]) : m)) : v;
  }

  /** 백엔드가 돌려준 한국어 메시지를 지금 언어로 옮긴다. 모르는 메시지는 그대로 둔다. */
  function trMsg(msg) {
    if (typeof msg !== 'string' || lang === 'ko') return msg;
    if (msg in M) return tr(msg);
    const http = msg.match(/^(.+?) \(HTTP (\d+)\)\s*([\s\S]*)$/);
    if (http && http[1] in M) return `${tr(http[1])} (HTTP ${http[2]}) ${http[3]}`.trim();
    for (const [re, tpl, names] of TEMPLATES) {
      const m = msg.match(re);
      if (!m) continue;
      const params = {};
      names.forEach((k, i) => {
        const v = m[i + 1];
        params[k] = /^\d+$/.test(v) ? Number(v) : v in M ? tr(v) : v;
      });
      return tr(tpl, params);
    }
    return msg;
  }

  function setLang(next) {
    if (!LOCALE[next]) return;
    lang = next;
    try { localStorage.setItem('lang', next); } catch { /* 저장 못 해도 이번 실행에는 적용된다 */ }
  }

  /** HTML에 적어 둔 고정 문구(data-i18n*)를 지금 언어로 바꾼다. */
  function applyStatic() {
    const root = document.documentElement;
    root.lang = lang === 'zh' ? 'zh-Hans' : lang;
    if (root.dataset.i18nDoc) document.title = tr(root.dataset.i18nDoc);
    const each = (attr, fn) => document.querySelectorAll(`[${attr}]`).forEach((el) => fn(el, tr(el.getAttribute(attr))));
    each('data-i18n', (el, v) => { el.textContent = v; });
    each('data-i18n-aria', (el, v) => el.setAttribute('aria-label', v));
    each('data-i18n-tip', (el, v) => el.setAttribute('title', v));
    each('data-i18n-ph', (el, v) => el.setAttribute('placeholder', v));
  }

  const dateFmt = (opts) => (d) => new Intl.DateTimeFormat(LOCALE[lang], opts).format(d);
  window.I18N = {
    LANGS, tr, trMsg, setLang, applyStatic,
    get lang() { return lang; },
    get locale() { return LOCALE[lang]; },
    /** 0=일요일 … 6=토요일 */
    dow: (i) => dateFmt({ weekday: 'short' })(new Date(2023, 0, 1 + i)),
    monthDay: (d) => dateFmt({ month: 'long', day: 'numeric' })(d),
    yearMonth: (d) => dateFmt({ year: 'numeric', month: 'long' })(d),
  };
  applyStatic();
})();
