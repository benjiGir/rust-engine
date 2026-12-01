# Plan : les grands trains

Rédigé le 30 novembre 2026, d'après les choix de benji. Remplace le lot B de
`plan-mecanique-2.md`. Les **wagonnets restent un système à part**, inchangé, gares et horaires
compris. Comme avant, on reprend des idées de Create et de Steam 'n' Rails, jamais leur code,
leurs textures ni leurs noms. Tout vit dans le mod Mécanique et marche à plusieurs.

| Étape | Ce que le joueur gagne | État |
|---|---|---|
| 1. La grande voie | poser un tronçon, ou le tirer en courbe et en pente | faite |
| 2. La première voiture | un bogie posé sur la voie, une voiture bâtie autour, assemblée à un poste de montage et conduite à la main | faite |
| 3. Le réseau | attelage, aiguillages choisis, horaires et signaux propres aux grands trains, chargement | faite |
| 4. Le contenu | bogies variés, voie étroite, sifflet, fumée, tampons, portes coulissantes | faite sauf les bogies variés |

## Étape 1 : la grande voie

- En main, la voie se pose comme un bloc, dans le sens du regard (quatre axes, diagonales
  comprises). Clic droit sur un tronçon pour le choisir, puis clic droit plus loin : la voie s'y
  tend. Un aperçu vert ou rouge la montre avant, avec son prix.
- Le tracé : droites et arcs de cercle à plat (le plus grand rayon possible, 7 blocs au moins, un
  quart de tour au plus, un « S » pour rejoindre une voie parallèle) ; en hauteur, une rampe qui
  commence et finit à plat (un bloc pour six de long au plus). 64 blocs au plus d'un coup.
- Un tronçon porte jusqu'à six liaisons : de quoi faire des aiguillages à l'étape 3.
- Casser un tronçon défait ses liaisons et rend leurs voies.

Le code : `engine_voxel/src/motion/track.rs` et `track/` (géométrie et tracé, partagés par le
serveur et l'aperçu), `voxel_sim/src/railway.rs` (les gestes), `voxel/src/client/world/tracks.rs`
(le dessin). Chaque liaison est notée dans les entités des deux tronçons : pas de nouveau fichier
de sauvegarde. Protocole réseau 12.

Limites :

- on ne marche pas sur la voie comme sur un relief : elle n'a pas de collision ;
- seul le tronçon des deux bouts se vise et se casse, pas le milieu d'une courbe ;
- l'obstacle n'est cherché qu'au moment de tendre la voie : on peut construire ensuite en travers ;
- une courbe peut flotter, aucun support n'est demandé ;
- deux voies qui se croisent s'ignorent : le croisement ne gêne pas la pose et ne compte pas
  encore comme un aiguillage ;
- un gabarit copie les tronçons posés, pas les liaisons ;
- une liaison dont un bout est détruit autrement qu'en cassant le bloc (explosion) disparaît sans
  rien rendre.

## Étape 2 : la première voiture

- Un **bogie** se pose sur un tronçon. On bâtit autour, avec un ou deux bogies et un **poste de
  conduite**. Un **poste de montage** à moins de 12 blocs détache la voiture sans la déplacer.
- À bord, clic droit sur le poste de conduite : les touches avancer et reculer la mènent (29 km/h au
  plus). Passagers et conducteur sont portés, la vue tourne avec elle, à plusieurs aussi.
- Les bogies pivotent dans les courbes et la caisse penche dans les pentes. Elle s'arrête au bout de
  la voie, devant un bloc ou une autre voiture.
- Pour la démonter : bogies arrêtés sur des tronçons, à plat, dans l'axe du montage.

Le code : `engine_voxel/src/motion/track/route.rs` (le trajet de voie), `track/car.rs` (la voiture,
son assemblage, sa place sur la voie), `voxel_sim/src/railway/yard.rs` et `driving.rs` (les gestes et la
conduite), `voxel/src/client/world/bogies.rs` (châssis et roues). La voiture est une structure mobile
(`SubGrid`) avec un penchant en plus ; elle se sauvegarde dans `grids.bin`. Protocole réseau 13.

Limites :

- à un embranchement, la voiture prend toujours le chemin le plus droit (choix à l'étape 3) ;
- une seule voiture à la fois : pas d'attelage ;
- le monde ignore la voiture : on traverse ses murs depuis le sol, et le pont est à deux blocs
  au-dessus de la voie (il faut un quai ou une marche pour monter) ;
- un quai qui touche la voiture au montage en fait partie, sauf s'il est en terrain (pierre, terre) :
  laisser un bloc de vide ;
- seuls les tronçons posés portent un bogie : au montage et au démontage, la voie doit être posée
  bloc par bloc à cet endroit ;
- rien ne se construit sur une voiture tant qu'elle est assemblée ;
- l'obstacle est cherché au centre de chaque bloc : un coin peut frôler un mur dans une courbe.

## Étape 3 : le réseau

Elle avance par lots : **A** attelage et aiguillages (fait), **B** gares et horaires (fait),
**C** signaux (fait), **D** chargement (fait).

### Lot A : des trains

- La **barre d'attelage** : clic droit sur la moitié d'une voiture arrêtée, ce bout s'attelle à la
  voiture la plus proche de ce côté (bogies à 12 blocs au plus) ; le même clic détache.
- Un train a un seul conducteur, depuis n'importe quel poste de conduite. Toutes les voitures
  roulent à la même vitesse, la première dans le sens de la marche choisit la route.
- À un aiguillage, gauche ou droite tenue choisit la voie, vue par le conducteur ; sinon le plus
  droit.
- Une voiture se démonte à l'arrêt, même attelée : elle quitte alors le train.

Le code : `engine_voxel/src/motion/track/consist.rs` (qui est attelé à qui, sauvegardé dans
`couplings.bin`), `track/car/train.rs` (rouler d'un seul tenant), `voxel_sim/src/railway/
hitching.rs`, `voxel/src/client/world/couplers.rs` (la barre dessinée). Protocole réseau 14.

Limites :

- on attelle deux voitures déjà assemblées, sur une voie continue ;
- rien n'empêche deux voitures attelées de se chevaucher dans une courbe serrée si on les attelle
  presque collées : elles ne se heurtent pas entre elles ;
- l'aiguillage se choisit au moment où le bogie de tête l'atteint, sans panneau qui l'annonce.

### Lot B : des trains à l'heure

- Le **panneau de gare** : posé à trois blocs au plus de la voie, nommé d'un clic droit. Les trains
  s'arrêtent avec leur bogie de tête à sa hauteur. Deux panneaux de même nom sont deux quais.
- L'**horaire** : des gares écrites en main, un départ après un délai ou au signal reçu par le
  panneau. Un clic droit sur un poste de conduite le range ; le poste montre alors l'état du train
  et rend l'horaire. Personne ne conduit un train en horaire.
- Le pilote prend le plus court chemin, d'abord dans le sens du poste de conduite, sinon en marche
  arrière (le bout d'une ligne). Il freine pour s'arrêter au quai.
- La voie et les gares sont retenues dans `tracks.bin`, les horaires dans `timetables.bin`. Les
  quatre premiers trains en horaire gardent leurs chunks chargés.

Le code : `engine_voxel/src/motion/track/routing.rs` (le chemin), `atlas.rs` (la carte),
`voxel_sim/src/railway/halts.rs`, `schedule.rs`, `autopilot.rs`. Les écrans sont ceux des trains
de wagonnets (`voxel/src/vehicles/trains.rs`). Protocole réseau 15.

Limites :

- sans signaux (lot C), deux trains sur la même voie s'arrêtent nez à nez ;
- le chemin ne change pas de sens en route : pas de rebroussement dans un triangle de voies ;
- au-delà de quatre trains en horaire, les autres attendent qu'un joueur approche ;
- la longueur des quais ne compte pas : un long train dépasse derrière son bogie de tête, qui
  change de bout quand le train repart en arrière.

### Lot C : des signaux

- Le **signal** se pose comme un panneau de gare. Son tronçon coupe la voie en **cantons**.
- Un train en horaire ne franchit un signal que si le canton qui suit est libre : il le réserve en
  approchant, sinon il attend au signal. Sans signal, il n'y a qu'un canton et rien ne retient.
- Rouge : un train occupe ou réserve un des cantons que le signal touche. Vert : ils sont libres, ou
  un train en horaire s'approche et la voie après le signal est libre pour lui. Il redevient rouge
  derrière lui.
- Le pilote préfère un chemin sans autre train, et en recherche un après cinq secondes d'arrêt.
  Avec deux panneaux de même nom, un train prend ainsi le quai libre.
- Les trains conduits à la main occupent la voie sans obéir aux signaux.

Le code : `engine_voxel/src/motion/track/cantons.rs` (le découpage), `voxel_sim/src/railway/
signals.rs` (occupation, réservations, couleur). La carte des signaux est dans `tracks.bin`
(version 2, reconstruite en repassant près de la voie). Protocole réseau inchangé.

Limites :

- les signaux n'ont pas de sens : le vert donné à un train qui arrive d'un côté se voit aussi de
  l'autre ;
- sur une voie unique sans évitement, deux trains face à face s'attendent sans fin ;
- l'attente est au tronçon du signal pour le bogie de tête : l'avant de la voiture le dépasse ;
- un changement de voie n'est vu qu'au bout de deux secondes.

### Lot D : le chargement

- À bord d'un train arrêté, un clic droit ouvre ses coffres. L'écran se ferme si le train repart.
- Le **bras de chargement**, à un bloc de vide au plus d'une voiture arrêtée, range dans ses coffres
  ce que donnent les blocs qui le touchent (coffres, tapis, machines) ; le **bras de
  déchargement** fait l'inverse. Les règles sont celles des tubes. Un bras qui n'a plus rien à
  déplacer émet un signal.
- Un horaire peut repartir quand tous les coffres du train sont **pleins** ou **vides** (deux
  secondes à quai au moins). Un train sans coffre est les deux.
- Un train déjà à cheval sur le quai de l'arrêt visé y est arrivé.

Le code : `voxel_sim/src/railway/cargo.rs` (coffres à bord, bras, conditions de départ). Protocole
réseau 16.

Limites :

- seuls les coffres (de tous les paliers) comptent comme chargement : ni liquides, ni fours à bord ;
- un bras sert toutes les voitures arrêtées à sa portée, sans filtre propre : le filtre est celui du
  coffre qui reçoit, ou un tube placé avant ;
- un bras sans coffre à côté, ou près d'une voiture sans coffre, signale aussitôt « fini » ;
- les améliorations d'un coffre à bord ne travaillent que quand on y touche ;
- un grand coffre à bord s'ouvre sans l'animation de son couvercle.

## Étape 4 : le contenu

Dans cet ordre : sifflet et fumée, heurtoirs et tampons, portes coulissantes, puis voie étroite et
bogies variés (en dernier, parce qu'ils touchent au dessin des bogies).

### Sifflet et fumée

- Le **sifflet** siffle au clic droit. À bord d'une voiture, le conducteur le fait siffler avec la
  touche de saut (un seul sifflet par train, le premier depuis la tête), et un train en horaire
  siffle en quittant une gare. Il s'entend à 80 blocs.
- La **cheminée** fume à bord : doucement à l'arrêt, dru en roulant. La fumée monte et prend le
  vent.

Le code : `voxel_sim/src/railway/whistle.rs`, `voxel/src/client/world/smoke.rs`. Le son est fabriqué
par `assetgen` à partir d'une prise de pluie (`sounds.rs`). Protocole réseau inchangé.

Limites :

- le sifflet n'est pas spatialisé : même volume partout à sa portée ;
- une cheminée posée au sol ne fume pas ;
- la fumée traverse les blocs (un tunnel ne la retient pas) ;
- un sifflet au sol ne réagit pas à un signal.

### Heurtoirs et tampons

- Le **heurtoir** se pose sur la voie, dans son axe. Sa traverse est au milieu de la case : une
  voiture s'arrête au contact, comme devant tout bloc, sans entrer dans son dessin.
- Les **tampons** se bâtissent aux bouts d'une voiture. Ce sont des blocs comme les autres : ils
  comptent dans les collisions.

Que des blocs, sans code propre. Limites :

- le heurtoir ne s'oriente pas d'après la voie mais d'après le joueur ;
- un train qui bute s'arrête net, sans amortir ;
- pas d'attelage au contact : les tampons ne remplacent pas la barre d'attelage.

### Portes coulissantes

- Un clic ouvre ou ferme la porte, avec celles du même côté qui la touchent (au-dessus, en dessous,
  à côté). Ouverte, ses battants rentrent dans les montants : il reste un passage de trois quarts
  de bloc.
- Un train en horaire ouvre toutes ses portes à l'arrivée en gare et les ferme au départ.

Le code : `voxel_sim/src/railway/doors.rs`. La porte ouverte est un second bloc
(`sliding_door_open`). Les sons sont les prises de porte des coffres.

Limites :

- les portes des deux côtés s'ouvrent, quel que soit le côté du quai ;
- le battant ne glisse pas à l'écran : il change d'un coup ;
- aucune vérification qu'un joueur n'est pas dans l'embrasure à la fermeture ;
- la porte ne répond pas à un signal.

### Voie étroite

- `mecanique:track_narrow` : même comportement `core:track`, rails à 0,9 bloc l'un de l'autre au
  lieu de 1,5. Le moteur la reconnaît à la fin de sa clé (`_narrow`, `track_is_narrow`).
- Elle ne se joint qu'à de la voie étroite : le chemin d'un train (`route.rs`), les cantons, le
  tracé à la main (`TrackError::Gauge`) et la voie en main (`use_track`) vérifient l'écartement.
  Le tronçon neuf au bout d'un tracé prend l'écartement de la voie en main, qui doit être celui du
  tronçon de départ.
- La carte des voies garde l'écartement dans le bit de poids fort de l'axe (même format de
  fichier, anciens mondes inchangés).
- Côté fenêtre, le bogie se resserre en travers (`squeeze` dans `bogies.rs`) quand la voie sous lui
  est étroite. Seule différence de rendu ajoutée à ce fichier.

Limites : un seul écartement étroit, pas d'aiguillage entre les deux voies, un wagon bâti pour la
grande voie posé sur voie étroite garde sa largeur (le bogie seul se resserre).

## Les bogies

Leur apparence a été refaite à part avec Codex. Ce qui n'est qu'à eux : le dessin
(`voxel/src/client/world/bogies.rs`), les cylindres du rendu (`engine_render`,
`CubeInstance::with_cylinder`), les textures `bogie*` et leurs motifs
(`tools/assetgen/src/mechanical_art.rs`), le bloc, la recette et ses boîtes (`mods/mecanique/`).
Le reste du jeu n'attend d'eux que le comportement `core:bogie`, une case posée juste au-dessus d'un
tronçon, et sur chaque structure `swivel`, `pitch` et `roll`.
