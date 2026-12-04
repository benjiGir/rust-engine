//! Les corps et les structures mobiles : être arrêté par une coque, et se tenir sur un pont.
//!
//! La physique d'un corps ([`PlayerBody`]) ne connaît qu'une grille. Un corps **dehors** avance donc
//! dans le monde, puis il est sorti des coques qu'il chevauche ([`push_out_of_hulls`]), chacune
//! testée dans son repère : exact pour une structure droite ou peu penchée, approché au-delà. Un
//! corps **à bord** se simule dans le repère de sa structure ([`boarding`], [`stays_aboard`]).

use glam::{IVec3, Quat, Vec3};

use crate::motion::subgrid::{SubGrid, TurnAxis};
use crate::physics::{PlayerBody, SKIN, STEP_HEIGHT, blockers};
use crate::world::World;

/// Le penchant au-delà duquel le pont d'un vaisseau ne retient plus personne (35 degrés).
pub const DECK_GRIP: f32 = 0.61;
/// Le penchant au-delà duquel le dessus d'une structure couchée ne retient plus personne.
const STEEPEST: f32 = std::f32::consts::FRAC_PI_4;
/// Au-delà de cet enfoncement, un corps n'est pas sorti d'une coque (elle s'est formée autour de lui).
const DEEPEST: f32 = 2.0;

/// À quelle hauteur sous les pieds est le pont, dans le repère de la structure ?
/// `None` s'il n'y a rien de plein dans les deux cases sous les pieds.
pub fn deck_gap(grid: &SubGrid, local: Vec3) -> Option<f32> {
    let base = (local.y - 0.1).floor() as i32;
    (0..=2).find_map(|d| {
        let cell = IVec3::new(local.x.floor() as i32, base - d, local.z.floor() as i32);
        grid.world()
            .is_solid(cell)
            .then(|| local.y - (cell.y + 1) as f32)
    })
}

/// Peut-on se tenir sur cette structure ? Son dessus doit pencher peu : le roulis et le tangage
/// d'un vaisseau, ou, couchée, son angle (celui qu'elle avait en partant, tour complet près).
pub fn carries(grid: &SubGrid) -> bool {
    let turned =
        (grid.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    grid.tilt_angle() <= DECK_GRIP && (grid.axis == TurnAxis::Yaw || turned.abs() <= STEEPEST)
}

/// Des pieds qui se posent sur le pont de `grid` : leur place exacte dans son repère.
pub fn boarding(grid: &SubGrid, feet: Vec3) -> Option<Vec3> {
    if !carries(grid) {
        return None;
    }
    let local = grid.to_local(feet);
    deck_gap(grid, local)
        .filter(|gap| (-0.5..0.2).contains(gap))
        .map(|gap| local - Vec3::Y * gap)
}

/// Un passager à la place `local` est-il encore à bord (ni sauté, ni tombé, ni glissé) ?
pub fn stays_aboard(grid: &SubGrid, local: Vec3) -> bool {
    carries(grid) && deck_gap(grid, local).is_some_and(|gap| gap <= 1.8)
}

/// La boîte d'un corps dans le repère d'une structure.
fn local_box(grid: &SubGrid, body: &PlayerBody) -> (Vec3, Vec3) {
    let half = body.width / 2.0;
    if carries(grid) {
        // Presque droite : la boîte posée sur les pieds, comme à bord.
        let feet = grid.to_local(body.position);
        return (
            feet - Vec3::new(half, 0.0, half),
            feet + Vec3::new(half, body.height, half),
        );
    }
    // Très penchée : la boîte du repère qui enveloppe celle du monde.
    let up = Vec3::Y * (body.height / 2.0);
    let center = grid.to_local(body.position + up);
    let reach = grid.direction_to_local(Vec3::X * half).abs()
        + grid.direction_to_local(up).abs()
        + grid.direction_to_local(Vec3::Z * half).abs();
    (center - reach, center + reach)
}

/// Les boîtes pleines de `world` que la boîte `min..max` chevauche, réunies en une seule.
fn overlapped(world: &World, min: Vec3, max: Vec3) -> Option<(Vec3, Vec3)> {
    let first = min.floor().as_ivec3();
    let last = max.ceil().as_ivec3() - IVec3::ONE;
    let mut found: Option<(Vec3, Vec3)> = None;
    let mut add = |lo: Vec3, hi: Vec3| {
        if min.cmplt(hi).all() && max.cmpgt(lo).all() {
            found = Some(found.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
        }
    };
    for x in first.x..=last.x {
        // Une rangée de plus, dessous : une barrière monte au-delà de sa case.
        for y in first.y - 1..=last.y {
            for z in first.z..=last.z {
                let block = IVec3::new(x, y, z);
                let Some(boxes) = blockers(world, block, y < first.y) else {
                    continue;
                };
                let origin = block.as_vec3();
                if boxes.is_empty() {
                    add(origin, origin + Vec3::ONE);
                }
                for b in boxes.iter() {
                    add(origin + b.min, origin + b.max);
                }
            }
        }
    }
    found
}

/// De combien déplacer le corps dans la direction `along` (du monde) pour qu'il sorte de la
/// coque ; `None` au-delà de [`DEEPEST`].
fn way_out(grid: &SubGrid, body: &PlayerBody, along: Vec3) -> Option<f32> {
    let clear = |distance: f32| {
        let mut moved = *body;
        moved.position += along * distance;
        let (min, max) = local_box(grid, &moved);
        overlapped(grid.world(), min, max).is_none()
    };
    const STRIDE: f32 = 0.1;
    let far = (1..=(DEEPEST / STRIDE) as u32)
        .map(|n| n as f32 * STRIDE)
        .find(|&d| clear(d))?;
    // La sortie la plus proche, entre le dernier pas dedans et le premier dehors.
    let (mut inside, mut outside) = (far - STRIDE, far);
    for _ in 0..8 {
        let middle = (inside + outside) / 2.0;
        if clear(middle) {
            outside = middle;
        } else {
            inside = middle;
        }
    }
    Some(outside + SKIN)
}

/// Sort le corps d'une coque, par le plus court chemin que le terrain laisse libre : vers le haut,
/// le bas, ou à l'horizontale selon le cap de la structure (jamais le long de ses axes penchés,
/// qui feraient grimper un flanc en poussant contre). Un rebord bas se monte. Coincé de tous côtés
/// entre une coque et le terrain, le corps reste où il est.
fn push_out(body: &mut PlayerBody, world: &World, grid: &SubGrid) {
    let (min, max) = local_box(grid, body);
    let Some((_, top)) = overlapped(grid.world(), min, max) else {
        return;
    };
    // Un rebord : ce qui gêne ne monte pas bien haut au-dessus des pieds.
    let ledge = carries(grid) && top.y - min.y <= STEP_HEIGHT + SKIN;
    let heading = Quat::from_rotation_y(-grid.yaw);
    let directions = [
        Vec3::Y,
        Vec3::NEG_Y,
        heading * Vec3::X,
        heading * Vec3::NEG_X,
        heading * Vec3::Z,
        heading * Vec3::NEG_Z,
    ];
    let mut ways = directions.map(|along| {
        let Some(distance) = way_out(grid, body, along) else {
            return (f32::MAX, Vec3::ZERO);
        };
        // Monter sur un rebord passe avant d'en être repoussé.
        let step = ledge && along == Vec3::Y && distance <= STEP_HEIGHT + 0.1;
        let cost = if step { distance * 0.1 } else { distance };
        (cost, along * distance)
    });
    ways.sort_by(|a, b| a.0.total_cmp(&b.0));
    let before = body.position;
    let Some(push) = ways
        .into_iter()
        .filter(|w| w.0 < f32::MAX)
        .find_map(|(_, push)| {
            body.position = before + push;
            (!body.overlaps_solid(world)).then_some(push)
        })
    else {
        body.position = before;
        return;
    };
    let normal = push.normalize_or_zero();
    let closing = (body.velocity - grid.velocity).dot(normal);
    if closing < 0.0 {
        body.velocity -= normal * closing;
    }
    if normal.y > 0.7 {
        body.on_ground = true;
    }
}

/// Sort le corps de toutes les structures `hulls` qu'il chevauche. `world` : le terrain.
pub fn push_out_of_hulls<'a>(
    body: &mut PlayerBody,
    world: &World,
    hulls: impl IntoIterator<Item = &'a SubGrid>,
) {
    for grid in hulls {
        push_out(body, world, grid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::BlockAccess;
    use crate::motion::subgrid::SubGrids;
    use crate::registry::BlockRegistry;
    use crate::registry::test_blocks::stone;

    const DT: f32 = 1.0 / 60.0;

    /// Une plate-forme de pierre de 5 × 5 × 1, son coin bas en (10, 5, 10).
    fn platform() -> SubGrids {
        let mut subs = SubGrids::new(BlockRegistry::builtin());
        let id = subs.create();
        let mut grid = subs.get(id).unwrap().borrow_mut();
        for x in 0..5 {
            for z in 0..5 {
                grid.set_block(IVec3::new(x, 0, z), stone());
            }
        }
        grid.recenter();
        grid.position = Vec3::new(12.5, 5.5, 12.5);
        drop(grid);
        subs
    }

    fn floor() -> World {
        let mut world = World::new();
        for x in 0..30 {
            for z in 0..30 {
                world.set_block(IVec3::new(x, 0, z), stone());
            }
        }
        world
    }

    fn run(body: &mut PlayerBody, world: &World, grid: &SubGrid, walk: Vec3, ticks: u32) {
        for _ in 0..ticks {
            body.step(world, walk, false, DT);
            push_out_of_hulls(body, world, [grid]);
        }
    }

    #[test]
    fn a_body_lands_on_a_hull_and_may_board_it() {
        let (subs, world) = (platform(), floor());
        let grid = subs.get(subs.ids()[0]).unwrap().borrow();
        let mut body = PlayerBody::new(Vec3::new(12.5, 8.0, 12.5));
        run(&mut body, &world, &grid, Vec3::ZERO, 120);
        assert!((body.position.y - 6.0).abs() < 0.02, "{}", body.position.y);
        assert!(body.on_ground);
        assert!(boarding(&grid, body.position).is_some());
    }

    #[test]
    fn a_hull_stops_a_body_walking_into_it() {
        let (subs, world) = (platform(), floor());
        let mut grid = subs.get(subs.ids()[0]).unwrap().borrow_mut();
        // À hauteur de poitrine.
        grid.position = Vec3::new(12.5, 2.2, 12.5);
        let mut body = PlayerBody::new(Vec3::new(4.0, 1.0, 12.5));
        run(&mut body, &world, &grid, Vec3::X * 4.3, 180);
        assert!(body.position.x < 10.0, "arrêté devant : {}", body.position);
        assert!(body.position.x > 9.6, "contre la coque : {}", body.position);
    }

    #[test]
    fn a_turned_hull_deflects_a_body_which_never_enters_it() {
        let (subs, world) = (platform(), floor());
        let mut grid = subs.get(subs.ids()[0]).unwrap().borrow_mut();
        grid.position = Vec3::new(12.5, 2.2, 12.5);
        // Tourné d'un huitième de tour : un coin face au marcheur, un peu de côté.
        grid.yaw = std::f32::consts::FRAC_PI_4;
        let mut body = PlayerBody::new(Vec3::new(4.0, 1.0, 11.5));
        let half = 2.5 * std::f32::consts::SQRT_2;
        for _ in 0..180 {
            run(&mut body, &world, &grid, Vec3::X * 4.3, 1);
            let away = (body.position - grid.position).abs();
            assert!(away.x + away.z > half, "entré : {}", body.position);
        }
        assert!(
            body.position.z < 9.5,
            "il a longé la coque : {}",
            body.position
        );
    }

    #[test]
    fn a_low_hull_is_stepped_onto() {
        let (subs, world) = (platform(), floor());
        let mut grid = subs.get(subs.ids()[0]).unwrap().borrow_mut();
        // Son dessus à un demi-bloc du sol.
        grid.position = Vec3::new(12.5, 1.0, 12.5);
        let mut body = PlayerBody::new(Vec3::new(8.0, 1.0, 12.5));
        run(&mut body, &world, &grid, Vec3::X * 4.3, 50);
        assert!(body.position.x > 10.5, "{}", body.position);
        assert!((body.position.y - 1.5).abs() < 0.05, "{}", body.position);
    }

    #[test]
    fn a_sloping_underside_stops_a_walker_instead_of_burying_it() {
        let (subs, world) = (platform(), floor());
        let mut grid = subs.get(subs.ids()[0]).unwrap().borrow_mut();
        // Un pont relevé vers +x : son dessous descend sous la tête à mesure qu'on avance vers -x.
        grid.position = Vec3::new(12.5, 3.0, 12.5);
        grid.tilt = Quat::from_rotation_z(0.3);
        let mut body = PlayerBody::new(Vec3::new(19.0, 1.0, 12.5));
        run(&mut body, &world, &grid, Vec3::NEG_X * 4.3, 180);
        assert!(body.position.x > 11.0, "arrêté dessous : {}", body.position);
        assert!(body.position.x < 15.5, "sous le pont : {}", body.position);
        assert!((body.position.y - 1.0).abs() < 0.05, "{}", body.position);
    }

    #[test]
    fn a_leaning_side_is_not_climbed_by_pushing_against_it() {
        let (subs, world) = (platform(), floor());
        let mut grid = subs.get(subs.ids()[0]).unwrap().borrow_mut();
        // Le flanc +x, penché vers l'arrière comme une rampe trop raide.
        grid.position = Vec3::new(12.5, 2.2, 12.5);
        grid.tilt = Quat::from_rotation_z(0.29);
        let mut body = PlayerBody::new(Vec3::new(19.0, 1.0, 12.5));
        run(&mut body, &world, &grid, Vec3::NEG_X * 4.3, 240);
        assert!(body.position.y < 1.7, "il a grimpé : {}", body.position);
        assert!(body.position.x > 12.0, "il a traversé : {}", body.position);
    }

    #[test]
    fn a_hull_does_not_push_a_body_through_a_wall() {
        let (subs, mut world) = (platform(), floor());
        for y in 1..4 {
            for z in 0..30 {
                world.set_block(IVec3::new(9, y, z), stone());
            }
        }
        let mut grid = subs.get(subs.ids()[0]).unwrap().borrow_mut();
        grid.position = Vec3::new(12.7, 2.2, 12.5);
        let mut body = PlayerBody::new(Vec3::new(10.31, 1.0, 12.5));
        run(&mut body, &world, &grid, Vec3::ZERO, 30);
        assert!(body.position.x >= 10.29, "{}", body.position);
    }

    #[test]
    fn a_ship_on_its_side_carries_nobody_but_still_stops_bodies() {
        let (subs, world) = (platform(), floor());
        let mut grid = subs.get(subs.ids()[0]).unwrap().borrow_mut();
        grid.position = Vec3::new(12.5, 3.5, 12.5);
        // Debout sur la tranche : un mur perpendiculaire à x.
        grid.tilt = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        assert!(!carries(&grid));
        let mut body = PlayerBody::new(Vec3::new(8.0, 1.0, 12.5));
        run(&mut body, &world, &grid, Vec3::X * 4.3, 120);
        assert!(body.position.x < 12.0, "{}", body.position);
    }
}
