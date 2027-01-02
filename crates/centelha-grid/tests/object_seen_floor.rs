//! O objeto na tela de quem joga, sobre o chão que o grupo viu: a mesma altura que tem no servidor, e nada do que não se viu.

use centelha_grid::board::objects::{Objects, Standing};
use centelha_grid::board::preview::preview;
use centelha_grid::board::view::{Audience, Memory, View, project_with};
use centelha_grid::board::wire::view_to_json;
use centelha_grid::board::{Board, Intent, Owner, Piece, Role, apply, validate};
use centelha_grid::clock::{Mode, Pace};
use centelha_grid::ground::Support;
use centelha_grid::map::Map;
use centelha_grid::sight::Viewer;
use centelha_grid::stance::Stance;
use centelha_grid::{Dir, Point};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

/// Um mapa de 20 × 12 m com um piso alto, a `z` cm, de (800, 300) a (1600, 900), e um objeto de canto `at` e lados `size`.
fn map(z: i32, (x, y): (i32, i32), (w, h): (i32, i32), tall: i32, walls: &str) -> Map {
    let (r, b) = (x + w, y + h);
    let text = format!(
        r#"{{"version":6,"nome":"m","fonte":"m","licenca":"m","largura":2000,"altura":1200,"beiras":[],"muros":[{walls}],
        "regioes":[{{"tipo":"piso","pontos":[[800,300],[1600,300],[1600,900],[800,900]],"altura":{z}}}],
        "objetos":[{{"tipo":"caixote","pontos":[[{x},{y}],[{r},{y}],[{r},{b}],[{x},{b}]],"altura":{tall}}}]}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}: {text}")))
}

/// O combate com o grupo nos pontos `group`, e a vista dele.
fn table(m: &Map, group: &[(i32, i32)]) -> (Board, View) {
    let mut b = Board::new(m, Mode::Pgr);
    for (id, &(x, y)) in (1..).zip(group) {
        let body = Piece {
            pos: p(x, y),
            radius: 25,
            facing: Dir::new(1, 0).unwrap_or_else(|_| bad("rumo")),
            standing: true,
            side: 0,
            overhead_lift: 60,
            reach: 100,
            height: 170,
            support: Support::Biped,
            owner: Owner::Player(7),
            pace: Pace {
                movement_cm: 4000,
                dash_cm: 7000,
                run_cm: 9000,
            },
            key: None,
            swarm: None,
        };
        let put = Intent::Place { piece: id, body };
        let events = validate(&b, m, Role::Master, &put).unwrap_or_else(|e| bad(&format!("{e:?}")));
        for e in &events {
            apply(&mut b, m, e).unwrap_or_else(|e| bad(&format!("{e}")));
        }
    }
    let v = project_with(&b, m, Audience::Players, Memory::Floor);
    (b, v)
}

/// O mapa que a tela de quem joga monta: o dos jogadores, sem o chão, com o que a vista traz dele.
fn on_screen(b: &Board, m: &Map, v: &View) -> Map {
    let bare = b.doors().players_map(m).0.without_floor();
    bare.with_floor(v.floor.as_ref().unwrap_or_else(|| bad("sem chão")))
}

/// O pé e o topo do único objeto de `o` no mapa `m`.
fn heights(o: &Objects, m: &Map) -> Option<(i32, i32)> {
    let ground = m.ground();
    let mut all = o.standing(m);
    all.next().and_then(|s: Standing<'_>| s.heights(&ground))
}

/// Os pontos do objeto em que se lê o chão, um pouco para dentro dos cantos, e o centro.
fn under((x, y): (i32, i32), (w, h): (i32, i32)) -> [Point; 5] {
    let (r, b) = (x + w, y + h);
    [
        p(x + 3, y + 3),
        p(r - 3, y + 3),
        p(r - 3, b - 3),
        p(x + 3, b - 3),
        p(x + w / 2, y + h / 2),
    ]
}

/// Com o objeto todo num nível só e algum chão visto embaixo dele, a tela o põe na altura do servidor, e a cobertura que ele dá é a
/// mesma, de cima, de baixo e de lado.
#[test]
fn over_the_seen_floor_the_screen_says_what_the_server_says() {
    let (mut high, mut low, mut covered) = (0, 0, 0);
    for z in [-120, 90, 210] {
        for (i, size) in [(90, 90), (210, 60), (60, 140)].into_iter().enumerate() {
            for at in [
                (307, 407),
                (907, 407),
                (1107, 607),
                (1357, 707),
                (1707, 207),
            ] {
                let tall = [60, 110, 180][i];
                let m = map(z, at, size, tall, "");
                let (x, y) = (at.0 + size.0 / 2, at.1 + size.1 / 2);
                let (b, v) = table(&m, &[(200, 1100), (x - 180, y + 30), (x + 30, y + 190)]);
                let screen = on_screen(&b, &m, &v);
                let known = v.floor.as_ref().unwrap_or_else(|| bad("sem chão")).known();
                if v.objects.is_empty() || !under(at, size).iter().any(|q| known.has_point(*q)) {
                    continue;
                }
                let objects = Objects::from_known(&screen, &v.objects);
                let real = heights(b.objects(), &m);
                assert_eq!(heights(&objects, &screen), real, "{z} {at:?} {size:?}");
                let inside = (800..1600).contains(&at.0);
                *(if inside { &mut high } else { &mut low }) += 1;
                // os lados dos objetos nas duas contas, no chão do servidor: só eles podem mudar a cobertura
                let ground = m.ground();
                let server = b.objects().furnish(&m).sight_with(&[]);
                let shown = objects.furnish(&screen).sight_with(&[]);
                let who = |(x, y): (i32, i32)| Viewer {
                    pos: p(x, y),
                    radius: 25,
                    height: 170,
                    foot: ground.surface_ceil(p(x, y)),
                    stance: Stance::Upright,
                };
                let (cx, cy) = (at.0 + size.0 / 2, at.1 + size.1 / 2);
                let around = [
                    (cx - 200, cy),
                    (cx + 200, cy),
                    (cx, cy - 180),
                    (cx, cy + 180),
                ];
                for (from, to) in around
                    .iter()
                    .flat_map(|a| around.iter().map(move |c| (a, c)))
                {
                    let (a, c) = (who(*from), who(*to));
                    let want = server.cover(Some(&ground), a, c);
                    assert_eq!(shown.cover(Some(&ground), a, c), want, "{from:?} {to:?}");
                    covered += u32::from(want.millis > 0);
                }
            }
        }
    }
    assert!(
        high >= 15 && low >= 8 && covered >= 50,
        "{high} {low} {covered}"
    );
}

/// O objeto atrás de uma mureta, no piso alto: o chão dele não se vê, e ele fica na altura do chão visto mais perto, que é a de
/// verdade. Sem isso, a tela o punha no chão 0, três metros abaixo.
#[test]
fn over_the_hidden_floor_it_stands_on_the_nearest_seen() {
    let rail = |x0: i32, y0: i32, x1: i32, y1: i32| {
        format!(r#"{{"de":[{x0},{y0}],"ate":[{x1},{y1}],"espessura":10,"tapa":true,"topo":390}}"#)
    };
    let pen = [
        rail(1190, 490, 1400, 490),
        rail(1190, 700, 1400, 700),
        rail(1190, 490, 1190, 700),
        rail(1400, 490, 1400, 700),
    ];
    let (at, size) = ((1207, 507), (176, 176));
    let m = map(300, at, size, 110, &pen.join(","));
    // o segundo está embaixo, e vê o chão de lá: esse fica mais longe do objeto, e não conta
    let (b, v) = table(&m, &[(900, 600), (1300, 100)]);
    assert_eq!(v.objects.len(), 1);
    let known = v.floor.as_ref().unwrap_or_else(|| bad("sem chão")).known();
    assert!(!under(at, size).iter().any(|q| known.has_point(*q)));
    let screen = on_screen(&b, &m, &v);
    let objects = Objects::from_known(&screen, &v.objects);
    assert_eq!(heights(b.objects(), &m), Some((300, 410)));
    assert_eq!(heights(&objects, &screen), Some((300, 410)));
}

/// Dois mundos em que só muda a altura do piso que o grupo não vê, com o objeto em cima: a vista é a mesma, byte a byte, e tudo o que
/// a tela tira dela também, da altura do objeto à prévia da rota.
#[test]
fn two_worlds_with_another_unseen_floor() {
    let mut pairs = 0;
    for (at, size) in [
        ((857, 557), (90, 90)),
        ((907, 457), (60, 210)),
        ((1007, 607), (140, 90)),
    ] {
        for (one, other) in [(220, 260), (240, 330), (300, 420)] {
            let told = |z: i32| {
                let m = map(z, at, size, 400, "");
                let (b, v) = table(&m, &[(200, 620)]);
                let screen = on_screen(&b, &m, &v);
                let objects = Objects::from_known(&screen, &v.objects);
                let to = [p(600, 620), p(1900, 620)];
                let routes: Vec<_> = to
                    .into_iter()
                    .map(|end| {
                        let step = Intent::Move {
                            piece: 1,
                            route: vec![p(200, 620), end],
                            expect: p(200, 620),
                        };
                        preview(&v, &screen, Role::Player(7), &step)
                    })
                    .collect();
                let text = view_to_json(&v).unwrap_or_else(|e| bad(&format!("{e:?}")));
                let real = heights(b.objects(), &m);
                let shown = (
                    heights(&objects, &screen),
                    objects.furnish(&screen).into_owned(),
                );
                (text, real, v.objects.len(), (shown, routes))
            };
            let (a, c) = (told(one), told(other));
            assert_ne!(a.1, c.1, "os dois mundos são o mesmo");
            assert_eq!((a.2, c.2), (1, 1), "o objeto se vê nos dois");
            assert_eq!(a.0, c.0, "{at:?} {one} {other}");
            assert!(a.3 == c.3, "{at:?} {one} {other}");
            pairs += 1;
        }
    }
    assert_eq!(pairs, 9);
}
