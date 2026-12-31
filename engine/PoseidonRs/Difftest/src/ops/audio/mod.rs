//! Comparisons of `poseidon-audio`; the C++ side is in `oracle/ops/audio*.cpp`.

use super::Op;

mod scene;
mod script;

pub const OPS: &[Op] = &[scene::BUDGET, scene::SCENE, scene::MATH, scene::SORT, scene::CACHE];
