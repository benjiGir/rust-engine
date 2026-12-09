# Crédits des sons

Les licences des médias ci-dessous sont indépendantes de celle du code du jeu.
Les originaux ont été sélectionnés, coupés, convertis, filtrés et ajustés en volume.
Les boucles ont reçu un fondu de raccord ; le carillon d'enchantement est un montage
original de plusieurs transpositions d'une cloche enregistrée, et le sifflet des trains un montage
original du souffle de la prise de pluie passé dans des résonateurs. Aucun son Minecraft.

| Source et auteur | Utilisation | Licence |
| --- | --- | --- |
| [Impact Sounds — Kenney](https://kenney.nl/assets/impact-sounds) | Impacts de pioche, de bois, de métal et de verre, cloche du carillon, trains, fanion postal | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) |
| [RPG Audio — Kenney](https://kenney.nl/assets/rpg-audio) | Ouverture et fermeture des coffres, extraits de `doorOpen_1.ogg` et `doorClose_2.ogg` | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) |
| [Nature Sounds Pack — Antoine Goumain / Antoinemax](https://opengameart.org/content/nature-sounds-pack) | Extérieur, tonnerre et grondement filtré | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| [Forest Ambience — TinyWorlds](https://opengameart.org/content/forest-ambience) | Extrait d'oiseaux | CC0 1.0 |
| [Crickets Ambient Noise — Ted Kerr / Wolfgang_](https://opengameart.org/content/crickets-ambient-noise-loopable) | Boucle nocturne | CC0 1.0 |
| [Owl Hoot — Breviceps](https://freesound.org/people/Breviceps/sounds/465697/) | Appel de chouette, aperçu HQ public | CC0 1.0 |
| [Beach Ocean Waves — jasinski, sélection qubodup](https://opengameart.org/content/beach-ocean-waves) | Vague de bord de mer | CC0 1.0 |
| [40 water / splash / slime SFX — rubberduck](https://opengameart.org/content/40-cc0-water-splash-slime-sfx) | Éclaboussures, réactions des poissons, pluie, goutte avec écho, souffle du sifflet et de la soupape | CC0 1.0 |
| [Bubble Sound Effects — BMacZero](https://opengameart.org/content/bubble-sound-effects) | Bouillonnement de l'alambic | CC0 1.0 |
| [Liquid Bottle Drink Set — qubodup](https://opengameart.org/content/liquid-bottle-drink-set) | Trois gorgées | CC0 1.0 |

### Pas, blocs et créatures

| Enregistrements | Utilisation | Licence |
| --- | --- | --- |
| [Joseph Sardin / BigSoundBank](https://bigsoundbank.com/) | Pas et impacts sur l'herbe, le gravier, la terre, la pierre, la neige, le parquet et le métal, vaches, moutons, poules et chevaux | CC0 1.0 |
| [Félix Blume](https://freesound.org/people/felix.blume/sounds/705743/) et [ZoshP](https://freesound.org/people/ZoshP/sounds/552006/) | Sable du désert et branches cassées | CC0 1.0 |
| [mgamabile](https://freesound.org/people/mgamabile/sounds/440773/) et [Sanderboah](https://freesound.org/people/Sanderboah/sounds/735633/) | Bouteilles de verre brisées | CC0 1.0 |
| [wwstudioswastaken](https://freesound.org/people/wwstudioswastaken/sounds/620078/), [killerpig](https://freesound.org/people/killerpig/sounds/130783/) et [mayanespirit](https://freesound.org/people/mayanespirit/sounds/201983/) | Grognements de cochons et appels d'alpaga | CC0 1.0 |
| [daalvinz](https://freesound.org/people/daalvinz/sounds/394231/), [esperar](https://freesound.org/people/esperar/sounds/170779/), [DAN2008](https://freesound.org/people/DAN2008/sounds/165011/) et [egomassive](https://freesound.org/people/egomassive/sounds/536751/) | Jeu vocal des villageois, murmures et réactions | CC0 1.0 |
| [AppleCorey](https://freesound.org/people/AppleCorey/sounds/689240/) et [MrGungus](https://freesound.org/people/MrGungus/sounds/840618/) | Souffles et bruitages de bouche pour les créatures hostiles | CC0 1.0 |

Les extraits d'animaux reposent sur leurs appels ordinaires. Les réactions en jeu sont des
coupes et, pour certaines, des transpositions. Chaque fichier importé, sa page individuelle,
les positions des extraits et son empreinte figurent dans `tools/assetgen/audio/sources.json`.

Musique : **The Cynic Project / [cynicmusic.com](https://cynicmusic.com/) /
[pixelsphere.org](https://pixelsphere.org/)**, morceaux publiés sous CC0 1.0 :

- Jour 1 : [Vaporware](https://opengameart.org/content/calm-piano-1-vaporware).
- Jour 2 : [Synthwave 421k](https://opengameart.org/content/calm-relax-1-synthwave-421k).
- Nuit : [Synthwave 4k](https://opengameart.org/content/calm-ambient-1-synthwave-4k).
- Sous terre : [Sirens in Darkness](https://opengameart.org/content/sirens-in-darkness).

Les morceaux complets ont été ajustés à −23 LUFS, avec un plafond de −3 dBTP,
un fondu d'entrée, puis encodés en Vorbis stéréo 44,1 kHz. Les identifiants publics
du jeu sont conservés. Le détail par prise, le nom du fichier amont, les conversions
et les empreintes des sources PCM et OGG se trouvent dans `sources.json` à côté de
ce fichier dans `tools/assetgen/audio/` du dépôt.

Les effets d’atelier utilisent les prises Kenney pour le câble et la sonde, et la prise de pluie pour l’arc et la brume. Le montage et les résonances sont définis dans `tools/assetgen/src/sounds.rs`.
