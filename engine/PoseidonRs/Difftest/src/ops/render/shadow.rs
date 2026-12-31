use std::path::Path;

use poseidon_render::shadow::{self, *};

use super::{computed, no_setup, play, record, Op, Script};
use crate::dump::Dump;

pub const SHADOW: Op =
    Op { name: "render_shadow", extension: "bin", seeds, prepare: no_setup, run };

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut last = Mat4::IDENTITY;
    Ok(record(24, 40, |script, out| step(&mut last, script, out)))
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut last = Mat4::IDENTITY;
    play(data, out, |script, out| step(&mut last, script, out));
}

fn vector(script: &mut Script, size: f32) -> Vec3 {
    let [x, y, z] = script.floats(-size, size);
    Vec3::new(x, y, z)
}

fn direction(script: &mut Script) -> Vec3 {
    // There is a rule for vertical ones, and for those that nearly are.
    match script.choice(14) {
        0 => Vec3::new(0.0, -1.0, 0.0),
        1 => Vec3::new(0.0, 1.0, 0.0),
        2 => Vec3::new(0.0, 0.0, 1.0),
        3 => Vec3::new(1.0, 0.0, 0.0),
        4 | 5 => {
            let v = vector(script, 1.0);
            Vec3::new(v.x * 0.15, -1.0, v.z * 0.15)
        }
        _ => vector(script, 1.0),
    }
}

fn dump_vector(out: &mut Dump, key: &str, v: Vec3) {
    computed(out, key, &[v.x, v.y, v.z]);
}

fn dump_corners(out: &mut Dump, key: &str, corners: &Corners) {
    corners.iter().for_each(|&corner| dump_vector(out, key, corner));
}

fn dump_fit(out: &mut Dump, fit: &OrthoFit) {
    computed(out, "fit", &fit.proj.m);
    dump_vector(out, "min", fit.min);
    dump_vector(out, "max", fit.max);
}

fn camera(script: &mut Script) -> Camera {
    Camera {
        position: vector(script, 13000.0),
        forward: direction(script),
        right: direction(script),
        up: direction(script),
        tan_half_x: script.float(0.1, 1.5),
        tan_half_y: script.float(0.1, 1.5),
    }
}

fn step(last: &mut Mat4, script: &mut Script, out: &mut Dump) {
    let kind = script.choice(11);
    out.int("step", kind as i64);
    match kind {
        0 => {
            let (a, b, t) = (vector(script, 100.0), vector(script, 100.0), script.float(0.0, 1.0));
            computed(out, "numbers", &[a.dot(b), a.length()]);
            dump_vector(out, "cross", a.cross(b));
            dump_vector(out, "normalize", a.normalize());
            dump_vector(out, "lerp", a.lerp(b, t));
            dump_vector(out, "min", a.min(b));
            dump_vector(out, "max", a.max(b));
        }
        1 => {
            let m = Mat4 { m: script.floats(-3.0, 3.0) };
            let p = vector(script, 50.0);
            computed(out, "product", &(*last * m).m);
            computed(out, "inverse", &m.inverse().m);
            computed(out, "inverse of last", &last.inverse().m);
            let v = m.transform(Vec4 { x: p.x, y: p.y, z: p.z, w: script.float(-1.0, 1.0) });
            computed(out, "transform", &[v.x, v.y, v.z, v.w]);
            dump_vector(out, "point", last.transform_point(p));
            computed(out, "translate", &Mat4::translation(p).m);
            computed(out, "relative", &to_camera_relative(last, p).m);
            if script.flag() {
                *last = m;
            }
        }
        2 => {
            let (eye, center) = (vector(script, 1000.0), vector(script, 1000.0));
            let view = Mat4::look_at(eye, center, direction(script));
            let [l, r, b, t, n, f] = script.floats(-100.0, 100.0);
            let ortho = Mat4::ortho(l, r, b, t, n, f);
            let [angle, aspect] = script.floats(0.1, 3.0);
            let near = script.float(0.01, 2.0);
            let perspective = Mat4::perspective(angle, aspect, near, script.float(3.0, 5000.0));
            computed(out, "look at", &view.m);
            computed(out, "ortho", &ortho.m);
            computed(out, "perspective", &perspective.m);
            *last = if script.flag() { (perspective * view).inverse() } else { ortho * view };
            computed(out, "last", &last.m);
        }
        3 => {
            let near = script.float(0.01, 5.0);
            let far = script.float(1.0, 5000.0);
            let mut splits = vec![0.0; script.choice(12).max(1) + 1];
            cascade_splits(near, far, script.float(0.0, 1.0), &mut splits);
            computed(out, "splits", &splits);
            let depth = script.float(0.0, 1000.0);
            out.int("cascade", select_cascade(depth, &splits) as i64);
        }
        4 => {
            let corners = frustum_corners_ws(last);
            dump_corners(out, "corner", &corners);
            let [t0, t1] = script.floats(0.0, 1.0);
            let slice = slice_frustum(&corners, t0, t1);
            dump_corners(out, "slice", &slice);
            let sphere = frustum_bounding_sphere(&slice);
            dump_vector(out, "center", sphere.center);
            computed(out, "radius", &[sphere.radius]);
            let light = light(script);
            computed(out, "light", &compute_cascade_light_vp(last, t0, t1, &light).m);
        }
        5 => {
            let view = light_view(direction(script), direction(script));
            computed(out, "view", &view.m);
            let count = script.choice(10);
            let size = [0.0, 1e-3, 5.0, 300.0][script.choice(4)];
            let points: Vec<_> = (0..count).map(|_| vector(script, size)).collect();
            let fit = fit_ortho(&view, &points);
            dump_fit(out, &fit);
            dump_fit(out, &snap_to_texel_grid(&fit, script.int(-1, 4096)));
            let center = vector(script, 5000.0);
            let radius = script.float(0.0, 500.0);
            let resolution = script.int(-1, 4096);
            let pad = script.float(-10.0, 100.0);
            dump_fit(out, &fit_ortho_sphere(&view, center, radius, resolution, pad));
        }
        6 => {
            let (normal, light) = (direction(script), direction(script));
            let bias = shadow_bias(normal, light, script.float(0.0, 1.0));
            computed(out, "bias", &[bias.depth, bias.normal_offset]);
            dump_uv(out, last, vector(script, 1.0));
            dump_uv(out, last, vector(script, 100.0));
            let [u, v, depth] = script.floats(0.0, 1.0);
            dump_vector(out, "world", shadow_uv_to_world(last, u, v, depth));
        }
        7 => raster(last, script, out),
        8 => cascades(script, out),
        9 => {
            let camera = camera(script);
            let corners = camera_frustum_corners_world(
                &camera,
                script.float(0.05, 1.0),
                script.float(1.0, 900.0),
            );
            dump_corners(out, "corner", &corners);
            let [t0, t1] = script.floats(0.0, 1.0);
            let light = light(script);
            computed(out, "world", &cascade_light_vp_world(&corners, t0, t1, &light).m);
            let position = vector(script, 13000.0);
            computed(out, "stable", &cascade_light_vp_stable(&corners, t0, t1, &light, position).m);
            let radius = script.float(0.0, 200.0);
            computed(out, "omni", &omni_sphere_light_vp(position, radius, &light).m);
        }
        _ => {
            let [special, skip, alpha] = std::array::from_fn(|_| script.bits() as i32);
            let mode = match classify_shadow_caster(special, skip, alpha) {
                CasterMode::Skip => 0,
                CasterMode::Solid => 1,
                CasterMode::AlphaTest => 2,
            };
            out.int("mode", mode);
            let depth = script.float(0.0, 100.0);
            let far = script.float(0.0, 100.0);
            let band = script.float(-1.0, 100.0);
            computed(out, "blend", &[cascade_blend_weight(depth, far, band)]);
            computed(out, "fade", &[shadow_far_fade(depth, far, band)]);
        }
    }
}

fn light(script: &mut Script) -> LightFit {
    LightFit {
        sun_dir: direction(script),
        up: direction(script),
        resolution: script.int(-1, 4096),
        z_pad: script.float(-10.0, 100.0),
    }
}

fn dump_uv(out: &mut Dump, light_vp: &Mat4, p: Vec3) {
    let place = world_to_shadow_uv(light_vp, p);
    computed(out, "uv", &[place.u, place.v, place.depth]);
    out.int("in map", place.in_map);
}

fn raster(last: &mut Mat4, script: &mut Script, out: &mut Dump) {
    let size = [1.0, 10.0, 10.0, 200.0][script.choice(4)];
    let tris: Vec<_> = (0..script.choice(7))
        .map(|_| Tri { a: vector(script, size), b: vector(script, size), c: vector(script, size) })
        .collect();
    // Sometimes for other triangles than these.
    if script.choice(4) > 0 {
        let view = light_view(direction(script), direction(script));
        let points: Vec<_> = tris.iter().flat_map(|tri| [tri.a, tri.b, tri.c]).collect();
        *last = fit_ortho(&view, &points).proj * view;
    }
    let map = cpu_raster_depth(&tris, last, script.choice(66) as i32 - 1);
    out.int("width", map.width);
    out.int("height", map.height);
    map.depth.chunks(64).for_each(|row| computed(out, "depth", row));
    for _ in 0..6 {
        let p = vector(script, size);
        let bias = script.float(-0.01, 0.01);
        let radius = script.choice(8) as i32 - 2;
        computed(out, "light", &[shadow::sample_shadow(&map, last, p, bias, radius)]);
    }
}

fn cascades(script: &mut Script, out: &mut Dump) {
    let params = CascadeBuildParams {
        camera: camera(script),
        near: script.float(0.05, 1.0),
        far: script.float(1.0, 3000.0),
        sun_dir: direction(script),
        count: script.int(0, 6),
        distance_coef: script.float(0.0, 1.0),
        split_coef: script.float(0.0, 1.0),
        resolution: script.int(256, 4096),
        z_pad: script.float(0.0, 100.0),
        omni_count: script.int(-1, 5),
        omni_coef: script.floats(0.0, 0.5),
    };
    for set in [build_shadow_cascades_tiered(&params), build_shadow_cascades(&params)] {
        out.int("count", set.count);
        out.int("omni count", set.omni_count);
        set.cam_rel_vp.iter().for_each(|m| computed(out, "light", &m.m));
        computed(out, "splits", &set.split_view_dist);
        computed(out, "radii", &set.omni_radius);
        for _ in 0..4 {
            let [distance, depth] = script.floats(0.0, 1000.0);
            let radii = &set.omni_radius[..set.omni_count as usize];
            let splits = &set.split_view_dist[..set.count as usize];
            out.int("tier", select_shadow_tier(distance, depth, radii, splits) as i64);
        }
    }
}
