//! Les écrans des trains : la gare, la feuille de route, et ce qu'une locomotive montre de son
//! horaire. Tout vient des vues du serveur, et chaque geste lui est envoyé
//! (`voxel_sim::vehicles::trains::play`).

use engine_render::egui;
use voxel_sim::net::protocol::{ClientMsg, ScreenAction};
use voxel_sim::server::screen_actions::ScreenView;
use voxel_sim::vehicles::trains::play::TrainAction;
use voxel_sim::vehicles::trains::{Departure, MAX_STOPS, Stop};

/// Le pas des boutons « moins » et « plus » d'une attente, en secondes.
const WAIT_STEP: u16 = 5;

impl crate::VoxelGame {
    fn train(&mut self, action: TrainAction) {
        self.send_now(ClientMsg::Screen(ScreenAction::Train(action)));
    }

    /// L'écran d'une gare : son nom, et les trains qu'elle voit.
    pub(crate) fn station_panel(&mut self, ui: &mut egui::Ui, pos: glam::IVec3) {
        let Some(ScreenView::Station(view)) = self.shown_screen().cloned() else {
            ui.label("...");
            return;
        };
        // La saisie commence avec le nom actuel de la gare.
        let mut name = match self.client.ui.station_name.take() {
            Some((at, name)) if at == pos => name,
            _ => view.name.clone(),
        };
        let mut rename = false;
        ui.horizontal(|ui| {
            ui.label("Nom");
            let field = ui.add(
                egui::TextEdit::singleline(&mut name)
                    .char_limit(engine_voxel::STATION_NAME_MAX)
                    .text_color(crate::ui::skin::TEXT)
                    .desired_width(ui.available_width().min(240.0)),
            );
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            rename = ui.button("Renommer").clicked() || entered;
        });
        if rename {
            self.train(TrainAction::Rename(name.clone()));
        }
        self.client.ui.station_name = Some((pos, name));
        ui.label(format!("Gare actuelle : {}", view.name));
        if !view.on_track {
            ui.label(
                egui::RichText::new("Aucun rail ne touche cette gare.").color(crate::ui::skin::RED),
            );
        }
        ui.add_space(6.0);
        ui.strong("À quai");
        if view.at_platform.is_empty() {
            ui.label("Personne.");
        }
        for line in &view.at_platform {
            ui.label(line);
        }
        if !view.expected.is_empty() {
            ui.add_space(4.0);
            ui.strong("Attendus");
            for line in &view.expected {
                ui.label(line);
            }
        }
        if view.powered {
            ui.add_space(4.0);
            ui.label("La gare reçoit un signal.");
        }
    }

    /// L'écran de la feuille de route tenue : ses arrêts et leur condition de départ.
    pub(crate) fn route_panel(&mut self, ui: &mut egui::Ui) {
        let Some(ScreenView::Route(view)) = self.shown_screen().cloned() else {
            ui.label("...");
            return;
        };
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("route_stops")
            .max_height((ui.ctx().content_rect().height() * 0.5).max(120.0))
            .show(ui, |ui| {
                if view.stops.is_empty() {
                    ui.label("Aucun arrêt. Ajoute une gare ci-dessous.");
                }
                for (i, stop) in view.stops.iter().enumerate() {
                    if let Some(chosen) = stop_editor(ui, i, view.stops.len(), stop) {
                        action = Some(chosen);
                    }
                    ui.separator();
                }
            });
        ui.strong("Ajouter un arrêt");
        if view.stations.is_empty() {
            ui.label("Aucune gare ici : pose une gare contre un rail.");
        }
        ui.horizontal_wrapped(|ui| {
            for station in &view.stations {
                if ui
                    .add_enabled(
                        view.stops.len() < MAX_STOPS,
                        egui::Button::new(format!("+ {station}")),
                    )
                    .clicked()
                {
                    action = Some(TrainAction::AddStop(station.clone()));
                }
            }
        });
        ui.add_space(4.0);
        ui.label("Clic droit sur une locomotive pour l'y ranger.");
        if let Some(action) = action {
            self.train(action);
        }
    }

    /// Sous le combustible d'une locomotive : son horaire.
    pub(crate) fn train_section(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        let Some(ScreenView::Train(view)) = self.shown_screen().cloned() else {
            ui.label("Sans horaire. Clic droit avec une feuille de route pour la ranger ici.");
            return;
        };
        ui.strong(&view.status);
        for (i, stop) in view.stops.iter().enumerate() {
            let mark = if i == usize::from(view.next) {
                "▶"
            } else {
                "·"
            };
            ui.label(format!(
                "{mark} {} (départ {})",
                stop.station,
                stop.departure.label()
            ));
        }
        if ui.button("Reprendre la feuille de route").clicked() {
            self.train(TrainAction::TakeRoute);
        }
    }
}

/// Les lignes d'un arrêt ; renvoie le geste demandé.
fn stop_editor(ui: &mut egui::Ui, i: usize, count: usize, stop: &Stop) -> Option<TrainAction> {
    let mut action = None;
    let index = i as u8;
    ui.horizontal_wrapped(|ui| {
        ui.strong(format!("{}. {}", i + 1, stop.station));
        if ui.add_enabled(i > 0, egui::Button::new("Monter")).clicked() {
            action = Some(TrainAction::MoveStop {
                stop: index,
                up: true,
            });
        }
        if ui
            .add_enabled(i + 1 < count, egui::Button::new("Descendre"))
            .clicked()
        {
            action = Some(TrainAction::MoveStop {
                stop: index,
                up: false,
            });
        }
        if ui.button("Retirer").clicked() {
            action = Some(TrainAction::RemoveStop(index));
        }
    });
    let set = |departure| TrainAction::SetDeparture {
        stop: index,
        departure,
    };
    ui.horizontal_wrapped(|ui| {
        ui.label("Départ");
        let waiting = matches!(stop.departure, Departure::Wait(_));
        if ui.selectable_label(waiting, "après un délai").clicked() && !waiting {
            action = Some(set(Departure::default()));
        }
        for (departure, text) in [
            (Departure::Full, "wagons pleins"),
            (Departure::Empty, "wagons vides"),
            (Departure::Signal, "au signal"),
        ] {
            if ui
                .selectable_label(stop.departure == departure, text)
                .clicked()
            {
                action = Some(set(departure));
            }
        }
    });
    if let Departure::Wait(seconds) = stop.departure {
        ui.horizontal(|ui| {
            if ui.button("− 5").clicked() {
                action = Some(set(Departure::Wait(
                    seconds.saturating_sub(WAIT_STEP).max(1),
                )));
            }
            ui.label(format!("{seconds} s"));
            if ui.button("+ 5").clicked() {
                // De 1 s, « plus 5 » revient sur les multiples de 5.
                action = Some(set(Departure::Wait((seconds / WAIT_STEP + 1) * WAIT_STEP)));
            }
        });
    }
    action
}
