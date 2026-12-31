//! What a shape is like for the rest of the game, from its properties, flags and size.

use poseidon_core::text::eq_ignore_case;

use crate::mesh::flags;

/// The part of `ScanProperties` that does not read: 1 / armor, and its logarithm.
pub fn armor(armor: f32) -> (f32, f32) {
    if f64::from(armor) > 1e-10 {
        (1.0 / armor, armor.ln())
    } else {
        (1e10, 25.0)
    }
}

/// How much a shape hides what is behind it, from the alpha of its colour. `factor` is 6 for a
/// shape in the format of the editor and 4 for others. C++ also sets 0 for one that hides almost
/// nothing, but overwrites that.
pub fn view_density(alpha: u8, factor: f32) -> f32 {
    let alpha = (f64::from(alpha) * (1.0 / 255.0)) as f32;
    let transparency = (1.0 - f64::from(alpha) * 1.5) as f32;
    if f64::from(transparency) > 0.01 {
        transparency.ln() * factor
    } else {
        -10.0
    }
}

/// The names of `MapType`, in its order.
const MAP_TYPES: [&[u8]; 24] = [
    b"TREE",
    b"SMALL TREE",
    b"BUSH",
    b"BUILDING",
    b"HOUSE",
    b"FOREST BORDER",
    b"FOREST TRIANGLE",
    b"FOREST SQUARE",
    b"CHURCH",
    b"CHAPEL",
    b"CROSS",
    b"ROCK",
    b"BUNKER",
    b"FORTRESS",
    b"FOUNTAIN",
    b"VIEW-TOWER",
    b"LIGHTHOUSE",
    b"QUAY",
    b"FUELSTATION",
    b"HOSPITAL",
    b"FENCE",
    b"WALL",
    b"HIDE",
    b"BUSSTOP",
];

/// How a shape is shown on the map, as the number of its `MapType`. `None` for unknown names.
pub fn map_type(name: &[u8]) -> Option<usize> {
    MAP_TYPES.iter().position(|own| eq_ignore_case(own, name))
}

/// Whether a shape has to be animated: `any` and `all` are flags that some or all vertices have.
/// If neither land nor decals nor light ask for it, C++ keeps what it had.
pub fn needs_animation(any: u32, all: u32) -> bool {
    let light = any & flags::LIGHT_MASK;
    let lights = [flags::LIGHT_SKY, flags::LIGHT_CLOUD, flags::LIGHT_STARS, flags::LIGHT_LINE];
    any & (flags::LAND_MASK | flags::DECAL_MASK) != 0
        || light == all & flags::LIGHT_MASK && lights.contains(&light)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Occlusion {
    pub can_occlude: bool,
    pub can_be_occluded: bool,
}

/// What a shape says itself: `None` if the property is empty.
#[derive(Clone, Copy, Debug, Default)]
pub struct OcclusionProperties {
    pub can_occlude: Option<bool>,
    pub has_can_be_occluded: bool,
}

/// Which shapes hide others: large or simple ones. Those with many faces are worth hiding. What
/// no rule says stays as it was.
pub fn occlusion(
    before: Occlusion,
    sphere: f32,
    faces: i32,
    view_faces: i32,
    properties: OcclusionProperties,
) -> Occlusion {
    let Occlusion { mut can_occlude, mut can_be_occluded } = before;
    if view_faces <= 0 {
        can_occlude = false;
    } else if sphere > 5.0 || sphere > 2.0 && view_faces <= 6 {
        can_occlude = true;
    }
    if faces >= 6 || sphere > 5.0 {
        can_be_occluded = true;
    }
    can_occlude = properties.can_occlude.unwrap_or(can_occlude);
    if properties.has_can_be_occluded {
        // C++ takes the value of the wrong property.
        can_be_occluded = properties.can_occlude.unwrap_or(false);
    }
    Occlusion { can_occlude, can_be_occluded }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armors() {
        assert_eq!(armor(1.0), (1.0, 0.0));
        assert_eq!(armor(0.0), (1e10, 25.0));
        assert_eq!(armor(f32::NAN), (1e10, 25.0));
    }

    #[test]
    fn densities() {
        assert_eq!(view_density(0, 6.0), 0.0);
        assert_eq!(view_density(255, 6.0), -10.0);
        assert!(view_density(100, 6.0) < view_density(100, 4.0));
    }

    #[test]
    fn map_types() {
        assert_eq!(map_type(b"tree"), Some(0));
        assert_eq!(map_type(b"BusStop"), Some(23));
        assert_eq!((map_type(b""), map_type(b"tree ")), (None, None));
    }

    #[test]
    fn animation() {
        assert!(needs_animation(flags::LAND_ON, 0) && needs_animation(flags::DECAL, 0));
        assert!(needs_animation(flags::LIGHT_SKY, flags::LIGHT_SKY));
        assert!(!needs_animation(flags::LIGHT_SKY, 0));
        assert!(!needs_animation(flags::LIGHT_SUN, flags::LIGHT_SUN));
    }

    #[test]
    fn occluders() {
        let no = Occlusion::default();
        let none = OcclusionProperties::default();
        let both = Occlusion { can_occlude: true, can_be_occluded: true };
        assert_eq!(occlusion(both, 9.0, 0, 0, none), Occlusion { can_occlude: false, ..both });
        assert_eq!(occlusion(no, 3.0, 5, 6, none), Occlusion { can_occlude: true, ..no });
        assert_eq!(occlusion(no, 3.0, 5, 7, none), no);
        assert_eq!(occlusion(no, 6.0, 0, 1, none), both);
        let own = OcclusionProperties { can_occlude: Some(false), has_can_be_occluded: true };
        assert_eq!(occlusion(both, 9.0, 9, 9, own), no);
    }
}
