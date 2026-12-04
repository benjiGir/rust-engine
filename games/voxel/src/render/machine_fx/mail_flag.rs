//! Le fanion postal est animé d'après l'inventaire répliqué du bloc.

use std::{collections::HashMap, f32::consts::FRAC_PI_2};

use engine_render::CubeInstance;
use engine_voxel::{BlockDef, Inventory, Spinner, mailbox_has_mail};
use glam::{IVec3, Quat, Vec3};

#[derive(Default)]
pub(super) struct Flags(HashMap<IVec3, Flag>);

struct Flag {
    lift: f32,
    drawn: bool,
}

impl Flags {
    pub(super) fn draw(
        &mut self,
        def: &BlockDef,
        part: &Spinner,
        inbox: Option<&Inventory>,
        dt: f32,
        out: &mut Vec<CubeInstance>,
    ) {
        let raised = inbox.is_some_and(|i| mailbox_has_mail(&i.slots));
        let target = f32::from(u8::from(raised));
        let flag = self.0.entry(part.cell).or_insert(Flag {
            lift: target,
            drawn: true,
        });
        flag.drawn = true;
        flag.lift += (target - flag.lift).clamp(-dt / 0.32, dt / 0.25);
        draw_flag(def, part, flag.lift, out);
    }

    pub(super) fn finish(&mut self) {
        self.0.retain(|_, state| std::mem::take(&mut state.drawn));
    }
}

fn draw_flag(def: &BlockDef, part: &Spinner, lift: f32, out: &mut Vec<CubeInstance>) {
    const BRASS: Vec3 = Vec3::new(0.53, 0.33, 0.12);
    const RED: Vec3 = Vec3::new(0.55, 0.063, 0.039);
    const CAST: Vec3 = Vec3::new(0.10, 0.135, 0.14);
    const STEEL: Vec3 = Vec3::new(0.31, 0.36, 0.37);

    let easing = lift * lift * (3.0 - 2.0 * lift);
    let pivot = Vec3::new(13.45, 10.1, 7.25);
    let orientation = Quat::from_rotation_y(-f32::from(def.facing_turns()) * FRAC_PI_2);
    let swing = Quat::from_rotation_x((1.0 - easing) * FRAC_PI_2);
    let [sky, block] = part.light.map(|l| f32::from(l) / 15.0);
    let piece = |center, size: Vec3, color, rotate| {
        let local = (center - Vec3::splat(8.0)) / 16.0;
        CubeInstance::new(
            part.cell.as_vec3() + Vec3::splat(0.5) + orientation * local,
            size / 16.0,
            color,
        )
        .with_orientation(orientation * rotate)
        .with_light(sky, block)
    };

    let axle = Quat::from_rotation_y(FRAC_PI_2);
    out.push(
        piece(
            pivot - Vec3::X * 0.25,
            Vec3::new(2.15, 2.15, 0.90),
            CAST,
            axle,
        )
        .with_cylinder(),
    );
    out.push(
        piece(
            pivot + Vec3::X * 0.29,
            Vec3::new(1.43, 1.43, 0.39),
            BRASS,
            axle,
        )
        .with_cylinder(),
    );

    let arm = |y, z| pivot + swing * Vec3::new(0.42, y, z);
    out.push(piece(
        arm(2.53, 0.0),
        Vec3::new(0.50, 5.11, 0.61),
        STEEL,
        swing,
    ));
    out.push(piece(
        arm(4.85, 0.91),
        Vec3::new(0.46, 1.76, 2.35),
        CAST,
        swing,
    ));
    out.push(piece(
        arm(4.85, 1.04) + Vec3::X * 0.23,
        Vec3::new(0.14, 1.55, 2.08),
        RED,
        swing,
    ));
    for y in [4.38, 5.33] {
        out.push(
            piece(
                arm(y, 0.24) + Vec3::X * 0.29,
                Vec3::new(0.22, 0.22, 0.15),
                BRASS,
                axle,
            )
            .with_cylinder(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_voxel::{ItemStack, MAILBOX_RECEIVED};

    #[test]
    fn only_received_mail_raises_the_flag_and_emptying_it_lowers_it() {
        let registry = crate::test_registry();
        let block = registry.id("mecanique:mailbox[facing=east]").unwrap();
        let def = registry.def(block);
        let part = Spinner {
            cell: IVec3::splat(2),
            block,
            light: [15, 0],
            variant: 0,
        };
        let mut inbox = Inventory::new(MAILBOX_RECEIVED.end);
        let stack = ItemStack {
            item: "mecanique:parcel".into(),
            count: 1,
            damage: 0,
        };
        inbox.slots[0] = Some(stack.clone());
        let mut flags = Flags::default();
        let mut parts = Vec::new();
        flags.draw(def, &part, Some(&inbox), 0.1, &mut parts);
        let down = Vec3::from_array(parts[4].center);
        assert_eq!(flags.0[&part.cell].lift, 0.0);
        inbox.slots[MAILBOX_RECEIVED.start] = Some(stack);
        parts.clear();
        flags.draw(def, &part, Some(&inbox), 0.1, &mut parts);
        assert!(Vec3::from_array(parts[4].center).y > down.y);
        assert!((0.39..0.41).contains(&flags.0[&part.cell].lift));
        inbox.slots[MAILBOX_RECEIVED.start] = None;
        flags.draw(def, &part, Some(&inbox), 0.32, &mut parts);
        assert_eq!(flags.0[&part.cell].lift, 0.0);
    }
}
