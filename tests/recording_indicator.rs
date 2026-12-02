#![cfg(target_os = "linux")]

use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use x11rb::{
    connection::Connection,
    protocol::xproto::{ConnectionExt, MapState},
};

#[tokio::test]
#[ignore = "requires X11; run in an isolated Xvfb session"]
async fn indicator_can_show_again_after_its_only_window_closes() {
    let (display, screen) = x11rb::connect(None).unwrap();
    let root = display.setup().roots[screen].root;
    let mut helper = Command::new(env!("CARGO_BIN_EXE_soletrando"))
        .arg("--recording-indicator")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .env("GPUI_X11_SCALE_FACTOR", "1")
        .stdin(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut states = helper.stdin.take().unwrap();

    let history = serde_json::to_string(&[140; 30]).unwrap();
    let listening = format!("{{\"Listening\":{{\"history\":{history}}}}}\n");
    for state in [listening.as_str(), "\"EngineOffline\"\n"] {
        states.write_all(state.as_bytes()).await.unwrap();
        wait_for_visibility(&display, root, true).await;
        states.write_all(b"null\n").await.unwrap();
        wait_for_visibility(&display, root, false).await;
    }

    drop(states);
    let status = tokio::time::timeout(Duration::from_secs(5), helper.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(status.success());
}

async fn wait_for_visibility(display: &impl Connection, root: u32, expected: bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let windows = display.query_tree(root).unwrap().reply().unwrap();
            let mapped_popup = windows.children.into_iter().any(|window| {
                display
                    .get_window_attributes(window)
                    .unwrap()
                    .reply()
                    .is_ok_and(|attributes| {
                        attributes.override_redirect && attributes.map_state == MapState::VIEWABLE
                    })
            });
            if mapped_popup == expected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("indicator visibility did not become {expected}"));
}
