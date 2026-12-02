//! Essais des voitures sur la voie : rouler sans jamais écarter les bogies, tourner, monter,
//! s'arrêter au bout et se garer.

use std::collections::HashMap;
use std::sync::Arc;

use glam::{IVec3, Vec3};

use super::*;
use crate::motion::subgrid::{load_grids, save_grids};
use crate::motion::track::route::Section;
use crate::motion::track::{Gauge, Switch, TrackLink};

pub(super) const EAST: Heading = Heading::ALONG_X;

/// Une voie posée à la main : des tronçons et des liaisons, sans monde.
#[derive(Default)]
pub(super) struct Layout(pub(super) HashMap<IVec3, Section>);

impl Layout {
    pub(super) fn row(&mut self, from: IVec3, toward: Heading, count: i32) {
        for i in 0..count {
            self.section(from + toward.step() * i, toward.axis());
        }
    }

    pub(super) fn section(&mut self, cell: IVec3, axis: u8) {
        self.0.entry(cell).or_insert(Section {
            axis,
            links: Vec::new(),
            gauge: Gauge::Standard,
            switch: Switch::Straight,
        });
    }

    /// Pose l'aiguilleur du tronçon `cell`.
    pub(super) fn switch(&mut self, cell: IVec3, switch: Switch) {
        self.0.get_mut(&cell).expect("un tronçon").switch = switch;
    }

    pub(super) fn link(&mut self, from: IVec3, leave: Heading, to: IVec3, arrive: Heading) {
        let offset = (to - from).to_array().map(|v| v as i16);
        let link = TrackLink {
            offset,
            leave,
            arrive,
        };
        assert!(link.path(from).is_some(), "liaison faisable");
        for (cell, link) in [(from, link), (to, link.mirrored())] {
            self.0.get_mut(&cell).expect("un tronçon").links.push(link);
        }
    }

    pub(super) fn sections(&self) -> impl Fn(IVec3) -> Option<Section> + '_ {
        |cell| self.0.get(&cell).cloned()
    }
}

pub(super) fn cell(x: i32, y: i32, z: i32) -> IVec3 {
    IVec3::new(x, y, z)
}

#[test]
fn a_car_rolls_a_straight_and_stops_on_the_last_section() {
    let mut layout = Layout::default();
    layout.row(cell(0, 5, 0), EAST, 31);
    let sections = layout.sections();
    let mut car = TrainCar::between(cell(2, 5, 0), cell(8, 5, 0), &sections).expect("relié");
    let start = car.place(Vec3::X);
    assert!(start.position.distance(Vec3::new(5.5, 6.0, 0.5)) < 1e-3);
    assert!(start.yaw.abs() < 1e-3 && start.pitch.abs() < 1e-3);

    assert_eq!(car.travel(10.0, &sections), 10.0);
    assert!(
        car.place(Vec3::X)
            .position
            .distance(Vec3::new(15.5, 6.0, 0.5))
            < 1e-3
    );

    // Au bout : le bogie de tête au milieu du dernier tronçon, puis plus rien.
    assert!((car.travel(100.0, &sections) - 12.0).abs() < 1e-3);
    assert!((car.point(car.front).0.x - 30.5).abs() < 1e-3);
    assert_eq!(car.travel(1.0, &sections), 0.0);
    // Et de même en reculant jusqu'à l'autre bout.
    assert!((car.travel(-100.0, &sections) + 24.0).abs() < 1e-3);
    assert!((car.point(car.rear).0.x - 0.5).abs() < 1e-3);
    assert!((car.point(car.front).0.x - 6.5).abs() < 1e-3);
}

/// Une voie vers l'est, un quart de tour vers le nord, puis une ligne vers le nord.
fn corner() -> Layout {
    let mut layout = Layout::default();
    layout.row(cell(0, 5, 0), EAST, 9);
    layout.row(cell(22, 5, -14), Heading::new(0), 12);
    layout.link(cell(8, 5, 0), EAST, cell(22, 5, -14), Heading::new(4));
    layout
}

#[test]
fn the_bogies_keep_their_distance_through_a_curve() {
    let layout = corner();
    let sections = layout.sections();
    let mut car = TrainCar::between(cell(1, 5, 0), cell(7, 5, 0), &sections).expect("relié");
    let span = car.span;
    let mut previous = car.place(Vec3::X);
    let mut swivelled = 0.0_f32;
    for _ in 0..600 {
        if car.travel(0.1, &sections) == 0.0 {
            break;
        }
        let apart = car.point(car.front).0.distance(car.point(car.rear).0);
        assert!((apart - span).abs() < 1e-2, "{apart} au lieu de {span}");
        let here = car.place(Vec3::X);
        assert!(here.position.distance(previous.position) < 0.2, "saut");
        assert!((here.yaw - previous.yaw).abs() < 0.05, "à-coup");
        swivelled = swivelled.max(here.swivel[0].abs());
        previous = here;
    }
    // Arrivée vers le nord, au bout de la ligne.
    assert!((previous.yaw + std::f32::consts::FRAC_PI_2).abs() < 1e-2);
    assert!((car.point(car.front).0.z + 24.5).abs() < 1e-2);
    assert!(swivelled > 0.05, "les bogies pivotent dans la courbe");
    // Le retour repasse par la même courbe jusqu'au départ.
    while car.travel(-0.25, &sections) != 0.0 {}
    assert!((car.point(car.rear).0.x - 0.5).abs() < 1e-2);
    assert!(car.runs.len() < 12, "la route reste courte");
}

#[test]
fn a_car_leans_on_a_slope_and_levels_out_again() {
    let mut layout = Layout::default();
    layout.row(cell(0, 5, 0), EAST, 9);
    layout.row(cell(29, 8, 0), EAST, 10);
    layout.link(cell(8, 5, 0), EAST, cell(29, 8, 0), EAST.back());
    let sections = layout.sections();
    let mut car = TrainCar::between(cell(1, 5, 0), cell(5, 5, 0), &sections).expect("relié");
    let mut steepest = 0.0_f32;
    while car.travel(0.2, &sections) != 0.0 {
        let place = car.place(Vec3::X);
        assert!(place.pitch > -1e-3, "l'avant ne plonge jamais en montant");
        steepest = steepest.max(place.pitch);
    }
    let end = car.place(Vec3::X);
    assert!(steepest > 0.1, "{steepest}");
    assert!(end.pitch.abs() < 1e-2);
    assert!((end.position.y - 9.0).abs() < 1e-2);
}

#[test]
fn at_a_switch_the_straighter_way_wins() {
    // Une ligne droite, et une courbe qui s'en détache.
    let mut layout = Layout::default();
    layout.row(cell(0, 5, 0), EAST, 30);
    layout.section(cell(20, 5, -10), 0);
    layout.link(cell(8, 5, 0), EAST, cell(20, 5, -10), Heading::new(4));
    let sections = layout.sections();
    let mut car = TrainCar::between(cell(1, 5, 0), cell(5, 5, 0), &sections).expect("relié");
    car.travel(18.0, &sections);
    assert!((car.point(car.front).0.z - 0.5).abs() < 1e-3);
    // Sans la suite droite, la courbe est prise.
    drop(sections);
    for x in 9..30 {
        layout.0.remove(&cell(x, 5, 0));
    }
    let sections = layout.sections();
    let mut car = TrainCar::between(cell(1, 5, 0), cell(5, 5, 0), &sections).expect("relié");
    car.travel(18.0, &sections);
    assert!(car.point(car.front).0.z < -1.0);
}

#[test]
fn a_car_docks_on_sections_only() {
    let layout = corner();
    let sections = layout.sections();
    let mut car = TrainCar::between(cell(1, 5, 0), cell(5, 5, 0), &sections).expect("relié");
    car.travel(2.4, &sections);
    assert_eq!(car.dock(&sections), Some([cell(7, 5, 0), cell(3, 5, 0)]));
    assert!((car.point(car.front).0.x - 7.5).abs() < 1e-3);
    // Au milieu de la courbe, rien sous les bogies : la voiture ne bouge pas.
    car.travel(10.0, &sections);
    let before = car.clone();
    assert_eq!(car.dock(&sections), None);
    assert_eq!(car, before);
}

#[test]
fn a_leaning_car_keeps_its_transforms_and_survives_a_save() {
    let registry = Arc::new(BlockRegistry::empty());
    let mut grids = SubGrids::new(registry.clone());
    let id = grids.create();
    {
        let mut grid = grids.get(id).expect("créée").borrow_mut();
        grid.pivot = Vec3::new(2.5, 0.0, 0.5);
        grid.position = Vec3::new(10.0, 20.0, 30.0);
        grid.nose = Vec3::X;
        grid.yaw = 1.1;
        grid.pitch = 0.2;
        let ahead = grid.to_world(grid.pivot + Vec3::X * 4.0);
        assert!((ahead.y - 20.0 - 4.0 * 0.2_f32.sin()).abs() < 1e-3, "monte");
        let point = Vec3::new(4.0, 2.0, -1.0);
        assert!(grid.to_local(grid.to_world(point)).distance(point) < 1e-4);
        let mut layout = Layout::default();
        layout.row(cell(0, 5, 0), EAST, 9);
        let mut car =
            TrainCar::between(cell(1, 5, 0), cell(5, 5, 0), &layout.sections()).expect("relié");
        car.speed = 3.0;
        grid.rail = Some(Box::new(car));
    }
    let dir = std::env::temp_dir().join(format!("voiture-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dossier d'essai");
    save_grids(&dir, &grids).expect("sauvegarde");
    let loaded = load_grids(&dir, &registry).expect("lecture");
    let (before, after) = (
        grids.get(id).expect("créée").borrow(),
        loaded.get(id).expect("relue").borrow(),
    );
    assert_eq!(after.rail, before.rail);
    assert_eq!((after.nose, after.pitch), (before.nose, before.pitch));
    std::fs::remove_file(dir.join("grids.bin")).expect("ménage");
    std::fs::remove_dir(&dir).expect("ménage");
}
