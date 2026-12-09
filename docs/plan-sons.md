# Plan des sons

## Ce qui existe déjà (lot 11)

- 82 sons, moteur `kira` (`games/voxel/src/audio.rs`), recettes dans `tools/assetgen/audio/bank.ron`.
- Pas, pose et casse par matière (herbe, pierre, bois, métal, sable, neige, verre), quatre prises par
  famille, définis dans `blocks.ron` (donc moddables).
- Pluie, tonnerre, oiseaux, grillons, grottes, vagues, musique, coffres, potions, trains et ateliers.

## Ce qui manque

- Pas de son pendant le minage, au ramassage d'un objet, à la chute ; le cri de douleur du joueur
  réutilise la pose de pierre.
- Sable, gravier, terre, feuilles et laine se partagent les sons « souples ».
- Machines, roulement des trains, sabots et pas des autres joueurs sont muets.

## Règles

- Contenu original ou CC0, licence notée dans `CREDITS.md`. Rien de Minecraft.
- Sons courts, un peu bruts, plusieurs prises, hauteur variable.
- Tout passe par les données : un mod déclare ses sons et les remplace sans code.

## Lots

| Lot | Contenu | État |
| --- | --- | --- |
| S1 | Voix des créatures (`sounds` dans `entities.ron`), volume et gauche/droite selon la position, pas, poses et casses enregistrés | fait, à écouter en jeu |
| S2 | Minage, ramassage, douleur et chute du joueur, repas, clics des menus, nouvelles matières | à faire |
| S3 | Sabots, pas des créatures et des autres joueurs, machines et trains en boucle | à faire |
| S4 | Réglages de volume par catégorie, documentation pour les mods (`docs/modding.md`) | à faire |

## Choix de S1

Les 76 variantes de pas, pose et casse et les 57 voix et réactions proviennent de prises
enregistrées sous CC0. Les sons restent courts, avec une attaque nette et des variantes
choisies par matière. Les villageois et créatures hostiles utilisent du jeu vocal et du
bruitage de bouche. Les poissons réagissent par des éclaboussures.

Les recettes de coupe dans `tools/assetgen/audio/recordings.ron` utilisent les masters
versionnés. Les prises se régénèrent avec `cargo run -p assetgen -- --sounds-only`.
Les auteurs, pages individuelles, coupes amont et empreintes des fichiers se trouvent dans
`tools/assetgen/audio/sources.json`. Les crédits sont aussi livrés dans le jeu.
