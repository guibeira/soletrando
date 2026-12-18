# Install Soletrando

[← Back to Soletrando](../README.md) · [All releases](https://github.com/guibeira/soletrando/releases)

Choose the package for your device. Releases include SHA256SUMS so you can verify the downloaded files. The first release is a preview; use it for testing.

## macOS (13 or newer)

Download `Soletrando-<version>-macos-arm64.zip` for Apple Silicon or `Soletrando-<version>-macos-x86_64.zip` for Intel. Extract the ZIP, move `Soletrando.app` to Applications, and open it. Preview builds are ad hoc signed; macOS may require approval in **System Settings → Privacy & Security → Open Anyway**. Stable builds require Developer ID signing and notarization.

1. Choose a speech engine.
2. On **Microphone**, allow access and continue. Test your input if needed.
3. On **Accessibility**, open System Settings and allow Soletrando in **Privacy & Security → Accessibility**. Return to the app and continue when access is allowed.
4. Confirm the language, choose a model, and try the first dictation.

If a recording succeeds but no text appears after replacing an ad hoc build, remove the old Soletrando entry from Accessibility, add the installed `/Applications/Soletrando.app`, and reopen it. **Text input** shows whether access is granted.

The menu bar microphone turns green while listening and red if the engine is offline. **Open Soletrando** returns to the window; **Quit Soletrando** stops the app and its local engine. **Start when I sign in** uses macOS Login Items. Preferences, models, and logs are under `~/Library/Application Support/Soletrando`.

## Linux (x86-64)

Download `Soletrando-<version>-linux-amd64.deb` for Debian 12 or a compatible Ubuntu system. Install using your package manager or, replacing the example filename with the downloaded file:

```sh
sudo apt install ./Soletrando-0.0.1-linux-amd64.deb
```

Launch Soletrando from the app menu. For other glibc 2.36+ x86-64 desktops, download the `.tar.gz`, extract it, review `INSTALL.txt` for system dependencies, and run `./soletrando` in the extracted folder.

The desktop app needs PipeWire (`pw-dump`, `pw-record`), fontconfig, xkbcommon, XCB, Vulkan/EGL, the desktop portal, and iproute2 for network discovery. IBus is recommended for text insertion. Local inference needs AVX2, FMA, F16C, BMI2, and SSE4.2. The local installer downloads and verifies pinned iii and Voice binaries; Whisper is embedded in Voice.

Preferences and optional dictation history are saved in `$XDG_CONFIG_HOME/soletrando`; runtime, models, and logs are in `$XDG_DATA_HOME/soletrando`, with standard XDG fallback paths. With a system tray, closing the window keeps the session running; use **Open Soletrando** or **Quit Soletrando** from the tray. Without a tray, closing exits the app.

## Smartphone

Download `Soletrando-<version>-smartphone.apk` and install it on an APK-compatible smartphone (API level 33 or later). iOS is not supported by the current release. The APK is signed with a permanent release key. An older test APK signed with another key cannot be upgraded in place; uninstalling it removes its local data. See the [smartphone guide](../android/README.md) for setup, permissions, and the floating microphone.

## Verify the download

Download `SHA256SUMS` alongside your installer. On Linux or macOS, calculate the SHA-256 digest of the downloaded file and compare it to the corresponding line in `SHA256SUMS`:

```sh
shasum -a 256 Soletrando-0.0.1-macos-arm64.zip
# On Linux, sha256sum is also available.
```

## Next steps

See [engine configuration and dictation](configuration.md) to finish setup and connect a smartphone.
