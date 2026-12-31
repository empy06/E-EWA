//! Sound: which voices play, how loud, and the OpenAL backend.
//! See `engine/PoseidonRs/STEP3.md`.

pub mod budget;
pub mod efx;
pub mod fake;
pub mod loudness;
pub mod math;
pub mod openal;
pub mod pcm_cache;
pub mod stream;
pub mod system;
pub mod voice;
pub mod wave;

/// `Vector3`, in the left-handed coordinates of the game.
pub type Vec3 = [f32; 3];
