use std::ffi::{c_char, c_void, CStr};

use poseidon_formats::wrp::{Format, World, WrpError};

use crate::{Reply, Stream, WriteFn};

fn message(error: WrpError) -> &'static CStr {
    match error {
        WrpError::Header => c"Failed to read header",
        WrpError::UnknownFormat => c"Unknown file format",
        WrpError::GridDimensions => c"Bad grid dimensions",
        WrpError::Heightmap => c"Failed to read heightmap",
        WrpError::OprwVersion => c"Failed to read OPRW version",
        WrpError::UnsupportedOprwVersion => c"Unsupported OPRW version",
        WrpError::OprwGridDimensions => c"OPRW grid dimensions out of range",
        WrpError::Geography => c"Failed to decompress geography",
        WrpError::SoundMap => c"Failed to decompress sound map",
        WrpError::Mountains => c"Failed to read mountains",
        WrpError::TextureIndices => c"Failed to decompress tex data",
        WrpError::Random => c"Failed to decompress random data",
        WrpError::OprwHeightmap => c"Failed to decompress heightmap data",
        WrpError::TextureCount => c"OPRW texture count out of range",
    }
}

/// # Safety
/// `stream` must be valid, and `write` callable with `context`.
#[no_mangle]
pub unsafe extern "C" fn prs_wrp_read(
    stream: *mut Stream,
    write: WriteFn,
    context: *mut c_void,
) -> *const c_char {
    // SAFETY: promised by the caller.
    let world = match unsafe { (*stream).with(World::read) } {
        Ok(world) => world,
        Err(error) => return message(error).as_ptr(),
    };
    let mut reply = Reply::default();
    // As in the C++ enum, where 0 is unknown.
    reply.i32(match world.format {
        Format::Rvw2 => 1,
        Format::Rvw3 => 2,
        Format::Rvw4 => 3,
        Format::Oprw2 => 4,
        Format::Oprw3 => 5,
    });
    for size in [world.grid_x, world.grid_z, world.terrain_x, world.terrain_z] {
        reply.i32(size);
    }
    reply.floats(&[world.min_height, world.max_height]);
    reply.count(world.heights.len());
    reply.floats(&world.heights);
    for layer in [&world.geography, &world.sound_map, &world.texture_indices, &world.random] {
        reply.bytes(layer);
    }
    reply.list(&world.mountains, |reply, position| reply.floats(position));
    reply.list(&world.textures, |reply, name| reply.bytes(name));
    reply.list(&world.object_names, |reply, name| reply.bytes(name));
    reply.list(&world.objects, |reply, object| {
        reply.i32(object.id);
        reply.bytes(&object.name);
        reply.floats(&object.position);
        reply.floats(&[object.heading]);
        reply.list(object.transform.as_slice(), |reply, rows| reply.floats(&rows.concat()));
    });
    // SAFETY: promised by the caller.
    unsafe { reply.send(write, context) };
    std::ptr::null()
}
