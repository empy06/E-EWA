//! The C++ unit tests for these files, and what the port adds. The comparison with C++ is in
//! `Difftest`.

use super::*;

fn fixture(name: &str) -> Vec<u8> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../tests/fixtures/");
    std::fs::read(format!("{dir}{name}")).unwrap()
}

fn decode_fixture(name: &str) -> Image {
    decode(&fixture(name), is_paa_name(name.as_bytes())).unwrap()
}

fn with_alphas(alphas: impl IntoIterator<Item = u8>) -> Vec<u8> {
    alphas.into_iter().flat_map(|alpha| [200, 200, 200, alpha]).collect()
}

fn classify(alphas: impl IntoIterator<Item = u8>) -> AlphaStats {
    classify_alpha(&with_alphas(alphas), ALPHA_THRESHOLD, ALPHA_THRESHOLD)
}

fn gradient(width: usize, height: usize) -> Image {
    let ramp = |at: usize, size: usize| (at * 255 / (size - 1).max(1)) as u8;
    let pixel = |i: usize| [ramp(i % width, width), ramp(i / width, height), 128, 255];
    Image { width, height, rgba: (0..width * height).flat_map(pixel).collect() }
}

/// Peak signal-to-noise ratio in dB.
fn psnr(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let square = |(&a, &b): (&u8, &u8)| (f64::from(a) - f64::from(b)).powi(2);
    let mean = a.iter().zip(b).map(square).sum::<f64>() / a.len() as f64;
    if mean == 0.0 {
        100.0
    } else {
        10.0 * (255.0 * 255.0 / mean).log10()
    }
}

#[test]
fn classifies_alpha() {
    let opaque = classify([255; 100]);
    assert_eq!((opaque.kind, opaque.min, opaque.max), (AlphaKind::Opaque, 255, 255));
    assert_eq!(opaque.partial, 0.0);

    let holes = classify((0..100).map(|i| if i < 30 { 0 } else { 255 }));
    assert_eq!(holes.kind, AlphaKind::Cutout);
    assert_eq!((holes.clear, holes.partial), (30.0, 0.0));

    let glass = classify([128; 100]);
    assert_eq!((glass.kind, glass.partial, glass.mean), (AlphaKind::Blend, 100.0, 128));

    let range = classify((0..100).map(|i| 85 + i % 35));
    assert_eq!((range.kind, range.min, range.max), (AlphaKind::Blend, 85, 119));

    let soft_edge = classify((0..1000).map(|i| match i {
        500 => 128,
        0..200 => 0,
        _ => 255,
    }));
    assert_eq!(soft_edge.kind, AlphaKind::Cutout);
    assert!(soft_edge.partial < 2.0);

    let few_holes = classify((0..1000).map(|i| if i < 10 { 0 } else { 255 }));
    assert_eq!(few_holes.kind, AlphaKind::Opaque);
    assert_eq!(classify([]).kind, AlphaKind::Opaque);
}

#[test]
fn classifies_textures() {
    let of_kind = |kind| AlphaStats { kind, ..AlphaStats::default() };
    let blend = of_kind(AlphaKind::Blend);
    let cutout = of_kind(AlphaKind::Cutout);
    assert_eq!(classify_texture_alpha(false, false, false, None), AlphaKind::Opaque);
    assert_eq!(classify_texture_alpha(false, true, false, None), AlphaKind::Cutout);
    assert_eq!(classify_texture_alpha(true, false, true, Some(&blend)), AlphaKind::Cutout);
    assert_eq!(classify_texture_alpha(true, true, true, None), AlphaKind::Cutout);
    assert_eq!(classify_texture_alpha(true, false, false, Some(&blend)), AlphaKind::Blend);
    assert_eq!(classify_texture_alpha(true, false, false, Some(&cutout)), AlphaKind::Cutout);
    assert_eq!(classify_texture_alpha(true, false, false, None), AlphaKind::Opaque);
}

#[test]
fn reads_and_decodes_the_fixtures() {
    for (name, format, size) in [
        ("paa/synthetic_ai88.paa", Format::Ai88, 64),
        ("paa/synthetic_argb4444.paa", Format::Argb4444, 32),
        ("paa/synthetic_dxt1.paa", Format::Dxt1, 64),
        ("paa/synthetic_dxt3.paa", Format::Dxt3, 64),
        ("paa/synthetic_dxt5.paa", Format::Dxt5, 32),
        ("pac/synthetic_default.pac", Format::Dxt5, 64),
        ("pac/synthetic_dark.pac", Format::Dxt5, 64),
    ] {
        let info = read_info(&fixture(name));
        assert!(info.is_valid(), "{name}");
        assert_eq!(info.format(), Some(format), "{name}");
        assert_eq!((info.width, info.height, info.palette_colors), (size, size, 0), "{name}");

        let size = usize::from(size);
        if matches!(format, Format::Ai88 | Format::Argb4444) {
            // These two contain unpacked pixels, as the engine used to write them.
            let error = DecodeError::Pixels { width: size, height: size };
            assert_eq!(decode(&fixture(name), true), Err(error), "{name}");
            continue;
        }
        let image = decode_fixture(name);
        assert_eq!((image.width, image.height), (size, size), "{name}");
        assert_eq!(image.rgba.len(), size * size * 4, "{name}");
        assert!(image.rgba.chunks_exact(4).any(|p| p[..3] != [0; 3]), "{name} is black");
        if format == Format::Dxt1 {
            assert!(image.rgba.chunks_exact(4).all(|p| p[3] == 0 || p[3] == 255));
            assert!(image.rgba.chunks_exact(4).any(|p| p[3] == 255));
        }
    }
}

#[test]
fn survives_what_the_fuzzer_found() {
    for name in ["dxt_oob", "lzw_overflow", "argb8888_oob"] {
        assert!(decode(&fixture(&format!("paa/fuzz_{name}.paa")), true).is_err(), "{name}");
    }
    assert!(!read_info(&[]).is_valid());
    assert_eq!(decode(&[], true), Err(DecodeError::Header));
}

#[test]
fn rejects_a_loop_of_tags() {
    // The size of the tag leads back to its start.
    let tag = [&[0x44, 0x44][..], b"GGATTAHW", &(-12i32).to_le_bytes()].concat();
    assert_eq!(decode(&tag, true), Err(DecodeError::Header));
}

#[test]
fn takes_the_loader_from_the_name() {
    assert!(is_paa_name(b"data\\sky.PaA"));
    assert!(!is_paa_name(b"data\\sky.pac"));
    assert!(!is_paa_name(b"paa"));
}

#[test]
fn computes_compressed_sizes() {
    assert_eq!(compressed_size(16, 16, true), 128);
    assert_eq!(compressed_size(4, 4, true), 8);
    assert_eq!(compressed_size(5, 5, true), 32);
    assert_eq!(compressed_size(16, 16, false), 256);
    assert_eq!(compressed_size(4, 4, false), 16);
}

#[test]
fn compression_keeps_the_picture() {
    for size in [16, 32] {
        let image = gradient(size, size);
        let dxt1 = compress_dxt1(&image.rgba, size, size);
        let dxt5 = compress_dxt5(&image.rgba, size, size);
        assert_eq!(dxt1.len(), compressed_size(size, size, true));
        assert_eq!(dxt5.len(), compressed_size(size, size, false));
        assert!(psnr(&image.rgba, &dxt::decompress(&dxt1, size, size, Format::Dxt1)) > 25.0);
        assert!(psnr(&image.rgba, &dxt::decompress(&dxt5, size, size, Format::Dxt5)) > 25.0);
    }

    let red = [255, 0, 0, 255].repeat(64);
    assert!(psnr(&red, &dxt::decompress(&compress_dxt1(&red, 8, 8), 8, 8, Format::Dxt1)) > 35.0);

    let texture = decode_fixture("paa/synthetic_dxt1.paa");
    let again = compress_dxt1(&texture.rgba, texture.width, texture.height);
    let again = dxt::decompress(&again, texture.width, texture.height, Format::Dxt1);
    assert!(psnr(&texture.rgba, &again) > 8.0);
}

#[test]
fn reads_back_what_it_writes() {
    let image = gradient(32, 32);
    for (format, quality) in
        [(Format::Dxt1, 25.0), (Format::Dxt3, 25.0), (Format::Dxt5, 25.0), (Format::Argb8888, 99.0)]
    {
        let file = encode(&image, format).unwrap();
        let info = read_info(&file);
        assert_eq!((info.width, info.height, info.format()), (32, 32, Some(format)));
        assert_eq!(info.mipmap_count, 6);
        let decoded = decode(&file, true).unwrap();
        assert_eq!((decoded.width, decoded.height), (32, 32));
        assert!(psnr(&image.rgba, &decoded.rgba) > quality, "{format:?}");
    }

    let original = decode_fixture("paa/synthetic_dxt1.paa");
    let file = encode(&original, Format::Dxt5).unwrap();
    assert_eq!(read_info(&file).format(), Some(Format::Dxt5));
    assert_eq!(decode(&file, true).unwrap().width, original.width);
}

#[test]
fn reads_back_16_bit_formats() {
    for (width, height) in [(2, 2), (4, 4), (6, 10), (16, 16), (64, 8), (10, 70), (256, 128)] {
        // Every byte value occurs, in alpha as well: the checksum depends on their sign.
        let pixel =
            |i: usize| [i * 7, i / width * 255 / height, i * i / 5, 255_usize.wrapping_sub(i * 3)];
        let rgba: Vec<u8> = (0..width * height).flat_map(pixel).map(|v| v as u8).collect();
        let image = Image { width, height, rgba };
        for (format, limit) in [(Format::Argb4444, 15), (Format::Argb1555, 7), (Format::Ai88, 15)] {
            let file = encode(&image, format).unwrap();
            assert_eq!(read_info(&file).format(), Some(format));
            let decoded = decode(&file, true).unwrap();
            assert_eq!((decoded.width, decoded.height), (width, height));
            for (want, got) in image.rgba.chunks(4).zip(decoded.rgba.chunks(4)) {
                let [r, g, b, a] = [0, 1, 2, 3].map(|c| i32::from(want[c]));
                let luma = (r * 77 + g * 150 + b * 29) >> 8;
                let want = if format == Format::Ai88 { [luma; 3] } else { [r, g, b] };
                let alpha = if format == Format::Argb1555 { a / 128 * 255 } else { a };
                let near = |want: i32, got: u8| (want - i32::from(got)).abs() <= limit;
                assert!(want.iter().zip(got).all(|(&w, &g)| near(w, g)) && near(alpha, got[3]));
            }
            // The decoder does not accept sides under 2 pixels, in any format.
            for level in (1..8).take_while(|level| width.min(height) >> level >= 2) {
                assert_eq!(decode_mip(&file, true, level).unwrap().width, width >> level);
            }
        }
    }
}

#[test]
fn rejects_what_cannot_be_written() {
    let empty = Image { width: 0, height: 0, rgba: Vec::new() };
    assert_eq!(encode(&empty, Format::Dxt1), Err(EncodeError::Image));
    let short = Image { rgba: vec![0; 12], ..gradient(2, 2) };
    assert_eq!(encode(&short, Format::Dxt1), Err(EncodeError::Image));
    for format in [Format::P8, Format::Dxt2, Format::Dxt4] {
        assert_eq!(encode(&gradient(4, 4), format), Err(EncodeError::Format));
    }
}

#[test]
fn makes_mipmaps() {
    let sizes: Vec<_> = mipmap::mipmaps(gradient(300, 5), 8)
        .iter()
        .map(|level| {
            assert_eq!(level.rgba.len(), level.width * level.height * 4);
            (level.width, level.height)
        })
        .collect();
    let expected = [(300, 5), (150, 2), (75, 1), (37, 1), (18, 1), (9, 1), (4, 1), (2, 1)];
    assert_eq!(sizes, expected);

    // An even colour stays as it is, and transparent texels do not darken their neighbours.
    let rgba = [[90, 160, 30, 255], [0, 0, 0, 0]].concat().repeat(32);
    let half = &mipmap::mipmaps(Image { width: 8, height: 8, rgba }, 2)[1];
    assert!(half.rgba.chunks_exact(4).all(|p| p[..3] == [90, 160, 30]), "{:?}", half.rgba);
}
