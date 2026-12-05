//! Les blocs actifs (« machines ») : horloges, lampes, et ceux des mods.
//!
//! # Pourquoi pas une entité ECS par machine ?
//!
//! Une grosse construction peut compter des centaines de milliers de blocs actifs
//! (câbles, tapis, engrenages...). La plupart ne font rien la plupart du temps. Minecraft
//! ne les met donc pas dans une liste parcourue à chaque tick : un bloc actif a un petit
//! état rangé dans son chunk ([`BlockEntity`]), et il n'est réveillé que :
//! - par un **tick programmé** : « réveille-moi dans 10 ticks » (une file triée par date) ;
//! - par une **mise à jour de voisin** : un bloc qui change prévient ses 6 voisins.
//!
//! Le coût d'un tick est donc proportionnel au nombre de machines *qui travaillent*, pas
//! au nombre de machines qui existent. Les machines tournent à 20 ticks par seconde, comme
//! dans Minecraft : assez pour un mécanisme, et 3 fois moins de travail que la physique.
//!
//! # Par lots
//!
//! Un comportement reçoit *toutes* ses machines à réveiller d'un coup (une liste de
//! positions), pas une par une. Pour un mod en WebAssembly, chaque appel du jeu vers le
//! script a un coût fixe : 10 000 appels coûtent bien plus qu'un appel avec 10 000 positions.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use glam::{IVec3, Vec3};

use std::sync::Arc;

use crate::block::BlockId;
use crate::chunk::BlockEntity;
use crate::chunk::CHUNK_SIZE;
use crate::grid::{BlockAccess, GridId, GridPos, Grids};
use crate::registry::BlockRegistry;
use crate::streaming::ChunkStreamer;
use crate::tech::belt::{belt_load, belt_put};
use crate::tech::capabilities::ItemStack;
use crate::tech::networks::take_slot;
use crate::world::World;
use crate::worldgen::plants;

pub const MACHINE_TICKS_PER_SECOND: u32 = 20;
/// La puissance maximale d'un signal, comme la redstone.
pub const MAX_POWER: u8 = 15;

pub(crate) const NEIGHBOURS: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];

/// La pile réellement déplacée et les deux inventaires concernés.
pub struct ItemTransfer {
    pub source: GridPos,
    pub target: GridPos,
    pub item: ItemStack,
}

/// Un effet visuel déclenché par le travail d’un atelier. Tous les points sont dans le monde.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum WorkshopEffect {
    Spray {
        at: Vec3,
        right: Vec3,
        forward: Vec3,
        tint: [f32; 4],
        mist: bool,
    },
    Arc {
        from: Vec3,
        to: Vec3,
    },
    Charge {
        from: Vec3,
        to: Vec3,
    },
    Air {
        from: Vec3,
        to: Vec3,
        kind: WorkshopAir,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum WorkshopAir {
    Frost,
    Grit,
    Dye([f32; 3]),
}

impl WorkshopEffect {
    pub fn origin(self) -> Vec3 {
        match self {
            Self::Spray { at, .. } => at,
            Self::Arc { from, .. } | Self::Charge { from, .. } | Self::Air { from, .. } => from,
        }
    }
}

/// Ce qu'une machine demande au jeu, et que le moteur ne sait pas faire lui-même.
#[derive(Debug, Clone, PartialEq)]
pub enum MachineAction {
    /// Donner des objets au joueur.
    GiveItem {
        block: BlockId,
        count: u32,
    },
    /// Une machine casse ce bloc du monde (`break_block`) : s'il est toujours là, le jeu le
    /// retire et lâche son butin au milieu de la case `drops_at`.
    MineBlock {
        pos: IVec3,
        block: BlockId,
        drops_at: IVec3,
    },
    /// Une machine récolte cette plante mûre (`harvest_block`) : replantée ou cueillie, son
    /// butin lâché au milieu de la case `drops_at`.
    Harvest {
        pos: IVec3,
        block: BlockId,
        drops_at: IVec3,
    },
    /// Une machine pose en `pos` le bloc (ou la plante) de la case `slot` de son inventaire
    /// (`place_block`), en regardant vers `look`.
    PlaceFrom {
        machine: IVec3,
        slot: usize,
        pos: IVec3,
        look: IVec3,
    },
    /// Une machine se sert de l'objet de la case `slot` de son inventaire comme un joueur
    /// (`use_item`), en regardant la case `pos` dans la direction `look`.
    UseFrom {
        machine: IVec3,
        slot: usize,
        pos: IVec3,
        look: IVec3,
    },
    /// Un arroseur répand la potion `potion` sur les joueurs qui sont sous lui.
    Mist {
        pos: IVec3,
        potion: String,
        tint: [f32; 4],
    },
    Workshop(WorkshopEffect),
    /// Une bobine chargée cherche une créature à foudroyer autour de `pos`.
    Arc {
        pos: IVec3,
    },
    /// Le joueur du clic échange ce qu'il tient avec la case `slot` de ce bloc
    /// (`exchange_held`) : les piles passent entières, usure comprise.
    ExchangeHeld {
        pos: IVec3,
        slot: usize,
    },
    /// Un actionneur tourne : le jeu met en marche sa structure, si elle peut bouger.
    Actuate {
        pos: IVec3,
    },
    /// Cheviller (ou décheviller) tous les blocs voisins d'une boîte (`peg_blocks`).
    PegBox {
        a: IVec3,
        b: IVec3,
    },
    /// Une machine ramasse des exemplaires d'un objet au sol (`take_ground_items`).
    TakeDrop {
        drop: u64,
        count: u32,
    },
    /// Un bloc que le jeu suit (rail, gare, sémaphore, emballeuse, magasinier...) a été posé ou a
    /// un voisin qui change : le jeu relit ce coin.
    Watched {
        pos: IVec3,
    },
    /// Un bâtisseur qui tourne est prêt à poser son bloc suivant.
    Build {
        pos: IVec3,
    },
    /// Ouvrir (ou mettre à jour) le menu d'une machine de mod : `data` est le menu encodé par
    /// le SDK, lu et vérifié par le jeu.
    ShowMenu {
        mod_id: String,
        at: GridPos,
        data: Vec<u8>,
    },
    /// Ordres d'un script à une de ses créatures à comportement (voir `engine_mods::mobs`) ; le
    /// jeu ne les applique qu'aux créatures du lot qu'il vient de confier au script.
    MobMove {
        mob: u32,
        dx: f32,
        dz: f32,
        speed: f32,
    },
    /// Aller à ce point en cherchant son chemin (jusqu'au prochain ordre).
    MobMoveTo {
        mob: u32,
        x: f32,
        y: f32,
        z: f32,
        speed: f32,
    },
    MobJump {
        mob: u32,
    },
    MobAttack {
        mob: u32,
        damage: f32,
    },
    MobState {
        mob: u32,
        value: u32,
    },
    /// Un son à un endroit du monde, pour les joueurs proches.
    PlaySound {
        key: String,
        position: Vec3,
    },
    /// Le joueur : de la vie, une téléportation, un effet (voir `engine_mods::player`).
    PlayerHeal {
        amount: f32,
    },
    PlayerTeleport {
        position: Vec3,
    },
    PlayerEffect {
        name: String,
        seconds: f32,
        power: f32,
    },
    /// Blesser le joueur (l'armure compte).
    PlayerHurt {
        amount: f32,
    },
    /// Un signal de quête d'un mod (`quest_signal`) : l'identifiant est déjà complet
    /// (`mod:nom`).
    QuestSignal {
        id: String,
    },
    /// Une ligne dans la console du joueur.
    Say {
        text: String,
    },
    /// Retirer des exemplaires de l'objet tenu en main.
    ConsumeHeld {
        count: u32,
    },
    /// Blesser les créatures autour d'un point.
    HurtArea {
        center: Vec3,
        radius: f32,
        damage: f32,
    },
    /// Le souffle d'une explosion (un tonnelet de poudre) : des blocs sautent, les
    /// créatures et les joueurs proches sont blessés.
    Explode {
        center: Vec3,
        radius: f32,
        damage: f32,
    },
    /// Une jauge de mod à l'écran (`fraction` de 0 à 1).
    HudBar {
        mod_id: String,
        id: u32,
        fraction: f32,
        color: [f32; 3],
        label: String,
    },
    HudClear {
        mod_id: String,
        id: u32,
    },
    /// Faire passer le joueur dans une dimension (`mon_mod:ma_dimension`).
    Travel {
        dimension: String,
    },
    /// Afficher (ou mettre à jour) la page d'options du mod.
    ShowOptions {
        mod_id: String,
        data: Vec<u8>,
    },
    /// Fermer le menu de ce mod.
    CloseMenu {
        mod_id: String,
    },
    /// Faire apparaître une créature (identifiant texte, comme `core:pig`).
    /// Donner des objets (pas forcément des blocs) au joueur.
    GiveStack {
        item: crate::items::ItemId,
        count: u32,
    },
    SpawnEntity {
        kind: String,
        position: Vec3,
    },
    /// Laisser tomber des objets au sol à cette position du monde (le contenu d'un bloc
    /// remplacé par un script).
    DropStack {
        pos: IVec3,
        item: String,
        count: u32,
        damage: u32,
    },
    /// Un bloc a été cassé par une machine (pour les événements du jeu).
    BlockBroken {
        pos: IVec3,
        block: BlockId,
    },
    Log(String),
}

/// Le comportement d'un type de bloc actif.
///
/// Toutes les méthodes ont une version par défaut qui ne fait rien : un comportement
/// n'écrit que ce qui l'intéresse. Un trait avec des méthodes par défaut ressemble à une
/// classe abstraite en C#, sans héritage de données.
///
/// Les machines sont désignées par un [`GridPos`] (une grille, une position dedans) :
/// le même comportement marche dans le monde et, plus tard, sur une structure mobile.
pub trait BlockBehavior {
    /// Le bloc vient d'être posé : créer son état, programmer son premier tick...
    fn placed(&self, _ctx: &mut MachineContext, _positions: &[GridPos]) {}
    /// Son chunk vient d'être rechargé (les ticks programmés ne sont pas sauvegardés).
    fn loaded(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        self.placed(ctx, positions);
    }
    /// Un de ses voisins a changé.
    fn neighbor_changed(&self, _ctx: &mut MachineContext, _positions: &[GridPos]) {}
    /// Son tick programmé est arrivé.
    fn scheduled_tick(&self, _ctx: &mut MachineContext, _positions: &[GridPos]) {}
    /// Son réseau de rotation vient de changer sa vitesse. Par défaut, un tick au suivant.
    fn speed_changed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.schedule(at, 1);
        }
    }
    /// Un « tick aléatoire » : le bloc a été tiré au sort (voir [`Machines::run_random_ticks`]).
    /// Pour ce qui évolue lentement et sans prévenir : l'herbe, les pousses, les feuilles.
    fn random_tick(&self, _ctx: &mut MachineContext, _positions: &[GridPos]) {}
    /// Le joueur clique dessus (levier, bouton, répéteur). `true` si le clic est pris en compte.
    fn used(&self, _ctx: &mut MachineContext, _at: GridPos) -> bool {
        false
    }
}

/// Les ticks programmés et les voisins à prévenir.
#[derive(Debug, Default)]
pub struct Scheduler {
    tick: u64,
    /// `Reverse` : `BinaryHeap` sort le plus grand d'abord ; on veut la date la plus proche.
    /// Le numéro de séquence garde l'ordre d'arrivée entre deux ticks à la même date.
    queue: BinaryHeap<Reverse<(u64, u64, GridPos)>>,
    sequence: u64,
    /// Une position n'a qu'un tick en attente à la fois (comme dans Minecraft) : le numéro de
    /// séquence de celui qui compte. Un tick reporté laisse dans la file une entrée périmée.
    scheduled: HashMap<GridPos, u64>,
    /// Les blocs dont un voisin a changé, à prévenir au prochain tick.
    neighbors: Vec<GridPos>,
    /// L'état du générateur pseudo-aléatoire des ticks aléatoires et des comportements.
    random_state: u64,
    /// Les conduits dont le réseau est à reconstruire (voir `tech/networks.rs`).
    network_dirty: Vec<GridPos>,
}

impl Scheduler {
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// Programme un tick, sauf si la position en attend déjà un.
    pub fn schedule(&mut self, at: GridPos, delay: u32) {
        if !self.scheduled.contains_key(&at) {
            self.reschedule(at, delay);
        }
    }

    /// Programme un tick à la place de celui que la position attendait, s'il y en avait un.
    pub fn reschedule(&mut self, at: GridPos, delay: u32) {
        self.sequence += 1;
        self.scheduled.insert(at, self.sequence);
        let when = self.tick + delay.max(1) as u64;
        self.queue.push(Reverse((when, self.sequence, at)));
    }

    pub fn pending(&self) -> usize {
        self.scheduled.len()
    }

    /// Un nombre pseudo-aléatoire (splitmix64).
    pub fn random(&mut self) -> u64 {
        self.random_state = self.random_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.random_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// Ce qu'un comportement peut faire pendant un tick.
///
/// Les grilles sont partagées (`RefCell`) et empruntées juste le temps de chaque
/// opération : un comportement scripté (mod WebAssembly) doit pouvoir rendre la main au
/// script, qui rappelle alors le jeu (« quel bloc est là ? ») ; ces fonctions du jeu
/// empruntent à leur tour la grille. Un `&mut` tenu pendant tout le tick l'interdirait.
pub struct MachineContext<'a> {
    pub grids: Grids<'a>,
    scheduler: &'a mut Scheduler,
    /// Les blocs ayant un comportement : seuls eux ont besoin d'être prévenus.
    active_blocks: &'a HashSet<BlockId>,
    /// Les règles de rangement des objets (ports, recettes), partagées avec les réseaux.
    transport: &'a crate::tech::networks::Networks,
    /// L'adresse d'un colis, si le jeu l'a donnée (filtres des trémies et des tunnels).
    addresses: Option<&'a crate::tech::parcels::AddressOf>,
    scribe: Option<&'a crate::tech::processor::lore::ScribeRef>,
    pub actions: &'a mut Vec<MachineAction>,
}

impl MachineContext<'_> {
    pub fn tick(&self) -> u64 {
        self.scheduler.tick
    }

    pub fn registry(&self) -> Option<Arc<BlockRegistry>> {
        Some(self.grids.get(GridId::WORLD)?.borrow().registry().clone())
    }

    pub fn block(&self, at: GridPos) -> BlockId {
        self.grids.block(at)
    }

    /// Change un bloc (remaillé en tâche de fond) et prévient ses voisins.
    pub fn set_block(&mut self, at: GridPos, block: BlockId) -> bool {
        let done = self
            .grids
            .get(at.grid)
            .is_some_and(|g| g.borrow_mut().set_block(at.pos, block));
        if done {
            self.notify_neighbors(at);
            self.mark_network_dirty(at);
        }
        done
    }

    /// Range une pile dans le bloc `at`, comme le ferait un tube ; renvoie le nombre pris.
    pub fn insert_item(
        &mut self,
        at: GridPos,
        stack: &crate::tech::capabilities::ItemStack,
    ) -> u32 {
        self.grids.get(at.grid).map_or(0, |g| {
            self.transport
                .insert_item(&mut *g.borrow_mut(), at.pos, stack)
        })
    }

    /// La fonction qui donne l'adresse d'un colis (une copie : elle sert pendant qu'on écrit).
    pub fn addresses(&self) -> Option<crate::tech::parcels::AddressOf> {
        self.addresses.cloned()
    }

    /// Ce que le jeu sait écrire sur un objet (une copie, comme les adresses).
    pub fn scribe(&self) -> Option<crate::tech::processor::lore::ScribeRef> {
        self.scribe.cloned()
    }

    /// Prend dans le bloc `at` au plus `max` objets d'une pile que `wanted` accepte.
    pub fn extract_item(
        &mut self,
        at: GridPos,
        max: u32,
        wanted: impl Fn(&crate::tech::capabilities::ItemStack) -> bool,
    ) -> Option<crate::tech::capabilities::ItemStack> {
        let mut grid = self.grids.get(at.grid)?.borrow_mut();
        self.transport.extract_item(&mut *grid, at.pos, max, wanted)
    }

    /// Déplace au plus `max` objets d'une pile : la première qu'un bloc de `from` donne et qu'un
    /// bloc de `to` accepte, selon les règles des tubes. Une courroie ne reçoit que si elle est
    /// libre. Renvoie le nombre d'objets déplacés.
    pub fn move_items(&mut self, from: &[GridPos], to: &[GridPos], max: u32) -> u32 {
        self.transfer_items(from, to, max)
            .map_or(0, |event| event.item.count)
    }

    fn transfer_items(
        &mut self,
        from: &[GridPos],
        to: &[GridPos],
        max: u32,
    ) -> Option<ItemTransfer> {
        let registry = self.registry()?;
        let belt = |ctx: &Self, at: GridPos| {
            registry.def(ctx.block(at)).behavior.as_deref() == Some(crate::tech::belt::BELT)
        };
        for &source in from {
            let Some(grid) = self.grids.get(source.grid) else {
                continue;
            };
            let offered = self.transport.offered(&*grid.borrow(), source.pos);
            for (slot, stack) in offered {
                for &target in to.iter().filter(|&&t| t != source) {
                    let Some(grid) = self.grids.get(target.grid) else {
                        continue;
                    };
                    let wanted = ItemStack {
                        count: stack.count.min(max),
                        ..stack.clone()
                    };
                    let on_belt = belt(self, target);
                    let room = if !on_belt {
                        self.transport
                            .room_for(&*grid.borrow(), target.pos, &wanted)
                    } else if self.grids.read(target, |e| belt_load(e).is_none()) != Some(false) {
                        wanted.count
                    } else {
                        0
                    };
                    if room == 0 {
                        continue;
                    }
                    let Some(source_grid) = self.grids.get(source.grid) else {
                        continue;
                    };
                    let Some(taken) =
                        take_slot(&mut *source_grid.borrow_mut(), source.pos, slot, room)
                    else {
                        continue;
                    };
                    let item = taken.clone();
                    if on_belt {
                        self.grids
                            .write_or_create(target, |e| belt_put(e, taken).is_ok());
                    } else {
                        self.insert_item(target, &taken);
                    }
                    // Les machines endormies ont de nouveau de quoi faire, ou de la place.
                    self.schedule(source, 1);
                    self.reschedule(target, 1);
                    return Some(ItemTransfer {
                        source,
                        target,
                        item,
                    });
                }
            }
        }
        None
    }

    /// Une copie de l'état actif du bloc (la grille n'est empruntée que le temps de copier).
    pub fn block_entity(&self, at: GridPos) -> Option<BlockEntity> {
        self.grids.read(at, Clone::clone)
    }

    /// Modifie l'état actif du bloc avec `f` ; renvoie ce que `f` renvoie (ou `None` si
    /// le bloc n'a pas d'état). Une closure plutôt qu'un `&mut BlockEntity` : la référence
    /// ne peut pas survivre à l'emprunt du `RefCell`, la closure, si.
    pub fn with_block_entity<R>(
        &mut self,
        at: GridPos,
        f: impl FnOnce(&mut BlockEntity) -> R,
    ) -> Option<R> {
        self.grids.write(at, f)
    }

    /// Crée l'état actif d'un bloc s'il n'en a pas encore.
    pub fn ensure_block_entity(&mut self, at: GridPos) -> bool {
        self.grids.write_or_create(at, |_| ()).is_some()
    }

    pub fn schedule(&mut self, at: GridPos, delay: u32) {
        self.scheduler.schedule(at, delay);
    }

    /// Comme [`MachineContext::schedule`], mais remplace le tick déjà attendu.
    pub fn reschedule(&mut self, at: GridPos, delay: u32) {
        self.scheduler.reschedule(at, delay);
    }

    /// Un conduit vient d'apparaître ou son voisinage a changé : son réseau sera reconstruit.
    pub fn mark_network_dirty(&mut self, at: GridPos) {
        self.scheduler.network_dirty.push(at);
    }

    /// Prévient les voisins actifs de `at` qu'ils ont peut-être quelque chose à faire
    /// (au prochain tick). À appeler quand un bloc ou sa puissance change.
    pub fn notify_neighbors(&mut self, at: GridPos) {
        let Some(grid) = self.grids.get(at.grid) else {
            return;
        };
        let grid = grid.borrow();
        for offset in NEIGHBOURS {
            let neighbor = at.offset(offset);
            // On ne note que les voisins qui ont un comportement : dans une grande
            // construction, la plupart des voisins sont de l'air ou de la pierre.
            if self.active_blocks.contains(&grid.block(neighbor.pos)) {
                self.scheduler.neighbors.push(neighbor);
            }
        }
    }

    /// Le bloc en `at` est-il un rail ?
    pub fn block_is_rail(&self, at: GridPos) -> bool {
        self.grids.get(at.grid).is_some_and(|g| {
            let g = g.borrow();
            g.registry().def(g.block(at.pos)).rail.is_some()
        })
    }

    /// Prévient les rails voisins en diagonale (un cran plus haut ou plus bas) : leur forme
    /// dépend de ce bloc, mais `notify_neighbors` ne leur parle pas.
    pub(crate) fn notify_rail_ring(&mut self, at: GridPos) {
        let Some(grid) = self.grids.get(at.grid) else {
            return;
        };
        let grid = grid.borrow();
        for side in crate::motion::rails::SIDES {
            for k in [-1, 1] {
                let next = at.offset(side + IVec3::Y * k);
                if grid.registry().def(grid.block(next.pos)).rail.is_some() {
                    self.scheduler.neighbors.push(next);
                }
            }
        }
    }

    /// La puissance émise par le bloc (0 s'il n'est pas actif).
    pub fn power(&self, at: GridPos) -> u8 {
        self.grids.read(at, |e| e.power).unwrap_or(0)
    }

    /// La plus forte puissance reçue de ses 6 voisins.
    pub fn received_power(&self, at: GridPos) -> u8 {
        self.grids
            .get(at.grid)
            .map_or(0, |g| received_power(&*g.borrow(), at.pos))
    }

    pub fn act(&mut self, action: MachineAction) {
        self.actions.push(action);
    }

    /// Un nombre pseudo-aléatoire.
    pub fn random(&mut self) -> u64 {
        self.scheduler.random()
    }

    /// Vrai une fois sur `n`, au hasard.
    pub fn chance(&mut self, n: u64) -> bool {
        self.random().is_multiple_of(n.max(1))
    }
}

/// Le bilan d'un tick, pour les mesures.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TickReport {
    pub scheduled: usize,
    pub neighbor_updates: usize,
    pub duration: Duration,
}

/// Tous les comportements, et l'ordonnanceur.
#[derive(Default)]
pub struct Machines {
    /// `Rc<dyn BlockBehavior>` : un objet trait partagé (un même comportement sert à
    /// plusieurs blocs, comme la lampe éteinte et allumée).
    behaviors: HashMap<BlockId, Rc<dyn BlockBehavior>>,
    active_blocks: HashSet<BlockId>,
    /// Les blocs qui reçoivent des ticks aléatoires, par numéro (un tableau : on le
    /// consulte pour chaque bloc tiré au sort, il faut que ce soit instantané).
    random_blocks: Vec<bool>,
    scheduler: Scheduler,
    /// Les réseaux de câbles, de tuyaux et d'arbres.
    networks: crate::tech::networks::Networks,
    kinetics: crate::tech::kinetics::Kinetics,
    /// L'adresse d'un colis, donnée par le jeu.
    addresses: Option<crate::tech::parcels::AddressOf>,
    scribe: Option<crate::tech::processor::lore::ScribeRef>,
}

impl Machines {
    pub fn new() -> Self {
        Self::default()
    }

    /// Les comportements natifs (`core:clock`, `core:lamp`) des blocs qui les demandent.
    pub fn with_natives(registry: &BlockRegistry) -> Self {
        let mut machines = Self::new();
        let clock: Rc<dyn BlockBehavior> = Rc::new(Clock);
        let lamp: Rc<dyn BlockBehavior> = Rc::new(Lamp::new(registry));
        let grass: Option<Rc<dyn BlockBehavior>> =
            plants::Grass::new(registry).map(|g| Rc::new(g) as _);
        let leaves: Rc<dyn BlockBehavior> = Rc::new(plants::Leaves::new(registry));
        let sapling: Option<Rc<dyn BlockBehavior>> =
            plants::Sapling::new(registry).map(|s| Rc::new(s) as _);
        machines.networks = crate::tech::networks::Networks::new(registry);
        machines.kinetics = crate::tech::kinetics::Kinetics::new(registry);
        let circuits = crate::tech::circuits::natives(registry);
        let switched: Rc<dyn BlockBehavior> = Rc::new(crate::tech::kinetics::comfort::Switched);
        let spring: Rc<dyn BlockBehavior> = Rc::new(crate::tech::kinetics::comfort::Spring);
        let air = Rc::new(crate::tech::circuits::radio::Air::default());
        let transmitter: Rc<dyn BlockBehavior> =
            Rc::new(crate::tech::circuits::radio::Transmitter(air.clone()));
        let receiver: Rc<dyn BlockBehavior> = Rc::new(crate::tech::circuits::radio::Receiver(air));
        let conduit: Rc<dyn BlockBehavior> = Rc::new(crate::tech::networks::Conduit);
        let tech = crate::tech::natives(registry);
        let belt: Rc<dyn BlockBehavior> = Rc::new(crate::tech::belt::Belt::new(registry));
        let movers: Rc<dyn BlockBehavior> = Rc::new(crate::tech::funnel::Movers::new(registry));
        let depot: Rc<dyn BlockBehavior> = Rc::new(crate::tech::belt::Depot);
        let farmland: Option<Rc<dyn BlockBehavior>> =
            crate::blocks::farming::Farmland::new(registry).map(|f| Rc::new(f) as _);
        let crop: Rc<dyn BlockBehavior> = Rc::new(crate::blocks::farming::Crop);
        let berry_bush: Rc<dyn BlockBehavior> = Rc::new(crate::blocks::farming::BerryBush);
        let rail: Rc<dyn BlockBehavior> = Rc::new(crate::motion::rails::RailBehavior);
        let rail_side: Rc<dyn BlockBehavior> = Rc::new(crate::motion::rails::RailSide);
        let powered_side: Rc<dyn BlockBehavior> = Rc::new(crate::motion::rails::PoweredSide);
        let parcels: Rc<dyn BlockBehavior> = Rc::new(crate::tech::parcels::Depots::new(registry));
        let actuator: Rc<dyn BlockBehavior> = Rc::new(crate::motion::drive::Actuator);
        let builder: Rc<dyn BlockBehavior> = Rc::new(crate::tech::blueprint::Builder);
        // Un moulin essaie de partir chaque seconde ; un chariot de portique, deux fois.
        let starter = |every, stopped_by_power| -> Rc<dyn BlockBehavior> {
            Rc::new(crate::motion::drive::Starter {
                every,
                stopped_by_power,
            })
        };
        let (windmill, gantry) = (starter(20, true), starter(10, false));
        for (id, def) in registry.iter() {
            // Un vérin (`motion:`) : il réveille le jeu quand sa rotation tourne.
            if def.motion.as_ref().is_some_and(|m| m.is_actuator()) {
                let moves = match def.motion.as_deref() {
                    Some(crate::motion::drive::MotionDef::Windmill) => &windmill,
                    Some(crate::motion::drive::MotionDef::Gantry) => &gantry,
                    _ => &actuator,
                };
                machines.register(id, moves.clone());
                continue;
            }
            // Un rail (`rail:` dans blocs.ron) : sa forme suit ses voisins.
            if def.rail.is_some() {
                machines.register(id, rail.clone());
                continue;
            }
            // Un conduit déclaré par un mod (`conduit: Kinetic`), ou une pièce de transmission sans
            // script : le même comportement.
            if def.conduit.is_some() || (def.kinetic.is_some() && def.behavior.is_none()) {
                machines.register(id, conduit.clone());
                continue;
            }
            match def.behavior.as_deref() {
                Some("core:cable" | "core:pipe" | "core:shaft") => {
                    machines.register(id, conduit.clone())
                }
                Some(name) if tech.iter().any(|(n, _)| *n == name) => {
                    if let Some((_, behavior)) = tech.iter().find(|(n, _)| *n == name) {
                        machines.register(id, behavior.clone());
                    }
                }
                Some(name) if circuits.iter().any(|(n, _)| *n == name) => {
                    if let Some((_, behavior)) = circuits.iter().find(|(n, _)| *n == name) {
                        machines.register(id, behavior.clone());
                    }
                }
                Some(crate::tech::belt::BELT) => machines.register(id, belt.clone()),
                Some(crate::tech::belt::DEPOT) => machines.register(id, depot.clone()),
                Some(crate::tech::funnel::FUNNEL | crate::tech::funnel::CHUTE) => {
                    machines.register(id, movers.clone())
                }
                Some(
                    crate::motion::rail_atlas::STATION
                    | crate::motion::rail_atlas::SEMAPHORE
                    | crate::motion::track::atlas::HALT
                    | crate::motion::track::atlas::SIGNAL,
                ) => machines.register(id, rail_side.clone()),
                Some(
                    crate::motion::track::TRACK_SWITCH
                    | crate::motion::track::car::turntable::TURNTABLE,
                ) => machines.register(id, powered_side.clone()),
                Some(
                    crate::tech::parcels::PACKER
                    | crate::tech::parcels::UNPACKER
                    | crate::tech::parcels::MAILBOX
                    | crate::tech::parcels::STOCKKEEPER
                    | crate::tech::parcels::ORDER_DESK
                    | crate::tech::parcels::RESTOCK_GAUGE,
                ) => machines.register(id, parcels.clone()),
                Some(crate::tech::blueprint::BUILDER) => machines.register(id, builder.clone()),
                Some("core:crop") => machines.register_random(id, crop.clone()),
                Some(crate::blocks::farming::BERRY_BUSH) => {
                    machines.register_random(id, berry_bush.clone())
                }
                Some("core:farmland") => {
                    if let Some(farmland) = &farmland {
                        machines.register_random(id, farmland.clone());
                    }
                }
                Some(crate::tech::kinetics::comfort::SWITCHED) => {
                    machines.register(id, switched.clone())
                }
                Some(crate::tech::kinetics::comfort::SPRING) => {
                    machines.register(id, spring.clone())
                }
                Some(crate::tech::circuits::radio::TRANSMITTER) => {
                    machines.register(id, transmitter.clone())
                }
                Some(crate::tech::circuits::radio::RECEIVER) => {
                    machines.register(id, receiver.clone())
                }
                Some("core:clock") => machines.register(id, clock.clone()),
                Some("core:lamp") => machines.register(id, lamp.clone()),
                Some("core:grass") => {
                    if let Some(grass) = &grass {
                        machines.register_random(id, grass.clone());
                    }
                }
                Some("core:leaves") => machines.register_random(id, leaves.clone()),
                Some("core:sapling") => {
                    if let Some(sapling) = &sapling {
                        machines.register_random(id, sapling.clone());
                    }
                }
                _ => {}
            }
        }
        machines
    }

    pub fn register(&mut self, block: BlockId, behavior: Rc<dyn BlockBehavior>) {
        self.behaviors.insert(block, behavior);
        self.active_blocks.insert(block);
    }

    /// Un comportement qui ne réagit qu'aux ticks aléatoires : le bloc n'est pas
    /// « actif » (ses voisins ne le préviennent pas), il est seulement tiré au sort.
    pub fn register_random(&mut self, block: BlockId, behavior: Rc<dyn BlockBehavior>) {
        self.behaviors.insert(block, behavior);
        let i = block.0 as usize;
        if self.random_blocks.len() <= i {
            self.random_blocks.resize(i + 1, false);
        }
        self.random_blocks[i] = true;
    }

    fn is_random(&self, block: BlockId) -> bool {
        self.random_blocks
            .get(block.0 as usize)
            .copied()
            .unwrap_or(false)
    }

    /// Les ticks aléatoires, comme dans le genre : à chaque tick, dans chaque chunk à
    /// moins de `radius` chunks (horizontalement) de `center`, on tire `per_chunk` blocs
    /// au hasard ; ceux qui ont un comportement aléatoire sont réveillés. Un bloc donné
    /// est donc réveillé en moyenne toutes les 32 768 / `per_chunk` ticks (environ 70 s
    /// pour 24) : l'herbe s'étend, les pousses grandissent, lentement et sans liste à tenir.
    /// Renvoie le nombre de blocs réveillés.
    pub fn run_random_ticks(
        &mut self,
        world: &RefCell<ChunkStreamer>,
        center: IVec3,
        radius: i32,
        per_chunk: u32,
        actions: &mut Vec<MachineAction>,
    ) -> usize {
        let _span = engine_trace::span("ticks aléatoires");
        if !self.random_blocks.contains(&true) {
            return 0;
        }
        let mut picked: Vec<(BlockId, GridPos)> = Vec::new();
        {
            let streamer = world.borrow();
            let size = CHUNK_SIZE as u64;
            for cx in center.x - radius..=center.x + radius {
                for cz in center.z - radius..=center.z + radius {
                    for cy in streamer.world().vertical() {
                        let pos = IVec3::new(cx, cy, cz);
                        let Some(chunk) = streamer.world().chunk(pos) else {
                            continue;
                        };
                        let origin = World::chunk_origin(pos);
                        for _ in 0..per_chunk {
                            let r = self.scheduler.random();
                            let (x, y, z) = (r % size, (r >> 8) % size, (r >> 16) % size);
                            let block = chunk.get(x as usize, y as usize, z as usize);
                            if self.is_random(block) {
                                let p = origin + IVec3::new(x as i32, y as i32, z as i32);
                                picked.push((block, GridPos::world(p)));
                            }
                        }
                    }
                }
            }
        }
        let count = picked.len();
        // Par comportement, en un lot (comme les autres réveils).
        picked.sort_by_key(|(b, p)| (b.0, p.key()));
        let grids = Grids::new(world);
        let mut start = 0;
        while start < count {
            let block = picked[start].0;
            let end = start
                + picked[start..]
                    .iter()
                    .take_while(|(b, _)| *b == block)
                    .count();
            let list: Vec<GridPos> = picked[start..end].iter().map(|(_, p)| *p).collect();
            if let Some(behavior) = self.behaviors.get(&block).cloned() {
                let mut ctx = self.context(grids, actions);
                behavior.random_tick(&mut ctx, &list);
            }
            start = end;
        }
        count
    }

    /// Des blocs actifs d'une grille viennent d'apparaître (une structure qu'on assemble, ou
    /// qu'on recharge) : ils démarrent comme après un chargement de chunk.
    pub fn grid_blocks_loaded(
        &mut self,
        grids: Grids,
        positions: &[GridPos],
        actions: &mut Vec<MachineAction>,
    ) {
        self.mark_kinetics(grids, positions.iter().copied());
        for (behavior, list) in self.group(grids, positions.iter().copied()) {
            let mut ctx = self.context(grids, actions);
            behavior.loaded(&mut ctx, &list);
        }
    }

    /// [`MachineContext::move_items`] hors d'un tick : le jeu charge ainsi une voiture à quai.
    pub fn move_items(
        &mut self,
        grids: Grids,
        from: &[GridPos],
        to: &[GridPos],
        max: u32,
        actions: &mut Vec<MachineAction>,
    ) -> u32 {
        self.context(grids, actions).move_items(from, to, max)
    }

    /// Transfert hors tick avec la provenance et la destination, pour le dessin à quai.
    pub fn transfer_items(
        &mut self,
        grids: Grids,
        from: &[GridPos],
        to: &[GridPos],
        max: u32,
        actions: &mut Vec<MachineAction>,
    ) -> Option<ItemTransfer> {
        self.context(grids, actions).transfer_items(from, to, max)
    }

    /// Le joueur clique sur le bloc `at` d'une grille quelconque. `true` si un comportement
    /// l'a pris en compte.
    pub fn use_grid_block(
        &mut self,
        grids: Grids,
        at: GridPos,
        actions: &mut Vec<MachineAction>,
    ) -> bool {
        let block = grids.block(at);
        let Some(behavior) = self.behaviors.get(&block).cloned() else {
            return false;
        };
        let mut ctx = self.context(grids, actions);
        behavior.used(&mut ctx, at)
    }

    /// Le joueur clique sur le bloc en `pos` (levier, bouton, répéteur). `true` si un
    /// comportement l'a pris en compte.
    pub fn use_block(
        &mut self,
        world: &RefCell<ChunkStreamer>,
        pos: IVec3,
        actions: &mut Vec<MachineAction>,
    ) -> bool {
        let grids = Grids::new(world);
        let at = GridPos::world(pos);
        let block = grids.block(at);
        let Some(behavior) = self.behaviors.get(&block).cloned() else {
            return false;
        };
        let mut ctx = self.context(grids, actions);
        behavior.used(&mut ctx, at)
    }

    /// Range une pile dans le bloc `pos` d'une grille, comme le ferait un tube ; renvoie le
    /// nombre pris.
    pub fn insert_item(
        &self,
        grid: &mut (impl BlockAccess + ?Sized),
        pos: IVec3,
        stack: &crate::tech::capabilities::ItemStack,
    ) -> u32 {
        self.networks.insert_item(grid, pos, stack)
    }

    /// Les réseaux de rotation (pour le jeu, l'inspecteur et les tests).
    pub fn kinetics(&self) -> &crate::tech::kinetics::Kinetics {
        &self.kinetics
    }

    /// Les chariots de portique partis avec leur charge : la poutre sous chacun et sa demande.
    pub fn set_moving_carriages(&mut self, moving: Vec<(GridPos, f32)>) {
        self.kinetics.set_moving_carriages(moving);
    }

    /// Les réseaux de conduits (pour les mesures, l'inspecteur et les tests).
    pub fn networks(&self) -> &crate::tech::networks::Networks {
        &self.networks
    }

    /// Vide les traces de dessin, sans toucher aux réserves des machines.
    pub fn take_visual_transfers(&mut self) -> Vec<crate::VisualTransfer> {
        self.networks.take_visual_transfers()
    }

    /// Les objets et les recettes de machines que connaissent les réseaux d'objets.
    pub fn set_item_rules(
        &mut self,
        items: std::sync::Arc<crate::items::ItemRegistry>,
        recipes: std::sync::Arc<crate::tech::crafting::MachineRecipes>,
    ) {
        self.networks.set_item_rules(items, recipes);
    }

    /// La fonction qui donne l'adresse d'un colis (voir `parcels.rs`).
    pub fn set_addresses(&mut self, addresses: crate::tech::parcels::AddressOf) {
        self.addresses = Some(addresses);
    }

    /// Ce qui lit et écrit les données des objets (voir `processor/lore.rs`).
    pub fn set_scribe(&mut self, scribe: crate::tech::processor::lore::ScribeRef) {
        self.scribe = Some(scribe);
    }

    pub fn set_fuels(&mut self, smelting: std::sync::Arc<crate::tech::crafting::Smelting>) {
        self.networks.set_fuels(smelting);
    }

    pub fn has_behavior(&self, block: BlockId) -> bool {
        self.active_blocks.contains(&block)
    }

    pub fn scheduler(&self) -> &Scheduler {
        &self.scheduler
    }

    /// Programme un tick (pour le jeu ou les tests).
    pub fn schedule(&mut self, at: GridPos, delay: u32) {
        self.scheduler.schedule(at, delay);
    }

    /// Le contenu d'une machine vient d'être changé de l'extérieur : un tick au suivant, même si
    /// elle en attendait un plus tard.
    pub fn wake(&mut self, at: GridPos) {
        self.scheduler.reschedule(at, 1);
    }

    /// Prévient les voisins actifs de `at` (au prochain tick), en dehors d'un tick :
    /// par exemple quand un mod change un bloc en réponse à un événement.
    pub fn notify_neighbors(&mut self, grids: Grids, at: GridPos) {
        let mut actions = Vec::new();
        self.context(grids, &mut actions).notify_neighbors(at);
    }

    /// Un bloc a été remplacé sans passer par [`MachineContext::set_block`] (par un script) :
    /// ses voisins sont prévenus et les réseaux qui le touchent sont à revoir.
    pub fn block_replaced(&mut self, grids: Grids, at: GridPos) {
        let mut actions = Vec::new();
        let mut ctx = self.context(grids, &mut actions);
        ctx.notify_neighbors(at);
        ctx.mark_network_dirty(at);
    }

    /// Change la puissance émise par un bloc actif (le détecteur de rail) et prévient ses voisins
    /// si elle a changé. `false` : rien n'a changé (ou le bloc n'a pas d'état).
    pub fn set_power(&mut self, grids: Grids, at: GridPos, power: u8) -> bool {
        let changed = grids
            .write(at, |e| {
                let changed = e.power != power;
                e.power = power;
                changed
            })
            .unwrap_or(false);
        if changed {
            let mut actions = Vec::new();
            self.context(grids, &mut actions).notify_neighbors(at);
        }
        changed
    }

    /// Un bloc du monde a changé (le joueur l'a posé ou cassé) : le nouveau bloc démarre
    /// s'il est actif, et les voisins sont prévenus.
    pub fn block_changed(
        &mut self,
        world: &RefCell<ChunkStreamer>,
        pos: IVec3,
        actions: &mut Vec<MachineAction>,
    ) {
        self.grid_block_changed(Grids::new(world), GridPos::world(pos), actions);
    }

    /// Un bloc d'une grille quelconque a changé.
    pub fn grid_block_changed(
        &mut self,
        grids: Grids,
        at: GridPos,
        actions: &mut Vec<MachineAction>,
    ) {
        let block = grids.block(at);
        let mut ctx = self.context(grids, actions);
        ctx.notify_neighbors(at);
        ctx.notify_rail_ring(at);
        // Une grande roue cassée change le réseau de sa voisine en diagonale, qui n'est pas
        // prévenue : la rotation regarde elle-même si ce bloc la concerne.
        ctx.mark_network_dirty(at);
        if let Some(behavior) = self.behaviors.get(&block).cloned() {
            let mut ctx = self.context(grids, actions);
            behavior.placed(&mut ctx, &[at]);
        }
    }

    /// Des chunks du monde contenant des blocs actifs viennent d'être chargés : on les relance.
    pub fn blocks_loaded(
        &mut self,
        world: &RefCell<ChunkStreamer>,
        positions: &[IVec3],
        actions: &mut Vec<MachineAction>,
    ) {
        let grids = Grids::new(world);
        self.mark_kinetics(grids, positions.iter().map(|&p| GridPos::world(p)));
        for (behavior, list) in self.group(grids, positions.iter().map(|&p| GridPos::world(p))) {
            let mut ctx = self.context(grids, actions);
            behavior.loaded(&mut ctx, &list);
        }
    }

    /// Les pièces de rotation qui viennent d'apparaître : leurs réseaux sont à construire.
    fn mark_kinetics(&mut self, grids: Grids, positions: impl Iterator<Item = GridPos>) {
        for at in positions {
            if self.kinetics.concerns(grids, at) {
                self.scheduler.network_dirty.push(at);
            }
        }
    }

    pub(crate) fn context<'a>(
        &'a mut self,
        grids: Grids<'a>,
        actions: &'a mut Vec<MachineAction>,
    ) -> MachineContext<'a> {
        MachineContext {
            grids,
            scheduler: &mut self.scheduler,
            active_blocks: &self.active_blocks,
            transport: &self.networks,
            addresses: self.addresses.as_ref(),
            scribe: self.scribe.as_ref(),
            actions,
        }
    }

    /// Regroupe des positions par comportement (une liste par comportement, dans un ordre
    /// stable : le résultat ne dépend pas de l'ordre d'une `HashMap`).
    fn group(
        &self,
        grids: Grids,
        positions: impl Iterator<Item = GridPos>,
    ) -> Vec<(Rc<dyn BlockBehavior>, Vec<GridPos>)> {
        let mut groups: Vec<(BlockId, Vec<GridPos>)> = Vec::new();
        // On garde l'emprunt de la grille d'une position à la suivante (le cas courant :
        // toutes dans le monde) plutôt que d'emprunter à chaque bloc.
        let mut current: Option<(GridId, std::cell::Ref<dyn BlockAccess>)> = None;
        for at in positions {
            if current.as_ref().is_none_or(|(id, _)| *id != at.grid) {
                current = grids.get(at.grid).map(|g| (at.grid, g.borrow()));
            }
            let Some((_, grid)) = &current else { continue };
            let block = grid.block(at.pos);
            if !self.active_blocks.contains(&block) {
                continue;
            }
            match groups.iter_mut().find(|(b, _)| *b == block) {
                Some((_, list)) => list.push(at),
                None => groups.push((block, vec![at])),
            }
        }
        groups.sort_by_key(|(b, _)| b.0);
        groups
            .into_iter()
            .filter_map(|(b, list)| Some((self.behaviors.get(&b)?.clone(), list)))
            .collect()
    }

    /// Un tick de machines dans le monde (à appeler 20 fois par seconde).
    pub fn run_tick(
        &mut self,
        world: &RefCell<ChunkStreamer>,
        actions: &mut Vec<MachineAction>,
    ) -> TickReport {
        self.run_grids_tick(Grids::new(world), actions)
    }

    /// Un tick de machines sur toutes les grilles.
    pub fn run_grids_tick(&mut self, grids: Grids, actions: &mut Vec<MachineAction>) -> TickReport {
        let _span = engine_trace::span("machines");
        let start = Instant::now();
        self.scheduler.tick += 1;
        let now = self.scheduler.tick;

        // 1. Les ticks programmés arrivés à échéance.
        let mut due = Vec::new();
        while let Some(Reverse((when, sequence, at))) = self.scheduler.queue.peek().copied() {
            if when > now {
                break;
            }
            self.scheduler.queue.pop();
            if self.scheduler.scheduled.get(&at) == Some(&sequence) {
                self.scheduler.scheduled.remove(&at);
                due.push(at);
            }
        }
        let scheduled = due.len();
        for (behavior, list) in self.group(grids, due.into_iter()) {
            let mut ctx = self.context(grids, actions);
            behavior.scheduled_tick(&mut ctx, &list);
        }

        // 2. Les voisins prévenus (au tick précédent ou pendant celui-ci). Ceux que ces
        //    réactions préviennent à leur tour attendront le tick suivant : pas de boucle
        //    infinie possible dans un même tick.
        let mut neighbors = std::mem::take(&mut self.scheduler.neighbors);
        neighbors.sort_unstable_by_key(|p| p.key());
        neighbors.dedup();
        let neighbor_updates = neighbors.len();
        for (behavior, list) in self.group(grids, neighbors.into_iter()) {
            let mut ctx = self.context(grids, actions);
            behavior.neighbor_changed(&mut ctx, &list);
        }

        // 3. Les réseaux : reconstruire ceux qui ont changé, puis un bilan par réseau. Les
        //    machines dont le contenu a bougé sont réveillées au tick suivant.
        let dirty = std::mem::take(&mut self.scheduler.network_dirty);
        if !dirty.is_empty() || !self.networks.is_empty() || !self.kinetics.is_empty() {
            let _span = engine_trace::span("réseaux");
            self.networks.rebuild(grids, &dirty);
            self.kinetics.rebuild(grids, &dirty);
            for at in self.networks.tick(grids) {
                if self.active_blocks.contains(&grids.block(at)) {
                    self.scheduler.schedule(at, 1);
                }
            }
            let turned = self.kinetics.tick(grids);
            for at in self.kinetics.take_tripped() {
                let mut ctx = self.context(grids, actions);
                let block = ctx.block(at);
                let next = ctx.registry().and_then(|r| {
                    let broken = r.def(block).kinetic.as_ref()?.fuse.clone()?;
                    crate::tech::kinetics::comfort::same_state(&r, block, &broken)
                });
                if let Some(next) = next {
                    ctx.set_block(at, next);
                }
            }
            for (behavior, list) in self.group(grids, turned.into_iter()) {
                let mut ctx = self.context(grids, actions);
                behavior.speed_changed(&mut ctx, &list);
            }
        }

        TickReport {
            scheduled,
            neighbor_updates,
            duration: start.elapsed(),
        }
    }
}

/// La plus forte puissance émise par les 6 voisins de `pos` dans la même grille.
pub fn received_power(grid: &(impl BlockAccess + ?Sized), pos: IVec3) -> u8 {
    NEIGHBOURS
        .iter()
        .map(|&o| crate::tech::circuits::power_toward(grid, pos + o, pos))
        .max()
        .unwrap_or(0)
}

/// L'horloge : sa puissance bascule entre 0 et 15 toutes les `période` ticks
/// (10 par défaut, soit 0,5 s). La période est le premier octet de `data`.
pub struct Clock;

impl Clock {
    pub const DEFAULT_PERIOD: u8 = 10;

    fn period(entity: Option<&BlockEntity>) -> u32 {
        entity
            .and_then(|e| e.data.first().copied())
            .unwrap_or(Self::DEFAULT_PERIOD)
            .max(1) as u32
    }
}

impl BlockBehavior for Clock {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &pos in positions {
            if ctx.ensure_block_entity(pos) {
                let period = Self::period(ctx.block_entity(pos).as_ref());
                ctx.schedule(pos, period);
            }
        }
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &pos in positions {
            let period = ctx.with_block_entity(pos, |entity| {
                entity.power = if entity.power > 0 { 0 } else { MAX_POWER };
                Self::period(Some(entity))
            });
            let Some(period) = period else { continue };
            ctx.notify_neighbors(pos);
            ctx.schedule(pos, period);
        }
    }
}

/// La lampe : allumée si un voisin émet de la puissance. Deux blocs (éteinte, allumée)
/// partagent ce comportement ; la lampe s'allume en changeant de bloc.
pub struct Lamp {
    off: BlockId,
    on: BlockId,
}

impl Lamp {
    pub fn new(registry: &BlockRegistry) -> Self {
        Self {
            off: registry.id("core:lamp").unwrap_or_default(),
            on: registry.id("core:lamp_lit").unwrap_or_default(),
        }
    }
}

impl BlockBehavior for Lamp {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        self.neighbor_changed(ctx, positions);
    }

    fn neighbor_changed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &pos in positions {
            let powered = ctx.received_power(pos) > 0;
            let wanted = if powered { self.on } else { self.off };
            if ctx.block(pos) != wanted {
                ctx.set_block(pos, wanted);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::streaming::{StreamingConfig, tests::pump_until_idle};
    use crate::worldgen::generator::TerrainGenerator;

    pub(crate) fn loaded_streamer() -> RefCell<ChunkStreamer> {
        let config = StreamingConfig {
            view_radius: 2,
            ..StreamingConfig::default()
        };
        let mut s = ChunkStreamer::new(TerrainGenerator::new(7), config);
        pump_until_idle(&mut s, Vec3::new(5.0, 40.0, 5.0));
        RefCell::new(s)
    }

    fn id(s: &RefCell<ChunkStreamer>, key: &str) -> BlockId {
        s.borrow().world().registry().id(key).unwrap()
    }

    fn place(machines: &mut Machines, s: &RefCell<ChunkStreamer>, pos: IVec3, block: BlockId) {
        assert!(s.borrow_mut().set_block(pos, block));
        machines.block_changed(s, pos, &mut Vec::new());
    }

    #[test]
    fn a_clock_lights_its_neighbouring_lamp_on_and_off() {
        let s = loaded_streamer();
        let mut machines = Machines::with_natives(s.borrow().world().registry());
        let (clock, lamp, lit) = (
            id(&s, "core:clock"),
            id(&s, "core:lamp"),
            id(&s, "core:lamp_lit"),
        );
        let at = IVec3::new(8, 100, 8);
        place(&mut machines, &s, at, clock);
        place(&mut machines, &s, at + IVec3::X, lamp);
        let mut states = Vec::new();
        for _ in 0..40 {
            machines.run_tick(&s, &mut Vec::new());
            states.push(s.borrow().world().block(at + IVec3::X) == lit);
        }
        // La lampe suit l'horloge (avec un tick de retard) : elle a été allumée et éteinte.
        assert!(
            states.iter().any(|&on| on) && states.iter().any(|&on| !on),
            "{states:?}"
        );
        // La lampe allumée émet de la lumière.
        assert!(states.last().is_some());
    }

    #[test]
    fn scheduled_ticks_arrive_on_time_and_only_once() {
        struct Recorder(RefCell<Vec<u64>>);
        impl BlockBehavior for Recorder {
            fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
                for _ in positions {
                    self.0.borrow_mut().push(ctx.tick());
                }
            }
        }
        let s = loaded_streamer();
        let mut machines = Machines::new();
        let block = id(&s, "core:stone");
        let recorder = Rc::new(Recorder(RefCell::new(Vec::new())));
        machines.register(block, recorder.clone());
        let at = IVec3::new(8, 100, 8);
        s.borrow_mut().set_block(at, block);
        machines.schedule(GridPos::world(at), 5);
        machines.schedule(GridPos::world(at), 2); // déjà programmé : ignoré
        for _ in 0..10 {
            machines.run_tick(&s, &mut Vec::new());
        }
        assert_eq!(*recorder.0.borrow(), vec![5]);
    }

    #[test]
    fn behaviors_receive_their_machines_in_one_batch() {
        struct Batches(RefCell<Vec<usize>>);
        impl BlockBehavior for Batches {
            fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
                for &p in positions {
                    ctx.schedule(p, 1);
                }
            }
            fn scheduled_tick(&self, _: &mut MachineContext, positions: &[GridPos]) {
                self.0.borrow_mut().push(positions.len());
            }
        }
        let s = loaded_streamer();
        let mut machines = Machines::new();
        let block = id(&s, "core:glass");
        let batches = Rc::new(Batches(RefCell::new(Vec::new())));
        machines.register(block, batches.clone());
        for i in 0..50 {
            place(
                &mut machines,
                &s,
                IVec3::new(i % 10 * 2, 110, i / 10 * 2),
                block,
            );
        }
        machines.run_tick(&s, &mut Vec::new());
        assert_eq!(
            *batches.0.borrow(),
            vec![50],
            "un seul appel pour 50 machines"
        );
    }

    /// Le test de charge réduit (le complet est `cargo bench --bench machines`) :
    /// 2 000 horloges au rythme maximal travaillent toutes, à chaque tick.
    #[test]
    fn a_small_factory_runs_every_machine_every_tick() {
        let s = loaded_streamer();
        let mut machines = Machines::with_natives(s.borrow().world().registry());
        let clock = id(&s, "core:clock");
        let mut n = 0;
        for x in (-30..30).step_by(2) {
            for z in (-30..30).step_by(2) {
                for y in [100, 102] {
                    let pos = IVec3::new(x, y, z);
                    s.borrow_mut().set_block_raw(pos, clock);
                    s.borrow_mut().set_block_entity(
                        pos,
                        Some(BlockEntity {
                            data: vec![1],
                            ..Default::default()
                        }),
                    );
                    machines.block_changed(&s, pos, &mut Vec::new());
                    n += 1;
                }
            }
        }
        for _ in 0..5 {
            let report = machines.run_tick(&s, &mut Vec::new());
            assert_eq!(report.scheduled, n);
        }
        // Chaque horloge a basculé 5 fois : éteinte au départ, allumée après un nombre impair.
        assert_eq!(machines.scheduler().pending(), n);
        let lit = s
            .borrow()
            .block_entity(IVec3::new(0, 100, 0))
            .unwrap()
            .power;
        assert_eq!(lit, MAX_POWER);
    }
}
