// SPDX-License-Identifier: Apache-2.0

//! The keys of the TIM-011 keyboard: where each one sits, what is printed on
//! it, where it is in the matrix, and which key of a PC stands for it.

/// One key.
pub struct Key {
    /// The legend. A `|` separates the shifted symbol from the plain one.
    pub label: &'static str,
    /// Matrix row.
    pub row: u8,
    /// Matrix bit.
    pub bit: u8,
    /// The left edge, in tenths of a key width.
    pub x: u16,
    /// The line on the keyboard, 0 at the top.
    pub line: u8,
    /// The width, in tenths of a key width.
    pub width: u16,
    /// The `KeyboardEvent.code` names that press this key.
    pub codes: &'static [&'static str],
}

const fn key(
    label: &'static str,
    row: u8,
    bit: u8,
    line: u8,
    x: u16,
    width: u16,
    codes: &'static [&'static str],
) -> Key {
    Key {
        label,
        row,
        bit,
        x,
        line,
        width,
        codes,
    }
}

/// Every key, by line and then from left to right.
pub const KEYS: &[Key] = &[
    key("SET UP", 11, 3, 0, 4, 17, &["End"]),
    key("F1", 10, 7, 0, 23, 10, &["F1"]),
    key("F2", 9, 3, 0, 33, 10, &["F2"]),
    key("F3", 8, 3, 0, 43, 10, &["F3"]),
    key("F4", 7, 7, 0, 53, 10, &["F4"]),
    key("F5", 6, 7, 0, 63, 10, &["F5"]),
    key("F6", 5, 7, 0, 73, 10, &["F6"]),
    key("F7", 4, 7, 0, 83, 10, &["F7"]),
    key("F8", 3, 7, 0, 93, 10, &["F8"]),
    key("F9", 2, 7, 0, 103, 10, &["F9"]),
    key("F10", 1, 7, 0, 113, 10, &["F10"]),
    key("F11", 0, 7, 0, 123, 10, &["F11"]),
    key("↑", 0, 0, 0, 133, 10, &["ArrowUp"]),
    key("↓", 1, 0, 0, 143, 10, &["ArrowDown"]),
    key("←", 4, 0, 0, 153, 10, &["ArrowLeft"]),
    key("→", 5, 0, 0, 163, 10, &["ArrowRight"]),
    key("COPY", 6, 0, 0, 173, 10, &["F12"]),
    key("PF1", 7, 0, 0, 183, 10, &["NumLock"]),
    key("PF2", 8, 0, 0, 193, 10, &["NumpadDivide"]),
    key("PF3", 11, 0, 0, 203, 10, &["NumpadMultiply"]),
    key("PF4", 12, 0, 0, 213, 10, &["PageUp"]),
    key("ESC", 12, 6, 1, 13, 10, &["Escape"]),
    key("!|1", 11, 4, 1, 23, 10, &["Digit1"]),
    key("\"|2", 10, 6, 1, 33, 10, &["Digit2"]),
    key("#|3", 9, 4, 1, 43, 10, &["Digit3"]),
    key("$|4", 8, 4, 1, 53, 10, &["Digit4"]),
    key("%|5", 7, 6, 1, 63, 10, &["Digit5"]),
    key("&|6", 6, 6, 1, 73, 10, &["Digit6"]),
    key("'|7", 4, 6, 1, 83, 10, &["Digit7"]),
    key("(|8", 3, 6, 1, 93, 10, &["Digit8"]),
    key(")|9", 2, 6, 1, 103, 10, &["Digit9"]),
    key("=|0", 1, 6, 1, 113, 10, &["Digit0"]),
    key("?|/", 0, 6, 1, 123, 10, &["Minus"]),
    key("*|+", 0, 2, 1, 133, 10, &["Equal"]),
    key("BRK", 1, 2, 1, 143, 10, &["Insert", "Pause"]),
    key("BS", 4, 1, 1, 153, 10, &["Backspace"]),
    key("7", 7, 1, 1, 183, 10, &["Numpad7"]),
    key("8", 8, 1, 1, 193, 10, &["Numpad8"]),
    key("9", 11, 1, 1, 203, 10, &["Numpad9"]),
    key("-", 12, 1, 1, 213, 10, &["NumpadSubtract"]),
    key("TAB", 11, 5, 2, 8, 19, &["Tab"]),
    key("Q", 10, 5, 2, 27, 10, &["KeyQ"]),
    key("W", 9, 5, 2, 37, 10, &["KeyW"]),
    key("E", 8, 5, 2, 47, 10, &["KeyE"]),
    key("R", 7, 5, 2, 57, 10, &["KeyR"]),
    key("T", 6, 5, 2, 67, 10, &["KeyT"]),
    key("Y", 5, 6, 2, 77, 10, &["KeyY"]),
    key("U", 4, 5, 2, 87, 10, &["KeyU"]),
    key("I", 3, 5, 2, 97, 10, &["KeyI"]),
    key("O", 2, 5, 2, 107, 10, &["KeyO"]),
    key("P", 1, 5, 2, 117, 10, &["KeyP"]),
    key("Š {|[", 0, 5, 2, 127, 10, &["BracketLeft"]),
    key("Đ ¦|\\", 0, 1, 2, 137, 10, &["BracketRight"]),
    key("DELETE", 1, 1, 2, 147, 16, &["Delete"]),
    key("4", 7, 2, 2, 183, 10, &["Numpad4"]),
    key("5", 8, 2, 2, 193, 10, &["Numpad5"]),
    key("6", 11, 2, 2, 203, 10, &["Numpad6"]),
    key(",", 12, 2, 2, 213, 10, &["NumpadAdd", "NumpadComma"]),
    key("CTL", 12, 4, 3, 0, 10, &["ControlLeft", "ControlRight"]),
    key("CAPS", 10, 4, 3, 10, 20, &["CapsLock"]),
    key("A", 9, 6, 3, 30, 10, &["KeyA"]),
    key("S", 8, 6, 3, 40, 10, &["KeyS"]),
    key("D", 7, 4, 3, 50, 10, &["KeyD"]),
    key("F", 6, 4, 3, 60, 10, &["KeyF"]),
    key("G", 5, 5, 3, 70, 10, &["KeyG"]),
    key("H", 4, 4, 3, 80, 10, &["KeyH"]),
    key("J", 3, 4, 3, 90, 10, &["KeyJ"]),
    key("K", 2, 4, 3, 100, 10, &["KeyK"]),
    key("L", 1, 4, 3, 110, 10, &["KeyL"]),
    key("Č ~|^", 0, 4, 3, 120, 10, &["Semicolon"]),
    key("Ć }|]", 2, 2, 3, 130, 10, &["Quote"]),
    key("Ž `|@", 2, 1, 3, 140, 10, &["Backslash"]),
    key("RET", 5, 2, 3, 150, 16, &["Enter"]),
    key("1", 6, 2, 3, 183, 10, &["Numpad1"]),
    key("2", 10, 2, 3, 193, 10, &["Numpad2"]),
    key("3", 10, 1, 3, 203, 10, &["Numpad3"]),
    key(".", 10, 0, 3, 213, 10, &["NumpadDecimal"]),
    key("SHIFT", 11, 7, 4, 4, 18, &["ShiftLeft"]),
    key(">|<", 10, 3, 4, 25, 10, &["IntlBackslash", "Backquote"]),
    key("Z", 9, 7, 4, 35, 10, &["KeyZ"]),
    key("X", 8, 7, 4, 45, 10, &["KeyX"]),
    key("C", 7, 3, 4, 55, 10, &["KeyC"]),
    key("V", 6, 3, 4, 65, 10, &["KeyV"]),
    key("B", 5, 4, 4, 75, 10, &["KeyB"]),
    key("N", 4, 3, 4, 85, 10, &["KeyN"]),
    key("M", 3, 3, 4, 95, 10, &["KeyM"]),
    key(";|,", 2, 3, 4, 105, 10, &["Comma"]),
    key(":|.", 1, 3, 4, 115, 10, &["Period"]),
    key("_|-", 0, 3, 4, 125, 10, &["Slash"]),
    key("SHIFT", 3, 2, 4, 135, 18, &["ShiftRight"]),
    key("LF", 3, 0, 4, 155, 10, &["PageDown", "AltRight"]),
    key("0", 9, 2, 4, 183, 20, &["Numpad0"]),
    key("ENTER", 9, 1, 4, 203, 20, &["NumpadEnter"]),
    key("", 5, 3, 5, 44, 78, &["Space"]),
];

/// The matrix position of the left Shift key.
pub const SHIFT: (u8, u8) = (11, 7);
/// The matrix position of the Ctl key.
pub const CONTROL: (u8, u8) = (12, 4);

/// How to type a character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    pub row: u8,
    pub bit: u8,
    pub shift: bool,
    pub control: bool,
}

/// The key, and Shift or Ctl, that types an ASCII character.
pub fn stroke(c: char) -> Option<Stroke> {
    let make = |row, bit, shift, control| Stroke {
        row,
        bit,
        shift,
        control,
    };
    let special = match c {
        '\r' | '\n' => Some((5, 2)),
        '\t' => Some((11, 5)),
        ' ' => Some((5, 3)),
        '\u{8}' => Some((4, 1)),
        '\u{1b}' => Some((12, 6)),
        '\u{7f}' => Some((1, 1)),
        _ => None,
    };
    if let Some((row, bit)) = special {
        return Some(make(row, bit, false, false));
    }
    if c.is_ascii_control() {
        let s = stroke((c as u8 | 0x60) as char)?;
        return Some(make(s.row, s.bit, false, true));
    }
    let wanted = if c == '|' { '¦' } else { c };
    // The main block comes before the keypad on lines 1 to 4, and the
    // keypad sends codes of its own, so it is left out.
    for k in KEYS.iter().filter(|k| k.line > 0 && k.x < 170) {
        let text = k.label;
        if text.chars().count() == 1 {
            if text.eq_ignore_ascii_case(c.encode_utf8(&mut [0; 4])) {
                return Some(make(k.row, k.bit, c.is_ascii_uppercase(), false));
            }
        } else if let Some((upper, lower)) = text.split_once('|') {
            if upper.ends_with(wanted) {
                return Some(make(k.row, k.bit, true, false));
            }
            if lower.starts_with(wanted) {
                return Some(make(k.row, k.bit, false, false));
            }
        }
    }
    None
}

/// The layout as JSON, for a page that draws the keyboard.
pub fn json() -> String {
    let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    let keys: Vec<String> = KEYS
        .iter()
        .map(|k| {
            let codes: Vec<String> = k.codes.iter().map(|c| quote(c)).collect();
            format!(
                "{{\"label\":{},\"row\":{},\"bit\":{},\"x\":{},\"line\":{},\"width\":{},\"codes\":[{}]}}",
                quote(k.label),
                k.row,
                k.bit,
                k.x,
                k.line,
                k.width,
                codes.join(",")
            )
        })
        .collect();
    format!("[{}]", keys.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_keys_share_a_place() {
        for (i, a) in KEYS.iter().enumerate() {
            assert!(usize::from(a.row) < crate::keyboard::ROWS);
            for b in &KEYS[i + 1..] {
                assert_ne!((a.row, a.bit), (b.row, b.bit), "{}", b.label);
                let apart = a.line != b.line || a.x + a.width <= b.x;
                assert!(apart, "{} covers {}", a.label, b.label);
                assert!(!a.codes.iter().any(|c| b.codes.contains(c)));
            }
        }
    }

    #[test]
    fn every_printable_character_can_be_typed() {
        for c in ' '..='~' {
            assert!(stroke(c).is_some(), "{c:?}");
        }
        let star = stroke('*').unwrap();
        assert_eq!((star.row, star.bit, star.shift), (0, 2, true));
        let c = stroke('\u{3}').unwrap();
        assert_eq!((c.row, c.bit, c.control), (7, 3, true));
    }
}
