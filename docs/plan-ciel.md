# Ciel : nuages, soleil, lune (13/12/2026)

Objectif : un plus beau ciel pour un coût GPU constant.
Référence avant travaux (M3 Pro, 1920×1200, nuages + ciel) : environ 1,2 ms par image.

1. Nuages : formes tirées de textures de bruit 3D calculées au lancement (au lieu d'un bruit
   recalculé à chaque pas), accumulation d'une image à l'autre pour supprimer les stries,
   éclairage par le soleil ou la lune (liseré à contre-jour), voile de cirrus.
2. Soleil : bord assombri, couronne, couleur et aplatissement près de l'horizon.
3. Lune : mers, cratères sur une vraie sphère, cratère à rayons, halo.
4. Mesure : `cargo test --release -p engine_render sky_gpu_cost -- --ignored --nocapture`.

La couverture nuageuse garde la formule reprise par les reflets de l'eau (`chunk_shader.wgsl`).
Pistes plus tard : phases de la lune, nuages devant le relief quand on vole au-dessus.
