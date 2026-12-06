# Plan : quels addons de Create valent encore le coup

Rédigé le 4 décembre 2026. Liste validée le même jour avec les choix recommandés (section 6) :
**les rangs 1, 2 et 3 sont codés** (section 9), non commités ; un essai en jeu doit suivre avant le
rang 4. Comme pour les autres
plans, on reprend des mécaniques de jeu, jamais le code, les textures, les modèles, les sons ni les
noms. Les noms ci-dessous sont des propositions à nous.

## 1. En bref

| Rang | Thème (addon qui l'inspire) | Ce que le joueur gagne | Coût | Risque |
|---|---|---|---|---|
| 1 | Gisements (Ore Excavation) | du minerai sans fin, loin de la base, à ramener par train | M | faible |
| 2 | Courant (Crafts & Additions) | la rotation devient de l'énergie, fils tendus, bobine de charge | M | faible |
| 3 | Arroseur et souffleries (Slice & Dice, Dragons Plus) | fermes arrosées, teinture, gel et ponçage en série | S | faible |
| 4 | Savoir liquide (Enchantment Industry) | l'expérience se stocke, circule en tuyau et alimente l'enchantement | M | moyen |
| 5 | Cuisine mécanique (Slice & Dice, Central Kitchen) | de vrais plats à effets, préparés à la chaîne | L | faible |
| 6 | Pièces de confort (Connected, et la 6.0 de Create) | frein, sécurité de surcharge, signaux sans fil, commandes automatiques | M | faible |
| 7 | Hydrocarbures (Diesel Generators, The Factory Must Grow) | nappes, chevalet de pompage, distillation, moteurs à carburant | L | moyen |
| 8 | Décor d'atelier (Deco, Bells & Whistles) | passerelles, lampes grillagées, tôles, conteneurs, sièges | M | faible |
| 9 | Équipement à air comprimé (Stuff 'N Additions, grappins) | propulseur dorsal et grappin, surtout entre les vaisseaux | M | moyen |
| 10 | Plongée (Deep Seas) | des sous-marins sur le système d'Envol | XL | fort |

Ordre conseillé : **1, 2, 3, puis un essai en jeu**, ensuite 4 et 5. Les rangs 7 à 10 se décident
plus tard.

**Les tailles** sont relatives, comme dans les plans précédents : S = une phase, M = deux ou trois
phases, L = quatre ou cinq, XL = six ou plus avec de la recherche. À titre de repère, Envol et les
trains pesants (sept phases chacun) étaient XL. Ce sont des estimations faites en lisant les plans
et quelques fichiers, pas des mesures.

## 2. Ce qu'on écarte parce qu'on l'a déjà

| Addon | Chez nous |
|---|---|
| Steam 'n' Rails | `plan-rails.md` (R, S et T faits) et `plan-trains.md` |
| Create Aeronautics, Offroad | mod Envol, `plan-structures-mobiles.md` |
| Create: Loconautics | `plan-trains-physiques.md` (P1 à P7) |
| Copycats+ | `plan-formes.md`, `plan-formes-2.md` |
| Chisel, Rechiseled | mod `ciseau`, lot 1 (`plan-ciseau.md`) |
| Colis et commandes (Create 6.0) | `plan-mecanique-2.md`, lot C |
| Schémas et canon à construire | gabarits et bâtisseur, lot D |
| Coffres et sacs façon Sophisticated | `plan-stockage.md`, mod Entrepôt |

## 3. Les lots proposés

### 1. Gisements (M)

Inspiration : Create Ore Excavation, qui cache des veines inépuisables par chunk, exploitées par une
foreuse entraînée, avec un objet pour les repérer.

- Une **veine** se calcule depuis la graine et la position du chunk. Le terrain ne change pas : la
  génération v1 reste figée et les mondes existants en profitent.
- **Sonde** (objet) pour lire la veine sous ses pieds, puis la noter sur la carte ou la boussole.
- **Derrick** (machine entraînée, grosse demande de rotation) : sort du minerai brut sans fin, à un
  débit fixé en données. Il demande une tête de forage qui s'use.
- Des **poches de fluide** (eau, lave) prêtes pour le rang 7.
- Pourquoi en premier : les trains, horaires et colis ont enfin une raison d'aller loin.
- Moteur : le tirage des veines, une recette liée au lieu. Mod : sonde, derrick, quêtes.
- À choisir : débit lent et infini (recommandé), ou veines très riches mais épuisables.

### 2. Courant (M)

Inspiration : Create Crafts & Additions (moteur et alternateur, câbles, accumulateur, bobine,
laminoir).

- Le jeu a déjà l'énergie, les câbles, la batterie, le panneau solaire et `core:motor`
  (énergie vers rotation). Je n'ai trouvé **aucun passage de la rotation vers l'énergie** : c'est le
  manque principal, et il est petit.
- **Génératrice** : consomme de la rotation, produit de l'énergie, avec des pertes (aucune boucle
  gratuite avec le moteur).
- **Isolateurs et fils tendus** entre deux points, sans câble bloc par bloc.
- **Banc d'accumulateurs** qui grandit en blocs.
- **Bobine** : charge les objets qui passent sur une courroie et pique les créatures.
- **Laminoir** : barres et fil, ingrédients des recettes électriques.
- Moteur : énergie dans un fil à distance et son dessin (proche de la corde existante), capacité
  d'objet chargeable.

### 3. Arroseur et souffleries (S)

Le meilleur rapport entre gain et coût.

- **Arroseur** : alimenté en tuyau, il arrose les cultures (eau), les fait pousser (engrais liquide)
  ou diffuse une potion. Il marche sur une structure mobile.
- **Soufflerie** : trois traitements en plus de laver et cuire : geler (neige), teindre (les laines
  ont déjà quinze couleurs), poncer (sable).

### 4. Savoir liquide (M)

Inspiration : Create Enchantment Industry (expérience en fluide, trappe à expérience, meule
automatique, enchanteur et enclume automatiques, imprimante, réparation par verseur).

- Un fluide **essence** (nom à choisir), stocké en réservoir.
- **Siphon** : verse son expérience dans un réservoir, ou la reprend.
- **Meule à désenchanter** : rend de l'essence à partir d'un objet enchanté.
- **Enchanteur mécanique** : applique un enchantement réglé à un objet sur la courroie, payé en
  essence.
- **Presse à copier** : copie livres enchantés, horaires et gabarits.
- Il s'appuie sur ce qu'a déjà `plan-apotheose.md` (raretés, bibliothèque, tomes).
- Moteur : des recettes qui lisent et modifient les données d'un objet. C'est le point délicat :
  usure, enchantement et affixes ne doivent jamais se perdre ou se dupliquer.

### 5. Cuisine mécanique (L)

Inspiration : Slice & Dice et Central Kitchen, qui automatisent le mod de cuisine Farmer's Delight.
Nous n'avons pas l'équivalent de ce dernier : il faut **d'abord les plats**.

- Phase a : marmite, planche à découper, une quinzaine de plats avec des effets (système des potions),
  à partir des cultures, baies et viandes existantes.
- Phase b : trancheuse entraînée, marmite chauffée par le foyer, bras articulé qui sert la marmite.
- Phase c : quêtes, guide, nouvelles cultures si le besoin se voit.
- Peut vivre dans un mod à part (`cuisine`) qui dépend de Mécanique.
- Surtout des données et des textures ; peu de moteur.

### 6. Pièces de confort (M)

Inspiration : Create: Connected (embrayages et renvois en plus, réservoirs couchés, batterie
cinétique, transmetteurs) et la jauge de réapprovisionnement de Create 6.

- **Frein**, **goupille de rupture** (saute avant que tout le réseau se bloque), **ressort
  moteur** qui emmagasine de la rotation.
- **Émetteur et récepteur** de signal sans fil, par fréquence.
- **Jauge de réapprovisionnement** : le guichet commande seul quand un stock passe sous un seuil.
- **Réservoirs et coffres couchés**.
- Chaque pièce est indépendante : on peut piocher.

### 7. Hydrocarbures (L)

Inspiration : Create Diesel Generators et The Factory Must Grow (pétrole, chevalets de pompage,
distillation, moteurs, bitume).

- Nappes lues comme les veines du rang 1.
- **Chevalet de pompage**, **colonne de distillation** (plus haute, plus de produits), **moteur à
  carburant** très puissant, bitume pour les routes des véhicules à roues.
- Carburant pour les trains et les vaisseaux.
- Moteur : des recettes à plusieurs sorties de fluide et une machine en plusieurs blocs.
- Attention à l'équilibre : la roue à aubes, le moulin et la vapeur doivent garder un intérêt.

### 8. Décor d'atelier (M, surtout pour Codex)

- Passerelles et garde-corps, lampes grillagées, tôles, conteneurs, quais de gare, sièges pour les
  passagers.
- Peu de code (formes, raccords, une position assise), beaucoup de textures et de modèles.
- Un phare qui éclaire en roulant demanderait une lumière mobile dans le moteur : à compter à part
  (L).

### 9. Équipement à air comprimé (M)

- **Réservoir dorsal** rempli par un compresseur entraîné, **propulseur** (saut long, vol
  stationnaire court), **grappin**.
- Touche à la physique du joueur et à sa prédiction en multijoueur : c'est là qu'est le risque.

### 10. Plongée (XL)

- Ballasts, coque étanche, air à bord, pression. La flottaison existe (`motion/ship.rs`), pas
  l'intérieur sec sous l'eau ni les fonds à explorer.
- À n'ouvrir que si l'océan devient un lieu de jeu.

## 4. Écartés pour l'instant

| Addon | Pourquoi | À revoir si |
|---|---|---|
| Big Cannons (artillerie, XL) | très lourd (fonderie en plusieurs blocs, balistique, destruction) et rien à assiéger | un mode combat ou des forteresses ennemies arrivent |
| New Age, Nuclear (réacteurs, L) | de la puissance de fin de partie sans rien qui la consomme | les rangs 1, 2 et 7 sont joués et que la puissance manque |
| Northstar, Cosmonautics (espace, XL) | nouvelles dimensions, gravité, oxygène : un jeu dans le jeu | Envol est bien éprouvé |
| Mechanical Spawner (S ou M) | casse vite l'équilibre ; les cages de Donjons existent déjà | on veut des fermes à butin pour l'aventure |
| Utilities (coffre, cuve et moteur à distance) | la téléportation enlève leur intérêt aux trains et aux colis | jamais, à mon avis |
| Hypertubes (tubes pour voyager) | fait double emploi avec les trains ; page non lue | on veut un transport personnel |
| Sound of Steam (orgue à tuyaux, S) | joli, sans effet sur le jeu | une pause plaisir, avec le sifflet existant |

## 5. Avant d'ajouter du contenu

Les plans récents laissent beaucoup de choses **jamais essayées en jeu** (surtout « À reprendre »
dans `plan-structures-mobiles.md`). Je
conseille une phase courte (S) d'essai en survie avant le rang 1.

## 6. Les choix à faire

La première option de chaque ligne est la recommandation.

| N° | Question | Options |
|---|---|---|
| 1 | Par quoi commencer ? | **rangs 1, 2 et 3, puis un essai** · le rang 4 d'abord · une phase d'essais seule |
| 2 | Où vivent ces ajouts ? | **gisements et soufflerie dans Mécanique ; courant, cuisine et hydrocarbures en mods à part** · tout dans Mécanique |
| 3 | Les veines ? | **infinies et lentes** · épuisables et riches |

## 7. Contraintes

Les mêmes que les plans précédents : un commit par phase, aucun push, génération v1 figée, nouveaux
blocs de `core` à la fin du fichier, au plus 20 fichiers `.rs` par dossier et 2 500 lignes par
fichier, aucun fichier de réexport, contenu original (`tools/assetgen`), tout marche à plusieurs,
rendu à Codex.

## 8. Sources et limites

Je n'ai essayé aucun de ces mods. Je me suis appuyé sur des résumés de recherche web et, pour
quatre d'entre eux, sur leur page. Les téléchargements (Modrinth, en millions, chiffres de dates
différentes) indiquent la popularité, pas la qualité.

| Addon | Téléch. | Source |
|---|---|---|
| Crafts & Additions | ~11,7 | [Modrinth](https://modrinth.com/mod/createaddition) |
| Slice & Dice | 8,2 | [Modrinth](https://modrinth.com/mod/slice-and-dice) |
| Connected | 7,7 | [Modrinth](https://modrinth.com/mod/create-connected) |
| Diesel Generators | ~6,5 | [classement tiers](https://minecrafthub.io/articles/best-minecraft-tech-mods), [CurseForge](https://www.curseforge.com/minecraft/mc-mods/create-diesel-generators) |
| Enchantment Industry | ~6,4 | [classement tiers](https://minecrafthub.io/articles/best-minecraft-tech-mods), [Modrinth](https://modrinth.com/mod/create-enchantment-industry) |
| Big Cannons | ~5,9 | [Modrinth](https://modrinth.com/mod/create-big-cannons) |
| Stuff 'N Additions | 2,9 | [Modrinth](https://modrinth.com/mod/create-stuff-additions) |
| Utilities | 2,3 | [Modrinth](https://modrinth.com/mod/create-utilities) |

Autres pages : [Ore Excavation](https://www.curseforge.com/minecraft/mc-mods/create-ore-excavation),
[Central Kitchen](https://modrinth.com/mod/create-central-kitchen),
[Dragons Plus](https://modrinth.com/mod/create-dragons-plus/changelog),
[The Factory Must Grow](https://www.curseforge.com/minecraft/mc-mods/create-industry),
[New Age](https://www.curseforge.com/minecraft/mc-mods/create-new-age),
[Bells & Whistles](https://modrinth.com/project/gJ5afkVv),
[Northstar Redux](https://www.curseforge.com/minecraft/mc-mods/northstar-redux),
[Cosmonautics](https://github.com/CosmonauticsTeam/Create-Cosmonautics),
[Deep Seas](https://github.com/MaxCreateMC/Create-Deep-Seas),
[Sound of Steam](https://www.curseforge.com/minecraft/mc-mods/create-sound-of-steam).

## 9. Ce qui est fait (rangs 1 à 8)

- **Gisements** (Mécanique) : `veins.ron`, derrick, trépan, sonde, commande `/veins`, quêtes.
- **Courant** (nouveau mod `courant`) : génératrice, isolateurs et fils tendus, accumulateurs en
  banc, bobine qui recharge et foudroie, laminoir, foreuse électrique rechargeable.
- **Arroseur et souffleries** (Mécanique) : arroseur à eau, engrais liquide ou brume de potion ;
  la soufflerie gèle (neige), ponce (sable) et teint les laines d'après un échantillon posé sur un
  établi dans son passage.

Écarts avec la proposition : la foreuse électrique recharge sa propre usure au lieu d'une capacité
d'objet générale ; la teinture passe par un échantillon (le jeu n'a pas de teintures).

Limites connues : un derrick ne travaille que dans un chunk chargé, et rien n'empêche d'en mettre
plusieurs sur la même veine ; les fils ne se tendent que dans le monde, pas sur une structure ;
les brumes ne touchent que les joueurs. Les textures sont provisoires.

### Rang 4 : savoir liquide (nouveau mod `savoir`)

Quintessence (`core:quintessence`), siphon, meule à désenchanter, enchanteur mécanique et presse à
copier. Voir « Le savoir » dans modding.md pour les prix.

Écarts avec la proposition : l'enchanteur prend son réglage d'un livre posé dans sa case ; la
meule et la presse travaillent dans leurs cases (les tubes les alimentent), seul l'enchanteur est
sur courroie.

Limites connues : le compte payé d'une machine est perdu si on la casse ; la meule détruit les
enchantements au lieu de les rendre en livre (le tome d'extraction reste là pour cela) ; ni
trappe à expérience ni réparation par la quintessence.

Les quatre machines ont des textures propres aux packs 32, 64 et 128. La fenêtre du siphon
affiche le niveau du réservoir. La meule a un disque entraîné. La tête d'inscription et
le plateau de copie suivent l'avancement du travail visible dans la réplique du client.

### Rang 5 : cuisine mécanique (nouveau mod `cuisine`)

Couteau, planche à découper, farine, sept ingrédients découpés, marmite sur le foyer, trancheuse,
seize plats à effets, guide et quêtes. Voir « La cuisine » dans modding.md.

Écarts avec la proposition : aucun bloc nouveau pour le bras (le bras, les tubes et les goulottes
garnissent déjà la marmite) ; aucune culture nouvelle.

Deux plats de même effet gardent la durée la plus longue et la puissance la plus forte. La
pâtisserie reste limitée par l’absence d’œufs, de lait et de sucre.

Les trois blocs, le couteau, les ingrédients et les plats ont des dessins pour chaque pack.
La marmite ouverte montre son liquide et les ingrédients reçus par le client. Les bulles et
la vapeur suivent la cuisson. La lame de la trancheuse tourne avec l'arbre.

### Rang 6 : pièces de confort (mod `mecanique`)

Frein, goupille de rupture, ressort moteur, émetteur et récepteur radio, jauge de
réapprovisionnement, réservoir et coffre couchés, recettes, guide et quatre quêtes. Voir « Les
pièces de confort » dans modding.md.

Écarts avec la proposition : la jauge est un bloc à part posé sur un coffre, et non un réglage du
guichet ; son seuil se donne avec une pile en main ; tout est écrit dans le moteur, sans script.

Limites connues : la radio ne porte qu'entre chunks chargés ; les quantités commandées par une
jauge et pas encore arrivées ne sont pas sauvegardées (après un rechargement elle peut recommander) ;
un ressort cassé perd sa charge ; le coffre couché ne se jumelle pas.

Les pièces ont des finitions propres aux packs 32, 64 et 128. Le frein serré, la goupille rompue
et le récepteur actif se distinguent au premier regard. Le ressort est hélicoïdal et suit la
rotation de l'arbre ainsi que la charge. L'aiguille de la jauge indique le stock du coffre sous
le bloc par rapport au seuil. Le hublot du réservoir affiche son niveau et le couvercle du coffre
s'ouvre quand son inventaire est consulté.

### Rang 7 : hydrocarbures (nouveau mod `hydrocarbures`)

Nappe de pétrole (veine `oil`), chevalet de pompage (un joint de pompe par lot de 4 seaux), colonne
de distillation sur un foyer (un seau de brut donne 250 mB de naphte, 450 de gazole, 300 de
mazout), moteur à carburant (capacité 192 à 48 tr/min, plus que la machine à piston), cuve à bitume
et asphalte, avec guide et quêtes. Voir « Les hydrocarbures » dans modding.md.

Moteur : plusieurs fluides en sortie d'une machine à données (`output_tanks`), et `fuel:` pour le
moteur à carburant (extension de `core:boiler`).

Écarts avec la proposition : la colonne est un seul bloc haut, pas une machine en plusieurs
blocs ; le brut vient du chevalet seul (le derrick de Mécanique ne le pompe pas).

Limites : le carburant n'alimente ni les trains ni les vaisseaux ; l'asphalte n'a pas d'effet
sur la vitesse des véhicules ; les fluides ne se répandent pas dans le monde. Équilibre : la
roue à aubes, le moulin et la vapeur restent sans pétrole, mais le moteur à carburant les dépasse
tant qu'on a du brut.

Les quatre machines, l'asphalte et les deux objets ont des textures propres aux packs 32, 64
et 128. Le chevalet entraîne le balancier, la tige et la bielle. Les hublots de la colonne
indiquent les niveaux de naphte, gazole et mazout, et celui de la cuve indique sa réserve de mazout.

### Rang 8 : décor d'atelier (nouveau mod `decor`)

Passerelle (caillebotis qu'on traverse du regard et de la lumière), garde-corps droit et d'angle,
lampe grillagée (lumière 15), trois tôles (ondulée, rivetée, larmée), trois conteneurs (rouge,
bleu, vert ; une fleur les repeint), quai et bord de quai (bande jaune), banc, chaise et siège
voyageur. Tout est en données (boîtes, textures, recettes, guide, quêtes) sauf les sièges.

Moteur : le comportement `core:seat` (`vehicles/seats.rs`). Un clic droit assoit le joueur, Maj le
relève ; une place prise est refusée ; casser le siège relève l'occupant. Le passager est porté
comme dans un wagonnet : une ancre invisible posée sur le siège sert d'hôte au composant `Riding`.
Voir « Le décor d'atelier » dans modding.md.

Limites : l'ancre n'est ni sauvegardée ni envoyée aux autres fenêtres (le passager assis est vu
debout, à la hauteur de l'assise) ; le siège ne suit pas un wagon ou une structure mobile ; pas
de pose assise ni d'orientation du regard (à habiller côté rendu) ; le garde-corps ne se raccorde
pas tout seul (deux pièces, droite et angle) ; le phare qui éclaire en roulant reste à compter à
part (lumière mobile, L).

Les éléments ont une finition propre à chaque pack. Le caillebotis est formé de barres
ajourées, la lampe a une cage et un diffuseur, les conteneurs ont des portes orientables
avec tringles, et la bande d'avertissement suit le bord du quai à la pose.
