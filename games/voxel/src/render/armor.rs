//! Plaques de l'explorateur, placées dans le repère du corps au repos.
use engine_voxel::{ArmorSlot, ItemId, ItemRegistry};
use glam::Vec3;
use voxel_sim::mobs::model::{Bone, MobPart};

pub fn layers(items: &ItemRegistry, worn: [Option<ItemId>; 4]) -> Vec<MobPart> {
    let mut parts = Vec::new();
    for (slot, id) in ArmorSlot::ALL.into_iter().zip(worn) {
        let Some(id) = id.filter(|id| (id.0 as usize) < items.len()) else {
            continue;
        };
        let item = items.get(id);
        if item.armor.is_none_or(|a| a.slot != slot) {
            continue;
        }
        let metal = Vec3::from_array(item.color);
        let edge = (metal * 1.85 + Vec3::splat(0.055)).min(Vec3::ONE);
        let dark = metal * 0.39;
        let trim = if item.key.starts_with("core:sapphire_") {
            Vec3::new(0.19, 0.85, 1.0)
        } else if item.key.starts_with("core:golden_") {
            Vec3::new(0.65, 0.035, 0.016)
        } else if metal.x > metal.z * 2.0 {
            Vec3::new(0.98, 0.65, 0.21)
        } else {
            Vec3::new(0.80, 0.40, 0.095)
        };
        let mut plate = |bone, offset, size, tint: Vec3| {
            parts.push(MobPart {
                offset,
                size,
                color: tint.into(),
                bone,
                pitch: 0.0,
                texture: None,
                cutout: false,
                texture_layer: 0,
            })
        };
        use Bone::*;
        match slot {
            ArmorSlot::Head => {
                // Calotte étagée et protège-joues, yeux et sourcils découverts.
                plate(Head, (-0.005, 1.843, 0.), (0.597, 0.21, 0.572), metal);
                plate(Head, (-0.024, 1.958, 0.), (0.427, 0.057, 0.434), edge);
                plate(Head, (-0.235, 1.65, 0.), (0.119, 0.274, 0.547), dark);
                plate(Head, (0.017, 1.753, 0.), (0.628, 0.046, 0.598), edge);
                plate(Head, (0.314, 1.837, 0.), (0.063, 0.181, 0.085), dark);
                plate(Head, (0.349, 1.842, 0.), (0.021, 0.091, 0.051), trim);
                if item.key == "core:iron_helmet" {
                    plate(Head, (-0.02, 1.982, 0.), (0.518, 0.07, 0.087), dark);
                    plate(Head, (-0.02, 2.018, 0.), (0.432, 0.023, 0.065), metal);
                }
                for s in [-1., 1.] {
                    match item.key.as_str() {
                        "core:golden_helmet" => {
                            plate(Head, (0.234, 1.954, 0.21 * s), (0.122, 0.16, 0.093), edge);
                            plate(Head, (0.251, 2.048, 0.21 * s), (0.073, 0.054, 0.06), metal);
                        }
                        "core:sapphire_helmet" => {
                            plate(
                                Head,
                                (-0.114, 1.824, 0.306 * s),
                                (0.229, 0.164, 0.077),
                                dark,
                            );
                            plate(
                                Head,
                                (-0.212, 1.914, 0.313 * s),
                                (0.176, 0.123, 0.067),
                                metal,
                            );
                            plate(
                                Head,
                                (-0.268, 1.994, 0.313 * s),
                                (0.095, 0.054, 0.046),
                                trim,
                            );
                        }
                        "core:copper_helmet" => {
                            plate(Head, (0.3, 1.85, 0.165 * s), (0.036, 0.042, 0.04), trim);
                        }
                        _ => {}
                    }
                    plate(Head, (0.019, 1.63, s * 0.252), (0.418, 0.229, 0.086), metal);
                    plate(Head, (0.215, 1.633, s * 0.218), (0.101, 0.205, 0.071), edge);
                    plate(Head, (0.027, 1.639, s * 0.299), (0.079, 0.075, 0.026), trim);
                }
            }
            ArmorSlot::Chest => {
                plate(Fixed, (0.038, 1.083, 0.), (0.36, 0.374, 0.51), dark);
                plate(Fixed, (0.228, 1.164, 0.), (0.067, 0.169, 0.521), metal);
                plate(Fixed, (0.226, 1.029, 0.), (0.055, 0.084, 0.474), metal);
                plate(Fixed, (0.222, 0.937, 0.), (0.042, 0.055, 0.418), edge);
                plate(Fixed, (0.267, 1.16, 0.), (0.032, 0.132, 0.132), dark);
                plate(Fixed, (0.288, 1.16, 0.), (0.019, 0.078, 0.078), trim);
                for s in [-1., 1.] {
                    let z = s * 0.392;
                    if item.key == "core:sapphire_chestplate" {
                        plate(UpperArm, (0., 1.43, s * 0.49), (0.18, 0.117, 0.085), metal);
                        plate(UpperArm, (0., 1.5, s * 0.49), (0.116, 0.047, 0.06), trim);
                    } else if item.key == "core:golden_chestplate" {
                        plate(UpperArm, (0., 1.297, s * 0.528), (0.25, 0.183, 0.071), edge);
                        plate(Fixed, (0.264, 1.188, s * 0.155), (0.016, 0.03, 0.16), edge);
                    }
                    plate(UpperArm, (0., 1.319, z), (0.333, 0.173, 0.271), metal);
                    plate(UpperArm, (0., 1.414, z), (0.237, 0.038, 0.209), edge);
                    plate(UpperArm, (0., 1.248, z), (0.347, 0.036, 0.29), dark);
                    plate(UpperArm, (0., 1.207, z), (0.282, 0.056, 0.253), edge);
                    plate(UpperArm, (0.171, 1.329, z), (0.02, 0.049, 0.053), trim);
                    plate(Forearm, (0., 0.93, s * 0.367), (0.203, 0.166, 0.208), metal);
                    plate(Forearm, (0., 0.863, s * 0.367), (0.214, 0.036, 0.215), edge);
                }
            }
            ArmorSlot::Legs => {
                for s in [-1., 1.] {
                    let z = 0.126 * s;
                    plate(Thigh, (0., 0.611, z), (0.285, 0.301, 0.246), metal);
                    plate(Thigh, (0., 0.717, z), (0.309, 0.05, 0.249), dark);
                    plate(Thigh, (0.139, 0.542, z), (0.03, 0.124, 0.185), edge);
                    plate(Shin, (0.113, 0.37, z), (0.109, 0.15, 0.226), dark);
                    plate(Shin, (0.162, 0.374, z), (0.04, 0.094, 0.156), metal);
                }
            }
            ArmorSlot::Feet => {
                for s in [-1., 1.] {
                    let z = 0.126 * s;
                    plate(Shin, (0., 0.202, z), (0.283, 0.222, 0.244), metal);
                    plate(Shin, (0., 0.289, z), (0.309, 0.041, 0.249), edge);
                    plate(Shin, (0.064, 0.101, z), (0.339, 0.122, 0.246), metal);
                    plate(Shin, (0.194, 0.103, z), (0.092, 0.109, 0.248), edge);
                    plate(Shin, (0.054, 0.029, z), (0.365, 0.065, 0.249), dark);
                }
            }
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_outfit_preserves_the_base_pose_and_uses_the_equipped_material() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let blocks = engine_voxel::BlockRegistry::load(&root.join("assets"), None).unwrap();
        let items = ItemRegistry::builtin(&blocks).unwrap();
        let chest = items.id("core:sapphire_chestplate").unwrap();
        let feet = items.id("core:golden_boots").unwrap();
        assert!(layers(&items, [None; 4]).is_empty());
        assert!(layers(&items, [Some(feet), None, None, None]).is_empty());
        let armor = layers(&items, [None, Some(chest), None, Some(feet)]);
        assert!(
            armor
                .iter()
                .any(|p| p.bone == Bone::UpperArm && p.color.2 > p.color.0)
        );
        assert!(
            armor
                .iter()
                .any(|p| p.bone == Bone::Shin && p.color.0 > p.color.2)
        );
        assert!(!armor.iter().any(|p| p.bone == Bone::Head));
        let body: Vec<MobPart> =
            ron::from_str(include_str!("../../../../assets/core/explorer.ron")).unwrap();
        let bare = crate::render::mobs::instances(&body, &[], 1., 0.9, 0.4, 1.2);
        let dressed: Vec<_> =
            crate::render::mobs::instances(&body, &armor, 1., 0.9, 0.4, 1.2).collect();
        assert_eq!(dressed.len(), body.len() + armor.len());
        for (a, b) in bare.zip(&dressed) {
            assert_eq!(a.center, b.center);
            assert_eq!(a.swing, b.swing);
        }
    }
}
