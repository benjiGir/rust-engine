//! Les écrans de la logistique : emballeuse, déballeuse, magasinier, guichet de commande et filtre
//! d'adresse. Tout vient des vues du serveur, et chaque geste lui est envoyé
//! (`voxel_sim::logistics::play`).

use engine_render::egui;
use glam::IVec3;
use voxel_sim::logistics::DepotKind;
use voxel_sim::logistics::mail::STATION_REACH;
use voxel_sim::logistics::play::{DepotView, ParcelAction};
use voxel_sim::net::protocol::{ClientMsg, ScreenAction};
use voxel_sim::server::screen_actions::ScreenView;

use crate::ui::skin;

/// Les quantités qu'un clic commande.
const AMOUNTS: [u32; 3] = [1, 16, 64];

/// Les saisies en cours : le bloc, son texte (adresse, réseau ou motif) et l'adresse de livraison.
#[derive(Debug, Default)]
pub(crate) struct Fields {
    pos: IVec3,
    label: String,
    delivery: String,
}

impl crate::VoxelGame {
    fn parcel(&mut self, action: ParcelAction) {
        self.send_now(ClientMsg::Screen(ScreenAction::Parcel(action)));
    }

    fn depot_shown(&self) -> Option<DepotView> {
        match self.shown_screen() {
            Some(ScreenView::Depot(view)) => Some(view.clone()),
            _ => None,
        }
    }

    /// Les saisies de l'écran du bloc `pos`, commencées avec ses textes actuels.
    fn fields(&mut self, pos: IVec3, label: &str, delivery: &str) -> Fields {
        match self.client.ui.depot_fields.take() {
            Some(fields) if fields.pos == pos => fields,
            _ => Fields {
                pos,
                label: label.to_string(),
                delivery: delivery.to_string(),
            },
        }
    }

    /// Le titre d'un écran de la logistique.
    pub(crate) fn depot_title(&self) -> String {
        match self.depot_shown().map(|v| v.kind) {
            Some(DepotKind::Packer) => "Emballeuse",
            Some(DepotKind::Unpacker) => "Déballeuse",
            Some(DepotKind::Stockkeeper) => "Magasinier",
            Some(DepotKind::Desk) => "Guichet de commande",
            Some(DepotKind::Mailbox) => "Boîte à courrier",
            Some(DepotKind::Gauge) => "Jauge de réapprovisionnement",
            None => "Colis",
        }
        .to_string()
    }

    /// L'emballeuse (ses neuf cases, le colis à droite) ou la déballeuse (le colis à gauche).
    pub(crate) fn packing_panel(&mut self, ui: &mut egui::Ui, pos: IVec3) {
        let Some(view) = self.depot_shown() else {
            ui.label("...");
            return;
        };
        if view.kind == DepotKind::Mailbox {
            self.mailbox_panel(ui, &view);
            return;
        }
        let packer = view.kind == DepotKind::Packer;
        if packer {
            let mut fields = self.fields(pos, &view.label, "");
            if let Some(text) = named_field(ui, "Adresse", &mut fields.label, "Noter") {
                self.parcel(ParcelAction::SetLabel(text));
            }
            self.client.ui.depot_fields = Some(fields);
            ui.label(if view.label.is_empty() {
                "Sans adresse : seul le filtre « * » laisse passer ces colis.".to_string()
            } else {
                format!("Les colis partent pour « {} ».", view.label)
            });
        }
        ui.add_space(4.0);
        let loose = engine_voxel::PARCEL_SLOTS;
        ui.horizontal(|ui| {
            // Emballeuse : cases 0 à 8 puis la sortie 9. Déballeuse : le colis 0 puis 1 à 9.
            if !packer {
                self.container_slot(ui, 0);
                ui.label("→");
            }
            let first = usize::from(!packer);
            crate::ui::layout::slots(ui, loose, 3, |ui, index| {
                self.container_slot(ui, index + first);
            });
            if packer {
                ui.label("→");
                self.container_slot(ui, engine_voxel::PACKER_OUTPUT);
            }
        });
        ui.label(if packer {
            "Part quand les neuf cases sont pleines, ou deux secondes après le dernier arrivage."
        } else {
            "Le colis se vide dans les neuf cases ; trémies et tubes les reprennent."
        });
    }

    /// La boîte à courrier : la destination, ce qui part et ce qui est arrivé.
    fn mailbox_panel(&mut self, ui: &mut egui::Ui, view: &DepotView) {
        match &view.station {
            Some(station) => ui.label(format!("Gare : {station}")),
            None => ui.label(
                egui::RichText::new(format!(
                    "Aucun panneau de gare à {STATION_REACH} blocs : le courrier ne circule pas."
                ))
                .color(skin::RED),
            ),
        };
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            ui.label("Envoyer à");
            let own = view.station.as_deref();
            for name in view.stations.iter().filter(|n| Some(n.as_str()) != own) {
                if ui.selectable_label(*name == view.label, name).clicked() {
                    chosen = Some(name.clone());
                }
            }
        });
        if let Some(name) = chosen {
            self.parcel(ParcelAction::SetLabel(name));
        }
        ui.add_space(4.0);
        // L'envoi à gauche, la réception à droite : l'inventaire reste visible dessous.
        let first = engine_voxel::MAILBOX_RECEIVED.start;
        ui.horizontal_top(|ui| {
            crate::ui::layout::slots(ui, engine_voxel::PARCEL_SLOTS, 3, |ui, index| {
                self.container_slot(ui, index);
            });
            ui.label("→");
            self.container_slot(ui, engine_voxel::PACKER_OUTPUT);
            // Pas de séparateur : il prendrait toute la hauteur de l'écran.
            ui.add_space(16.0);
            crate::ui::layout::slots(ui, engine_voxel::PARCEL_SLOTS, 3, |ui, index| {
                self.container_slot(ui, index + first);
            });
        });
        if view.label.is_empty() {
            ui.label("Choisis une gare : rien n'est emballé avant.");
        }
    }

    /// La jauge : son réseau, son adresse de livraison et ce qu'elle garde.
    fn gauge_panel(&mut self, ui: &mut egui::Ui, pos: IVec3, view: &DepotView) {
        let mut fields = self.fields(pos, &view.label, &view.delivery);
        if let Some(text) = named_field(ui, "Réseau", &mut fields.label, "Noter") {
            self.parcel(ParcelAction::SetLabel(text));
        }
        if let Some(text) = named_field(ui, "Livrer à", &mut fields.delivery, "Noter") {
            self.parcel(ParcelAction::SetDelivery(text));
        }
        self.client.ui.depot_fields = Some(fields);
        ui.add_space(6.0);
        if !view.on_chest {
            ui.label(egui::RichText::new("Pose la jauge sur un coffre.").color(skin::RED));
        }
        let Some((item, wanted)) = &view.target else {
            ui.label("Ferme, puis clic droit avec une pile : la jauge en gardera autant.");
            return;
        };
        let items = &self.client.content.items;
        let name = items
            .id(item)
            .map_or_else(|| item.clone(), |id| items.get(id).name.clone());
        ui.strong(format!("Garder {wanted} × {name}"));
        ui.label(format!(
            "Dans le coffre : {} · attendu : {}",
            view.held, view.expected
        ));
        if view.delivery.is_empty() {
            ui.label("Sans adresse de livraison, rien n'est commandé.");
        }
        if ui.button("Ne plus surveiller").clicked() {
            self.parcel(ParcelAction::ForgetTarget);
        }
    }

    /// Le magasinier ou le guichet.
    pub(crate) fn desk_panel(&mut self, ui: &mut egui::Ui, pos: IVec3) {
        let Some(view) = self.depot_shown() else {
            ui.label("...");
            return;
        };
        if view.kind == DepotKind::Gauge {
            self.gauge_panel(ui, pos, &view);
            return;
        }
        let mut fields = self.fields(pos, &view.label, &view.delivery);
        if let Some(text) = named_field(ui, "Réseau", &mut fields.label, "Noter") {
            self.parcel(ParcelAction::SetLabel(text));
        }
        let network = if view.label.is_empty() {
            voxel_sim::logistics::DEFAULT_NETWORK
        } else {
            &view.label
        };
        let desk = view.kind == DepotKind::Desk;
        if desk {
            if let Some(text) = named_field(ui, "Livrer à", &mut fields.delivery, "Noter") {
                self.parcel(ParcelAction::SetDelivery(text));
            }
            ui.label(format!(
                "Réseau « {network} » : {} magasinier(s), {} avec une emballeuse. Livraison : {}.",
                view.keepers,
                view.served,
                if view.delivery.is_empty() {
                    "sans adresse"
                } else {
                    &view.delivery
                }
            ));
        } else if !view.on_chest {
            ui.label(egui::RichText::new("Pose le magasinier sur un coffre.").color(skin::RED));
        } else {
            ui.label(format!(
                "Ce coffre fait partie du réseau « {network} » ({} magasinier(s)).",
                view.keepers
            ));
        }
        self.client.ui.depot_fields = Some(fields);
        ui.add_space(6.0);
        ui.strong(if desk {
            "Stock du réseau"
        } else {
            "Contenu du coffre"
        });
        if view.stock.is_empty() {
            ui.label("Rien.");
        }
        let height = (ui.ctx().content_rect().height() * 0.3).max(100.0);
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("depot_stock")
            .max_height(height)
            .show(ui, |ui| {
                for line in &view.stock {
                    let name = self.stack_name(&line.item, line.damage);
                    ui.horizontal(|ui| {
                        ui.label(format!("{} × {name}", line.count));
                        if !desk {
                            return;
                        }
                        for amount in AMOUNTS {
                            if ui
                                .add_enabled(
                                    line.available > 0,
                                    egui::Button::new(format!("+{amount}")),
                                )
                                .clicked()
                            {
                                action = Some(ParcelAction::Order {
                                    item: line.item.clone(),
                                    damage: line.damage,
                                    count: amount,
                                });
                            }
                        }
                    });
                }
            });
        if desk {
            ui.add_space(6.0);
            ui.strong("Commandes en cours");
            if view.orders.is_empty() {
                ui.label("Aucune.");
            }
            for line in &view.orders {
                let order = &line.order;
                let name = self.stack_name(&order.item, order.damage);
                let to = if order.address.is_empty() {
                    "sans adresse"
                } else {
                    &order.address
                };
                ui.horizontal(|ui| {
                    ui.label(format!("{} × {name} → {to}", order.remaining));
                    if ui.button("Annuler").clicked() {
                        action = Some(ParcelAction::Cancel(order.id));
                    }
                });
                ui.label(
                    egui::RichText::new(&line.status)
                        .color(skin::MUTED)
                        .size(11.0),
                );
            }
        }
        if let Some(action) = action {
            self.parcel(action);
        }
    }

    /// Le filtre d'adresse d'une trémie, d'une goulotte ou d'un tunnel.
    pub(crate) fn address_filter_panel(&mut self, ui: &mut egui::Ui, pos: IVec3) {
        let Some(ScreenView::AddressFilter(filter)) = self.shown_screen().cloned() else {
            ui.label("...");
            return;
        };
        let pattern = filter.as_deref().and_then(|f| f.strip_prefix('@'));
        ui.label(match (&filter, pattern) {
            (_, Some(pattern)) => format!("Ne laisse passer que les colis pour « {pattern} »."),
            (Some(item), None) => format!("Ne laisse passer que : {}.", self.stack_name(item, 0)),
            (None, _) => "Tout passe.".to_string(),
        });
        let mut fields = self.fields(pos, pattern.unwrap_or_default(), "");
        if let Some(text) = named_field(ui, "Adresse", &mut fields.label, "Filtrer") {
            self.parcel(ParcelAction::SetFilter(text));
        }
        if ui.button("Retirer le filtre").clicked() {
            fields.label.clear();
            self.parcel(ParcelAction::SetFilter(String::new()));
        }
        self.client.ui.depot_fields = Some(fields);
        ui.label("Une étoile remplace n'importe quels caractères : « atelier/* » ou « * ».");
    }

    /// Le nom d'une pile d'un stock (un colis dit son adresse).
    fn stack_name(&self, key: &str, damage: u32) -> String {
        let name = self.client.content.items.id(key).map_or_else(
            || key.to_string(),
            |id| self.client.content.items.get(id).name.clone(),
        );
        match voxel_sim::logistics::shown_parcel(damage) {
            Some(parcel) if !parcel.address.is_empty() => {
                format!("{name} pour « {} »", parcel.address)
            }
            _ if voxel_sim::player::item_data::is_extended(damage) => {
                format!("{name} (particulier)")
            }
            _ => name,
        }
    }
}

/// Une ligne « nom, saisie, bouton » ; renvoie le texte quand il est validé.
pub(crate) fn named_field(
    ui: &mut egui::Ui,
    name: &str,
    text: &mut String,
    button: &str,
) -> Option<String> {
    let mut done = false;
    ui.horizontal(|ui| {
        ui.label(name);
        let field = ui.add(
            egui::TextEdit::singleline(text)
                .id_salt(name)
                .char_limit(engine_voxel::ADDRESS_MAX)
                .text_color(skin::TEXT)
                .desired_width((ui.available_width() - 90.0).clamp(80.0, 240.0)),
        );
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        done = ui.button(button).clicked() || entered;
    });
    done.then(|| text.clone())
}
