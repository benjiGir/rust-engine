# rust-game-engine

Un moteur de jeu en Rust, écrit pour apprendre le langage : d'abord un moteur voxel façon Minecraft, puis un city builder ferroviaire.

Direction visuelle originale : [terre, ardoise et cuivre](docs/art-direction.md) — textures,
objets, miniatures isométriques et thème commun aux menus et au HUD.

Plan complet : https://claude.ai/artifact/8Sw3uqhzc4MZboC8xzEF25

## Démarrer

```sh
xcode-select --install                                   # une seule fois
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
cargo run -p game_of_life                                # lance l'exercice de la phase 0
cargo test                                               # lance les tests
```

`rust-toolchain.toml` installe automatiquement `rustfmt`, `clippy` et la cible Windows.

## Phase 0 : le jeu de la vie

Le code de départ est dans `exercises/game_of_life/src/main.rs`.
Écris `live_neighbours` puis `step`, retire les `#[ignore]` des tests correspondants, et relance `cargo test`.

## Structure

```
Cargo.toml              # workspace : ajoute chaque nouvelle crate dans `members`
exercises/              # exercices d'apprentissage (phase 0)
crates/engine_core      # fenêtre, boucle à pas fixe, entrées
crates/engine_ecs       # ECS « sparse set » fait main : entités, requêtes, systèmes, événements
crates/engine_inspect   # trait Inspect (egui) + crates/engine_inspect_derive : #[derive(Inspect)]
crates/engine_render    # rendu wgpu : chunks texturés (opaque + translucide), frustum culling, jour/nuit, captures
crates/engine_voxel     # blocs et fluides (registres moddables), chunks 32³, terrain, lumière, maillage, chargement,
                        # sauvegarde, machines (block entities, capacités, ticks programmés), grilles
crates/engine_mods      # mods : manifestes mod.ron, ordre de chargement, scripts WebAssembly (wasmtime, bac à sable)
crates/mod_sdk          # le kit pour écrire le script d'un mod en Rust (compilé en wasm32)
tools/xtask             # tâches du projet : cargo xtask build-mods, check-arch, hooks, bench, ctl, map
docs/                   # modding.md (écrire un mod), architecture.md (réseaux, fluides, structures mobiles)
games/voxel             # le jeu (E : inventaire et artisanat, avec l'explorateur de recettes façon JEI : liste de tous les objets à droite, recherche (`@mod`), R/U sur un objet survolé : recettes/usages, A : favori, mode triche ; clic droit : établi/four/coffre, F3 : inspecteur,
                        # F : vol, T : temps, F1/F2 : rendu, circuits (câble, levier, bouton, inverseur, répéteur, herse, pistons : clic droit sur levier/bouton/répéteur ; l'inverseur, le répéteur et les pistons visent où l'on regarde), structures mobiles (assembleur : clic droit détache et repose un vaisseau ; ballon, hélice, barre ; on mine et on pose à bord, une coupe sépare le vaisseau, les chevilles choisissent ce qui part, ancre : clic droit retient le vaisseau ; mod Envol : voilure, brasero, moteur à braise, rotor et pales, poste de pilotage (saut et accroupi : flamme, avancer et reculer : allure), altimètre, ailes, dérive et gouvernes (avion : saut et accroupi tiennent la manche), gyroscope, aérolithe qui tient sa hauteur, roues, treuil et pivot de bord, amarres de départ et d'arrivée (clic droit : amarrer ; objets, fluide et énergie passent) ; `assemble`, `land`, `ships`, `steer`, `stick` en commande), wagonnets (rails normal, accélérateur, détecteur, activateur, butoir ; wagonnet, wagon coffre, wagon trémie, locomotive, attelage ; clic droit sur un rail pose le wagon, sur un wagonnet on s'assoit (Maj : descendre, avancer : pousser), sur un autre wagon : son inventaire ; stockage (coffres à paliers cuivre, fer, or, saphir : un kit en clic droit monte le coffre sur place ; emplacements d'amélioration : pile ×2/×4, compactage, néant, entonnoir ; contrôleur de stockage ; sacs à dos, touche B ; aperçu du contenu des coffres en les regardant ; Déposer, Compléter, Tout prendre, Trier, Maj + clic) ; chargeur et déchargeur de wagon ; vitesse maximale dans les options ; `carts`, `cart sorte x y z`, `ride`, `dismount`, `couple`, `cartstock` en commande), réseaux (câbles, tuyaux, arbres ; panneau solaire, batterie, pompe, réservoir, moteur… ; `inspect x y z` et `networks` en commande), enchantement (table d'enchantement : niveaux d'expérience + saphirs), alchimie (alambic, fioles, potions), musique et ambiance, structures (villages avec habitants qui commercent : clic droit ; ruines, donjons, mines ; `structures 500` en commande les localise), météo (pluie, neige, orage, nuages ; `weather clear|rain|storm` en commande), F4 : bras, houe : clic droit laboure, graines : se plantent sur la terre labourée, engrais : accélère la pousse, blé/carotte : élevage, F6 : culling des grottes) ; clic gauche maintenu : miner
assets/core/            # blocks.ron (les blocs de base), biomes.ron (32 biomes), ores.ron (minerais par profondeur),
                        # fluids.ron, items.ron (objets, outils, armures), recipes.ron, smelting.ron, loot.ron,
                        # textures/ et items/ (PNG 16×16), sounds/ (WAV)
tools/assetgen          # génère les textures et les sons : cargo run -p assetgen
saves/                  # les mondes sauvegardés (ignoré par git)
assets/core/brewing.ron, potions.ron # alambic et potions
assets/core/structures.ron, trades.ron # structures du monde et échanges des habitants
assets/core/entities.ron # les créatures (taille, vie, vitesse, boîtes qui les dessinent, aliment de reproduction)
mods/                   # un dossier par mod : mod.ron, blocks.ron, fluids.ron, entities.ron, textures/, sounds/,
                        # script/ (sources) et son .wasm (ex. mods/example : casseur de blocs, rubis)
games/                  # à venir : railway (city builder)
.github/workflows/      # CI sur macOS et Windows : fmt, clippy, test
```

## Mesurer

```sh
cargo run --release -p voxel                             # le jeu, optimisé
RUST_LOG=info,engine_core=debug cargo run -p voxel       # FPS et triangles dans les logs
VOXEL_AUTOFLY=1 cargo run --release -p voxel             # la caméra avance seule : mesure du chargement
VOXEL_FAR=128 cargo run --release -p voxel               # terrain lointain jusqu'à 128 chunks (0 : aucun ; options : « Terrain lointain »)
cargo bench -p engine_voxel                              # génération d'un chunk, culling contre greedy
cargo bench -p engine_ecs                                # notre ECS contre hecs, objets sur tapis
cargo bench -p engine_voxel --bench machines             # 10k/50k/100k machines, 50k câbles et tuyaux
cargo bench -p engine_mods --bench wasm                  # coût des appels WebAssembly, machines scriptées
cargo bench -p engine_voxel --bench fluids               # un lac qui se vide, une grotte inondée (deux modèles)
VOXEL_STRESS=50000 cargo run --release -p voxel          # test de charge en jeu (machines + entités ECS)
```

Mesures de référence (Apple Silicon, `--release`) :

| | 10 000 | 50 000 | 100 000 |
|---|---|---|---|
| tick de machines, toutes actives (budget 10 ms) | 1,0 ms | 7,0 ms | 16,6 ms |
| pas de simulation de l'ECS, objets sur tapis | 44 µs | 232 µs | |

Végétation : génération d'un chunk de forêt dense 0,39 ms, maillage 0,92 ms ; rendu hors
écran 2560 × 1440 : 9,5 ms par image. Ticks aléatoires (herbe, pousses, feuilles) à moins de
4 chunks du joueur, 24 blocs tirés par chunk et par tick.

Génération du terrain : 0,66 ms pour un chunk souterrain (grottes, minerais), 0,52 ms en
surface, 0,29 ms en moyenne sur une grande zone (les chunks de ciel sont presque gratuits).

50 000 câbles et tuyaux (blocs avec capacités) : ~200 octets chacun en mémoire (~10 Mio),
234 Kio sur disque, sauvegardés en 40 ms.

Variables du jeu :
- `VOXEL_SEED` (graine, 42 par défaut), `VOXEL_RADIUS` (rayon de vue en chunks, 16) ;
- `VOXEL_TIME` (heure de départ : 0 minuit, 0.5 midi, 0.75 coucher), `VOXEL_DAY_LENGTH` (secondes, 600) ;
- `VOXEL_AUTOFLY` (`1` = vitesse du sprint, ou une vitesse en blocs par seconde) ;
- `VOXEL_DEMO=1` (le joueur marche, casse et pose seul) ;
- `VOXEL_SCREENSHOTS=dossier` (enregistre les captures PNG, dont une par biome, puis quitte, même écran éteint) ;
  `VOXEL_SHOTS=biome` ne garde que les captures dont le nom contient ce texte ;
- `VOXEL_HIDE_ARM=1` (cache le bras à la première personne, aussi avec F4) ;
- `VOXEL_CAVE_CULLING=0` (dessine aussi les grottes invisibles, pour comparer ; aussi avec F6) ;
- `VOXEL_LEAF_CULLING=0` (sans culling des feuilles, pour comparer ; avec, une feuille entourée de feuilles
  est dessinée opaque et les faces contre elle disparaissent) ;
- sans aucune de ces variables, le jeu s'ouvre sur le menu principal (Jouer, Nouveau monde,
  Options, Quitter) ; Échap ouvre la pause. Les options sont dans `settings.ron` ;
- `VOXEL_MENU_DEMO=1` (scénario automatique : menu, un monde, retour au menu, quitter) ;
- `VOXEL_WORLD=nom` (le monde à ouvrir dans `saves/`, « world » par défaut ; sauvegarde toutes les 30 s et à la fermeture) ;
- `VOXEL_SAVES=dossier` (la racine des sauvegardes à la place de `saves/` : pointer vers un dossier
  temporaire isole une séance de test des vraies sauvegardes ; ne déplace pas `settings.ron` ni
  `mod_settings.ron`, voir `docs/plan-generation-rendu.md`) ;
- `VOXEL_PIPELINE=1` (journalise toutes les 2 s les délais des chunks : génération, lumière, maillage,
  envoi au GPU, en médiane, 95e centile et maximum) ;
- `VOXEL_MUTE=1`, `VOXEL_VOLUME_EFFECTS`, `VOXEL_VOLUME_AMBIENCE` (volumes de 0 à 1) ;
- `VOXEL_QUIT_AFTER=secondes` (quitter proprement, avec sauvegarde) ;
- `VOXEL_STRESS=N` (N horloges au rythme maximal et N objets sur tapis ; temps dans les logs) ;
- `VOXEL_TRACE=trace.json` (chronomètre chaque étape sur chaque thread, écrit à la fermeture ;
  à ouvrir dans https://ui.perfetto.dev) ;
- `VOXEL_SPIKES=ms` (détaille dans les logs chaque image plus longue que ce nombre de ms) ;
- `VOXEL_CONTROL=1` (ou un numéro de port, 7878 par défaut) : le jeu écoute des commandes texte sur
  `127.0.0.1` et répond en JSON. Utile pour tester sans clavier ou écrire des scénarios :
  `cargo xtask ctl state "goto 0 80 0" "wait 2" "look 0 -60" break "screenshot shots/a.png"`.
  `cargo xtask ctl help` liste les commandes (déplacement, regard, blocs, inventaire, heure, météo, capture) ;
  Pour les écrans et les menus : `texts` liste les textes affichés avec leur position (en points),
  `clicktext Ranger` clique sur le premier texte qui contient ce mot, `click x y [right]` clique en
  un point, `type /mana 5` tape du texte et `key Enter [ctrl] [shift] [alt]` appuie sur une touche.
  Stockage : `backpack` ouvre le premier sac (touche B en jeu), `deposit`, `topup`, `takeall`, `sort`
  agissent sur le conteneur ouvert, `quickmove n` est un Maj + clic sur la case `n` (1 à 36),
  `container x y z` et `bag [numéro]` lisent le contenu d'un conteneur ou d'un sac, `drops` liste les
  objets au sol et `capture on` affiche la fiche de visée (l'aperçu des coffres) sans souris.
  Un clic prend deux images (appui, puis relâchement) : laisser passer un instant avant la commande
  suivante. Ces entrées vont à l'interface (egui), pas au monde : la caméra et les touches de jeu
  se commandent avec `look`, `walk`, `use`...;
- `VOXEL_BENCH=fichier.csv` : le benchmark reproductible (graine fixe, 6 trajets, midi figé, sans VSync,
  1280 × 720) ; `VOXEL_BENCH_ONLY=foret,ocean` pour quelques trajets. Plus simple :
  `cargo xtask bench` (3 passages, médianes, résultat dans `target/bench/<commit>.csv`), puis après un
  changement `cargo xtask bench --compare target/bench/<ancien>.csv` : seuls les écarts plus grands que
  le bruit de mesure sont signalés. Laisser la fenêtre au premier plan : cachée, macOS la ralentit.
  `VOXEL_BENCH_SIZE=640x360` change la taille, `VOXEL_BENCH_VSYNC=1` garde la VSync (comme en jeu). Sans VSync,
  le « 1 % le plus lent » mesure surtout l'attente de l'écran par le système : les saccades du jeu se voient
  dans le 99e centile du CPU, que `--compare` utilise.

Cartes d'une graine sans fenêtre : `cargo xtask map` exporte en PNG l'altitude, la pente, l'humidité, la
température, la continentalité et les biomes d'une zone (`--seed 7 --x -2048 --z -2048 --size 1024 --step 4
--maps altitude,biomes --out dossier`, `--ppm` pour du PPM). Voir `crates/engine_voxel/examples/worldmap.rs`.

Génération : `cargo test -p engine_voxel --test generation_reference` vérifie que le terrain historique (v1)
reste identique bloc pour bloc ; `cargo bench -p engine_voxel --bench generation` mesure la génération à
chaud et à froid (« à froid » : caches vidés).

Les règles d'architecture (le moteur ne dépend pas du jeu, la simulation pas de l'affichage,
pas de fichier de plus de 2500 lignes) : `cargo xtask check-arch`, aussi lancé par la CI.

En jeu, modifier un shader, une texture, un son, un `blocks.ron` ou le `.wasm` d'un mod le recharge aussitôt (F5 pour forcer).

Mods : `cargo xtask build-mods` compile les scripts ; voir `docs/modding.md`. L'interface entre le jeu et
les mods est décrite une seule fois, dans `crates/mod_sdk/hooks.ron` : `cargo xtask hooks` en génère le SDK, les
numéros du jeu et la doc (`--check` dans la CI).

## Avant chaque commit

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
