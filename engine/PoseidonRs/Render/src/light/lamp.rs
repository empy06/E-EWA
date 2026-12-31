//! `LightPoint` and `LightReflector` of `Lights.cpp`.

use poseidon_core::math::{inv_sqrt, Matrix4, Vector3};

use super::Material;
use crate::color::Color;

/// Up to 12 degrees from its direction, something is in the light of a reflector.
const MIN_INSIDE: f64 = 0.97814760073;
/// Up to 8 degrees, it is in full light.
const MAX_INSIDE: f64 = 0.99026806874;

/// A light with a position. This is what C++ calls a `LightDescription`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub position: Vector3,
    /// Only for a reflector.
    pub direction: Vector3,
    pub diffuse: Color,
    pub ambient: Color,
    /// The distance up to which it has full brightness. At ten times that it ends.
    pub start: f32,
    /// Whether it lights only a cone.
    pub is_reflector: bool,
}

impl Lamp {
    pub fn brightness(&self) -> f32 {
        self.diffuse.brightness() * self.start * self.start
    }

    /// `SortBrightness`: lamps that shine in all directions are more important.
    pub fn sort_brightness(&self) -> f32 {
        if self.is_reflector {
            self.brightness()
        } else {
            self.brightness() * 5.0
        }
    }

    /// `Compare`: 1 if this one is more important for something at `position` than the other one,
    /// -1 if it is less important.
    pub fn compare(&self, other: &Self, position: Vector3) -> i32 {
        let own = (position - self.position).square_size();
        let others = (position - other.position).square_size();
        let difference = others * self.sort_brightness() - own * other.sort_brightness();
        i32::from(difference > 0.0) - i32::from(difference < 0.0)
    }

    /// `Visible`: whether it lights something at `position`.
    pub fn reaches(&self, position: Vector3) -> bool {
        let distance2 = if self.is_reflector {
            position.distance2(self.position)
        } else {
            // C++ subtracts the position of a lamp that is no reflector twice.
            (self.position - (position - self.position)).square_size()
        };
        f64::from(self.brightness()) > 0.1 * f64::from(distance2)
    }

    /// `SetBrightness` of a reflector: the distance `start` for a brightness.
    pub fn reflector_start(diffuse: Color, brightness: f32) -> f32 {
        200.0 * inv_sqrt(diffuse.brightness() / brightness)
    }

    /// `FlareIntensity`: how much it dazzles a camera.
    pub fn flare_intensity(&self, camera: Vector3, camera_direction: Vector3) -> f32 {
        let position = camera - self.position;
        let Some(ray) = Ray::new(self, position) else {
            return 0.0;
        };
        let cos = (-camera_direction).dot(position) * ray.inv_size;
        if !self.is_reflector {
            ray.attenuation * cos
        } else if cos > 0.0 {
            // C++ divides by the distance once more, although this is an angle already.
            let cos = cos * ray.inv_size;
            ray.attenuation * ray.inside() * cos
        } else {
            0.0
        }
    }

    /// `SetMaterial` and `Prepare`: this lamp for a material, in the space of a model.
    pub fn prepare(&self, material: &Material, world_to_model: &Matrix4) -> PreparedLamp {
        let direction = world_to_model.rotate(self.direction).normalized();
        let position = world_to_model.transform(self.position);
        let (diffuse, ambient) = material.reflect(self.diffuse, self.ambient);
        PreparedLamp(Self { position, direction, diffuse, ambient, ..*self })
    }
}

/// A lamp whose colours already contain those of a material.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreparedLamp(pub Lamp);

impl PreparedLamp {
    /// `Apply`: the light at a point of the model.
    pub fn light(&self, position: Vector3, normal: Vector3) -> Color {
        let position = position - self.0.position;
        let Some(ray) = Ray::new(&self.0, position) else {
            return Color::BLACK;
        };
        let cos = position.dot(normal);
        if cos > 0.0 {
            let color = self.0.diffuse * (cos * ray.inv_size) + self.0.ambient;
            let inside = if self.0.is_reflector { ray.inside() } else { 1.0 };
            color * (ray.attenuation * inside)
        } else {
            self.0.ambient * ray.attenuation
        }
    }
}

/// The way from a lamp to something that it lights.
struct Ray {
    inv_size: f32,
    /// From 1 to 0.01.
    attenuation: f32,
    size2: f32,
    /// The square of the distance along the direction of the lamp.
    along2: f32,
}

impl Ray {
    /// `None` if there is no light at `position`, which is relative to the lamp.
    fn new(lamp: &Lamp, position: Vector3) -> Option<Self> {
        let start2 = lamp.start * lamp.start;
        let end2 = start2 * 100.0;
        let size2 = position.square_size();
        if size2 >= end2 {
            return None;
        }
        let along = position.dot(lamp.direction);
        let along2 = along * along;
        if lamp.is_reflector && (along <= 0.0 || along2 < cone(size2, MIN_INSIDE)) {
            return None;
        }
        let inv_size = inv_sqrt(size2);
        let attenuation = if size2 >= start2 { start2 * inv_size * inv_size } else { 1.0 };
        Some(Self { inv_size, attenuation, size2, along2 })
    }

    /// How much of the light a cone has here: 1 in the middle, 0 at its border.
    fn inside(&self) -> f32 {
        let (min, max) = (cone(self.size2, MIN_INSIDE), cone(self.size2, MAX_INSIDE));
        if self.along2 > max {
            1.0
        } else {
            (self.along2 - min) * (1.0 / (max - min))
        }
    }
}

/// [`Ray::along2`] at an angle with this cosine.
fn cone(size2: f32, cos: f64) -> f32 {
    (f64::from(size2) * (cos * cos)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAMP: Lamp = Lamp {
        position: Vector3::new(0.0, 0.0, 0.0),
        direction: Vector3::FORWARD,
        diffuse: Color::WHITE,
        ambient: Color::BLACK,
        start: 10.0,
        is_reflector: false,
    };
    const REFLECTOR: Lamp = Lamp { is_reflector: true, ..LAMP };

    fn light(lamp: &Lamp, position: Vector3) -> f32 {
        let lamp = lamp.prepare(&Material::normal(Color::WHITE), &Matrix4::IDENTITY);
        lamp.light(position, position.normalized()).r
    }

    #[test]
    fn distances() {
        let at = |distance| light(&LAMP, Vector3::UP * distance);
        assert!((at(5.0) - 1.0).abs() < 1e-5 && (at(20.0) - 0.25).abs() < 1e-5);
        assert_eq!(at(100.0), 0.0);
        let prepared = LAMP.prepare(&Material::normal(Color::WHITE), &Matrix4::IDENTITY);
        assert_eq!(prepared.light(Vector3::UP, -Vector3::UP).r, 0.0);
    }

    #[test]
    fn cones() {
        let at = |x| light(&REFLECTOR, Vector3::new(x, 0.0, 5.0));
        assert!((at(0.0) - 1.0).abs() < 1e-5);
        assert!(at(0.9) > 0.1 && at(0.9) < 0.9);
        assert_eq!((at(2.0), light(&REFLECTOR, -Vector3::FORWARD)), (0.0, 0.0));
    }

    #[test]
    fn flares() {
        let camera = Vector3::new(0.0, 0.0, 5.0);
        let intensity = |lamp: &Lamp, direction| lamp.flare_intensity(camera, direction);
        assert!((intensity(&LAMP, -Vector3::FORWARD) - 1.0).abs() < 1e-5);
        assert!((intensity(&REFLECTOR, -Vector3::FORWARD) - 0.2).abs() < 1e-5);
        assert_eq!(intensity(&REFLECTOR, Vector3::FORWARD), 0.0);
        assert_eq!(REFLECTOR.flare_intensity(-camera, Vector3::FORWARD), 0.0);
    }

    #[test]
    fn importance() {
        assert_eq!(LAMP.compare(&REFLECTOR, Vector3::UP), 1);
        assert_eq!(REFLECTOR.compare(&LAMP, Vector3::UP), -1);
        assert_eq!(LAMP.compare(&LAMP, Vector3::UP), 0);
        assert!(REFLECTOR.reaches(Vector3::UP * 30.0) && !REFLECTOR.reaches(Vector3::UP * 40.0));
        // 5 away, but as far as 15 for C++.
        let lamp = Lamp { position: Vector3::UP * 10.0, start: 1.0, ..LAMP };
        assert!(!lamp.reaches(Vector3::UP * 5.0));
        assert!(Lamp { is_reflector: true, start: 2.0, ..lamp }.reaches(Vector3::UP * 5.0));
    }

    #[test]
    fn reach() {
        assert!((Lamp::reflector_start(Color::WHITE, 1.0) - 200.0).abs() < 1e-3);
    }
}
