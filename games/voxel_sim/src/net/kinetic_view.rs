//! Les réseaux de rotation vus d'un client : de quoi faire tourner les pièces à l'écran et dire
//! ce que fait la pièce regardée. Les membres d'un réseau ne partent que quand il est neuf ou
//! reconstruit ; ensuite, seul son bilan (vitesse, charge, état) est envoyé, quand il change.

use std::collections::{HashMap, HashSet};

use engine_voxel::{GridId, KineticState, Kinetics};
use glam::IVec3;
use serde::{Deserialize, Serialize};

/// Un changement des réseaux du monde. Un réseau est nommé par sa racine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum KineticChange {
    /// Un réseau neuf ou reconstruit : son bilan, ses pièces et leur rapport à sa vitesse.
    Network {
        root: IVec3,
        state: KineticState,
        members: Vec<(IVec3, f32)>,
    },
    /// Le bilan d'un réseau déjà connu.
    State {
        root: IVec3,
        state: KineticState,
    },
    Gone {
        root: IVec3,
    },
}

/// Un réseau du monde tel qu'il est maintenant.
struct Seen<'a> {
    id: u32,
    root: IVec3,
    state: KineticState,
    members: &'a [(IVec3, f32)],
}

/// Ce qu'un joueur a déjà reçu.
#[derive(Debug, Default)]
pub struct KineticEcho {
    /// Par racine : le numéro du réseau et son dernier bilan envoyé.
    sent: HashMap<IVec3, (u32, KineticState)>,
}

impl KineticEcho {
    /// Ce qui a changé depuis le dernier appel, les disparitions d'abord. Les structures mobiles
    /// ne sont pas suivies : leurs pièces ne tournent pas à l'écran.
    pub fn changes(&mut self, kinetics: &Kinetics) -> Vec<KineticChange> {
        let world: Vec<Seen<'_>> = kinetics
            .numbered_networks()
            .filter(|(_, net)| net.grid == GridId::WORLD)
            .map(|(id, net)| Seen {
                id,
                root: net.root,
                state: net.state,
                members: &net.members,
            })
            .collect();
        self.diff(&world)
    }

    fn diff(&mut self, world: &[Seen<'_>]) -> Vec<KineticChange> {
        let present: HashSet<IVec3> = world.iter().map(|net| net.root).collect();
        let mut out = Vec::new();
        self.sent.retain(|&root, _| {
            let kept = present.contains(&root);
            if !kept {
                out.push(KineticChange::Gone { root });
            }
            kept
        });
        for &Seen {
            id,
            root,
            state,
            members,
        } in world
        {
            match self.sent.insert(root, (id, state)) {
                Some((known, old)) if known == id => {
                    if old != state {
                        out.push(KineticChange::State { root, state });
                    }
                }
                _ => out.push(KineticChange::Network {
                    root,
                    state,
                    members: members.to_vec(),
                }),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_leave_once_then_only_changes_of_state() {
        let members = [(IVec3::ZERO, 1.0), (IVec3::X, -1.0)];
        let at = |speed| KineticState {
            speed,
            ..KineticState::default()
        };
        let seen = |id, speed| Seen {
            id,
            root: IVec3::ZERO,
            state: at(speed),
            members: &members,
        };
        let network = |speed| KineticChange::Network {
            root: IVec3::ZERO,
            state: at(speed),
            members: members.to_vec(),
        };
        let mut echo = KineticEcho::default();
        assert_eq!(echo.diff(&[seen(0, 0.0)]), [network(0.0)]);
        assert_eq!(echo.diff(&[seen(0, 0.0)]), []);
        assert_eq!(
            echo.diff(&[seen(0, 12.0)]),
            [KineticChange::State {
                root: IVec3::ZERO,
                state: at(12.0)
            }]
        );
        // Reconstruit sous le même nom : ses pièces repartent.
        assert_eq!(echo.diff(&[seen(1, 12.0)]), [network(12.0)]);
        assert_eq!(echo.diff(&[]), [KineticChange::Gone { root: IVec3::ZERO }]);
        assert_eq!(echo.diff(&[]), []);
    }
}
