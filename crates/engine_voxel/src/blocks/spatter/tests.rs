use super::*;

/// Un sol de pierre avec un bassin de lave au milieu.
fn pool() -> World {
    let mut world = World::new();
    let stone = world.registry().id("core:stone").unwrap();
    let lava = world.registry().id("core:lava").unwrap();
    for x in -12..=12 {
        for z in -12..=12 {
            world.set_block(IVec3::new(x, 0, z), stone);
            let basin = x.abs() <= 5 && z.abs() <= 5;
            world.set_block(IVec3::new(x, 1, z), if basin { lava } else { stone });
        }
    }
    world
}

#[test]
fn a_lake_spits_blobs_that_rise_several_blocks_and_all_come_down() {
    let world = pool();
    let mut sim = SpatterSim::new(3);
    let player = [Vec3::new(10.5, 2.0, 0.5)];
    let (mut thrown, mut highest) = (0, 0.0_f32);
    for _ in 0..1200 {
        for event in sim.step(&world, BLOB_STEP, &player) {
            thrown += usize::from(matches!(event, SpatterEvent::Thrown(_)));
        }
        highest = sim
            .blobs
            .iter()
            .map(|b| b.position.y)
            .fold(highest, f32::max);
    }
    assert!(thrown >= 12, "{thrown} paquets en vingt secondes");
    assert!(highest > 5.0, "sommet {highest}");
    sim.wait = 100.0;
    for _ in 0..400 {
        sim.step(&world, BLOB_STEP, &player);
    }
    assert!(sim.is_empty());
}

#[test]
fn the_same_start_gives_the_same_fall() {
    let world = pool();
    let mut a = Blob::new(Vec3::new(0.5, 2.0, 0.5), Vec3::new(2.5, 9.0, 1.0), 0.1);
    let mut b = a;
    loop {
        let flight = a.step(&world);
        assert_eq!(flight, b.step(&world));
        if flight != BlobFlight::Flying {
            break;
        }
    }
    assert_eq!(a, b);
}

#[test]
fn a_blob_lands_on_a_plank_or_a_tuft_and_strikes_who_stands_under_it() {
    let mut world = pool();
    let tuft = world.registry().id("core:tall_grass").unwrap();
    world.set_block(IVec3::new(9, 2, 0), tuft);
    let drop_on = |world: &World, x: f32| {
        let mut blob = Blob::new(Vec3::new(x, 6.0, 0.5), Vec3::ZERO, 0.1);
        loop {
            let flight = blob.step(world);
            if flight != BlobFlight::Flying {
                return flight;
            }
        }
    };
    let BlobFlight::Landed { block, free, .. } = drop_on(&world, 8.5) else {
        panic!("le paquet doit toucher la pierre");
    };
    assert_eq!((block, free), (IVec3::new(8, 1, 0), IVec3::new(8, 2, 0)));
    let BlobFlight::Landed { block, free, .. } = drop_on(&world, 9.5) else {
        panic!("le paquet doit toucher l'herbe");
    };
    assert_eq!((block, free), (IVec3::new(9, 2, 0), IVec3::new(9, 2, 0)));
    assert_eq!(drop_on(&world, 0.5), BlobFlight::Gone, "dans la lave");

    let mut sim = SpatterSim::new(1);
    sim.wait = 100.0;
    sim.blobs
        .push(Blob::new(Vec3::new(8.5, 6.0, 0.5), Vec3::ZERO, 0.1));
    let feet = [Vec3::new(8.5, 2.0, 0.5)];
    let mut struck = false;
    for _ in 0..120 {
        struck |= sim
            .step(&world, BLOB_STEP, &feet)
            .contains(&SpatterEvent::Struck { player: 0 });
    }
    assert!(struck && sim.is_empty());
}
