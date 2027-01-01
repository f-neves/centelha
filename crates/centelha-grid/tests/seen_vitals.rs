//! O que o grupo recebe da Vida e das condições (ADR 0021, itens 6 e 7): a dos personagens sempre, a dos inimigos com o botão, e nada
//! que conte o que o Mestre não mostrou.

mod table;

use centelha_grid::board::number::{self, renumber_intent};
use centelha_grid::board::view::{Audience, Memory, SeenPiece, SeenVitals, project_with};
use centelha_grid::board::{
    Board, EventKind, HpGesture, Intent, Owner, Refusal, Role, Vitals, apply, preview, redo_piece,
    undo_piece, validate, wire,
};
use centelha_grid::clock::Mode;
use centelha_grid::map::Map;
use centelha_grid::wounds::{Harm, Wounds};
use proptest::prelude::*;
use serde_json::Value;
use table::{Done, MAP, World, arb_pick, bad, intent_of, p, piece, worlds};

const GM: Role = Role::Master;
const PLAYER: Role = Role::Player(7);
const KEY: &str = "000102030405060708090a0b0c0d0e0f";

fn hp(max: i32, nonlethal: i32, lethal: i32, aggravated: i32) -> Wounds {
    Wounds::new(max, nonlethal, lethal, aggravated).unwrap_or_else(|e| bad(&format!("{e:?}")))
}

fn hurt(piece: u32, n: i32) -> Intent {
    let gesture = HpGesture::Hurt(Harm::Lethal, n);
    Intent::Hp { piece, gesture }
}

fn give(piece: u32, hp: Option<Wounds>) -> Intent {
    Intent::AdjustHp { piece, hp }
}

fn mark(piece: u32, id: &str, shown: Option<bool>) -> Intent {
    let id = id.to_owned();
    Intent::Condition { piece, id, shown }
}

fn stay(piece: u32, on: bool) -> Intent {
    Intent::StaysUp { piece, on }
}

const FOES: fn(bool) -> Intent = |on| Intent::ShowFoes { on };

fn the_map() -> Map {
    Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")))
}

/// A 1 do jogador e a 3 do Mestre à vista uma da outra, e a 4 do Mestre atrás da parede, cada uma com 30 de Vida.
fn scene() -> (Map, World) {
    let m = the_map();
    let mut w = World::new(Board::new(&m, Mode::Pgr), &m);
    for (id, x, owner) in [
        (1, 300, Owner::Player(7)),
        (3, 420, Owner::Master),
        (4, 800, Owner::Master),
    ] {
        let it = Intent::PlaceWithHp {
            piece: id,
            body: piece(x, 450, owner),
            hp: hp(30, 0, 0, 0),
            hidden: false,
        };
        assert!(w.act(&m, GM, &it, false), "{id}");
    }
    (m, w)
}

/// Quantos lotes o gesto mandou.
fn sends(w: &mut World, m: &Map, it: &Intent) -> usize {
    let n = w.lots.len();
    assert!(w.act(m, GM, it, false), "{it:?}");
    let text = wire::view_to_json(&w.view).unwrap_or_default();
    assert_eq!(wire::view_from_json(&text).as_ref(), Ok(&w.view), "{text}");
    let bytes = w.board.encode().unwrap_or_default();
    assert_eq!(Board::read(&bytes, m).as_ref(), Ok(&w.board));
    w.lots.len() - n
}

fn seen(w: &World, id: u32) -> Option<&SeenPiece> {
    w.view.pieces.iter().find(|q| q.piece == id)
}

fn vitals(w: &World, id: u32) -> SeenVitals {
    seen(w, id)
        .map(|q| q.vitals.clone())
        .unwrap_or_else(|| bad("fora da vista"))
}

/// A Vida do personagem vai sempre, com cada marca; a do inimigo, só com o botão, e o desmaio dele, com o botão ou sem.
#[test]
fn whose_hp_the_party_sees() {
    let (m, mut w) = scene();
    assert_eq!(sends(&mut w, &m, &hurt(1, 5)), 1);
    assert_eq!(vitals(&w, 1).hp, Some(hp(30, 0, 5, 0)));
    // o inimigo à vista: ferir, curar, ajustar e segurar de pé não mandam nada
    for it in [hurt(3, 29), give(3, Some(hp(40, 1, 2, 3))), stay(3, true)] {
        assert_eq!(sends(&mut w, &m, &it), 0, "{it:?}");
    }
    assert_eq!(vitals(&w, 3), SeenVitals::default());
    // em 0 sem desmaiar, nada também: o grupo não sabe que algo o segura
    assert_eq!(sends(&mut w, &m, &hurt(3, 60)), 0);
    assert_eq!(sends(&mut w, &m, &stay(3, false)), 1);
    let down = SeenVitals {
        faint: true,
        ..SeenVitals::default()
    };
    assert_eq!(vitals(&w, 3), down);
    assert_eq!(sends(&mut w, &m, &hurt(3, 1)), 0);
    // o botão leva a Vida de todos os vistos num lote só; a do que está longe, não
    assert_eq!(sends(&mut w, &m, &FOES(true)), 1);
    assert_eq!(vitals(&w, 3).hp, Some(hp(40, 1, 63, 3)));
    assert!(w.board.shows_foes() && seen(&w, 4).is_none());
    assert_eq!(sends(&mut w, &m, &hurt(4, 50)), 0);
    assert_eq!(sends(&mut w, &m, &hurt(3, 1)), 1);
    let near = p(420, 600);
    let it = Intent::Reposition { piece: 4, to: near };
    assert_eq!(sends(&mut w, &m, &it), 1);
    let lies = SeenVitals {
        hp: Some(hp(30, 0, 50, 0)),
        faint: true,
        conditions: Vec::new(),
    };
    assert_eq!(vitals(&w, 4), lies);
    assert_eq!(sends(&mut w, &m, &FOES(false)), 1);
    assert_eq!(vitals(&w, 4), down);
    assert_eq!(vitals(&w, 1).hp, Some(hp(30, 0, 5, 0)));
}

/// O NPC aliado não conta como aliado aqui, nem mostrando as intenções.
#[test]
fn the_ally_is_a_foe_here() {
    let (m, mut w) = scene();
    for shows_intents in [false, true] {
        let it = Intent::Ally {
            piece: 3,
            shows_intents,
        };
        sends(&mut w, &m, &it);
        assert_eq!(seen(&w, 3).map(|q| q.own.is_some()), Some(shows_intents));
        assert_eq!(sends(&mut w, &m, &hurt(3, 1)), 0);
        assert_eq!(vitals(&w, 3).hp, None);
        sends(&mut w, &m, &FOES(true));
        assert!(vitals(&w, 3).hp.is_some());
        sends(&mut w, &m, &FOES(false));
    }
}

/// Sem inimigo com Vida à vista, o botão não manda nada, nos dois sentidos. O repetido se recusa, e só o Mestre o aperta.
#[test]
fn the_button_alone_tells_nothing() {
    let (m, mut w) = scene();
    let no = |w: &World, role, on| validate(&w.board, &m, role, &FOES(on)).err();
    assert_eq!(no(&w, PLAYER, true), Some(Refusal::MasterOnly));
    assert_eq!(no(&w, GM, false), Some(Refusal::SameFoesShown));
    sends(&mut w, &m, &give(3, None));
    assert_eq!(sends(&mut w, &m, &FOES(true)), 0);
    assert_eq!(no(&w, GM, true), Some(Refusal::SameFoesShown));
    let mut undone = w.clone();
    undone.turn(&m, true);
    assert!(!undone.board.shows_foes());
    undone.turn(&m, false);
    assert!(undone.board.shows_foes());
    // desfazer só uma peça não mexe no botão
    let (_, board) =
        undo_piece(&w.base, &m, GM, &w.log, 3).unwrap_or_else(|e| bad(&format!("{e}")));
    assert!(board.shows_foes() && board.vitals().get(3).is_some());
    // o evento repetido não se aplica, e o botão sozinho já se guarda e pesa no hash
    let mut b = Board::new(&m, Mode::Pgr);
    let bare = (b.hash(), b.encode().unwrap_or_default());
    let events = validate(&b, &m, GM, &FOES(true)).unwrap_or_default();
    assert_eq!(
        events.iter().map(|e| &e.kind).collect::<Vec<_>>(),
        [&EventKind::FoesShown { on: true }]
    );
    assert_eq!(apply(&mut b, &m, &events[0]), Ok(()));
    let mut again = events[0].clone();
    again.seq += 1;
    let before = b.clone();
    assert!(apply(&mut b, &m, &again).is_err());
    assert_eq!(b, before);
    assert_ne!(b.hash(), bare.0);
    let bytes = b.encode().unwrap_or_default();
    assert_eq!(bytes[3], 7);
    assert_eq!(Board::read(&bytes, &m), Ok(b.clone()));
    let mut off = bytes.clone();
    off.pop();
    off.push(0);
    assert!(Board::decode(&off).is_err());
    let mut third = events[0].clone();
    third.seq += 1;
    third.kind = EventKind::FoesShown { on: false };
    assert_eq!(apply(&mut b, &m, &third), Ok(()));
    assert_eq!(b.encode().unwrap_or_default()[3], bare.1[3]);
}

/// As condições à vista vão, em ordem, também as do inimigo; as ocultas, nunca.
#[test]
fn the_shown_conditions_go() {
    let (m, mut w) = scene();
    assert_eq!(sends(&mut w, &m, &mark(3, "sangrando", Some(true))), 1);
    assert_eq!(sends(&mut w, &m, &mark(3, "cego", Some(true))), 1);
    for id in [1, 3] {
        assert_eq!(sends(&mut w, &m, &mark(id, "amaldicoado", Some(false))), 0);
    }
    assert_eq!(vitals(&w, 3).conditions, ["cego", "sangrando"]);
    assert_eq!(vitals(&w, 3).hp, None);
    // esconder a que estava à vista a tira, e mostrar a oculta a põe
    assert_eq!(sends(&mut w, &m, &mark(3, "cego", Some(false))), 1);
    assert_eq!(sends(&mut w, &m, &mark(3, "amaldicoado", Some(true))), 1);
    assert_eq!(vitals(&w, 3).conditions, ["amaldicoado", "sangrando"]);
    // quem sai da vista deixa só a marca de onde estava
    let away = Intent::Hide {
        piece: 3,
        mark: true,
    };
    assert_eq!(sends(&mut w, &m, &away), 1);
    let last = w.lots.last().cloned().unwrap_or_default();
    assert!(last.contains("marca"), "{last}");
    assert!(!last.contains("sangrando"), "{last}");
}

/// O texto da peça na vista, letra por letra no que é novo, e o que a leitura recusa. Sem nada disso, o texto e o hash são os de antes.
#[test]
fn the_view_on_the_wire() {
    let (m, mut w) = scene();
    sends(&mut w, &m, &give(1, Some(hp(9, 1, 2, 6))));
    sends(&mut w, &m, &mark(1, "cego", Some(true)));
    sends(&mut w, &m, &mark(1, "surdo", Some(true)));
    let text = wire::view_to_json(&w.view).unwrap_or_default();
    let new = r#""vida":{"maxima":9,"nao_letal":1,"letal":2,"agravado":6},"desmaiada":true,"condicoes":["cego","surdo"],"dono":"#;
    assert!(text.contains(new), "{text}");
    for (from, to) in [
        (r#""desmaiada":true"#, r#""desmaiada":false"#),
        (r#""letal":2"#, r#""letal":1"#),
        (r#"["cego","surdo"]"#, "[]"),
        (r#"["cego","surdo"]"#, r#"["surdo","cego"]"#),
        (r#"["cego","surdo"]"#, r#"["cego","cego"]"#),
        (r#"["cego","surdo"]"#, r#"["Cego"]"#),
        (r#"["cego","surdo"]"#, "[1]"),
    ] {
        let odd = text.replacen(from, to, 1);
        assert_ne!(odd, text);
        assert!(wire::view_from_json(&odd).is_err(), "{odd}");
    }
    let many: Vec<String> = (0..17).map(|n| format!(r#""x{n:02}""#)).collect();
    let odd = text.replacen(r#""cego","surdo""#, &many.join(","), 1);
    assert!(wire::view_from_json(&odd).is_err());
    let null = r#""vida":{"maxima":9,"nao_letal":1,"letal":2,"agravado":6}"#;
    assert!(wire::view_from_json(&text.replacen(null, r#""vida":null"#, 1)).is_err());
    // cada campo pesa no hash
    let mut hashes = std::collections::BTreeSet::from([w.view.hash()]);
    let i = w.view.pieces.iter().position(|q| q.piece == 1).unwrap_or(0);
    let edits: [&dyn Fn(&mut SeenVitals); 8] = [
        &|v| v.hp = None,
        &|v| v.hp = Some(hp(8, 1, 2, 6)),
        &|v| v.hp = Some(hp(9, 2, 1, 6)),
        &|v| v.hp = Some(hp(9, 1, 6, 2)),
        &|v| v.faint = false,
        &|v| v.conditions.clear(),
        &|v| v.conditions = vec!["cego".into()],
        &|v| v.conditions = vec!["cegos".into(), "urdo".into()],
    ];
    for f in edits {
        let mut v = w.view.clone();
        f(&mut v.pieces[i].vitals);
        assert!(hashes.insert(v.hash()));
    }
    for it in [
        give(1, None),
        mark(1, "cego", None),
        mark(1, "surdo", None),
        give(3, None),
        give(4, None),
    ] {
        sends(&mut w, &m, &it);
    }
    let plain = wire::view_to_json(&w.view).unwrap_or_default();
    for word in ["vida", "desmaiada", "condicoes"] {
        assert!(!plain.contains(word));
    }
    // o enxame do grupo, com tudo, é a peça de mais campos
    let mut body = piece(300, 600, Owner::Player(7));
    body.swarm = Some(10);
    let it = Intent::PlaceWithHp {
        piece: 2,
        body,
        hp: hp(9, 1, 2, 6),
        hidden: false,
    };
    sends(&mut w, &m, &it);
    sends(&mut w, &m, &mark(2, "cego", Some(true)));
    let of = vitals(&w, 2);
    assert!(of.hp.is_some() && of.faint && of.conditions.len() == 1);
    let event = r#"{"v":2,"seq":4,"tipo":"vida_dos_inimigos","a_vista":true}"#;
    let read = wire::event_from_json(event).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(read.kind, EventKind::FoesShown { on: true });
    assert_eq!(wire::event_to_json(&read).as_deref(), Ok(event));
    let intent = r#"{"v":2,"tipo":"mostrar_vida","inimigos":true}"#;
    assert_eq!(wire::intent_from_json(intent), Ok(FOES(true)));
    assert_eq!(wire::intent_to_json(&FOES(true)).as_deref(), Ok(intent));
}

/// O aliado escondido dá vista ao grupo. Quando ele desmaia, some o que só ele via, e volta quando ele acorda. O lote não diz nada
/// dele, e a Vida que muda sem o derrubar não manda nada.
#[test]
fn the_hidden_ally_who_faints_takes_his_sight_away() {
    let (m, mut w) = scene();
    let it = Intent::PlaceHidden {
        piece: 2,
        body: piece(800, 600, Owner::Master),
    };
    assert_eq!(sends(&mut w, &m, &it), 0);
    sends(&mut w, &m, &FOES(true));
    assert_eq!(sends(&mut w, &m, &give(2, Some(hp(30, 0, 0, 0)))), 0);
    let it = Intent::Ally {
        piece: 2,
        shows_intents: true,
    };
    assert_eq!(sends(&mut w, &m, &it), 1);
    assert!(seen(&w, 4).is_some() && seen(&w, 2).is_none());
    assert_eq!(sends(&mut w, &m, &hurt(2, 5)), 0);
    for (it, sees) in [(hurt(2, 30), false), (give(2, Some(hp(30, 0, 1, 0))), true)] {
        assert_eq!(sends(&mut w, &m, &it), 1, "{it:?}");
        assert_eq!(seen(&w, 4).is_some(), sees);
        let last = w.lots.last().cloned().unwrap_or_default();
        assert!(!last.contains(r#""peca":2"#), "{last}");
    }
}

/// A prévia do jogador recusa a peça desmaiada como o servidor, e a que passou de 0 sem desmaiar anda nos dois.
#[test]
fn the_preview_knows_the_fainted() {
    let (m, mut w) = scene();
    let (players, _) = w.board.doors().players_map(&m);
    let walk = Intent::Move {
        piece: 1,
        route: vec![p(300, 450), p(300, 500)],
        expect: p(300, 450),
    };
    let both = |w: &World| {
        let here = preview::preview(&w.view, &players, PLAYER, &walk).err();
        assert_eq!(here, validate(&w.board, &m, PLAYER, &walk).err());
        here
    };
    assert_eq!(both(&w), None);
    sends(&mut w, &m, &hurt(1, 30));
    assert_eq!(both(&w), Some(Refusal::Fainted));
    sends(&mut w, &m, &stay(1, true));
    assert_eq!(vitals(&w, 1).hp, Some(hp(30, 0, 30, 0)));
    assert_eq!(both(&w), None);
}

/// Marca oculta, um Tick, e a marca desfeita só na peça: o grupo não recebe nada, nem na ida nem na volta.
#[test]
fn the_hidden_mark_leaves_no_trace_in_the_clock() {
    let m = the_map();
    let (mut w, _) = worlds(&m);
    let hidden = mark(1, "x1", Some(false));
    assert_eq!(sends(&mut w, &m, &hidden), 0);
    sends(&mut w, &m, &Intent::CloseTick);
    let was = (w.lots.clone(), w.view.clone());
    for redo in [false, true] {
        assert!(one_back(&mut w, &m, 1, redo).is_ok());
        assert_eq!(w.board.vitals().contains(1), redo);
        assert_eq!((&w.lots, &w.view), (&was.0, &was.1));
    }
}

/// O mesmo com outra mudança desfeita antes, que já devolveu o tempo da peça de outro Tick: nem o segundo desfazer nem o refazer dele
/// dizem nada. Na peça do jogador, com a marca, e no aliado que mostra as intenções, com a Vida.
#[test]
fn the_second_undo_leaves_no_trace_either() {
    let m = the_map();
    for (id, it) in [
        (1, mark(1, "cego", Some(false))),
        (3, give(3, Some(hp(30, 0, 5, 0)))),
    ] {
        let (mut w, _) = worlds(&m);
        if id == 3 {
            let shows_intents = true;
            sends(
                &mut w,
                &m,
                &Intent::Ally {
                    piece: 3,
                    shows_intents,
                },
            );
        }
        assert_eq!(sends(&mut w, &m, &it), 0);
        sends(&mut w, &m, &Intent::CloseTick);
        let to = p(300, 600);
        assert_eq!(sends(&mut w, &m, &Intent::Reposition { piece: id, to }), 1);
        sends(&mut w, &m, &Intent::CloseTick);
        let sent = w.lots.len();
        assert!(one_back(&mut w, &m, id, false).is_ok());
        assert_eq!(w.lots.len(), sent + 1);
        for redo in [false, true, false] {
            let was = (w.lots.clone(), w.view.clone());
            assert!(one_back(&mut w, &m, id, redo).is_ok());
            assert_eq!(w.board.vitals().contains(id), redo);
            assert_eq!((&w.lots, &w.view), (&was.0, &was.1), "{id}, {redo}");
            sends(&mut w, &m, &Intent::CloseTick);
        }
    }
}

/// Um gesto na Vida ou nas condições da peça `id`, pelos números sorteados.
fn vital(b: &Board, id: u32, &(kind, _, n, k): &(u8, usize, i32, i32)) -> Intent {
    let has = b.vitals().get(id).is_some_and(|v| v.hp.is_some());
    let does = |gesture| Intent::Hp { piece: id, gesture };
    let name = ["cego", "sangrando", "em-chamas", "morto"][(n % 4) as usize];
    match kind {
        0 | 1 if has => does(HpGesture::Hurt(Harm::Nonlethal, n)),
        2 | 3 if has => does(HpGesture::Hurt(Harm::Lethal, n)),
        4 if has => does(HpGesture::Hurt(Harm::Aggravated, n)),
        5 if has => does(HpGesture::KnockOut(n)),
        6 if has => does(HpGesture::Heal(n)),
        7 if has => does(HpGesture::HealAggravated(n)),
        8 if has => give(id, None),
        9 | 10 => mark(id, name, Some(k % 2 == 0)),
        11 => mark(id, name, None),
        14 | 15 => stay(id, kind == 14),
        _ => give(id, Some(hp(k, n / 3, n / 4, n / 5))),
    }
}

fn faint(b: &Board, id: u32) -> bool {
    b.vitals().get(id).is_some_and(Vitals::is_faint)
}

fn is_party(w: &World, id: u32) -> bool {
    let p = w.board.pieces().get(id);
    p.is_some_and(|p| matches!(p.owner, Owner::Player(_)))
}

/// O gesto que só o segundo mundo tem: a Vida de um inimigo, sem ele desmaiar nem acordar, ou uma marca oculta em qualquer peça.
fn only_here(w: &World, m: &Map, id: u32, pick: &(u8, usize, i32, i32)) -> Option<Intent> {
    let it = match (vital(&w.board, id, pick), pick.0) {
        (Intent::Condition { shown, .. }, _) => {
            // com nomes que o primeiro mundo não usa
            mark(
                id,
                ["x1", "x2"][(pick.2 % 2) as usize],
                shown.map(|_| false),
            )
        }
        (it, _) if !is_party(w, id) => it,
        _ => return None,
    };
    let mut after = w.board.clone();
    for e in validate(&w.board, m, GM, &it).ok()? {
        assert_eq!(apply(&mut after, m, &e), Ok(()));
    }
    (faint(&after, id) == faint(&w.board, id)).then_some(it)
}

/// A peça desmaia nos dois mundos, ou acorda: a do Mestre, cada um com a Vida dele.
fn faint_or_wake(m: &Map, (a, b): (&mut World, &mut World), id: u32, (n, k): (i32, i32)) {
    if !a.board.pieces().contains(id) {
        return;
    }
    let party = is_party(a, id);
    let (one, two) = if faint(&a.board, id) {
        (None, Some(hp(60, n / 3, 0, 1)))
    } else {
        if !party && b.board.vitals().get(id).is_some_and(|v| v.stays_up) {
            b.act(m, GM, &give(id, Some(hp(60, 0, 0, 0))), true);
            assert!(b.act(m, GM, &stay(id, false), true));
        }
        (Some(hp(10, 0, 10, 0)), Some(hp(k, k, n, 0)))
    };
    let two = if party { one } else { two };
    assert_eq!(
        a.act(m, GM, &give(id, one), false),
        b.act(m, GM, &give(id, two), false)
    );
}

/// O desfazer (ou o refazer) de uma peça só. Diz qual gesto saiu (ou voltou).
fn one_back(w: &mut World, m: &Map, id: u32, redo: bool) -> Result<u64, Refusal> {
    let f = if redo { redo_piece } else { undo_piece };
    let (events, board) = f(&w.base, m, GM, &w.log, id)?;
    let Some(EventKind::PieceBack { seq, .. }) = events.first().map(|e| e.kind.clone()) else {
        return bad("não é o da peça");
    };
    w.board = board;
    w.send(m, &events);
    let extra = w.done.iter().chain(&w.undone);
    let extra = extra.filter(|d| d.seqs.contains(&seq)).any(|d| d.extra);
    let seqs = events.iter().map(|e| e.seq).collect();
    w.done.push(Done { seqs, extra });
    w.log.extend(events);
    w.undone.clear();
    Ok(seq)
}

/// O mesmo desfazer (ou refazer) de uma peça nos dois mundos, `times` vezes seguidas, e o grupo recebe o mesmo.
fn back_in_two(
    m: &Map,
    (a, b): (&mut World, &mut World),
    id: u32,
    redo: bool,
    times: i32,
) -> Result<(), TestCaseError> {
    // o gesto comum pela ordem entre os comuns, o do começo pelo número, e nada no que é só do segundo mundo
    let gesture = |w: &World, seq: u64| {
        let mut all: Vec<&Done> = w.done.iter().chain(&w.undone).collect();
        all.sort_by_key(|d| d.seqs.clone());
        match all.iter().find(|d| d.seqs.contains(&seq)) {
            None => Some((true, seq)),
            Some(d) if d.extra => None,
            Some(_) => {
                let shared = all.iter().filter(|d| !d.extra);
                let older = shared.take_while(|d| !d.seqs.contains(&seq)).count();
                Some((false, u64::try_from(older).unwrap_or(0)))
            }
        }
    };
    for _ in 0..times {
        let (mut x, mut y) = (a.clone(), b.clone());
        let one = one_back(&mut x, m, id, redo).map(|seq| gesture(a, seq));
        let mut two = Err(Refusal::NothingToUndo);
        // o segundo mundo desfaz antes o que é só dele, e isso não manda nada
        for _ in 0..64 {
            let old = y.clone();
            two = one_back(&mut y, m, id, redo).map(|seq| gesture(b, seq));
            if two != Ok(None) {
                break;
            }
            prop_assert_eq!(&y.lots, &old.lots);
            prop_assert_eq!(&y.view, &old.view);
        }
        // o gesto que num mundo já não fazia diferença é pulado só nele: aí o Mestre fez outra coisa
        if one.is_err() || one != two {
            break;
        }
        (*a, *b) = (x, y);
        prop_assert_eq!(&a.view, &b.view);
        prop_assert_eq!(&a.lots, &b.lots);
    }
    Ok(())
}

/// O que o jogador ouve do servidor.
fn told(w: &World, it: &Intent) -> Value {
    let key = number::Key::from_hex(KEY).unwrap_or_else(|| bad("chave"));
    let it = renumber_intent(it, &|id| number::to_audience(&key, Audience::Players, id));
    let it = wire::intent_to_json(&it).unwrap_or_default();
    let bytes = w.board.encode().unwrap_or_default();
    let reply = wire::player_intent_seen(&bytes, MAP, "jogador:7", &it, KEY, "chao");
    let reply: Value = serde_json::from_str(&reply).unwrap_or_default();
    assert!(!reply["jogador"].is_null(), "{reply}");
    assert_ne!(reply["jogador"]["recusa"], "erro_do_servidor", "{reply}");
    reply["jogador"].clone()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    /// Com o botão desligado, dois mundos: o segundo tem, nos inimigos, Vidas que o primeiro não tem, também a de quem já entra com
    /// ela, e marcas ocultas em qualquer peça. A Vida dos personagens, as marcas à vista e quem desmaia são os mesmos nos dois. As
    /// vistas, os lotes e as respostas ao jogador são iguais, também no desfazer e no refazer, de todos e de uma peça só.
    #[test]
    fn the_foes_hp_in_two_worlds(
        steps in prop::collection::vec(
            (arb_pick(), (0..16_u8, 0..4_usize, 1..40_i32, 1..60_i32), 0..30_u8, arb_pick()),
            1..18,
        ),
    ) {
        let m = the_map();
        let (mut a, _) = worlds(&m);
        let mut b = a.clone();
        let ids = [1, 2, 3, 4];
        for (shared, only, what, asked) in &steps {
            let id = ids[only.1];
            let sent = b.lots.len();
            if let Some(it) = only_here(&b, &m, id, only) {
                prop_assert!(b.act(&m, GM, &it, true));
                prop_assert_eq!(b.lots.len(), sent, "{:?}", it);
                a.undone.clear();
            }
            match *what {
                0..=8 => {
                    let it = intent_of(&a.board, &ids, shared);
                    let with = match it {
                        Intent::Place { piece, body } if only.3 > 9 => {
                            Intent::PlaceWithHp { piece, body, hp: hp(only.3, only.3 / 2, 1, 0), hidden: false }
                        }
                        Intent::PlaceHidden { piece, body } if only.3 > 9 => {
                            Intent::PlaceWithHp { piece, body, hp: hp(only.3, only.3 / 2, 1, 0), hidden: true }
                        }
                        _ => it.clone(),
                    };
                    prop_assert_eq!(a.act(&m, GM, &it, false), b.act(&m, GM, &with, false));
                }
                // só na ida ou só na volta, e os dois passam pelo mesmo gesto comum
                9..=11 => {
                    let back = *what < 11;
                    prop_assert_eq!(a.turn_shared(&m, back), b.turn_shared(&m, back));
                }
                12..=14 => faint_or_wake(&m, (&mut a, &mut b), id, (only.2, only.3)),
                // a Vida do personagem e a marca à vista são dos dois
                15..=18 => {
                    let it = vital(&a.board, id, only);
                    let same = match it {
                        Intent::Condition { .. } => true,
                        _ => is_party(&a, id),
                    };
                    if same {
                        prop_assert_eq!(a.act(&m, GM, &it, false), b.act(&m, GM, &it, false), "{:?}", it);
                    }
                }
                24..=26 => {
                    let it = Intent::CloseTick;
                    prop_assert_eq!(a.act(&m, GM, &it, false), b.act(&m, GM, &it, false));
                }
                // a marca só do segundo mundo, uma mudança dos dois com Ticks no meio, e os desfazeres seguidos
                27.. => {
                    if b.act(&m, GM, &mark(id, "x3", Some(false)), true) {
                        a.undone.clear();
                    }
                    let to = p(100 + 25 * only.2, 300 + 5 * only.3);
                    for it in [Intent::CloseTick, Intent::Reposition { piece: id, to }, Intent::CloseTick] {
                        prop_assert_eq!(a.act(&m, GM, &it, false), b.act(&m, GM, &it, false));
                    }
                    back_in_two(&m, (&mut a, &mut b), id, false, 2)?;
                    back_in_two(&m, (&mut a, &mut b), id, true, 2)?;
                }
                // até três vezes seguidas
                _ => back_in_two(&m, (&mut a, &mut b), id, *what > 21, only.3 % 3 + 1)?,
            }
            prop_assert_eq!(&a.view, &b.view);
            prop_assert_eq!(&a.lots, &b.lots);
            let it = intent_of(&a.board, &ids, asked);
            prop_assert_eq!(told(&a, &it), told(&b, &it), "{:?}", it);
        }
    }

    /// Com o botão ligado, o que o Mestre faz com a Vida e as condições de quem o grupo não vê não manda nada: nem o desmaio, nem a
    /// marca à vista, nem a volta. Fora o aliado que desmaia ou acorda: ele é olho do grupo também escondido, e a vista dele vai e volta
    /// (`the_hidden_ally_who_faints_takes_his_sight_away`).
    #[test]
    fn out_of_sight_the_button_tells_nothing(
        steps in prop::collection::vec((arb_pick(), (0..16_u8, 0..4_usize, 1..40_i32, 1..60_i32)), 1..14),
    ) {
        let m = the_map();
        let (mut w, _) = worlds(&m);
        prop_assert!(w.act(&m, GM, &FOES(true), false));
        let ids = [1, 2, 3, 4];
        for (shared, only) in &steps {
            w.act(&m, GM, &intent_of(&w.board, &ids, shared), false);
            let id = ids[only.1];
            let it = vital(&w.board, id, only);
            let far = seen(&w, id).is_none();
            let (sent, was) = (w.lots.len(), faint(&w.board, id));
            let done = w.act(&m, GM, &it, false);
            let eye = w.board.allies().contains(id) && faint(&w.board, id) != was;
            if done && far && !eye {
                prop_assert_eq!(w.lots.len(), sent, "{:?}", it);
                w.turn(&m, true);
                prop_assert_eq!(w.lots.len(), sent);
                w.turn(&m, false);
                prop_assert_eq!(w.lots.len(), sent);
            }
            // a vista guardada é a que sairia do estado, e volta igual do texto
            let text = wire::view_to_json(&w.view).unwrap_or_default();
            let read = wire::view_from_json(&text);
            prop_assert_eq!(read.as_ref(), Ok(&w.view));
            let again = project_with(&w.board, &m, Audience::Players, Memory::View(&w.view));
            prop_assert_eq!(&again, &w.view);
        }
    }
}
