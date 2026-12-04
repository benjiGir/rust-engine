//! Les créatures et les joueurs **sur la voie** : un train qui roule les bouscule et les blesse,
//! d'autant plus qu'il va vite, et les jette sur le côté.

use engine_voxel::{GridId, SubGrid};
use glam::Vec3;

use super::train_of;
use crate::components::{Collider, Mob, OnGrid, Transform};
use crate::mobs;
use crate::player::players::PlayerId;
use crate::player::survival::DamageCause;
use crate::server::VoxelServer;

/// En dessous de cette vitesse, en blocs par seconde, un train ne fait pas de mal.
const GENTLE: f32 = 1.5;
/// Les dégâts par bloc par seconde au-delà.
const HARM: f32 = 2.5;
/// De combien de secondes on devance la voiture.
const LEAD: f32 = 0.12;
/// La poussée sur le côté, hors de la voie, et le petit bond.
const ASIDE: f32 = 6.0;
const HOP: f32 = 5.0;

/// Une voiture qui roule assez vite pour blesser.
struct Rolling {
    train: Vec<GridId>,
    car: GridId,
    velocity: Vec3,
}

/// La voiture va-t-elle entrer dans le corps debout en `feet` ?
fn reaches(grid: &SubGrid, feet: Vec3, body: &Collider) -> bool {
    let ahead = Vec3::new(grid.velocity.x, 0.0, grid.velocity.z);
    let side = Vec3::new(-ahead.z, 0.0, ahead.x).normalize_or_zero() * (body.width / 2.0);
    [0.3, body.height / 2.0, body.height - 0.1]
        .into_iter()
        .any(|height| {
            [-1.0, 0.0, 1.0].into_iter().any(|s| {
                let point = feet + Vec3::Y * height + side * s - ahead * LEAD;
                grid.world()
                    .is_solid(grid.to_local(point).floor().as_ivec3())
            })
        })
}

/// La poussée que reçoit le corps en `feet` : vers l'avant du train, et hors de sa voie.
fn shove(velocity: Vec3, middle: Vec3, feet: Vec3) -> Vec3 {
    let ahead = Vec3::new(velocity.x, 0.0, velocity.z);
    let forward = ahead.normalize_or_zero();
    let side = Vec3::new(-forward.z, 0.0, forward.x);
    let out = if (feet - middle).dot(side) < 0.0 {
        -side
    } else {
        side
    };
    ahead + out * ASIDE
}

impl VoxelServer {
    /// Un pas : les trains qui roulent bousculent ce qui se trouve devant eux.
    pub(crate) fn run_over(&mut self) {
        let shared = self.mods.subgrids.clone();
        let subs = shared.borrow();
        let rolling: Vec<Rolling> = subs
            .ids()
            .into_iter()
            .filter_map(|car| {
                let grid = subs.get(car)?.borrow();
                grid.rail.as_ref()?;
                let velocity = grid.velocity;
                (Vec3::new(velocity.x, 0.0, velocity.z).length() > GENTLE).then(|| Rolling {
                    train: train_of(&subs, car).cars.iter().map(|c| c.0).collect(),
                    car,
                    velocity,
                })
            })
            .collect();
        if rolling.is_empty() {
            return;
        }
        // Le coup que prend un corps : les dégâts et la poussée.
        let blow = |feet: Vec3, body: &Collider, aboard: Option<GridId>| {
            rolling.iter().find_map(|r| {
                if aboard.is_some_and(|g| r.train.contains(&g)) {
                    return None;
                }
                let grid = subs.get(r.car)?.borrow();
                reaches(&grid, feet, body).then(|| {
                    let speed = Vec3::new(r.velocity.x, 0.0, r.velocity.z).length();
                    (
                        (speed - GENTLE) * HARM,
                        shove(r.velocity, grid.position, feet),
                    )
                })
            })
        };
        let mut creatures = Vec::new();
        self.ecs
            .query::<(&Transform, &Collider, &Mob)>()
            .for_each(|entity, (t, body, _)| {
                if let Some((harm, push)) = blow(t.position, body, None) {
                    creatures.push((entity, harm, push));
                }
            });
        let players: Vec<(PlayerId, f32, Vec3)> = self
            .players
            .iter()
            .filter_map(|p| {
                let feet = self.ecs.get::<Transform>(p.entity)?.position;
                let body = *self.ecs.get::<Collider>(p.entity)?;
                let aboard = self.ecs.get::<OnGrid>(p.entity).map(|on| on.0);
                let (harm, push) = blow(feet, &body, aboard)?;
                Some((p.id, harm, push))
            })
            .collect();
        drop(subs);
        for (entity, harm, push) in creatures {
            if mobs::damage_mob(&mut self.ecs, entity, harm, push) {
                self.ecs.insert(entity, crate::components::Impulse(push));
            }
        }
        for (id, harm, push) in players {
            let before = self.players.set_acting(Some(id));
            if self.hurt_player(harm, DamageCause::Train).is_some() {
                self.push_player(HOP, push);
            }
            self.players.set_acting(before);
        }
    }
}
