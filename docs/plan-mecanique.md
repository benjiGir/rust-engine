# Plan : un nouveau mod Mécanique, dans le genre de Create

Rédigé le 26 novembre 2026. **Les phases 0 à 6 sont codées** (27 novembre 2026) ; le texte qui suit
reste le plan tel qu'il a été validé.

Le but est de remplacer le mod `mecanique` actuel (une manivelle, des arbres, une presse, des
courroies instantanées) par un vrai jeu d'usine mécanique, **sous le même nom et le même
identifiant `mecanique`** : une rotation qui se voit, des engrenages qui changent la vitesse, des
courroies qui portent les objets, des machines qui transforment, puis des structures qui bougent.

## En bref

- On reprend les **idées** de [Create](https://github.com/Creators-of-Create/Create) (The Create
  Team). On ne reprend ni son code, ni ses textures, ni ses sons, ni ses modèles, ni ses noms.
- Le moteur sait déjà faire les réseaux (phase 9c, faite), les machines scriptées, les fluides et des
  structures mobiles simples. Il lui manque surtout quatre choses : des **rapports de vitesse**, des
  **pièces dont l'animation suit la vitesse réelle**, des **courroies avec des objets visibles** et
  des **structures entraînées par une rotation**.
- Sept phases (0 à 6), chacune jouable et vérifiée en jeu avant la suivante. Les phases 0 à 3 donnent
  déjà une usine complète. La phase 5 (structures animées) est de loin la plus risquée.

## Licence et originalité

Source : [`LICENSE.md` de Create, branche `mc1.21.1/dev`](https://github.com/Creators-of-Create/Create/blob/mc1.21.1/dev/LICENSE.md).

| Partie de Create | Licence | Ce que nous faisons |
|---|---|---|
| Code | MIT | rien n'est copié : le moteur est en Rust et son architecture diffère. Si un jour un extrait était adapté, il faudrait joindre la notice MIT |
| `src/main/resources/assets/` (textures, modèles, sons...) | Tous droits réservés | rien n'est copié, ni retouché, ni décalqué |

Règles pour toute la réalisation :

- textures, icônes et sons produits par `tools/assetgen`, dans la direction artistique « terre,
  ardoise et cuivre » (`docs/art-direction.md`) ;
- noms à nous (tableau « Les noms »). Pas de « andesite alloy », « brass casing », « blaze burner »,
  « frogport » ni du nom « Create » dans le jeu ;
- chiffres à nous (vitesses, efforts, durées, recettes), réglables dans les données ;
- le mod reste décrit comme « Mécanique », sans se présenter comme un portage.

## Ce que fait Create (résumé de l'étude)

Les chiffres servent à comprendre l'équilibre du modèle, pas à être recopiés. Fiabilité : **S** = lu
dans le code source de Create, **R** = lu dans le code via un résumé automatique partiel (à
revérifier), **G** = guide communautaire [Create France](https://create-france.com/en/wiki) (version
6.0.8), **W** = [journal officiel de la 6.0.0](https://wiki.createmod.net/users/changelogs/6.0.0).

### La rotation

- Une vitesse signée en tours par minute, plafonnée à 256 par défaut (S).
- Transmission : arbre sur le même axe ×1 ; deux petites roues voisines inversent le sens ; une
  petite qui entraîne une grande donne ×0,5 inversé, et l'inverse ×2 ; deux grandes roues peuvent
  se renvoyer le mouvement entre axes perpendiculaires (S). Des boîtes de renvoi, embrayages,
  inverseurs, chaînes et un régulateur de vitesse complètent l'ensemble.
- Un bloc casse si la vitesse dépasse le plafond, si deux mouvements contraires se rencontrent ou si
  une boucle impose une vitesse plus grande (S).
- Contrainte : chaque source fournit `capacité × vitesse produite`, chaque machine demande
  `impact × vitesse reçue` (S). Si la demande dépasse l'offre, le réseau s'arrête.
- Impact par tour/minute : presse 8, broyeur 8, meule 4, malaxeur 4, pompe 4, ventilateur 2 (R).
- Sources : manivelle (32 tr/min), roue à eau petite (8 tr/min, 256 de capacité) et grande
  (4 tr/min, 512) (R et G) ; moulin à voiles, 1 tr/min pour 8 voiles, jusqu'à 16 (S et G) ; machine à
  vapeur à chaudière, jusqu'à 64 tr/min et 16 384 de capacité (G).

### La transformation

Meule, paire de roues de broyage (résultats aléatoires), presse, malaxeur au-dessus d'une cuve
chauffée ou non par un foyer (plusieurs niveaux de chaleur), scie, verseur et vidange de fluides,
assembleur en grille, « déployeur » qui utilise un objet comme un joueur, et un **ventilateur** dont
le souffle lave, cuit ou fume selon ce qu'il traverse. L'assemblage séquencé fait passer un même
objet par une suite d'étapes. (G, en partie sur résumés courts.)

### Les contraptions

Vérin à rallonges (64 au plus), pivot, poulie à corde, portique, wagonnet. Les blocs à emporter sont
désignés par une colle ou des châssis ; foreuses, scies et moissonneuses travaillent en se déplaçant.
Limite de 2 048 blocs par défaut (S).

### La logistique

Courroies (20 blocs au plus, S), trémies, goulottes, dépôts, tunnels de tri, bras articulé, coffres
géants, tuyaux et pompes, trains. La 6.0 ajoute des colis et leur logistique à commandes (W).

## Ce qui existe dans le moteur

| Brique | État | Limite pour ce projet |
|---|---|---|
| Réseau de rotation (`tech/networks.rs`, `tick_kinetic`) | fait | **une seule vitesse par réseau**, connexion par les six faces sans notion d'axe, pas d'engrenage |
| Capacité `Kinetic` (vitesse, capacité, impact, faces) | fait, sauvegardée | capacité et impact fixes, ils ne dépendent pas de la vitesse ; seules les machines en ont une, pas les conduits |
| Animation de bloc (`rotation:` dans `blocks.ron`) | fait, sur le GPU | vitesse figée au maillage : une roue tourne même à l'arrêt |
| Formes de bloc | boîtes entre 0 et 16 | une grande roue ne peut pas déborder de sa case |
| Réseaux d'objets (courroies actuelles) | fait | transfert instantané, objets montrés seulement comme des traces |
| Recettes de machine (`machine_recipes.ron`) | objets, durée, énergie | ni fluides, ni hasard, ni chaleur, ni étapes |
| Machines en WebAssembly | fait, par lots | 20 millions d'instructions par mod et par tick |
| Structures mobiles (`motion/subgrid.rs`) | fait | 4 096 blocs, rotation **autour de la verticale seulement**, mouvement physique (gravité), et tout bloc relié est emporté |
| Pistons du jeu (`tech/circuits.rs`) | 12 blocs | refusent les blocs à état, pas entraînés par la rotation |
| Rails et wagons, stockage, quêtes, guide, explorateur de recettes | faits | à réutiliser tels quels |

Interface des mods : un script sait lire et écrire des blocs, des capacités et des menus. Il ne sait
pas **jouer un son**, voir ou créer un **objet au sol**, connaître l'**objet tenu**, savoir quelle
**face** a été cliquée, connaître la dureté d'un bloc, ni **assembler ou piloter** une structure.

Performances connues (README, Apple Silicon) : 10 000 machines natives actives coûtent 1,0 ms par
tick et 50 000 en coûtent 7,0, pour un budget de 10 ms. Un réseau de 50 000 câbles coûte 7 µs par
tick et se reconstruit en 10 ms. Il n'y a donc pas de raison de paralléliser les réseaux au départ.
Le vrai risque est le nombre de machines actives, surtout en script.

## Ce qu'on retire du mod actuel

| Élément | Sort | Phase |
|---|---|---|
| `mecanique:shaft` | gardé (même identifiant), devient un arbre orienté du nouveau système | 1 |
| `mecanique:gear` | gardé, devient la petite roue dentée | 1 |
| `mecanique:crank` | gardé, source réécrite | 1 |
| `mecanique:press` | gardé, devient une machine à données ; la recette pavé → gravier passe à la meule | 2 |
| `mecanique:belt` | gardé comme identifiant, mais devient une courroie à objets visibles | 3 |
| `mecanique:conveyor` | retiré (la nouvelle courroie a un sens) | 3 |
| Plaques de fer et de cuivre (`items.ron`) | gardées | |
| `mecanique:diode`, `mecanique:check_valve` | retirés du mod : ce ne sont pas des mécaniques (choix 3) | 0 |
| `mecanique:gate`, `return_gate`, `dimensions.ron` (la Fonderie) | retirés du mod (choix 2) | 0 |
| Commandes `/fonderie`, `/retour` | retirées avec la Fonderie | 0 |
| Commandes `/tours`, `/manivelle`, compteur de tours, page d'options, appels `crank_speed` | retirés : c'étaient des démonstrations de l'API | 1 |
| Quêtes `mecanique:rotation/gate` et `/foundry` | retirées | 0 |
| Autres quêtes du chapitre | réécrites phase par phase ; garder l'identifiant `mecanique:rotation/belt`, dont dépend l'Entrepôt | 1 à 6 |

À mettre à jour ailleurs : `tools/assetgen` (`textures.rs`, `textures/mod_assets.rs`), le test des
dimensions de `games/voxel_sim/src/quests.rs`, `games/voxel/src/ui/info.rs`, les exemples
`games/voxel/examples/*_review.rs`, les tests de `engine_mods` et de `donjons` qui chargent le mod,
`docs/modding.md` (exemple d'appel entre mods, « Un mod de référence ») et `docs/moteur/08-mods.md`.
Les démonstrations de l'API qui disparaissent (portail, appel entre mods, réglages) doivent rester
illustrées dans `mods/example`.

**Sauvegardes.** Les chunks enregistrent les blocs par leur nom : un bloc retiré devient
`core:unknown` en gardant son nom, sans casser le monde. Les identifiants gardés conservent les
constructions existantes. Le format des chunks ne change pas. Après la phase 3, une ancienne ligne de
courroies qui reliait des coffres ne transporte plus comme avant (choix 8). L'Entrepôt s'appuie sur
ces courroies et doit être revérifié à ce moment-là.

## Les noms (proposition)

| Rôle (nom dans Create) | Notre nom |
|---|---|
| Cogwheel, Large Cogwheel | roue dentée, grande roue dentée |
| Gearbox, Gearshift, Clutch | renvoi d'angle, inverseur de marche, embrayage |
| Rotation Speed Controller | régulateur d'allure |
| Water Wheel, Windmill, Steam Engine | roue à aubes, moulin à toile, machine à piston |
| Millstone, Crushing Wheels | meule, broyeur à rouleaux |
| Mechanical Press, Mixer, Basin | presse, malaxeur, cuve |
| Blaze Burner | foyer à soufflet (un four ouvert, sans créature) |
| Encased Fan | soufflerie |
| Mechanical Saw, Drill, Harvester | scie circulaire, foreuse, faucheuse |
| Deployer, Mechanical Arm | main mécanique, bras articulé |
| Depot, Funnel, Chute | établi de pose, trémie de bande, goulotte |
| Mechanical Piston, Bearing, Gantry | vérin, pivot, portique |
| Super Glue | chevilles d'assemblage |
| Wrench | clé à molette |

Matériaux (choix 5) : bois et fer pour débuter, **fer-blanc** (fer et étain) pour les machines,
**maillechort** (cuivre et nickel) pour la précision. L'étain et le nickel existent déjà dans `core`,
mais seuls les mondes de génération récente (v3 et après) ont leurs minerais.

## Conception technique

Principe : **le moteur fournit des mécanismes généraux et rapides, le mod décrit son contenu en
données** et n'utilise un script que pour ce qui est particulier. Tout mod pourra donc ajouter ses
roues, ses machines et ses recettes. C'est la suite logique de « un mod de référence écrit avec la
seule API publique ».

### 1. Le graphe de rotation (natif)

Un bloc déclare dans `blocks.ron` comment il transmet. Esquisse :

```ron
(id: "mecanique:large_gear", states: [Axis],
 kinetic: (links: [ShaftEnds, LargeTeeth]))
(id: "mecanique:millstone",
 kinetic: (links: [ShaftOn([NegY])], impact: 3.0))
```

- Liaisons : bout d'arbre (×1), petites dents côte à côte (−1), petite et grande roue en diagonale
  (rapport 2), renvoi d'angle, courroie entre deux poulies. Le voisinage n'est plus limité aux six
  faces : les diagonales comptent.
- Chaque pièce reçoit un **rapport** par rapport à la source ; sa vitesse est
  `vitesse de la source × rapport`.
- Bilan : `offre = Σ capacité × |vitesse produite|`, `demande = Σ impact × |vitesse reçue|`.
- Conflit (sens contraires, boucle incohérente, vitesse au-delà du plafond) ou demande trop forte :
  le réseau **se bloque** et l'indique (choix 4).
- Le graphe n'est reconstruit que quand un bloc change, comme aujourd'hui. Un tick ne coûte que les
  sources et les machines.
- **Compatibilité** : un `conduit: Kinetic` sans bloc `kinetic:` garde le comportement actuel
  (six faces, ×1, impact fixe). L'arbre, le moteur, le ventilateur et l'hélice du jeu de base ne
  changent pas et se raccordent au nouveau système.
- Les vitesses ne sont pas sauvegardées pour les pièces de transmission : elles se recalculent.
- Code dans de nouveaux fichiers (`tech/kinetics/`) : `networks.rs` fait déjà 2 072 lignes sur les
  2 500 autorisées.

### 2. Les pièces animées

Les boîtes tournantes sortent du maillage du chunk et sont dessinées **en instances** : une forme par
type de pièce, une instance par bloc, un angle calculé sur le GPU depuis la vitesse de son réseau.
L'angle reste continu quand la vitesse change, et les dents de deux roues voisines sont décalées pour
s'emboîter. Les formes peuvent déborder de la case (de −8 à 24) pour les grandes roues, sans changer
la collision. Le serveur envoie au client un message de vitesses par réseau quand elles changent,
donc le protocole multijoueur monte d'une version. La phase 0 mesure ce rendu avec 10 000 pièces avant
de s'engager.

### 3. Les courroies (natif)

Une courroie va d'une poulie à une autre (24 blocs au plus, à plat puis en pente). Elle garde la
liste de ses objets et leur position le long de la bande ; la vitesse vient de la rotation. On
enregistre la date d'entrée de chaque objet plutôt que sa position, pour que le client l'interpole et
que rien ne soit réécrit à chaque tick. Les machines placées au-dessus travaillent les objets au
passage. Entrées et sorties par trémies, avec filtre.

### 4. Les machines et les recettes

- Un comportement natif `core:processor`, réglé par des données (type de recette, cases, source
  d'entraînement, travail au bloc ou sur la courroie). Meule, presse, scie, malaxeur et broyeur ne
  demandent alors aucun script.
- Recettes étendues, sans casser les fichiers actuels : fluides en entrée et en sortie, sorties à
  probabilité, niveau de chaleur requis, suite d'étapes.
- L'explorateur de recettes montre ces nouveaux types.
- La fiche de visée affiche vitesse, offre et demande. Elle remplace les compteurs et jauges.

### 5. Agir sur le monde

Nouvelles fonctions de l'interface des mods (dans `crates/mod_sdk/hooks.ron`) : objet tenu et face
cliquée, son au bloc, lister, créer et prendre des objets au sol, casser un bloc comme un outil d'un
certain palier (butin compris), poser un bloc depuis un inventaire, dureté d'un bloc. Le casseur
devra respecter les mêmes règles de butin et de quêtes qu'un joueur.

### 6. Les structures entraînées

- Un second type de sous-grille, **entraînée** : pas de gravité, un mouvement imposé (translation sur
  un axe ou rotation autour d'un axe) à la vitesse du réseau, arrêt si quelque chose gêne.
- Sélection par **chevilles d'assemblage** (choix 9), pour ne jamais emporter la maison avec la porte.
- Première étape : translations et rotation verticale, que le moteur sait déjà afficher et porter. La
  rotation autour d'un axe horizontal demande une orientation complète dans le shader, les collisions
  et la sauvegarde ; le joueur ne sera pas porté sur ces pièces au début.
- Les foreuses et faucheuses emportées doivent atteindre les blocs du monde depuis leur grille.

## Les phases

Tailles relatives : S, M, L, XL. Ce ne sont pas des durées.

### Phase 0 : faire de la place (S)

- **Mod** : retirer la Fonderie, les portails, la diode, le clapet, leurs quêtes et recettes ; les
  déplacer selon les choix 2 et 3. La manivelle, la presse et les courroies continuent de marcher.
- **Moteur** : essai jetable du rendu en instances, avec mesure (10 000 pièces).
- **Fin** : un monde existant s'ouvre, les anciens portails sont des blocs inconnus, un monde quitté
  dans la Fonderie se rouvre correctement, tests verts.

**Mesure du rendu en instances** (26 novembre 2026, M3 Pro, version optimisée, image de 1920×1080
dessinée hors écran). Pire cas : chaque boîte d'une pièce est un cube instancié, et toute la liste est
refaite, triée et renvoyée à chaque image.

| Pièces (boîtes par pièce) | Instances | Liste, CPU | Envoi, CPU | Scène, GPU |
|---|---|---|---|---|
| 1 000 (10) | 10 000 | 0,02 ms | 0,13 ms | 0,5 ms |
| 10 000 (4) | 40 000 | 0,10 ms | 0,48 ms | 1,3 ms |
| 10 000 (10) | 100 000 | 0,24 ms | 1,18 ms | 2,9 ms |
| 10 000 (24) | 240 000 | 0,61 ms | 3,18 ms | 2,6 ms |

Une image à 60 par seconde dure 16,7 ms : **le rendu en instances convient**. Les temps de GPU ont du
bruit (la dernière ligne n'est pas plus rapide que la précédente pour une bonne raison connue), et
l'ombre du soleil n'est pas mesurée à part. La phase 1 fera mieux que cet essai : la liste ne sera
renvoyée que quand un bloc change, et l'angle sera calculé sur le GPU.

### Phase 1 : la rotation qui se voit (L)

- **Moteur** : graphe à rapports, pièces animées, grandes formes, message de vitesses, face et objet
  tenu dans l'interface des mods, son au bloc.
- **Mod** : arbre, petite et grande roue, renvoi d'angle, embrayage et inverseur (commandés par les
  circuits), manivelle, roue à aubes, clé à molette, fiche de visée.
- **Fin** : une roue à aubes entraîne un train d'engrenages visible ; changer une roue change la
  vitesse ; une surcharge fige tout et dit pourquoi. La presse actuelle marche toujours.

### Phase 2 : transformer (L)

- **Moteur** : `core:processor`, recettes avec fluides, hasard et chaleur, explorateur de recettes.
- **Mod** : meule, presse réécrite, scie, cuve et malaxeur, foyer à soufflet, fer-blanc, nouvelles
  recettes et quêtes.
- **Fin** : du minerai au fer-blanc sans four ; 10 000 machines actives mesurées sous le budget.

### Phase 3 : les courroies (L)

- **Moteur** : courroies natives et leur rendu, objets au sol dans l'interface des mods.
- **Mod** : courroie, établi de pose, trémies, goulotte, soufflerie (laver, cuire, fumer), broyeur à
  rouleaux, filtres.
- **Fin** : une chaîne complète, du coffre de minerai au coffre de plaques, sans clic ; l'Entrepôt
  fonctionne avec.

**Point d'étape** : à ce stade le mod se joue. On décide ensemble de la suite après un essai.

### Phase 4 : agir sur le monde (M)

- **Moteur** : casser, poser, utiliser depuis une machine ; pompes entraînées sur les réseaux de
  fluide existants.
- **Mod** : foreuse, faucheuse, scie à arbres, main mécanique, pompe, machine à piston (vapeur, avec
  foyer et réservoir d'eau).
- **Fin** : une carrière fixe et une ferme automatiques.

### Phase 5 : les structures animées (XL)

À faire en trois lots, chacun vérifié : **5a** vérin (translation) et chevilles ; **5b** pivot
vertical, portes et plateaux tournants ; **5c** rotation horizontale, moulin à toile, portique et
wagonnet porteur.

- **Fin** : un tunnelier et un moulin fonctionnent, et un monde sauvegardé en mouvement se recharge.

### Phase 6 : l'usine avancée (L)

Assemblage par étapes, assembleur en grille, bras articulé, régulateur d'allure, programmateur de
rotation, maillechort, chapitre de quêtes et pages de guide complets.

### Hors périmètre

Trains (le jeu a déjà ses rails et wagons), colis et commandes de la 6.0, schémas et canon à
construire, tutoriels animés (le guide et les quêtes les remplacent), compatibilité avec des addons.
Les trains, les colis et les gabarits sont repris dans `plan-mecanique-2.md`, à valider.

## Valeurs de départ proposées

Elles sont à nous, vivent dans les données et se règlent après essai. Plafond : 192 tr/min.

| Source | Vitesse | Capacité par tr/min | Offre |
|---|---|---|---|
| Manivelle | 24 | 6 | 144 |
| Roue à aubes | 12 | 24 | 288 |
| Machine à piston | 48 | 128 | 6 144 |

| Machine | Impact par tr/min |
|---|---|
| Soufflerie | 2 |
| Meule, scie, pompe | 3 |
| Malaxeur, foreuse, vérin, pivot | 4 |
| Presse | 6 |
| Broyeur (par rouleau) | 8 |

Repère : une manivelle suffit exactement à une presse à 24 tr/min.

## Contraintes pour l'agent

- Une phase à la fois, avec un commit par lot et un compte rendu à benji (il apprend Rust : expliquer
  ce qui est fait, avec des résultats concrets).
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace --no-fail-fast`, `cargo xtask check-arch`, `cargo xtask hooks --check`,
  `cargo xtask test-mod mecanique`. Mesures avec `cargo bench -p engine_voxel --bench machines`.
- La génération v1 reste figée ; les nouveaux blocs de `core` vont à la fin du fichier ; le format des
  chunks ne change pas ; aucun fichier de réexport ; aucun fichier au-delà de 2 500 lignes
  (`registry.rs` en a 2 153, `mesh.rs` 2 191).
- Essais en jeu dans un dossier de sauvegardes à part (`VOXEL_SAVES`, `VOXEL_CONTROL`), sans toucher
  aux mondes existants.

## Les choix à faire

La première option de chaque ligne est la recommandation.

| N° | Question | Options |
|---|---|---|
| 1 | Jusqu'où s'engager maintenant ? | **phases 0 à 3 puis point d'étape** · toutes les phases · phases 0 et 1 seules |
| 2 | La Fonderie et ses portails ? | **les déplacer dans un petit mod `fonderie`** (les portails déjà posés deviennent inconnus) · les supprimer · les garder dans Mécanique |
| 3 | La diode et le clapet ? | **dans `mods/example`** · supprimés · dans le jeu de base |
| 4 | Surcharge ou conflit ? | **le réseau se bloque, rien ne casse** · des pièces cassent, comme dans Create |
| 5 | Les matériaux ? | **fer-blanc puis maillechort** · bronze et acier de la Forge (Mécanique en dépendrait) · fer et cuivre seulement |
| 6 | Les blocs de rotation du jeu de base ? | **inchangés, raccordés au nouveau système** · remplacés par les nouvelles règles |
| 7 | Que faut-il à la roue à aubes ? | **de l'eau contre ses aubes, sens réglé à la clé** (simple, nos mers sont immobiles) · un vrai courant, à ajouter à la simulation des fluides |
| 8 | Le transport instantané d'objets ? | **gardé sous la forme d'un tube séparé** (utile à l'Entrepôt) · supprimé au profit des seules courroies |
| 9 | Choisir les blocs d'une structure ? | **chevilles d'assemblage explicites** · tout bloc relié, comme l'assembleur actuel |
