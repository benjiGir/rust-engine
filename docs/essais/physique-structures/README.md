# Essai de physique (phase 0 de `docs/plan-structures-mobiles.md`)

Un programme à part, hors du workspace : il ne change rien au jeu. Depuis ce dossier :

```bash
CARGO_TARGET_DIR=/tmp/essai-physique cargo run --release
```

```bash
CARGO_TARGET_DIR=/tmp/essai-physique cargo run --release -- suite
```

`resultats.txt` et `resultats-suite.txt` : les sorties du 3 décembre 2026 (MacBook M3 Pro).
Jetable : à supprimer quand `engine_voxel/src/motion/body/` l'aura remplacé.
