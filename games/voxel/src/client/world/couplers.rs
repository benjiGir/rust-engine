//! Les attelages à l'écran : une barre entre les deux bogies que chacun relie.

use engine_render::CubeInstance;
use engine_voxel::{BOGIE, SubGrid};
use glam::{IVec3, Vec3};

use crate::VoxelGame;

/// Au-delà, une barre ne se dessine plus.
const REACH: f32 = 128.0;
/// Sa hauteur sous le bas des blocs de bogie, et son épaisseur.
const DROP: f32 = 0.2;
const THICK: f32 = 0.16;

/// La case du bogie du bout `front` d'une voiture.
fn end_bogie(grid: &SubGrid, front: bool) -> Option<IVec3> {
    let registry = grid.world().registry();
    let toward = if front { grid.nose } else { -grid.nose };
    grid.cells()
        .filter(|&c| registry.def(grid.world().block(c)).behavior.as_deref() == Some(BOGIE))
        .max_by(|a, b| a.as_vec3().dot(toward).total_cmp(&b.as_vec3().dot(toward)))
}

/// La barre qui va de `from` à `to`.
fn bar(from: Vec3, to: Vec3, layer: u32) -> CubeInstance {
    cord(from, to, THICK, layer)
}

pub(super) fn cord(from: Vec3, to: Vec3, thick: f32, layer: u32) -> CubeInstance {
    let along = to - from;
    let flat = glam::Vec2::new(along.x, along.z).length();
    let size = Vec3::new(along.length(), thick, thick);
    CubeInstance::new((from + to) / 2.0, size, Vec3::ONE)
        .with_yaw(along.z.atan2(along.x))
        .with_swing(along.y.atan2(flat), 0.0)
        .with_surface([layer; 3], Vec3::ZERO, size.min(Vec3::ONE), false, 1.0)
}

/// L'épaisseur d'une corde, et la texture qui l'habille.
const ROPE: f32 = 0.08;
const ROPE_LAYER: &str = "core:oak_log";

impl VoxelGame {
    pub(crate) fn draw_ropes(&mut self, out: &mut Vec<CubeInstance>) {
        let view = &self.client.view;
        let eye = self.client.camera.position;
        let Some(layer) = self
            .client
            .registry
            .id(ROPE_LAYER)
            .map(|b| self.client.registry.def(b).face_textures[0])
        else {
            return;
        };
        let grids = view.entities.grids();
        let place = |id: u32, point: [f32; 3]| {
            let grid = grids.iter().find(|g| g.id.0 == id)?;
            Some(grid.to_world(Vec3::from_array(point)))
        };
        for &((id, point), (other, end)) in &view.ropes {
            let to = match other {
                Some(other) => place(other, end),
                None => Some(Vec3::from_array(end)),
            };
            let (Some(from), Some(to)) = (place(id, point), to) else {
                continue;
            };
            if from.distance(eye) > REACH {
                continue;
            }
            let middle = ((from + to) / 2.0).floor().as_ivec3();
            let (sky, block) = view.replica().world().light(middle);
            out.push(
                cord(from, to, ROPE, layer)
                    .with_light(f32::from(sky) / 15.0, f32::from(block) / 15.0),
            );
        }
    }

    pub(crate) fn draw_couplers(&mut self, out: &mut Vec<CubeInstance>) {
        let eye = self.client.camera.position;
        let view = &self.client.view;
        let grids = view.entities.grids();
        for coupling in &view.couplings {
            let tips = coupling.map(|(car, front)| {
                let grid = grids.iter().find(|g| g.id.0 == car)?;
                self.client.grid_meshes.auto_coupler_tip(grid, front)
            });
            if let [Some(a), Some(b)] = tips
                && a.distance_squared(b) < 0.40 * 0.40
            {
                continue;
            }
            let ends = coupling.map(|(car, front)| {
                let grid = grids.iter().find(|g| g.id.0 == car)?;
                let cell = end_bogie(grid, front)?;
                let under = cell.as_vec3() + Vec3::new(0.5, -DROP, 0.5);
                let layer = grid.world().registry().def(grid.world().block(cell));
                Some((grid.to_world(under), layer.face_textures[1]))
            });
            let [Some((from, layer)), Some((to, _))] = ends else {
                continue;
            };
            if from.distance(eye) > REACH {
                continue;
            }
            let (sky, block) = view
                .replica()
                .world()
                .light(((from + to) / 2.0 + Vec3::Y * 0.5).floor().as_ivec3());
            out.push(
                bar(from, to, layer).with_light(f32::from(sky) / 15.0, f32::from(block) / 15.0),
            );
        }
    }
}
