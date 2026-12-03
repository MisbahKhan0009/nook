//! Copy to the system clipboard through the terminal (OSC 52), no clipboard crate.

use std::io::Write;

/// Largest text sent in one sequence; terminals drop or truncate much bigger ones.
pub const MAX_COPY: usize = 64 * 1024;

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding.
pub fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The OSC 52 sequence that puts `text` on the clipboard (`c` selection), BEL-terminated.
pub fn osc52(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", base64(text.as_bytes()))
}

/// Keep the last `max` bytes of `text`, cut on a line start when possible.
pub fn tail_bytes(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut start = text.len() - max;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    match text[start..].find('\n') {
        Some(nl) if start + nl + 1 < text.len() => &text[start + nl + 1..],
        _ => &text[start..],
    }
}

/// Write the sequence to nook's own terminal.
pub fn copy(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(osc52(tail_bytes(text, MAX_COPY)).as_bytes());
    let _ = out.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648_vectors() {
        for (i, o) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(i.as_bytes()), o, "{i}");
        }
        assert_eq!(base64(&[0xff, 0xfe, 0xfd]), "//79");
    }

    #[test]
    fn osc52_wraps_the_payload() {
        assert_eq!(osc52("hi"), "\x1b]52;c;aGk=\x07");
    }

    #[test]
    fn tail_cuts_on_a_line_start() {
        assert_eq!(tail_bytes("abc", 10), "abc");
        assert_eq!(tail_bytes("aaaa\nbbbb\ncccc", 8), "cccc");
        assert_eq!(tail_bytes("é1234567", 7), "1234567");
        // No newline in the kept part: cut as is.
        assert_eq!(tail_bytes("abcdefgh", 3), "fgh");
    }
}
