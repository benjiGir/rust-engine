// GÉNÉRÉ par `cargo xtask hooks` depuis `crates/mod_sdk/hooks.ron` : ne pas modifier.
//! Les fonctions que le jeu fournit au mod (module d'import `voxel`), sans enveloppe : `host.rs` les rend sûres.

#![allow(dead_code)]

/// Les numéros des événements (`on_event`).
/// BlockBroken : un bloc a été cassé.
pub const EVENT_BLOCK_BROKEN: i32 = 1;
/// BlockPlaced : un bloc a été posé.
pub const EVENT_BLOCK_PLACED: i32 = 2;
/// EntityDied : une créature est morte.
pub const EVENT_ENTITY_DIED: i32 = 3;
/// Tick : un tick de machines (20 par seconde).
pub const EVENT_TICK: i32 = 4;
/// PlayerDamaged : le joueur a perdu de la vie.
pub const EVENT_PLAYER_DAMAGED: i32 = 5;
/// ItemUsed : le joueur a fait un clic droit avec un objet `usable` en main (hors d'une action du jeu : poser un bloc, ouvrir un coffre... ; **accroupi**, l'objet passe avant les coffres et les machines).
pub const EVENT_ITEM_USED: i32 = 7;
/// QuestCompleted : une quête vient de se terminer (une seule fois par quête et par monde, ses récompenses restent à récupérer).
pub const EVENT_QUEST_COMPLETED: i32 = 8;
/// ChunkGenerated : un chunk non vide vient d'être généré pour la première fois (pas relu d'une sauvegarde) : le mod peut le décorer.
pub const EVENT_CHUNK_GENERATED: i32 = 6;

/// Les numéros des appels de machines (`on_machines`).
/// Placed : elles viennent d'être posées.
pub const MACHINES_PLACED: i32 = 0;
/// Loaded : leur chunk vient d'être chargé (les ticks programmés ne sont pas sauvegardés).
pub const MACHINES_LOADED: i32 = 1;
/// NeighborChanged : un voisin a changé.
pub const MACHINES_NEIGHBOR: i32 = 2;
/// ScheduledTick : leur tick programmé est arrivé.
pub const MACHINES_TICK: i32 = 3;

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "voxel")]
unsafe extern "C" {
    /// Écrit le texte dans le journal du jeu, préfixé du nom du mod.
    pub fn log(ptr: i32, len: i32);
    /// S'abonne à un type d'événement (voir les événements) : `on_event` le recevra.
    pub fn subscribe(kind: i32);
    /// Un nombre pseudo-aléatoire positif (reproductible pour une même graine).
    pub fn random() -> i32;
    /// Donne `count` objets du bloc `id` au joueur.
    pub fn give_item(id: i32, count: i32);
    /// Fait apparaître une créature (identifiant texte, par exemple `core:pig`) à cette position.
    pub fn spawn_entity(ptr: i32, len: i32, x: f32, y: f32, z: f32);
    /// Le numéro d'un bloc à partir de son identifiant (`core:stone`) ; −1 s'il n'existe pas.
    pub fn block_id(ptr: i32, len: i32) -> i32;
    /// L'identifiant texte d'un bloc (`core:stone`), écrit à `ptr` (au plus `cap` octets) ; renvoie sa taille, −1 si le bloc n'existe pas. C'est aussi le nom de l'objet qu'il donne en inventaire.
    pub fn block_key(id: i32, ptr: i32, cap: i32) -> i32;
    /// Ce que lâcherait ce bloc cassé : `objet*nombre;objet*nombre`, écrit à `ptr` (au plus `cap` octets) ; renvoie la taille (0 : rien), −1 si le bloc n'existe pas. Le hasard est tiré à chaque appel.
    pub fn block_drops(id: i32, ptr: i32, cap: i32) -> i32;
    /// Le bloc de base d'un bloc à états : `example:stairs[facing=east]` donne `example:stairs`. Un bloc ordinaire se renvoie lui-même.
    pub fn block_base(id: i32) -> i32;
    /// Le bloc à cette position (0 : de l'air, ou une grille inconnue).
    pub fn get_block(g: i32, x: i32, y: i32, z: i32) -> i32;
    /// Pose un bloc ; les voisins sont prévenus. Si le bloc remplacé avait un inventaire (coffre, machine), son contenu tombe au sol. 1 si c'est fait.
    pub fn set_block(g: i32, x: i32, y: i32, z: i32, id: i32) -> i32;
    /// Joue un son (`core:place_metal`) à ce bloc du monde : les joueurs à moins de 24 blocs l'entendent.
    pub fn play_sound(ptr: i32, len: i32, x: i32, y: i32, z: i32);
    /// La puissance émise par ce bloc (0 à 15).
    pub fn get_power(g: i32, x: i32, y: i32, z: i32) -> i32;
    /// La plus forte puissance reçue des 6 voisins.
    pub fn received_power(g: i32, x: i32, y: i32, z: i32) -> i32;
    /// Change la puissance émise (0 à 15) ; les voisins sont prévenus. 1 si c'est fait.
    pub fn set_power(g: i32, x: i32, y: i32, z: i32, power: i32) -> i32;
    /// Copie l'état libre du bloc (au plus `cap` octets) ; renvoie sa taille, −1 sans état.
    pub fn get_data(g: i32, x: i32, y: i32, z: i32, ptr: i32, cap: i32) -> i32;
    /// Remplace l'état libre du bloc, sauvegardé avec le monde. 1 si c'est fait.
    pub fn set_data(g: i32, x: i32, y: i32, z: i32, ptr: i32, len: i32) -> i32;
    /// Réveille la machine dans `delay` ticks (20 par seconde).
    pub fn schedule_tick(g: i32, x: i32, y: i32, z: i32, delay: i32);
    /// La dureté d'un bloc (plus c'est grand, plus il est long à casser) ; −1 s'il est incassable ou n'existe pas.
    pub fn block_hardness(id: i32) -> f32;
    /// Casse le bloc du monde avec le bon outil du palier `tier` : son butin tombe au milieu de la case `tx, ty, tz`, ce qu'il contenait à sa place. 1 si ce sera fait à la fin de l'appel ; 0 pour de l'air, un liquide, un bloc incassable, taillé ou d'un palier supérieur, ou déjà demandé.
    pub fn break_block(g: i32, x: i32, y: i32, z: i32, tier: i32, tx: i32, ty: i32, tz: i32)
    -> i32;
    /// Récolte une plante mûre du monde : une culture est replantée avec une des graines récoltées, un buisson est cueilli ; le butin tombe au milieu de la case `tx, ty, tz`. 1 si ce sera fait à la fin de l'appel ; 0 si rien n'est à récolter, ou déjà demandé.
    pub fn harvest_block(g: i32, x: i32, y: i32, z: i32, tx: i32, ty: i32, tz: i32) -> i32;
    /// Pose en `tx, ty, tz` le bloc, ou plante la graine, de la case `slot` de la machine, comme le ferait un joueur qui regarde dans ce sens ; un exemplaire est retiré de la case. 1 si ce sera fait à la fin de l'appel ; 0 si l'objet ne se pose pas là.
    pub fn place_block(g: i32, x: i32, y: i32, z: i32, slot: i32, tx: i32, ty: i32, tz: i32)
    -> i32;
    /// Ce que prendrait à un joueur le geste de la case `slot` de la machine sur la case `tx, ty, tz` (voir `use_item`), en secondes : 0 pour un geste immédiat, plus pour casser un bloc avec un outil ; −1 s'il n'y a rien à faire.
    pub fn use_seconds(g: i32, x: i32, y: i32, z: i32, slot: i32, tx: i32, ty: i32, tz: i32)
    -> f32;
    /// La machine se sert de l'objet de sa case `slot` comme un joueur qui regarde la case `tx, ty, tz` : casser avec une pioche, une hache ou une pelle (butin derrière elle, usure, expérience aux joueurs proches), labourer (devant elle, ou dessous), fertiliser, remplir ou vider un seau, poser un bloc ou une graine, tondre, nourrir ou frapper une créature. 1 si ce sera tenté à la fin de l'appel ; 0 s'il n'y a rien à faire.
    pub fn use_item(g: i32, x: i32, y: i32, z: i32, slot: i32, tx: i32, ty: i32, tz: i32) -> i32;
    /// Pendant le clic d'un joueur : échange la pile qu'il tient avec la case `slot` de ce bloc du monde (l'une ou l'autre peut être vide). Contrairement à `set_slot`, la pile passe entière, usure et contenu compris. 1 si ce sera fait à la fin de l'appel.
    pub fn exchange_held(g: i32, x: i32, y: i32, z: i32, slot: i32) -> i32;
    /// Cheville tous les blocs voisins de la boîte du monde dont les coins sont `x, y, z` et `tx, ty, tz`, pour qu'un vérin les emporte ensemble ; s'ils l'étaient tous, retire les chevilles. Le jeu dit au joueur ce qui a été fait. 1 si ce sera fait à la fin de l'appel ; 0 si la boîte dépasse 4 096 cases.
    pub fn peg_blocks(g: i32, x: i32, y: i32, z: i32, tx: i32, ty: i32, tz: i32) -> i32;
    /// Lâche des objets au milieu de ce bloc du monde (au plus 16 piles). Renvoie le nombre lâché ; 0 pour un objet inconnu.
    pub fn drop_item(g: i32, x: i32, y: i32, z: i32, ptr: i32, len: i32, count: i32) -> i32;
    /// Les objets neufs au sol à moins de `radius` blocs (16 au plus) du milieu de ce bloc : `objet*nombre;objet*nombre`, écrit à `ptr` (au plus `cap` octets) ; renvoie la taille (0 : rien).
    pub fn ground_items(x: i32, y: i32, z: i32, radius: f32, ptr: i32, cap: i32) -> i32;
    /// Ramasse au plus `count` exemplaires de cet objet parmi ceux que `ground_items` verrait ; renvoie le nombre pris (ils disparaissent du sol à la fin de l'appel).
    pub fn take_ground_items(
        x: i32,
        y: i32,
        z: i32,
        radius: f32,
        ptr: i32,
        len: i32,
        count: i32,
    ) -> i32;
    /// Donne au bloc un stockage d'énergie, ouvert sur les faces `sides` (6 bits). 1 si c'est fait.
    pub fn add_energy(g: i32, x: i32, y: i32, z: i32, capacity: i64, rate: i64, sides: i32) -> i32;
    /// Ajoute un réservoir de `capacity` mB. 1 si c'est fait.
    pub fn add_tank(g: i32, x: i32, y: i32, z: i32, capacity: i32, sides: i32) -> i32;
    /// Donne au bloc un inventaire de `slots` cases. 1 si c'est fait.
    pub fn add_inventory(g: i32, x: i32, y: i32, z: i32, slots: i32, sides: i32) -> i32;
    /// Donne au bloc une rotation (vitesse, capacité et consommation de contrainte). 1 si c'est fait.
    pub fn add_kinetic(g: i32, x: i32, y: i32, z: i32, sides: i32) -> i32;
    /// L'énergie stockée ; −1 sans stockage.
    pub fn energy_stored(g: i32, x: i32, y: i32, z: i32) -> i64;
    /// Insère de l'énergie par cette face ; renvoie la quantité acceptée.
    pub fn energy_insert(
        g: i32,
        x: i32,
        y: i32,
        z: i32,
        face: i32,
        amount: i64,
        simulate: i32,
    ) -> i64;
    /// Retire de l'énergie par cette face ; renvoie la quantité retirée.
    pub fn energy_extract(
        g: i32,
        x: i32,
        y: i32,
        z: i32,
        face: i32,
        amount: i64,
        simulate: i32,
    ) -> i64;
    /// La quantité (mB) de ce fluide dans les réservoirs du bloc.
    pub fn fluid_amount(g: i32, x: i32, y: i32, z: i32, ptr: i32, len: i32) -> i32;
    /// Remplit avec ce fluide par cette face ; renvoie la quantité acceptée (mB).
    pub fn fluid_fill(
        g: i32,
        x: i32,
        y: i32,
        z: i32,
        face: i32,
        ptr: i32,
        len: i32,
        amount: i32,
        simulate: i32,
    ) -> i32;
    /// Vide ce fluide par cette face ; renvoie la quantité retirée (mB).
    pub fn fluid_drain(
        g: i32,
        x: i32,
        y: i32,
        z: i32,
        face: i32,
        ptr: i32,
        len: i32,
        amount: i32,
        simulate: i32,
    ) -> i32;
    /// Le nombre de cet objet dans l'inventaire du bloc.
    pub fn item_count(g: i32, x: i32, y: i32, z: i32, ptr: i32, len: i32) -> i32;
    /// Range des objets par cette face ; renvoie le nombre accepté.
    pub fn item_insert(
        g: i32,
        x: i32,
        y: i32,
        z: i32,
        face: i32,
        ptr: i32,
        len: i32,
        count: i32,
        simulate: i32,
    ) -> i32;
    /// Sort des objets par cette face ; renvoie le nombre retiré.
    pub fn item_extract(
        g: i32,
        x: i32,
        y: i32,
        z: i32,
        face: i32,
        ptr: i32,
        len: i32,
        count: i32,
        simulate: i32,
    ) -> i32;
    /// Déplace au plus `max` objets d'une pile : la première qu'un bloc de la liste `from` donne et qu'un bloc de la liste `to` accepte, selon les règles des tubes (ports, recettes, combustibles ; une courroie doit être libre). Chaque liste fait 16 octets par bloc (grille, x, y, z, des `i32` petit-boutistes), 16 blocs au plus. Le déplacement a lieu à la fin de l'appel. 1 si la demande est prise ; 0 si une liste est vide ou mal formée.
    pub fn move_items(from_ptr: i32, from_len: i32, to_ptr: i32, to_len: i32, max: i32) -> i32;
    /// Lit une case de l'inventaire du bloc : écrit `objet*nombre` (au plus `cap` octets) et renvoie la taille ; −1 si la case est vide ou n'existe pas.
    pub fn slot_get(g: i32, x: i32, y: i32, z: i32, slot: i32, ptr: i32, cap: i32) -> i32;
    /// Remplace une case de l'inventaire par `objet*nombre` (texte vide : la vider). 1 si c'est fait.
    pub fn slot_set(g: i32, x: i32, y: i32, z: i32, slot: i32, ptr: i32, len: i32) -> i32;
    /// L'usure de l'objet dans cette case (0 : neuf, l'objet casse quand elle atteint sa durabilité) ; −1 si la case est vide ou n'existe pas.
    pub fn slot_damage(g: i32, x: i32, y: i32, z: i32, slot: i32) -> i32;
    /// Règle l'usure de l'objet dans cette case. 1 si c'est fait ; 0 si la case est vide ou n'existe pas. `slot_set` remet l'usure à 0.
    pub fn slot_set_damage(g: i32, x: i32, y: i32, z: i32, slot: i32, damage: i32) -> i32;
    /// La vitesse de rotation (tr/min, signée).
    pub fn kinetic_speed(g: i32, x: i32, y: i32, z: i32) -> f32;
    /// Règle la vitesse, la capacité et la consommation de contrainte. 1 si c'est fait.
    pub fn set_kinetic(
        g: i32,
        x: i32,
        y: i32,
        z: i32,
        speed: f32,
        capacity: f32,
        impact: f32,
    ) -> i32;
    /// Ouvre (ou met à jour) le menu de la machine à cette position : `len` octets décrivant le menu (voir `Menu`). Le joueur le voit à l'écran.
    pub fn ui_show(g: i32, x: i32, y: i32, z: i32, ptr: i32, len: i32);
    /// Ferme le menu du mod s'il est ouvert.
    pub fn ui_close();
    /// Affiche (ou met à jour) la page d'options du mod : `len` octets décrivant le menu.
    pub fn options_show(ptr: i32, len: i32);
    /// Copie la valeur (texte) du réglage du mod (au plus `cap` octets) ; renvoie sa taille, −1 s'il n'existe pas.
    pub fn setting_get(key_ptr: i32, key_len: i32, out_ptr: i32, cap: i32) -> i32;
    /// Enregistre un réglage du mod (clé de 64 octets, valeur de 1 024, 256 clés au plus). 1 si c'est fait.
    pub fn setting_set(key_ptr: i32, key_len: i32, val_ptr: i32, val_len: i32) -> i32;
    /// Copie la valeur (texte) d'une donnée du mod **dans ce monde** (au plus `cap` octets) ; renvoie sa taille, −1 si elle n'existe pas.
    pub fn world_get(key_ptr: i32, key_len: i32, out_ptr: i32, cap: i32) -> i32;
    /// Enregistre une donnée du mod dans ce monde (clé de 64 octets, valeur de 64 Kio, 1 024 clés au plus), sauvegardée avec le monde. 1 si c'est fait.
    pub fn world_set(key_ptr: i32, key_len: i32, val_ptr: i32, val_len: i32) -> i32;
    /// Le numéro d'un type de créature (`example:guard`) tel que le montrent les créatures reçues dans `on_mobs` ; −1 s'il n'existe pas.
    pub fn mob_kind(ptr: i32, len: i32) -> i32;
    /// Pendant `on_mobs` : la créature marche dans la direction (dx, dz) à `speed` blocs par seconde (au plus le double de sa vitesse de base) ; elle se tourne vers là. Une vitesse nulle l'arrête. Valable jusqu'au prochain appel.
    pub fn mob_move(mob: i32, dx: f32, dz: f32, speed: f32);
    /// Pendant `on_mobs` : la créature va jusqu'à ce point en **cherchant son chemin** (contourne les murs, saute les marches, évite la lave) à `speed` blocs par seconde (au plus le double de sa vitesse de base). Elle continue seule entre deux appels, vers le point le plus proche si le but est inaccessible ; `mob_move` ou un nouveau `mob_move_to` change son ordre.
    pub fn mob_move_to(mob: i32, x: f32, y: f32, z: f32, speed: f32);
    /// Pendant `on_mobs` : la créature saute (si elle touche le sol).
    pub fn mob_jump(mob: i32);
    /// Pendant `on_mobs` : la créature blesse le joueur s'il est à portée de bras (3 blocs) et si elle n'a pas frappé depuis une seconde.
    pub fn mob_attack(mob: i32, damage: f32);
    /// Pendant `on_mobs` : la mémoire de la créature (un entier de votre choix, rendu dans `state` au prochain appel).
    pub fn mob_state(mob: i32, value: i32);
    /// Écrit l'état du joueur : 9 décimaux (f32) `x, y, z` (ses yeux), `dx, dy, dz` (le regard, de longueur 1), `vie, vie max, niveau` ; renvoie leur nombre (0 s'il n'y a pas de joueur).
    pub fn player_info(out_ptr: i32, cap: i32) -> i32;
    /// Lance un rayon dans la direction du regard : si un bloc est touché à moins de `max_dist` blocs, écrit le point d'impact (3 f32) et renvoie 1 ; sinon 0.
    pub fn player_target(max_dist: f32, out_ptr: i32) -> i32;
    /// Le bloc que vise le joueur, à moins de `max_dist` blocs : écrit 4 entiers (i32) `x, y, z, face` (la face touchée : +X, −X, +Y, −Y, +Z, −Z, de 0 à 5) et renvoie 1 ; sinon 0.
    pub fn player_target_block(max_dist: f32, out_ptr: i32) -> i32;
    /// L'identifiant de l'objet que le joueur tient en main, écrit à `ptr` (au plus `cap` octets) ; renvoie sa taille, 0 s'il a la main vide.
    pub fn held_item(ptr: i32, cap: i32) -> i32;
    /// Rend de la vie au joueur.
    pub fn player_heal(amount: f32);
    /// Téléporte le joueur (les pieds en x, y, z), à 64 blocs au plus de là où il est.
    pub fn player_teleport(x: f32, y: f32, z: f32);
    /// Donne un effet au joueur : `speed`, `strength`, `regeneration`, `fire_resistance` ou `healing`.
    pub fn player_effect(ptr: i32, len: i32, seconds: f32, power: f32);
    /// Blesse les créatures à moins de `radius` blocs de ce point (jusqu'à 16 blocs) ; elles reculent.
    pub fn hurt_area(x: f32, y: f32, z: f32, radius: f32, damage: f32);
    /// Écrit une ligne dans la console du joueur (un message : « pas assez de mana »).
    pub fn say(ptr: i32, len: i32);
    /// Retire `count` exemplaires de l'objet que le joueur tient en main (une potion qu'on boit, un cristal qu'on use).
    pub fn consume_held(count: i32);
    /// Blesse le joueur (l'armure et l'invulnérabilité après un coup comptent, comme pour une créature) : un piège, une explosion, une malédiction.
    pub fn hurt_player(amount: f32);
    /// Affiche (ou met à jour) une jauge du mod à l'écran : `fraction` de 0 à 1, couleur (r, g, b) de 0 à 1, et son texte. Quatre jauges au plus par mod.
    pub fn hud_bar(id: i32, fraction: f32, r: f32, g: f32, b: f32, ptr: i32, len: i32);
    /// Retire une jauge du mod de l'écran.
    pub fn hud_clear(id: i32);
    /// Fait passer le joueur dans cette dimension (`mon_mod:ma_dimension`) : le monde est sauvegardé puis rechargé, et le joueur arrive au sol aux mêmes x et z. 1 si le voyage est lancé, 0 si la dimension est inconnue ou si le monde n'est pas sauvegardé.
    pub fn travel_to(ptr: i32, len: i32) -> i32;
    /// Copie l'identifiant de la dimension où se trouve le joueur (`core:overworld`, `mon_mod:ma_dimension`) ; renvoie sa taille.
    pub fn dimension(out_ptr: i32, cap: i32) -> i32;
    /// Déclare la commande `/nom` du mod (à appeler dans `init`) avec sa ligne d'aide : le joueur la tape dans la console, et le mod la reçoit dans `on_command`.
    pub fn register_command(name_ptr: i32, name_len: i32, help_ptr: i32, help_len: i32);
    /// Appelle la fonction `name` du mod `mod` avec ces octets (64 Kio au plus) ; copie sa réponse (au plus `cap` octets) et renvoie sa taille. −1 si le mod est absent, désactivé, hors budget, déjà en cours d'appel (pas de cycle) ou s'il ne répond pas.
    pub fn call_mod(
        mod_ptr: i32,
        mod_len: i32,
        name_ptr: i32,
        name_len: i32,
        arg_ptr: i32,
        arg_len: i32,
        out_ptr: i32,
        cap: i32,
    ) -> i32;
    /// 1 si le mod (son identifiant) est chargé et actif.
    pub fn mod_loaded(ptr: i32, len: i32) -> i32;
    /// Le numéro d'un objet (bloc ou non) à partir de son identifiant (`core:ruby`) ; −1 s'il n'existe pas.
    pub fn item_id(ptr: i32, len: i32) -> i32;
    /// Combien d'exemplaires de cet objet tiennent dans une case (1 pour un outil) ; 0 s'il n'existe pas.
    pub fn item_max_stack(ptr: i32, len: i32) -> i32;
    /// Le nombre d'utilisations d'un objet avant qu'il casse (outils, armures) ; 0 s'il n'use pas ou n'existe pas.
    pub fn item_durability(ptr: i32, len: i32) -> i32;
    /// Donne `count` objets de numéro `id` (voir `item_id`) au joueur.
    pub fn give_stack(id: i32, count: i32);
    /// Cherche une recette du type donné (`example:press`) faisable avec les objets `cle*nombre,cle*nombre` de l'entrée. Écrit `ticks;énergie;entrées;sorties` (même format) dans la sortie ; renvoie sa taille, −1 sans recette.
    pub fn recipe_find(
        kind_ptr: i32,
        kind_len: i32,
        in_ptr: i32,
        in_len: i32,
        out_ptr: i32,
        out_cap: i32,
    ) -> i32;
    /// Envoie le signal `nom` du mod au livre de quêtes : les tâches `Signal("<mod>:nom")` de ses quêtes se remplissent (l'espace de noms est toujours celui du mod). Le nom : minuscules, chiffres, `_`, `-`, `.` et `/`, 64 octets au plus. 1 si le signal est pris en compte, 0 si le nom est refusé.
    pub fn quest_signal(ptr: i32, len: i32) -> i32;
    /// 1 si la quête (son identifiant complet, `core:wood/workbench`) est terminée dans ce monde, 0 sinon (aussi pour une quête inconnue ou si le livre n'est pas encore chargé).
    pub fn quest_done(ptr: i32, len: i32) -> i32;
}

/// Hors WebAssembly (compilation native du workspace, tests des mods) : des
/// fonctions inertes, mêmes signatures.
#[cfg(not(target_arch = "wasm32"))]
mod inert {
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn log(_: i32, _: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn subscribe(_: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn random() -> i32 {
        4
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn give_item(_: i32, _: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn spawn_entity(_: i32, _: i32, _: f32, _: f32, _: f32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn block_id(_: i32, _: i32) -> i32 {
        -1
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn block_key(_: i32, _: i32, _: i32) -> i32 {
        -1
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn block_drops(_: i32, _: i32, _: i32) -> i32 {
        -1
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn block_base(_: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn get_block(_: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn set_block(_: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn play_sound(_: i32, _: i32, _: i32, _: i32, _: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn get_power(_: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn received_power(_: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn set_power(_: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn get_data(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        -1
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn set_data(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn schedule_tick(_: i32, _: i32, _: i32, _: i32, _: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn block_hardness(_: i32) -> f32 {
        -1.0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn break_block(
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
    ) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn harvest_block(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn place_block(
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
    ) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn use_seconds(
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
    ) -> f32 {
        -1.0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn use_item(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn exchange_held(_: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn peg_blocks(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn drop_item(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn ground_items(_: i32, _: i32, _: i32, _: f32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn take_ground_items(_: i32, _: i32, _: i32, _: f32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn add_energy(_: i32, _: i32, _: i32, _: i32, _: i64, _: i64, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn add_tank(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn add_inventory(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn add_kinetic(_: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn energy_stored(_: i32, _: i32, _: i32, _: i32) -> i64 {
        -1
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn energy_insert(_: i32, _: i32, _: i32, _: i32, _: i32, _: i64, _: i32) -> i64 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn energy_extract(_: i32, _: i32, _: i32, _: i32, _: i32, _: i64, _: i32) -> i64 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn fluid_amount(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn fluid_fill(
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
    ) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn fluid_drain(
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
    ) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn item_count(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn item_insert(
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
    ) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn item_extract(
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
        _: i32,
    ) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn move_items(_: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn slot_get(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        -1
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn slot_set(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn slot_damage(_: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        -1
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn slot_set_damage(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn kinetic_speed(_: i32, _: i32, _: i32, _: i32) -> f32 {
        0.0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn set_kinetic(_: i32, _: i32, _: i32, _: i32, _: f32, _: f32, _: f32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn ui_show(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn ui_close() {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn options_show(_: i32, _: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn setting_get(_: i32, _: i32, _: i32, _: i32) -> i32 {
        -1
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn setting_set(_: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn world_get(_: i32, _: i32, _: i32, _: i32) -> i32 {
        -1
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn world_set(_: i32, _: i32, _: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn mob_kind(_: i32, _: i32) -> i32 {
        -1
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn mob_move(_: i32, _: f32, _: f32, _: f32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn mob_move_to(_: i32, _: f32, _: f32, _: f32, _: f32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn mob_jump(_: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn mob_attack(_: i32, _: f32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn mob_state(_: i32, _: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn player_info(_: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn player_target(_: f32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn player_target_block(_: f32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn held_item(_: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn player_heal(_: f32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn player_teleport(_: f32, _: f32, _: f32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn player_effect(_: i32, _: i32, _: f32, _: f32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn hurt_area(_: f32, _: f32, _: f32, _: f32, _: f32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn say(_: i32, _: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn consume_held(_: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn hurt_player(_: f32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn hud_bar(_: i32, _: f32, _: f32, _: f32, _: f32, _: i32, _: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn hud_clear(_: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn travel_to(_: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn dimension(_: i32, _: i32) -> i32 {
        -1
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn register_command(_: i32, _: i32, _: i32, _: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn call_mod(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        -1
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn mod_loaded(_: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn item_id(_: i32, _: i32) -> i32 {
        -1
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn item_max_stack(_: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn item_durability(_: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn give_stack(_: i32, _: i32) {}
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn recipe_find(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> i32 {
        -1
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn quest_signal(_: i32, _: i32) -> i32 {
        0
    }
    #[allow(clippy::missing_safety_doc, clippy::too_many_arguments)]
    pub unsafe fn quest_done(_: i32, _: i32) -> i32 {
        0
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use inert::*;
