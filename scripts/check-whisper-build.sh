#!/usr/bin/env bash
# 받아쓰기 엔진(whisper.cpp)이 배포해도 되는 설정으로 컴파일됐는지 확인한다. 하나라도 어긋나면 실패한다.
#  1) GGML_NATIVE=OFF: 빌드한 컴퓨터의 CPU에 맞추지 않는다. ON이면 그 컴퓨터에만 있는 명령어(예: AVX-512)를 써서 다른 컴퓨터에서 앱이 죽는다.
#  2) 최적화(-O2나 -O3)가 켜져 있다. 꺼져 있으면 받아쓰기가 여러 배 느려진다.
#  3) 윈도우: C/C++ 런타임을 실행 파일에 넣는다(-MT). 아니면 앱이 깨끗한 윈도우에 없는 DLL을 찾는다.
# 1은 .cargo/config.toml, 2와 3의 윈도우 값은 .cargo/whisper-msvc.cmake가 정한다.
# CMake가 남긴 CMakeCache.txt를 보고, 윈도우에서는 컴파일러가 실제로 받는 Visual Studio 프로젝트 파일의 값도 본다.
# 테스트 빌드와 앱 빌드에, 유니버설 맥 빌드에서는 아키텍처마다 파일이 따로 있어 모두 본다.
# x86_64 빌드는 GGML_AVX2 등이 ON으로, 맥의 arm64 빌드는 그 줄들이 OFF로 나오는 것이 맞다(x86 전용 옵션).
# 사용법: bash scripts/check-whisper-build.sh [빌드 폴더]   (기본값: src-tauri/target)
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
target="${1:-${CARGO_TARGET_DIR:-$root/src-tauri/target}}"
if [ ! -d "$target" ]; then
  echo "빌드 폴더가 없습니다: $target" >&2
  exit 1
fi

# cargo 버전에 따라 build/whisper-rs-sys-<해시>/out/build/ 또는 build/whisper-rs-sys/<해시>/out/build/ 아래에 있다.
caches="$(find "$target" -type f -path '*whisper-rs-sys*/out/build/CMakeCache.txt' | sort)"

show='^(GGML_NATIVE|GGML_SSE42|GGML_AVX[A-Z0-9_]*|GGML_FMA|GGML_F16C|GGML_BMI2|CMAKE_GENERATOR|CMAKE_BUILD_TYPE|CMAKE_OSX_ARCHITECTURES|CMAKE_OSX_DEPLOYMENT_TARGET|CMAKE_(C|CXX)_FLAGS(_RELEASE)?)(:[A-Z]+)?='
count=0
bad=0
while IFS= read -r cache; do
  [ -n "$cache" ] || continue
  count=$((count + 1))
  wrong=0
  complain() { echo "   --> $1"; wrong=1; }
  echo "== $cache"
  # 윈도우에서 만든 파일은 줄 끝에 CR이 있어 떼어 낸다.
  lines="$(tr -d '\r' < "$cache" | grep -E "$show" || true)"
  if [ -n "$lines" ]; then
    printf '%s\n' "$lines" | sed 's/^/   /'
  fi
  value() { printf '%s\n' "$lines" | sed -n "s/^$1:[A-Z]*=//p"; }

  native="$(value GGML_NATIVE)"
  [ "$native" = "OFF" ] || complain "GGML_NATIVE가 OFF가 아닙니다(값: ${native:-없음})."

  case "$(value CMAKE_GENERATOR)" in "Visual Studio"*) msvc=1 ;; *) msvc= ;; esac
  for name in CMAKE_C_FLAGS_RELEASE CMAKE_CXX_FLAGS_RELEASE; do
    flags="$(value "$name")"
    case " $flags " in
      *" -O2 "* | *" /O2 "* | *" -O3 "*) ;;
      *) complain "$name에 최적화 옵션(-O2, -O3)이 없습니다(값: ${flags:-없음})." ;;
    esac
    if [ -n "$msvc" ]; then
      case " $flags " in
        *" -MT "* | *" /MT "*) ;;
        *) complain "$name에 -MT가 없습니다(값: ${flags:-없음})." ;;
      esac
    fi
  done

  if [ -n "$msvc" ]; then
    # 엔진 계산의 대부분을 하는 ggml-cpu의 Release 구성.
    project="$(find "$(dirname "$cache")" -type f -name 'ggml-cpu.vcxproj' | sed -n 1p)"
    if [ -z "$project" ]; then
      complain "Visual Studio 프로젝트 파일(ggml-cpu.vcxproj)을 찾지 못했습니다."
    else
      release="$(tr -d '\r' < "$project" | awk '/<ItemDefinitionGroup /{on = ($0 ~ /Release\|/)} on{print} /<\/ItemDefinitionGroup>/{on = 0}')"
      setting() { printf '%s\n' "$release" | sed -n "s/.*<$1>\([^<]*\)<.*/\1/p" | sed -n 1p; }
      optimization="$(setting Optimization)"
      runtime="$(setting RuntimeLibrary)"
      echo "   ggml-cpu.vcxproj: Optimization=${optimization:-없음} RuntimeLibrary=${runtime:-없음} ExceptionHandling=$(setting ExceptionHandling)"
      [ "$optimization" = "MaxSpeed" ] || complain "프로젝트의 최적화가 켜져 있지 않습니다(값: ${optimization:-없음})."
      [ "$runtime" = "MultiThreaded" ] || complain "프로젝트가 런타임을 실행 파일에 넣지 않습니다(값: ${runtime:-없음})."
    fi
  fi
  bad=$((bad + wrong))
done <<LIST
$caches
LIST

if [ "$count" -eq 0 ]; then
  echo "받아쓰기 엔진의 빌드 기록(CMakeCache.txt)을 찾지 못했습니다: $target" >&2
  echo "엔진을 빌드한 뒤(cargo test나 앱 빌드 다음)에 돌려야 합니다." >&2
  exit 1
fi
if [ "$bad" -gt 0 ]; then
  echo "실패: 받아쓰기 엔진 빌드 ${count}개 중 ${bad}개의 설정이 어긋납니다(위의 --> 줄)." >&2
  echo ".cargo/config.toml과 .cargo/whisper-msvc.cmake가 빌드에 전해졌는지 확인하세요. 예전에 빌드해 둔 엔진이 남아 있으면 지우고(cargo clean -p whisper-rs-sys, 빌드 서버는 캐시의 prefix-key 변경) 다시 빌드하세요." >&2
  exit 1
fi
echo "통과: 받아쓰기 엔진 빌드 ${count}개의 설정이 모두 맞습니다."
