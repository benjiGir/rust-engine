//! Les colis et les commandes, vus du moteur : les adresses, le filtre qui les lit et les quatre
//! blocs dont le jeu tient la logique.
//!
//! Un colis est une pile ordinaire : courroies, tubes et wagons le transportent sans rien savoir
//! de lui. Son contenu et son adresse sont rangés par le jeu (la fiche de l'objet) ; le moteur ne
//! lit que l'adresse, par la fonction que le jeu lui donne ([`AddressOf`]), pour les filtres des
//! trémies et des tunnels de tri.
//!
//! # Les filtres
//!
//! Le filtre noté sur une trémie, une goulotte ou un tunnel est soit la clé d'un objet
//! (`core:stone`), soit `@` suivi d'un motif d'adresse (`@atelier/*`) : seuls passent alors les
//! colis dont l'adresse correspond.
//!
//! # Les blocs
//!
//! - l'**emballeuse** ([`PACKER`]) : neuf cases d'entrée et une de sortie, une adresse ;
//! - la **déballeuse** ([`UNPACKER`]) : une case pour le colis et neuf cases de sortie ;
//! - le **magasinier** ([`STOCKKEEPER`]) et le **guichet** ([`ORDER_DESK`]) : un nom de réseau ;
//! - la **boîte à courrier** ([`MAILBOX`]) : les cases d'une emballeuse, pour envoyer, et neuf
//!   cases pour les colis reçus.

use std::sync::Arc;

use crate::grid::{BlockAccess, GridId, GridPos};
use crate::registry::InventoryPorts;
use crate::tech::capabilities::{Inventory, ItemStack};
use crate::tech::machines::{BlockBehavior, MachineAction, MachineContext};

/// Les noms des comportements dans `blocks.ron`.
pub const PACKER: &str = "core:packer";
pub const UNPACKER: &str = "core:unpacker";
pub const STOCKKEEPER: &str = "core:stockkeeper";
pub const ORDER_DESK: &str = "core:order_desk";
pub const MAILBOX: &str = "core:mailbox";
/// La **jauge de réapprovisionnement** : posée sur un coffre, elle commande ce qui y manque.
pub const RESTOCK_GAUGE: &str = "core:restock_gauge";
/// Ce qui sépare, dans l'état d'une jauge, son réseau de l'objet qu'elle surveille.
const GAUGE_BREAK: char = '\u{1f}';

/// Les cases d'entrée d'une emballeuse (ce que contient au plus un colis).
pub const PARCEL_SLOTS: usize = 9;
/// La case de sortie d'une emballeuse, après ses entrées.
pub const PACKER_OUTPUT: usize = PARCEL_SLOTS;
/// Les cases d'une emballeuse : ses entrées et sa sortie.
pub const PACKER_SLOTS: usize = PARCEL_SLOTS + 1;
/// Les cases d'une déballeuse : le colis, puis ce qui en sort.
pub const UNPACKER_SLOTS: usize = 1 + PARCEL_SLOTS;
/// Les cases des colis reçus par une boîte à courrier, après celles d'une emballeuse.
pub const MAILBOX_RECEIVED: std::ops::Range<usize> = PACKER_SLOTS..PACKER_SLOTS + PARCEL_SLOTS;
/// Le drapeau indique le courrier à retirer dans les cases de réception.
pub fn mailbox_has_mail(slots: &[Option<ItemStack>]) -> bool {
    slots
        .iter()
        .skip(MAILBOX_RECEIVED.start)
        .take(MAILBOX_RECEIVED.len())
        .flatten()
        .any(|stack| stack.count > 0)
}
/// La longueur d'une adresse, d'un motif ou d'un nom de réseau.
pub const ADDRESS_MAX: usize = 32;

/// L'adresse d'une pile, si c'est un colis. Donnée par le jeu (voir
/// `Machines::set_addresses`).
pub type AddressOf = Arc<dyn Fn(&ItemStack) -> Option<String> + Send + Sync>;

/// Une adresse saisie, nettoyée : sans espaces aux bouts ni caractères de contrôle.
pub fn clean_address(text: &str) -> String {
    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
    clean
        .trim()
        .chars()
        .take(ADDRESS_MAX)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// L'adresse correspond-elle au motif ? `*` remplace n'importe quelle suite de caractères ;
/// majuscules et minuscules se valent.
pub fn address_matches(pattern: &str, address: &str) -> bool {
    let (pattern, address) = (pattern.to_lowercase(), address.to_lowercase());
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = address.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();
    // Sans étoile, tout doit être consommé.
    let Some(last) = parts.pop() else {
        return rest.is_empty();
    };
    for part in parts {
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(last)
}

/// La pile passe-t-elle ce filtre (voir la tête de ce fichier) ? Sans filtre, tout passe.
pub fn filter_passes(
    filter: Option<&str>,
    stack: &ItemStack,
    addresses: Option<&AddressOf>,
) -> bool {
    let Some(filter) = filter else { return true };
    match filter.strip_prefix('@') {
        Some(pattern) => addresses
            .and_then(|of| of(stack))
            .is_some_and(|address| address_matches(pattern, &address)),
        None => stack.item == filter,
    }
}

/// Le texte noté sur une emballeuse (son adresse), un magasinier ou un guichet (leur réseau).
pub fn block_label(grid: &(impl BlockAccess + ?Sized), pos: glam::IVec3) -> String {
    grid.block_entity(pos)
        .and_then(|e| std::str::from_utf8(&e.data).ok())
        .map(str::to_string)
        .unwrap_or_default()
}

/// Ce que dit l'état d'une jauge : son réseau, et l'objet à garder avec sa quantité.
pub fn gauge_settings(
    grid: &(impl BlockAccess + ?Sized),
    pos: glam::IVec3,
) -> (String, Option<(String, u32)>) {
    let text = block_label(grid, pos);
    let mut parts = text.split(GAUGE_BREAK);
    let network = parts.next().unwrap_or_default().to_string();
    let target = parts
        .next()
        .zip(parts.next().and_then(|n| n.parse().ok()))
        .map(|(item, count): (&str, u32)| (item.to_string(), count));
    (network, target)
}

/// L'état d'une jauge (voir [`gauge_settings`]).
pub fn gauge_data(network: &str, target: Option<(&str, u32)>) -> Vec<u8> {
    match target {
        Some((item, count)) => format!("{network}{GAUGE_BREAK}{item}{GAUGE_BREAK}{count}"),
        None => network.to_string(),
    }
    .into_bytes()
}

/// Ce que les tubes et les trémies voient de ces blocs.
pub(crate) fn ports(behavior: Option<&str>) -> Option<InventoryPorts> {
    match behavior {
        Some(PACKER) => Some(InventoryPorts {
            inputs: (0..PARCEL_SLOTS).collect(),
            outputs: vec![PACKER_OUTPUT],
            ..InventoryPorts::default()
        }),
        Some(UNPACKER) => Some(InventoryPorts {
            inputs: vec![0],
            outputs: (1..UNPACKER_SLOTS).collect(),
            ..InventoryPorts::default()
        }),
        Some(STOCKKEEPER | ORDER_DESK | RESTOCK_GAUGE) => Some(InventoryPorts::default()),
        Some(MAILBOX) => Some(InventoryPorts {
            inputs: (0..PARCEL_SLOTS).collect(),
            outputs: MAILBOX_RECEIVED.collect(),
            ..InventoryPorts::default()
        }),
        _ => None,
    }
}

/// Le nombre de cases d'un bloc de logistique qui en a.
pub(crate) fn slots_of(behavior: &str) -> Option<usize> {
    match behavior {
        PACKER => Some(PACKER_SLOTS),
        UNPACKER => Some(UNPACKER_SLOTS),
        MAILBOX => Some(MAILBOX_RECEIVED.end),
        _ => None,
    }
}

/// Le comportement commun : créer l'inventaire et prévenir le jeu, qui fait le travail.
pub(crate) struct Depots {
    slots: std::collections::HashMap<crate::block::BlockId, usize>,
}

impl Depots {
    pub(crate) fn new(blocks: &crate::registry::BlockRegistry) -> Self {
        let slots = blocks
            .iter()
            .filter_map(|(id, def)| Some((id, slots_of(def.behavior.as_deref()?)?)))
            .collect();
        Self { slots }
    }

    fn tell(ctx: &mut MachineContext, at: GridPos) {
        // Les structures mobiles n'emballent ni ne commandent rien.
        if at.grid == GridId::WORLD {
            ctx.act(MachineAction::Watched { pos: at.pos });
        }
    }
}

impl BlockBehavior for Depots {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            if let Some(&slots) = self.slots.get(&ctx.block(at)) {
                ctx.grids.write_or_create(at, |e| {
                    let inventory = e
                        .caps_mut()
                        .inventory
                        .get_or_insert_with(|| Inventory::new(slots));
                    if inventory.slots.len() < slots {
                        inventory.slots.resize(slots, None);
                    }
                });
            }
            Self::tell(ctx, at);
        }
    }

    fn neighbor_changed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            Self::tell(ctx, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_matches_whole_addresses_with_stars() {
        assert!(address_matches("atelier/forge", "Atelier/Forge"));
        assert!(!address_matches("atelier", "atelier/forge"));
        assert!(address_matches("atelier/*", "atelier/forge"));
        assert!(address_matches("atelier/*", "atelier/"));
        assert!(!address_matches("atelier/*", "maison/atelier/x"));
        assert!(address_matches("*", "n'importe où"));
        assert!(address_matches("*/forge", "atelier/forge"));
        assert!(address_matches("a*c*e", "abcde"));
        assert!(!address_matches("a*c*e", "abde"));
        assert!(!address_matches("ab*ba", "aba"));
    }

    #[test]
    fn an_address_filter_only_lets_matching_parcels_through() {
        let addresses: AddressOf =
            Arc::new(|s| (s.item == "test:colis").then(|| format!("quai/{}", s.damage)));
        let stack = |item: &str, damage| ItemStack {
            item: item.to_string(),
            count: 1,
            damage,
        };
        let passes = |filter, s: &ItemStack| filter_passes(filter, s, Some(&addresses));
        assert!(passes(None, &stack("core:stone", 0)));
        assert!(passes(Some("core:stone"), &stack("core:stone", 0)));
        assert!(!passes(Some("core:stone"), &stack("test:colis", 1)));
        assert!(passes(Some("@quai/*"), &stack("test:colis", 1)));
        assert!(!passes(Some("@quai/2"), &stack("test:colis", 1)));
        assert!(!passes(Some("@*"), &stack("core:stone", 0)));
    }

    #[test]
    fn addresses_are_trimmed_and_bounded() {
        assert_eq!(clean_address("  forge \n"), "forge");
        assert_eq!(clean_address(&"é".repeat(50)).chars().count(), ADDRESS_MAX);
    }
}
