# Plan : rails, à la manière de Steam 'n' Rails

Rédigé le 2 décembre 2026. benji a donné le lien de Steam 'n' Rails, l'addon ferroviaire de Create.
On en prend des **mécaniques**, jamais du code, des textures, des sons ni des noms. Les sources
lues : la page Modrinth et un guide tiers (les chiffres du guide ne sont pas vérifiés en jeu). Tout
vit dans le mod Mécanique et dans le moteur de voie ; tout marche à plusieurs. Le rendu visuel est
à Codex : on ne retouche pas les modèles existants, on réutilise les textures déjà là.

## Ce que fait l'addon, et ce que nous avons déjà

| Fonction de l'addon | Chez nous | Phase |
|---|---|---|
| Rails de bois/pierre variés (apparence) | une seule voie, apparence au rendu (Codex) | — |
| Écartement étroit | fait (`track_narrow`) | — |
| Écartement large | manquait | R3 |
| Voie sans traverses, voie fantôme, monorail | rendu et bogies dédiés, hors périmètre | — |
| Bogies variés, menu des bogies | bogie unique ; accord attendu de benji (rendu) | — |
| Aiguillage posé, commandé à la main ou par signal | manquait : seul le conducteur choisit | R1 |
| Attelage automatique (coupleur de voie) | attelage à la barre seulement | R2 |
| Tampons de bout de voie | fait (heurtoir, tampons) | — |
| Signaux, sémaphores | signaux faits ; sémaphore = rendu | — |
| Gares, horaires, limite de quai, portes de quai | faits (quais multiples par nom, portes) | — |
| Horaire : passer devant une gare sans s'arrêter | manquait | R4 |
| Horaire : émettre un signal | « départ au signal » existe, pas l'émission | R4 |
| Locomotive à vapeur, chaudière, carburant | cheminée et fumée faites, pas de moteur ni carburant | R5 |
| Conducteurs (habitants qui conduisent) | manquait ; trop gros, remplacé par le pilote d'horaire | — |
| Sifflet d'appel du train | manquait | — |
| Draisine, wagonnets à établi/juke-box | hors périmètre | — |
| Peinture, déneigement, habillage de voie | rendu et monde, hors périmètre | — |

| Phase | Ce que le joueur gagne | État |
|---|---|---|
| R1. Aiguilleur | un levier près de la voie fixe la direction aux embranchements | faite |
| R2. Coupleur de voie | un bloc près de la voie attelle ou détache les trains qui s'y arrêtent, sur un signal | faite |
| R3. Voie large | un troisième écartement, qui ne se joint qu'à lui-même | faite |
| R4. Horaires : sans arrêt | « sans arrêt » comme condition de départ d'une gare | faite |
| R5. Chaudière et carburant | une chaudière à bord fait rouler le train tant qu'il a du combustible dans ses coffres | faite |

## R1 : l'aiguilleur

- Un bloc **aiguilleur** se pose à trois blocs de la voie, comme un signal. Un clic droit le fait
  tourner : *au plus droit* (par défaut), *à gauche*, *à droite*. Le choix est noté sur le tronçon le
  plus proche, pas sur le levier : casser le levier ne le défait pas, un nouveau clic le change.
- Qui obéit : un train **sans conducteur qui tourne** (le pilote d'horaire suit son propre chemin et
  l'emporte). Un conducteur qui tient gauche ou droite l'emporte aussi sur l'aiguilleur.
- Le côté se lit dans le sens de la marche, comme pour le conducteur.

Le code : `Section.switch` dans `motion/track/route.rs`, la donnée en queue de l'entité du tronçon
(`track.rs`), le geste dans `voxel_sim/src/railway/switches.rs`.

Limites : le levier ne change pas d'aspect (un message dit le choix) ; pas encore de commande par
signal ; le choix est au tronçon, pas à un bout précis : un tronçon qui s'embranche des deux côtés
applique le même côté aux deux.

## R2 : le coupleur de voie

- Deux blocs, **coupleur** et **découpleur**, posés à trois blocs au plus d'un bout de voiture
  arrêtée (au plus deux blocs au-dessus de sa voie). Dès qu'ils reçoivent un signal, ils font ce que
  fait la barre d'attelage sur ce bout : le coupleur attelle un bout libre, le découpleur détache un
  bout attelé. Mêmes règles qu'à la main : train arrêté, bogies à 12 blocs au plus, pas deux trains
  en horaire.
- Le code : `voxel_sim/src/railway/couplers.rs` (un coup d'œil toutes les dix pas aux bouts des
  voitures arrêtées). Rien n'est sauvegardé en plus : l'état est dans les attelages.

Limites : le bloc ne change pas d'aspect ; il agit sur les deux bouts d'une voiture proches de lui ;
un coupleur alimenté en continu rattelle un train détaché à la main ; il ne sait pas choisir entre
deux voitures également proches.

## R3 : la voie large

- `mecanique:track_wide`, clé en `_wide` : rails à 2,1 blocs l'un de l'autre (0,9 pour l'étroite, 1,5
  pour la grande voie). Le booléen `narrow` du moteur devient un `Gauge` à trois valeurs
  (`Narrow`, `Standard`, `Wide`) : cantons, route, tracé à la main et voie en main refusent de
  joindre deux écartements différents (`TrackError::Gauge`).
- La carte des voies garde l'écartement dans deux bits de l'axe (même format de fichier).
- Côté fenêtre, le bogie s'écarte ou se resserre selon la voie (`squeeze_on`), c'est tout.

Limites : un wagon bâti pour une voie garde sa largeur sur une autre ; pas d'aiguillage ni de
croisement entre écartements.

## R4 : une gare sans arrêt

- Une nouvelle condition de départ, `Departure::Pass` (« sans arrêt »), à choisir comme les autres
  sur l'écran de l'horaire. Le train de grande voie qui vise ce quai le passe sans freiner et
  cherche déjà la gare suivante ; si elle est dans l'autre sens, il s'arrête et la cherche à
  l'arrêt. Les signaux le retiennent toujours.
- Un train de wagonnets qui reçoit cette condition s'arrête le temps minimum, puis repart.
- Le code : `railway/autopilot.rs` (`drive`), `vehicles/trains.rs` (la condition) ; le dernier
  variant de l'énumération : les horaires sauvegardés se relisent.

L'idée d'émettre un signal en gare n'est pas reprise : un panneau de gare reçoit déjà un signal
pour partir, et un bras de chargement en émet un.

## R5 : la chaudière

- Le bloc **chaudière** (`core:train_boiler`). Un train qui en porte une ne roule que tant qu'elle a
  de la vapeur ; un train sans chaudière roule comme avant, donc rien ne change pour les mondes
  existants.
- Une chaudière garde des secondes de feu dans l'entité de son bloc (sauvegardée avec la voiture).
  À vide, elle prend un combustible dans les coffres du train (les combustibles du fourneau, de
  `smelting.ron`) : charbon 80 s, bois 15 s... Une seule chaudière brûle à la fois, la plus petite
  case d'abord ; les autres sont de rechange.
- Elle brûle à plein régime quand le train roule, au dixième à l'arrêt (veilleuse). Sans feu ni
  combustible, le train freine jusqu'à l'arrêt et ne repart pas ; le conducteur reçoit un message
  toutes les trois secondes.
- Le code : `voxel_sim/src/railway/steam.rs` ; `driving.rs` freine les trains de `Railway::dry`.

Limites : la fumée de la cheminée ne dépend pas de la chaudière ; le feu ne se voit pas ; la puissance ne dépend pas du nombre de chaudières ; un train en horaire à sec
affiche « Arrêté devant un obstacle » faute d'un état dédié.

## Deuxième série (benji : « go »)

| Phase | Ce que le joueur gagne | État |
|---|---|---|
| S1. Aiguilleur sur signal | un signal le tourne, un verrou arrête les mains, le conducteur est prévenu | faite |
| S2. Sifflet d'appel | faire venir un train à une gare | faite |
| S3. Heurtoir qui freine | le train ralentit avant le contact | faite |
| S4. Draisine | un petit véhicule à pédales posé sur la voie | faite |

### S1

L'arrivée d'un signal (front montant) fait avancer le choix ; le levier note dans son entité son
verrou et l'état du signal (`PoweredSide` prévient le jeu quand un voisin change). L'annonce
regarde 24 blocs devant le bogie de tête (`switches.rs`, `next_fork`), une fois par embranchement.
Limites : le levier ne change pas d'aspect ; deux signaux rapprochés dans le même pas comptent
pour un.

### S2

L'objet `mecanique:call_whistle` (`train_call: true`). Sur un panneau de gare, le train en horaire le
plus proche (à vol d'oiseau) y vient, quitte son quai s'il attendait, y reste 20 s, puis reprend
l'arrêt qu'il visait. Un clic ailleurs annule les appels. Code : `railway/calls.rs`, `Timetable::call`
(non sauvegardé). Limites : pas de choix du train ; un train sans horaire ne vient pas ; si la gare
est inatteignable, l'appel est abandonné.

### S3

Le heurtoir a le comportement `core:buffer_stop`. Un train qui roule vers lui limite sa vitesse à
√(2 × 2 × distance), jusqu'au pas (0,8 bloc/s) au contact (`railway/buffers.rs`, 24 blocs de
regard). Les heurtoirs déjà posés en profitent. Limites : la recherche suit la voie sans consigne
d'aiguillage ; les autres obstacles arrêtent toujours net.

### S4

La draisine (`mecanique:handcar`) en main, un clic droit sur un tronçon nord-sud ou est-ouest bâtit
une voiture de trois blocs (bogie, planche, pupitre à pédales) dans le sens du regard et l'assemble.
Elle va à 4 blocs/s au plus, pédaler fatigue le conducteur (0,05 par bloc), et un clic accroupi sur
son pupitre, à l'arrêt et détachée, la reprend. Code : `railway/handcar.rs`. Limites : il faut du
vide autour pour la poser ; pas de voie en diagonale ; elle use le dessin d'un bogie et d'une planche
(à reprendre par Codex).

## Ce que le dépôt officiel ajoute (Layers-of-Railways/Railway)

Lu après R5 (README, wiki, journal des versions ; le wiki se dit incomplet). Rien n'est commencé ;
pas de code ni d'assets repris (licence LGPL-3.0).

| Idée | Ce qu'il nous manque | Rang proposé |
|---|---|---|
| Aiguillage commandé par signal et verrouillable, choix annoncé au conducteur | l'aiguilleur ne se tourne qu'au clic | S1 |
| Sifflet d'appel : faire venir un train à une gare | rien | S2 |
| Heurtoir qui freine le train avant le contact | arrêt net | S3 |
| Fumée teintée à la teinture, cheminée coupée au signal | rendu de la fumée, à voir avec Codex | — |
| Draisine à pédales, posée directement sur la voie | rien | S4 |
| Passage à niveau (voie habillée d'une dalle), croisements | rendu et collisions de voie | — |
| Conducteurs PNJ, monorail, voies fantômes, carburant liquide | gros morceaux | plus tard |

## Troisième série : les gros morceaux (benji : « On peut continuer a avancer »)

| Phase | Ce que le joueur gagne | État |
|---|---|---|
| T1. Carburant liquide | la lave d'un réservoir à bord nourrit la chaudière | faite |
| T2. Voie fantôme | une voie qu'on ne voit que lorsqu'on tient une voie | faite |
| T3. Monorail | une voie à rail unique, les bogies s'y resserrent | faite |
| T4. Contrôleur à bord | un personnage posé dans le train, qui annonce et répond au sifflet | faite |

### T1

La lave d'un réservoir (`core:tank`) bâti dans le train passe avant les combustibles des coffres :
la chaudière en puise 100 mB, soit 100 s de feu. Le réservoir peut être rempli au sol (pompe,
tuyaux) avant d'assembler, ou à bord au seau, train arrêté ; la main vide dit son contenu. Code :
`railway/steam.rs`. Limites : la lave seule ; pas de remplissage automatique en gare ; le niveau ne
se voit pas à bord.

### T2

`mecanique:track_phantom`, clé en `_phantom` (`track_phantom` dans `motion/track.rs`). Pour la
simulation, c'est de la grande voie. La seule différence est au dessin (`client/world/tracks.rs`,
ajout de quelques lignes) : le tronçon et ses liaisons ne sont dessinés, translucides, que pour qui
tient une voie. Limites : pas de variante étroite ou large ; le contour du bloc visé et les bruits
de pas la trahissent.

### T3

`mecanique:track_mono`, clé en `_mono` : un quatrième écartement, `Gauge::Mono`. La simulation est
celle des autres voies, et il ne se joint qu'à lui-même. `boxes` ne pose qu'une poutre de 0,42 de
large et des patins espacés ; la carte des voies le note dans un bit libre de l'axe (les anciens
fichiers se relisent). Le bogie n'a pas de modèle à lui : il se resserre (`MONO_HALF_GAUGE`).
Limites, à reprendre par Codex : les roues et le cadre resserrés se chevauchent ; le monorail ne
pend pas sous une poutre ; il se pose au sol comme les autres.

### T4

Les conducteurs de l'addon sont des personnages qui s'assoient aux commandes. Chez nous,
`mecanique:conductor` est un **bloc** en forme de personnage, pas une créature : le pilote
d'horaire conduit déjà, et faire marcher un habitant sur une structure mobile relève du rendu.
À bord d'un train en horaire, il annonce l'arrivée et la gare suivante aux joueurs à 24 blocs. Un
train libre qui l'emporte (avec un poste de conduite) répond au sifflet d'appel par un horaire de
passage (`Timetable::guest`, non sauvegardé) qui finit après l'arrêt. Code :
`railway/conductor.rs`. Limites : il ne marche pas, ne parle que par messages, ne ramène pas le
train d'où il vient ; modèle fait de textures existantes (à reprendre par Codex).

## Contraintes

Un commit par phase, aucun push, au plus 20 fichiers `.rs` par dossier, 2 500 lignes par fichier,
contenu original, rendu de Codex intact.
