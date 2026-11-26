# Villages, tours de mages et donjons

Demande de benji (26 nov. 2026) : refaire les villages, éparpiller des tours de mages, corriger les
donjons (surtout les arches en bois posées n'importe comment) et supprimer le bâtiment à mécanisme.

Tout ce qui change le dessin du monde ne vaut que pour les mondes **v4** : un monde v1 ou v3 garde
ses structures. La suppression de l'atelier, elle, vaut partout (les chunks déjà modifiés et
sauvegardés le gardent).

## Lot D1 : l'atelier à mécanisme (fait)

`mecanique:workshop` (manivelle, arbres, engrenage, presse) est retiré, avec sa quête « Un atelier
abandonné ».

## Lot D2 : les mines et les cryptes (fait)

Mesuré sur la graine 7, zone de 6 000 × 6 000 blocs :

| | Avant | Après |
|---|---|---|
| Mines avec des cadres de bois en l'air | 12 sur 108 | 0 |
| Villages traversés par une mine (graines 7 et 42) | 2 sur 11 | 0 |
| Cryptes dont l'escalier sort sous l'eau | 10 sur 99 | 0 |
| Pire entrée de crypte (briques au-dessus du sol) | 69 | 30 |

- La mine (`structures/mine.rs`) choisit sa direction d'après le relief. Sans bonne direction, le
  site est abandonné. Un cadre de bois n'est posé que sous de la terre.
- L'escalier de crypte sort au sec, ses parois s'arrêtent au sol, et un porche éclairé marque
  l'entrée.
- Ruines, plans de mods, mines et sorties de crypte restent hors des villages (`structures/siting.rs`).

## Lot V1 : les villages (à valider)

Constats : seulement 3 villages sur la zone mesurée (la liste des biomes ignore les biomes de la v4,
et le terrain doit être très plat) ; des maisons toutes pareilles ; deux routes droites en croix ; le
même bois pour les murs et le toit.

Proposition :
- **Disposition** : une place centrale (puits, grand arbre ou étal), des chemins qui suivent le
  relief, des maisons tournées vers eux sur des terrasses.
- **Bâtiments** : trois ou quatre maisons différentes, forge, grange, champs clos, une maison
  commune. Portes, toits en pente et clôtures taillés (`core:shaped`), lanternes, jardins.
- **Quatre styles** selon le biome : colombages (tempéré), rondins et toits raides (froid), terrasses
  de grès et terre cuite (désert), pilotis et acacia (savane).
- **Fréquence** : environ un village tous les 600 à 800 blocs.

## Lot T1 : les tours de mages (à valider)

Proposition :
- Des tours rondes isolées, dans le mod **magie** (ses cristaux et ses runes en butin), trois
  silhouettes : tour droite à toit conique, tour penchée en ruine, tour à plateforme et cristal.
- Un escalier intérieur, une bibliothèque, un atelier de runes, un sommet éclairé visible de loin.
- Un **mage** habite la tour et échange des runes contre des saphirs et des cristaux.
- Rares (environ une tous les 1 000 blocs), hors des villages, jamais dans l'eau.

## Vérifications de chaque lot

`cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace --no-fail-fast`, `cargo xtask check-arch`, puis un coup d'œil en jeu.
