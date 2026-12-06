//! Les **sièges** (`behavior: "core:seat"`) : un clic droit sur un banc ou une chaise y assoit le
//! joueur, Maj le relève. Un siège porte un passager à la fois.
//!
//! Le passager est « porté » comme dans un wagonnet : il reçoit le composant [`Riding`], dont
//! l'hôte est ici une **ancre** invisible posée sur le siège. L'ancre n'est ni sauvegardée ni
//! envoyée aux fenêtres ; elle disparaît quand son passager se lève ou quand le bloc est cassé.

use engine_ecs::{Entity, World};
use glam::{IVec3, Vec3};

use super::carts::{self, Riding};
use crate::components::{PreviousPosition, Transform};
use crate::server::VoxelServer;
use crate::shared::StreamerExt as _;

/// Le nom du comportement dans `blocks.ron`.
pub const SEAT: &str = "core:seat";

/// Le bloc où l'ancre est posée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeatAnchor(pub IVec3);

/// La hauteur de l'ancre sur le bloc : le passager s'assoit 0,3 plus haut (voir `carts.rs`), ce
/// qui met ses pieds à l'assise d'un banc de demi-bloc.
const ANCHOR_HEIGHT: f32 = 0.2;

/// Ce bloc est-il un siège ?
fn is_seat(world: &World, pos: IVec3) -> bool {
    let shared = world.streamer();
    let streamer = shared.borrow();
    let block = streamer.world().block(pos);
    streamer.world().registry().def(block).behavior.as_deref() == Some(SEAT)
}

/// L'ancre posée sur ce siège, et son passager s'il en a un.
fn anchor_at(world: &World, pos: IVec3) -> Option<Entity> {
    let mut found = None;
    world
        .query::<(&SeatAnchor,)>()
        .for_each(|entity, (anchor,)| {
            if anchor.0 == pos {
                found = Some(entity);
            }
        });
    found
}

fn rider_of(world: &World, anchor: Entity) -> Option<Entity> {
    let mut found = None;
    world.query::<(&Riding,)>().for_each(|entity, (riding,)| {
        if riding.0 == anchor {
            found = Some(entity);
        }
    });
    found
}

/// Assoit `rider` sur le siège en `pos`. `false` : ce n'est pas un siège, ou il est pris.
pub fn sit(world: &mut World, rider: Entity, pos: IVec3) -> bool {
    if !is_seat(world, pos) {
        return false;
    }
    if let Some(anchor) = anchor_at(world, pos) {
        if rider_of(world, anchor) == Some(rider) {
            return true;
        }
        if rider_of(world, anchor).is_some() {
            return false;
        }
    }
    // Un joueur déjà assis ailleurs (siège, wagon, cheval) s'en lève d'abord.
    crate::mobs::mounts::dismount(world, rider);
    carts::dismount(world, rider);
    let anchor = anchor_at(world, pos).unwrap_or_else(|| {
        let at = pos.as_vec3() + Vec3::new(0.5, ANCHOR_HEIGHT, 0.5);
        world.spawn((
            Transform {
                position: at,
                yaw: 0.0,
            },
            PreviousPosition(at),
            SeatAnchor(pos),
        ))
    });
    world.insert(rider, Riding(anchor));
    true
}

/// Le système de pas fixe : une ancre sans passager disparaît ; sans siège dessous, elle relève
/// le sien d'abord.
pub fn update(world: &mut World) {
    let mut anchors: Vec<(Entity, IVec3)> = Vec::new();
    world
        .query::<(&SeatAnchor,)>()
        .for_each(|entity, (anchor,)| anchors.push((entity, anchor.0)));
    for (anchor, pos) in anchors {
        let rider = rider_of(world, anchor);
        if let Some(rider) = rider
            && !is_seat(world, pos)
        {
            carts::dismount(world, rider);
        }
        if rider.is_none() || !is_seat(world, pos) {
            world.despawn(anchor);
        }
    }
    // Sans wagon, le système des wagons ne porte personne : les assis le sont ici.
    carts::carry_riders(world);
}

impl VoxelServer {
    /// Un clic droit sur un siège : s'y asseoir. `false` : ce n'est pas un siège.
    pub fn use_seat(&mut self) -> bool {
        let Some(pos) = self.aim().hit.map(|h| h.block_pos) else {
            return false;
        };
        if !is_seat(&self.ecs, pos) {
            return false;
        }
        let rider = self.players.entity();
        if sit(&mut self.ecs, rider, pos) {
            self.toast("Maj pour se lever");
        } else {
            self.toast("Cette place est prise");
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::boot::tests::headless;

    fn stage() -> (VoxelServer, IVec3) {
        let mut server = headless();
        for _ in 0..2000 {
            server.stream_world();
            if server.streamer().is_idle() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let feet = crate::player::body(&server.ecs, server.players.entity()).position;
        (server, feet.floor().as_ivec3() + IVec3::new(4, 10, 0))
    }

    fn place(server: &mut VoxelServer, pos: IVec3, key: &str) {
        let block = server.registry.id(key).expect(key);
        assert!(server.edit(pos, block), "{key}");
    }

    fn step(server: &mut VoxelServer) {
        server.sim_step += 1;
        server.fixed_step(1.0 / 60.0);
    }

    /// Un banc accueille un joueur, refuse un second, relève le premier à Maj et libère la
    /// place : l'ancre disparaît avec lui.
    #[test]
    fn a_bench_seats_one_player_at_a_time() {
        let (mut server, at) = stage();
        place(&mut server, at, "decor:bench[facing=north]");
        let player = server.players.entity();
        let other = server.ecs.spawn((
            Transform {
                position: Vec3::ZERO,
                yaw: 0.0,
            },
            PreviousPosition(Vec3::ZERO),
        ));

        assert!(sit(&mut server.ecs, player, at));
        assert!(!sit(&mut server.ecs, other, at), "la place est prise");
        let seated = server.ecs.get::<Riding>(player).map(|r| r.0);
        assert!(seated.is_some());
        step(&mut server);
        let feet = crate::player::body(&server.ecs, player).position;
        assert!((feet.x - (at.x as f32 + 0.5)).abs() < 0.01, "{feet}");
        assert!((feet.y - (at.y as f32 + 0.5)).abs() < 0.05, "{feet}");

        assert!(server.dismount());
        step(&mut server);
        assert!(!server.ecs.has::<Riding>(player));
        assert!(
            anchor_at(&server.ecs, at).is_none(),
            "l'ancre part avec lui"
        );
        assert!(sit(&mut server.ecs, other, at), "la place est libre");
    }

    /// On ne s'assoit que sur un siège ; casser le siège relève son occupant.
    #[test]
    fn breaking_the_seat_stands_the_rider_up() {
        let (mut server, at) = stage();
        place(&mut server, at, "core:stone");
        assert!(!sit(&mut server.ecs, server.players.entity(), at));
        place(&mut server, at, "decor:passenger_seat[facing=south]");
        let player = server.players.entity();
        assert!(sit(&mut server.ecs, player, at));
        place(&mut server, at, "core:air");
        step(&mut server);
        assert!(!server.ecs.has::<Riding>(player));
        assert!(anchor_at(&server.ecs, at).is_none());
    }
}
