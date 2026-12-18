# Soletrando for smartphones

The smartphone app follows the mobile boards in Soletrando's [OpenPencil design](https://github.com/guibeira/soletrando/blob/main/design/soletrando.fig). The floating mic appears next to an active text field on supported smartphones (API level 33 or newer) and keeps the normal keyboard available.

## Download the app

Open [Soletrando Releases](https://github.com/guibeira/soletrando/releases), download `Soletrando-<version>-smartphone.apk`, and install it on your APK-compatible smartphone (API level 33 or newer; not iOS). The APK is signed with the permanent release key so future releases can update it. A previously installed test build signed with another key cannot be updated in place; preserve its settings before replacing it.

## Build and install

Set `ANDROID_HOME` to an SDK with mobile SDK platform 36 and build tools 35.0.0. The build script runs Gradle and Java 17 in Docker.

```sh
bash android/build.sh
"$ANDROID_HOME/platform-tools/adb" install -r android/app/build/outputs/apk/debug/app-debug.apk
```

## Dictate

1. In **Choose your engine**, select **Address and port** or **iii Cloud**. To change engines later, tap the current engine in **Settings**.
2. Allow microphone access and confirm the language from a voice test, or select it from the language list. In your smartphone's Accessibility settings, enable **Soletrando floating mic**. The system may require **Allow restricted settings** in App info for a sideloaded APK.
3. Open a normal text field. Tap the microphone, speak, and tap **OK**. Soletrando sends one WAV to the connected Voice Worker, then inserts the response at the cursor. **Cancel** discards the recording. **Retry** keeps the confirmed audio available when the engine fails.

The floating control uses the smartphone's accessibility input method and stays out of password fields. Audio remains in memory while recording and is sent only after confirmation. **Settings** includes the active model, language, microphone access, a floating mic switch, and optional history stored on the device. Tap the **Floating mic** card to open **Position and size** and adjust the button with a live preview. You can also drag the button while it is idle. Soletrando saves the position and size on the device.

You can also record from **Dictate**. Tap the microphone, speak, and tap **Finish recording**. Review and edit the result before using **Copy text** or **Share**. If the engine disconnects after confirmation, the app keeps the recording in memory for **Reconnect and transcribe**. To switch the engine's active Whisper model, open **Settings → Engine model**. The engine must allow model and configuration changes.

## Connect an engine

- **Address and port** connects to your existing iii engine with Voice configured to use an embedded Whisper model. The default port is `49134`. Use a `wss://` prefix for TLS. Soletrando does not install Voice on a computer entered by address.
- **iii Cloud** opens the browser for device approval. Return to Soletrando and pick a running Cloud Computer that you can open. If Voice is missing and the computer can add workers, tap **Install Voice Worker**. Soletrando installs it on the selected computer with embedded Whisper on the CPU. If installation is unavailable, ask someone who manages the computer to install or start Voice, then tap **Check again**.

During the voice test, speak a short sentence in your language. Voice downloads Whisper Tiny on the engine if it needs it for language detection. This download does not change the active dictation model. Confirm or correct the detected language, then choose one of the compatible models that the engine lists. Soletrando downloads and activates only the model you choose for dictation.

If the selected team has no computers, tap **Create a computer** to open its setup page in the browser. When the computer is running, return to Soletrando and tap **Refresh**.

To share a reachable engine, open **Settings → General → Share engine** on Linux or macOS. On your smartphone, open the QR using its camera if it offers to open Soletrando, or choose **Scan QR code** inside the app. Review the address and port, then tap **Check connection**. In-app scanning uses Google Play services; manual entry remains available. Opening the link or scanning alone does not connect, grant access, or change your saved engine. Local-only engines and Cloud credentials are not shared.

Run the smartphone connection and installation tests with `bash android/build.sh :app:testDebugUnitTest`. The tests simulate Cloud and engine replies without modifying a real computer.

The app bundles Inter 4.1 under its SIL Open Font License in `app/src/main/assets/Inter-OFL.txt`.
