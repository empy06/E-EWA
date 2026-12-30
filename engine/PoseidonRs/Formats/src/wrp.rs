//! Terrain worlds (`.wrp`): `WrpReader` in `engine/Poseidon/World/Terrain/WrpReader.cpp`, the
//! object records of `World/Terrain/LandFile.hpp` and the vector and matrix transfers of
//! `IO/Serialization/SerializeBinExt.cpp`.
//!
//! Two families exist: `RVW` (editor output, heights as scaled shorts, versions 2 to 4) and
//! `OPRW` (the engine's own serialized landscape, versions 2 and 3).
//!
//! Left out: opening a file by name, which is the caller's job, and writing worlds, which is
//! part of `Landscape` (`LandSave.cpp`) rather than of the reader.

use std::sync::Arc;

use poseidon_core::{text, BinLoader, InStream, SeekDir};

const MAX_GRID: i32 = 2048;
const HEIGHT_SCALE: f32 = 0.045;
const RVW_TEXTURES: usize = 512;
const RVW_TEXTURE_NAME: usize = 32;
/// `OPRW` version 2 does not store its size.
const OPRW2_GRID: i32 = 256;
const MAX_TEXTURES: i32 = 65536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Rvw2,
    Rvw3,
    Rvw4,
    Oprw2,
    Oprw3,
}

impl Format {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Rvw2 => "RVW v2",
            Self::Rvw3 => "RVW v3",
            Self::Rvw4 => "RVW v4",
            Self::Oprw2 => "OPRW v2",
            Self::Oprw3 => "OPRW v3",
        }
    }
}

/// Also says how far reading got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrpError {
    Header,
    UnknownFormat,
    GridDimensions,
    Heightmap,
    OprwVersion,
    UnsupportedOprwVersion,
    OprwGridDimensions,
    Geography,
    SoundMap,
    Mountains,
    TextureIndices,
    Random,
    OprwHeightmap,
    TextureCount,
}

impl std::fmt::Display for WrpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Header => "Failed to read header",
            Self::UnknownFormat => "Unknown file format",
            Self::GridDimensions => "Bad grid dimensions",
            Self::Heightmap => "Failed to read heightmap",
            Self::OprwVersion => "Failed to read OPRW version",
            Self::UnsupportedOprwVersion => "Unsupported OPRW version",
            Self::OprwGridDimensions => "OPRW grid dimensions out of range",
            Self::Geography => "Failed to decompress geography",
            Self::SoundMap => "Failed to decompress sound map",
            Self::Mountains => "Failed to read mountains",
            Self::TextureIndices => "Failed to decompress tex data",
            Self::Random => "Failed to decompress random data",
            Self::OprwHeightmap => "Failed to decompress heightmap data",
            Self::TextureCount => "OPRW texture count out of range",
        })
    }
}

impl std::error::Error for WrpError {}

/// Three basis vectors (aside, up, direction), then the position.
pub type Transform = [[f32; 3]; 4];

const IDENTITY: Transform = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]];

#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    /// Stored in the file, except in `RVW` 2 and 3, where it is the index in the object list.
    pub id: i32,
    /// Model path, shared between `OPRW` objects. Empty if one refers to a name that does not
    /// exist.
    pub name: Arc<[u8]>,
    pub position: [f32; 3],
    /// Only `RVW` 2 stores one; otherwise 0.
    pub heading: f32,
    /// `None` in `RVW` 2.
    pub transform: Option<Transform>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct World {
    pub format: Format,
    /// Grid size, 1 to 2048 each way.
    pub grid_x: i32,
    pub grid_z: i32,
    /// Terrain size as stored. Not checked, so it can be anything in `OPRW` 3.
    pub terrain_x: i32,
    pub terrain_z: i32,
    /// `grid_x * grid_z` heights, row by row.
    pub heights: Vec<f32>,
    pub min_height: f32,
    pub max_height: f32,
    pub textures: Vec<Vec<u8>>,
    pub objects: Vec<Object>,
    /// Raw per-cell data, `OPRW` only: a `GeographyInfo` of 4 bytes.
    pub geography: Vec<u8>,
    /// 1 byte per cell, `OPRW` only.
    pub sound_map: Vec<u8>,
    /// A little-endian `i16` per cell, `OPRW` only.
    pub texture_indices: Vec<u8>,
    /// A `RandomInfo` of 4 bytes per cell, `OPRW` only.
    pub random: Vec<u8>,
    /// Peak positions, `OPRW` only.
    pub mountains: Vec<[f32; 3]>,
    /// Model paths that `OPRW` objects refer to by index.
    pub object_names: Vec<Arc<[u8]>>,
}

impl World {
    /// Read a world of any supported version, leaving `stream` where C++ would.
    ///
    /// Files cut short after the heights still load, with fewer textures and objects.
    pub fn read(stream: &mut InStream<'_>) -> Result<Self, WrpError> {
        let magic: [u8; 4] = stream.take_array().ok_or(WrpError::Header)?;
        if stream.fail() {
            return Err(WrpError::Header);
        }
        match &magic {
            b"2WVR" => read_rvw(stream, Format::Rvw2),
            b"3WVR" => read_rvw(stream, Format::Rvw3),
            b"4WVR" => read_rvw(stream, Format::Rvw4),
            b"OPRW" => {
                let mut loader = BinLoader::new(stream.clone());
                let world = read_oprw(&mut loader);
                *stream = loader.stream;
                world
            }
            _ => Err(WrpError::UnknownFormat),
        }
    }

    fn new(format: Format, [grid_x, grid_z, terrain_x, terrain_z]: [i32; 4]) -> Self {
        Self {
            format,
            grid_x,
            grid_z,
            terrain_x,
            terrain_z,
            heights: Vec::new(),
            min_height: 0.0,
            max_height: 0.0,
            textures: Vec::new(),
            objects: Vec::new(),
            geography: Vec::new(),
            sound_map: Vec::new(),
            texture_indices: Vec::new(),
            random: Vec::new(),
            mountains: Vec::new(),
            object_names: Vec::new(),
        }
    }

    /// Height of a grid cell, or `None` outside the grid.
    pub fn height(&self, x: usize, z: usize) -> Option<f32> {
        let width = self.grid_x as usize;
        (x < width).then(|| self.heights.get(z * width + x).copied()).flatten()
    }

    /// NaN heights are skipped. If nothing else is left, the range stays inverted.
    fn set_heights(&mut self, heights: Vec<f32>) {
        self.min_height = f32::MAX;
        self.max_height = -f32::MAX;
        for &height in &heights {
            if height < self.min_height {
                self.min_height = height;
            }
            if height > self.max_height {
                self.max_height = height;
            }
        }
        self.heights = heights;
    }
}

fn read_rvw(f: &mut InStream<'_>, format: Format) -> Result<World, WrpError> {
    let [x, z] = [(); 2].map(|()| f.take_array().map_or(0, i32::from_le_bytes));
    if f.fail() || !(1..=MAX_GRID).contains(&x) || !(1..=MAX_GRID).contains(&z) {
        return Err(WrpError::GridDimensions);
    }
    let mut world = World::new(format, [x, z, x, z]);
    let cells = x * z;
    let raw = f.take(cells as usize * 2).ok_or(WrpError::Heightmap)?;
    let height = |c: &[u8]| f32::from(i16::from_le_bytes([c[0], c[1]])) * HEIGHT_SCALE;
    world.set_heights(raw.chunks_exact(2).map(height).collect());

    // Texture indices are skipped. If the file ends inside them the cursor stays put, so they
    // are read as names below, and the failed stream then yields no objects.
    f.seek(cells * 2, SeekDir::Cur);
    for _ in 0..RVW_TEXTURES {
        let name = f.take(RVW_TEXTURE_NAME).map_or(&[][..], text::until_nul);
        if !name.is_empty() {
            world.textures.push(name.to_vec());
        }
    }
    while let Some(object) = read_rvw_object(f, format, world.objects.len()) {
        world.objects.push(object);
    }
    Ok(world)
}

/// Below the compression threshold a short read is not an error. DIVERGENCE: C++ then returns
/// uninitialised memory for that array; here it is zero (see `BinLoader::binary`).
fn block(f: &mut BinLoader<'_>, size: usize, error: WrpError) -> Result<Vec<u8>, WrpError> {
    let data = f.binary(size);
    f.error().map_or(Ok(data), |_| Err(error))
}

/// `None` at the end of the stream or at an object without a name.
fn read_rvw_object(f: &mut InStream<'_>, format: Format, index: usize) -> Option<Object> {
    let record = f.take(if format == Format::Rvw2 { 64 } else { 128 })?;
    if f.fail() {
        return None;
    }
    let int = |at: usize| i32::from_le_bytes(std::array::from_fn(|i| record[at + i]));
    let vector =
        |at: usize| -> [f32; 3] { std::array::from_fn(|i| f32::from_bits(int(at + i * 4) as u32)) };
    // The last byte of the name field is always taken as the terminator.
    let name = |at: usize| text::truncate_to_buf(&record[at..], record.len() - at).into();
    let object = if format == Format::Rvw2 {
        Object {
            id: index as i32,
            name: name(16),
            position: vector(0),
            heading: f32::from_bits(int(12) as u32),
            transform: None,
        }
    } else {
        let (id, name) =
            if format == Format::Rvw3 { (index as i32, name(48)) } else { (int(48), name(52)) };
        let transform = [0, 12, 24, 36].map(vector);
        Object { id, name, position: transform[3], heading: 0.0, transform: Some(transform) }
    };
    (!object.name.is_empty()).then_some(object)
}

fn read_oprw(f: &mut BinLoader<'_>) -> Result<World, WrpError> {
    let version = f.int();
    if f.stream.fail() {
        return Err(WrpError::OprwVersion);
    }
    let mut world = match version {
        2 => World::new(Format::Oprw2, [OPRW2_GRID; 4]),
        3 => World::new(Format::Oprw3, [(); 4].map(|()| f.int())),
        _ => return Err(WrpError::UnsupportedOprwVersion),
    };
    let grid = 1..=MAX_GRID;
    if !grid.contains(&world.grid_x) || !grid.contains(&world.grid_z) {
        return Err(WrpError::OprwGridDimensions);
    }
    let cells = (world.grid_x * world.grid_z) as usize;

    world.geography = block(f, cells * 4, WrpError::Geography)?;
    world.sound_map = block(f, cells, WrpError::SoundMap)?;
    let mountains = f.count().ok_or(WrpError::Mountains)?;
    // DIVERGENCE: a mountain cut off by the end of the file is uninitialised in C++, zero here.
    world.mountains = (0..mountains).map(|_| f.value().unwrap_or_default()).collect();
    world.texture_indices = block(f, cells * 2, WrpError::TextureIndices)?;
    world.random = block(f, cells * 4, WrpError::Random)?;
    let heights = block(f, cells * 4, WrpError::OprwHeightmap)?;
    let height = |c: &[u8]| f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
    world.set_heights(heights.chunks_exact(4).map(height).collect());

    let textures = f.int();
    if !(0..=MAX_TEXTURES).contains(&textures) {
        return Err(WrpError::TextureCount);
    }
    // Past the end of the file this adds empty names up to the stored count, as in C++, whose
    // "Truncated texture list" check can never be true.
    for _ in 0..textures {
        world.textures.push(f.string());
        let _enable_uv: Option<bool> = f.value();
    }
    // A bad count is not an error here: it means no names.
    let names = f.count().unwrap_or(0);
    world.object_names = (0..names).map(|_| f.string().into()).collect();

    let no_name: Arc<[u8]> = Arc::from(&[][..]);
    // The list ends with a negative id or with the file.
    while f.stream.rest() >= 4 {
        let id = f.int();
        if id < 0 {
            break;
        }
        // A record cut off by the end of the file still counts, with these defaults.
        let name = usize::try_from(f.int()).ok().and_then(|i| world.object_names.get(i));
        let name = Arc::clone(name.unwrap_or(&no_name));
        let transform: Transform = f.value().unwrap_or(IDENTITY);
        world.objects.push(Object {
            id,
            name,
            position: transform[3],
            heading: 0.0,
            transform: Some(transform),
        });
    }
    Ok(world)
}

#[cfg(test)]
mod tests {
    use super::*;
    use poseidon_core::{save_binary, OutStream};

    fn read(data: &[u8]) -> Result<World, WrpError> {
        World::read(&mut InStream::new(data))
    }

    fn padded(text: &[u8], size: usize) -> Vec<u8> {
        let mut field = text.to_vec();
        field.resize(size, 0);
        field
    }

    fn matrix(x: f32) -> Vec<u8> {
        let mut transform = IDENTITY;
        transform[3] = [x, 0.0, 200.0];
        transform.iter().flatten().flat_map(|v| v.to_le_bytes()).collect()
    }

    /// 4 by 2 cells, one texture, no objects.
    fn rvw(magic: &[u8; 4]) -> Vec<u8> {
        let mut data = magic.to_vec();
        for size in [4i32, 2] {
            data.extend(size.to_le_bytes());
        }
        data.extend((-3i16..5).flat_map(|h| (h * 100).to_le_bytes()));
        data.extend([0; 16]);
        data.extend(padded(b"landtext\\mo.pac", 32));
        data.extend(vec![0; 511 * 32]);
        data
    }

    #[test]
    fn fixture_keeps_sparse_object_ids() {
        let path =
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/fixtures/wrp/test_world.wrp");
        let world = read(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!((world.format, world.grid_x, world.grid_z), (Format::Rvw4, 4, 4));
        assert_eq!((world.heights.len(), world.textures.len()), (16, 1));
        let objects: Vec<_> =
            world.objects.iter().map(|o| (o.id, text::display(&o.name))).collect();
        assert_eq!(
            objects,
            [
                (17, r"data3d\dummy17.p3d".into()),
                (2, r"data3d\dummy2.p3d".into()),
                (9, r"data3d\dummy9.p3d".into())
            ]
        );
        assert_eq!(world.height(3, 3), Some(15.0 * 0.045));
        assert_eq!((world.height(4, 0), world.height(0, 4)), (None, None));
    }

    #[test]
    fn bad_headers() {
        assert_eq!(read(b""), Err(WrpError::Header));
        assert_eq!(read(&0xdead_beef_u32.to_le_bytes()), Err(WrpError::UnknownFormat));
        assert_eq!(read(b"4WVR\x04\0\0\0"), Err(WrpError::GridDimensions));
        assert_eq!(read(b"OPRW\x04\0\0\0"), Err(WrpError::UnsupportedOprwVersion));
        assert_eq!(read(b"OPRW\x03\0\0\0\x01\0\0\0"), Err(WrpError::OprwGridDimensions));
    }

    #[test]
    fn stream_can_be_read_again_after_reaching_the_end() {
        let mut data = rvw(b"4WVR");
        for id in 0..2i32 {
            data.extend(matrix(100.0 + id as f32));
            data.extend(id.to_le_bytes());
            data.extend(padded(format!("data3d\\dummy{id}.p3d").as_bytes(), 76));
        }
        let mut stream = InStream::new(&data);
        let first = World::read(&mut stream).unwrap();
        assert_eq!(first.objects.len(), 2);
        assert!(stream.fail() && stream.eof());
        stream.seek(0, SeekDir::Beg);
        assert_eq!(World::read(&mut stream).unwrap(), first);
        assert_eq!(first.objects[1].position, [101.0, 0.0, 200.0]);
    }

    #[test]
    fn version_2_has_headings_and_version_3_matrices() {
        let mut data = rvw(b"2WVR");
        data.extend([1.0f32, 2.0, 3.0, 90.0].iter().flat_map(|v| v.to_le_bytes()));
        data.extend([b'n'; 48]);
        let world = read(&data).unwrap();
        assert_eq!((world.min_height, world.max_height), (-300.0 * 0.045, 400.0 * 0.045));
        let object = &world.objects[0];
        assert_eq!((object.position, object.heading), ([1.0, 2.0, 3.0], 90.0));
        assert_eq!((object.name.len(), object.transform), (47, None));

        let mut data = rvw(b"3WVR");
        data.extend(matrix(5.0));
        data.extend(padded(b"a.p3d", 80));
        data.extend([0; 128]);
        data.extend(matrix(6.0));
        data.extend(padded(b"after the end marker", 80));
        let world = read(&data).unwrap();
        assert_eq!(world.objects.len(), 1);
        assert_eq!(world.objects[0].transform.unwrap()[3], [5.0, 0.0, 200.0]);
    }

    #[test]
    fn file_ending_in_the_texture_indices_reads_them_as_names() {
        let mut data = rvw(b"4WVR");
        data[4..8].copy_from_slice(&40i32.to_le_bytes());
        data.truncate(12 + 160);
        data.extend([b'i'; 100]);
        let world = read(&data).unwrap();
        assert_eq!(world.textures, vec![vec![b'i'; 32]; 3]);
        assert!(world.objects.is_empty());
    }

    fn oprw3(side: i32) -> OutStream {
        let cells = (side * side) as usize;
        let mut out = OutStream::new();
        out.write(b"OPRW\x03\0\0\0");
        [side, side, -7, 9].iter().for_each(|&n| out.write_i32(n));
        save_binary(&mut out, &vec![1; cells * 4]);
        save_binary(&mut out, &vec![2; cells]);
        out.write_i32(1);
        out.write(&matrix(0.0)[..12]);
        save_binary(&mut out, &vec![3; cells * 2]);
        save_binary(&mut out, &vec![4; cells * 4]);
        let heights: Vec<u8> = (0..cells).flat_map(|i| (i as f32).to_le_bytes()).collect();
        save_binary(&mut out, &heights);
        out
    }

    #[test]
    fn oprw_plain_and_compressed() {
        for side in [2, 40] {
            let mut out = oprw3(side);
            out.write(b"\x01\0\0\0t.paa\0\x01\x02\0\0\0a.p3d\0b.p3d\0");
            for (id, name) in [(5, 1), (3, 2)] {
                out.write_i32(id);
                out.write_i32(name);
                out.write(&matrix(8.0));
            }
            out.write_i32(-1);
            out.write(b"trailing");
            let world = read(out.as_bytes()).unwrap();
            assert_eq!((world.terrain_x, world.terrain_z), (-7, 9));
            assert_eq!(world.max_height, (side * side - 1) as f32);
            assert_eq!(world.mountains, [[1.0, 0.0, 0.0]]);
            assert_eq!(world.textures, [b"t.paa"]);
            assert_eq!((world.objects[0].id, &world.objects[0].name[..]), (5, &b"b.p3d"[..]));
            assert_eq!((world.objects.len(), world.objects[1].name.len()), (2, 0));
        }
    }

    #[test]
    fn oprw_cut_short_after_the_heights() {
        let mut out = oprw3(2);
        out.write_i32(3);
        out.write(b"t.paa\0\0");
        let world = read(out.as_bytes()).unwrap();
        assert_eq!(world.textures, [&b"t.paa"[..], b"", b""]);
        assert!(world.objects.is_empty());

        let mut out = oprw3(2);
        out.write_i32(65537);
        assert_eq!(read(out.as_bytes()), Err(WrpError::TextureCount));

        // No textures, a refused name count, then an object with only its id.
        let mut out = oprw3(2);
        [0, -1, 77].iter().for_each(|&n| out.write_i32(n));
        let world = read(out.as_bytes()).unwrap();
        assert_eq!(world.objects.len(), 1);
        assert_eq!((world.objects[0].id, world.objects[0].transform), (77, Some(IDENTITY)));
    }
}
