//! La fenêtre et les structures mobiles qu'elle vise : le bloc sous le regard, le repère dans
//! lequel partent les visées, et le contour qui suit un pont penché.

use crate::*;
use engine_voxel::{GridId, RayHit, SubGrid};
use voxel_sim::net::protocol::Aim;

impl VoxelGame {
    /// La structure `id` telle que la fenêtre la voit.
    pub(crate) fn seen_ship(&self, id: GridId) -> Option<&SubGrid> {
        self.client
            .view
            .entities
            .ships()
            .into_iter()
            .find_map(|(known, grid)| (known == id).then_some(grid))
    }

    /// Le bloc sous le regard, dans le monde ou sur une structure : le plus proche des deux
    /// (`client.target` ou `client.ship_target`, jamais les deux).
    pub(crate) fn refresh_target(&mut self) {
        let (eye, forward) = (self.client.camera.position, self.client.camera.forward());
        let reach = self.client.view.me.reach();
        let world = raycast(self.view_world(), eye, forward, reach);
        let mut best: Option<(GridId, RayHit)> = None;
        for (id, grid) in self.client.view.entities.ships() {
            let hit = raycast(
                grid.world(),
                grid.to_local(eye),
                grid.direction_to_local(forward),
                reach,
            );
            if let Some(hit) = hit
                && world.is_none_or(|w| hit.distance < w.distance)
                && best.is_none_or(|(_, b)| hit.distance < b.distance)
            {
                best = Some((id, hit));
            }
        }
        self.client.target = if best.is_some() { None } else { world };
        self.client.ship_target = best;
    }

    /// À quelle distance est le bloc visé, ou la portée s'il n'y en a pas.
    pub(crate) fn aimed_distance(&self) -> f32 {
        self.client
            .ship_target
            .map(|(_, hit)| hit)
            .or(self.client.target)
            .map_or(self.client.view.me.reach(), |hit| hit.distance)
    }

    /// Une visée partie de `eye`, donnée dans le repère du pont où l'on marche, sinon de la
    /// structure visée : elle a pu avancer quand le simulateur la lira.
    pub(crate) fn framed_aim(&self, eye: Vec3) -> Aim {
        let forward = self.client.camera.forward();
        let frame = self
            .client
            .body
            .deck()
            .map(|deck| deck.grid)
            .or(self.client.ship_target.map(|(id, _)| id));
        match frame.and_then(|id| Some((id, self.seen_ship(id)?))) {
            Some((id, grid)) => Aim {
                frame: Some(id),
                eye: grid.to_local(eye),
                forward: grid.direction_to_local(forward),
            },
            None => Aim {
                frame: None,
                eye,
                forward,
            },
        }
    }

    /// Le contour du bloc visé : sa boîte, et le repère où la lire s'il est sur une structure.
    pub(crate) fn target_outline(&self) -> (Option<engine_render::Aabb>, Option<glam::Mat4>) {
        let (eye, forward) = (self.client.camera.position, self.client.camera.forward());
        if let Some((id, hit)) = self.client.ship_target
            && let Some(grid) = self.seen_ship(id)
        {
            let point = grid.to_local(eye) + grid.direction_to_local(forward) * hit.distance;
            let (min, max) = grid.world().selection_bounds(hit.block_pos, point);
            let frame = glam::Mat4::from_rotation_translation(grid.attitude(), grid.position)
                * glam::Mat4::from_translation(-grid.pivot);
            return (Some(engine_render::Aabb::new(min, max)), Some(frame));
        }
        let aabb = self.client.target.map(|hit| {
            let point = eye + forward * hit.distance;
            let (min, max) = self.view_world().selection_bounds(hit.block_pos, point);
            engine_render::Aabb::new(min, max)
        });
        (aabb, None)
    }
}
