# Plan : beaucoup plus de biomes et de paysages (génération v5)

**Statut : go reçu le 27 novembre. Lots L0, L1 et L2 faits (voir §7). Lot L3 (vague 2) fait le 28, en quatre sous-lots. Lot L4 (vague 3) en cours.**

## En bref

Ajouter des biomes aujourd'hui donnerait surtout des confettis posés sur le même relief. Je recommande de
construire d'abord trois outils, puis d'ajouter les paysages par vagues :

1. **Familles et variantes** : le climat choisit une famille, un bruit de région choisit la variante.
2. **Formes de relief** : mesas, canyons, dunes, plateaux, lacs.
3. **Une roche par région** : des falaises rouges, blanches ou blondes au lieu du gris partout.

Cible : environ **24 nouveaux paysages** en trois vagues (on passe de 59 biomes à environ 83), dans une
**génération v5** qui ne touche pas à tes mondes existants.

## 1. Ce qu'on a aujourd'hui (mesuré)

Mesure faite le 27 novembre sur une zone de 24,6 km sur 12,3 km (d'un pôle à l'autre), un point tous les 16
blocs, graines 42 et 7, sur la copie de travail du dépôt. L'outil est un petit programme temporaire hors du
dépôt.

| Constat | Graine 42 | Graine 7 |
|---|---|---|
| Part de la jungle et des 3 biomes enneigés (plaines, taïga, sapinière), hors océans | 33,5 % | 34,4 % |
| Biomes de terre ou de côte sous 0,5 % de la surface | 16 sur 49 | 17 sur 50 |
| Savane | 0,02 % | 0,19 % |
| Plaine | 0,11 % | 0,06 % |
| Biomes de la famille « terres » dont le dénivelé médian sur 80 blocs reste sous 20 blocs | 33 sur 38 | 33 sur 39 |

Ces 33 biomes couvrent 94 % de la surface de leur famille. En marchant, la couleur et les arbres changent, la
forme du sol presque pas.

Pourquoi :

- **La v4 ignore les réglages de relief des biomes.** `relief` (décalage, amplitude, terrasses) et `rock_above`
  de `biomes.ron` ne servent qu'à la v1 (`generator.rs`, fonctions `land_relief` et `layer`). Les terrasses des
  plateaux rouges n'existent donc pas dans un monde v4. Seules les formes tirées de la continentalité, de
  l'érosion, des vallées et les volcans façonnent le sol.
- **Les falaises sont grises partout** : `surface_v4.ron` met `core:stone` sur tout versant raide.
- **La table des biomes est serrée** : six paramètres et des cases ajustées à la main. Chaque ajout vole de la
  place aux voisins. L'humidité chaude est si forte que la savane sèche n'a presque plus de case.
- **Les formations sont rares** : à part les arbres, les volcans, les sources chaudes et les rochers
  erratiques, rien ne dessine de repère dans le paysage.

## 2. Ce que fait Nature's Spirit

Sources : [page Modrinth](https://modrinth.com/mod/natures-spirit),
[dépôt GitHub](https://github.com/Team-Hibiscus/NaturesSpirit) (branche 26.1.2). J'ai fait lire les
descriptions des 51 biomes du dépôt. **Les formes de terrain et d'arbres ci-dessous sont déduites des noms des
éléments placés** : leur configuration détaillée et le code de placement n'ont pas été lus, et le mod n'a pas
été testé en jeu.

- **51 biomes**, inspirés de lieux réels « du Mexique au Vietnam ».
- **Des familles** : un même thème se décline (forêt dense, clairsemée, enneigée, ventée ; plusieurs déserts ;
  plusieurs hautes terres). C'est la source principale de leur variété.
- **Une signature par biome** : en général une essence ou un buisson, une fleur ou une herbe, souvent une roche
  de falaise ou de rocher propre à la famille (plusieurs roches claires, rouges, grises).
- **De nombreuses essences** à silhouettes très différentes (conifères, arbres de désert, palmiers, saules,
  arbres à fleurs).
- **De l'eau décorée** : marais, mares, plantes aquatiques, sources.
- **Une ambiance par biome** : couleur du brouillard et du ciel, musique.
- **Placement** : les versions publiées demandent TerraBlender (des régions de biomes pondérées) ; le dépôt
  récent annonce Lithostitched. Je n'ai pas vérifié leurs réglages.
- **Licence** : propre au mod, texte non vérifié. On n'en reprend rien : ni code, ni textures, ni noms.

| À prendre | À laisser |
|---|---|
| familles et variantes | fromage, pizza, ascenseurs de lotus, générateur de calcite (jeu, pas génération) |
| une signature par paysage | le nombre pour le nombre |
| roches et rochers propres à une région | les noms et l'identité visuelle de ses biomes |
| mares et plantes aquatiques | les villages par biome (un chantier à part, plus tard) |
| brouillard et ciel par biome | la musique par biome (à voir avec le son) |

## 3. Les recommandations

### 3.1 Une génération v5

La v4 reste telle quelle. La v5 a ses fichiers `terrain_v5.ron` et `biomes_v5.ron` ; elle lit encore
`surface_v4.ron` et recevra son `surface_v5.ron` au lot L1 (falaises par biome).
Modifier la v4 changerait les chunks pas encore générés de tes mondes et créerait des coupures (le jeu ne ferait
qu'afficher un avertissement).

Point à soigner : `biomes.ron` est partagé. Les nouveaux biomes s'ajoutent à la fin et sont exclus de la v1. Un
biome existant qu'on veut enrichir (roche, arbres, plantes) reçoit des champs propres à la v5, pour que la v3 et
la v4 ne bougent pas.

### 3.2 Familles et variantes

La table climatique choisit une **famille** (une vingtaine de cases larges). Un **bruit de région** (des cellules
d'environ 700 blocs aux bords ondulés) choisit ensuite une variante selon des poids.

```ron
(family: "tempere_sec", temperature: (-0.15, 0.2), humidity: (-2.0, -0.1),
 variants: [("core:plains", 3), ("core:great_prairie", 3), ("core:lavender_field", 1)])
```

Ce que ça apporte : ajouter un biome tient en une ligne, les proportions se règlent par un nombre, les plaques
ont une taille minimale, et deux voisins d'une même famille restent cohérents.

Test imposé sur trois graines : aucun biome de surface ordinaire sous 0,3 % des terres, aucun au-dessus de 8 %.
Les biomes liés au relief (pics, volcan, fjords) ont leurs propres seuils. Le test de frontières cohérentes de
la v4 reste.

### 3.3 Des formes de relief

De nouveaux nœuds de densité, sur le modèle des cônes de volcan : **terrasses** (mesas), **canyons**, **dunes**,
**plateaux à falaises**, **cuvettes** (lacs et tourbières). Chaque famille ou variante choisit la sienne, qui
s'efface en douceur vers ses bords. Elles apparaissent aussi dans le terrain lointain, calculé depuis la même
densité.

La densité est calculée sur une grille de 4 blocs en largeur et 8 en hauteur : tout ce qui est plus fin
(aiguilles, arches, affleurements, blocs géants) devient une **formation** posée comme un arbre, décrite dans un
fichier `formations.ron`, avec sa version simplifiée au loin.

**Le risque technique principal** : le relief doit connaître la variante choisie, et la transition entre deux
reliefs ne doit pas faire de mur. Je le prouve sur une seule forme (les mesas) avant d'écrire les autres. Si le
mélange est laid, les reliefs restent liés au climat seul, comme les volcans, avec moins de liberté.

### 3.4 Roches et sols

Chaque biome peut nommer sa **roche** (les premiers blocs sous le sol) et sa **falaise** (les versants raides).
La roche propre s'arrête vers 16 blocs de profondeur, pour ne pas toucher aux minerais.

Nouvelles roches originales : craie, calcaire blond, grès rose, ardoise bleue, basalte. Chacune avec ses formes
taillées et ses recettes, textures produites par `assetgen`.

### 3.5 Ambiance (facultatif)

Une teinte de brouillard et de ciel par biome, mélangée aux frontières. Cela n'existe pas chez nous (le ciel ne
dépend que du temps et de l'heure). Petit à moyen chantier, fort effet sur l'identité d'un lieu.

## 4. Le catalogue proposé

Les noms et les dessins sont les nôtres. Les essences et les roches sont celles du monde réel.

### Vague 1 : changer les formes (peu de nouvelles textures)

| Paysage | Climat | Ce qu'on voit | Nouveau |
|---|---|---|---|
| Mesas rouges (les plateaux rouges refaits) | brûlant sec | paliers, falaises rayées | terrasses |
| Gorges de grès | chaud sec | canyon profond, rivière au fond | canyon |
| Mer de dunes | brûlant aride | longues dunes parallèles | dunes |
| Hauts plateaux | frais | table herbeuse bordée de falaises | plateau |
| Tourbières | frais humide | mares, mousse, troncs morts | cuvettes |
| Forêt aux aiguilles | tempéré humide | colonnes de pierre moussue entre les arbres | formation |
| Forêt des géants couchés | frais humide | troncs énormes à terre, rochers | formation |
| Champs de glace | glacial | aiguilles et blocs de glace | formation |

### Vague 2 : nouvelles essences et roches

| Paysage | Climat | Signature |
|---|---|---|
| Falaises d'albâtre | côte tempérée | craie blanche, pelouse rase |
| Calanques | côte chaude | calcaire blond, pins tordus, eau claire |
| Pinède des sables | tempéré sec | pin parasol, sable, bruyère |
| Mélézin doré | montagne froide | mélèzes jaunes, rochers gris |
| Saulaie | berges tempérées | saules pleureurs, roseaux |
| Bambouseraie | chaud humide | bambous serrés |
| Palmeraie et oasis | désert | palmiers autour de l'eau |
| Savane aux baobabs | chaud sec | baobabs, herbe haute dorée |

### Vague 3 : les paysages spectaculaires

| Paysage | Climat | Signature |
|---|---|---|
| Mangrove | côte tropicale | arbres sur racines, eau trouble |
| Bois de jacarandas | chaud moyen | couronnes violettes, pétales au sol |
| Pinacles calcaires | tropical | forêt de lames de pierre |
| Orgues de basalte | côte froide | colonnes hexagonales |
| Désert de sel | brûlant | croûte blanche plate, flaques |
| Chaos de granit | tempéré | boules de roche géantes |
| Forêt pétrifiée | désert | troncs de pierre |
| Taïga à lichen | grand nord | sol pâle, conifères clairsemés |

## 5. Les lots

| Lot | Contenu | Ce que tu vois à la fin | Taille |
|---|---|---|---|
| **L0** | v5, familles et variantes, rééquilibrage, test de répartition | carte avant et après : savanes et plaines retrouvées | moyen |
| **L1** | essai des mesas, puis canyon et dunes ; falaise par biome | captures au sol et au loin de 3 paysages | gros |
| **L2** | système de formations, reste de la vague 1 | les 8 paysages de la vague 1 | moyen |
| **L3** | vague 2, par sous-lots de 2 ou 3 paysages | une capture par paysage | gros |
| **L4** | vague 3, même rythme | idem | gros |
| **L5** | (facultatif) brouillard et ciel par biome | comparaison de captures | petit à moyen |

Chaque lot se termine par des tests, une carte, des captures, un commit, et ton avis avant le suivant.

### Coûts et contraintes

- **Une essence d'arbre coûte cher** : pour le cerisier, il a fallu toucher les blocs, objets, recettes, butins,
  la forme de l'arbre, sa version lointaine, le sol sous l'arbre, les feuilles qui tombent et les textures des
  trois packs. Les essences vivent dans de nouveaux modules (`trees.rs` fait 1 424 lignes, la limite est 2 500).
- `registry.rs` fait 2 384 lignes : le découper avant d'y ajouter du code.
- Les numéros de biome tiennent sur 8 bits (256 au plus, mods compris) : large.
- **Performance** : budget de +10 % au plus sur le temps de génération d'un chunk, mesuré par le banc
  `generation` à chaque lot. Le terrain lointain est vérifié aussi.

## 6. Ce que tu dois décider

1. **Go pour la v5 et le lot L0 puis L1 ?** *Recommandation : oui.*
2. **Priorité après L1 : les formes ou les arbres ?** *Recommandation : les formes (L2 avant L3), c'est ce qui
   manque le plus dans les mesures.*
3. **Taille des plaques** : environ 700 blocs (environ 2 minutes en courant, un peu moins de 3 en marchant), plus ou moins ?
   Aujourd'hui elles vont d'environ 100 à 1 900 blocs selon le biome.

## 7. État des lots

### L0 : le socle de la v5 (fait)

La v5 se choisit à la création d'un monde avec `VOXEL_GENERATION=5`. Les nouveaux mondes restent en v4 tant que
la v5 est en construction. Le relief est celui de la v4 : seuls le choix des biomes et le bruit d'humidité changent.

- **Familles et variantes** : `biomes_v5.ron` (une case dit `biome`, ou `family` et ses `variants` pondérées) ;
  les régions sont dans `generator/regions.rs` (cellules de Voronoï aux bords ondulés).
- **Écarts avec le plan** : les cellules mesurent 820 blocs pour des plaques de biome d'environ 700 blocs (médiane
  de 685 à 780 sur cinq graines, contre environ 1 000 en v4) ; chaque bande de latitude n'a que deux seuils
  d'humidité (sec, humide), sauf le grand sud qui en a un moyen ; l'humidité varie deux fois plus lentement
  (`first_octave: -12`).
- **Cases de relief** : plus aucun décalage. Côtes, rivières, pics et montagnes s'arrêtent à leurs bornes et les
  familles de terres couvrent le reste. Les fjords sont limités aux côtes froides (hors glacial).
- **Mesuré** (graine 42, hors océans, v4 puis v5) : savane 0,02 % puis 4,7 % ; plaine 0,11 % puis 2,1 % ; jungle
  13,3 % puis 4,4 %. Les trois déserts ensemble passent de 4,3 % à 2,5 %. Les champs de lavande apparaissent.
- **Tests** : `tests/generation_v5.rs` (répartition sur les graines 7, 42 et 99, frontières cohérentes, accord
  entre terrain proche et lointain). Les empreintes de terrain des v1, v3 et v4 sont inchangées.
- **Coût** : pas de surcoût mesuré à la génération (programme temporaire, 6 zones à froid : 2,5 ms par chunk en
  v5 contre 3,3 ms en v4, les biomes tirés n'étant pas les mêmes ; terrain lointain égal).

### L1 : les formes de relief et les falaises par biome (fait)

- **Trois formes** (`landforms_v5.ron`, `generator/landforms.rs`) :
  - Plateaux rouges : un fond plat, deux paliers à falaises (20 et 18 blocs) et des buttes isolées.
  - Gorges de grès (nouveau biome) : un plateau vers y = 104, entaillé par les rivières (deux parois et une
    corniche) et par des gorges sèches.
  - Mer de dunes (nouveau biome) : des dunes parallèles tous les 76 blocs, jusqu'à 24 blocs de haut.
- **Fondu** : chaque forme s'efface vers les bords de ses cases climatiques et vers les régions voisines qui tirent
  un autre biome. Aux frontières, aucun mur sur l'échantillon mesuré, hors les parois d'une gorge sur sa rivière et
  de rares versants de montagne.
- **Comment c'est branché** : le graphe de densité sait lire un « champ » calculé en Rust (`Field`). `terrain_v5.ron`
  ajoute la hauteur de la forme et un « calme » qui efface les dentelures et le bruit 3D sur les plateaux.
- **Falaises par biome** (`surface_v5.ron`) : bandes de couleur sur les plateaux rouges et les gorges, grès dans les
  déserts et la savane, calcite dans la garrigue et le maquis, roche profonde dans les landes, les hautes terres et
  les plaines volcaniques, pierre ailleurs. Le terrain lointain montre les mêmes couleurs.
- **Place dans le monde** : les plateaux rouges passent avant les pics dans la table (ils les remplacent dans le grand
  sud sec). Graine 42, hors océans : plateaux rouges 2,3 %, gorges 1,6 %, mer de dunes 0,65 %. Les trois anciens
  déserts reculent encore (4,3 % en v4, 2,5 % après L0, 1,75 % maintenant) ; avec les dunes, le sable fait 2,4 %.
- **Pas fait** : aucune nouvelle roche (la craie et les autres roches du §3.4) ; les trois formes emploient les blocs
  existants. Plateaux et lacs du §3.3 restent à venir.
- **Tests** : `tests/generation_v5.rs` vérifie en plus la forme des trois reliefs et l'absence de mur à leurs
  frontières. La suite du moteur passe. Les empreintes de terrain des v1, v3 et v4 sont inchangées.
- **Coût** (programme temporaire, à froid) : terrain proche pas plus lent (2,8 ms par chunk en v5 contre 3,3 en v4 sur
  des zones ordinaires, 1,8 ms dans les deux cas sur les nouveaux reliefs). Terrain lointain : 24 à 26 µs par colonne contre
  22, soit 12 à 19 % de plus.

### L2 : les formations et le reste de la vague 1 (fait)

- **Formations** (`formations_v5.ron`, `generator/formations.rs`) : des repères posés comme des arbres, au plus un par
  cellule d'une grille, là où le biome convient et le sol est assez plat. Quatre formes : flèche (aiguilles de pierre,
  flèches de glace), rocher, tronc couché (creux pour les plus gros, avec sa motte de racines) et tronc mort debout.
  Une formation s'étend à 24 blocs au plus de son centre et ne dépend pas de l'ordre de génération des chunks. Les
  arbres et les plantes lui laissent la place. Vue de loin, c'est un volume simple de la même couleur.
- **Cinq biomes** :
  - Forêt aux aiguilles : des colonnes de pierre moussue jusqu'à 27 blocs entre les arbres.
  - Forêt des géants couchés : des troncs de 14 à 30 blocs à terre et des rochers moussus, forêt plus claire que
    ses voisines pour qu'ils se voient.
  - Champs de glace : des bouquets de flèches et des blocs de glace, des plaques de glace au sol.
  - Hauts plateaux : une table herbeuse à y = 98 environ, bordée de falaises, avec de rares rochers (c'est le
    « plateau à falaises » du §3.3).
  - Tourbières : un sol plat à y = 65, des mares de un ou deux blocs avec nénuphars (`generator/v3/bogs.rs`), de la
    mousse et des troncs morts. L'eau ne se place que là où elle est bordée de tous côtés.
- **Pas fait** : aucune nouvelle roche ni nouvelle texture ; les lacs du §3.3 ; les arches.
- **Tests** : `tests/generation_v5.rs` vérifie que les formations sont là et ne dépendent pas de l'ordre de
  génération, et que les mares retiennent leur eau ; des tests couvrent le fichier de formations et la taille des
  formes. La suite du moteur passe. Les empreintes de terrain des v1, v3 et v4 sont inchangées.
- **Place dans le monde** (graine 42, zone de la carte, hors océans) : champs de glace 4,6 %, hauts plateaux 1,9 %,
  tourbières 1,4 %, forêt aux aiguilles 1,2 %, géants couchés 0,85 %. En contrepartie, des biomes froids reculent par
  rapport à L1 : landes 1,2 % puis 0,14 %, érablière 2,2 % puis 1,0 %, bouleaux 1,7 % puis 0,71 %. Sur la zone plus
  large des tests (graines 7, 42 et 99), tous les biomes ordinaires restent au-dessus de 0,3 %.
- **Coût** (programme temporaire, à froid, 6 zones par ligne) : terrain proche à 3,1 ms par chunk en v5 contre 3,3 en
  v4 sur des zones ordinaires et 1,9 contre 1,8 sur les reliefs de L1, donc dans le budget. Sur les zones de L2, les
  formations ne coûtent rien de près (2,8 ms avec, 3,0 sans, car les arbres leur laissent la place). Terrain lointain
  plus cher : 24 à 26 µs par colonne contre 21 (15 à 19 % de plus, comme depuis L1) et des tuiles 16 à 21 % plus
  longues à construire (73 à 94 ms contre 60 à 82), dont 4 à 9 % viennent des formations.

### L3a : le mélézin doré et la pinède des sables (fait)

L3 se fait en quatre sous-lots : 3a (mélèze, pin), 3b (saulaie, bambouseraie), 3c (palmeraie avec oasis, savane aux
baobabs), 3d (falaises d'albâtre, calanques, avec les nouvelles roches).

- **Deux essences** (`worldgen/trees/species.rs`) : le mélèze, conique à étages détachés et aiguilles dorées ; le pin
  parasol, long tronc qui penche sous une couronne plate. Chacune a sa bûche, ses feuilles, ses planches et sa pousse,
  les recettes (établi et scie des Mécaniques), et des textures dans les trois packs.
- **Mélézin doré** : sur les montagnes et les collines froides, avec quelques sapins et des rochers gris.
- **Pinède des sables** : au tempéré sec, sol de sable et d'herbe en taches, bruyère et herbe sèche.
- **Découpe** : les tests du registre des blocs sont passés dans `registry/tests.rs`.
- **Place dans le monde** (graine 42, zone de la carte) : pinède 1,4 %, mélézin 0,40 % en plaques d'environ 150 blocs
  comme les autres biomes de montagne, qui reculent un peu (escarpements 0,43 %, montagnes boisées 0,33 %). Au moins
  0,5 % pour le mélézin et 0,7 % pour la pinède sur la zone des tests (graines 7, 42 et 99).
- **Tests** : moteur au vert, terrain des v1, v3 et v4 inchangé. Le test des textures du pack 64, signalé en échec,
  passe en mode `--release` : l'écart vient du mode de compilation.
- **Coût** : à mesurer à la fin de L3.

### L3b : la saulaie et la bambouseraie (fait)

- **Saule pleureur** : tronc court qui fait un coude, dôme large et bas, rideaux de rameaux presque jusqu'au sol. Les
  rameaux sont un bloc à part qui, comme les lianes, ne meurt pas loin du bois. Essence complète (bûche, feuilles,
  planches, pousse).
- **Bambou** : une canne fine qui tient sur le sol ou sur une autre canne (nouveau support `Stalk`) : casser le pied
  fait tomber toute la canne. La génération pousse des touffes de trois à six cannes ; la pousse de bambou en donne une
  seule. Deux cannes font deux bâtons. Pas de planches de bambou pour l'instant.
- **Roseau** : une plante de deux blocs qui ne pousse qu'au ras de l'eau (au plus trois blocs au-dessus de la mer).
- **Saulaie** : une bande tempérée et plutôt humide juste au-dessus des rivières (case propre dans `biomes_v5.ron`, avant
  les marais). Environ un quart de ses colonnes sont sous l'eau, près de la moitié au ras de l'eau.
- **Bambouseraie** : variante des familles chaudes et humides, cannes serrées sur herbe et podzol.
- **Place dans le monde** (graine 42, zone de la carte) : saulaie 2,3 %, bambouseraie 1,4 %. Au moins 1,8 % et 0,9 % sur
  la zone des tests. Les champs de lavande sont près du plancher (0,31 % au pire).
- **Tests** : moteur au vert (nouveaux tests pour les roseaux et la canne qui tombe), terrain des v1, v3 et v4 inchangé.

### L3c : la palmeraie et la savane aux baobabs (fait)

- **Palmier** : un tronc qui se courbe en un à trois coudes, une couronne étoilée de grandes palmes retombantes.
- **Baobab** : un tronc énorme et renflé (trois à cinq blocs de large) qui descend jusqu'au sol dans les pentes,
  quelques grosses branches et des bouquets plats. Les deux essences sont complètes (bûche, feuilles, planches, pousse,
  recettes, scie des Mécaniques, textures des trois packs).
- **Herbe dorée** : une plante de deux blocs, qui donne parfois des graines.
- **Oasis** (nouvelle forme dans `formations_v5.ron`) : une nappe d'eau profonde de un à trois blocs, une couronne
  d'herbe avec roseaux, et trois à six palmiers. Fréquente dans la palmeraie, rare dans les autres déserts. Deux oasis
  voisines ne se chevauchent jamais (marge dans leur case de tirage), sinon le déblai de l'une vidait les palmes de
  l'autre. Elles ne sont pas dessinées dans le lointain, seuls les palmiers de la palmeraie le sont.
- **Palmeraie** : variante des déserts chauds, sable, taches d'herbe, palmiers clairsemés.
- **Savane aux baobabs** : variante des pays chauds et secs, herbe jaunie, baobabs et quelques acacias.
- **Place dans le monde** : les poids des familles chaudes ont été réajustés pour garder le désert et les plaines
  volcaniques au-dessus de 0,3 % et les falaises des gorges. Au moins 0,4 % pour la palmeraie et 1,5 % pour la savane
  aux baobabs sur la zone des tests (graines 7, 42 et 99) ; 0,21 % et 1,3 % sur la zone de la carte, graine 42.
- **Tests** : moteur au vert (nouveau test : l'eau des oasis ne fuit pas), terrain des v1, v3 et v4 inchangé.

### L3d : les falaises d'albâtre et les calanques (fait)

- **Deux roches** : la craie et le calcaire blond, avec leurs briques (2 × 2 donne 4). Comme tout cube plein, elles
  passent à l'établi de taille. Textures dans les trois packs. Le grès rose, l'ardoise bleue et le basalte du §3.4
  viendront avec les paysages de la vague 3 qui les montrent.
- **Nouvelle forme de relief** (`Coast` dans `landforms_v5.ron`) : un plateau vers y = 84 qui tombe d'un coup dans la
  mer, au trait de côte festonné ; pour les calanques, des bras de mer étroits l'entaillent.
- **Falaises d'albâtre** : côtes tempérées, parois de craie blanche, pelouse presque nue.
- **Calanques** : côtes chaudes, calcaire blond qui affleure, **pins tordus** (nouvelle forme, même bois que le pin
  parasol, ils s'accrochent aussi au rocher), maquis, eau turquoise.
- **Place dans le monde** : deux cases en tête de `biomes_v5.ron`, avant les mers et les plages dont elles prennent la
  bande du rivage, une partie des côtes seulement (selon la variété). Au moins 1,7 % et 2,5 % sur la zone des tests ;
  1,9 % et 3,4 % sur la carte (graine 42, bande d'eau comprise), où les plages passent de 5,8 % (v4) à 2,7 %. Le poids
  des champs de lavande passe de 2 à 3 pour qu'ils restent au-dessus de 0,3 %.
- **Tests** : moteur au vert (nouveau test : des falaises tombent dans la mer sur les trois graines), terrain des v1,
  v3 et v4 inchangé.

### Fin de L3 : bilan

- **Huit paysages** ajoutés (la vague 2 en entier), six essences ou plantes de bois nouvelles, deux roches.
- **Tests** : tout le projet en mode `--release`, 1 437 réussis, 19 ignorés, 1 échec déjà là avant ce lot
  (`new_worlds_are_v3_...`, qui attend la v3 comme version par défaut). Terrain des v1, v3 et v4 inchangé.
- **Coût** (programme temporaire, à froid, graine 42, trois passages concordants) :

| Zones | Chunk, v4 → v5 | Colonne lointaine | Tuile lointaine |
|---|---|---|---|
| ordinaires | 3,3 → 2,7 ms | 21 → 24 µs | 82 → 98 ms (+19 %) |
| reliefs (L1) | 1,8 → 2,0 ms (+9 %) | 22 → 26 µs | 61 → 76 ms (+25 %) |
| formations (L2) | 5,8 → 2,9 ms | 21 → 25 µs | 81 → 97 ms (+19 %) |
| paysages de L3 | 2,2 → 2,1 ms | 21 → 25 µs | 76 → 91 ms (+20 %) |

  Le terrain proche tient le budget de +10 %. Le **terrain lointain le dépasse** (17 à 25 % de plus), surtout depuis
  les reliefs de L1 ; à traiter avant de rendre la v5 par défaut.
- **À régler** : sur la carte de la graine 42, le désert classique tombe de 2,3 % (v4) à 0,3 % parce que ses variantes
  se partagent son climat ; champs de glace à 4,5 % et landes à 0,14 %.

### Début de L4 : les changements de biome et leur placement

Retour sur L3 : le découpage plaît, il faut soigner le passage d'un biome à l'autre et leur place. Vus d'en haut en
jeu, les sols (sable, argile rouge, herbe) se coupaient au cordeau, en escalier de 4 blocs, et la couleur de l'herbe
sautait sur deux blocs.

- **Lisières dentelées** (v5) : chaque colonne lit son biome à un point voisin (deux bruits et un grain, 24 blocs au
  plus, `regions.rs`). Sols, plantes et arbres des deux côtés s'interpénètrent en langues et en taches. Le climat est
  lu sur une grille de 8 blocs interpolée. Le cœur des tourbières reste entier, pour que les mares tiennent.
- **Couleurs en dégradé** (affichage, toutes les générations, mondes v4 compris) : l'herbe, le feuillage et l'eau
  prennent la moyenne des biomes à 12 blocs autour, chunks voisins compris (`mesh/tints.rs`). Avant, 1 bloc, sans les
  voisins.
- **Lisières parasites** : entre une rivière et une saulaie ou une côte à falaises, une bande de quelques blocs
  prenait le biome de la famille (des centaines de petits bouts de forêt). Les trois cases descendent maintenant
  jusqu'à la rivière (pv -0,9). Sur 12 × 12 km (graine 42) : de 555 à 172 morceaux de forêt, grain des lisières
  compris.
- **Côtes** : les falaises d'albâtre et les calanques s'arrêtent plus près de la mer (continentalité -0,06 au lieu de
  -0,02) : calanques à plus de 200 blocs de la mer, de 15 à 10 %.
- **Coût** : chunk proche inchangé (2,7 ms en zone ordinaire). Terrain des v1, v3 et v4 identique.
- **Désert classique** : le seuil d'humidité entre pays chauds secs et moyens passe de -0,17 à -0,08 et ses poids
  montent : de 0,3 à 1 % de la carte (graine 42), 1,5 % en moyenne sur la zone des tests (la palmeraie monte aussi).
- **Terrain au loin accéléré**, sans changer un bloc : la hauteur approchée s'arrête au premier niveau plein au lieu
  de calculer toute la verticale, les caches du graphe de densité et des nappes sont plus rapides. Tuile lointaine
  ordinaire, v5 : de 114 à 73 ms (82 ms en v4 avant ce travail) ; chunk proche : de 2,7 à 2,4 ms.

### L4a : les orgues de basalte et les pinacles calcaires (fait)

- **Basalte** : une roche et ses briques (2 × 2 donne 4), textures dans les trois packs.
- **Orgues de basalte** : côtes froides. La côte descend en pente, puis le sol est découpé en colonnes à six pans de
  2,6 blocs de rayon, à sommet plat, chacune à sa hauteur, jusque dans la mer (`generator/v3/basalt.rs`,
  `columns` dans `landforms_v5.ron`). Taches d'herbe et de mousse sur les sommets. Au loin, la côte reste lisse.
- **Pinacles calcaires** : sous les tropiques, une forêt de lames de calcite à crête en dents, par grappes de deux ou
  trois (forme `Blade` dans `formations_v5.ron`), mousse sur les replats, sol de jungle basse et quelques grands
  arbres.
- **Place dans le monde** : le basalte prend une bande du rivage des côtes froides (11 % à plus de 200 blocs de la
  mer, comme les calanques) ; les pinacles sont une variante des pays chauds et humides. Graine 42 : 2 % et 2,7 % de
  la carte ; au moins 1,2 % et 0,8 % sur la zone des tests.
- **Coût** : environ +4 % par chunk et +3 % par tuile lointaine sur les zones de ces deux paysages ; ailleurs
  inchangé. Terrain des v1, v3 et v4 identique.

### L4b : le désert de sel, la forêt pétrifiée et le chaos de granit (fait)

- **Trois matières** : le sel, le granit et ses briques (2 × 2 donne 4), le bois pétrifié (une bûche de pierre, qui se
  pose debout ou couchée). Textures dans les trois packs.
- **Désert de sel** : une croûte blanche parfaitement plate, aux rares flaques d'un bloc. C'est le sol plat des
  tourbières avec d'autres mares (`pools` dans `landforms_v5.ron`).
- **Forêt pétrifiée** : désert de sable et d'argile pâle, souches de pierre épaisses à la cassure déchiquetée et troncs
  couchés brisés en tronçons (`girth` des troncs morts, `mossy` et `segments` des troncs couchés).
- **Chaos de granit** : prairie tempérée aux boules de granit empilées (`stack` des rochers) et blocs épars, pins
  tordus et bouleaux, granit sous la terre et sur les versants.
- **Place dans le monde** : le sel et le bois pétrifié sont des variantes des deux familles sèches du grand sud, dont
  le seuil d'humidité passe de -0,08 à 0,03 pour qu'il y ait la place (un peu moins de savane). Le granit est une
  variante des plaines et des collines tempérées sèches. Plusieurs poids voisins ont été réajustés. Au moins 0,5 % de
  la zone des tests (graines 7, 42 et 99) pour chacun des trois ; graine 42, carte : sel 0,5 %, forêt pétrifiée 0,9 %,
  granit 0,6 %, désert classique 1,7 %. Les plaines volcaniques tombent à 0,1 % de cette carte.
- **Coût** : environ +4 % par chunk sur les zones de ces paysages. Le choix des sites de formation lit maintenant le
  biome avant la hauteur : les tuiles lointaines restent au niveau d'avant L4b. Terrain des v1, v3 et v4 identique.
- **Tests** : moteur au vert (nouveau test : les flaques de sel ne fuient pas).


### L4c : la mangrove et le bois de jacarandas (fait)

- **Deux essences** : le jacaranda (bûches, planches, feuilles violettes, pousse) et le palétuvier (mêmes quatre
  blocs), avec leurs recettes et textures dans les trois packs. Trois blocs de plus : les pétales de jacaranda, les
  racines de palétuvier (ajourées) et la vase.
- **Bois de jacarandas** : prairie chaude et claire, troncs courts qui s'ouvrent sous de larges couronnes violettes,
  pétales tombés au sol. Variante des deux familles chaudes et sèches (`doux_sec`, `chaud_sec`).
- **Mangrove** : côte basse des tropiques humides. Un relief propre (`Marsh` dans `landforms_v5.ron`) met le sol au
  ras de la mer, avec bosses, mares et chenaux. Le palétuvier est le seul arbre qui pousse les pieds dans l'eau
  (jusqu'à trois blocs) : tronc perché, racines en arceaux jusqu'au fond (`Part::Root`), couronne basse et lianes.
  Eau trouble verte, sol de vase, herbe et mousse en taches.
- **Place dans le monde** : la mangrove est une case de côte, placée avant les mers et les plages, après les autres
  côtes (température au-dessus de 0,42, côté humide, érosion au-dessus de -0,1). Graine 42, carte : mangrove 2,0 %,
  jacarandas 0,9 %.
- **Coût** : +9 % par chunk sur les zones de ces deux paysages (une côte vide devient une forêt dense), +1 % pour les
  tuiles lointaines ; les autres zones ne bougent pas.
- **Tests** : nouveau test des palétuviers dans l'eau ; les deux essences poussent dans leur biome. Terrain des v1,
  v3 et v4 identique.

### L4d : la taïga à lichen (fait)

- **Deux blocs** : le tapis de lichen (sol pâle) et la touffe de lichen, avec leurs textures dans les trois packs.
- **Un nouvel arbre** : l'épicéa noir, maigre, aux rameaux clairsemés et à la touffe serrée près de la cime (même
  bois que l'épicéa).
- **Le paysage** : conifères en bosquets lâches sur le lichen, taches de mousse et de terre, bruyère, rochers moussus
  et rares chicots.
- **Place dans le monde** : variante de la famille froide et sèche, sans neige. Graine 42, carte : 1,7 %.
- **Coût** : +1 % par chunk sur les zones de ce paysage.
- **Tests** : moteur au vert. Terrain des v1, v3 et v4 identique.

### L4e : le grès rose et l'ardoise bleue (fait)

- **Deux roches** : le grès rose (et ses briques) et l'ardoise bleue (et ses tuiles). 2 × 2 donne 4, et comme tout cube
  plein elles passent à l'établi de taille. Textures dans les trois packs.
- **Arches roses** : un désert de sable clair taché de rose, aux parois rayées. Nouvelle forme de formation `Arch`
  (une demi-ellipse de pierre, plus épaisse aux pieds, visible au loin avec le vide dessous) et des colonnes isolées.
  Dans les deux familles des déserts.
- **Crêtes d'ardoise** : une lande fraîche hérissée de lames d'ardoise toutes penchées du même côté. La forme `Blade`
  gagne `lean` (la pente) et `heading` (l'orientation) ; les pinacles, qui ne les donnent pas, ne bougent pas. Dans le
  froid humide et les collines froides.
- **Placement** : les poids des plaines volcaniques (5 → 7) et du sel (3 → 4) montent pour que tous les biomes restent
  au-dessus de 0,3 % sur les trois graines. Graine 42, sur la carte : arches 0,3 %, crêtes 0,9 %.
- **Coût** : sur six zones des deux paysages, le chunk passe de 2,93 à 1,73 ms (le relief remplacé coûtait plus cher),
  la tuile lointaine de 62,2 à 63,1 ms.
- **Tests** : terrain des v1, v3 et v4 inchangé. Le test des flaques de sel cherche désormais une plaque plus large.

### L5 : la brume et le ciel par biome (fait)

- **Ce qui change** : en v5, chaque biome listé dans `assets/core/worldgen/atmosphere_v5.ron` teinte l'horizon (donc le
  brouillard et les reflets de l'eau), le haut du ciel, et peut raccourcir la vue (0,55 dans les tourbières, 0,62 dans
  les marais et la mangrove, 0,68 sur les plaines volcaniques). Les autres gardent le ciel habituel.
- **Frontières** : l'air est la moyenne des biomes à moins de 128 blocs, les plus proches comptant le plus ; il change
  sans à-coup en marchant, et s'installe en une seconde environ.
- **L'heure et la météo** : la teinte suit la clarté du moment (la nuit reste sombre) et s'efface en partie au lever et
  au coucher du soleil ; la pluie grise le tout comme avant.
- **Limites** : rien dans les dimensions à ciel fixe ni dans les mondes v1, v3 et v4. Le reflet du haut du ciel sur
  l'eau n'est pas teinté. La liste est lue à la compilation, comme les autres fichiers de la v5.
- **Coût** : le biome de chaque point d'une grille de 32 blocs n'est lu qu'une fois.
