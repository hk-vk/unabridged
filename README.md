<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/icon-dark.png">
    <img src="docs/media/icon-light.png" alt="Unabridged app icon" width="112">
  </picture>
</p>

<h1 align="center">Unabridged</h1>

<p align="center">
  A better Audible client for Mac, Windows and Linux.<br>
  Your whole Audible library in a fast, native app.
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#features">Features</a> ·
  <a href="#build-from-source">Build from source</a>
</p>

<p align="center">
  <a href="https://github.com/sponsors/hk-vk"><img src="https://img.shields.io/github/sponsors/hk-vk?label=Sponsor&logo=GitHub&color=ea4aaa" alt="Sponsor on GitHub"></a>
</p>

<p align="center">
  <a href="#macos"><img src="docs/media/platforms/apple.svg" width="14" height="14" alt=""> macOS</a> ·
  <a href="#windows"><img src="docs/media/platforms/windows.svg" width="14" height="14" alt=""> Windows</a> ·
  <a href="#linux"><img src="docs/media/platforms/linux.svg" width="14" height="14" alt=""> Linux</a>
</p>

<p align="center">
  <img src="docs/media/library.jpg" alt="The Unabridged library: Long Winter Light to continue at 62%, with the books you're still listening to below" width="760">
</p>

On a Mac, Audible's app is its iPhone and iPad app. Unabridged is a real Mac app
for the Audible library you already own: offline downloads, a chapter-first
player, read along and a floating mini player, with your place synced to your
phone.

Free and open source, for macOS 14 or later on Apple silicon, Windows 10 and 11,
and Linux.

## Features

**One-click sign-in with Amazon.** Pick your Audible store, sign in with Amazon
in your browser, and your whole library comes in. No passwords pass through
the app.

**A player built around the book.** Each book's player takes its colour from the
cover. Chapters, speeds from 0.75× to 2.5×, a sleep timer and bookmarks.

**Read along.** An on-device transcript follows the narration line by line.
Click a line you missed to jump back to it. macOS 26 uses Apple’s built-in
speech recognition. macOS 14 and 15, and languages it doesn’t handle, use an
open Whisper model you download once: most accurate (575 MB) or smaller
(265 MB). Transcription stays on your Mac.

**A mini player that floats.** Keep listening in a small window above your other
apps.

**See where you are.** Progress on every cover, and every book in progress with
what's left and where you last listened.

**Stream or download.** Play any book straight away, or download it to listen
offline. Either way, pick up where you left off on your phone.

**Your own audiobook files, on a Mac.** Drop in MP3, M4B, M4A, AAC, WAV, FLAC or
AIFF files, or a whole folder, and listen to them beside your Audible books.
You don't need an Audible account to use them.

<table>
  <tr>
    <td width="33%"><img src="docs/media/read-along.jpg" alt="Read along: the line being narrated is bright, the lines around it dimmed"></td>
    <td width="33%"><img src="docs/media/mini-player.jpg" alt="The mini player with read along, floating over a notes window"></td>
    <td width="33%"><img src="docs/media/in-progress.jpg" alt="In progress: each book with its percentage, time left and the device it was last played on"></td>
  </tr>
  <tr>
    <td align="center">Read along</td>
    <td align="center">Mini player</td>
    <td align="center">In progress</td>
  </tr>
</table>

## Install

<a name="macos"></a>

### <img src="docs/media/platforms/apple.svg" width="18" height="18" alt=""> macOS

Needs Apple silicon and macOS 14 or later. With [Homebrew](https://brew.sh):

```sh
brew install --cask hk-vk/tap/unabridged
```

Or without Homebrew, in Terminal:

```sh
curl -fsSL https://github.com/hk-vk/unabridged/releases/latest/download/install.sh | sh
```

Or download the zip from [Releases](https://github.com/hk-vk/unabridged/releases)
and move Unabridged to Applications. It isn't notarized, so the first time you
open a downloaded copy, click **Open Anyway** in System Settings → Privacy &
Security. Updates install themselves after that.

<a name="windows"></a>

### <img src="docs/media/platforms/windows.svg" width="18" height="18" alt=""> Windows

Needs Windows 10 or 11 (64-bit). In PowerShell, no admin rights needed:

```powershell
powershell -ExecutionPolicy ByPass -c "irm https://github.com/hk-vk/unabridged/releases/latest/download/install.ps1 | iex"
```

Or download `Unabridged-<version>-windows-x64-setup.exe` from
[Releases](https://github.com/hk-vk/unabridged/releases). It isn't code-signed
yet, so SmartScreen asks first: click **More info**, then **Run anyway**.
Either way Unabridged installs for your account only, appears in the Start
menu and in Settings → Apps, and updates itself.

<a name="linux"></a>

### <img src="docs/media/platforms/linux.svg" width="18" height="18" alt=""> Linux

Works on most current 64-bit distributions: Ubuntu 22.04 or later (and Mint,
Pop!_OS, elementary), Debian 12+, Fedora 36+, and rolling releases like Arch.
In a terminal:

```sh
curl -fsSL https://github.com/hk-vk/unabridged/releases/latest/download/install.sh | sh
```

It installs into `~/.local` without `sudo`, adds Unabridged to your apps menu,
and updates itself. Audible books are AAC, which GStreamer plays with its libav
plugin; the installer says if it's missing:

```sh
sudo apt install gstreamer1.0-plugins-good gstreamer1.0-libav   # Ubuntu, Debian
sudo dnf install gstreamer1-plugins-good gstreamer1-plugin-libav # Fedora
sudo pacman -S gst-plugins-good gst-libav                        # Arch
```

On any platform, running the install line again reinstalls the latest version.

## Privacy

Unabridged talks to Amazon and Audible for your books. Apart from that it only
checks GitHub for updates, downloads a speech model from Hugging Face if read
along uses Whisper, and, when you choose Send Feedback in Settings, sends your
message to the Unabridged website, which files it in a private GitHub
repository. On a Mac, if an audiobook file you add has no cover, its title and
author are sent to Open Library and Google Books to find one. There are no
analytics. Your sign-in stays on your computer, and
read along transcribes on your computer too.

Downloads are unlocked with your own account's keys so they play offline. Use
it only for books you've bought.

## Build from source

```sh
cargo run -p better-audible    # needs rustup and Xcode 26 or later
```

Releases: [docs/releasing.md](docs/releasing.md).

## Acknowledgments

- [mkb79/Audible](https://github.com/mkb79/Audible) and
  [audible-cli](https://github.com/mkb79/audible-cli), the reference for how
  Audible's sign-in and API work.

## License

MIT or Apache-2.0, at your option. Bundled fonts, icons and libraries keep
their own licenses; see [THIRD-PARTY.md](THIRD-PARTY.md).

<sub>Not made, endorsed or supported by Audible or Amazon. "Audible" is a
trademark of Audible, Inc. Books shown are made up.</sub>
