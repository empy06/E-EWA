//! Alpha classification: does a texture need the back-to-front blend pass?

/// Default percentage of texels above which clear or partial alpha counts. Below it the texels
/// are taken for antialiased edges.
pub const ALPHA_THRESHOLD: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlphaKind {
    Opaque,
    /// Fully transparent holes, for the alpha test. Still writes depth.
    Cutout,
    /// Partial alpha. Must be drawn back to front.
    Blend,
}

impl AlphaKind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Opaque => "OPAQUE",
            Self::Cutout => "CUTOUT (alpha-test - fully-transparent holes)",
            Self::Blend => "BLEND (translucent - partial alpha)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlphaStats {
    pub kind: AlphaKind,
    pub min: u8,
    pub max: u8,
    pub mean: u8,
    /// Percentages of texels with alpha 0, 255 and in between.
    pub clear: f64,
    pub opaque: f64,
    pub partial: f64,
}

impl Default for AlphaStats {
    fn default() -> Self {
        Self {
            kind: AlphaKind::Opaque,
            min: 255,
            max: 255,
            mean: 255,
            clear: 0.0,
            opaque: 100.0,
            partial: 0.0,
        }
    }
}

/// Classify the alpha channel of an RGBA8888 buffer. An empty one is opaque.
pub fn classify_alpha(rgba: &[u8], partial_threshold: f64, clear_threshold: f64) -> AlphaStats {
    let mut histogram = [0u64; 256];
    for texel in rgba.chunks_exact(4) {
        histogram[usize::from(texel[3])] += 1;
    }
    let count: u64 = histogram.iter().sum();
    let Some(min) = histogram.iter().position(|&n| n > 0) else { return AlphaStats::default() };
    let max = histogram.iter().rposition(|&n| n > 0).unwrap_or(min);
    let sum: u64 = histogram.iter().zip(0u64..).map(|(n, alpha)| n * alpha).sum();
    let percent = |n: u64| 100.0 * n as f64 / count as f64;
    let (clear, opaque) = (histogram[0], histogram[255]);
    let partial = percent(count - clear - opaque);
    let clear = percent(clear);
    AlphaStats {
        kind: if partial >= partial_threshold {
            AlphaKind::Blend
        } else if clear >= clear_threshold {
            AlphaKind::Cutout
        } else {
            AlphaKind::Opaque
        },
        min: min as u8,
        max: max as u8,
        mean: (sum / count) as u8,
        clear,
        opaque: percent(opaque),
        partial,
    }
}

/// Classify a texture from its header flags. Only a format with several alpha bits needs
/// `decoded`, the result of [`classify_alpha`]; without it such a texture counts as opaque.
pub fn classify_texture_alpha(
    has_alpha: bool,
    is_chroma_key: bool,
    one_bit_alpha: bool,
    decoded: Option<&AlphaStats>,
) -> AlphaKind {
    match (has_alpha, decoded) {
        (false, _) if is_chroma_key => AlphaKind::Cutout,
        (false, _) => AlphaKind::Opaque,
        (true, _) if one_bit_alpha => AlphaKind::Cutout,
        (true, Some(stats)) => stats.kind,
        (true, None) => AlphaKind::Opaque,
    }
}
