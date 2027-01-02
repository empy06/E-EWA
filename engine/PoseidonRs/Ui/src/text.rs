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

/// C-locale `std::isspace` check matching `MissionHtmlLocalization.cpp`.
#[inline]
fn is_c_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

/// Matches `CountPrintfConversions` (`MissionHtmlLocalization.cpp`).
///
/// Stops at the first NUL byte (`0x00`) to match `const char*` traversal.
pub fn count_printf_conversions(format: &[u8]) -> i32 {
    let mut count = 0_i32;
    let mut i = 0_usize;
    let len = format.len();
    while i < len && format[i] != 0 {
        if format[i] != b'%' {
            i += 1;
            continue;
        }

        i += 1;
        if i >= len || format[i] == 0 {
            break;
        }
        if format[i] == b'%' {
            i += 1;
            continue;
        }

        while i < len && format[i] != 0 && matches!(format[i], b'-' | b'+' | b' ' | b'#' | b'0') {
            i += 1;
        }
        while i < len && format[i] != 0 && format[i].is_ascii_digit() {
            i += 1;
        }
        if i < len && format[i] == b'.' {
            i += 1;
            while i < len && format[i] != 0 && format[i].is_ascii_digit() {
                i += 1;
            }
        }
        while i < len
            && format[i] != 0
            && matches!(format[i], b'h' | b'l' | b'j' | b'z' | b't' | b'L')
        {
            i += 1;
        }
        if i >= len || format[i] == 0 {
            break;
        }

        count = count.wrapping_add(1);
        i += 1;
    }
    count
}

/// Matches `FormatStartsWithPlaceholder` (`MissionHtmlLocalization.cpp`).
///
/// Uses C-locale `std::isspace` and stops at the first NUL byte (`0x00`).
pub fn format_starts_with_placeholder(format: &[u8]) -> bool {
    let mut i = 0_usize;
    while i < format.len() && format[i] != 0 && is_c_space(format[i]) {
        i += 1;
    }
    i < format.len() && format[i] == b'%'
}

/// Matches `GetDirectoryPath` (`MissionHtmlLocalization.cpp`), returning the
/// prefix length including the final `'/'` or `'\\'`, or `0` when none exists.
pub fn get_directory_path_len(filename: &[u8]) -> usize {
    let mut last_sep: Option<usize> = None;
    for (i, &b) in filename.iter().enumerate() {
        if b == 0 {
            break;
        }
        if b == b'/' || b == b'\\' {
            last_sep = Some(i);
        }
    }
    match last_sep {
        Some(idx) => idx + 1,
        None => 0,
    }
}

/// Matches the separator decision of `EnsureTrailingSlash`
/// (`MissionHtmlLocalization.cpp`).
///
/// Returns `0` when `path` is empty or already ends with `'/'` or `'\\'`.
/// Otherwise scans backward and returns `b'\\'` if `'\\'` is found first,
/// else `b'/'`.
pub fn trailing_slash_byte(path: &[u8]) -> u8 {
    let Some(&last) = path.last() else {
        return 0;
    };
    if last == b'/' || last == b'\\' {
        return 0;
    }
    for &b in path.iter().rev() {
        if b == b'\\' {
            return b'\\';
        }
        if b == b'/' {
            return b'/';
        }
    }
    b'/'
}

/// Matches `IsStringtableTokenChar` (`MissionHtmlLocalization.cpp`) using
/// C-locale ASCII `isalnum`.
#[inline]
pub fn is_stringtable_token_char(ch: u8) -> bool {
    ch.is_ascii_alphanumeric() || ch == b'_'
}

/// Matches `FormatGroupUnitLabel` (`InGameUIGroupUnitLabel.hpp`).
pub fn format_group_unit_label(id: i32, leader: i32, show_debug_leader_suffix: bool) -> String {
    if show_debug_leader_suffix && leader >= 0 {
        format!("{id}({leader})")
    } else {
        format!("{id}")
    }
}

/// `Poseidon::Codepage` enum values (`CodepageTranscode.hpp`).
pub const CODEPAGE_UTF8: i32 = 0;
pub const CODEPAGE_CP1252: i32 = 1;
pub const CODEPAGE_CP1250: i32 = 2;
pub const CODEPAGE_CP1251: i32 = 3;

/// Matches `ParseCodepage` (`LanguageRegistry.cpp`).
///
/// Stops at the first NUL byte (`0x00`) to match `const char*` traversal.
pub fn parse_codepage(s: &[u8], fallback: i32) -> i32 {
    let slice = match s.iter().position(|&b| b == 0) {
        Some(idx) => &s[..idx],
        None => s,
    };
    if slice.is_empty() {
        return fallback;
    }
    if slice.eq_ignore_ascii_case(b"CP1250") {
        CODEPAGE_CP1250
    } else if slice.eq_ignore_ascii_case(b"CP1251") {
        CODEPAGE_CP1251
    } else if slice.eq_ignore_ascii_case(b"CP1252") {
        CODEPAGE_CP1252
    } else if slice.eq_ignore_ascii_case(b"UTF8") || slice.eq_ignore_ascii_case(b"UTF-8") {
        CODEPAGE_UTF8
    } else {
        fallback
    }
}

/// Matches `EnsureTrailingSlash` (`MissionLanguageDetector.cpp`).
///
/// Returns `root` unchanged if empty or already ending with `'\\'` or `'/'`;
/// otherwise appends `'/'`.
pub fn ensure_trailing_slash(root: &[u8]) -> Vec<u8> {
    let mut out = root.to_vec();
    if let Some(&tail) = out.last() {
        if tail != b'\\' && tail != b'/' {
            out.push(b'/');
        }
    }
    out
}

/// Matches `IsMissionRelativeAssetPath` (`MissionLanguageDetector.cpp`).
///
/// Mirrors `relPath.GetLength() > 0 && relPath[0] != '\\' && relPath[0] != '/'
/// && !strchr(path, '/') && !strchr(path, '\\')`.
pub fn is_mission_relative_asset_path(rel_path: &[u8]) -> bool {
    let Some(&first) = rel_path.first() else {
        return false;
    };
    if first == b'\\' || first == b'/' {
        return false;
    }
    let c_slice = match rel_path.iter().position(|&b| b == 0) {
        Some(idx) => &rel_path[..idx],
        None => rel_path,
    };
    !c_slice.contains(&b'/') && !c_slice.contains(&b'\\')
}

/// Matches `NormalizeMissionRelativePath` (`MissionLanguageDetector.cpp`).
///
/// Replaces `'\\'` with `'/'`, lowercases each byte with ASCII `tolower`, and
/// strips all leading `'/'` bytes.
pub fn normalize_mission_relative_path(path: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(path.len());
    for &ch in path {
        let c = if ch == b'\\' { b'/' } else { ch };
        out.push(c.to_ascii_lowercase());
    }
    let first_non_slash = out.iter().position(|&b| b != b'/').unwrap_or(out.len());
    out.drain(..first_non_slash);
    out
}

/// Matches the locale alias prefix check in `NormalizeSupportedLanguage`
/// (`SupportedLanguages.cpp`).
///
/// Performs a case-insensitive ASCII prefix match (`!alias.is_empty() && language.len() >= alias.len()`)
/// followed by end-of-string or one of `'_'`, `'.'`, `'@'`, `'-'`.
#[inline]
pub fn is_supported_language_alias_match(language: &[u8], alias: &[u8]) -> bool {
    let len = alias.len();
    if len == 0 || language.len() < len {
        return false;
    }
    let lhs = match language[..len].iter().position(|&b| b == 0) {
        Some(n) => &language[..n],
        None => &language[..len],
    };
    let rhs = match alias.iter().position(|&b| b == 0) {
        Some(n) => &alias[..n],
        None => alias,
    };
    if !lhs.eq_ignore_ascii_case(rhs) {
        return false;
    }
    language.len() == len || matches!(language[len], b'_' | b'.' | b'@' | b'-')
}

/// Matches the POSIX locale alias prefix check in `DetectSystemLanguage`
/// (`SupportedLanguages.cpp`).
///
/// Performs a case-sensitive prefix match (`!alias.is_empty() && loc.len() >= alias.len()`)
/// followed by end-of-string or one of `'_'`, `'.'`, `'@'`.
#[inline]
pub fn is_posix_locale_alias_match(loc: &[u8], alias: &[u8]) -> bool {
    let len = alias.len();
    if len == 0 || loc.len() < len {
        return false;
    }
    if &loc[..len] != alias {
        return false;
    }
    loc.len() == len || matches!(loc[len], b'_' | b'.' | b'@')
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
        for &b in b"azAZ09_\"" {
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

    #[test]
    fn mission_html_localization_helpers() {
        // count_printf_conversions
        assert_eq!(count_printf_conversions(b""), 0);
        assert_eq!(count_printf_conversions(b"plain text"), 0);
        assert_eq!(count_printf_conversions(b"%%"), 0);
        assert_eq!(count_printf_conversions(b"%% %d"), 1);
        assert_eq!(count_printf_conversions(b"Briefing: %s (%s, %d)"), 3);
        assert_eq!(count_printf_conversions(b"%-+ #012.34llx %zu %10.2f"), 3);
        assert_eq!(count_printf_conversions(b"%"), 0);
        assert_eq!(count_printf_conversions(b"%10"), 0);
        assert_eq!(count_printf_conversions(b"%10."), 0);
        assert_eq!(count_printf_conversions(b"%10.2ll"), 0);
        assert_eq!(count_printf_conversions(b"a %d\0%s %d"), 1);
        assert_eq!(count_printf_conversions(b"%%%d%%"), 1);

        // format_starts_with_placeholder (C-locale isspace includes \x0b)
        assert!(format_starts_with_placeholder(b"%s"));
        assert!(format_starts_with_placeholder(b" \t\n\x0b\x0c\r%d"));
        assert!(format_starts_with_placeholder(b"%%"));
        assert!(!format_starts_with_placeholder(b""));
        assert!(!format_starts_with_placeholder(b"   "));
        assert!(!format_starts_with_placeholder(b"Briefing %s"));
        assert!(!format_starts_with_placeholder(b" \0%s"));

        // get_directory_path_len
        assert_eq!(get_directory_path_len(b""), 0);
        assert_eq!(get_directory_path_len(b"mission.sqm"), 0);
        assert_eq!(get_directory_path_len(b"a/b/c.html"), 4);
        assert_eq!(get_directory_path_len(b"a\\b\\c.html"), 4);
        assert_eq!(get_directory_path_len(b"a/b\\c.html"), 4);
        assert_eq!(get_directory_path_len(b"/"), 1);
        assert_eq!(get_directory_path_len(b"a/b\0c/d"), 2);

        // trailing_slash_byte
        assert_eq!(trailing_slash_byte(b""), 0);
        assert_eq!(trailing_slash_byte(b"dir/"), 0);
        assert_eq!(trailing_slash_byte(b"dir\\"), 0);
        assert_eq!(trailing_slash_byte(b"dir"), b'/');
        assert_eq!(trailing_slash_byte(b"a\\b"), b'\\');
        assert_eq!(trailing_slash_byte(b"a/b\\c"), b'\\');
        assert_eq!(trailing_slash_byte(b"a\\b/c"), b'/');

        // is_stringtable_token_char
        for &b in b"azAZ09_" {
            assert!(is_stringtable_token_char(b));
        }
        for &b in &[b'-', b' ', b'.', b'$', b'@', 0x00, 0x80, 0xFF] {
            assert!(!is_stringtable_token_char(b));
        }
    }

    #[test]
    fn group_unit_label_formatting() {
        assert_eq!(format_group_unit_label(1, 0, true), "1(0)");
        assert_eq!(format_group_unit_label(12, 5, true), "12(5)");
        assert_eq!(format_group_unit_label(12, -1, true), "12");
        assert_eq!(format_group_unit_label(12, 5, false), "12");
        assert_eq!(format_group_unit_label(-3, 0, true), "-3(0)");
        assert_eq!(format_group_unit_label(i32::MIN, i32::MAX, true), "-2147483648(2147483647)");
    }

    #[test]
    fn parse_codepage_matches_cpp() {
        assert_eq!(parse_codepage(b"", CODEPAGE_CP1252), CODEPAGE_CP1252);
        assert_eq!(parse_codepage(b"\0CP1250", CODEPAGE_CP1251), CODEPAGE_CP1251);
        assert_eq!(parse_codepage(b"CP1250", CODEPAGE_UTF8), CODEPAGE_CP1250);
        assert_eq!(parse_codepage(b"cp1250", CODEPAGE_UTF8), CODEPAGE_CP1250);
        assert_eq!(parse_codepage(b"Cp1251", CODEPAGE_UTF8), CODEPAGE_CP1251);
        assert_eq!(parse_codepage(b"cp1252", CODEPAGE_UTF8), CODEPAGE_CP1252);
        assert_eq!(parse_codepage(b"utf8", CODEPAGE_CP1252), CODEPAGE_UTF8);
        assert_eq!(parse_codepage(b"UTF-8", CODEPAGE_CP1252), CODEPAGE_UTF8);
        assert_eq!(parse_codepage(b"utf-8\0garbage", CODEPAGE_CP1252), CODEPAGE_UTF8);
        assert_eq!(parse_codepage(b"latin1", CODEPAGE_CP1250), CODEPAGE_CP1250);
        assert_eq!(parse_codepage(b"CP1250 ", CODEPAGE_CP1251), CODEPAGE_CP1251);
    }

    #[test]
    fn mission_language_detector_path_helpers() {
        // ensure_trailing_slash
        assert_eq!(ensure_trailing_slash(b""), b"");
        assert_eq!(ensure_trailing_slash(b"dir"), b"dir/");
        assert_eq!(ensure_trailing_slash(b"dir/"), b"dir/");
        assert_eq!(ensure_trailing_slash(b"dir\\"), b"dir\\");
        assert_eq!(ensure_trailing_slash(b"a\\b"), b"a\\b/");
        assert_eq!(ensure_trailing_slash(b"/"), b"/");
        assert_eq!(ensure_trailing_slash(b"\\"), b"\\");

        // is_mission_relative_asset_path
        assert!(!is_mission_relative_asset_path(b""));
        assert!(!is_mission_relative_asset_path(b"/foo.ogg"));
        assert!(!is_mission_relative_asset_path(b"\\foo.ogg"));
        assert!(!is_mission_relative_asset_path(b"sound/foo.ogg"));
        assert!(!is_mission_relative_asset_path(b"sound\\foo.ogg"));
        assert!(is_mission_relative_asset_path(b"foo.ogg"));
        assert!(is_mission_relative_asset_path(b"voice_01.wss"));
        assert!(is_mission_relative_asset_path(b"foo.ogg\0sound/bar.ogg"));
        assert!(is_mission_relative_asset_path(b"\0/bar"));

        // normalize_mission_relative_path
        assert_eq!(normalize_mission_relative_path(b""), b"");
        assert_eq!(normalize_mission_relative_path(b"///\\\\\\"), b"");
        assert_eq!(
            normalize_mission_relative_path(b"\\Sound\\Radio\\Msg01.OGG"),
            b"sound/radio/msg01.ogg"
        );
        assert_eq!(normalize_mission_relative_path(b"/a/B\\c/"), b"a/b/c/");
        assert_eq!(normalize_mission_relative_path(b"plain.txt"), b"plain.txt");
    }

    #[test]
    fn supported_language_alias_prefix_matching() {
        // NormalizeSupportedLanguage: case-insensitive ASCII + '_', '.', '@', '-' or EOS.
        assert!(!is_supported_language_alias_match(b"en", b""));
        assert!(!is_supported_language_alias_match(b"e", b"en"));
        assert!(is_supported_language_alias_match(b"en", b"en"));
        assert!(is_supported_language_alias_match(b"EN", b"en"));
        assert!(is_supported_language_alias_match(b"en_US", b"en"));
        assert!(is_supported_language_alias_match(b"En.UTF-8", b"en"));
        assert!(is_supported_language_alias_match(b"en@latin", b"en"));
        assert!(is_supported_language_alias_match(b"en-GB", b"en"));
        assert!(!is_supported_language_alias_match(b"eng", b"en"));
        assert!(!is_supported_language_alias_match(b"fr_FR", b"en"));
        assert!(!is_supported_language_alias_match(b"en/US", b"en"));
        assert!(is_supported_language_alias_match(b"en\0xx", b"EN\0yy"));
        assert!(!is_supported_language_alias_match(b"en\0xx", b"fr\0yy"));

        // DetectSystemLanguage (POSIX): case-sensitive + '_', '.', '@' or EOS (no '-').
        assert!(!is_posix_locale_alias_match(b"en", b""));
        assert!(!is_posix_locale_alias_match(b"e", b"en"));
        assert!(is_posix_locale_alias_match(b"en", b"en"));
        assert!(!is_posix_locale_alias_match(b"EN", b"en"));
        assert!(is_posix_locale_alias_match(b"en_US.UTF-8", b"en"));
        assert!(is_posix_locale_alias_match(b"en.UTF-8", b"en"));
        assert!(is_posix_locale_alias_match(b"en@euro", b"en"));
        assert!(!is_posix_locale_alias_match(b"en-GB", b"en"));
        assert!(!is_posix_locale_alias_match(b"eng", b"en"));
        assert!(!is_posix_locale_alias_match(b"EN_US", b"en"));
    }
}
