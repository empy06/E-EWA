//! Scroll-list helpers ported from `engine/Poseidon/UI/Options/OptionsScrollList.cpp`.

use crate::text::utf8_codepoint_bytes;

pub const K_VISIBLE_SLOTS: i32 = 9;
pub const K_PAUSE_MS: u32 = 1000;
pub const K_SCROLL_PERIOD_MS: u32 = 100;
pub const K_MARQUEE_SEP_LEN: i32 = 1;

/// Mirrors `OptionsScrollList::Kind`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Stepper = 0,
    Boolean = 1,
    Slider = 2,
    Meter = 3,
    Header = 4,
    Action = 5,
    Binding = 6,
}

impl RowKind {
    pub fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::Stepper),
            1 => Some(Self::Boolean),
            2 => Some(Self::Slider),
            3 => Some(Self::Meter),
            4 => Some(Self::Header),
            5 => Some(Self::Action),
            6 => Some(Self::Binding),
            _ => None,
        }
    }
}

/// Mirrors `OptionsScrollList::SlotForControlIdc`.
pub fn slot_for_control_idc(idc: i32) -> i32 {
    if !(500..500 + K_VISIBLE_SLOTS * 10).contains(&idc) {
        return -1;
    }
    (idc - 500) / 10
}

/// Mirrors `OptionsScrollList::CanRowReceiveFocus`.
pub fn can_row_receive_focus(kind: RowKind) -> bool {
    kind != RowKind::Header
}

/// Mirrors `OptionsScrollList::CanRowAdjustValue`.
pub fn can_row_adjust_value(kind: RowKind, disabled: bool) -> bool {
    if disabled {
        return false;
    }
    matches!(kind, RowKind::Stepper | RowKind::Boolean | RowKind::Slider)
}

/// Mirrors `OptionsScrollList::CanRowInvokeAction`.
pub fn can_row_invoke_action(kind: RowKind, disabled: bool) -> bool {
    kind == RowKind::Action && !disabled
}

/// Mirrors `OptionsScrollList::CanRowOpenBinding`.
pub fn can_row_open_binding(kind: RowKind, disabled: bool) -> bool {
    kind == RowKind::Binding && !disabled
}

/// Slice up to the first NUL byte (`0x00`), matching C string semantics.
#[inline]
fn c_bytes(s: &[u8]) -> &[u8] {
    match s.iter().position(|&b| b == 0) {
        Some(pos) => &s[..pos],
        None => s,
    }
}

/// Mirrors `OptionsScrollList::Utf8Length` / `CountUtf8Codepoints`.
pub fn utf8_length(s: &[u8]) -> i32 {
    let s = c_bytes(s);
    let mut count = 0_i32;
    let mut pos = 0_usize;
    while pos < s.len() {
        let step = utf8_codepoint_bytes(&s[pos..]);
        if step == 0 {
            break;
        }
        pos += step;
        count = count.wrapping_add(1);
    }
    count
}

/// Mirrors `Utf8AdvanceCodepoints` returning a byte offset into `s`.
fn utf8_advance_codepoints(s: &[u8], mut count: i32) -> usize {
    let s = c_bytes(s);
    let mut pos = 0_usize;
    while count > 0 && pos < s.len() {
        let step = utf8_codepoint_bytes(&s[pos..]);
        if step == 0 {
            break;
        }
        pos += step;
        count -= 1;
    }
    pos
}

/// Mirrors `OptionsScrollList::MarqueeOffset`.
pub fn marquee_offset(elapsed_ms: u32, val_len: i32, _inner_chars: i32) -> i32 {
    if val_len <= 0 {
        return 0;
    }
    let wrap_len = val_len.wrapping_add(K_MARQUEE_SEP_LEN);
    let scroll_ms = (wrap_len as u32).wrapping_mul(K_SCROLL_PERIOD_MS);
    let cycle_ms = K_PAUSE_MS.wrapping_add(scroll_ms);
    if cycle_ms == 0 {
        return 0;
    }
    let t = elapsed_ms % cycle_ms;
    if t < K_PAUSE_MS {
        0
    } else {
        ((t - K_PAUSE_MS) / K_SCROLL_PERIOD_MS) as i32
    }
}

/// Mirrors `OptionsScrollList::FormatTruncated`.
///
/// Writes a NUL-terminated UTF-8 string into `out` and returns the number of
/// non-NUL bytes written.
pub fn format_truncated(val: &[u8], inner_chars: i32, out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let val = c_bytes(val);
    let max_bytes = out.len() - 1;
    if utf8_length(val) <= inner_chars {
        let nbytes = val.len().min(max_bytes);
        out[..nbytes].copy_from_slice(&val[..nbytes]);
        out[nbytes] = 0;
        return nbytes;
    }
    let end = utf8_advance_codepoints(val, inner_chars);
    let nbytes = end.min(max_bytes);
    out[..nbytes].copy_from_slice(&val[..nbytes]);
    out[nbytes] = 0;
    nbytes
}

/// Mirrors `OptionsScrollList::FormatMarquee`.
///
/// Writes a NUL-terminated UTF-8 string into `out` and returns the number of
/// non-NUL bytes written.
pub fn format_marquee(val: &[u8], mut offset: i32, inner_chars: i32, out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let val = c_bytes(val);
    let val_cp_count = utf8_length(val);
    let mut wrap_len = val_cp_count.wrapping_add(K_MARQUEE_SEP_LEN);
    if wrap_len <= 0 {
        wrap_len = 1;
    }
    offset = ((offset % wrap_len) + wrap_len) % wrap_len;

    let oend = out.len() - 1;
    let mut o = 0_usize;

    let mut i = 0_i32;
    while i < inner_chars && o < oend {
        let src_cp = offset.wrapping_add(i) % wrap_len;
        if src_cp < val_cp_count {
            let src_off = utf8_advance_codepoints(val, src_cp);
            let cp_len = utf8_codepoint_bytes(&val[src_off..]);
            if o + cp_len > oend {
                break;
            }
            out[o..o + cp_len].copy_from_slice(&val[src_off..src_off + cp_len]);
            o += cp_len;
        } else {
            out[o] = b' ';
            o += 1;
        }
        i += 1;
    }
    out[o] = 0;
    o
}

/// Mirrors `OptionsScrollList::FormatCell`.
pub fn format_cell(
    val: &[u8],
    inner_chars: i32,
    marquee: bool,
    elapsed_ms: u32,
    out: &mut [u8],
) -> usize {
    let cp_len = utf8_length(val);
    if marquee && cp_len > inner_chars {
        let offset = marquee_offset(elapsed_ms, cp_len, inner_chars);
        format_marquee(val, offset, inner_chars, out)
    } else {
        format_truncated(val, inner_chars, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_and_row_permissions() {
        assert_eq!(slot_for_control_idc(499), -1);
        assert_eq!(slot_for_control_idc(500), 0);
        assert_eq!(slot_for_control_idc(509), 0);
        assert_eq!(slot_for_control_idc(589), 8);
        assert_eq!(slot_for_control_idc(590), -1);

        assert!(!can_row_receive_focus(RowKind::Header));
        assert!(can_row_receive_focus(RowKind::Action));
        assert!(can_row_receive_focus(RowKind::Stepper));

        assert!(can_row_adjust_value(RowKind::Stepper, false));
        assert!(can_row_adjust_value(RowKind::Boolean, false));
        assert!(can_row_adjust_value(RowKind::Slider, false));
        assert!(!can_row_adjust_value(RowKind::Slider, true));
        assert!(!can_row_adjust_value(RowKind::Meter, false));

        assert!(can_row_invoke_action(RowKind::Action, false));
        assert!(!can_row_invoke_action(RowKind::Action, true));
        assert!(!can_row_invoke_action(RowKind::Binding, false));

        assert!(can_row_open_binding(RowKind::Binding, false));
        assert!(!can_row_open_binding(RowKind::Binding, true));
        assert!(!can_row_open_binding(RowKind::Action, false));
    }

    #[test]
    fn utf8_and_marquee_offset_edge_cases() {
        assert_eq!(utf8_length(b""), 0);
        assert_eq!(utf8_length("Полный экран".as_bytes()), 12);
        assert_eq!(marquee_offset(0, 0, 5), 0);
        assert_eq!(marquee_offset(5000, -3, 5), 0);
        assert_eq!(marquee_offset(999, 10, 5), 0);
        assert_eq!(marquee_offset(1000, 10, 5), 0);
        assert_eq!(marquee_offset(1100, 10, 5), 1);
        // cycle = 1000 + (10 + 1) * 100 = 2100
        assert_eq!(marquee_offset(2100, 10, 5), 0);
        assert_eq!(marquee_offset(u32::MAX, 5, 3), marquee_offset(u32::MAX % 1600, 5, 3));
    }

    #[test]
    fn format_truncated_and_marquee_preserve_utf8() {
        let mut buf = [0u8; 64];
        let src = "Полный экран".as_bytes();
        let n = format_truncated(src, 6, &mut buf);
        assert_eq!(&buf[..n], "Полный".as_bytes());
        assert_eq!(buf[n], 0);

        // Tight output buffer still NUL-terminates.
        let mut tiny = [0xffu8; 5];
        let n_tiny = format_truncated(src, 6, &mut tiny);
        assert_eq!(n_tiny, 4);
        assert_eq!(tiny[4], 0);

        // Empty output buffer returns 0 safely.
        assert_eq!(format_truncated(src, 6, &mut []), 0);
        assert_eq!(format_marquee(src, 0, 6, &mut []), 0);

        // Marquee wraps with single space separator and negative offsets.
        let m = format_marquee("АБВ".as_bytes(), -1, 4, &mut buf);
        assert_eq!(&buf[..m], " АБВ".as_bytes());
        assert_eq!(buf[m], 0);

        // FormatCell chooses marquee vs truncate.
        let c1 = format_cell("АБВГ".as_bytes(), 3, true, 1100, &mut buf);
        assert_eq!(&buf[..c1], "БВГ".as_bytes());
        let c2 = format_cell("АБВГ".as_bytes(), 3, false, 1100, &mut buf);
        assert_eq!(&buf[..c2], "АБВ".as_bytes());
    }
}
