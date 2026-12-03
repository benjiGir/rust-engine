# Plan : des trains qui pèsent, à la manière de Create: Loconautics

Rédigé le 3 décembre 2026. benji a donné le dépôt de **Create: Loconautics**, un addon de Create qui
fait de chaque voiture un corps physique. **Choix A validé par benji le 3 décembre ; P1, P2 et P3 sont faites.** On en prend des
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

### P5. La vraie chaudière

- Chaudière en plusieurs blocs : **foyer**, **corps**, **cheminée**, **soupape**. Sa puissance vient
  de la taille, du combustible et de l'eau ; elle donne la traction de P1.
- L'eau se consomme ; une **colonne d'eau** près de la voie fait le plein à l'arrêt.
- Un foyer à sec s'éteint. Pas d'explosion.
- Le bloc chaudière actuel reste valable comme petite chaudière : les mondes existants roulent.
- En option : un **bogie moteur** sous la chaudière (rendu par Codex).

### P6. La plaque tournante

- Un palier et un plateau portant un tronçon de voie : la locomotive monte, le plateau pivote par
  crans de 45°, au clic ou au signal, elle repart dans l'autre direction.
- Elle ne tourne que si la voiture tient entièrement dessus.

### P7. Le service (à confirmer le moment venu)

- Horaires : « un joueur à bord », « personne à bord ».
- **Courrier** : une boîte en gare adresse un colis à une autre gare, un train l'emporte.

## 4. Pour Codex

| Phase | Textures, modèles, animations |
|---|---|
| P2 | fait : frein à main et cadran dédiés, aiguille et manette animées, trois packs de textures |
| P3 | fait : modèles et textures dédiés, mâchoire et levier animés, tampons télescopiques et bruitages de contact |
| P4 | cric de relevage ; poussière et étincelles au déraillement ; sons de choc |
| P5 | foyer (porte, lueur), corps, soupape (jet de vapeur), colonne d'eau, bogie moteur (bielles) |
| P6 | palier et plateau qui tourne |
| P7 | boîte à courrier |

## 5. Contraintes et risques

- Au plus 20 fichiers `.rs` par dossier : `railway/` en a déjà 19, les nouveaux modules iront dans
  des sous-dossiers. 2 500 lignes par fichier.
- Le protocole réseau montera à P1 ou P2 ; les sauvegardes des trains doivent se relire.
- P4 est la phase la plus risquée (passage voie → corps libre → voie, à plusieurs, au rechargement).
- P1 change le réglage des trains en horaire : leurs tests devront être revus.
- Tests déjà en échec, sans lien : `new_worlds_are_v3…`, un pixel de l'érable doré en debug.
