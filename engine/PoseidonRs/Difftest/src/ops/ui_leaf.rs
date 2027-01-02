//! Difftest op for `poseidon_ui` (`MainMenuLayout`, `PresentationRects`,
//! `ProgressBarWidget`, and `MeterWidget`).

use std::path::Path;

use poseidon_ui::{
    advance_meter_bar, calculate_main_menu_mods_placement, center_ratio_rect, logical_2d_rect,
    meter_bar_geom, parse_rect_kind, progress_fill_rect, progress_percent, rect_kind_name,
    resolve_rect, MainMenuControlRect, RectKind,
};

use super::{no_setup, Op};
use crate::dump::Dump;

pub const OPS: &[Op] = &[UI_LEAF];

pub const UI_LEAF: Op = Op { name: "ui_leaf", extension: "bin", seeds, prepare: no_setup, run };

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn read_u8(&mut self) -> Option<u8> {
        let &b = self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn read_i32(&mut self) -> Option<i32> {
        let slice = self.data.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(i32::from_le_bytes(slice.try_into().ok()?))
    }

    fn read_f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.read_i32()? as u32))
    }

    fn read_bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.read_i32()?;
        if len < 0 {
            return None;
        }
        let end = self.pos.checked_add(len as usize)?;
        let slice = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(slice)
    }

    fn read_rect(&mut self) -> Option<MainMenuControlRect> {
        let x = self.read_f32()?;
        let y = self.read_f32()?;
        let w = self.read_f32()?;
        let h = self.read_f32()?;
        let visible = self.read_u8()? != 0;
        Some(MainMenuControlRect { x, y, w, h, visible })
    }
}

fn push_u8(buf: &mut Vec<u8>, v: u8) {
    buf.push(v);
}

fn push_i32(buf: &mut Vec<u8>, v: i32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_bytes(buf: &mut Vec<u8>, s: &[u8]) {
    push_i32(buf, s.len() as i32);
    buf.extend_from_slice(s);
}

fn push_rect(buf: &mut Vec<u8>, r: &MainMenuControlRect) {
    push_f32(buf, r.x);
    push_f32(buf, r.y);
    push_f32(buf, r.w);
    push_f32(buf, r.h);
    push_u8(buf, u8::from(r.visible));
}

fn push_main_menu_seed(
    out: &mut Vec<Vec<u8>>,
    quit: MainMenuControlRect,
    foreground: &[MainMenuControlRect],
) {
    let mut b = Vec::new();
    push_u8(&mut b, 0);
    push_rect(&mut b, &quit);
    push_i32(&mut b, foreground.len() as i32);
    for ctrl in foreground {
        push_rect(&mut b, ctrl);
    }
    out.push(b);
}

fn push_presentation_seed(
    out: &mut Vec<Vec<u8>>,
    kind: i32,
    viewport: (i32, i32),
    target_ratio: f32,
    aspect: [f32; 4],
    name: &str,
) {
    let mut b = Vec::new();
    push_u8(&mut b, 1);
    push_i32(&mut b, kind);
    push_i32(&mut b, viewport.0);
    push_i32(&mut b, viewport.1);
    push_f32(&mut b, target_ratio);
    for v in aspect {
        push_f32(&mut b, v);
    }
    push_bytes(&mut b, name.as_bytes());
    out.push(b);
}

fn push_progress_seed(
    out: &mut Vec<Vec<u8>>,
    track_x: f32,
    track_y: f32,
    track_w: f32,
    track_h: f32,
    fraction: f32,
) {
    let mut b = Vec::new();
    push_u8(&mut b, 2);
    push_f32(&mut b, track_x);
    push_f32(&mut b, track_y);
    push_f32(&mut b, track_w);
    push_f32(&mut b, track_h);
    push_f32(&mut b, fraction);
    out.push(b);
}

fn push_meter_seed(
    out: &mut Vec<Vec<u8>>,
    track: [f32; 3],
    target01: f32,
    smooth: [f32; 2],
    norm: [f32; 2],
) {
    let mut b = Vec::new();
    push_u8(&mut b, 3);
    for v in track {
        push_f32(&mut b, v);
    }
    push_f32(&mut b, target01);
    for v in smooth {
        push_f32(&mut b, v);
    }
    for v in norm {
        push_f32(&mut b, v);
    }
    out.push(b);
}

fn seeds() -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();

    // MainMenuLayout cases.
    push_main_menu_seed(
        &mut out,
        MainMenuControlRect { x: 0.70, y: 0.80, w: 0.20, h: 0.05, visible: true },
        &[],
    );
    push_main_menu_seed(
        &mut out,
        MainMenuControlRect { x: 0.15, y: 0.80, w: 0.20, h: 0.05, visible: true },
        &[],
    );
    push_main_menu_seed(
        &mut out,
        MainMenuControlRect { x: 0.05, y: 0.80, w: 0.20, h: 0.05, visible: true },
        &[
            MainMenuControlRect { x: 0.05, y: 0.74, w: 0.20, h: 0.05, visible: false },
            MainMenuControlRect { x: 0.05, y: 0.74, w: 0.0, h: 0.05, visible: true },
            MainMenuControlRect { x: 0.05, y: 0.74, w: 0.20, h: 0.0, visible: true },
        ],
    );
    push_main_menu_seed(
        &mut out,
        MainMenuControlRect { x: 0.05, y: 0.80, w: 0.20, h: 0.05, visible: true },
        &[MainMenuControlRect { x: 0.10, y: 0.74, w: 0.10, h: 0.05, visible: true }],
    );
    push_main_menu_seed(
        &mut out,
        MainMenuControlRect { x: 0.05, y: 0.88, w: 0.20, h: 0.05, visible: true },
        &[MainMenuControlRect { x: 0.0, y: 0.70, w: 0.50, h: 0.25, visible: true }],
    );
    push_main_menu_seed(
        &mut out,
        MainMenuControlRect { x: 0.05, y: 0.10, w: 0.20, h: 0.50, visible: true },
        &[],
    );

    // PresentationRects cases.
    let pres_cases = [
        (0, 1920, 1080, 16.0 / 9.0, 0.0, 0.0, 1.0, 1.0, "PhysicalViewport"),
        (1, 1920, 1080, 4.0 / 3.0, 0.1, 0.2, 0.9, 0.8, "logical2dviewport"),
        (2, 3440, 1440, 0.0, 0.0, 0.0, 1.0, 1.0, "SAFE4X3"),
        (3, 1080, 1920, -1.0, 0.0, 0.0, 1.0, 1.0, "sAfE16x9"),
        (4, 0, 1080, 16.0 / 9.0, 0.0, 0.0, 1.0, 1.0, "Safe21x9"),
        (5, 1920, -5, 16.0 / 9.0, 0.0, 0.0, 1.0, 1.0, "hudsafe16x9"),
        (6, 2560, 1080, 21.0 / 9.0, 0.0, 0.0, 1.0, 1.0, "HudSafe21x9"),
        (7, 1280, 1024, 16.0 / 9.0, 0.0, 0.0, 1.0, 1.0, "TITLEsafe16x9"),
        (99, 1920, 1080, 1.5, 0.05, 0.05, 0.95, 0.95, "not_a_kind"),
    ];
    for &(kind, vw, vh, ratio, tlx, tly, brx, bry, name) in &pres_cases {
        push_presentation_seed(&mut out, kind, (vw, vh), ratio, [tlx, tly, brx, bry], name);
    }

    // ProgressBarWidget cases.
    for &(tx, ty, tw, th, frac) in &[
        (0.1, 0.2, 0.5, 0.05, -0.5),
        (0.1, 0.2, 0.5, 0.05, 0.0),
        (0.1, 0.2, 0.5, 0.05, 0.504),
        (0.1, 0.2, 0.5, 0.05, 0.505),
        (0.1, 0.2, 0.5, 0.05, 1.0),
        (0.1, 0.2, 0.5, 0.05, 2.5),
    ] {
        push_progress_seed(&mut out, tx, ty, tw, th, frac);
    }

    // MeterWidget cases.
    for &(tx, tw, pw, t01, lvl, pk, l01, p01) in &[
        (0.1, 0.8, 0.02, 1.0, 0.0, 0.0, 0.25, 0.25),
        (0.1, 0.8, 0.02, 0.0, 20.0, 50.0, 0.5, 0.5),
        (0.1, 0.8, 0.02, 0.0, 0.0, 0.3, -0.5, -0.5),
        (0.1, 0.8, 0.02, 2.0, 120.0, 10.0, 1.5, 1.5),
        (0.2, 0.6, 0.05, -0.3, 80.0, 90.0, 0.8, 0.99),
    ] {
        push_meter_seed(&mut out, [tx, tw, pw], t01, [lvl, pk], [l01, p01]);
    }

    Ok(out)
}

fn run(_: &Path, data: &[u8], out: &mut Dump) {
    let mut cur = Cursor { data, pos: 0 };
    let Some(tag) = cur.read_u8() else { return };
    match tag {
        0 => run_main_menu(&mut cur, out),
        1 => run_presentation(&mut cur, out),
        2 => run_progress(&mut cur, out),
        3 => run_meter(&mut cur, out),
        _ => {}
    }
}

fn run_main_menu(cur: &mut Cursor<'_>, out: &mut Dump) {
    let Some(quit) = cur.read_rect() else { return };
    let Some(count) = cur.read_i32() else { return };
    if !(0..=64).contains(&count) {
        return;
    }
    let mut fg = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let Some(r) = cur.read_rect() else { return };
        fg.push(r);
    }
    let p = calculate_main_menu_mods_placement(&quit, &fg);
    out.floats("placement", &[p.x, p.y, p.w, p.h]);
    out.int("right_align", i64::from(p.right_align));
}

fn run_presentation(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (
        Some(kind_i),
        Some(vw),
        Some(vh),
        Some(ratio),
        Some(tlx),
        Some(tly),
        Some(brx),
        Some(bry),
        Some(name_bytes),
    ) = (
        cur.read_i32(),
        cur.read_i32(),
        cur.read_i32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_bytes(),
    )
    else {
        return;
    };

    let kind = RectKind::from_i32(kind_i).unwrap_or(RectKind::PhysicalViewport);
    let r_log = logical_2d_rect(tlx, tly, brx, bry);
    let r_ctr = center_ratio_rect(ratio, vw, vh);
    let r_res = resolve_rect(kind, vw, vh, tlx, tly, brx, bry);
    out.floats("logical", &[r_log.x, r_log.y, r_log.w, r_log.h]);
    out.floats("center", &[r_ctr.x, r_ctr.y, r_ctr.w, r_ctr.h]);
    out.floats("resolve", &[r_res.x, r_res.y, r_res.w, r_res.h]);
    out.text("kind_name", rect_kind_name(kind).as_bytes());

    let parsed = std::str::from_utf8(name_bytes).ok().and_then(parse_rect_kind);
    out.int("parsed_ok", i64::from(parsed.is_some()));
    out.int("parsed_kind", parsed.map_or(-1, |k| k as i64));
}

fn run_progress(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(tx), Some(ty), Some(tw), Some(th), Some(frac)) =
        (cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32(), cur.read_f32())
    else {
        return;
    };
    let (x, y, w, h) = progress_fill_rect(tx, ty, tw, th, frac);
    out.floats("fill", &[x, y, w, h]);
    out.int("percent", i64::from(progress_percent(frac)));
}

fn run_meter(cur: &mut Cursor<'_>, out: &mut Dump) {
    let (Some(tx), Some(tw), Some(pw), Some(t01), Some(lvl), Some(pk), Some(l01), Some(p01)) = (
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
        cur.read_f32(),
    ) else {
        return;
    };
    if tx + tw - pw < tx {
        // C++ std::clamp precondition requires lo <= hi.
        return;
    }
    let (new_lvl, new_pk) = advance_meter_bar(t01, lvl, pk);
    let (fill_w, peak_x) = meter_bar_geom(tx, tw, pw, l01, p01);
    out.floats("advance", &[new_lvl, new_pk]);
    out.floats("geom", &[fill_w, peak_x]);
}
