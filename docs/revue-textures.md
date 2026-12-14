# Terre et cuivre · Revue des textures

La revue porte sur 1 300 dessins de blocs, de créatures et d’objets, déclinés en 16, 32, 64 et 128 px. Les planches de contact en 128 px ont servi à comparer les silhouettes, les motifs et les matières. Le contrôle automatique porte sur les quatre tailles. Les vues des blocs sont calculées hors partie.

## La crypte

![Comparaison des sept dessins de la crypte](images/terre-cuivre-crypte.png)

Les quatre rangées de pierres placent un joint à mi-hauteur du bloc, au niveau de la marche. Les deux cages se distinguent par leur forme centrale et leur couleur. Le losange turquoise désigne la cage ordinaire, l’octogone ambré celle du gardien. Le sceau que laisse le gardien reprend cette couleur.

![Blocs assemblés sous plusieurs angles et éclairages](images/terre-cuivre-crypte-blocs.png)

## Jeu et mods

Les nombres comptent les dessins distincts par nom de fichier dans chaque espace de noms, avant déclinaison par résolution.

| Ensemble | Surfaces et créatures | Icônes | Observations et interventions |
|---|---:|---:|---|
| Jeu de base | 499 | 241 | Mousse, mycélium, champignons et lampes redessinés. Correction de la transparence sur 103 surfaces, dont les sacs et les postes de travail. |
| Ciseau | 125 | 1 | Les gravures se lisent par leurs ombres. Les variantes dérivées des matières corrigées ont été régénérées. |
| Courant | 14 | 3 | Les bobines et les ports restent reconnaissables sur le métal sombre. Dessins conservés. |
| Cuisine | 8 | 25 | Les ingrédients se distinguent par leurs contours et leur couleur. Dessins conservés. |
| Décor | 26 | 0 | Les tôles, assises et panneaux de bois suivent les matériaux de l’atelier. Dessins conservés. |
| Donjons | 6 | 1 | Les sept dessins ont été refaits, y compris les deux matières du gardien. |
| Entrepôt | 8 | 0 | Dessus et façades distincts pour le trieur, la moissonneuse et la foreuse. Le grand coffre garde son couvercle et ses ferrures. |
| Envol | 33 | 1 | Les cadrans, flèches et bandes de couleur restent lisibles. Dessins conservés. |
| Exemple | 5 | 0 | Rubis taillé et mâchoire du casseur redessinés. Les trois matières de créatures sont conservées. |
| Fonderie | 2 | 0 | Portails aller et retour redessinés en ambre et bleu. La transparence du portail reste pilotée par le bloc. |
| Forge | 6 | 14 | Le four et les pièces d’équipement partagent les repères du jeu de base. Dessins conservés. |
| Hydrocarbures | 11 | 2 | Les indicateurs et les évents ressortent sur les panneaux sombres. Dessins conservés. |
| Magie | 1 | 7 | La table a reçu un cercle de cuivre et une incrustation turquoise. Icônes conservées. |
| Mécanique | 228 | 23 | Les marquages et le sens des convoyeurs restent lisibles. Plusieurs panneaux se ressemblent vus de côté. Dessins conservés. |
| Savoir | 10 | 0 | Les ouvertures et les repères colorés distinguent les façades. Dessins conservés. |

![Grottes, portails et ateliers en 128 px](images/terre-cuivre-grottes-ateliers.png)

## Contrôle reproductible

Le filtre Scale2x lisait du transparent hors des limites des images, même sur les faces pleines. Il prolonge maintenant les pixels du bord sur ces surfaces. Les plantes et les icônes détourées conservent leur masque. Le défaut touchait 258 fichiers dans les packs de résolution supérieure.

Depuis la racine du dépôt, ces commandes vérifient les packs et produisent la vue des blocs de la crypte.

```sh
cargo test --offline -p assetgen
cargo run --offline -p voxel --example block_review -- . crypte docs/images/terre-cuivre-crypte-blocs.png
```
