use poseidon_core::{InStream, SeekDir};
use poseidon_formats::paa::{is_paa_name, Format};

use super::TextureFormat;

/// What a file says about its texture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// By the name. Decides how the levels are packed.
    pub is_paa: bool,
    pub format: TextureFormat,
    /// ARGB8888. 0 if the file does not say.
    pub average: u32,
    pub is_alpha: bool,
    pub is_transparent: bool,
    /// RGB, with the average colour in place of the transparent one.
    pub colors: Vec<u32>,
    pub transparent: Option<usize>,
    /// How many levels can be used. The first one with a side of 4 pixels or less ends them and
    /// does not count, so a file whose largest level is that small has none.
    pub level_count: usize,
}

/// The size and place of a level: a part of `PacLevelMem`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Level {
    pub width: i16,
    pub height: i16,
    /// Where in the file it starts, or -1.
    pub start: i32,
}

const MAX_OFFSETS: usize = 16;
const LZW_MARKER: (u16, u16) = (1234, 8765);

/// `TextureSourcePac::Init` for the file `name` with the content `data`. Also returns how many of
/// the levels it looked at, which C++ gives the format of the file. `None` is a damaged file.
///
/// A level that has a size already keeps it, and only its place is set: to what the file says, or
/// to -1 if it says nothing. That happens when a texture is loaded again.
pub fn read_header(name: &[u8], data: &[u8], levels: &mut [Level]) -> (Option<Header>, usize) {
    if data.is_empty() {
        return (None, 0);
    }
    let input = &mut InStream::new(data);
    let is_paa = is_paa_name(name);
    let format = Format::from_magic(get_u16(input)).unwrap_or_else(|| {
        input.seek(-2, SeekDir::Cur);
        if is_paa {
            Format::Argb4444
        } else {
            Format::P8
        }
    });
    let Some((mut header, offsets)) = read_palette(input) else { return (None, 0) };
    header.is_paa = is_paa;
    header.format = format.into();
    let (is_ok, seen) = read_levels(input, &offsets, levels, &mut header.level_count);
    (is_ok.then_some(header), seen)
}

/// Little-endian value of `N` bytes. A byte past the end reads as `0xff`.
fn get<const N: usize>(input: &mut InStream<'_>) -> u32 {
    (0..N).fold(0, |value, i| value | u32::from(input.get().unwrap_or(0xff)) << (8 * i))
}

fn get_u16(input: &mut InStream<'_>) -> u16 {
    get::<2>(input) as u16
}

/// `PacPalette::Load`. Leaves out the name, the format and the levels of the header.
fn read_palette(input: &mut InStream<'_>) -> Option<(Header, [i32; MAX_OFFSETS])> {
    const TAG: u32 = u32::from_be_bytes(*b"TAGG");
    const AVERAGE: u32 = u32::from_be_bytes(*b"AVGC");
    const FLAGS: u32 = u32::from_be_bytes(*b"FLAG");
    const OFFSETS: u32 = u32::from_be_bytes(*b"OFFS");

    let mut offsets = [-1; MAX_OFFSETS];
    let (mut average, mut is_alpha, mut is_transparent) = (0, false, false);
    let mut tags = 0;
    while get::<4>(input) == TAG {
        // DIVERGENCE: a negative tag size can lead back to an earlier tag, and C++ then never
        // returns. A tag seen twice means that; there are fewer positions than this.
        tags += 1;
        if tags > input.tell() + input.rest() {
            return None;
        }
        let tag = get::<4>(input);
        let size = get::<4>(input) as i32;
        if input.eof() || input.fail() {
            return None;
        }
        match tag {
            // The size of these two is ignored.
            AVERAGE => average = get::<4>(input),
            FLAGS => {
                let flags = get::<4>(input);
                is_alpha |= flags & 1 != 0;
                is_transparent |= flags & 2 != 0;
            }
            OFFSETS => {
                for i in 0..size / 4 {
                    let offset = get::<4>(input) as i32;
                    if let Some(place) = offsets.get_mut(i as usize) {
                        *place = offset;
                    } else if input.eof() {
                        break; // and it stays there
                    }
                }
            }
            _ => input.seek(size, SeekDir::Cur),
        }
    }
    input.seek(-4, SeekDir::Cur);

    let count = get_u16(input);
    if count > 256 {
        return None;
    }
    let mut colors: Vec<_> = (0..count).map(|_| get::<3>(input)).collect();
    if input.eof() || input.fail() {
        return None;
    }
    // Magenta or cyan marks transparency. Only the last such entry counts.
    let transparent = colors.iter().rposition(|&c| c == 0xff_00ff || c == 0x00_ffff);
    if let Some(index) = transparent {
        colors[index] = average & 0xff_ffff;
        is_transparent = true;
    }
    if average >> 24 == 0xff {
        is_transparent = false;
    } else if average > 0 && !is_alpha {
        is_transparent = true;
    }
    let header = Header {
        is_paa: false,
        format: TextureFormat::P8,
        average,
        is_alpha,
        is_transparent,
        colors,
        transparent,
        level_count: 0,
    };
    Some((header, offsets))
}

/// Returns whether the file is not damaged, and how many levels it looked at.
fn read_levels(
    input: &mut InStream<'_>,
    offsets: &[i32; MAX_OFFSETS],
    levels: &mut [Level],
    count: &mut usize,
) -> (bool, usize) {
    const SMALLEST: i16 = 4;

    // DIVERGENCE: C++ reads past the end of its offsets for more levels than that. It has 7.
    for i in 0..levels.len().min(MAX_OFFSETS) {
        *count = i;
        if offsets[0] >= 0 && offsets[i] < 0 {
            return (true, i);
        }
        levels[i].start = offsets[i];
        if i > 0 && offsets[i] >= 0 {
            levels[i].width = levels[0].width >> i;
            levels[i].height = levels[0].height >> i;
        }
        match levels[i].read(input) {
            None => return (false, i + 1),
            Some(is_last) if is_last => return (true, i + 1),
            _ => {}
        }
        if levels[i].width <= SMALLEST || levels[i].height <= SMALLEST {
            return (true, i + 1);
        }
        *count = i + 1;
    }
    (true, *count)
}

impl Level {
    /// `PacLevelMem::Init`: whether this is the end of the list, or `None` for a damaged file.
    fn read(&mut self, input: &mut InStream<'_>) -> Option<bool> {
        if self.width > 0 && self.height > 0 {
            return Some(false);
        }
        let start = input.tell();
        let mut size = (get_u16(input), get_u16(input));
        if size == (0, 0) {
            return Some(true);
        }
        self.start = start as i32;
        if size == LZW_MARKER {
            size = (get_u16(input), get_u16(input));
        }
        let data_size = get::<3>(input);
        if !(2..=4096).contains(&size.0) || !(2..=4096).contains(&size.1) {
            (self.width, self.height) = (0, 0);
            return None;
        }
        (self.width, self.height) = (size.0 as i16, size.1 as i16);
        input.seek(data_size as i32, SeekDir::Cur);
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Level = Level { width: 0, height: 0, start: 0 };

    fn tag(name: &[u8; 4], numbers: &[i32]) -> Vec<u8> {
        let mut tag = b"GGAT".to_vec();
        tag.extend(name.iter().rev());
        tag.extend((numbers.len() as u32 * 4).to_le_bytes());
        tag.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
        tag
    }

    fn level(width: u16, height: u16, size: u8) -> Vec<u8> {
        let mut level = [width.to_le_bytes(), height.to_le_bytes()].concat();
        level.extend([size, 0, 0]);
        level.extend(vec![0; size.into()]);
        level
    }

    #[test]
    fn levels_in_sequence() {
        let sizes = [level(16, 8, 5), level(8, 6, 3), level(4, 3, 1), level(2, 2, 1)];
        let file = [&[0x44, 0x44, 0, 0][..], &sizes.concat()].concat();
        let mut levels = [NONE; 7];
        let (header, seen) = read_header(b"a.paa", &file, &mut levels);
        let header = header.unwrap();
        assert!(header.is_paa && header.format == TextureFormat::Argb4444);
        // The one of 4 by 3 is read but does not count.
        assert_eq!((header.level_count, seen), (2, 3));
        assert_eq!(levels[1], Level { width: 8, height: 6, start: 16 });
        assert_eq!(levels[2], Level { width: 4, height: 3, start: 26 });
        assert_eq!(levels[3], NONE);

        // A second time: the sizes stay, the places are lost.
        let (header, _) = read_header(b"a.paa", &file, &mut levels);
        assert_eq!(header.unwrap().level_count, 2);
        assert_eq!(levels[1], Level { width: 8, height: 6, start: -1 });
    }

    #[test]
    fn levels_by_offset() {
        let start = 2 + 12 + 12 + 2;
        let offsets = tag(b"OFFS", &[start, 90, 5]);
        let file = [&[0x01, 0xff][..], &offsets, &[0, 0], &level(64, 32, 0)].concat();
        let mut levels = [NONE; 7];
        let (header, seen) = read_header(b"a.pac", &file, &mut levels);
        assert_eq!((header.unwrap().level_count, seen), (3, 3));
        assert_eq!(levels[0], Level { width: 64, height: 32, start });
        assert_eq!(levels[2], Level { width: 16, height: 8, start: 5 });
    }

    #[test]
    fn transparency() {
        let header = |average: u32, flags, palette: &[u8]| {
            let tags = [tag(b"AVGC", &[average as i32]), tag(b"FLAG", &[flags])].concat();
            let count = [(palette.len() / 3) as u8, 0];
            let file = [&tags[..], &count, palette, &[0; 4]].concat();
            read_header(b"a.pac", &file, &mut [NONE; 7]).0.unwrap()
        };
        let is_transparent = |average, flags| header(average, flags, &[]).is_transparent;
        assert!(!is_transparent(0, 0) && is_transparent(0, 2));
        assert!(!is_transparent(0xff00_0000, 2) && is_transparent(0x8000_0000, 0));
        assert!(!is_transparent(0x8000_0000, 1));

        let header = header(0x8011_2233, 1, &[1, 2, 3, 255, 0, 255, 255, 255, 0, 9, 9, 9]);
        assert_eq!(header.colors, [0x03_0201, 0xff_00ff, 0x11_2233, 0x09_0909]);
        assert_eq!(header.transparent, Some(2));
        assert!(header.is_alpha && header.is_transparent);
    }

    #[test]
    fn damaged_files() {
        let read = |file: &[u8]| read_header(b"a.paa", file, &mut [NONE; 7]).0;
        assert_eq!(read(b""), None);
        assert_eq!(read(&[0x44]), None);
        assert_eq!(read(&[0x44, 0x44, 1, 1]), None, "a palette of 257 colours");
        assert_eq!(read(&[0x44, 0x44, 2, 0, 1, 1, 1]), None, "half a palette");
        assert_eq!(read(&[&[0x44, 0x44, 0, 0][..], &level(5000, 8, 0)].concat()), None);
        let mut endless = b"GGATTAHW".to_vec();
        endless.extend((-12i32).to_le_bytes());
        assert_eq!(read(&endless), None);
    }
}
