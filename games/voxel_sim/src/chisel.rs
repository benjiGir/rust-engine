//! Le ciseau en jeu (voir `docs/plan-ciseau.md` ; les familles et les modes sont dans
//! `engine_voxel::chisel`, l'écran dans `games/voxel/src/chisel.rs`).
//!
//! Les gestes, ciseau en main :
//!
//! - **clic gauche** (`ClientMsg::Chisel`) : le bloc visé prend le modèle choisi pour sa famille,
//!   sinon la variante suivante ; accroupi, la précédente. Le mode dit combien de blocs semblables
//!   suivent ;
//! - **clic droit** : l'écran du ciseau ; accroupi, la pipette sur un bloc d'une famille (il devient
//!   son modèle), et ailleurs le mode suivant.
//!
//! La conversion se fait **en place** : ni événement de casse ni de pose (une quête ne se remplit pas
//! en cliquant sur le même bloc), ni butin, ni usure.

use engine_voxel::chisel::{self, ChiselMode};
use engine_voxel::{BlockId, ChiselDef};

use crate::player::inventory::ItemStack;
use crate::server::screens::Screen;
use crate::shaping;

/// Ce que le ciseau d'un joueur retient pendant la partie.
#[derive(Debug, Clone, Default)]
pub struct ChiselState {
    pub mode: ChiselMode,
    /// Le modèle choisi, un au plus par famille.
    chosen: Vec<(String, BlockId)>,
    /// La famille du bloc visé à l'ouverture de l'écran.
    pub shown: Option<String>,
}

impl ChiselState {
    /// Le modèle choisi pour cette famille.
    pub fn chosen(&self, group: &str) -> Option<BlockId> {
        self.chosen
            .iter()
            .find(|(g, _)| g == group)
            .map(|&(_, block)| block)
    }

    pub fn choose(&mut self, group: &str, block: BlockId) {
        self.forget(group);
        self.chosen.push((group.to_string(), block));
    }

    pub fn forget(&mut self, group: &str) {
        self.chosen.retain(|(g, _)| g != group);
    }

    /// Les modèles choisis : (famille, bloc).
    pub fn choices(&self) -> &[(String, BlockId)] {
        &self.chosen
    }
}

impl crate::server::VoxelServer {
    /// Le ciseau que le joueur courant tient, s'il en tient un.
    pub fn held_chisel(&self) -> Option<ChiselDef> {
        let item = self.players.me().inventory.selected_item()?;
        self.content.items.get(item).chisel
    }

    /// Le bloc visé et sa famille.
    fn aimed_family(&self) -> Option<(engine_voxel::RayHit, BlockId, String)> {
        let hit = self.aim().hit?;
        let block = self.streamer().world().block(hit.block_pos);
        let group = self.content.chisel.group_of(block)?.id.clone();
        Some((hit, block, group))
    }

    /// Le clic gauche du ciseau sur le bloc visé. Renvoie le nombre de blocs changés.
    pub fn chisel_strike(&mut self, reverse: bool) -> usize {
        let Some(tool) = self.held_chisel() else {
            return 0;
        };
        // Une créature devant le bloc : c'est elle qu'on vise.
        if self.aim().mob.is_some() {
            return 0;
        }
        let Some((hit, block, group)) = self.aimed_family() else {
            return 0;
        };
        let chisel_state = &self.players.me().chisel;
        let target = match (reverse, chisel_state.chosen(&group)) {
            (true, _) => self.content.chisel.cycle(block, -1),
            (false, Some(chosen)) => (chosen != block).then_some(chosen),
            (false, None) => self.content.chisel.cycle(block, 1),
        };
        let Some(target) = target else {
            return 0;
        };
        // Le rayon parti de l'intérieur d'un bloc n'a pas de face : un seul bloc.
        let mode = if hit.normal == glam::IVec3::ZERO {
            ChiselMode::Single
        } else {
            chisel_state.mode
        };
        let forward = self.aim().forward;
        let cells = chisel::area(
            self.streamer().world(),
            hit.block_pos,
            hit.normal,
            forward,
            mode,
            tool.max_blocks as usize,
        );
        let mut changed = 0;
        for pos in cells {
            if self.streamer_mut().set_block(pos, target) {
                self.after_edit(pos);
                changed += 1;
            }
        }
        if changed > 0 {
            self.punch();
            self.sound("core:place_hard");
        }
        changed
    }

    /// Le clic droit avec un ciseau. `false` : on n'en tient pas (le clic continue).
    pub fn use_chisel(&mut self, sneaking: bool) -> bool {
        if self.held_chisel().is_none() {
            return false;
        }
        let aimed = self.aimed_family();
        if sneaking {
            match aimed {
                Some((_, block, group)) => {
                    self.players.me_mut().chisel.choose(&group, block);
                    let name = self.registry.def(block).name.clone();
                    self.toast(&format!("Modèle : {name}"));
                }
                None => {
                    let mode = self.players.me().chisel.mode.next();
                    self.set_chisel_mode(mode);
                }
            }
        } else {
            self.players.me_mut().chisel.shown = aimed.map(|(_, _, group)| group);
            self.open_screen(Screen::Chisel);
        }
        self.punch();
        true
    }

    pub fn set_chisel_mode(&mut self, mode: ChiselMode) {
        self.players.me_mut().chisel.mode = mode;
        self.toast(&format!("Ciseau : mode {}", mode.name()));
    }

    /// Un clic sur une variante dans l'écran : elle devient le modèle de sa famille, et la pile de
    /// la case d'entrée (des blocs ou des pièces taillées de cette famille) la prend, un pour un.
    pub fn chisel_pick(&mut self, key: &str) -> Result<(), String> {
        let target = self
            .registry
            .id(key)
            .ok_or_else(|| format!("« {key} » n'existe pas"))?;
        let families = self.content.chisel.clone();
        let group = families
            .group_of(target)
            .ok_or_else(|| format!("« {key} » n'est d'aucune famille du ciseau"))?;
        self.players.me_mut().chisel.choose(&group.id, target);
        let Some(stack) = self.players.me().inventory.craft[0] else {
            return Ok(());
        };
        let def = self.content.items.get(stack.item);
        let in_group = |block: BlockId| families.group_of(block).is_some_and(|g| g.id == group.id);
        let changed = if shaping::materials::kind_of(def).is_some() {
            // Des pièces taillées : seule leur matière change.
            shaping::materials::key_of(stack.damage)
                .and_then(|material| self.registry.id(&material))
                .filter(|&block| block != target && in_group(block))
                .map(|_| ItemStack {
                    damage: shaping::materials::number_of(key),
                    ..stack
                })
        } else {
            def.block
                .filter(|&block| block != target && in_group(block))
                .and_then(|_| self.content.items.of_block(target))
                .map(|item| ItemStack { item, ..stack })
        };
        if let Some(changed) = changed {
            self.players.me_mut().inventory.craft[0] = Some(changed);
            self.sound("core:place_hard");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::net::protocol::{Aim, ClientMsg, ScreenAction};
    use crate::player::inventory::ItemStack;
    use crate::server::VoxelServer;
    use crate::server::boot::tests::headless;
    use crate::server::screens::Screen;
    use engine_voxel::ChiselMode;
    use engine_voxel::shaped::PieceKind;
    use glam::{IVec3, Vec3};

    /// Un serveur au monde chargé, un ciseau en main, et un mur de pierre 3 × 3 deux blocs devant
    /// le joueur (vers +X). Renvoie la case au centre du mur.
    fn wall() -> (VoxelServer, IVec3) {
        let mut server = headless();
        for _ in 0..2000 {
            server.stream_world();
            if server.streamer().is_idle() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let centre = eye(&server).floor().as_ivec3() + IVec3::X * 3;
        for x in -2..=0 {
            for y in -1..=1 {
                for z in -1..=1 {
                    let key = if x == 0 { "core:stone" } else { "core:air" };
                    let block = server.registry.id(key).unwrap();
                    let pos = centre + IVec3::new(x, y, z);
                    server.streamer_mut().set_block(pos, block);
                }
            }
        }
        hold(&mut server, "ciseau:chisel", 1);
        (server, centre)
    }

    fn eye(server: &VoxelServer) -> Vec3 {
        let feet = crate::player::body(&server.ecs, server.players.entity()).position;
        feet + Vec3::Y * engine_voxel::PLAYER_EYE_HEIGHT
    }

    fn aim(server: &VoxelServer, target: IVec3) -> Aim {
        let eye = eye(server);
        // Le centre de la face tournée vers le joueur.
        let point = target.as_vec3() + Vec3::new(0.0, 0.5, 0.5);
        Aim {
            frame: None,
            eye,
            forward: (point - eye).normalize(),
        }
    }

    fn hold(server: &mut VoxelServer, key: &str, count: u32) {
        let item = server.content.items.id(key).expect(key);
        let inventory = &mut server.players.me_mut().inventory;
        let selected = inventory.selected;
        inventory.slots[selected] = Some(ItemStack::new(item, count));
    }

    fn send(server: &mut VoxelServer, msg: ClientMsg) {
        let host = server.players.local_id();
        server.handle(host, msg);
    }

    fn strike(server: &mut VoxelServer, target: IVec3, reverse: bool) {
        let aim = aim(server, target);
        send(server, ClientMsg::Chisel { aim, reverse });
    }

    fn key_at(server: &VoxelServer, pos: IVec3) -> String {
        let block = server.streamer().world().block(pos);
        server.registry.def(block).key.clone()
    }

    #[test]
    fn every_family_of_the_mod_is_loaded() {
        let server = headless();
        let families = &server.content.chisel;
        assert_eq!(families.len(), 27);
        let blocks: usize = families.iter().map(|g| g.blocks.len()).sum();
        // 125 variantes, 27 matières du jeu et 6 briques ou tuiles existantes.
        assert_eq!(blocks, 125 + 27 + 6);
        assert!(server.content.items.id("ciseau:chisel").is_some());
    }

    #[test]
    fn a_left_click_cycles_the_variants_both_ways() {
        let (mut server, centre) = wall();
        strike(&mut server, centre, false);
        assert_eq!(key_at(&server, centre), "ciseau:stone_smooth");
        // Un seul bloc en mode « Bloc ».
        assert_eq!(key_at(&server, centre + IVec3::Z), "core:stone");
        strike(&mut server, centre, true);
        assert_eq!(key_at(&server, centre), "core:stone");
        strike(&mut server, centre, true);
        assert_eq!(key_at(&server, centre), "ciseau:stone_medallion");
    }

    #[test]
    fn without_a_chisel_the_message_changes_nothing() {
        let (mut server, centre) = wall();
        hold(&mut server, "core:dirt", 1);
        strike(&mut server, centre, false);
        assert_eq!(key_at(&server, centre), "core:stone");
    }

    #[test]
    fn the_eyedropper_picks_a_model_and_the_surface_takes_it() {
        let (mut server, centre) = wall();
        let corner = centre + IVec3::new(0, 1, 1);
        let paving = server.registry.id("ciseau:stone_paving").unwrap();
        server.streamer_mut().set_block(corner, paving);
        let at = aim(&server, corner);
        send(
            &mut server,
            ClientMsg::Use {
                aim: at,
                sneaking: true,
            },
        );
        assert_eq!(
            server.players.me().chisel.chosen("ciseau:stone"),
            Some(paving)
        );
        server.set_chisel_mode(ChiselMode::Surface);
        strike(&mut server, centre, false);
        for y in -1..=1 {
            for z in -1..=1 {
                assert_eq!(
                    key_at(&server, centre + IVec3::new(0, y, z)),
                    "ciseau:stone_paving"
                );
            }
        }
        // Le bloc a déjà le modèle : le clic ne fait plus rien.
        strike(&mut server, centre, false);
        assert_eq!(key_at(&server, centre), "ciseau:stone_paving");
    }

    #[test]
    fn a_right_click_opens_the_screen_and_a_pick_converts_the_whole_stack() {
        let (mut server, centre) = wall();
        let at = aim(&server, centre);
        send(
            &mut server,
            ClientMsg::Use {
                aim: at,
                sneaking: false,
            },
        );
        assert_eq!(server.players.me().screen, Some(Screen::Chisel));
        assert_eq!(
            server.players.me().chisel.shown.as_deref(),
            Some("ciseau:stone")
        );
        let stone = server.content.items.id("core:stone").unwrap();
        server.players.me_mut().inventory.craft[0] = Some(ItemStack::new(stone, 40));
        send(
            &mut server,
            ClientMsg::Screen(ScreenAction::ChiselPick("ciseau:stone_fluted".into())),
        );
        let fluted = server.content.items.id("ciseau:stone_fluted").unwrap();
        assert_eq!(
            server.players.me().inventory.craft[0],
            Some(ItemStack::new(fluted, 40))
        );
        // Une variante d'une autre famille laisse la pile telle quelle.
        send(
            &mut server,
            ClientMsg::Screen(ScreenAction::ChiselPick("ciseau:oak_basket".into())),
        );
        assert_eq!(
            server.players.me().inventory.craft[0],
            Some(ItemStack::new(fluted, 40))
        );
        send(&mut server, ClientMsg::CloseMenu);
        assert_eq!(server.players.me().inventory.craft[0], None);
        assert_eq!(server.players.me().inventory.count(fluted), 40);
        // Écran fermé : ses gestes ne valent plus.
        send(
            &mut server,
            ClientMsg::Screen(ScreenAction::ChiselForget("ciseau:stone".into())),
        );
        assert!(server.players.me().chisel.chosen("ciseau:stone").is_some());
    }

    #[test]
    fn shaped_pieces_change_material_in_the_screen() {
        let (mut server, _) = wall();
        server.open_screen(Screen::Chisel);
        let slab = server
            .content
            .items
            .id(PieceKind::Slab.key())
            .expect("la dalle");
        let granite = crate::shaping::materials::number_of("core:granite");
        server.players.me_mut().inventory.craft[0] = Some(ItemStack {
            item: slab,
            count: 12,
            damage: granite,
        });
        send(
            &mut server,
            ClientMsg::Screen(ScreenAction::ChiselPick("ciseau:granite_paving".into())),
        );
        let stack = server.players.me().inventory.craft[0].unwrap();
        assert_eq!((stack.item, stack.count), (slab, 12));
        assert_eq!(
            crate::shaping::materials::key_of(stack.damage).as_deref(),
            Some("ciseau:granite_paving")
        );
    }
}
