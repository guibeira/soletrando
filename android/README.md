# Soletrando for Android

The Android app follows the **03 · Android app** boards in Soletrando's Penpot file. The floating mic appears next to an active text field on Android 13 or newer and keeps the app's normal keyboard available.

## Build and install

Set `ANDROID_HOME` to an SDK with Android platform 36 and build tools 35.0.0. The build script runs Gradle and Java 17 in Docker.

```sh
bash android/build.sh
"$ANDROID_HOME/platform-tools/adb" install -r android/app/build/outputs/apk/debug/app-debug.apk
```

## Dictate

1. In Soletrando, enter the address and port of an iii engine running Voice with an installed Whisper model. The default port is `49134`. Use a `wss://` prefix for a TLS endpoint.
2. Allow microphone access and confirm the language from a voice test, or select it from the language list. In Android Accessibility settings, enable **Soletrando floating mic**. Android may require **Allow restricted settings** in App info for a sideloaded APK.
3. Open a normal text field. Tap the microphone, speak, and tap **OK**. Soletrando sends one WAV to the connected Voice Worker, then inserts the response at the cursor. **Cancel** discards the recording. **Retry** keeps the confirmed audio available when the engine fails.

The floating control uses the Android accessibility input method and stays out of password fields. Audio remains in memory while recording and is sent only after confirmation. **Settings** includes the active model, language, microphone access, a floating mic switch, and optional history stored on the device. Tap the **Floating mic** card to open **Position and size** and adjust the button with a live preview. You can also drag the button while it is idle. Soletrando saves the position and size on the device.

You can also record from **Dictate**. Tap the microphone, speak, and tap **Finish recording**. Review and edit the result before using **Copy text** or **Share**. If the engine disconnects after confirmation, the app keeps the recording in memory for **Reconnect and transcribe**. The **Engine model** screen can request a download of the configured model when the engine grants that access.

The connection flow uses the address and port of the engine. The QR pairing board requires a desktop pairing flow.

The app bundles Inter 4.1 under its SIL Open Font License in `app/src/main/assets/Inter-OFL.txt`.
