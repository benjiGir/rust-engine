# Plan : des trains qui pèsent, à la manière de Create: Loconautics

Rédigé le 3 décembre 2026. benji a donné le dépôt de **Create: Loconautics**, un addon de Create qui
fait de chaque voiture un corps physique. **Choix A validé par benji le 3 décembre ; P1 à P7 sont faites.** On en prend des
idées de jeu, jamais le code, les textures, les modèles, les sons ni les noms. Tout vit dans le mod
Mécanique et dans le moteur de voie ; tout marche à plusieurs.

Sources lues : le dépôt [DajMiodu/Create-Loconautics](https://github.com/DajMiodu/Create-Loconautics)
(README, LICENSE, journal des versions 0.1.2 à 0.1.5 bêta, noms des modules, textes anglais du jeu).
Je n'ai pas essayé le mod en jeu. Code sous MIT, art « tous droits réservés ».

## 1. Comparaison

| Chez eux | Chez nous aujourd'hui | Phase |
|---|---|---|
| Masse du train, accélération et freinage selon la charge, pentes | vitesse identique pour tous : 8 blocs/s, 2 d'accélération, 5 de freinage | P1 |
| Manette crantée, frein à main, tableau de bord à cadrans | avancer ou reculer en tout ou rien, vitesse en km/h | P2 |
| Coupleurs à mâchoires qui s'attellent au contact, tampons à ressort | barre d'attelage et coupleur de voie ; arrêt net contre tout obstacle | P3 |
| Déraillement (choc, bout de voie, voie cassée) et remise sur rails | aucun déraillement | P4 |
| Chaudière construite en blocs : taille, feu, eau, pression, soupape | un bloc chaudière qui brûle du combustible, sans effet sur la puissance | P5 |
| Plaque tournante | rien | P6 |
| Tuyaux souples pour faire le plein | amarres du mod Envol (structure à structure) | P5 |
| Horaires : plus de conditions (joueur à bord, attente) | délai, signal, coffres pleins ou vides, sans arrêt | P7 |
| Courrier par train | rien | P7 |
| Moteurs à combustion, passage de portails, ordinateurs, chapeaux | rien | hors plan |

Les bogies variés restent en attente de ton accord (`plan-trains.md`) ; P5 en propose un, moteur.

## 2. Choix d'architecture : A, validé

Leur idée centrale est de faire de chaque voiture un corps physique libre, retenu sur le rail par
des contraintes. Leur journal montre le prix : des dizaines de corrections sur les voitures qui
tressautent, flottent au-dessus du rail, penchent, se perdent au rechargement.

| Option | Principe | Pour | Contre |
|---|---|---|---|
| **A. Hybride (recommandé)** | sur la voie, le train garde son mouvement actuel, avec une vraie dynamique le long du rail (masse, forces, élan, chocs) ; il ne devient un corps Rapier qu'une fois **déraillé** | stable ; horaires, signaux, réseau et sauvegardes continuent ; testable sans fenêtre | pas de balancement ni de roue qui se soulève « pour de vrai » |
| B. Tout physique | chaque voiture est toujours un corps Rapier tenu par des articulations | plus spectaculaire, fidèle à Loconautics | refonte de la conduite, des horaires et du réseau ; réglages longs et fragiles |

Le plan ci-dessous suit **A**.

## 3. Les phases

Un commit par phase si tu le demandes, aucun push. Base : la branche `structures-mobiles` (Rapier).

### P1. Le poids du train

- La masse vient des blocs (les densités des structures mobiles) et du contenu des coffres et
  réservoirs.
- Une force de traction, une force de freinage et une résistance au roulement remplacent les trois
  constantes de `railway/driving.rs`. Un train lourd démarre et freine moins vite ; une rampe le
  ralentit en montant et le lance en descendant ; la vitesse de pointe reste plafonnée.
- Le pilote d'horaire, les heurtoirs et les signaux calculent leur distance de freinage d'après le
  train.
- Réglage de départ : une petite voiture sur du plat roule comme aujourd'hui.

**Fait.** Le code : `railway/driving/dynamics.rs`. Un train de 48 de poids au plus (1 : un bloc de
bois ; une pile pleine d'objets ou 1 000 mB pèsent 1) roule sur le plat comme avant. Au-delà, ses
variations de vitesse suivent la racine du rapport, jusqu'à 35 %. La pente vaut 6 blocs/s² par unité
de sinus ; elle ne retire jamais plus de 80 % au moteur, au frein ou au roulement. Les voitures sont
repesées toutes les demi-secondes. Le poids est annoncé à la prise des commandes. Protocole inchangé.

Limites :

- à l'arrêt, commandes lâchées, un train reste en place même en pente (frein à main en P2) ;
- plus d'une voiture motrice ne change rien : la traction viendra de la chaudière en P5 ;
- les passagers, les animaux et les sacs à dos posés ne pèsent pas ;
- la vitesse de pointe reste à 8 blocs/s, descente comprise ;
- pas essayé à l'écran : essais du serveur sans fenêtre seulement ; réglages à sentir en jeu.

### P2. La conduite

- Une **manette** à crans (marche arrière, neutre, quatre crans) qui reste où on la met, et un
  frein séparé.
- Un **frein à main** : sans lui, une voiture seule laissée dans une pente part.
- Au poste : vitesse, cran, pente, masse, réserve de feu.
- Des **cadrans** posables à bord (vitesse, feu, charge) qui émettent un signal au-delà d'un seuil.

**Fait.** Le code : `railway/driving/cab.rs` (manette, frein, instruments), `handbrake.rs`,
`dials.rs`. Avancer et reculer poussent la manette d'un cran ; accroupi tenu freine ; au point mort le
train roule sur son élan. Lâcher le poste remet la manette à zéro. Un train que personne ne mène
s'arrête de lui-même sur le plat et part dans une pente (plus de 0,4 bloc/s², environ 1 pour 15) sauf
frein à main serré. Blocs : `handbrake`, `train_dial` (vitesse, feu ou chargement, seuil par quarts).
Protocole 25 depuis la passe visuelle. Pilotage d'essai : `lever 0 1`, `brake 1` (`walk` ne conduit plus un train).

**Passe visuelle.** Frein à main à chapes et cliquet, avec témoin rouge en position serrée. Le
cadran en laiton et émail affiche la mesure réelle de la vitesse, du feu ou de la charge. La
manette du poste occupé suit les six crans ; l'aiguille et le cran sont répliqués aux clients
qui voient le train. Les textures existent en 16, 32, 64 et 128 px.

Limites :

- les trains en horaire n'ont pas de manette ; un frein à main serré les arrête aussi ;
- les trains déjà garés dans une pente partiront au chargement : leur poser un frein à main ;
- essayé à l'écran : instruments, cran, frein et frein à main sur le plat ; la pente et le cadran
  seulement sans fenêtre ; pas essayé à deux joueurs.

### P3. Les chocs et l'attelage au contact

- Un **attelage automatique** bâti en bout de voiture : à petite allure deux voitures s'accrochent
  en se touchant ; plus vite, elles se repoussent.
- Élan conservé entre voitures ; les tampons amortissent, le jeu d'attelage se tend au démarrage.
- Décrochage par un levier sur l'attelage ou par le découpleur de voie.
- Un train qui roule bouscule et blesse les créatures et les joueurs sur la voie.

**Fait.** Le code : `railway/driving/contact.rs` (chocs, attelage automatique, levier) et
`run_over.rs` ; le jeu d'attelage dans le moteur (`track/car/train.rs`, `track/consist.rs`).

- Deux trains qui se touchent échangent leur élan selon leurs masses. Rebond de 0,15, ou 0,5 avec
  des tampons (`mecanique:buffer`) à l'un des deux bouts. Contre le décor : arrêt net, comme avant.
- `auto_coupler` aux deux bouts : accrochage jusqu'à 2 blocs/s, 3,5 avec tampons. Clic droit sur un
  attelage fermé, à l'arrêt : décroché. Le découpleur de voie et la barre d'attelage marchent
  toujours.
- Jeu de 0,12 bloc de part et d'autre : au démarrage et au renversement, chaque voiture attend que
  son attelage soit tendu, avec un claquement. Pas sauvegardé.
- Un train en touche un autre face contre face (une voiture compte un demi-bloc de plus à chaque
  bout) ; avant, elles s'enfonçaient d'un demi-bloc.
- Au-delà de 1,5 bloc/s, un train blesse (2,5 par bloc/s en plus) et jette sur le côté créatures et
  joueurs qui ne sont pas à son bord. Nouvelle cause de mort.

**Passe visuelle et sonore.** L'attelage a une mâchoire pivotante et un levier de décrochage
relié au verrou. Les pistons des tampons reculent selon l'intensité du contact, puis reviennent
au repos. L'accostage, la compression, la mise en tension et le décrochage ont chacun un bruitage.
Textures en 16, 32, 64 et 128 px. Protocole 26 pour les animations brèves de P3.

Limites :

- pas de choc entre un train et une structure sans rails, ni de dégâts aux voitures (P4) ;
- à un croisement pris de travers, les deux trains s'arrêtent net ;
- un train qui en pousse un autre sans attelage le fait avancer par petits à-coups ;
- pas essayé à deux joueurs.

### P4. Le déraillement

- Causes : choc violent, bout de voie ou voie cassée à vive allure, courbe serrée prise trop vite.
- La voiture déraillée devient un corps Rapier : elle glisse, bascule, se heurte au terrain. On
  reste à bord et ses coffres sont gardés. Aucun bloc n'est détruit.
- Sous une allure douce, le train s'arrête au bout de la voie comme aujourd'hui.
- Un **cric de relevage** (objet) repose une voiture déraillée sur la voie visée.
- Une option du monde coupe le déraillement.

**Fait.** Le code : `railway/driving/derail.rs` (causes, cric) et `track/car/derail.rs` dans le
moteur. Une voiture déraillée est une structure mobile ordinaire (Rapier) qui garde son bogie.

Corrigé le 4 décembre (retour de benji, « un bout de bogie dans le sol, l'autre couché ») : les
châssis et les roues, dessinés à part, basculent maintenant avec la caisse (`SubGrid::fallen`), et
la voiture déraillée les porte aussi comme volumes physiques sous leurs blocs
(`motion/body/shapes.rs`). Avec cette base plus large, le bond de sortie de voie est monté à 4,5 et
le roulis à 3,4 pour qu'elle verse encore.

- Bout de voie ou voie manquante à 4 blocs/s ou plus ; mur ou structure sans rails à 5 ; choc entre
  trains à 5,5 de rapprochement (7 avec tampons), sauf pour un train deux fois plus lourd que
  l'autre ; courbe au-delà de 7,5 blocs/s² de côté (rayon 7 : environ 7 blocs/s). En dessous :
  arrêt, comme avant.
- Seule la voiture fautive est dételée et part ; le reste du train garde son élan et peut suivre.
- `rerail_jack` : clic droit sur une ligne droite nord-sud ou est-ouest, la voiture déraillée la
  plus proche (24 blocs) s'y repose.
- Le menu pause de l'hôte et `/derail on|off` coupent le déraillement ; c'est gardé avec le monde
  (permis par défaut, anciens mondes compris).

**Passe visuelle et sonore.** Le cric a sa propre icône et déploie son vérin à la remise en voie.
La sortie de voie déclenche une gerbe d'étincelles et un nuage de poussière aux bogies, avec un
bruitage de déraillement.

Limites :

- les trains en horaire ne versent pas dans les courbes ;
- pas de cric sur une diagonale ni dans une courbe ; une voiture à la fois ;
- l'horaire d'une voiture déraillée reste sur elle et repart une fois reposée (non essayé) ;
- aucun dégât aux passagers ni aux blocs ;
- les rails n'arrêtent pas la physique : des roues retombées sur la voie la traversent d'un quart
  de bloc ;
- à l'écran : bout de voie et cric ; chocs et courbe sans fenêtre ; pas essayé à deux joueurs.

**Ballant à l'écran** (4 décembre, benji préfère cela à une physique complète) :
`games/voxel/src/client/world/sway.rs`. En courbe, la caisse penche vers le dehors (4,5 degrés au
plus) et revient en se balançant ; elle tressaute tous les 4 blocs et dodeline selon la vitesse. À
bord, le regard suit les secousses, pas le roulis. Les bogies restent sur la voie ; la simulation, la
visée, le protocole et les sauvegardes ne changent pas.

### P5. La vraie chaudière

- Chaudière en plusieurs blocs : **foyer**, **corps**, **cheminée**, **soupape**. Sa puissance vient
  de la taille, du combustible et de l'eau ; elle donne la traction de P1.
- L'eau se consomme ; une **colonne d'eau** près de la voie fait le plein à l'arrêt.
- Un foyer à sec s'éteint. Pas d'explosion.
- Le bloc chaudière actuel reste valable comme petite chaudière : les mondes existants roulent.
- En option : un **bogie moteur** sous la chaudière (rendu par Codex).

**Fait** (4 décembre). Le code : `railway/steam.rs`, `steam/plant.rs` (la chaudière en blocs),
`steam/water.rs` (eau et colonne), `dynamics.rs` (`Pull::traction`), `tech.rs` (réservoirs du corps
et de la colonne). Protocole 27.

- Grande chaudière : un **foyer**, les **corps** qui le touchent de proche en proche (8 comptent),
  une **soupape** contre un corps, une **cheminée** contre un corps ou le foyer.
- Traction : le train accélère comme un léger jusqu'à un poids de 48, plus 32 par corps à pleine
  pression (12 s pour monter, 30 s pour retomber). Le frein et la vitesse de pointe ne changent pas.
- Chaque corps garde 2 000 mB et en boit 8 par seconde de marche (10 fois moins à l'arrêt) ; ils
  boivent ensuite dans tout réservoir ou amarre du train. Combustible : 25 % de plus par corps.
- À sec ou incomplète, elle ne fait rien ; la petite chaudière du bord prend le relais. La petite
  roule comme avant, sans eau.
- **Colonne d'eau** (8 000 mB) : remplie par des tuyaux ou par un bloc d'eau sous elle ; verse
  1 000 mB par demi-seconde dans un train arrêté à 3 blocs. Un seau sur un corps marche aussi.
- Les tuyaux souples sont les amarres du mod Envol : l'eau passée dans une amarre de bord compte.
- Clic droit sur le foyer : taille, pression, traction, feu, eau, ou la pièce qui manque. Le poste
  de conduite montre la pression et l'eau.

**Passe visuelle et sonore.** Le foyer a une porte articulée et des braises qui luisent pendant
la chauffe. Le corps est cerclé de viroles rivetées. À haute pression, la soupape évacue un bref
jet de vapeur avec un sifflement. Le bec de la colonne pivote et verse pendant les transferts.
La cheminée fume quand une chaudière de sa voiture chauffe. Textures en 16, 32, 64 et 128 px.
Le protocole 28 réplique les nouveaux effets de P4 et P5.

Limites :

- pas de bogie moteur (à accorder) ni de cadran de pression ou d'eau à signal ;
- à l'écran : assemblage, plein à la colonne, état du foyer ; conduite et traction sans fenêtre ;
  amarres et deux joueurs non essayés ; réglages à sentir en jeu.

### P6. La plaque tournante

- Un palier et un plateau portant un tronçon de voie : la locomotive monte, le plateau pivote par
  crans de 45°, au clic ou au signal, elle repart dans l'autre direction.
- Elle ne tourne que si la voiture tient entièrement dessus.

**Fait** (4 décembre). Le code : `track/car/turntable.rs` (plateau, voiture reposée),
`railway/turntable.rs` (conditions, rotation), `client/world/turntables.rs` (tablier, animation).

- Le **palier** (`mecanique:turntable`) s'enterre sous le tronçon du milieu. Plateau : 9 voies
  droites, 7 en diagonale, même voie, sans liaison. Les lignes extérieures commencent à 5 cases du
  milieu en droite ligne, à 4 en diagonale.
- Un cran de 45° dure 2 s : clic droit mains vides sur le palier ou un rail libre du plateau
  (accroupi : l'autre sens), **aiguilleur** posé près du plateau (clic ou signal), ou signal sur le
  palier. Le plateau tourne aussi à vide.
- La voiture doit être seule, détachée, arrêtée, tenir dans les 9 cases, et rien ne doit gêner son
  débattement ni la place du nouveau plateau. Passagers et conducteur tournent avec elle ; la
  manette revient au point mort.
- Les tronçons changent d'axe dès le départ du cran : une sauvegarde en pleine rotation reste juste.

Limites :

- une locomotive plus longue que 9 blocs ne tourne pas ; pas de taille de plateau au choix ;
- un aiguilleur et le clic ne tournent que dans un sens, sauf clic accroupi sur le plateau ;
- à l'écran : un cran à vide de conducteur ; conduite après rotation, signaux et clics accroupis
  essayés sans fenêtre ; deux joueurs non essayés.

Pour Codex : textures du palier (il réemploie celles du roulement) et du tablier (aujourd'hui une
dalle d'acier unie, `STEEL` dans `turntables.rs`), un garde-corps ou des butoirs de bout, et un son
de rotation (aujourd'hui `core:place_metal`).

### P7. Le service

- Horaires : « un joueur à bord », « personne à bord ».
- **Courrier** : une boîte en gare adresse un colis à une autre gare, un train l'emporte.

**Fait** (4 décembre). Le code : `logistics/mail.rs` (courrier), `tech/parcels.rs`
(la boîte), `railway/autopilot.rs` (départs). Protocole 29.

- Deux départs de plus dans l'horaire des grands trains : **un joueur à bord** et **personne à
  bord** (n'importe quelle voiture du train, après 3 s à quai).
- La **boîte à courrier** (`mecanique:mailbox`) appartient à la gare du panneau le plus proche, à
  8 blocs. On y choisit la destination ; 9 cases d'envoi, le colis en attente, 9 cases de réception
  (que trémies et tubes vident).
- Un train arrêté à 4 blocs, coffre à bord, emporte le colis : sans horaire, toujours ; avec un
  horaire, seulement si la destination y figure. La boîte de la gare d'arrivée le retire de
  n'importe quel coffre du train. Les colis d'emballeuse adressés au nom d'une gare voyagent pareil.

**Passe visuelle et sonore.** La boîte orientable a un corps en fonte émaillée, une fente en
laiton et une porte de service. Le drapeau se lève avec un claquement au premier colis reçu et
redescend au retrait du dernier. Les textures existent en 16, 32, 64 et 128 px.

Limites :

- une boîte n'atteint qu'un train qui s'arrête près d'elle ; pas de correspondance entre trains ;
- les arrivées sont signalées à la boîte ;
- deux gares du même nom sont une seule destination ; deux joueurs non essayés.

## 4. Pour Codex

| Phase | Textures, modèles, animations |
|---|---|
| P2 | fait : frein à main et cadran dédiés, aiguille et manette animées, trois packs de textures |
| P3 | fait : modèles et textures dédiés, mâchoire et levier animés, tampons télescopiques et bruitages de contact |
| P4 | fait : icône et animation du cric, poussière, étincelles et bruitage de déraillement |
| P5 | fait : foyer, corps, soupape et colonne, avec modèles, textures, animations et sifflement. Bogie moteur et bielles en attente d'accord |
| P6 | à faire : textures du palier et du tablier, garde-corps ou butoirs, son de rotation (voir P6) |
| P7 | fait : boîte à courrier orientable, modèle, textures, drapeau animé et bruitage de levée |

## 5. Contraintes et risques

- Au plus 20 fichiers `.rs` par dossier : `railway/` en a déjà 19, les nouveaux modules iront dans
  des sous-dossiers. 2 500 lignes par fichier.
- Le protocole réseau montera à P1 ou P2 ; les sauvegardes des trains doivent se relire.
- P4 est la phase la plus risquée (passage voie → corps libre → voie, à plusieurs, au rechargement).
- P1 change le réglage des trains en horaire : leurs tests devront être revus.
- Tests déjà en échec, sans lien : `new_worlds_are_v3…`, un pixel de l'érable doré en debug.
