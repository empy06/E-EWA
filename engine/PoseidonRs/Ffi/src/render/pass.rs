use std::ffi::{c_char, CStr};
use std::ptr;

use poseidon_render::pass::*;

/// A `RenderPassDescriptor` of C++, whose enumerations could hold any number.
pub(super) type DescriptorBytes = [u8; RenderPassDescriptor::SIZE];

/// DIVERGENCE: C++ goes on with a value that is not in its enumeration. No caller produces one.
/// This reports it.
pub(super) const UNKNOWN_VALUE: &CStr = c"unknown value";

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
        pass_kind_hint: PassKindHint::from_u8(pass_kind_hint).unwrap_or_default(),
    };
    *result = build_render_pass_descriptor(LegacySpec::split(spec), &ctx).to_bytes();
}

/// What is wrong with a descriptor, or null. The text is never freed.
#[no_mangle]
pub extern "C" fn prs_render_pass_validate(bytes: &DescriptorBytes) -> *const c_char {
    let Some(descriptor) = RenderPassDescriptor::from_bytes(*bytes) else {
        return UNKNOWN_VALUE.as_ptr();
    };
    match validate_render_pass_descriptor(&descriptor) {
        Ok(()) => ptr::null(),
        Err(error) => error.message().as_ptr(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_values_do_not_stop_the_game() {
        let mut result = [0; RenderPassDescriptor::SIZE];
        prs_render_pass_build(0, true, false, 0, 7, &mut result);
        let mut without_hint = [0; RenderPassDescriptor::SIZE];
        prs_render_pass_build(0, true, false, 0, 0, &mut without_hint);
        assert_eq!(result, without_hint);
        assert!(prs_render_pass_validate(&result).is_null());
        result[0] = 0xff;
        assert_eq!(prs_render_pass_validate(&result), UNKNOWN_VALUE.as_ptr());
    }
}
