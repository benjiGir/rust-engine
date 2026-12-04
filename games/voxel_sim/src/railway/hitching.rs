//! La barre d'attelage : un clic droit sur la moitié d'une voiture attelle ce bout à la voiture
//! voisine, ou détache ce qui y est attelé.

use engine_voxel::{CarEnd, GridId, MAX_COUPLING, couple_cars, coupling_gap};
use glam::{IVec3, Vec3};

use super::driving;
use crate::net::player_view::NetCoupling;
use crate::server::VoxelServer;

impl VoxelServer {
    /// Les attelages de la dimension en cours, pour les fenêtres.
    pub(crate) fn net_couplings(&self) -> Vec<NetCoupling> {
        let subs = self.mods.subgrids.borrow();
        subs.couplings
            .iter()
            .map(|c| c.ends.map(|end| (end.car.0, end.front)))
            .collect()
    }

    /// Un clic droit sur une voiture avec la barre d'attelage en main.
    pub fn use_drawbar(&mut self) -> bool {
        let held = self.players.me().inventory.selected_item();
        if !held.is_some_and(|item| self.content.items.get(item).drawbar) {
            return false;
        }
        let Some((id, hit)) = self.ship_hit() else {
            return false;
        };
        let Some(end) = self.car_end(id, hit.block_pos) else {
            return false;
        };
        self.punch();
        match self.hitch(end) {
            Ok(message) => {
                self.sound("core:place_metal");
                self.toast(&message);
            }
            Err(message) => self.toast(&message),
        }
        true
    }

    /// Le bout de la voiture `id` du côté de la case `local` (`None` : pas une voiture).
    fn car_end(&self, id: GridId, local: IVec3) -> Option<CarEnd> {
        let subs = self.mods.subgrids.borrow();
        let grid = subs.get(id)?.borrow();
        grid.rail.as_ref()?;
        let along = (local.as_vec3() + Vec3::new(0.5, 0.0, 0.5) - grid.pivot).dot(grid.nose);
        Some(CarEnd {
            car: id,
            front: along >= 0.0,
        })
    }

    /// Détache ce bout s'il est attelé, sinon l'attelle à la voiture la plus proche de ce côté.
    pub fn hitch(&mut self, end: CarEnd) -> Result<String, String> {
        let shared = self.mods.subgrids.clone();
        let mut subs = shared.borrow_mut();
        let train = driving::train_of(&subs, end.car);
        if driving::train_speed(&subs, &train) != 0.0 {
            return Err("Arrête d'abord le train".to_string());
        }
        if subs.couplings.uncouple(end).is_some() {
            return Ok("Voitures détachées".to_string());
        }
        let found = {
            let streamer = self.streamer();
            let sections = |cell| engine_voxel::section_at(&streamer, cell);
            let car = subs.get(end.car).ok_or("voiture inconnue")?.borrow();
            subs.ids()
                .into_iter()
                .filter(|&other| train.place_of(other).is_none())
                .filter_map(|other| {
                    let grid = subs.get(other)?.borrow();
                    let gap = coupling_gap(&car, end.front, &grid, &sections)?;
                    Some((gap, other))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
        };
        let Some((_, other)) = found else {
            return Err(format!(
                "Aucune voiture à atteler de ce côté (ses bogies à {MAX_COUPLING} blocs au plus)"
            ));
        };
        let other_train = driving::train_of(&subs, other);
        if driving::train_speed(&subs, &other_train) != 0.0 {
            return Err("L'autre train roule encore".to_string());
        }
        drop(subs);
        let cars = self.join(end, other)?;
        Ok(format!("Voitures attelées : un train de {cars}"))
    }

    /// Attelle le bout `end` à la voiture `other`, sans rien bouger. Renvoie le nombre de voitures
    /// du train obtenu.
    pub(crate) fn join(&mut self, end: CarEnd, other: GridId) -> Result<usize, String> {
        let shared = self.mods.subgrids.clone();
        let mut subs = shared.borrow_mut();
        let train = driving::train_of(&subs, end.car);
        let other_train = driving::train_of(&subs, other);
        let scheduled = |cars: &engine_voxel::Consist| {
            self.ecs
                .get_resource::<super::Railway>()
                .is_some_and(|r| cars.cars.iter().any(|c| r.timetables.contains_key(&c.0.0)))
        };
        if scheduled(&train) && scheduled(&other_train) {
            return Err("Retire d'abord l'horaire d'un des deux trains".to_string());
        }
        let (front, reach) = {
            let streamer = self.streamer();
            let sections = |cell| engine_voxel::section_at(&streamer, cell);
            let mut first = subs.get(end.car).ok_or("voiture inconnue")?.borrow_mut();
            let mut second = subs.get(other).ok_or("voiture inconnue")?.borrow_mut();
            couple_cars(&mut first, end.front, &mut second, &sections)
                .ok_or("Ces voitures ne s'attellent pas ici")?
        };
        let facing = CarEnd { car: other, front };
        if !subs.couplings.couple(end, facing, reach) {
            return Err("Ce bout-là de l'autre voiture est déjà attelé".to_string());
        }
        let cars = subs.couplings.train(end.car).cars;
        drop(subs);
        // Un train n'a qu'un conducteur.
        let drivers: Vec<_> = self
            .ecs
            .get_resource::<super::Railway>()
            .map(|r| {
                cars.iter()
                    .filter_map(|c| r.drivers.get(&c.0).map(|d| d.player))
                    .collect()
            })
            .unwrap_or_default();
        for player in drivers.into_iter().skip(1) {
            self.release_controls(player);
        }
        Ok(cars.len())
    }
}
