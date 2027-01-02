# Third-party software

Unabridged is GPL-3.0 (see `LICENSE`). It
includes or builds on the following, each under its own license.

## Shipped in the app

| Component | License | Where |
| --- | --- | --- |
| [Sparkle](https://sparkle-project.org) 2.10.0, the update framework | MIT | Embedded in release builds as `Sparkle.framework`; its license is copied to `Contents/Resources/Sparkle-LICENSE` |
| [Allo](https://allo.joshpuckett.me) by Josh Puckett | SIL OFL 1.1 | `assets/fonts/allo` |
| [Literata](https://github.com/googlefonts/literata) | SIL OFL 1.1 | `assets/fonts/literata` |
| [Source Serif 4](https://github.com/adobe-fonts/source-serif) by Adobe | SIL OFL 1.1 | `assets/fonts/source-serif-4` |
| [Newsreader](https://github.com/productiontype/Newsreader) by Production Type | SIL OFL 1.1 | `assets/fonts/newsreader` |
| [Source Sans 3](https://github.com/adobe-fonts/source-sans) by Adobe | SIL OFL 1.1 | `assets/fonts/source-sans-3` |
| [Atkinson Hyperlegible Next](https://github.com/googlefonts/atkinson-hyperlegible-next-font) by Braille Institute | SIL OFL 1.1 | `assets/fonts/atkinson-hyperlegible-next` |
| [Lexend](https://github.com/googlefonts/lexend) | SIL OFL 1.1 | `assets/fonts/lexend` |
| [IBM Plex Sans](https://github.com/IBM/plex) by IBM, Linux only | SIL OFL 1.1 | `assets/fonts/ibm-plex-sans` |
| [Hugeicons](https://hugeicons.com) free set | MIT | `assets/icons` |
| Logos of [Hardcover](https://hardcover.app), [Literal](https://literal.club), [NeoDB](https://neodb.net) and [BookOrbit](https://github.com/bookorbit/bookorbit) | Belong to each of them | `android/app/src/main/res/drawable*/logo_*`, `assets/trackers` and `assets/icons/literal.svg`, to show which tracker is meant |
| Rust crates listed in `Cargo.lock` | Their own licenses, mostly MIT and/or Apache-2.0 | Compiled into the app |
| [whisper-rs](https://codeberg.org/tazz4843/whisper-rs) / [whisper.cpp](https://github.com/ggml-org/whisper.cpp) | Unlicense / MIT | Local speech inference |
| [TinyASR](https://github.com/dkaraush/tinyasr) by Telegram | Apache-2.0 | Reading language packs; its source is in `crates/tinyasr`, on Android too |
| [Silero VAD](https://github.com/snakers4/silero-vad) | MIT | Telling speech from silence; `crates/speech/assets/silero_vad.onnx.gz` |
| [Symphonia](https://github.com/pdeljanov/Symphonia) | MPL-2.0 | Audiobook decoding |

## Optional speech model

Read along can download the multilingual Whisper base model, quantised as
[`ggml-base-q8_0.bin`](https://huggingface.co/ggerganov/whisper.cpp/blob/main/ggml-base-q8_0.bin)
(81,768,585 bytes), converted from [OpenAI Whisper](https://github.com/openai/whisper)
(MIT). SHA-256: `c577b9a86e7e048a0b7eada054f4dd79a56bbfa911fbdacf900ac5b567cbb7d9`.
The model is downloaded only on request and can be removed in Settings.

## Optional language packs

Read along can download [TinyASR](https://github.com/dkaraush/tinyasr)'s language
packs by Telegram (Apache-2.0), trained mainly on
[YODAS v3](https://huggingface.co/datasets/espnet/yodas3) (CC BY 3.0). They come
from a pinned commit of its repository, with their checksums in
`crates/speech/src/packs.rs`. Each is downloaded only on request and can be
removed in Settings.

## Code derived from other projects

- **AAX key derivation** (`crates/audible/src/drm/aax.rs`) follows
  `mov_read_adrm` in [FFmpeg](https://ffmpeg.org)'s `libavformat/mov.c`
  (LGPL-2.1-or-later), as does AAXClean. The fixed key it uses was published
  by the FFmpeg developers.

## Protocol references

These were read to understand Audible's sign-in, licensing and download
protocol. No code from them is included; where a value such as a device
profile or user agent comes from them, the source comment says so.

- [mkb79/audible](https://github.com/mkb79/Audible) and
  [audible-cli](https://github.com/mkb79/audible-cli) (AGPL-3.0)
- [Libation](https://github.com/rmcrackan/Libation) and AAXClean (GPL-3.0)
