use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput,
};
use anyhow::{Result, ensure};

fn key_pair(unit: u16) -> [INPUT; 2] {
    [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP].map(|flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wScan: unit,
                dwFlags: flags,
                ..Default::default()
            },
        },
    })
}

pub(super) fn insert(text: &str) -> Result<()> {
    let mut chars = text.chars().peekable();
    let mut events = Vec::with_capacity(128);
    while chars.peek().is_some() {
        events.clear();
        for ch in chars.by_ref().take(32) {
            for &unit in ch.encode_utf16(&mut [0; 2]).iter() {
                events.extend(key_pair(unit));
            }
        }
        // SAFETY: Events contain initialized keyboard inputs, borrow no data and live for the call.
        let sent = unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
        ensure!(
            sent as usize == events.len(),
            "Windows could not type the complete transcription. Focus an editable field in a non-elevated application"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_events_preserve_accents_and_surrogate_pairs() {
        let actual: Vec<_> = "ç😀"
            .encode_utf16()
            .flat_map(key_pair)
            .map(|event| {
                assert_eq!(event.r#type, INPUT_KEYBOARD);
                // SAFETY: key_pair always initializes the keyboard member of INPUT_0.
                let key = unsafe { event.Anonymous.ki };
                (key.wVk.0, key.wScan, key.dwFlags)
            })
            .collect();
        let expected: Vec<_> = [0x00e7, 0xd83d, 0xde00]
            .into_iter()
            .flat_map(|unit| {
                [
                    (0, unit, KEYEVENTF_UNICODE),
                    (0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                ]
            })
            .collect();
        assert_eq!(actual, expected);
    }
}
