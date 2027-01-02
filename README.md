<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/icon-dark.png">
    <img src="docs/media/icon-light.png" alt="Unabridged app icon" width="112">
  </picture>
</p>

<h1 align="center">Unabridged</h1>

<p align="center">
  A native Audible and Audiobookshelf client for Mac, Windows, Linux and Android.<br>
  All your audiobooks in one fast app. Free and open source.
</p>

<p align="center">
  <a href="https://unabridged.cc">Website</a> ·
  <a href="#install">Install</a> ·
  <a href="#features">Features</a> ·
  <a href="#build-from-source">Build from source</a>
</p>

<p align="center">
  <a href="#macos"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/buttons/macos-dark.svg"><img src="docs/media/buttons/macos-light.svg" alt="Install on macOS" width="111" height="42"></picture></a>
  <a href="#windows"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/buttons/windows-dark.svg"><img src="docs/media/buttons/windows-light.svg" alt="Install on Windows" width="125" height="42"></picture></a>
  <a href="#linux"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/buttons/linux-dark.svg"><img src="docs/media/buttons/linux-light.svg" alt="Install on Linux" width="100" height="42"></picture></a>
  <a href="#android"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/buttons/android-dark.svg"><img src="docs/media/buttons/android-light.svg" alt="Install on Android" width="116" height="42"></picture></a>
</p>

<p align="center">
  <a href="https://buymeacoffee.com/hkvk"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/buttons/coffee-dark.svg"><img src="docs/media/buttons/coffee-light.svg" alt="Buy me a coffee" width="174" height="42"></picture></a>
  <a href="https://github.com/sponsors/hk-vk"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/buttons/sponsor-dark.svg"><img src="docs/media/buttons/sponsor-light.svg" alt="Sponsor on GitHub" width="117" height="42"></picture></a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/hero-dark.webp">
    <img src="docs/media/hero-light.webp" alt="Unabridged on a computer, reading along with Treasure Island, and on an Android phone, showing the same book on Home" width="860">
  </picture>
</p>

Unabridged plays the Audible books you own, the books on your Audiobookshelf
server and your own audiobook files, with offline downloads, a chapter-first
player and read along. Your place in Audible and Audiobookshelf books stays in
sync between your computer and your phone.

For macOS 14 or later on Apple silicon, Windows 10 and 11, Linux, and Android 8
or later.

## Features

**One-click sign-in with Amazon.** Pick your Audible store, sign in with Amazon
in your browser, and your whole library comes in. No passwords pass through
the app.

**Your Audiobookshelf server.** Connect it with its address and your account,
then stream or download your books. Your place syncs with the server, and read
along works there too.

**Your own audiobook files.** Drop in MP3, M4B, M4A, AAC, WAV, FLAC or
AIFF files, or a whole folder, and listen to them beside your Audible books.
You don't need an Audible account to use them.

**A player built around the book.** Each book's player takes its colour from the
cover. Chapters, speeds from 0.75× to 2.5×, a sleep timer and bookmarks.

**Read along.** An on-device transcript follows the narration line by line.
Click a line you missed to jump back to it. It reads more than 70 languages and
picks the engine for each book: Apple’s built-in speech recognition where that
is best (macOS 26), and otherwise a language pack of 30 to 40 MB that you
download once. Whisper models are there too, for those who prefer them.
Transcription stays on your device.

**Your reading font.** Six reading fonts are built in, or use any font on your
computer, one from Google Fonts, or a font file.

**A mini player that floats.** Keep listening in a small window above your other
apps.

**See where you are.** Progress on every cover, and every book in progress with
what's left and where you last listened.

**Stream or download.** Play any book straight away, or download it to listen
offline. Either way, pick up where you left off on your phone.

**Show what you're listening to on Discord.** Your book, chapter and live
progress on your profile, if you turn it on.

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

<a name="android"></a>

### <img src="docs/media/platforms/android.svg" width="18" height="18" alt=""> Android

Needs Android 8.0 (API 26) or later. Download the signed APK from
[unabridged.cc](https://unabridged.cc) or the latest `android-v*` release on
[Releases](https://github.com/hk-vk/unabridged/releases):

- `Unabridged-<version>-android-arm64.apk` for modern 64-bit phones (most devices).
- `Unabridged-<version>-android-armv7.apk` for older 32-bit phones.

Updates check for new `android-v*` releases independently of desktop and install
in-app after that.

## Privacy

Unabridged talks to Amazon and Audible, or your own Audiobookshelf server, for
your books. Apart from that it only checks GitHub for updates, downloads a
speech model from GitHub or Hugging Face when you ask read along to, and, when you choose
Send Feedback in Settings, sends your message to the Unabridged website, which
files it in a private GitHub repository. After that it checks the website for
replies, using a random code that came back with your message; what you sent and
the replies are kept on your device. If an audiobook file you add has no cover, its title and author are sent to Open Library and Google Books to find
one. If you add a read along font by name or link, it's downloaded once from
Google Fonts or the address you gave. There are no analytics. Your sign-in
stays on your device, and read along transcribes on your device too.

The reading log is off until you connect a book tracker in Settings. From then on
that tracker hears the title of each book you listen to, how far you are and when
you finish. Its sign-in stays on your device: encrypted on your phone, and on a
computer in a file in your own user folder. You can choose what is sent and switch
single books off, and Disconnect ends it. Literal has no sign-in page for apps, so
you type its password into Unabridged, which sends it only to Literal and doesn't
keep it.

Discord sharing is off until you turn it on in Settings. While it's on, Discord
gets the title, author, cover, chapter and progress of the book you're playing,
with a link to its page on Audible if it's from there and one to the Unabridged
website that carries the title and author. If the book has no cover online, its
title and author are sent to Apple and Open Library to find one. For your own
files without tags, the title is the file or folder name. Hide a single book
from its right-click menu. Disconnect signs Unabridged out of your Discord
account.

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

Copyright (c) 2026 Harikrishnan V K. Unabridged is licensed under the
[GNU General Public License v3.0](LICENSE): you can use, change and share it,
and if you share a changed version, you share its code under the same license.
Releases up to 0.5.3, and Android 0.1.0, stay under MIT or Apache-2.0.

Bundled fonts, icons and libraries keep their own licenses; see
[THIRD-PARTY.md](THIRD-PARTY.md).

<sub>Not made, endorsed or supported by Audible, Amazon or Audiobookshelf.
"Audible" is a trademark of Audible, Inc. Books shown are made up.</sub>
