//! Phase 0 du plan des structures mobiles : Rapier tient-il des structures faites de blocs ?
//!
//! Rien du jeu n'est modifié : on construit des `SubGrid` du moteur, on les donne à Rapier
//! (un collisionneur `Voxels` par structure, un par section de terrain), et on mesure.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use engine_voxel::{BlockAccess, BlockRegistry, GridId, SubGrid};
use glam::IVec3;
use rapier3d::parry::shape::Voxels;
use rapier3d::prelude::*;

const GRAVITY: f32 = 24.0;
const SECTION: i32 = 16;

/// La frontière entre les deux versions de glam : la nôtre (0.34) et celle de Rapier (0.33).
fn rv(v: glam::Vec3) -> Vector {
    Vector::from_array(v.to_array())
}
fn ov(v: Vector) -> glam::Vec3 {
    glam::Vec3::from_array(v.to_array())
}
fn riv(c: IVec3) -> IVector {
    IVector::from_array(c.to_array())
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Voxels,
    Boxes,
}

struct Body {
    handle: RigidBodyHandle,
    cells: Vec<IVec3>,
    set: HashSet<IVec3>,
    pivot: glam::Vec3,
}

struct Scene {
    physics: PhysicsWorld,
    ground: HashSet<IVec3>,
    bodies: Vec<Body>,
}

/// Les boîtes fusionnées (glouton en x, puis z, puis y) : le repli prévu par le plan.
fn greedy_boxes(cells: &HashSet<IVec3>) -> Vec<(IVec3, IVec3)> {
    let mut left = cells.clone();
    let mut order: Vec<IVec3> = cells.iter().copied().collect();
    order.sort_by_key(|c| (c.y, c.z, c.x));
    let mut out = Vec::new();
    for start in order {
        if !left.contains(&start) {
            continue;
        }
        let mut size = IVec3::ONE;
        while left.contains(&(start + IVec3::X * size.x)) {
            size.x += 1;
        }
        while (0..size.x).all(|x| left.contains(&(start + IVec3::new(x, 0, size.z)))) {
            size.z += 1;
        }
        while (0..size.x)
            .all(|x| (0..size.z).all(|z| left.contains(&(start + IVec3::new(x, size.y, z)))))
        {
            size.y += 1;
        }
        for y in 0..size.y {
            for z in 0..size.z {
                for x in 0..size.x {
                    left.remove(&(start + IVec3::new(x, y, z)));
                }
            }
        }
        out.push((start, size));
    }
    out
}

impl Scene {
    /// Un sol de trois couches, découpé en sections de 16³ (un collisionneur chacune).
    /// `stitch` : les sections voisines se connaissent (pas d'arête interne à leur frontière).
    fn new(ground: HashSet<IVec3>, stitch: bool) -> Self {
        let mut physics = PhysicsWorld::new();
        physics.gravity = Vector::new(0.0, -GRAVITY, 0.0);
        let mut sections: HashMap<IVec3, Vec<IVector>> = HashMap::new();
        for &c in &ground {
            let s = IVec3::new(
                c.x.div_euclid(SECTION),
                c.y.div_euclid(SECTION),
                c.z.div_euclid(SECTION),
            );
            sections.entry(s).or_default().push(riv(c - s * SECTION));
        }
        let mut keys: Vec<IVec3> = sections.keys().copied().collect();
        keys.sort_by_key(|k| k.to_array());
        let mut shapes: Vec<Voxels> = keys
            .iter()
            .map(|k| Voxels::new(Vector::splat(1.0), &sections[k]))
            .collect();
        if stitch {
            for i in 0..keys.len() {
                for j in i + 1..keys.len() {
                    let d = keys[j] - keys[i];
                    if d.abs().max_element() <= 1 {
                        let (a, b) = shapes.split_at_mut(j);
                        a[i].combine_voxel_states(&mut b[0], riv(d * SECTION));
                    }
                }
            }
        }
        for (key, shape) in keys.iter().zip(shapes) {
            let at = (*key * SECTION).as_vec3();
            physics.insert_collider(
                ColliderBuilder::new(SharedShape::new(shape)).translation(rv(at)),
                None,
            );
        }
        Scene {
            physics,
            ground,
            bodies: Vec::new(),
        }
    }

    fn add(
        &mut self,
        grid: &SubGrid,
        position: glam::Vec3,
        rotation: glam::Vec3,
        velocity: glam::Vec3,
        kind: Kind,
        ccd: bool,
    ) -> usize {
        let mut cells: Vec<IVec3> = grid.cells().collect();
        cells.sort_by_key(|c| c.to_array());
        let set: HashSet<IVec3> = cells.iter().copied().collect();
        let pivot = grid.pivot;
        let collider = match kind {
            Kind::Voxels => {
                let keys: Vec<IVector> = cells.iter().map(|c| riv(*c)).collect();
                ColliderBuilder::voxels(Vector::splat(1.0), &keys).translation(rv(-pivot))
            }
            Kind::Boxes => {
                let parts = greedy_boxes(&set)
                    .into_iter()
                    .map(|(min, size)| {
                        let half = size.as_vec3() * 0.5;
                        let center = min.as_vec3() + half - pivot;
                        (
                            Pose::from_translation(rv(center)),
                            SharedShape::cuboid(half.x, half.y, half.z),
                        )
                    })
                    .collect();
                ColliderBuilder::compound(parts)
            }
        };
        let body = RigidBodyBuilder::dynamic()
            .translation(rv(position))
            .rotation(rv(rotation))
            .linvel(rv(velocity))
            .ccd_enabled(ccd);
        let (handle, _) = self.physics.insert(body, collider.density(1.0));
        self.bodies.push(Body {
            handle,
            cells,
            set,
            pivot,
        });
        self.bodies.len() - 1
    }

    fn centers(&self, i: usize) -> impl Iterator<Item = glam::Vec3> + '_ {
        let body = &self.bodies[i];
        let pose = *self.physics.bodies[body.handle].position();
        body.cells.iter().map(move |c| {
            ov(pose.transform_point(rv(c.as_vec3() + glam::Vec3::splat(0.5) - body.pivot)))
        })
    }

    /// Les cases dont le centre est DANS un bloc du sol, ou dans un bloc d'une autre structure :
    /// un enfoncement d'au moins un demi-bloc.
    fn deep_overlaps(&self) -> (usize, usize) {
        let (mut in_ground, mut in_other) = (0, 0);
        for i in 0..self.bodies.len() {
            for p in self.centers(i) {
                if self.ground.contains(&p.floor().as_ivec3()) {
                    in_ground += 1;
                }
                for (j, other) in self.bodies.iter().enumerate() {
                    if i == j {
                        continue;
                    }
                    let pose = self.physics.bodies[other.handle].position();
                    let local = ov(pose.inverse_transform_point(rv(p))) + other.pivot;
                    if other.set.contains(&local.floor().as_ivec3()) {
                        in_other += 1;
                    }
                }
            }
        }
        (in_ground, in_other / 2)
    }

    fn max_speed(&self) -> (f32, f32) {
        self.bodies.iter().fold((0.0, 0.0), |(l, a), b| {
            let body = &self.physics.bodies[b.handle];
            (
                f32::max(l, ov(body.linvel()).length()),
                f32::max(a, ov(body.angvel()).length()),
            )
        })
    }

    fn sleeping(&self) -> usize {
        self.bodies
            .iter()
            .filter(|b| self.physics.bodies[b.handle].is_sleeping())
            .count()
    }

    fn stay_awake(&mut self) {
        for b in &self.bodies {
            self.physics.bodies[b.handle]
                .activation_mut()
                .normalized_linear_threshold = -1.0;
        }
    }

    /// Avance de `seconds` ; renvoie (moyenne, p99, max) du temps d'un pas en ms.
    fn run(&mut self, seconds: f32) -> (f64, f64, f64) {
        let mut times = Vec::new();
        for _ in 0..(seconds * 60.0) as usize {
            let t = Instant::now();
            self.physics.step();
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        times.sort_by(f64::total_cmp);
        (mean, times[times.len() * 99 / 100], times[times.len() - 1])
    }
}

fn flat_ground(half: i32) -> HashSet<IVec3> {
    let mut g = HashSet::new();
    for x in -half..half {
        for z in -half..half {
            for y in -3..0 {
                g.insert(IVec3::new(x, y, z));
            }
        }
    }
    g
}

/// Un sol bosselé : des marches d'un à trois blocs.
fn rough_ground(half: i32) -> HashSet<IVec3> {
    let mut g = flat_ground(half);
    for x in -half..half {
        for z in -half..half {
            let h = ((x.div_euclid(5) * 7 + z.div_euclid(5) * 13).rem_euclid(4)) as i32;
            for y in 0..h {
                g.insert(IVec3::new(x, y, z));
            }
        }
    }
    g
}

fn grid(registry: &std::sync::Arc<BlockRegistry>, cells: impl Iterator<Item = IVec3>) -> SubGrid {
    let mut grid = SubGrid::new(GridId(1), registry.clone());
    let planks = registry.id("core:oak_planks").expect("planches");
    for c in cells {
        grid.set_block(c, planks);
    }
    grid.recenter();
    grid
}

fn boxed(w: i32, h: i32, d: i32) -> impl Iterator<Item = IVec3> {
    (0..w).flat_map(move |x| (0..h).flat_map(move |y| (0..d).map(move |z| IVec3::new(x, y, z))))
}

/// Une coque ouverte : un fond et quatre murs.
fn hull(w: i32, h: i32, d: i32) -> impl Iterator<Item = IVec3> {
    boxed(w, h, d).filter(move |c| c.y == 0 || c.x == 0 || c.z == 0 || c.x == w - 1 || c.z == d - 1)
}

fn report(name: &str, scene: &Scene, t: (f64, f64, f64)) {
    let (ground, other) = scene.deep_overlaps();
    let (lin, ang) = scene.max_speed();
    println!(
        "{name:<44} pas {:6.3} ms moy, {:6.3} p99, {:7.3} max | enfoncés sol {ground:4}, entre eux {other:4} | v {lin:6.3} ω {ang:6.3} | endormis {}/{}",
        t.0,
        t.1,
        t.2,
        scene.sleeping(),
        scene.bodies.len()
    );
}

/// Le bas du point le plus bas d'une structure (0 : posée sur le sol plat).
fn lowest(scene: &Scene, i: usize) -> f32 {
    scene.centers(i).map(|p| p.y).fold(f32::MAX, f32::min) - 0.5
}

/// Les vérifications ajoutées après la première série de mesures.
fn second_pass(registry: &std::sync::Arc<BlockRegistry>) {
    let zero = glam::Vec3::ZERO;
    let v = glam::Vec3::new;
    let h500 = grid(registry, hull(16, 6, 14));
    let solid = grid(registry, boxed(16, 16, 16));
    let big = grid(registry, hull(44, 12, 44));
    let raft = grid(registry, boxed(4, 1, 3));

    println!(
        "\n=== posées à la bonne hauteur ? (bas de la structure sur un sol dont le dessus est y = 0) ==="
    );
    for (name, g) in [
        ("coque", &h500),
        ("cube 4096", &solid),
        ("grande coque", &big),
    ] {
        let mut s = Scene::new(flat_ground(80), true);
        let i = s.add(g, v(0.0, 20.0, 0.0), zero, zero, Kind::Voxels, false);
        s.run(8.0);
        println!("{name:<14} lâchée à plat : bas à {:+.4}", lowest(&s, i));
    }

    println!("\n=== agitation continue : 10 coques + cube relancés toutes les 2 s, 60 s ===");
    for (name, g_extra) in [
        ("10 coques + cube 4096", &solid),
        ("10 coques + grande coque", &big),
    ] {
        let mut s = Scene::new(rough_ground(80), true);
        // Des murs pour qu'ils restent sur le terrain.
        for y in 0..60 {
            for a in -40..40 {
                for c in [
                    IVec3::new(-41, y, a),
                    IVec3::new(40, y, a),
                    IVec3::new(a, y, -41),
                    IVec3::new(a, y, 40),
                ] {
                    s.ground.insert(c);
                }
            }
        }
        let ground = std::mem::take(&mut s.ground);
        let mut s = Scene::new(ground, true);
        for i in 0..10 {
            let p = v(
                (i % 4) as f32 * 18.0 - 27.0,
                10.0 + (i / 4) as f32 * 9.0,
                ((i * 3) % 4) as f32 * 17.0 - 26.0,
            );
            s.add(&h500, p, v(0.1, i as f32, 0.0), zero, Kind::Voxels, false);
        }
        s.add(g_extra, v(0.0, 48.0, 0.0), zero, zero, Kind::Voxels, false);
        let mut times = Vec::new();
        let (mut worst_ground, mut worst_other) = (0, 0);
        for step in 0..3600 {
            if step % 120 == 0 {
                for (i, b) in s.bodies.iter().enumerate() {
                    let body = &mut s.physics.bodies[b.handle];
                    let at = ov(body.translation());
                    let a = (step / 120 + i) as f32 * 2.4;
                    let to_center = v(-at.x, 0.0, -at.z).normalize_or_zero() * 8.0;
                    body.set_linvel(rv(to_center + v(a.cos() * 8.0, 10.0, a.sin() * 8.0)), true);
                    body.set_angvel(rv(v(a.sin(), a.cos(), 0.5)), true);
                }
            }
            // Le plafond de vitesse du jeu (`MAX_SPEED` de `ship.rs`).
            for b in &s.bodies {
                let body = &mut s.physics.bodies[b.handle];
                let speed = ov(body.linvel());
                if speed.length() > 24.0 {
                    body.set_linvel(rv(speed.normalize() * 24.0), true);
                }
            }
            let t = Instant::now();
            s.physics.step();
            times.push(t.elapsed().as_secs_f64() * 1000.0);
            if step % 30 == 29 {
                let (g, o) = s.deep_overlaps();
                worst_ground = worst_ground.max(g);
                worst_other = worst_other.max(o);
            }
        }
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        times.sort_by(f64::total_cmp);
        let escaped = s
            .bodies
            .iter()
            .filter(|b| ov(s.physics.bodies[b.handle].translation()).y < -5.0)
            .count();
        println!(
            "{name:<26} pas {mean:.3} ms moy, {:.3} p99, {:.3} max | pire enfoncement : sol {worst_ground} cases, entre eux {worst_other} | tombées sous le monde {escaped}",
            times[times.len() * 99 / 100],
            times[times.len() - 1]
        );
        s.run(15.0);
        let (g, o) = s.deep_overlaps();
        let (lin, _) = s.max_speed();
        println!(
            "{:26} 15 s après le calme : enfoncés sol {g}, entre eux {o}, v max {lin:.3}, endormis {}/{}",
            "",
            s.sleeping(),
            s.bodies.len()
        );
    }

    println!("\n=== seuil de traversée (coque, sol d'un bloc) ===");
    for speed in [30.0, 40.0, 50.0, 60.0, 70.0, 80.0] {
        let mut broke = 0;
        for k in 0..12 {
            let mut ground = HashSet::new();
            for x in -30..30 {
                for z in -30..30 {
                    ground.insert(IVec3::new(x, -1, z));
                }
            }
            let mut s = Scene::new(ground, true);
            let tilt = v(0.13 * k as f32, 0.5 * k as f32, 0.07 * k as f32);
            let i = s.add(
                &h500,
                v(0.3 * k as f32, 14.0 + 0.07 * k as f32, 0.0),
                tilt,
                v(0.0, -speed, 0.0),
                Kind::Voxels,
                false,
            );
            s.run(3.0);
            if s.physics.bodies[s.bodies[i].handle].translation().y < -2.0 {
                broke += 1;
            }
        }
        println!("{speed:4} blocs/s : {broke}/12 chutes traversent");
    }

    println!("\n=== même chose avec 2 sous-pas (dt = 1/120) ; et coques de face, penchées ===");
    for substeps in [1u32, 2, 4] {
        let mut line = format!("{substeps} sous-pas :");
        for speed in [48.0, 60.0, 80.0] {
            let (mut floor, mut head) = (0, 0);
            for k in 0..12 {
                let tilt = v(0.13 * k as f32, 0.5 * k as f32, 0.07 * k as f32);
                let mut ground = HashSet::new();
                for x in -30..30 {
                    for z in -30..30 {
                        ground.insert(IVec3::new(x, -1, z));
                    }
                }
                let mut s = Scene::new(ground, true);
                s.physics.integration_parameters.dt = 1.0 / 60.0 / substeps as f32;
                let i = s.add(
                    &h500,
                    v(0.3 * k as f32, 14.0 + 0.07 * k as f32, 0.0),
                    tilt,
                    v(0.0, -speed, 0.0),
                    Kind::Voxels,
                    false,
                );
                for _ in 0..180 * substeps {
                    s.physics.step();
                }
                if s.physics.bodies[s.bodies[i].handle].translation().y < -2.0 {
                    floor += 1;
                }
                // `speed` est ici la vitesse de rapprochement : la moitié pour chaque coque.
                let mut s = Scene::new(HashSet::new(), false);
                s.physics.gravity = Vector::ZERO;
                s.physics.integration_parameters.dt = 1.0 / 60.0 / substeps as f32;
                let a = s.add(
                    &h500,
                    v(-20.0, 0.0, 0.0),
                    tilt,
                    v(speed / 2.0, 0.0, 0.0),
                    Kind::Voxels,
                    false,
                );
                let b = s.add(
                    &h500,
                    v(20.0, 0.4 * k as f32 - 2.0, 1.0),
                    -tilt,
                    v(-speed / 2.0, 0.0, 0.0),
                    Kind::Voxels,
                    false,
                );
                for _ in 0..120 * substeps {
                    s.physics.step();
                }
                if s.physics.bodies[s.bodies[a].handle].translation().x
                    > s.physics.bodies[s.bodies[b].handle].translation().x
                {
                    head += 1;
                }
            }
            line += &format!("  {speed} b/s : sol {floor}/12, de face {head}/12 |");
        }
        println!("{line}");
    }

    println!("\n=== coques de face, détail : contact vu, vitesses, enfoncement ===");
    for speed in [6.0, 24.0, 48.0] {
        for k in 0..12 {
            let tilt = v(0.13 * k as f32, 0.5 * k as f32, 0.07 * k as f32);
            let mut s = Scene::new(HashSet::new(), false);
            s.physics.gravity = Vector::ZERO;
            let a = s.add(
                &h500,
                v(-20.0, 0.0, 0.0),
                tilt,
                v(speed / 2.0, 0.0, 0.0),
                Kind::Voxels,
                false,
            );
            let b = s.add(
                &h500,
                v(20.0, 0.4 * k as f32 - 2.0, 1.0),
                -tilt,
                v(-speed / 2.0, 0.0, 0.0),
                Kind::Voxels,
                false,
            );
            let mut worst = 0;
            let mut touched = false;
            for step in 0..(45.0 / speed * 60.0) as usize + 60 {
                s.physics.step();
                touched |= s
                    .physics
                    .narrow_phase
                    .contact_pairs()
                    .any(|p| p.has_any_active_contact());
                if step % 4 == 0 {
                    worst = worst.max(s.deep_overlaps().1);
                }
            }
            let (pa, pb) = (
                &s.physics.bodies[s.bodies[a].handle],
                &s.physics.bodies[s.bodies[b].handle],
            );
            if pa.translation().x > pb.translation().x {
                println!(
                    "{speed:4} b/s k={k:2} : se sont croisées | contact {touched} | va {:?} vb {:?} | pire enfoncement {worst} | écart y {:.1} z {:.1}",
                    ov(pa.linvel()).round(),
                    ov(pb.linvel()).round(),
                    pa.translation().y - pb.translation().y,
                    pa.translation().z - pb.translation().z
                );
            }
        }
    }

    println!(
        "\n=== glissade sans frottement sur 120 blocs (7 frontières), mesurée après la pose ==="
    );
    for stitch in [false, true] {
        let mut s = Scene::new(flat_ground(80), stitch);
        let i = s.add(&raft, v(-70.0, 0.5, 3.3), zero, zero, Kind::Voxels, false);
        let handle = s.bodies[i].handle;
        s.run(1.0);
        for (_, c) in s.physics.colliders.iter_mut() {
            c.set_friction(0.0);
        }
        s.physics.bodies[handle].set_linvel(rv(v(24.0, 0.0, 0.0)), true);
        let (mut hop, mut spin) = (0.0f32, 0.0f32);
        for _ in 0..300 {
            s.physics.step();
            let body = &s.physics.bodies[handle];
            hop = hop.max(body.linvel().y.abs());
            spin = spin.max(ov(body.angvel()).length());
        }
        let b = &s.physics.bodies[handle];
        println!(
            "cousues {stitch:5} : x {:7.2}, vitesse {:.3}, saut max {hop:.4}, rotation max {spin:.4}",
            b.translation().x,
            ov(b.linvel()).length()
        );
    }

    println!(
        "\n=== retirer des blocs du terrain en place (set_voxel) sous une structure endormie ==="
    );
    let mut s = Scene::new(flat_ground(16), false);
    let i = s.add(&raft, v(8.0, 2.0, 8.0), zero, zero, Kind::Voxels, false);
    s.run(6.0);
    let handles: Vec<ColliderHandle> = s
        .physics
        .colliders
        .iter()
        .filter(|(_, c)| c.parent().is_none())
        .map(|(h, _)| h)
        .collect();
    let t = Instant::now();
    for h in handles {
        let c = &mut s.physics.colliders[h];
        let voxels = c.shape_mut().as_voxels_mut().expect("voxels");
        for x in 0..16 {
            for y in 0..16 {
                for z in 0..16 {
                    voxels.set_voxel(IVector::new(x, y, z), false);
                }
            }
        }
    }
    println!(
        "modification : {:.3} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    s.run(1.0);
    println!(
        "sans réveil : y {:.3}, endormie {}",
        s.physics.bodies[s.bodies[i].handle].translation().y,
        s.sleeping() == 1
    );
    s.physics.wake_up(s.bodies[i].handle, true);
    s.run(1.0);
    println!(
        "après wake_up : y {:.3}",
        s.physics.bodies[s.bodies[i].handle].translation().y
    );

    println!("\n=== masse par bloc : radeau 8 × 1 × 3 dont une moitié pèse 4 ===");
    let long = grid(registry, boxed(8, 1, 3));
    let mut s = Scene::new(HashSet::new(), false);
    let i = s.add(&long, zero, zero, zero, Kind::Voxels, false);
    let (handle, pivot) = (s.bodies[i].handle, s.bodies[i].pivot);
    let total: MassProperties =
        s.bodies[i]
            .cells
            .iter()
            .fold(MassProperties::default(), |sum, c| {
                let density = if c.x >= 4 { 4.0 } else { 1.0 };
                let one = MassProperties::from_cuboid(density, Vector::splat(0.5));
                let at = c.as_vec3() + glam::Vec3::splat(0.5) - pivot;
                sum + one.transform_by(&Pose::from_translation(rv(at)))
            });
    let ch = s.physics.bodies[handle].colliders()[0];
    s.physics.colliders[ch].set_density(0.0);
    s.physics.bodies[handle].set_additional_mass_properties(total, true);
    s.run(0.1);
    let b = &s.physics.bodies[handle];
    println!(
        "masse {:.2} (attendue 60), centre de masse local x {:+.3} (attendu +1,2)",
        b.mass(),
        b.mass_properties().local_mprops.local_com.x
    );
}

fn main() {
    let registry = BlockRegistry::builtin();
    if std::env::args().any(|a| a == "suite") {
        second_pass(&registry);
        return;
    }
    let zero = glam::Vec3::ZERO;
    let v = glam::Vec3::new;

    let h500 = grid(&registry, hull(16, 6, 14));
    let solid = grid(&registry, boxed(16, 16, 16));
    let big_hull = grid(&registry, hull(44, 12, 44));
    println!(
        "coque {} blocs, cube {} blocs, grande coque {} blocs",
        h500.len(),
        solid.len(),
        big_hull.len()
    );

    // Le temps de construire un collisionneur de section pleine (16³).
    let full: Vec<IVector> = boxed(16, 16, 16).map(riv).collect();
    let t = Instant::now();
    for _ in 0..100 {
        std::hint::black_box(Voxels::new(Vector::splat(1.0), &full));
    }
    println!(
        "section de terrain pleine : {:.3} ms à construire",
        t.elapsed().as_secs_f64() * 10.0
    );

    for kind in [Kind::Voxels, Kind::Boxes] {
        let tag = if kind == Kind::Voxels {
            "voxels"
        } else {
            "boîtes"
        };
        println!("\n=== collisionneur : {tag} ===");

        let mut s = Scene::new(flat_ground(80), true);
        for i in 0..10 {
            let p = v(
                (i % 5) as f32 * 24.0 - 48.0,
                6.0,
                (i / 5) as f32 * 24.0 - 12.0,
            );
            s.add(&h500, p, zero, zero, kind, false);
        }
        println!(
            "masse d'une coque : {}",
            s.physics.bodies[s.bodies[0].handle].mass()
        );
        let t = s.run(2.0);
        report("A. 10 coques lâchées à plat, 0-2 s", &s, t);
        let t = s.run(8.0);
        report("A. au repos, 2-10 s", &s, t);

        let mut s = Scene::new(flat_ground(80), true);
        for i in 0..10 {
            let tilt = v(0.35 * (i % 3) as f32, 0.7 * i as f32, 0.25 * (i % 4) as f32);
            s.add(
                &h500,
                v(
                    (i % 2) as f32 * 5.0,
                    14.0 + 17.0 * i as f32,
                    (i % 3) as f32 * 4.0,
                ),
                tilt,
                zero,
                kind,
                false,
            );
        }
        let t = s.run(8.0);
        report("B. 10 coques en tas, penchées, 0-8 s", &s, t);
        let t = s.run(22.0);
        report("B. le tas, 8-30 s", &s, t);

        for (name, g) in [
            ("C. cube plein de 4 096, penché, 20 de haut", &solid),
            ("C. grande coque, penchée", &big_hull),
        ] {
            let mut s = Scene::new(flat_ground(80), true);
            s.add(g, v(0.0, 36.0, 0.0), v(0.3, 0.2, 0.25), zero, kind, false);
            let t = s.run(6.0);
            report(name, &s, t);
            let t = s.run(6.0);
            report("   puis 6-12 s", &s, t);
        }

        for (name, ground, awake) in [
            (
                "D. critère : 10 coques + cube, plat",
                flat_ground(80),
                false,
            ),
            ("D. critère : idem, sol bosselé", rough_ground(80), false),
            (
                "D. pire cas : bosselé, personne ne dort",
                rough_ground(80),
                true,
            ),
        ] {
            let mut s = Scene::new(ground, true);
            for i in 0..10 {
                let p = v(
                    (i % 5) as f32 * 19.0 - 38.0,
                    12.0 + (i % 3) as f32 * 4.0,
                    (i / 5) as f32 * 18.0 - 9.0,
                );
                s.add(
                    &h500,
                    p,
                    v(0.1 * (i % 4) as f32, i as f32, 0.0),
                    zero,
                    kind,
                    false,
                );
            }
            s.add(
                &solid,
                v(0.0, 45.0, 0.0),
                v(0.2, 0.4, 0.1),
                zero,
                kind,
                false,
            );
            if awake {
                s.stay_awake();
            }
            let t = s.run(5.0);
            report(name, &s, t);
            let t = s.run(15.0);
            report("   puis 5-20 s", &s, t);
        }
    }

    println!("\n=== traversées (voxels) : un mur et un sol d'UN bloc d'épaisseur ===");
    let raft = grid(&registry, boxed(4, 1, 3));
    let cube1 = grid(&registry, boxed(1, 1, 1));
    for speed in [24.0, 48.0, 90.0] {
        for ccd in [false, true] {
            for (name, g) in [("1 bloc", &cube1), ("radeau", &raft), ("coque", &h500)] {
                let mut ground = HashSet::new();
                for x in -40..40 {
                    for z in -40..40 {
                        ground.insert(IVec3::new(x, -1, z));
                    }
                }
                for y in 0..30 {
                    for z in -30..30 {
                        ground.insert(IVec3::new(20, y, z));
                    }
                }
                let mut s = Scene::new(ground, true);
                let down = s.add(
                    g,
                    v(-20.0, 12.0, 0.0),
                    v(0.2, 0.0, 0.15),
                    v(0.0, -speed, 0.0),
                    Kind::Voxels,
                    ccd,
                );
                let side = s.add(
                    g,
                    v(6.0, 9.0, 0.0),
                    zero,
                    v(speed, 0.0, 0.0),
                    Kind::Voxels,
                    ccd,
                );
                let t = s.run(4.0);
                let y = s.physics.bodies[s.bodies[down].handle].translation().y;
                let x = s.physics.bodies[s.bodies[side].handle].translation().x;
                println!(
                    "{speed:4} blocs/s ccd {ccd:5} {name:7} : sol {} (y {y:7.2}), mur {} (x {x:7.2}) | pas max {:.2} ms",
                    if y > -1.0 { "tenu    " } else { "TRAVERSÉ" },
                    if x < 21.0 { "tenu    " } else { "TRAVERSÉ" },
                    t.2
                );
            }
        }
        // Deux coques lancées l'une contre l'autre, en apesanteur.
        for ccd in [false, true] {
            let mut s = Scene::new(HashSet::new(), true);
            s.physics.gravity = Vector::ZERO;
            let a = s.add(
                &h500,
                v(-20.0, 0.0, 0.0),
                zero,
                v(speed, 0.0, 0.0),
                Kind::Voxels,
                ccd,
            );
            let b = s.add(
                &h500,
                v(20.0, 1.0, 2.0),
                v(0.0, 0.3, 0.0),
                v(-speed, 0.0, 0.0),
                Kind::Voxels,
                ccd,
            );
            s.run(2.0);
            let xa = s.physics.bodies[s.bodies[a].handle].translation().x;
            let xb = s.physics.bodies[s.bodies[b].handle].translation().x;
            let (_, other) = s.deep_overlaps();
            println!(
                "{speed:4} blocs/s ccd {ccd:5} coque contre coque : {} (x {xa:7.2} / {xb:7.2}, enfoncés {other})",
                if xa < xb { "arrêtées" } else { "TRAVERSÉES" }
            );
        }
    }

    println!("\n=== glissade sur les frontières de sections (arêtes internes) ===");
    for stitch in [false, true] {
        for kind in [Kind::Voxels, Kind::Boxes] {
            let mut s = Scene::new(flat_ground(80), stitch);
            let i = s.add(
                &raft,
                v(-60.0, 0.55, 3.3),
                zero,
                v(30.0, 0.0, 0.0),
                kind,
                false,
            );
            let handle = s.bodies[i].handle;
            let (mut hop, mut tilt) = (0.0f32, 0.0f32);
            for _ in 0..240 {
                s.physics.step();
                let body = &s.physics.bodies[handle];
                hop = hop.max(body.linvel().y.abs());
                tilt = tilt.max(ov(body.angvel()).length());
            }
            println!(
                "sections cousues {stitch:5}, {} : parcouru {:6.2} blocs, saut max {hop:.3}, rotation parasite max {tilt:.3}",
                if kind == Kind::Voxels {
                    "voxels"
                } else {
                    "boîtes"
                },
                s.physics.bodies[handle].translation().x + 60.0
            );
        }
    }

    println!("\n=== modifier le terrain sous une structure endormie ===");
    let mut s = Scene::new(flat_ground(16), true);
    let i = s.add(&raft, v(4.0, 2.0, 4.0), zero, zero, Kind::Voxels, false);
    s.run(6.0);
    println!(
        "avant : endormis {}/1, y {:.3}",
        s.sleeping(),
        s.physics.bodies[s.bodies[i].handle].translation().y
    );
    let handles: Vec<ColliderHandle> = s
        .physics
        .colliders
        .iter()
        .filter(|(_, c)| c.parent().is_none())
        .map(|(h, _)| h)
        .collect();
    for h in handles {
        s.physics.remove_collider(h);
    }
    s.run(1.0);
    println!(
        "sol retiré, 1 s après : y {:.3} (endormis {}/1)",
        s.physics.bodies[s.bodies[i].handle].translation().y,
        s.sleeping()
    );
}
