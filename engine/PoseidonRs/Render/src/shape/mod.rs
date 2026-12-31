//! Shapes, the levels of detail of an object: `engine/Poseidon/Graphics/Rendering/Shape`.
//!
//! The classes `Shape`, `LODShape` and `FaceArray` stay in C++, which owns all arrays; these
//! functions borrow them for a call. Of the C++ files, this replaces the computation in
//! `Shape.cpp`, `ShapeLOD.cpp`, `ClipShape.cpp`, `ShapeLand.cpp` and `Shadow.cpp`, and a part of
//! `ShapeSetup.cpp` and `ShapeFile.cpp`.
//!
//! Left in C++ are the parts that own something or ask for it: files and their serialisation,
//! textures, config entries, proxies, banks and the cache of shadows, vertex buffers and draws
//! (`ShapeDraw.cpp`, and `Draw` in `ClipShape.cpp`, which join sections as they draw them).
//!
//! Left out are the functions that nothing calls: `MergeFast`, `ExtractPath`, `Triangulate`,
//! `UntileTextures`, `SetPoints`, `SetPhaseIndex`, `SetPhase` of a selection, `PointPhase`,
//! `PrevAnimationPhase`, `NextAnimationPhase`, `DeleteFace`, and of levels `Translate`,
//! `DefineMinMax`, `NamedPoint` and `RescanSpecial`; also `MergeTextures`, which nothing switches
//! on.

pub mod body;
pub mod clip;
pub mod faces;
pub mod ground;
pub mod levels;
pub mod load;
pub mod merge;
pub mod order;
pub mod phases;
pub mod rules;
pub mod sections;
pub mod shadow;
mod special;
pub mod surface;
