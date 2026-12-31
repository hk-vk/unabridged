# Read along, the engine
Turns a book's narration into text with times, on the phone. No audio leaves it.

## Using it
```kotlin
val engine = ReadAlongEngine(context, scope, extractors, dataSources)

engine.models.choices(language) // all that can read it, the first choice first, each Missing, Downloading or Ready
choose(choices)                 // what to read it with now; offered(choices) is what to let the listener pick from
engine.models.download(model)   // goes on where it stopped, and checks the file
engine.models.delete(model)

val narration = Narration(book.id, SpokenLanguage.English, listOf(Narration.Part(uri, lengthMs)), chapterStarts)
engine.follow(narration, needsPhone) { withContext(Dispatchers.Main) { player.positionMs } }.collect { (text, rest, problem) -> … }

engine.forget(book.id)                  // deletes a book's text
```

- **Give it the player's extractors, and sources that open what it plays.** The times then agree with the player's. For Audible books use `quietDataSources`: it shares the player's open stream and kept audio, and leaves the player's own fetching alone.
- **Mark a streamed book as `streamed`.** On metered data its text then stays only 2 minutes ahead. A later download has the same text, as long as the ID and the length are the same.
- **`follow` works only while it is collected,** and only once the model is `Ready`.
- **`problem` is set when the audio or the model can't be read,** for example without a connection. The text so far stays, and it tries again by itself after 5 seconds, then less often, up to once a minute.
- **`needsPhone` is a flow that says when the player needs the connection or the processor.** The engine then stops at once, and does that piece again later. It also runs at low priority with two threads, because a test with four made a stream stall.
- **Text can have gaps.** It starts at the listener's place. Once there is enough ahead, it fills in the chapter up to there, except for a streamed book. Ask `text.covers(position)` before showing `text.lineAt(position)` as the spoken line.
- **`rest` says why it paused** when it isn't yet far enough ahead: low battery, a hot phone, a dark screen or too little free memory for the model.

In the app, `readalong/ReadAlongs.kt` does all of this, and only while the listener has read along open on the screen.

## How it works
It takes 30 seconds at a time (20 for the first piece, and at most 15 in English on phones with 4 GB of memory or less), cut at pauses in the speech, and saves each piece as a line in a file. After a restart it goes on from there. On battery it writes 10 minutes ahead, then rests until 3 are left, and once a minute is ready it rests as long as it works. While charging it writes 30 minutes ahead. A phone that is getting warm gets 2. After a jump it starts at the new place and leaves out what lies between. `Plan.kt` has the numbers.

## What can do it
Checked on 2026-12-28 against each project's own documentation.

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

**Chosen:** Parakeet 110M with 2 threads for English, and a TinyASR language pack for the rest. Whisper small, also with 2, still reads Catalan, which has no pack, and the languages it read before for whoever has downloaded it. Ultra is left out: it was slower and is a much larger download.

**Language packs** come from [TinyASR](https://github.com/dkaraush/tinyasr) and run through `crates/speech`, the Rust library desktop uses too. One is 30 to 40 MB, reads one language or a few, and times each word. `SpokenLanguage.models` lists what can read a language, the first choice first, and `choose` in `SpeechModels.kt` picks one: a model that is on the phone before one that isn't. With none there, the listener picks from `offered`, with the first marked as recommended. A phone with little memory is recommended the pack for English too. Their speed on a phone has not been measured here yet: `SpeedTest` takes an unpacked `.tzf` file as its `model`, with a clip in English.

Totals from the first runs on one phone, for a clip of 273 seconds read by a computer voice, with loading and decoding included:

| | Threads | Seconds |
|---|---|---|
| Parakeet 110M | 2 | 21 |
| Parakeet 110M, `Plain` | 4 | 26 |
| Parakeet Ultra | 4 | 62 |
| Whisper small | 4 | 120 |
| Parakeet 110M | 4 | 223, with the phone locked for at least part of it |

With the screen on, unplugged and cool, Parakeet 110M with 2 threads takes 18 seconds without loading: 14.8 times as fast as the narration, at most 747 MB of memory and times for every word. Whisper small with 4 threads is 2.9 times as fast as the narration, needs 569 MB and gives times for lines only. With 2 threads it has not been measured.

Whether a locked phone really is that slow is still being measured.

The idea of Parakeet through transcribe.cpp comes from [Hex](https://github.com/anomalyco/hex) (MIT); no code was copied.

Shorter pieces take less memory. Measured on a computer with `Plain` and 2 threads, the engine's own memory at its peak, without the model's file, and the share of words it got wrong:

| | 30 seconds | 15 seconds | 10 seconds |
|---|---|---|---|
| Parakeet 110M | 241 MB, 2.2 % | 157 MB, 2.1 % | 139 MB, 3.3 % |
| Whisper small | 143 MB, 3.1 % | 142 MB, 11.4 % | |

A build for 32-bit phones (`-Pabi=armeabi-v7a`) has only `Plain`. Its speed has not been measured.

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
