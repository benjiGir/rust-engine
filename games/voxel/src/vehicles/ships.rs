//! La part fenêtre de `vehicles/ships.rs` : ses méthodes sur `VoxelGame` (voir le lot 8 du plan
//! multijoueur ; la simulation reste dans `vehicles/ships.rs`).

use crate::key_codes::KeyCodes;
use crate::*;
#[allow(unused_imports)]
use voxel_sim::vehicles::ships::*;

impl VoxelGame {
    /// La barre (gauche et droite) et, aux commandes d'une voiture, avant et arrière : envoyées
    /// au serveur quand elles changent (voir `update_helm`).
    pub(crate) fn update_ships(&mut self, ctx: &Context) {
        let keys = &self.settings.keys;
        let mut steer = f32::from(ctx.input.key_held(keys.key(Action::Right)) as u8)
            - f32::from(ctx.input.key_held(keys.key(Action::Left)) as u8);
        if self.client.view.driving.is_some() || self.client.view.piloting.is_some() {
            steer = (steer + self.remote.walk_right()).clamp(-1.0, 1.0);
        } else {
            // En prenant les commandes, le côté tenu est renvoyé.
            self.client.throttle_sent = 0.0;
        }
        if steer != self.client.steer_sent {
            self.client.steer_sent = steer;
            self.send_now(voxel_sim::net::protocol::ClientMsg::Steer(steer));
        }
        // La manche, tenue : saut et accroupi à un poste qui a des gouvernes et pas de flamme.
        let holds_stick = self.client.view.piloting.is_some_and(|g| g.stick);
        let stick = if holds_stick && !self.client.ui.inventory_open {
            let keys = &self.settings.keys;
            f32::from(ctx.input.key_held(keys.key(Action::Jump)) as u8)
                - f32::from(ctx.input.key_held(keys.key(Action::Descend)) as u8)
        } else {
            0.0
        };
        if stick != self.client.stick_sent {
            self.client.stick_sent = stick;
            self.send_now(voxel_sim::net::protocol::ClientMsg::Stick(stick));
        }
        if self.client.view.piloting.is_some() {
            self.push_levers(ctx);
        }
        if self.client.view.driving.is_none() {
            return;
        }
        let keys = &self.settings.keys;
        let held = f32::from(ctx.input.key_held(keys.key(Action::Forward)) as u8)
            - f32::from(ctx.input.key_held(keys.key(Action::Back)) as u8);
        // La commande `walk` d'un essai conduit comme les touches de marche.
        let throttle = (held + self.remote.walk_forward()).clamp(-1.0, 1.0);
        if throttle != self.client.throttle_sent {
            self.client.throttle_sent = throttle;
            self.send_now(voxel_sim::net::protocol::ClientMsg::Throttle(throttle));
        }
    }

    /// Chaque appui sur avancer, reculer, sauter ou descendre pousse une manette d'un cran.
    fn push_levers(&mut self, ctx: &Context) {
        if self.client.ui.inventory_open || !self.client.mouse_captured {
            return;
        }
        let keys = &self.settings.keys;
        let pushed = |up, down| {
            i8::from(ctx.input.key_pressed(keys.key(up)))
                - i8::from(ctx.input.key_pressed(keys.key(down)))
        };
        let flame = if self.client.view.piloting.is_some_and(|g| g.stick) {
            0
        } else {
            pushed(Action::Jump, Action::Descend)
        };
        let power = pushed(Action::Forward, Action::Back);
        if flame != 0 || power != 0 {
            self.send_now(voxel_sim::net::protocol::ClientMsg::Lever { flame, power });
        }
    }
}

impl VoxelGame {
    /// Aux commandes d'un vaisseau : les instruments et les touches.
    pub(crate) fn draw_piloting(&self, ctx: &egui::Context) {
        let Some(gauge) = self.client.view.piloting else {
            return;
        };
        let keys = &self.settings.keys;
        let label = |action| voxel_sim::quests::guide::key_label(keys.name(action));
        let climb = f32::from(gauge.climb) / 10.0;
        let speed = f32::from(gauge.speed) / 10.0;
        let air = if !gauge.braziers {
            String::new()
        } else if gauge.volume == 0 {
            " · pas d'enveloppe".to_string()
        } else {
            format!(" · air chaud {} % de {}", gauge.heat, gauge.volume)
        };
        let lever = if gauge.stick || !gauge.lever {
            String::new()
        } else {
            format!("flamme {}/{} · ", gauge.flame, engine_voxel::MAX_FLAME)
        };
        let heading = gauge
            .heading
            .map(|degrees| {
                const POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SO", "O", "NO"];
                let point = POINTS[usize::from((degrees + 22) / 45) % 8];
                format!("cap {degrees}° {point} · ")
            })
            .unwrap_or_default();
        let fire = if gauge.braziers { "feu" } else { "combustible" };
        let hold = gauge
            .hold
            .map(|h| format!(" · aérolithe à {h}"))
            .unwrap_or_default();
        let instruments = format!(
            "Hauteur {} ({climb:+.1}/s) · vitesse {speed:.1} · {heading}{lever}allure {:+}{air}{hold} · \
             {fire} {} s",
            gauge.altitude, gauge.power, gauge.fuel
        );
        let vertical = (gauge.stick || gauge.lever).then(|| {
            let what = if gauge.stick {
                "cabrer / piquer"
            } else {
                "flamme"
            };
            format!(
                "{} / {} {what} · ",
                label(Action::Jump),
                label(Action::Descend)
            )
        });
        let help = format!(
            "{}{} / {} allure · {} / {} cap · clic droit sur le poste : lâcher",
            vertical.unwrap_or_default(),
            label(Action::Forward),
            label(Action::Back),
            label(Action::Left),
            label(Action::Right)
        );
        egui::Area::new(egui::Id::unique("pilotage"))
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -120.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(crate::ui::skin::PANEL)
                    .stroke(egui::Stroke::new(1.0, crate::ui::skin::COPPER))
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        for line in [instruments, help] {
                            let text = egui::RichText::new(line).color(crate::ui::skin::TEXT);
                            ui.add(egui::Label::new(text).extend());
                        }
                    });
            });
    }
}

impl VoxelGame {
    /// Aux commandes d'une voiture : les touches et la vitesse, au-dessus de la barre d'objets.
    pub(crate) fn draw_driving(&self, ctx: &egui::Context) {
        let Some(speed) = self.client.view.driving else {
            return;
        };
        let keys = &self.settings.keys;
        let label = |action| voxel_sim::quests::guide::key_label(keys.name(action));
        let text = format!(
            "Aux commandes : {speed} km/h · {} avancer · {} reculer · {} / {} aux aiguillages · \
             {} siffler",
            label(Action::Forward),
            label(Action::Back),
            label(Action::Left),
            label(Action::Right),
            label(Action::Jump)
        );
        egui::Area::new(egui::Id::unique("conduite"))
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -120.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(crate::ui::skin::PANEL)
                    .stroke(egui::Stroke::new(1.0, crate::ui::skin::COPPER))
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        let text = egui::RichText::new(text).color(crate::ui::skin::TEXT);
                        ui.add(egui::Label::new(text).extend());
                    });
            });
    }
}

use engine_render::egui;

use crate::gpu_vertices;
use engine_render::{Aabb, MeshId, Renderer};
use engine_voxel::{CHUNK_SIZE, GridId, SubGrid};

mod flight_models;
use flight_models::FlightModels;
pub(crate) use flight_models::draw_parked_wheels;

/// Les maillages des structures mobiles sur le GPU.
#[derive(Default)]
pub struct GridMeshes {
    built: HashMap<GridId, Built>,
}

struct Built {
    revision: u64,
    /// Les chunks locaux : leur origine locale et leur maillage.
    chunks: Vec<(IVec3, MeshId)>,
    flight: FlightModels,
}

impl GridMeshes {
    /// Tous les maillages (pour le culling : ils sont toujours dessinés).
    pub fn ids(&self) -> impl Iterator<Item = MeshId> + '_ {
        self.built
            .values()
            .flat_map(|b| b.chunks.iter().map(|c| c.1))
    }

    /// Met les maillages à jour : remaille ce qui a changé, retire ce qui a disparu, et place
    /// chaque maillage selon la transformation actuelle de sa structure.
    pub fn sync(&mut self, renderer: &mut Renderer, grids: &[&SubGrid]) {
        let live: Vec<GridId> = grids.iter().map(|grid| grid.id).collect();
        let gone: Vec<GridId> = self
            .built
            .keys()
            .copied()
            .filter(|id| !live.contains(id))
            .collect();
        for id in gone {
            if let Some(built) = self.built.remove(&id) {
                for (_, mesh) in built.chunks {
                    renderer.remove_mesh(mesh);
                }
            }
        }
        for grid in grids {
            let id = grid.id;
            let stale = self
                .built
                .get(&id)
                .is_none_or(|b| b.revision != grid.revision());
            if stale {
                let previous = self.built.remove(&id).map(|old| {
                    for (_, mesh) in old.chunks {
                        renderer.remove_mesh(mesh);
                    }
                    old.flight
                });
                self.built.insert(id, build(renderer, grid, previous));
            }
            if let Some(built) = self.built.get(&id) {
                for &(origin, mesh) in &built.chunks {
                    let (world_origin, bounds) = place(grid, origin);
                    let rotation = grid.axis.shader_angle(grid.yaw);
                    let lean = grid.shader_lean();
                    renderer.set_mesh_transform(mesh, world_origin, rotation, lean, bounds);
                }
            }
        }
    }
    pub fn draw_flight(
        &mut self,
        entities: &crate::client::entities::ClientEntities,
        world: &engine_voxel::World,
        eye: Vec3,
        time: f32,
        out: &mut Vec<engine_render::CubeInstance>,
    ) {
        let frame = flight_models::Frame {
            scene: world,
            eye,
            now: time,
        };
        for (grid, speeds, steer) in entities.flight_models() {
            if let Some(built) = self.built.get_mut(&grid.id) {
                built.flight.draw(grid, speeds, steer, &frame, out);
            }
        }
    }
}

/// Où est l'origine d'un chunk local dans le monde, et sa boîte englobante dans le monde.
fn place(grid: &SubGrid, chunk_origin: IVec3) -> (Vec3, Aabb) {
    let size = CHUNK_SIZE as f32;
    let base = chunk_origin.as_vec3();
    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    for corner in 0..8 {
        // Une pièce peut dépasser de son cube pendant sa rotation (au plus
        // sqrt(0.5) - 0.5 bloc). Garder cette marge aussi sur les structures mobiles.
        let offset = Vec3::new(
            (corner & 1) as f32,
            ((corner >> 1) & 1) as f32,
            ((corner >> 2) & 1) as f32,
        ) * (size + 0.5)
            - Vec3::splat(0.25);
        let p = grid.to_world(base + offset);
        min = min.min(p);
        max = max.max(p);
    }
    (grid.to_world(base), Aabb::new(min, max))
}

fn build(renderer: &mut Renderer, grid: &SubGrid, previous: Option<FlightModels>) -> Built {
    let flight = FlightModels::build(grid, previous);
    let mut chunks = Vec::new();
    let mut positions: Vec<IVec3> = grid.world().chunk_positions().collect();
    positions.sort_by_key(|p| p.to_array());
    for pos in positions {
        let Some(mut hood) = engine_voxel::Neighbourhood::from_world(grid.world(), pos) else {
            continue;
        };
        if !flight.cells.is_empty() {
            hood = hood.without_animated_models(flight.cells.clone());
        }
        let mesh = engine_voxel::Mesher::Binary.mesh(&hood);
        let Some((min, max)) = mesh.bounds() else {
            continue;
        };
        let _ = (min, max);
        let (origin, bounds) = place(grid, mesh.origin);
        if let Some(id) = renderer.add_mesh_in_frame(
            gpu_vertices(&mesh.vertices),
            &mesh.indices,
            &mesh.translucent_indices,
            origin,
            mesh.origin.as_vec3(),
            bounds,
        ) {
            chunks.push((mesh.origin, id));
        }
    }
    Built {
        revision: grid.revision(),
        chunks,
        flight,
    }
}
