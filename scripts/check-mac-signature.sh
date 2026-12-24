#!/usr/bin/env bash
# 맥 릴리스 파일(.app, .dmg, 자동 업데이트용 .app.tar.gz)이 Developer ID로 서명되고 공증 티켓이 붙었는지 확인한다.
# 사용법: bash scripts/check-mac-signature.sh <bundle 폴더>
set -euo pipefail
BUNDLE="${1:?bundle 폴더를 넣어 주세요}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
APP="$(find "$BUNDLE/macos" -maxdepth 1 -name '*.app' | head -1)"
DMG="$(find "$BUNDLE/dmg" -maxdepth 1 -name '*.dmg' | head -1)"
TGZ="$(find "$BUNDLE/macos" -maxdepth 1 -name '*.app.tar.gz' | head -1)"
[ -n "$APP" ] && [ -n "$DMG" ] || { echo "::error::.app 또는 .dmg를 찾지 못했습니다."; exit 1; }

check_app() {  # 서명이 온전한지, Developer ID인지, hardened runtime·마이크 권한·공증 티켓이 있는지
  codesign --verify --deep --strict --verbose=2 "$1"
  codesign -d --verbose=4 "$1" > "$TMP/codesign.out" 2>&1
  grep -E '^(Identifier|Authority|Timestamp|Runtime Version|CodeDirectory)' "$TMP/codesign.out"
  grep -q '^Authority=Developer ID Application: ' "$TMP/codesign.out" \
    || { echo "::error::Developer ID Application 인증서로 서명되지 않았습니다: $1"; exit 1; }
  grep -q -E 'flags=0x[0-9a-f]+\(.*runtime.*\)' "$TMP/codesign.out" \
    || { echo "::error::hardened runtime이 켜져 있지 않습니다: $1"; exit 1; }
  codesign -d --entitlements - "$1" > "$TMP/entitlements.out" 2>/dev/null
  grep -q 'com.apple.security.device.audio-input' "$TMP/entitlements.out" \
    || { echo "::error::서명에 마이크 권한이 없습니다. tauri.conf.json의 bundle.macOS.entitlements를 확인해 주세요: $1"; exit 1; }
  xcrun stapler validate "$1" \
    || { echo "::error::공증 티켓이 붙어 있지 않습니다: $1"; exit 1; }
}

echo "== 앱"
check_app "$APP"

echo "== DMG"
codesign --verify --verbose=2 "$DMG"
xcrun stapler validate "$DMG" || { echo "::error::DMG에 공증 티켓이 붙어 있지 않습니다."; exit 1; }

echo "== Gatekeeper 평가"
GK="$(spctl --status 2>&1 || true)"
if [ "${GK#*assessments enabled}" != "$GK" ]; then
  spctl -a -t exec -vv "$APP" 2>&1 | tee "$TMP/spctl-app.out"
  grep -q '^source=Notarized Developer ID' "$TMP/spctl-app.out" \
    || { echo "::error::Gatekeeper가 앱을 '공증된 Developer ID'로 보지 않습니다."; exit 1; }
  spctl -a -t open --context context:primary-signature -vv "$DMG" 2>&1 | tee "$TMP/spctl-dmg.out"
  grep -q '^source=Notarized Developer ID' "$TMP/spctl-dmg.out" \
    || { echo "::error::Gatekeeper가 DMG를 '공증된 Developer ID'로 보지 않습니다."; exit 1; }
else
  echo "::warning::이 빌드 서버는 Gatekeeper 평가가 꺼져 있어 spctl 확인을 건너뜁니다."
fi

if [ -n "$TGZ" ]; then
  echo "== 자동 업데이트 파일 안의 앱 (티켓이 붙은 같은 앱이어야 한다)"
  mkdir -p "$TMP/updater" && tar -xzf "$TGZ" -C "$TMP/updater"
  check_app "$(find "$TMP/updater" -maxdepth 1 -name '*.app' | head -1)"
fi

echo "== 서명된 실행 파일이 연결(MCP) 모드로 실제로 뜨는지"
BIN="$(find "$APP/Contents/MacOS" -type f | head -1)"
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}' '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_tasks","arguments":{}}}' | "$BIN" --mcp | tee "$TMP/mcp.out"
grep -q 'today' "$TMP/mcp.out"

# hardened runtime에서는 Apple이나 같은 팀이 서명하지 않은 라이브러리를 못 읽는다. 시스템 밖 의존성이 있으면 알린다.
extra="$(otool -L "$BIN" | grep -E '^[[:space:]]' | grep -v -E '^[[:space:]]*(/usr/lib/|/System/Library/)' | sort -u || true)"
if [ -n "$extra" ]; then
  echo "::warning::앱이 시스템 밖 라이브러리에 의존합니다. 아래 목록을 확인해 주세요."
  echo "$extra"
fi
