//! Les projections de lave côté serveur : il tire les gerbes près des joueurs, les annonce, puis
//! applique ce que fait chaque paquet en retombant (le feu, la brûlure).

use engine_voxel::SpatterEvent;
use glam::Vec3;

use crate::components::Transform;
use crate::net::protocol::{Contact, ServerMsg};
use crate::player::drops::DroppedItem;
use crate::player::survival::DamageCause;
use crate::server::VoxelServer;

/// Ce que coûte un paquet reçu (en demi-cœurs), avant l'armure.
const HIT: f32 = 3.0;
/// Au-delà, un joueur ne reçoit pas la gerbe.
const SEEN: f32 = 48.0;

impl VoxelServer {
    /// Un pas des projections.
    pub fn throw_lava(&mut self, dt: f32) {
        let spots: Vec<_> = crate::mobs::player_spots(&self.ecs)
            .into_iter()
            .filter(|spot| spot.alive)
            .collect();
        let feet: Vec<Vec3> = spots.iter().map(|spot| spot.position).collect();
        let events = self.spatter.step(self.world.borrow().world(), dt, &feet);
        let mut thrown = Vec::new();
        let mut changed = Vec::new();
        for event in events {
            match event {
                SpatterEvent::Thrown(blob) => {
                    thrown.push((blob.position, blob.velocity, blob.radius));
                }
                SpatterEvent::Landed { block, free } => {
                    let mut streamer = self.world.borrow_mut();
                    let world = streamer.world();
                    if world.registry().def(world.block(block)).flammable {
                        self.fires.ignite(&mut streamer, free, &mut changed);
                    }
                }
                SpatterEvent::Struck { player } => {
                    let entity = spots[player].entity;
                    let Some(id) = self
                        .players
                        .iter()
                        .find(|p| p.entity == entity)
                        .map(|p| p.id)
                    else {
                        continue;
                    };
                    self.scorch(id);
                }
            }
        }
        for pos in changed {
            self.after_edit(pos);
        }
        if let Some(&(mouth, ..)) = thrown.first() {
            let watchers: Vec<_> = self
                .players
                .iter()
                .filter(|p| crate::player::eye(&self.ecs, p.entity, 1.0).distance(mouth) < SEEN)
                .map(|p| p.id)
                .collect();
            for id in watchers {
                self.replies.push((id, ServerMsg::Spatter(thrown.clone())));
            }
        }
    }

    /// Ce que la lave fait à ce qu'elle touche : l'eau qui la fige, les objets qui tombent dedans.
    /// Les contacts sont annoncés aux joueurs assez proches pour les voir.
    pub fn tend_contacts(&mut self) {
        let mut contacts: Vec<(Vec3, Contact)> = self
            .fluids
            .take_quenched()
            .into_iter()
            .map(|cell| (cell.as_vec3() + Vec3::splat(0.5), Contact::Quenched))
            .collect();
        let mut burnt = Vec::new();
        {
            let streamer = self.world.borrow();
            let world = streamer.world();
            self.ecs
                .query::<(&Transform, &DroppedItem)>()
                .for_each(|entity, (transform, _)| {
                    let def = world
                        .registry()
                        .def(world.block(transform.position.floor().as_ivec3()));
                    if def.liquid && def.fluid.as_deref() == Some("core:lava") {
                        burnt.push((entity, transform.position));
                    }
                });
        }
        for (entity, at) in burnt {
            self.ecs.despawn(entity);
            contacts.push((at, Contact::Burnt));
        }
        if contacts.is_empty() {
            return;
        }
        let watchers: Vec<_> = self
            .players
            .iter()
            .map(|p| (p.id, crate::player::eye(&self.ecs, p.entity, 1.0)))
            .collect();
        for (id, eye) in watchers {
            let near: Vec<_> = contacts
                .iter()
                .copied()
                .filter(|(at, _)| at.distance(eye) < SEEN)
                .collect();
            if !near.is_empty() {
                self.replies.push((id, ServerMsg::Contacts(near)));
            }
        }
    }

    /// Un paquet de lave frappe le joueur `id` : il perd de la vie et prend feu.
    fn scorch(&mut self, id: crate::player::players::PlayerId) {
        let before = self.players.set_acting(Some(id));
        if self.hurt_player(HIT, DamageCause::Lava).is_some() {
            let burn = self.survival.burn_time;
            self.players.me_mut().vitals.burning = burn;
        }
        self.players.set_acting(before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::boot::tests::headless;

    #[test]
    fn a_blob_of_lava_hurts_and_sets_alight() {
        let mut server = headless();
        let id = server.players.local_id();
        let entity = server.players.entity();
        let health = |s: &VoxelServer| {
            s.ecs
                .get::<crate::components::Health>(entity)
                .unwrap()
                .current
        };
        let before = health(&server);
        server.scorch(id);
        assert!(health(&server) < before);
        assert!(server.players.me_mut().vitals.burning > 0.0);
    }
}
