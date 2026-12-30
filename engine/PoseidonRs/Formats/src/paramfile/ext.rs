//! What the game reads from its configs in many places (`IO/ParamFileExt.{hpp,cpp}`). C++ uses
//! the global configs `Pars` and `Res`; here they are arguments.

use poseidon_core::text::{eq_ignore_case, to_lower, until_nul};

use super::number::to_int;
use super::tree::{Class, Entry};
use super::value::ValueRef;
use super::{Crc32, ParamFile};

/// `GetDefaultName`: a file name in lower case, in `dir` unless it is there already or starts
/// with a slash, and with `extension` unless there is a dot in it. At most 255 bytes.
pub fn default_name(name: &[u8], dir: &[u8], extension: &[u8]) -> Vec<u8> {
    let mut name = until_nul(name);
    if name.is_empty() {
        return Vec::new();
    }
    let mut path = Vec::new();
    if let [b'\\' | b'/', rest @ ..] = name {
        name = rest;
    } else {
        let folder = dir.strip_suffix(b"\\");
        let in_folder = |folder: &[u8]| {
            starts_with(name, folder) && matches!(name.get(folder.len()), Some(b'/' | b'\\'))
        };
        let in_dir = !dir.is_empty() && starts_with(name, dir) || folder.is_some_and(in_folder);
        if !in_dir {
            path.extend(dir);
        }
    }
    path.extend(name);
    if !name.contains(&b'.') {
        path.extend(extension);
    }
    path.truncate(255);
    to_lower(&path)
}

fn starts_with(text: &[u8], prefix: &[u8]) -> bool {
    text.get(..prefix.len()).is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

pub fn shape_name(name: &[u8]) -> Vec<u8> {
    default_name(name, b"data3d\\", b".p3d")
}

pub fn animation_name(name: &[u8]) -> Vec<u8> {
    default_name(name, b"anim\\", b".rtm")
}

pub fn picture_name(name: &[u8]) -> Vec<u8> {
    default_name(name, b"data\\", b".paa")
}

pub fn sound_name(name: &[u8]) -> Vec<u8> {
    default_name(name, b"sound\\", b".wss")
}

/// `FontID`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Font {
    pub name: Vec<u8>,
    /// Whether `CfgFonts` has a font for the language. If not, C++ treats the font as English.
    pub for_language: bool,
}

/// `GetFontID`
pub fn font(config: &ParamFile, language: &[u8], name: &[u8]) -> Font {
    let mut name = until_nul(name);
    if let [b'\\' | b'/', rest @ ..] = name {
        name = rest;
    }
    if starts_with(name, b"fonts\\") || starts_with(name, b"fonts/") {
        name = &name[6..];
    }
    let fonts = config.root().class("CfgFonts").and_then(|fonts| fonts.class(language));
    let found = fonts.and_then(|fonts| fonts.find(name));
    let name = found.map_or(name.into(), Entry::text);
    Font { name: default_name(&name, b"fonts\\", b""), for_language: found.is_some() }
}

/// `GetWorldName`: the terrain file of a class in `CfgWorlds`, or of `initWorld` if there is no
/// such class.
///
/// DIVERGENCE: if `initWorld` does not exist either, C++ reads a null pointer. This gives an
/// empty name.
pub fn world_name(config: &ParamFile, world: &[u8]) -> Vec<u8> {
    let Some(worlds) = config.root().class("CfgWorlds") else { return Vec::new() };
    let entry = worlds.find(world).or_else(|| worlds.find(worlds.text("initWorld")));
    entry.map_or_else(Vec::new, terrain)
}

fn terrain(world: Entry<'_>) -> Vec<u8> {
    let name = world.as_class().map(|world| world.text("worldName")).unwrap_or_default();
    default_name(&name, b"worlds\\", b".wrp")
}

/// `GetMenuInitWorld`: the world behind the main menu. `exists` tells whether there is a file.
pub fn menu_init_world(
    config: &ParamFile,
    prefer_demo: bool,
    exists: &dyn Fn(&[u8]) -> bool,
) -> Vec<u8> {
    let Some(worlds) = config.root().class("CfgWorlds") else { return Vec::new() };
    let (initial, demo) = (worlds.text("initWorld"), worlds.text("demoWorld"));
    let terrain_exists = |world: &[u8]| {
        let entry = worlds.find(world).filter(|_| !world.is_empty());
        entry.map(terrain).is_some_and(|name| !name.is_empty() && exists(&name))
    };
    let (has_initial, has_demo) = (terrain_exists(&initial), terrain_exists(&demo));
    select_menu_init_world(&initial, &demo, prefer_demo, has_initial, has_demo).to_vec()
}

/// `SelectMenuInitWorld`
pub fn select_menu_init_world<'a>(
    initial: &'a [u8],
    demo: &'a [u8],
    prefer_demo: bool,
    initial_exists: bool,
    demo_exists: bool,
) -> &'a [u8] {
    if !demo.is_empty() && (prefer_demo || !initial_exists && demo_exists) {
        demo
    } else {
        initial
    }
}

/// `SoundPars`
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub name: Vec<u8>,
    pub volume: f32,
    pub frequency: f32,
    pub volume_random: f32,
    pub frequency_random: f32,
}

/// `GetValue(SoundPars&, ...)`: an array of file name, volume and frequency. `None` if it has
/// fewer elements; C++ then gives a sound without a name.
pub fn sound<'a>(array: impl Into<ValueRef<'a>>) -> Option<Sound> {
    let array = array.into();
    (array.len() >= 3).then(|| Sound {
        name: sound_name(&array.at(0).text()),
        volume: array.at(1).float(),
        frequency: array.at(2).float(),
        volume_random: 0.05,
        frequency_random: 0.0,
    })
}

pub const WHITE: [f32; 4] = [1.0; 4];
pub const PACKED_WHITE: u32 = 0xffff_ffff;

/// `GetColor`, `GetValue(Color&, ...)`: red, green, blue and alpha. `None` if there are not
/// exactly four elements; C++ then uses [`WHITE`].
pub fn color<'a>(array: impl Into<ValueRef<'a>>) -> Option<[f32; 4]> {
    let array = array.into();
    (array.len() == 4).then(|| std::array::from_fn(|i| array.at(i).float()))
}

/// `GetPackedColor`, `GetValue(PackedColor&, ...)`: `0xAARRGGBB`. `None` if there are not
/// exactly four elements; C++ then uses [`PACKED_WHITE`].
pub fn packed_color<'a>(array: impl Into<ValueRef<'a>>) -> Option<u32> {
    let [r, g, b, a] = color(array)?.map(|part| to_int(part * 255.0).clamp(0, 255) as u32);
    Some(a << 24 | r << 16 | g << 8 | b)
}

/// `FindConfigParamEntry`: the class at a path like `cfg/CfgVehicles/Tank`, which starts with
/// `cfg` for the config or `rsc` for the resources. Stops at the last class that exists. `None`
/// if the path starts with something else.
pub fn find_config_class<'a>(
    config: &'a ParamFile,
    resources: &'a ParamFile,
    path: &[u8],
) -> Option<Class<'a>> {
    let path = until_nul(path);
    let split = path.iter().position(|&c| c == b'/')?;
    let (file, mut path) = (&path[..split], &path[split + 1..]);
    let mut class = if eq_ignore_case(file, b"cfg") {
        config.root()
    } else if eq_ignore_case(file, b"rsc") {
        resources.root()
    } else {
        return None;
    };
    while !path.is_empty() {
        // An empty folder name, as in "a//b", makes the rest a single name.
        let split = path.iter().position(|&c| c == b'/').filter(|&split| split > 0);
        let Some(inner) = class.class(&path[..split.unwrap_or(path.len())]) else { break };
        class = inner;
        path = split.map_or(&[], |split| &path[split + 1..]);
    }
    Some(class)
}

/// `CalculateConfigCRC`: the checksum of the verified classes at a path, or of both files if the
/// path is invalid. Clients and servers compare it.
pub fn config_crc(config: &ParamFile, resources: &ParamFile, path: &[u8]) -> u32 {
    let mut crc = Crc32::new();
    if let Some(class) = find_config_class(config, resources, path) {
        class.add_to_crc(&mut crc);
    } else {
        config.root().add_to_crc(&mut crc);
        resources.root().add_to_crc(&mut crc);
    }
    crc.result()
}
