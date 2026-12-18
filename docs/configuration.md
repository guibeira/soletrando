# Configure Soletrando

[← Back to Soletrando](../README.md) · [Installation](installation.md)

## Choose a speech engine

- **Set up locally** installs the iii engine and Voice Worker on this desktop. The local engine listens on `127.0.0.1` and runs while the app is open.
- **Address and port** connects to an existing iii engine running Voice. Enter the hostname or IP address and listener port (default `49134`). Use a `wss://` address for TLS. The engine requires Voice 0.3.0 or later with the embedded Whisper backend and accessible Voice APIs. Do not expose an unauthenticated engine to untrusted networks. Model management must be allowed to download or switch models; changing the active model affects other clients.
- **iii Cloud** opens the browser for device approval. Choose a team and a running cloud computer you can access. **Add a computer** opens the creation page; return when it is running and select **Refresh**. If Voice is missing and installation is allowed, **Install Voice Worker** installs it there with embedded Whisper on the CPU, not on your desktop. Otherwise, ask a computer administrator to install or start Voice.

Use **Settings → General → Change engine** to switch. The current connection stays selected until the replacement is confirmed. Cloud sessions are stored separately with access limited to the local user. On subsequent launches, the app reconnects in the background. Use **General → Reconnect** or **Change engine** if the engine is offline.

## Language and model

During setup, test the microphone, record a voice sample, confirm the detected language, select a model, and try your first dictation. On desktop, the voice test downloads Whisper Tiny if needed to detect the language without changing the active model. Voice selects its compute device on the engine host. Choose a model from the catalog; the app downloads it if missing. Change it later in **Settings → Transcription**.

## Connect your smartphone

Open **Settings → General → Share engine**. For an existing reachable engine, the desktop can produce a QR that contains the engine address, not credentials. If the saved direct address is `localhost`, the desktop checks its IPv4 LAN and optional Tailscale addresses and displays those that respond to a WebSocket handshake. This check does not guarantee the smartphone can reach the address: firewall rules and network access still apply. Tailscale is not required for the LAN QR.

Scan with the smartphone camera if it offers to open Soletrando, or use **Scan QR code** inside Soletrando. Review the address and port, then select **Check connection**. The existing connection is replaced only after confirmation succeeds. The built-in loopback-only engine remains private; the app does not open ports automatically. For iii Cloud, sign in on the smartphone and choose the same cloud computer.

## Dictate on desktop

**Hold to talk**: hold the shortcut while speaking, then release it. **Press to toggle**: press once to record, then again to stop. The completed recording is sent to Voice and the text is inserted into the focused field. At the recording limit, the microphone stops and the app waits for the shortcut before sending audio. Soletrando leaves the clipboard intact.

### Shortcuts

- macOS: **Shortcut → Change shortcut** captures a letter, function key, modifier, or combination. **Right Option** is the default on a fresh Mac setup. With a modifier alone, hold-to-talk starts after a brief hold and toggle mode responds to a tap. Press Escape to cancel. Left and right modifiers are distinct when used alone; combinations with another key do not distinguish modifier sides.
- Linux: **Enable global shortcut** uses `Ctrl+Shift+Space` on X11 if available. On GNOME with portal version 1, **Change shortcut** opens the system application's **Global Shortcuts** settings. Other Wayland compositors depend on their portal support.
- Optional GNOME/Wayland Right Ctrl: run `python3 scripts/gnome-right-ctrl.py enable` from the repository (or use `/usr/share/soletrando/gnome-right-ctrl.py` for a DEB install). This maps the physical right Ctrl key to F13 throughout the desktop; left Ctrl is unchanged. Restart Soletrando and approve the F13 shortcut. A new GNOME login may be needed. Run the same script with `disable` and restart to restore the original behavior. This is opt-in and not a global keyboard reader.

macOS inserts text using keyboard events; Linux uses IBus or the focused field's accessibility interface. Use the **Test field** to check insertion, and **Test** to record a sample and see the last transcription.

### Indicator and history

**General → Show indicator** controls the floating indicator: the green waveform follows speech, settles during pauses, and disappears when recording ends. A red trace briefly signals an offline engine. X11 and layer-shell Wayland compositors use a non-focusable surface; GNOME Wayland uses XWayland for the indicator. **Start when I sign in** restores the saved connection at login. Enable **Keep dictation history** in **History** if you want future dictations saved on this device.

See the [smartphone guide](../android/README.md) for smartphone dictation and overlay settings.
