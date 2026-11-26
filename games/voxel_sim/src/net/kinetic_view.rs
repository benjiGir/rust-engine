//! Les réseaux de rotation vus d'un client : de quoi faire tourner les pièces à l'écran. Les
//! membres d'un réseau ne partent que quand il est neuf ou reconstruit ; ensuite, seule sa vitesse
//! est envoyée, et seulement quand elle change.

use std::collections::{HashMap, HashSet};

use engine_voxel::{GridId, Kinetics};
use glam::IVec3;
use serde::{Deserialize, Serialize};

/// Un changement des réseaux du monde. Un réseau est nommé par sa racine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum KineticChange {
    /// Un réseau neuf ou reconstruit : sa vitesse, ses pièces et leur rapport à cette vitesse.
    Network {
        root: IVec3,
        speed: f32,
        members: Vec<(IVec3, f32)>,
    },
    Speed {
        root: IVec3,
        speed: f32,
    },
    Gone {
        root: IVec3,
    },
}

/// Un réseau du monde tel qu'il est maintenant.
struct Seen<'a> {
    id: u32,
    root: IVec3,
    speed: f32,
    members: &'a [(IVec3, f32)],
}

/// Ce qu'un joueur a déjà reçu.
#[derive(Debug, Default)]
pub struct KineticEcho {
    /// Par racine : le numéro du réseau et sa dernière vitesse envoyée.
    sent: HashMap<IVec3, (u32, f32)>,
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
                speed: net.state.speed,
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
            speed,
            members,
        } in world
        {
            match self.sent.insert(root, (id, speed)) {
                Some((known, old)) if known == id => {
                    if old != speed {
                        out.push(KineticChange::Speed { root, speed });
                    }
                }
                _ => out.push(KineticChange::Network {
                    root,
                    speed,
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
    fn members_leave_once_then_only_changes_of_speed() {
        let members = [(IVec3::ZERO, 1.0), (IVec3::X, -1.0)];
        let seen = |id, speed| Seen {
            id,
            root: IVec3::ZERO,
            speed,
            members: &members,
        };
        let network = |speed| KineticChange::Network {
            root: IVec3::ZERO,
            speed,
            members: members.to_vec(),
        };
        let mut echo = KineticEcho::default();
        assert_eq!(echo.diff(&[seen(0, 0.0)]), [network(0.0)]);
        assert_eq!(echo.diff(&[seen(0, 0.0)]), []);
        assert_eq!(
            echo.diff(&[seen(0, 12.0)]),
            [KineticChange::Speed {
                root: IVec3::ZERO,
                speed: 12.0
            }]
        );
        // Reconstruit sous le même nom : ses pièces repartent.
        assert_eq!(echo.diff(&[seen(1, 12.0)]), [network(12.0)]);
        assert_eq!(echo.diff(&[]), [KineticChange::Gone { root: IVec3::ZERO }]);
        assert_eq!(echo.diff(&[]), []);
    }
}
