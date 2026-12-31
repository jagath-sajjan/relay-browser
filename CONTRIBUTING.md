# Contributing

Use Rust 1.92 or newer. Install Xcode Command Line Tools on macOS. Debian 13 needs `build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev`. On Windows use MSVC build tools, a Windows SDK and WebView2 Evergreen.

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --no-default-features
cargo run --locked
```

Run `cargo run --locked -- --fixture 4174` in another terminal to serve the included sample on a known port. Start with `cargo run --locked -- fixtures/express.relay` to review its session.

On Debian, install `python3-gi gir1.2-atspi-2.0 at-spi2-core dbus-x11 xvfb xauth openbox xdotool`. After `cargo build --locked`, run `python3 tests/desktop.py` as a regular user. This uses a private display, native dialogs and two ephemeral ports. It verifies recording, export, import and manual replay of the live failure.

Run `python3 scripts/package.py` for a local release archive. Windows packaging also requires `--sdk PATH` to the [WebView2 SDK 1.0.3800.47 package](https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.3800.47). macOS builds use ad hoc signing. Public distribution needs Developer ID signing and notarization.

Choose **Actions** then **Release builds** then **Run workflow** to test and download macOS and Linux builds for ARM64 and x86_64, Windows for x86_64, and `SHA256SUMS`. Pushing a tag matching the version in `Cargo.toml`, such as `v0.1.0`, also prepares a draft GitHub release. Review the files before publishing.

Keep changes focused, include a regression test and state the platforms you verified. Use synthetic local examples for bug reports. Keep personal sessions out of Git.

## Measurements

Run `cargo bench --locked --no-default-features --bench session` for median codec times over seven batches. Both directions include validation.

On macOS, run `cargo build --release --locked` and `swift scripts/startup.swift target/release/relay`. The script launches eight processes and measures time to the first visible window with a 5 ms polling interval. It reports the first launch and median of the next seven, plus idle RSS and CPU time for the host alone. The OS file cache is left intact.

Use `cargo build --timings` to inspect incremental builds. The dev profile keeps incremental compilation and line tables. Release uses thin LTO and strips debug information. Use the native linker unless measurements justify another toolchain.
