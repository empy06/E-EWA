//! Tokens: `GetNext`, `scanName`, `scanString` and the skipping helpers of `Preproc.cpp`.

use poseidon_core::InStream;

/// `char text[128]`: longer names are split and longer include names are cut.
const TEXT_LEN: usize = 127;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    // Directive names are tokens everywhere, so they are never macros or parameters.
    Include,
    Define,
    IfDef,
    IfNDef,
    Else,
    EndIf,
    Undef,
    /// Any other identifier.
    Name,
    Left,
    Right,
    Comma,
    Hash,
    HashHash,
    Quote,
    Less,
    NewLine,
    /// Backslash and line end.
    LineBreak,
    LineComment,
    BlockComment,
    /// Any other single byte: digits, blanks and so on.
    Other,
    End,
}

const fn starts_name(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn classify(text: &[u8]) -> Token {
    match text {
        b"include" => Token::Include,
        b"define" => Token::Define,
        b"ifdef" => Token::IfDef,
        b"ifndef" => Token::IfNDef,
        b"else" => Token::Else,
        b"endif" => Token::EndIf,
        b"undef" => Token::Undef,
        b"(" => Token::Left,
        b")" => Token::Right,
        b"," => Token::Comma,
        b"#" => Token::Hash,
        b"##" => Token::HashHash,
        b"\"" => Token::Quote,
        b"<" => Token::Less,
        b"\n" => Token::NewLine,
        b"\\\n" => Token::LineBreak,
        b"//" => Token::LineComment,
        b"/*" => Token::BlockComment,
        [first, ..] if starts_name(*first) => Token::Name,
        _ => Token::Other,
    }
}

fn get_skipping_cr(input: &mut InStream<'_>) -> Option<u8> {
    loop {
        let next = input.get();
        if next != Some(b'\r') {
            return next;
        }
    }
}

/// Read one token and its text. At the end of the input the text keeps its old value, and
/// callers do look at it. A NUL byte has an empty text, so it vanishes from the output.
pub fn next_token(input: &mut InStream<'_>, text: &mut Vec<u8>) -> Token {
    let Some(first) = get_skipping_cr(input) else { return Token::End };
    text.clear();
    match first {
        0 => {}
        _ if starts_name(first) => {
            text.push(first);
            while let Some(byte) = input.get() {
                if text.len() == TEXT_LEN || !(starts_name(byte) || byte.is_ascii_digit()) {
                    input.unget();
                    break;
                }
                text.push(byte);
            }
        }
        b'\\' | b'/' => {
            text.push(first);
            // CRs before the second character are lost even if it does not belong to the token.
            match (first, get_skipping_cr(input)) {
                (b'\\', Some(second @ b'\n')) | (b'/', Some(second @ (b'/' | b'*'))) => {
                    text.push(second);
                }
                _ => input.unget(),
            }
        }
        b'#' => {
            text.push(first);
            match input.get() {
                Some(second @ b'#') => text.push(second),
                _ => input.unget(),
            }
        }
        _ => text.push(first),
    }
    classify(text)
}

/// Read up to `end`, a NUL, the end of the input or the length limit; what stopped it stays in
/// the input.
pub fn scan_string(input: &mut InStream<'_>, end: u8) -> Vec<u8> {
    let mut text = Vec::new();
    while let Some(byte) = input.get() {
        if text.len() == TEXT_LEN || byte == end || byte == 0 {
            input.unget();
            break;
        }
        text.push(byte);
    }
    text
}

/// Skip control characters and spaces, but not a line end.
pub fn skip_blanks(input: &mut InStream<'_>) {
    while let Some(byte) = input.get() {
        if byte > b' ' || byte == b'\n' {
            input.unget();
            break;
        }
    }
}

/// Skip to the line end, which stays in the input.
pub fn skip_line_comment(input: &mut InStream<'_>) {
    while let Some(byte) = input.get() {
        if byte == b'\n' {
            input.unget();
            break;
        }
    }
}

/// Skip past the end of the comment, or everything if it is not terminated. Returns the number
/// of line ends in it.
pub fn skip_block_comment(input: &mut InStream<'_>) -> u32 {
    let mut lines = 0;
    let mut last = 0;
    while let Some(byte) = input.get() {
        if last == b'*' && byte == b'/' {
            break;
        }
        lines += u32::from(byte == b'\n');
        last = byte;
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(input: &[u8]) -> Vec<(Token, Vec<u8>)> {
        let mut input = InStream::new(input);
        let mut text = Vec::new();
        let mut all = Vec::new();
        loop {
            match next_token(&mut input, &mut text) {
                Token::End => return all,
                token => all.push((token, text.clone())),
            }
        }
    }

    #[test]
    fn names_are_split_at_127_bytes() {
        let mut long = vec![b'a'; 130];
        long[127] = b'7';
        let got = tokens(&long);
        assert_eq!(got[0], (Token::Name, vec![b'a'; 127]));
        assert_eq!(got[1], (Token::Other, b"7".to_vec()));
        assert_eq!(got[2], (Token::Name, b"aa".to_vec()));
        assert_eq!(tokens(&[b'a'; 127]).len(), 1);
    }

    #[test]
    fn carriage_returns_vanish() {
        let got = tokens(b"a\r\n\\\r\r\nb\\\rc/\r/");
        let kinds: Vec<_> = got.iter().map(|(token, _)| *token).collect();
        use Token::*;
        assert_eq!(kinds, [Name, NewLine, LineBreak, Name, Other, Name, LineComment]);
    }

    #[test]
    fn two_character_tokens() {
        let got = tokens(b"###/*\\");
        let kinds: Vec<_> = got.iter().map(|(token, _)| *token).collect();
        assert_eq!(kinds, [Token::HashHash, Token::Hash, Token::BlockComment, Token::Other]);
    }

    #[test]
    fn block_comments() {
        let mut input = InStream::new(b"/ a\n\n**/x");
        assert_eq!(skip_block_comment(&mut input), 2);
        assert_eq!(input.get(), Some(b'x'));
        assert_eq!(skip_block_comment(&mut InStream::new(b"/\n*")), 1);
    }

    #[test]
    fn strings_stop_at_nul_and_the_length_limit() {
        assert_eq!(scan_string(&mut InStream::new(b"a\nb\"c"), b'"'), b"a\nb");
        assert_eq!(scan_string(&mut InStream::new(b"a\0b\""), b'"'), b"a");
        let mut input = InStream::new(&[b'x'; 200]);
        assert_eq!(scan_string(&mut input, b'>').len(), 127);
        assert_eq!(input.rest(), 73);
    }
}
