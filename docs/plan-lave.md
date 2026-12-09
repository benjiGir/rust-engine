# Plan : une lave plus réaliste et plus vivante

Objectif : que la lave ait l'air lourde, chaude et dangereuse, qu'elle coule sans paliers, et qu'elle
crache de vraies projections capables de mettre le feu, sans perdre les performances ni le style voxel.

![La lave le 8/12 avant ce plan, graine 7](images/lave-aujourdhui.png)

## Ce qui existe

- **Simulation** (`fluids/sim.rs`) : le même automate à volume conservé que l'eau. La lave avance une
  fois sur six (toutes les 0,6 s) et fige en roche volcanique au contact de l'eau.
- **Rendu** (`lava.wgsl`) : une matière procédurale animée (convection, plis, croûte), opaque, sur une
  surface géométriquement plate. Lumière 15.
- **Effets** (`render/lava_fx.rs`) : bulles qui éclatent en petites gouttes (48 et 192 au maximum),
  purement décoratives et propres à chaque joueur.
- **Danger** : 4 points de vie par seconde et un déplacement ralenti.

Ce qui manque :

1. la surface ressemble à une peinture marbrée : un motif serré, partout pareil, sans relief ;
2. une coulée avance par à-coups de 0,6 s (le lissage de l'eau ne s'applique pas à elle) ;
3. rien ne distingue un lac, une coulée, un front qui refroidit, une chute ;
4. les gouttes sont minuscules, retombent sans laisser de trace et n'ont aucun effet ;
5. **le jeu n'a pas de feu** : aucun bloc n'est inflammable. Il faut le créer.

## Principes

- L'automate voxel reste la **vérité**. Ni Rapier ni `salva3d` : le premier ne simule pas de fluides,
  le second coûtait déjà 3,4 ms pour un seau d'eau (voir `plan-eau.md`, E5).
- L'apparence vit chez le client. Ce qui **change le monde** (projection qui allume, feu qui se
  propage) est décidé par le serveur, pour que tous les joueurs voient la même chose.
- On réutilise le travail sur l'eau : glissement des coins (`fluids/trail.rs`, `mesh/motion.rs`),
  distance à la rive (`mesh/shore.rs`), gouttes en traînées (`drops.rs`), recherche des pieds de
  chute (`render/water_fx/falls.rs`).

## Phases

Chaque phase finit par des captures ou une vidéo avant et après, et son coût en millisecondes.

### L1 : une surface lourde et incandescente (fait le 8/12)

![Avant à gauche, après à droite, de nuit](images/lave-l1.png)

- Croûte en grandes plaques (pavage de Voronoï dont les centres tournent), fentes qui respirent,
  craquelures fines, plis cordés et taches de fusion qui naissent et s'éteignent (`lava.wgsl`).
- Berges : le maillage note la distance à la rive comme pour l'eau. Croûte resserrée à côté, liseré
  brûlant au contact. Bombement de quelques centimètres au large.
- Lueur orange (`mesh/warmth.rs`) : la proximité de la lave se propage de case en case sur 6 blocs,
  sans traverser les murs, et teinte les faces des blocs pleins.
- Coût mesuré sur M3 Pro en 2560 × 1440 : de près, la lave couvrant l'écran, 25,8 → 26,6 à 27,2 ms par
  image hors écran ; de loin, dans le bruit. Maillage d'un chunk couvert de lave : environ +1,2 ms sur
  un thread de fond.
- Limites : la lueur ne touche ni les plantes, ni les blocs découpés, ni les créatures ; elle porte à
  6 blocs, moins loin que la lumière (15).

Ce qui était prévu :

- De grandes plaques de croûte sombre qui dérivent lentement et se fendent, avec des fissures
  éclatantes entre elles ; moins de petits motifs.
- Lac au repos : croûte épaisse, plus froide contre les berges, avec un liseré brûlant au contact.
- Bombement lent de la surface (quelques centimètres), sans la houle de l'eau.
- Lueur de la lave sur les blocs voisins, plus orange que celle des torches.

### L2 : coulées et chutes (fait le 8/12)

![Avant à gauche, après à droite](images/lave-l2.png)

- Sans à-coups : la lave glisse en 0,6 s, le rythme de son pas de simulation (`fluids/trail.rs`). Un
  remaillage en cours de route reprend là où elle en est.
- Sur une pente, la croûte se déchire en filets brûlants qui filent vers le bas. Au front (nappe mince ou
  ouverte sur le vide), elle se boursoufle en blocs noirs (`mesh/shore.rs`, `lava_front`).
- Chute : nappe en filets qui accélère et s'étire, lambeaux de croûte, bourrelets lents. Au pied :
  paquets projetés, grosses bulles et rougeoiement (`render/lava_fx/falls.rs`).
- Coût sur M3 Pro en 2560 × 1440, scène de coulées : de 0 à 1,4 ms de plus par image hors écran.
- Limites : le glissement ne s'applique pas à une lave qui disparaît d'une case (elle s'efface d'un
  coup) ; les formes en marches et en biseaux des coulées viennent du maillage des fluides, inchangé.

Ce qui était prévu :

- Écoulement sans paliers : le glissement de l'eau, étalé sur 0,6 s.
- La croûte suit la pente : étirée et brillante quand la coulée va vite, noire et boursouflée au front.
- Chute de lave : une nappe épaisse en filets, lente au sommet, qui s'étire en tombant, et un pied qui
  bouillonne et jette des braises.

### L3 : le feu (fait le 8/12)

- Bloc `core:fire` (sans texture, éclaire à 14) et simulation serveur `blocks/fire.rs` (`FireSim`).
- Brûlent : le bois, les feuillages, les herbes et les litières (`flammable` dans `blocks.ron`,
  déduit par défaut). Les coffres, établis et machines ne brûlent pas.
- La lave allume ce qui est proche. Le feu blesse et enflamme le joueur ; il blesse les
  créatures, qui l'évitent.
- Il s'éteint au coup de poing, au contact de l'eau, sous la pluie, ou faute de combustible.
- Propagation (réponse de benji) : seulement dans la colonne de chunks d'un joueur et ses huit
  voisines ; ailleurs le feu s'éteint. Au plus 256 feux.
- Réglage du monde « Le feu se propage » (menu pause) et commande `/fire <on|off>`.
- Flammes dessinées par le shader (`mesh/flames.rs`, `block_fire` dans `torch_flame.wgsl`).
- Coût mesuré en 2560×1440 avec un grand brasier : de 0,3 à 1,3 ms par image.

![Une cabane et un chêne qui prennent feu](images/lave-l3.png)

### L4 : de vraies projections (fait le 8/12)

- Toutes les 1,5 à 4,5 s, le serveur cherche de la lave à l'air libre près d'un joueur et lui fait
  cracher 4 à 9 paquets : un grand lac gerbe souvent, une petite flaque rarement.
- Il envoie départ, vitesse et taille (`ServerMsg::Spatter`) ; client et serveur font voler le même
  `Blob` (`blocks/spatter.rs`) au même pas.
- À l'impact : le feu si le bloc brûle, 3 points de dégâts et la mise à feu pour le joueur touché,
  et à l'écran une éclaboussure puis une tache qui refroidit en 6 s (`render/lava_fx/spatter.rs`).
- Corrigé au passage : un lac versé à la main gardait de petites bosses que le shader prenait pour
  des courants, ce qui le rayait de bandes (`mesh/shore.rs`, `resting`).
- Coût : pas de différence mesurable en 2560×1440 (25,3 à 25,7 ms avec ou sans gerbe en vol).

![Un lac qui crache des paquets de lave](images/lave-l4.png)

### L5 : ambiance et contacts (fait le 9/12, sauf l'air qui tremble)

- Fumée au-dessus des feux (le client les cherche autour de la caméra, quelques milliers de cases
  par image), braises qui montent, fumée rare et braises au-dessus des grands lacs
  (`render/lava_fx/ambient.rs`).
- Lave qui fige dans l'eau : `FluidSim::take_quenched` liste les cases figées, le serveur les
  annonce (`ServerMsg::Contacts`, `world/spatter.rs`), le client fait un jet de vapeur et laisse la
  roche rougeoyer 9 s (`SURFACE_HOT_ROCK`, fentes rouges dans le shader).
- Un objet tombé dans la lave brûle : le serveur le retire et l'annonce, le client fait fumée et
  braises. Un paquet de lave qui meurt dans l'eau fait aussi une bouffée de vapeur.
- **Non fait : l'air qui tremble.** Une nappe qui relit la copie du décor de l'eau a été essayée
  (groupe 3 sur les pipelines de cubes) ; la copie lue y restait uniformément grise sans que j'en
  trouve la cause, tout a été retiré. À reprendre avec un débogueur GPU.
- Coût : non mesuré à part (fumée et braises sont des particules, au plus quelques centaines).

![Feux, fumée et lave qui fige](images/lave-l5.png)

Les sons ne sont pas dans ce plan : le chantier des sons est en cours à part.

## Règles

- Les packs de shaders gardent le contrat `TerrainEffect` V1.
- `renderer.rs` est à 2491 lignes sur 2500 : tout nouveau rendu va dans un module à part.
- `cargo xtask check-arch` reste vert.
