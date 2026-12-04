//! Essais des trains : choisir sa voie, rouler attelés dans les deux sens, par le même chemin.

use std::sync::Arc;

use glam::{IVec3, Vec3};
use rustc_hash::{FxHashMap, FxHashSet};

use super::super::tests::{EAST, Layout, cell};
use super::*;
use crate::grid::GridId;
use crate::motion::track::cantons::Cantons;
use crate::motion::track::route::{Section, Steering};
use crate::motion::track::routing::find_route;
use crate::motion::track::{Heading, Switch};
use crate::registry::BlockRegistry;

/// Une voie vers l'est de 0 à 40, d'où part en 20 un quart de tour à gauche, puis une ligne vers
/// le nord.
fn fork() -> Layout {
    let mut layout = Layout::default();
    layout.row(cell(0, 5, 0), EAST, 41);
    layout.row(cell(34, 5, -14), Heading::new(0), 16);
    layout.link(cell(20, 5, 0), EAST, cell(34, 5, -14), Heading::new(4));
    layout
}

/// Une voiture sans blocs, bogies en `rear` et `front`.
fn car(layout: &Layout, id: u32, rear: IVec3, front: IVec3) -> SubGrid {
    let mut grid = SubGrid::new(GridId(id), Arc::new(BlockRegistry::empty()));
    let car = TrainCar::between(rear, front, &layout.sections()).expect("relié");
    grid.nose = Vec3::X;
    apply(&mut grid, &car.place(Vec3::X));
    grid.rail = Some(Box::new(car));
    grid
}

fn bogie(grid: &SubGrid, front: bool) -> Vec3 {
    let car = grid.rail.as_deref().expect("une voiture");
    car.point(car.bogie(front)).0
}

/// Fait rouler deux voitures attelées `seconds` secondes, en vérifiant à chaque pas que
/// l'attelage garde sa longueur et que rien ne saute.
fn run(
    layout: &Layout,
    train: &mut [(&mut SubGrid, bool)],
    hitch: (bool, bool, f32),
    speed: f32,
    turn: f32,
    seconds: f32,
) -> bool {
    let sections = layout.sections();
    let dt = 1.0 / 60.0;
    for _ in 0..(seconds / dt) as usize {
        let was: Vec<Vec3> = train.iter().map(|(g, _)| g.position).collect();
        let mut members: Vec<Member> = train
            .iter_mut()
            .map(|(grid, flipped)| Member {
                grid,
                flipped: *flipped,
            })
            .collect();
        let step = drive_train(
            &mut members,
            &[hitch.2],
            &mut [],
            speed,
            Steering::Turn(turn),
            &sections,
            &|_| false,
            dt,
        );
        let apart = bogie(train[0].0, hitch.0).distance(bogie(train[1].0, hitch.1));
        assert!(
            (apart - hitch.2).abs() < 0.02,
            "{apart} au lieu de {}",
            hitch.2
        );
        for ((grid, _), was) in train.iter().zip(was) {
            assert!(
                grid.position.distance(was) < 3.0 * speed.abs() * dt + 0.01,
                "saut"
            );
        }
        if step.stopped {
            return true;
        }
    }
    false
}

#[test]
fn the_driver_picks_the_branch() {
    let layout = fork();
    let sections = layout.sections();
    for (turn, left) in [(-1.0, true), (0.0, false), (1.0, false)] {
        let mut car = TrainCar::between(cell(10, 5, 0), cell(14, 5, 0), &sections).expect("relié");
        for _ in 0..200 {
            car.steer(0.1, &sections, Steering::Turn(turn), [0.0; 2]);
        }
        let front = car.point(car.front).0;
        assert_eq!(front.z < -1.0, left, "{turn} : {front}");
    }
}

/// Où la tête d'une voiture arrive après 20 s à 6 m/s dans `fork`, avec cet aiguilleur et cette
/// demande du conducteur : `true` si elle a pris la branche de gauche.
fn takes_left(switch: Switch, turn: f32) -> bool {
    let mut layout = fork();
    layout.switch(cell(20, 5, 0), switch);
    let sections = layout.sections();
    let mut car = TrainCar::between(cell(10, 5, 0), cell(14, 5, 0), &sections).expect("relié");
    for _ in 0..200 {
        car.steer(0.1, &sections, Steering::Turn(turn), [0.0; 2]);
    }
    car.point(car.front).0.z < -1.0
}

#[test]
fn a_switch_decides_when_the_driver_does_not() {
    assert!(!takes_left(Switch::Straight, 0.0));
    assert!(takes_left(Switch::Left, 0.0));
    assert!(!takes_left(Switch::Right, 0.0));
    // Le conducteur qui tient un côté l'emporte.
    assert!(!takes_left(Switch::Left, 1.0));
    assert!(takes_left(Switch::Right, -1.0));
}

#[test]
fn a_coupled_car_follows_the_branch_both_ways() {
    let layout = fork();
    let mut head = car(&layout, 1, cell(11, 5, 0), cell(15, 5, 0));
    let mut tail = car(&layout, 2, cell(2, 5, 0), cell(6, 5, 0));
    let sections = layout.sections();
    assert!(coupling_gap(&head, false, &tail, &sections).is_some_and(|g| (g - 5.0).abs() < 1e-3));
    let (front, reach) = couple_cars(&mut head, false, &mut tail, &sections).expect("à portée");
    assert!(front && (reach - 5.0).abs() < 1e-3);
    drop(sections);
    let mut train = [(&mut head, false), (&mut tail, false)];
    let hitch = (false, true, reach);
    // La tête prend à gauche ; la queue suit sans qu'on lui demande rien.
    assert!(run(&layout, &mut train, hitch, 6.0, -1.0, 20.0), "au bout");
    assert!(bogie(train[0].0, true).z < -20.0);
    assert!(
        bogie(train[1].0, false).z < -5.0,
        "{}",
        bogie(train[1].0, false)
    );
    // Marche arrière : la queue mène jusqu'au départ de la voie.
    assert!(run(&layout, &mut train, hitch, -6.0, 0.0, 20.0), "au bout");
    assert!((bogie(train[1].0, false).x - 0.5).abs() < 0.02);
    assert!(bogie(train[0].0, true).z.abs() < 1.0);
    // Repartie sans rien demander, elle file tout droit, toutes les deux.
    assert!(run(&layout, &mut train, hitch, 6.0, 0.0, 20.0), "au bout");
    assert!((bogie(train[0].0, true).x - 40.5).abs() < 0.02);
    assert!((bogie(train[1].0, false).z - 0.5).abs() < 1e-3);
}

#[test]
fn a_car_coupled_back_to_back_is_pulled_backwards() {
    let layout = fork();
    let mut head = car(&layout, 1, cell(11, 5, 0), cell(15, 5, 0));
    // Son avant regarde vers l'ouest : c'est son arrière qui s'attelle.
    let mut tail = car(&layout, 2, cell(6, 5, 0), cell(2, 5, 0));
    let sections = layout.sections();
    let (front, reach) = couple_cars(&mut head, false, &mut tail, &sections).expect("à portée");
    assert!(!front);
    drop(sections);
    let mut train = [(&mut head, false), (&mut tail, true)];
    let hitch = (false, false, reach);
    assert!(!run(&layout, &mut train, hitch, 5.0, -1.0, 4.0));
    let speed = train[1].0.rail.as_deref().map(|c| c.speed);
    assert_eq!(speed, Some(-5.0));
    assert!(bogie(train[1].0, true).x < bogie(train[1].0, false).x + 5.0);
    assert!(run(&layout, &mut train, hitch, 5.0, -1.0, 20.0), "au bout");
    assert!(bogie(train[1].0, true).z < -3.0);
    assert!(run(&layout, &mut train, hitch, -5.0, 0.0, 20.0), "au bout");
    assert!((bogie(train[1].0, true).x - 0.5).abs() < 0.02);
}

#[test]
fn the_nose_of_a_train_can_push() {
    // Attelée par l'avant d'une voiture à l'avant de l'autre, en partant de la queue.
    let layout = fork();
    let mut west = car(&layout, 1, cell(2, 5, 0), cell(6, 5, 0));
    let mut east = car(&layout, 2, cell(11, 5, 0), cell(15, 5, 0));
    let sections = layout.sections();
    let (front, reach) = couple_cars(&mut west, true, &mut east, &sections).expect("à portée");
    assert!(!front);
    drop(sections);
    let mut train = [(&mut east, false), (&mut west, false)];
    let hitch = (false, true, reach);
    assert!(run(&layout, &mut train, hitch, 6.0, -1.0, 20.0), "au bout");
    assert!(bogie(train[0].0, true).z < -20.0);
    assert!(bogie(train[1].0, false).z < -5.0);
}

#[test]
fn cars_too_far_apart_do_not_couple() {
    let layout = fork();
    let a = car(&layout, 1, cell(30, 5, 0), cell(34, 5, 0));
    let b = car(&layout, 2, cell(2, 5, 0), cell(6, 5, 0));
    let sections = layout.sections();
    assert_eq!(coupling_gap(&a, false, &b, &sections), None);
    assert_eq!(coupling_gap(&b, true, &a, &sections), None);
}

#[test]
fn a_computed_path_leads_through_the_right_switch() {
    let layout = fork();
    let sections = layout.sections();
    for goal in [cell(34, 5, -22), cell(36, 5, 0)] {
        let mut car = TrainCar::between(cell(10, 5, 0), cell(14, 5, 0), &sections).expect("relié");
        // Le bogie de tête a déjà dépassé l'aiguillage dans sa route : il faut l'oublier.
        car.steer(3.0, &sections, Steering::Turn(0.0), [0.0, 12.0]);
        car.cut_ahead(true);
        let (run, done) = car.head(true).expect("sur la voie");
        let mut route = find_route(run, done, &[goal], &sections, &|_| false).expect("un chemin");
        let mut left = route.length;
        for _ in 0..2000 {
            let (run, done) = car.head(true).expect("sur la voie");
            left = route.follow(&run, done).expect("sur le chemin");
            if left < 0.01 {
                break;
            }
            car.steer(
                left.min(0.1),
                &sections,
                Steering::Path(route.ahead()),
                [0.0; 2],
            );
        }
        assert!(left < 0.01, "{left}");
        let front = car.point(car.front).0;
        let middle = goal.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
        assert!(front.distance(middle) < 0.05, "{front} au lieu de {middle}");
    }
}

#[test]
fn there_is_no_path_behind_the_head_without_a_loop() {
    let layout = fork();
    let sections = layout.sections();
    let car = TrainCar::between(cell(10, 5, 0), cell(14, 5, 0), &sections).expect("relié");
    let (run, done) = car.head(true).expect("sur la voie");
    assert_eq!(
        find_route(run, done, &[cell(3, 5, 0)], &sections, &|_| false),
        None
    );
    // Vue de l'arrière, la même gare est devant.
    let (run, done) = car.head(false).expect("sur la voie");
    let route = find_route(run, done, &[cell(3, 5, 0)], &sections, &|_| false).expect("un chemin");
    assert!((route.length - 7.0).abs() < 1e-3, "{}", route.length);
}

#[test]
fn signals_cut_the_line_into_cantons() {
    let layout = fork();
    let sections = layout.sections();
    let all: FxHashMap<IVec3, Section> = (0..41)
        .map(|x| cell(x, 5, 0))
        .chain((-15..=0).map(|z| cell(34, 5, z - 14 + 15)))
        .chain((-29..=-14).map(|z| cell(34, 5, z)))
        .filter_map(|at| Some((at, sections(at)?)))
        .collect();
    let whole = Cantons::build(&all, &FxHashSet::default());
    let straight = |x| Run::segment(cell(x, 5, 0), 2, EAST);
    assert_eq!(whole.of(&straight(1)), whole.of(&straight(39)));
    // Deux signaux : avant l'aiguillage et après lui sur la ligne droite.
    let boundaries = [cell(8, 5, 0), cell(30, 5, 0)].into_iter().collect();
    let cut = Cantons::build(&all, &boundaries);
    let (west, middle, east) = (
        cut.of(&straight(1)),
        cut.of(&straight(15)),
        cut.of(&straight(35)),
    );
    assert!(west.is_some() && middle.is_some() && east.is_some());
    assert!(west != middle && middle != east && west != east);
    assert_eq!(cut.of(&straight(8)), None);
    // La branche de l'aiguillage est du canton du milieu.
    let branch = Run::segment(cell(34, 5, -20), 0, Heading::new(0));
    assert_eq!(cut.of(&branch), middle);
    let around: FxHashSet<_> = cut.around(cell(8, 5, 0)).collect();
    assert_eq!(
        around,
        [west.unwrap(), middle.unwrap()].into_iter().collect()
    );
}
