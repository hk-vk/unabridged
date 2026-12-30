# TinyASR

The speech recognizer read along uses for language packs, by Telegram, under
the Apache License 2.0 (`LICENSE`).

Copied from [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) at
`c2e03f26442ab2e4b9e14c3919a85eede2f86d84`. Two things differ from the original:

- `src/lib.rs` starts with an `allow`, so this app's lints leave it alone.
- The C interface (`ffi.rs`, `no_std_runtime.rs`) is left out. `crates/speech`
  uses it from Rust.

To update: copy `src/` over, make those two changes again, and update the packs
in `crates/speech/src/packs.rs` from the same commit.
