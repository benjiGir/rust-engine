# Plan : le ciseau de tailleur (mod `ciseau`)

Inspiration : **Chisel** (un outil transforme un bloc en variantes décoratives). On reprend **l'idée**,
jamais le code, les noms ni les textures : tout le contenu est dessiné par `tools/assetgen`.

Différence avec les formes (`docs/plan-formes.md`) : l'établi de taille change la **forme** d'un bloc en
gardant sa matière ; le ciseau change le **dessin** en gardant la matière et la forme. Les deux se
combinent : une variante du ciseau est un cube plein, donc elle se taille à l'établi (une dalle de
pavés de granit).

## Ce qu'on fait en jeu

| Geste (ciseau en main) | Effet |
|---|---|
| Clic gauche sur un bloc taillable | Il prend le modèle choisi ; sans modèle, la variante suivante. |
| Maj + clic gauche | La variante précédente. |
| Maj + clic droit sur un bloc taillable | Pipette : ce bloc devient le modèle de sa famille. |
| Maj + clic droit ailleurs | Mode suivant (bloc, ligne, colonne, carré, surface). |
| Clic droit | L'écran du ciseau. |

**L'écran** : une case d'entrée (un bloc ou des pièces taillées) et la grille des variantes de sa
famille. Un clic sur une variante la choisit comme modèle et convertit **toute la pile** de la case, un
pour un. Case vide : l'écran montre la famille du bloc visé, pour choisir le modèle, et une liste
déroulante donne les autres familles. Sous la grille, les modes ; à côté du modèle, « Oublier ».

**Les modes** ne touchent que des blocs identiques au bloc cliqué :

| Mode | Blocs |
|---|---|
| Bloc | 1 |
| Ligne | la ligne horizontale de la face visée, 8 de chaque côté |
| Colonne | la colonne de la face visée (sur un sol : vers l'avant), 8 de chaque côté |
| Carré | 3 × 3 sur la face visée |
| Surface | la nappe visible d'un seul tenant, 64 au plus |

## Les décisions

| Question | Choix | Raison |
|---|---|---|
| Où vit la mécanique ? | Native (moteur et jeu), comme les formes. | Les menus de mod n'ont pas d'icônes, et un script ne peut pas prendre le clic gauche. |
| Où vit le contenu ? | Mod `ciseau` : blocs, textures, objet, recette, familles. Aucun script. | Retirer le mod retire le ciseau ; un autre mod ajoute des variantes. |
| Les familles | Un fichier `chisel.ron` par mod, fusionnés par identifiant de famille. | Moddable sans code. |
| Quels blocs ? | Des cubes pleins sans comportement ni états (ceux que l'établi de taille accepte). | Rien à perdre à la conversion (ni contenu, ni orientation). |
| Coût | Aucun : conversion un pour un, ciseau sans usure. | Un outil de décoration. |
| Butin | Une variante cassée se rend elle-même. | On ne perd pas son dessin en déplaçant un mur. |
| Quêtes | La conversion en place ne compte ni comme casse ni comme pose. | Sinon on remplit une quête en cliquant sur le même bloc. |
| Modèle et mode | Gardés par joueur pendant la partie, pas sauvegardés. | Simple ; à revoir au lot 2. |

Conséquence assumée : la pierre du monde lâche des moellons, mais « Pierre » est dans la famille de ses
variantes. Tailler une pierre posée puis la casser, puis la retailler, rend de la pierre sans four. C'est
le prix d'un outil gratuit ; à revoir si ça gêne.

## Les familles du lot 1

| Famille | Matières | Motifs ajoutés |
|---|---|---|
| Pierres | pierre, pierre profonde, grès, craie, calcaire blond, basalte, granit, grès rose, ardoise bleue | parement lisse, dallage, briquettes, pavés, cannelures, médaillon |
| Bois | les 14 essences | lames, damier, chevrons, caisson |
| Métaux | fer, cuivre, or | plaques rivetées, rainures, caisson, tôle larmée |
| Verre | verre | croisillons, petits carreaux, cadre |

Les briques et tuiles qui existent déjà (craie, calcaire, basalte, granit, grès rose, ardoise) entrent
dans la famille de leur pierre. Les moellons n'y sont pas : ils se cuisent encore au four.

## `chisel.ron`

```ron
(groups: [
    (id: "ciseau:stone", name: "Pierre", blocks: ["core:stone", "ciseau:stone_smooth"]),
])
```

- `id` : sans « : », il prend l'espace de noms du mod. Un autre mod **complète** une famille en citant son
  identifiant complet (`name` est alors facultatif).
- L'ordre des blocs est celui du défilement.
- Refusés au chargement, avec un message : un bloc inconnu, un bloc non taillable, un bloc dans deux
  familles, une famille sans nom.

## Le code

| Fichier | Rôle |
|---|---|
| `crates/engine_voxel/src/chisel.rs` | familles, défilement, modes (fonctions pures, testées) |
| `crates/engine_voxel/src/items.rs` | champ d'objet `chisel: (max_blocks: 64)` |
| `games/voxel_sim/src/chisel.rs` | le serveur : tailler, pipette, modèle, mode, gestes de l'écran |
| `games/voxel/src/chisel.rs` | la fenêtre : écran, clic gauche, ligne de la fiche de visée |
| `games/voxel/src/control/chisel.rs` | commandes `ctl chisel ...` |
| `tools/assetgen/src/chisel_art.rs` | textures (16, 32, 64, 128), `blocks.ron` et `chisel.ron` du mod |

Pour ajouter une matière ou un motif : une ligne dans les tables de `chisel_art.rs`, puis
`cargo run -p assetgen -- --chisel-only`.

## Lots

1. **Le ciseau** : tout ce qui précède, tests, captures.
2. **Confort** : tailler la pièce visée d'une case de formes dans le monde, modèle et mode sauvegardés,
   page du guide et quêtes, Maj + clic pour envoyer une pile dans la case, aperçu des blocs touchés.
3. **Textures raccordées** (les grands motifs qui se prolongent d'un bloc à l'autre) : travail dans le
   maillage et les shaders, à décider après essai des lots 1 et 2.

## Vérifications

`cargo fmt --all`, `cargo clippy --workspace --all-targets`, `cargo xtask check-arch`, tests des crates
touchés puis suite complète, et un essai en jeu (mur taillé en surface, écran, pièces).
