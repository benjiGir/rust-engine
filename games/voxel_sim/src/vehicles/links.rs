//! Les liens à bord : le treuil et sa corde, le pivot et son bras (la physique est dans
//! `engine_voxel/src/motion/link.rs`).

use engine_voxel::{GridId, LinkEnd, LinkKind, REEL_STEP, SWIVEL_STEP};
use glam::{IVec3, Vec3};

use crate::net::player_view::NetRope;
use crate::server::VoxelServer;

impl VoxelServer {
    /// Un clic droit sur un treuil : la corde prend ce qui est dessous, puis s'enroule ; accroupi,
    /// elle se déroule, et se décroche quand elle est molle.
    pub(crate) fn use_winch(&mut self, id: GridId, cell: IVec3, sneaking: bool) {
        let shared = self.mods.subgrids.clone();
        let linked = shared.borrow().links.at(id, cell).is_some();
        let message = if !linked {
            let cast = {
                let streamer = self.streamer();
                shared.borrow_mut().cast_rope(id, cell, streamer.world())
            };
            match cast.map(|link| link.other()) {
                Some(Some(_)) => "La corde a pris la structure du dessous".to_string(),
                Some(None) => "La corde est amarrée au sol".to_string(),
                None => "Rien à prendre sous le treuil".to_string(),
            }
        } else if sneaking && shared.borrow().rope_is_slack(id, cell) {
            shared.borrow_mut().unlink(id, cell);
            "Corde décrochée".to_string()
        } else {
            let delta = if sneaking { REEL_STEP } else { -REEL_STEP };
            match shared.borrow_mut().reel(id, cell, delta) {
                Some(length) => format!("Corde : {length:.0} blocs"),
                None => return,
            }
        };
        self.toast(&message);
    }

    /// Un clic droit sur un pivot : ce qui est bâti dessus devient un bras, puis tourne d'un
    /// huitième de tour (dans l'autre sens accroupi).
    pub(crate) fn use_swivel(&mut self, id: GridId, cell: IVec3, sneaking: bool) {
        let shared = self.mods.subgrids.clone();
        if shared.borrow().links.at(id, cell).is_some() {
            let delta = if sneaking { -SWIVEL_STEP } else { SWIVEL_STEP };
            if let Some(angle) = shared.borrow_mut().turn_arm(id, cell, delta) {
                self.toast(&format!("Pivot : {:.0}°", angle.to_degrees()));
            }
            return;
        }
        let arm = shared.borrow_mut().mount_arm(id, cell);
        let Some(arm) = arm else {
            self.toast("Bâtis au-dessus du pivot un bras qui ne touche pas le reste");
            return;
        };
        let moved: Vec<IVec3> = shared
            .borrow()
            .get(arm)
            .map(|g| g.borrow().cells().collect())
            .unwrap_or_default();
        for cell in moved {
            self.notify_aboard(id, cell);
            self.notify_aboard(arm, cell);
        }
        self.wake_grid(arm);
        self.toast("Bras monté sur le pivot");
    }

    /// Les cordes de la dimension en cours, pour les fenêtres.
    pub(crate) fn net_ropes(&self) -> Vec<NetRope> {
        let subs = self.mods.subgrids.borrow();
        // La chaîne d'une ancre jetée, de son bloc au sol.
        let streamer = self.streamer();
        let chains = subs.ids().into_iter().filter_map(|id| {
            let grid = subs.get(id)?.borrow();
            let cell = grid.anchor()?;
            let depth = grid.anchor_depth(streamer.world(), cell)?;
            let top = grid.cell_center_in_world(cell);
            let ground = Vec3::new(top.x, (top.y - depth as f32).floor() + 1.0, top.z);
            let from = (cell.as_vec3() + Vec3::new(0.5, 0.0, 0.5)).to_array();
            Some(((id.0, from), (None, ground.to_array())))
        });
        subs.links
            .0
            .iter()
            // Une amarre se dessine comme une corde tendue entre ses deux blocs.
            .filter(|l| !matches!(l.kind, LinkKind::Swivel { .. }))
            .map(|l| {
                let from = (l.grid.0, l.anchor().to_array());
                let to = match l.end {
                    LinkEnd::Grid {
                        grid: GridId::WORLD,
                        point,
                        ..
                    } => (None, point),
                    LinkEnd::Grid { grid, point, .. } => (Some(grid.0), point),
                    LinkEnd::World(point) => (None, point),
                };
                (from, to)
            })
            .chain(chains)
            .collect()
    }
}

#[cfg(test)]
mod tests;
