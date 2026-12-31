//! From the position of a stick to how much it does. Replaces `Input/ResponseCurve.hpp`.

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CurveType {
    #[default]
    Linear,
    Quadratic,
    Cubic,
    SCurve,
    Exponential,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ResponseCurve {
    pub kind: CurveType,
    /// Nothing happens below this.
    pub dead_zone: f32,
    /// The end is reached here.
    pub saturation: f32,
    /// For [`CurveType::Exponential`].
    pub exponent: f32,
    pub sensitivity: f32,
}

impl Default for ResponseCurve {
    fn default() -> Self {
        Self {
            kind: CurveType::Linear,
            dead_zone: 0.0,
            saturation: 1.0,
            exponent: 2.0,
            sensitivity: 1.0,
        }
    }
}

impl ResponseCurve {
    pub fn stick() -> Self {
        Self { dead_zone: 0.21, ..Self::default() }
    }

    pub fn trigger() -> Self {
        Self { dead_zone: 0.10, ..Self::default() }
    }

    pub fn flight_stick() -> Self {
        Self { kind: CurveType::Quadratic, dead_zone: 0.15, ..Self::default() }
    }

    /// From -1 to 1, as the result.
    pub fn apply(&self, position: f32) -> f32 {
        let value = position.clamp(-1.0, 1.0);
        let sign = if value >= 0.0 { 1.0 } else { -1.0 };
        let distance = if value >= 0.0 { value } else { -value };
        let range = self.saturation - self.dead_zone;
        if distance < self.dead_zone || range <= 0.0 {
            return 0.0;
        }
        let x = ((distance - self.dead_zone) / range).clamp(0.0, 1.0);
        let shaped = match self.kind {
            CurveType::Linear => x,
            CurveType::Quadratic => x * x,
            CurveType::Cubic => x * x * x,
            CurveType::SCurve => x * x * (3.0 - 2.0 * x),
            CurveType::Exponential => x.powf(self.exponent),
        };
        (sign * shaped * self.sensitivity).clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-5, "{a} is not {b}");
    }

    #[test]
    fn dead_zone_and_saturation() {
        let curve = ResponseCurve { dead_zone: 0.2, ..Default::default() };
        close(curve.apply(0.19), 0.0);
        close(curve.apply(0.6), 0.5);
        close(curve.apply(1.0), 1.0);
        let curve = ResponseCurve { saturation: 0.8, ..Default::default() };
        close(curve.apply(0.8), 1.0);
        let curve = ResponseCurve { dead_zone: 0.5, saturation: 0.5, ..Default::default() };
        close(curve.apply(1.0), 0.0);
    }

    #[test]
    fn shapes() {
        for (kind, half) in [
            (CurveType::Linear, 0.5),
            (CurveType::Quadratic, 0.25),
            (CurveType::Cubic, 0.125),
            (CurveType::SCurve, 0.5),
            (CurveType::Exponential, 0.125),
        ] {
            let curve = ResponseCurve { kind, exponent: 3.0, ..Default::default() };
            close(curve.apply(0.5), half);
            close(curve.apply(-0.5), -half);
            close(curve.apply(-2.0), -1.0);
        }
        let curve = ResponseCurve { sensitivity: 0.5, ..Default::default() };
        close(curve.apply(1.0), 0.5);
    }
}
