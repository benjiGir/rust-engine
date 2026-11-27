//! Forme des pièces en translation ; la simulation et les collisions gardent le modèle au repos.
use super::def::Stroke;
use crate::{BlockBox, BlockDef};
use glam::Vec3;

pub fn direction(def: &BlockDef, stroke: &Stroke) -> Vec3 {
    let (x, y, z) = stroke.offset;
    def.states
        .iter()
        .zip(&def.state_values)
        .fold(Vec3::new(x, y, z) / 16., |v, (state, &value)| {
            state.apply(value, v)
        })
}

/// Boîte dessinée et boîte UV d'origine. La texture du piston s'allonge sans étirer son grain.
pub fn posed_boxes(
    def: &BlockDef,
    stroke: &Stroke,
    amount: f32,
    travel: Vec3,
    carrier: bool,
) -> Vec<(BlockBox, BlockBox)> {
    let delta = travel * amount.clamp(0., 1.);
    let mut parts = Vec::new();
    for &i in &stroke.boxes {
        let original = def.boxes[i];
        let mut moved = original;
        if stroke.stretch == Some(i) {
            moved.min += delta.min(Vec3::ZERO);
            moved.max += delta.max(Vec3::ZERO);
            parts.push((moved, moved));
        } else {
            moved.min += delta;
            moved.max += delta;
            parts.push((moved, original));
        }
    }
    if !carrier {
        for &i in &stroke.carrier_hide {
            parts.push((def.boxes[i], def.boxes[i]));
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tech::kinetics::shape::spinning_boxes;

    const PRESS: &str = r#"[
        (id: "test:press", name: "Presse", color: (1,1,1), states: [Facing6],
            boxes: [(from:(1,0,1),to:(15,2,15)),
                (from:(6,10,6),to:(10,14,10)), (from:(4,8,4),to:(12,10,12)),
                (from:(1,2,1),to:(3,14,3))],
            kinetic: (stroke: [(boxes:[1,2],offset:(0,-4,0),stretch:1,carrier_hide:[0])]))
    ]"#;

    #[test]
    fn the_head_moves_while_the_rod_keeps_its_anchor_and_the_frame_stays_static() {
        let mut registry = (*crate::BlockRegistry::builtin()).clone();
        registry.add_source("test", PRESS, "test").unwrap();
        let def = registry.def(registry.id("test:press").unwrap());
        let stroke = &def.kinetic.as_ref().unwrap().stroke[0];
        assert_eq!(spinning_boxes(def), 0b0111);
        let rest = posed_boxes(def, stroke, 0., direction(def, stroke), false);
        assert_eq!(rest.len(), 3);
        assert_eq!(rest[0].0, def.boxes[1]);
        assert_eq!(rest[1].0, def.boxes[2]);
        let down = posed_boxes(def, stroke, 1., direction(def, stroke), true);
        assert_eq!(down.len(), 2, "le socle laisse la place au support");
        assert_eq!(down[0].0.max.y, 14. / 16., "ancrage du vérin");
        assert_eq!(down[0].0.min.y, 6. / 16.);
        assert_eq!(down[1].0.min.y, 4. / 16.);
        assert_eq!(down[1].1, def.boxes[2], "UV du marteau inchangées");
        for (key, expected) in [
            ("test:press[facing=up]", Vec3::NEG_Z / 4.),
            ("test:press[facing=down]", Vec3::Z / 4.),
        ] {
            let def = registry.def(registry.id(key).unwrap());
            let stroke = &def.kinetic.as_ref().unwrap().stroke[0];
            assert_eq!(direction(def, stroke), expected);
        }
    }

    #[test]
    fn invalid_or_duplicate_moving_parts_are_rejected() {
        for invalid in [
            PRESS.replace("boxes:[1,2]", "boxes:[1,4]"),
            PRESS.replace("offset:(0,-4,0)", "offset:(1,-4,0)"),
            PRESS.replace("stretch:1", "stretch:0"),
            PRESS.replace("carrier_hide:[0]", "carrier_hide:[2]"),
        ] {
            let mut registry = (*crate::BlockRegistry::builtin()).clone();
            assert!(registry.add_source("test", &invalid, "test").is_err());
        }
    }
}
