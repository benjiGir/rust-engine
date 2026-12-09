//! Les projections de lave : des paquets lourds qu'un lac crache de temps en temps. Le serveur
//! décide de chaque gerbe et n'envoie que le départ et la vitesse ; le client refait le même vol
//! avec le même pas, si bien que tout le monde voit le paquet tomber au même endroit.

use glam::{IVec3, Vec3};

use crate::World;

/// Le pas du vol, le même des deux côtés.
pub const BLOB_STEP: f32 = 1.0 / 60.0;
const GRAVITY: f32 = 14.0;
/// Au-delà, un paquet est perdu (parti dans le vide ou dans un chunk absent).
const LIFE: f32 = 5.0;
/// Jusqu'où une gerbe part autour d'un joueur.
const REACH: i32 = 18;
/// Les cases tirées au hasard pour trouver de la lave à cracher : un grand lac est trouvé presque à
/// chaque fois, une petite flaque rarement.
const TRIES: u32 = 400;
/// Le plus de paquets en vol à la fois.
const MAX_BLOBS: usize = 64;

/// Un paquet de lave en vol.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blob {
    pub position: Vec3,
    pub velocity: Vec3,
    pub radius: f32,
    pub age: f32,
}

/// Ce qu'un pas de vol a donné.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BlobFlight {
    Flying,
    /// Il s'écrase sur le bloc `block` ; `free` est la case d'où il venait (la même pour une herbe,
    /// qui ne l'arrête pas mais le reçoit).
    Landed {
        block: IVec3,
        free: IVec3,
        point: Vec3,
    },
    /// Retombé dans la lave, noyé dans l'eau, ou trop vieux.
    Gone,
}

fn is_lava(world: &World, cell: IVec3) -> bool {
    let def = world.registry().def(world.block(cell));
    def.liquid && def.fluid.as_deref() == Some("core:lava")
}

impl Blob {
    pub fn new(position: Vec3, velocity: Vec3, radius: f32) -> Self {
        Self {
            position,
            velocity,
            radius,
            age: 0.0,
        }
    }

    /// Avance d'un [`BLOB_STEP`].
    pub fn step(&mut self, world: &World) -> BlobFlight {
        self.age += BLOB_STEP;
        if self.age > LIFE {
            return BlobFlight::Gone;
        }
        self.velocity.y -= GRAVITY * BLOB_STEP;
        let from = self.position;
        let to = from + self.velocity * BLOB_STEP;
        // Des sous-pas courts : aucune cloison d'un bloc n'est traversée.
        let parts = ((to - from).length() / 0.2).ceil().max(1.0) as u32;
        let mut free = from.floor().as_ivec3();
        for part in 1..=parts {
            let point = from.lerp(to, part as f32 / parts as f32);
            let cell = point.floor().as_ivec3();
            let block = world.block(cell);
            let def = world.registry().def(block);
            if def.solid {
                self.position = point;
                return BlobFlight::Landed {
                    block: cell,
                    free,
                    point,
                };
            }
            if def.flammable {
                self.position = point;
                return BlobFlight::Landed {
                    block: cell,
                    free: cell,
                    point,
                };
            }
            // En montant, il sort de la lave qui l'a craché.
            if def.liquid && (self.velocity.y < 0.0 || !is_lava(world, cell)) {
                self.position = point;
                return BlobFlight::Gone;
            }
            free = cell;
        }
        self.position = to;
        BlobFlight::Flying
    }

    /// Touche-t-il un corps debout dont les pieds sont en `feet` ?
    pub fn touches(&self, feet: Vec3) -> bool {
        let gap = self.position - feet;
        let side = 0.35 + self.radius;
        gap.x.abs() < side
            && gap.z.abs() < side
            && gap.y > -self.radius
            && gap.y < 1.8 + self.radius
    }
}

/// Ce que le jeu doit faire d'un pas de projections.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpatterEvent {
    /// Un paquet part : à envoyer aux joueurs.
    Thrown(Blob),
    /// Un paquet s'écrase.
    Landed { block: IVec3, free: IVec3 },
    /// Un paquet frappe le joueur de ce rang (dans la liste donnée à [`SpatterSim::step`]).
    Struck { player: usize },
}

/// Les gerbes en cours.
#[derive(Debug)]
pub struct SpatterSim {
    blobs: Vec<Blob>,
    /// Les secondes avant la prochaine gerbe.
    wait: f32,
    pending: f32,
    rng: u64,
}

impl SpatterSim {
    pub fn new(seed: u64) -> Self {
        Self {
            blobs: Vec::new(),
            wait: 2.0,
            pending: 0.0,
            rng: seed.wrapping_add(7).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
        }
    }

    /// Le nombre de paquets en vol.
    pub fn len(&self) -> usize {
        self.blobs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.blobs.is_empty()
    }

    /// Un nombre de 0 à 1 (xorshift).
    fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.random()
    }

    /// Une surface de lave à l'air libre autour de `near`, tirée au hasard.
    fn vent(&mut self, world: &World, near: IVec3) -> Option<IVec3> {
        let side = (2 * REACH + 1) as f32;
        for _ in 0..TRIES {
            let cell = near
                + IVec3::new(
                    (self.random() * side) as i32 - REACH,
                    (self.random() * 17.0) as i32 - 12,
                    (self.random() * side) as i32 - REACH,
                );
            if is_lava(world, cell)
                && world.block(cell + IVec3::Y).is_air()
                && world.block(cell + IVec3::Y * 2).is_air()
            {
                return Some(cell);
            }
        }
        None
    }

    /// Une gerbe : quelques paquets partis du même point, dont un gros.
    pub fn erupt(&mut self, cell: IVec3, events: &mut Vec<SpatterEvent>) {
        let mouth = cell.as_vec3() + Vec3::new(0.5, 1.0, 0.5);
        // La gerbe penche d'un côté : toutes ne montent pas droit.
        let lean = self.between(0.0, std::f32::consts::TAU);
        let tilt = self.between(0.0, 1.4);
        let count = 4 + (self.random() * 6.0) as usize;
        for index in 0..count {
            if self.blobs.len() >= MAX_BLOBS {
                return;
            }
            let angle = self.between(0.0, std::f32::consts::TAU);
            let spread = self.between(0.4, 2.8);
            let big = index == 0;
            let up = if big {
                self.between(9.0, 12.0)
            } else {
                self.between(6.0, 11.0)
            };
            let radius = if big {
                self.between(0.17, 0.24)
            } else {
                self.between(0.07, 0.13)
            };
            let velocity = Vec3::new(
                angle.cos() * spread + lean.cos() * tilt,
                up,
                angle.sin() * spread + lean.sin() * tilt,
            );
            let blob = Blob::new(mouth, velocity, radius);
            self.blobs.push(blob);
            events.push(SpatterEvent::Thrown(blob));
        }
    }

    /// Fait voler les paquets, sans en créer.
    fn fly(&mut self, world: &World, players: &[Vec3], events: &mut Vec<SpatterEvent>) {
        self.blobs.retain_mut(|blob| {
            let flight = blob.step(world);
            if let Some(player) = players.iter().position(|&feet| blob.touches(feet)) {
                events.push(SpatterEvent::Struck { player });
                return false;
            }
            match flight {
                BlobFlight::Flying => true,
                BlobFlight::Landed { block, free, .. } => {
                    events.push(SpatterEvent::Landed { block, free });
                    false
                }
                BlobFlight::Gone => false,
            }
        });
    }

    /// Un pas de `dt` secondes ; `players` sont les pieds des joueurs.
    pub fn step(&mut self, world: &World, dt: f32, players: &[Vec3]) -> Vec<SpatterEvent> {
        let mut events = Vec::new();
        self.wait -= dt;
        if self.wait <= 0.0 && !players.is_empty() {
            self.wait = self.between(1.5, 4.5);
            let chosen = (self.random() * players.len() as f32) as usize;
            let near = players[chosen.min(players.len() - 1)].floor().as_ivec3();
            if let Some(cell) = self.vent(world, near) {
                self.erupt(cell, &mut events);
            }
        }
        self.pending = (self.pending + dt).min(0.25);
        while self.pending >= BLOB_STEP - 1e-5 {
            self.pending -= BLOB_STEP;
            self.fly(world, players, &mut events);
        }
        events
    }
}

#[cfg(test)]
mod tests;
