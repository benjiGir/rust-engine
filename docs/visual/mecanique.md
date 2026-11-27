# Mécanique — matières d'atelier

Les 50 éléments de blocs (variantes de courroie comprises) et les 14 objets ont
des dessins en 16, 32 et 64 pixels. Les nouveaux organes ont leurs propres
textures et les quatre étapes du mécanisme de précision se distinguent.
Les dessus se distinguent des parois : moyeux usinés, couronnes en bois huilé,
pierre rayonnée de meule, cuivre patiné, fonte sombre et toile de courroie.
Les formes au repos, orientations et propriétés de fabrication restent inchangées.

La référence de direction est [Create](https://github.com/Creators-of-Create/Create) :
matières différenciées, assemblages lisibles et détails liés au fonctionnement.
Aucun fichier, pixel, modèle ou palette extrait de Create n'est incorporé.
L'atlas `tools/assetgen/art/mecanique-materials.png` est une création originale
pour le projet. `mechanical_art.rs` le transforme en matières puis dessine les
assemblages, vis, tranches, outils et produits aux trois résolutions natives.
La génération est locale et reproductible.

```sh
cargo run -p assetgen -- --textures-only
cargo run -p voxel --example mechanical_review -- /chemin/avant . /tmp/mecanique.png
```

Ajouter `all` pour comparer les 24 blocs d’origine, ou `new` pour les nouvelles machines. La planche utilise les vraies boîtes et
textures du pack 64, avec un éclairage CPU de contrôle ; ce n'est pas une capture
de partie. Elle vérifie aussi que les identifiants de tous les blocs restent
inchangés et compare les géométries, états et mécanismes de Mécanique.


## Courses des machines

`kinetic.stroke` désigne les boîtes qui se déplacent et le déplacement maximal
en pixels du modèle. Un vérin `stretch` garde son ancrage au bâti. Ces pièces
sont sorties du maillage statique et rendues par `MachineFx`, en lisant uniquement
la réplique du client. La collision conserve la forme au repos.

- Presse et poseur : avancement réel de recette, puis contact et retour. Au-dessus
  d’une courroie ou d’un établi de pose, la course rejoint le dessus de l’objet,
  même avec une case d’air entre la machine et le support. La presse escamote
  son socle et son enclume pour dégager le support.
- Assembleur : déplacement du plateau pendant la fabrication.
- Moteur à vapeur : pistons alternés à 180°, entraînés par l’angle du réseau.
- Main : déplacement alternatif de l’outil lorsqu’elle porte un objet.

Les processeurs ajoutent un compteur de fabrications terminées après les huit
anciens octets d’avancement. Les anciennes sauvegardes restent lisibles. Ce
compteur répliqué permet de montrer aussi une recette finie en un seul tick,
sans rejouer de vieilles fabrications au chargement. Les cycles très rapides
sont regroupés pour garder un mouvement lisible.

```sh
cargo run -p voxel --example mechanical_motion_review -- /tmp/presse-poses.png
```

Cette seconde planche montre quatre poses issues de la géométrie du jeu, avec
un objet de contrôle sur l’établi ; c’est un contrôle CPU hors jeu.
