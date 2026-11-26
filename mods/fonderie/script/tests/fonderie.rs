//! Les tests de la Fonderie, sans fenêtre. Lancer : `cargo xtask test-mod fonderie`.

use engine_mods::testing::Harness;
use engine_voxel::{BiomeRegistry, DimensionRegistry, MachineAction, WorldKind};

#[test]
fn the_foundry_dimension_and_its_portals_are_declared() {
    let h = Harness::for_mod("fonderie").unwrap();
    let mods = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dirs = vec![("fonderie".to_string(), mods.join("fonderie"))];
    let biomes = BiomeRegistry::load_mods(&h.registry, &dirs).unwrap();
    let dimensions = DimensionRegistry::load_mods(&h.registry, &biomes, &dirs).unwrap();
    let foundry = dimensions.get("fonderie:foundry").expect("la Fonderie");
    assert_eq!(foundry.gravity, 0.6);
    assert_eq!(foundry.seed_offset, 777);
    assert!(matches!(&foundry.kind, WorldKind::Terrain { biomes } if biomes.len() == 1));
    // Le portail de départ mène à la Fonderie, celui d'arrivée ramène ; les deux se traversent.
    let gate = h.registry.def(h.block_id("fonderie:gate"));
    assert_eq!(gate.portal.as_deref(), Some("fonderie:foundry"));
    assert!(!gate.solid);
    assert_eq!(foundry.arrival, Some(h.block_id("fonderie:return_gate")));
    let back = h.registry.def(h.block_id("fonderie:return_gate"));
    assert_eq!(back.portal.as_deref(), Some("core:overworld"));
}

#[test]
fn the_travel_commands_ask_the_game_to_change_dimension() {
    let mut h = Harness::for_mod("fonderie").unwrap();
    let names: Vec<String> = h.commands().into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["fonderie", "retour"]);
    let (reply, requests) = h.command("fonderie", "").unwrap();
    assert_eq!(reply.as_deref(), Some("En route…"));
    assert_eq!(
        requests.actions,
        vec![MachineAction::Travel {
            dimension: "fonderie:foundry".into()
        }]
    );
    // Dans le monde de départ, `/retour` n'a rien à faire.
    let (reply, requests) = h.command("retour", "").unwrap();
    assert_eq!(reply.as_deref(), Some("Vous y êtes déjà."));
    assert!(requests.actions.is_empty());
}
