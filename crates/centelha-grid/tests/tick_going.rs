//! O `seguem` do `tick`: as ordens que continuam no Tick seguinte. A leitura estrita, o que o `apply` faz com a ordem, o que
//! ele recusa, o desfazer, e o que o jogador recebe.

use centelha_grid::board::batch::{ViewBatch, filter};
use centelha_grid::board::number::renumber_kind;
use centelha_grid::board::view::{Audience, project};
use centelha_grid::board::wire::{
    WireError, batch_from_json, event_from_json, event_to_json, hash_text,
};
use centelha_grid::board::{
    ApplyError, Board, Event, EventKind, Going, Intent, Owner, Piece, Role, TickMore, apply,
    replay, undo, validate,
};
use centelha_grid::clock::{Mode, Pace};
use centelha_grid::ground::{JumpDown, Support};
use centelha_grid::map::Map;
use centelha_grid::tick::Order;
use centelha_grid::{Dir, Point};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn field() -> Map {
    let text = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 2000, "altura": 1000,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [2000, 0], [2000, 1000], [0, 1000]]}],
        "muros": [{"de": [1500, 0], "ate": [1500, 1000], "espessura": 10, "tapa": true}], "beiras": []}"#;
    Map::from_json(text).unwrap_or_else(|e| bad(&e.to_string()))
}

fn body(x: i32, y: i32, owner: Owner) -> Piece {
    Piece {
        pos: p(x, y),
        radius: 25,
        facing: Dir::new(1, 0).unwrap_or_else(|_| bad("direção")),
        standing: true,
        side: u32::from(owner == Owner::Master),
        overhead_lift: 10,
        reach: 100,
        height: 170,
        support: Support::Biped,
        owner,
        pace: Pace {
            movement_cm: 250,
            dash_cm: 600,
            run_cm: 900,
        },
        key: None,
        swarm: None,
    }
}

const ROUTE: [(i32, i32); 3] = [(200, 200), (400, 200), (400, 900)];

fn along(points: &[(i32, i32)]) -> Order {
    Order::GoAlong {
        path: points.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 300,
        jump: true,
    }
}

const CHASE: Order = Order::Approach {
    target: 4,
    speed: 200,
    jump: true,
};

const FOLLOW: Order = Order::Follow {
    target: 4,
    speed: 180,
};

/// A cena no fim das ordens: a 1 e a 2 são do jogador 7, e a 3, a 4 e a 5, do Mestre. A 4 é o alvo da 2 e da 3, e a 5 não
/// tem ordem.
struct Scene {
    map: Map,
    base: Board,
    board: Board,
    log: Vec<Event>,
}

impl Scene {
    fn act(&mut self, intent: &Intent) {
        let events = validate(&self.board, &self.map, Role::Master, intent);
        for e in events.unwrap_or_else(|w| bad(&w.to_string())) {
            apply(&mut self.board, &self.map, &e).unwrap_or_else(|w| bad(&w.to_string()));
            self.log.push(e);
        }
    }

    /// O `tick` de agora, com `going` no `seguem` em vez do que o fechamento escreveu.
    fn close(&self, going: Vec<Going>) -> Vec<Event> {
        let mut events = validate(&self.board, &self.map, Role::Master, &Intent::CloseTick)
            .unwrap_or_else(|w| bad(&w.to_string()));
        match events.first_mut().map(|e| &mut e.kind) {
            Some(EventKind::TickClosed { more, .. }) => {
                more.going = going;
            }
            _ => bad("tick"),
        }
        events
    }

    /// O estado depois do Tick com `going`, ou por que ele não vale.
    fn after(&self, going: Vec<Going>) -> Result<Board, ApplyError> {
        let mut board = self.board.clone();
        for e in &self.close(going) {
            if let Err(why) = apply(&mut board, &self.map, e) {
                assert_eq!(
                    hash_text(&board),
                    hash_text(&self.board),
                    "nada muda na recusa"
                );
                return Err(why);
            }
        }
        Ok(board)
    }
}

fn scene() -> Scene {
    let map = field();
    let base = Board::new(&map, Mode::Pgr);
    let mut s = Scene {
        board: base.clone(),
        base,
        map,
        log: Vec::new(),
    };
    for (piece, body) in [
        (1, body(100, 100, Owner::Player(7))),
        (2, body(100, 500, Owner::Player(7))),
        (3, body(900, 300, Owner::Master)),
        (4, body(900, 700, Owner::Master)),
        (5, body(1200, 700, Owner::Master)),
    ] {
        s.act(&Intent::Place { piece, body });
    }
    s.act(&Intent::Initiative {
        rolls: (1..=5).map(|k| (k, 12, 0)).collect(),
    });
    for (piece, order) in [(1, along(&ROUTE)), (2, CHASE), (3, FOLLOW)] {
        s.act(&Intent::Order { piece, order });
    }
    s
}

fn same(piece: u32, passed: u32) -> Going {
    Going::Same { piece, passed }
}

fn mark(piece: u32, at: (i32, i32)) -> Going {
    Going::ToMark {
        piece,
        mark: p(at.0, at.1),
    }
}

/// O que segue fica com a ordem, sem os pontos passados; o que não está na lista acaba, como sempre.
#[test]
fn the_order_goes_on() {
    let s = scene();
    let orders = |going: Vec<Going>| {
        let after = s.after(going).unwrap_or_else(|w| bad(&w.to_string()));
        assert_eq!(after.clock().tick(), s.board.clock().tick() + 1);
        after
            .orders()
            .iter()
            .map(|(&id, o)| (id, o.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(orders(Vec::new()), []);
    assert_eq!(orders(vec![same(1, 0)]), [(1, along(&ROUTE))]);
    assert_eq!(
        orders(vec![same(1, 2), same(2, 0), same(3, 0)]),
        [(1, along(&ROUTE[2..])), (2, CHASE), (3, FOLLOW)]
    );
    // o alvo saiu da vista: a marca é onde ele estava no começo do Tick
    let gone = Order::GoTo {
        dest: p(900, 700),
        speed: 200,
        jump: true,
    };
    assert_eq!(
        orders(vec![same(1, 1), mark(2, (900, 700))]),
        [(1, along(&ROUTE[1..])), (2, gone)]
    );
}

/// O `tick` cujo `seguem` não casa com o estado é recusado inteiro, e nada muda.
#[test]
fn what_does_not_match_is_refused() {
    let s = scene();
    for going in [
        // o caminho que acabou, e além dele
        vec![same(1, 3)],
        vec![same(1, 4)],
        // pontos passados numa ordem sem caminho
        vec![same(2, 1)],
        vec![same(3, 1)],
        // sem ordem, e a peça que não existe
        vec![same(5, 0)],
        vec![same(9, 0)],
        // a marca numa ordem sem alvo, noutro lugar, e na peça do Mestre, que vê tudo
        vec![mark(1, (400, 900))],
        vec![mark(2, (900, 701))],
        vec![mark(3, (900, 700))],
        // uma só errada entre as certas
        vec![same(1, 0), same(2, 0), same(5, 0)],
        // a mesma peça duas vezes
        vec![same(1, 0), same(1, 1)],
        // fora da ordem das peças
        vec![same(2, 0), same(1, 0)],
    ] {
        assert_eq!(
            s.after(going.clone()).err(),
            Some(ApplyError::Mismatch),
            "{going:?}"
        );
    }
}

/// Quem saltou não segue, mesmo que o `seguem` diga que sim.
#[test]
fn who_jumped_does_not_go_on() {
    let s = scene();
    let mut board = s.board.clone();
    let mut events = s.close(vec![same(1, 0), same(2, 0)]);
    let Some(EventKind::TickClosed { drops, .. }) = events.first_mut().map(|e| &mut e.kind) else {
        return bad("tick");
    };
    drops.push((
        2,
        JumpDown {
            segment: 0,
            edge: p(100, 500),
            land: p(101, 500),
            height: 300,
        },
    ));
    let refused = events.first().map(|e| apply(&mut board, &s.map, e));
    assert_eq!(refused, Some(Err(ApplyError::Mismatch)));
    assert_eq!(hash_text(&board), hash_text(&s.board));
}

/// A marca de um alvo que o grupo não via no começo do Tick é recusada, atrás do muro ou escondido: ela poria na vista o
/// lugar dele.
#[test]
fn the_mark_of_the_unseen_is_refused() {
    let chase = |target| Order::Approach {
        target,
        speed: 200,
        jump: false,
    };
    for hide in [false, true] {
        let mut s = scene();
        // a 5 atrás do muro de x 1500, ou escondida à frente dele
        if hide {
            s.act(&Intent::Hide {
                piece: 5,
                mark: true,
            });
        } else {
            s.act(&Intent::Reposition {
                piece: 5,
                to: p(1700, 700),
            });
        }
        let at = s.board.pieces().get(5).map(|b| (b.pos.x(), b.pos.y()));
        let at = at.unwrap_or_else(|| bad("a 5"));
        s.act(&Intent::Order {
            piece: 2,
            order: chase(5),
        });
        assert_eq!(
            s.after(vec![mark(2, at)]).err(),
            Some(ApplyError::Mismatch),
            "{hide}"
        );
        // com o alvo à vista, a mesma marca vale
        s.act(&Intent::Order {
            piece: 2,
            order: chase(4),
        });
        assert!(s.after(vec![mark(2, (900, 700))]).is_ok());
    }
}

/// A marca é o lugar do começo do Tick, mesmo que o alvo ande nele; e a do lugar novo é recusada.
#[test]
fn the_mark_is_where_the_target_was() {
    let mut s = scene();
    s.act(&Intent::Order {
        piece: 4,
        order: along(&[(900, 900)]),
    });
    let after = s
        .after(vec![mark(2, (900, 700))])
        .unwrap_or_else(|w| bad(&w.to_string()));
    let now = after.pieces().get(4).map(|b| b.pos);
    assert_eq!(now, Some(p(900, 900)));
    assert_eq!(
        s.after(vec![mark(2, (900, 900))]).err(),
        Some(ApplyError::Mismatch)
    );
}

/// A ordem que ficou é uma ordem como as outras: vai no instantâneo, anda no Tick seguinte, e a de parar a encerra.
#[test]
fn the_next_tick_walks_it() {
    let mut s = scene();
    let first = s.close(vec![same(1, 1)]);
    for e in &first {
        apply(&mut s.board, &s.map, e).unwrap_or_else(|w| bad(&w.to_string()));
        s.log.push(e.clone());
    }
    let at = |b: &Board| b.pieces().get(1).map(|b| b.pos);
    let kept = s.board.encode().and_then(|b| Board::read(&b, &s.map));
    assert_eq!(kept.map(|b| hash_text(&b)), Ok(hash_text(&s.board)));
    let was = at(&s.board);
    let next = s.after(Vec::new()).unwrap_or_else(|w| bad(&w.to_string()));
    assert_ne!(at(&next), was);
    // a ordem de parar é o caminho vazio, e a peça não sai do lugar
    s.act(&Intent::Order {
        piece: 1,
        order: along(&[]),
    });
    let next = s.after(Vec::new()).unwrap_or_else(|w| bad(&w.to_string()));
    assert_eq!(at(&next), was);
    // e o caminho vazio não tem como seguir
    assert_eq!(s.after(vec![same(1, 0)]).err(), Some(ApplyError::Mismatch));
}

/// Desfazer o Tick devolve a ordem inteira; refeito o histórico, o estado é o mesmo.
#[test]
fn undoing_the_tick_brings_the_order_back() {
    let s = scene();
    let going = vec![same(1, 1), mark(2, (900, 700)), same(3, 0)];
    let events = s.close(going.clone());
    let mut log = s.log.clone();
    log.extend(events.iter().cloned());
    let after = s.after(going).unwrap_or_else(|w| bad(&w.to_string()));
    let again = replay(&s.base, &s.map, &log).unwrap_or_else(|w| bad(&w.to_string()));
    assert_eq!(hash_text(&again), hash_text(&after));
    let last = events.last().map(|e| e.seq);
    let seq = events.first().map_or(0, |e| e.seq);
    let (_, back) = undo(
        &s.base,
        &s.map,
        Role::Master,
        &log,
        seq,
        last.filter(|&l| l != seq),
    )
    .unwrap_or_else(|w| bad(&w.to_string()));
    assert_eq!(back.orders(), s.board.orders());
    assert_eq!(back.pieces(), s.board.pieces());
}

/// Um `tick` com o fim `rest` depois dos campos de sempre, e a peça 8 que saltou.
fn tick_with(rest: &str) -> String {
    let drop = r#"{"peca":8,"trecho":0,"beira":[0,0],"pouso":[1,0],"altura":300}"#;
    format!(
        r#"{{"v":1,"seq":1,"tipo":"tick","tick":1,"posicoes":[],"recusas":[],"saltos":[{drop}]{rest}}}"#
    )
}

#[test]
fn the_field_goes_and_comes_back() {
    let full = tick_with(
        r#","seguem":[[1,0],[2,255],[7,0,[-5,40]]],"caminhos":[[1,[[0,0,0],[1,1,5],[0,0,9]]]]"#,
    );
    let event = event_from_json(&full).unwrap_or_else(|e| bad(&e.to_string()));
    let EventKind::TickClosed { more, .. } = &event.kind else {
        return bad("tick");
    };
    assert_eq!(more.going, [same(1, 0), same(2, 255), mark(7, (-5, 40))]);
    assert_eq!(event_to_json(&event), Ok(full));
    let plain = tick_with("");
    let back = event_from_json(&plain).and_then(|e| event_to_json(&e));
    assert_eq!(back, Ok(plain));
}

#[test]
fn the_malformed_is_refused() {
    let read = |list: &str| event_from_json(&tick_with(&format!(r#","seguem":{list}"#))).err();
    let many = |n: u32| {
        let list: Vec<String> = (10..n + 10).map(|k| format!("[{k},0]")).collect();
        format!("[{}]", list.join(","))
    };
    assert_eq!(read(&many(1024)), None);
    let value = WireError::BadValue("seguem");
    let range = WireError::OutOfRange("seguem");
    let kind = WireError::WrongType("seguem");
    for (list, want) in [
        ("[]", &value),
        ("{}", &kind),
        ("null", &kind),
        ("[1]", &kind),
        ("[[1]]", &value),
        ("[[1,0,[0,0],0]]", &value),
        ("[[1,\"0\"]]", &kind),
        ("[[1,-1]]", &range),
        ("[[-1,0]]", &range),
        // a rota tem até 256 pontos, e sobra ao menos um
        ("[[1,256]]", &range),
        // a marca só com o 0
        ("[[1,1,[0,0]]]", &value),
        ("[[1,0,[0]]]", &kind),
        ("[[1,0,[9999999,0]]]", &range),
        // fora de ordem, e a peça repetida
        ("[[2,0],[1,0]]", &value),
        ("[[1,0],[1,0]]", &value),
        ("[[1,0],[1,0,[0,0]]]", &value),
        // quem saltou não segue
        ("[[8,0]]", &value),
        ("[[1,0],[8,0,[0,0]]]", &value),
        (&many(1025), &range),
    ] {
        let short: String = list.chars().take(60).collect();
        assert_eq!(read(list).as_ref(), Some(want), "{short}");
    }
}

/// O jogador vê a ordem que ficou nas peças do grupo, e a narração não traz o `seguem`, nem o aceita.
#[test]
fn the_player_sees_only_the_order() {
    let s = scene();
    let view = project(&s.board, &s.map, Audience::Players, None);
    let sent = |going: Vec<Going>| {
        let events = s.close(going.clone());
        let after = s.after(going).unwrap_or_else(|w| bad(&w.to_string()));
        let now = project(&after, &s.map, Audience::Players, Some(&view));
        let own = |id: u32| {
            let piece = now.pieces.iter().find(|q| q.piece == id);
            piece.and_then(|q| q.own.as_ref()?.order.clone())
        };
        let orders = [own(1), own(2)];
        (
            filter(Some(&view), &after, &s.map, Audience::Players, &events),
            orders,
        )
    };
    let (batch, orders) = sent(vec![same(1, 1), same(2, 0), same(3, 0)]);
    assert_eq!(orders, [Some(along(&ROUTE[1..])), Some(CHASE)]);
    let Some(ViewBatch::Diff { narration, .. }) = batch.0 else {
        return bad("lote");
    };
    for kind in &narration {
        if let EventKind::TickClosed { more, .. } = kind {
            assert_eq!(more, &TickMore::default());
        }
    }
    // a ordem da peça do Mestre não muda nada para o jogador
    assert_eq!(sent(vec![same(1, 1)]), sent(vec![same(1, 1), same(3, 0)]));
    let text = r#"{"v":1,"tipo":"diferenca","audiencia":"jogadores","diferenca":[],"narracao":[{"tipo":"tick","tick":1,"recusas":[],"saltos":[],"seguem":[[1,0]]}]}"#;
    let got = batch_from_json(text);
    assert!(matches!(got, Err(WireError::UnknownField(_))), "{got:?}");
}

/// Os números de peça trocam nele também, e a ordem volta a ser a das peças.
#[test]
fn the_pieces_are_renumbered() {
    let kind = |going| EventKind::TickClosed {
        tick: 1,
        positions: Vec::new(),
        refused: Vec::new(),
        drops: Vec::new(),
        more: TickMore {
            going,
            ..TickMore::default()
        },
    };
    let before = kind(vec![same(1, 3), mark(2, (5, 6))]);
    let after = kind(vec![mark(98, (5, 6)), same(99, 3)]);
    assert_eq!(renumber_kind(&before, &|n| 100 - n), after);
}
