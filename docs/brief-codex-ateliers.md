# Brief : habiller les gisements, le courant et l'arrosage

À donner à Codex. Le gameplay de ces trois lots est codé (`docs/plan-addons-create.md`, section 9) ;
leur habillage est provisoire. Les fichiers ne sont **pas commités** : travailler dans le dossier
`rust-game-engine` lui-même, pas dans un clone ni un worktree.

## Règles

Celles de `brief-codex-visuel.md` (« Règles à ne pas enfreindre » et « Vérifier en jeu ») et de
`art-direction.md` : dessins et sons originaux, textures produites par `tools/assetgen`, ne pas
toucher au gameplay ni aux identifiants, ne jamais modifier `saves/`.

Une exception : les **sons** sont à faire ici (tâche 4).

## 1. Textures provisoires

Toutes viennent de `tools/assetgen/src/textures/industry.rs` (listes `BLOCKS` et `ITEMS`).
`industry::draw` est appelé par `texture_pack32.rs`, `texture_pack64.rs` et
`texture_pack128/material.rs` : chaque pack doit recevoir un vrai dessin à sa définition.

| Mod | Faces de blocs (`textures/`) | Icônes (`items/`) |
|---|---|---|
| `mecanique` | `derrick`, `derrick_top`, `sprinkler` | `probe`, `drill_bit` |
| `courant` | `dynamo`, `dynamo_top`, `insulator`, `accumulator`, `accumulator_top`, `coil`, `coil_top`, `mill`, `mill_top` | `wire`, `rod`, `electric_drill` |

Après régénération (`cargo run -p assetgen -- --textures-only`) :

- recalculer les champs `color` des blocs et objets concernés ;
- le générateur modifie aussi `texture_packs/earth-copper-64/assets/core/textures/maple_gold_leaves.png`
  (écart antérieur à ces lots) : le restaurer avec `git checkout`.

## 2. Modèles (`boxes`)

| Bloc | Fichier | À revoir |
|---|---|---|
| `mecanique:derrick` | `mods/mecanique/blocks.ron` | un cadre à quatre montants et une tige ; doit se lire comme un derrick |
| `mecanique:sprinkler` | `mods/mecanique/blocks.ron` | quatre boîtes, pendu sous un tuyau |
| `courant:dynamo` | `mods/courant/blocks.ron` | un bloc presque plein et deux bouts d'arbre |
| `courant:insulator` | `mods/courant/blocks.ron` | les fils partent du **centre** de la case : la forme doit les y accrocher |
| `courant:accumulator` | `mods/courant/blocks.ron` | cube plein ; un banc de plusieurs blocs doit rester lisible |
| `courant:coil` | `mods/courant/blocks.ron` | placée au-dessus d'une courroie, le dessous doit rester lisible |
| `courant:rolling_mill` | `mods/courant/blocks.ron` | deux cylindres entre deux joues |

Les indices des boîtes sont cités par `kinetic.spin` (derrick, dynamo, laminoir) : les mettre à jour
si l'ordre change. Ne pas changer `links`, `impact` ni `states`.

## 3. Animations et effets

| Sujet | État actuel | Voulu | Où regarder |
|---|---|---|---|
| Fils tendus | six segments droits habillés de la texture `core:coal_ore` | un matériau de câble, une attache propre aux isolateurs | `games/voxel/src/client/world/wires.rs` (`LAYER`, `THICK`, `SAG`) |
| Pluie de l'arroseur | **aucune** | gouttes sur le carré de 5 × 5, teintées par le fluide | `crates/engine_voxel/src/blocks/sprinkler.rs`, couleurs dans `mods/mecanique/fluids.ron` |
| Arc de la bobine | un son seul, **aucun éclair** | un éclair de la bobine à la créature | `coil_arc` dans `games/voxel_sim/src/server/mechanics/wiring.rs` |
| Bobine qui recharge | rien | une lueur ou des étincelles | `crates/engine_voxel/src/tech/processor/coil.rs` |
| Souffle qui gèle, ponce, teint | pas d'effet propre aux trois nouveaux | givre, grains, nuage à la couleur de la laine | `crates/engine_voxel/src/tech/processor/blower.rs` |
| Laminoir | seuls les bouts d'arbre tournent | les deux cylindres tournent | `kinetic.spin` dans `mods/courant/blocks.ron` |
| Derrick | tige et bouts d'arbre tournent | vérifier le rendu, ajouter une course si utile (`stroke`) | `mods/mecanique/blocks.ron` |
| Accumulateur | pas de niveau visible | une jauge de charge, si faisable sans variante de bloc par niveau | `crates/engine_voxel/src/tech/power.rs` |

La pluie, l'éclair, la recharge et la jauge demandent que la simulation dise à la fenêtre ce qui se
passe, et tout doit marcher à plusieurs. Garder ces ajouts côté affichage autant que possible.

## 4. Sons

| Moment | Son emprunté aujourd'hui | À faire |
|---|---|---|
| Fil tendu | `core:place_metal` | un câble qu'on tend |
| Sonde | `core:place_metal` | un sondage, un tintement |
| Arc de la bobine | `core:break_glass` | un claquement électrique (le plus urgent) |
| Brume de potion | `core:splash` | une brumisation légère |

La génératrice, le derrick, le laminoir et l'arroseur n'ont pas de son de marche ajouté par ces lots.

## Rendre

`cargo test --workspace --no-fail-fast`, `cargo xtask check-arch`, `cargo xtask test-mod mecanique`,
puis des captures en jeu avec les packs `earth32`, `earth64` et `earth128`. Deux tests échouaient
déjà avant ce brief : la version de génération d'un nouveau monde (`world::dimensions`) et la
reproduction du pack 64 (`maple_gold_leaves`). Ne pas commiter sans demande du propriétaire.
