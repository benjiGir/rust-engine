# Packs de textures

Dans le menu principal (Options, onglet Graphismes), ouvrir **Packs de textures…**, choisir un pack puis
sélectionner **Appliquer** avant d'ouvrir ou de créer un monde. Le jeu mémorise
la préférence. **Classique · 16 × 16** restaure le rendu d'origine.

Les trois packs couvrent le même catalogue de blocs, d’objets et de créatures du
jeu et des mods fournis. Leurs finitions sont dessinées par famille de matières.

| Pack | Direction visuelle |
|---|---|
| Terre, ardoise et cuivre · 32 × 32 | Aplats nets, ardoise et acier froid. Les ateliers utilisent des carters sombres, du zinc et des bandes ocre. |
| Sous-bois et forge · 64 × 64 | Sous-bois chauds, pierre stratifiée, bois vieilli et métal piqué. Les ateliers mêlent émail vert, laiton et céramique brune. |
| Terres et matières · 128 × 128 | Pierre poreuse, fibres visibles, pelage, métal brossé et cuivre nu. Les teintes sont plus neutres. |

## Terres et matières · 128 × 128

Ce pack s’appuie sur un atlas original de matières créé pour le jeu. Les sols,
la mousse et la pierre reprennent le grain des scans. Les planches ont des joints
décalés et les machines mêlent bois, cuivre, fer et toile. Les textures des biomes V5,
des créatures, des objets et des mods sont aussi disponibles dans le pack. Leurs
dessins de référence servent à conserver les silhouettes et les repères visuels.

Le rendu filtre les textures en 128 et utilise les mipmaps jusqu’à 1 × 1.
À nombre de couches égal, les textures GPU occupent environ quatre fois la mémoire
du pack 64. Le relief fin est intégré à la texture de couleur. L’eau et la lave
utilisent les shaders du jeu.

```sh
cargo run -p assetgen -- --pack128-only
```

Le générateur réutilise les dessins du pack 64 et l’atlas
`tools/assetgen/art/terres-materials.png`. `VOXEL_TEXTURE_PACK=earth128` permet
de sélectionner le pack au lancement.

## Sous-bois et forge · 64 × 64

**Sous-bois et forge · 64 × 64** couvre 1 142 images de blocs, de créatures et d’objets. Les pépites
métalliques et les éclats de cristal se détachent sur la roche fracturée. Les sols mêlent
humus, aiguilles, brins et grains. Les nuances du bois suivent les fibres, le
métal a des piqûres de surface et le four porte un dépôt de suie. Les ombres
de faible échelle sont calculées par le générateur à partir du relief des
matières. Les fleurs, herbes, jeunes pousses, cultures, champignons et plantes
aquatiques ont des textures dessinées en 64 × 64. Leurs maillages dans le monde
épousent les plis du feuillage et varient en hauteur et en orientation. Les
cactus ont des côtes en relief et les nénuphars une nervure relevée. Les autres accessoires prennent les contours du dessin de base, avec les
finitions de leur matière dans ce pack.

Les packs 32 et 64 dessinent la laine, le pelage, les plumes et les écailles à
leur résolution native. La lavande monte en grappes plus hautes. Le blé, l'orge
et l'avoine ont des tiges séparées, avec des épis ou des panicules propres à
chaque espèce, dans les champs comme à l'état sauvage.

Le générateur `cargo run -p assetgen -- --pack64-only` écrit les PNG et le
manifeste dans `texture_packs/earth-copper-64/`.

## Terre, ardoise et cuivre · 32 × 32

Les PNG RGBA du pack couvrent les textures de blocs,
les icônes d'objets et les matières des animaux et ennemis du jeu et des mods de référence.
Les principales matières sont
redessinées directement en 32 : touffes d'herbe, terre caillouteuse et racines,
roche éclatée, veines de minerai, nœuds et fibres dans le bois, feuillage en
bouquets, ferrures rivetées et fours maçonnés. Les outils, armures, fioles, livres
et gemmes ont de nouveaux profils et détails. Les petits accessoires gardent
leurs repères avec des finitions de matière. Les raccords périodiques des sols
sont conservés, sans contour de tuile systématique. Les dessins de base
en 16 × 16 restent dans `assets/core/` et `mods/`.

Le dossier `earth-copper-32/` contient `pack.ron` et
`assets/<espace de noms>/{textures,items}/*.png`. Seules les images sont remplacées :
aucune donnée de monde, recette, propriété de bloc, collision ou ressource sonore.
Une image absente revient à celle du jeu ou du mod ; le rendu adapte sa résolution.
Si le pack lui-même est absent ou invalide, le jeu démarre avec le pack classique.

Les PNG et le manifeste sont générés et versionnés. Pour les reproduire :

```sh
cargo run -p assetgen -- --pack32-only
```

La commande `--textures-only` régénère les dessins de base et les trois packs. Modifier
`tools/assetgen/src/texture_pack32.rs` et ses modules dans `texture_pack32/`
pour faire évoluer les dessins 32 × 32.
F5 et le rechargement automatique prennent aussi en compte ses images.

Lors d'une distribution du jeu, conserver ce dossier à côté de `assets/` et `mods/`.
Le workflow Windows inclut le pack dans l'archive livrée.

Les [planches de contrôle](../docs/visual/13-pack-comparaison.png) comparent les
textures, leurs raccords et les objets en 3D. Une
[seconde planche](../docs/visual/13-details-comparaison.png) montre les équipements,
plantes et détails du mobilier, par paires 16/32. Les teintes de repli du monde
sont accordées aux textures d’origine. Les ateliers disposent de leurs propres
peintures et matériaux de surface. Aucun motif ou fichier graphique de Minecraft
n'est utilisé.

Les [animaux et ennemis en 16](../docs/visual/15-bestiaire-16.png) et
[en 32](../docs/visual/15-bestiaire-32.png) partagent leurs nouvelles formes et
articulations, avec des matières de peau, pelage, tissu, cuir, gel et armure.
Ces dessins sont dans `tools/assetgen/src/creature_skins.rs` et sont inclus dans
`--textures-only`. Les modèles changent au prochain lancement du jeu ; leurs PNG
se rechargent aussi avec F5.

Les [moutons, poules et poissons](../docs/visual/16-faune-32.png) possèdent aussi
leurs textures natives, ainsi que [leurs butins en 16 et 32](../docs/visual/16-butins.png).
Les [seize couleurs de moutons et de laine](../docs/visual/17-moutons-32.png)
partagent la palette `assets/core/wool_colors.ron`, utilisée par le jeu et assetgen.

La [planche des accessoires](../docs/visual/18-accessoires-apres.png) montre les
nouveaux dessins de la baguette, des runes, de la table des runes, des sceaux et
talismans, ainsi que des sacs, du livre enchanté, des cisailles et des pièces de
forge. La baguette, les cinq runes et le sceau du gardien ont aussi été repris dans
le pack classique. La [vue en main](../docs/visual/18-baguette-main-apres.png)
montre la prise de la baguette et le cristal orienté vers l'avant.
