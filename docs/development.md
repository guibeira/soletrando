# Develop Soletrando

[← Back to Soletrando](../README.md) · [Releasing](releasing.md)

## Desktop

Linux x86-64 with glibc and macOS 13+ (Apple Silicon and Intel) share a Rust/GPUI Kit interface. On Linux, install the build prerequisites in `Containerfile` and runtime prerequisites in the [installation guide](installation.md), then run from a graphical session:

```sh
cargo run --locked
cargo run --locked -- --preview-components
```

Use a Rust toolchain compatible with the pinned dependencies (the release Linux image uses Rust 1.100). For a container build, run `docker build -f Containerfile -t soletrando-build .`.

On macOS, install Rust and Xcode Command Line Tools. To produce the app bundle and ZIP in `dist/`:

```sh
bash scripts/package-macos.sh
```

Use the same Developer ID identity across releases via `SOLETRANDO_CODESIGN_IDENTITY`. Without it, the script produces an ad hoc test build. Check microphone and accessibility permissions using the packaged app.

## Smartphone

See the [smartphone guide](../android/README.md) for the SDK, Gradle build, lint, and tests.

## Verify

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python3 -B -m unittest discover -s scripts -p test_gnome_right_ctrl.py
python3 -B -m unittest discover -s scripts -p test_release_version.py
```

The integration test with the real engine downloads pinned release binaries and Whisper Tiny to an isolated directory. Provide a short 16 kHz mono PCM16 WAV containing Portuguese speech:

```sh
SOLETRANDO_TEST_WAV=/path/to/sample.wav cargo test --locked published_voice_installs_and_transcribes_through_iii -- --ignored
```

After starting Soletrando in a graphical Wayland session, test the portal identity without assigning a key:

```sh
cargo test --locked portal_accepts_soletrando_application_id -- --ignored
```

## Design and screenshots

The editable OpenPencil document is [`design/soletrando.fig`](https://github.com/guibeira/soletrando/blob/main/design/soletrando.fig). The README images combine captures of the packaged desktop app using an isolated profile and a labeled design preview with illustrative addresses. Do not include account details, recordings, private network addresses, or credentials in screenshots.

Report bugs via [GitHub Issues](https://github.com/guibeira/soletrando/issues).
