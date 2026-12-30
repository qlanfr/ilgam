# Ilgam (일감)

A local desktop app that turns chat logs, meeting transcripts and piles of files into a summary and a task board.

Paste a conversation or drop a folder of screenshots, recordings, PDFs and documents. Ilgam asks the AI you choose for a summary and a list of suggested tasks with due dates and assignees. You review the suggestions, fix what is wrong, and add them to a kanban board and calendar.

한국어 설명은 [README.ko.md](README.ko.md)에 있습니다.

## What it does

- **Board and calendar.** To do / In progress / Done columns, drag to change status, month view, search, filter by assignee.
- **Projects.** Tasks, summaries and the calendar can be scoped to a project.
- **AI summary.** Paste text or add files. You get a summary, key points, decisions, and suggested tasks. Nothing is added to the board until you confirm it.
- **Any number of files.** Folders are scanned recursively. Images go to the AI in batches, and a file that fails is listed while the rest is still summarized.
- **Recording files.** Audio is transcribed with OpenAI or Gemini, then summarized by the AI you picked.
- **Speaker labels.** Recordings are transcribed with speakers marked as Speaker A, B, C, so the summary can tell who agreed to do what. Names are not detected from voices. Live dictation gets speaker labels too when it uses OpenAI or Gemini: after you stop, the whole recording is transcribed once more.
- **Live dictation.** Press the microphone button in AI summary and speech is turned into text about every 10 seconds. It runs on your computer with no API key, or uses OpenAI or Gemini. The microphone is on only while you record.
- **Desktop widget.** A small always-on-top window with overdue, today and the next 7 days.
- **Claude connection (MCP).** The Claude desktop app can read, add and update your tasks, and summarize notes you hand off to it.
- **Four languages.** Korean, English, Japanese and Simplified Chinese. The AI writes summaries and tasks in the language you choose.

Supported files: `txt` `md` `csv` `docx` `pptx` `xlsx`, `png` `jpg` `webp` `gif` `bmp`, `pdf`, `mp3` `m4a` `wav` `mp4` and similar audio formats.

## Install

Download the installer for your system from [Releases](https://github.com/qlanfr/ilgam/releases).

The builds are not signed with a developer certificate, so the first launch shows a warning:

- **Windows**: SmartScreen says the app is unrecognized. Choose **More info → Run anyway**.
- **macOS**: move the app to Applications and open it once, then go to System Settings → Privacy & Security and choose **Open Anyway**. If macOS says the app is damaged, run `xattr -dr com.apple.quarantine /Applications/Ilgam.app` once in Terminal.

## Set up

1. Open **Settings** and paste an API key for Claude, OpenAI or Gemini. One key is enough. To use Ilgam without a key, see "Use it without an API key" below.
2. Choose the default AI. For recordings you need an OpenAI or Gemini key, because Claude does not accept audio.
3. Model names can be edited in Settings if a default is not available on your account.

You pay your AI provider for what you use. A folder of 1,000 images means roughly 100 requests.

## Your data

- Tasks, projects and summaries are stored in a SQLite file on your computer.
  - Windows: `%APPDATA%\com.formicslab.ilgam\ilgam.db`
  - macOS: `~/Library/Application Support/com.formicslab.ilgam/ilgam.db`
- API keys are stored in the operating system's secure storage (Windows Credential Manager, macOS Keychain), not in the database.
- There is no Ilgam server, account or telemetry.
- When you run an AI summary, the text and files you added are sent to the AI provider you selected (Anthropic, OpenAI or Google). Their data policies apply to that content.
- Microphone audio is sent to OpenAI or Gemini only when **Transcription** in Settings is set to one of them. If you choose **This computer**, the audio never leaves it. Only OpenAI and Gemini can transcribe recording files, so those files are sent to whichever has a key, whatever this setting says.
- The only other places the app connects to are GitHub, to check for a new version, and huggingface.co, to download the transcription model. None of your material is sent there.
- Saved keys and the data folder can remain after you remove the app. The [privacy policy](https://formicslab.com/ilgam/privacy.html#en) explains how to remove everything.

## Use it without an API key (Claude subscription only)

You can go from dictation to tasks with no API key.

1. In **AI summary**, press **Dictate with microphone**. The first time, the transcription model (about 190 MB) is downloaded once. From then on dictation runs on your computer and the audio never leaves it. The high-quality model (about 570 MB) and the spoken language are under **Settings → Transcribe on this computer**.
2. Press **Hand off to Claude app** to hand off the dictated text or a conversation you pasted.
3. In a Claude app connected as described under "Connect to the Claude desktop app", say "Summarize the notes I handed off in Ilgam and add the tasks". Claude reads the text, adds the tasks and saves a summary to History. The original text stays in Ilgam, marked as summarized, and you can bring it back or delete it there.

This path does not label speakers and cannot read files (images, PDFs, audio files). Those need an API key.

Dictation on your computer needs a CPU with AVX2 on Windows PCs and Intel Macs, and macOS 13.3 or later on Macs. If yours does not qualify, the app tells you, and you can dictate with an OpenAI or Gemini key instead.

## Limits

- PDFs up to 20 MB, documents up to 50 MB, images up to 80 MB each.
- OpenAI transcription accepts recordings up to 25 MB. Use Gemini for longer ones.
- `xlsx` files are read as text cells only. Numeric cells are skipped.
- Data is not synced between computers.

## Connect to the Claude desktop app

Ilgam can run as a local MCP server, so Claude can list, add and update tasks and summarize the notes you hand off. Deleting is not exposed, and summarized notes are not deleted either.

The easiest way is to copy the setup text for your computer from **Settings → Connect to the Claude app** in Ilgam. To do it by hand:

1. In Claude, open Settings → Developer → Edit Config to open `claude_desktop_config.json`.
2. Add an `ilgam` entry under `mcpServers`, using the path to the Ilgam executable on your computer.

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

Windows (use the folder where Ilgam is installed; right-click the shortcut → Open file location):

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

3. Quit Claude completely and start it again.

For Claude Code, run this once, using the path to the Ilgam executable on your computer:

```sh
claude mcp add --scope user ilgam "--" "/Applications/Ilgam.app/Contents/MacOS/ilgam" --mcp
```

Then ask in a normal chat, for example "What is due this week in Ilgam?" or "Add a task for tomorrow 3 pm: call the supplier".

### Slack, Discord, Jira and other tools

Ilgam does not connect to these services itself. If your Claude app has a connector for one of them, Claude can read from it and write to Ilgam in the same chat, so no extra setup is needed in Ilgam:

- "Pull the action items from this week's messages in the #planning Slack channel and add them to Ilgam."
- "Add my open Jira issues that are due this month to Ilgam, in the Launch project."
- "Create Jira issues for the Ilgam tasks that are due this week."

Which connectors are available depends on your Claude plan and workspace. Without one, export or copy the conversation and paste it into **AI summary**.

## Updates

Builds downloaded from Releases check GitHub for a newer version when the app starts. If there is one, an **Install version …** button appears at the bottom of the sidebar; nothing is downloaded or installed until you press it. Update files are signed and the app verifies the signature before installing. You can also check by hand in Settings → About.

After an update, quit the Claude app completely and start it again so that it reconnects to the new version of Ilgam.

On a Mac, the first start after an update may ask for your login password because Ilgam reads your saved API keys from the keychain. macOS treats each new version as a different app until the builds are signed with an Apple certificate. Choose **Always Allow**. If you deny it, the keys look as if they were missing until you allow it. macOS may also ask for microphone access again.

## Build from source

You need [Rust](https://rustup.rs), Node.js, and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system.

```sh
bash scripts/get-vad-model.sh   # once: speech detection model for on-device transcription (0.9 MB)
cd src-tauri
cargo test --lib
cd ..
npx @tauri-apps/cli@2 build
```

On-device transcription builds whisper.cpp, so CMake and libclang (LLVM) are required. On Windows, if they are not on PATH, point to them with the `CMAKE` and `LIBCLANG_PATH` environment variables.

`scripts/get-vad-model.sh` downloads a small speech detection model that is built into the app, so that silence and noise are not transcribed. The build works without it, but Whisper can then invent text for audio that has no speech in it.

Two optional Cargo features change a build for app stores: `store` turns off the in-app updater (the store updates the app) and `no-sponsor` hides the sponsor button. Pass them like `npx @tauri-apps/cli@2 build --features store`.

The frontend in `ui/` is plain HTML, CSS and JavaScript with no build step. The Rust backend is in `src-tauri/src/`.

To preview the interface in a browser with sample data, serve the `ui/` folder with any static file server and open `index.html`. Add `?lang=en`, `?lang=ja` or `?lang=zh` to check a language.

### Translations

All interface text lives in [ui/i18n.js](ui/i18n.js). The Korean source string is the key, followed by the English, Japanese and Chinese versions. Corrections are welcome.

## License

[MIT](LICENSE)

On-device transcription uses [whisper.cpp](https://github.com/ggml-org/whisper.cpp) and OpenAI's Whisper models, and detects speech with [Silero VAD](https://github.com/snakers4/silero-vad). All three are MIT licensed.
