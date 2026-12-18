<div align="center">
  <img src="assets/soletrando-1024.png" width="100" alt="Soletrando logo" />
  <h1>Soletrando</h1>
  <p><strong>Your voice. On every screen.</strong></p>
  <p>Speak naturally. Type effortlessly. Choose where your voice is processed.</p>
  <p>
    <a href="https://github.com/guibeira/soletrando/releases"><img alt="Releases" src="https://img.shields.io/github/v/release/guibeira/soletrando?include_prereleases&label=release" /></a>
    <img alt="macOS 13+" src="https://img.shields.io/badge/macOS-13%2B-black?logo=apple" />
    <img alt="Linux x86-64" src="https://img.shields.io/badge/Linux-x86__64-yellow?logo=linux&logoColor=black" />
    <img alt="Smartphone APK" src="https://img.shields.io/badge/Smartphone-APK-green" />
    <img alt="Built with Rust" src="https://img.shields.io/badge/Built_with-Rust-orange?logo=rust" />
  </p>
  <p><a href="https://github.com/guibeira/soletrando/releases"><strong>Download</strong></a> • <a href="#getting-started">Getting started</a> • <a href="docs/configuration.md">Configuration</a> • <a href="https://github.com/guibeira/soletrando/issues">Report an issue</a></p>
</div>

Soletrando is a voice-to-text application for your desktop and smartphone. Dictate messages, emails, documents, and notes using Whisper-powered speech recognition. Run your speech engine on your computer, connect to another machine on your network, or use iii Cloud.

<div align="center">
  <img src="docs/images/desktop-setup.webp" alt="Soletrando desktop: choose where your voice is processed" width="860" />
</div>

## Download

Choose the installer for your device on the [Releases page](https://github.com/guibeira/soletrando/releases). The table links to the first preview, `v0.0.1`.

| Platform | Installer |
| :--- | :--- |
| macOS — Apple Silicon (M-series) | [Download ZIP](https://github.com/guibeira/soletrando/releases/download/v0.0.1/Soletrando-0.0.1-macos-arm64.zip) |
| macOS — Intel | [Download ZIP](https://github.com/guibeira/soletrando/releases/download/v0.0.1/Soletrando-0.0.1-macos-x86_64.zip) |
| Linux — Debian / Ubuntu (x86-64) | [Download DEB](https://github.com/guibeira/soletrando/releases/download/v0.0.1/Soletrando-0.0.1-linux-amd64.deb) |
| Linux — Portable (x86-64) | [Download TAR.GZ](https://github.com/guibeira/soletrando/releases/download/v0.0.1/Soletrando-0.0.1-linux-x86_64.tar.gz) |
| Smartphone — APK-compatible devices | [Download signed APK](https://github.com/guibeira/soletrando/releases/download/v0.0.1/Soletrando-0.0.1-smartphone.apk) |

> Soletrando is currently in preview. Mac builds use ad hoc signing and are not notarized. The smartphone release is an APK; there is no iOS release yet. See the [installation guide](docs/installation.md) for compatibility, permissions, and verification.

## Why Soletrando?

- **Speak instead of typing.** Dictate directly into supported text fields in your favorite applications.
- **Your engine, your choice.** Process speech locally, on another computer, or in iii Cloud.
- **One engine, multiple devices.** Connect your smartphone to a reachable speech engine with a QR code.
- **Flexible shortcuts.** Hold to talk or press to toggle recording; shortcut configuration depends on the desktop environment.
- **Whisper-powered transcription.** Select your language and a recognition model from the engine's catalog.
- **A native experience.** Desktop settings, a floating recording indicator, and an optional smartphone microphone overlay.

## How it works

| 1 · Press | 2 · Speak | 3 · Release | 4 · Done |
| :--- | :--- | :--- | :--- |
| Activate your shortcut | Dictate naturally | Finish recording | Text appears in the focused field |

In toggle mode, press the shortcut again to finish recording. On your smartphone, tap the floating microphone and confirm the recording to insert your text.

<div align="center">
  <img src="docs/images/recording-states.webp" alt="Live Soletrando component preview: floating recording indicator states" width="730" />
  <p><em>Recording indicator component preview.</em></p>
</div>

## Choose where your voice is processed

| Engine | Description |
| :--- | :--- |
| **Local** | Set up iii and Voice on your desktop. Transcription happens on that computer. |
| **Remote** | Connect to an existing iii engine running Voice on a reachable computer. |
| **iii Cloud** | Sign in and select a cloud computer running Voice. |

With a local engine, audio processing stays on your computer. Remote and cloud modes send recordings to the selected engine. Your preferences and optional dictation history stay on your device. See [configuration](docs/configuration.md) for connection requirements.

### Connect your smartphone

Open **Settings → General → Share engine** on your desktop. Choose a reachable network address, scan its QR code on your smartphone, and confirm the connection. Tailscale is optional; the local network works without it. A loopback-only engine is not exposed automatically.

<div align="center">
  <img src="docs/images/connect-smartphone.webp" alt="OpenPencil design: local network and optional Tailscale QR codes in General" width="760" />
  <p><em>Design preview with example addresses, not live connection codes.</em></p>
</div>

## Getting started

1. Download and install Soletrando.
2. Choose your speech engine.
3. Allow microphone access and the text-input permission required by your system.
4. Select your language and speech model.
5. Configure your shortcut or floating microphone and start dictating.

## Documentation

- [Installation and troubleshooting](docs/installation.md)
- [Engine configuration, QR sharing, and dictation](docs/configuration.md)
- [Smartphone guide](android/README.md)
- [Development and testing](docs/development.md)
- [Publishing a release](docs/releasing.md)

## Built with

- [Rust](https://www.rust-lang.org/) and GPUI Kit — native desktop interface.
- [iii](https://iii.dev/) — engine infrastructure.
- [Voice](https://github.com/iii-hq/workers) — speech processing worker.
- [whisper.cpp](https://github.com/ggml-org/whisper.cpp) — speech recognition.

## Feedback

Found a bug or have an idea? [Open an issue](https://github.com/guibeira/soletrando/issues). Include your platform, Soletrando version, and steps to reproduce; leave out private recordings and credentials.

For the project status and upcoming downloads, follow [GitHub Releases](https://github.com/guibeira/soletrando/releases).
