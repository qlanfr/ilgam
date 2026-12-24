fn main() {
    // 말소리 구간을 찾는 작은 모델(Silero VAD)이 있으면 앱에 넣는다. 파일은 scripts/get-vad-model.sh 로 받는다.
    // 없으면 그 기능 없이 빌드된다: 받아쓰기는 되지만 말이 없는 소리에서 엉뚱한 글이 나올 수 있다.
    // 배포용 빌드는 ILGAM_REQUIRE_VAD=1 을 주어, 파일이 없으면 빌드가 멈추게 한다.
    const VAD: &str = "resources/vad/ggml-silero-v5.1.2.bin";
    println!("cargo:rerun-if-changed=resources/vad");
    println!("cargo:rerun-if-env-changed=ILGAM_REQUIRE_VAD");
    println!("cargo:rustc-check-cfg=cfg(ilgam_vad)");
    if std::path::Path::new(VAD).is_file() {
        println!("cargo:rustc-cfg=ilgam_vad");
    } else if std::env::var_os("ILGAM_REQUIRE_VAD").is_some() {
        panic!("말소리 감지 모델이 없습니다. 먼저 bash scripts/get-vad-model.sh 를 실행하세요.");
    } else {
        println!("cargo:warning=말소리 감지 모델이 없어 그 기능 없이 빌드합니다. bash scripts/get-vad-model.sh 로 받을 수 있습니다.");
    }
    tauri_build::build()
}
