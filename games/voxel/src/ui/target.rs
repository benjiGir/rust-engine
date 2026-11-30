//! Identification du bloc ou de la créature regardée, dans le monde et les structures.
use crate::{VoxelGame, ui::info::Card, ui::skin};
use engine_render::egui::{self};
use voxel_sim::mobs::MobRegistry;

impl VoxelGame {
    pub(crate) fn draw_target_info(&mut self, ctx: &egui::Context) -> f32 {
        if !self.settings.target_info || !self.client.mouse_captured {
            return 12.0;
        }
        let ship = self.server.ship_hit();
        let block_distance = ship.map(|(_, h)| h.distance).unwrap_or_else(|| {
            self.client.target.map_or(
                self.client.view.me.vitals.as_ref().map_or(4.5, |v| v.reach),
                |h| h.distance,
            )
        });
        // Ce qui est visé vient de la réplique des entités : la fiche d'une créature (nom, vie,
        // élite) aussi. Le wagon lit encore le serveur pour l'aperçu de son contenu.
        let aimed_id = self.client.view.entities.hit(
            self.client.camera.position,
            self.client.camera.forward(),
            block_distance,
        );
        let mob = aimed_id.and_then(|id| {
            let view = self.client.view.entities.get(id)?;
            match &view.kind {
                voxel_sim::net::entities::EntityKind::Mob { kind, title } => {
                    Some((*kind, title.clone(), view.look))
                }
                _ => None,
            }
        });
        let aimed = aimed_id.and_then(|id| self.server.server_entity(id));
        let mut item = None;
        let mut preview = None;
        let fluids = self.view_world().fluids().cloned();
        let lines = |block: engine_voxel::BlockId,
                     caps: Option<&engine_voxel::Capabilities>,
                     networked: bool| {
            let main = engine_voxel::layout_of(&self.client.registry, block).map(|l| l.main);
            caps.map(|caps| crate::ui::info::capabilities(caps, fluids.as_deref(), main, networked))
                .unwrap_or_default()
        };
        // L'aperçu du contenu d'un bloc à inventaire (voir `ui/chest_preview.rs`).
        let want_preview = self.settings.chest_preview;
        let summary = |block: engine_voxel::BlockId, caps: Option<&engine_voxel::Capabilities>| {
            if !want_preview || engine_voxel::is_controller(&self.client.registry, block) {
                return None;
            }
            let inventory = caps?.inventory.as_ref()?;
            let main = engine_voxel::layout_of(&self.client.registry, block)
                .map_or(inventory.slots.len(), |l| l.main);
            Some(crate::ui::chest_preview::summarize(&inventory.slots, main))
        };
        // Un wagon à contenu : son type vient de la réplique des entités.
        let cart = aimed_id.and_then(|id| match self.client.view.entities.get(id)?.kind {
            voxel_sim::net::entities::EntityKind::Cart { kind }
                if mob.is_none() && kind.slots() > 1 =>
            {
                Some(kind)
            }
            _ => None,
        });
        let mut card = if let Some(kind) = cart {
            // L'aperçu du contenu lit encore le serveur (transitoire : le contenu d'un wagon n'est
            // pas dans la réplique ; un message de détail sur la cible viendra avec le réseau, lot
            // 5).
            if want_preview && let Some(cart) = aimed {
                preview = self
                    .server
                    .ecs
                    .get::<voxel_sim::vehicles::carts::CartCargo>(cart)
                    .map(|c| crate::ui::chest_preview::summarize(&c.0.slots, c.0.slots.len()));
            }
            Card {
                name_color: None,
                name: kind.title().to_string(),
                origin: crate::ui::info::origin("core:cart"),
                lines: Vec::new(),
            }
        } else if let Some((kind, title, look)) = mob {
            let registry = self.server.ecs.resource::<std::sync::Arc<MobRegistry>>();
            let Some(def) = registry.get(kind) else {
                return 12.0;
            };
            let mut lines = vec![(
                format!("Vie : {:.0} / {:.0}", look.health[0], look.health[1]),
                skin::RED,
            )];
            // Une élite ou un envahisseur porte son nom composé et sa teinte.
            if let Some(title) = &title {
                lines.push((
                    format!("{} augmentation(s)", title.augmentations),
                    skin::GOLD,
                ));
            }
            Card {
                name_color: look.elite.map(|e| {
                    let c = e.tint;
                    egui::Color32::from_rgb(
                        (c.x * 255.0) as u8,
                        (c.y * 255.0) as u8,
                        (c.z * 255.0) as u8,
                    )
                }),
                name: title.map_or_else(|| def.name.clone(), |t| t.name),
                origin: crate::ui::info::origin(&def.key),
                lines,
            }
        } else {
            let (block, caps, found) = if let Some((id, hit)) = ship {
                let grids = self.server.mods.subgrids.borrow();
                let Some(grid) = grids.get(id) else {
                    return 12.0;
                };
                let grid = grid.borrow();
                let world = grid.world();
                let (chunk, [x, y, z]) = engine_voxel::World::split(hit.block_pos);
                let block = world.block(hit.block_pos);
                let caps = world
                    .chunk(chunk)
                    .and_then(|c| c.block_entity(x, y, z))
                    .and_then(|e| e.caps.as_deref());
                (block, lines(block, caps, false), summary(block, caps))
            } else if let Some(hit) = self.client.target {
                let s = self.view_streamer();
                // La moitié droite d'un grand coffre montre l'inventaire de la gauche.
                let pos = engine_voxel::blocks::double_chest::storage_pos(s, hit.block_pos);
                let block = s.world().block(pos);
                let caps = s.block_entity(pos).and_then(|e| e.caps.as_deref());
                // Une pièce d'une transmission : sa vitesse et la charge de son réseau d'abord.
                let rotation = self.client.view.spinning.rotation(pos);
                let mut text = rotation.map_or_else(Vec::new, |(speed, state)| {
                    crate::ui::info::rotation(speed, state)
                });
                text.extend(lines(block, caps, rotation.is_some()));
                if self.client.registry.def(block).is_mover() {
                    let items = &self.client.content.items;
                    text.push(crate::ui::info::filter(s.block_entity(pos), items));
                }
                (block, text, summary(block, caps))
            } else {
                return 12.0;
            };
            let def = self.client.registry.def(block);
            let held = self
                .client
                .view
                .me
                .inventory
                .selected_stack()
                .map(|s| s.item)
                .and_then(|id| self.client.content.items.get(id).tool);
            let mut card = crate::ui::info::block(def, held.as_ref());
            if let Some(hit) = self.client.target.filter(|_| ship.is_none()) {
                self.describe_shaped(&mut card, &hit);
                self.describe_chisel(&mut card, &hit);
            }
            item = self
                .client
                .content
                .items
                .of_block(self.client.registry.base(block));
            card.lines.extend(caps);
            preview = found;
            card
        };
        if let Some(line) = self.track_hint() {
            card.lines.insert(0, line);
        }
        // Une fiche compacte : le nom et l’origine restent visibles, même sur petit écran.
        card.lines.truncate(if ctx.content_rect().height() < 260.0 {
            0
        } else if ctx.content_rect().height() < 400.0 {
            2
        } else {
            4
        });
        let icon = item.map(|item| {
            self.client.ui.icon(
                item,
                &self.client.content.items,
                &self.client.registry,
                &self.client.block_textures,
            )
        });
        let preview_icons: Vec<Option<egui::TextureId>> = preview
            .as_ref()
            .map(|p| {
                p.kinds
                    .iter()
                    .map(|(key, _)| {
                        let id = self.client.content.items.id(key)?;
                        Some(self.client.ui.icon(
                            id,
                            &self.client.content.items,
                            &self.client.registry,
                            &self.client.block_textures,
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        egui::Area::new(egui::Id::unique("target_info"))
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 12.0))
            .interactable(false)
            .show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 40.0).clamp(100.0, 320.0));
                egui::Frame::new()
                    .fill(skin::PANEL)
                    .stroke(egui::Stroke::new(1.0, skin::BORDER))
                    .inner_margin(8)
                    .show(ui, |ui| {
                        crate::ui::info::draw(ui, &card, icon);
                        if let Some(preview) = &preview {
                            ui.add_space(4.0);
                            crate::ui::chest_preview::draw(ui, preview, &preview_icons);
                        }
                    });
            })
            .response
            .rect
            .bottom()
    }
}
