use super::*;
use crate::World;

const PARTS: &str = r#"[
    (id: "test:belt", name: "Courroie", color: (1,1,1), states: [Facing4],
        boxes: [(from: (1,11,0), to: (15,13,16))],
        kinetic: (links: [ShaftOn([PosX, NegX, PosZ, NegZ])], impact: 0.25),
        behavior: "core:belt", belt: (band: true)),
    (id: "test:up", name: "Montée", color: (1,1,1), states: [Facing4],
        boxes: [(from: (1,0,0), to: (15,13,16))],
        kinetic: (links: [ShaftOn([PosX, NegX])], impact: 0.25),
        behavior: "core:belt", belt: (slope: Up, band: true)),
    (id: "test:shaft", name: "Arbre", color: (1,1,1), states: [Axis],
        boxes: [(from: (6,0,6), to: (10,16,10))],
        kinetic: (links: [ShaftEnds])),
    (id: "test:funnel", name: "Trémie", color: (1,1,1), states: [Facing4],
        boxes: [(from: (0,8,0), to: (16,16,16))], behavior: "core:funnel",
        mover: (batch: 1)),
]"#;

fn world(blocks: &[(IVec3, &str)]) -> World {
    let mut registry = (*BlockRegistry::builtin()).clone();
    registry.add_source("test", PARTS, "test").unwrap();
    let mut world = World::new();
    world.set_registry(std::sync::Arc::new(registry));
    for &(at, key) in blocks {
        let id = world.registry().id(key).expect(key);
        world.set_block(at, id);
    }
    world
}

fn variant(world: &World, at: IVec3) -> u8 {
    let registry = world.registry();
    let def = registry.def(world.block(at));
    band_variant(registry, def, at, |pos| world.block(pos))
}

fn shape(world: &World, key: &str, variant: u8) -> SpinShape {
    let registry = world.registry();
    band_shape(registry.def(registry.id(key).expect(key)), variant)
}

/// Une montée entre deux tronçons à plat, vers l'est.
#[test]
fn only_the_two_ends_of_a_run_get_a_pulley() {
    let at = |x, y| IVec3::new(x, y, 4);
    let run = world(&[
        (at(2, 4), "test:belt[facing=east]"),
        (at(3, 4), "test:belt[facing=east]"),
        (at(4, 5), "test:up[facing=east]"),
        (at(5, 5), "test:belt[facing=east]"),
    ]);
    assert_eq!(variant(&run, at(2, 4)), REAR_END);
    assert_eq!(variant(&run, at(3, 4)), 0);
    assert_eq!(variant(&run, at(4, 5)), 0);
    assert_eq!(variant(&run, at(5, 5)), FRONT_END);
    let alone = world(&[(at(2, 4), "test:belt")]);
    assert_eq!(variant(&alone, at(2, 4)), REAR_END | FRONT_END);
}

#[test]
fn a_side_feed_a_funnel_and_a_facing_belt_decide_where_the_band_ends() {
    let origin = IVec3::new(8, 4, 8);
    let main = "test:belt[facing=east]";
    // Une courroie qui arrive par le côté va jusqu'au bord ; celle qui la reçoit ne change pas.
    let side = origin + IVec3::Z;
    let junction = world(&[(origin, main), (side, "test:belt[facing=north]")]);
    assert_eq!(variant(&junction, side), REAR_END);
    assert_eq!(variant(&junction, origin) & (REAR_END | FRONT_END), 3);
    // Deux courroies face à face ne se prolongent pas.
    let facing = world(&[
        (origin, main),
        (origin + IVec3::X, "test:belt[facing=west]"),
    ]);
    assert_eq!(variant(&facing, origin) & FRONT_END, FRONT_END);
    // Une trémie au bout : la bande la rejoint.
    let funnels = world(&[
        (origin, main),
        (origin + IVec3::X, "test:funnel[facing=west]"),
        (origin - IVec3::X, "test:funnel[facing=east]"),
    ]);
    assert_eq!(variant(&funnels, origin), 0);
}

#[test]
fn a_flat_segment_shows_the_shafts_that_reach_its_sides() {
    let at = IVec3::new(8, 4, 8);
    // La courroie va vers l'est : son côté +X (modèle) est au sud.
    let east = "test:belt[facing=east]";
    for (side, bit) in [(IVec3::Z, SHAFT_POS), (IVec3::NEG_Z, SHAFT_NEG)] {
        let driven = world(&[(at, east), (at + side, "test:shaft[axis=z]")]);
        assert_eq!(variant(&driven, at), REAR_END | FRONT_END | bit);
        // Un arbre qui passe à côté sans la toucher ne compte pas.
        let passing = world(&[(at, east), (at + side, "test:shaft[axis=x]")]);
        assert_eq!(variant(&passing, at), REAR_END | FRONT_END);
    }
    // Au milieu d'une bande, sans arbre, rien ne tourne sur les côtés.
    let belts = world(&[(at, east)]);
    let middle = shape(&belts, east, 0);
    assert!(middle.vertices.iter().all(|v| v.factor == 0));
    let driven = shape(&belts, east, SHAFT_POS);
    assert!(driven.vertices.iter().any(|v| v.factor != 0 && !v.rolling));
}

#[test]
fn neighbouring_segments_meet_without_a_seam() {
    let world = world(&[]);
    // Les points d'un bout, replacés dans le monde pour une case donnée.
    let edge = |key: &str, cell: Vec3, z: f32| {
        let mut points: Vec<[i32; 3]> = shape(&world, key, 0)
            .vertices
            .iter()
            .map(|v| v.position + cell)
            .filter(|p| (p.z - z).abs() < 1e-4)
            .map(|p| (p * 1024.0).round().as_ivec3().to_array())
            .collect();
        points.sort_unstable();
        points.dedup();
        points
    };
    // Vers le nord (-Z) : à plat en (0, 0, 0), puis une montée en (0, 1, -1), puis à plat.
    let low = edge("test:belt", Vec3::ZERO, -0.5);
    assert_eq!(low.len(), 8);
    assert_eq!(low, edge("test:up", Vec3::new(0.0, 1.0, -1.0), -0.5));
    assert_eq!(
        edge("test:up", Vec3::new(0.0, 1.0, -1.0), -1.5),
        edge("test:belt", Vec3::new(0.0, 1.0, -2.0), -1.5),
    );
}

#[test]
fn every_shape_stays_in_its_column_and_faces_outwards() {
    let world = world(&[]);
    for (key, variants) in [("test:belt", 16), ("test:up", 4)] {
        for facing in ["north", "east", "south", "west"] {
            for variant in 0..variants {
                let shape = shape(&world, &format!("{key}[facing={facing}]"), variant);
                assert!(!shape.indices.is_empty());
                for v in &shape.vertices {
                    assert!(v.position.x.abs() <= 0.5001 && v.position.z.abs() <= 0.5001);
                }
                for quad in shape.vertices.chunks(4) {
                    let [a, b, c, d] = [0, 1, 2, 3].map(|i| quad[i].position);
                    let area = (b - a).cross(c - a) + (c - a).cross(d - a);
                    assert!(area.dot(quad[0].normal) > 0.0, "{key} {facing} {variant}");
                }
            }
        }
    }
}

#[test]
fn a_pulley_rolls_the_way_the_band_goes() {
    let world = world(&[]);
    for facing in ["north", "east", "south", "west"] {
        let key = format!("test:belt[facing={facing}]");
        let forward = world
            .registry()
            .def(world.registry().id(&key).unwrap())
            .flow
            .unwrap()
            .as_vec3();
        let shape = shape(&world, &key, REAR_END | FRONT_END);
        let rolling: Vec<_> = shape.vertices.iter().filter(|v| v.rolling).collect();
        assert!(!rolling.is_empty());
        for v in rolling {
            // La vitesse du point haut de la poulie, comme le calcule le shader.
            let mut axis = Vec3::ZERO;
            axis[usize::from(v.axis)] = f32::from(v.factor);
            assert!(axis.cross(Vec3::Y).dot(forward) > 0.99, "{facing}");
        }
    }
}
