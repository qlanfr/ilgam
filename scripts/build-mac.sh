#!/usr/bin/env bash
# 맥에서 일감 앱(.app / .dmg)을 빌드한다. 인텔·애플 실리콘 겸용(universal).
# 준비물: Xcode 명령줄 도구(xcode-select --install), Rust(https://rustup.rs), Node.js 18+
set -euo pipefail
cd "$(dirname "$0")/.."

command -v cargo >/dev/null || { echo "Rust가 없습니다. https://rustup.rs 에서 설치해 주세요."; exit 1; }
command -v npx >/dev/null || { echo "Node.js가 없습니다. https://nodejs.org 에서 설치해 주세요."; exit 1; }

rustup target add aarch64-apple-darwin x86_64-apple-darwin
# 인증서가 없어도 번들 전체에 임시(ad-hoc) 서명을 한다. 이유는 scripts/check-mac-adhoc.sh에 적었다.
npx --yes @tauri-apps/cli@2 build --target universal-apple-darwin --bundles app,dmg \
  --config '{"bundle":{"macOS":{"signingIdentity":"-","hardenedRuntime":false}}}'

echo
echo "완료: src-tauri/target/universal-apple-darwin/release/bundle/dmg/ 안의 .dmg 파일을 열어 설치하세요."
echo "개발자 인증서로 서명하지 않은 앱이라 다른 맥에서 처음 열 때 경고가 뜹니다. 시스템 설정 → 개인정보 보호 및 보안에서 '그래도 열기'를 누르세요."
