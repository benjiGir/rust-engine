# Plan : Mécanique, troisième partie (bilan et restes)

Rédigé le 2 décembre 2026. benji a demandé de « tout compléter » d'après un bilan des manques.
Avant de coder, chaque point du bilan a été comparé au code et aux commits. **Presque tout est
déjà fait** : le bilan reprenait les « limites annoncées » du 27 novembre, que les commits du
29 novembre ont comblées. Ce plan dit donc ce qui existe (avec les preuves), puis ce qui reste
vraiment.

## Ce qui est déjà fait

| Demande du bilan | État | Où |
|---|---|---|
| Courroie en bande entre deux poulies, 24 segments au plus | fait | `tech/belt/band.rs` (`belt_band`, portée `reach` = 24), pose en deux clics `server/mechanics/stretch.rs` ; commits d860ffa, 17c1dd8 |
| Courroie à plat ou en pente | fait | `BeltSlope`, tests `every_straight_or_sloped_band_hands_its_load_to_the_end` |
| Trémies sur les pentes | fait | `tech/funnel/tests.rs` : `funnels_serve_both_ends_of_a_belt_that_climbs`, `a_funnel_loads_the_foot_of_a_climbing_belt` |
| Machines (presse, soufflerie…) sur les pentes | fait | `processor/carrier.rs` (`HEIGHTS`, `clear`), `processor/tests.rs` |
| Entrée latérale sur une pente | fait | `a_belt_at_the_same_floor_feeds_a_slope_from_the_side` |
| Main mécanique qui se sert d'un objet comme un joueur | fait | `server/mechanics/hand.rs` (pioche, hache, pelle, houe, seau, ciseaux, nourrir, frapper) ; bf5a171 |
| Casse par machine : usure, butin, XP, quêtes | fait | `blocks/machine_use.rs`, `server/ground.rs` ; bf5a171 |
| Puits de foreuse au-delà de 24 blocs | fait (128) | bf5a171 |
| Vrai type de recette d'assemblage par étapes | fait | `sequences:` dans `machine_recipes.ron`, `tech/crafting/sequence.rs` ; 7b7e2ec |
| Recettes à fluides, verseur | fait | `processor/pourer.rs`, cuve chauffée à sortie d'eau et de lave ; 7b7e2ec, 6628449 |
| Poulie à corde | fait | `motion/pulley.rs`, `server/contraptions/pulley.rs` ; 6628449 |
| Tunnel de tri | fait | `tech/belt/tunnel.rs` ; 6628449 |
| Schémas (gabarits), colis, commandes | fait | `tech/blueprint.rs`, `tech/parcels.rs`, `voxel_sim/src/{templates,logistics}` ; 67feeed, e1cbe0f |
| Structures couchées qui portent des entités | fait | 69a299a |
| Foreuses, scies, faucheuses sur wagonnet | fait | 07f0fdc |
| Chariot de portique qui charge le réseau | fait | 07f0fdc |

## Ce qui restait, et ce qui a été fait

1. **Poulie** : casser la poulie reprend sa corde (`world_edit.rs`). Fait.
2. **Colis** : une emballeuse sert une commande dès que sa **sortie** est libre, même si ses
   cases d'entrée tiennent des objets en vrac. Fait. La déballeuse vide dans ses propres cases
   (que trémies et tubes reprennent) : c'est voulu, pas un manque. La fiche d'un colis détruit
   sans être ouvert reste dans le monde : un ramasse-miettes devrait parcourir tous les
   inventaires, coffres, wagons et objets au sol, et une erreur ferait perdre un colis. Non fait.
3. **Gabarits** : une culture (blé, carotte…) se copie à son premier stade et se paie d'une
   graine (`seed_of`). Fait. Les têtes de piston restent écartées (le piston se copie rétracté) ;
   les réglages de machines ne sont pas copiés ; l'aperçu d'une case taillée reste un cube plein
   (rendu, côté Codex).
4. **Anciens objets** : `formerly:` dans `items.ron` fait lire une vieille clé comme l'objet qui
   la remplace ; `mechanism_pressed` et `mechanism_fitted` valent maintenant `mechanism_blank`
   (ils repartent de la première étape). Fait.
5. **Courroie sur une structure mobile** et **arbre de côté d'une pente** : du rendu, relevant
   de Codex. Non fait.
6. **Essais en jeu** du wagonnet foreur et du verseur alimenté : à faire quand benji est au Mac.

## Contraintes

Les mêmes que les plans précédents : un commit par phase, aucun push, au plus 20 fichiers `.rs`
par dossier, 2 500 lignes par fichier, contenu original, ne pas toucher au rendu de Codex.
