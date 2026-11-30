//! Essais des trains : choisir sa voie, rouler attelés dans les deux sens, par le même chemin.

use std::sync::Arc;

use glam::{IVec3, Vec3};

use super::super::tests::{EAST, Layout, cell};
use super::*;
use crate::grid::GridId;
use crate::motion::track::Heading;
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
            speed,
            turn,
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
            car.steer(0.1, &sections, turn, [0.0; 2]);
        }
        let front = car.point(car.front).0;
        assert_eq!(front.z < -1.0, left, "{turn} : {front}");
    }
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
