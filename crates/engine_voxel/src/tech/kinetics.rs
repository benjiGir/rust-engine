//! La rotation : un **graphe à rapports**. Chaque pièce d'un réseau tourne à `vitesse du réseau ×
//! son rapport` ; une roue qui en entraîne une autre change ce rapport (voir [`def`]).
//!
//! Le graphe n'est reconstruit que quand un bloc change. Un tick ne lit que les sources et les
//! machines : des milliers d'arbres et de roues ne coûtent rien tant que rien ne bouge autour.
//!
//! Un réseau **se bloque**, sans rien casser, quand deux sources tournent en sens contraires,
//! quand une boucle impose deux vitesses à la même pièce, quand une pièce dépasserait
//! [`MAX_SPEED`] ou quand les machines demandent plus que les sources ne fournissent.
//!
//! Un **régulateur d'allure** sépare deux réseaux : celui de sa sortie tourne à la vitesse
//! choisie (voir [`regulate`]). Un chariot de portique charge sa poutre (voir `riders`).

pub mod band_shape;
pub mod comfort;
pub mod def;
mod regulate;
mod riders;
pub mod shape;
pub mod stroke;

use std::collections::{BTreeMap, VecDeque};

use glam::IVec3;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};
use serde::{Deserialize, Serialize};

use crate::block::BlockId;
use crate::grid::{BlockAccess, GridId, GridPos, Grids};
use crate::registry::BlockRegistry;
use crate::tech::belt::BeltPath;
use crate::tech::capabilities::{Face, Kinetic, Sides};
use crate::tech::networks::NetworkKind;
use def::{Ports, Teeth, normal};
use regulate::{Feed, Linked};
use riders::{Riders, Role};

/// La vitesse qu'aucune pièce ne peut dépasser, en tours par minute.
pub const MAX_SPEED: f32 = 192.0;
/// Au plus ce nombre de pièces dans un réseau (une sécurité).
const MAX_NETWORK: usize = 100_000;
/// Les ticks de surcharge d'affilée avant qu'une goupille saute : un réseau dont les sources
/// arrivent un peu après les machines n'y perd rien.
const FUSE_TICKS: u8 = 20;
/// Deux rapports plus proches que cela sont le même.
const EPSILON: f32 = 1e-4;

/// Pourquoi un réseau tourne, ou pas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum KineticStatus {
    /// Aucune source ne l'entraîne.
    #[default]
    Idle,
    Running,
    /// Deux mouvements contraires, ou une boucle qui impose deux vitesses.
    Conflict,
    /// Une pièce tournerait plus vite que [`MAX_SPEED`].
    Overspeed,
    /// Les machines demandent plus que les sources ne fournissent.
    Overload,
    /// Un frein serré le retient.
    Braked,
}

impl KineticStatus {
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "à l'arrêt",
            Self::Running => "en marche",
            Self::Conflict => "bloqué : mouvements contraires",
            Self::Overspeed => "bloqué : trop rapide",
            Self::Overload => "bloqué : surcharge",
            Self::Braked => "freiné",
        }
    }
}

/// Le bilan d'un réseau au dernier tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct KineticState {
    /// La vitesse d'une pièce de rapport 1 ; 0 quand le réseau est arrêté ou bloqué.
    pub speed: f32,
    pub supply: f32,
    pub demand: f32,
    pub status: KineticStatus,
}

/// Ce qu'un type de bloc est pour les réseaux de rotation.
#[derive(Debug, Clone, Copy)]
struct Part {
    ports: Ports,
    channel: u16,
    /// Un bloc décrit par `kinetic:` compte capacité et impact **par tr/min** et ne se relie que
    /// par ses liaisons. Un ancien conduit garde ses règles : six faces, valeurs fixes.
    declared: bool,
    capacity: f32,
    impact: f32,
    /// Un régulateur d'allure : la vitesse qu'il impose tant qu'on ne l'a pas réglée.
    regulator: Option<f32>,
    brake: bool,
    fuse: bool,
}

/// Un régulateur d'allure vu du réseau de son entrée.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Regulator {
    pos: IVec3,
    ratio: f32,
    /// La face par laquelle il entraîne l'autre réseau.
    out: Face,
    channel: u16,
}

/// Une capacité à lire à chaque tick : une source ou une machine.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Driver {
    pos: IVec3,
    /// Sa vitesse pour une unité de vitesse du réseau.
    ratio: f32,
    per_rpm: bool,
}

/// Un réseau de rotation.
#[derive(Debug)]
pub struct KineticNetwork {
    pub grid: GridId,
    /// La plus petite position du réseau : son nom, stable d'une reconstruction à l'autre.
    pub root: IVec3,
    /// Ses pièces et leur rapport (celui de `root` vaut 1).
    pub members: Vec<(IVec3, f32)>,
    drivers: Vec<Driver>,
    regulators: Vec<Regulator>,
    /// Les chariots posés contre ses poutres : leur place, leur demande par tr/min et le rapport
    /// de la poutre.
    carriages: Vec<(IVec3, f32, f32)>,
    /// Le graphe lui-même est impossible (une boucle à deux vitesses).
    incoherent: bool,
    max_ratio: f32,
    /// Un frein serré en fait partie.
    braked: bool,
    /// Ses goupilles de rupture, et les ticks de surcharge d'affilée.
    fuses: Vec<IVec3>,
    strain: u8,
    pub state: KineticState,
}

#[derive(Debug, Default)]
pub struct Kinetics {
    /// Par numéro de bloc.
    parts: Vec<Option<Part>>,
    networks: BTreeMap<u32, KineticNetwork>,
    /// Pour chaque pièce : son réseau et sa place dans `members`.
    index: HashMap<GridPos, (u32, u32)>,
    /// Les anciennes machines et les chariots branchés : les retirer change leur réseau.
    endpoints: HashSet<GridPos>,
    riders: Riders,
    next_id: u32,
    /// Les goupilles qui viennent de céder (voir [`Kinetics::take_tripped`]).
    tripped: Vec<GridPos>,
}

impl Kinetics {
    pub fn new(registry: &BlockRegistry) -> Self {
        let mut parts: Vec<Option<Part>> = Vec::new();
        let mut channels: Vec<&str> = Vec::new();
        let mut riders = Riders::default();
        for (id, block) in registry.iter() {
            let role = Role::of(block);
            if let Some(role) = role {
                riders.set_role(id, role);
            }
            let kind = block
                .conduit
                .or_else(|| block.behavior.as_deref().and_then(NetworkKind::of_behavior));
            let channel = block.channel.as_deref().map_or(0, |c| {
                let index = channels.iter().position(|k| *k == c).unwrap_or_else(|| {
                    channels.push(c);
                    channels.len() - 1
                });
                index as u16 + 1
            });
            let part = match &block.kinetic {
                // Un chariot ne transmet rien : sa demande passe à sa poutre.
                Some(_) if matches!(role, Some(Role::Carriage { .. })) => None,
                Some(def) => Some(Part {
                    ports: Ports::of(def, block),
                    channel,
                    declared: true,
                    capacity: def.capacity,
                    impact: def.impact,
                    regulator: def.regulator.map(|r| r.speed),
                    brake: def.brake,
                    fuse: def.fuse.is_some(),
                }),
                None => (kind == Some(NetworkKind::Kinetic)).then_some(Part {
                    ports: Ports::ALL_SIDES,
                    channel,
                    declared: false,
                    capacity: 0.0,
                    impact: 0.0,
                    regulator: None,
                    brake: false,
                    fuse: false,
                }),
            };
            let i = id.0 as usize;
            if parts.len() <= i {
                parts.resize(i + 1, None);
            }
            parts[i] = part;
        }
        Self {
            parts,
            riders,
            ..Self::default()
        }
    }

    /// La demande, par tr/min, du chariot de portique qu'est ce bloc ; 0 pour tout autre.
    pub fn carriage_impact(&self, block: BlockId) -> f32 {
        match self.riders.role(block) {
            Some(Role::Carriage { impact, .. }) => impact,
            _ => 0.0,
        }
    }

    /// Les chariots partis avec leur charge : la poutre sous chacun et sa demande.
    pub fn set_moving_carriages(&mut self, moving: Vec<(GridPos, f32)>) {
        self.riders.moving = moving;
    }

    fn part(&self, block: BlockId) -> Option<&Part> {
        self.parts.get(block.0 as usize)?.as_ref()
    }

    pub fn is_empty(&self) -> bool {
        self.networks.is_empty()
    }

    pub fn networks(&self) -> impl Iterator<Item = &KineticNetwork> {
        self.networks.values()
    }

    /// Les réseaux et leur numéro, qui change à chaque reconstruction.
    pub fn numbered_networks(&self) -> impl Iterator<Item = (u32, &KineticNetwork)> {
        self.networks.iter().map(|(&id, net)| (id, net))
    }

    /// Le réseau de cette pièce.
    pub fn network_at(&self, at: GridPos) -> Option<&KineticNetwork> {
        self.networks.get(&self.index.get(&at)?.0)
    }

    /// La vitesse actuelle d'une pièce (0 si elle n'est dans aucun réseau).
    pub fn speed_at(&self, at: GridPos) -> f32 {
        let Some(&(net, member)) = self.index.get(&at) else {
            return 0.0;
        };
        self.networks.get(&net).map_or(0.0, |n| {
            n.state.speed * n.members.get(member as usize).map_or(0.0, |m| m.1)
        })
    }

    /// Défait et reconstruit les réseaux qui touchent ces positions, diagonales comprises.
    pub fn rebuild(&mut self, grids: Grids, dirty: &[GridPos]) {
        if dirty.is_empty() {
            return;
        }
        let mut seeds: Vec<GridPos> = Vec::new();
        let mut dropped: HashSet<u32> = HashSet::default();
        for &at in dirty {
            // Un bloc qui n'a rien à voir avec la rotation ne reconstruit rien, même collé à un
            // grand réseau (une lampe qui clignote, par exemple).
            if !self.concerns(grids, at) {
                continue;
            }
            for x in -1..=1 {
                for y in -1..=1 {
                    for z in -1..=1 {
                        let near = at.offset(IVec3::new(x, y, z));
                        seeds.push(near);
                        if let Some(&(id, _)) = self.index.get(&near) {
                            dropped.insert(id);
                        }
                    }
                }
            }
        }
        for id in dropped {
            self.drop_network(id, &mut seeds);
        }
        seeds.sort_by_key(|p| p.key());
        seeds.dedup();
        for seed in seeds {
            if self.index.contains_key(&seed) {
                continue;
            }
            let Some(cell) = grids.get(seed.grid) else {
                continue;
            };
            if self.part(cell.borrow().block(seed.pos)).is_none() {
                continue;
            }
            self.flood(grids, seed);
        }
    }

    /// Ce bloc fait-il, ou faisait-il, partie d'une transmission ?
    pub fn concerns(&self, grids: Grids, at: GridPos) -> bool {
        if self.index.contains_key(&at) || self.endpoints.contains(&at) {
            return true;
        }
        grids.get(at.grid).is_some_and(|cell| {
            let grid = cell.borrow();
            let block = grid.block(at.pos);
            self.part(block).is_some()
                || self.riders.is_carriage(block)
                || grid
                    .block_entity(at.pos)
                    .is_some_and(|e| e.caps.as_ref().is_some_and(|c| c.kinetic.is_some()))
        })
    }

    fn drop_network(&mut self, id: u32, seeds: &mut Vec<GridPos>) {
        if let Some(net) = self.networks.remove(&id) {
            let machines = net.drivers.iter().filter(|d| !d.per_rpm).map(|d| d.pos);
            for pos in machines.chain(net.carriages.iter().map(|c| c.0)) {
                self.endpoints.remove(&GridPos::new(net.grid, pos));
            }
            for (pos, _) in net.members {
                let at = GridPos::new(net.grid, pos);
                self.index.remove(&at);
                seeds.push(at);
            }
        }
    }

    /// Les pièces que `part`, posée en `pos`, entraîne directement, avec le rapport entre la
    /// vitesse de la voisine et la sienne.
    fn links(
        &self,
        grid: &(impl BlockAccess + ?Sized),
        pos: IVec3,
        part: Part,
        found: &mut Vec<(IVec3, f32)>,
    ) {
        found.clear();
        for face in Face::ALL {
            let own = part.ports.shafts[face as usize];
            if own == 0 {
                continue;
            }
            let next = pos + normal(face);
            let Some(other) = self.part(grid.block(next)) else {
                continue;
            };
            let theirs = other.ports.shafts[face.opposite() as usize];
            if theirs != 0 && other.channel == part.channel {
                found.push((next, f32::from(own) / f32::from(theirs)));
            }
        }
        if let Some(path) = part.ports.belt {
            self.belt_links(grid, pos, path, part.channel, found);
        }
        let Some(teeth) = part.ports.teeth else {
            return;
        };
        let axis = part.ports.axis;
        let [u, v] = match axis {
            0 => [IVec3::Y, IVec3::Z],
            1 => [IVec3::X, IVec3::Z],
            _ => [IVec3::X, IVec3::Y],
        };
        let mut meshes = |offset: IVec3, wanted: Teeth, ratio: f32| {
            let next = pos + offset;
            if self.part(grid.block(next)).is_some_and(|other| {
                other.ports.teeth == Some(wanted)
                    && other.ports.axis == axis
                    && other.channel == part.channel
            }) {
                found.push((next, ratio));
            }
        };
        // Deux petites roues côte à côte tournent en sens contraires.
        if teeth == Teeth::Small {
            for offset in [u, -u, v, -v] {
                meshes(offset, Teeth::Small, -1.0);
            }
        }
        // En diagonale, une grande roue a deux fois plus de dents que la petite.
        let (wanted, ratio) = match teeth {
            Teeth::Small => (Teeth::Large, -0.5),
            Teeth::Large => (Teeth::Small, -2.0),
        };
        for offset in [u + v, u - v, v - u, -u - v] {
            meshes(offset, wanted, ratio);
        }
    }

    /// Les segments de courroie qui se suivent partagent leur rotation, même quand une pente les
    /// met en diagonale.
    fn belt_links(
        &self,
        grid: &(impl BlockAccess + ?Sized),
        pos: IVec3,
        path: BeltPath,
        channel: u16,
        found: &mut Vec<(IVec3, f32)>,
    ) {
        let belt = |at: IVec3| {
            self.part(grid.block(at))
                .filter(|other| other.channel == channel)
                .and_then(|other| other.ports.belt)
        };
        let after = path
            .ahead(pos)
            .into_iter()
            .filter(|&to| belt(to).is_some_and(|next| path.feeds(pos, next, to)));
        let before = BeltPath::around(pos)
            .filter(|&from| belt(from).is_some_and(|b| b.feeds(from, path, pos)));
        found.extend(after.chain(before).map(|next| (next, 1.0)));
    }

    /// Le parcours en largeur d'un réseau neuf à partir d'une pièce.
    fn flood(&mut self, grids: Grids, seed: GridPos) {
        let Some(cell) = grids.get(seed.grid) else {
            return;
        };
        let grid = cell.borrow();
        let mut ratios: HashMap<IVec3, f32> = HashMap::default();
        ratios.insert(seed.pos, 1.0);
        let mut members = vec![seed.pos];
        let mut queue = VecDeque::from([seed.pos]);
        let mut absorbed: HashSet<u32> = HashSet::default();
        let mut incoherent = false;
        let mut found = Vec::new();
        while let Some(pos) = queue.pop_front() {
            let Some(&part) = self.part(grid.block(pos)) else {
                continue;
            };
            let ratio = ratios[&pos];
            self.links(&*grid, pos, part, &mut found);
            for &(next, step) in &found {
                let wanted = ratio * step;
                match ratios.get(&next) {
                    Some(&had) => {
                        incoherent |= (had - wanted).abs() > EPSILON * had.abs().max(1.0);
                    }
                    None if members.len() < MAX_NETWORK => {
                        if let Some(&(other, _)) = self.index.get(&GridPos::new(seed.grid, next)) {
                            absorbed.insert(other);
                        }
                        ratios.insert(next, wanted);
                        members.push(next);
                        queue.push_back(next);
                    }
                    None => {}
                }
            }
        }
        for other in absorbed {
            self.drop_network(other, &mut Vec::new());
        }
        let root = members
            .iter()
            .copied()
            .min_by_key(|p| GridPos::new(seed.grid, *p).key())
            .unwrap_or(seed.pos);
        let scale = ratios[&root];
        let members: Vec<(IVec3, f32)> = members.iter().map(|&p| (p, ratios[&p] / scale)).collect();
        let (drivers, missing) = self.drivers(&*grid, &members);
        let carriages = self.carriages(&*grid, &members);
        let regulators = members
            .iter()
            .filter_map(|&(pos, ratio)| {
                let part = self.part(grid.block(pos))?;
                part.regulator?;
                Some(Regulator {
                    pos,
                    ratio,
                    out: part.ports.output?,
                    channel: part.channel,
                })
            })
            .collect();
        // Un chunk relu ne signale que les blocs qui ont un état : sans cela, une ligne d'arbres
        // rechargée ne retrouverait jamais son réseau.
        let stateless: Vec<IVec3> = members
            .iter()
            .map(|m| m.0)
            .filter(|&pos| grid.block_entity(pos).is_none())
            .collect();
        drop(grid);
        for pos in stateless {
            grids.write_or_create(GridPos::new(seed.grid, pos), |_| ());
        }
        // Une pièce déclarée source ou machine reçoit sa capacité sans que son mod ait à le faire.
        for (pos, part) in missing {
            grids.write_or_create(GridPos::new(seed.grid, pos), |entity| {
                entity.caps_mut().kinetic.get_or_insert(Kinetic {
                    speed: part.regulator.unwrap_or(0.0),
                    stress_capacity: part.capacity,
                    stress_impact: part.impact,
                    sides: Sides::ALL,
                });
            });
        }
        self.endpoints.extend(
            drivers
                .iter()
                .filter(|d| !d.per_rpm)
                .map(|d| GridPos::new(seed.grid, d.pos)),
        );
        self.endpoints
            .extend(carriages.iter().map(|c| GridPos::new(seed.grid, c.0)));
        let id = self.next_id;
        self.next_id += 1;
        for (i, &(pos, _)) in members.iter().enumerate() {
            self.index
                .insert(GridPos::new(seed.grid, pos), (id, i as u32));
        }
        let max_ratio = members.iter().fold(0.0f32, |m, p| m.max(p.1.abs()));
        let (braked, fuses) = {
            let grid = cell.borrow();
            let part = |pos: &IVec3| self.part(grid.block(*pos));
            let braked = members
                .iter()
                .any(|(p, _)| part(p).is_some_and(|p| p.brake));
            let fuses = members
                .iter()
                .map(|m| m.0)
                .filter(|p| part(p).is_some_and(|p| p.fuse))
                .collect();
            (braked, fuses)
        };
        self.networks.insert(
            id,
            KineticNetwork {
                grid: seed.grid,
                root,
                members,
                drivers,
                regulators,
                carriages,
                incoherent,
                max_ratio,
                braked,
                fuses,
                strain: 0,
                state: KineticState::default(),
            },
        );
    }

    /// Les sources et les machines d'un réseau : ses pièces qui le déclarent, et les anciennes
    /// machines voisines (une capacité de rotation sans `kinetic:`). Donne aussi les pièces
    /// déclarées qui n'ont pas encore leur capacité.
    fn drivers(
        &self,
        grid: &(impl BlockAccess + ?Sized),
        members: &[(IVec3, f32)],
    ) -> (Vec<Driver>, Vec<(IVec3, Part)>) {
        let mut drivers = Vec::new();
        let mut missing = Vec::new();
        let mut seen: HashSet<IVec3> = HashSet::default();
        for &(pos, ratio) in members {
            let Some(&part) = self.part(grid.block(pos)) else {
                continue;
            };
            let driving = part.declared && (part.capacity > 0.0 || part.impact > 0.0);
            if (driving || part.regulator.is_some())
                && grid
                    .block_entity(pos)
                    .and_then(|e| e.caps.as_ref()?.kinetic.as_ref())
                    .is_none()
            {
                missing.push((pos, part));
            }
            if driving {
                drivers.push(Driver {
                    pos,
                    ratio,
                    per_rpm: true,
                });
            }
            for face in Face::ALL {
                let port = part.ports.shafts[face as usize];
                let next = pos + normal(face);
                if port == 0 || self.part(grid.block(next)).is_some() {
                    continue;
                }
                let touches = grid
                    .block_entity(next)
                    .and_then(|e| e.caps.as_ref()?.kinetic.as_ref())
                    .is_some_and(|k| k.sides.contains(face.opposite()));
                if touches && seen.insert(next) {
                    drivers.push(Driver {
                        pos: next,
                        ratio: ratio * f32::from(port),
                        per_rpm: false,
                    });
                }
            }
        }
        (drivers, missing)
    }

    /// Les chariots posés contre les poutres d'un réseau, le dos vers elles.
    fn carriages(
        &self,
        grid: &(impl BlockAccess + ?Sized),
        members: &[(IVec3, f32)],
    ) -> Vec<(IVec3, f32, f32)> {
        let mut found = Vec::new();
        for &(pos, ratio) in members {
            let Some(Role::Beam(along)) = self.riders.role(grid.block(pos)) else {
                continue;
            };
            for face in Face::ALL {
                let way = normal(face);
                let next = pos + way;
                if let Some(Role::Carriage { facing, impact }) = self.riders.role(grid.block(next))
                    && facing == way
                    && along.dot(way) == 0
                {
                    found.push((next, impact, ratio));
                }
            }
        }
        found
    }

    /// Un tick : le bilan de chaque réseau, et la vitesse reçue par ses machines. Renvoie les
    /// machines dont la vitesse a changé.
    pub fn tick(&mut self, grids: Grids) -> Vec<GridPos> {
        let mut changed = Vec::new();
        // La demande des chariots partis, par réseau.
        let mut moving: HashMap<u32, Vec<(f32, f32, bool)>> = HashMap::default();
        for &(at, impact) in &self.riders.moving {
            if let Some(&(id, member)) = self.index.get(&at)
                && let Some(net) = self.networks.get(&id)
                && let Some(&(_, ratio)) = net.members.get(member as usize)
            {
                moving.entry(id).or_default().push((impact, ratio, true));
            }
        }
        match regulate::plan(self, grids) {
            None => {
                for (id, net) in &mut self.networks {
                    let riding = moving.get(id).map_or(&[][..], Vec::as_slice);
                    apply(grids, net, riding, Linked::default(), None, &mut changed);
                }
            }
            Some((order, links)) => {
                for id in order {
                    let linked = links.get(&id).copied().unwrap_or_default();
                    // L'ordre garantit que le réseau d'entrée a déjà sa vitesse de ce tick.
                    let input = linked.feed.map(|feed| {
                        let speed = self.networks.get(&feed.source);
                        speed.map_or(0.0, |n| n.state.speed * feed.input_ratio)
                    });
                    if let Some(net) = self.networks.get_mut(&id) {
                        let riding = moving.get(&id).map_or(&[][..], Vec::as_slice);
                        apply(grids, net, riding, linked, input, &mut changed);
                    }
                }
            }
        }
        // Un réseau qui reste en surcharge fait sauter une goupille, une seule à la fois.
        for net in self.networks.values_mut() {
            if net.state.status != KineticStatus::Overload || net.fuses.is_empty() {
                net.strain = 0;
                continue;
            }
            net.strain = net.strain.saturating_add(1);
            if net.strain == FUSE_TICKS {
                self.tripped.push(GridPos::new(net.grid, net.fuses[0]));
            }
        }
        changed
    }

    /// Les goupilles qui viennent de céder : leur bloc est à remplacer.
    pub fn take_tripped(&mut self) -> Vec<GridPos> {
        std::mem::take(&mut self.tripped)
    }
}

/// Fait le bilan d'un réseau et donne leur vitesse à ses machines. `input` est la vitesse du
/// régulateur qui l'entraîne, s'il y en a un.
fn apply(
    grids: Grids,
    net: &mut KineticNetwork,
    riding: &[(f32, f32, bool)],
    linked: Linked,
    input: Option<f32>,
    changed: &mut Vec<GridPos>,
) {
    let Some(cell) = grids.get(net.grid) else {
        return;
    };
    let mut grid = cell.borrow_mut();
    let mut survey = survey(&*grid, net);
    survey.loads.extend_from_slice(riding);
    let state = match (linked.feed, input) {
        _ if linked.stuck => survey.stopped(KineticStatus::Conflict, linked.load),
        (Some(feed), Some(input)) => survey.regulated(net, feed, input, linked.load),
        _ => survey.balance(net, linked.load),
    };
    net.state = state;
    for (pos, ratio) in survey.consumers {
        let speed = state.speed * ratio;
        // Lire d'abord : un accès en écriture ferait sauvegarder et renvoyer le chunk à
        // chaque tick.
        let current = grid
            .block_entity(pos)
            .and_then(|b| b.caps.as_ref()?.kinetic.as_ref())
            .map(|k| k.speed);
        if current.is_none_or(|current| (current - speed).abs() <= f32::EPSILON) {
            continue;
        }
        if let Some(k) = grid
            .block_entity_mut(pos)
            .and_then(|b| b.caps.as_mut()?.kinetic.as_mut())
        {
            k.speed = speed;
            changed.push(GridPos::new(net.grid, pos));
        }
    }
}

/// Ce que les sources et les machines d'un réseau annoncent à ce tick.
struct Survey {
    supply: f32,
    /// La vitesse que la plus rapide des sources imposerait à une pièce de rapport 1.
    drive: f32,
    forward: bool,
    backward: bool,
    consumers: Vec<(IVec3, f32)>,
    loads: Vec<(f32, f32, bool)>,
}

impl Survey {
    /// La demande des machines quand une pièce de rapport 1 tourne à `drive`.
    fn demand(&self, drive: f32) -> f32 {
        self.loads
            .iter()
            .map(|&(impact, ratio, per_rpm)| {
                impact * if per_rpm { (drive * ratio).abs() } else { 1.0 }
            })
            .sum()
    }

    /// Le bilan d'un réseau arrêté.
    fn stopped(&self, status: KineticStatus, load: f32) -> KineticState {
        KineticState {
            speed: 0.0,
            supply: self.supply,
            demand: self.demand(0.0) + load,
            status,
        }
    }

    /// Le bilan d'un réseau que ses propres sources entraînent ; `load` s'ajoute à la demande de
    /// ses machines (celle des réseaux que ses régulateurs entraînent).
    fn balance(&self, net: &KineticNetwork, load: f32) -> KineticState {
        let demand = self.demand(self.drive) + load;
        let status = if !self.forward && !self.backward {
            KineticStatus::Idle
        } else if net.incoherent || (self.forward && self.backward) {
            KineticStatus::Conflict
        } else if net.braked {
            KineticStatus::Braked
        } else if self.drive.abs() * net.max_ratio > MAX_SPEED + EPSILON {
            KineticStatus::Overspeed
        } else if demand > self.supply + EPSILON {
            KineticStatus::Overload
        } else {
            KineticStatus::Running
        };
        let speed = if status == KineticStatus::Running {
            self.drive
        } else {
            0.0
        };
        KineticState {
            speed,
            supply: self.supply,
            demand,
            status,
        }
    }

    /// Le bilan d'un réseau qu'un régulateur entraîne : le réseau d'entrée fournit ce qu'il
    /// demande, ou rien du tout.
    fn regulated(&self, net: &KineticNetwork, feed: Feed, input: f32, load: f32) -> KineticState {
        let demand = self.demand(feed.nominal) + load;
        let status = if net.incoherent || self.forward || self.backward {
            KineticStatus::Conflict
        } else if net.braked {
            KineticStatus::Braked
        } else if feed.nominal.abs() * net.max_ratio > MAX_SPEED + EPSILON {
            KineticStatus::Overspeed
        } else if input == 0.0 || feed.nominal == 0.0 {
            KineticStatus::Idle
        } else {
            KineticStatus::Running
        };
        let running = status == KineticStatus::Running;
        KineticState {
            speed: if running {
                feed.nominal * input.signum()
            } else {
                0.0
            },
            supply: if running { demand } else { 0.0 },
            demand,
            status,
        }
    }
}

fn survey(grid: &(impl BlockAccess + ?Sized), net: &KineticNetwork) -> Survey {
    let mut found = Survey {
        supply: 0.0,
        drive: 0.0,
        forward: false,
        backward: false,
        consumers: Vec::new(),
        loads: Vec::new(),
    };
    for d in &net.drivers {
        let Some(k) = grid
            .block_entity(d.pos)
            .and_then(|b| b.caps.as_ref()?.kinetic.as_ref())
        else {
            continue;
        };
        if k.stress_capacity > 0.0 && k.speed != 0.0 {
            found.supply += k.stress_capacity * if d.per_rpm { k.speed.abs() } else { 1.0 };
            // La vitesse que cette source imposerait à une pièce de rapport 1.
            let wanted = k.speed / d.ratio;
            found.forward |= wanted > 0.0;
            found.backward |= wanted < 0.0;
            if wanted.abs() > found.drive.abs() {
                found.drive = wanted;
            }
        }
        if k.stress_impact > 0.0 {
            found.loads.push((k.stress_impact, d.ratio, d.per_rpm));
            found.consumers.push((d.pos, d.ratio));
        }
    }
    let carriages = net.carriages.iter();
    found
        .loads
        .extend(carriages.map(|&(_, impact, ratio)| (impact, ratio, true)));
    found
}

#[cfg(test)]
mod tests;
