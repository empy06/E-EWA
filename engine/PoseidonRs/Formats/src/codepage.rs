//! Legacy code pages to UTF-8: `engine/Poseidon/UI/Locale/Stringtable/CodepageTranscode.cpp`.
//!
//! Text in old string tables, configs and scripts does not say which code page it uses. The
//! language gives the preferred one; [`select`] overrides it when the text looks like another.
//!
//! `CodepageForLanguage` also asks the list of supported languages, so it is
//! [`Languages::codepage`](crate::stringtable::Languages::codepage); only its fallback table is
//! here. The `RString` overloads are left out: they are [`decode`] on the bytes before the first
//! NUL.

use poseidon_core::text::eq_ignore_case;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codepage {
    /// Nothing to convert.
    Utf8,
    /// Western European.
    Cp1252,
    /// Central European.
    Cp1250,
    /// Cyrillic.
    Cp1251,
}

/// Characters of the bytes from 0x80. 0 marks a byte without a character.
type Table = [u16; 128];

#[rustfmt::skip]
const CP1252: Table = [
    0x20ac, 0, 0x201a, 0x0192, 0x201e, 0x2026, 0x2020, 0x2021,
    0x02c6, 0x2030, 0x0160, 0x2039, 0x0152, 0, 0x017d, 0,
    0, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014,
    0x02dc, 0x2122, 0x0161, 0x203a, 0x0153, 0, 0x017e, 0x0178,
    0x00a0, 0x00a1, 0x00a2, 0x00a3, 0x00a4, 0x00a5, 0x00a6, 0x00a7,
    0x00a8, 0x00a9, 0x00aa, 0x00ab, 0x00ac, 0x00ad, 0x00ae, 0x00af,
    0x00b0, 0x00b1, 0x00b2, 0x00b3, 0x00b4, 0x00b5, 0x00b6, 0x00b7,
    0x00b8, 0x00b9, 0x00ba, 0x00bb, 0x00bc, 0x00bd, 0x00be, 0x00bf,
    0x00c0, 0x00c1, 0x00c2, 0x00c3, 0x00c4, 0x00c5, 0x00c6, 0x00c7,
    0x00c8, 0x00c9, 0x00ca, 0x00cb, 0x00cc, 0x00cd, 0x00ce, 0x00cf,
    0x00d0, 0x00d1, 0x00d2, 0x00d3, 0x00d4, 0x00d5, 0x00d6, 0x00d7,
    0x00d8, 0x00d9, 0x00da, 0x00db, 0x00dc, 0x00dd, 0x00de, 0x00df,
    0x00e0, 0x00e1, 0x00e2, 0x00e3, 0x00e4, 0x00e5, 0x00e6, 0x00e7,
    0x00e8, 0x00e9, 0x00ea, 0x00eb, 0x00ec, 0x00ed, 0x00ee, 0x00ef,
    0x00f0, 0x00f1, 0x00f2, 0x00f3, 0x00f4, 0x00f5, 0x00f6, 0x00f7,
    0x00f8, 0x00f9, 0x00fa, 0x00fb, 0x00fc, 0x00fd, 0x00fe, 0x00ff,
];

#[rustfmt::skip]
const CP1250: Table = [
    0x20ac, 0, 0x201a, 0, 0x201e, 0x2026, 0x2020, 0x2021,
    0, 0x2030, 0x0160, 0x2039, 0x015a, 0x0164, 0x017d, 0x0179,
    0, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014,
    0, 0x2122, 0x0161, 0x203a, 0x015b, 0x0165, 0x017e, 0x017a,
    0x00a0, 0x02c7, 0x02d8, 0x0141, 0x00a4, 0x0104, 0x00a6, 0x00a7,
    0x00a8, 0x00a9, 0x015e, 0x00ab, 0x00ac, 0x00ad, 0x00ae, 0x017b,
    0x00b0, 0x00b1, 0x02db, 0x0142, 0x00b4, 0x00b5, 0x00b6, 0x00b7,
    0x00b8, 0x0105, 0x015f, 0x00bb, 0x013d, 0x02dd, 0x013e, 0x017c,
    0x0154, 0x00c1, 0x00c2, 0x0102, 0x00c4, 0x0139, 0x0106, 0x00c7,
    0x010c, 0x00c9, 0x0118, 0x00cb, 0x011a, 0x00cd, 0x00ce, 0x010e,
    0x0110, 0x0143, 0x0147, 0x00d3, 0x00d4, 0x0150, 0x00d6, 0x00d7,
    0x0158, 0x016e, 0x00da, 0x0170, 0x00dc, 0x00dd, 0x0162, 0x00df,
    0x0155, 0x00e1, 0x00e2, 0x0103, 0x00e4, 0x013a, 0x0107, 0x00e7,
    0x010d, 0x00e9, 0x0119, 0x00eb, 0x011b, 0x00ed, 0x00ee, 0x010f,
    0x0111, 0x0144, 0x0148, 0x00f3, 0x00f4, 0x0151, 0x00f6, 0x00f7,
    0x0159, 0x016f, 0x00fa, 0x0171, 0x00fc, 0x00fd, 0x0163, 0x02d9,
];

#[rustfmt::skip]
const CP1251: Table = [
    0x0402, 0x0403, 0x201a, 0x0453, 0x201e, 0x2026, 0x2020, 0x2021,
    0x20ac, 0x2030, 0x0409, 0x2039, 0x040a, 0x040c, 0x040b, 0x040f,
    0x0452, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014,
    0, 0x2122, 0x0459, 0x203a, 0x045a, 0x045c, 0x045b, 0x045f,
    0x00a0, 0x040e, 0x045e, 0x0408, 0x00a4, 0x0490, 0x00a6, 0x00a7,
    0x0401, 0x00a9, 0x0404, 0x00ab, 0x00ac, 0x00ad, 0x00ae, 0x0407,
    0x00b0, 0x00b1, 0x0406, 0x0456, 0x0491, 0x00b5, 0x00b6, 0x00b7,
    0x0451, 0x2116, 0x0454, 0x00bb, 0x0458, 0x0405, 0x0455, 0x0457,
    0x0410, 0x0411, 0x0412, 0x0413, 0x0414, 0x0415, 0x0416, 0x0417,
    0x0418, 0x0419, 0x041a, 0x041b, 0x041c, 0x041d, 0x041e, 0x041f,
    0x0420, 0x0421, 0x0422, 0x0423, 0x0424, 0x0425, 0x0426, 0x0427,
    0x0428, 0x0429, 0x042a, 0x042b, 0x042c, 0x042d, 0x042e, 0x042f,
    0x0430, 0x0431, 0x0432, 0x0433, 0x0434, 0x0435, 0x0436, 0x0437,
    0x0438, 0x0439, 0x043a, 0x043b, 0x043c, 0x043d, 0x043e, 0x043f,
    0x0440, 0x0441, 0x0442, 0x0443, 0x0444, 0x0445, 0x0446, 0x0447,
    0x0448, 0x0449, 0x044a, 0x044b, 0x044c, 0x044d, 0x044e, 0x044f,
];

/// Languages with a code page other than 1252.
const CP1250_LANGUAGES: [&[u8]; 7] =
    [b"Czech", b"Polish", b"Slovak", b"Hungarian", b"Slovenian", b"Croatian", b"Romanian"];
const CP1251_LANGUAGES: [&[u8]; 3] = [b"Russian", b"Ukrainian", b"Bulgarian"];

impl Codepage {
    /// The code page of a language that the game does not list.
    pub fn of_unlisted_language(name: &[u8]) -> Self {
        let is_in = |list: &[&[u8]]| list.iter().any(|item| eq_ignore_case(item, name));
        if is_in(&CP1250_LANGUAGES) {
            Self::Cp1250
        } else if is_in(&CP1251_LANGUAGES) {
            Self::Cp1251
        } else {
            Self::Cp1252
        }
    }

    const fn table(self) -> Option<&'static Table> {
        match self {
            Self::Utf8 => None,
            Self::Cp1252 => Some(&CP1252),
            Self::Cp1250 => Some(&CP1250),
            Self::Cp1251 => Some(&CP1251),
        }
    }
}

fn to_char(byte: u8, table: &Table) -> char {
    match byte.checked_sub(0x80).map(|high| table[usize::from(high)]) {
        None => char::from(byte),
        Some(0) => char::REPLACEMENT_CHARACTER,
        Some(code) => char::from_u32(code.into()).unwrap_or(char::REPLACEMENT_CHARACTER),
    }
}

/// `TranscodeToUtf8`. Bytes that the code page leaves undefined become U+FFFD.
pub fn transcode(input: &[u8], codepage: Codepage) -> Vec<u8> {
    match codepage.table() {
        None => input.to_vec(),
        Some(table) => input.iter().map(|&b| to_char(b, table)).collect::<String>().into_bytes(),
    }
}

/// `IsValidUtf8`, which is laxer than the standard: it accepts overlong three and four byte
/// forms, surrogates and characters above U+10FFFF.
fn is_valid_utf8(mut input: &[u8]) -> bool {
    while let [lead, rest @ ..] = input {
        let extra = match lead {
            0..=0x7f => 0,
            0xc2..=0xdf => 1,
            0xe0..=0xef => 2,
            0xf0..=0xf7 => 3,
            _ => return false,
        };
        if rest.len() < extra || rest[..extra].iter().any(|b| b & 0xc0 != 0x80) {
            return false;
        }
        input = &rest[extra..];
    }
    true
}

/// Whether text accepted by [`is_valid_utf8`] has a character from U+0600 to U+06FF, counting
/// overlong forms as C++ does.
fn has_arabic(input: &[u8]) -> bool {
    input.iter().any(|b| (0xd8..=0xdb).contains(b))
        || input.windows(2).any(|pair| pair[0] == 0xe0 && (0x98..=0x9b).contains(&pair[1]))
}

/// `ContainsCp1252UndefinedByte`. Despite the name, 0x8c, 0x9c and 0x9f are defined there, and
/// the undefined 0x81 and 0x90 are missing.
fn has_cp1252_undefined_byte(input: &[u8]) -> bool {
    input.iter().any(|b| [0x8c, 0x8d, 0x8f, 0x9c, 0x9d, 0x9f].contains(b))
}

/// Letters that count as evidence in [`central_european_evidence`].
const CENTRAL_EUROPEAN: &str = "ĄąĆćČčĎďĚěŁłŇňŘřŚśŠšŤťŹźŻżŽž";
/// The same and Ę, for [`touches_ascii_letter`].
const CENTRAL_EUROPEAN_STRONG: &str = "ĄąĆćČčĎďĘęĚěŁłŇňŘřŚśŠšŤťŹźŻżŽž";
/// What some of them turn into when read as code page 1252. U+FFFD stands for undefined bytes.
const CENTRAL_EUROPEAN_AS_CP1252: &str = "\u{fffd}³¹¼¾ÈÌÏØÞèìïøþ";
/// Not in the other code pages. Ø is missing on purpose: its byte is the common ř in 1250.
const NORDIC_STRONG: &str = "åÅæÆ";
/// Frequent Russian letters read as code page 1252.
const CYRILLIC_AS_CP1252: &str = "ÀÂÅÈÏðèâåò";

/// `CentralEuropeanRawEvidence`
fn central_european_evidence(input: &[u8]) -> usize {
    let mut evidence = 0;
    for (i, &byte) in input.iter().enumerate() {
        let western = to_char(byte, &CP1252);
        // No letter in the first list is at the same place in both code pages with a character
        // of the second, so C++'s check that the two differ is not needed.
        if !CENTRAL_EUROPEAN.contains(to_char(byte, &CP1250))
            || !CENTRAL_EUROPEAN_AS_CP1252.contains(western)
        {
            continue;
        }
        let before = i.checked_sub(1).and_then(|i| input.get(i));
        let is_beside =
            |test: fn(&u8) -> bool| [before, input.get(i + 1)].into_iter().flatten().any(test);
        evidence += if western == char::REPLACEMENT_CHARACTER {
            3
        } else if is_beside(u8::is_ascii_uppercase) {
            2
        } else {
            usize::from(is_beside(u8::is_ascii_alphabetic))
        };
    }
    evidence
}

/// Whether one of `letters` stands next to an ASCII letter, as in a word.
fn touches_ascii_letter(text: &[char], letters: &str) -> bool {
    text.windows(2).any(|pair| {
        let is_pair = |a: char, b: char| letters.contains(a) && b.is_ascii_alphabetic();
        is_pair(pair[0], pair[1]) || is_pair(pair[1], pair[0])
    })
}

fn count_cyrillic(text: &[char]) -> usize {
    text.iter().filter(|c| ('\u{400}'..='\u{4ff}').contains(c)).count()
}

/// `IsCyrillicDominant`: more Cyrillic letters than ASCII ones outside `<tags>`.
fn is_cyrillic_dominant(text: &[char]) -> bool {
    let mut in_tag = false;
    let mut latin = 0;
    for c in text {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ => latin += usize::from(!in_tag && c.is_ascii_alphabetic()),
        }
    }
    let cyrillic = count_cyrillic(text);
    cyrillic >= 2 && cyrillic > latin
}

/// How unlikely it is that `input` is in `candidate`; the lowest score wins.
fn score(input: &[u8], candidate: Codepage, table: &Table, preferred: Codepage) -> i32 {
    let decoded: Vec<char> = input.iter().map(|&b| to_char(b, table)).collect();
    let mut score = if candidate == preferred { 0 } else { 25 };
    if decoded.contains(&char::REPLACEMENT_CHARACTER) {
        score += 1000;
    }
    let cyrillic = count_cyrillic(&decoded);
    if cyrillic > 0 && decoded.iter().filter(|c| c.is_ascii_alphabetic()).count() >= cyrillic {
        // Western text read as 1251 mixes the scripts.
        score += 120;
    }
    match candidate {
        Codepage::Cp1250
            if touches_ascii_letter(&decoded, CENTRAL_EUROPEAN_STRONG)
                && (has_cp1252_undefined_byte(input) || central_european_evidence(input) >= 2) =>
        {
            score -= 180;
        }
        Codepage::Cp1251 if is_cyrillic_dominant(&decoded) => {
            let western: Vec<char> = input.iter().map(|&b| to_char(b, &CP1252)).collect();
            if CYRILLIC_AS_CP1252.chars().filter(|c| western.contains(c)).count() >= 2 {
                score -= 220;
            }
        }
        Codepage::Cp1252 if touches_ascii_letter(&decoded, NORDIC_STRONG) => score -= 180,
        _ => {}
    }
    score
}

/// `SelectLegacyTextCodepage`: the code page [`decode`] uses for `input`.
pub fn select(input: &[u8], preferred: Codepage) -> Codepage {
    if input.is_empty() || preferred == Codepage::Utf8 {
        return Codepage::Utf8;
    }
    if is_valid_utf8(input) {
        // Two Central European letters can look like an Arabic one.
        return if preferred == Codepage::Cp1250 && has_arabic(input) {
            Codepage::Cp1250
        } else {
            Codepage::Utf8
        };
    }
    // On equal scores the first wins.
    [(Codepage::Cp1252, &CP1252), (Codepage::Cp1250, &CP1250), (Codepage::Cp1251, &CP1251)]
        .into_iter()
        .min_by_key(|&(candidate, table)| score(input, candidate, table, preferred))
        .map_or(preferred, |(best, _)| best)
}

/// `DecodeLegacyTextToUtf8`: convert to UTF-8 unless the text already is. The result need not be
/// valid UTF-8 if `preferred` is [`Codepage::Utf8`].
pub fn decode(input: &[u8], preferred: Codepage) -> Vec<u8> {
    transcode(input, select(input, preferred))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Codepage::{Cp1250, Cp1251, Cp1252, Utf8};

    const LEGACY: [Codepage; 3] = [Cp1252, Cp1250, Cp1251];

    #[track_caller]
    fn transcodes(input: &[u8], codepage: Codepage, expected: &str) {
        assert_eq!(String::from_utf8(transcode(input, codepage)).unwrap(), expected);
    }

    #[track_caller]
    fn decodes(input: &[u8], preferred: Codepage, expected: &str) {
        assert_eq!(String::from_utf8(decode(input, preferred)).unwrap(), expected);
    }

    #[test]
    fn unlisted_languages() {
        for (name, codepage) in [
            ("Dutch", Cp1252),
            ("Icelandic", Cp1252),
            ("SLOVAK", Cp1250),
            ("Romanian", Cp1250),
            ("ukrainian", Cp1251),
            ("Klingon", Cp1252),
            ("", Cp1252),
        ] {
            assert_eq!(Codepage::of_unlisted_language(name.as_bytes()), codepage, "{name}");
        }
    }

    #[test]
    fn ascii_and_utf8_are_unchanged() {
        let ascii: Vec<u8> = (0..0x80).collect();
        for codepage in LEGACY {
            assert_eq!(transcode(&ascii, codepage), ascii);
        }
        assert_eq!(transcode(b"caf\xc3\xa9\xff", Utf8), b"caf\xc3\xa9\xff");
    }

    #[test]
    fn western() {
        transcodes(b"\xa9 2026 Fixture Lab", Cp1252, "© 2026 Fixture Lab");
        transcodes(b"na\xefve fen\xeatre \xe0", Cp1252, "naïve fenêtre à");
        transcodes(b"Gr\xfc\xdf K\xf6ln", Cp1252, "Grüß Köln");
        transcodes(b"\xbfQu\xe9? \xa1se\xf1or!", Cp1252, "¿Qué? ¡señor!");
        transcodes(b"100\x80 \x93hello\x94", Cp1252, "100€ “hello”");
    }

    #[test]
    fn central_european() {
        transcodes(b"\xe8ty\xf8i \x9e\x9a", Cp1250, "čtyři žš");
        transcodes(b"Cze\x9c\xe6 \xb3", Cp1250, "Cześć ł");
        transcodes(b"\xe8\xb3", Cp1252, "è³");
    }

    #[test]
    fn cyrillic() {
        transcodes(b"\xc0\xdf\xe0\xff", Cp1251, "АЯая");
        transcodes(b"\xc2\xee\xf1\xea\xf0\xe5\xf1\xe5\xed\xfc\xe5", Cp1251, "Воскресенье");
        transcodes(b"\xaa\xb2\xaf", Cp1251, "ЄІЇ");
    }

    #[test]
    fn undefined_bytes_and_ends_of_the_tables() {
        transcodes(b"\x81\x8d\x8f\x90\x9d", Cp1252, "\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}");
        transcodes(b"\x81\x83\x88\x90\x98", Cp1250, "\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}");
        transcodes(b"\x97\x98\x99", Cp1251, "—\u{fffd}™");
        transcodes(b"\x7f\x80\xff", Cp1252, "\u{7f}€ÿ");
        transcodes(b"\x7f\x80\xff", Cp1250, "\u{7f}€˙");
        transcodes(b"\x7f\x80\xff", Cp1251, "\u{7f}Ђя");
    }

    #[test]
    fn central_european_text_is_found_in_any_language() {
        for preferred in LEGACY {
            decodes(b"\xc8MOD - P\xf8iklad", preferred, "ČMOD - Přiklad");
        }
        assert_eq!(select(b"\xc8MOD", Cp1252), Cp1250);
        assert_eq!(select(b"P\xf8iklad \xe8as", Cp1252), Cp1250);
        decodes(b"Gener\xe1l Novotn\xfd - \xc8SLA", Cp1252, "Generál Novotný - ČSLA");
    }

    #[test]
    fn nordic_and_cyrillic_text_is_found_in_any_language() {
        for preferred in LEGACY {
            decodes(b"Sk\xe4rg\xe5rden", preferred, "Skärgården");
            decodes(b"\xcf\xf0\xe8\xe2\xe5\xf2", preferred, "Привет");
        }
    }

    #[test]
    fn western_text_stays_western() {
        decodes(b"\xbfQu\xe9? citt\xe0 \xe8 pronta", Cp1252, "¿Qué? città è pronta");
        decodes(b"V\xe4rmd\xf6landet", Cp1252, "Värmdölandet");
        decodes(b"Warnem\xfcnde", Cp1250, "Warnemünde");
    }

    #[test]
    fn utf8_is_not_converted_again() {
        for preferred in LEGACY {
            decodes("ČMOD - Příklad".as_bytes(), preferred, "ČMOD - Příklad");
        }
        // "ŮŽ" in 1250 is also a valid Arabic letter.
        decodes(b"NEM\xd9\x8eU", Cp1250, "NEMŮŽU");
        assert_eq!(select(b"NEM\xd9\x8eU", Cp1252), Utf8);
    }

    #[test]
    fn lax_utf8_validation() {
        for valid in [
            &b"\xc2\x80"[..],
            b"\xe0\x80\x80",
            b"\xed\xa0\x80",
            b"\xf0\x80\x80\x80",
            b"\xf7\xbf\xbf\xbf",
        ] {
            assert_eq!(select(valid, Cp1252), Utf8, "{valid:x?}");
        }
        for invalid in [&b"\xc1\x80"[..], b"\x80", b"\xe0\x80", b"\xc2", b"\xf8\x80\x80\x80\x80"] {
            assert_ne!(select(invalid, Cp1252), Utf8, "{invalid:x?}");
        }
        assert_eq!(select(b"\xe0\x98\x80", Cp1250), Cp1250, "overlong U+0600");
    }
}
