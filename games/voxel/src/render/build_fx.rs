//! Les chantiers vus par la fenêtre : l'aperçu translucide d'un bâtisseur et le jet de poussière
//! vers le bloc qu'il pose.

use std::collections::HashMap;
use std::sync::Arc;

use engine_render::CubeInstance;
use engine_voxel::{BlockId, BlockRegistry, Shape, World};
use glam::{IVec3, Vec3};
use voxel_sim::templates::Preview;

/// L'opacité d'un bloc d'aperçu.
const GHOST: f32 = 0.4;
/// La teinte d'un bloc d'aperçu dont la place est déjà prise.
const TAKEN: Vec3 = Vec3::new(1.0, 0.18, 0.12);
/// Au-delà, un aperçu n'est pas dessiné.
const REACH: f32 = 96.0;
/// Le plus de boîtes d'aperçu par image.
const LIMIT: usize = 12_000;
/// La durée d'un jet de poussière, en secondes.
const LIFE: f32 = 0.7;
const GRAINS: usize = 20;
const MAX_JETS: usize = 64;
const DUST: Vec3 = Vec3::new(0.95, 0.86, 0.62);

struct Jet {
    from: Vec3,
    to: Vec3,
    start: f32,
}

#[derive(Default)]
pub struct BuildFx {
    jets: Vec<Jet>,
    /// Les boîtes d'un bloc d'aperçu, autour de son centre.
    models: HashMap<BlockId, Vec<CubeInstance>>,
    registry: Option<Arc<BlockRegistry>>,
}

/// Les boîtes d'un bloc : les formes plates et les plantes deviennent des panneaux.
fn ghost(blocks: &BlockRegistry, id: BlockId) -> Vec<CubeInstance> {
    let def = blocks.def(id);
    let panel = |center: Vec3, size: Vec3| {
        CubeInstance::new(center, size, Vec3::ONE).with_surface(
            def.face_textures,
            Vec3::ZERO,
            Vec3::ONE,
            true,
            1.0,
        )
    };
    match def.shape {
        Shape::Flat | Shape::Rail => {
            vec![panel(Vec3::new(0.0, -0.47, 0.0), Vec3::new(1.0, 0.06, 1.0))]
        }
        Shape::Cross => vec![
            panel(Vec3::ZERO, Vec3::new(0.9, 1.0, 0.02)),
            panel(Vec3::ZERO, Vec3::new(0.02, 1.0, 0.9)),
        ],
        _ => crate::render::item_models::block_parts(def, Vec3::ZERO, blocks),
    }
}

/// Un écart fixe par grain : le jet n'est pas une ligne droite.
fn jitter(grain: usize) -> Vec3 {
    let n = grain as f32;
    Vec3::new((n * 12.9898).sin(), (n * 78.233).sin(), (n * 37.719).sin())
}

impl BuildFx {
    /// Un jet part du bâtisseur `from` vers le bloc `to`.
    pub fn dust(&mut self, from: IVec3, to: IVec3, now: f32) {
        if self.jets.len() >= MAX_JETS {
            self.jets.remove(0);
        }
        self.jets.push(Jet {
            from: from.as_vec3() + Vec3::new(0.5, 1.2, 0.5),
            to: to.as_vec3() + Vec3::splat(0.5),
            start: now,
        });
    }

    fn draw_jets(&mut self, now: f32, out: &mut Vec<CubeInstance>) {
        self.jets.retain(|jet| now - jet.start < LIFE);
        for jet in &self.jets {
            let progress = (now - jet.start) / LIFE;
            for grain in 0..GRAINS {
                // La tête du jet ; arrivée à 1, le grain s'éparpille autour du bloc.
                let head = progress * 1.6 - grain as f32 * 0.04;
                if head < 0.0 {
                    continue;
                }
                let center = if head < 1.0 {
                    jet.from.lerp(jet.to, head)
                        + jitter(grain) * 0.12
                        + Vec3::Y * (head * std::f32::consts::PI).sin() * 1.4
                } else {
                    jet.to + jitter(grain) * (0.5 + (head - 1.0) * 0.5)
                };
                let size = 0.12 + 0.025 * (grain % 4) as f32;
                let mut cube =
                    CubeInstance::new(center, Vec3::splat(size), DUST).with_light(1.0, 0.9);
                cube.opacity = 0.95 * (1.0 - progress * progress * progress);
                out.push(cube);
            }
        }
    }

    /// Les aperçus demandés et les jets en cours. Un bloc d'aperçu dont la place est prise par
    /// autre chose est teinté de rouge.
    pub fn draw(
        &mut self,
        previews: &[Preview],
        world: &World,
        eye: Vec3,
        now: f32,
        out: &mut Vec<CubeInstance>,
    ) {
        let registry = world.registry();
        if self
            .registry
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(old, registry))
        {
            self.models.clear();
            self.registry = Some(registry.clone());
        }
        let limit = out.len() + LIMIT;
        for &(at, block) in previews.iter().flat_map(|p| &p.cells) {
            if out.len() >= limit {
                break;
            }
            let at = IVec3::from_array(at);
            let center = at.as_vec3() + Vec3::splat(0.5);
            if center.distance_squared(eye) > REACH * REACH {
                continue;
            }
            let there = world.block(at);
            // Posé depuis le dernier envoi de l'aperçu : plus rien à montrer.
            if there.0 == block {
                continue;
            }
            let taken = !there.is_air() && !registry.def(there).liquid;
            // Un peu plus grand qu'un bloc en place pour se voir par-dessus, un peu plus petit
            // sinon.
            let scale = if taken { 1.02 } else { 0.96 };
            let block = BlockId(block);
            let parts = self
                .models
                .entry(block)
                .or_insert_with(|| ghost(registry, block));
            for part in parts.iter() {
                let mut cube = *part;
                cube.center = (center + Vec3::from_array(part.center) * scale).to_array();
                cube.size = (Vec3::from_array(part.size) * scale).to_array();
                cube.opacity = GHOST * part.opacity;
                cube.light = [1.0, 0.8];
                if taken {
                    cube.color = (Vec3::from_array(part.color) * TAKEN).to_array();
                }
                out.push(cube);
            }
        }
        self.draw_jets(now, out);
    }
}

impl crate::VoxelGame {
    pub(crate) fn draw_building(&mut self, out: &mut Vec<CubeInstance>) {
        self.client.build_fx.draw(
            &self.client.view.previews,
            self.client.view.world(),
            self.client.camera.position,
            self.client.renderer.time,
            out,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jet_of_dust_leaves_the_builder_and_fades_away() {
        let mut fx = BuildFx::default();
        fx.dust(IVec3::ZERO, IVec3::new(6, 0, 0), 10.0);
        let mut early = Vec::new();
        fx.draw_jets(10.05, &mut early);
        assert!(!early.is_empty());
        assert!(early.iter().all(|c| c.center[0] < 3.0), "près du bâtisseur");
        let mut late = Vec::new();
        fx.draw_jets(10.6, &mut late);
        assert!(late.iter().any(|c| c.center[0] > 5.0), "arrivé au bloc");
        let mut gone = Vec::new();
        fx.draw_jets(10.01 + LIFE, &mut gone);
        assert!(gone.is_empty() && fx.jets.is_empty());
    }
}
