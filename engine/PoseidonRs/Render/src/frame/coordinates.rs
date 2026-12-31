//! What Direct3D and OpenGL do not agree on, and what this engine uses.

use crate::pass::byte_enum;

byte_enum! {
    /// The direction in which the corners of a triangle follow each other on the screen.
    WindingOrder { Cw, Ccw, }
}

byte_enum! {
    Handedness {
        /// The camera looks along the negative z axis.
        RightHanded,
        /// The camera looks along the positive z axis.
        LeftHanded,
    }
}

byte_enum! {
    /// Where the middle of a pixel is.
    PixelCentre { Integer, HalfInteger, }
}

pub const FRONT_FACE_WINDING: WindingOrder = WindingOrder::Cw;
pub const VIEW_SPACE_HANDEDNESS: Handedness = Handedness::RightHanded;
pub const PIXEL_CENTRE: PixelCentre = PixelCentre::HalfInteger;

/// `ComputeWinding2D`, with y pointing down. Triangles without an area are `Cw`.
pub fn winding_2d([a, b, c]: [[f32; 2]; 3]) -> WindingOrder {
    let cross = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    if cross < 0.0 {
        WindingOrder::Ccw
    } else {
        WindingOrder::Cw
    }
}

impl Handedness {
    /// The sign of z in front of the camera.
    pub const fn view_forward_z_sign(self) -> f32 {
        match self {
            Self::RightHanded => -1.0,
            Self::LeftHanded => 1.0,
        }
    }
}

impl PixelCentre {
    /// What to add to the coordinates of a pixel to get its middle.
    pub const fn offset(self) -> f32 {
        match self {
            Self::Integer => 0.5,
            Self::HalfInteger => 0.0,
        }
    }
}
