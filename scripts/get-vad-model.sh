#!/usr/bin/env bash
# 말소리 구간 감지 모델(Silero VAD v5.1.2, MIT, 약 0.9MB)을 내려받아 src-tauri/resources/vad/ 에 둔다.
# 이 파일이 있으면 빌드할 때 앱에 들어가고(src-tauri/build.rs), 받아쓰기가 말소리가 있는 소리만 받아 적는다.
# 받는 곳: huggingface.co/ggml-org/whisper-vad (whisper.cpp 쪽에서 올려 둔 변환본). 해시가 다르면 쓰지 않는다.
# 사용법: bash scripts/get-vad-model.sh
set -euo pipefail

FILE=ggml-silero-v5.1.2.bin
SHA256=29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf
REV=9ffd54a1e1ee413ddf265af9913beaf518d1639b
URL="https://huggingface.co/ggml-org/whisper-vad/resolve/$REV/$FILE"

cd "$(dirname "$0")/../src-tauri/resources/vad"
sha() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}
if [ -f "$FILE" ] && [ "$(sha "$FILE")" = "$SHA256" ]; then
  echo "이미 있습니다: $FILE"
  exit 0
fi
curl -fL --retry 3 -o "$FILE.part" "$URL"
if [ "$(sha "$FILE.part")" != "$SHA256" ]; then
  rm -f "$FILE.part"
  echo "내려받은 파일이 올바르지 않습니다(해시가 다릅니다)." >&2
  exit 1
fi
mv "$FILE.part" "$FILE"
echo "받았습니다: $FILE"
