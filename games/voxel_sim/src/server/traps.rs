//! Les pièges côté jeu : le coffre à déclencheur émet son signal tant qu'on le tient ouvert,
//! et le souffle d'un tonnelet de poudre casse des blocs et blesse ceux qui sont près.

use glam::{IVec3, Vec3};
use std::collections::HashSet;

use crate::components::{Collider, Mob, Transform};
use crate::mobs;
use crate::net::player_view::Sound;
use crate::player::players::OpenContainer;
use crate::player::survival::DamageCause;
use crate::server::VoxelServer;
use engine_voxel::{BlockId, MAX_POWER, TRIGGER_CHEST_KEY};

/// Au-delà de cette dureté, un bloc résiste au souffle.
const BLAST_PROOF: f32 = 25.0;
/// La part des blocs soufflés qui laissent un objet.
const BLAST_DROPS: f32 = 0.3;
/// La mèche (en ticks) d'un tonnelet allumé par un autre souffle : au moins et au plus.
const CHAIN_FUSE: (u8, u8) = (8, 16);

impl VoxelServer {
    /// Chaque pas : un coffre à déclencheur qu'un joueur vient d'ouvrir émet son signal ; il
    /// le coupe quand plus personne ne le tient ouvert (menu fermé, mort, départ...).
    pub fn update_trigger_chests(&mut self) {
        let open: HashSet<IVec3> = self
            .players
            .iter()
            .filter_map(|p| match p.open {
                Some(OpenContainer::Chest(pos)) if self.is_trigger_chest(pos) => Some(pos),
                _ => None,
            })
            .collect();
        if open == self.open_triggers {
            return;
        }
        let changed: Vec<(IVec3, u8)> = open
            .difference(&self.open_triggers)
            .map(|&p| (p, MAX_POWER))
            .chain(self.open_triggers.difference(&open).map(|&p| (p, 0)))
            .collect();
        self.open_triggers = open;
        for (pos, power) in changed {
            // Le coffre a pu être cassé, ou le joueur changer de dimension.
            if self.is_trigger_chest(pos) {
                self.mods.set_power(pos, power);
            }
        }
    }

    fn is_trigger_chest(&self, pos: IVec3) -> bool {
        let block = self.streamer().world().block(pos);
        self.registry.def(block).behavior.as_deref() == Some(TRIGGER_CHEST_KEY)
    }

    /// Le souffle d'une explosion centrée en `center` : les blocs sautent (plus sûrement près
    /// du centre), les autres tonnelets s'allument, les créatures et les joueurs sont blessés
    /// jusqu'au double du rayon. Les coffres et les machines à inventaire tiennent bon : un
    /// piège ne détruit pas le trésor qu'il garde.
    pub fn explode(&mut self, center: Vec3, radius: f32, damage: f32) {
        self.sound_near(Sound::key("core:thunder"), center);
        let origin = center.floor().as_ivec3();
        let reach = radius.ceil() as i32;
        for dy in -reach..=reach {
            for dz in -reach..=reach {
                for dx in -reach..=reach {
                    let pos = origin + IVec3::new(dx, dy, dz);
                    let distance = (pos.as_vec3() + Vec3::splat(0.5)).distance(center);
                    // Un bord irrégulier.
                    if distance <= radius * (0.75 + 0.35 * self.roll()) {
                        self.blast_block(pos);
                    }
                }
            }
        }
        self.blast_mobs(center, radius * 2.0, damage);
        self.blast_players(center, radius * 2.0, damage);
    }

    /// Un nombre entre 0 et 1.
    fn roll(&mut self) -> f32 {
        engine_voxel::Rng64::new(self.next_random()).next_f32()
    }

    fn blast_block(&mut self, pos: IVec3) {
        let block = self.streamer().world().block(pos);
        let def = self.registry.def(block).clone();
        if block.is_air() || def.liquid {
            return;
        }
        if def.behavior.as_deref() == Some(engine_voxel::KEG_KEY) {
            self.chain_keg(pos, block);
            return;
        }
        if def.unbreakable
            || def.hardness < 0.0
            || def.hardness >= BLAST_PROOF
            || engine_voxel::container_slots(&self.registry, block).is_some()
        {
            return;
        }
        let partner = engine_voxel::blocks::paired_block::partner(&self.registry, pos, block);
        let contents = self.container_contents(pos);
        if !self.streamer_mut().set_block(pos, BlockId::AIR) {
            return;
        }
        for stack in contents {
            self.drop_stack(pos, stack);
        }
        if def.tier == 0 && self.roll() < BLAST_DROPS {
            self.drop_loot(pos, block, None, true);
        }
        self.after_edit(pos);
        if let Some((other, _)) = partner {
            self.after_edit(other);
        }
    }

    /// Un tonnelet inerte pris dans le souffle s'allume, avec une mèche courte.
    fn chain_keg(&mut self, pos: IVec3, block: BlockId) {
        if self.registry.def(block).key != engine_voxel::KEG_KEY {
            return;
        }
        let Some(lit) = self.registry.id("core:powder_keg_lit") else {
            return;
        };
        let fuse = CHAIN_FUSE.0 + (self.roll() * f32::from(CHAIN_FUSE.1 - CHAIN_FUSE.0)) as u8;
        {
            let mut streamer = self.streamer_mut();
            if !streamer.set_block(pos, lit) {
                return;
            }
            let entity = engine_voxel::BlockEntity {
                data: vec![fuse],
                ..engine_voxel::BlockEntity::default()
            };
            streamer.set_block_entity(pos, Some(entity));
        }
        self.after_edit(pos);
    }

    fn blast_mobs(&mut self, center: Vec3, reach: f32, damage: f32) {
        let mut hit = Vec::new();
        self.ecs.query::<(&Transform, &Mob, &Collider)>().for_each(
            |entity, (transform, _, collider)| {
                let middle = transform.position + Vec3::Y * (collider.height * 0.5);
                let distance = middle.distance(center);
                if distance < reach {
                    let strength = damage * (1.0 - distance / reach);
                    hit.push((entity, strength, (middle - center).normalize_or_zero()));
                }
            },
        );
        for (entity, strength, away) in hit {
            mobs::damage_mob(&mut self.ecs, entity, strength, away);
        }
    }

    fn blast_players(&mut self, center: Vec3, reach: f32, damage: f32) {
        let near: Vec<_> = self
            .players
            .iter()
            .filter_map(|p| {
                let body = crate::player::body(&self.ecs, p.entity);
                let distance = (body.position + Vec3::Y * 0.9).distance(center);
                (distance < reach).then(|| (p.id, damage * (1.0 - distance / reach)))
            })
            .collect();
        for (id, strength) in near {
            let previous = self.players.set_acting(Some(id));
            if self.hurt_player(strength, DamageCause::Explosion).is_some() {
                self.knock_back(center);
            }
            self.players.set_acting(previous);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::drops::DroppedItem;
    use crate::server::boot::tests::headless;
    use crate::server::screens::Screen;

    /// Un serveur au monde chargé, et un piège devant le joueur : un coffre à déclencheur, un
    /// câble, un tonnelet, sur une dalle de pierre.
    fn trap() -> (VoxelServer, [IVec3; 3]) {
        let mut server = headless();
        for _ in 0..2000 {
            server.stream_world();
            if server.streamer().is_idle() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let feet = crate::player::body(&server.ecs, server.players.entity()).position;
        let chest = feet.floor().as_ivec3() + IVec3::new(1, 0, 0);
        let cells = [chest, chest + IVec3::X, chest + 2 * IVec3::X];
        for cell in cells {
            place(&mut server, cell - IVec3::Y, "core:stone");
        }
        for (cell, key) in
            cells
                .into_iter()
                .zip([TRIGGER_CHEST_KEY, "core:wire", engine_voxel::KEG_KEY])
        {
            place(&mut server, cell, key);
        }
        steps(&mut server, 30);
        (server, cells)
    }

    fn place(server: &mut VoxelServer, pos: IVec3, key: &str) {
        let block = server.registry.id(key).unwrap();
        assert!(server.edit(pos, block), "{key} en {pos}");
    }

    fn steps(server: &mut VoxelServer, count: u32) {
        for _ in 0..count {
            server.fixed_step(1.0 / 60.0);
        }
    }

    fn key_at(server: &VoxelServer, pos: IVec3) -> String {
        let block = server.streamer().world().block(pos);
        server.registry.def(block).key.clone()
    }

    fn health(server: &VoxelServer) -> f32 {
        crate::player::health(&server.ecs, server.players.entity()).current
    }

    /// Les objets au sol et dans l'inventaire du joueur qui s'appellent `key`.
    fn owned(server: &mut VoxelServer, key: &str) -> u32 {
        let item = server.content.items.id(key).unwrap();
        let mut count = 0;
        server.ecs.query::<&DroppedItem>().for_each(|_, drop| {
            if drop.stack.item == item {
                count += drop.stack.count;
            }
        });
        let slots = &server.players.me().inventory;
        count + slots.count(item)
    }

    #[test]
    fn opening_the_trigger_chest_blows_up_the_hidden_keg() {
        let (mut server, [chest, wire, keg]) = trap();
        assert_eq!(key_at(&server, keg), engine_voxel::KEG_KEY);
        let before = health(&server);
        server.open_screen(Screen::Chest(chest));
        steps(&mut server, 12);
        assert_eq!(key_at(&server, wire), "core:wire_on");
        // Refermer ne sauve pas : la mèche brûle.
        server.close_menu();
        steps(&mut server, 240);
        assert_eq!(key_at(&server, keg), "core:air");
        assert_eq!(key_at(&server, keg - IVec3::Y), "core:air", "un cratère");
        assert_eq!(key_at(&server, chest), TRIGGER_CHEST_KEY, "le trésor reste");
        assert!(health(&server) < before, "le joueur est soufflé");
    }

    /// Le premier site de cette sorte autour de l'origine, le joueur posé dessus et le monde
    /// chargé autour.
    fn visit(server: &mut VoxelServer, key: &str) -> engine_voxel::Blueprint {
        let (site, plan) = {
            let streamer = server.streamer();
            let generator = streamer.generator();
            let set = generator.structures().expect("des structures");
            // En élargissant la recherche : chaque colonne examinée coûte cher sans optimisation.
            let site = [1000, 2500, 6000]
                .iter()
                .find_map(|&r| {
                    generator
                        .structure_sites_in((-r, -r), (r, r))
                        .into_iter()
                        .find(|s| set.defs()[s.def].key == key)
                })
                .unwrap_or_else(|| panic!("aucun site {key}"));
            let plan = generator.blueprint(&site).expect("un plan");
            (site, plan)
        };
        // Près du coffre le plus bas (la cave d'une tour), ou au milieu.
        let at = plan
            .chests()
            .iter()
            .map(|(p, _)| *p + IVec3::Z)
            .min_by_key(|p| p.y)
            .unwrap_or(IVec3::new(site.x, 80, site.z));
        let player = server.players.entity();
        server
            .ecs
            .get_mut::<Transform>(player)
            .expect("le joueur")
            .position = at.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
        for _ in 0..4000 {
            server.stream_world();
            if server.streamer().is_idle() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        plan
    }

    #[test]
    fn the_trap_generated_under_an_abandoned_tower_blows_up_when_robbed() {
        let mut server = headless();
        let plan = visit(&mut server, "core:abandoned_tower");
        let chest = plan
            .chests()
            .iter()
            .map(|(p, _)| *p)
            .min_by_key(|p| p.y)
            .unwrap();
        let keg = chest + IVec3::new(2, -1, 0);
        assert!(server.is_trigger_chest(chest));
        steps(&mut server, 30);
        assert_eq!(key_at(&server, keg), engine_voxel::KEG_KEY, "au repos");
        assert_eq!(key_at(&server, chest + IVec3::X), "core:wire");
        server.open_screen(Screen::Chest(chest));
        steps(&mut server, 240);
        assert_eq!(key_at(&server, keg), "core:air", "le tonnelet a sauté");
        assert!(server.is_trigger_chest(chest), "le trésor reste");
        assert!(!server.container_contents(chest).is_empty());
    }

    #[test]
    fn the_mage_of_the_magic_mod_lives_in_a_tower_and_trades() {
        let mut server = headless();
        let plan = visit(&mut server, "magie:mage_tower");
        let spot = plan.spots.first().expect("la place du mage");
        assert_eq!(spot.mob, "magie:mage");
        let trades = server.trades.for_mob("magie:mage").len();
        assert!(trades >= 5, "{trades} échanges");
        // Les habitants arrivent entre les pas du jeu.
        for _ in 0..3 {
            server.frame(1.0);
        }
        let mut mages = 0;
        server
            .ecs
            .query::<(&crate::components::Trader,)>()
            .for_each(|_, (t,)| mages += usize::from(t.uses.len() == trades));
        assert_eq!(mages, 1, "un mage dans sa tour");
    }

    #[test]
    fn breaking_a_keg_gives_it_back_without_any_blast() {
        let (mut server, [chest, _, keg]) = trap();
        let before = health(&server);
        let had = owned(&mut server, engine_voxel::KEG_KEY);
        assert!(server.break_block(keg));
        assert_eq!(owned(&mut server, engine_voxel::KEG_KEY), had + 1);
        // Même la mèche allumée : on désamorce.
        place(&mut server, keg, engine_voxel::KEG_KEY);
        server.open_screen(Screen::Chest(chest));
        steps(&mut server, 18);
        assert!(key_at(&server, keg).starts_with("core:powder_keg_"));
        assert!(server.break_block(keg));
        steps(&mut server, 240);
        assert_eq!(owned(&mut server, engine_voxel::KEG_KEY), had + 2);
        assert_eq!(health(&server), before);
        assert_eq!(key_at(&server, keg - IVec3::Y), "core:stone");
    }
}
