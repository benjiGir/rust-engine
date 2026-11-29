//! Les interactions du joueur avec le monde : levier, bouton, houe, engrais, animaux et
//! habitants, fioles, et ce qui s'y rattache (potions en cours, musique, flèche d'orientation).

use crate::*;
#[allow(unused_imports)]
use voxel_sim::server::interact::*;
use voxel_sim::world::soundscape;

impl VoxelGame {
    /// Pose le bloc de la case choisie contre la face visée. Renvoie sa position si c'est fait.
    /// Une flèche sur le bloc visé s'il est orienté (piston, inverseur, répéteur) : une barre
    /// claire dans sa direction, avec un bout plus vif devant.
    pub(crate) fn direction_hint(&self, out: &mut Vec<engine_render::CubeInstance>) {
        self.peg_hint(out);
        let Some(hit) = self.client.target else {
            return;
        };
        let streamer = self.server.streamer();
        let block = streamer.world().block(hit.block_pos);
        let directional = matches!(
            self.client.registry.def(block).behavior.as_deref(),
            Some(
                "core:piston"
                    | "core:sticky_piston"
                    | "core:inverter"
                    | "core:repeater"
                    | "core:propeller"
            )
        );
        if !directional {
            return;
        }
        let facing = engine_voxel::facing_of(streamer.block_entity(hit.block_pos));
        let center = hit.block_pos.as_vec3() + Vec3::splat(0.5) + hit.normal.as_vec3() * 0.52;
        let along = facing.as_vec3();
        let bar = Vec3::ONE * 0.12 + along.abs() * 0.5;
        out.push(engine_render::CubeInstance::new(
            center,
            bar,
            Vec3::new(1.0, 0.9, 0.3),
        ));
        out.push(engine_render::CubeInstance::new(
            center + along * 0.3,
            Vec3::splat(0.2),
            Vec3::new(1.0, 0.3, 0.1),
        ));
    }

    /// Les chevilles de l'assemblage du bloc visé : un liseré cuivré autour de chaque joint entre
    /// deux blocs chevillés, pour voir ce qui partira ensemble.
    fn peg_hint(&self, out: &mut Vec<engine_render::CubeInstance>) {
        const MOST: usize = 256;
        let Some(hit) = self.client.target else {
            return;
        };
        let pegs = &self.server.mods.pegs;
        let mut cells = vec![hit.block_pos];
        let mut next = 0;
        let mut drawn = 0;
        while let Some(&cell) = cells.get(next) {
            next += 1;
            for near in pegs.neighbours(cell) {
                if let Some(seen) = cells.iter().position(|&c| c == near) {
                    // Un joint déjà dessiné depuis l'autre bloc.
                    if seen < next {
                        continue;
                    }
                } else if cells.len() < MOST {
                    cells.push(near);
                }
                if drawn < MOST {
                    drawn += 1;
                    seam(cell, near - cell, out);
                }
            }
        }
    }

    /// La musique et les sons d'ambiance, selon l'endroit où se trouve le joueur.
    pub(crate) fn update_soundscape(&mut self, dt: f32) {
        if self.client.audio.is_none() {
            return;
        }
        let feet = self.client.body.body.position;
        let place = {
            let streamer = self.server.streamer();
            let generator = streamer.generator();
            let (x, z) = (feet.x.floor() as i32, feet.z.floor() as i32);
            let column = generator.column(x, z);
            let key = &generator.biome(column.biome).key;
            let (sky, _) = streamer.world().light(feet.floor().as_ivec3() + IVec3::Y);
            let water = ["ocean", "beach", "river", "swamp"]
                .iter()
                .any(|w| key.contains(w));
            soundscape::Place {
                underground: sky <= 2 && feet.y < column.height as f32 - 8.0,
                night: self.client.day.is_night(),
                raining: self.client.weather.amount() > 0.2,
                near_water: water,
                green: !["desert", "tundra", "ocean", "beach", "mountain"]
                    .iter()
                    .any(|w| key.contains(w)),
            }
        };
        let playing = self.client.music_until.is_some_and(|t| Instant::now() < t);
        let cues = self.client.soundscape.update(dt, place, playing);
        let Some(audio) = &mut self.client.audio else {
            return;
        };
        audio.set_environment(place);
        for cue in cues {
            match cue {
                soundscape::Cue::Music(key) => {
                    // Un morceau introuvable : on réessaiera plus tard.
                    let seconds = audio.play_ambient(key).unwrap_or(0.0);
                    self.client.soundscape.started(seconds);
                    self.client.music_until =
                        Some(Instant::now() + std::time::Duration::from_secs_f32(seconds));
                }
                soundscape::Cue::Ambient(key) => {
                    audio.play_ambient(key);
                }
            }
        }
    }

    /// Ferme l'écran ouvert : la grille d'artisanat et la main retournent dans
    /// l'inventaire (ce qui n'y tient pas tombe par terre).
    pub(crate) fn close_screen(&mut self) {
        // Le serveur prévient le mod (`CloseMenu`, voir `close_menu`).
        self.client.ui.mod_menu = None;
        self.client.ui.browser.close();
        self.client.ui.split = None;
        self.client.ui.chisel_family = None;
        // Le simulateur range la main et la grille d'artisanat (voir `server/intents.rs`).
        self.send_now(voxel_sim::net::protocol::ClientMsg::CloseMenu);
        self.client.ui.inventory_open = false;
        self.client.ui.screen = ui::Screen::Inventory;
    }
}

/// Le liseré du joint entre la case `cell` et sa voisine dans la direction `way` : quatre barres
/// qui dépassent à peine des deux blocs.
fn seam(cell: IVec3, way: IVec3, out: &mut Vec<engine_render::CubeInstance>) {
    let along = way.as_vec3();
    let center = cell.as_vec3() + Vec3::splat(0.5) + along * 0.5;
    let side = if way.x != 0 { Vec3::Y } else { Vec3::X };
    let other = along.cross(side).abs();
    for (edge, run) in [(side, other), (other, side)] {
        for end in [-0.5, 0.5] {
            out.push(engine_render::CubeInstance::new(
                center + edge * end,
                Vec3::splat(0.05) + run,
                Vec3::new(0.95, 0.55, 0.25),
            ));
        }
    }
}
