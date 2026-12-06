//! Les essais de la chaîne du pétrole (mod `hydrocarbures`) : distillation en plusieurs fluides,
//! moteur à carburant et cuve à bitume.

#[cfg(test)]
mod tests {
    use engine_voxel::GridPos;
    use glam::IVec3;

    use crate::server::VoxelServer;
    use crate::server::boot::tests::headless;

    fn run(server: &mut VoxelServer, steps: u32) {
        for _ in 0..steps {
            server.sim_step += 1;
            server.fixed_step(1.0 / 60.0);
        }
    }

    fn stage() -> (VoxelServer, IVec3) {
        let mut server = headless();
        for _ in 0..2000 {
            server.stream_world();
            if server.streamer().is_idle() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let feet = crate::player::body(&server.ecs, server.players.entity()).position;
        let at = feet.floor().as_ivec3() + IVec3::new(4, 10, 0);
        (server, at)
    }

    fn set(server: &mut VoxelServer, pos: IVec3, key: &str) {
        let block = server.registry.id(key).expect(key);
        assert!(server.edit(pos, block), "{key}");
    }

    /// Une roue à aubes qui entraîne ce qui touche sa face -X, son eau au-dessus.
    fn wheel(server: &mut VoxelServer, at: IVec3) {
        set(server, at, "mecanique:water_wheel[axis=x]");
        set(server, at + IVec3::Y, "core:water");
    }

    fn fill(server: &mut VoxelServer, pos: IVec3, tank: usize, fluid: &str, amount: u32) {
        let mut state = server.streamer().block_entity(pos).cloned().expect("état");
        let tank = &mut state.caps_mut().tanks[tank];
        tank.fluid = Some(fluid.to_string());
        tank.amount = amount;
        server.streamer_mut().set_block_entity(pos, Some(state));
        server.mods.machines.wake(GridPos::world(pos));
    }

    fn tanks(server: &VoxelServer, pos: IVec3) -> Vec<(Option<String>, u32)> {
        let streamer = server.streamer();
        let entity = streamer.block_entity(pos).expect("un état");
        let caps = entity.caps.as_ref().expect("des capacités");
        caps.tanks
            .iter()
            .map(|t| (t.fluid.clone(), t.amount))
            .collect()
    }

    #[test]
    fn a_distiller_splits_crude_oil_into_three_tanks() {
        let (mut server, hearth) = stage();
        set(&mut server, hearth, "mecanique:hearth");
        let column = hearth + IVec3::Y;
        set(&mut server, column, "hydrocarbures:distiller");
        wheel(&mut server, column + IVec3::X);
        run(&mut server, 5);
        fill(&mut server, column, 0, "hydrocarbures:crude_oil", 2_000);
        let mut state = server
            .streamer()
            .block_entity(hearth)
            .cloned()
            .expect("état");
        state.caps_mut().inventory.as_mut().expect("case").slots[0] =
            Some(engine_voxel::ItemStack {
                item: "core:coal".to_string(),
                count: 4,
                damage: 0,
            });
        server.streamer_mut().set_block_entity(hearth, Some(state));
        server.mods.machines.wake(GridPos::world(hearth));
        run(&mut server, 3_000);
        let tanks = tanks(&server, column);
        let named = |fluid: &str| {
            tanks
                .iter()
                .find(|t| t.0.as_deref() == Some(fluid))
                .map(|t| t.1)
        };
        assert_eq!(named("hydrocarbures:naphtha"), Some(500), "{tanks:?}");
        assert_eq!(named("hydrocarbures:diesel"), Some(900), "{tanks:?}");
        assert_eq!(named("hydrocarbures:heavy_oil"), Some(600), "{tanks:?}");
        assert_eq!(tanks[0], (None, 0), "tout le brut est passé");
    }

    #[test]
    fn a_fuel_engine_turns_while_it_has_fuel_and_throws_water_out() {
        let (mut server, at) = stage();
        set(&mut server, at, "hydrocarbures:fuel_engine[axis=x]");
        let shaft = at - IVec3::X;
        set(&mut server, shaft, "mecanique:shaft[axis=x]");
        run(&mut server, 20);
        fill(&mut server, at, 0, "core:water", 1_000);
        run(&mut server, 40);
        let speed = |server: &VoxelServer| {
            server
                .mods
                .machines
                .kinetics()
                .speed_at(GridPos::world(shaft))
        };
        assert_eq!(speed(&server), 0.0);
        assert_eq!(tanks(&server, at)[0], (None, 0), "l'eau est rejetée");
        fill(&mut server, at, 0, "hydrocarbures:diesel", 1_000);
        run(&mut server, 60);
        assert_eq!(speed(&server).abs(), 48.0);
        let left = tanks(&server, at)[0].1;
        assert!(left < 1_000, "il boit : {left}");
        fill(&mut server, at, 0, "hydrocarbures:naphtha", 1_000);
        run(&mut server, 200);
        let naphtha = 1_000 - tanks(&server, at)[0].1;
        fill(&mut server, at, 0, "hydrocarbures:heavy_oil", 1_000);
        run(&mut server, 200);
        let heavy = 1_000 - tanks(&server, at)[0].1;
        assert!(
            naphtha < heavy,
            "le naphte rend plus : {naphtha} contre {heavy}"
        );
    }

    #[test]
    fn a_tar_vat_thickens_heavy_oil_into_bitumen() {
        let (mut server, at) = stage();
        set(&mut server, at, "hydrocarbures:tar_vat");
        wheel(&mut server, at + IVec3::X);
        run(&mut server, 5);
        fill(&mut server, at, 0, "hydrocarbures:heavy_oil", 1_000);
        run(&mut server, 900);
        let streamer = server.streamer();
        let entity = streamer.block_entity(at).expect("état");
        let slots = &entity
            .caps
            .as_ref()
            .unwrap()
            .inventory
            .as_ref()
            .unwrap()
            .slots;
        let bitumen: u32 = slots
            .iter()
            .flatten()
            .filter(|s| s.item == "hydrocarbures:bitumen")
            .map(|s| s.count)
            .sum();
        assert_eq!(bitumen, 4);
    }
}
