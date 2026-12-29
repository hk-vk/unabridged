# Audible on Android

The app's Audible half: a small Kotlin API over the Rust client in
`crates/audible`, which `crates/audible-android` exposes through UniFFI.

## Building

Gradle builds the Rust library and its Kotlin bindings from source, for
arm64-v8a. It needs Rust with the Android target, `cargo-ndk`, and NDK
27.3.13750724:

    rustup target add aarch64-linux-android
    cargo install cargo-ndk --version 4.1.2 --locked

`./gradlew :audible:connectedDebugAndroidTest` runs the tests on a device
against a mock server. Debug builds carry the `mock-server` switch those tests
use; release builds don't have it. The download tests put an empty screen in
front, and refuse to run anywhere but in this module's own test app.
`./gradlew :audible:testDebugUnitTest` runs the rules that need no device.

## What the app needs

- `implementation(project(":audible"))`, and `ndk { abiFilters += "arm64-v8a" }`
  in `defaultConfig`, or a phone of another kind would install an app without
  the library.
- `Audible.get(context)` anywhere. It is one object for the whole process and
  loads in the background.
- `audible.library.refresh()` when the app comes to the front.
- `MainActivity` as the launcher activity with `singleTask`, as it is now.
  Finishing a sign-in starts it again, which closes the browser tab above it.

Everything in `audible.bridge` is generated. Use the classes next to it instead.

## Signing in

`startSignIn` opens Amazon's page in the person's own browser, as the desktop
app does, so this app never sees the password. Amazon ends on
`www.amazon.…/ap/maplanding`, a page that doesn't exist, on a site we can't
claim links for. So the browser tab has a bar saying "Page not found? Tap to
finish signing in" and a tick at the top; pressing either has the browser hand
over the page's address. Browsers without such buttons leave one way: copy the
address and paste it into the app, which calls `finishSignIn`.

After `Problem.Offline` or `Problem.Busy`, `retrySignIn` finishes with the same
address, which is held in memory only. `Problem.NoBrowser` means nothing on the
phone can open the page.

When a call fails with `Problem.SignedOut`, Audible no longer accepts the
sign-in: offer signing in again, which is `signOut()` and then `startSignIn`.

## Downloading

`audible.downloads.all` says where every download is, by ASIN. Call `start` for
a tap, while the app shows: Android only then lets a transfer run until it is
done. `start` also goes on with a paused one, `pause` keeps what was fetched,
and `delete` takes everything of the book off the phone. Two run at a time, and
the rest wait their turn.

Each download is an Android job with its own notification, so it goes on when
the app is closed. Before Android 14 the job is stopped now and then and picked
up again. A restart of the phone leaves a download paused.

- Without a connection it is `Waiting`, and tries again by itself. It does the
  same when Audible is busy, or when the file's address ran out, and gives up
  after five times in a row.
- Everything else is `Paused` with the `Problem` to show. It keeps 200 MB of the
  phone free, and needs room for the book twice while it makes it playable.
- `Done` means `<asin>.m4b` is whole. It gets that name only when it is.

## Playing

Every book can be played, downloaded or not. `playable(book)` gives the address, the exact length and the chapters. The
address is `audible:<asin>` and never changes; give the player
`dataSources(others)` to open it. The length and chapters are kept with the
download, so this works offline. When they can't be had, a downloaded book is one
long chapter until the app starts again and asks for them.

A book that isn't on the phone is read from Audible as it plays. Call
`openStream(book)` first: nothing in the library says that Audible will refuse a
book, so this asks, and throws the `Problem` to show. A problem later on is an
`AudibleException` among the causes of the player's error. What was heard of the
last three books is kept in `cacheDir/audible/<account>/`, but starting to stream
still needs a connection.

A book deleted while it plays can still be read by a player that has it open, so
stop the player when its download is gone.

## Places and finished marks

`audible.listening` keeps the listener's place the same on all their devices.
Call `heard(asin, position)` every few seconds while a book plays, and with
`now = true` on a pause or a jump. It is on the phone at once, and goes to
Audible every half a minute, as on the desktop. What can't be sent stays on the
phone and goes out with the next place, when there is a network again, or when
the app next starts.

Before a place is sent, Audible is asked for its own. One that didn't come from
here, and is more than 30 seconds away, is another device's. Then nothing is
sent, and `elsewhere` has the book until `goThere` or `stay`. It doesn't matter
which place is further or later. Unlike the desktop, which moves a paused book by
itself, the listener is always asked. The one exception is a book never heard
here, which `takeOver` starts from the other device's place. Audible says when it
got a place, but not from which device.

`library.setFinished` marks a book here at once, and on Audible with the same
kind of queue.

Bookmarks aren't Audible's: the desktop app keeps its own on the computer.

## The store

`audible.catalogue` has Explore, New releases, a genre's books, search and the
details of any book. Apart from `search`, each is a flow that gives what was kept
from last time and then, if that is over an hour old, what is new. So a page
opens at once and offline, and the flow throws only when there is nothing to
show. New releases come in every language: start with `Explore.language`, and
offer `languagesOf(books, chosen)`.

Books in lists already have their details. `details(asin)` is for the listener's
own books, and the only way to know that one `hasPdf`. `companionPdf` fetches it.

## What is kept, and where

- The sign-in is one file in `noBackupFilesDir`, encrypted with an AES key from
  the Android Keystore. An attempt still in the browser is kept the same way for
  an hour at most. Signing out deletes both and takes the phone off the
  account's devices.
- The library, downloads, chapters, places, marks, PDFs and what the store said
  are in `filesDir/audible/<account>/`, and
  covers in `filesDir/audible/covers/`. They stay after signing out, and
  downloads and
  unsent places are back when the same account signs in.

## Licences to list in the app

UniFFI (MPL-2.0, used unmodified) and JNA (used under its Apache-2.0 option),
besides the Rust crates and AndroidX.
