//! Le corps du joueur de la fenêtre, **prédit** : la fenêtre fait tourner elle-même la physique de son
//! joueur ([`PlayerBody`], la même que le serveur) sur sa réplique du monde, et envoie le résultat à
//! chaque pas (`ClientMsg::Move`). Le serveur ne simule plus ce joueur (le système `physics` saute
//! les entités marquées [`crate::components::Predicted`]) : il range la position reçue, la contrôle si
//! `VOXEL_CHECK_MOVES=1`, et répond par un `ServerMsg::Correct` quand il déplace le joueur lui-même
//! (réapparition, téléportation, mouvement refusé) ou quand le joueur est **porté** (wagon, commandes
//! d'un train) : là c'est le serveur qui simule, et la fenêtre suit. Un coup reçu arrive en
//! `ServerMsg::Push` : le recul s'applique au corps prédit.
//!
//! **À bord d'une structure mobile**, la fenêtre prédit aussi : elle marche dans le repère du pont
//! ([`Aboard`]), sur sa réplique de la structure, et envoie cette place-là. Le retard de la
//! structure sur le serveur ne se sent donc pas. Dehors, les coques l'arrêtent.
//!
//! La caméra se place d'après ce corps, interpolé entre ses deux derniers pas : le joueur se voit
//! bouger sans attendre le serveur, ce qui comptera quand celui-ci sera à l'autre bout d'un réseau.

use engine_voxel::{
    ChunkStreamer, GridId, PLAYER_EYE_HEIGHT, PlayerBody, SNEAK_EYE_HEIGHT, SubGrid, TurnAxis,
};
use glam::Vec3;

use crate::net::protocol::DeckMove;
use crate::player::MoveMode;

/// Les structures que voit la fenêtre, à leur pose.
pub type Ships<'a> = [(GridId, &'a SubGrid)];

/// Le joueur à bord : son corps dans le repère de la structure.
#[derive(Debug, Clone, Copy)]
pub struct Aboard {
    pub grid: GridId,
    pub body: PlayerBody,
    /// Les pieds (dans le repère) au pas précédent.
    previous: Vec3,
    /// Le cap de la structure à la dernière image, pour tourner la caméra avec elle.
    yaw: f32,
}

fn find<'a>(ships: &Ships<'a>, id: GridId) -> Option<&'a SubGrid> {
    ships.iter().find(|s| s.0 == id).map(|s| s.1)
}

/// Le corps prédit du joueur de la fenêtre.
#[derive(Debug, Clone, Copy)]
pub struct PredictedBody {
    /// La physique : position des pieds, vitesse, sol, eau.
    pub body: PlayerBody,
    /// Les pieds au pas précédent, pour interpoler la caméra.
    pub previous: Vec3,
    pub mode: MoveMode,
    /// Le terrain autour n'est pas encore arrivé : le corps attend sans bouger.
    pub frozen: bool,
    /// Un wagon porte le joueur (ou il conduit un train) : le serveur le simule, la fenêtre suit.
    pub carried: bool,
    /// De 0 (debout) à 1 (accroupi) : la caméra descend en douceur (voir [`Self::eye`]).
    pub crouch: f32,
    /// Sur le pont d'une structure mobile ; `body` en est alors le reflet dans le monde.
    pub aboard: Option<Aboard>,
    /// Revenu à bord : la place à reprendre dès que la structure est là, et depuis combien de
    /// temps on l'attend. Rien ne part au serveur d'ici là : c'est lui qui nous porte.
    awaiting: Option<(DeckMove, f32)>,
}

/// Ce qu'il faut de secondes pour baisser ou relever la caméra du joueur qui s'accroupit.
const CROUCH_SECONDS: f32 = 0.12;

/// Rapproche `value` de `target` d'un pas de `dt` secondes sur `CROUCH_SECONDS`.
fn approach(value: f32, target: f32, dt: f32) -> f32 {
    let step = dt / CROUCH_SECONDS;
    if value < target {
        (value + step).min(target)
    } else {
        (value - step).max(target)
    }
}

/// Au-delà, on n'attend plus la structure où l'on doit revenir.
const AWAIT_DECK: f32 = 20.0;

impl PredictedBody {
    pub fn new(feet: Vec3, mode: MoveMode) -> Self {
        Self {
            body: PlayerBody::new(feet),
            previous: feet,
            mode,
            frozen: false,
            carried: false,
            crouch: 0.0,
            aboard: None,
            awaiting: None,
        }
    }

    /// Le joueur revient à bord : il reprendra sa place quand la fenêtre verra la structure.
    pub fn return_aboard(&mut self, deck: DeckMove) {
        self.awaiting = Some((deck, 0.0));
    }

    /// Toujours en attente de sa structure.
    pub fn awaiting_deck(&self) -> bool {
        self.awaiting.is_some()
    }

    pub fn feet(&self) -> Vec3 {
        self.body.position
    }

    /// Les yeux à afficher : interpolés en marche (`alpha` entre le pas précédent et le dernier),
    /// tels quels en vol (le vol avance à chaque image).
    pub fn eye(&self, alpha: f32) -> Vec3 {
        let feet = if self.mode == MoveMode::Walk || self.carried {
            self.previous.lerp(self.body.position, alpha)
        } else {
            self.body.position
        };
        feet + Vec3::Y * (PLAYER_EYE_HEIGHT - (PLAYER_EYE_HEIGHT - SNEAK_EYE_HEIGHT) * self.crouch)
    }

    /// Un pas de physique en marche, sur le monde et les structures que voit la fenêtre.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        world: &ChunkStreamer,
        ships: &Ships,
        walk: Vec3,
        jump: bool,
        sneak: bool,
        gravity: f32,
        dt: f32,
    ) {
        self.previous = self.body.position;
        if self.mode == MoveMode::Fly || self.carried {
            self.aboard = None;
            self.awaiting = None;
            self.body.sneaking = false;
            self.body.crouched = false;
            self.body.height = engine_voxel::PLAYER_HEIGHT;
            self.crouch = 0.0;
            return;
        }
        self.body.sneaking = sneak;
        self.crouch = approach(self.crouch, if self.body.crouched { 1.0 } else { 0.0 }, dt);
        if self.awaiting.is_some() {
            self.take_place(ships, dt);
            return;
        }
        self.body.gravity = gravity;
        if self.aboard.is_some() {
            self.step_aboard(ships, walk, jump, sneak, gravity, dt);
            return;
        }
        self.frozen = !crate::mobs::surroundings_ready(world, &self.body);
        if self.frozen {
            self.body.velocity = Vec3::ZERO;
            return;
        }
        self.body.step(world.world(), walk, jump, dt);
        let hulls = ships.iter().map(|s| s.1);
        engine_voxel::push_out_of_hulls(&mut self.body, world.world(), hulls);
        self.board(ships);
    }

    /// Reprend sa place à bord si la structure est arrivée et la porte ; sinon attend, immobile.
    fn take_place(&mut self, ships: &Ships, dt: f32) {
        let Some((deck, waited)) = self.awaiting else {
            return;
        };
        self.frozen = true;
        self.body.velocity = Vec3::ZERO;
        let ready = find(ships, deck.grid).filter(|g| engine_voxel::stays_aboard(g, deck.local));
        let Some(grid) = ready else {
            let waited = waited + dt;
            self.awaiting = (waited < AWAIT_DECK).then_some((deck, waited));
            return;
        };
        self.awaiting = None;
        self.frozen = false;
        let mut body = self.body;
        body.position = deck.local;
        body.impulse = Vec3::ZERO;
        self.aboard = Some(Aboard {
            grid: deck.grid,
            body,
            previous: deck.local,
            yaw: grid.yaw,
        });
        self.body.position = grid.to_world(deck.local);
        self.previous = self.body.position;
    }

    /// Posé sur un pont : on y monte.
    fn board(&mut self, ships: &Ships) {
        let Some((id, grid, local)) = ships.iter().find_map(|&(id, grid)| {
            engine_voxel::boarding(grid, self.body.position).map(|local| (id, grid, local))
        }) else {
            return;
        };
        let mut body = self.body;
        body.position = local;
        body.velocity = grid.direction_to_local(self.body.velocity - grid.velocity);
        body.impulse = grid.direction_to_local(self.body.impulse);
        self.aboard = Some(Aboard {
            grid: id,
            body,
            previous: local,
            yaw: grid.yaw,
        });
        self.body.position = grid.to_world(local);
    }

    fn step_aboard(
        &mut self,
        ships: &Ships,
        walk: Vec3,
        jump: bool,
        sneak: bool,
        gravity: f32,
        dt: f32,
    ) {
        let Some(aboard) = &mut self.aboard else {
            return;
        };
        let Some(grid) = find(ships, aboard.grid) else {
            // Reposée ou disparue : le corps reste où il est dans le monde.
            self.aboard = None;
            return;
        };
        self.frozen = false;
        aboard.previous = aboard.body.position;
        aboard.body.gravity = gravity;
        aboard.body.sneaking = sneak;
        aboard
            .body
            .step(grid.world(), grid.direction_to_local(walk), jump, dt);
        let local = aboard.body;
        self.previous = grid.to_world(aboard.previous);
        self.body.position = grid.to_world(local.position);
        self.body.velocity = grid.direction_to_world(local.velocity);
        self.body.impulse = grid.direction_to_world(local.impulse);
        self.body.on_ground = local.on_ground;
        self.body.crouched = local.crouched;
        self.body.height = local.height;
        self.body.in_liquid = false;
        self.body.submersion = 0.0;
        self.body.splash = 0.0;
        if !engine_voxel::stays_aboard(grid, local.position) {
            // Sauté, tombé ou glissé : de retour dans le monde, avec l'élan de la structure.
            self.body.velocity += grid.velocity;
            self.aboard = None;
        }
    }

    /// Chaque image : à bord, replace le corps sur la structure à sa pose affichée. Renvoie de
    /// combien le pont a tourné sous les pieds depuis la dernière fois (pour la caméra).
    pub fn follow(&mut self, ships: &Ships) -> f32 {
        let Some(aboard) = &mut self.aboard else {
            return 0.0;
        };
        let Some(grid) = find(ships, aboard.grid) else {
            return 0.0;
        };
        self.previous = grid.to_world(aboard.previous);
        self.body.position = grid.to_world(aboard.body.position);
        let turn = (grid.yaw - aboard.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        aboard.yaw = grid.yaw;
        // Couchée, elle soulève son passager sans le faire pivoter.
        if grid.axis == TurnAxis::Yaw {
            turn
        } else {
            0.0
        }
    }

    /// La place à bord, telle qu'elle part au serveur.
    pub fn deck(&self) -> Option<DeckMove> {
        self.aboard.map(|a| DeckMove {
            grid: a.grid,
            local: a.body.position,
            velocity: a.body.velocity,
        })
    }

    /// Vol libre : déplacement direct, sans collision, à chaque image.
    pub fn fly(&mut self, direction: Vec3, speed: f32, dt: f32) {
        self.body.position += direction.normalize_or_zero() * speed * dt;
    }

    /// Place les pieds, sans interpoler depuis l'ancienne position.
    pub fn place(&mut self, feet: Vec3) {
        self.aboard = None;
        self.awaiting = None;
        self.body.position = feet;
        self.previous = feet;
    }

    /// Marche ou vol : on repart d'une vitesse nulle.
    pub fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            MoveMode::Walk => MoveMode::Fly,
            MoveMode::Fly => MoveMode::Walk,
        };
        self.previous = self.body.position;
        self.body.velocity = Vec3::ZERO;
        self.aboard = None;
    }

    /// Le serveur place le joueur. Porté, le corps glisse vers la nouvelle position (la caméra
    /// interpole) et garde la vitesse du serveur ; sinon il y saute, arrêté.
    pub fn correct(&mut self, position: Vec3, velocity: Vec3, carried: bool) {
        if carried {
            self.aboard = None;
            self.awaiting = None;
            self.previous = self.body.position;
            self.body.position = position;
            self.body.velocity = velocity;
        } else {
            self.place(position);
            self.body.velocity = Vec3::ZERO;
            self.body.impulse = Vec3::ZERO;
        }
        self.carried = carried;
    }

    /// Un coup reçu : un petit bond et une poussée qui s'amortit (voir `PlayerBody::impulse`).
    pub fn push(&mut self, up: f32, impulse: Vec3) {
        self.body.velocity.y = up;
        self.body.impulse = impulse;
        if let Some(aboard) = &mut self.aboard {
            // Dans le repère du pont, à peu près droit : le bond reste vers le haut.
            aboard.body.velocity.y = up;
            aboard.body.impulse = impulse;
        }
    }
}

impl crate::server::VoxelServer {
    /// Le serveur simule le joueur : un wagon le porte, ou il conduit un train. (Marcher à bord
    /// d'une structure se prédit dans la fenêtre.)
    pub fn carried(&self, entity: engine_ecs::Entity) -> bool {
        self.ecs.has::<crate::components::Driving>(entity)
            || self.ecs.has::<crate::vehicles::carts::Riding>(entity)
    }

    /// Le serveur a-t-il déplacé le joueur depuis le dernier accord avec sa fenêtre ? À bord, la
    /// place se compare dans le repère de la structure.
    fn displaced(&self, player: crate::player::players::PlayerId) -> bool {
        let Some(state) = self.players.get(player) else {
            return false;
        };
        let here = crate::player::body(&self.ecs, state.entity).position;
        match state.deck {
            Some((id, local)) => self
                .mods
                .subgrids
                .borrow()
                .get(id)
                .is_none_or(|grid| grid.borrow().to_local(here).distance_squared(local) > 1e-4),
            None => state
                .synced
                .is_some_and(|feet| feet.distance_squared(here) > 1e-8),
        }
    }

    /// Range le mouvement que la fenêtre du joueur a joué. Si le serveur l'a déplacé depuis le dernier
    /// accord (réapparition, téléportation), ce mouvement est périmé : le joueur reçoit sa vraie
    /// place. Porté, seul le serveur le déplace. À bord, la place dans le repère de la structure
    /// fait foi, si le pont du serveur la porte bien.
    pub fn store_move(&mut self, player: crate::player::players::PlayerId, moved: StoredMove) {
        let Some(state) = self.players.get(player) else {
            return;
        };
        let entity = state.entity;
        if !self.ecs.has::<crate::components::Predicted>(entity) || self.carried(entity) {
            return;
        }
        let here = crate::player::body(&self.ecs, entity).position;
        if self.displaced(player) {
            self.send_correct(player, false);
            return;
        }
        let aboard = moved.deck.and_then(|deck| {
            let subs = self.mods.subgrids.borrow();
            let grid = subs.get(deck.grid)?.borrow();
            engine_voxel::stays_aboard(&grid, deck.local).then(|| {
                (
                    deck,
                    grid.to_world(deck.local),
                    grid.direction_to_world(deck.velocity),
                )
            })
        });
        let (position, speed) = aboard.map_or((moved.position, moved.velocity), |a| (a.1, a.2));
        match aboard {
            Some((deck, ..)) => {
                self.ecs
                    .insert(entity, crate::components::OnGrid(deck.grid));
            }
            None => {
                self.ecs.remove::<crate::components::OnGrid>(entity);
            }
        }
        if let Some(mut previous) = self
            .ecs
            .get_mut::<crate::components::PreviousPosition>(entity)
        {
            previous.0 = here;
        }
        if let Some(mut transform) = self.ecs.get_mut::<crate::components::Transform>(entity) {
            transform.position = position;
        }
        if let Some(mut velocity) = self.ecs.get_mut::<crate::components::Velocity>(entity) {
            velocity.0 = speed;
        }
        if let Some(mut collider) = self.ecs.get_mut::<crate::components::Collider>(entity) {
            collider.on_ground = moved.on_ground;
            collider.in_liquid = moved.in_liquid;
            collider.frozen = moved.frozen;
        }
        match moved.mode {
            MoveMode::Fly => {
                self.ecs.insert(entity, crate::components::Flying);
            }
            MoveMode::Walk => {
                self.ecs.remove::<crate::components::Flying>(entity);
            }
        }
        if let Some(state) = self.players.get_mut(player) {
            state.synced = Some(position);
            state.deck = aboard.map(|a| (a.0.grid, a.0.local));
        }
    }

    /// Dit au joueur où il est vraiment, et en fait le nouvel accord.
    pub fn send_correct(&mut self, player: crate::player::players::PlayerId, carried: bool) {
        let Some(state) = self.players.get(player) else {
            return;
        };
        let entity = state.entity;
        // Replacée par le serveur, sa fenêtre décidera de nouveau si elle est à bord.
        if !carried {
            self.ecs.remove::<crate::components::OnGrid>(entity);
        }
        let position = crate::player::body(&self.ecs, entity).position;
        let velocity = self
            .ecs
            .get::<crate::components::Velocity>(entity)
            .map_or(Vec3::ZERO, |v| v.0);
        if let Some(state) = self.players.get_mut(player) {
            state.synced = Some(position);
            state.deck = None;
            state.carried = carried;
        }
        self.replies.push((
            player,
            crate::net::protocol::ServerMsg::Correct {
                position,
                velocity,
                carried,
            },
        ));
    }

    /// Fin de pas : chaque joueur prédit que le serveur a déplacé (ou qui est porté) reçoit sa place.
    pub fn correct_predicted(&mut self) {
        let players: Vec<_> = self
            .players
            .iter()
            .filter(|p| self.ecs.has::<crate::components::Predicted>(p.entity))
            .map(|p| (p.id, p.entity, p.carried))
            .collect();
        for (id, entity, was_carried) in players {
            let carried = self.carried(entity);
            if self.displaced(id) || carried != was_carried {
                self.send_correct(id, carried);
            }
        }
    }

    /// Un coup : le joueur recule. Prédit (et pas porté), c'est sa fenêtre qui le fait reculer.
    pub fn push_player(&mut self, up: f32, impulse: Vec3) {
        let entity = self.players.entity();
        if self.ecs.has::<crate::components::Predicted>(entity) && !self.carried(entity) {
            let id = self.players.current_id();
            self.replies
                .push((id, crate::net::protocol::ServerMsg::Push { up, impulse }));
            return;
        }
        if let Some(mut velocity) = self.ecs.get_mut::<crate::components::Velocity>(entity) {
            velocity.0.y = up;
        }
        self.ecs.insert(entity, crate::components::Impulse(impulse));
    }
}

/// Un mouvement reçu, tel que le serveur le range.
#[derive(Debug, Clone, Copy)]
pub struct StoredMove {
    pub position: Vec3,
    pub velocity: Vec3,
    pub on_ground: bool,
    pub in_liquid: bool,
    pub frozen: bool,
    pub mode: MoveMode,
    pub deck: Option<crate::net::protocol::DeckMove>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_correction_snaps_unless_the_player_is_carried() {
        let mut body = PredictedBody::new(Vec3::ZERO, MoveMode::Walk);
        body.body.velocity = Vec3::X;
        body.correct(Vec3::new(5.0, 0.0, 0.0), Vec3::ONE, false);
        assert_eq!(
            (body.previous, body.feet()),
            (Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 0.0, 0.0))
        );
        assert_eq!(body.body.velocity, Vec3::ZERO);
        body.correct(Vec3::new(6.0, 0.0, 0.0), Vec3::ONE, true);
        assert_eq!(body.previous, Vec3::new(5.0, 0.0, 0.0));
        assert_eq!(body.eye(0.5).x, 5.5);
        assert_eq!(body.body.velocity, Vec3::ONE);
    }

    #[test]
    fn flying_moves_straight_and_toggling_stops_the_body() {
        let mut body = PredictedBody::new(Vec3::new(0.0, 80.0, 0.0), MoveMode::Fly);
        body.fly(Vec3::X * 2.0, 12.0, 0.5);
        assert_eq!(body.feet(), Vec3::new(6.0, 80.0, 0.0));
        assert_eq!(body.eye(0.0), body.feet() + Vec3::Y * PLAYER_EYE_HEIGHT);
        body.body.velocity = Vec3::ONE;
        body.toggle_mode();
        assert_eq!(
            (body.mode, body.body.velocity),
            (MoveMode::Walk, Vec3::ZERO)
        );
        assert_eq!(body.previous, body.feet());
    }

    #[test]
    fn the_window_boards_a_deck_walks_in_its_frame_and_steps_off() {
        use engine_voxel::{BlockAccess, SubGrids};
        use glam::IVec3;
        let registry = engine_voxel::BlockRegistry::builtin();
        let planks = registry.id("core:oak_planks").unwrap();
        let mut subs = SubGrids::new(registry);
        let id = subs.create();
        let mut grid = subs.get(id).unwrap().borrow_mut();
        for x in 0..7 {
            for z in 0..7 {
                grid.set_block(IVec3::new(x, 0, z), planks);
            }
        }
        grid.recenter();
        grid.position = Vec3::new(0.5, 80.5, 0.5);
        let mut body = PredictedBody::new(Vec3::new(0.5, 81.05, 0.5), MoveMode::Walk);
        body.board(&[(id, &*grid)]);
        let start = body.deck().expect("à bord").local;
        // Le pont avance et tourne : sans marcher, la place sur le pont ne change pas, et la
        // caméra suit.
        let mut turned = 0.0;
        for _ in 0..60 {
            grid.position.x += 0.05;
            grid.yaw += 0.01;
            let ships = [(id, &*grid)];
            body.step_aboard(&ships, Vec3::ZERO, false, false, 32.0, 1.0 / 60.0);
            turned += body.follow(&ships);
        }
        let now = body.deck().expect("toujours à bord").local;
        assert!(now.distance(start) < 0.05, "{start} → {now}");
        assert!((turned - 0.6).abs() < 1e-3, "{turned}");
        assert!(body.feet().distance(grid.to_world(now)) < 1e-3);
        assert!(body.body.on_ground);
        // Marcher jusqu'au bord et tomber : de retour dans le monde.
        for _ in 0..180 {
            body.step_aboard(
                &[(id, &*grid)],
                Vec3::X * 4.3,
                false,
                false,
                32.0,
                1.0 / 60.0,
            );
        }
        assert!(body.deck().is_none());
    }

    #[test]
    fn a_push_sets_the_jump_and_the_impulse() {
        let mut body = PredictedBody::new(Vec3::ZERO, MoveMode::Walk);
        body.push(5.0, Vec3::X * 4.0);
        assert_eq!(
            (body.body.velocity.y, body.body.impulse),
            (5.0, Vec3::X * 4.0)
        );
    }
}
