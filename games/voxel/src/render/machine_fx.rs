//! Courses des outils, lues uniquement dans la réplique du client.
use crate::client::world::spinning::Spinning;
use engine_render::CubeInstance;
use engine_voxel::{
    BlockId, BlockRegistry, ChunkStreamer, ItemId, ItemRegistry, LoreWork, belt_load,
    processor_cycles, processor_progress, spring_charge, stroke_boxes, stroke_direction,
};
use glam::{IVec3, Vec3};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

mod comfort;
mod dock_fx;
mod lore_fx;
mod mail_flag;
mod oil_fx;
mod workshop;
use dock_fx::DockMotion;

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[derive(Default, Clone)]
struct Motion {
    value: f32,
    cycles: Option<u32>,
    ending: f32,
    queued: bool,
}
impl Motion {
    fn advance(&mut self, dt: f32, progress: f32, cycles: u32) -> f32 {
        if self.cycles.is_some_and(|before| before != cycles) {
            if self.ending > 0. {
                self.queued = true;
            } else {
                self.ending = 0.32;
            }
        }
        self.cycles = Some(cycles);
        if self.ending <= 0. && self.queued {
            self.ending = 0.32;
            self.queued = false;
        }
        let target = if self.ending > 0. {
            // Une recette très rapide garde une descente, un contact et un retour lisibles.
            let age = 0.32 - self.ending;
            self.ending = (self.ending - dt).max(0.);
            if age < 0.10 {
                1.
            } else {
                1. - smooth((age - 0.12) / 0.20)
            }
        } else {
            smooth((progress - 0.03) / 0.67)
        };
        self.value += (target - self.value) * (1. - (-dt * 28.).exp());
        self.value
    }
}
struct Machine {
    block: BlockId,
    poses: Vec<Motion>,
}
#[derive(Default)]
pub struct MachineFx {
    machines: HashMap<IVec3, Machine>,
    docks: HashMap<IVec3, DockMotion>,
    mail_flags: mail_flag::Flags,
    workshop: workshop::WorkshopFx,
    models: HashMap<ItemId, Vec<CubeInstance>>,
    registry: Option<Arc<BlockRegistry>>,
    last: Option<f64>,
}
impl MachineFx {
    pub fn workshop(&mut self, effect: engine_voxel::WorkshopEffect, now: f32) {
        self.workshop.receive(effect, now);
    }

    pub fn dock_transfer(
        &mut self,
        cell: IVec3,
        source: Vec3,
        target: Vec3,
        item: String,
        now: f64,
    ) {
        self.docks.insert(
            cell,
            DockMotion {
                source,
                target,
                item,
                start: now,
            },
        );
    }

    fn model(
        &mut self,
        item: ItemId,
        items: &ItemRegistry,
        blocks: &BlockRegistry,
    ) -> &[CubeInstance] {
        self.models.entry(item).or_insert_with(|| {
            let mut parts = crate::render::item_models::build(item, items, blocks);
            for p in &mut parts {
                p.center = Vec3::from_array(p.center)
                    .mul_add(Vec3::splat(0.4), Vec3::ZERO)
                    .to_array();
                p.size = Vec3::from_array(p.size)
                    .mul_add(Vec3::splat(0.4), Vec3::ZERO)
                    .to_array();
            }
            crate::client::world::belts::rest_on(&mut parts, Vec3::ZERO);
            parts
        })
    }
    fn item_height(&mut self, key: &str, items: &ItemRegistry, blocks: &BlockRegistry) -> f32 {
        items.id(key).map_or(0., |item| {
            self.model(item, items, blocks)
                .iter()
                .map(|p| p.center[1] + p.size[1] * 0.5)
                .fold(0., f32::max)
        })
    }
    fn carrier(&mut self, world: &ChunkStreamer, cell: IVec3, items: &ItemRegistry) -> Option<f32> {
        let registry = world.world().registry();
        for depth in [1, 2] {
            let below = cell - IVec3::Y * depth;
            if depth == 2 && !world.world().block(cell - IVec3::Y).is_air() {
                continue;
            }
            let def = registry.def(world.world().block(below));
            if !def.is_carrier() {
                continue;
            }
            let top = def.boxes.iter().map(|b| b.max.y).fold(0., f32::max);
            let height = world
                .block_entity(below)
                .and_then(belt_load)
                .map_or(0., |s| self.item_height(&s.item, items, registry));
            return Some(below.y as f32 + top + height + 0.012);
        }
        None
    }
    pub fn draw(
        &mut self,
        world: &ChunkStreamer,
        spinning: &Spinning,
        items: &ItemRegistry,
        eye: Vec3,
        now: f64,
        out: &mut Vec<CubeInstance>,
    ) {
        self.workshop.draw(world.world(), eye, now as f32, out);
        let registry = world.world().registry();
        if self
            .registry
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(old, registry))
        {
            self.models.clear();
            self.machines.clear();
            self.mail_flags = mail_flag::Flags::default();
            self.registry = Some(registry.clone());
        }
        let dt = (now - self.last.replace(now).unwrap_or(now - 1. / 60.)).clamp(0., 0.1) as f32;
        let limit = out.len() + 4096;
        self.docks
            .retain(|_, motion| now - motion.start < dock_fx::DURATION);
        let mut seen = HashSet::new();
        for spinner in spinning.animated_cells() {
            let cell = spinner.cell;
            if world.world().block(cell) != spinner.block
                || cell.as_vec3().distance_squared(eye) > 64. * 64.
            {
                continue;
            }
            let def = registry.def(spinner.block);
            if out.len() >= limit {
                break;
            }
            let key = def.key.split('[').next().unwrap_or(&def.key);
            if key == "hydrocarbures:pumpjack" {
                let angle = spinning.angle_of(cell, now).unwrap_or_default();
                oil_fx::pump(
                    def,
                    cell.as_vec3(),
                    angle.rem_euclid(std::f64::consts::TAU) as f32,
                    spinner.light.map(|l| f32::from(l) / 15.0),
                    out,
                );
                continue;
            }
            if matches!(key, "mecanique:spring" | "mecanique:spring_release") {
                let angle = spinning.angle_of(cell, now).unwrap_or_default();
                comfort::coil(
                    out,
                    cell.as_vec3() + Vec3::splat(0.5),
                    def.state_values.first().copied().unwrap_or_default(),
                    angle.rem_euclid(std::f64::consts::TAU) as f32,
                    spring_charge(world, cell),
                    key == "mecanique:spring_release",
                    spinner.light.map(|l| f32::from(l) / 15.0),
                );
                continue;
            }
            if def.has_animated_mail_flag() {
                let inbox = world
                    .block_entity(cell)
                    .and_then(|entity| entity.caps.as_ref()?.inventory.as_ref());
                self.mail_flags.draw(def, spinner, inbox, dt, out);
                continue;
            }
            if def.has_animated_dock_arm() {
                let motion = self.docks.get(&cell);
                let pose = dock_fx::pose(cell, motion, now);
                let item = motion
                    .filter(|_| pose.holding)
                    .and_then(|motion| items.id(&motion.item));
                let light = spinner.light.map(|l| f32::from(l) / 15.);
                dock_fx::draw(def, cell, &pose, light, out);
                if let Some(item) = item {
                    let model = self.model(item, items, registry);
                    let height = model
                        .iter()
                        .map(|p| p.center[1] + p.size[1] * 0.5)
                        .fold(0., f32::max);
                    let at = pose.grip - Vec3::Y * height * 0.5;
                    out.extend(model.iter().copied().map(|mut p| {
                        p.center = (at + Vec3::from_array(p.center)).to_array();
                        p.light = light;
                        p
                    }));
                }
                continue;
            }
            let Some(kinetic) = def.kinetic.as_ref().filter(|k| !k.stroke.is_empty()) else {
                continue;
            };
            seen.insert(cell);
            let entity = world.block_entity(cell);
            let progress = entity.map_or(0., processor_progress);
            let cycles = entity.map_or(0, processor_cycles);
            let lore = def
                .processor
                .as_ref()
                .and_then(|p| p.lore.as_ref())
                .map(|l| l.work);
            let loaded = entity
                .and_then(|e| e.caps.as_ref())
                .and_then(|c| c.inventory.as_ref())
                .is_some_and(|i| i.slots.iter().any(Option::is_some));
            let support = if def.processor.as_ref().is_some_and(|p| p.on_carrier) {
                self.carrier(world, cell, items)
            } else {
                None
            };
            let angle = spinning.angle_of(cell, now).unwrap_or(0.);
            let machine = self.machines.entry(cell).or_insert_with(|| Machine {
                block: spinner.block,
                poses: vec![Motion::default(); kinetic.stroke.len()],
            });
            if machine.block != spinner.block || machine.poses.len() != kinetic.stroke.len() {
                *machine = Machine {
                    block: spinner.block,
                    poses: vec![Motion::default(); kinetic.stroke.len()],
                };
            }
            for (motion, group) in machine.poses.iter_mut().zip(&kinetic.stroke) {
                let amount = if group.cycle {
                    let target = if group.loaded && !loaded {
                        0.
                    } else {
                        ((1. - (angle + f64::from(group.phase).to_radians()).cos()) * 0.5) as f32
                    };
                    motion.value += (target - motion.value) * (1. - (-dt * 30.).exp());
                    motion.value
                } else {
                    motion.advance(dt, progress, cycles)
                };
                let mut travel = stroke_direction(def, group);
                if let Some(top) = support.filter(|_| !group.cycle && travel.y < 0.) {
                    let head = group
                        .boxes
                        .iter()
                        .filter(|&&i| Some(i) != group.stretch)
                        .map(|&i| def.boxes[i].min.y)
                        .fold(f32::INFINITY, f32::min);
                    if head.is_finite() {
                        travel = Vec3::Y * (top - cell.y as f32 - head).clamp(-3., 0.);
                    }
                }
                if lore == Some(LoreWork::Inscribe)
                    && let Some(top) = support
                {
                    lore_fx::inscription(
                        out,
                        Vec3::new(cell.x as f32 + 0.5, top, cell.z as f32 + 0.5),
                        motion.ending,
                    );
                }
                for (bounds, uv) in stroke_boxes(def, group, amount, travel, support.is_some()) {
                    let mut part = CubeInstance::new(
                        cell.as_vec3() + (bounds.min + bounds.max) * 0.5,
                        bounds.max - bounds.min,
                        if def.face_textures == [0; 3] {
                            Vec3::from_array(def.color)
                        } else {
                            Vec3::ONE
                        },
                    )
                    .with_surface(def.face_textures, uv.min, uv.max, def.cutout, def.alpha)
                    .with_ends(def.face_texture(2, false), def.face_texture(2, true));
                    part.light = spinner.light.map(|l| l as f32 / 15.);
                    out.push(part);
                }
            }
            // La presse à copier montre le vierge ou le document prêt sur sa table.
            let inventory = entity
                .and_then(|e| e.caps.as_ref())
                .and_then(|c| c.inventory.as_ref());
            let (top, stack) = if def.key.split('[').next() == Some("savoir:copier") {
                let stack = inventory.and_then(|i| {
                    i.slots
                        .get(2)
                        .and_then(Option::as_ref)
                        .or_else(|| i.slots.get(1).and_then(Option::as_ref))
                });
                (def.boxes.first().map_or(0., |b| b.max.y), stack)
            } else if support.is_none() && def.processor.as_ref().is_some_and(|p| p.on_carrier) {
                let top = kinetic
                    .stroke
                    .iter()
                    .flat_map(|g| &g.carrier_hide)
                    .map(|&i| def.boxes[i].max.y)
                    .fold(0., f32::max);
                let stack = inventory.and_then(|i| i.slots.iter().flatten().next());
                (top, stack)
            } else {
                (0., None)
            };
            if top > 0.
                && let Some(item) = stack.and_then(|s| items.id(&s.item))
            {
                let surface = cell.as_vec3() + Vec3::new(0.5, top, 0.5);
                for part in self.model(item, items, registry) {
                    let mut p = *part;
                    p.center = (surface + Vec3::from_array(p.center)).to_array();
                    p.light = spinner.light.map(|l| l as f32 / 15.);
                    out.push(p);
                }
            }
        }
        self.machines.retain(|cell, _| seen.contains(cell));
        self.mail_flags.finish();
    }
}
impl crate::VoxelGame {
    pub(crate) fn draw_machine_parts(&mut self, out: &mut Vec<CubeInstance>) {
        self.client.machine_fx.draw(
            self.client.view.replica(),
            &self.client.view.spinning,
            &self.client.content.items,
            self.client.camera.position,
            f64::from(self.client.renderer.time),
            out,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::Motion;

    #[test]
    fn a_head_follows_real_work_and_does_not_repeat_old_cycles_on_load() {
        let mut motion = Motion::default();
        for _ in 0..60 {
            assert_eq!(motion.advance(1. / 60., 0., 37), 0.);
        }
        for _ in 0..30 {
            motion.advance(1. / 60., 0.7, 37);
        }
        assert!(motion.value > 0.99);
        let frozen = motion.value;
        for _ in 0..10 {
            motion.advance(1. / 60., 0.7, 37);
        }
        assert!(
            (motion.value - frozen).abs() < 0.01,
            "une recette suspendue garde sa pose"
        );
        for _ in 0..60 {
            motion.advance(1. / 60., 0., 38);
        }
        assert!(motion.value < 0.01, "retour après fabrication");
    }

    #[test]
    fn even_a_recipe_finished_in_one_tick_has_a_visible_stroke() {
        let mut motion = Motion::default();
        motion.advance(1. / 60., 0., 0);
        let mut deepest = 0.0f32;
        for _ in 0..60 {
            deepest = deepest.max(motion.advance(1. / 60., 0., 1));
        }
        assert!(deepest > 0.9);
        assert!(motion.value < 0.01);
        assert!(!motion.queued);
    }

    #[test]
    fn rapid_completions_coalesce_and_do_not_leave_an_unbounded_backlog() {
        let mut motion = Motion::default();
        for cycles in 0..120 {
            motion.advance(1. / 60., 0., cycles);
        }
        for _ in 0..90 {
            motion.advance(1. / 60., 0., 119);
        }
        assert!(motion.value < 0.01);
        assert!(!motion.queued);
    }
}
