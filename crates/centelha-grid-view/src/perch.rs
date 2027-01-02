//! Quem está na parede ou no teto, no desenho (ADR 0024, fatia 5): onde a base encosta, para onde o corpo sai e para onde a peça
//! olha. As duas telas dizem o apoio do mesmo jeito ([`Grip`]), com as pontas do muro no mapa que cada uma tem. A peça no chão não
//! passa por aqui, e se desenha como sempre.

use centelha_grid::board::Face;
use centelha_grid::geometry::Dir;
use centelha_grid::map::Map;

use crate::math::{Vec3, sqrt};
use crate::scene::{Piece, Scene};

/// Em que a peça se apoia, em centímetros do mapa de quem olha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    /// Numa parede: as pontas do muro, a altura do centro da base e para onde a peça olha no plano dela, ao longo do muro (da primeira
    /// ponta à segunda) e para cima. O lado é o do lugar da peça.
    Wall {
        ends: [(i32, i32); 2],
        z: i32,
        look: (i32, i32),
    },
    /// No teto, a esta altura.
    Ceiling { z: i32 },
}

/// Uma peça fora do chão, em metros.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Perch {
    /// O centro da base, na face da parede ou no teto.
    pub at: Vec3,
    /// Dos pés à cabeça, com comprimento 1: para fora da parede, ou para baixo.
    pub out: Vec3,
    /// A frente no plano do apoio, com comprimento 1, nos eixos do anel ([`Perch::axes`]).
    pub face: (f32, f32),
    /// A altura do chão embaixo dela, onde ela cai.
    pub floor: f32,
    pub rest: Rest,
}

/// O apoio nas contas do motor, em centímetros.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rest {
    /// A altura dos pés.
    pub z: i32,
    /// O teto em cima dela, no mapa de quem olha.
    pub ceiling: Option<i32>,
    /// Na parede: a direção do muro, a face em que ela está e para onde olha no plano dela.
    pub wall: Option<(Dir, Face, Dir)>,
}

/// O cartão de uma peça como a câmera o vê: o meio da borda dos pés, a direita e dos pés à cabeça.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Card {
    pub base: Vec3,
    pub right: Vec3,
    pub up: Vec3,
}

/// De onde se olha: o olho e a direita da câmera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eye {
    pub at: Vec3,
    pub right: Vec3,
}

const UP: Vec3 = Vec3::new(0.0, 1.0, 0.0);

impl Perch {
    /// Os dois eixos do anel no plano do apoio: no teto, os do chão; na parede, ao longo dela e para cima. O `RING_VS` faz a mesma
    /// conta.
    pub fn axes(&self) -> (Vec3, Vec3) {
        if self.out.y < -0.5 {
            (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0))
        } else {
            (Vec3::new(-self.out.z, 0.0, self.out.x), UP)
        }
    }

    /// O cartão gira em volta do corpo até ficar de frente para o olho, e não entra no chão. O `CARD_VS` faz a mesma conta.
    fn card(&self, eye: Eye, width: f32) -> Card {
        let side = self.out.cross(eye.at - self.at);
        let long = side.length();
        // olhado bem de frente, qualquer giro serve
        let right = if long > 0.01 {
            side * (1.0 / long)
        } else {
            eye.right
        };
        let low = self.floor + 0.5 * width * right.y.abs();
        Card {
            base: Vec3::new(self.at.x, self.at.y.max(low), self.at.z),
            right,
            up: self.out,
        }
    }

    fn on_wall(&self) -> bool {
        self.out.y > -0.5
    }

    /// Quanto a base está acima do chão embaixo dela, em cm.
    fn rise(&self) -> i32 {
        libm::roundf((self.at.y - self.floor) * 100.0) as i32
    }

    /// O que os rótulos dizem: o inteiro ("na parede, a 1,5 m do chão") e o curto ("parede 1,5 m").
    pub fn note(&self) -> [String; 2] {
        note(self.on_wall(), self.rise())
    }
}

/// O que se diz de um apoio a `rise` cm do chão ([`Perch::note`]).
pub fn note(wall: bool, rise: i32) -> [String; 2] {
    let m = crate::num::comma(f64::from(rise) / 100.0, 2);
    let m = m.trim_end_matches('0').trim_end_matches(',');
    if wall {
        [
            format!("na parede, a {m} m do chão"),
            format!("parede {m} m"),
        ]
    } else {
        [format!("no teto, a {m} m do chão"), format!("teto {m} m")]
    }
}

impl Piece {
    /// O cartão dela para quem olha de `eye`.
    pub fn card(&self, eye: Eye) -> Card {
        match &self.perch {
            Some(p) => p.card(eye, self.width),
            None => Card {
                base: self.pos,
                right: eye.right,
                up: UP,
            },
        }
    }

    /// O meio do cartão.
    pub fn middle(&self, eye: Eye) -> Vec3 {
        let c = self.card(eye);
        c.base + c.up * (self.height * 0.5)
    }
}

/// O apoio em metros, da peça de raio `radius` que cai em `foot`. Nada, se o muro não tem comprimento ou a peça está no eixo dele.
fn perched(
    support: Grip,
    (foot, cm): (Vec3, (i32, i32)),
    radius: i32,
    facing: (f32, f32),
) -> Option<Perch> {
    let m = |cm: i32| cm as f32 / 100.0;
    Some(match support {
        Grip::Ceiling { z } => Perch {
            at: Vec3::new(foot.x, m(z), foot.z),
            out: -UP,
            face: facing,
            floor: foot.y,
            rest: Rest {
                z,
                ceiling: Some(z),
                wall: None,
            },
        },
        Grip::Wall {
            ends: [a, b],
            z,
            look,
        } => {
            let along = Vec3::new(m(b.0) - m(a.0), 0.0, m(b.1) - m(a.1)).normalize();
            let from = foot - Vec3::new(m(a.0), foot.y, m(a.1));
            let out = (from - along * from.dot(along)).normalize();
            if along.length() < 0.5 || out.length() < 0.5 {
                return None;
            }
            let (x, y) = (look.0 as f32, look.1 as f32);
            let long = sqrt(x * x + y * y).max(1.0);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let apart = |d: i32, q: i32, a: i32| i64::from(d) * i64::from(q - a);
            let face = if apart(dx, cm.1, a.1) > apart(dy, cm.0, a.0) {
                Face::Right
            } else {
                Face::Left
            };
            let wall = (Dir::new(dx, dy).ok()?, face, Dir::new(look.0, look.1).ok()?);
            let mut p = Perch {
                at: Vec3::new(foot.x, m(z), foot.z) - out * m(radius),
                out,
                face: (0.0, 1.0),
                floor: foot.y,
                rest: Rest {
                    z,
                    ceiling: None,
                    wall: Some(wall),
                },
            };
            // o eixo do anel pode ir da segunda ponta à primeira
            let way = if p.axes().0.dot(along) < 0.0 {
                -1.0
            } else {
                1.0
            };
            p.face = (way * x / long, y / long);
            p
        }
    })
}

/// Põe a peça `i` da cena no apoio. O muro sem topo, que a tela desenha baixo, sobe enquanto alguém está nele, até o teto ou, sem
/// teto no mapa de quem olha, até ela: ninguém fica no ar.
pub fn settle(scene: &mut Scene, map: &Map, i: usize, support: Grip) {
    let Some(p) = scene.pieces.get_mut(i) else {
        return;
    };
    let Some(mut perch) = perched(support, (p.pos, p.cm), p.pass_radius(), p.facing_xz()) else {
        return;
    };
    let ceiling = crate::board::point(p.cm).and_then(|at| map.ceiling_at(at));
    if perch.on_wall() {
        perch.rest.ceiling = ceiling;
    }
    // num teto muito baixo, o cartão encolhe para não entrar no chão
    if !perch.on_wall() {
        let k = ((perch.at.y - perch.floor) / p.height).clamp(0.3, 1.0);
        (p.width, p.height) = (p.width * k, p.height * k);
    }
    p.perch = Some(perch);
    let Grip::Wall { ends: [a, b], .. } = support else {
        return;
    };
    let top = ceiling.map_or(perch.at.y, |z| perch.at.y.max(z as f32 / 100.0));
    let same = |w: &centelha_grid::path::Wall| {
        (w.a().x(), w.a().y()) == a
            && (w.b().x(), w.b().y()) == b
            && w.heights().is_none_or(|(_, top)| top == i32::MAX)
    };
    scene.raised.resize(scene.walls.len(), 0.0);
    let walls = scene.walls.iter().zip(&mut scene.raised);
    for ((w, up), _) in walls.zip(map.walls()).filter(|(_, w)| same(w)) {
        *up = up.max(top - w.base - w.height);
    }
}

#[cfg(test)]
#[cfg(feature = "mesa")]
pub(crate) mod tests {
    use centelha_grid::board::{Board, Climbing, Event, EventKind, Face, Hold, Owner, apply, foot};
    use centelha_grid::clock::{Mode, Pace};
    use centelha_grid::{Dir, Point};

    use super::*;
    use crate::camera::{Camera, radians};
    use crate::mesh::{INSTANCE, RINGS, cards, outlines, rings};
    use crate::pick::{Hit, pick, ray_card};

    /// Uma sala com teto de 3 m e três muros: um sem topo, um com topo e um torto, escrito da direita para a esquerda.
    pub(crate) const MAP: &str = r#"{"version": 7, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1200, "altura": 1000,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1200, 0], [1200, 1000], [0, 1000]], "teto": 300}], "beiras": [], "muros": [
        {"de": [200, 400], "ate": [600, 400], "espessura": 20, "tapa": true},
        {"de": [100, 700], "ate": [400, 700], "espessura": 20, "tapa": true, "topo": 180},
        {"de": [1000, 800], "ate": [700, 400], "espessura": 20, "tapa": true}]}"#;
    const R: i32 = 60;

    pub(crate) fn map() -> Map {
        Map::from_json(MAP).unwrap()
    }

    pub(crate) fn body(pos: Point, radius: i32) -> centelha_grid::board::Piece {
        let side = u32::from(radius == R);
        centelha_grid::board::Piece {
            pos,
            facing: Dir::new(0, 1).unwrap(),
            side,
            owner: if side == 1 {
                Owner::Master
            } else {
                Owner::Player(7)
            },
            radius,
            standing: true,
            key: None,
            reach: 100,
            overhead_lift: 10,
            height: if side == 1 { 40 } else { 170 },
            swarm: None,
            support: centelha_grid::ground::Support::Biped,
            pace: Pace {
                movement_cm: 300,
                dash_cm: 600,
                run_cm: 900,
            },
        }
    }

    pub(crate) fn on(
        m: &Map,
        wall: usize,
        face: Face,
        along: i32,
        z: i32,
        look: (i32, i32),
    ) -> (Point, Hold) {
        let at = foot(&m.walls()[wall], face, along, R).unwrap();
        let facing = Dir::new(look.0, look.1).unwrap();
        let hold = Hold::Wall {
            wall,
            face,
            along,
            z,
            facing,
        };
        (at, hold)
    }

    /// Uma pessoa, a 1, e uma aranha em cada apoio, da 2 em diante. Sem `climb`, todas no chão.
    pub(crate) fn board(m: &Map, holds: &[(Point, Hold)], climb: bool) -> Board {
        let mut b = Board::new(m, Mode::Pgr);
        let mut go = |kind: EventKind| {
            let e = Event {
                v: kind.version(),
                seq: b.seq() + 1,
                kind,
            };
            apply(&mut b, m, &e).unwrap();
        };
        let climbing = Some(Climbing {
            pace: Pace {
                movement_cm: 200,
                dash_cm: 0,
                run_cm: 0,
            },
            ceiling: true,
        });
        go(EventKind::Placed {
            piece: 1,
            body: body(Point::new(900, 200).unwrap(), 25),
            hp: None,
            climbing: None,
        });
        for (piece, &(at, hold)) in (2..).zip(holds) {
            go(EventKind::Placed {
                piece,
                body: body(at, R),
                hp: None,
                climbing,
            });
            if climb {
                go(EventKind::Repositioned {
                    piece,
                    to: at,
                    hold: Some(hold),
                });
            }
        }
        b
    }

    pub(crate) fn everywhere(m: &Map) -> Vec<(Point, Hold)> {
        vec![
            on(m, 0, Face::Left, 200, 150, (1, 1)),
            on(m, 0, Face::Right, 90, 30, (0, 1)),
            on(m, 1, Face::Right, 150, 120, (-1, 0)),
            on(m, 2, Face::Left, 250, 200, (3, 4)),
            on(m, 2, Face::Right, 250, 100, (1, 0)),
            (Point::new(900, 250).unwrap(), Hold::Ceiling { z: 300 }),
        ]
    }

    fn scene(climb: bool) -> Scene {
        let m = map();
        let b = board(&m, &everywhere(&m), climb);
        crate::combat::scene_of(&b, (&m, None), &|id| id.to_string(), &[]).0
    }

    fn cameras(at: Vec3) -> Vec<Camera> {
        let mut out = Vec::new();
        for pitch in [20.0, 35.0, 50.0, 75.0] {
            for turn in 0..16_u8 {
                let mut c = Camera::new(12.0, 10.0, 1.6);
                let yaw = f32::from(turn) * core::f32::consts::PI / 8.0 + 0.01;
                c.restore(at.x, at.z, yaw, radians(pitch), 10.0);
                out.push(c);
            }
        }
        out
    }

    fn near(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 0.02
    }

    #[test]
    fn the_feet_are_on_the_wall_and_on_the_ceiling() {
        let s = scene(true);
        let p = |i: usize| s.pieces[i].perch.unwrap();
        assert_eq!(s.pieces[0].perch, None);
        // na face de cada lado do muro, a 10 cm do eixo, com a cabeça para fora
        assert!(
            near(p(1).at, Vec3::new(4.0, 1.5, 3.9)) && near(p(1).out, Vec3::new(0.0, 0.0, -1.0))
        );
        assert!(
            near(p(2).at, Vec3::new(2.9, 0.3, 4.1)) && near(p(2).out, Vec3::new(0.0, 0.0, 1.0))
        );
        for q in [p(4), p(5)] {
            let middle = Vec3::new(8.5, q.at.y, 6.0);
            assert!(near(q.at, middle + q.out * 0.1) && (q.out.length() - 1.0).abs() < 1e-3);
        }
        assert!(near(p(4).out, -p(5).out));
        assert!(near(p(6).at, Vec3::new(9.0, 3.0, 2.5)) && p(6).out == Vec3::new(0.0, -1.0, 0.0));
        // e onde cada uma cai é no chão
        assert!(s.pieces.iter().all(|p| p.pos.y == 0.0));
    }

    /// A frente do anel aponta, no mundo, para onde o apoio diz: ao longo do muro, da primeira ponta à segunda, e para cima.
    #[test]
    fn it_looks_where_the_hold_says() {
        let s = scene(true);
        let m = map();
        for (i, (_, hold)) in (1..).zip(everywhere(&m)) {
            let p = s.pieces[i].perch.unwrap();
            let (u, v) = p.axes();
            let front = u * p.face.0 + v * p.face.1;
            let want = match hold {
                Hold::Ceiling { .. } => Vec3::new(0.0, 0.0, 1.0),
                Hold::Wall { wall, facing, .. } => {
                    let (a, b) = (m.walls()[wall].a(), m.walls()[wall].b());
                    let along = Vec3::new((b.x() - a.x()) as f32, 0.0, (b.y() - a.y()) as f32);
                    let (x, y) = facing.components();
                    (along.normalize() * x as f32 + UP * y as f32).normalize()
                }
            };
            assert!(near(front, want), "{i}: {front:?} {want:?}");
            assert!(u.dot(p.out).abs() < 1e-3 && v.dot(p.out).abs() < 1e-3);
        }
    }

    #[test]
    fn the_labels_say_how_high() {
        let s = scene(true);
        let note = |i: usize| s.pieces[i].perch.unwrap().note();
        assert_eq!(note(1), ["na parede, a 1,5 m do chão", "parede 1,5 m"]);
        assert_eq!(note(2)[1], "parede 0,3 m");
        assert_eq!(note(6), ["no teto, a 3 m do chão", "teto 3 m"]);
    }

    /// De qualquer câmera o cartão não entra no chão, tem os pés no apoio, e o clique o acha onde ele se vê, e só ali.
    #[test]
    fn the_click_finds_the_body_where_it_shows() {
        let s = scene(true);
        let mut free = 0;
        for (i, p) in s.pieces.iter().enumerate() {
            for c in cameras(p.pos) {
                let (eye, k) = (c.sight(), p.card(c.sight()));
                assert!((k.right.length() - 1.0).abs() < 1e-3 && k.right.dot(k.up).abs() < 1e-3);
                let half = k.right * (p.width * 0.5);
                let low = [-half, half, k.up * p.height - half, k.up * p.height + half];
                assert!(low.iter().all(|&q| (k.base + q).y > -1e-3), "{i}");
                let spot =
                    |x: f32, y: f32| k.base + k.right * (x * p.width) + k.up * (y * p.height);
                let hit = |at: Vec3| {
                    let (x, y) = c.project(at).unwrap();
                    let ray = c.ray(x, y).unwrap();
                    (ray_card(&ray, k, p.width, p.height), pick(&s, &ray, eye))
                };
                for (x, y) in [(0.0, 0.5), (-0.45, 0.05), (0.45, 0.95)] {
                    let (on, first) = hit(spot(x, y));
                    assert!(on.is_some(), "{i}");
                    free += usize::from(first == Some(Hit::Piece(i)));
                }
                for (x, y) in [(0.55, 0.5), (-0.55, 0.5), (0.0, 1.05), (0.0, -0.05)] {
                    assert!(hit(spot(x, y)).0.is_none(), "{i}");
                }
            }
            // o lugar em que ela cai não é ela
            assert_eq!(
                s.near((p.cm.0, p.cm.1)) == Some(Hit::Piece(i)),
                p.perch.is_none()
            );
        }
        // o resto está atrás de um muro ou de outra peça
        assert!(free > 700, "{free} de {}", 7 * 64 * 3);
    }

    /// Sem ninguém fora do chão, o que vai para a placa de vídeo é o de antes, com zeros no fim de cada instância.
    #[test]
    fn on_the_floor_nothing_changes() {
        let (floor, up) = (scene(false), scene(true));
        assert!(floor.pieces.iter().all(|p| p.perch.is_none()));
        assert_eq!(floor.pieces[0], up.pieces[0]);
        let n = floor.pieces.len();
        let mut floor = floor;
        floor.selected = Some(1);
        for b in [
            cards(&floor, &|_| true),
            outlines(&floor),
            rings(&floor, Some((2, 1)), &[3; 7]),
        ] {
            assert!(
                b.0.chunks(INSTANCE)
                    .all(|c| c[32..].iter().all(|&v| v == 0))
            );
        }
        let old = |p: &Piece| [p.pos.x, p.pos.y, p.pos.z, p.width, p.height].map(f32::to_le_bytes);
        let b = cards(&floor, &|_| true);
        for (p, c) in floor.pieces.iter().zip(b.0.chunks(INSTANCE)) {
            assert_eq!(c[..20], old(p).concat());
        }
        assert_eq!(rings(&floor, None, &[]).len(), n * INSTANCE);
        assert_eq!(rings(&up, None, &[]).len(), (1 + 6 * RINGS) * INSTANCE);
        // e fora dele, o cartão e o anel saem do apoio, com a sombra antes, onde ela cai
        let at = |p: Vec3| [p.x, p.y, p.z].map(f32::to_le_bytes).concat();
        let perch = up.pieces[1].perch.unwrap();
        let (card, ring) = (cards(&up, &|_| true), rings(&up, None, &[]));
        assert_eq!(card.0[INSTANCE..][..12], at(perch.at));
        assert_eq!(card.0[INSTANCE + 32..][..12], at(perch.out));
        assert_eq!(ring.0[INSTANCE..][..12], at(up.pieces[1].pos));
        assert_eq!(ring.0[3 * INSTANCE..][..12], at(perch.at));
    }

    /// O muro sem topo sobe até o teto só com alguém nele; o que tem topo fica como está.
    #[test]
    fn the_wall_goes_up_with_the_climber() {
        let tall = |s: &Scene| {
            let up = |i| s.risen(i).map_or(0.0, |w| w.height);
            let walls = s.walls.iter().enumerate();
            walls.map(|(i, w)| w.height + up(i)).collect::<Vec<_>>()
        };
        assert_eq!(tall(&scene(true)), [3.0, 1.8, 3.0]);
        // o que subiu é outra caixa, em cima da de sempre, que não muda
        assert!(
            scene(true)
                .walls
                .iter()
                .zip(&scene(false).walls)
                .all(|(a, b)| a == b)
        );
        let boxes = |up| crate::mesh::walls(&scene(up)).1;
        assert_eq!(boxes(true), boxes(false) + 2 * 30);
        let low = tall(&scene(false));
        assert!(low[0] < 3.0 && low[1] == 1.8 && low[2] < 3.0);
    }

    /// Num teto baixo, o cartão encolhe e não entra no chão.
    #[test]
    fn under_a_low_ceiling_the_card_shrinks() {
        let m = Map::from_json(&MAP.replace("\"teto\": 300", "\"teto\": 90")).unwrap();
        let hold = (Point::new(900, 250).unwrap(), Hold::Ceiling { z: 90 });
        let s = crate::combat::scene_of(
            &board(&m, &[hold], true),
            (&m, None),
            &|_| String::new(),
            &[],
        )
        .0;
        assert!(s.pieces[1].height <= 0.9 && s.pieces[0].height > 1.0);
    }

    /// Na tela do jogador o apoio vem com as pontas do muro no mapa dele, que tem outros números e junta a porta secreta ao muro. O
    /// desenho é o do Mestre.
    #[cfg(feature = "jogador")]
    #[test]
    fn the_player_sees_it_as_the_master_does() {
        use centelha_grid::board::view::{Audience, Memory, project_with};
        use centelha_grid::board::wire;
        let secret = r#""muros": [{"de": [600, 400], "ate": [700, 400], "espessura": 20, "tipo": "porta", "estado": "fechada",
            "secreta": true, "quem_abre": "mestre"},"#;
        let m = Map::from_json(&MAP.replace("\"muros\": [", secret)).unwrap();
        let holds = [
            on(&m, 1, Face::Left, 300, 250, (1, 1)),
            (Point::new(900, 250).unwrap(), Hold::Ceiling { z: 300 }),
        ];
        let b = board(&m, &holds, true);
        let (master, _) = crate::combat::scene_of(&b, (&m, None), &|_| String::new(), &[]);
        let sent = project_with(&b, &m, Audience::Players, Memory::Floor);
        let (known, _) = centelha_grid::door::Doors::new(&m).players_map(&m);
        let seat = crate::player::Seat::open(
            &wire::view_to_json(&sent).unwrap(),
            &wire::view_hash_text(&sent),
            &known.without_floor().players_text(),
            Some(7),
            Vec::new(),
        )
        .unwrap();
        let (scene, ids) = seat.scene(&[]);
        assert_eq!(ids, [1, 2, 3]);
        let wall = seat
            .map()
            .walls()
            .iter()
            .find(|w| w.a().y() == 400 && w.b().y() == 400);
        let ends = wall
            .map(|w| [w.a(), w.b()].map(|p| (p.x(), p.y())))
            .unwrap();
        assert_eq!(ends, [(200, 400), (700, 400)]);
        for (p, q) in scene.pieces.iter().zip(&master.pieces) {
            assert_eq!((p.pos, p.width, p.height), (q.pos, q.width, q.height));
            // o mapa dele não diz o teto de onde o grupo não sabe
            let bare = |p: &Piece| {
                p.perch.map(|mut k| {
                    k.rest.ceiling = None;
                    k
                })
            };
            assert_eq!(bare(p), bare(q));
        }
        assert!(
            (0..scene.walls.len())
                .filter_map(|i| scene.risen(i))
                .any(|w| (w.base + w.height - 2.5).abs() < 1e-3)
        );
    }

    /// O corpo de quem está fora do chão, como o motor o lê: no teto desce, e na parede vai o raio para cada lado, sem passar do chão.
    #[test]
    fn the_engine_reads_the_body_from_the_support() {
        use centelha_grid::stance::Stance;
        let s = scene(true);
        let b = crate::board::Board::new(&s);
        let body = |i| crate::elevation::viewer(&s, &b, i).unwrap();
        let span = |i| body(i).span(b.ground());
        assert_eq!([1, 2, 4].map(span), [(90, 210), (0, 90), (140, 260)]);
        assert_eq!((span(6), body(6).stance), ((260, 300), Stance::Hung));
        assert_eq!((span(0), body(0).stance), ((0, 170), Stance::Upright));
        let face = |i| match body(i).stance {
            Stance::Flat { face, .. } => face,
            other => panic!("{other:?}"),
        };
        let want = [
            Face::Left,
            Face::Right,
            Face::Right,
            Face::Left,
            Face::Right,
        ];
        assert_eq!([1, 2, 3, 4, 5].map(face), want);
        // num teto baixo, o corpo na parede não passa dele
        let m = Map::from_json(&MAP.replace("\"teto\": 300", "\"teto\": 180")).unwrap();
        let hold = on(&m, 0, Face::Left, 200, 150, (1, 1));
        let low = board(&m, &[hold], true);
        let (s, _) = crate::combat::scene_of(&low, (&m, None), &|_| String::new(), &[]);
        let b = crate::board::Board::new(&s);
        let body = crate::elevation::viewer(&s, &b, 1).unwrap();
        assert_eq!(body.span(b.ground()), (90, 180));
    }

    /// A explosão pega quem está no teto pela distância contada também na altura, a linha só na altura de quem a lança, e a régua diz
    /// quem está fora do chão.
    #[test]
    fn the_gauge_counts_the_height() {
        use crate::tick::Tool;
        let mut s = scene(true);
        let b = crate::board::Board::new(&s);
        let mut aim = crate::aim::Aim::default();
        let mut hit = |s: &mut Scene, tool, from: usize, at: (i32, i32)| {
            (aim.tool, aim.at) = (Some(tool), Point::new(at.0, at.1).ok());
            s.selected = Some(from);
            aim.read_area(s, &b, b.sight());
            let of = |i| {
                aim.hits
                    .iter()
                    .find(|h| h.piece == i)
                    .map_or(0, |h| h.millis)
            };
            (of(0), of(6), aim.area_text(s).unwrap())
        };
        // a aranha do teto, em (900, 250), desce até 260 cm: sobram 149 cm do raio
        let (_, under, said) = hit(&mut s, Tool::Burst, 0, (900, 250));
        assert_eq!(under, 1000);
        assert!(
            said.contains("7 inteiro (100% à vista, teto 3 m)"),
            "{said}"
        );
        let (man, aside, _) = hit(&mut s, Tool::Burst, 0, (900, 400));
        assert!(man > 0 && (1..1000).contains(&aside), "{man} {aside}");
        let (man, far, _) = hit(&mut s, Tool::Burst, 0, (900, 470));
        assert!(man > 0 && far == 0, "{man} {far}");
        // a linha do chão passa por baixo; o leque chega nela
        assert_eq!(hit(&mut s, Tool::Line, 0, (900, 400)).1, 0);
        assert!(hit(&mut s, Tool::Fan, 0, (900, 400)).1 > 0);
        // quem está de pé entra pelo plano, de onde quer que ela saia
        assert!(hit(&mut s, Tool::Fan, 6, (900, 100)).0 > 0);
    }

    /// Na parede, o lado do ataque conta para onde o alvo olha no plano dela.
    #[test]
    fn the_side_on_the_wall_follows_the_look() {
        use centelha_grid::Side;
        let m = map();
        let side = |look: (i32, i32)| {
            let hold = on(&m, 0, Face::Left, 300, 250, look);
            let b = board(&m, &[hold], true);
            let (mut s, _) = crate::combat::scene_of(&b, (&m, None), &|_| String::new(), &[]);
            // uma pessoa bem embaixo dela
            s.pieces[0].cm = s.pieces[1].cm;
            let b = crate::board::Board::new(&s);
            let mut aim = crate::aim::Aim::default();
            aim.read_strike(&s, &b, b.sight(), Some((0, 1)));
            (aim.side.unwrap(), aim.strike_text(&s).unwrap())
        };
        assert_eq!(side((0, -1)).0, Side::Front);
        assert_eq!(side((1, 0)).0, Side::Flank);
        let (back, said) = side((0, 1));
        assert_eq!(back, Side::Rear);
        assert!(
            said.contains(" · alvo na parede, a 2,5 m do chão"),
            "{said}"
        );
    }

    /// Embaixo de quem está no teto se passa; a que desce até a cabeça barra.
    #[test]
    fn who_hangs_high_bars_nobody() {
        let m = map();
        let ids = |z: i32| {
            let m =
                Map::from_json(&MAP.replace("\"teto\": 300", &format!("\"teto\": {z}"))).unwrap();
            let hold = (Point::new(900, 250).unwrap(), Hold::Ceiling { z });
            let b = board(&m, &[hold], true);
            let (s, _) = crate::combat::scene_of(&b, (&m, None), &|_| String::new(), &[]);
            crate::board::Board::new(&s).blocker_ids(&s, 0)
        };
        assert!(ids(300).is_empty() && ids(210).is_empty());
        assert_eq!(ids(209), [1]);
        let wall = |z| {
            let hold = on(&m, 0, Face::Left, 200, z, (0, 1));
            let b = board(&m, &[hold], true);
            let (s, _) = crate::combat::scene_of(&b, (&m, None), &|_| String::new(), &[]);
            crate::board::Board::new(&s).blocker_ids(&s, 0)
        };
        assert_eq!((wall(100), wall(240)), (vec![1], vec![]));
    }

    /// A marca guarda o apoio que o grupo viu, também na parede que tem uma secreta, e é a mesma nos dois mundos.
    #[cfg(feature = "jogador")]
    #[test]
    fn the_mark_keeps_the_support() {
        use centelha_grid::board::batch::filter;
        use centelha_grid::board::view::{Audience, Memory, project_with};
        use centelha_grid::board::wire;
        let whole = MAP.to_owned();
        let parts = MAP.replace(
            r#"{"de": [200, 400], "ate": [600, 400], "espessura": 20, "tapa": true}"#,
            r#"{"de": [200, 400], "ate": [350, 400], "espessura": 20, "tapa": true},
            {"de": [350, 400], "ate": [450, 400], "espessura": 20, "tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "mestre"},
            {"de": [450, 400], "ate": [600, 400], "espessura": 20, "tapa": true}"#,
        );
        let told = |text: &str| {
            let m = Map::from_json(text).unwrap();
            let at = Point::new(900, 250).unwrap();
            let hold = [
                on(&m, 0, Face::Left, 100, 250, (1, 1)),
                (at, Hold::Ceiling { z: 300 }),
            ];
            let mut b = board(&m, &hold, true);
            let before = project_with(&b, &m, Audience::Players, Memory::Floor);
            let hide = [2, 3].map(|piece| {
                let kind = EventKind::Hidden { piece, mark: true };
                let (v, seq) = (kind.version(), b.seq() + 1);
                let e = Event { v, seq, kind };
                apply(&mut b, &m, &e).unwrap();
                e
            });
            let (_, view) = filter(Some(&before), &b, &m, Audience::Players, &hide);
            let (known, _) = centelha_grid::door::Doors::new(&m).players_map(&m);
            let players = known.without_floor().players_text();
            // o que a Prova 2 da tela do jogador abre
            let steps = [&before, &view].map(|v| {
                let text = wire::view_to_json(v).unwrap();
                let hash = wire::view_hash_text(v);
                format!("{{\"vista\":{text},\"hash_visao\":\"{hash}\"}}")
            });
            let file = format!("{{\"mapa\":{players},\"passos\":[{}]}}\n", steps.join(","));
            let seat = crate::player::Seat::open(
                &wire::view_to_json(&view).unwrap(),
                &wire::view_hash_text(&view),
                &players,
                Some(7),
                Vec::new(),
            )
            .unwrap();
            let (scene, _) = seat.scene(&[]);
            (seat.marks(&scene), file)
        };
        let (one, file) = told(&whole);
        // tudo o que chega à página é igual, byte a byte
        assert_eq!((&one, &file), (&told(&parts).0, &told(&parts).1));
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/no-alto.json");
        if std::env::var("MESA_FIXTURES").is_ok_and(|v| v == "regravar") {
            std::fs::write(path, &file).unwrap();
        }
        assert!(
            std::fs::read_to_string(path).unwrap() == file,
            "{path}: MESA_FIXTURES=regravar o refaz"
        );
        let ends: Vec<&str> = one
            .iter()
            .filter_map(|m| m.1.split_once(", "))
            .map(|m| m.1)
            .collect();
        assert_eq!(
            ends,
            ["na parede, a 2,5 m do chão", "no teto, a 3 m do chão"]
        );
        assert!((one[0].2.y - 2.5).abs() < 1e-3 && (one[1].2.y - 3.0).abs() < 1e-3);
    }
}
