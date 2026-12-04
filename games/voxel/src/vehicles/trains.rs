//! Les écrans des trains : la gare, la feuille de route, et ce qu'une locomotive montre de son
//! horaire. Les grands trains reprennent ces écrans pour leurs panneaux de gare et leurs
//! horaires. Tout vient des vues du serveur, et chaque geste lui est envoyé
//! (`voxel_sim::vehicles::trains::play`).

use engine_render::egui;
use voxel_sim::net::protocol::{ClientMsg, ScreenAction};
use voxel_sim::railway::schedule::departure_label;
use voxel_sim::server::screen_actions::ScreenView;
use voxel_sim::server::screens::Screen;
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
            let missing = if matches!(self.client.ui.screen, Screen::Halt(_)) {
                "Aucune grande voie à 3 blocs de ce panneau."
            } else {
                "Aucun rail ne touche cette gare."
            };
            ui.label(egui::RichText::new(missing).color(crate::ui::skin::RED));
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
        // L'horaire d'un grand train, ou la feuille de route des wagonnets.
        let great = self.client.ui.screen == Screen::Timetable;
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("route_stops")
            .max_height((ui.ctx().content_rect().height() * 0.5).max(120.0))
            .show(ui, |ui| {
                if view.stops.is_empty() {
                    ui.label("Aucun arrêt. Ajoute une gare ci-dessous.");
                }
                for (i, stop) in view.stops.iter().enumerate() {
                    if let Some(chosen) = stop_editor(ui, i, view.stops.len(), stop, great) {
                        action = Some(chosen);
                    }
                    ui.separator();
                }
            });
        ui.strong("Ajouter un arrêt");
        if view.stations.is_empty() {
            ui.label(if great {
                "Aucune gare ici : pose un panneau de gare près de la grande voie."
            } else {
                "Aucune gare ici : pose une gare contre un rail."
            });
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
        ui.label(if great {
            "Clic droit sur le poste de conduite d'un train pour l'y ranger."
        } else {
            "Clic droit sur une locomotive pour l'y ranger."
        });
        if let Some(action) = action {
            self.train(action);
        }
    }

    /// Sous le combustible d'une locomotive : son horaire.
    pub(crate) fn train_section(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        let great = matches!(self.client.ui.screen, Screen::ScheduledTrain(_));
        let Some(ScreenView::Train(view)) = self.shown_screen().cloned() else {
            ui.label(if great {
                "Ce train n'a plus d'horaire."
            } else {
                "Sans horaire. Clic droit avec une feuille de route pour la ranger ici."
            });
            return;
        };
        ui.strong(&view.status);
        for (i, stop) in view.stops.iter().enumerate() {
            let mark = if i == usize::from(view.next) {
                "▶"
            } else {
                "·"
            };
            let when = if great {
                departure_label(stop.departure)
            } else {
                stop.departure.label()
            };
            ui.label(format!("{mark} {} (départ {when})", stop.station));
        }
        let take = if great {
            "Reprendre l'horaire"
        } else {
            "Reprendre la feuille de route"
        };
        if ui.button(take).clicked() {
            self.train(TrainAction::TakeRoute);
        }
    }
}

/// Les lignes d'un arrêt ; renvoie le geste demandé. `great` : un horaire de grand train, dont
/// les départs sur le remplissage portent sur des coffres.
fn stop_editor(
    ui: &mut egui::Ui,
    i: usize,
    count: usize,
    stop: &Stop,
    great: bool,
) -> Option<TrainAction> {
    let (full, empty) = if great {
        ("coffres pleins", "coffres vides")
    } else {
        ("wagons pleins", "wagons vides")
    };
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
        let riders: &[(Departure, &str)] = if great {
            &[
                (Departure::Aboard, "un joueur à bord"),
                (Departure::Nobody, "personne à bord"),
            ]
        } else {
            &[]
        };
        for &(departure, text) in [
            (Departure::Full, full),
            (Departure::Empty, empty),
            (Departure::Signal, "au signal"),
            (Departure::Pass, "sans arrêt"),
        ]
        .iter()
        .chain(riders)
        {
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
