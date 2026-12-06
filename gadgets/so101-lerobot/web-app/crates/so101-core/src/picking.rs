//! Pure-Rust ray-OBB / ray-AABB picking math and click-vs-drag gesture classification.
//!
//! Zero Bevy or filesystem dependencies so all 3D mouse hover/click hit-testing
//! is deterministically unit-tested natively and runs identically in WASM.

use glam::{Quat, Vec2, Vec3};

/// Maximum pointer travel (logical pixels) between mouse-down and mouse-up to
/// classify a pointer interaction as an intentional click rather than an orbit drag.
pub const CLICK_MAX_DRAG_PX: f32 = 5.0;

/// 3D ray in world space (`origin + t * dir`, with unit-length `dir`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray3 {
    pub origin: Vec3,
    pub dir: Vec3,
}

impl Ray3 {
    /// Creates a ray, normalizing `dir`. Returns `None` if `dir` is near zero.
    pub fn new(origin: Vec3, dir: Vec3) -> Option<Self> {
        let len_sq = dir.length_squared();
        if len_sq < 1e-12 {
            return None;
        }
        Some(Self {
            origin,
            dir: dir / len_sq.sqrt(),
        })
    }

    /// Evaluates the point along the ray at parameter `t`.
    pub fn point_at(self, t: f32) -> Vec3 {
        self.origin + self.dir * t
    }
}

/// Axis-aligned bounding box in an object's local coordinate frame (Y-up meters).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalAabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl LocalAabb {
    pub const fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    pub fn from_arrays(min: [f32; 3], max: [f32; 3]) -> Self {
        Self {
            min: Vec3::from_array(min),
            max: Vec3::from_array(max),
        }
    }

    pub fn center(self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn size(self) -> Vec3 {
        self.max - self.min
    }

    /// Expands the box symmetrically by `pad` meters on every axis while enforcing
    /// a minimum picking thickness (`min_extent`) so thin flat items remain easy to hover.
    pub fn padded_for_picking(self, pad: f32, min_extent: f32) -> Self {
        let c = self.center();
        let half = (self.size() * 0.5 + Vec3::splat(pad)).max(Vec3::splat(min_extent * 0.5));
        Self {
            min: c - half,
            max: c + half,
        }
    }
}

/// Oriented bounding box in world space defined by a local AABB plus world TRS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldObb {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
    pub local_aabb: LocalAabb,
}

impl WorldObb {
    pub fn new(
        translation: Vec3,
        rotation: Quat,
        scale: Vec3,
        local_aabb: LocalAabb,
    ) -> Self {
        Self {
            translation,
            rotation: rotation.normalize(),
            scale,
            local_aabb,
        }
    }

    /// World-space center of this OBB.
    pub fn world_center(&self) -> Vec3 {
        self.translation + self.rotation * (self.local_aabb.center() * self.scale)
    }

    /// Approximate horizontal footprint radius on the XZ workbench plane.
    pub fn footprint_radius_xz(&self) -> f32 {
        let sz = (self.local_aabb.size() * self.scale).abs();
        (0.5 * (sz.x * sz.x + sz.z * sz.z).sqrt()).max(0.022)
    }
}

/// Result of a successful ray-box pick query.
#[derive(Clone, Debug, PartialEq)]
pub struct PickHit<T> {
    pub id: T,
    /// Distance along the normalized world ray (`>= 0.0`).
    pub distance: f32,
}

/// Exact slab intersection between an axis-aligned box and a ray in the same coordinate space.
///
/// Returns `Some(t)` for the nearest non-negative intersection parameter `t >= 0.0`.
pub fn ray_intersect_aabb(origin: Vec3, dir: Vec3, aabb: LocalAabb) -> Option<f32> {
    let mut t_min = 0.0_f32;
    let mut t_max = f32::INFINITY;

    let o = origin.to_array();
    let d = dir.to_array();
    let bmin = aabb.min.to_array();
    let bmax = aabb.max.to_array();

    for i in 0..3 {
        if d[i].abs() < 1e-8 {
            if o[i] < bmin[i] || o[i] > bmax[i] {
                return None;
            }
        } else {
            let inv_d = 1.0 / d[i];
            let mut t1 = (bmin[i] - o[i]) * inv_d;
            let mut t2 = (bmax[i] - o[i]) * inv_d;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_min = t_min.max(t1);
            t_max = t_max.min(t2);
            if t_max < t_min {
                return None;
            }
        }
    }

    if t_max < 0.0 {
        return None;
    }
    Some(t_min.max(0.0))
}

/// Exact ray-vs-OBB intersection obtained by transforming the world ray into the
/// OBB's local space (handling arbitrary translation, rotation, and positive non-uniform scale).
///
/// Because `(T * R * S) * (local_o + t * local_d) == ray.origin + t * ray.dir`,
/// the returned parameter `t` equals the true world-space distance along `ray.dir`.
pub fn ray_intersect_obb(ray: Ray3, obb: &WorldObb) -> Option<f32> {
    if obb.scale.x.abs() < 1e-6 || obb.scale.y.abs() < 1e-6 || obb.scale.z.abs() < 1e-6 {
        return None;
    }
    let inv_rot = obb.rotation.conjugate();
    let local_origin = (inv_rot * (ray.origin - obb.translation)) / obb.scale;
    let local_dir = (inv_rot * ray.dir) / obb.scale;
    ray_intersect_aabb(local_origin, local_dir, obb.local_aabb)
}

/// Finds the nearest intersected OBB along `ray` across all candidates.
pub fn pick_nearest_obb<T, I>(ray: Ray3, candidates: I) -> Option<PickHit<T>>
where
    I: IntoIterator<Item = (T, WorldObb)>,
{
    let mut best: Option<PickHit<T>> = None;
    for (id, obb) in candidates {
        if let Some(distance) = ray_intersect_obb(ray, &obb) {
            let replace = match &best {
                None => true,
                Some(prev) => distance < prev.distance,
            };
            if replace {
                best = Some(PickHit { id, distance });
            }
        }
    }
    best
}

/// Distinguishes an intentional mouse click from a camera orbit/pan drag.
pub fn is_click_gesture(press_pos: Vec2, release_pos: Vec2, max_drag_px: f32) -> bool {
    (release_pos - press_pos).length() < max_drag_px
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_4;

    use super::*;

    #[test]
    fn ray_hits_and_misses_axis_aligned_box() {
        let aabb = LocalAabb::from_arrays([-0.05, 0.0, -0.05], [0.05, 0.10, 0.05]);
        let ray_hit = Ray3::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.0, -1.0, 0.0)).unwrap();
        let t = ray_intersect_aabb(ray_hit.origin, ray_hit.dir, aabb).expect("should hit top");
        assert!((t - 0.40).abs() < 1e-5, "expected t=0.40, got {t}");

        let ray_miss = Ray3::new(Vec3::new(0.20, 0.5, 0.0), Vec3::new(0.0, -1.0, 0.0)).unwrap();
        assert!(ray_intersect_aabb(ray_miss.origin, ray_miss.dir, aabb).is_none());

        // Ray pointing away from box must not hit
        let ray_back = Ray3::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.0, 1.0, 0.0)).unwrap();
        assert!(ray_intersect_aabb(ray_back.origin, ray_back.dir, aabb).is_none());
    }

    #[test]
    fn ray_obb_respects_rotation_and_non_uniform_scale() {
        // Long thin bar along local X: [-0.10..0.10] x [0..0.02] x [-0.01..0.01]
        let aabb = LocalAabb::from_arrays([-0.10, 0.0, -0.01], [0.10, 0.02, 0.01]);
        // Rotated 45 degrees around Y so the bar lies along the X = -Z diagonal
        let obb = WorldObb::new(
            Vec3::new(0.30, 0.0, -0.20),
            Quat::from_rotation_y(FRAC_PI_4),
            Vec3::new(1.5, 2.0, 1.0),
            aabb,
        );

        // Point at local (0.08, 0.01, 0.0) in world space should hit cleanly
        let world_pt = obb.translation + obb.rotation * (Vec3::new(0.08, 0.01, 0.0) * obb.scale);
        let ray_on_bar = Ray3::new(world_pt + Vec3::new(0.0, 0.50, 0.0), -Vec3::Y).unwrap();
        let t = ray_intersect_obb(ray_on_bar, &obb).expect("rotated bar should be hit");
        // Top of scaled box is at y = 0.02 * 2.0 = 0.04, ray starts at y = 0.02 + 0.50 = 0.52 -> t = 0.48
        assert!((t - 0.48).abs() < 1e-4, "expected t=0.48, got {t}");

        // Point off the rotated diagonal (would have hit an unrotated axis-aligned bounding box!) must miss
        let ray_off_bar = Ray3::new(Vec3::new(0.30 + 0.08, 0.50, -0.20 + 0.08), -Vec3::Y).unwrap();
        assert!(ray_intersect_obb(ray_off_bar, &obb).is_none());
    }

    #[test]
    fn pick_nearest_obb_sorts_by_closest_world_distance() {
        let unit = LocalAabb::from_arrays([-0.05, -0.05, -0.05], [0.05, 0.05, 0.05]);
        let far = WorldObb::new(Vec3::new(0.0, 0.0, -0.60), Quat::IDENTITY, Vec3::ONE, unit);
        let near = WorldObb::new(Vec3::new(0.0, 0.0, -0.25), Quat::IDENTITY, Vec3::ONE, unit);
        let side = WorldObb::new(Vec3::new(0.40, 0.0, -0.10), Quat::IDENTITY, Vec3::ONE, unit);

        let ray = Ray3::new(Vec3::new(0.0, 0.0, 0.20), -Vec3::Z).unwrap();
        let hit = pick_nearest_obb(ray, [("far", far), ("side", side), ("near", near)])
            .expect("should hit near box");
        assert_eq!(hit.id, "near");
        assert!((hit.distance - 0.40).abs() < 1e-5);
    }

    #[test]
    fn click_vs_drag_threshold_behaves_strictly() {
        assert!(is_click_gesture(Vec2::new(100.0, 200.0), Vec2::new(102.5, 201.5), CLICK_MAX_DRAG_PX));
        assert!(!is_click_gesture(Vec2::new(100.0, 200.0), Vec2::new(105.0, 200.0), CLICK_MAX_DRAG_PX));
        assert!(!is_click_gesture(Vec2::new(100.0, 200.0), Vec2::new(112.0, 208.0), CLICK_MAX_DRAG_PX));
    }
}
