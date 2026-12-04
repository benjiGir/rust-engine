//! Les pièces de rotation à l'écran. Le maillage de chaque chunk dit où elles sont, le serveur à
//! quelle vitesse tourne leur réseau ; on en tire une instance par pièce, que la carte graphique
//! fait tourner seule. La liste n'est refaite que quand l'un des deux change.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::Arc;

use engine_render::{Renderer, SpinInstance, SpinMesh, SpinVertex};
use engine_voxel::{BlockId, BlockRegistry, KineticState, Spinner};
use glam::{IVec3, Vec3};
use voxel_sim::net::kinetic_view::KineticChange;

/// Au bout de ce temps, les angles repartent d'un instant récent (les flottants de la carte
/// graphique perdent leur précision sur les longues durées).
const REBASE_SECONDS: f64 = 600.0;

/// Un réseau tel que le client le suit.
struct Network {
    state: KineticState,
    /// L'angle d'une pièce de rapport 1 à l'instant `since`, en radians (jamais ramené à un tour :
    /// une pièce de rapport 1/2 en a besoin de deux).
    angle: f64,
    /// Rotation cumulée sans signe. Les tapis avancent aussi quand l'arbre tourne à l'envers.
    travel: f64,
    since: f64,
    members: Vec<IVec3>,
}

impl Network {
    fn angle_at(&self, now: f64) -> f64 {
        self.angle + radians_per_second(self.state.speed) * (now - self.since)
    }

    fn travel_at(&self, now: f64) -> f64 {
        self.travel + radians_per_second(self.state.speed).abs() * (now - self.since)
    }
}

fn radians_per_second(rpm: f32) -> f64 {
    f64::from(rpm) * TAU / 60.0
}

#[derive(Default)]
pub struct Spinning {
    /// Les pièces de chaque chunk maillé.
    chunks: HashMap<IVec3, Vec<Spinner>>,
    networks: HashMap<IVec3, Network>,
    /// Pour chaque pièce d'un réseau : sa racine et son rapport.
    parts: HashMap<IVec3, (IVec3, f32)>,
    /// Les messages du serveur pas encore appliqués (il leur faut l'heure de l'image).
    pending: Vec<Vec<KineticChange>>,
    /// Le registre dont les formes sont sur la carte graphique.
    shapes: Option<Arc<BlockRegistry>>,
    changed: bool,
    built: f64,
}

impl Spinning {
    /// Les pièces d'un chunk qui vient d'être maillé (aucune : il n'en a plus, ou il est déchargé).
    pub fn set_chunk(&mut self, chunk: IVec3, spinners: &[Spinner]) {
        let changed = if spinners.is_empty() {
            self.chunks.remove(&chunk).is_some()
        } else {
            self.chunks.insert(chunk, spinners.to_vec()).as_deref() != Some(spinners)
        };
        self.changed |= changed;
    }

    pub fn apply(&mut self, changes: Vec<KineticChange>) {
        self.pending.push(changes);
    }

    /// Applique les messages reçus, à l'heure `now` (en secondes, celle du rendu).
    fn advance(&mut self, now: f64) {
        for batch in std::mem::take(&mut self.pending) {
            self.changed = true;
            // L'angle d'un réseau neuf se lit sur une pièce déjà connue, avant de défaire les
            // anciens : poser une roue ne fait pas sauter celles qui tournaient.
            let phases: Vec<_> = batch
                .iter()
                .map(|change| match change {
                    KineticChange::Network { members, .. } => members
                        .iter()
                        .find_map(|&(cell, ratio)| {
                            let &(root, before) = self.parts.get(&cell)?;
                            let net = self.networks.get(&root)?;
                            let factor = f64::from(before) / f64::from(ratio);
                            Some((
                                net.angle_at(now) * factor,
                                net.travel_at(now) * factor.abs(),
                            ))
                        })
                        .unwrap_or_default(),
                    _ => (0.0, 0.0),
                })
                .collect();
            for (change, (angle, travel)) in batch.into_iter().zip(phases) {
                match change {
                    KineticChange::Gone { root } => self.remove(root),
                    KineticChange::State { root, state } => {
                        if let Some(net) = self.networks.get_mut(&root) {
                            net.angle = net.angle_at(now);
                            net.travel = net.travel_at(now);
                            net.since = now;
                            net.state = state;
                        }
                    }
                    KineticChange::Network {
                        root,
                        state,
                        members,
                    } => {
                        self.remove(root);
                        for &(cell, ratio) in &members {
                            self.parts.insert(cell, (root, ratio));
                        }
                        let network = Network {
                            state,
                            angle,
                            travel,
                            since: now,
                            members: members.into_iter().map(|m| m.0).collect(),
                        };
                        self.networks.insert(root, network);
                    }
                }
            }
        }
    }

    /// La vitesse de la pièce en `cell` et le bilan de son réseau, tels qu'au dernier envoi du
    /// serveur.
    pub fn rotation(&self, cell: IVec3) -> Option<(f32, KineticState)> {
        let &(root, ratio) = self.parts.get(&cell)?;
        let state = self.networks.get(&root)?.state;
        Some((state.speed * ratio, state))
    }

    /// L'angle actuel de la pièce en `cell`, si son réseau est connu.
    pub fn angle_of(&self, cell: IVec3, now: f64) -> Option<f64> {
        let &(root, ratio) = self.parts.get(&cell)?;
        Some(f64::from(ratio) * self.networks.get(&root)?.angle_at(now))
    }

    pub fn animated_cells(&self) -> impl Iterator<Item = &Spinner> {
        self.chunks.values().flatten()
    }

    fn remove(&mut self, root: IVec3) {
        if let Some(net) = self.networks.remove(&root) {
            for cell in net.members {
                // Une pièce déjà passée à un autre réseau le garde.
                if self.parts.get(&cell).is_some_and(|p| p.0 == root) {
                    self.parts.remove(&cell);
                }
            }
        }
    }

    /// Une instance par pièce, rangées par type de bloc.
    fn instances(&self, registry: &BlockRegistry, now: f64) -> BTreeMap<u32, Vec<SpinInstance>> {
        let mut groups: BTreeMap<u32, Vec<SpinInstance>> = BTreeMap::new();
        for spinner in self.chunks.values().flatten() {
            let def = registry.def(spinner.block);
            if def.has_animated_dock_arm()
                || def.has_animated_mail_flag()
                || def.flight == Some(engine_voxel::FlightPart::Wheel)
                || def.rail_fitting().is_some()
            {
                continue;
            }
            let (angle, speed, travel) = self
                .parts
                .get(&spinner.cell)
                .and_then(|&(root, ratio)| {
                    let net = self.networks.get(&root)?;
                    Some((
                        (f64::from(ratio) * net.angle_at(now)).rem_euclid(TAU),
                        f64::from(ratio) * radians_per_second(net.state.speed),
                        f64::from(ratio).abs() * net.travel_at(now),
                    ))
                })
                .unwrap_or_default();
            let belt = def.belt.as_ref().map_or([0.; 2], |belt| {
                let per_radian = 60.0 / (TAU * f64::from(belt.speed));
                [
                    (travel * per_radian).rem_euclid(1.0) as f32,
                    (speed.abs() * per_radian) as f32,
                ]
            });
            let [sky, block] = spinner.light.map(|l| f32::from(l) / 15.0);
            groups
                .entry(shape_key(spinner.block, spinner.variant))
                .or_default()
                .push(SpinInstance {
                    centre: (spinner.cell.as_vec3() + Vec3::splat(0.5)).to_array(),
                    tooth: engine_voxel::tooth_offset(def, spinner.cell),
                    angle: angle as f32,
                    speed: speed as f32,
                    since: now as f32,
                    light: [sky, block],
                    belt,
                });
        }
        groups
    }

    /// À chaque image : envoie à la carte graphique ce qui a changé.
    pub fn upload(&mut self, renderer: &mut Renderer, registry: &Arc<BlockRegistry>) {
        let now = f64::from(renderer.time);
        self.advance(now);
        let new_registry = self
            .shapes
            .as_ref()
            .is_none_or(|known| !Arc::ptr_eq(known, registry));
        if new_registry {
            renderer.set_spin_shapes(&shapes(registry));
            self.shapes = Some(registry.clone());
        } else if !self.changed && now - self.built < REBASE_SECONDS {
            return;
        }
        self.changed = false;
        self.built = now;
        let groups = self.instances(registry, now);
        renderer.set_spinners(groups.iter().map(|(&id, list)| (id, list.as_slice())));
    }
}

/// Le numéro d'une forme chez le rendu : le bloc, puis sa variante.
fn shape_key(block: BlockId, variant: u8) -> u32 {
    u32::from(block.0) | u32::from(variant) << 16
}

/// Les formes de tous les blocs qui tournent, au format du rendu.
fn shapes(registry: &BlockRegistry) -> Vec<(u32, SpinMesh)> {
    registry
        .iter()
        .flat_map(|(id, def)| {
            (0..engine_voxel::spin_variants(def)).map(move |variant| (id, def, variant))
        })
        .filter_map(|(id, def, variant)| {
            let shape = engine_voxel::spin_shape(def, variant)?;
            // Comme dans le maillage des chunks : un bloc texturé garde ses couleurs.
            let rgb = if def.face_textures[1] == 0 {
                def.color
            } else {
                [1.0; 3]
            };
            let color = [rgb[0], rgb[1], rgb[2], 1.0];
            let vertices = shape
                .vertices
                .iter()
                .map(|v| {
                    let mut axis = Vec3::ZERO;
                    axis[usize::from(v.axis)] = 1.0;
                    SpinVertex::new(
                        v.position,
                        v.normal,
                        color,
                        v.texture,
                        (v.uv_position, v.uv_normal),
                        (
                            axis,
                            f32::from(v.factor) * if v.rolling { 0.5 } else { 1.0 },
                            v.pivot,
                        ),
                    )
                })
                .collect();
            Some((
                shape_key(id, variant),
                SpinMesh {
                    vertices,
                    indices: shape.indices,
                },
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(speed: f32) -> KineticState {
        KineticState {
            speed,
            ..KineticState::default()
        }
    }

    fn network(root: IVec3, speed: f32, members: &[(IVec3, f32)]) -> KineticChange {
        KineticChange::Network {
            root,
            state: at(speed),
            members: members.to_vec(),
        }
    }

    #[test]
    fn a_change_of_speed_or_of_network_never_makes_a_piece_jump() {
        let (a, b, c) = (IVec3::ZERO, IVec3::X, IVec3::new(-1, 0, 0));
        let mut spinning = Spinning::default();
        spinning.apply(vec![network(a, 30.0, &[(a, 1.0), (b, -1.0)])]);
        spinning.advance(0.0);
        // 30 tr/min : un demi-tour par seconde.
        assert!((spinning.angle_of(a, 1.0).unwrap() - TAU / 2.0).abs() < 1e-9);
        assert_eq!(
            spinning.angle_of(b, 1.0),
            spinning.angle_of(a, 1.0).map(|x| -x)
        );

        let before = spinning.angle_of(b, 2.0).unwrap();
        spinning.apply(vec![KineticChange::State {
            root: a,
            state: at(0.0),
        }]);
        spinning.advance(2.0);
        assert_eq!(spinning.angle_of(b, 9.0), Some(before));
        assert_eq!(spinning.rotation(b), Some((0.0, at(0.0))));

        // Une pièce posée avant la racine : le réseau change de nom et de rapports.
        spinning.apply(vec![
            KineticChange::Gone { root: a },
            network(c, 12.0, &[(c, 1.0), (a, -0.5), (b, 0.5)]),
        ]);
        spinning.advance(9.0);
        assert!((spinning.angle_of(a, 9.0).unwrap() + before).abs() < 1e-9);
        assert_eq!(spinning.parts.len(), 3);
        assert_eq!(spinning.networks.len(), 1);
    }

    #[test]
    fn a_belt_keeps_its_phase_at_a_stop_and_advances_with_a_reversed_shaft() {
        let root = IVec3::ZERO;
        let mut spinning = Spinning::default();
        spinning.apply(vec![network(root, 30., &[(root, 1.)])]);
        spinning.advance(0.);
        let before = spinning.networks[&root].travel_at(1.);
        spinning.apply(vec![KineticChange::State {
            root,
            state: at(0.),
        }]);
        spinning.advance(1.);
        assert_eq!(spinning.networks[&root].travel_at(4.), before);
        spinning.apply(vec![KineticChange::State {
            root,
            state: at(-30.),
        }]);
        spinning.advance(4.);
        assert_eq!(spinning.networks[&root].travel_at(4.), before);
        assert!((spinning.networks[&root].travel_at(5.) - TAU).abs() < 1e-9);
    }
}
