//! Comma-separated text as used by string tables:
//! `engine/Poseidon/Asset/Formats/Common/CsvReader.cpp`.
//!
//! Lines end with CR, LF or CRLF. Leading blanks of a cell are dropped, trailing ones are not.
//! A cell that starts with a quote may contain commas and line ends, and `""` for a quote;
//! anything between its closing quote and the next comma is ignored.

use poseidon_core::InStream;

const LINE_END: [u8; 2] = *b"\r\n";

fn ends_cell(byte: u8) -> bool {
    byte == b',' || LINE_END.contains(&byte)
}

/// `isspace`, whose CR and LF the caller has already handled.
const fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | 0x0b | 0x0c)
}

/// Read up to the next comma or line end, which stays in the stream.
pub fn read_cell(stream: &mut InStream<'_>) -> Vec<u8> {
    let mut next = stream.get();
    while next.is_some_and(is_blank) {
        next = stream.get();
    }
    let mut cell = Vec::new();
    if next == Some(b'"') {
        while let Some(byte) = stream.get() {
            if byte == b'"' && stream.get() != Some(b'"') {
                stream.unget(); // does nothing at the end of the stream
                break;
            }
            cell.push(byte);
        }
        return cell;
    }
    while let Some(byte) = next {
        if ends_cell(byte) {
            stream.unget();
            break;
        }
        cell.push(byte);
        next = stream.get();
    }
    cell
}

/// Read a line including its end. `None` at the end of the stream; an empty line is one empty
/// cell.
pub fn read_row(stream: &mut InStream<'_>) -> Option<Vec<Vec<u8>>> {
    if stream.eof() {
        return None;
    }
    stream.get()?;
    stream.unget();
    let mut row = vec![read_cell(stream)];
    loop {
        match stream.get() {
            Some(b',') => row.push(read_cell(stream)),
            Some(b'\r') => {
                if stream.get() != Some(b'\n') {
                    stream.unget();
                }
                return Some(row);
            }
            Some(b'\n') | None => return Some(row),
            Some(_) => {}
        }
    }
}

pub fn read_all(stream: &mut InStream<'_>) -> Vec<Vec<Vec<u8>>> {
    std::iter::from_fn(|| read_row(stream)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str) -> Vec<Vec<String>> {
        let rows = read_all(&mut InStream::new(text.as_bytes()));
        let string = |cell| String::from_utf8(cell).unwrap();
        rows.into_iter().map(|row| row.into_iter().map(string).collect()).collect()
    }

    #[test]
    fn plain_rows() {
        assert_eq!(rows("1,2,3\n4,5,6\n"), [["1", "2", "3"], ["4", "5", "6"]]);
        assert_eq!(rows("name,value\r\nfoo,42"), [["name", "value"], ["foo", "42"]]);
        assert!(rows("").is_empty());
    }

    #[test]
    fn line_ends_and_empty_cells() {
        assert_eq!(rows("a\rb\r\n\nc\r"), [["a"], ["b"], [""], ["c"]]);
        assert_eq!(rows(",a,"), [["", "a", ""]]);
        assert_eq!(rows(" \t a b , c"), [["a b ", "c"]]);
    }

    #[test]
    fn quotes() {
        assert_eq!(rows("\"a,\r\nb\",c\n"), [["a,\r\nb", "c"]]);
        assert_eq!(rows("  \"say \"\"x\"\"\" ignored,d"), [["say \"x\"", "d"]]);
        assert_eq!(rows("a\"b\",\"open, to the end\n"), [["a\"b\"", "open, to the end\n"]]);
    }
}
