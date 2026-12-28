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
use; release builds don't have it.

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

When a call fails with `Problem.SignedOut`, Audible no longer accepts the
sign-in: offer signing in again, which is `signOut()` and then `startSignIn`.

## What is kept, and where

- The sign-in is one file in `noBackupFilesDir`, encrypted with an AES key from
  the Android Keystore. An attempt still in the browser is kept the same way for
  an hour at most. Signing out deletes both and takes the phone off the
  account's devices.
- The library is in `filesDir/audible/<account>/`, and covers in
  `filesDir/audible/covers/`. They stay after signing out.

## Licences to list in the app

UniFFI (MPL-2.0, used unmodified) and JNA (used under its Apache-2.0 option),
besides the Rust crates and AndroidX.
