//! Ce que le shader doit savoir des bords de l'eau : la distance à la berge pour l'écume du
//! rivage, et sur les côtés d'une chute sa hauteur de part et d'autre.

use glam::IVec3;

use super::{Face, Neighbourhood};
use crate::block::BlockId;

/// La berge se fait sentir jusqu'à cette distance, en blocs.
const SHORE_REACH: i32 = 3;
/// Le pied d'une chute blanchit l'eau sur cette hauteur, en blocs.
const FOOT_REACH: f32 = 4.0;
/// Au-delà de cette hauteur sous le sommet, une chute ne change plus d'aspect.
const MAX_FALL: i32 = 15;
const FULL: f32 = 127.0;

impl Neighbourhood {
    /// Pour chaque coin d'une face d'eau : la proximité (berge ou pied de chute, voir
    /// `FaceLook::shore`) et la hauteur sous le sommet de la chute (`FaceLook::descent`).
    pub(super) fn water_edges(&self, water: BlockId, p: IVec3, face: Face) -> ([u8; 4], [u8; 4]) {
        let (u, v) = face.tangents();
        let offsets = [IVec3::ZERO, u, u + v, v];
        if face.axis == 1 {
            let near = if face.positive {
                offsets.map(|o| self.shore_nearness(p.y, p.x + o.x, p.z + o.z))
            } else {
                [0; 4]
            };
            return (near, [0; 4]);
        }
        let above = (1..=MAX_FALL)
            .take_while(|&up| self.get(p + IVec3::Y * up) == water)
            .count() as i32;
        let below = (1..=FOOT_REACH as i32)
            .take_while(|&down| self.falling_at(water, p - IVec3::Y * down))
            .count() as i32;
        // Le bord d'une nappe d'un seul bloc n'est pas une chute.
        if above == 0 && below == 0 {
            return ([0; 4], [0; 4]);
        }
        let top = offsets.map(|o| o.y == 1);
        let near = top.map(|top| {
            let height = (below + i32::from(top)) as f32;
            ((1.0 - height / FOOT_REACH).max(0.0) * FULL).round() as u8
        });
        let descent = top.map(|top| (((above + i32::from(!top)).min(MAX_FALL)) * 8) as u8);
        (near, descent)
    }

    /// À quel point le coin (cx, cz) d'une lave est un front, de 0 à 255 : une nappe mince, ou
    /// qui s'avance dans le vide. C'est là qu'elle refroidit et se boursoufle.
    pub(super) fn lava_front(&self, lava: BlockId, y: i32, cx: i32, cz: i32) -> u8 {
        let thin = (super::FLUID_SURFACE - self.corner_height(lava, y, cx, cz)) / 0.6;
        let open = [(-1, -1), (0, -1), (-1, 0), (0, 0)]
            .into_iter()
            .filter(|&(dx, dz)| self.get(IVec3::new(cx + dx, y, cz + dz)).is_air())
            .count();
        ((thin.max(0.0) * 0.85 + open as f32 * 0.25).min(1.0) * 255.0).round() as u8
    }

    /// De l'eau avec de l'air à côté d'elle (comme les pieds de chute des particules).
    fn falling_at(&self, water: BlockId, p: IVec3) -> bool {
        self.get(p) == water
            && [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z]
                .into_iter()
                .any(|side| self.get(p + side).is_air())
    }

    /// Un bloc plein qui n'est pas un liquide (la lave est opaque, mais n'est pas sa propre rive).
    fn is_bank(&self, block: BlockId) -> bool {
        self.occludes(block) && !self.registry.def(block).liquid
    }

    /// La proximité de la berge au coin (cx, cz) de la surface de la couche `y` : 127 quand un
    /// bloc plein le touche, 0 à [`SHORE_REACH`] blocs et au-delà. Les quatre faces qui partagent
    /// le coin trouvent la même valeur.
    fn shore_nearness(&self, y: i32, cx: i32, cz: i32) -> u8 {
        let mut nearest = (SHORE_REACH * SHORE_REACH) as f32;
        for z in cz - SHORE_REACH..cz + SHORE_REACH {
            for x in cx - SHORE_REACH..cx + SHORE_REACH {
                // La distance du coin au carré de la case.
                let dx = (x - cx).max(cx - x - 1).max(0);
                let dz = (z - cz).max(cz - z - 1).max(0);
                let distance = (dx * dx + dz * dz) as f32;
                if distance < nearest && self.is_bank(self.get(IVec3::new(x, y, z))) {
                    nearest = distance;
                }
            }
        }
        ((1.0 - nearest.sqrt() / SHORE_REACH as f32) * FULL).round() as u8
    }
}

/// Les quatre coins d'une surface sont-ils presque pleins (leur descente en 1/255 de bloc) ?
/// Une coulée, elle, s'amincit bien plus que cela.
pub(super) fn resting(drops: [u8; 4]) -> bool {
    // De 0,10 à 0,43 bloc sous le haut : un bloc plein est à 0,125.
    drops.iter().all(|d| (26..=110).contains(d))
}

#[cfg(test)]
mod tests {
    use glam::IVec3;

    use crate::mesh::{FLAG_LAVA, FLAG_WATER, MeshVertex, Mesher, Neighbourhood};
    use crate::world::World;

    fn water_vertices(build: impl Fn(&mut World)) -> Vec<MeshVertex> {
        let mut world = World::new();
        build(&mut world);
        let hood = Neighbourhood::from_world(&world, IVec3::ZERO).unwrap();
        let mesh = Mesher::Binary.mesh(&hood);
        mesh.vertices
            .into_iter()
            .filter(|v| v.texture & FLAG_LAVA == FLAG_WATER)
            .collect()
    }

    #[test]
    fn the_surface_knows_how_far_the_bank_is() {
        let vertices = water_vertices(|world| {
            let water = world.registry().id("core:water").unwrap();
            let stone = world.registry().id("core:stone").unwrap();
            for x in 0..12 {
                for z in 0..12 {
                    world.set_block(IVec3::new(x, 3, z), stone);
                    let edge = x == 0 || x == 11 || z == 0 || z == 11;
                    world.set_block(IVec3::new(x, 4, z), if edge { stone } else { water });
                }
            }
        });
        let near = |x: f32, z: f32| {
            vertices
                .iter()
                .filter(|v| v.normal[1] > 0)
                .find(|v| v.local_position()[0] == x && v.local_position()[2] == z)
                .map(|v| v.normal[3])
        };
        assert_eq!(near(1.0, 5.0), Some(127));
        assert_eq!(near(2.0, 5.0), Some(85));
        assert_eq!(near(3.0, 5.0), Some(42));
    }

    #[test]
    fn open_lava_is_not_its_own_bank() {
        let mut world = World::new();
        let lava = world.registry().id("core:lava").unwrap();
        for x in 0..12 {
            for z in 0..12 {
                world.set_block(IVec3::new(x, 4, z), lava);
            }
        }
        let hood = Neighbourhood::from_world(&world, IVec3::ZERO).unwrap();
        let mesh = Mesher::Binary.mesh(&hood);
        let centre = mesh.vertices.iter().filter(|v| {
            let p = v.local_position();
            v.normal[1] > 0 && (3.0..=9.0).contains(&p[0]) && (3.0..=9.0).contains(&p[2])
        });
        assert!(centre.clone().count() > 0);
        assert!(
            centre
                .clone()
                .all(|v| v.normal[3] == 0 && v.position[3] == 1)
        );
    }

    #[test]
    fn a_lava_flow_cools_at_its_front_and_knows_its_fall() {
        let mut world = World::new();
        let lava = world.registry().id("core:lava").unwrap();
        let stone = world.registry().id("core:stone").unwrap();
        // Une nappe posée sur la pierre, ouverte à son bout, et une colonne qui tombe plus loin.
        for x in -1..10 {
            world.set_block(IVec3::new(x, 3, 4), stone);
            // Deux murets : la coulée n'est ouverte qu'à son bout.
            for z in [3, 5] {
                world.set_block(IVec3::new(x.min(7), 4, z), stone);
            }
        }
        world.set_block(IVec3::new(-1, 4, 4), stone);
        for x in 0..8 {
            world.set_block(IVec3::new(x, 4, 4), lava);
        }
        for y in 8..14 {
            world.set_block(IVec3::new(20, y, 4), lava);
        }
        let hood = Neighbourhood::from_world(&world, IVec3::ZERO).unwrap();
        let mesh = Mesher::Binary.mesh(&hood);
        let front = |x: f32| {
            mesh.vertices
                .iter()
                .filter(|v| v.normal[1] > 0 && v.texture & FLAG_LAVA == FLAG_LAVA)
                .filter(|v| v.local_position()[0] == x && v.local_position()[1] < 6.0)
                .map(|v| v.light[3])
                .max()
                .unwrap()
        };
        assert!(front(8.0) > 150, "le bout de la coulée fige");
        assert!(front(8.0) > front(0.0), "contre la source, elle reste vive");
        let descents = mesh
            .vertices
            .iter()
            .filter(|v| v.normal[0] > 0 && v.local_position()[0] == 21.0)
            .map(|v| (v.position[3] >> 1 & 127) / 8);
        assert_eq!(descents.max(), Some(6));
    }

    #[test]
    fn a_bumpy_lava_lake_stays_flat_to_the_shader_but_a_thin_flow_leans() {
        let normals = |amounts: [u16; 2]| {
            let mut world = World::new();
            let lava = world.registry().id("core:lava").unwrap();
            let stone = world.registry().id("core:stone").unwrap();
            for x in 0..10 {
                for z in 0..10 {
                    world.set_block(IVec3::new(x, 3, z), stone);
                    let edge = x == 0 || x == 9 || z == 0 || z == 9;
                    world.set_block(IVec3::new(x, 4, z), if edge { stone } else { lava });
                    if !edge {
                        let share = amounts[usize::from(x > 4)];
                        world.chunk_mut(IVec3::ZERO).set_fluid_amount(
                            x as usize,
                            4,
                            z as usize,
                            Some(share),
                        );
                    }
                }
            }
            let hood = Neighbourhood::from_world(&world, IVec3::ZERO).unwrap();
            Mesher::Binary
                .mesh(&hood)
                .vertices
                .into_iter()
                .filter(|v| v.texture & FLAG_LAVA == FLAG_LAVA && v.normal[1] > 0)
                .map(|v| v.normal[0])
                .collect::<Vec<_>>()
        };
        let full = crate::fluids::sim::FULL as u16;
        assert!(normals([full, full - full / 8]).iter().all(|&x| x == 0));
        assert!(normals([full / 2, full / 5]).iter().any(|&x| x != 0));
    }

    #[test]
    fn a_falling_column_knows_its_top_and_its_foot() {
        let vertices = water_vertices(|world| {
            let water = world.registry().id("core:water").unwrap();
            for y in 2..8 {
                world.set_block(IVec3::new(4, y, 4), water);
            }
        });
        let side = |y: f32| {
            vertices
                .iter()
                .filter(|v| v.normal[0] > 0 && (v.local_position()[1] - y).abs() < 0.1)
                .map(|v| ((v.position[3] >> 1 & 127) / 8, v.normal[3]))
                .next()
                .unwrap()
        };
        // Au pied : loin du sommet, tout blanc.
        assert_eq!(side(2.0), (6, 127));
        // En haut : au sommet, loin du pied.
        assert_eq!(side(7.2), (0, 0));
    }
}
