# Plan : une eau plus réaliste

Objectif : que l'eau ait l'air et le comportement d'une vraie eau, sans perdre les performances ni le
style voxel.

![L'eau le 8/12 avant ce plan, graine 7](images/eau-aujourdhui.png)

## Ce qui existe

- **Simulation** (`fluids/sim.rs`) : automate à volume conservé (4096 unités par bloc), pression et vases
  communicants, mers en réservoirs stables, budget de 4 ms par pas, 10 pas par seconde.
- **Rendu** (`chunk_shader.wgsl`) : rides animées et vent, reflet du ciel et des nuages selon l'angle,
  absorption selon la profondeur, reflet du soleil et de la lune, écume de rive, moutons par tempête,
  filets de cascade, ronds du joueur (8 au maximum), caustiques et brume sous l'eau.
- **Physique** : le joueur nage et le courant le pousse ; les vaisseaux flottent (corps rigides Rapier,
  poussée par bloc immergé).

Ce qui manque, visible sur la capture :

1. la falaise ne se **reflète** pas, seul le ciel se reflète ;
2. le fond n'est pas **déformé** par la surface (pas de réfraction) ;
3. la surface est **géométriquement plate** : les vagues ne sont qu'un éclairage ;
4. un impact ne propage rien : pas d'onde qui rebondit sur les rives, pas de sillage derrière un bateau ;
5. une cascade n'a ni bouillon ni brume à son pied.

## Ce que Rapier peut apporter

Rapier simule des corps **solides**. Il n'a aucun solveur de fluide. Il sert déjà là où il est utile :
faire flotter, pencher et heurter les vaisseaux.

Le projet voisin `salva3d` (dimforge, simulation par particules) a une version 0.11.0 compatible avec
notre `rapier3d` 0.36.1 (vérifié sur crates.io le 8/12). **Nous ne le prenons pas pour l'eau du monde** :

- le coût suit le nombre de particules. Estimation, non mesurée : à 8 particules par bloc (aspect grossier),
  un lac de 24 × 24 × 3 blocs fait déjà 14 000 particules ; à 64 par bloc, 110 000. Les mers en demandent
  des millions ;
- il faudrait en plus reconstruire une surface à partir des particules pour la dessiner ;
- il remplacerait l'automate dont dépendent les pompes, les réservoirs, la sauvegarde et le multijoueur.

Il reste possible pour un effet local et décoratif (phase E5, facultative).

## Le compromis retenu

L'automate voxel reste la **vérité** (où est l'eau, combien). Le réalisme vient du **rendu**, d'une petite
simulation de **vagues en 2D** autour du joueur, et du **couplage** avec les corps Rapier.

## Phases

### E1 : reflets du paysage et réfraction (fait le 8/12)

![Après E1, même point de vue](images/eau-e1.png)

Mesuré sur M3 Pro en 2560 × 1440, avec le pack « crepuscule » : 16,8 → 18,0 ms par image sur le lac vu
de haut, 17,0 → 18,7 ms au bord de l'eau. L'option « Reflets et réfraction de l'eau » coupe l'effet
(`waterfx on|off` au pilotage). Limites : un reflet ne montre que ce qui est à l'écran ; du verre ou de
la glace placés **sous** la surface ne se voient plus à travers elle ; sous l'eau, rien ne change.
Le chronomètre GPU (`gpu_timer.rs`) restait figé pendant la mesure : à examiner à part.

Ce qui était prévu :

- Copier l'image et la profondeur de la scène opaque avant la passe translucide.
- Réfraction : lire le fond décalé selon la pente de la surface, absorption selon la vraie distance.
- Reflets en espace écran (marche de rayon dans la profondeur), repli sur le ciel actuel.
- Écume de contact autour de tout bloc qui perce la surface.
- Code dans un nouveau module et un `water.wgsl` à part (`renderer.rs` est à 2434 lignes sur 2500).
- Option dans les réglages ; coût GPU mesuré avec `gpu_timer.rs`, avant et après.
- Limite connue : un reflet en espace écran ne montre que ce qui est déjà à l'écran.

Livrable : captures avant et après au même endroit.

### E2 : de vraies vagues (fait le 8/12)

- Houle au sommet (`water.wgsl`), seulement sur les coins de pleine eau calme : le maillage les marque
  et garde un quad par bloc pour eux. Rives, chutes, eau qui coule et nénuphars ne bougent pas.
- Ondes (`engine_render/src/water/ripples.rs`) : grille de 256 × 256 sur 64 blocs, côté processeur
  (0,33 ms par pas). Nage, plongeons, objets, créatures, autres joueurs, structures et pluie.
- Mesuré en 2560 × 1440 au large : environ +0,5 ms par image et +165 Mo de maillages (+7 %). Sur le
  lac, l'écart de temps est dans le bruit.
- Limites : une seule altitude d'eau a des ondes à la fois ; au ras de la surface, une crête peut
  passer devant les yeux sans que la vue sous l'eau s'active ; les sillages de bateaux n'ont pas été
  essayés en jeu.

Ce qui était prévu :

- Déplacer les sommets de la surface (faible amplitude : les rives en blocs doivent rester propres).
  Le maillage fusionne les faces : il faudra subdiviser l'eau près de la caméra.
- Champ de hauteur 2D autour du joueur (équation d'onde) : plongeons, sillages, pluie, ondes qui
  rebondissent sur les rives. Il remplace les 8 ronds.

Livrable : une vidéo courte.

### E3 : courant, cascades, écume (fait le 8/12)

- Écoulement sans paliers : la réplique du client compare le chunk reçu à l'ancien
  (`fluids/trail.rs`), le maillage note d'où part chaque coin de surface (`mesh/motion.rs`, octet haut
  de `position.w`) et le shader l'y fait glisser en 0,1 s. Rien ne change au serveur ni au protocole.
- Courant : une surface en pente charrie des filets d'écume dans le sens de la pente, plus vite quand
  elle penche. Le ressac des rives est réservé à l'eau au repos (sur l'eau qui coule il dessinait des
  courbes de niveau).
- Pied de cascade (`render/water_fx/falls.rs`) : gouttes, brume et surface qui bouillonne. Les pieds
  sont cherchés autour du joueur, 4000 cases par image : 0,05 ms par image.
- Limites : les rivières générées sont des réservoirs plats, donc sans courant visible. Une eau qui
  disparaît d'une case s'efface d'un coup, sans glisser. Le bouillon suit la limite d'E2 (un seul
  niveau d'eau à la fois porte les ondes). Coût graphique du courant et de la brume non mesuré.

### E4 : objets et bateaux (fait le 8/12)

- La houle existe côté processeur (`engine_voxel/src/fluids/swell.rs`), avec les mêmes trois trains de
  vagues que le shader (un test le vérifie). Elle ne dépend que du lieu, de l'heure du serveur
  (`ServerMsg::Tick`) et de la couverture du ciel : rien de plus ne passe sur le réseau.
- Vaisseaux : la flottaison de chaque bloc suit la vague sous lui, d'où le pilonnement, le roulis et
  le tangage. Le courant les entraîne.
- Objets, créatures et autres joueurs qui flottent : la houle les balance à l'écran. Ils suivaient
  déjà le courant.
- Mesuré en jeu sur un radeau de 15 blocs : quelques centimètres de haut en bas et environ 2° de
  balancement par beau temps, le double sous l'orage.
- Limites : le mouvement reste discret car la houle d'E2 ne fait que quelques centimètres. La caméra du
  joueur ne se balance pas quand il nage. Les rivières générées n'ont pas de courant.

### E5 (facultative) : essai `salva3d` (fait le 8/12)

Prototype à part dans `exercises/fluide_salva` (hors de l'espace de travail, le jeu n'en dépend pas) :
un seau versé dans une cuve de 2,4 blocs de côté où flotte un cube Rapier.

![Le prototype](images/eau-e5.png)

Coût d'un pas de 1/60 s sur M3 Pro, simulation seule :

| Particules | 12 fils | 1 fil |
| --- | --- | --- |
| 270 | 1,4 ms | 0,9 ms |
| 1 000 | 2,2 ms | 3,3 ms |
| 2 600 | 3,4 ms | 8,6 ms |
| 7 800 | 9,6 ms | 34 ms |

- Ça marche avec notre Rapier : le cube flotte à moitié, penche et dérive sous le jet.
- Il faut poser des points sur les faces du corps qui flotte (`StaticSampling`) : au contact seul, le cube
  restait posé sur l'eau. Sous 1 000 particules, il coule ou flotte mal.
- Pour le jeu, il manquerait le dessin de la surface sur la carte graphique, les collisions avec le terrain
  en voxels et le lien avec les quantités de l'automate.

**Recommandation : ne pas l'intégrer.** Un seul seau prend déjà un cinquième d'une image sur tous les
cœurs, ceux qui servent aussi aux chunks, pour un effet purement décoratif.

### Retouches : éclaboussures, rivage, chute (fait le 8/12)

- Les gouttes sont des traînées face à la caméra, étirées selon leur vitesse (`engine_render/src/drops.rs`,
  `shader.wgsl`). Un plongeon donne une couronne, un jet central, des embruns et un souffle d'eau
  pulvérisée.
- Les chocs et les pieds de chute laissent de l'écume sur l'eau : un canal de plus dans la grille des
  ondes (`water/ripples.rs`), qui s'efface en quelques secondes et se troue en vieillissant.
- Rivage : le maillage note à chaque coin la distance au bloc plein le plus proche, jusqu'à 3 blocs
  (`mesh/shore.rs`, dans `normal.w`). Le shader en tire un liseré qui respire et des vaguelettes qui
  avancent vers la berge.
- Chute : la nappe est faite de bruit, suit la durée de la chute (elle s'étire et accélère), se déchire
  et blanchit vers le bas, et ses côtés ondulent. La hauteur sous le sommet est dans `position.w`.
- Corrigé au passage : sur une eau très mince, les ondes se croyaient au sec.
- Coût : environ 0,4 ms de plus pour mailler un chunk tout en surface d'eau (1,5 à 1,9 ms), sur un
  thread de fond.

## Règles

- Les packs de shaders gardent le contrat `TerrainEffect` V1.
- `cargo xtask check-arch` reste vert.
