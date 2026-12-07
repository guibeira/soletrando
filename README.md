# Soletrando

Soletrando is a GPUI Kit desktop client for dictation through an iii engine that runs Voice. It supports Linux x86-64 with glibc and macOS 13 or newer on Apple Silicon and Intel.

## Choose an engine

- **Set up locally** installs the iii engine and Voice Worker on this computer.
- **Address and port** connects to an iii engine that already runs Voice with embedded Whisper.
- **iii Cloud** opens the browser for device approval. Choose a team and a running Cloud Computer you can access. If you need one, select **Add a computer** to open the team's creation page. Return to Soletrando and select **Refresh** when it is running.

If Voice Worker is missing and the Cloud Computer allows installation, select **Install Voice Worker**. Soletrando adds Voice to that computer with embedded Whisper on the CPU. It does not install Voice on your desktop. If installation is unavailable, ask a computer admin to install or start Voice.

To switch an existing connection, open **Settings → General → Change engine**. Soletrando keeps your current connection until you confirm the replacement. The Cloud session is stored in a separate file with access only for your local user.

The [Android app](android/README.md) uses the same Voice Worker through a floating microphone next to editable text.

## Windows x64 (preview)

Download `Soletrando-Windows-x64` from a successful [Windows Build](https://github.com/guibeira/soletrando/actions/workflows/windows.yml) run, extract the ZIP, and run the per-user installer. The preview installer is unsigned. Keep Windows security policies enabled; on managed devices, use an administrator-approved distribution path.

Choose **Address and port** or **iii Cloud**. Windows records the selected microphone using WASAPI and types into a focused, non-elevated app with `Ctrl+Shift+Space`. Closing the window minimizes it when the notification area icon is available. Choose **Quit Soletrando** from the icon's menu to exit. [Build instructions and manual acceptance checklist](WINDOWS_PLAN.md).

## Install on macOS

Sign in to GitHub with access to `guibeira/soletrando`. Open the latest successful run for `main` and download the artifact for your Mac. Choose `Soletrando-aarch64-apple-darwin` for Apple Silicon or `Soletrando-x86_64-apple-darwin` for Intel. [macOS app builds](https://github.com/guibeira/soletrando/actions/workflows/macos.yml?query=branch%3Amain)

Extract the app ZIP inside the artifact, move `Soletrando.app` to Applications, and open it. The test package uses ad hoc signing. If macOS blocks the first launch, open **System Settings → Privacy & Security** and select **Open Anyway** for Soletrando.

Choose **Set up locally** to install iii and Voice, or **Connect to another computer** to use an engine by address and port. Both paths use the microphone on your Mac. On **Microphone**, allow access, then select **Continue**. You can also test your input here. On **Accessibility**, select **Open System Settings** and enable Soletrando in **Privacy & Security → Accessibility**. Return to the app and select **Continue** when it shows **Allowed**. If you already granted access, you can continue immediately. After you finish setup, the app reopens in **Desktop Settings**.

After replacing an ad hoc build, macOS can keep an enabled Accessibility entry for the previous executable. If dictation records but the focused field stays empty, remove the old Soletrando entry using the minus button, add the installed `/Applications/Soletrando.app` using the plus button, and reopen it. **Text input** shows **Access granted** when the running app can send keystrokes.

Open **Shortcut → Change shortcut**, then press and release the key you want. **Right Option** works on its own and is the default on a fresh Mac setup. You can also record a letter, a function key, or a combination. A letter assigned on its own becomes a global shortcut. Press Esc to keep your current shortcut. With a modifier alone, **Hold to talk** starts after a brief hold and **Press to toggle** responds to a tap. Left and right modifiers are distinct.

The macOS menu bar microphone turns green while listening and red if the engine is offline. Use **Open Soletrando** to return to the window and **Quit Soletrando** to stop the app and the local engine. **Start when I sign in** registers the app in macOS Login Items. Preferences, models, and logs are in `~/Library/Application Support/Soletrando`.

To build the app locally with Rust and the Xcode Command Line Tools, run the packaging script. It writes the app and ZIP to `dist/`.

```sh
git clone --branch main --single-branch https://github.com/guibeira/soletrando.git
cd soletrando
bash scripts/package-macos.sh
```

To preserve the app's signing identity across updates, set `SOLETRANDO_CODESIGN_IDENTITY` to the same Developer ID Application identity available in your signing keychain for each build. Without this setting, the packaging script produces an ad hoc test build.

## Run on Linux

```sh
cargo run --locked
```

The app uses `pw-dump` and `pw-record` from the desktop's PipeWire tools for microphone discovery and capture. Local inference needs a CPU with AVX2, FMA, F16C, BMI2, and SSE4.2. Voice selects its compute device on the engine host. The local installer downloads and verifies pinned iii and Voice binaries in the user's data directory. Whisper is in the Voice binary.

```text
Choose an engine -> Test microphone -> Record a voice sample
                 -> Confirm language -> Choose a model -> First dictation
```

After **Finish setup**, Soletrando opens Desktop Settings. Later launches open the same window and reconnect to the saved engine in the background. If the engine is offline, use **General → Reconnect** or **Change engine** to update its address.

On Linux and macOS, Voice downloads Whisper Tiny on the engine during the voice test if it needs Tiny to detect the language. The test does not change the active model. Confirm or correct the result, then choose a model from the engine's catalog. Soletrando downloads the model you choose if it is missing. You can also switch models in **Settings → Transcription**.

The local engine listens on `127.0.0.1`. It runs while the app is open. **Start when I sign in** opens the app and restores the saved connection on the next desktop login. The app stores preferences and optional dictation history in `$XDG_CONFIG_HOME/soletrando` and the runtime, models, and logs in `$XDG_DATA_HOME/soletrando`, with the standard XDG fallback directories.

On a Linux desktop with a system tray, **Close** minimizes the window and keeps the session running. Use **Open Soletrando** in the Soletrando tray menu to return to the window. Use **Quit Soletrando** to stop the app and any engine and Voice processes it started. Closing the window exits the app when the desktop has no system tray.

## Connect to a remote engine

Enter an IP address or hostname in **Address** and the iii listener port in **Port**. The default port is `49134`. For a TLS endpoint, include `wss://` in the address. The engine needs Voice 0.3.0 or newer, with the Whisper backend selected and the Voice APIs accessible without a client token. The engine must allow model management to download or switch models. Changing the active model affects other clients that use the engine. The app saves the endpoint and reconnects when it opens again.

## Dictate

**Hold to talk** is the default. Hold the shortcut while speaking and release it to transcribe. To start and stop with separate presses, select **Press to toggle** in **Shortcut → Activation mode**. Soletrando sends the whole recording to Voice when you release the shortcut or press it to stop, then types the completed transcription into the focused field. At the recording limit, the microphone stops and Soletrando waits for the shortcut before it sends the audio.

**Enable global shortcut** registers `Ctrl+Shift+Space` on X11 if the combination is available. On GNOME with portal version 1, **Change shortcut** opens the desktop settings for Soletrando. Select **Global Shortcuts** there. Place the caret in the app where you want to type. Soletrando uses keyboard events on macOS and IBus or the field's accessibility interface on Linux. It leaves the clipboard untouched.

**General → Show indicator** controls the floating indicator. The green waveform rises with speech, settles during pauses, and disappears when capture ends. A stationary red trace briefly signals an offline engine when you try to dictate. The indicator uses a non-focusable surface on X11 and Wayland compositors with layer-shell. On GNOME Wayland it uses XWayland.

Use the global shortcut in **Test field** to check text insertion. **Test** records a sample and shows the result under **Last transcription**. Turn on **Keep dictation history** in **History** to save future dictations on this computer.

## Verify

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

To run the integration test with the real engine and worker, set `SOLETRANDO_TEST_WAV` to a short 16 kHz mono PCM16 WAV that contains speech in Portuguese. The test downloads the release binaries and Whisper Tiny in an isolated directory.

```sh
SOLETRANDO_TEST_WAV=/path/to/sample.wav cargo test --locked published_voice_installs_and_transcribes_through_iii -- --ignored
```

After starting Soletrando in a graphical Wayland session, test the portal identity without assigning a key.

```sh
cargo test --locked portal_accepts_soletrando_application_id -- --ignored
```
