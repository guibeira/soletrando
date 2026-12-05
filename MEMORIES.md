# Soletrando project memory

- Desktop client uses GPUI Kit for its application, theme, inputs, and shared title bar. Keep interface text in English.
- Voice runs as a separate iii worker. The voice test obtains Tiny on the engine only if it is missing and leaves the active model alone. Model selection updates the connected worker only if the engine allows it.
- The Linux desktop uses PipeWire for microphone capture. The macOS desktop uses AVFoundation, Quartz keyboard events, Carbon hotkeys, and an AppKit menu bar item.
- iii 0.27.0 and Voice 0.3.0 are pinned by SHA-256 in `src/engine.rs`. The local listener is loopback-only and runs with the desktop process.
- The global shortcut supports hold or toggle and uses IBus to insert text at the focused caret on Linux. Remote clients enter an address and port. The engine operator controls access and model selection.
- A saved preferences file marks onboarding complete. The app opens Desktop Settings immediately and checks the engine in the background. Connection recovery belongs in General.
- `scripts/package-macos.sh` uses the bundle ID `dev.soletrando.desktop`. Set `SOLETRANDO_CODESIGN_IDENTITY` to a consistent signing identity to retain macOS permissions across updates. Ad hoc builds may need a fresh Accessibility grant. `packaging/macos/Info.plist` contains the microphone permission text.
- The Android app in `android/` requires Android 13 or newer. It uses the accessibility input method to insert text at the cursor with the current keyboard. The available speech model comes from the connected engine. `bash android/build.sh` builds the debug APK in Docker.
