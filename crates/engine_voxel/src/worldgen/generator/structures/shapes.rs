//! Les pièces taillées d'un plan : toits en pente, dalles, escaliers, barrières, vitres et
//! portes. Chaque pièce est une case `core:shaped` dont le plan garde le contenu.

use glam::IVec3;

use super::Builder;
use crate::shaped::{Corner, Link, Piece, Shaped};
use crate::tech::capabilities::Face;

/// La face que regarde une direction horizontale (la plus marquée des deux).
pub(super) fn face_toward(direction: IVec3) -> Face {
    if direction.x.abs() >= direction.z.abs() {
        if direction.x >= 0 {
            Face::PosX
        } else {
            Face::NegX
        }
    } else if direction.z >= 0 {
        Face::PosZ
    } else {
        Face::NegZ
    }
}

impl Builder<'_> {
    /// Une case qui ne contient que `piece`, taillée dans le bloc `material`.
    pub(super) fn piece(&mut self, p: IVec3, piece: Piece, material: &str) {
        let mut shaped = Shaped::new();
        if shaped.try_add(piece, material).is_ok() {
            let block = self.id("core:shaped");
            self.put(p, block);
            self.bp.shapes.push((p, block, shaped.encode()));
        }
    }

    /// Une dalle, en bas de la case.
    pub(super) fn slab(&mut self, p: IVec3, material: &str) {
        let piece = Piece::Layer {
            face: Face::NegY,
            offset: 0,
            thickness: 8,
        };
        self.piece(p, piece, material);
    }

    /// Une dalle, en haut de la case (un auvent, une planche de comptoir).
    pub(super) fn top_slab(&mut self, p: IVec3, material: &str) {
        let piece = Piece::Layer {
            face: Face::PosY,
            offset: 0,
            thickness: 8,
        };
        self.piece(p, piece, material);
    }

    /// Une pente qui monte vers `up`.
    pub(super) fn slope(&mut self, p: IVec3, up: Face, material: &str) {
        let piece = Piece::Slope {
            base: Face::NegY,
            up,
            level: 16,
            corner: Corner::None,
        };
        self.piece(p, piece, material);
    }

    /// L'angle sortant d'un toit à quatre pans : sa pointe regarde (`dx`, `dz`), vers le
    /// milieu du toit.
    pub(super) fn roof_corner(&mut self, p: IVec3, dx: i32, dz: i32, material: &str) {
        let up = match (dx > 0, dz > 0) {
            (true, true) => Face::PosZ,
            (false, true) => Face::NegX,
            (false, false) => Face::NegZ,
            (true, false) => Face::PosX,
        };
        let piece = Piece::Slope {
            base: Face::NegY,
            up,
            level: 16,
            corner: Corner::Outer,
        };
        self.piece(p, piece, material);
    }

    /// Un escalier dont la haute marche regarde `toward`.
    pub(super) fn stair(&mut self, p: IVec3, toward: IVec3, material: &str) {
        let facing = match face_toward(toward) {
            Face::NegZ => 0,
            Face::PosX => 1,
            Face::PosZ => 2,
            _ => 3,
        };
        let piece = Piece::Stairs {
            facing,
            ceiling: false,
            vertical: false,
        };
        self.piece(p, piece, material);
    }

    fn linked(&mut self, p: IVec3, kind: Link, material: &str) {
        self.piece(p, Piece::Connected { kind, open: false }, material);
    }

    pub(super) fn fence(&mut self, p: IVec3, material: &str) {
        self.linked(p, Link::Fence, material);
    }

    pub(super) fn fence_gate(&mut self, p: IVec3, material: &str) {
        self.linked(p, Link::Gate, material);
    }

    pub(super) fn low_wall(&mut self, p: IVec3, material: &str) {
        self.linked(p, Link::Wall, material);
    }

    pub(super) fn window(&mut self, p: IVec3) {
        self.linked(p, Link::Pane, "core:glass");
    }

    /// Une porte de bois (deux blocs de haut), comme posée par quelqu'un qui regarde `inward`.
    pub(super) fn door(&mut self, p: IVec3, inward: IVec3) {
        let door = self.id("core:wooden_door");
        let registry = self.world.registry.clone();
        match crate::blocks::door::placement(&registry, door, p, inward.as_vec3()) {
            Some(parts) => {
                for (at, block) in parts {
                    self.put(at, block);
                }
            }
            None => {
                self.air(p);
                self.air(p + IVec3::Y);
            }
        }
    }

    /// Un lit dont la tête est en `head`, couché vers `forward` (gardé dans un seul chunk).
    pub(super) fn bed(&mut self, head: IVec3, forward: IVec3) {
        let mut foot = head - forward;
        if crate::World::split(head).0 != crate::World::split(foot).0 {
            foot = head + forward;
        }
        let registry = self.world.registry.clone();
        if let Some(parts) = crate::blocks::bed::placement(&registry, foot, (head - foot).as_vec3())
        {
            for (at, block) in parts {
                self.put(at, block);
            }
        }
    }
}
