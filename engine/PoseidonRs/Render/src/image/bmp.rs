use poseidon_core::text;

/// `BMPWriter::WriteBMP`: a file with 24 bits per pixel. `rgb` holds the lowest row first and is
/// at least as long as the size says.
pub fn write_bmp(width: usize, height: usize, rgb: &[u8]) -> Vec<u8> {
    const HEADERS: usize = 14 + 40;

    let row_size = (width * 3).next_multiple_of(4);
    let data_size = row_size * height;
    let mut file = b"BM".to_vec();
    let mut numbers = |numbers: &[usize]| {
        file.extend(numbers.iter().flat_map(|&number| (number as u32).to_le_bytes()));
    };
    // The file: size, reserved and start of the pixels.
    numbers(&[HEADERS + data_size, 0, HEADERS]);
    // The picture: 1 plane and 24 bits, not compressed.
    numbers(&[40, width, height, 24 << 16 | 1, 0, data_size, 0, 0, 0, 0]);
    for y in 0..height {
        let row = &rgb[y * width * 3..][..width * 3];
        file.extend(row.chunks_exact(3).flat_map(|pixel| [pixel[2], pixel[1], pixel[0]]));
        file.resize(file.len() + row_size - width * 3, 0);
    }
    file
}

/// The rows of a picture in the opposite order.
pub fn bottom_up(width: usize, rgb: &[u8]) -> Vec<u8> {
    rgb.chunks_exact((width * 3).max(1)).rev().flatten().copied().collect()
}

/// Which files `ScreenshotWriter::WriteRGB` writes. The numbers are those of the C interface.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenshotFiles {
    /// The path with `.png` and the path with `.bmp` behind it.
    Both,
    /// Only the path itself.
    Png,
    Bmp,
}

/// By the extension.
pub fn screenshot_files(path: &[u8]) -> ScreenshotFiles {
    let dot = path.iter().rposition(|&byte| byte == b'.');
    let extension = dot.map(|dot| &path[dot..]);
    let extension = extension.filter(|name| !name.contains(&b'/') && !name.contains(&b'\\'));
    match extension {
        Some(name) if text::eq_ignore_case(name, b".png") => ScreenshotFiles::Png,
        Some(name) if text::eq_ignore_case(name, b".bmp") => ScreenshotFiles::Bmp,
        _ => ScreenshotFiles::Both,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_padded() {
        let file = write_bmp(1, 2, &[1, 2, 3, 4, 5, 6]);
        assert_eq!(&file[..14], b"BM\x3e\0\0\0\0\0\0\0\x36\0\0\0");
        assert_eq!(&file[14..30], b"\x28\0\0\0\x01\0\0\0\x02\0\0\0\x01\0\x18\0");
        assert_eq!(&file[54..], [3, 2, 1, 0, 6, 5, 4, 0]);
    }

    #[test]
    fn screenshots() {
        assert_eq!(screenshot_files(b"a.PNG"), ScreenshotFiles::Png);
        assert_eq!(screenshot_files(b"x\\a.bmp"), ScreenshotFiles::Bmp);
        for path in [&b"a.png/b"[..], b"a.png\\b", b"a.jpg", b"a", b""] {
            assert_eq!(screenshot_files(path), ScreenshotFiles::Both);
        }
        assert_eq!(bottom_up(1, &[1, 2, 3, 4, 5, 6]), [4, 5, 6, 1, 2, 3]);
    }
}
