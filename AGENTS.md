# Soletrando

- Run the Linux desktop with `rtk proxy cargo run --locked` from a graphical session.
- Run `rtk proxy cargo run --locked -- --preview-components` to inspect progress and recording states.
- Run `rtk proxy cargo fmt --all -- --check` and `rtk proxy cargo clippy --locked --all-targets -- -D warnings` before handing off Rust changes.
- For a Linux build with dependencies in a container, run `rtk proxy docker build -f Containerfile -t soletrando-build .`. Run the graphical app in the host desktop session.
- On macOS, run `rtk proxy bash scripts/package-macos.sh` with the Xcode Command Line Tools. Open the resulting `.app` to test microphone and accessibility permissions under the packaged bundle identifier.
- Build and lint the Android app with `rtk proxy bash android/build.sh`. The script runs Gradle in Docker and mounts the Android SDK read-only. Use platform 36 and build tools 35.0.0.
- Keep `Cargo.lock` under version control. Use GPUI Kit as the entry point for GPUI, its platform, and its components.
