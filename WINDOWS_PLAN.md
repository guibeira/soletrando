# Windows desktop support

## Scope

Build the x64 MSVC desktop client for a user already running iii and Voice on another computer or in iii Cloud. The pinned Voice 0.3.0 build has no Windows archive; the Windows client must not attempt to install the Linux binary. This does not affect local installation on Linux or macOS.

## Build and package

Install the stable x64 MSVC Rust toolchain, Visual Studio C++ Build Tools, and a Windows SDK including `fxc.exe` (needed by GPUI). In PowerShell, from the repository root:

```powershell
cargo check --locked --all-targets --release
cargo build --locked --release
cargo test --locked --release
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" packaging/windows/soletrando.iss
```

The last step requires Inno Setup 6 and produces `dist/Soletrando-Windows-x64-Setup.exe`. Installation is per-user and does not need elevation. The Windows Build workflow runs these same checks and uploads the unsigned installer only after they pass.

## Acceptance checks on an interactive Windows desktop

A green compilation or an uploaded installer is not evidence of any manual check below. Record the tested Windows version, commit, and result for each check before release.

- Install, launch, and uninstall as a standard user. Enable and disable **Start when I sign in**; verify the per-user Run entry refers to the installed executable, handles paths with spaces, and disappears on uninstall.
- Connect to a remote engine. Enumerate microphones, select a non-default device, record a sample, confirm the language, select a model, and finish onboarding. Check microphone access denied and unplugged-device errors.
- In Notepad, dictate using Ctrl+Shift+Space in both hold and toggle modes. Check focus, clipboard preservation and accented text. Verify the app reports a conflicting shortcut and does not record on unrelated keystrokes.
- Close the main window, reopen from the notification area and quit from its menu. Verify the shortcut is released when the process exits.
- Test display scaling and two monitors. Confirm the recording indicator does not steal keyboard focus.
- For Cloud, sign in, restart the application and reconnect. The session file in Local AppData is protected by current-user DPAPI; an invalid or unreadable session must not be accepted.
