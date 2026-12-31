//! Sound: which voices play, how loud, and the OpenAL backend.
//! See `engine/PoseidonRs/STEP3.md`.

pub mod budget;
pub mod loudness;
pub mod math;
pub mod pcm_cache;

/// `Vector3`, in the left-handed coordinates of the game.
pub type Vec3 = [f32; 3];
