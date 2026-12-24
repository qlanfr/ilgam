#!/usr/bin/env bash
# 맥 실행 파일이 오래된 macOS에서도 켜지게 연결됐는지 확인한다.
# 받아쓰기 엔진은 macOS 13.3부터 있는 행렬 곱셈 함수(cblas_sgemm$NEWLAPACK$ILP64)를 쓴다.
# 약한 참조(weak external)면 그 함수가 없는 macOS에서도 앱이 켜지고, 받아쓰기만 stt::unsupported()가 막는다.
# 보통 참조면 앱이 아예 켜지지 않는다. 앱의 최소 지원 버전(tauri.conf.json의 minimumSystemVersion)은 13.3보다 낮다.
# 사용법: bash scripts/check-mac-old-os.sh <실행 파일>
set -euo pipefail

bin="${1:?실행 파일 경로가 필요합니다}"
bad=0
for arch in $(lipo -archs "$bin"); do
  echo "== $arch"
  # 이 아키텍처가 켜질 수 있다고 적힌 가장 낮은 macOS 버전(참고용).
  otool -arch "$arch" -l "$bin" | grep -E '^ *(minos|version) ' | sed -n 1p || true
  refs="$(nm -m -arch "$arch" "$bin" | grep 'NEWLAPACK' || true)"
  if [ -z "$refs" ]; then
    echo "   새 행렬 함수를 쓰지 않습니다."
    continue
  fi
  printf '%s\n' "$refs" | sed 's/^/   /'
  if printf '%s\n' "$refs" | grep -v 'weak external' | grep -q .; then
    echo "   --> 약한 참조가 아닌 것이 있습니다. macOS 13.3보다 오래된 맥에서 앱이 켜지지 않습니다."
    bad=1
  fi
done
if [ "$bad" -ne 0 ]; then
  echo "실패: 오래된 macOS에서 켜지지 않는 실행 파일입니다: $bin" >&2
  exit 1
fi
echo "통과: 새 함수는 모두 약한 참조입니다."
