use std::path::Path;

use poseidon_core::math::*;

use super::{computed, no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const MATH: Op = Op { name: "render_math", extension: "bin", seeds, prepare: no_setup, run };

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    Ok(record(24, 40, step))
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    play(data, out, step);
}

/// A place in the world, mostly close to the origin. The largest worlds have 12800 m.
pub(super) fn position(script: &mut Script) -> Vector3 {
    let [x, y, z] = std::array::from_fn(|_| script.coordinate(20.0, 12800.0));
    Vector3::new(x, y, z)
}

pub(super) fn vector(script: &mut Script, size: f32) -> Vector3 {
    let [x, y, z] = script.floats(-size, size);
    Vector3::new(x, y, z)
}

/// Any one, one that is only rotated and scaled, one without an inverse, or the identity.
pub(super) fn orientation(script: &mut Script) -> Matrix3 {
    match script.choice(6) {
        0 | 1 => Matrix3 {
            aside: vector(script, 3.0),
            up: vector(script, 3.0),
            direction: vector(script, 3.0),
        },
        2 | 3 => {
            let [x, y, z] = script.floats(-4.0, 4.0);
            let rotation = Matrix3::rotation_x(x) * Matrix3::rotation_y(y) * Matrix3::rotation_z(z);
            let [x, y, z] = script.floats(0.1, 3.0);
            Matrix3::scaling(x, y, z) * rotation
        }
        4 => {
            let aside = vector(script, 3.0);
            let up = aside * script.float(-2.0, 2.0);
            Matrix3 { aside, up, direction: vector(script, 3.0) }
        }
        _ => Matrix3::IDENTITY,
    }
}

pub(super) fn transform(script: &mut Script, size: f32) -> Matrix4 {
    let orientation = orientation(script);
    Matrix4 { orientation, position: vector(script, size) }
}

pub(super) fn dump_vector(out: &mut Dump, key: &str, v: Vector3) {
    computed(out, key, &[v.x, v.y, v.z]);
}

pub(super) fn dump_orientation(out: &mut Dump, key: &str, matrix: Matrix3) {
    dump_vector(out, key, matrix.aside);
    dump_vector(out, key, matrix.up);
    dump_vector(out, key, matrix.direction);
}

pub(super) fn dump_transform(out: &mut Dump, key: &str, matrix: Matrix4) {
    dump_orientation(out, key, matrix.orientation);
    dump_vector(out, key, matrix.position);
}

fn step(script: &mut Script, out: &mut Dump) {
    match script.choice(5) {
        0 => numbers(script, out),
        1 => vectors(script, out),
        2 => orientations(script, out),
        3 => directions(script, out),
        _ => transforms(script, out),
    }
}

fn numbers(script: &mut Script, out: &mut Dump) {
    let limit = [1.0, 100.0, 1e6][script.choice(3)];
    let [a, b, c] = script.floats(-limit, limit);
    for value in [a, b, c] {
        computed(out, "inv sqrt", &[inv_sqrt(value)]);
        out.int("round", round(value));
        out.int("floor", round_down(value));
        out.int("ceil", round_up(value));
    }
    let results = [
        larger(a, b),
        smaller(a, b),
        at_least(a, b),
        at_most(a, b),
        saturate(a, b, c),
        fast_fmod(a, b),
        angle_difference(a, b),
    ];
    results.iter().for_each(|&result| computed(out, "number", &[result]));
}

fn vectors(script: &mut Script, out: &mut Dump) {
    let (a, b) = (vector(script, 10.0), vector(script, 1.0));
    let f = script.float(-2.0, 2.0);
    let numbers = [
        a.dot(b),
        a.square_size(),
        a.size(),
        a.inv_size(),
        a.square_size_xz(),
        a.size_xz(),
        a.distance(b),
        a.distance2(b),
        a.cos_angle(b),
    ];
    numbers.iter().for_each(|&number| computed(out, "number", &[number]));
    for v in [a + b, a - b, -a, a * f, a.cross(b), a.modulate(b), a.normalized(), b.normalized()] {
        dump_vector(out, "vector", v);
    }
    dump_vector(out, "smaller", a.at_most(b));
    dump_vector(out, "larger", a.at_least(b));
}

fn orientations(script: &mut Script, out: &mut Dump) {
    let (a, b) = (orientation(script), orientation(script));
    let f = script.float(-2.0, 2.0);
    let v = vector(script, 10.0);
    computed(out, "scale", &[a.scale()]);
    computed(out, "inv scale", &[a.inv_scale()]);
    dump_orientation(out, "with scale", a.with_scale(f));
    dump_orientation(out, "product", a * b);
    dump_vector(out, "product", a * v);
    dump_orientation(out, "product", a * f);
    dump_orientation(out, "sum", a + b);
    dump_orientation(out, "difference", a - b);
    dump_orientation(out, "inverse rotation", a.inverse_rotation());
    dump_orientation(out, "inverse scaled", a.inverse_scaled());
    dump_orientation(out, "inverse general", a.inverse_general());
    dump_orientation(out, "normal transform", a.normal_transform());
}

fn directions(script: &mut Script, out: &mut Dump) {
    let (a, b) = (vector(script, 1.0), vector(script, 1.0));
    dump_orientation(out, "direction and up", Matrix3::from_direction_and_up(a, b));
    dump_orientation(out, "direction and aside", Matrix3::from_direction_and_aside(a, b));
    dump_orientation(out, "up and aside", Matrix3::from_up_and_aside(a, b));
    dump_orientation(out, "up and direction", Matrix3::from_up_and_direction(a, b));
    dump_orientation(out, "cross product", Matrix3::cross_product(a));
}

fn transforms(script: &mut Script, out: &mut Dump) {
    let (a, b) = (transform(script, 100.0), transform(script, 10.0));
    let (v, f) = (vector(script, 10.0), script.float(-2.0, 2.0));
    dump_transform(out, "product", a * b);
    dump_vector(out, "transform", a.transform(v));
    dump_vector(out, "rotate", a.rotate(v));
    dump_transform(out, "with scale", a.with_scale(f));
    dump_transform(out, "inverse rotation", a.inverse_rotation());
    dump_transform(out, "inverse scaled", a.inverse_scaled());
    dump_transform(out, "inverse general", a.inverse_general());
    dump_transform(out, "translation", Matrix4::translation(v));
    let (projected, rhw) = a.project(v);
    dump_vector(out, "project", projected);
    computed(out, "rhw", &[rhw]);
    let plane = Plane::through(a.position, v);
    let moved = plane.transform(&a, &b);
    dump_vector(out, "plane", moved.normal);
    computed(out, "plane", &[plane.d, moved.d, moved.distance(v)]);
}
