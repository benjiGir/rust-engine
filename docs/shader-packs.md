# Packs de shaders

Depuis le menu principal (Options, onglet Graphismes), ouvrir **Packs de shaders…**, sélectionner un pack
puis **Appliquer**. Le décor du menu montre immédiatement l'effet et le jeu
mémorise le choix. **Standard** restaure le rendu intégré. La préférence est
locale au joueur et se combine avec son pack de textures.

**Crépuscule**, livré avec le jeu, combine les ombres portées du relief, les
rayons dans les ouvertures du feuillage et l'éclairage directionnel de nuit.

La lave utilise un shader intégré dans les deux modes : masse fondue rouge-orangé,
plis cordés, fragments de croûte refroidie, convection lente et coulées verticales.
Elle reste opaque et sa lumière propre reste visible la nuit. Des petites bulles
gonflent à la surface avant de projeter quelques gouttes qui refroidissent en
retombant. Ces effets sont locaux, bornés et sans effet sur la simulation.

Les textures de mousse et de lave sont générées à leur résolution native
(16, 32 et 64 pixels) par `assetgen`. Pour contrôler le rendu en partie :

```sh
VOXEL_SCREENSHOTS=/tmp/lave-mousse VOXEL_SHOTS=24-lave VOXEL_MUTE=1 cargo run -p voxel
```

Cette visite utilise un monde jetable et capture le même bassin de jour et de nuit.

La direction de matière s'appuie sur les présentations de
[Lava PBR](https://modrinth.com/resourcepack/minecraft_lavapbr),
[Realistic Lava](https://www.planetminecraft.com/texture-pack/realistic-lava-alpha/)
et les principes de relief et de réflectivité décrits pour
[Stratum](https://continuum.graphics/stratum-resourcepack/).
Les textures et les champs animés sont propres au projet ; aucune ressource de
ces packs n'est incorporée. La planche CPU et les PNG partagent `lava_material.rs`.

## Créer un pack

Placer un dossier dans `shader_packs/`, à la racine du jeu (à côté de
`texture_packs/`). Son nom sert d'identifiant et accepte les lettres minuscules
ASCII, les chiffres, `-` et `_`. Créer
`pack.ron` à la racine de ce dossier.

```ron
(
    api: 1,
    name: "Mon pack",
    description: "Couleurs douces et brume légère.",
    sun_shadows: true,
    sun_rays: true,
    moonlight: true,
    terrain: Some("terrain.wgsl"),
    sky: Some("sky.wgsl"),
)
```

La description est facultative. Le pack fournit au moins un effet ou active
un effet de lumière. Chaque
fichier WGSL est placé à côté du manifeste. Une passe omise utilise son effet
standard. Le moteur compose les fichiers avec ses shaders puis valide les
pipelines avant de les activer. Une erreur à l'application apparaît dans le
menu. Le dernier pack valide reste actif pendant la correction. **F5** et la
surveillance des fichiers rechargent les effets du pack sélectionné.

### Terrain et eau

Le fichier de terrain définit cette fonction. Tous les RGB sont linéaires, les
positions et distances sont en blocs et le temps est en secondes.

```wgsl
fn voxel_terrain(input: TerrainEffect) -> vec4<f32> {
    let softened = input.lit * vec3(1.03, 1.0, 0.96);
    return vec4(mix(softened, input.fog_color, input.fog), input.alpha);
}
```

- `lit`, `alpha` sont la couleur éclairée et l'opacité calculées par le moteur.
- `position`, `normal`, `distance` décrivent la surface et sa distance horizontale à la caméra.
- `fog_color`, `fog`, `daylight`, `sun`, `time` donnent le brouillard, la lumière du jour,
  la direction du soleil et le temps.
- `eye` est la position de la caméra dans le monde.
- `water` indique une surface d'eau. `water_depth` est l'épaisseur de l'eau.
  `underwater` indique le degré d'immersion.

### Ombres du soleil

`sun_shadows: true` active deux cartes de profondeur locales de 2048 × 2048.
Le moteur mélange les ombres de deux angles fixes voisins au fil de la rotation
du soleil. Le terrain et les rayons lumineux utilisent le même mélange.
Le terrain et les feuilles projettent une ombre directionnelle suivant la
position du soleil, même quand ils se trouvent hors du champ de la caméra.
Le terrain reçoit les ombres avant la teinte du pack. Le filtre de profondeur
adoucit davantage les bords quand le soleil est bas. Chaque texel est comparé
à la profondeur de la face à cet endroit, ce qui garde les ombres au contact
des blocs. Le feuillage bouge au vent à l'écran. La carte d'ombres utilise
sa silhouette au repos pour éviter le scintillement des petits trous.
Le soleil s'éteint progressivement près de l'horizon et la carte se fond
dans l'éclairage du terrain lointain. Le mode Standard désactive la passe.

### Ciel

Le fichier de ciel définit `fn voxel_sky(input: SkyEffect) -> vec3<f32>`.
`color` contient le ciel après composition des nuages. `ray` et `sun` sont
des directions. `overcast` et `underwater` varient de 0 à 1. `time` est le temps
de la météo en secondes.

### Rayons et clair de lune

`sun_rays: true` intègre la lumière diffusée à demi-résolution. La profondeur
de la scène arrête chaque rayon au premier obstacle et la carte d'ombres
décide des portions éclairées. Un filtre guidé par la profondeur préserve
les silhouettes lors de la composition. La passe se désactive sous l'eau.

`moonlight: true` utilise la même carte d'ombres la nuit, orientée vers la
lune. La lumière devient directionnelle et l'eau reflète davantage l'astre
lorsqu'il est visible. La couverture nuageuse atténue l'effet. Les rayons
lorsque les deux options sont activées sont plus faibles sous la lune.

Voir les deux fichiers du [pack Crépuscule](../shader_packs/crepuscule/)
pour un exemple complet.
