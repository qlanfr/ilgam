#!/usr/bin/env bash
# 인증서 없이 빌드한 맥 앱에 임시(ad-hoc) 서명이 제대로 붙었는지 확인한다.
# 번들에 서명이 없으면 애플 실리콘 맥은 내려받은 앱을 "손상되었기 때문에 열 수 없습니다"라며 막고,
# 그 경고는 시스템 설정의 "그래도 열기"로도 넘길 수 없다. 임시 서명이 있으면 "확인되지 않은 개발자" 경고가 되어 넘길 수 있다.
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
