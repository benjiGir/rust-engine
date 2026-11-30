# Plan : les grands trains

Rédigé le 30 novembre 2026, d'après les choix de benji. Remplace le lot B de
`plan-mecanique-2.md`. Les **wagonnets restent un système à part**, inchangé, gares et horaires
compris. Comme avant, on reprend des idées de Create et de Steam 'n' Rails, jamais leur code,
leurs textures ni leurs noms. Tout vit dans le mod Mécanique et marche à plusieurs.

| Étape | Ce que le joueur gagne | État |
|---|---|---|
| 1. La grande voie | poser un tronçon, ou le tirer en courbe et en pente | faite |
| 2. La première voiture | un bogie posé sur la voie, une voiture bâtie autour, assemblée en gare et conduite à la main | à faire |
| 3. Le réseau | attelage, aiguillages choisis, horaires et signaux propres aux grands trains, chargement | à faire |
| 4. Le contenu | bogies variés, voie étroite, sifflet, fumée, tampons, portes coulissantes | à faire |

## Étape 1 : la grande voie

- En main, la voie se pose comme un bloc, dans le sens du regard (quatre axes, diagonales
  comprises). Clic droit sur un tronçon pour le choisir, puis clic droit plus loin : la voie s'y
  tend. Un aperçu vert ou rouge la montre avant, avec son prix.
- Le tracé : droites et arcs de cercle à plat (le plus grand rayon possible, 7 blocs au moins, un
  quart de tour au plus, un « S » pour rejoindre une voie parallèle) ; en hauteur, une rampe qui
  commence et finit à plat (un bloc pour six de long au plus). 64 blocs au plus d'un coup.
- Un tronçon porte jusqu'à six liaisons : de quoi faire des aiguillages à l'étape 3.
- Casser un tronçon défait ses liaisons et rend leurs voies.

Le code : `engine_voxel/src/motion/track.rs` et `track/` (géométrie et tracé, partagés par le
serveur et l'aperçu), `voxel_sim/src/railway.rs` (les gestes), `voxel/src/client/world/tracks.rs`
(le dessin). Chaque liaison est notée dans les entités des deux tronçons : pas de nouveau fichier
de sauvegarde. Protocole réseau 12.

Limites :

- les voies ne portent encore aucun train ;
- on ne marche pas sur la voie comme sur un relief : elle n'a pas de collision ;
- seul le tronçon des deux bouts se vise et se casse, pas le milieu d'une courbe ;
- l'obstacle n'est cherché qu'au moment de tendre la voie : on peut construire ensuite en travers ;
- une courbe peut flotter, aucun support n'est demandé ;
- deux voies qui se croisent s'ignorent : le croisement ne gêne pas la pose et ne compte pas
  encore comme un aiguillage ;
- un gabarit copie les tronçons posés, pas les liaisons ;
- une liaison dont un bout est détruit autrement qu'en cassant le bloc (explosion) disparaît sans
  rien rendre.
