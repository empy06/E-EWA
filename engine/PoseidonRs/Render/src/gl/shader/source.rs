//! The texts of the shaders. As long as the backend can be built without Rust, they stay in the C++
//! file, where the tests of the engine look for them, and are read from there.

const FILE: &str = include_str!("../../../../../PoseidonGL33/EngineGL33_Shaders.cpp");

/// The text of `static const char s_<name>GLSL[] = R"(<text>)"`; empty if there is none, which a test
/// rules out.
pub fn text(name: &str) -> &'static str {
    let text = || {
        let (_, from_name) = FILE.split_once(&format!("s_{name}GLSL"))?;
        let (_, from_text) = from_name.split_once("R\"(")?;
        Some(from_text.split_once(")\"")?.0)
    };
    text().unwrap_or_default()
}
