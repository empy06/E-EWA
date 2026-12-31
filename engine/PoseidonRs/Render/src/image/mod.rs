//! Pictures in memory and in files: `Image.cpp`, `PixelFormat.cpp`, `ImageContainer.cpp` and
//! `DDSConverter.cpp` in `engine/Poseidon/Graphics/Textures`, and `BMPWriter.hpp` and
//! `ScreenshotWriter.hpp` in `Graphics/Shared`.
//!
//! Not ported: reading PNG, JPG, BMP and TGA and writing PNG and TGA, which is stb_image, and
//! opening files. The two catalogues of C++ stay in the game, because it hands out references to
//! their entries; the ones here are for the code of this module.

mod bmp;
mod container;
mod convert;
mod dds;
mod format;

pub use bmp::{bottom_up, screenshot_files, write_bmp, ScreenshotFiles};
pub use container::Container;
pub use convert::{convert_pixels, data_size};
pub use dds::{paa_to_dds, read_dds, write_dds, Dds, Level};
pub use format::{FormatInfo, PixelFormat};
