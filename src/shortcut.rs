use tokio::runtime::Handle;
use tokio::sync::{
    mpsc::{self, UnboundedReceiver},
    watch,
};

use crate::settings::ShortcutMode;

#[cfg(target_os = "linux")]
use ashpd::{
    desktop::{Session, global_shortcuts::GlobalShortcuts},
    zbus,
};

#[cfg(target_os = "linux")]
const PORTAL_RELEASE_GRACE: std::time::Duration = std::time::Duration::from_millis(110);
#[cfg(target_os = "linux")]
const PORTAL_PULSE_MAX_MS: u64 = 40;
#[cfg(target_os = "linux")]
const PORTAL_FIRST_REPEAT_GRACE: std::time::Duration = std::time::Duration::from_millis(650);
#[cfg(target_os = "linux")]
const PORTAL_REPEAT_GRACE: std::time::Duration = std::time::Duration::from_millis(300);

pub(crate) enum ShortcutEvent {
    Ready(String, bool),
    Pressed,
    Released,
    ConfigurationFailed(String),
    Unavailable(String),
}

#[cfg(target_os = "linux")]
#[derive(Default)]
struct PortalKey {
    down: bool,
    pressed_at: Option<u64>,
    release_at: Option<tokio::time::Instant>,
    saw_pulse: bool,
}

#[cfg(target_os = "linux")]
impl PortalKey {
    fn update(
        &mut self,
        pressed: bool,
        timestamp: u64,
        now: tokio::time::Instant,
        mode: ShortcutMode,
    ) -> Option<ShortcutEvent> {
        if pressed {
            // The compositor can repeat Activated without a matching Deactivated.
            self.pressed_at.get_or_insert(timestamp);
            self.release_at = None;
            return (!std::mem::replace(&mut self.down, true)).then_some(ShortcutEvent::Pressed);
        }
        if let Some(start) = self.pressed_at.take() {
            let pulse = timestamp
                .checked_sub(start)
                .is_some_and(|elapsed| elapsed <= PORTAL_PULSE_MAX_MS);
            // Remote keyboards can send a short tap for each repeat. The first
            // tap may be followed by the full keyboard repeat delay.
            let grace = if mode == ShortcutMode::Hold && pulse {
                if std::mem::replace(&mut self.saw_pulse, true) {
                    PORTAL_REPEAT_GRACE
                } else {
                    PORTAL_FIRST_REPEAT_GRACE
                }
            } else {
                PORTAL_RELEASE_GRACE
            };
            self.release_at = Some(now + grace);
        }
        None
    }

    fn release(&mut self) -> ShortcutEvent {
        self.release_at = None;
        self.down = false;
        self.saw_pulse = false;
        ShortcutEvent::Released
    }
}

#[cfg(target_os = "linux")]
async fn portal_release_at(deadline: Option<tokio::time::Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

pub(crate) fn enable(
    _runtime: &Handle,
    _mode: watch::Receiver<ShortcutMode>,
    #[cfg(target_os = "macos")] cx: &mut gpui::App,
) -> (UnboundedReceiver<ShortcutEvent>, mpsc::UnboundedSender<()>) {
    let (sender, receiver) = mpsc::unbounded_channel();
    let (configure, requests) = mpsc::unbounded_channel();
    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_some() {
        let errors = sender.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("soletrando-shortcut".into())
            .spawn(move || {
                if let Err(error) = x11(sender) {
                    let _ = errors.send(ShortcutEvent::Unavailable(error.to_string()));
                }
            })
        {
            let (sender, receiver) = mpsc::unbounded_channel();
            let _ = sender.send(ShortcutEvent::Unavailable(error.to_string()));
            return (receiver, configure);
        }
        return (receiver, configure);
    }
    #[cfg(target_os = "linux")]
    _runtime.spawn(async move {
        if let Err(error) = portal(&sender, requests, _mode).await {
            let _ = sender.send(ShortcutEvent::Unavailable(error.to_string()));
        }
    });
    #[cfg(target_os = "macos")]
    {
        match crate::macos::ShortcutRegistration::start(sender.clone()) {
            Ok(registration) => {
                let mut requests = requests;
                let mut mode = _mode;
                registration.set_toggle(*mode.borrow_and_update() == ShortcutMode::Toggle);
                cx.spawn(async move |_| {
                    loop {
                        tokio::select! {
                            request = requests.recv() => {
                                if request.is_none() { break; }
                                registration.configure();
                            }
                            changed = mode.changed() => {
                                if changed.is_err() { break; }
                                registration.set_toggle(*mode.borrow_and_update() == ShortcutMode::Toggle);
                            }
                        }
                    }
                })
                .detach();
            }
            Err(error) => {
                let _ = sender.send(ShortcutEvent::Unavailable(error.to_string()));
            }
        }
    }
    (receiver, configure)
}

#[cfg(target_os = "linux")]
async fn open_portal_session()
-> anyhow::Result<(zbus::Connection, GlobalShortcuts, Session<GlobalShortcuts>)> {
    use anyhow::Context;
    use ashpd::register_host_app_with_connection;

    // The portal associates app identity with the D-Bus peer, so register and
    // bind shortcuts on one connection before any other portal calls on it.
    let connection = zbus::Connection::session().await?;
    let registration =
        register_host_app_with_connection(connection.clone(), crate::APP_ID.parse()?).await;
    match registration {
        Ok(()) | Err(ashpd::Error::PortalNotFound(_)) => {}
        Err(ashpd::Error::Zbus(zbus::Error::MethodError(name, _, _)))
            if matches!(
                name.as_str(),
                "org.freedesktop.DBus.Error.UnknownMethod"
                    | "org.freedesktop.DBus.Error.UnknownInterface"
            ) => {}
        Err(error) => return Err(error).context("The desktop could not identify Soletrando"),
    }
    let portal = GlobalShortcuts::with_connection(connection.clone())
        .await
        .context("The desktop does not provide global shortcuts")?;
    let session = portal.create_session(Default::default()).await?;
    Ok((connection, portal, session))
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PortalBinding {
    Default,
    RightCtrl,
}

#[cfg(target_os = "linux")]
impl PortalBinding {
    fn from_xkb_options(options: &str) -> Self {
        if options
            .split(['\'', '"'])
            .any(|option| option == "soletrando:rctrl")
        {
            Self::RightCtrl
        } else {
            Self::Default
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Default => "dictate",
            Self::RightCtrl => "dictate-right-ctrl",
        }
    }

    fn trigger(self) -> &'static str {
        match self {
            Self::Default => "CTRL+SHIFT+space",
            Self::RightCtrl => "F13",
        }
    }

    fn label(self, description: &str) -> String {
        let label = shortcut_label(description);
        if self == Self::RightCtrl && label.eq_ignore_ascii_case("F13") {
            "Right Ctrl".into()
        } else {
            label
        }
    }
}

#[cfg(target_os = "linux")]
async fn portal_binding() -> PortalBinding {
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(1),
        crate::process::managed("gsettings")
            .args(["get", "org.gnome.desktop.input-sources", "xkb-options"])
            .output(),
    )
    .await;
    match output {
        Ok(Ok(output)) if output.status.success() => {
            PortalBinding::from_xkb_options(&String::from_utf8_lossy(&output.stdout))
        }
        _ => PortalBinding::Default,
    }
}

#[cfg(target_os = "linux")]
async fn portal(
    sender: &mpsc::UnboundedSender<ShortcutEvent>,
    mut requests: UnboundedReceiver<()>,
    mode: watch::Receiver<ShortcutMode>,
) -> anyhow::Result<()> {
    use anyhow::Context;
    use ashpd::desktop::global_shortcuts::{
        BindShortcutsOptions, ConfigureShortcutsOptions, NewShortcut, Shortcut,
    };
    use ashpd::zvariant::{OwnedObjectPath, OwnedValue};
    use futures_util::StreamExt;
    use std::collections::HashMap;

    let (connection, portal, session) = open_portal_session().await?;
    let session_path = serde_json::to_value(&session)?;
    // Both signals share one stream so a quick tap still arrives press-first.
    let signals = zbus::Proxy::new(
        &connection,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.GlobalShortcuts",
    )
    .await?;
    let mut signals = signals.receive_all_signals().await?;
    let mut closed = session.receive_closed().await?;
    let choice = portal_binding().await;
    let shortcuts = [
        NewShortcut::new(choice.id(), "Start or stop Soletrando dictation")
            .preferred_trigger(choice.trigger()),
    ];
    let reply = portal
        .bind_shortcuts(&session, &shortcuts, None, BindShortcutsOptions::default())
        .await?
        .response()?;
    let binding = reply
        .shortcuts()
        .iter()
        .find(|shortcut| shortcut.id() == choice.id())
        .context("No global shortcut was assigned")?;
    let opens_gnome_settings = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| {
        desktop
            .split(':')
            .any(|name| name.eq_ignore_ascii_case("GNOME"))
    });
    let editable = portal.version() >= 2 || opens_gnome_settings;
    let _ = sender.send(ShortcutEvent::Ready(
        choice.label(binding.trigger_description()),
        editable,
    ));
    let mut key = PortalKey::default();
    loop {
        tokio::select! {
            biased;
            _ = sender.closed() => {
                let _ = session.close().await;
                break;
            }
            _ = closed.next() => anyhow::bail!("The desktop closed the shortcut session"),
            Some(()) = requests.recv() => {
                let result = if portal.version() >= 2 {
                    portal.configure_shortcuts(&session, None, ConfigureShortcutsOptions::default()).await
                        .map_err(anyhow::Error::from)
                } else {
                    open_gnome_shortcuts().await
                };
                if let Err(error) = result {
                    let _ = sender.send(ShortcutEvent::ConfigurationFailed(error.to_string()));
                }
            }
            event = signals.next() => {
                let Some(event) = event else { break };
                let now_pressed = match event.header().member().map(|member| member.as_str()) {
                    Some("Activated") => true,
                    Some("Deactivated") => false,
                    Some("ShortcutsChanged") => {
                        let (path, shortcuts) = event.body().deserialize::<(OwnedObjectPath, Vec<Shortcut>)>()?;
                        if session_path.as_str() == Some(path.as_str())
                            && let Some(binding) = shortcuts.iter().find(|shortcut| shortcut.id() == choice.id()) {
                            let _ = sender.send(ShortcutEvent::Ready(choice.label(binding.trigger_description()), editable));
                        }
                        continue;
                    }
                    _ => continue,
                };
                let (path, id, timestamp, _) = event.body().deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>)>()?;
                if session_path.as_str() == Some(path.as_str()) && id == choice.id()
                    && let Some(event) = key.update(now_pressed, timestamp, tokio::time::Instant::now(), *mode.borrow())
                {
                    let _ = sender.send(event);
                }
            }
            _ = portal_release_at(key.release_at) => {
                let _ = sender.send(key.release());
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
async fn open_gnome_shortcuts() -> anyhow::Result<()> {
    use anyhow::Context;

    let mut child = tokio::process::Command::new("gnome-control-center")
        .args(["applications", crate::APP_ID])
        .spawn()
        .context("Cannot open the GNOME application settings")?;
    tokio::spawn(async move {
        let _ = child.wait().await;
    });
    Ok(())
}

#[cfg(target_os = "linux")]
fn shortcut_label(description: &str) -> String {
    let trigger = description.strip_prefix("Press ").unwrap_or(description);
    if !trigger.starts_with('<') {
        return trigger.to_owned();
    }
    let mut rest = trigger;
    let mut modifiers = Vec::new();
    while let Some(modifier) = rest.strip_prefix('<') {
        let Some((name, tail)) = modifier.split_once('>') else {
            return description.to_owned();
        };
        modifiers.push(match name {
            "Control" | "Primary" => "Ctrl",
            "Shift" => "Shift",
            "Alt" | "Mod1" => "Alt",
            "Super" | "Meta" => "Super",
            _ => return description.to_owned(),
        });
        rest = tail;
    }
    let mut label = ["Ctrl", "Alt", "Shift", "Super"]
        .into_iter()
        .filter(|name| modifiers.contains(name))
        .collect::<Vec<_>>();
    let key = match rest {
        "space" => "Space".to_owned(),
        key if key.len() == 1 => key.to_uppercase(),
        _ => rest.to_owned(),
    };
    if key.is_empty() {
        return description.to_owned();
    }
    label.push(&key);
    label.join(" + ")
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn dedicated_right_ctrl_uses_its_own_portal_binding() {
    let dedicated = PortalBinding::from_xkb_options("['compose:ralt', 'soletrando:rctrl']");
    assert_eq!(dedicated, PortalBinding::RightCtrl);
    assert_eq!(dedicated.id(), "dictate-right-ctrl");
    assert_eq!(dedicated.trigger(), "F13");
    assert_eq!(dedicated.label("Press F13"), "Right Ctrl");
    assert_eq!(dedicated.label("Press <Control>space"), "Ctrl + Space");
    for options in [
        "@as []",
        "['soletrando:ralt']",
        "['other:soletrando:rctrl']",
    ] {
        assert_eq!(
            PortalBinding::from_xkb_options(options),
            PortalBinding::Default
        );
    }
    assert_eq!(PortalBinding::Default.trigger(), "CTRL+SHIFT+space");
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn gnome_accelerator_is_shown_as_a_readable_shortcut() {
    assert_eq!(
        shortcut_label("Press <Shift><Control>space"),
        "Ctrl + Shift + Space"
    );
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn portal_holds_through_tap_repeats_arriving_in_separate_bursts() {
    use std::time::Duration;
    use tokio::time::Instant;

    let start = Instant::now();
    let mut key = PortalKey::default();
    let update = |key: &mut PortalKey, pressed, timestamp| {
        let now = start + Duration::from_millis(timestamp);
        key.update(pressed, timestamp, now, ShortcutMode::Hold)
    };
    assert!(matches!(
        update(&mut key, true, 0),
        Some(ShortcutEvent::Pressed)
    ));
    for (released, pressed_again) in [(12, 510), (522, 710), (722, 890), (902, 940)] {
        assert!(update(&mut key, false, released).is_none());
        assert!(key.release_at > Some(start + Duration::from_millis(pressed_again)));
        assert!(update(&mut key, true, pressed_again).is_none());
        assert_eq!(key.release_at, None);
    }
    let end = start + Duration::from_millis(952);
    assert!(update(&mut key, false, 952).is_none());
    assert_eq!(key.release_at, Some(end + PORTAL_REPEAT_GRACE));
    assert!(matches!(key.release(), ShortcutEvent::Released));
    assert!(matches!(
        update(&mut key, true, 2_000),
        Some(ShortcutEvent::Pressed)
    ));
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn portal_autorepeat_does_not_delay_a_genuine_hold_release() {
    use std::time::Duration;
    use tokio::time::Instant;

    let start = Instant::now();
    let mut key = PortalKey::default();
    let mode = ShortcutMode::Hold;
    assert!(matches!(
        key.update(true, 0, start, mode),
        Some(ShortcutEvent::Pressed)
    ));
    let repeat = start + Duration::from_millis(520);
    assert!(key.update(true, 520, repeat, mode).is_none());
    let end = start + Duration::from_millis(530);
    assert!(key.update(false, 530, end, mode).is_none());
    assert_eq!(key.release_at, Some(end + PORTAL_RELEASE_GRACE));
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn portal_toggle_keeps_the_normal_release_grace_for_taps() {
    use std::time::Duration;
    use tokio::time::Instant;

    let start = Instant::now();
    let mut key = PortalKey::default();
    let mode = ShortcutMode::Toggle;
    assert!(matches!(
        key.update(true, 0, start, mode),
        Some(ShortcutEvent::Pressed)
    ));
    let end = start + Duration::from_millis(12);
    assert!(key.update(false, 12, end, mode).is_none());
    assert_eq!(key.release_at, Some(end + PORTAL_RELEASE_GRACE));
}

#[cfg(target_os = "linux")]
fn x11(sender: mpsc::UnboundedSender<ShortcutEvent>) -> anyhow::Result<()> {
    use anyhow::Context;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, GrabMode, ModMask};
    use x11rb::protocol::{Event, xkb};

    let (connection, screen) = x11rb::connect(None)?;
    let repeat = xkb::PerClientFlag::DETECTABLE_AUTO_REPEAT;
    anyhow::ensure!(
        xkb::use_extension(&connection, 1, 0)?.reply()?.supported,
        "The X server does not support keyboard events with repeat detection"
    );
    let flags = xkb::per_client_flags(
        &connection,
        xkb::ID::USE_CORE_KBD.into(),
        repeat,
        repeat,
        Default::default(),
        Default::default(),
        Default::default(),
    )?
    .reply()?;
    anyhow::ensure!(
        u32::from(flags.value) & u32::from(repeat) != 0,
        "The X server could not enable repeat detection"
    );
    let key = x11_keycode(&connection, 0x20).context("The keyboard has no Space key")?;
    let root = connection.setup().roots[screen].root;
    let modifiers = ModMask::CONTROL | ModMask::SHIFT;
    for locks in [
        ModMask::default(),
        ModMask::LOCK,
        ModMask::M2,
        ModMask::LOCK | ModMask::M2,
    ] {
        connection
            .grab_key(
                false,
                root,
                modifiers | locks,
                key,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )?
            .check()
            .context("Ctrl+Shift+Space is already in use")?;
    }
    connection.flush()?;
    sender.send(ShortcutEvent::Ready("Ctrl+Shift+Space".into(), false))?;
    let mut pressed = false;
    while !sender.is_closed() {
        match connection.wait_for_event()? {
            Event::KeyRelease(event) if event.detail == key && pressed => {
                pressed = false;
                sender.send(ShortcutEvent::Released)?;
            }
            Event::KeyPress(event) if event.detail == key && !pressed => {
                pressed = true;
                sender.send(ShortcutEvent::Pressed)?;
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn x11_keycode(connection: &impl x11rb::connection::Connection, symbol: u32) -> anyhow::Result<u8> {
    use anyhow::Context;
    use x11rb::protocol::xproto::ConnectionExt;

    let setup = connection.setup();
    let keys = connection
        .get_keyboard_mapping(setup.min_keycode, setup.max_keycode - setup.min_keycode + 1)?
        .reply()?;
    let index = keys
        .keysyms
        .chunks(usize::from(keys.keysyms_per_keycode))
        .position(|row| row.contains(&symbol))
        .context("Keysym is unavailable")?;
    Ok(setup.min_keycode + u8::try_from(index)?)
}

#[cfg(all(test, target_os = "linux"))]
#[tokio::test]
#[ignore = "requires a desktop portal and the installed Soletrando desktop entry"]
async fn portal_accepts_soletrando_application_id() -> anyhow::Result<()> {
    let (_, _, session) = open_portal_session().await?;
    session.close().await?;
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
#[tokio::test]
#[ignore = "sends keys to the X server, so run only in an isolated Xvfb session"]
async fn x11_shortcut_emits_only_one_event_at_each_edge() -> anyhow::Result<()> {
    use std::time::Duration;
    use x11rb::protocol::{xproto, xtest};

    let (_mode, changes) = watch::channel(ShortcutMode::Hold);
    let (mut events, _configure) = enable(&Handle::current(), changes);
    let deadline = Duration::from_secs(2);
    assert!(matches!(
        tokio::time::timeout(deadline, events.recv()).await?,
        Some(ShortcutEvent::Ready(..))
    ));
    let (connection, _) = x11rb::connect(None)?;
    let control = x11_keycode(&connection, 0xffe3)?;
    let shift = x11_keycode(&connection, 0xffe1)?;
    let space = x11_keycode(&connection, 0x20)?;
    let key = |code, event| -> anyhow::Result<()> {
        xtest::fake_input(&connection, event, code, 0, x11rb::NONE, 0, 0, 0)?.check()?;
        Ok(())
    };

    key(control, xproto::KEY_PRESS_EVENT)?;
    key(shift, xproto::KEY_PRESS_EVENT)?;
    key(space, xproto::KEY_PRESS_EVENT)?;
    assert!(matches!(
        tokio::time::timeout(deadline, events.recv()).await?,
        Some(ShortcutEvent::Pressed)
    ));
    assert!(
        tokio::time::timeout(Duration::from_millis(800), events.recv())
            .await
            .is_err()
    );
    key(space, xproto::KEY_RELEASE_EVENT)?;
    key(shift, xproto::KEY_RELEASE_EVENT)?;
    key(control, xproto::KEY_RELEASE_EVENT)?;
    assert!(matches!(
        tokio::time::timeout(deadline, events.recv()).await?,
        Some(ShortcutEvent::Released)
    ));
    Ok(())
}
