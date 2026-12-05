//! Les **pièces de confort** à la main : un clic droit change le canal d'une radio, ou dit la
//! charge d'un ressort.

use engine_voxel::{RECEIVER, SPRING, TRANSMITTER, channel_of, spring_charge};

use crate::server::VoxelServer;

impl VoxelServer {
    /// `false` : ni radio ni ressort visé.
    pub fn use_comfort(&mut self) -> bool {
        let Some(pos) = self.aim().hit.map(|h| h.block_pos) else {
            return false;
        };
        let block = self.streamer().world().block(pos);
        let message = match self.registry.def(block).behavior.as_deref() {
            Some(TRANSMITTER | RECEIVER) => {
                let (used, actions) = self.mods.use_block(pos);
                self.apply_machine_actions(actions);
                if !used {
                    return false;
                }
                let channel = channel_of(&*self.streamer(), pos);
                format!("Canal {}", channel + 1)
            }
            Some(SPRING) => {
                let charge = spring_charge(&*self.streamer(), pos);
                format!("Ressort remonté à {:.0} %", charge * 100.0)
            }
            _ => return false,
        };
        self.punch();
        self.sound("core:place_hard");
        self.toast(&message);
        true
    }
}

#[cfg(test)]
mod tests {
    use engine_voxel::GridPos;
    use glam::IVec3;

    use super::*;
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

    fn key(server: &VoxelServer, pos: IVec3) -> String {
        let block = server.streamer().world().block(pos);
        server.registry.def(block).key.clone()
    }

    fn speed(server: &VoxelServer, pos: IVec3) -> f32 {
        server
            .mods
            .machines
            .kinetics()
            .speed_at(GridPos::world(pos))
    }

    fn flip(server: &mut VoxelServer, lever: IVec3) {
        let (used, actions) = server.mods.use_block(lever);
        server.apply_machine_actions(actions);
        assert!(used);
    }

    /// Une roue à aubes en `at`, son arbre selon X, entraînée par l'eau posée dessus.
    fn wheel(server: &mut VoxelServer, at: IVec3) {
        set(server, at, "mecanique:water_wheel[axis=x]");
        set(server, at + IVec3::Y, "core:water");
    }

    #[test]
    fn a_powered_brake_stops_the_whole_network() {
        let (mut server, at) = stage();
        wheel(&mut server, at);
        let brake = at - IVec3::X;
        set(&mut server, brake, "mecanique:brake[axis=x]");
        let shaft = brake - IVec3::X;
        set(&mut server, shaft, "mecanique:shaft[axis=x]");
        let lever = brake + IVec3::Z;
        set(&mut server, lever, "core:lever");
        run(&mut server, 60);
        assert!(speed(&server, shaft).abs() > 0.0);
        flip(&mut server, lever);
        run(&mut server, 30);
        assert!(key(&server, brake).starts_with("mecanique:brake_on"));
        assert_eq!(speed(&server, at), 0.0);
        flip(&mut server, lever);
        run(&mut server, 30);
        assert!(speed(&server, shaft).abs() > 0.0);
    }

    #[test]
    fn a_shear_pin_breaks_before_the_network_stays_stuck() {
        let (mut server, at) = stage();
        wheel(&mut server, at);
        let pin = at - IVec3::X;
        set(&mut server, pin, "mecanique:shear_pin[axis=x]");
        run(&mut server, 60);
        assert!(speed(&server, pin).abs() > 0.0);
        for i in 1..=12 {
            set(&mut server, pin - IVec3::X * i, "mecanique:press");
        }
        run(&mut server, 120);
        assert!(key(&server, pin).starts_with("mecanique:shear_pin_broken"));
        assert!(speed(&server, at).abs() > 0.0, "la roue repart seule");
    }

    #[test]
    fn a_spring_winds_up_then_drives_its_shaft_alone() {
        let (mut server, at) = stage();
        wheel(&mut server, at);
        let spring = at - IVec3::X;
        set(&mut server, spring, "mecanique:spring[axis=x]");
        let shaft = spring - IVec3::X;
        set(&mut server, shaft, "mecanique:shaft[axis=x]");
        run(&mut server, 600);
        let wound = spring_charge(&*server.streamer(), spring);
        assert!(wound > 0.0, "remonté : {wound}");
        set(&mut server, at + IVec3::Y, "core:air");
        set(&mut server, at, "core:air");
        let lever = spring + IVec3::Z;
        set(&mut server, lever, "core:lever");
        flip(&mut server, lever);
        run(&mut server, 40);
        assert!(key(&server, spring).starts_with("mecanique:spring_release"));
        assert_eq!(speed(&server, shaft).abs(), 32.0);
        run(&mut server, 4000);
        assert_eq!(spring_charge(&*server.streamer(), spring), 0.0);
        assert_eq!(speed(&server, shaft), 0.0);
    }

    #[test]
    fn a_receiver_repeats_the_transmitter_of_its_channel() {
        let (mut server, at) = stage();
        let transmitter = at;
        let receiver = at + IVec3::Z * 5;
        set(&mut server, transmitter, "mecanique:radio_transmitter");
        set(&mut server, receiver, "mecanique:radio_receiver");
        let lever = transmitter + IVec3::X;
        set(&mut server, lever, "core:lever");
        let lamp = receiver + IVec3::X;
        set(&mut server, lamp, "core:lamp");
        run(&mut server, 20);
        assert_eq!(key(&server, lamp), "core:lamp");
        flip(&mut server, lever);
        run(&mut server, 30);
        assert!(key(&server, receiver).starts_with("mecanique:radio_receiver_on"));
        assert_eq!(key(&server, lamp), "core:lamp_lit");
        flip(&mut server, receiver);
        run(&mut server, 30);
        assert_eq!(channel_of(&*server.streamer(), receiver), 1);
        assert_eq!(key(&server, lamp), "core:lamp");
    }
}
