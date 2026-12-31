//! The levels of detail of a shape. Each has a "resolution", which grows as details get fewer.
//! From 900 up it is no size but says what the level is for.

/// Levels with at least this resolution are never chosen by distance.
pub const FIRST_SPECIAL: f32 = 900.0;

/// The levels that the engine itself looks for, in the order of [`SpecialLevels`].
const SPECIAL: [(f32, &[u8]); 12] = [
    (1e13, b"geometry\0"),
    (1e15, b"memory\0"),
    (2e15, b"landContact\0"),
    (3e15, b"roadway\0"),
    (4e15, b"paths\0"),
    (5e15, b"hitpoints\0"),
    (6e15, b"geometryView\0"),
    (7e15, b"geometryFire\0"),
    (13e15, b"geometryViewPilot\0"),
    (15e15, b"geometryViewGunner\0"),
    (11e15, b"geometryViewCommander\0"),
    (8e15, b"geometryViewCargo\0"),
];

/// The numbers of the special levels; -1 for those that the shape does not have.
pub type SpecialLevels = [i32; SPECIAL.len()];

const GEOMETRY: usize = 0;
const VIEW: usize = 6;
const FIRE: usize = 7;

/// `IsSpec`: which of the special levels has this resolution. They are far enough from each other
/// for only one to fit.
fn special_index(resolution: f32) -> Option<usize> {
    SPECIAL.iter().position(|&(special, _)| {
        f64::from((resolution - special).abs()) < f64::from(special) * 1e-3
    })
}

/// `LevelName`: the name of a special level, which ends with a zero. The others go by their number.
pub fn name(resolution: f32) -> Option<&'static [u8]> {
    special_index(resolution).map(|index| SPECIAL[index].1)
}

/// `ResolGeometryOnly`: whether the level is never drawn, so that it needs no normals.
pub fn is_geometry_only(resolution: f32) -> bool {
    special_index(resolution).is_some()
}

/// The part of `ScanShapes` that looks for the special levels. The last one of a kind counts.
pub fn special_levels(resolutions: &[f32]) -> SpecialLevels {
    let mut levels = [-1; SPECIAL.len()];
    for (level, index) in (0..).zip(resolutions.iter().map(|&resolution| special_index(resolution)))
    {
        if let Some(index) = index {
            levels[index] = level;
        }
    }
    levels
}

/// The end of `ScanShapes`: what stands in for a missing geometry for views and for shots. The
/// main geometry can also ask to be used for them.
pub fn fill_in_geometry(levels: &mut SpecialLevels, use_for_view: bool, use_for_fire: bool) {
    let geometry = levels[GEOMETRY];
    if levels[VIEW] < 0 {
        levels[VIEW] = geometry;
    }
    if levels[FIRE] < 0 {
        levels[FIRE] = levels[VIEW];
    }
    if geometry >= 0 && use_for_view {
        levels[VIEW] = geometry;
    }
    if geometry >= 0 && use_for_fire {
        levels[FIRE] = geometry;
    }
}

/// The levels of detail that a shape has.
#[derive(Clone, Copy)]
pub struct Levels<'a> {
    pub resolutions: &'a [f32],
    /// 0 for a level that has been dropped.
    pub shapes: &'a [usize],
    /// A bit for every level that is made of decals and must not be used here.
    pub decals: u32,
}

impl Levels<'_> {
    fn exists(&self, level: usize) -> bool {
        self.shapes.get(level).is_some_and(|&shape| shape != 0)
    }

    fn is_decal(&self, level: usize) -> bool {
        u32::try_from(level).is_ok_and(|level| self.decals.checked_shr(level).unwrap_or(0) & 1 != 0)
    }

    /// The last level before the first one that is too rough or special.
    fn last_fitting(&self, is_too_rough: impl Fn(f32) -> bool) -> usize {
        let mut others = self.resolutions.iter().skip(1);
        others
            .position(|&own| is_too_rough(own) || own >= FIRST_SPECIAL)
            .unwrap_or(self.resolutions.len().saturating_sub(1))
    }

    /// `FindLevel`: the roughest level that is good enough. For a special resolution the one that
    /// is closest to it, however far that may be.
    pub fn find(&self, resolution: f32) -> Option<usize> {
        if resolution < FIRST_SPECIAL {
            let mut level = self.last_fitting(|own| own > resolution);
            while level > 0 && !self.exists(level) {
                level -= 1;
            }
            while level > 0 && self.exists(level - 1) && self.is_decal(level) {
                level -= 1;
            }
            return Some(level).filter(|&level| self.exists(level));
        }
        let mut min = 1e20;
        let mut nearest = None;
        for (level, own) in self.resolutions.iter().enumerate() {
            let difference = (own - resolution).abs();
            if self.exists(level) && min > difference {
                (min, nearest) = (difference, Some(level));
            }
        }
        nearest
    }

    /// `FindSqrtLevel`: like [`Levels::find`] with the square of a resolution that is not special.
    /// It can also return a level that does not exist.
    pub fn find_by_square(&self, resolution2: f32) -> usize {
        let mut level = self.last_fitting(|own| own * own > resolution2);
        while level > 0 && self.exists(level - 1) && self.is_decal(level) {
            level -= 1;
        }
        level
    }

    /// `IsSpecLevel`.
    pub fn is_special(&self, level: i32, special: f32) -> bool {
        let level = usize::try_from(level).ok().and_then(|level| self.resolutions.get(level));
        let special = f64::from(special);
        // DIVERGENCE: C++ reads past the end for a level that does not exist.
        level.is_some_and(|&own| f64::from(own) > special * 0.99 && f64::from(own) < special * 1.01)
    }

    /// `FindSpecLevel`.
    pub fn find_special(&self, special: f32) -> Option<usize> {
        self.find(special).filter(|&level| self.is_special(level as i32, special))
    }

    /// `FindNearestWithoutProperty`: from `level` first to the finer levels, then to the rougher
    /// ones. `None` if all of them have the property.
    pub fn nearest_without(
        &self,
        mut level: usize,
        mut has_property: impl FnMut(usize) -> bool,
    ) -> Option<usize> {
        while level > 0 && self.exists(level) && has_property(level) {
            level -= 1;
        }
        while self.resolutions.get(level).is_some_and(|&own| own < FIRST_SPECIAL)
            && self.exists(level)
            && has_property(level)
        {
            level += 1;
        }
        Some(level).filter(|&level| level < self.resolutions.len())
    }
}

/// The part of `OptimizeShapes` that decides how many of the first levels are finer than needed.
/// `limit` is a resolution by the size of the shape.
pub fn too_fine(
    resolutions: &[f32],
    sphere: f32,
    limit: f32,
    mut is_needed: impl FnMut(usize) -> bool,
) -> usize {
    let rough_enough = |(level, &resolution): (usize, &f32)| {
        resolution >= FIRST_SPECIAL || resolution / sphere > limit || is_needed(level)
    };
    let first = resolutions.iter().enumerate().position(rough_enough);
    // The one before it stays.
    first.unwrap_or(resolutions.len()).saturating_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESOLUTIONS: [f32; 6] = [1.0, 2.0, 4.0, 1000.0, 1e13, 6e15];

    fn levels(shapes: &[usize], decals: u32) -> Levels<'_> {
        Levels { resolutions: &RESOLUTIONS, shapes, decals }
    }

    #[test]
    fn special() {
        assert_eq!(name(1e13), Some(&b"geometry\0"[..]));
        assert_eq!(name(1.0005e13), Some(&b"geometry\0"[..]));
        assert_eq!((name(1.002e13), name(1e16)), (None, None));
        assert!(is_geometry_only(13e15) && !is_geometry_only(1000.0));
        let mut found = special_levels(&RESOLUTIONS);
        assert_eq!(found, [4, -1, -1, -1, -1, -1, 5, -1, -1, -1, -1, -1]);
        fill_in_geometry(&mut found, false, false);
        assert_eq!((found[VIEW], found[FIRE]), (5, 5));
        fill_in_geometry(&mut found, false, true);
        assert_eq!((found[VIEW], found[FIRE]), (5, 4));
        fill_in_geometry(&mut found, true, false);
        assert_eq!((found[VIEW], found[FIRE]), (4, 4));
    }

    #[test]
    fn by_resolution() {
        let all = levels(&[1; 6], 0);
        let found = [0.0, 1.5, 2.0, 899.0, 950.0, 1e14, 1e30].map(|at| all.find(at));
        assert_eq!(found, [Some(0), Some(0), Some(1), Some(2), Some(3), Some(4), None]);
        let few = levels(&[1, 0, 0, 1, 0, 1], 0);
        assert_eq!((few.find(4.0), few.find(6e15)), (Some(0), Some(5)));
        assert_eq!(levels(&[0; 6], 0).find(1.0), None);
        assert_eq!(levels(&[1; 6], 0b110).find(4.0), Some(0));
        assert_eq!(levels(&[1, 0, 1, 1, 1, 1], 0b110).find(4.0), Some(2));
        assert_eq!(all.find_special(1e13), Some(4));
        assert_eq!((all.find_special(3e15), all.is_special(-1, 1.0)), (None, false));
    }

    #[test]
    fn by_square() {
        let all = levels(&[1; 6], 0);
        assert_eq!([0.0, 4.0, 15.0, 1e30].map(|at| all.find_by_square(at)), [0, 1, 1, 2]);
        assert_eq!(levels(&[1; 6], 4).find_by_square(16.0), 1);
        assert_eq!(levels(&[], 0).find_by_square(16.0), 2);
    }

    #[test]
    fn without_property() {
        let all = levels(&[1; 6], 0);
        assert_eq!(all.nearest_without(2, |level| level == 2), Some(1));
        assert_eq!(all.nearest_without(1, |level| level < 2), Some(2));
        assert_eq!(all.nearest_without(0, |_| true), Some(3));
        let normal = Levels { resolutions: &RESOLUTIONS[..3], ..all };
        assert_eq!(normal.nearest_without(1, |_| true), None);
    }

    #[test]
    fn dropped() {
        assert_eq!(too_fine(&RESOLUTIONS, 1.0, 3.0, |_| false), 1);
        assert_eq!(too_fine(&RESOLUTIONS, 1.0, 3.0, |level| level == 1), 0);
        assert_eq!(too_fine(&RESOLUTIONS, 1.0, 1e4, |_| false), 2);
        assert_eq!(too_fine(&RESOLUTIONS[..3], 1.0, 5.0, |_| false), 2);
        assert_eq!(too_fine(&[], 1.0, 5.0, |_| false), 0);
    }
}
