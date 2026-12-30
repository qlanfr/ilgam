#!/usr/bin/env bash
# 인증서 없이 빌드한 맥 앱에 임시(ad-hoc) 서명이 제대로 붙었는지 확인한다.
# 임시 서명은 처음 여는 경고를 없애 주지 않는다(그것은 Developer ID 서명과 공증이 한다). 다만 서명이 실행 파일에만 있고
# 번들에는 없으면 맥이 앱을 "손상되었다"고 하거나 마이크 권한을 기억하지 못할 수 있어, 번들 전체를 서명해 둔다.
# 사용법: bash scripts/check-mac-adhoc.sh <Ilgam.app>
set -euo pipefail

app="${1:?앱 경로가 필요합니다}"
codesign --verify --deep --strict --verbose=2 "$app"
info="$(codesign -dv "$app" 2>&1)"
printf '%s\n' "$info"
grep -q '^Signature=adhoc' <<< "$info" || { echo "실패: 임시 서명이 아닙니다." >&2; exit 1; }
# 링커가 실행 파일에만 붙이는 서명이 아니라 번들 전체의 서명이어야 한다.
[ -f "$app/Contents/_CodeSignature/CodeResources" ] || { echo "실패: 번들이 서명되지 않았습니다." >&2; exit 1; }
if grep -q 'flags=.*runtime' <<< "$info"; then
  echo "실패: hardened runtime이 켜져 있습니다. 권한 파일 없이 켜면 마이크가 막힙니다." >&2
  exit 1
fi
echo "통과: 번들 전체에 임시 서명이 있습니다."
