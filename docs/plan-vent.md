# Plan : un vent qu'on voit passer

Demandé par benji le 29 novembre 2026 : un meilleur rendu du vent sur l'environnement. Le vent
existe déjà (lot N1 de [`plan-nature.md`](plan-nature.md)) ; ce plan le reprend.

## Ce qui existe

| Élément | Aujourd'hui |
|---|---|
| Direction et force | `Weather::wind` (simulation) : une direction propre au monde qui tourne lentement, une force de 0,15 à 0,3 par beau temps, jusqu'à 1 sous l'orage |
| Feuilles et plantes | `wind_offset` (shader des chunks) : une bande de rafales (un sinus) et deux frémissements |
| Feuilles qui tombent | poussées par la direction et la force, avec des bouffées propres à chaque feuille |
| Pluie | une dérive fixe, vers le même côté quel que soit le vent |
| Nuages et leurs reflets | une dérive fixe |
| Eau | des vagues fixes |
| Lieu | le même vent dans une grotte, au sommet d'une montagne ou sous la mer (algues) |

## Ce qui ne va pas

1. **Un bug de rythme.** Le shader calcule `temps × vitesse`, où la vitesse dépend de la force du vent.
   Dès que la force change, la phase saute de `temps écoulé × variation`. Le rythme visible est la
   dérivée de la phase, soit `vitesse + temps × variation de la vitesse`. Après une heure de jeu par
   beau temps, le frémissement prévu à 2,3 rad/s monte autour de 28 rad/s ; pendant un changement de
   météo, la végétation clignote. Plus la session est longue, pire c'est.
2. **Le même bug dans l'espace.** Les rafales sont posées sur l'axe du vent depuis l'origine du monde :
   à 5 000 blocs de là, la lente rotation du vent les fait balayer le paysage à 40 blocs par seconde.
3. **Des rafales en rayures régulières**, qui reviennent au même rythme.
4. **Rien ne s'accorde** : pluie, nuages et eau ignorent le vent.

## Le principe

Un seul **champ de vent**, partagé par tout ce qui bouge :

- la fenêtre **cumule** à chaque image la distance parcourue par l'air (`travel`) et le rythme des
  oscillations (`clock`), au lieu de multiplier le temps écoulé par la vitesse du moment ;
- les **rafales** sont un bruit à deux tailles (64 et 16 blocs) que `travel` fait glisser sur le
  paysage ;
- la même formule existe en WGSL (`wind.wgsl`) et en Rust (`engine_render::Wind`) : une particule et
  l'herbe sous elle sentent la même rafale.

## Lots

| Lot | Contenu | Vérification |
|---|---|---|
| **V0, le champ de vent** | `travel`, `clock` et la dérive des nuages cumulés ; le bruit de rafales en WGSL et en Rust ; correction des deux bugs | tests de continuité après des heures de jeu ; test sur GPU : mêmes valeurs en WGSL et en Rust |
| **V1, la végétation** | les arbres bougent à trois échelles (la couronne, la branche, la feuille) ; l'herbe se courbe en arc et se relève après la rafale ; abrités (grottes), feuillage et plantes se calment ; les algues suivent un courant lent, sans le vent | captures avant/après au calme et sous l'orage, vidéo courte |
| **V2, l'eau** | les rides glissent dans le sens du vent ; les rafales font des plaques plus agitées ; eau presque lisse au calme ; moutons d'écume sous l'orage | captures d'un lac |
| **V3, le ciel et les particules** | nuages (et leurs reflets) poussés par le vent ; pluie et neige inclinées, plus fort dans les rafales, sans traverser les toits ; feuilles mortes portées par les rafales du lieu | tests des gouttes ; captures sous l'orage |
| **V4, le lieu** | une force par biome (`wind` dans `biomes.ron` : forêts abritées, plaines, crêtes et océans exposés) ; le vent forcit avec l'altitude | test des données ; captures plaine contre forêt |

Le coût est mesuré avec `cargo xtask bench` avant et après.

## Hors de ce plan (à décider)

| Idée | Pourquoi pas maintenant |
|---|---|
| Sable et neige soufflés au ras du sol pendant les rafales | un nouvel effet à part entière, à juger sur le rendu |
| Un son de vent qui suit les rafales | la boucle d'ambiance actuelle mêle oiseaux et vent : il faut une prise de vent seule |
| Flamme des torches qui se couche | demande d'orienter chaque panneau de flamme |
| Ombres des feuilles qui bougent | écarté depuis le début : les petits trous scintilleraient |

## Contraintes

- Tout est dessiné par la fenêtre : rien de plus sur le réseau, aucun monde modifié.
- Les packs de shaders existants (`voxel_terrain`, `voxel_sky`) gardent leur interface.
- Pas de nouveau format de sommet : la mémoire GPU ne grossit pas.

## Réalisé

- **V0** : `engine_render::Wind` (`wind.rs`) porte direction, force, `travel` et `clock` ; la
  simulation de la météo les cumule à chaque image (`voxel_sim/src/world/weather.rs`), ainsi que la
  dérive des nuages. Le bruit de rafales existe en double (`wind.wgsl` et `wind.rs`) ; un test sur
  GPU (`--ignored`) vérifie qu'ils donnent les mêmes valeurs. `travel` boucle sur 4 096 blocs et
  `clock` sur 200 π : les fréquences des shaders de végétation ont au plus deux décimales.
- **V1** : `sway.wgsl`. Un feuillage additionne la couronne et la branche, avec des phases quasi communes à tout un arbre (demande de benji du 14/12 : plus de tremblement bloc par bloc) ; une plante se
  courbe en arc ; les deux moitiés d'une grande plante se rejoignent (prise au vent par sommet, dans
  `light[3]`) ; les lianes bougent d'un bloc. Les algues (`FLAG_AQUATIC`, le bit de la porte ouverte,
  que le shader ne lisait pas pour les plantes) suivent un courant. Sans lumière du ciel, le vent
  n'atteint presque plus la végétation.
- **V2** : les rides glissent avec le vent, les rafales assombrissent des plaques d'eau, l'eau abritée
  est presque lisse. Sous l'orage, des moutons d'écume en travers du vent naissent au large.
- **V3** : nuages et reflets dérivent avec le vent ; la pluie penche et les gouttes suivent l'air (les
  flocons davantage), naissent en amont et s'arrêtent toujours sur les toits. Les feuilles mortes sont
  portées par les rafales, qui en détachent davantage. Une goutte à moins de 2 blocs de l'œil n'est
  plus dessinée (elle barrait l'écran).
- **V4** : `wind` par biome dans `biomes.ron` (0 à 2, 1 par défaut), et jusqu'à 35 % de plus en
  altitude ; la valeur glisse en douceur quand le joueur change de lieu. Le vent est celui du lieu de
  la **caméra** : une forêt vue depuis une plaine bouge comme la plaine.

Vérifié : tests de `engine_render`, `engine_voxel`, `voxel` et `voxel_sim` (un seul échec, déjà connu :
`new_worlds_are_v3_…`), tests GPU, clippy sur ces quatre paquets, `check-arch` ; captures et vidéo
avant/après en jeu (prairie, arbre et lac, au calme et sous l'orage).

Coût, mesuré par le benchmark du jeu (`VOXEL_BENCH`, trois passages avant et après, données isolées) :
3 à 5 % d'images par seconde en moins sans VSync en survol, en montagne et sur l'océan (0,2 à 0,4 ms
par image) ; pas d'écart net en forêt, immobile et sous terre. Les temps GPU et CPU varient trop d'un
passage à l'autre pour attribuer ce coût à une passe.

Pas vérifié en jeu : la neige, les algues, le calme au fond des grottes, la différence entre biomes et
l'altitude. La suite complète du dépôt n'a pas été relancée.

Limite : le maillage fusionne les grandes faces de feuillage, d'où des mouvements qui varient peu d'un
bloc à l'autre ; aucune fente n'a été vue sur les captures.
