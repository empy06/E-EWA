use std::ffi::c_char;
use std::ptr;

use poseidon_render::pass::*;

/// A `RenderPassDescriptor` of C++, whose enumerations could hold any number.
pub(super) type DescriptorBytes = [u8; RenderPassDescriptor::SIZE];

pub(super) fn descriptor(bytes: DescriptorBytes) -> RenderPassDescriptor {
    RenderPassDescriptor::from_bytes(bytes).expect("a descriptor with a value C++ does not have")
}

#[no_mangle]
pub extern "C" fn prs_render_pass_build(
    spec: u32,
    is_in_3d_pass: bool,
    is_multitexturing: bool,
    shadow_alpha_ref: u8,
    pass_kind_hint: u8,
    result: &mut DescriptorBytes,
) {
    let ctx = BuildContext {
        is_in_3d_pass,
        is_multitexturing,
        shadow_alpha_ref,
        pass_kind_hint: PassKindHint::from_u8(pass_kind_hint).expect("a hint C++ does not have"),
    };
    *result = build_render_pass_descriptor(LegacySpec::split(spec), &ctx).to_bytes();
}

/// What is wrong with a descriptor, or null. The text is never freed.
#[no_mangle]
pub extern "C" fn prs_render_pass_validate(bytes: &DescriptorBytes) -> *const c_char {
    match validate_render_pass_descriptor(&descriptor(*bytes)) {
        Ok(()) => ptr::null(),
        Err(error) => error.message().as_ptr(),
    }
}
