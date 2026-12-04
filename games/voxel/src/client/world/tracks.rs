//! La grande voie à l'écran : les tronçons des chunks reçus, les liaisons tendues entre eux, et
//! l'aperçu du tracé qu'on est en train de tirer. Les morceaux à dessiner ne sont refaits que
//! quand un chunk qui porte de la voie change.

use std::collections::HashMap;

use engine_render::{CubeInstance, egui::Color32};
use engine_voxel::{
    BlockId, BlockRegistry, CHUNK_SIZE, Chunk, Gauge, TrackBox, TrackError, TrackLink, TrackPath,
    TrackPlan, World, segment_path, track_axis, track_boxes, track_gauge, track_links,
    track_phantom,
};
use glam::{IVec3, Vec3};

use super::turntables::Plates;
use crate::VoxelGame;

/// Au-delà, une voie ne se dessine plus.
const REACH: f32 = 128.0;
/// Le plus grand nombre de morceaux de voie dessinés par image.
const LIMIT: usize = 40_000;

const GOOD: Vec3 = Vec3::new(0.35, 1.0, 0.45);
const BAD: Vec3 = Vec3::new(1.0, 0.3, 0.25);
const CHOSEN: Vec3 = Vec3::new(1.0, 0.82, 0.25);
/// L'opacité de la voie fantôme, quand une voie en main la fait voir.
const GHOST: f32 = 0.45;

/// Un tronçon d'un chunk reçu.
struct Section {
    cell: IVec3,
    block: BlockId,
    links: Vec<TrackLink>,
}

/// Une case droite ou une liaison, prête à dessiner.
struct Run {
    /// Le tronçon dont c'est la case droite (`None` : une liaison).
    cell: Option<IVec3>,
    middle: Vec3,
    radius: f32,
    /// De la voie fantôme : dessinée seulement pour qui tient une voie.
    phantom: bool,
    parts: Vec<CubeInstance>,
}

#[derive(Default)]
pub struct Tracks {
    /// Le tronçon que le joueur a choisi (`ServerMsg::TrackAnchor`).
    pub anchor: Option<IVec3>,
    chunks: HashMap<IVec3, Vec<Section>>,
    runs: Vec<Run>,
    stale: bool,
    /// Les plaques tournantes.
    plates: Plates,
}

impl Tracks {
    /// Un chunk reçu ou changé : ses tronçons et leurs liaisons.
    pub fn read_chunk(&mut self, pos: IVec3, chunk: &Chunk, registry: &BlockRegistry) {
        self.plates.read_chunk(pos, chunk, registry);
        let side = CHUNK_SIZE;
        let sections: Vec<Section> = chunk
            .block_entities()
            .filter_map(|(index, entity)| {
                let (x, y, z) = (index % side, index / (side * side), index / side % side);
                let block = chunk.get(x, y, z);
                track_axis(registry, block)?;
                let cell = World::chunk_origin(pos) + IVec3::new(x as i32, y as i32, z as i32);
                Some(Section {
                    cell,
                    block,
                    links: track_links(Some(entity)),
                })
            })
            .collect();
        self.forget_sections(pos);
        if !sections.is_empty() {
            self.chunks.insert(pos, sections);
            self.stale = true;
        }
    }

    pub fn forget_chunk(&mut self, pos: IVec3) {
        self.plates.forget_chunk(pos);
        self.forget_sections(pos);
    }

    fn forget_sections(&mut self, pos: IVec3) {
        self.stale |= self.chunks.remove(&pos).is_some();
    }

    /// La liaison se dessine-t-elle depuis ce bout ? Les deux la notent : un seul la dessine, et
    /// pas du tout si l'autre bout, chargé, ne la confirme pas.
    fn drawn_from(&self, world: &World, cell: IVec3, link: &TrackLink) -> bool {
        let other = cell + link.other();
        let (chunk, _) = World::split(other);
        if world.chunk(chunk).is_none() {
            return true;
        }
        let confirmed = self
            .chunks
            .get(&chunk)
            .into_iter()
            .flatten()
            .any(|s| s.cell == other && s.links.contains(&link.mirrored()));
        confirmed && cell.to_array() < other.to_array()
    }

    /// La case `cell` porte-t-elle de la voie fantôme ?
    fn phantom_at(world: &World, cell: IVec3) -> bool {
        track_phantom(world.registry(), world.block(cell))
    }

    fn rebuild(&mut self, world: &World) {
        let registry = world.registry();
        let mut runs = Vec::new();
        let mut boxes = Vec::new();
        for section in self.chunks.values().flatten() {
            let Some(axis) = track_axis(registry, section.block) else {
                continue;
            };
            let textures = registry.def(section.block).face_textures;
            let gauge = track_gauge(registry, section.block);
            let phantom = track_phantom(registry, section.block);
            // Une liaison est fantôme dès que l'un de ses bouts l'est.
            let links = section
                .links
                .iter()
                .filter(|link| self.drawn_from(world, section.cell, link))
                .filter_map(|link| {
                    let other = Self::phantom_at(world, section.cell + link.other());
                    Some((link.path(section.cell)?, phantom || other))
                });
            let straight =
                segment_path(section.cell, axis).map(|path| (path, phantom, Some(section.cell)));
            let links = links.map(|(path, phantom)| (path, phantom, None));
            for (path, phantom, cell) in straight.into_iter().chain(links) {
                boxes.clear();
                track_boxes(&path, gauge, &mut boxes);
                let mut run = run(world, textures, &path, &boxes);
                run.cell = cell;
                if phantom {
                    run.phantom = true;
                    run.parts.iter_mut().for_each(|part| part.opacity = GHOST);
                }
                runs.push(run);
            }
        }
        self.runs = runs;
        self.stale = false;
    }

    fn draw(
        &mut self,
        world: &World,
        eye: Vec3,
        now: f32,
        reveal: bool,
        out: &mut Vec<CubeInstance>,
    ) {
        if self.stale {
            self.rebuild(world);
        }
        let hidden = self.plates.draw(world, eye, now, out);
        let limit = out.len() + LIMIT;
        for run in &self.runs {
            if (run.phantom && !reveal)
                || run.cell.is_some_and(|cell| hidden.contains(&cell))
                || run.middle.distance(eye) - run.radius > REACH
            {
                continue;
            }
            if out.len() >= limit {
                break;
            }
            out.extend_from_slice(&run.parts);
        }
    }
}

fn cube(part: &TrackBox) -> CubeInstance {
    CubeInstance::new(part.center, part.size, Vec3::ONE)
        .with_yaw(part.yaw)
        .with_swing(part.pitch, 0.0)
}

/// Les boîtes d'une voie, texturées et éclairées.
pub(super) fn track_parts<'a>(
    world: &'a World,
    textures: [u32; 3],
    boxes: &'a [TrackBox],
) -> impl Iterator<Item = CubeInstance> + 'a {
    boxes.iter().map(move |part| {
        let (sky, block) = world.light((part.center + Vec3::Y * 0.5).floor().as_ivec3());
        // Dessus et côtés d'un rail : le métal ; d'une traverse : le bois.
        let layer = textures[usize::from(part.rail)];
        cube(part)
            .with_surface([layer; 3], Vec3::ZERO, part.size.min(Vec3::ONE), false, 1.0)
            .with_light(f32::from(sky) / 15.0, f32::from(block) / 15.0)
    })
}

/// Une case droite ou une liaison d'après ses boîtes.
fn run(world: &World, textures: [u32; 3], path: &TrackPath, boxes: &[TrackBox]) -> Run {
    let length = path.length();
    let middle = path.point(length / 2.0).0;
    let parts = track_parts(world, textures, boxes).collect();
    Run {
        cell: None,
        middle,
        radius: length / 2.0 + 2.0,
        phantom: false,
        parts,
    }
}

/// Une boîte translucide et unie, pour l'aperçu.
fn tinted(mut part: CubeInstance, color: Vec3, opacity: f32) -> CubeInstance {
    part.color = color.to_array();
    part.opacity = opacity;
    part.light = [1.0, 0.8];
    part
}

fn marker(center: Vec3, size: Vec3, color: Vec3, opacity: f32) -> CubeInstance {
    tinted(CubeInstance::new(center, size, color), color, opacity)
}

/// L'aperçu d'un tracé faisable ou non vers la case `target`.
fn preview(
    target: IVec3,
    planned: &Result<TrackPlan, TrackError>,
    gauge: Gauge,
    out: &mut Vec<CubeInstance>,
) {
    let flat = |cell: IVec3| cell.as_vec3() + Vec3::new(0.5, 0.06, 0.5);
    match planned {
        Ok(plan) => {
            let mut boxes = Vec::new();
            track_boxes(&plan.path, gauge, &mut boxes);
            if let Some(path) = plan.new_end.and_then(|axis| segment_path(target, axis)) {
                track_boxes(&path, gauge, &mut boxes);
            }
            out.extend(boxes.iter().map(|part| {
                let mut part = *part;
                // Un peu au-dessus de ce qui est déjà là, pour se voir.
                part.center.y += 0.03;
                tinted(cube(&part), GOOD, 0.6)
            }));
        }
        Err(error) => {
            out.push(marker(flat(target), Vec3::new(0.9, 0.12, 0.9), BAD, 0.7));
            if let TrackError::Blocked(cell) = *error {
                let center = cell.as_vec3() + Vec3::splat(0.5);
                out.push(marker(center, Vec3::splat(1.04), BAD, 0.4));
            }
        }
    }
}

impl VoxelGame {
    /// Le tracé que ferait un clic droit maintenant : la case visée et ce qu'elle donnerait.
    /// `None` : aucun tronçon choisi, pas de voie en main, ou rien de visé.
    fn track_preview(&self) -> Option<(IVec3, Result<TrackPlan, TrackError>)> {
        let anchor = self.client.view.tracks.anchor?;
        let held = self.client.view.me.inventory.selected_stack()?;
        let block = self.client.content.items.get(held.item).block?;
        if self.client.registry.def(block).behavior.as_deref() != Some(engine_voxel::TRACK) {
            return None;
        }
        let hit = self.client.target?;
        let world = self.view_world();
        let target =
            engine_voxel::track_target(world.registry(), world, hit.block_pos, hit.normal)?;
        if target == anchor {
            return None;
        }
        let look = self.client.camera.forward();
        let planned = engine_voxel::plan_track(self.view_streamer(), anchor, target, look);
        Some((target, planned))
    }

    /// Le joueur tient-il une voie ? C'est ce qui fait voir la voie fantôme.
    fn holds_track(&self) -> bool {
        let held = self.client.view.me.inventory.selected_stack();
        held.and_then(|stack| self.client.content.items.get(stack.item).block)
            .is_some_and(|block| {
                let def = self.client.registry.def(block);
                def.behavior.as_deref() == Some(engine_voxel::TRACK)
            })
    }

    /// L'écartement de la voie en main.
    fn held_track_gauge(&self) -> Gauge {
        let held = self.client.view.me.inventory.selected_stack();
        held.and_then(|stack| self.client.content.items.get(stack.item).block)
            .map_or(Gauge::Standard, |block| {
                track_gauge(&self.client.registry, block)
            })
    }

    /// La ligne à ajouter à la fiche du bloc visé pendant un tracé.
    pub(crate) fn track_hint(&self) -> Option<(String, Color32)> {
        let (_, planned) = self.track_preview()?;
        Some(match planned {
            Ok(plan) => {
                let held = self.client.view.me.inventory.selected_stack()?.item;
                let owned = self.client.view.me.inventory.as_inventory().count(held);
                let color = if owned < plan.cost {
                    Color32::from_rgb(255, 130, 110)
                } else {
                    Color32::from_rgb(140, 235, 150)
                };
                (
                    format!("Tracé : {} voies (tu en as {owned})", plan.cost),
                    color,
                )
            }
            Err(error) => (
                error.message().to_string(),
                Color32::from_rgb(255, 130, 110),
            ),
        })
    }

    pub(crate) fn draw_tracks(&mut self, out: &mut Vec<CubeInstance>) {
        let eye = self.client.camera.position;
        let now = self.client.renderer.time;
        let planned = self.track_preview();
        let reveal = self.holds_track();
        let view = &mut self.client.view;
        view.tracks
            .draw(view.replica.world(), eye, now, reveal, out);
        if let Some(anchor) = self.client.view.tracks.anchor {
            let center = anchor.as_vec3() + Vec3::new(0.5, 0.34, 0.5);
            out.push(marker(center, Vec3::new(0.45, 0.08, 0.45), CHOSEN, 0.85));
        }
        if let Some((target, planned)) = planned {
            let gauge = self.held_track_gauge();
            preview(target, &planned, gauge, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blocked_preview_shows_the_block_in_the_way() {
        let mut out = Vec::new();
        preview(
            IVec3::ZERO,
            &Err(TrackError::Linked),
            Gauge::Standard,
            &mut out,
        );
        assert_eq!(out.len(), 1);
        out.clear();
        let blocked = Err(TrackError::Blocked(IVec3::new(4, 1, 0)));
        preview(IVec3::ZERO, &blocked, Gauge::Standard, &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].center, [4.5, 1.5, 0.5]);
    }
}
