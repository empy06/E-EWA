use std::path::Path;

use poseidon_core::math::{Plane, Vector3};
use poseidon_render::mesh::{center, min_max, radius};
use poseidon_render::shape::faces::{Layout, NewFaces};
use poseidon_render::shape::levels::{self, Levels};
use poseidon_render::shape::{body, rules, surface};

use super::math::{dump_orientation, dump_vector, position, transform, vector};
use super::mesh::Table;
use super::shape::faces;
use super::{computed, ints, no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const SHAPE_BODY: Op =
    Op { name: "render_shape_body", extension: "bin", seeds, prepare: no_setup, run };

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(record(48, 24, step))
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    play(data, out, step);
}

fn step(script: &mut Script, out: &mut Dump) {
    match script.choice(4) {
        0 => body(script, out),
        1 | 2 => levels(script, out),
        _ => rules(script, out),
    }
}

/// What a level needs for its size.
struct Level {
    points: Vec<Vector3>,
    phases: Vec<Vec<Vector3>>,
    faces: NewFaces,
    planes: Vec<Plane>,
    is_on_ground: bool,
    bounds: [Vector3; 2],
    center: Vector3,
    radius: f32,
    original: ([Vector3; 2], Vector3),
}

impl Level {
    fn calculate_bounds(&mut self) {
        self.bounds = min_max(&self.points);
        self.center = center(self.bounds);
        self.radius = radius(&self.points, self.center);
        self.original = (self.bounds, self.center);
    }

    fn update_planes(&mut self, full: bool) {
        surface::update_planes(self.faces.as_faces(), &self.points, &mut self.planes, full);
    }
}

struct Body {
    levels: Vec<Option<Level>>,
    auto_center: bool,
    lock: bool,
    origin: Vector3,
    aim: Vector3,
    sphere: f32,
    bounds: [Vector3; 2],
    /// The number of the geometry, the vertices of its points and their masses.
    geometry: Option<(usize, Vec<i16>, Vec<f32>)>,
    mass: body::Mass,
}

impl Body {
    fn calculate_bounds(&mut self, of_levels: bool) {
        if of_levels {
            self.levels.iter_mut().flatten().for_each(Level::calculate_bounds);
        }
        self.bounds = body::box_around(self.levels.iter().flatten().map(|level| level.bounds));
        self.calculate_sphere();
    }

    fn calculate_sphere(&mut self) {
        let mut offset = Vector3::ZERO;
        if !self.lock {
            let is_on_ground = self.levels[0].as_ref().is_some_and(|level| level.is_on_ground);
            offset = match self.auto_center {
                true => body::move_to_center(self.bounds, is_on_ground),
                false => -self.origin,
            };
            if f64::from(offset.square_size()) < 1e-10 && self.sphere > 0.0 {
                let points = self
                    .levels
                    .iter()
                    .flatten()
                    .flat_map(|level| [&level.points].into_iter().chain(&level.phases));
                let max = points.fold(0.0, |max, points| body::largest_distance2(points, max));
                self.sphere = max.sqrt();
                return;
            }
        }
        self.origin += offset;
        self.aim = self.aim - offset;
        self.bounds = self.bounds.map(|corner| corner - offset);
        let mut max = 0.0;
        for level in self.levels.iter_mut().flatten() {
            for points in [&mut level.points].into_iter().chain(&mut level.phases) {
                max = body::move_origin(points, offset, max);
            }
            level.bounds = level.bounds.map(|corner| corner - offset);
            level.center = level.center - offset;
            level.original.0 = level.original.0.map(|corner| corner - offset);
            level.original.1 = level.original.1 - offset;
        }
        self.sphere = max.sqrt();
        if f64::from(offset.square_size()) > 0.01 {
            self.levels.iter_mut().flatten().for_each(|level| level.update_planes(false));
        }
    }

    fn calculate_mass(&mut self) {
        if let Some((geometry, vertices, masses)) = &self.geometry {
            let level = self.levels[*geometry].as_ref().expect("the geometry stays");
            self.mass = body::mass(&level.points, vertices, masses);
        }
    }

    fn dump(&self, out: &mut Dump) {
        dump_vector(out, "center", self.origin);
        dump_vector(out, "aim", self.aim);
        computed(out, "sphere", &[self.sphere]);
        dump_vector(out, "min", self.bounds[0]);
        dump_vector(out, "max", self.bounds[1]);
        computed(out, "mass", &[self.mass.mass]);
        computed(out, "mass", &[self.mass.inv_mass]);
        dump_vector(out, "mass", self.mass.center);
        dump_orientation(out, "mass", self.mass.inv_inertia);
        for level in self.levels.iter().flatten() {
            level.points.iter().for_each(|&point| dump_vector(out, "position", point));
            level.phases.iter().flatten().for_each(|&point| dump_vector(out, "phase", point));
            for plane in &level.planes {
                dump_vector(out, "plane", plane.normal);
                computed(out, "plane", &[plane.d]);
            }
            dump_vector(out, "level", level.bounds[0]);
            dump_vector(out, "level", level.bounds[1]);
            dump_vector(out, "level", level.center);
            computed(out, "level", &[level.radius]);
            dump_vector(out, "level", level.original.0[0]);
            dump_vector(out, "level", level.original.0[1]);
            dump_vector(out, "level", level.original.1);
        }
    }
}

fn body(script: &mut Script, out: &mut Dump) {
    let count = 1 + script.choice(4);
    let geometry_level = script.choice(5);
    let mut geometry = None;
    let mut levels = Vec::new();
    for i in 0..count {
        let count = if script.choice(8) == 0 { 0 } else { 1 + script.choice(10) };
        let table = Table::new(script, count);
        let is_on_ground = script.choice(4) == 0;
        let phases = if count > 0 { script.choice(3) } else { 0 };
        let phases = (0..phases).map(|_| (0..count).map(|_| position(script)).collect()).collect();
        let faces = if count > 0 {
            faces(script, 3, count)
        } else {
            NewFaces::with_capacity(0, Layout::ITANIUM)
        };
        if i == geometry_level && count > 0 {
            let points = 1 + script.choice(6);
            let pairs = (0..points)
                .map(|_| (script.choice(count as u32) as i16, script.float(0.0, 1000.0)));
            let (vertices, masses): (Vec<_>, Vec<_>) = pairs.unzip();
            geometry = Some((i, vertices, masses));
        }
        let mut level = Level {
            points: table.positions,
            phases,
            planes: vec![Plane::default(); faces.count()],
            faces,
            is_on_ground,
            bounds: [Vector3::ZERO; 2],
            center: Vector3::ZERO,
            radius: 0.0,
            original: ([Vector3::ZERO; 2], Vector3::ZERO),
        };
        level.update_planes(true);
        levels.push(Some(level));
    }
    for (i, level) in levels.iter_mut().enumerate().skip(1) {
        if script.choice(6) == 0 && i != geometry_level {
            *level = None;
        }
    }
    let nothing = body::mass(&[], &[], &[]);
    let mut body = Body {
        levels,
        auto_center: script.flag(),
        lock: script.choice(4) == 0,
        origin: vector(script, 10.0),
        aim: vector(script, 10.0),
        sphere: if script.flag() { 1.0 } else { 0.0 },
        bounds: [Vector3::ZERO; 2],
        geometry,
        mass: body::Mass { inv_mass: 1e10, ..nothing },
    };
    body.calculate_bounds(true);
    body.dump(out);
    let again = script.flag();
    body.calculate_bounds(again);
    body.calculate_mass();
    body.dump(out);

    let transform = transform(script, 50.0);
    for level in body.levels.iter_mut().flatten() {
        for points in [&mut level.points].into_iter().chain(&mut level.phases) {
            body::transform_points(points, body.origin, &transform);
        }
        // Only the first level gets back where it was.
        body.origin = Vector3::ZERO;
        level.update_planes(true);
    }
    body.calculate_bounds(true);
    body.calculate_mass();
    body.dump(out);
}

const SPECIALS: [f32; 16] = [
    1e13, 1e15, 2e15, 3e15, 4e15, 5e15, 6e15, 7e15, 8e15, 10e15, 11e15, 13e15, 15e15, 16e15, 900.0,
    1200.0,
];

fn special(script: &mut Script) -> f32 {
    let special = SPECIALS[script.choice(16)];
    // Some are just near enough and others are not.
    const OFF: [f32; 9] =
        [0.0, 0.00064, -0.00064, 0.00128, -0.00128, 0.0097, -0.0097, 0.0103, -0.0103];
    special * (1.0 + OFF[script.choice(9)])
}

fn resolution(script: &mut Script) -> f32 {
    let normal = script.float(0.0, 20.0);
    if script.choice(3) == 0 {
        special(script)
    } else {
        normal
    }
}

#[derive(Clone, Default)]
struct Properties {
    no_shadow: bool,
    needed: usize,
    use_for_fire: bool,
    use_for_view: bool,
}

fn special_levels(resolutions: &[f32], properties: &[Properties]) -> levels::SpecialLevels {
    let mut found = levels::special_levels(resolutions);
    let geometry = usize::try_from(found[0]).ok().map(|geometry| properties[geometry].clone());
    let Properties { use_for_view, use_for_fire, .. } = geometry.unwrap_or_default();
    levels::fill_in_geometry(&mut found, use_for_view, use_for_fire);
    found
}

fn levels(script: &mut Script, out: &mut Dump) {
    let most = if script.choice(6) == 0 { 32 } else { 8 };
    let count = 1 + script.choice(most);
    let (mut resolutions, mut properties) = (Vec::new(), Vec::new());
    let mut specials = vec![0_u32; count];
    let mut decals = 0;
    let mut last = 0.0;
    for i in 0..count {
        let step = script.float(0.0, 4.0);
        let mut own = resolution(script);
        if script.choice(8) > 0 {
            last += step;
            own = last;
        }
        let [no_shadow, needed, fire, view] = std::array::from_fn(|_| match script.choice(3) {
            0 => Some(script.choice(4)),
            _ => None,
        });
        resolutions.push(own);
        properties.push(Properties {
            no_shadow: no_shadow.is_some(),
            needed: needed.unwrap_or(0),
            use_for_fire: fire.unwrap_or(0) > 0,
            use_for_view: view.unwrap_or(0) > 0,
        });
        if script.choice(3) == 0 {
            script.choice(2);
            decals |= 1 << i;
        }
        // Every new level makes the engine look for all of them again.
        let found = levels::special_levels(&resolutions);
        for level in [found[0], found[6], found[7]] {
            if let Ok(level) = usize::try_from(level) {
                specials[level] |= 0x100 | 0x8_0000 | 0x20_0000;
            }
        }
    }
    ints(out, "special level", special_levels(&resolutions, &properties));
    for (&resolution, special) in resolutions.iter().zip(specials) {
        out.int("geometry", levels::is_geometry_only(resolution));
        let name = levels::name(resolution).unwrap_or(b"\0");
        out.text("name", &name[..name.len() - 1]);
        out.int("special", special);
    }
    let dropped = script.flag();
    let mut shapes = vec![1; count];
    if dropped {
        shapes.iter_mut().for_each(|shape| *shape = usize::from(script.choice(3) != 0));
    }
    let number = |level: Option<usize>| level.map_or(-1, |level| level as i64);
    for _ in 0..6 {
        let (resolution, special) = (resolution(script), special(script));
        let no_decal = script.flag();
        let all = |no_decal| Levels {
            resolutions: &resolutions,
            shapes: &shapes,
            decals: if no_decal { decals } else { 0 },
        };
        out.int("level", number(all(no_decal).find(resolution)));
        out.int("level", number(all(false).find_special(special)));
        let by_square = all(no_decal && !dropped).find_by_square(resolution * resolution);
        out.int("level", by_square as i64);
        let level = script.choice(count as u32 + 1) as i32 - 1;
        out.int("level", all(false).is_special(level, special));
        let has_property = |level: usize| properties[level].no_shadow;
        let level = script.choice(count as u32);
        out.int("level", number(all(false).nearest_without(level, has_property)));
        out.int("level", 127);
    }
    if !dropped {
        let sphere = script.float(0.0, 20.0);
        let [limit, shadow_limit] = script.floats(0.0, 4.0);
        let is_needed = |level: usize| properties[level].needed >= 2;
        let dropped = levels::too_fine(&resolutions, sphere, limit, is_needed);
        resolutions.drain(..dropped);
        properties.drain(..dropped);
        let without_shadow = levels::too_fine(&resolutions, sphere, shadow_limit, |_| false);
        properties[..without_shadow].iter_mut().for_each(|level| level.no_shadow = true);
        out.int("levels", resolutions.len() as i64);
        for (&resolution, properties) in resolutions.iter().zip(&properties) {
            computed(out, "resolution", &[resolution]);
            out.int("shadow", properties.no_shadow);
        }
        ints(out, "special level", special_levels(&resolutions, &properties));
    }
}

fn rules(script: &mut Script, out: &mut Dump) {
    const ARMORS: [f32; 8] = [200.0, 0.0, 1.0, 100.5, -5.0, 1e-20, 1e30, 0.0];
    let own = script.float(0.0, 1000.0);
    let armor = if script.flag() { ARMORS[script.choice(8)] } else { own };
    let color = script.bits() ^ (script.choice(256) as u32) << 24;
    let [any, all] = std::array::from_fn(|_| script.bits());
    let (inverse, logarithm) = rules::armor(armor);
    [armor, inverse, logarithm].iter().for_each(|&value| computed(out, "armor", &[value]));
    ints(out, "hints", [any, all]);
    out.int("color", color);
    computed(out, "density", &[rules::view_density((color >> 24) as u8, 6.0)]);
}
