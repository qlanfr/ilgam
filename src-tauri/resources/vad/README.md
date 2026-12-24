# 말소리 감지 모델

`bash scripts/get-vad-model.sh` 를 실행하면 이 폴더에 `ggml-silero-v5.1.2.bin`(약 0.9MB)이 생깁니다.
이 파일이 있으면 빌드할 때 앱에 함께 들어가서, 이 컴퓨터용 받아쓰기가 말소리가 있는 소리만 받아 적습니다.
없어도 빌드는 되지만, 말이 없는 소리에서 Whisper가 "감사합니다." 같은 글을 지어낼 수 있습니다.

모델은 [Silero VAD](https://github.com/snakers4/silero-vad)(MIT)를 whisper.cpp 형식으로 바꾼 것이고,
[huggingface.co/ggml-org/whisper-vad](https://huggingface.co/ggml-org/whisper-vad)에서 받습니다. 저장소에는 올리지 않습니다.
