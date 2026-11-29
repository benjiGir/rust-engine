use std::collections::HashMap;

use super::*;
use crate::motion::rails::RailKind;

type Track = HashMap<IVec3, Rail>;

/// Pose les rails un par un, comme en jeu : chaque pose recalcule le nouveau rail et ses voisins.
fn lay(cells: &[IVec3]) -> Track {
    let mut track = Track::new();
    for &p in cells {
        track.insert(
            p,
            Rail {
                kind: RailKind::Normal,
                shape: RailShape::NorthSouth,
                powered: false,
            },
        );
        let mut todo = vec![p];
        for side in SIDES {
            for k in -1..=1 {
                let q = p + side + IVec3::Y * k;
                if track.contains_key(&q) {
                    todo.push(q);
                }
            }
        }
        for q in todo {
            let snapshot = track.clone();
            let lookup = |x: IVec3| snapshot.get(&x).copied();
            let rail = track[&q];
            let shape = choose_shape(rail.kind, links(q, &lookup), false, rail.shape);
            track.get_mut(&q).unwrap().shape = shape;
        }
    }
    track
}

fn at(x: i32, z: i32) -> IVec3 {
    IVec3::new(x, 0, z)
}

fn row(x: std::ops::RangeInclusive<i32>, z: i32) -> Vec<IVec3> {
    x.map(|x| at(x, z)).collect()
}

/// Cherche depuis `from`, en partant vers l'est ou l'ouest.
fn path(track: &Track, from: IVec3, east: bool, to: IVec3) -> Option<Vec<PathRail>> {
    let rails = |p: IVec3| track.get(&p).copied();
    let shape = track[&from].shape;
    let side = if east { IVec3::X } else { IVec3::NEG_X };
    let exit = shape
        .ends()
        .iter()
        .position(|e| SIDES[e.side] == side)
        .unwrap();
    find_rail_path(from, shape, exit, &rails, &|p| p == to)
}

#[test]
fn a_path_runs_along_a_line_and_not_behind() {
    let track = lay(&row(0..=9, 0));
    let found = path(&track, at(2, 0), true, at(7, 0)).unwrap();
    assert_eq!(found.len(), 5);
    assert!(found.iter().all(|r| r.switch.is_none()));
    assert_eq!(found.last().unwrap().pos, at(7, 0));
    assert_eq!(path(&track, at(2, 0), false, at(7, 0)), None);
}

#[test]
fn a_junction_is_set_straight_or_to_its_branch() {
    // Une voie est-ouest avec une branche vers le sud depuis x = 5.
    let mut cells = row(0..=9, 0);
    cells.extend((1..=4).map(|z| at(5, z)));
    let track = lay(&cells);
    let straight = path(&track, at(1, 0), true, at(9, 0)).unwrap();
    let junction = straight.iter().find(|r| r.pos == at(5, 0)).unwrap();
    assert_eq!(junction.switch, Some(false));
    // La branche rejoint l'un des deux côtés de la voie : le virage.
    let from_branch: Vec<_> = [true, false]
        .into_iter()
        .filter_map(|east| {
            let target = if east { at(9, 0) } else { at(0, 0) };
            let rails = |p: IVec3| track.get(&p).copied();
            find_rail_path(at(5, 3), track[&at(5, 3)].shape, 0, &rails, &|p| {
                p == target
            })
            .or_else(|| {
                find_rail_path(at(5, 3), track[&at(5, 3)].shape, 1, &rails, &|p| {
                    p == target
                })
            })
        })
        .collect();
    assert_eq!(
        from_branch.len(),
        1,
        "un seul des deux côtés prend le virage"
    );
    assert!(
        from_branch[0]
            .iter()
            .any(|r| r.pos == at(5, 0) && r.switch == Some(true))
    );
}

#[test]
fn a_loop_brings_a_train_back_round() {
    // Un rectangle : de x = 0 à 8, de z = 0 à 4.
    let mut cells = row(0..=8, 0);
    cells.extend((1..=4).map(|z| at(8, z)));
    cells.extend((0..=7).rev().map(|x| at(x, 4)));
    cells.extend((1..=3).rev().map(|z| at(0, z)));
    let track = lay(&cells);
    let found = path(&track, at(5, 0), true, at(3, 0)).unwrap();
    assert_eq!(found.len(), cells.len() - 2);
}

#[test]
fn semaphores_cut_the_line_into_cantons() {
    let track = lay(&row(0..=11, 0));
    let rails = |p: IVec3| track.get(&p).copied();
    let blocked = [at(3, 0), at(8, 0)];
    let map = cantons(track.keys().copied(), &rails, &|p| blocked.contains(&p));
    assert_eq!(map.len(), 10);
    assert_eq!(map[&at(0, 0)], map[&at(2, 0)]);
    assert_eq!(map[&at(4, 0)], map[&at(7, 0)]);
    assert_ne!(map[&at(2, 0)], map[&at(4, 0)]);
    assert_ne!(map[&at(7, 0)], map[&at(9, 0)]);
    assert!(!map.contains_key(&at(3, 0)));
}
