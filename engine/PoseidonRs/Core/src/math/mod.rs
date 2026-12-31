//! Vectors, matrices, planes and helpers for numbers: `engine/Poseidon/Foundation/Math/Math3DP`,
//! `MathOpt` and `MathDefs`, `Foundation/Common/FltOpts.hpp` and
//! `World/Entities/Vehicles/Plane`. The results are the same bit for bit.
//!
//! `Vector3` and `Matrix4` of the engine have several implementations. All builds use the one with
//! a `P` and the table for [`inv_sqrt`]. Those with a `K` (SSE), a `T` (templates, `VecTempl.hpp`)
//! and `Quatrix.hpp` need `_KNI`, `_T_MATH` or the Intel compiler, which no build defines, and the
//! arrays of `V3Quads` stay empty, because `SetFlushToZero` of `V3QuadsP3.cpp` switches them off
//! at the start. There are no quaternions.
//!
//! The game keeps the C++ of all this, which it calls too often to go through an interface. Left
//! out is what neither graphics nor the camera uses: `SetMultiplyByPerspective`,
//! `Characteristic`, `SetView`, `SetPerspective`, `SetMultiplyLeft`, `Project`, `Interpolativ`,
//! the approximations `FastInv`, `floatMaxFast` and `floatMinFast`, and the files `Interpol`,
//! `Statistics` and `Fixed`.

mod matrix;
mod plane;
mod scalar;
mod vector;

pub use matrix::{Matrix3, Matrix4};
pub use plane::Plane;
pub use scalar::*;
pub use vector::Vector3;
