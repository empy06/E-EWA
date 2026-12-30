//! Byte-string helpers.
//!
//! Engine strings are NUL-terminated bytes in a legacy code page, not UTF-8. Keep them as
//! `Vec<u8>`/`&[u8]` and convert only for display.

use std::borrow::Cow;
use std::cmp::Ordering;

/// Everything before the first NUL.
pub fn until_nul(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    &bytes[..end]
}

/// What `snprintf(buf, cap, "%s", text)` leaves in `buf`: at most `cap - 1` bytes.
pub fn truncate_to_buf(text: &[u8], cap: usize) -> &[u8] {
    let text = until_nul(text);
    &text[..text.len().min(cap.saturating_sub(1))]
}

/// `strlwr`. The engine never calls `setlocale`, so only ASCII letters change.
pub fn to_lower(text: &[u8]) -> Vec<u8> {
    text.to_ascii_lowercase()
}

/// `strcmpi`: compare as lowercased unsigned bytes.
pub fn cmp_ignore_case(a: &[u8], b: &[u8]) -> Ordering {
    let lower = |s: &'_ [u8]| s.iter().map(u8::to_ascii_lowercase).collect::<Vec<_>>();
    lower(until_nul(a)).cmp(&lower(until_nul(b)))
}

pub fn eq_ignore_case(a: &[u8], b: &[u8]) -> bool {
    until_nul(a).eq_ignore_ascii_case(until_nul(b))
}

/// Replace every `from` byte with `to`.
pub fn replace_byte(text: &[u8], from: u8, to: u8) -> Vec<u8> {
    text.iter().map(|&b| if b == from { to } else { b }).collect()
}

/// For log and error messages only.
pub fn display(text: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ascii_is_folded() {
        assert_eq!(to_lower(b"AbC\xc4"), b"abc\xc4");
        assert!(eq_ignore_case(b"ABC\0junk", b"abc"));
        assert!(!eq_ignore_case(b"\xc4", b"\xe4"));
        assert_eq!(cmp_ignore_case(b"B", b"a"), Ordering::Greater);
        assert_eq!(cmp_ignore_case(b"a_", b"aB"), Ordering::Less);
    }

    #[test]
    fn buffer_truncation() {
        assert_eq!(truncate_to_buf(b"abcdef", 4), b"abc");
        assert_eq!(truncate_to_buf(b"ab\0cd", 4), b"ab");
    }
}
