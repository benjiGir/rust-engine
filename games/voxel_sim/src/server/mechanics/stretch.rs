//! **Tendre une courroie** : accroupi, une courroie en main, un clic droit note le départ et un
//! second l'arrivée. Le jeu pose alors tous les segments d'un coup, pentes comprises
//! ([`engine_voxel::belt_band`]), et les retire de l'inventaire.

use engine_voxel::{BandError, BandSegment, BeltSlope, BlockId};
use glam::IVec3;

use crate::server::VoxelServer;

/// Ce qu'il faut savoir de la courroie tenue pour la tendre.
struct Held {
    item: engine_voxel::ItemId,
    reach: u32,
    flat: BlockId,
    up: BlockId,
    down: BlockId,
}

fn refusal(error: BandError) -> String {
    match error {
        BandError::SameColumn => "Courroie : l'arrivée doit être plus loin".to_string(),
        BandError::Diagonal => "Courroie : les deux bouts doivent être alignés".to_string(),
        BandError::TooSteep => "Courroie : au plus une case de dénivelé par case".to_string(),
        BandError::TooLong { reach } => format!("Courroie : {reach} segments au plus"),
    }
}

impl VoxelServer {
    fn held_belt(&self) -> Option<Held> {
        let item = self.players.me().inventory.selected_item()?;
        let flat = self.content.items.get(item).block?;
        let belt = self.registry.def(flat).belt.as_ref()?;
        let (up, down) = belt.ramps.as_ref()?;
        Some(Held {
            item,
            reach: belt.reach,
            flat,
            up: self.registry.id(up)?,
            down: self.registry.id(down)?,
        })
    }

    /// Un clic droit accroupi avec une courroie en main. `false` : ce n'en est pas une, ou rien
    /// n'est visé.
    pub fn use_belt_stretch(&mut self) -> bool {
        let Some(held) = self.held_belt() else {
            return false;
        };
        let Some(hit) = self.aim().hit else {
            return false;
        };
        if hit.normal == IVec3::ZERO {
            return false;
        }
        let end = hit.block_pos + hit.normal;
        let Some(start) = self.players.me().belt_start else {
            if !self.belt_fits(end) {
                self.toast("Courroie : cette case n'est pas libre");
                return true;
            }
            self.players.me_mut().belt_start = Some(end);
            self.toast("Courroie : départ noté. Accroupi, clic droit à l'arrivée");
            self.punch();
            return true;
        };
        if start == end {
            self.players.me_mut().belt_start = None;
            self.toast("Courroie : tracé abandonné");
            return true;
        }
        match engine_voxel::belt_band(start, end, held.reach) {
            Ok(band) => self.lay_belt(&held, &band),
            Err(error) => self.toast(&refusal(error)),
        }
        true
    }

    /// Peut-on poser un segment dans cette case ?
    fn belt_fits(&self, pos: IVec3) -> bool {
        let streamer = self.streamer();
        let block = streamer.world().block(pos);
        streamer.is_generated(engine_voxel::World::chunk_containing(pos.as_vec3()))
            && (block.is_air() || self.registry.def(block).liquid)
            && !self.mob_overlaps(pos)
            && !self
                .players
                .iter()
                .any(|p| crate::player::body(&self.ecs, p.entity).overlaps_block(pos))
    }

    fn lay_belt(&mut self, held: &Held, band: &[BandSegment]) {
        let needed = band.len() as u32;
        let owned = self.players.me().inventory.count(held.item);
        if owned < needed {
            self.toast(&format!(
                "Courroie : il en faut {needed}, vous en avez {owned}"
            ));
            return;
        }
        if band.iter().any(|segment| !self.belt_fits(segment.pos)) {
            self.toast("Courroie : quelque chose gêne sur le trajet");
            return;
        }
        let mut laid = 0;
        for segment in band {
            let base = match segment.slope {
                BeltSlope::Flat => held.flat,
                BeltSlope::Up => held.up,
                BeltSlope::Down => held.down,
            };
            let block = self.registry.variant(base, &[segment.turns]);
            if self.edit(segment.pos, block) {
                laid += 1;
            }
        }
        // Une case hors du monde refuse la pose : seul ce qui est posé est payé.
        let player = self.players.me_mut();
        player.inventory.remove(held.item, laid);
        player.belt_start = None;
        self.punch();
        self.sound("core:place_metal");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::inventory::ItemStack;
    use crate::server::boot::tests::headless;

    #[test]
    fn a_stretched_belt_takes_one_item_per_segment_and_refuses_when_short() {
        let mut server = headless();
        for _ in 0..2000 {
            server.stream_world();
            if server.streamer().is_idle() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let feet = crate::player::body(&server.ecs, server.players.entity()).position;
        let from = feet.floor().as_ivec3() + IVec3::new(4, 6, 0);
        let to = from + IVec3::new(5, 2, 0);
        for x in 0..=5 {
            for y in 0..=3 {
                server.edit(from + IVec3::new(x, y, 0), BlockId::AIR);
            }
        }
        let item = server
            .content
            .items
            .id("mecanique:belt")
            .expect("la courroie");
        let slot = server.players.me().inventory.selected;
        server.players.me_mut().inventory.slots[slot] = Some(ItemStack::new(item, 5));
        let band = engine_voxel::belt_band(from, to, 24).expect("un tracé");

        let held = server.held_belt().expect("une courroie à tendre");
        server.lay_belt(&held, &band);
        assert!(
            server.streamer().world().block(from).is_air(),
            "il en manque une"
        );
        assert_eq!(server.players.me().inventory.count(item), 5);

        server.players.me_mut().inventory.slots[slot] = Some(ItemStack::new(item, 8));
        server.lay_belt(&held, &band);
        assert_eq!(server.players.me().inventory.count(item), 2);
        let key = |pos| {
            let block = server.streamer().world().block(pos);
            server.registry.def(block).key.clone()
        };
        assert_eq!(key(from), "mecanique:belt[facing=east]");
        assert_eq!(
            key(from + IVec3::new(1, 1, 0)),
            "mecanique:belt_up[facing=east]"
        );
        assert_eq!(key(to), "mecanique:belt[facing=east]");
    }
}
