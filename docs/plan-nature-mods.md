# Plan : une nature plus fournie (arbres, herbes, sols)

Deux choses dans ce document : le **correctif des feuilles qui disparaissent** (fait), puis des **propositions**
inspirées de ce que font les mods de nature, à choisir avec benji avant tout gros travail.

## 1. Le bug : des feuilles qui disparaissent (corrigé)

### La cause

Les feuilles se décomposent quand aucune bûche n'est à moins de `LEAF_REACH` (4) pas, **en ne traversant que des
feuilles** (`plants::Leaves`, un parcours en largeur). Les couronnes des v3 sont larges et denses (chêne noir,
érable, cerisier, bosquets où l'arbre monte de 3 blocs de plus) alors que le tronc est mince : les feuilles du bord
étaient à 5 pas ou plus du bois, et se faisaient manger au fil des ticks aléatoires. Même un chêne v1 en bosquet
était touché (le test écrit pour le correctif échoue sans lui : « feuille à 5 pas du bois »).

### Le correctif

Nouveau fichier [`tree_support.rs`](../crates/engine_voxel/src/worldgen/tree_support.rs). `trees::grow_in_grove`
(le point d'entrée de **tous** les arbres : génération du monde, pousses, terrain lointain) ne laisse plus les
formes écrire directement : elle range d'abord leurs blocs dans un `Vec`, puis `support_leaves` :

1. calcule pour chaque feuille la distance (en pas à travers des feuilles) à la bûche la plus proche ;
2. prend la pire feuille trop loin (plus de **3** pas : le jeu en tolère 4, on garde une marge d'un pas, donc
   un peu plus de bois visible) ;
3. cherche le plus court chemin de cette feuille jusqu'au bois, et y pose une **branche** : les cases proches de
   la feuille restent des feuilles, les cases collées au tronc deviennent des bûches ;
4. recommence jusqu'à ce qu'il n'y ait plus de feuille orpheline.

Un arbre déjà bien soutenu ne change pas du tout (le chemin n'est jamais cherché), donc les formes bien faites gardent
leur silhouette ; seules les couronnes trop touffues gagnent des branches, là où il en manquait.

### Pour apprendre (Rust)

- **`HashMap` et déterminisme.** Un arbre est regénéré par *chaque* chunk qu'il touche : il doit sortir identique à
  chaque fois. Or l'ordre d'itération d'un `HashMap` change d'une exécution à l'autre (Rust le mélange exprès). On ne
  choisit donc jamais « la première feuille que le `HashMap` nous donne » : on prend le `max()` d'un tuple
  `(distance, x, y, z)`, un ordre total qui ne dépend pas de l'ordre de stockage. Le test
  `support_wood_is_deterministic` le vérifie.
- **`impl FnMut`.** `put` est une fermeture (`&mut impl FnMut(IVec3, BlockId, Part)`). On la garde telle quelle pour
  les formes (`shape_tree`) et on fait passer le `Vec` entre elles et l'appelant : la fonction qui change, pas ceux qui
  l'appellent.
- **`Option` et `?`/`let Some(..) else`.** `path_to_log` renvoie `Option<Vec<IVec3>>` : `None` s'il n'y a pas de bois
  atteignable ; la boucle s'arrête alors proprement au lieu de paniquer.

### Les tests

- `no_generated_leaf_is_left_to_decay` (dans `trees.rs`) : 25 essences × petite et grande version × 120 graines ×
  gains de bosquet 0 à 3 ; chaque feuille doit être à au plus `LEAF_REACH` pas d'une bûche (même règle que le jeu,
  recodée dans le test) et l'arbre reste dans `MAX_RADIUS`.
- `support_wood_is_deterministic` : deux générations de la même graine sont identiques.
- Test existant de l'herbe (`grass_spreads_on_lit_dirt`) : il dépendait du hasard des ticks (le monde de test change
  un peu avec les arbres) ; je lui ai laissé plus de ticks (1500 au lieu de 400) et du ciel dégagé au-dessus de sa dalle.

Reste à regarder en jeu (je n'ai pas lancé de capture) : les branches sont des bûches pleines, elles peuvent paraître
trop « droites » dans une couronne. Si c'est le cas, voir NM1 plus bas.

## 2. Ce que font les mods (et ce que je n'ai pas pu vérifier)

Sources lues : pages de Dynamic Trees, notes de Regions Unexplored, notes de Minecraft 1.21.5. Je n'ai **rien trouvé
d'utilisable** sur Wilder Wild et Nature's Spirit, ni sur Better/Complementary (shaders) : leurs idées ci-dessous
viennent de ce que je sais d'eux, pas d'une page lue, à prendre avec prudence.

- **Dynamic Trees** ([page](https://www.curseforge.com/minecraft/mc-mods/dynamictrees)) : un arbre est une structure
  de blocs faite de sol, de **branches de plusieurs épaisseurs** et de feuilles ; les branches fines partent plus à
  l'horizontale, les troncs sont épais. D'après un guide
  ([Sportskeeda](https://www.sportskeeda.com/minecraft/minecraft-dynamic-trees-mod-guide-features-download)) les arbres ont
  des racines selon le sol.
  Leçon : le « bois » n'est pas qu'un tronc, c'est une hiérarchie (tronc épais, branches moyennes, brindilles).
- **Minecraft 1.21.5** ([notes](https://feedback.minecraft.net/hc/en-us/articles/35298208390797-Minecraft-Java-Edition-1-21-5-Spring-to-Life)) :
  **litière de feuilles** (4 orientations, dans les forêts), **buisson** teinté par le biome, **fleurs sauvages**
  (1 à 4 par case), **herbe sèche** courte et haute (déserts), **arbres tombés**. Tous des blocs « de détail » plats ou
  bas, posés au sol : peu coûteux, très visibles.
- **Regions Unexplored** ([notes 0.6](https://modrinth.com/mod/regions-unexplored/version/0.6-fabric-21.1)) :
  « tas de feuilles » devenus litière, meilleure litière dans la forêt d'automne ; marais (laîche, lentilles d'eau,
  grands champignons).
- **Terralith / Biomes O' Plenty** : surtout de la variété de biomes (déjà notre sujet dans `plan-biomes*.md`).

## 3. Ce qui existe déjà chez nous (pour ne pas refaire)

Blocs : `grass`, `tall_grass` (simple et double), `fern`, `dead_bush`, 6 fleurs, `pink_petals` (tapis plat, forme
`Flat`), `podzol`, `coarse_dirt`, `gravel`, `clay`, `mossy_cobblestone`, `glow_moss` (grottes), `vine`, buissons à baies,
`mushroom_*`, `volcanic_rock`. **Il n'y a pas** de mousse (bloc ni tapis), de litière, de cailloux, de souche, de bûche
couchée : aucun bloc n'a d'orientation aujourd'hui, ce qui compte pour les troncs horizontaux (voir NM2).

## 4. Propositions (à choisir)

Règles communes : tout nouveau bloc va à la **fin** de `blocks.ron` (les numéros existants ne bougent pas), a ses
textures 16/32/64 via `assetgen`, et la génération ne change qu'en **v3/v4** (la v1 est figée par ses empreintes).

| # | Proposition | Idée originale | Coût / risque | Gain visible |
|---|---|---|---|---|
| **NM1** | **Arbres à branches** | Une 2ᵉ passe `branches` après `support_leaves` : sur les grands chênes, chênes noirs, séquoias, des branches **en escalier** (1 bûche de côté, 1 en haut, 1 de côté…) qui partent du tronc à 2 ou 3 hauteurs et portent chacune une grappe de feuilles. Les couronnes ne sont plus une boule posée sur un bâton mais des étages. Réglable par essence (nombre, longueur, pente) | faible : pur code de forme, aucun bloc neuf | fort |
| **NM2** | **Racines, contreforts, souches** | Un tronc 2 × 2 s'évase en bas (contreforts de 1 à 2 blocs qui descendent dans le sol, pente douce) ; des racines apparentes sur les chênes marais et cyprès ; **souche** (bûche + mousse dessus) après un arbre mort. **Arbre tombé** : tronc couché de 4 à 7 bûches, ce qui demande une **orientation** : 2 blocs de bûche en plus par essence (`_x`, `_z`) ou un vrai état de bloc | moyen si orientation (c'est le seul vrai coût du lot) ; sinon faible | moyen à fort |
| **NM3** | **Litière** | Un tapis plat `leaf_litter` (comme `pink_petals`), **une couleur par essence** (chêne brun, bouleau jaune, érable rouge/orange, épicéa : aiguilles), posé sous la couronne dans un rayon qui suit celle-ci, plus dense près du tronc ; en forêt, autour de 15 % des cases libres sous les arbres. Texture à 4 variantes tirées de la position | faible : forme `Flat` existante ; coût de maillage à mesurer | **très fort** (le sol d'une forêt change tout de suite) |
| **NM4** | **Sols en patchs** | Un bruit 2D de basse fréquence (taches de 4 à 12 blocs) remplace le sol par `podzol`, `coarse_dirt`, `gravel`, mousse ou terre nue selon le biome (`surface_patches` dans `biomes.ron`). Plus de terre nue près des troncs, plus de gravier près de l'eau et sur les pentes, plus de mousse en forêt sombre/humide. Reste du sol plat : aucun bloc neuf sauf la mousse | faible : un tirage de plus dans `place_plants`/surface | fort |
| **NM5** | **Mousse** | Bloc `moss_block` + tapis `moss_carpet` (Flat). Sur le nord des troncs de forêt humide, sur les rochers (`Boulder` en `mossy_cobblestone` existe déjà), aux abords de l'eau et dans les grottes humides ; **elle s'étend** lentement sur la pierre humide par tick aléatoire, comme `Grass` dans `plants.rs` (même mécanisme, rien d'inédit) | faible à moyen (2 blocs, un comportement) | moyen |
| **NM6** | **Herbes variées** | **Herbe courte** (une demi-hauteur, forme `Cross` basse) autour de l'herbe haute ; **herbe sèche** en savane et steppe ; **touffes** en taches (bruit) : un coin de prairie très haut, un autre ras, un autre fleuri ; fougères en bandes sous les conifères ; chaque taille avec sa teinte (variation légère par position). Demande une hauteur réglable pour `Cross` | moyen : forme de bloc plus souple dans le maillage (`mesh/vegetation.rs`) | fort en prairie |
| **NM7** | **Sous-bois et buissons** | Un **buisson** de feuilles (1 bloc, teinté du biome) en lisière et sous les arbres ; **cailloux** (petit bloc plat de pierre, 1 à 3 par case) sur les pentes et les rives ; **brindilles** (plat, bois) sous les arbres ; ronds de champignons sous les chênes et les bouleaux ; fougères denses en taïga | moyen : 3 à 4 blocs plats neufs, tout en `Flat` | moyen à fort |
| **NM8** | **Rendu du feuillage** (shader) | Sans nouveau bloc : **variation par bloc** de la teinte et de la rotation de texture des feuilles et de l'herbe (hachage de la position), pour casser la répétition des textures ; un léger **assombrissement du cœur** de la couronne (les feuilles entourées de feuilles sont plus sombres) donne de la profondeur sans un triangle de plus. Plus tard : feuilles à deux plans croisés (plus fournies, mais coûte des triangles : à mesurer au bench, le maillage est déjà à + 24 à 31 % depuis N3) | très faible pour la variation ; mesure obligatoire pour les plans | fort pour presque rien |
| **NM9** | **Rives et marais** | Roseaux, quenouilles et lentilles d'eau dans les fonds ; **boue** et argile en bord d'eau ; nénuphars à fleur ; racines de mangrove sur pilotis (variante des racines NM2) | moyen : biome(s) concerné(s) + blocs plats | moyen, ciblé |

### Ordre que je recommande

1. **NM3 + NM4** d'abord (litière et sols en patchs) : le plus grand changement d'apparence pour le moins de code,
   et NM3 réutilise le tapis plat de N4.
2. **NM8** (variation du rendu) en parallèle : quelques lignes de shader.
3. **NM1** (branches), puis **NM2** (racines et souches ; l'orientation des bûches si on veut les arbres tombés).
4. **NM5, NM6, NM7** ensuite, par appétit.
5. **NM9** seulement si vous voulez des marais plus riches.

### Mesures prévues, comme pour N3

Chaque lot : captures avant/après aux mêmes vues, `cargo bench -p engine_voxel --bench generation` pour la
génération et le maillage (les blocs plats ajoutent des triangles : on plafonne la densité d'après le bench), tests
de déterminisme (même graine → mêmes sols et litières), et les 3 packs de textures.

### Contenu original

Rien n'est copié : pas de textures, noms ni valeurs d'un mod. On reprend des **idées** générales (une litière par
essence, un sol en patchs, des branches en étages) avec nos formes, nos biomes et notre palette.

## 5. Questions pour benji

- Lesquels de NM1 à NM9 ? (je recommande NM3, NM4, NM8, puis NM1 et NM2.)
- NM2 : on ajoute l'**orientation des bûches** (arbres tombés, troncs couchés) ou on se limite aux contreforts et aux
  souches ?
- Les branches du correctif actuel sont droites : on regarde en jeu avant de faire NM1, ou on enchaîne ?

## 6. Réalisé (réponses de benji : « fais comme bon te semble, tout faire, tout d'un coup »)

Tout est **en génération v3 et suivantes** (les mondes v1 ne changent jamais). Nouveaux blocs ajoutés à la fin de
`blocks.ron`, textures dans les trois packs (`assetgen`).

- **NM3, litière** : `leaf_litter` (chêne et feuillus), `leaf_litter_birch`, `leaf_litter_maple`, `needle_litter`
  (conifères), des tapis plats (`Flat`). `generator/ground.rs` en pose sous chaque couronne, dense près du tronc et
  qui s'éclaircit vers le bord (rayon selon l'essence), avec des **brindilles** (`twigs`, qui lâchent des bâtons).
- **NM4, sols en patchs** : une partie existait déjà (`ground_patches` : podzol, terre grossière, gravier). J'y ai
  ajouté des **taches de mousse** (`moss_block`) dans les forêts sombres, marais, bayous, forêts humides, séquoias,
  vieilles taïgas et jungles, par bruit à deux échelles ; elles se posent avant les plantes (une fougère peut y pousser).
- **NM5, mousse** : `moss_block` (bloc) et `moss_carpet` (tapis), ce dernier sur les troncs couchés et les souches.
  Pas encore d'extension lente par tick aléatoire (voir « Pas fait »).
- **NM6, herbes variées** : `short_grass` (une demi-hauteur) à côté de chaque herbe haute, en taches ; `dry_grass`
  dans la savane, la garrigue, la steppe, le maquis, les plateaux rouges et le désert aride. Ajoutées au chargement
  des biomes (`add_short_grasses`, v3 seulement).
- **NM7, sous-bois** : `pebbles` (cailloux) : rares partout, 4 % en montagne et sur les plages, 7 % sur les pentes ;
  `twigs`. Pas de buisson de feuilles (le buisson `Bush` existe déjà comme arbre).
- **NM8, rendu** : dans le shader des chunks, chaque bloc de feuillage ou d'herbe a sa propre nuance (clarté et un
  peu de teinte, ± 9 %), tirée de sa case au repos, donc stable quand le vent l'agite. Pas de feuilles à deux plans
  (coût en triangles) ni de rotation de texture.
- **NM1, branches** (`tree_branches.rs`) : les grands chênes, chênes noirs, chênes de marais et érables v3 gagnent
  1 à 3 branches en escalier dans la moitié haute du tronc (une grappe de feuilles au bout).
- **NM2, racines, souches, arbres tombés** : des **contreforts** au pied des gros troncs (chêne noir, séquoia, épicéa
  géant, grand chêne, marais) ; **souches** (une bûche, parfois moussue) et **troncs couchés** de 4 à 6 blocs, rares
  (un arbre sur 15 à côté de lui). Pour les troncs couchés, **14 nouveaux blocs** `<essence>_x_log` et `_z_log` (7
  essences) et un champ `lying: X` ou `Z` dans `blocks.ron` : les bouts montrent les cernes, les côtés l'écorce
  tournée d'un quart de tour (`<essence>_log_h`, générée par `assetgen`). Ils lâchent la bûche de l'essence.

### Pas fait

- NM9 (rives et marais : roseaux, boue, quenouilles) : à reprendre avec une passe de biomes.
- L'extension de la mousse sur la pierre humide, les buissons de feuilles, les ronds de champignons.
- Le sens du fil du bois **sur le dessus** d'un tronc couché n'est pas vérifié en jeu (je n'ai pas lancé de capture) ;
  si le fil paraît de travers, c'est un réglage de l'orientation de la texture `_log_h` pour les faces du haut.
- Mesures au bench et captures avant/après : à faire.
