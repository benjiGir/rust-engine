//! Détails de visage et gestes des habitants, communs à la fenêtre et à la planche.
use std::sync::LazyLock;
use voxel_sim::mobs::model::{Bone, MobPart};

#[derive(Clone, Copy)]
pub enum Trade {
    Farmer,
    Smith,
    Merchant,
}

impl Trade {
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "core:farmer" => Some(Self::Farmer),
            "core:smith" => Some(Self::Smith),
            "core:merchant" => Some(Self::Merchant),
            _ => None,
        }
    }

    /// Une même entité garde son visage pour tous les spectateurs.
    pub fn features(self, id: u32) -> &'static [MobPart] {
        static FACES: LazyLock<[[Vec<MobPart>; 3]; 3]> = LazyLock::new(|| {
            [Trade::Farmer, Trade::Smith, Trade::Merchant]
                .map(|trade| std::array::from_fn(|index| trade.face(index)))
        });
        &FACES[self as usize][(id % 3) as usize]
    }

    fn face(self, index: usize) -> Vec<MobPart> {
        let mut face = Vec::new();
        let mut detail = |x, y, z, dx, dy, dz, color| {
            face.push(MobPart {
                offset: (x, y, z),
                size: (dx, dy, dz),
                color,
                bone: Bone::Head,
                pitch: 0.0,
                texture: None,
                cutout: false,
                texture_layer: 0,
            })
        };
        let hair = match self {
            Self::Farmer => (0.18, 0.049, 0.018),
            Self::Smith => (0.027, 0.019, 0.018),
            Self::Merchant => (0.75, 0.65, 0.53),
        };
        let iris = [
            (0.063, 0.026, 0.013),
            (0.035, 0.112, 0.086),
            (0.055, 0.088, 0.15),
        ][index];
        let glasses = index == 2 && !matches!(self, Self::Smith);
        for s in [-1., 1.] {
            let z = s * 0.107;
            let lift = if index == 1 && s > 0. { 0.028 } else { 0. };
            detail(0.238, 1.595, z, 0.017, 0.068, 0.09, (0.97, 0.87, 0.72));
            detail(0.25, 1.594, z * 0.92, 0.012, 0.069, 0.05, iris);
            detail(
                0.258,
                1.612,
                z * 0.92,
                0.006,
                0.016,
                0.016,
                (1., 0.96, 0.82),
            );
            detail(0.245, 1.659 + lift, z, 0.023, 0.028, 0.111, hair);
            if glasses {
                // Lunettes carrées, la monture laisse voir le regard.
                let rim = (0.24, 0.101, 0.037);
                for edge in [-1., 1.] {
                    detail(0.273, 1.594 + edge * 0.051, z, 0.013, 0.012, 0.132, rim);
                    detail(0.273, 1.594, z + edge * 0.062, 0.013, 0.101, 0.012, rim);
                }
                detail(0.144, 1.617, s * 0.235, 0.218, 0.014, 0.015, rim);
                detail(0.26, 1.617, s * 0.201, 0.034, 0.014, 0.079, rim);
            }
            if index == 2 && matches!(self, Self::Smith) {
                // Il porte déjà ses lunettes de forge sur le front.
                detail(
                    0.183,
                    1.601,
                    s * 0.235,
                    0.072,
                    0.151,
                    0.049,
                    (0.38, 0.32, 0.29),
                );
                detail(
                    0.047,
                    1.519,
                    s * 0.262,
                    0.043,
                    0.056,
                    0.029,
                    (0.84, 0.38, 0.09),
                );
            }
            if matches!(self, Self::Farmer) {
                for (y, d) in [(1.533, 0.144), (1.547, 0.177), (1.526, 0.192)] {
                    detail(0.237, y, d * s, 0.012, 0.013, 0.014, (0.45, 0.147, 0.055));
                }
                if index == 1 {
                    detail(0.254, 1.487, s * 0.051, 0.036, 0.036, 0.087, hair);
                }
            }
        }
        if glasses {
            detail(0.274, 1.60, 0., 0.015, 0.014, 0.087, (0.24, 0.101, 0.037));
        }
        if index == 1 {
            match self {
                Self::Smith => detail(0.278, 1.395, 0., 0.057, 0.117, 0.09, (0.31, 0.245, 0.22)),
                Self::Merchant => detail(0.233, 1.403, 0., 0.077, 0.103, 0.14, hair),
                Self::Farmer => {}
            }
        }
        face
    }

    /// Chaque période commence par une pause. Les gestes s'effacent pendant la marche.
    pub fn gesture(self, time: f32, phase: f32, stride: f32) -> f32 {
        let (period, duration, angle) = match self {
            Self::Farmer => (9.0, 2.0, 1.87),
            Self::Smith => (7.5, 2.4, 1.18),
            Self::Merchant => (6.5, 1.8, 1.52),
        };
        let u = ((time + phase).rem_euclid(period) / duration).min(1.0);
        let envelope = (std::f32::consts::PI * u).sin().powi(2);
        let motion = match self {
            Self::Farmer => 0.19 * (u * std::f32::consts::TAU * 3.).sin(),
            Self::Smith => 0.0,
            Self::Merchant => 0.32 * (u * std::f32::consts::TAU * 2.).sin(),
        };
        (angle + motion) * envelope * (1. - stride.clamp(0., 1.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use voxel_sim::mobs::MobRegistry;

    #[test]
    fn faces_follow_the_head_and_gestures_fade_on_the_move() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let assets = root.join("assets");
        let mut blocks = engine_voxel::BlockRegistry::load(&assets, None).unwrap();
        let mut registry = MobRegistry::load(&assets, &[], &blocks).unwrap();
        registry.bind_textures(&mut blocks);
        for key in ["core:farmer", "core:smith", "core:merchant"] {
            let trade = Trade::from_key(key).unwrap();
            let body = &registry.by_key(key).unwrap().parts;
            assert!(body.iter().any(|p| p.texture_layer != 0));
            for bone in [Bone::Thigh, Bone::Shin, Bone::UpperArm, Bone::Forearm] {
                for side in [true, false] {
                    assert!(
                        body.iter()
                            .any(|p| p.bone == bone && (p.offset.2 > 0.) == side)
                    );
                }
            }
            assert!(trade.gesture(1., 0., 0.) > 0.8);
            assert_eq!(trade.gesture(1., 0., 1.), 0.);
            for id in 0..3 {
                let face = trade.features(id);
                assert!(!face.is_empty());
                assert_ne!(face.len(), trade.features((id + 1) % 3).len());
                let posed = super::super::mobs::instances(body, face, 0., 0., 0.6, 0.);
                for piece in posed.skip(body.len()) {
                    assert_eq!(piece.yaw, 0.6);
                }
            }
        }
        assert!(Trade::from_key("core:cow").is_none());
    }
}
