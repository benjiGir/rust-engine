# Plan : plus d'animaux (canards, oies, cerfs, renards, lapins, chats, chiens, oiseaux, requins, capybaras)

Dans la suite du [plan nature](plan-nature.md) (N6 variantes, N7 alpagas, N8 chevaux, N9 monture). Règle : on reprend
les **mécaniques** du genre (apprivoiser, suivre, fuir, voler, nager) mais tout le **contenu** est original : noms,
textures (générées par `tools/assetgen`), modèles en boîtes, sons. Rien n'est copié de Minecraft.

## Ce qui existe et que l'on réutilise

- Une créature est une entrée de `assets/core/entities.ron` (boîtes, biomes, groupes, butin, voix, `breeds`,
  `variants`, `aquatic`, `hostile`, `ranged`). Les textures sont dans `tools/assetgen/src/creature_skins*`.
- L'élevage (`mobs/breeding.rs`), les races par biome (`mobs/variants.rs`), la voix (`mobs/voices.rs`),
  la fuite/poursuite (`mobs.rs`, `navigation.rs`), la nage de poisson (`mobs/aquatic.rs`), la monture (`mounts.rs`).
- Dossier `mobs/` : 16 `.rs` sur 20 permis ; `mobs.rs` fait déjà 1679 lignes sur 2500. Les nouveautés vont dans
  **au plus 3 nouveaux fichiers** (`flight.rs`, `pets.rs`, `wildlife.rs`) et les données restent dans le `.ron`.

## Ce qui manque (donc à construire)

1. **Voler** : aucune créature ne quitte le sol. Il faut un mouvement 3D (monter, planer, se poser) et un point
   de repos (arbre, sol).
2. **Nager en surface** (canards, oies, capybaras) : le poisson vit sous l'eau ; ici on flotte et on sort de l'eau.
3. **Apprivoiser un familier** (chats, chiens) : l'apprivoisement du cheval est lié à la selle ; il faut un
   propriétaire, « suivre », « rester assis », et ne pas disparaître en s'éloignant.
4. **Fuir** : les proies (lapins, cerfs, biches, renards) détalent quand le joueur approche ou qu'on les frappe.
5. **Sauvegarde des créatures** : aujourd'hui **aucune créature n'est sauvegardée** (elles réapparaissent par
   le spawn naturel). Pour des chats et chiens apprivoisés c'est un vrai problème : voir le lot 4.

## Les animaux

| Animal | Où | Particularité originale |
|---|---|---|
| **Canard** | mares, rivières, marais, bayou | nage en surface, se dandine à terre, couple de plumages (colvert, gris, blanc) ; plume en butin |
| **Oie** | prairies près de l'eau, toundra | plus grosse, **siffle et mord** si on l'approche de trop près en groupe ; vole bas sur quelques blocs |
| **Cerf** | forêts, taïga, bois d'érables | **bois** qui tombent et repoussent par saison, fuite en bonds |
| **Biche** et **faon** | idem | couple avec le cerf, pelage tacheté chez le faon ; cerf et biche se reproduisent ensemble |
| **Renard** | forêts, toundra, maquis (roux, polaire, gris selon le biome via `variants`) | chasse poules et lapins, **dort le jour** dans son terrier ; méfiant avec le joueur |
| **Lapin** | prairies, steppe, neige | bonds, terrier, 4 pelages ; très craintif |
| **Capybara** | berges, marais, sources chaudes, bayou | **très calme** : jamais agressif, ne fuit presque pas, se baigne ; **des oiseaux ou canards se posent sur son dos** (petit détail attendrissant) ; se laisse caresser (cœurs, ronronnement grave) |
| **Oiseau** (moineau, pie, perroquet de jungle, mouette en bord de mer) | selon le biome | vole, se pose sur les branches et les poteaux, **vole en nuée** ; chante à l'aube |
| **Requin** | océans chauds et profonds | nage, **hostile mais prévisible** : ne vous attaque qu'à l'eau, repère le sang (créature blessée), s'éloigne si on sort de l'eau ; ailerons visibles en surface |
| **Chat** | villages, ruines | **apprivoisé avec du poisson**, suit, dort sur un lit/coffre, chasse oiseaux et lapins sauvages |
| **Chien** | villages, forêts | **apprivoisé avec de l'os ou de la viande**, suit, reste assis, défend son maître, **ramène** un objet lancé |

## Lots

Chaque lot est jouable seul et finit par des tests + des captures.

- **F1 — Faune terrestre simple** *(données surtout)* : lapin, cerf, biche, faon, renard, capybara. Ce lot n'a pas
  besoin de nouveau mécanisme majeur sauf la **fuite** (F1 l'ajoute proprement dans `wildlife.rs`) et les `variants`.
  Textures et sons générés (`assetgen`), plans de captures par `creature_review`.
- **F2 — Eau et ciel (fait)** : nager en surface (canard, oie, capybara), puis `flight.rs` : oiseaux, oie qui décolle,
  nuées. Requin dans `aquatic.rs` (hostile, sang attire).
- **F3 — Familiers** : `pets.rs` : chat et chien, apprivoiser avec un aliment, suivre / s'asseoir / défendre,
  collier de couleur, ne disparaissent plus.
- **F4 — Sauvegarde** : écrire les familiers (et chevaux apprivoisés) dans la sauvegarde du monde. Limite
  annoncée : je ne sauvegarde que les créatures **apprivoisées** (pas toute la faune sauvage, qui continue de
  réapparaître), pour garder la sauvegarde petite et rester compatible avec les anciens mondes.
- **F5 — Interactions (fait)** : détails qui rendent le monde vivant : capybara qui porte des oiseaux, renard qui chasse
  les poules, chat qui dort sur le lit, bois de cerf en butin, entrées de guide (`guide.ron`).

## Points à trancher (je prends le défaut en gras sans réponse)

- **Cerf et biche** : deux créatures séparées qui se croisent (**oui**) ou un seul « cervidé » avec bois selon le sexe.
- **Requin** : hostile seulement dans l'eau profonde, **non apprivoisable**.
- **Oiseaux** : cosmétiques (pas de butin) sauf la plume ; on peut en attraper aucun au début.
- **Chiens** : combattent pour leur maître (**oui**, dégâts modestes).

## Ordre proposé

F1 → F2 → F3 → F4 → F5. Commit local uniquement sur demande, jamais de push.
