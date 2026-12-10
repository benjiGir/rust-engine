# Plan : affichage des chunks, mémoire et rendu lointain

Établi le 5 décembre 2026, sur le commit `91edac7f`. Feu vert de benji le 6 décembre : voir « Statut » en bas.
Les essais ont été faits sur une copie du dépôt, avec des mondes à part.

Machine : Mac M3 Pro (12 cœurs, 18 Go). Réglages : pack Earth128, shader « crepuscule »,
distance 16, lointain 64, vsync (120 images par seconde). D'autres programmes tournaient pendant
les mesures : les temps varient d'environ 20 %.

## En bref

| Sujet | Constat | Confiance |
| --- | --- | --- |
| RAM à 8 Go | Fuite : environ +520 Mo à chaque changement de monde. Cause trouvée. | Prouvé |
| Rendu lointain sur le proche | Les deux terrains sont dessinés au même endroit autour de la limite. | Vu en capture |
| Vitesse des chunks | En jeu, environ 10 s pour la zone de rayon 16, avec 4 cœurs occupés sur 12. | Mesuré |
| Multithreading | Déjà présent, mais les threads attendent du travail. | Mesuré |

## 1. Horizon : sur quoi s'appuie-t-il dans le jeu Java ?

Source : le dépôt `gerdaroot/Horizon-Offline-Launcher`, lu pour les idées seulement. Aucun
programme de ce dépôt n'a été exécuté et aucun code n'a été copié.

- Il demande **ton propre Minecraft Java 26.3** (fichier du jeu et bibliothèques).
- Il en copie les **données** : textures, sons, fichiers de données.
- Java 25 ne sert qu'à l'étape « Prepare » : des petits programmes appellent le code de Mojang
  pour **exporter des tables** (états de blocs, collisions, registres, onglets créatifs, tables
  de génération du monde), avec aussi le générateur de données officiel.
- Le jeu lui-même est **réécrit en Rust** (rendu, monde, créatures) et tourne sans Java.
- Il n'utilise pas le mod Distant Horizons. Il a son propre terrain lointain, **désactivé par
  défaut**.

Idées qui expliquent sa réactivité (lues, pas mesurées sur ta machine) :

- un seul pool de travail avec des priorités ; un thread libre prend la tâche suivante
  immédiatement, sans attendre l'image suivante ;
- sur Apple Silicon, seulement les cœurs rapides moins un ;
- pas de budget d'envoi au GPU par défaut ;
- le terrain lointain est **découpé** là où les chunks détaillés sont affichés, et reste visible
  tant qu'ils ne sont pas prêts.

Déjà repris chez nous depuis l'analyse du 9 novembre : traces, pilotage par `ctl`, culling des
grottes, bancs de mesure, culling des feuilles, hooks, sommets compacts de 24 octets, arènes GPU,
maillage binaire. Pas repris : le pool unique. Le dessin groupé (multi-draw) a été écarté après
mesure, car Metal l'émule.

Attention : ce fork distribue un installateur non signé et des commandes `curl | sh`. Je ne
conseille pas de les lancer sans vérification.

## 2. Mesures de chargement

### Sans fenêtre (`streaming_scenarios`, graine 42, 60 images par seconde simulées)

Temps pour que tout soit visible, rayon 8, selon le nombre de threads :

| Threads | 1 | 2 | 4 | 8 | 10 | 12 |
| --- | --- | --- | --- | --- | --- | --- |
| Tout visible (s) | 60 | 30 | 17 | 7,7 | 6,1 | 5,1 |

Le moteur ne lance que `2 × threads` tâches (20) et ne remplit la file **qu'une fois par image**
(`ChunkStreamer::schedule`). En portant ce plafond à `8 × threads`, rayon 16 sans fenêtre passe
de 17-18 s à environ 5 s.

### En jeu (rayon 16, 13 548 chunks)

Le gain sans fenêtre **ne se retrouve pas en entier** : le jeu tourne à 120 images par seconde,
donc il remplit déjà la file deux fois plus souvent.

| | Plafond actuel (3 essais) | Plafond × 8 (3 essais) |
| --- | --- | --- |
| Chunks chargés au premier relevé (environ 2 s) | 3 500 à 3 600 | 4 800 à 5 300 |
| Tout chargé (à 2 s près) | environ 10 s | environ 8 s |
| Processeur pendant le chargement | environ 400 % | 600 à 900 % |
| Maillage d'un chunk, attente comprise (p50) | 8 ms | 33 à 40 ms |

Le repos du jeu consomme déjà environ 225 % (sur 1 200 %).

- L'étape la plus longue d'un chunk est la **lumière** (p50 0,6 à 0,8 s, attente des voisins
  comprise). Je n'ai pas encore séparé l'attente du calcul.
- Le fil principal reste léger : le streaming coûte au plus 1 à 4 ms par image.
- Les envois au GPU sont limités par les **3 Mio** par image, pas par les 3 ms (pire image
  mesurée : environ 0,4 à 1 ms).

## 3. Multithreading

Déjà sur des threads séparés : génération, lumière et maillage (10 threads), terrain lointain
(2 threads), sauvegardes, réseau et pilotage. Le fil principal fait la simulation et le rendu.

Ce que cela apporte : de 1 à 12 threads, le chargement sans fenêtre va 12 fois plus vite. Le
problème actuel n'est donc pas le nombre de threads, mais leur **alimentation**. Déplacer le rendu
ou la simulation sur un autre fil n'est pas utile aujourd'hui pour la vitesse des chunks.

## 4. Mémoire

### La fuite (cause du passage à 8 Go)

`ModRuntime.peers` (`crates/engine_mods/src/runtime.rs`) contient les scripts, et chaque script
contient `peers`. Ce cycle de `Rc` empêche leur libération. Chaque script tient aussi le monde du
serveur (`Rc<RefCell<ChunkStreamer>>`) : l'ancien monde entier reste en mémoire.

`Rc` compte les propriétaires d'une valeur et la libère quand le compte tombe à zéro. Si A tient
B et que B tient A, le compte n'y tombe jamais.

| | Au départ | Après plusieurs changements de monde |
| --- | --- | --- |
| Aujourd'hui | 2,5 Go | 4,7 Go après 2 rechargements |
| Avec le correctif d'essai | 2,5 Go | 2,5 Go après un rechargement, 2,3 Go au menu |

Preuve : dans un test, le monde garde 3 propriétaires après la destruction des mods, et 1 seul
avec le correctif (vider `peers` dans un `Drop` de `ModRuntime`). En jeu avec le correctif, deux
des clics automatiques ont raté : un seul vrai rechargement a été mesuré.

### La mémoire normale (environ 2,1 à 2,5 Go avec Earth128)

| Poste | Taille |
| --- | --- |
| Mémoire graphique, dont l'arène de géométrie (environ 660 à 700 Mio) | environ 1,0 Go |
| Régions de type textures | 0,3 à 0,6 Go |
| Données du jeu (petites allocations) | 0,55 à 0,7 Go |
| Écart entre le pack classique et Earth128 | environ +430 Mo |

Un vol automatique de 10 km (6 minutes) reste entre 2,0 et 2,9 Go : pas d'autre fuite visible sur
la durée. L'écart du pack n'est pas expliqué en entier par la taille des textures.

## 5. Rendu lointain sur le rendu proche

Vu avec `VOXEL_FAR_DEBUG=levels`, rayon abaissé à 6 pour rapprocher la limite :

- l'eau lointaine recouvre l'eau détaillée sur une bande avant la côte ;
- des arbres lointains (cônes) dépassent derrière la lisière de la forêt détaillée ;
- à la limite, la montagne passe brutalement du lisse au cubique.

Cause : les tuiles lointaines de niveau 0 sont gardées dès qu'un de leurs 4 chunks sort du rayon
proche. Elles sont seulement abaissées d'un bloc (`SINK` dans `far.rs`) et rien ne les découpe.

Autre observation, à ne pas confondre : au rayon 16, des taches claires sur la mer restent
présentes sans terrain lointain. Elles viennent du rendu de l'eau détaillée (le fond, je
suppose). Je ne les ai pas étudiées.

## 6. Lots proposés

| Lot | Contenu | Effet attendu | Taille | Risque |
| --- | --- | --- | --- | --- |
| **O1** | Corriger la fuite (`Drop` de `ModRuntime`, ou `Weak` dans `peers`) et un test | Plus de +520 Mo par changement de monde | Petit | Faible |
| **O2** | File de priorité où les threads libres se servent, à la place du plafond rempli à chaque image. Les modifications de blocs gardent la priorité. | Chunks proches plus tôt, cœurs mieux occupés. Gain à mesurer en jeu. | Moyen | Moyen (ordre, annulation des tâches) |
| **O3** | Découper le terrain lointain sous les colonnes détaillées affichées | Fin du chevauchement | Moyen | Moyen (shader, coins) |
| **O4** | Terrain lointain aussi dans la zone proche pendant le chargement, retiré colonne par colonne | Monde visible presque tout de suite, comme l'impression d'Horizon | Moyen, après O3 | Moyen |
| **O5** | Étape lumière : séparer attente et calcul, puis optimiser ce qui domine | Inconnu avant mesure | Étude puis moyen | Moyen |
| **O6** | Budget d'envoi réglé sur le temps plutôt que sur 3 Mio ; essai du nombre de threads (cœurs rapides seuls) | Petit à moyen, à mesurer | Petit | Saccades à surveiller |
| **O7** | Mémoire normale : détailler textures et arène, puis choisir (textures compressées, sommets plus petits) | Inconnu avant mesure | Étude puis moyen ou gros | Qualité d'image |

Ordre conseillé : **O1, O3, O4, O2**, puis O5 à O7 selon le ressenti.

## 7. Choix à valider

1. **Ordre** : celui ci-dessus (fuite, chevauchement, apparition immédiate, puis threads) ?
2. **Plafond de tâches en attendant O2** : le passer à `4 × threads` en une ligne ? Je le
   conseille à 4 plutôt qu'à 8, parce que la file de maillage plus longue peut retarder
   l'affichage d'un bloc cassé. La valeur 4 n'a pas été mesurée en jeu.
3. **O4** : accepter de voir d'abord un terrain lisse près de soi pendant quelques secondes ?

## Reproduire les mesures

```bash
VOXEL_PIPELINE=1 VOXEL_CONTROL=7911 VOXEL_SAVES=/tmp/essais VOXEL_WORLD=mesure VOXEL_SEED=42 cargo run --release -p voxel
```

Mémoire du processus : `footprint <pid>` (macOS). Allocations : lancer avec
`MallocStackLogging=lite`, puis `leaks <pid>` ou `malloc_history <pid> -allBySize`.

## Statut (6 décembre 2026)

Commits locaux, rien de poussé.

| Lot | Statut | Résultat mesuré en jeu |
| --- | --- | --- |
| O1 fuite | fait (`7f253ad4`), test ajouté | le monde est libéré à la fermeture ; +520 Mo par changement de monde supprimés |
| O3 découpage | fait (`e7ce31c5`) | plus de terrain lointain sur l'eau et la lisière ; des mares détaillées cachées jusque-là réapparaissent |
| O4 remplissage | fait (`9f7e3764`) | tuiles lointaines complètes en ~4 s au lieu de ~12 s, avec 6 threads ; chunks non ralentis |
| O2 plafond | fait (plafond ×8, pas de file de priorité) | à 50 images/s : chargement du rayon 16 en ~6 s au lieu de ~14 s |

Choix retenu pour O2 : plafond à `8 × threads` plutôt qu'une file de priorité tirée par les
threads. C'est une ligne, le gain mesuré est net, la vraie file reste possible si besoin.
O5 (lumière), O6 (budget d'envoi, cœurs rapides) et O7 (mémoire normale) ne sont pas commencés.

Un test existant échoue déjà sans mes changements : `voxel_sim`
`new_worlds_are_v3_old_ones_stay_v1_and_the_saved_reference_is_kept`.

### Suite du 6 décembre : lumière, budget d'envoi, mémoire

**O5, lumière : le diagnostic de départ était faux.** Le calcul de lumière d'une colonne coûte
environ 1,5 ms : c'est négligeable. Les 0,6 à 0,8 s mesurées pour l'étape « lumière » étaient de
l'attente (les 8 colonnes voisines doivent être générées d'abord). Un profil du chargement
(`sample`, rayon 16) montre où va vraiment le temps de calcul :

| Poste | Part des échantillons |
| --- | --- |
| Bruit et graphe de densité du terrain (Perlin, `density_graph`) | environ 50 % |
| Hachage SipHash dans `tree_support` (soutien des feuilles) | environ 25 % |
| Lumière, maillage, reste | le reste |

Fait : `tree_support` passe à FxHash (`3bb08f2e`). Génération du rayon 16 sur un thread : de 14,8 s à
8,8 s ; sur 10 threads : de 2,4 s à 1,5 s. Sorties identiques (tests de génération). En jeu, à
120 images par seconde, le rayon 16 est chargé en environ 5 s.

Essayé et abandonné : regrouper les chunks d'une même colonne dans une seule tâche (pour éviter que
les threads s'attendent sur le même calcul de colonne). Aucun gain mesurable.

Reste possible : le bruit du terrain (50 %). Évaluer le graphe de densité sur une grille grossière et
interpoler, comme Minecraft. Gros chantier, qui change le terrain : à ne faire qu'avec ton accord.

**O6, budget d'envoi : rien à changer.** Pendant un chargement, le jeu envoie environ 1,1 Mio par
image pour un budget de 3 Mio, rien n'attend (« en attente : 0 »). Le budget ne limite pas.

**O7, mémoire normale : mesures, pas de correctif.** Mémoire vivante (un monde, Earth128, rayon 16),
environ 2,5 Go au total :

| Poste | Taille | Piste |
| --- | --- | --- |
| Mémoire graphique (arène de géométrie surtout) | environ 1,0 Go | peu réductible sans simplifier les maillages |
| Lumière des chunks (5 300 tableaux de 32 Kio, comptés 48 Kio par `malloc`) | 262 Mo | compresser (ex. palette) : changement du maillage, délicat |
| Blocs des chunks (palette) | 155 Mo | déjà compacté |
| Textures du pack 128 × 128 | environ +430 Mo vs classique | textures compressées (BC7/ASTC), dépendance d'encodage à ajouter |

Hors fuite, 2,5 Go est la valeur normale. Aucune de ces pistes n'est un petit correctif ; je
propose d'y revenir seulement si 2,5 Go te gêne.

### Suite du 9 décembre : fondu tramé et profondeur inversée (non commité)

**Fondu proche/lointain.** Au bord du disque détaillé, sur 2 chunks de large, chaque pixel est tiré au
sort (bruit « interleaved gradient » stable par pixel) : le détaillé en perd vers le bord, le lointain en
gagne autant, avec le même bruit des deux côtés, donc sans trou ni superposition (`chunk_shader.wgsl`,
`far_cutout.w`, constante `FADE_BAND_CHUNKS` dans `far_terrain.rs`). Vu en jeu : plus de coupure nette.
Défaut déjà présent avant : sur un grand lac, à la limite, une bande sombre d'une colonne de chunks
(là où ni l'eau proche ni l'eau lointaine ne se dessine) ; avec le fondu elle devient quelques points
sombres. Cause non élucidée (eau lointaine).

**Profondeur inversée.** Plan proche = 1, plan lointain = 0, tampon effacé à 0, comparaison `Greater`
(caméra, bras, pipelines de chunks, toupies, lignes), ciel dessiné à 0, linéarisation de l'eau adaptée
(`water.wgsl`). Les ombres solaires gardent leur profondeur classique. Un test vérifie 1 au proche et
0 au lointain. Captures en jeu (terrain, eau, ciel, bras) correctes. Non mesuré : le gain de
scintillement au loin (il faudrait un cas de surfaces superposées à grande distance).

### TAA (anticrénelage temporel), 9 décembre (non commité)

Le décor se trace dans une texture à part avec un décalage (Halton 2,3 sur 8 positions, moins d'un
pixel) ; une passe plein écran (`taa.rs`, `taa.wgsl`) mélange cette image à la précédente
reprojetée avec la profondeur (mouvement de la caméra seul), après avoir ramené l'historique dans la
boîte des couleurs du voisinage 3 x 3 (contre les traînées des objets qui bougent). Le résultat va à
l'écran et dans l'historique (Rgba16Float). Le contour de sélection, le réticule, le bras et
l'interface se dessinent après, sans décalage. Réglage « Lissage des arêtes » dans les options,
commande `cargo xtask ctl taa on|off`, `Renderer::temporal_aa`. Les captures dessinent 8 images
d'échauffement pour que l'historique converge.

Vérifié : captures avec et sans (silhouettes d'arbres et arêtes de neige nettement plus lisses,
netteté conservée). **Non vérifié** : l'image en mouvement (traînées, flou) : les captures sont
immobiles ; à regarder à la main en marchant, en volant et près de l'eau. Pas de mesure du coût GPU
(une passe plein écran). Limites connues : pas de vecteurs de mouvement pour les créatures, feuillages
et vagues ; le bras n'est pas lissé.
Aussi : `renderer.rs` dépassait 2 500 lignes, les textures des blocs sont passées dans `renderer/textures.rs`.

### Test « image stable » (9 décembre, non commité)

`cargo xtask frame-stable [secondes]` (jeu lancé avec `VOXEL_CONTROL`, monde chargé, caméra immobile) lit
les objets GPU vivants (tampons, textures, vues, groupes de liaison, pipelines, échantillonneurs,
modules de shader) par la commande `gpu` de ctl, attend (20 s), les relit et échoue si l'un a
augmenté. Mesuré sur le monde d'essai : 158 tampons, 15 textures, 19 groupes de liaison, 17 pipelines,
identiques avant et après 20 s. Limites : ce sont des objets **vivants** (un objet créé et détruit à
chaque image, comme le groupe de liaison de la TAA, n'apparaît pas) ; Metal ne renseigne pas la
mémoire (octets à 0). Pas encore branché sur la CI : il faut un jeu lancé.

## Ombres en cascades (9/12)

Les ombres du soleil (pack `crepuscule`, `sun_shadows: true`) couvraient 76 blocs autour du joueur. Une seconde cascade, grossière, couvre maintenant 320 blocs (centrée un peu en avant de la caméra, une seule direction du soleil, un seul échantillon de comparaison matériel). La proche (fine, PCF) s'estompe vers la lointaine sur son bord.

- **Coût mesuré** (benchmark « forêt », 2 passages) : tracée à chaque image, la cascade lointaine coûtait +60 % de GPU (16,8 → 26,9 ms). Tracée **par tranches** (1/8 des maillages par image, deux cartes en alternance, `FarCascade` dans `sun_shadows.rs`), le surcoût tombe à +5 % (≈ bruit), pour une carte rafraîchie toutes les 8 images.
- **Vérifié** : différence d'images avec/sans cascade lointaine = les ombres des arbres et des reliefs entre 76 et 320 blocs.
- **Pas vérifié** : l'œil sur un lever/coucher de soleil en mouvement (la carte lointaine a un léger retard, invisible à cette distance en théorie) ; le raccord proche/lointain sur de longues marches.

## Compilation des pipelines en arrière-plan : abandonnée (9/12)

Mesuré : créer les pipelines des chunks (opaque, translucide, ombres, pièces tournantes) prend ~20 ms, deux fois au démarrage (création puis application du pack). Un changement de pack en jeu coûte donc une image de ~20 ms. Un thread de compilation (états partagés, remplacement différé) n'apporte pas assez pour sa complexité.

## Eau par colonnes : état des lieux (9/12)

L'idée vient de l'étude de Miplands : un solveur par colonnes (intervalles d'eau verticaux) plutôt que par cellules.
Mesure de départ (`cargo bench -p engine_voxel --bench fluids`, M3 Pro, release) sur l'automate actuel (`fluids/sim.rs`) :

| Scénario | Calcul total | Par étape (10 Hz) | Pire étape | Temps de jeu avant repos |
| --- | --- | --- | --- | --- |
| Lac 24×24×3 qui se vide | 7,7 s | ~2,3 ms (2 572 cellules × 885 ns) | 10,3 ms | **318 s** |
| Grotte 30×6×30 inondée | 1,3 s | ~1,0 ms | 14,8 ms | 129 s |

Constat : le coût par étape est déjà borné par un budget et un lac au repos ne coûte rien. Le vrai défaut est la **lenteur
de convergence** : un lac met plus de cinq minutes de jeu à se mettre à niveau, parce que l'eau s'étale d'un quart de la
différence par cellule et par étape. Un solveur par colonnes (une hauteur d'eau par colonne et par poche, niveaux
égalisés d'un coup entre poches reliées) convergerait en quelques secondes et coûterait moins par étape, mais il remplace
la représentation (quantité par cellule) dont dépendent les mailles de l'eau, les vagues et courants (`swell`, `trail`),
les arroseurs, les pompes, la sauvegarde et le ciseau.
