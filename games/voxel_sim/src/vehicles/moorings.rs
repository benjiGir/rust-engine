//! Les amarres dans le jeu : le clic qui amarre ou largue, et ce qui passe du départ à l'arrivée
//! (les blocs et la portée sont dans `engine_voxel/src/motion/link/mooring.rs`).

use engine_voxel::{
    GridId, GridPos, Grids, LinkEnd, LinkKind, MooringMiss, face_toward, mooring_face, pour,
};
use glam::IVec3;

use crate::server::VoxelServer;

/// Les pas entre deux transvasements (dix par seconde).
const MOORINGS: u64 = 6;
/// Les objets d'un transvasement.
const BATCH: u32 = 4;

impl VoxelServer {
    /// Un clic droit sur une amarre, à bord (`id`) ou au sol (le monde) : elle largue, ou prend
    /// celle d'en face.
    pub(crate) fn use_mooring(&mut self, id: GridId, cell: IVec3) {
        let shared = self.mods.subgrids.clone();
        let message = if shared.borrow_mut().unmoor(id, cell) {
            "Amarre larguée"
        } else {
            let cast = {
                let streamer = self.streamer();
                shared.borrow_mut().moor(id, cell, streamer.world())
            };
            match cast {
                Ok(_) => "Amarré",
                Err(MooringMiss::Nothing) => "Aucune amarre de l'autre sorte en face, à portée",
                Err(MooringMiss::TooFast) => "Trop vite pour s'amarrer",
            }
        };
        self.toast(message);
    }

    /// Un clic droit sur une amarre posée dans le monde.
    pub(crate) fn use_ground_mooring(&mut self, sneaking: bool) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let block = self.streamer().world().block(hit.block_pos);
        if mooring_face(&self.registry, block).is_none()
            || (sneaking && self.held_block().is_some())
        {
            return false;
        }
        self.use_mooring(GridId::WORLD, hit.block_pos);
        self.punch();
        true
    }

    /// Pour chaque couple amarré : de ce qui est derrière le départ à sa réserve, d'une réserve à
    /// l'autre, puis vers ce qui est derrière l'arrivée.
    pub(crate) fn run_moorings(&mut self) {
        if !self.sim_step.is_multiple_of(MOORINGS) {
            return;
        }
        let shared = self.mods.subgrids.clone();
        let pairs: Vec<(GridPos, GridPos)> = shared
            .borrow()
            .links
            .0
            .iter()
            .filter(|l| l.kind == LinkKind::Mooring)
            .filter_map(|l| match l.end {
                LinkEnd::Grid { grid, cell, .. } => Some((
                    GridPos::new(l.grid, l.block()),
                    GridPos::new(grid, IVec3::from_array(cell)),
                )),
                LinkEnd::World(_) => None,
            })
            .collect();
        for (a, b) in pairs {
            // Le sol pas encore là : on attend.
            if b.grid == GridId::WORLD
                && !self.streamer().is_generated(
                    b.pos
                        .div_euclid(IVec3::splat(engine_voxel::CHUNK_SIZE as i32)),
                )
            {
                continue;
            }
            let ends = {
                let subs = shared.borrow();
                let grids = Grids::with_subgrids(&self.world, &subs);
                let face = |at: GridPos| mooring_face(&self.registry, grids.block(at));
                face(a).zip(face(b))
            };
            let Some((first, second)) = ends.filter(|(x, y)| x.0 != y.0) else {
                // L'un des deux blocs n'est plus là.
                shared.borrow_mut().unmoor(a.grid, a.pos);
                continue;
            };
            let ((out, out_face), (into, into_face)) = if first.0 {
                ((a, first.1), (b, second.1))
            } else {
                ((b, second.1), (a, first.1))
            };
            self.transfer_across(out, out_face, into, into_face);
        }
    }

    /// Un transvasement du départ `out` à l'arrivée `into`, chacun avec la direction de sa face.
    fn transfer_across(&mut self, out: GridPos, out_face: IVec3, into: GridPos, into_face: IVec3) {
        let source = out.offset(-out_face);
        let target = into.offset(-into_face);
        let mut actions = Vec::new();
        let mut changed = Vec::new();
        {
            let shared = self.mods.subgrids.clone();
            let subs = shared.borrow();
            let grids = Grids::with_subgrids(&self.world, &subs);
            // De l'aval vers l'amont : ce qui part fait de la place pour ce qui suit.
            for (from, to) in [(into, target), (out, into), (source, out)] {
                self.mods
                    .machines
                    .move_items(grids, &[from], &[to], BATCH, &mut actions);
            }
            for (from, from_face, to, to_face) in [
                (into, None, target, face_toward(into_face)),
                (out, None, into, None),
                (source, face_toward(out_face), out, None),
            ] {
                if pour(grids, from, from_face, to, to_face) {
                    changed.extend([from, to]);
                }
            }
        }
        // Les machines endormies ont de nouveau de quoi faire, ou de la place.
        for at in changed {
            self.mods.machines.wake(at);
        }
        self.apply_machine_actions(actions);
    }
}

#[cfg(test)]
mod tests;
