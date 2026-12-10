//! Converte teclas do egui nas sequências que programas de terminal esperam.

use eframe::egui::{Key, Modifiers};

/// `None` quando a tecla não tem sequência própria; nesse caso o texto digitado
/// chega separadamente, já com acentos e layout do teclado aplicados.
pub fn encode(key: Key, mods: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    // Codificação de modificadores do xterm: 1 + shift(1) + alt(2) + ctrl(4).
    let modifier = 1 + mods.shift as u8 + 2 * mods.alt as u8 + 4 * mods.ctrl as u8;
    let letter = |c: char| {
        Some(if modifier > 1 {
            format!("\x1b[1;{modifier}{c}").into_bytes()
        } else if app_cursor || matches!(c, 'P'..='S') {
            format!("\x1bO{c}").into_bytes()
        } else {
            format!("\x1b[{c}").into_bytes()
        })
    };
    let tilde = |n: u8| {
        Some(if modifier > 1 {
            format!("\x1b[{n};{modifier}~").into_bytes()
        } else {
            format!("\x1b[{n}~").into_bytes()
        })
    };
    let maybe_alt = |bytes: &[u8]| {
        let mut out = if mods.alt { vec![0x1b] } else { vec![] };
        out.extend_from_slice(bytes);
        Some(out)
    };

    match key {
        Key::ArrowUp => letter('A'),
        Key::ArrowDown => letter('B'),
        Key::ArrowRight => letter('C'),
        Key::ArrowLeft => letter('D'),
        Key::Home => letter('H'),
        Key::End => letter('F'),
        Key::F1 => letter('P'),
        Key::F2 => letter('Q'),
        Key::F3 => letter('R'),
        Key::F4 => letter('S'),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::F5 => tilde(15),
        Key::F6 => tilde(17),
        Key::F7 => tilde(18),
        Key::F8 => tilde(19),
        Key::F9 => tilde(20),
        Key::F10 => tilde(21),
        Key::F11 => tilde(23),
        Key::F12 => tilde(24),
        // Shift+Enter e Ctrl+Enter quebram a linha sem enviar a mensagem (Ctrl+J).
        Key::Enter if mods.shift || mods.ctrl => Some(b"\n".to_vec()),
        Key::Enter => maybe_alt(b"\r"),
        Key::Tab if mods.shift => Some(b"\x1b[Z".to_vec()),
        Key::Tab => maybe_alt(b"\t"),
        Key::Escape => maybe_alt(b"\x1b"),
        // Ctrl+Backspace apaga a palavra anterior (Ctrl+W).
        Key::Backspace if mods.ctrl => Some(vec![0x17]),
        Key::Backspace => maybe_alt(b"\x7f"),
        Key::Space if mods.ctrl => Some(vec![0]),
        _ if mods.ctrl => {
            let byte = match key {
                Key::OpenBracket => 0x1b,
                Key::Backslash => 0x1c,
                Key::CloseBracket => 0x1d,
                Key::Minus | Key::Slash => 0x1f,
                _ => match key.name().as_bytes() {
                    [c @ b'A'..=b'Z'] => c - b'A' + 1,
                    _ => return None,
                },
            };
            maybe_alt(&[byte])
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(key: Key, mods: Modifiers) -> Vec<u8> {
        encode(key, mods, false).unwrap()
    }

    #[test]
    fn common_keys() {
        assert_eq!(enc(Key::Enter, Modifiers::NONE), b"\r");
        assert_eq!(enc(Key::Enter, Modifiers::SHIFT), b"\n");
        assert_eq!(enc(Key::Backspace, Modifiers::NONE), b"\x7f");
        assert_eq!(enc(Key::ArrowUp, Modifiers::NONE), b"\x1b[A");
        assert_eq!(
            encode(Key::ArrowUp, Modifiers::NONE, true).unwrap(),
            b"\x1bOA"
        );
        assert_eq!(enc(Key::ArrowLeft, Modifiers::CTRL), b"\x1b[1;5D");
        assert_eq!(enc(Key::C, Modifiers::CTRL), [3]);
        assert_eq!(enc(Key::Tab, Modifiers::SHIFT), b"\x1b[Z");
        assert_eq!(encode(Key::A, Modifiers::NONE, false), None);
        assert_eq!(encode(Key::Num1, Modifiers::CTRL, false), None);
    }
}
