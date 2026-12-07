# Windows Support Plan

## Overview

Add Windows support to Soletrando, a GPUI-based desktop dictation client that connects to an iii engine running Voice for speech recognition.

## Current State

- **Linux**: Full support with PipeWire audio, IBus text insertion, global shortcuts via portals
- **macOS**: Full support with AVFoundation audio, Quartz keyboard events, Carbon hotkeys
- **Windows**: Not implemented

## Key Components to Implement

### 1. Audio Capture (src/audio.rs)

**Windows implementation needed:**
- Use Windows Audio Session API (WASAPI) or Media Foundation for microphone capture
- Enumerate input devices
- Capture PCM 16-bit mono at 16kHz
- Support device selection

### 2. Text Insertion (src/typing.rs)

**Windows implementation needed:**
- Use Windows API to send keystrokes to the focused window
- Support Unicode text input
- No special permissions needed (unlike macOS Accessibility)

### 3. Global Shortcuts (src/shortcut.rs)

**Windows implementation needed:**
- Register global hotkey using RegisterHotKey API
- Support hold and toggle modes
- Handle Ctrl+Shift+Space default shortcut
- Allow shortcut reconfiguration

### 4. System Integration

**Windows-specific features:**
- System tray icon (src/tray.rs)
- Start at login (registry Run key)
- Window management
- No special permissions required

### 5. Engine Integration (src/engine.rs)

**Windows binary support:**
- Check for iii and Voice Windows binaries in releases
- Download and verify Windows executables
- Run as Windows processes
- Handle Windows process management

## Dependencies

### Required crates for Windows:
- `windows` or `windows-sys` for WinAPI access
- `winit` (already included via gpui-kit) for window management
- Audio capture library (cpal or direct WASAPI)

## Build considerations:

**Target**: `x86_64-pc-windows-msvc` (MSVC) - decisão tomada

**Racional**:
- MSVC é o target nativo do Windows e tem melhor suporte
- GitHub Actions tem runners Windows com MSVC pré-instalado
- Evita dependência de GCC MinGW (necessário para ring no Windows GNU)
- ring funciona nativamente com MSVC sem problemas
- Performance melhorada com otimizações MSVC

**Alternativa descartada**: `x86_64-pc-windows-gnu` requer GCC MinGW para compilar ring

**Requisitos de build**:
- Visual Studio Build Tools 2022 (ou superior)
- Rust com target MSVC instalado
- Windows 10 SDK

## Implementation Phases
### Phase 1: Build Infrastructure
- [ ] Update Cargo.toml with Windows dependencies
- [ ] Configure rustls to use aws-lc-rs instead of ring
- [ ] Test compilation for Windows target
- [ ] Set up GitHub Actions workflow for Windows builds

### Phase 2: Core Functionality
- [ ] Implement Windows audio capture
- [ ] Implement Windows text insertion
- [ ] Implement Windows global shortcuts
- [ ] Test basic dictation flow

### Phase 3: System Integration
- [ ] Add system tray support
- [ ] Implement start at login
- [ ] Add Windows installer/packaging
- [ ] Test on physical Windows machine

### Phase 4: Polish
- [ ] Handle edge cases (multiple monitors, DPI scaling)
- [ ] Add Windows-specific error messages
- [ ] Update documentation
- [ ] QA testing

## Testing Strategy

1. **Build verification**: Ensure cargo check/build succeeds for Windows target
2. **Unit tests**: Test platform-specific code paths
3. **Integration tests**: Test audio capture and text insertion
4. **Manual QA**: Test on physical Windows 10/11 machine

## Risks and Mitigations

1. **Ring dependency**: Mitigated by switching to aws-lc-rs
2. **Audio API complexity**: Start with simpler approach, iterate
3. **Global shortcuts**: Windows API is well-documented, low risk
4. **Text insertion**: Standard Windows API, well-tested

## Timeline

- **Week 1**: Build infrastructure and dependencies
- **Week 2**: Core functionality (audio, shortcuts, typing)
- **Week 3**: System integration and packaging
- **Week 4**: Testing and polish

## References

- GPUI documentation: https://gpui.org
- Windows Audio APIs: https://docs.microsoft.com/en-us/windows/win32/audio
- Global hotkeys: https://docs.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey
- Sending keystrokes: https://docs.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput
