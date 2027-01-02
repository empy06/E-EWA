//! One module per ported C++ area. Each lists its ops in [`all`].

use std::path::Path;

use crate::dump::Dump;

mod addon_fs;
mod ai_game_r10;
mod ai_game_r11;
mod ai_game_r12;
mod ai_game_r13;
mod ai_game_r14;
mod ai_game_r6;
mod ai_game_r7;
mod ai_game_r8;
mod ai_game_r9;
mod ai_leaf;
mod archive;
mod audio;
mod codepage;
mod csv;
mod detect;
mod entities_leaf;
mod font;
mod fs;
mod game_leaf;
mod game_r5;
mod gl33;
mod input;
mod lzss;
mod message;
mod net;
mod net_world_leaf;
mod p3d;
mod paa;
mod paramfile;
mod pbo;
mod preproc;
mod random;
mod render;
mod rtm;
mod rules;
mod scene_detection;
mod script;
mod script_gen;
mod service;
mod sim_leaf;
mod stringtable;
mod terrain_occlusion;
mod ui_leaf;
mod ui_net_r10;
mod ui_net_r11;
mod ui_net_r12;
mod ui_net_r13;
mod ui_net_r14;
mod ui_net_r5;
mod ui_net_r6;
mod ui_net_r7;
mod ui_net_r8;
mod ui_net_r9;
mod voice_net;
mod wave;
mod weapons_leaf;
mod world_r10;
mod world_r11;
mod world_r12;
mod world_r13;
mod world_r14;
mod world_r5;
mod world_r6;
mod world_r7;
mod world_r8;
mod world_r9;
mod wrp;

pub struct Op {
    /// Same name as the `ORACLE_OP` in `oracle/ops`.
    pub name: &'static str,
    /// Extension given to generated inputs, for C++ code that looks at it.
    pub extension: &'static str,
    /// Undamaged inputs.
    pub seeds: fn() -> anyhow::Result<Vec<Vec<u8>>>,
    /// Extra files to create for an input before either side runs.
    pub prepare: fn(input: &Path, data: &[u8]) -> anyhow::Result<()>,
    /// Describe what the Rust code makes of `data`.
    pub run: fn(input: &Path, data: &[u8], out: &mut Dump),
}

const FORMATS: &[Op] = &[
    lzss::DECODE,
    lzss::ENCODE,
    paramfile::TEXT,
    paramfile::EVAL,
    paramfile::BINARY,
    paramfile::MERGE,
    paramfile::EDIT,
    paramfile::EXT,
    pbo::READ,
    pbo::PACK,
    paa::PAA_INFO,
    paa::PAA_DECODE,
    paa::PAA_MIPMAPS,
    paa::PAC_INFO,
    paa::PAC_DECODE,
    paa::PAC_MIPMAPS,
    paa::ENCODE,
    paa::RESIZE,
    p3d::MLOD,
    p3d::ODOL,
    rtm::RTM,
    wrp::READ,
    wave::WAV,
    wave::WSS,
    wave::BUFFER,
    font::FXY,
    font::BUCKET,
    csv::READ,
    codepage::DECODE,
    stringtable::TABLES,
    stringtable::LANGUAGES,
    fs::PATH,
    fs::NAMES,
    fs::CHANGE,
    detect::HEADER,
    detect::PATH,
    archive::LOAD,
    archive::SAVE,
    archive::UPDATE,
    archive::BINARY,
    preproc::TEXT,
    preproc::GEN,
    preproc::HOSTILE,
    preproc::DEPTH,
    script::TEXT,
    script::GEN,
    script::HOSTILE,
    script::OPS,
    script::SQS,
    script::TOOL,
    script::SAVE,
    script::LOAD,
    random::RANDOM,
    scene_detection::SCENE_DETECTION,
    terrain_occlusion::TERRAIN_OCCLUSION,
    weapons_leaf::WEAPONS_LEAF,
    addon_fs::ADDON_FS,
];

pub fn all() -> impl Iterator<Item = &'static Op> {
    [
        FORMATS,
        audio::OPS,
        input::OPS,
        message::OPS,
        render::OPS,
        rules::OPS,
        service::OPS,
        sim_leaf::OPS,
        entities_leaf::OPS,
        ai_leaf::OPS,
        ai_game_r6::OPS,
        ai_game_r7::OPS,
        ai_game_r8::OPS,
        ai_game_r9::OPS,
        ai_game_r10::OPS,
        ai_game_r11::OPS,
        ai_game_r12::OPS,
        ai_game_r13::OPS,
        ai_game_r14::OPS,
        game_leaf::OPS,
        game_r5::OPS,
        ui_leaf::OPS,
        ui_net_r5::OPS,
        ui_net_r6::OPS,
        ui_net_r7::OPS,
        ui_net_r8::OPS,
        ui_net_r9::OPS,
        ui_net_r10::OPS,
        ui_net_r11::OPS,
        ui_net_r12::OPS,
        ui_net_r13::OPS,
        ui_net_r14::OPS,
        voice_net::OPS,
        net_world_leaf::OPS,
        world_r5::OPS,
        world_r6::OPS,
        world_r7::OPS,
        world_r8::OPS,
        world_r9::OPS,
        world_r10::OPS,
        world_r11::OPS,
        world_r12::OPS,
        world_r13::OPS,
        world_r14::OPS,
    ]
    .into_iter()
    .flatten()
}

/// Ops of `PoseidonOracleGL33`, for which both sides are programs.
pub fn gl33() -> impl Iterator<Item = &'static Op> {
    gl33::OPS.iter()
}

/// Ops of `PoseidonOracleNet`, for which both sides are programs.
pub fn net() -> impl Iterator<Item = &'static Op> {
    net::OPS.iter()
}

const fn no_setup(_: &Path, _: &[u8]) -> anyhow::Result<()> {
    Ok(())
}

/// Contents of the files in `tests/fixtures/<dir>` that have one of these extensions.
fn fixtures(dir: &str, extensions: &[&str]) -> anyhow::Result<Vec<Vec<u8>>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures").join(dir);
    let mut paths: Vec<_> =
        std::fs::read_dir(&root)?.map(|entry| Ok(entry?.path())).collect::<anyhow::Result<_>>()?;
    paths.retain(|p| {
        p.extension().is_some_and(|e| extensions.iter().any(|want| e.eq_ignore_ascii_case(want)))
    });
    paths.sort();
    anyhow::ensure!(!paths.is_empty(), "no fixtures in {}", root.display());
    paths.iter().map(|p| Ok(std::fs::read(p)?)).collect()
}
