# Plan : des structures mobiles qui volent, flottent et roulent

Rédigé le 3 décembre 2026. benji a donné le dépôt de **Create Aeronautics** (Simulated Project).
**Validé par benji le 3 décembre (« GO ») ; la phase 0 est faite (section 8), le jeu n'est pas encore modifié.** Comme pour les autres plans, on reprend des
idées de jeu, jamais le code, les textures, les modèles, les sons ni les noms.

## 1. Ce que fait le dépôt étudié

Le projet a trois modules : **Simulated** (assemblage, composants, outils), **Aeronautics** (air
chaud, hélices, pierres volantes) et **Offroad** (roues). La physique vient d'une bibliothèque à
part, **Sable**, qui ajoute des « sous-niveaux » mobiles à Minecraft et s'appuie sur **Rapier**, un
moteur physique écrit en Rust.

| Mécanique | Principe chez eux | Chez nous aujourd'hui |
|---|---|---|
| Assemblage | un bloc assembleur et de la colle délimitent la structure | assembleur : prend tout ce qui touche, sauf le terrain |
| Ballon | une enveloppe fermée que des brûleurs remplissent d'air chaud | un bloc « ballon » à portance fixe |
| Hélices | un palier fait tourner des pales construites en blocs, poussée selon pales et vitesse | un bloc hélice, poussée selon la rotation reçue |
| Pierre volante | un matériau qui annule la gravité et freine à basse vitesse | rien |
| Palier tournant | une structure articulée sur une autre | pivot et charnière, mais seulement sur le monde |
| Cordes, treuil | des liens souples entre structures | poulie verticale seulement |
| Véhicules terrestres | des roues sur les structures | wagonnets et trains sur rails seulement |

Sources : [dépôt](https://github.com/Creators-of-Aeronautics/Simulated-Project),
[page Modrinth](https://modrinth.com/mod/create-aeronautics),
[Sable](https://github.com/ryanhcode/sable),
[wiki communautaire](https://createaeronautics.miraheze.org/wiki/Aeronautics).

**Limites de l'étude** : le wiki est en cours de refonte, je n'ai pas lu les pages Offroad et treuil
(introuvables) et je n'ai pas essayé le mod en jeu. Leur code est annoncé sous MIT, leurs assets
« tous droits réservés », Sable sous PolyForm Shield (d'après Modrinth). On n'en copie rien.

## 2. Ce qui existe déjà et qu'on garde

La phase 9d a posé presque toute la plomberie. Il ne manque pas un système, il manque une **vraie
physique**.

| Brique | Où | Réutilisation |
|---|---|---|
| `SubGrid` : un petit monde local, extraction, repose | `engine_voxel/src/motion/subgrid.rs` | telle quelle ; l'angle devient une orientation 3D pour les vaisseaux |
| Machines, réseaux, ticks à bord (`GridPos`) | `grid.rs`, `tech/networks.rs` | tel quel : ils ignorent le mouvement |
| Physique à 4 degrés de liberté | `motion/ship.rs` | remplacée ; ses tests servent de référence |
| Joueur porté, calculé dans le repère du pont | `voxel_sim/src/vehicles/ships.rs` | à étendre au pont penché |
| Chevilles d'assemblage | `motion/pegs.rs` | délimiter un vaisseau |
| Structures entraînées, voitures de train | `motion/drive.rs`, `motion/track/car.rs` | gardent leur mouvement imposé |
| Maillage et dessin d'une structure (ombres comprises) | `chunk_shader.wgsl`, `Renderer::set_mesh_transform` | le champ `lean` (axe + angle) peut déjà porter une rotation 3D complète |
| Réplique réseau (`GridBlocks`, `Moves`, `NetId`) | `voxel_sim/src/net/` | pose enrichie d'un quaternion |
| Rotation, vapeur, fluides, coffres, signaux | mod Mécanique | moteurs, combustible, commandes |
| Vent du monde (direction et force) | `world/weather.rs` | pousse ballons et voiles |

Ce qui manque aujourd'hui :

- un vaisseau ne tangue pas, ne roule pas, ne bascule pas ;
- tous les blocs pèsent pareil ;
- deux structures se traversent ;
- vu du code, la coque d'un vaisseau n'arrête pas un joueur qui n'est pas monté sur son pont ;
- on ne peut ni poser ni casser un bloc à bord ;
- un joueur porté est simulé par le serveur seul, donc il sentira la latence en LAN.

## 3. Choix d'architecture

### 3.1 La physique rigide : `rapier3d`

| Option | Pour | Contre |
|---|---|---|
| **A. `rapier3d` (recommandé)** | rotation 3D, collisions entre corps, articulations, sommeil, collisionneur voxel prévu pour ce cas | grosse dépendance ; sa version 0.36.1 utilise glam 0.33, nous 0.34 : une conversion à la frontière |
| B. Étendre notre `ship.rs` | lisible, sans dépendance, très formateur | collisions entre corps tournés, empilements et articulations sont des mois de réglages fragiles |

Le commentaire de `ship.rs` l'annonçait : Rapier devient utile « le jour où les structures devront
tanguer, se heurter entre elles ou rouler ». C'est ce plan.

Règle : **Rapier reste enfermé dans un module** (`engine_voxel/src/motion/body/`). Le jeu ne voit
que nos types (`SubGrid`, `Vec3`, `Quat`). On peut ainsi changer de bibliothèque, et la différence
de version de glam ne se voit qu'à un endroit.

```
blocs d'une SubGrid ──► masse, centre de masse, inertie   (nos densités)
                    └─► collisionneur voxel               (Rapier)
blocs actifs ──► forces appliquées en un point (portance, poussée, traînée)
Rapier avance d'un pas (60 Hz) ──► position + orientation recopiées dans la SubGrid
```

Trois sortes de corps :

- **dynamique** : les vaisseaux et véhicules libres ;
- **cinématique** (on impose sa place, il pousse les autres) : vérins, pivots, voitures de train,
  qui gardent leur code actuel ;
- **fixe** : le terrain.

Tout n'est pas pris dans Rapier : le joueur, les créatures, les wagonnets et les fluides gardent
notre physique.

### 3.2 Les collisions avec le monde voxel

- Le monde n'est **jamais** donné en entier à Rapier. Autour de chaque corps éveillé, on construit des
  collisionneurs par tranche de chunk (`Voxels`, un par section), gardés en cache, retouchés quand un
  bloc change, jetés quand plus personne n'est près.
- Chaque structure a son propre collisionneur `Voxels` en coordonnées locales. La version de `parry3d`
  que Rapier utilise contient les contacts voxels contre voxels ; **leur tenue et leur coût sont à
  mesurer (phase 0)**. Repli : des boîtes fusionnées, comme le maillage glouton.
- Dalles, escaliers, barrières et cases taillées ne sont pas des cubes : leurs boîtes
  (`World::collision_boxes`) vont dans un second collisionneur composé.
- Un corps dont le terrain voisin n'est pas chargé est **figé**.
- La flottaison, la portance et la traînée restent calculées par nous (Rapier ne connaît pas l'eau).

### 3.3 Les personnes à bord

- On garde l'idée actuelle : physique du joueur dans le repère de la structure. Le pont « retient »
  jusqu'à environ 35° de penchant (la gravité suit alors le pont) ; au-delà, on tombe dans le monde.
  La caméra reste droite.
- De l'extérieur : le corps du joueur ou d'une créature est testé aussi contre les structures proches,
  dans leur repère. Précis tant qu'elles penchent peu, approché au-delà.

### 3.4 Le réseau local

- **Le serveur seul simule les structures.** Pas besoin de physique déterministe entre machines, et
  le client ne dépend pas de Rapier pour dessiner.
- `Moves` transporte position, orientation (quaternion) et vitesses à 20 Hz ; le client interpole,
  comme aujourd'hui.
- `GridBlocks` renvoie toute la structure à chaque changement : acceptable jusqu'à 4 096 blocs tant
  qu'on n'édite pas. Avec l'édition à bord (phase 3), on envoie les cases changées.
- Joueur porté : le client **prédit sa marche dans le repère du pont** et envoie une position locale ;
  le serveur la vérifie. La structure peut avoir 50 ms de retard sans que la marche en pâtisse.
- Le pilote envoie des intentions (manche, gaz, brûleur), jamais une position.
- La version du protocole (16 aujourd'hui) monte à chaque phase qui touche les messages.

### 3.5 Sauvegarde et compatibilité

- `grids.bin` reçoit une nouvelle marque (comme `g2`, `g3`) : orientation et vitesses angulaires. Les
  vaisseaux existants se rechargent à plat.
- Une masse par bloc (`mass:` dans `blocks.ron`, 1 par défaut) : les mods la règlent en données.
- Repose dans le monde : seulement presque à plat ; on redresse, puis on arrondit au quart de tour.

### 3.6 Où ranger le code (règles `check-arch`)

Plusieurs dossiers sont à la limite de 20 fichiers (`voxel_sim/src/server`, `voxel/src/render` ;
`voxel_sim/src/railway` en a 19). Le neuf va donc dans des sous-dossiers :

- `engine_voxel/src/motion/body/` : Rapier, masses, collisionneurs, forces ;
- `voxel_sim/src/vehicles/flight/` : brûleurs, hélices, commandes, passagers ;
- `voxel/src/vehicles/` : dessin des rotors, cordes, instruments ;
- `mods/envol/` : le contenu (blocs, objets, recettes, quêtes, textures).

## 4. Le contenu : le mod « Envol »

Nom provisoire. Il dépend de Mécanique. Tout est original ; les valeurs seront les nôtres.

| Élément | Ce qu'il fait | Ce qui le distingue |
|---|---|---|
| Voilure et **brasero de gonflage** | une enveloppe fermée se remplit ; portance selon le volume | le brasero **brûle du combustible** des coffres du bord ; une déchirure fait fuir l'air |
| **Moyeu de rotor** et pales | des pales bâties en blocs, qui tournent vraiment ; poussée selon pales, vitesse, altitude | l'hélice actuelle reste la petite version |
| **Aérolithe** | un cristal qui porte et amortit, hauteur réglée par signal | un minerai rare à extraire, pas un liquide à faire durcir |
| Ailes, dérive, **gouvernes** | portance et traînée selon la vitesse | le vent du monde agit dessus |
| **Poste de pilotage**, gyroscope, altimètre, boussole | commandes et instruments reliés aux signaux | s'appuie sur la barre et les circuits actuels |
| Ancre et **amarre** | immobiliser, accoster, transférer objets, fluides et énergie | réutilise les réseaux |
| Roues et suspensions | véhicules terrestres | moteurs de Mécanique |
| Pivot de bord, corde, treuil | articulations et charges suspendues | articulations Rapier |

## 5. Les phases

Chaque phase se termine par des tests, un essai en jeu à deux fenêtres, la documentation et un commit
local (pas de push). L'estimation est en **séances de travail** (un fil d'une demi-journée environ).
Elle est grossière, surtout pour les phases 1, 2 et 7.

| Phase | Ce que le joueur gagne | Ce qu'on fait | Réutilise | Séances | Risque |
|---|---|---|---|---|---|
| **0. Essai de faisabilité** | rien de visible, une décision chiffrée | branche à part : Rapier, un radeau et une coque contre un sol et entre eux ; mesures | `SubGrid`, bench | 1 | faible |
| **1. Corps rigide** | les vaisseaux tanguent, roulent, tombent, se cognent entre eux | `motion/body/`, masses, flottaison et forces par point, orientation 3D, dessin, sauvegarde, réseau ; vérins et trains en cinématique | `ship.rs` (tests), shader | 3 à 4 | élevé |
| **2. Monter à bord** | marcher sur un pont qui penche, être arrêté par les coques, sans à-coups en LAN | collisions personnes et créatures, prédiction locale | `OnGrid`, `predicted.rs` | 2 à 3 | élevé |
| **3. Construire et assembler** | choisir ce qui part, modifier à bord, couper un vaisseau en deux, jeter l'ancre | chevilles, édition de grille, découpe en composantes, envoi des différences | `pegs.rs`, `BlockAccess` | 2 à 3 | moyen |
| **4. Air chaud et rotors** | de vrais dirigeables pilotables | mod Envol : voilure, brasero, rotor, poste de pilotage, altimètre, vent, quêtes | Mécanique, vapeur, fluides | 3 | moyen |
| **5. Ailes et aérolithe** | avions, planeurs, îlots bâtis qui flottent | aérodynamique simplifiée, gouvernes, gyroscope, minerai | vent, circuits | 2 à 3 | réglage du ressenti |
| **6. Roues** | voitures, charrettes à moteur | suspension par lancer de rayon, direction, adhérence | cinétique | 2 | moyen |
| **7. Liens** | rotors orientables, grues, charges suspendues, amarrage | articulations, cordes, transferts entre grilles | pivot, poulie, réseaux | 3 à 4 | élevé |

**Total : 18 à 23 séances.** Le premier ensemble jouable (phases 0 à 4) en demande **11 à 14**.

### Critères de fin

- **Phase 0** : 10 structures de 500 blocs et 1 de 4 096 posées, en chute et en choc ; objectif
  moins de 4 ms par pas en release sur le Mac, aucune traversée à 24 blocs/s, pas de tremblement au
  repos. On mesure aussi le temps de compilation ajouté. Si l'objectif échoue : essayer les boîtes
  fusionnées avant de revoir le choix.
- **Phase 1** : les tests actuels de `ship.rs` passent (adaptés) ; un radeau chargé d'un côté
  s'incline ; deux bateaux se heurtent ; une ancienne sauvegarde se recharge.
- **Phase 2** : à deux avec 150 ms de latence simulée (`VOXEL_NET_LAG`), marcher sur un pont qui
  avance et roule sans saccade ni chute à travers.
- **Phase 3** : poser, casser et scier une structure en vol ; la masse suit.
- **Phase 4** : en partant de zéro en survie, bâtir un dirigeable, le gonfler, voler jusqu'à un point,
  se poser ; un passager invité fait tout le trajet.
- **Phases 5 à 7** : un avion décolle d'une piste et revient ; une voiture monte une pente d'un bloc
  avec un escalier ou une rampe ; une grue embarquée soulève une caisse.

### Après, si l'envie est là

Lumière et ombres propres à bord, fluides qui coulent dans une coque, dégâts de collision, structures
de plus de 4 096 blocs, pilote automatique sur feuille de route, physique sur un autre cœur.

## 6. Les risques

| Risque | Parade |
|---|---|
| Voxels contre voxels instable ou trop cher | phase 0 avant tout ; repli sur boîtes fusionnées |
| Vaisseaux ingouvernables, qui se retournent | portance appliquée au-dessus du centre de masse, amortissement, gyroscope dès la phase 4 |
| Passagers qui glissent ou traversent | repère local conservé ; bot passager dans les tests réseau |
| Casse des trains et contraptions | ils restent cinématiques ; leurs tests tournent à chaque lot |
| Terrain non chargé sous un vaisseau rapide | vitesse plafonnée, corps figé, chunks demandés en avance |
| Dossier partagé avec Codex | signaler tout changement d'autrui avant de commiter |

## 7. Choix à valider

| Question | Recommandation | Autre possibilité |
|---|---|---|
| Moteur physique | **Rapier**, confirmé ou non par la phase 0 | étendre notre corps rigide |
| Où s'arrêter d'abord | **phases 0 à 4** (dirigeables), puis point d'étape | tout enchaîner, ou 0 à 2 seulement |
| Après les dirigeables | **ailes (5)** avant les roues | roues (6) avant |
| Rangement du contenu | **nouveau mod « Envol »** | tout dans Mécanique |
| Ancien bloc ballon et hélice | **gardés** comme versions simples | remplacés |
| Délimiter un vaisseau | **chevilles** ; sans cheville, comportement actuel avec limite | chevilles obligatoires |
| Passagers | **caméra droite**, pont qui retient jusqu'à 35° | caméra qui penche avec le pont |
| Textures et modèles | provisoires par `assetgen`, finition confiée à Codex | tout par la même séance |

## 8. Phase 0 : résultats (3 décembre 2026)

**Décision : on garde Rapier 0.36.1 avec ses collisionneurs `Voxels`.** Le critère de fin est tenu.

Programme et sorties complètes : [`essais/physique-structures`](essais/physique-structures/README.md).
Compilation release sur un MacBook M3 Pro, avec d'autres programmes ouverts. Les structures sont de
vraies `SubGrid` ; le sol est artificiel (plat ou à marches), pas le terrain généré.

| Mesure | Résultat |
|---|---|
| 10 coques de 504 blocs + 1 cube de 4 096, lâchés | 0,45 ms au pire pas (objectif : moins de 4 ms) |
| Les mêmes relancés toutes les 2 s pendant 60 s | 0,35 ms en moyenne, 0,71 ms au pire |
| Au repos | tout s'endort, environ 0,001 ms ; aucune vitesse résiduelle ; posé à 0,0002 bloc près |
| Chocs violents | jusqu'à 12 cases enfoncées d'un demi-bloc entre structures, un instant ; 0 au calme, 0 dans le sol |
| Sol d'un bloc, chute d'une coque | tient 12/12 à 30 et 40 blocs/s ; traversé 1/12 à 50 et 60, 5/12 à 70 |
| La même avec 2 sous-pas par image | tient 12/12 à 48, 60 et 80 blocs/s |
| Deux coques de face | aucune traversée constatée jusqu'à 48 blocs/s de rapprochement ; une paire bien en face se traverse à 90 |
| Détection continue (CCD) de Rapier | sans effet constaté sur les voxels |
| Glisser sur les frontières de sections de terrain | aucun accroc (sursaut de 0,007 bloc/s), cousues ou non |
| Retirer le sol sous une structure endormie | elle se réveille et tombe seule ; 4 096 cases retirées en 0,17 ms |
| Construire le collisionneur d'une section pleine (16³) | 0,21 ms |
| Masse différente par bloc | exacte (masse et centre de masse attendus) |
| Compilation ajoutée, à froid | environ 23 s en debug, 20 s en release (47 paquets dans l'arbre de Rapier, une partie déjà chez nous) |
| Repli « boîtes fusionnées » contre le sol voxel | **écarté** : une grande coque s'emballe (82 blocs/s, 21 ms par pas), des coques restent enfoncées |

Ce que la phase 1 en retient :

- garder le plafond actuel de **24 blocs/s** par structure (48 de rapprochement) et faire **2 sous-pas**
  pour les structures rapides ; ne pas compter sur le CCD ;
- la frontière entre glam 0.34 (nous) et 0.33 (Rapier) tient en trois petites fonctions ;
- le coût est si bas que la simulation peut rester sur le thread du serveur.

Pas essayé : les blocs partiels (dalles, escaliers, cases taillées), l'eau, les articulations, le
terrain généré et chargé en cours de route, Windows.

## 9. Phase 1 : résultats (3 décembre 2026)

Les vaisseaux ont un corps rigide complet : ils tanguent, roulent, tombent et se cognent entre eux.

| Critère de fin | Vérification |
|---|---|
| Les essais de `ship.rs` passent, adaptés | moteur : 644 réussis, 1 ignoré, dont 13 pour `motion/body/` |
| Un radeau chargé d'un côté penche | essai automatique, et en jeu (nacelle à ballons d'un côté : 17°) |
| Deux bateaux se cognent | essais automatiques (empilement, structure menée qui pousse un vaisseau) |
| Une ancienne sauvegarde se recharge | essai automatique sur les formats précédents, qui reviennent à plat |

En jeu aussi : un radeau en porte-à-faux bascule, tombe et flotte à plat ; un passager reste sur un
radeau qui tourne et sur un pont penché ; le penchant survit au rechargement ; une fenêtre qui rejoint
un serveur voit la structure penchée. Pas essayé en jeu : le mouvement continu vu d'un invité, une
collision entre deux vaisseaux, le coût avec de nombreux vaisseaux sur du terrain généré, Windows.

Ce qui change pour le joueur : un vaisseau aux ballons ou au chargement décentrés penche maintenant ;
il ne se repose qu'à moins de 10° ; un pont retient jusqu'à 35°. Protocole réseau 17. Le nouveau
`grids.bin` n'est pas lu par les versions précédentes.

Reste pour la suite : les coques n'arrêtent pas les personnes venues de dehors et la prédiction à bord
est à faire (phase 2) ; construire à bord (phase 3) ; les effets d'objets dans les conduits d'un
vaisseau penché ne suivent que son cap.

## 10. Phase 2 : résultats (3 décembre 2026)

On monte à bord, les coques arrêtent les personnes et les créatures, et le joueur prédit sa marche
sur le pont. Protocole réseau 18.

Essai à deux fenêtres avec `VOXEL_NET_LAG=150` : l'invité est resté sur un dirigeable assemblé sous
ses pieds, qui montait (jusqu'à 2 blocs/s), tournait d'un tour et penchait de 6°. Sans marcher, sa
place sur le pont n'a pas bougé d'un millième de bloc ; sa caméra a tourné avec le pont ; il a marché
puis sauté par-dessus bord. Contre une nacelle penchée de 17°, il s'arrête net.

| Critère de fin | Vérification |
|---|---|
| Marcher à deux avec 150 ms sur un pont qui bouge, sans saccade ni chute à travers | place à bord stable dans l'essai ci-dessus (mesurée, pas filmée) ; pont montant et tournant, pas de translation à l'hélice |
| Les coques arrêtent | essais de `motion/hull.rs`, et en jeu |

L'essai en jeu a trouvé un défaut, corrigé : un corps passait sous un pont en pente ou grimpait un
flanc penché, parce qu'il était repoussé le long des axes penchés. La sortie se fait maintenant selon
la verticale et l'horizontale.

Limites : au-delà de 35° le contact est approché ; les wagons et les objets au sol ne butent pas
contre les coques ; les autres joueurs à bord sont interpolés comme la structure, non mesuré ; le
serveur ne contrôle pas la vitesse d'un joueur à bord (`VOXEL_CHECK_MOVES`).

## 11. Phase 3 : résultats (3 décembre 2026)

Un vaisseau se modifie en vol : on y casse et on y pose des blocs, on le scie en deux, on choisit ce
qui part avec des chevilles et on le retient avec une ancre. Protocole réseau 19, sauvegarde des
structures marquée `g5` (les anciennes se rechargent).

- **Chevilles** : si le bloc de départ de l'assembleur est chevillé, seul le groupe chevillé part ;
  sans cheville, tout ce qui est relié par une face, comme avant (4 096 blocs au plus). Les chevilles
  suivent à bord et reviennent à la repose. Un bloc posé sur un vaisseau chevillé est chevillé au bloc
  visé.
- **Modifier à bord** (`motion/subgrid/edit.rs`, `vehicles/aboard.rs`) : minage avec la durée et le
  butin habituels, pose avec les orientations et les supports ; la masse, le centre de masse et la
  forme du corps suivent.
- **Couper** : les morceaux reliés par une face deviennent des vaisseaux distincts ; le plus grand
  garde l'identité, les autres gardent l'attitude et héritent de la vitesse de leur place.
- **Ancre** (`core:anchor`, une tige de fer, un bâton et trois lingots) : clic droit, la structure
  devient immobile si le sol est à 32 blocs au plus sous l'ancre ; un second clic la relève.
- **Réseau** : seules les cases changées partent (64 au plus, sinon la structure entière).

Essai à deux fenêtres avec `VOXEL_NET_LAG=150` : l'hôte a bâti, assemblé et ancré un dirigeable de
41 blocs à 11 blocs du sol (il est resté immobile, y compris après sauvegarde et rechargement).
L'invité, à bord, a posé une planche, miné quatre blocs (rangés dans son inventaire), puis le dernier
bloc d'une colonne : le vaisseau s'est coupé en 20 et 17 blocs. Sa moitié s'est envolée avec lui de
y 169 à 182 sans que sa place sur le pont bouge ; l'autre, qui portait l'ancre, est restée à 160,9.

| Critère de fin | Vérification |
|---|---|
| Poser, casser et scier une structure en vol | en jeu, sur un vaisseau ancré puis libéré par la coupe ; essais de `vehicles/aboard/tests.rs` |
| La masse suit | essais de `motion/subgrid/edit.rs` ; en jeu, la moitié allégée monte et penche |

Les chevilles et la pose en s'accroupissant n'ont pas été essayées en jeu (les chevilles le sont en
simulation).

Limites :

- seuls les **vaisseaux** se modifient, ni les contraptions ni les wagons ;
- à bord, on ne casse pas une case taillée, on ne pose ni rail ni bogie, ni seau ni fiole ;
- le butin d'un vaisseau va droit dans l'inventaire (les objets au sol ne butent pas contre les coques) ;
- pas de fissure dessinée sur le bloc miné (la barre de progression seule), pas de chaîne d'ancre
  dessinée, et le sol n'est vérifié qu'au moment de jeter l'ancre ;
- les quêtes et les mods ne voient pas les blocs cassés ou posés à bord ;
- les coffres d'un vaisseau ne s'ouvrent pas encore.

## 12. Phase 4 : résultats (3 décembre 2026)

Le mod **Envol** donne de quoi bâtir des dirigeables : voilure, brasero, moteur à braise, moyeu de
rotor, pales, poste de pilotage, altimètre, avec recettes, cinq quêtes et deux pages de guide.
Protocole réseau 20, sauvegarde des structures marquée `g6`.

- **Air chaud** (`motion/air.rs`) : la poche au-dessus des braseros se remplit d'un plafond vers le bas
  (une cloche ouverte suffit, un trou la vide à sa hauteur). Elle gonfle en 20 s, porte moins en
  altitude, freine à la verticale et prend le vent.
- **Combustible** : une réserve par vaisseau, garnie à la main sur un brasero ou un moteur, sinon
  puisée dans les coffres du bord.
- **Rotor** : poussée selon les pales alignées dans son plan et la rotation du moteur à braise ; debout
  il pousse là où regardait celui qui l'a posé, couché il porte.
- **Poste de pilotage** : saut et accroupi pour la flamme, avancer et reculer pour l'allure, gauche et
  droite pour le cap, instruments à l'écran. Chaque joueur tient désormais sa propre barre.

Essai à deux fenêtres, 150 ms : un dirigeable de 234 blocs (125 cases d'air) a décollé, est monté
jusqu'à 280 environ à flamme pleine, a été rechargé depuis la sauvegarde, puis redescendu et amerri en
douceur. L'invité l'a rejoint posé sur l'eau et a fait un second vol (décollage, virage, descente,
amerrissage) sans que sa place sur le pont bouge d'un millième de bloc. L'essai a fait corriger une
montée trop brusque et un moteur qui brûlait sans rien entraîner.

| Critère de fin | Vérification |
|---|---|
| Bâtir, gonfler, voler, se poser, en survie | gonflé au charbon, piloté et posé en jeu ; **bâti par commandes**, pas fabriqué depuis zéro |
| Un passager invité fait tout le trajet | oui, sur le second vol |

Essayés en simulation seulement : le coffre qui alimente le moteur et l'altimètre. Pas essayés du
tout en jeu : les recettes, les quêtes, un rotor couché (sans test dédié), les touches du poste de
pilotage (essayé par la console) et le pilotage par l'invité.

Limites :

- les rotors et les pales **ne tournent pas à l'écran** ;
- le brasero n'a ni flamme ni lueur ;
- un joueur qui quitte à bord d'un vaisseau qui continue de bouger revient dans le vide ;
- les coffres d'un vaisseau ne s'ouvrent pas : on les remplit avant d'assembler ;
- les réglages (portance, vitesses, consommation) n'ont été sentis que sur un seul dirigeable.

## 13. Phase 5 : résultats (ailes et aérolithe)

Ailes, dérive, gouvernes, gyroscope, aérolithe et son minerai, avec recettes, quêtes, pages de guide
et textures provisoires. Protocole réseau 21, sauvegarde des structures marquée `g7`.

- **Surfaces** (`motion/air/wing.rs`) : chaque surface résiste en travers, une aile porte avec la
  vitesse et tient ses ailes à plat. Les ailes ne cabrent ni ne piquent : la queue s'en charge.
- **Manche** : sur un avion, saut et accroupi cabrent et piquent (commande `stick`).
- **Aérolithe** : tient la hauteur où il est, ou celle qu'un altimètre lui signale.

En jeu, un avion à 12 pales (hélice à l'arrière, trois roues) a décollé d'une piste de pierre, est
monté vers 166, a fait demi-tour et est revenu au-dessus de la piste à 161, le passager à bord tout du
long. Au second tour il a décroché dans un virage lent et amerri en douceur. L'essai a fait revoir
deux fois le modèle : des ailes à l'avant rendaient l'avion instable, et après un virage il restait
penché et tournait sans fin.

| Critère de fin | Vérification |
|---|---|
| Un avion décolle d'une piste et revient | décollage et retour en vue de la piste ; **jamais reposé dessus** |

Non essayés en jeu : minerai généré, îlot d'aérolithe (testé en simulation), gyroscope, touches de la
manche (essayée par la console).

## 14. Phase 6 : résultats (roues)

Une roue (`motion/air/wheel.rs`) : suspension réglée sur la masse, adhérence latérale, entraînement
par le moteur à braise, roues avant directrices.

| Critère de fin | Vérification |
|---|---|
| Une voiture monte une pente d'un bloc avec un escalier ou une rampe | oui : à deux fenêtres, 150 ms, l'invité a conduit une charrette de 22 blocs sur une rampe en dalles et un palier, puis a braqué en marche arrière |

Les roues ne tournent ni ne braquent à l'écran.

## 15. Phase 7 : résultats (liens)

Treuil et corde (`motion/link.rs`), pivot de bord et bras (`motion/body/joints.rs`), liens sauvegardés
dans `links.bin`, cordes dessinées chez l'hôte et chez l'invité.

| Critère de fin | Vérification |
|---|---|
| Une grue embarquée soulève une caisse | oui : sur une plateforme à l'ancre, caisse accrochée, levée de 4 blocs, tournée d'un quart de tour et reposée ; actionnée par l'hôte, la corde vue par l'invité |

Le treuil amarre au sol par sa corde (essayé en simulation seulement). Pour charger et décharger, les
**amarres** (ajoutées ensuite, à la demande de benji) : une de départ et une d'arrivée, face à face à
deux blocs au plus. Un clic droit soude les deux structures, ou la structure au sol, à la place
qu'elles occupent. Les objets, le fluide et l'énergie passent alors du bloc derrière le départ (ou de
ce qui arrive à lui par un conduit) au bloc derrière l'arrivée.

En jeu, à deux fenêtres : l'invité a amarré depuis le quai un petit bateau posé sur la piste, et les
40 charbons du coffre du bord sont passés dans le coffre à quai ; le bateau n'a pas bougé. Fluide et
énergie sont essayés en simulation seulement, de réservoir à réservoir et de batterie à batterie.

## À reprendre

Demandé par benji le 3 décembre : les phases s'enchaînent jusqu'à la fin du plan, et ce qui reste de
côté est noté ici. Une première passe a eu lieu le même jour (voir plus bas).

| Origine | Ce qui manque |
|---|---|
| 4 | le brasero a sa flamme mais n'éclaire pas |
| 4 | rien n'a été joué depuis zéro en survie (recettes, quêtes) |
| 4 | pas essayés en jeu : rotor couché (testé sans fenêtre seulement), touches du poste |
| 4 | réglages de vol sentis sur un seul dirigeable |
| 3 | à bord : ni case taillée, ni rail ni bogie, ni seau ni fiole ; fours et autres machines à écran ne s'ouvrent pas ; pas de fissure de minage dessinée |
| 3 | chevilles et pose accroupie pas essayées en jeu |
| 2 | wagons et objets au sol ne butent pas contre les coques ; contact approché au-delà de 35° ; `VOXEL_CHECK_MOVES` ignore le bord |
| 1 | effets des conduits sur un vaisseau penché ; coût avec beaucoup de vaisseaux sur terrain généré ; Windows |
| tout | un test échoue déjà avant ce chantier (`new_worlds_are_v3_old_ones_stay_v1…`) |
| 5 | l'avion n'a jamais été reposé sur la piste ; il ondule en hauteur et décroche dans un virage lent |
| 5 | manche tout ou rien au clavier ; pas d'ailerons ; un rotor ne fait que pousser (il va à l'arrière) |
| 5 | pas essayés en jeu : minerai généré, îlot d'aérolithe, gyroscope, touches de la manche |
| 7 | amarres : fluide, énergie, tubes et câbles branchés dessus, amarrage entre deux vaisseaux en vol jamais essayés en jeu |
| 7 | amarres : rien n'aide à viser (ni aimant ni témoin), on ne peut pas ouvrir leur réserve, et elles ne s'amarrent ni ne se larguent par signal |
| 7 | corde lancée seulement à la verticale et dessinée droite, même molle ; amarrage au sol par corde pas essayé en jeu |
| 7 | pivot à axe vertical seulement, par crans de 45° ; ni rotation ni signal ne passent par l'articulation ; pas de rotor orientable |
| 7 | grue et corde pas actionnées par un invité ; accroché, la charge garde son cap et ne suit pas exactement le bras |
| 5, 6, 7 | recettes et quêtes des nouveaux blocs jamais jouées |

### Première passe

| Ce qui manquait | Fait |
|---|---|
| quitter à bord faisait réapparaître dans le vide | le fichier joueur garde la place à bord (`PlayerSave::deck`) ; la fenêtre attend de voir la structure puis y reprend sa place ; structure disparue, un invité repart du point de départ. Protocole 23. Essayé à deux fenêtres avec 150 ms de retard |
| les coffres d'un vaisseau ne s'ouvraient pas | ils s'ouvrent même en vol et se ferment à plus de 10 blocs ; accroupi un bloc en main, on pose contre. Essayé en jeu |
| une grue tombait avant qu'on atteigne son ancre | accroupi, le poste de montage assemble à l'ancre. Essayé en jeu |
| brasero sans flamme | flamme à la hauteur de la manette tant qu'il reste du combustible. Vue en jeu |
| écran d'une charrette parlant de flamme | la flamme, l'enveloppe et leurs touches ne s'affichent que si le bord en a |
| pas d'instrument de cap | « cap 270° O » au poste, dès qu'un rotor debout, une aile ou une roue dit où est l'avant |
| quêtes et mods aveugles à bord | un bloc cassé ou posé à bord leur est annoncé, avec sa grille |
| pas de chaîne d'ancre | dessinée comme une corde jusqu'au sol |
| rotor couché jamais essayé | il ne pouvait pas soulever ses propres pales : couché, une pale porte quatre fois sa poussée (`ROTOR_LIFT`) |

## Pour Codex (décidé par benji le 3 décembre)

| Origine | Ce qu'il y a à faire |
|---|---|
| 4 | faire tourner les rotors et les pales à l'écran |
| 6 | faire tourner et braquer les roues à l'écran |
| 4 à 7 | les textures du mod Envol (`tools/assetgen/src/textures/flight.rs`), provisoires |
| 7 | des textures propres aux deux amarres (`envol:mooring_out`, `envol:mooring_in`), qui empruntent celles du treuil et du pivot ; distinguer départ et arrivée, et la face d'amarrage (face avant) |

### Passe visuelle

Les moyeux et leurs pales tournent à la vitesse reçue par leur arbre. Les roues roulent selon le déplacement au sol et celles de l’avant suivent le braquage répliqué.

Les textures d’Envol sont dessinées en 16, 32, 64 et 128 px. L’amarre de départ porte un tenon en laiton et celle d’arrivée un logement bleu acier.
