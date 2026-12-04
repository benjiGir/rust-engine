//! La **sonde** (`probe: true`) et la commande `/veins` : dire quel gisement se trouve sous les
//! pieds, et où sont les plus proches. Les veines elles-mêmes sont dans
//! `engine_voxel::VeinField`.

use engine_voxel::{Vein, VeinField};
use glam::IVec3;

use crate::server::VoxelServer;
use crate::world::sound_ids::PROSPECT_PING;

/// Jusqu'où la sonde entend, en colonnes de chunks.
const REACH: i32 = 8;

impl VoxelServer {
    /// Un clic droit, la sonde en main.
    pub(crate) fn use_probe(&mut self) -> bool {
        let held = self.players.me().inventory.selected_item();
        if !held.is_some_and(|item| self.content.items.get(item).probe) {
            return false;
        }
        self.punch();
        let feet = crate::player::body(&self.ecs, self.players.entity())
            .position
            .floor()
            .as_ivec3();
        self.sound(PROSPECT_PING);
        let under = match self.veins.at(feet) {
            Some(vein) => format!("Sous vos pieds : {}", vein.name),
            None => match self.veins.around(feet, REACH).first() {
                Some(&(vein, at)) => format!("Rien ici. {}", located(vein, feet, at)),
                None => "Aucun gisement à portée de la sonde".to_string(),
            },
        };
        self.toast(&under);
        let report = self.veins_report(feet);
        self.chat(&report);
        true
    }

    /// La plus proche veine de chaque sorte autour de `from`, une par ligne.
    pub(crate) fn veins_report(&self, from: IVec3) -> String {
        let mut seen: Vec<&str> = Vec::new();
        let mut lines = Vec::new();
        if let Some(vein) = self.veins.at(from) {
            seen.push(&vein.key);
            lines.push(format!("{} : sous vos pieds", vein.name));
        }
        for (vein, at) in self.veins.around(from, REACH) {
            if VeinField::column_of(at) == VeinField::column_of(from) || seen.contains(&&*vein.key)
            {
                continue;
            }
            seen.push(&vein.key);
            lines.push(located(vein, from, at));
        }
        if lines.is_empty() {
            "Aucun gisement à portée".to_string()
        } else {
            lines.join("\n")
        }
    }
}

/// « Veine de fer : 48 blocs au nord-est (x 80, z -16) ».
fn located(vein: &Vein, from: IVec3, at: IVec3) -> String {
    let (dx, dz) = ((at.x - from.x) as f32, (at.z - from.z) as f32);
    let distance = dx.hypot(dz).round();
    format!(
        "{} : {distance} blocs {} (x {}, z {})",
        vein.name,
        direction(dx, dz),
        at.x,
        at.z
    )
}

/// Le nord est vers -z, l'est vers +x (comme la boussole).
fn direction(dx: f32, dz: f32) -> &'static str {
    const POINTS: [&str; 8] = [
        "au nord",
        "au nord-est",
        "à l'est",
        "au sud-est",
        "au sud",
        "au sud-ouest",
        "à l'ouest",
        "au nord-ouest",
    ];
    let degrees = dx.atan2(-dz).to_degrees().rem_euclid(360.0);
    POINTS[((degrees + 22.5) / 45.0) as usize % 8]
}

#[cfg(test)]
mod tests {
    use super::direction;

    #[test]
    fn directions_follow_the_compass() {
        assert_eq!(direction(0.0, -10.0), "au nord");
        assert_eq!(direction(10.0, 0.0), "à l'est");
        assert_eq!(direction(0.0, 10.0), "au sud");
        assert_eq!(direction(-10.0, 0.0), "à l'ouest");
        assert_eq!(direction(10.0, -10.0), "au nord-est");
        assert_eq!(direction(-1.0, -10.0), "au nord");
    }
}
