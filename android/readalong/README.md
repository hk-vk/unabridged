# Read along, the engine
Turns a book's narration into text with times, on the phone. No audio leaves it.

So far this holds the parts needed to measure speed: `AudioReader` decodes a piece of a file, `Transcriber` turns it into lines and words. Whether the rest gets built depends on what the phone manages.

## What can do it
Checked on 2026-12-28 against each project's own documentation. Speeds are still to be measured.

| | From a file | Times | Languages | Android | Download |
|---|---|---|---|---|---|
| [Parakeet 110M](https://huggingface.co/handy-computer/parakeet-tdt_ctc-110m-gguf) | yes | words | English | any arm64 | 135 MB |
| [Parakeet Ultra](https://huggingface.co/handy-computer/parakeet-ultra-gguf) | yes | words | 25 European | any arm64 | 486 to 740 MB |
| [Whisper small](https://huggingface.co/handy-computer/whisper-small-gguf) | yes | lines | 99 | any arm64 | 270 MB |
| [ML Kit speech recognition](https://developers.google.com/ml-kit/genai/speech-recognition/android) (beta) | yes | words only for a live stream fed at normal speed, not for files | 15, or 21 on newest phones | 12 and later | by Google |
| [SpeechRecognizer](https://developer.android.com/reference/android/speech/SpeechRecognizer) | 13 and later, if the phone's recognizer supports it | words from 14 | the phone's | see left | by the phone |

- **ML Kit** can't give word times ahead of the narration.
- **SpeechRecognizer** needs the microphone permission, and its documentation says it isn't meant for continuous recognition.
- **The first three** run through [transcribe.cpp](https://github.com/anomalyco/transcribe.cpp), so one library covers them. It is MIT, as is ggml inside it. Desktop runs Whisper through whisper.cpp, which is built on ggml too. Whisper's lines are enough for read along: desktop shares a line's time out over its words.
- **Weights:** both Parakeets are CC BY 4.0, so the app must credit NVIDIA, and Moondream for Ultra. Whisper's are MIT from OpenAI; the converted file says Apache 2.0.

The likely choice is Parakeet 110M for English and one of the other two for the rest. The idea of Parakeet through transcribe.cpp comes from [Hex](https://github.com/anomalyco/hex) (MIT); no code was copied.

The engine is built twice: `Plain` for any arm64 processor and `DotProduct` for those with faster eight-bit arithmetic. There is no third build for i8mm, because ggml leaves out tinyBLAS there and transcribe.cpp measured that as slower.

## Measuring speed
Put a clip and the models in one folder on the computer:

```sh
curl -L https://www.gutenberg.org/cache/epub/11/pg11.txt | sed -n 62,142p | tr -d '_\r' > text.txt
say -v Daniel -f text.txt -o clip.aiff
afconvert -f m4af -d aac@44100 -b 64000 clip.aiff clip.m4a
curl -LO https://huggingface.co/handy-computer/parakeet-tdt_ctc-110m-gguf/resolve/main/parakeet-tdt_ctc-110m-Q8_0.gguf
curl -LO https://huggingface.co/handy-computer/parakeet-ultra-gguf/resolve/main/parakeet-ultra-Q4_K_M.gguf
curl -LO https://huggingface.co/handy-computer/whisper-small-gguf/resolve/main/whisper-small-Q8_0.gguf
```

Then, from that folder, with `android/` built by `./gradlew :readalong:assembleDebugAndroidTest`:

```sh
adb install -r -t <android>/readalong/build/outputs/apk/androidTest/debug/readalong-debug-androidTest.apk
adb shell mkdir -p /data/local/tmp/readalong
adb push clip.m4a *.gguf /data/local/tmp/readalong/

measure() {  # model, kernels, threads
  adb shell am instrument -w -e class io.github.hkvk.unabridged.readalong.engine.SpeedTest \
    -e clip /data/local/tmp/readalong/clip.m4a -e model "/data/local/tmp/readalong/$1" -e kernels "$2" -e threads "$3" \
    io.github.hkvk.unabridged.readalong.engine.test/androidx.test.runner.AndroidJUnitRunner
}
measure parakeet-tdt_ctc-110m-Q8_0.gguf DotProduct 4
measure parakeet-tdt_ctc-110m-Q8_0.gguf DotProduct 2
measure parakeet-tdt_ctc-110m-Q8_0.gguf Plain 4
measure parakeet-ultra-Q4_K_M.gguf DotProduct 4
measure whisper-small-Q8_0.gguf DotProduct 4
```

Each run prints what it found. The same lines are kept on the phone until the test is uninstalled:
`adb shell run-as io.github.hkvk.unabridged.readalong.engine.test cat files/speed.txt`. They say whether the screen was on, since a locked phone may be much slower.

It has no screen, makes no sound and doesn't use the microphone. A foreground service keeps Android from freezing it. Without a model and a clip the test is skipped, which `am instrument` still reports as OK. Add `-e rounds 5` to go over the clip five times and see whether heat slows it down.

Afterwards:

```sh
adb uninstall io.github.hkvk.unabridged.readalong.engine.test
adb shell rm -r /data/local/tmp/readalong
```
