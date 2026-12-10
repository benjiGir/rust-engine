//! Les menus : le menu principal (avec le choix et la création des mondes), la pause et
//! les options.
//!
//! C'est une petite **machine à états** : le jeu est dans un [`Mode`] (menu principal,
//! jeu, pause), et chaque menu a ses pages. Un bouton change de page, ou demande à
//! l'application de changer de monde ([`Request`]) : charger un monde, revenir au menu,
//! quitter. L'application décharge alors proprement le monde courant (sauvegarde,
//! maillages libérés) et en crée un autre, sans relancer le programme.

use std::path::PathBuf;
use std::time::SystemTime;

use engine_render::egui::{self, RichText};

use crate::{Launch, Mode, Request, VoxelGame, project_root};

/// Les pages du menu principal.
#[derive(Debug, Clone, PartialEq)]
pub enum TitlePage {
    Main,
    /// Le choix d'un monde ; `confirm` : le monde dont on confirme la suppression.
    Worlds {
        confirm: Option<String>,
    },
    /// La création d'un monde : son nom et sa graine (vide : au hasard).
    NewWorld {
        name: String,
        seed: String,
        /// 0 paisible, 1 normale, 2 difficile.
        difficulty: u8,
        error: Option<String>,
    },
    Options,
    /// Les packs de textures et de shaders s'ouvrent depuis les options (onglet Graphismes),
    /// et y reviennent.
    TexturePacks {
        selected: voxel_sim::settings::TexturePack,
    },
    ShaderPacks(crate::render::shader_packs::Selection),
    /// Rejoindre une partie : celles annoncées sur le réseau local, ou une adresse.
    Join {
        address: String,
        error: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum PausePage {
    Main,
    Options,
    TexturePacks {
        selected: voxel_sim::settings::TexturePack,
    },
    ShaderPacks(crate::render::shader_packs::Selection),
    /// Les réglages de la partie en cours : réseau local, règles de l'hôte, mods.
    Game,
    /// La page d'options d'un mod (son identifiant).
    ModOptions(String),
}

/// Un monde sauvegardé, tel qu'affiché dans la liste.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedWorld {
    pub name: String,
    pub dir: PathBuf,
    /// La date de la dernière sauvegarde, lisible.
    pub date: String,
    pub modified: SystemTime,
    pub seed: Option<u32>,
    /// Pourquoi ce monde ne peut plus s'ouvrir (une génération retirée, un jeu plus récent) ;
    /// `None` : il s'ouvre.
    pub unplayable: Option<String>,
}

/// Les mondes du dossier `saves/`, du plus récent au plus ancien.
pub fn saved_worlds() -> Vec<SavedWorld> {
    let dir = voxel_sim::paths::get().saves.clone();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut worlds: Vec<SavedWorld> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("world.ron").exists())
        .map(|path| saved_world(&path))
        .collect();
    worlds.sort_by_key(|w| std::cmp::Reverse(w.modified));
    worlds
}

/// Ce que la liste des mondes montre du monde enregistré dans `path`.
fn saved_world(path: &std::path::Path) -> SavedWorld {
    let meta_file = path.join("world.ron");
    let modified = std::fs::metadata(&meta_file)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    // Un `world.ron` illisible (ou d'une génération retirée) : le monde est listé, avec la raison.
    let loaded = engine_voxel::SaveStore::open(path).and_then(|store| store.load_meta());
    let (meta, mut unplayable) = match loaded {
        Ok(meta) => (meta, None),
        Err(err) => (None, Some(format!("{err:#}"))),
    };
    let seed = meta.as_ref().map(|meta| meta.seed);
    if let Some(err) = meta
        .as_ref()
        .and_then(|meta| meta.generation_version().err())
    {
        unplayable = Some(format!("{err:#}"));
    }
    SavedWorld {
        name: path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("?")
            .to_string(),
        dir: path.to_path_buf(),
        date: format_date(modified),
        modified,
        seed,
        unplayable,
    }
}

/// « 2026-11-09 12:45 » (heure UTC), sans bibliothèque de dates : on compte les jours
/// depuis 1970 et on les convertit en année, mois, jour (l'algorithme « civil from days »
/// de Howard Hinnant).
pub fn format_date(time: SystemTime) -> String {
    let secs = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60
    )
}

/// Un nom de dossier sûr : lettres, chiffres, `-` et `_` (les autres caractères deviennent `_`).
pub fn sanitize(name: &str) -> String {
    name.trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Une graine : un nombre, ou un texte quelconque (haché), ou le hasard si vide.
pub fn parse_seed(text: &str) -> u32 {
    let text = text.trim();
    if text.is_empty() {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        return (now.as_nanos() as u32) ^ 0x9E37_79B9;
    }
    text.parse().unwrap_or_else(|_| {
        // FNV-1a : un hachage simple et stable, « montagne » donne toujours le même monde.
        text.bytes().fold(0x811C_9DC5u32, |h, b| {
            (h ^ b as u32).wrapping_mul(0x0100_0193)
        })
    })
}

/// Les largeurs des pages de menu : une par famille de page.
pub(crate) mod width {
    /// Le menu principal, avec son logo.
    pub const TITLE: f32 = 500.0;
    /// Les pages denses : options, packs.
    pub const WIDE: f32 = 640.0;
    /// La liste des mondes.
    pub const WORLDS: f32 = 600.0;
    /// Les petites pages : pause, formulaires.
    pub const NARROW: f32 = 360.0;
}

/// Un gros bouton de menu.
pub(crate) fn button(ui: &mut egui::Ui, text: &str) -> bool {
    crate::ui::skin::menu_button(ui, text)
}

impl VoxelGame {
    /// Le menu ouvert (menu principal ou pause), par-dessus le monde.
    pub(crate) fn draw_menus(&mut self, ctx: &egui::Context) {
        match self.mode.clone() {
            Mode::Title(page) => self.draw_title(ctx, page),
            Mode::Paused(page) => self.draw_pause(ctx, page),
            Mode::Dead(message) => self.draw_dead(ctx, &message),
            Mode::Playing => {}
        }
    }

    /// Une page de menu. La largeur est déclarée par la page elle-même (voir [`width`]).
    pub(crate) fn menu_window(
        ctx: &egui::Context,
        title: &str,
        width: f32,
        add: impl FnOnce(&mut egui::Ui),
    ) {
        crate::ui::layout::menu(ctx, title, width, add);
    }

    fn draw_title(&mut self, ctx: &egui::Context, page: TitlePage) {
        match page {
            TitlePage::Main => Self::menu_window(ctx, "Voxel", width::TITLE, |ui| {
                if button(ui, "Jouer") {
                    self.client.worlds = saved_worlds();
                    self.mode = Mode::Title(TitlePage::Worlds { confirm: None });
                }
                if button(ui, "Multijoueur") {
                    self.mode = Mode::Title(TitlePage::Join {
                        address: String::new(),
                        error: None,
                    });
                }
                if button(ui, "Options") {
                    self.mode = Mode::Title(TitlePage::Options);
                }
                ui.add_space(10.0);
                if button(ui, "Quitter") {
                    self.client.request = Some(Request::Quit);
                }
            }),
            TitlePage::Worlds { confirm } => {
                Self::menu_window(ctx, "Mondes", width::WORLDS, |ui| {
                    if button(ui, "Nouveau monde") {
                        self.mode = Mode::Title(TitlePage::NewWorld {
                            name: "Nouveau monde".into(),
                            seed: String::new(),
                            difficulty: 1,
                            error: None,
                        });
                    }
                    ui.add_space(6.0);
                    if self.client.worlds.is_empty() {
                        ui.label("Aucun monde sauvegardé.");
                    }
                    let mut delete = None;
                    egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .show(ui, |ui| {
                            for world in self.client.worlds.clone() {
                                ui.vertical(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(&world.name).strong().size(16.0));
                                        let seed = world
                                            .seed
                                            .map_or(String::new(), |s| format!(" — graine {s}"));
                                        ui.label(format!("{}{seed}", world.date));
                                        if let Some(reason) = &world.unplayable {
                                            ui.label(
                                                RichText::new(reason).color(crate::ui::skin::RED),
                                            );
                                        }
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        if confirm.as_deref() == Some(world.name.as_str()) {
                                            if ui.button("Annuler").clicked() {
                                                self.mode = Mode::Title(TitlePage::Worlds {
                                                    confirm: None,
                                                });
                                            }
                                            if ui
                                                .button(
                                                    RichText::new("Supprimer définitivement")
                                                        .color(crate::ui::skin::RED),
                                                )
                                                .clicked()
                                            {
                                                delete = Some(world.clone());
                                            }
                                        } else {
                                            if ui.button("Supprimer").clicked() {
                                                self.mode = Mode::Title(TitlePage::Worlds {
                                                    confirm: Some(world.name.clone()),
                                                });
                                            }
                                            if world.unplayable.is_none()
                                                && ui
                                                    .button(RichText::new("Jouer").strong())
                                                    .clicked()
                                            {
                                                self.client.request = Some(Request::Play(Launch {
                                                    world: Some(world.dir.clone()),
                                                    seed: None,
                                                    title: false,
                                                    difficulty: None,
                                                    dimension: None,
                                                    join: None,
                                                }));
                                            }
                                        }
                                    });
                                });
                                ui.separator();
                            }
                        });
                    if let Some(world) = delete {
                        match std::fs::remove_dir_all(&world.dir) {
                            Ok(()) => log::info!("monde « {} » supprimé", world.name),
                            Err(err) => {
                                log::error!("suppression de {} : {err}", world.dir.display())
                            }
                        }
                        self.client.worlds = saved_worlds();
                        self.mode = Mode::Title(TitlePage::Worlds { confirm: None });
                    }
                    if button(ui, "Retour") {
                        self.mode = Mode::Title(TitlePage::Main);
                    }
                })
            }
            TitlePage::NewWorld {
                mut name,
                mut seed,
                mut difficulty,
                error,
            } => {
                let mut create = false;
                let mut back = false;
                Self::menu_window(ctx, "Nouveau monde", width::NARROW, |ui| {
                    ui.label("Nom");
                    ui.add(
                        egui::TextEdit::singleline(&mut name)
                            .desired_width(ui.available_width().min(260.0)),
                    );
                    ui.label("Graine (vide : au hasard ; un nombre ou un mot)");
                    ui.add(
                        egui::TextEdit::singleline(&mut seed)
                            .desired_width(ui.available_width().min(260.0)),
                    );
                    ui.label("Difficulté");
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut difficulty, 0, "Paisible");
                        ui.selectable_value(&mut difficulty, 1, "Normale");
                        ui.selectable_value(&mut difficulty, 2, "Difficile");
                    });
                    ui.label(match difficulty {
                        0 => "Aucune créature hostile.",
                        2 => "Les créatures frappent plus fort.",
                        _ => "Le jeu tel qu'il est prévu.",
                    });
                    if let Some(error) = &error {
                        ui.label(RichText::new(error).color(crate::ui::skin::RED));
                    }
                    ui.add_space(8.0);
                    create = button(ui, "Créer");
                    back = button(ui, "Retour");
                });
                let mut page = TitlePage::NewWorld {
                    name: name.clone(),
                    seed: seed.clone(),
                    difficulty,
                    error,
                };
                if create {
                    let folder = sanitize(&name);
                    let dir = voxel_sim::paths::get().saves.join(&folder);
                    if folder.is_empty() {
                        page = TitlePage::NewWorld {
                            name,
                            seed,
                            difficulty,
                            error: Some("Donne un nom au monde.".into()),
                        };
                    } else if dir.exists() {
                        page = TitlePage::NewWorld {
                            name,
                            seed,
                            difficulty,
                            error: Some(format!("« {folder} » existe déjà.")),
                        };
                    } else {
                        self.client.request = Some(Request::Play(Launch {
                            world: Some(dir),
                            seed: Some(parse_seed(&seed)),
                            title: false,
                            difficulty: Some(difficulty),
                            dimension: None,
                            join: None,
                        }));
                    }
                }
                self.mode = Mode::Title(if back {
                    TitlePage::Worlds { confirm: None }
                } else {
                    page
                });
            }
            TitlePage::Options => Self::menu_window(ctx, "Options", width::WIDE, |ui| {
                if self.options_panel(ui) {
                    self.mode = Mode::Title(TitlePage::Main);
                }
            }),
            TitlePage::TexturePacks { mut selected } => {
                self.mode = Mode::Title(if self.texture_panel(ctx, &mut selected) {
                    TitlePage::Options
                } else {
                    TitlePage::TexturePacks { selected }
                });
            }
            TitlePage::ShaderPacks(mut selection) => {
                self.mode = Mode::Title(if self.shader_panel(ctx, &mut selection) {
                    TitlePage::Options
                } else {
                    TitlePage::ShaderPacks(selection)
                });
            }
            TitlePage::Join { mut address, error } => {
                // Les parties annoncées sur le réseau local (voir `engine_net::lan`).
                if self.client.lan.is_none() {
                    match engine_net::Discovery::new(engine_net::ANNOUNCE_PORT) {
                        Ok(discovery) => self.client.lan = Some(discovery),
                        Err(err) => log::warn!("écoute des annonces impossible : {err}"),
                    }
                }
                let games = self
                    .client
                    .lan
                    .as_mut()
                    .map(|l| l.poll())
                    .unwrap_or_default();
                let mut join = None;
                let mut back = false;
                Self::menu_window(ctx, "Multijoueur", width::NARROW, |ui| {
                    if games.is_empty() {
                        ui.label("Aucune partie annoncée sur le réseau local.");
                    }
                    for game in &games {
                        if button(ui, &format!("{} ({})", game.name, game.address)) {
                            join = Some(game.address.to_string());
                        }
                    }
                    ui.add_space(8.0);
                    ui.label("Adresse (hôte:port)");
                    ui.add(
                        egui::TextEdit::singleline(&mut address)
                            .desired_width(ui.available_width().min(260.0)),
                    );
                    if let Some(error) = &error {
                        ui.label(RichText::new(error).color(crate::ui::skin::RED));
                    }
                    ui.add_space(8.0);
                    if button(ui, "Rejoindre") && !address.trim().is_empty() {
                        let address = address.trim();
                        join = Some(if address.contains(':') {
                            address.to_string()
                        } else {
                            format!("{address}:{}", voxel_sim::net::host::DEFAULT_PORT)
                        });
                    }
                    back = button(ui, "Retour");
                });
                if let Some(address) = join {
                    self.client.request = Some(Request::Play(Launch {
                        world: None,
                        seed: None,
                        title: false,
                        difficulty: None,
                        dimension: None,
                        join: Some(address),
                    }));
                }
                self.mode = Mode::Title(if back {
                    self.client.lan = None;
                    TitlePage::Main
                } else {
                    TitlePage::Join { address, error }
                });
            }
        }
    }

    /// La page des packs de textures, commune au titre et à la pause. Renvoie `true` quand on
    /// la quitte (« Appliquer » enregistre d'abord le choix, « Retour » l'abandonne).
    fn texture_panel(
        &mut self,
        ctx: &egui::Context,
        selected: &mut voxel_sim::settings::TexturePack,
    ) -> bool {
        use crate::render::texture_packs::{Action, panel};
        let mut action = Action::None;
        Self::menu_window(ctx, "Packs de textures", width::WIDE, |ui| {
            action = panel(
                ui,
                &voxel_sim::paths::get().texture_pack_dirs(),
                selected,
                self.settings.texture_pack,
            );
        });
        match action {
            Action::None => false,
            Action::Back => true,
            Action::Apply => {
                self.settings.texture_pack = *selected;
                self.settings.save(&project_root());
                true
            }
        }
    }

    fn shader_selection(&self) -> crate::render::shader_packs::Selection {
        crate::render::shader_packs::Selection::open(
            &voxel_sim::paths::get().shader_pack_dirs(),
            self.settings.shader_pack.as_deref(),
        )
    }

    fn shader_panel(
        &mut self,
        ctx: &egui::Context,
        selection: &mut crate::render::shader_packs::Selection,
    ) -> bool {
        use crate::render::shader_packs::{self, Action};
        let mut action = Action::None;
        Self::menu_window(ctx, "Packs de shaders", width::WIDE, |ui| {
            action = shader_packs::panel(ui, selection, self.settings.shader_pack.as_deref());
        });
        match action {
            Action::None => false,
            Action::Back => true,
            Action::Apply => match shader_packs::apply(
                &mut self.client.renderer,
                &voxel_sim::paths::get().shader_pack_dirs(),
                selection.selected.as_deref(),
            ) {
                Ok(()) => {
                    self.settings.shader_pack.clone_from(&selection.selected);
                    self.settings.save(&project_root());
                    true
                }
                Err(error) => {
                    selection.error = Some(format!("{error:#}"));
                    false
                }
            },
        }
    }

    fn draw_pause(&mut self, ctx: &egui::Context, page: PausePage) {
        match page {
            PausePage::Main => Self::menu_window(ctx, "Pause", width::NARROW, |ui| {
                if button(ui, "Reprendre") {
                    self.mode = Mode::Playing;
                }
                if button(ui, "Options") {
                    self.mode = Mode::Paused(PausePage::Options);
                }
                if button(ui, "Partie") {
                    self.mode = Mode::Paused(PausePage::Game);
                }
                ui.add_space(10.0);
                let label = if self.server.store.is_some() {
                    "Sauvegarder et retourner au menu"
                } else {
                    "Retourner au menu"
                };
                if button(ui, label) {
                    self.client.request = Some(Request::Title);
                }
            }),
            PausePage::Options => Self::menu_window(ctx, "Options", width::WIDE, |ui| {
                if self.options_panel(ui) {
                    self.mode = Mode::Paused(PausePage::Main);
                }
            }),
            PausePage::TexturePacks { mut selected } => {
                self.mode = Mode::Paused(if self.texture_panel(ctx, &mut selected) {
                    PausePage::Options
                } else {
                    PausePage::TexturePacks { selected }
                });
            }
            PausePage::ShaderPacks(mut selection) => {
                self.mode = Mode::Paused(if self.shader_panel(ctx, &mut selection) {
                    PausePage::Options
                } else {
                    PausePage::ShaderPacks(selection)
                });
            }
            PausePage::Game => Self::menu_window(ctx, "Partie", width::NARROW, |ui| {
                self.game_panel(ui);
            }),
            PausePage::ModOptions(id) => {
                let title = self
                    .server
                    .mods
                    .options_mods
                    .iter()
                    .find(|(m, _)| *m == id)
                    .map_or_else(|| id.clone(), |(_, name)| name.clone());
                Self::menu_window(ctx, &title, width::NARROW, |ui| {
                    // Le menu est sorti de l'état pendant le dessin ; les actions sont mises en file.
                    if let Some((owner, mut menu)) = self.client.ui.options_menu.take() {
                        let mut events = Vec::new();
                        crate::ui::widgets::draw_widgets(
                            ui,
                            &mut menu.widgets,
                            &mut events,
                            &mut |ui, _, _, _| {
                                ui.label("(cases d'inventaire indisponibles ici)");
                            },
                        );
                        self.client.ui.options_menu = Some((owner, menu));
                        self.client.ui.options_events.extend(events);
                    } else {
                        ui.label("Ce mod n'a pas de réglages à afficher.");
                    }
                    ui.add_space(8.0);
                    if button(ui, "Retour") {
                        self.leave_mod_options();
                        self.mode = Mode::Paused(PausePage::Game);
                    }
                });
            }
        }
    }

    /// La page « Partie » : tout ce qui règle la partie en cours, par sections. Les règles
    /// de l'hôte ne sont proposées qu'à l'hôte ; la page des mods, que s'il y en a.
    fn game_panel(&mut self, ui: &mut egui::Ui) {
        if self.hosting() {
            ui.label(RichText::new("Réseau").strong());
            if self.server.net.is_none() {
                if button(ui, "Ouvrir au réseau local") {
                    match self.server.open_lan(voxel_sim::net::host::DEFAULT_PORT) {
                        Ok(port) => self
                            .server
                            .toast(&format!("Partie ouverte au réseau local (port {port})")),
                        Err(err) => self.server.toast(&format!("Impossible d'ouvrir : {err}")),
                    }
                }
            } else if let Some(net) = &self.server.net {
                ui.label(format!(
                    "Ouverte au réseau local, port {} ({} invité(s))",
                    net.port(),
                    net.peer_count()
                ));
                ui.checkbox(
                    &mut self.server.guests_command,
                    "Commandes pour les invités (/give, /time, /tp…)",
                );
            }
            ui.add_space(8.0);
            ui.label(RichText::new("Règles").strong());
            ui.checkbox(&mut self.server.derailment, "Les trains peuvent dérailler");
            ui.checkbox(&mut self.server.fires.spread, "Le feu se propage");
            ui.horizontal(|ui| {
                ui.label("Vitesse max. des wagons (blocs/s)");
            });
            ui.add(egui::Slider::new(&mut self.settings.cart_max_speed, 1.0..=30.0).step_by(0.5));
            ui.add_space(8.0);
        }
        let mods = self.server.mods.options_mods.clone();
        if !mods.is_empty() {
            ui.label(RichText::new("Mods").strong());
            for (id, name) in mods {
                if button(ui, &name) {
                    self.open_mod_options(&id);
                }
            }
            ui.add_space(8.0);
        }
        if button(ui, "Retour") {
            self.settings.save(&project_root());
            self.mode = Mode::Paused(PausePage::Main);
        }
    }

    /// Les options, communes au menu principal et à la pause. Renvoie `true` quand on
    /// clique « Retour » (les options sont alors enregistrées et appliquées).
    fn options_panel(&mut self, ui: &mut egui::Ui) -> bool {
        let navigation =
            crate::ui::options::panel(ui, &mut self.settings, &mut self.client.waiting_key);
        self.apply_settings();
        use crate::ui::options::Navigation;
        if matches!(navigation, Navigation::Textures | Navigation::Shaders) {
            self.client.waiting_key = None;
            self.settings.save(&project_root());
            let title = matches!(self.mode, Mode::Title(_));
            let textures = navigation == Navigation::Textures;
            let selected = self.settings.texture_pack;
            self.mode = match (title, textures) {
                (true, true) => Mode::Title(TitlePage::TexturePacks { selected }),
                (true, false) => Mode::Title(TitlePage::ShaderPacks(self.shader_selection())),
                (false, true) => Mode::Paused(PausePage::TexturePacks { selected }),
                (false, false) => Mode::Paused(PausePage::ShaderPacks(self.shader_selection())),
            };
        }
        if navigation == Navigation::Back {
            self.client.waiting_key = None;
            self.settings.save(&project_root());
            self.client.renderer.set_vsync(self.settings.vsync);
            return true;
        }
        false
    }

    /// Applique les options qui ne demandent pas de recharger le monde.
    pub(crate) fn apply_settings(&mut self) {
        self.client.camera.fov_y = self.settings.fov.to_radians();
        self.client.renderer.water_reflections = self.settings.water_reflections;
        self.client.renderer.temporal_aa = self.settings.temporal_aa;
        self.client.hand.visible = self.settings.show_arm && !matches!(self.mode, Mode::Title(_));
        if let Some(audio) = &mut self.client.audio {
            let (effects, music) = self.settings.volumes();
            audio.set_volumes(effects, music);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_formatted() {
        let time = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_762_692_300);
        assert_eq!(format_date(time), "2025-11-09 12:45");
        assert_eq!(format_date(SystemTime::UNIX_EPOCH), "1970-01-01 00:00");
    }

    /// Un monde de la génération v2 (retirée) est listé avec la raison, pour ne pas proposer de le
    /// jouer ; un monde v1 ou v3 se joue.
    #[test]
    fn a_retired_v2_world_is_listed_as_unplayable() {
        let root = std::env::temp_dir().join(format!("voxel-menus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // Une configuration de génération réelle (celle d'un monde neuf), dont on change le numéro.
        let blocks = engine_voxel::BlockRegistry::builtin();
        let (dims, _) = voxel_sim::world::dimensions::open_versioned(
            &blocks,
            &[],
            None,
            None,
            None,
            engine_voxel::GenerationVersion::V3,
        )
        .unwrap();
        let world = |name: &str, version: Option<u32>| {
            let dir = root.join(name);
            let store = engine_voxel::SaveStore::open(&dir).unwrap();
            let meta = engine_voxel::WorldMeta {
                format_version: engine_voxel::FORMAT_VERSION,
                seed: 7,
                time_of_day: 0.5,
                player: None,
                mods: Vec::new(),
                inventory: Vec::new(),
                items: None,
                difficulty: 1,
                derailment: true,
                fire_spread: true,
                dimension: String::new(),
                arriving: false,
                adventure: Default::default(),
                generation: version.map(|version| engine_voxel::GenerationMeta {
                    version,
                    ..dims.generation.clone()
                }),
            };
            store.save_meta(&meta).unwrap();
            saved_world(&dir)
        };
        let v2 = world("ancien_v2", Some(2));
        let reason = v2.unplayable.expect("un monde v2 ne se joue plus");
        assert!(reason.contains("v2"), "{reason}");
        assert!(world("monde_v3", Some(3)).unplayable.is_none());
        assert!(world("monde_sans_version", None).unplayable.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn names_and_seeds() {
        assert_eq!(sanitize(" Mon monde / 2 "), "Mon_monde___2");
        assert_eq!(parse_seed("42"), 42);
        assert_eq!(parse_seed("montagne"), parse_seed("montagne"));
        assert_ne!(parse_seed("montagne"), parse_seed("vallée"));
    }
}
