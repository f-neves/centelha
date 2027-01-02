//! Os objetos em jogo: girar e tombar em inteiros, o que o tabuleiro guarda, o instantâneo 5 e o que o objeto faz com o
//! caminho, a visão, a cobertura e o chão.

use centelha_grid::board::objects::{Kept, Objects};
use centelha_grid::board::{Board, BoardError};
use centelha_grid::clock::Mode;
use centelha_grid::door::Hurt;
use centelha_grid::map::{Map, Object, ObjectKind, Pose, Toughness};
use centelha_grid::path::check_path;
use centelha_grid::sight::{CoverLevel, Viewer};
use centelha_grid::stance::Stance;
use centelha_grid::{Dir, Point};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn dir(x: i32, y: i32) -> Dir {
    Dir::new(x, y).unwrap_or_else(|_| bad("direção"))
}

/// Um mapa de 20 × 20 m com uma mesa de 160 × 80 × 80 cm (0), uma estante de 100 × 40 × 180 (1) e uma cadeira (2).
fn room() -> Map {
    let text = r#"{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":2000,"regioes":[],"muros":[{"de":[0,1900],"ate":[2000,1900],"espessura":10,"tapa":true}],"beiras":[],"objetos":[
        {"tipo":"mesa","pontos":[[920,960],[1080,960],[1080,1040],[920,1040]],"altura":80},
        {"tipo":"estante","pontos":[[300,300],[400,300],[400,340],[300,340]],"altura":180},
        {"tipo":"cadeira","pontos":[[1500,1500],[1540,1500],[1540,1540],[1500,1540]],"altura":90}]}"#;
    Map::from_json(text).unwrap_or_else(|e| bad(&format!("mapa: {e}")))
}

const SIZE: (i32, i32) = (2000, 2000);

fn object(m: &Map, i: usize) -> &Object {
    m.objects().get(i).unwrap_or_else(|| bad("objeto"))
}

fn pose(o: &Object, at: Point, turn: Dir, fallen: Option<Dir>) -> Pose {
    o.posed((at, turn, fallen), SIZE)
        .unwrap_or_else(|| bad("pose"))
}

/// A caixa em volta: o x e o y menores e maiores.
fn span(points: &[Point]) -> [i32; 4] {
    let of = |f: fn(Point) -> i32| {
        let all = || points.iter().map(|q| f(*q));
        (all().min().unwrap_or(0), all().max().unwrap_or(0))
    };
    let ((x0, x1), (y0, y1)) = (of(Point::x), of(Point::y));
    [x0, y0, x1, y1]
}

#[test]
fn turning_a_table() {
    let m = room();
    let table = object(&m, 0);
    let at = p(1000, 1000);
    assert_eq!(table.center(), Some(at));
    assert_eq!(pose(table, at, dir(1, 0), None).outline, table.outline);
    // um quarto de volta é exato
    let quarter = pose(table, at, dir(0, 1), None);
    assert_eq!(
        quarter.outline,
        vec![p(1040, 920), p(1040, 1080), p(960, 1080), p(960, 920)]
    );
    // a 45°: (80, 40) vai a (28,28, 84,85), e (−80, 40) a (−84,85, −28,28)
    let eighth = pose(table, at, dir(1, 1), None);
    assert_eq!(
        eighth.outline,
        vec![p(972, 915), p(1085, 1028), p(1028, 1085), p(915, 972)]
    );
    assert_eq!(eighth.height, 80);
}

/// A estante de 180 cm que cai para o y crescente vai da beira da frente (340) até 520, e fica com os 40 cm da
/// profundidade de altura.
#[test]
fn a_shelf_falls_over_its_front_edge() {
    let m = room();
    let shelf = object(&m, 1);
    let at = p(350, 320);
    let down = pose(shelf, at, dir(1, 0), Some(dir(0, 1)));
    assert_eq!(
        (span(&down.outline), down.height),
        ([300, 340, 400, 520], 40)
    );
    let up = pose(shelf, at, dir(1, 0), Some(dir(0, -1)));
    assert_eq!((span(&up.outline), up.height), ([300, 120, 400, 300], 40));
    let side = pose(shelf, at, dir(1, 0), Some(dir(1, 0)));
    assert_eq!(
        (span(&side.outline), side.height),
        ([400, 300, 580, 340], 100)
    );
    // girada um quarto, a mesma queda sai da beira que ficou na frente
    let turned = pose(shelf, at, dir(0, 1), Some(dir(1, 0)));
    assert_eq!(
        (span(&turned.outline), turned.height),
        ([370, 270, 550, 370], 40)
    );
}

#[test]
fn what_does_not_fit_is_not_there() {
    let m = room();
    let shelf = object(&m, 1);
    // cairia para fora do mapa; e a 1 cm da borda ainda cabe
    let fall = |y| shelf.posed((p(350, y), dir(1, 0), Some(dir(0, -1))), SIZE);
    assert_eq!(fall(199), None);
    assert!(fall(200).is_some());
    // o palito de 1 cm girado a 45° arredonda para três pontos na mesma reta
    let stick = Object {
        outline: vec![p(100, 100), p(101, 100), p(101, 101), p(100, 101)],
        ..shelf.clone()
    };
    assert_eq!(stick.posed((p(500, 500), dir(1, 1), None), SIZE), None);
    assert!(stick.posed((p(500, 500), dir(0, 1), None), SIZE).is_some());
}

proptest! {
    /// Girado para qualquer lado, cada vértice fica a menos de 1 cm da distância que tinha do centro: a conta parte do mapa,
    /// e não do último giro.
    #[test]
    fn a_turn_keeps_the_distances(dx in -500..=500_i32, dy in -500..=500_i32) {
        prop_assume!((dx, dy) != (0, 0));
        let m = room();
        for i in 0..3 {
            let o = object(&m, i);
            let home = o.center().unwrap_or_else(|| bad("centro"));
            let t = pose(o, p(1000, 1000), dir(dx, dy), None);
            let far = |q: Point, c: Point| {
                let (x, y) = (i64::from(q.x() - c.x()), i64::from(q.y() - c.y()));
                x * x + y * y
            };
            for (a, b) in o.outline.iter().zip(&t.outline) {
                let (was, now) = (far(*a, home).isqrt(), far(*b, p(1000, 1000)).isqrt());
                prop_assert!((was - now).abs() <= 1, "{was} {now}");
            }
        }
    }

    /// Tombado para qualquer lado, é um retângulo com o comprimento da altura que tinha, e a altura nova é a medida dele no
    /// rumo da queda.
    #[test]
    fn a_fall_is_as_long_as_it_was_tall(
        turn in (-50..=50_i32, -50..=50_i32),
        fall in (-50..=50_i32, -50..=50_i32),
    ) {
        prop_assume!(turn != (0, 0) && fall != (0, 0));
        let m = room();
        for i in 0..3 {
            let o = object(&m, i);
            let t = pose(o, p(1000, 1000), dir(turn.0, turn.1), Some(dir(fall.0, fall.1)));
            let len = |a: usize, b: usize| {
                let (a, b) = (t.outline[a], t.outline[b]);
                let (x, y) = (i64::from(a.x() - b.x()), i64::from(a.y() - b.y()));
                (x * x + y * y).isqrt()
            };
            prop_assert_eq!(t.outline.len(), 4);
            for side in [len(0, 1), len(2, 3)] {
                prop_assert!((side - i64::from(o.height)).abs() <= 2, "{side}");
            }
            // entre o lado menor e a diagonal do contorno de pé. Cada canto arredonda até 0,71 cm, e a cadeira de 40 chega a 38
            prop_assert!((38..=180).contains(&t.height), "{}", t.height);
        }
    }

    /// Todo estado lido de volta é o mesmo, com o mesmo hash, e nenhum byte trocado dá outro texto do mesmo estado.
    #[test]
    fn the_snapshot_reads_back(
        kept in proptest::collection::vec((0..6_u32, any::<[bool; 4]>(), (-9..=9_i32, -9..=9_i32), 0..30_u32), 0..6),
        flip in (any::<prop::sample::Index>(), 1..=255_u8),
    ) {
        let m = room();
        let mut b = Board::new(&m, Mode::Pgr);
        for (id, [posed, fallen, hurt, gone], (x, y), left) in kept {
            let object = usize::try_from(id).ok().and_then(|i| m.objects().get(i));
            let added = object.is_none().then(|| object_put(left));
            let turn = Dir::new(x, y).unwrap_or(dir(1, 0));
            let o = object.or(added.as_ref()).cloned().unwrap_or_else(|| bad("objeto"));
            let k = if gone && added.is_none() {
                Kept { gone, ..Kept::default() }
            } else {
                Kept {
                    pose: posed.then(|| pose(&o, p(700, 700), turn, fallen.then_some(turn))),
                    hurt: hurt.then_some(Hurt { left, max: 30 }),
                    added,
                    gone: false,
                }
            };
            prop_assert!(b.objects_mut().keep(&m, id, k));
        }
        let bytes = b.encode().unwrap_or_else(|e| bad(&e.to_string()));
        prop_assert_eq!(bytes[3], if b.objects().is_empty() { 3 } else { 5 });
        let back = Board::read(&bytes, &m);
        prop_assert_eq!(back.as_ref().map(Board::hash), Ok(b.hash()));
        prop_assert_eq!(back, Ok(b.clone()));
        let mut other = bytes.clone();
        let at = flip.0.index(other.len());
        other[at] ^= flip.1;
        if let Ok(read) = Board::decode(&other) {
            prop_assert!(read != b);
            prop_assert_eq!(read.encode(), Ok(other));
        }
    }
}

/// Um caixote que o Mestre põe, com os números próprios em metade dos casos.
fn object_put(n: u32) -> Object {
    Object {
        kind: ObjectKind::Crate,
        outline: vec![p(600, 600), p(660, 600), p(660, 660), p(600, 660)],
        height: 60,
        own_weight: (n % 2 == 1).then_some(n),
        own: (n % 3 == 1).then(|| Toughness {
            absorption: n - 1,
            life: n,
        }),
    }
}

/// O mapa com objetos em que ninguém mexeu, e o objeto que volta ao que era, gravam a versão de sempre.
#[test]
fn the_untouched_object_costs_nothing() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    let (bytes, hash) = (b.encode(), b.hash());
    assert_eq!(bytes.as_ref().map(|v| v[3]), Ok(3));
    let broken = Kept {
        hurt: Some(Hurt { left: 0, max: 20 }),
        ..Kept::default()
    };
    assert!(b.objects_mut().keep(&m, 0, broken));
    assert_ne!(b.hash(), hash);
    assert!(b.objects_mut().keep(&m, 0, Kept::default()));
    assert_eq!((b.encode(), b.hash()), (bytes, hash));
}

#[test]
fn what_does_not_serve_the_map_is_not_kept() {
    let m = room();
    let table = object(&m, 0);
    let mut o = Objects::default();
    let home = Pose {
        center: p(1000, 1000),
        turn: dir(1, 0),
        fallen: None,
        outline: table.outline.clone(),
        height: 80,
    };
    let posed = |pose: Pose| Kept {
        pose: Some(pose),
        ..Kept::default()
    };
    let out = Pose {
        outline: vec![p(1990, 0), p(2001, 0), p(2001, 50)],
        ..home.clone()
    };
    let put = Kept {
        added: Some(object_put(0)),
        ..Kept::default()
    };
    let gone = Kept {
        gone: true,
        hurt: Some(Hurt { left: 1, max: 2 }),
        ..Kept::default()
    };
    let whole = Kept {
        hurt: Some(Hurt { left: 2, max: 2 }),
        ..Kept::default()
    };
    // o lugar de origem, fora do mapa, um posto com número do mapa, o tirado com Vida e a ferida que não fere
    for k in [posed(home), posed(out), put.clone(), gone, whole] {
        assert!(!o.keep(&m, 0, k.clone()), "{k:?}");
    }
    // o número que não é de ninguém, e o que passa do máximo
    assert!(!o.keep(&m, 3, Kept::default()));
    assert!(!o.keep(&m, 200, put.clone()));
    assert!(o.is_empty());
    assert_eq!(o.next_id(&m), Some(3));
    assert!(o.keep(&m, 199, put));
    assert_eq!(o.next_id(&m), None);
}

/// O instantâneo de um mapa não serve a outro com menos objetos.
#[test]
fn the_snapshot_is_of_its_map() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    let gone = Kept {
        gone: true,
        ..Kept::default()
    };
    assert!(b.objects_mut().keep(&m, 2, gone));
    let bytes = b.encode().unwrap_or_else(|e| bad(&e.to_string()));
    let mut parts = m.parts();
    parts.objects.pop();
    let other = Map::from_parts(parts).unwrap_or_else(|_| bad("mapa"));
    assert_eq!(Board::read(&bytes, &other), Err(BoardError::MapMismatch));
}

fn viewer(x: i32, y: i32) -> Viewer {
    Viewer {
        pos: p(x, y),
        radius: 25,
        foot: 0,
        height: 170,
        stance: Stance::Upright,
    }
}

/// A mesa de pé barra o caminho e não cobre; tombada, dá a cobertura parcial a quem está atrás; quebrada, não barra nem
/// cobre, e deixa terreno difícil.
#[test]
fn a_table_blocks_covers_and_breaks() {
    let m = room();
    let mut o = Objects::default();
    let walk = |m: &Map| {
        check_path(
            25,
            &[p(1000, 800), p(1000, 1200)],
            &m.path_walls(),
            &[],
            &m.difficult(),
        )
    };
    let cover = |m: &Map| {
        let ground = m.ground();
        m.sight()
            .cover(Some(&ground), viewer(1000, 400), viewer(1000, 1070))
            .level
    };
    let clean = walk(
        &Map::from_parts({
            let mut q = m.parts();
            q.objects.clear();
            q
        })
        .unwrap_or_else(|_| bad("mapa")),
    );
    let now = o.furnish(&m);
    assert!(walk(&now).is_err());
    assert_eq!(cover(&now), CoverLevel::Open);
    // nenhum muro do arquivo muda de número
    assert_eq!(now.walls().get(..m.walls().len()), Some(m.walls()));

    let fall = pose(object(&m, 0), p(1000, 960), dir(1, 0), Some(dir(0, 1)));
    let tipped = Kept {
        pose: Some(fall),
        ..Kept::default()
    };
    assert!(o.keep(&m, 0, tipped.clone()));
    let now = o.furnish(&m);
    assert!(walk(&now).is_err());
    assert_eq!(cover(&now), CoverLevel::Partial);

    let hurt = Some(Hurt { left: 0, max: 20 });
    assert!(o.keep(&m, 0, Kept { hurt, ..tipped }));
    // tombada e quebrada: a mesma mesa, que já não tapa
    let table = o.standing(&m).next().unwrap_or_else(|| bad("mesa"));
    assert!(table.fallen.is_some() && table.is_broken() && !table.hides());
    let now = o.furnish(&m);
    assert_eq!(cover(&now), CoverLevel::Open);
    let (Ok(clean), Ok(rubble)) = (clean, walk(&now)) else {
        bad("o caminho devia estar livre")
    };
    // os 80 cm de escombros contam em dobro
    assert_eq!(rubble, clean + 80_000);

    let gone = Kept {
        gone: true,
        ..Kept::default()
    };
    assert!(o.keep(&m, 0, gone));
    assert_eq!(walk(&o.furnish(&m)), Ok(clean));
}

/// A cadeira quebrada não deixa escombro, e a estante cobre de pé.
#[test]
fn the_chair_and_the_shelf() {
    let m = room();
    let mut o = Objects::default();
    let hurt = Some(Hurt { left: 0, max: 5 });
    assert!(o.keep(
        &m,
        2,
        Kept {
            hurt,
            ..Kept::default()
        }
    ));
    let now = o.furnish(&m);
    assert!(now.difficult().is_empty());
    let hides = |a, b| !now.sight().sees(a, 1, b, 1);
    assert!(hides(p(350, 200), p(350, 400)));
    assert_eq!(o.standing(&m).count(), 3);
}
