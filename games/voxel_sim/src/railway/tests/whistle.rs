//! Essais du sifflet : au clic, à la touche de saut du conducteur, et au départ en gare.

use glam::{IVec3, Vec3};

use super::cars::{assemble, block, board_and_drive, build, click_on, feet_to, step};
use crate::net::player_view::{Feedback, Sound};
use crate::net::protocol::ServerMsg;
use crate::server::VoxelServer;
use crate::world::sound_ids::TRAIN_WHISTLE;

/// Les coups de sifflet entendus depuis la dernière fois.
fn heard(server: &mut VoxelServer) -> usize {
    std::mem::take(&mut server.replies)
        .into_iter()
        .filter(|(_, msg)| {
            matches!(msg, ServerMsg::Feedback(Feedback::SoundAt { sound: Sound::Key(key), .. })
                if key == TRAIN_WHISTLE)
        })
        .count()
}

fn jump(server: &mut VoxelServer, held: bool) {
    let entity = server.players.entity();
    crate::player::set_intent(&server.ecs, entity, Vec3::ZERO, held);
    server.update_whistles();
}

#[test]
fn a_car_whistles_on_a_click_on_the_drivers_jump_and_when_leaving_a_station() {
    let mut server = crate::server::boot::tests::headless();
    let origin = build(&mut server);
    let whistle = block(&server, "mecanique:whistle", &[]);
    server.edit(origin + IVec3::new(3, 2, 0), whistle);
    let id = assemble(&mut server, origin);
    heard(&mut server);

    // Cliqué depuis le sol ; il reprend son souffle avant de siffler de nouveau.
    feet_to(&mut server, origin.as_vec3() + Vec3::new(3.5, 0.0, 3.0));
    click_on(&mut server, origin.as_vec3() + Vec3::new(3.5, 2.7, 0.7));
    assert_eq!(heard(&mut server), 1);
    click_on(&mut server, origin.as_vec3() + Vec3::new(3.5, 2.7, 0.7));
    assert_eq!(heard(&mut server), 0);

    // Aux commandes, un appui sur la touche de saut siffle une fois, même tenue.
    step(&mut server, 100);
    board_and_drive(&mut server, origin, id);
    heard(&mut server);
    jump(&mut server, true);
    assert_eq!(heard(&mut server), 1);
    step(&mut server, 100);
    jump(&mut server, true);
    assert_eq!(heard(&mut server), 0, "tenue");
    jump(&mut server, false);
    jump(&mut server, true);
    assert_eq!(heard(&mut server), 1);
    jump(&mut server, false);
    server.release_controls(server.players.current_id());

    // En horaire, il siffle en quittant la gare, pas en y restant.
    step(&mut server, 100);
    heard(&mut server);
    let sign = origin + IVec3::new(6, 0, -2);
    server.edit(sign, block(&server, "mecanique:halt", &[0]));
    server.open_screen(crate::server::screens::Screen::Halt(sign));
    server.rename_halt(sign, "Ici");
    super::schedules::write_timetable(&mut server, &["Ici"], 3);
    server.install_timetable(id, 1.0);
    feet_to(&mut server, origin.as_vec3() + Vec3::new(6.5, 0.0, 4.0));
    step(&mut server, 150);
    assert_eq!(heard(&mut server), 0, "à quai");
    step(&mut server, 120);
    assert_eq!(heard(&mut server), 1, "au départ");
}
