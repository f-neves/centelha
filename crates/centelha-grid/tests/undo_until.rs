//! O desfazer de vários eventos num pedido só: o `evento` e os `esbarrou` que vieram depois dele, até o `ate`.

use centelha_grid::board::batch::filter;
use centelha_grid::board::view::{Audience, project};
use centelha_grid::board::{
    Board, Bump, EVENT_VERSION, Event, EventKind, Intent, Owner, Piece, Refusal, Role, apply,
    replay, undo, validate, wire,
};
use centelha_grid::clock::{Mode, Pace};
use centelha_grid::ground::Support;
use centelha_grid::map::Map;
use centelha_grid::{Dir, Point};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

const MAP: &str = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
    "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}], "muros": [], "beiras": []}"#;

fn map() -> Map {
    Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")))
}

fn piece(x: i32, owner: Owner) -> Piece {
    Piece {
        pos: p(x, 500),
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

/// O histórico: o que se fez, com o estado de agora.
#[derive(Clone)]
struct Story {
    map: Map,
    board: Board,
    log: Vec<Event>,
}

impl Story {
    /// A peça 1 do jogador à vista e a 2 do Mestre escondida: os eventos 1 a 3.
    fn new() -> Self {
        let map = map();
        let mut s = Self {
            board: Board::new(&map, Mode::Pgr),
            map,
            log: Vec::new(),
        };
        let body = piece(300, Owner::Player(7));
        s.act(&Intent::Place { piece: 1, body });
        let body = piece(700, Owner::Master);
        s.act(&Intent::PlaceHidden { piece: 2, body });
        s
    }

    fn act(&mut self, intent: &Intent) {
        let events = validate(&self.board, &self.map, Role::Master, intent)
            .unwrap_or_else(|why| bad(&format!("{intent:?}: {why}")));
        for e in events {
            self.push(e.kind);
        }
    }

    fn push(&mut self, kind: EventKind) {
        let v = kind.version();
        let seq = self.board.seq() + 1;
        let e = Event { v, seq, kind };
        apply(&mut self.board, &self.map, &e).unwrap_or_else(|why| bad(&format!("{e:?}: {why}")));
        self.log.push(e);
    }

    /// Um `esbarrou` da 1 na 2, ou o que diz que faltaram alguns.
    fn bump(&mut self, omitted: bool) {
        let pos = self
            .board
            .pieces()
            .get(1)
            .map_or_else(|| bad("a 1"), |q| q.pos);
        self.push(if omitted {
            EventKind::BumpsOmitted { count: 3 }
        } else {
            EventKind::Bumped {
                piece: 1,
                into: Bump::Piece(2),
                pos,
            }
        });
    }

    fn step(&mut self, x: i32) {
        let to = p(x, 500);
        self.act(&Intent::Reposition { piece: 1, to });
    }

    /// Desfaz a partir do base de número `from`, e guarda.
    fn undo(&mut self, from: u64, seq: u64, until: Option<u64>) -> Result<Vec<Event>, Refusal> {
        let (base, log) = self.since(from);
        let (events, board) = undo(&base, &self.map, Role::Master, &log, seq, until)?;
        self.log.extend(events.clone());
        self.board = board;
        Ok(events)
    }

    /// O estado no evento `from` e o histórico depois dele.
    fn since(&self, from: u64) -> (Board, Vec<Event>) {
        let (old, new): (Vec<Event>, Vec<Event>) =
            self.log.iter().cloned().partition(|e| e.seq <= from);
        let start = Board::new(&self.map, Mode::Pgr);
        let base = replay(&start, &self.map, &old).unwrap_or_else(|why| bad(&format!("{why}")));
        (base, new)
    }

    fn last(&self) -> u64 {
        self.board.seq()
    }

    fn hash(&self) -> String {
        let hash = self.board.hash();
        format!("{hash:?}")
    }
}

fn targets(events: &[Event]) -> Vec<u64> {
    let of = |e: &Event| match e.kind {
        EventKind::Reverted { seq } if e.v == EVENT_VERSION => seq,
        _ => bad(&format!("{e:?}")),
    };
    events.iter().map(of).collect()
}

/// O passo e os três avisos dele saem num pedido só, do mais novo ao mais velho, com os números em seguida.
#[test]
fn the_block_goes_at_once() {
    let mut s = Story::new();
    let before = project(&s.board, &s.map, Audience::Players, None);
    let n = s.last() + 1;
    s.step(400);
    s.bump(false);
    s.bump(false);
    s.bump(true);
    let m = s.last();
    let events = s
        .undo(0, n, Some(m))
        .unwrap_or_else(|why| bad(&format!("{why}")));
    assert_eq!(targets(&events), [n + 3, n + 2, n + 1, n]);
    let seqs: Vec<u64> = events.iter().map(|e| e.seq).collect();
    assert_eq!(seqs, [m + 1, m + 2, m + 3, m + 4]);
    assert_eq!(s.last(), m + 4);
    assert_eq!(project(&s.board, &s.map, Audience::Players, None), before);
    // o seguinte desfaz o que veio antes do bloco
    let events = s.undo(0, n - 1, Some(n - 1));
    assert_eq!(events.map(|e| targets(&e)), Ok(vec![n - 1]));
}

/// As recusas do pedido com `ate`, e a ordem delas.
#[test]
fn the_refusals() {
    let mut s = Story::new();
    s.step(400);
    let a = s.last();
    s.bump(false);
    s.step(500);
    let b = s.last();
    s.bump(false);
    s.bump(false);
    let m = s.last();
    let no = |from, seq, until| s.clone().undo(from, seq, until).err();
    // o que muda o estado no meio
    assert_eq!(no(0, a, Some(m)), Some(Refusal::NotLast));
    // o `ate` que não é o último, também o que não existe, e o que vem antes do `evento`
    assert_eq!(no(0, b, Some(m - 1)), Some(Refusal::NotLast));
    assert_eq!(no(0, b, Some(m + 1)), Some(Refusal::NotLast));
    assert_eq!(no(0, b, Some(b)), Some(Refusal::NotLast));
    assert_eq!(no(0, m, Some(b)), Some(Refusal::NotLast));
    assert_eq!(no(0, m + 1, Some(m)), Some(Refusal::NotLast));
    assert_eq!(no(0, 0, Some(m)), Some(Refusal::NotLast));
    // sem o `ate`, só o último
    assert_eq!(no(0, b, None), Some(Refusal::NotLast));
    // o base entre os dois, ou no próprio evento: há um mais antigo que serve
    assert_eq!(no(b, b, Some(m)), Some(Refusal::OlderBase));
    assert_eq!(no(m - 1, b, Some(m)), Some(Refusal::OlderBase));
    assert_eq!(no(m, b, Some(m)), Some(Refusal::OlderBase));
    assert_eq!(no(m - 1, b, Some(m + 9)), Some(Refusal::OlderBase));
    assert_eq!(no(b - 1, b, Some(m)), None);
    // e sem o `ate` nada muda: com algo depois do base, o que está antes dele não é o último
    assert_eq!(no(m - 1, b, None), Some(Refusal::NotLast));
    // o que já foi desfeito, e o próprio desfazer
    let done = s.undo(0, m, None).map(|e| e[0].seq);
    let done = done.unwrap_or_else(|why| bad(&format!("{why}")));
    let no = |from, seq, until| s.clone().undo(from, seq, until).err();
    assert_eq!(no(0, m, Some(m)), Some(Refusal::NotLast));
    assert_eq!(no(0, b, Some(m)), Some(Refusal::NotLast));
    assert_eq!(no(0, done, Some(done)), Some(Refusal::UndoUndo));
    assert_eq!(no(0, b, Some(done)), Some(Refusal::NotLast));
    assert_eq!(no(0, b, Some(m - 1)), None);
    // só o Mestre, e o combate novo sem nada
    let start = Board::new(&s.map, Mode::Pgr);
    let ask = |role, seq| undo(&start, &s.map, role, &[], seq, Some(1)).err();
    assert_eq!(ask(Role::Player(7), 1), Some(Refusal::MasterOnly));
    assert_eq!(ask(Role::Master, 1), Some(Refusal::NothingToUndo));
    assert_eq!(ask(Role::Master, 0), Some(Refusal::NothingToUndo));
}

/// Cabem 256, um fechamento do Tick inteiro. Um a mais é recusado sem desfazer nada, e aí o simples ainda vale.
#[test]
fn the_most_at_once() {
    let mut s = Story::new();
    s.step(400);
    let n = s.last();
    for _ in 0..255 {
        s.bump(false);
    }
    let m = s.last();
    let all = s.clone().undo(0, n, Some(m)).map(|e| e.len());
    assert_eq!(all, Ok(256));
    s.bump(false);
    let (hash, len) = (s.hash(), s.log.len());
    assert_eq!(s.undo(0, n, Some(m + 1)), Err(Refusal::TooManyToUndo));
    assert_eq!((s.hash(), s.log.len()), (hash, len));
    // o que muda o estado no meio vem antes do excesso
    assert_eq!(s.undo(0, n - 1, Some(m + 1)), Err(Refusal::NotLast));
    let one = s.undo(0, m + 1, None).map(|e| targets(&e));
    assert_eq!(one, Ok(vec![m + 1]));
    assert_eq!(s.undo(0, n, Some(m)).map(|e| e.len()), Ok(256));
}

/// Pela intenção: o `ate` na leitura estrita, e a recusa, que não traz evento, hash nem instantâneo.
#[test]
fn the_wire() {
    let it = Intent::Undo {
        seq: 3,
        until: Some(5),
    };
    let text = r#"{"v":1,"tipo":"desfazer","evento":3,"ate":5}"#;
    assert_eq!(wire::intent_to_json(&it).as_deref(), Ok(text));
    assert_eq!(wire::intent_from_json(text), Ok(it));
    for ate in ["null", "-0", "-1", "1.0", "\"5\"", "9007199254740992"] {
        let text = format!(r#"{{"v":1,"tipo":"desfazer","evento":3,"ate":{ate}}}"#);
        assert!(wire::intent_from_json(&text).is_err(), "{ate}");
    }
    let mut s = Story::new();
    s.step(400);
    let n = s.last();
    for _ in 0..256 {
        s.bump(false);
    }
    let (base, log) = s.since(0);
    let base = base.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    let log: Vec<String> = log
        .iter()
        .map(|e| wire::event_to_json(e).unwrap_or_else(|e| bad(&format!("{e}"))))
        .collect();
    let ask = |seq: u64, until: u64, upto: usize| {
        let it = format!(r#"{{"v":1,"tipo":"desfazer","evento":{seq},"ate":{until}}}"#);
        let log = format!("[{}]", log[..upto].join(","));
        wire::undo_by_intent(&base, MAP, "mestre", &log, &it)
    };
    assert_eq!(
        ask(n, n + 256, log.len()),
        r#"{"recusa":"desfazer_demais","frase":"são eventos demais para desfazer de uma vez: desfaça um por um"}"#
    );
    assert_eq!(
        ask(n - 1, n + 256, log.len()),
        r#"{"recusa":"nao_e_o_ultimo","frase":"só o último evento que ainda vale se desfaz"}"#
    );
    let ok = ask(n, n + 1, log.len() - 255);
    let want = format!(
        r#"{{"eventos":[{{"v":1,"seq":{},"tipo":"desfeito","evento":{}}},{{"v":1,"seq":{},"tipo":"desfeito","evento":{n}}}],"hash":""#,
        n + 2,
        n + 1,
        n + 3
    );
    assert!(ok.starts_with(&want), "{ok}");
}

/// O lote do jogador é o mesmo tenha o Tick um aviso ou vários: um só com a vista inteira, ou nenhum se a vista não muda.
#[test]
fn the_players_cannot_count_the_bumps() {
    let batch = |bumps: usize, moves: bool| {
        let mut s = Story::new();
        if moves {
            s.step(400);
        } else {
            let to = p(800, 500);
            s.act(&Intent::Reposition { piece: 2, to });
        }
        let n = s.last();
        for _ in 0..bumps {
            s.bump(false);
        }
        let seen = project(&s.board, &s.map, Audience::Players, None);
        let m = s.last();
        let events = s
            .undo(0, n, Some(m))
            .unwrap_or_else(|why| bad(&format!("{why}")));
        filter(Some(&seen), &s.board, &s.map, Audience::Players, &events)
    };
    for moves in [true, false] {
        let one = batch(0, moves);
        assert_eq!(one.0.is_some(), moves);
        for bumps in [1, 5, 40] {
            assert_eq!(batch(bumps, moves), one);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Históricos sorteados, com desfeitos no meio e o base em qualquer lugar: o pedido com `ate` vale quando, e só quando,
    /// os de um por um valem e só o primeiro muda o estado, e dá os mesmos eventos e o mesmo estado, hash inclusive.
    #[test]
    fn the_block_is_the_same_as_one_by_one(
        acts in prop::collection::vec((0..6_u8, 60..600_i32), 1..14),
        (from, seq, until) in (0..12_u64, 0..18_u64, 0..18_u64),
        near in any::<bool>(),
    ) {
        let mut s = Story::new();
        for (kind, x) in acts {
            match kind {
                0 => s.step(x),
                1 => {
                    let last = s.log.iter().rev().find_map(|e| {
                        let gone = s.log.iter().any(|d| d.kind == EventKind::Reverted { seq: e.seq });
                        let undo = matches!(e.kind, EventKind::Reverted { .. });
                        (!gone && !undo && e.seq > 3).then_some(e.seq)
                    });
                    if let Some(last) = last {
                        prop_assert!(s.undo(0, last, None).is_ok());
                    }
                }
                _ => s.bump(kind == 2),
            }
        }
        let gone = |q: u64| s.log.iter().any(|d| d.kind == EventKind::Reverted { seq: q });
        let holds: Vec<&Event> = s.log.iter()
            .filter(|e| !gone(e.seq) && !matches!(e.kind, EventKind::Reverted { .. }))
            .collect();
        let until = if near { holds.last().map_or(until, |e| e.seq) } else { until };
        let from = from.min(s.last());
        let tail: Vec<&Event> = holds.iter().copied().filter(|e| e.seq >= seq).collect();
        let fits = tail.first().is_some_and(|e| e.seq == seq)
            && tail.last().is_some_and(|e| e.seq == until)
            && tail.iter().skip(1).all(|e| {
                matches!(e.kind, EventKind::Bumped { .. } | EventKind::BumpsOmitted { .. })
            });
        let mut block = s.clone();
        let answer = block.undo(from, seq, Some(until));
        // o histórico depois do base também pode desfazer algo dele, e aí nenhum desfazer parte desse base
        let into_base = s.log.iter().any(|e| {
            e.seq > from && matches!(e.kind, EventKind::Reverted { seq } if seq <= from)
        });
        if into_base || (from > 0 && seq <= from) {
            prop_assert_eq!(answer, Err(Refusal::OlderBase));
        } else if fits {
            let mut single = s.clone();
            let mut events = Vec::new();
            for e in tail.iter().rev() {
                match single.undo(0, e.seq, None) {
                    Ok(more) => events.extend(more),
                    Err(why) => prop_assert!(false, "{}", why),
                }
            }
            prop_assert_eq!(answer, Ok(events));
            prop_assert_eq!(block.hash(), single.hash());
            prop_assert_eq!(block.board, single.board);
        } else {
            prop_assert!(answer.is_err(), "{:?}", answer);
            prop_assert_eq!(block.log, s.log);
        }
    }
}
