//! O golpe num objeto (29/12/2026): a conta, quem pode golpear e quando, qual objeto, e o que o jogador não fica sabendo.

mod table;

use centelha_grid::Point;
use centelha_grid::board::objects::{Arranged, ObjectRefusal};
use centelha_grid::board::view::{Audience, Memory, View, project_with, seen_now};
use centelha_grid::board::wire;
use centelha_grid::board::{
    ApplyError, Board, DoorBlow, Event, EventKind, Intent, Owner, Piece, Refusal, Role, apply,
    undo, validate,
};
use centelha_grid::clock::{Action, ActionKind, Mode};
use centelha_grid::door::{DoorRefusal, Hurt, Weapon};
use centelha_grid::map::Map;
use centelha_grid::timing::Timing;
use centelha_grid::{Dir, geometry};
use proptest::prelude::*;
use table::{bad, p, piece};

const ME: Owner = Owner::Player(7);
const PLAYER: Role = Role::Player(7);

/// `muros` e `objetos` num mapa de 20 m.
fn map(walls: &str, objects: &[String]) -> Map {
    let text = format!(
        r#"{{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":2000,"regioes":[],"beiras":[],
        "muros":[{walls}],"objetos":[{}]}}"#,
        objects.join(",")
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}: {text}")))
}

fn thing(kind: &str, (x, y): (i32, i32), (w, h): (i32, i32), height: i32) -> String {
    let (x1, y1) = (x + w, y + h);
    format!(
        r#"{{"tipo":"{kind}","pontos":[[{x},{y}],[{x1},{y}],[{x1},{y1}],[{x},{y1}]],"altura":{height}}}"#
    )
}

fn corners((x, y): (i32, i32), (w, h): (i32, i32)) -> Vec<Point> {
    vec![p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h)]
}

struct Scene {
    map: Map,
    board: Board,
    log: Vec<Event>,
}

impl Scene {
    fn new(map: Map, pieces: &[(u32, (i32, i32), Owner)]) -> Self {
        let board = Board::new(&map, Mode::Pgr);
        let log = Vec::new();
        let mut s = Self { map, board, log };
        for &(id, (x, y), owner) in pieces {
            s.master(&Intent::Place {
                piece: id,
                body: piece(x, y, owner),
            });
        }
        s
    }

    fn ask(&self, role: Role, i: &Intent) -> Result<Vec<Event>, Refusal> {
        validate(&self.board, &self.map, role, i)
    }

    fn go(&mut self, role: Role, i: &Intent) -> Vec<EventKind> {
        let events = self.ask(role, i);
        let events = events.unwrap_or_else(|e| bad(&format!("{i:?}: {e}")));
        for e in &events {
            assert_eq!(apply(&mut self.board, &self.map, e), Ok(()), "{e:?}");
            self.log.push(e.clone());
        }
        // o que se guarda volta igual
        let bytes = self.board.encode().unwrap_or_default();
        assert_eq!(Board::read(&bytes, &self.map).as_ref(), Ok(&self.board));
        events.into_iter().map(|e| e.kind).collect()
    }

    fn master(&mut self, i: &Intent) -> Vec<EventKind> {
        self.go(Role::Master, i)
    }

    fn hurt(&self, id: u32) -> Option<Hurt> {
        self.board.objects().kept(id).and_then(|k| k.hurt)
    }

    fn sees(&self, id: u32) -> bool {
        let now = seen_now(&self.board, &self.map, Audience::Players);
        now.objects.contains(&id)
    }

    fn view(&self) -> View {
        project_with(&self.board, &self.map, Audience::Players, Memory::Floor)
    }

    fn arrange(&mut self, id: u32, center: Point, left: Option<u32>) {
        let turn = Dir::new(1, 0).unwrap_or_else(|_| bad("rumo"));
        let to = Arranged {
            center,
            turn,
            fallen: None,
            left,
        };
        self.master(&Intent::ArrangeObject { id, to });
    }
}

fn hit(outline: Vec<Point>, damage: u32, bonus: u32, weapon: Weapon) -> Intent {
    Intent::StrikeObject {
        piece: 1,
        outline,
        blow: DoorBlow {
            damage,
            bonus,
            weapon,
        },
        price: None,
    }
}

const AT: (i32, i32) = (1000, 1000);
const SIZE: (i32, i32) = (80, 50);

/// Um objeto só, e a peça do jogador ao lado dele.
fn beside(kind: &str) -> Scene {
    let m = map("", &[thing(kind, AT, SIZE, 50)]);
    Scene::new(m, &[(1, (960, 1025), ME)])
}

fn no(e: ObjectRefusal) -> Option<Refusal> {
    Some(Refusal::Object(e))
}

/// A conta da porta de madeira: machado e impacto inteiros, o resto pela metade antes do bônus, menos a Absorção.
#[test]
fn the_blow_counts_like_the_door() {
    for (kind, damage, bonus, weapon, left, max) in [
        ("caixote", 14, 3, Weapon::Axe, 12, 25),
        ("caixote", 14, 3, Weapon::Impact, 12, 25),
        ("caixote", 15, 3, Weapon::Other, 19, 25),
        ("caixote", 40, 9, Weapon::Projectile, 24, 25),
        ("mesa", 10, 0, Weapon::Axe, 12, 20),
        ("bau-com-ferragens", 10, 0, Weapon::Axe, 31, 35),
        ("cadeira", 99, 0, Weapon::Axe, 0, 5),
    ] {
        let mut s = beside(kind);
        let kinds = s.go(PLAYER, &hit(corners(AT, SIZE), damage, bonus, weapon));
        let hurt = Some(Hurt { left, max });
        assert_eq!(s.hurt(0), hurt, "{kind}");
        let blow = DoorBlow {
            damage,
            bonus,
            weapon,
        };
        let struck = EventKind::ObjectStruck {
            piece: 1,
            id: 0,
            blow,
            hurt,
        };
        assert_eq!(kinds, [struck]);
    }
    // o golpe que não passa da Absorção também se conta, e não deixa ferida
    let mut s = beside("caixote");
    s.go(PLAYER, &hit(corners(AT, SIZE), 4, 0, Weapon::Axe));
    assert_eq!((s.hurt(0), s.board.objects().is_empty()), (None, true));
}

#[test]
fn it_breaks_once_and_the_statue_never() {
    let mut s = beside("caixote");
    let big = hit(corners(AT, SIZE), 60, 0, Weapon::Impact);
    s.go(PLAYER, &big);
    assert_eq!(s.hurt(0), Some(Hurt { left: 0, max: 25 }));
    assert_eq!(s.ask(PLAYER, &big).err(), no(ObjectRefusal::Broken));
    let own = thing("estatua", AT, SIZE, 50).replace(
        r#""altura""#,
        r#""peso":300,"absorcao":1,"vida":3,"altura""#,
    );
    for m in [map("", &[own]), map("", &[thing("estatua", AT, SIZE, 50)])] {
        let s = Scene::new(m, &[(1, (960, 1025), ME)]);
        assert_eq!(s.ask(PLAYER, &big).err(), no(ObjectRefusal::OnlyByForce));
    }
}

fn swing() -> Intent {
    Intent::Declare {
        piece: 1,
        action: Action {
            timing: Timing::new(1, 1, 2).unwrap_or_else(|_| bad("régua")),
            kind: ActionKind::Strike {
                charge: false,
                jumping: false,
                off_hand_guard: false,
                dual: false,
                ranged: false,
                reload: false,
            },
        },
    }
}

/// Na luta: só no Tick do Golpe, uma vez, e fora de hora com o preço do Mestre. O golpe e o pagamento se desfazem juntos.
#[test]
fn the_blow_has_its_tick() {
    let door = |e| Some(Refusal::Door(e));
    let mut s = beside("caixote");
    let rolls = vec![(1, 10, 0)];
    s.master(&Intent::Initiative { rolls });
    let it = hit(corners(AT, SIZE), 10, 0, Weapon::Axe);
    assert_eq!(s.ask(PLAYER, &it).err(), door(DoorRefusal::NotTheBlow));
    while s.board.clock().phase(1) != Some(centelha_grid::timing::TimingPhase::Idle) {
        s.master(&Intent::CloseTick);
    }
    s.master(&swing());
    assert_eq!(s.ask(PLAYER, &it).err(), door(DoorRefusal::NotTheBlow));
    s.master(&Intent::CloseTick);
    s.go(PLAYER, &it);
    assert_eq!(s.ask(PLAYER, &it).err(), door(DoorRefusal::BlowsSpent));
    s.master(&Intent::CloseTick);
    assert_eq!(s.ask(PLAYER, &it).err(), door(DoorRefusal::NotTheBlow));
    let before = s.board.clone();
    let paid = match it {
        Intent::StrikeObject {
            piece,
            outline,
            blow,
            ..
        } => Intent::StrikeObject {
            piece,
            outline,
            blow,
            price: Some(2),
        },
        other => other,
    };
    assert_eq!(s.master(&paid).len(), 2);
    assert_eq!(s.hurt(0), Some(Hurt { left: 13, max: 25 }));
    let base = Board::new(&s.map, Mode::Pgr);
    let first = s.log.len() - 2;
    let back = undo(
        &base,
        &s.map,
        Role::Master,
        &s.log,
        s.log[first].seq,
        Some(s.log[first + 1].seq),
    );
    let (events, board) = back.unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(events.len(), 2);
    assert_eq!(board.objects(), before.objects());
    assert_eq!(board.clock(), before.clock());
}

/// Corpo a corpo, vale da borda da peça ao contorno, com a altura; de longe, só o projétil. Muro no meio recusa os dois.
#[test]
fn the_blow_has_to_reach() {
    let made = piece(0, 0, ME);
    let far = made.radius + made.reach;
    let place = |x: i32, walls: &str| {
        let m = map(walls, &[thing("caixote", AT, SIZE, 50)]);
        Scene::new(m, &[(1, (x, 1025), ME)])
    };
    let axe = hit(corners(AT, SIZE), 9, 0, Weapon::Axe);
    let bow = hit(corners(AT, SIZE), 9, 0, Weapon::Projectile);
    assert!(place(1000 - far, "").ask(PLAYER, &axe).is_ok());
    let off = place(1000 - far - 1, "");
    assert_eq!(off.ask(PLAYER, &axe).err(), Some(Refusal::Reach));
    assert!(off.ask(PLAYER, &bow).is_ok());
    let wall = r#"{"de":[990,0],"ate":[990,2000],"espessura":4,"tapa":true}"#;
    let shut = place(955, wall);
    // o Mestre com uma peça dele, que sabe do objeto
    let foe = Scene::new(shut.map, &[(1, (955, 1025), Owner::Master)]);
    for it in [axe, bow] {
        assert_eq!(foe.ask(Role::Master, &it).err(), Some(Refusal::Reach));
    }
}

/// A folga na altura também conta: do alto de uma plataforma, o topo a 1 m do pé se alcança, e a 1,01 m, não.
#[test]
fn the_height_counts_too() {
    for (height, hits) in [(200, true), (199, false)] {
        let m = map("", &[thing("estante", AT, SIZE, height)]);
        let mut v: serde_json::Value = serde_json::from_str(&m.to_json()).unwrap_or_default();
        v["regioes"] = serde_json::json!([
            {"tipo": "piso", "pontos": [[0, 0], [2000, 0], [2000, 2000], [0, 2000]]},
            {"tipo": "piso", "altura": 300, "pontos": [[0, 0], [990, 0], [990, 2000], [0, 2000]]}
        ]);
        let m = Map::from_json(&v.to_string()).unwrap_or_else(|e| bad(&format!("{e}")));
        let mut s = Scene::new(m, &[]);
        // o enxame encosta por cima da beira, onde a base de uma peça não caberia
        let body = Piece {
            swarm: Some(25),
            ..piece(985, 1025, ME)
        };
        s.master(&Intent::Place { piece: 1, body });
        let ask = |w| s.ask(PLAYER, &hit(corners(AT, SIZE), 9, 0, w)).err();
        assert_eq!(ask(Weapon::Projectile), None);
        let want = (!hits).then_some(Refusal::Reach);
        assert_eq!(ask(Weapon::Axe), want, "{height}");
    }
}

/// O enxame por cima, no meio de uma mesa grande ou de uma estante mais alta que ele, golpeia onde está.
#[test]
fn the_swarm_on_top_strikes_it() {
    for (kind, height) in [("mesa", 80), ("estante", 300)] {
        let (at, size) = ((700, 700), (600, 600));
        let m = map("", &[thing(kind, at, size, height)]);
        let mut s = Scene::new(m, &[]);
        let body = Piece {
            swarm: Some(2),
            ..piece(1000, 1000, Owner::Master)
        };
        s.master(&Intent::Place { piece: 1, body });
        s.master(&hit(corners(at, size), 9, 0, Weapon::Axe));
        assert!(s.hurt(0).is_some(), "{kind}");
    }
}

/// Dois no mesmo contorno: o inteiro antes do quebrado, depois o mais alto. A volta e o começo dos pontos não importam.
#[test]
fn two_in_one_place_have_an_order() {
    let list = [
        thing("mesa", AT, SIZE, 80),
        thing("barril", AT, SIZE, 90),
        thing("caixote", AT, SIZE, 40),
    ];
    let mut s = Scene::new(map("", &list), &[(1, (960, 1025), ME)]);
    let mut around = corners(AT, SIZE);
    around.reverse();
    around.rotate_left(1);
    let it = hit(around, 99, 0, Weapon::Axe);
    for id in [1, 0, 2] {
        assert_eq!(s.hurt(id), None);
        s.go(PLAYER, &it);
        assert_eq!(s.hurt(id).map(|h| h.left), Some(0), "{id}");
    }
    assert_eq!(s.ask(PLAYER, &it).err(), no(ObjectRefusal::Broken));
}

/// O lembrado recusa sempre igual, tenha mudado, quebrado, saído ou não, e igual ao que nunca existiu. Quem conduz a peça do
/// jogador ouve o mesmo.
#[test]
fn the_remembered_one_always_refuses_the_same() {
    let wall = r#"{"de":[900,900],"ate":[900,1200],"espessura":10,"tapa":true}"#;
    let m = map(wall, &[thing("caixote", AT, SIZE, 50)]);
    let mut s = Scene::new(m, &[(1, (960, 1025), ME)]);
    let first = s.view();
    assert_eq!(first.objects.len(), 1);
    s.master(&Intent::Reposition {
        piece: 1,
        to: p(800, 1025),
    });
    assert!(!s.sees(0));
    let known = project_with(&s.board, &s.map, Audience::Players, Memory::View(&first));
    assert!(known.objects.first().is_some_and(|k| k.remembered));
    let asks = |s: &Scene| {
        [Weapon::Axe, Weapon::Projectile].map(|w| {
            let it = hit(corners(AT, SIZE), 9, 0, w);
            (s.ask(PLAYER, &it), s.ask(Role::Master, &it))
        })
    };
    let same = asks(&s);
    for (a, b) in &same {
        assert_eq!(a.as_ref().err().copied(), no(ObjectRefusal::NotInSight));
        assert_eq!(a, b);
    }
    s.arrange(0, p(1040, 1025), Some(0));
    assert_eq!(asks(&s), same);
    s.arrange(0, p(1040, 1040), None);
    assert_eq!(asks(&s), same);
    s.master(&Intent::RemoveObject { id: 0 });
    assert_eq!(asks(&s), same);
}

/// O evento que não casa com o estado não muda nada, e o texto de cada um volta igual.
#[test]
fn the_event_has_to_fit() {
    let mut s = beside("caixote");
    s.go(PLAYER, &hit(corners(AT, SIZE), 14, 0, Weapon::Axe));
    let struck = |id, left, max, damage| EventKind::ObjectStruck {
        piece: 1,
        id,
        blow: DoorBlow {
            damage,
            bonus: 0,
            weapon: Weapon::Axe,
        },
        hurt: Some(Hurt { left, max }),
    };
    let seq = s.log.last().map_or(0, |e| e.seq) + 1;
    let event = |kind: EventKind| Event {
        v: kind.version(),
        seq,
        kind,
    };
    for wrong in [
        struck(0, 16, 25, 9),
        struck(0, 10, 24, 9),
        struck(1, 10, 25, 9),
        struck(0, 10, 25, 10_001),
    ] {
        let mut b = s.board.clone();
        let got = apply(&mut b, &s.map, &event(wrong));
        assert_eq!((got, b), (Err(ApplyError::Mismatch), s.board.clone()));
    }
    let good = event(struck(0, 10, 25, 9));
    let text = wire::event_to_json(&good).unwrap_or_default();
    assert_eq!(
        text,
        format!(
            r#"{{"v":2,"seq":{seq},"tipo":"objeto_golpeado","peca":1,"objeto":0,"dano":9,"bonus":0,"arma":"machado","ferida":{{"resta":10,"inteira":25}}}}"#
        )
    );
    assert_eq!(wire::event_from_json(&text), Ok(good));
    let it = hit(corners(AT, SIZE), 14, 2, Weapon::Impact);
    let text = wire::intent_to_json(&it).unwrap_or_default();
    assert_eq!(
        text,
        r#"{"v":2,"tipo":"golpear_objeto","peca":1,"pontos":[[1000,1000],[1080,1000],[1080,1050],[1000,1050]],"dano":14,"bonus":2,"arma":"impacto","preco":null}"#
    );
    assert_eq!(wire::intent_from_json(&text), Ok(it));
}

/// A mesa comum e a de carvalho são a mesma para o jogador: nenhuma recusa as separa, nem a vista do golpe que as danifica.
#[test]
fn the_oak_does_not_tell() {
    let worlds = || ["mesa", "mesa-de-carvalho"].map(beside);
    for (at, weapon, damage) in [
        ((960, 1025), Weapon::Axe, 10),
        ((500, 1025), Weapon::Axe, 10),
        ((500, 1025), Weapon::Projectile, 9),
    ] {
        let [a, b] = worlds().map(|mut s| {
            s.master(&Intent::Reposition {
                piece: 1,
                to: p(at.0, at.1),
            });
            let it = hit(corners(AT, SIZE), damage, 0, weapon);
            let got = s.ask(PLAYER, &it);
            if got.is_ok() {
                s.go(PLAYER, &it);
            }
            (got.err(), s.view())
        });
        assert_eq!(a.0, b.0);
        if weapon == Weapon::Axe {
            assert_eq!(a.1, b.1);
        }
    }
}

/// A estante que a fresta não deixa ver, bem no meio do caminho: não tapa o golpe do jogador, e tapa o do Mestre.
#[test]
fn an_unseen_one_in_the_way_is_not_told() {
    let walls = r#"{"de":[600,0],"ate":[600,990],"espessura":0,"tapa":true},{"de":[600,1010],"ate":[600,2000],"espessura":0,"tapa":true}"#;
    let list = [
        thing("caixote", (900, 980), (40, 40), 50),
        thing("estante", (700, 973), (40, 96), 250),
    ];
    let it = hit(corners((900, 980), (40, 40)), 9, 0, Weapon::Projectile);
    let who = |owner| [(1, (200, 1000), owner)];
    let with = Scene::new(map(walls, &list), &who(ME));
    let without = Scene::new(map(walls, &list[..1]), &who(ME));
    assert!(with.sees(0) && !with.sees(1));
    let got = with.ask(PLAYER, &it);
    assert!(got.is_ok(), "{got:?}");
    assert_eq!(got, without.ask(PLAYER, &it));
    let foe = Scene::new(map(walls, &list), &who(Owner::Master));
    let far = foe.ask(Role::Master, &it);
    assert_eq!(far.err(), Some(Refusal::Reach));
}

/// Diferença aceita: o golpe entre as duas Absorções danifica a mesa comum e não a de carvalho, e é batendo que se descobre. A
/// resposta segue a mesma, e só a vista as separa. Abaixo e acima desse trecho, a vista também é igual.
#[test]
fn a_weak_blow_may_tell_the_oak() {
    for (damage, same) in [(2, true), (3, false), (4, false), (5, true)] {
        let [a, b] = ["mesa", "mesa-de-carvalho"].map(|kind| {
            let mut s = beside(kind);
            s.go(PLAYER, &hit(corners(AT, SIZE), damage, 0, Weapon::Axe));
            s.view()
        });
        assert_eq!(a == b, same, "{damage}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    /// Dois mundos que só diferem num objeto que o grupo não vê: o golpe no que ele vê sai igual, e o golpe no contorno do que ele
    /// não vê recusa como se não houvesse nada.
    #[test]
    fn an_unseen_object_never_changes_the_blow(
        gap in 5..60_i32, tall in 30..250_i32, broken in any::<bool>(),
        corner in (700..1050_i32, 850..1150_i32), size in (10..120_i32, 10..120_i32),
        at in (600..668_i32, 930..1070_i32), axe in any::<bool>(),
    ) {
        // uma fresta em x = 695, e o caixote do outro lado
        let walls = format!(
            r#"{{"de":[695,0],"ate":[695,{}],"espessura":0,"tapa":true}},{{"de":[695,{}],"ate":[695,2000],"espessura":0,"tapa":true}}"#,
            1000 - gap, 1000 + gap
        );
        let seen = thing("caixote", (720, 975), (80, 50), 50);
        let unseen = thing("estante", corner, size, tall);
        let who = [(1, at, ME)];
        let mut with = Scene::new(map(&walls, &[seen.clone(), unseen]), &who);
        let without = Scene::new(map(&walls, &[seen]), &who);
        if broken {
            let center = with.map.objects()[1].center().unwrap_or(p(0, 0));
            with.arrange(1, center, Some(0));
        }
        prop_assume!(!with.sees(1));
        let weapon = if axe { Weapon::Axe } else { Weapon::Projectile };
        let kinds = |s: &Scene, it: &Intent| {
            s.ask(PLAYER, it).map(|l| l.into_iter().map(|e| e.kind).collect::<Vec<_>>())
        };
        let it = hit(corners((720, 975), (80, 50)), 9, 0, weapon);
        prop_assert_eq!(kinds(&with, &it), kinds(&without, &it));
        let ghost = hit(corners(corner, size), 9, 0, weapon);
        let refused = Err(Refusal::Object(ObjectRefusal::NotInSight));
        prop_assert_eq!(kinds(&with, &ghost), refused.clone());
        prop_assert_eq!(kinds(&without, &ghost), refused);
    }

    /// O alcance é o da distância exata da borda da peça ao contorno, para um objeto no mesmo chão.
    #[test]
    fn the_reach_is_the_true_distance(at in (700..1300_i32, 700..1300_i32)) {
        let body = piece(at.0, at.1, ME);
        let outline = corners(AT, SIZE);
        let sides = outline.iter().zip(outline.iter().cycle().skip(1));
        let limit = i128::from(body.radius + body.reach);
        let near = sides
            .map(|(a, b)| geometry::dist2_point_segment(body.pos, *a, *b))
            .any(|d| d.cmp_int(limit * limit).is_le());
        let inside = (1000..=1080).contains(&at.0) && (1000..=1050).contains(&at.1);
        prop_assume!(!inside);
        let m = map("", &[thing("mesa", AT, SIZE, 50)]);
        let mut board = Scene::new(m, &[(1, (100, 100), ME)]).board;
        let m = map("", &[thing("mesa", AT, SIZE, 50)]);
        prop_assume!(validate(&board, &m, Role::Master, &Intent::Reposition { piece: 1, to: body.pos })
            .is_ok_and(|l| l.iter().all(|e| apply(&mut board, &m, e).is_ok())));
        let got = validate(&board, &m, PLAYER, &hit(outline, 9, 0, Weapon::Axe));
        prop_assert_eq!(got.is_ok(), near, "{:?}", got.err());
    }
}
