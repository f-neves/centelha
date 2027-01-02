//! O clique por raio, em Rust (pesquisa 13, §5): sem `readPixels`, síncrono, testável sem navegador.
//!
//! O raio sai da câmera pelo ponto da tela e acerta, do mais perto para o mais longe, um cartão (o plano dele,
//! que passa pelo pé), um muro (caixa) ou o chão (o plano de cada região). O muro só
//! barra: clicar nele não escolhe nada atrás. O ponto do chão sai em centímetros inteiros, que é o que o motor
//! recebe nas próximas fatias.

use crate::camera::Ray;
use crate::math::Vec3;
use crate::perch::{Card, Eye};
use crate::scene::{Region, Scene, Thing, Wall};

/// O que o raio acertou primeiro.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    /// O cartão da peça de índice `usize`.
    Piece(usize),
    /// O muro de índice `usize` em `Scene::walls`, como desenhado (a porta aberta é a folha): só a porta faz
    /// algo com o clique (G015).
    Wall(usize),
    /// O objeto de índice `usize` em `Scene::things`. O que está em pedaços não tapa o chão.
    Thing(usize),
    /// O chão, no ponto `(x, z)` em centímetros inteiros, na altura `y` (metros).
    Floor { x_cm: i32, z_cm: i32, y: f32 },
}

/// A distância ao longo do raio até o cartão da peça, se acertar dentro dele.
pub fn ray_card(ray: &Ray, card: Card, width: f32, height: f32) -> Option<f32> {
    let n = card.right.cross(card.up);
    let denom = ray.dir.dot(n);
    if denom.abs() < 1e-6 {
        return None;
    }
    let t = (card.base - ray.origin).dot(n) / denom;
    if t <= 0.0 {
        return None;
    }
    let h = ray.at(t) - card.base;
    let (x, y) = (h.dot(card.right), h.dot(card.up));
    (x.abs() <= width * 0.5 && (0.0..=height).contains(&y)).then_some(t)
}

/// A distância até a caixa do muro (teste das três faixas, no sistema do muro).
pub fn ray_wall(ray: &Ray, w: &Wall) -> Option<f32> {
    let (dx, dz) = (w.b.0 - w.a.0, w.b.1 - w.a.1);
    let len = crate::math::sqrt(dx * dx + dz * dz);
    if len <= 0.0 {
        return None;
    }
    let u = Vec3::new(dx / len, 0.0, dz / len);
    let v = Vec3::new(-u.z, 0.0, u.x);
    let up = Vec3::new(0.0, 1.0, 0.0);
    let o = ray.origin - Vec3::new(w.a.0, w.base, w.a.1);
    let half = w.thickness * 0.5;
    let axes = [(u, 0.0, len), (up, 0.0, w.height), (v, -half, half)];
    let (mut t0, mut t1) = (0.0f32, f32::INFINITY);
    for (axis, lo, hi) in axes {
        let (p, d) = (o.dot(axis), ray.dir.dot(axis));
        if d.abs() < 1e-9 {
            if p < lo || p > hi {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo - p) / d, (hi - p) / d);
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        t0 = t0.max(a);
        t1 = t1.min(b);
        if t0 > t1 {
            return None;
        }
    }
    (t0 > 0.0).then_some(t0)
}

/// O dobro da área do contorno, com o sinal da volta dele.
fn twice_area(outline: &[(f32, f32)]) -> f32 {
    let sides = outline.iter().zip(outline.iter().cycle().skip(1));
    sides.map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum()
}

/// Se o ponto está dentro do contorno convexo, em qualquer volta.
pub fn covers(outline: &[(f32, f32)], (x, z): (f32, f32)) -> bool {
    let turn = twice_area(outline);
    let mut sides = outline.iter().zip(outline.iter().cycle().skip(1));
    turn != 0.0
        && sides.all(|(a, b)| ((b.0 - a.0) * (z - a.1) - (b.1 - a.1) * (x - a.0)) * turn >= 0.0)
}

/// A distância até o objeto: o raio cortado pela altura e por cada lado do contorno convexo.
pub fn ray_thing(ray: &Ray, t: &Thing) -> Option<f32> {
    let turn = if twice_area(&t.outline) < 0.0 {
        -1.0
    } else {
        1.0
    };
    let (mut t0, mut t1) = (0.0f32, f32::INFINITY);
    // dentro é onde `at + speed · t` não é negativo
    let mut cut = |at: f32, speed: f32| {
        if speed.abs() < 1e-9 {
            return at >= 0.0;
        }
        let hit = -at / speed;
        if speed > 0.0 {
            t0 = t0.max(hit);
        } else {
            t1 = t1.min(hit);
        }
        t0 <= t1
    };
    let (o, d) = (ray.origin, ray.dir);
    let mut sides = t.outline.iter().zip(t.outline.iter().cycle().skip(1));
    let inside = cut(o.y - t.base, d.y)
        && cut(t.top - o.y, -d.y)
        && sides.all(|(a, b)| {
            let (x, z) = ((b.0 - a.0) * turn, (b.1 - a.1) * turn);
            cut(x * (o.z - a.1) - z * (o.x - a.0), x * d.z - z * d.x)
        });
    (inside && t0 > 0.0).then_some(t0)
}

/// A distância até o plano da região, se o ponto cair dentro dela.
pub fn ray_region(ray: &Ray, r: &Region) -> Option<f32> {
    let (sx, sz) = r.gradient();
    // O plano: y - sx·x - sz·z = c.
    let n = Vec3::new(-sx, 1.0, -sz);
    let c = r.h0 - sx * r.x0 - sz * r.z0;
    let denom = ray.dir.dot(n);
    if denom.abs() < 1e-9 {
        return None;
    }
    let t = (c - ray.origin.dot(n)) / denom;
    if t <= 0.0 {
        return None;
    }
    let p = ray.at(t);
    r.contains(p.x, p.z).then_some(t)
}

/// O maior valor, em cm, que uma coordenada do motor aceita (`Point::new`, ±32 767).
pub const CM_LIMIT: i32 = 32_767;

/// Metros para centímetros inteiros, no centímetro mais perto (meio cm para longe do zero, sem truncar:
/// daqui para frente, só o motor decide). Fora de ±[`CM_LIMIT`] (ou NaN), nada: o clique não vira ordem.
pub fn to_cm(m: f32) -> Option<i32> {
    let cm = libm::roundf(m * 100.0);
    (cm.abs() <= CM_LIMIT as f32).then_some(cm as i32)
}

/// O que o raio acerta primeiro na cena. `eye` é de onde se olha (o giro dos cartões).
pub fn pick(scene: &Scene, ray: &Ray, eye: Eye) -> Option<Hit> {
    let mut best: Option<(f32, Hit)> = None;
    let mut take = |t: Option<f32>, hit: Hit| {
        if let Some(t) = t
            && best.is_none_or(|(b, _)| t < b)
        {
            best = Some((t, hit));
        }
    };
    for (i, p) in scene.pieces.iter().enumerate() {
        take(ray_card(ray, p.card(eye), p.width, p.height), Hit::Piece(i));
    }
    for i in 0..scene.walls.len() {
        if let Some(w) = scene.drawn_wall(i) {
            take(ray_wall(ray, &w), Hit::Wall(i));
        }
    }
    for (i, t) in scene.things.iter().enumerate().filter(|(_, t)| !t.broken) {
        take(ray_thing(ray, t), Hit::Thing(i));
    }
    for r in &scene.regions {
        if let Some(t) = ray_region(ray, r) {
            let p = ray.at(t);
            if let (Some(x_cm), Some(z_cm)) = (to_cm(p.x), to_cm(p.z)) {
                take(Some(t), Hit::Floor { x_cm, z_cm, y: p.y });
            }
        }
    }
    best.map(|(_, h)| h)
}

/// O que se acha quando se escolhe um lugar na parede: a peça ou o muro, contada a parte dele que subiu ([`Scene::raised`]), com o ponto do
/// muro. Nada, se o raio não bate em nenhum dos dois.
#[cfg(feature = "mesa")]
pub fn pick_wall(scene: &Scene, ray: &Ray, eye: Eye) -> Option<(Hit, Vec3)> {
    let pieces = scene.pieces.iter().enumerate();
    let pieces = pieces.filter_map(|(i, p)| {
        Some((
            ray_card(ray, p.card(eye), p.width, p.height)?,
            Hit::Piece(i),
        ))
    });
    let walls =
        (0..scene.walls.len()).filter_map(|i| Some((wall_at(scene, ray, i)?, Hit::Wall(i))));
    let (t, hit) = pieces.chain(walls).min_by(|a, b| a.0.total_cmp(&b.0))?;
    Some((hit, ray.at(t)))
}

/// A distância até o muro `i`, contada a parte que subiu.
#[cfg(feature = "mesa")]
pub fn wall_at(scene: &Scene, ray: &Ray, i: usize) -> Option<f32> {
    let parts = [scene.drawn_wall(i), scene.risen(i)];
    let hits = parts.iter().flatten().filter_map(|w| ray_wall(ray, w));
    hits.min_by(f32::total_cmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Camera;
    use crate::scene::{Art, fixed, height_at};

    fn scene() -> Scene {
        let arts: Vec<Art> = (0..60)
            .map(|i| Art {
                name: format!("c{i}"),
                width: 600,
                height: 400,
            })
            .collect();
        fixed(30, &arts)
    }

    fn camera_on(target: Vec3) -> Camera {
        let mut c = Camera::new(30.0, 20.0, 1.5);
        c.target = target;
        c.distance = 10.0;
        c
    }

    #[test]
    fn the_ray_through_a_card_picks_its_piece() {
        let s = scene();
        for (i, p) in s.pieces.iter().enumerate().take(10) {
            let mid = p.pos + Vec3::new(0.0, p.height * 0.5, 0.0);
            let c = camera_on(mid);
            let r = c.ray(0.0, 0.0);
            let hit = r.and_then(|r| pick(&s, &r, c.sight()));
            // Outra peça ou um muro podem ficar na frente; mas, se o centro acerta uma peça, é esta.
            if let Some(Hit::Piece(j)) = hit {
                assert_eq!(i, j, "o centro da tela sobre a peça {i} escolheu a {j}");
            }
        }
        // A primeira peça, no meio da sala, é vista de cima sem nada na frente.
        let p = &s.pieces[0];
        let c = camera_on(p.pos + Vec3::new(0.0, p.height * 0.5, 0.0));
        let hit = c.ray(0.0, 0.0).and_then(|r| pick(&s, &r, c.sight()));
        assert_eq!(hit, Some(Hit::Piece(0)));
    }

    #[test]
    fn the_floor_point_is_rounded_to_cm_and_has_the_ramp_height() {
        let mut s = scene();
        // Sem peças: só o chão da rampa no meio da tela.
        s.pieces.clear();
        let target = Vec3::new(16.5, height_at(&s.regions, 16.5, 6.0), 6.0);
        let c = camera_on(target);
        let hit = c.ray(0.0, 0.0).and_then(|r| pick(&s, &r, c.sight()));
        let Some(Hit::Floor { x_cm, z_cm, y }) = hit else {
            return assert!(matches!(hit, Some(Hit::Floor { .. })), "{hit:?}");
        };
        assert!(
            (x_cm - 1650).abs() <= 1 && (z_cm - 600).abs() <= 1,
            "{x_cm}, {z_cm}"
        );
        assert!((y - 0.75).abs() < 0.02, "altura {y}");
    }

    #[test]
    fn a_wall_blocks_what_is_behind() {
        let w = Wall {
            a: (0.0, 0.0),
            b: (4.0, 0.0),
            base: 0.0,
            height: 2.0,
            thickness: 0.2,
            hides: true,
            heights_cm: None,
        };
        let r = Ray {
            origin: Vec3::new(2.0, 1.0, 5.0),
            dir: Vec3::new(0.0, 0.0, -1.0),
        };
        let t = ray_wall(&r, &w);
        assert!(t.is_some_and(|t| (t - 4.9).abs() < 1e-4), "{t:?}");
        let over = Ray {
            origin: Vec3::new(2.0, 2.5, 5.0),
            dir: Vec3::new(0.0, 0.0, -1.0),
        };
        assert_eq!(ray_wall(&over, &w), None);
    }

    #[test]
    fn to_cm_rounds_to_the_nearest_cm_and_refuses_outside_the_engine_range() {
        assert_eq!(to_cm(1.234), Some(123));
        assert_eq!(to_cm(1.236), Some(124));
        assert_eq!(to_cm(0.125), Some(13));
        assert_eq!(to_cm(-0.125), Some(-13));
        assert_eq!(to_cm(327.67), Some(32_767));
        assert_eq!(to_cm(-327.67), Some(-32_767));
        assert_eq!(to_cm(327.68), None);
        assert_eq!(to_cm(-400.0), None);
        assert_eq!(to_cm(f32::NAN), None);
    }
}
