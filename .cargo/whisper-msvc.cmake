# 윈도우(MSVC)에서 받아쓰기 엔진(whisper.cpp)을 컴파일할 때 쓰는 옵션. config.toml의 CMAKE_TOOLCHAIN_FILE_…가 이 파일을 가리킨다.
# 이 파일이 없으면 배포용 빌드(cargo build --release)의 엔진만 최적화 없이 컴파일되어 받아쓰기가 여러 배 느려진다.
# cmake 크레이트가 Visual Studio로 빌드할 때 CMAKE_C_FLAGS_RELEASE를 최적화 옵션(-O2)이 빠진 값으로 바꿔 넣기 때문이다
# (https://github.com/rust-lang/cmake-rs/issues/240). 테스트 빌드에서는 다른 칸을 바꿔 넣어 느려지지 않으므로, 테스트로는 알아채기 어렵다.
# 여기서 정한 값이 그 값을 다시 덮어쓴다. 빌드 서버가 scripts/check-whisper-build.sh로 실제 적용된 값을 확인한다.
# -MT는 C/C++ 런타임을 실행 파일 안에 넣는다. config.toml의 +crt-static과 짝이 맞아야 한다.
set(CMAKE_C_FLAGS_RELEASE "-nologo -MT -O2 -Ob2 -DNDEBUG" CACHE STRING "whisper.cpp release flags (C)" FORCE)
set(CMAKE_CXX_FLAGS_RELEASE "-nologo -MT -O2 -Ob2 -DNDEBUG -EHsc -utf-8" CACHE STRING "whisper.cpp release flags (C++)" FORCE)
