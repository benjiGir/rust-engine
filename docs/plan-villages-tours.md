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

## Décisions de benji (26 nov. 2026)

1. De vrais hameaux travaillés, pas un village avec une route en croix.
2. Des tours habitées et des tours abandonnées avec un trésor caché. Le coffre est piégé : un bloc
   explosif à créer, déclenché par un mécanisme à l'ouverture du coffre. Casser le bloc ne le fait pas
   sauter, on le récupère comme n'importe quel bloc.

## Lot P1 : le tonnelet de poudre et le coffre à déclencheur (fait)

- **Tonnelet de poudre** (`core:powder_keg`, `tech/explosives.rs`) : inerte tant qu'il ne reçoit pas de
  signal. Sous tension, une mèche de 2 s clignote, puis il saute (rayon 3,5 ; 22 dégâts au cœur). Le
  casser le rend, même la mèche allumée. Recette : planches, charbon et poudre de cinabre.
- **Coffre à déclencheur** (`core:trigger_chest`) : émet un signal tant qu'un joueur le tient ouvert
  (`server/traps.rs`). Recette : un coffre et de la poudre de cinabre. Refermer ne coupe pas la mèche.
- Le souffle épargne les coffres et les machines à inventaire : un piège ne détruit pas son trésor. Il
  allume les autres tonnelets.

## Lot V1 : les hameaux (fait)

Réservés aux mondes v4 (`core:hamlet`, `era: Modern`) ; les mondes plus anciens gardent leur village.

- `structures/hamlet.rs` : une place au bord irrégulier, un étal de marchand, au centre un puits couvert
  ou un grand arbre à bancs, trois ou quatre chemins sinueux qui suivent le relief, des réverbères.
- `structures/houses.rs` : chaumière, maison à étage, grande salle, forge ouverte, grange, champ clos,
  jardin, la porte tournée vers le chemin.
- `structures/styles.rs` : colombages (tempéré), rondins et neige au faîte (froid), grès à toit en
  terrasse (désert), pilotis d'acacia (savane).
- Au loin, les silhouettes sont celles du vrai plan.

## Lot T1 : les tours (fait)

- **Tour abandonnée** (`core:abandoned_tower`, jeu de base) : ruine moussue à pan effondré, un coffre
  ordinaire à l'étage et un tonnelet oublié au rez-de-chaussée. Trois dalles de terre cuite sombre
  cachent l'escalier d'une cave : coffre à déclencheur (table `treasure`), câble visible, tonnelet
  enterré. Couper le câble ou casser le tonnelet désamorce le piège.
- **Tour du mage** (`magie:mage_tower`, mod magie) : trois étages (atelier, bibliothèque, laboratoire
  avec la table des runes), toit en pointe et cristal. Le **mage** vend des runes et des cristaux
  (`mods/magie/trades.ron`).
- La tour penchée et la tour à plateforme proposées au départ ne sont pas faites : deux silhouettes
  pour commencer.
- Les arbres s'arrêtent à 13 blocs d'une tour.

## Mesures

Sur trois graines (zones de 6 000 × 6 000 blocs), le voisin le plus proche d'un hameau est en moyenne à
630 à 960 blocs, celui d'une tour abandonnée à 680 à 1 140 blocs. La tour du mage est plus rare.

Les tests `structures/modern_tests.rs` parcourent à pied le plan : chaque coffre et chaque habitant d'un
hameau, le laboratoire du mage, et la cave (inaccessible tant que les trois dalles sont là).

## Limites connues

- Pas d'effet de particules à l'explosion (son et cratère seulement).
- Un monde v4 déjà exploré ne change pas dans ses chunks sauvegardés ; ailleurs, les nouvelles
  structures remplacent les anciens villages.

## Vérifications de chaque lot

`cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace --no-fail-fast`, `cargo xtask check-arch`, puis un coup d'œil en jeu.
