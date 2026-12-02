use glam::{IVec3, Vec2, Vec3};

use super::geometry::{
    HALF_GAUGE, NARROW_HALF_GAUGE, TrackBox, TrackPath, Unfit, WIDE_HALF_GAUGE, boxes, solve,
};
use super::*;

const NORTH: Vec2 = Vec2::new(0.0, -1.0);
const EAST: Vec2 = Vec2::new(1.0, 0.0);

fn at(x: f32, z: f32) -> Vec3 {
    Vec3::new(x, 10.0, z)
}

/// Le tracé part et arrive où on le demande, dans le bon sens, sans saut ni cassure.
fn check(path: &TrackPath, from: Vec3, out: Vec2, to: Vec3, into: Vec2) {
    let length = path.length();
    let (start, first) = path.point(0.0);
    let (end, last) = path.point(length);
    assert!(
        start.distance(from) < 0.01,
        "départ {start} au lieu de {from}"
    );
    assert!(end.distance(to) < 0.01, "arrivée {end} au lieu de {to}");
    assert!(Vec2::new(first.x, first.z).normalize().dot(out) > 0.999);
    assert!(Vec2::new(last.x, last.z).normalize().dot(into) > 0.999);
    let steps = (length * 10.0) as u32;
    let mut previous = path.point(0.0);
    for step in 1..=steps {
        let here = path.point(length * step as f32 / steps as f32);
        assert!(here.0.distance(previous.0) < 0.2, "saut à {}", here.0);
        assert!(here.1.dot(previous.1) > 0.99, "cassure à {}", here.0);
        previous = here;
    }
}

#[test]
fn headings_step_around_the_compass() {
    assert_eq!(
        Heading::nearest(Vec3::new(0.0, -1.0, -0.1)),
        Heading::new(0)
    );
    assert_eq!(Heading::nearest(Vec3::new(1.0, 0.0, -0.9)), Heading::new(1));
    assert_eq!(Heading::nearest(Vec3::X), Heading::new(2));
    assert_eq!(Heading::nearest(Vec3::NEG_Y), Heading::new(0));
    for heading in Heading::all() {
        assert_eq!(heading.back().unit(), -heading.unit());
        assert_eq!(heading.axis(), heading.back().axis());
    }
    // Un bout diagonal tombe sur le coin de la case : deux voisins diagonaux se touchent.
    let diagonal = Heading::new(3);
    assert_eq!(
        track_end(IVec3::ZERO, diagonal),
        track_end(diagonal.step(), diagonal.back())
    );
}

#[test]
fn a_straight_a_corner_and_an_s_bend_are_exact() {
    let straight = solve(at(0.0, 0.0), EAST, at(20.0, 0.0), EAST).unwrap();
    check(&straight, at(0.0, 0.0), EAST, at(20.0, 0.0), EAST);
    assert_eq!(straight.radius(), None);
    assert!((straight.length() - 20.0).abs() < 1e-3);

    // Un quart de tour : de l'est vers le nord, 12 en avant et 15 de côté.
    let corner = solve(at(0.0, 0.0), EAST, at(12.0, -15.0), NORTH).unwrap();
    check(&corner, at(0.0, 0.0), EAST, at(12.0, -15.0), NORTH);
    assert!(
        (corner.radius().unwrap() - 12.0).abs() < 1e-3,
        "le plus grand rayon possible"
    );

    // Vers la gauche comme vers la droite.
    let south = Vec2::new(0.0, 1.0);
    let right = solve(at(0.0, 0.0), EAST, at(10.0, 10.0), south).unwrap();
    check(&right, at(0.0, 0.0), EAST, at(10.0, 10.0), south);

    // Un huitième de tour.
    let diagonal = Vec2::new(1.0, -1.0).normalize();
    let slight = solve(at(0.0, 0.0), EAST, at(20.0, -8.0), diagonal).unwrap();
    check(&slight, at(0.0, 0.0), EAST, at(20.0, -8.0), diagonal);

    for aside in [-6.0, 6.0] {
        let bend = solve(at(0.0, 0.0), EAST, at(24.0, aside), EAST).unwrap();
        check(&bend, at(0.0, 0.0), EAST, at(24.0, aside), EAST);
        assert!((bend.radius().unwrap() - 25.5).abs() < 1e-3);
    }
}

#[test]
fn what_a_train_could_not_follow_is_refused() {
    let refused = |to: Vec3, into: Vec2| solve(at(0.0, 0.0), EAST, to, into).unwrap_err();
    assert_eq!(refused(at(-10.0, 0.0), EAST), Unfit::Behind);
    assert_eq!(refused(at(0.0, -20.0), -EAST), Unfit::TooSharp);
    assert_eq!(refused(at(4.0, -4.0), NORTH), Unfit::TooTight);
    assert_eq!(refused(at(6.0, 3.0), EAST), Unfit::TooTight);
    assert_eq!(refused(at(100.0, 0.0), EAST), Unfit::TooLong);
    assert_eq!(refused(at(0.2, 0.0), EAST), Unfit::TooShort);
    assert_eq!(refused(Vec3::new(10.0, 13.0, 0.0), EAST), Unfit::TooSteep);
    // La même hauteur sur plus long passe, en commençant et finissant à plat.
    let ramp = solve(at(0.0, 0.0), EAST, Vec3::new(24.0, 13.0, 0.0), EAST).unwrap();
    assert!(ramp.point(0.0).1.y.abs() < 1e-3);
    assert!(ramp.point(ramp.length()).1.y.abs() < 1e-3);
    assert!(ramp.point(12.0).1.y > 0.15);
    assert!((ramp.point(12.0).0.y - 11.5).abs() < 1e-3);
}

#[test]
fn both_ends_of_a_link_draw_the_same_track() {
    let cell = IVec3::new(3, 70, -8);
    let link = TrackLink {
        offset: [14, 1, -15],
        leave: Heading::new(2),
        arrive: Heading::new(4),
    };
    let there = cell + link.other();
    let forward = link.path(cell).unwrap();
    let back = link.mirrored().path(there).unwrap();
    assert!((forward.length() - back.length()).abs() < 1e-3);
    assert_eq!(link.cost(cell), link.mirrored().cost(there));
    let length = forward.length();
    for step in 0..=20 {
        let s = length * step as f32 / 20.0;
        let (a, b) = (forward.point(s).0, back.point(length - s).0);
        assert!(a.distance(b) < 0.01, "{a} et {b}");
    }
    let entity = track_entity(&[link, link.mirrored()]);
    assert_eq!(track_links(Some(&entity)), vec![link, link.mirrored()]);
    assert!(track_links(Some(&track_entity(&[]))).is_empty());
}

#[test]
fn a_monorail_has_a_single_rail_in_the_middle() {
    let path = solve(at(0.0, 0.0), EAST, at(10.0, -10.0), NORTH).unwrap();
    let mut mono = Vec::new();
    boxes(&path, Gauge::Mono, &mut mono);
    let mut standard = Vec::new();
    boxes(&path, Gauge::Standard, &mut standard);
    let rails = |all: &[TrackBox]| all.iter().filter(|b| b.rail).count();
    assert_eq!(2 * rails(&mono), rails(&standard));
    for rail in mono.iter().filter(|b| b.rail) {
        let from_center = Vec2::new(rail.center.x, rail.center.z).distance(Vec2::new(0.0, -10.0));
        assert!((from_center - 10.0).abs() < 0.06, "{from_center}");
    }
}

#[test]
fn rails_keep_their_gauge_in_a_curve() {
    let path = solve(at(0.0, 0.0), EAST, at(10.0, -10.0), NORTH).unwrap();
    for (kind, gauge) in [
        (Gauge::Standard, HALF_GAUGE),
        (Gauge::Narrow, NARROW_HALF_GAUGE),
        (Gauge::Wide, WIDE_HALF_GAUGE),
    ] {
        let mut out = Vec::new();
        boxes(&path, kind, &mut out);
        let rails: Vec<_> = out.iter().filter(|b| b.rail).collect();
        assert!(rails.len() >= 30 && out.len() > rails.len() + 20);
        let center = Vec2::new(0.0, -10.0);
        for rail in rails {
            let from_center = Vec2::new(rail.center.x, rail.center.z).distance(center);
            let off = (from_center - 10.0).abs();
            assert!((off - gauge).abs() < 0.06, "{off}");
        }
    }
}
