# Soletrando desktop

## Purpose / Big Picture

Run dictation from a GPUI desktop client. The selected iii engine hosts Voice and its models. The desktop captures audio and controls onboarding and dictation.

## Progress

- [x] 2026-12-01. Confirmed the pinned iii 0.27.0 and Voice 0.3.0 Linux release assets.
- [x] 2026-12-01. Implemented the local installer, remote connection, microphone capture, model setup, and dictation.
- [x] 2026-12-01. Installed the published packages in an isolated directory and transcribed through both client paths. Voice reported Vulkan.
- [x] 2026-12-01. Verified the desktop microphone test and language detection under X11 with a PipeWire loopback source.
- [x] 2026-12-01. Completed the X11 onboarding through the first transcription and verified that the app saved and restored the local preferences.
- [x] 2026-12-01. Verified that the X11 global shortcut recorded and copied text while Soletrando lacked focus. Verified that terminating the app released the managed engine port.
- [x] 2026-12-01. Added hold and toggle modes for the global shortcut and switched its output to direct keyboard input through IBus.
- [x] 2026-12-01. Added the Desktop Settings navigation and made saved setups open it directly while the engine reconnects.
- [x] 2026-12-01. Added macOS microphone capture, global shortcuts, keyboard events, a menu bar item, and login items to the shared desktop app.
- [x] 2026-12-01. Verified the pinned macOS iii and Voice archives for Apple Silicon and Intel. Added a macOS packaging script and GitHub Actions workflow.
- [x] 2026-12-01. Built both macOS architectures and packaged a universal app. Checked the ad hoc signature hashes and bundle metadata for both slices.
- [x] 2026-12-02. Tested the packaged Apple Silicon app with a physical microphone and a focused TextEdit document. [macOS QA results and reproduction steps](QA-macOS.md)
- [x] 2026-12-02. Renewed Accessibility for the installed macOS app and verified that hold and toggle both insert at the TextEdit caret and preserve the clipboard.
- [x] 2026-12-05. Applied the shared desktop voice-test and model-selection flow. Voice obtains Tiny for detection without changing the active model. Linux integration verified a later model switch over a direct connection. Checked Apple Silicon and Intel targets.
- [ ] Resolve the local macOS engine restart and language detection failures, and verify the indicator colors visually.

## Surprises & Discoveries

- The versioned Voice GitHub release points to a content-addressed build release. Use the linked archive and the published SHA-256.
- A remote client connects to an existing iii endpoint. Access control is supplied by that endpoint. Its operator controls the active model.
- The published iii 0.27.0 binary accepts a `workers` array with a named `iii-worker-manager` entry. Preserve the private loopback port across restarts because iii persists that configuration.
- Use a distinct SDK client identity per connection. The engine rejects duplicate worker names in one namespace.
- Local child processes exit if their Linux parent terminates. This frees the engine port for the next launch.

## Decision Log

- 2026-12-01. Use the native Voice SDK calls and keep the UI responsive with asynchronous I/O. Run the managed iii listener on loopback.
- 2026-12-01. Use PipeWire capture and Waveform feedback on Linux. Pass the user's confirmed language with each transcription.

## Outcomes & Retrospective

The Linux client can provision its engine, complete speech setup, and dictate from the graphical app. The global shortcut inserts text through IBus at the focused caret. Generated pairing codes and macOS validation are follow-up work.

## Validation and Acceptance

The Rust build, Clippy, and four tests passed. The integration test downloaded the published packages, installed Whisper Tiny, confirmed language detection returned a result, and transcribed in Portuguese using both local and remote client paths. X11 screenshots use a virtual PipeWire source and a test fixture.

The shortcut emitted one press and one release while held in Xvfb. The IBus integration inserted Portuguese text at the caret in GTK on X11 and GNOME Wayland and restored the original keyboard engine. The X11 fixture also verified that the mouse position did not affect the destination and that the clipboard contents stayed intact.

## Android dictation

- [ ] Follow up on the requested sign-in guard in the app. Keep it separate from the Android speech-model onboarding change and confirm which app flow should get the same protection as the Android device-code retry.
- [x] 2026-12-05. The Android voice test now lets Voice obtain Tiny for language detection and waits for the user to choose a dictation model. Verified the full UI flow with a test engine and a Portuguese sample in the Android emulator.
- [x] 2026-12-02. Updated the Android Penpot boards with reusable floating controls and the existing dark Soletrando theme.
- [x] 2026-12-02. Added remote connection by address and port, microphone setup, Dictate, History, and Settings. The floating mic sends one recording when the user taps **OK**.
- [x] 2026-12-02. Built and linted the debug APK. Tested connection, capture, confirmation, direct insertion, cancellation, and password focus on an Android 15 emulator with a running iii and Voice Worker. Verified that the external editor kept its keyboard and clipboard contents.
- [x] 2026-12-02. Simulated loss of the engine connection in the Android emulator. The floating panel showed Engine offline and inserted text after the user retried the same recording.
- [ ] Verify the microphone and overlay on a physical Android device.
