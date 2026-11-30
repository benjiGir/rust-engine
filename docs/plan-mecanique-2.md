# Plan : Mécanique, seconde partie (trains, colis, gabarits)

Rédigé le 29 novembre 2026. benji l'a accepté le même jour avec les recommandations (la première
option de chaque ligne de « Les choix à faire »). **Lots A, C et D faits.** benji attend
cependant de **vrais trains à bogies**, qui remplacent le lot B : voir `plan-trains.md`.

Les trois gros éléments laissés hors périmètre du premier plan (`plan-mecanique.md`) sont repris
ici. Comme avant, on reprend des idées de Create, jamais son code, ses textures ni ses noms.

## En bref

| Lot | Ce que le joueur gagne | Taille | Risque |
|---|---|---|---|
| A. Gares et horaires | les trains circulent seuls entre des gares nommées | L | moyen |
| B. Wagons à structure | des voitures et des engins construits en blocs roulent sur la voie | L | fort |
| C. Colis et commandes | demander des objets à distance, livrés emballés à une adresse | L | moyen |
| D. Gabarits et bâtisseur | copier une construction et la faire rebâtir par une machine | M | moyen |

Ordre conseillé : **A, C, D, puis B**. A s'appuie sur des wagons qui roulent déjà. C réutilise le
tunnel de tri et le bras articulé. B est le plus risqué et le moins nécessaire au jeu d'usine.

« Tutoriels animés » et « compatibilité avec des addons » restent écartés : le guide et les quêtes
remplacent les premiers, et notre API de mods remplace la seconde.

## Ce qui existe déjà et qu'on réutilise

- rails à dix formes, aiguillage commandé par signal, rail détecteur, butoir, rail d'assemblage ;
- quatre wagons (dont la locomotive), attelage, chargeur et déchargeur ;
- wagonnet porteur : une structure chevillée suit déjà un wagon dans les virages ;
- fiches d'objets (`player/item_data.rs`) : un objet peut garder des données sauvegardées ;
- tubes, trémies, tunnel de tri, verseur, bras articulé, chevilles d'assemblage, poulie à corde,
  outils qui travaillent sur un wagonnet.

## Lot A : gares et horaires

- **Gare** (bloc posé contre un rail) : porte un nom, arrête le train, dit qui est à quai.
- **Feuille de route** (objet rangé dans la locomotive) : liste d'arrêts, avec pour chacun une
  condition de départ (attendre N secondes, wagons pleins, wagons vides, signal de circuit).
- **Pilote automatique** : à chaque aiguillage, le train cherche le chemin vers la gare suivante
  (parcours du graphe des rails, recalculé quand la voie change) et commande lui-même l'aiguillage.
- **Sémaphore** (bloc) : découpe la voie en cantons ; un train n'entre pas dans un canton occupé.
- **Fin** : deux trains font navette entre une mine et l'usine sans se heurter, monde rechargé en
  route compris.
- Point délicat : les chunks non chargés. Proposition : un train en horaire garde chargés les
  chunks autour de lui (au plus 4 trains), sinon il attend.

Ce qui a été fait, et ses limites :

- le code est dans `engine_voxel/src/motion/` (`rail_graph.rs`, `rail_atlas.rs`) et
  `voxel_sim/src/vehicles/trains/` ; sauvegarde dans `trains.bin` et `rails.bin` ;
- un train ne rebrousse pas chemin au milieu d'une voie : une branche d'aiguillage ne se prend que
  du côté où part son virage (l'est, ou le sud) ;
- un serveur dédié sans aucun joueur ne charge rien : ses trains attendent ;
- le feu du sémaphore ne change pas de couleur.

## Lot B : wagons à structure

**Remplacé par les grands trains**, voir `plan-trains.md`. Ce qui suit est l'ancienne proposition.

- **Bogie** : un rail d'assemblage prend une structure à cheval sur deux wagonnets attelés. La
  structure suit la corde entre les deux, donc des voitures longues passent les virages.
- Les passagers sont portés (déjà vrai pour les structures qui tournent à plat).
- Outils emportés (foreuses, faucheuses) : une foreuse de tunnel sur rails.
- **Non prévu** : courbes libres hors de la grille. Les rails restent des blocs.
- **Fin** : une voiture de 3 × 7 blocs fait le tour d'une boucle avec un joueur debout dedans.

## Lot C : colis et commandes

- **Emballeuse** (machine) : met jusqu'à 9 piles dans un **colis**, avec une adresse écrite au menu.
- **Colis** : un objet comme un autre (courroies, tubes, wagons coffres le transportent).
- Le **tunnel de tri** et la trémie filtrent par adresse, avec un joker (`atelier/*`).
- **Déballeuse** : rend le contenu dans l'inventaire derrière elle.
- **Magasinier** (bloc posé sur un coffre) : déclare ce coffre comme stock d'un réseau nommé.
- **Guichet de commande** : liste le stock du réseau ; on choisit des objets et une adresse, les
  emballeuses préparent les colis.
- **Fin** : depuis la maison, commander 64 plaques ; le colis arrive par wagon et se déballe.

Ce qui a été fait, et ses limites :

- le code est dans `engine_voxel/src/tech/parcels.rs` et `voxel_sim/src/logistics/` ; sauvegarde dans
  `parcels.bin`, les colis dans `items.bin` (version 3) ;
- la déballeuse vide le colis dans ses propres cases de sortie (trémies et tubes les reprennent),
  et non « derrière elle » ;
- une emballeuse ne sert une commande que si elle est vide, et ne prend que dans les coffres qu'elle
  touche ;
- le stock d'un magasinier déchargé est celui vu en dernier ;
- la fiche d'un colis détruit sans être ouvert reste dans le monde.

## Lot D : gabarits et bâtisseur

- **Gabarit** (objet) : on désigne deux coins ; la fiche garde les blocs et leur orientation (au
  plus 32 × 32 × 32). Les contenus de coffres ne sont jamais copiés.
- **Table à dessin** : enregistre, nomme et duplique les gabarits.
- **Bâtisseur** (machine entraînée) : pose le gabarit bloc par bloc, prend les matériaux dans les
  coffres voisins, saute ce qui est occupé et liste ce qui manque. Un aperçu translucide montre
  l'emplacement avant de lancer.
- Pas de canon : le bâtisseur pose à distance avec un jet de poussière.
- **Fin** : une maison de 200 blocs est rebâtie à l'identique, sans créer un seul objet.

Ce qui a été fait, et ses limites :

- le code est dans `engine_voxel/src/tech/blueprint.rs` et `voxel_sim/src/templates/` ; les
  gabarits sont dans les fiches d'objets, `items.bin` (version 4) ;
- la table à dessin n'a pas d'enregistrement à part : la copie se fait avec le gabarit en main, la
  table nomme, duplique et efface ;
- les cultures, les liquides et les têtes de piston ne sont pas copiés ; les rails reprennent la
  forme que leur donnent leurs voisins ;
- les machines sont rebâties neuves, sans réglages ni contenu ;
- le bâtisseur ne pose que dans des chunks chargés, et ne casse rien pour faire de la place ;
- l'aperçu montre un bloc taillé comme un cube plein ;
- la fiche d'un gabarit détruit sans être effacé reste dans le monde.

## Les choix à faire

La première option de chaque ligne est la recommandation.

| N° | Question | Options |
|---|---|---|
| 1 | Quels lots ? | **A, C et D, puis on décide pour B** · les quatre · A seul |
| 2 | Où vivent trains et colis ? | **dans le mod Mécanique** · un second mod « Logistique » qui en dépend |
| 3 | Les trains loin du joueur ? | **ils gardent leurs chunks chargés (4 au plus)** · ils attendent le retour du joueur |
| 4 | Copier des blocs à état ou précieux ? | **tout bloc posable, payé à l'identique** · liste blanche de blocs de construction |
| 5 | Le multijoueur ? | **chaque lot marche à plusieurs avant d'être fini** · solo d'abord |

## Contraintes

Les mêmes que le premier plan : un commit par lot, essais en jeu dans un dossier de sauvegardes à
part, format des chunks inchangé, aucun fichier au-delà de 2 500 lignes, au plus 20 fichiers `.rs`
par dossier, contenu et textures originaux (`tools/assetgen`).
