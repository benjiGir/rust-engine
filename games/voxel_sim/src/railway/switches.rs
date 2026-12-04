//! Les **aiguilleurs** : un levier posé près de la voie, qui dit aux trains où aller à
//! l'embranchement du tronçon le plus proche.
//!
//! - Un clic droit fait passer le choix au suivant ; accroupi, il verrouille ou déverrouille le
//!   levier contre les mains.
//! - Chaque signal reçu (au moment où il arrive) fait aussi passer au choix suivant, verrou ou pas.
//! - Si le tronçon le plus proche est sur une plaque tournante, il la fait tourner d'un cran.
//! - Un conducteur est prévenu de l'aiguillage qui l'attend et de la voie qu'il va prendre.
//!
//! Le choix n'est pas dans le levier mais dans l'entité du tronçon (voir `track_entity_with`) : il
//! se sauvegarde avec le chunk, et la carte des voies le retient pour les trains lointains. Le
//! levier, lui, garde son verrou et le dernier état du signal.

use engine_voxel::{
    BlockAccess, GridId, Switch, TRACK_SWITCH, TrackRun, TrackSection, received_power,
    track_entity_with, track_links, track_switch,
};
use glam::IVec3;

use super::{Railway, driving};
use crate::player::players::PlayerId;
use crate::server::VoxelServer;

/// Les drapeaux notés dans l'entité du levier.
const LOCKED: u8 = 1;
const POWERED: u8 = 2;
/// Jusqu'où un conducteur voit venir un embranchement, en blocs.
const AHEAD: f32 = 24.0;
/// Tous les combien de pas on regarde devant les conducteurs.
const LOOK: u64 = 15;

impl VoxelServer {
    /// La case est-elle un aiguilleur ?
    fn is_lever(&self, pos: IVec3) -> bool {
        let block = self.streamer().world().block(pos);
        self.registry.def(block).behavior.as_deref() == Some(TRACK_SWITCH)
    }

    fn lever_flags(&self, pos: IVec3) -> u8 {
        let streamer = self.streamer();
        let entity = streamer.block_entity(pos);
        entity.and_then(|e| e.data.first().copied()).unwrap_or(0)
    }

    fn set_lever_flags(&mut self, pos: IVec3, flags: u8) {
        let mut streamer = self.streamer_mut();
        if let Some(entity) = streamer.ensure_block_entity(pos) {
            entity.data = vec![flags];
        }
    }

    /// Le tronçon que commande le levier en `pos`.
    fn switched_track(&self, pos: IVec3) -> Option<IVec3> {
        let streamer = self.streamer();
        self.ecs
            .get_resource::<Railway>()?
            .atlas
            .platform(&streamer, pos)
    }

    /// Un clic droit sur un aiguilleur : le choix du tronçon le plus proche passe au suivant, sauf
    /// s'il est verrouillé.
    pub fn use_track_switch(&mut self) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        if !self.is_lever(hit.block_pos) {
            return false;
        }
        self.punch();
        if self.lever_flags(hit.block_pos) & LOCKED != 0 {
            self.toast("Aiguilleur verrouillé : accroupi, clic droit pour l'ouvrir");
            return true;
        }
        self.advance_lever(hit.block_pos);
        true
    }

    /// Accroupi, un clic droit sur un aiguilleur pose ou ôte son verrou.
    pub fn lock_track_switch(&mut self) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        if !self.is_lever(hit.block_pos) {
            return false;
        }
        self.punch();
        let flags = self.lever_flags(hit.block_pos) ^ LOCKED;
        self.set_lever_flags(hit.block_pos, flags);
        self.sound("core:place_metal");
        self.toast(if flags & LOCKED != 0 {
            "Aiguilleur verrouillé"
        } else {
            "Aiguilleur déverrouillé"
        });
        true
    }

    /// Le levier en `pos` a été posé ou un de ses voisins a changé : à l'arrivée d'un signal, il
    /// passe au choix suivant.
    pub(crate) fn watch_switch(&mut self, pos: IVec3) {
        if !self.is_lever(pos) {
            return;
        }
        let powered = received_power(&*self.streamer(), pos) > 0;
        let flags = self.lever_flags(pos);
        if powered == (flags & POWERED != 0) {
            return;
        }
        self.set_lever_flags(pos, flags ^ POWERED);
        if powered {
            self.advance_lever(pos);
        }
    }

    /// Fait passer au choix suivant l'embranchement que commande le levier en `pos`, et le dit.
    fn advance_lever(&mut self, pos: IVec3) {
        let Some(track) = self.switched_track(pos) else {
            self.toast("Aucune voie à portée de l'aiguilleur");
            return;
        };
        // Près d'une plaque tournante, il la fait tourner.
        if let Some(pivot) = self.turntable_under(track) {
            self.turn_and_tell(pivot, 1);
            return;
        }
        match self.turn_switch(track) {
            Some(now) => {
                self.sound("core:place_soft");
                self.toast(&format!("Aiguillage {}", now.label()));
            }
            None => self.toast("Cette voie n'est pas chargée"),
        }
    }

    /// Fait passer l'aiguillage du tronçon `track` au choix suivant, et dit lequel.
    pub(crate) fn turn_switch(&mut self, track: IVec3) -> Option<Switch> {
        let (links, now) = {
            let streamer = self.streamer();
            let entity = streamer.block_entity(track);
            (track_links(entity), track_switch(entity).cycled())
        };
        let entity = track_entity_with(&links, now);
        if !self.streamer_mut().set_block_entity(track, Some(entity)) {
            return None;
        }
        self.observe_track(track);
        Some(now)
    }

    /// De temps en temps : chaque conducteur qui roule apprend le prochain embranchement et la
    /// voie qu'il va y prendre, une fois, puis de nouveau si ce choix change.
    pub(crate) fn announce_forks(&mut self) {
        if !self.sim_step.is_multiple_of(LOOK) {
            return;
        }
        let drivers: Vec<(GridId, PlayerId)> = match self.ecs.get_resource::<Railway>() {
            Some(railway) => railway
                .drivers
                .iter()
                .map(|(&car, driver)| (car, driver.player))
                .collect(),
            None => return,
        };
        for (car, player) in drivers {
            let found = self.next_fork(car);
            let told = {
                let mut railway = self.ecs.resource_mut::<Railway>();
                match found {
                    Some(fork) => railway.announced.insert(player, fork) == Some(fork),
                    None => {
                        railway.announced.remove(&player);
                        true
                    }
                }
            };
            if let (false, Some((_, way))) = (told, found) {
                let acting = self.players.set_acting(Some(player));
                self.toast(&format!("Aiguillage devant : {}", way.label()));
                self.players.set_acting(acting);
            }
        }
    }

    /// Le premier embranchement devant le train de `car` qui roule, et la voie qu'il y prendra
    /// avec ce que tient son conducteur et ce que dit l'aiguillage.
    fn next_fork(&self, car: GridId) -> Option<(IVec3, Switch)> {
        let subs = self.mods.subgrids.borrow();
        let train = driving::train_of(&subs, car);
        let speed = driving::train_speed(&subs, &train);
        if speed == 0.0 {
            return None;
        }
        let &(leader, flipped) = if speed > 0.0 {
            train.cars.first()?
        } else {
            train.cars.last()?
        };
        let ahead = (speed > 0.0) != flipped;
        let (mut run, done) = subs.get(leader)?.borrow().rail.as_ref()?.head(ahead)?;
        let turn = {
            let railway = self.ecs.get_resource::<Railway>()?;
            let (_, steer) = railway.commands(&train);
            steer * (speed * railway.facing(&train)).signum()
        };
        let streamer = self.streamer();
        let sections = |cell| engine_voxel::section_at(&streamer, cell);
        let mut seen = -done;
        while seen < AHEAD {
            let ways = run.onward(&sections);
            if ways.len() > 1 {
                let taken = run.next(&sections, turn)?;
                let side = ways.iter().find(|way| way.run == taken)?.side;
                return Some((run.cell, way_name(&run, side, &sections)));
            }
            seen += run.length();
            run = ways.first().map(|way| way.run)?;
        }
        None
    }
}

/// Comment nommer la voie prise, qui part de `side` de côté.
fn way_name(run: &TrackRun, side: f32, sections: &dyn Fn(IVec3) -> Option<TrackSection>) -> Switch {
    let ways = run.onward(sections);
    let least = ways.iter().map(|w| w.side).fold(f32::MAX, f32::min);
    let most = ways.iter().map(|w| w.side).fold(f32::MIN, f32::max);
    if side < -0.5 && side <= least + 1e-3 {
        Switch::Left
    } else if side > 0.5 && side >= most - 1e-3 {
        Switch::Right
    } else {
        Switch::Straight
    }
}
