//! UTF-8 text wrapping helpers ported from `engine/Poseidon/UI/Controls/HtmlTextWrap.hpp`
//! and `engine/Poseidon/Foundation/Strings/Mbcs.cpp`.

/// Matches `IsUtf8ContinuationByte` in `Mbcs.cpp`.
#[inline]
pub(crate) fn is_utf8_continuation_byte(c: u8) -> bool {
    (c & 0xC0) == 0x80
}

/// Matches `Utf8SequenceLength` in `Mbcs.cpp`.
#[inline]
pub(crate) fn utf8_sequence_length(lead: u8) -> usize {
    if lead < 0x80 {
        1
    } else if (lead & 0xE0) == 0xC0 {
        2
    } else if (lead & 0xF0) == 0xE0 {
        3
    } else if (lead & 0xF8) == 0xF0 {
        4
    } else {
        1
    }
}

/// Matches `Utf8CodepointBytes` in `Mbcs.cpp`, bounded by `bytes.len()`.
///
/// Returns `0` for an empty slice or a leading NUL byte (`0x00`).
pub fn utf8_codepoint_bytes(bytes: &[u8]) -> usize {
    let Some(&lead) = bytes.first() else {
        return 0;
    };
    if lead == 0 {
        return 0;
    }
    let step = utf8_sequence_length(lead).min(bytes.len());
    for (i, &c) in bytes.iter().enumerate().take(step).skip(1) {
        if c == 0 || !is_utf8_continuation_byte(c) {
            return i;
        }
    }
    step
}

/// Matches `HtmlTextWrap::IsWrapWhitespace` in `HtmlTextWrap.hpp`.
#[inline]
pub fn is_wrap_whitespace(bytes: &[u8]) -> bool {
    bytes.len() == 1 && bytes[0] <= 32
}

/// Matches `HtmlTextWrap::ComputeWrapBreaks` in `HtmlTextWrap.hpp`.
///
/// Returns byte offsets where line breaks should be inserted. Preserves the
/// `cur_w <= 0.0` forward-progress behavior when a single glyph exceeds
/// `line_width`.
pub fn compute_wrap_breaks(
    text: &[u8],
    line_width: f32,
    mut measure: impl FnMut(&[u8]) -> f32,
) -> Vec<usize> {
    let mut breaks = Vec::new();
    let mut cur_w = 0.0_f32;
    let mut word_w = 0.0_f32;
    let mut word_i: isize = -1;
    let n = text.len();
    let mut i = 0usize;

    while i < n {
        let j = i;
        let char_bytes = utf8_codepoint_bytes(&text[i..]);
        if char_bytes == 0 {
            break;
        }
        let ch = &text[i..i + char_bytes];
        if is_wrap_whitespace(ch) {
            word_i = (i + char_bytes) as isize;
            word_w = cur_w;
        }

        let c_w = measure(ch);
        if cur_w + c_w > line_width {
            if word_w > 0.0_f32 {
                breaks.push(word_i as usize);
                i = word_i as usize;
            } else {
                if cur_w <= 0.0_f32 {
                    cur_w += c_w;
                    i += char_bytes;
                    continue;
                }
                breaks.push(j);
                i = j;
            }
            cur_w = 0.0_f32;
            word_w = 0.0_f32;
            word_i = i as isize;
        } else {
            cur_w += c_w;
            i += char_bytes;
        }
    }

    breaks
}

/// Matches `IsPartOfWord` (`AutoComplete.cpp`) using C-locale ASCII `isalnum`.
#[inline]
pub fn autocomplete_is_part_of_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'"'
}

/// Matches `WordFilter` (`AutoComplete.cpp`) using C-locale ASCII `isalnum`.
#[inline]
pub fn autocomplete_word_filter(first_byte: u8) -> bool {
    first_byte.is_ascii_alphanumeric() || first_byte == b'_'
}

/// Returns the start byte index of the typed word ending at `caret`,
/// matching `GetTypedWord` (`AutoComplete.cpp`).
///
/// Negative `caret` returns `0`; `caret` past `bytes.len()` is clamped to
/// `bytes.len()`.
pub fn autocomplete_typed_word_start(bytes: &[u8], caret: i32) -> usize {
    if caret <= 0 {
        return 0;
    }
    let mut pos = (caret as usize).min(bytes.len());
    while pos > 0 {
        if !autocomplete_is_part_of_word(bytes[pos - 1]) {
            break;
        }
        pos -= 1;
    }
    pos
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_whitespace_checks_ascii_control_and_space() {
        assert!(is_wrap_whitespace(b" "));
        assert!(is_wrap_whitespace(b"\t"));
        assert!(is_wrap_whitespace(b"\n"));
        assert!(is_wrap_whitespace(&[0]));
        assert!(is_wrap_whitespace(&[32]));
        assert!(!is_wrap_whitespace(&[33]));
        assert!(!is_wrap_whitespace(b"  "));
        assert!(!is_wrap_whitespace(b""));
        assert!(!is_wrap_whitespace("я".as_bytes()));
    }

    #[test]
    fn utf8_codepoint_bytes_handles_multibyte_and_truncation() {
        assert_eq!(utf8_codepoint_bytes(b""), 0);
        assert_eq!(utf8_codepoint_bytes(b"\0abc"), 0);
        assert_eq!(utf8_codepoint_bytes(b"a"), 1);
        let ya = "я".as_bytes();
        assert_eq!(utf8_codepoint_bytes(ya), 2);
        assert_eq!(utf8_codepoint_bytes(&ya[..1]), 1);
        assert_eq!(utf8_codepoint_bytes("€".as_bytes()), 3);
        assert_eq!(utf8_codepoint_bytes("😀".as_bytes()), 4);
    }

    #[test]
    fn compute_wrap_breaks_cyrillic_and_forward_progress() {
        let text = "яяя яяя".as_bytes();
        let breaks =
            compute_wrap_breaks(text, 3.5, |ch| if is_wrap_whitespace(ch) { 0.5 } else { 1.0 });
        assert_eq!(breaks, vec![7]);

        // Empty text produces no breaks.
        assert!(compute_wrap_breaks(b"", 10.0, |_| 1.0).is_empty());

        // Single glyph wider than line_width still advances (cur_w <= 0 branch),
        // then breaks before the second glyph.
        let breaks_wide = compute_wrap_breaks(b"ab", 0.5, |_| 2.0);
        assert_eq!(breaks_wide, vec![1]);

        // Glyph wider than line_width after a normal glyph breaks before the wide glyph.
        let breaks_after = compute_wrap_breaks(b"ab", 1.5, |_| 1.0);
        assert_eq!(breaks_after, vec![1]);

        // Zero-width line width still terminates, breaking between glyphs.
        let breaks_zero = compute_wrap_breaks(b"abc", 0.0, |_| 1.0);
        assert_eq!(breaks_zero, vec![1, 2]);

        // NaN line width never triggers break (cur_w + c_w > NaN is false).
        let breaks_nan = compute_wrap_breaks(b"abc", f32::NAN, |_| 1.0);
        assert!(breaks_nan.is_empty());
    }

    #[test]
    fn autocomplete_word_classification_and_start() {
        for &b in &[b'a', b'z', b'A', b'Z', b'0', b'9', b'_', b'"'] {
            assert!(autocomplete_is_part_of_word(b), "expected part of word: {b}");
        }
        for &b in &[b' ', b'.', b'-', b'\0', b'(', b'\'', 0x80, 0xFF] {
            assert!(!autocomplete_is_part_of_word(b), "expected delimiter: {b}");
        }

        assert!(autocomplete_word_filter(b'a'));
        assert!(autocomplete_word_filter(b'9'));
        assert!(autocomplete_word_filter(b'_'));
        assert!(!autocomplete_word_filter(b'"'));
        assert!(!autocomplete_word_filter(b'\0'));
        assert!(!autocomplete_word_filter(0xC3));

        assert_eq!(autocomplete_typed_word_start(b"hello world", 5), 0);
        assert_eq!(autocomplete_typed_word_start(b"hello world", 11), 6);
        assert_eq!(autocomplete_typed_word_start(b"hello \"foo_bar", 14), 6);
        assert_eq!(autocomplete_typed_word_start(b"hello ", 6), 6);
        assert_eq!(autocomplete_typed_word_start(b"abc", 0), 0);
        assert_eq!(autocomplete_typed_word_start(b"abc", -3), 0);
        assert_eq!(autocomplete_typed_word_start(b"a bc", 100), 2);
        assert_eq!(autocomplete_typed_word_start(b"", 5), 0);
    }
}
