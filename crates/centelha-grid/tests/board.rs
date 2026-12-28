//! O estado da mesa e o instantâneo (ADR 0017, fatia 1): o instantâneo lido de volta é o mesmo estado, com o
//! mesmo hash, em relógios sorteados em todas as fases; a leitura confere o mapa e as portas; e a leitura estrita
//! recusa o arquivo quebrado, cada defeito com o seu erro.

use std::collections::BTreeMap;

use centelha_grid::board::{Board, BoardError, MAX_PIECES, Owner, Piece, VERSION};
use centelha_grid::clock::{
    Action, ActionKind, ById, Clock, ClockEvent, DeclareKey, Mode, OffBeat, Pace, entry, step,
};
use centelha_grid::door::{DoorAction, DoorActor, Doors};
use centelha_grid::ground::Support;
use centelha_grid::map::{MAX_BYTES, MAX_OPENINGS, Map};
use centelha_grid::tick::Field;
use centelha_grid::timing::Timing;
use centelha_grid::{Dir, Point};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

/// O gerador da bancada (o mesmo LCG da S2).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn range(&mut self, lo: i32, hi: i32) -> i32 {
        let span = u64::try_from(i64::from(hi) - i64::from(lo))
            .unwrap_or(1)
            .max(1);
        lo + i32::try_from(self.next() % span).unwrap_or(0)
    }
}

fn map_of(walls: &str) -> Map {
    let text = format!(
        r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}],
        "muros": [{walls}], "beiras": []}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
}

/// Uma sala com uma porta comum (muro 0) e uma secreta (muro 2).
fn room() -> Map {
    map_of(
        r#"{"de": [100, 100], "ate": [200, 100], "espessura": 10, "tipo": "porta", "estado": "aberta",
        "secreta": false, "quem_abre": "todos"},
        {"de": [200, 500], "ate": [400, 500], "espessura": 20, "tapa": true},
        {"de": [400, 500], "ate": [600, 500], "espessura": 20, "tipo": "porta", "estado": "fechada",
        "secreta": true, "quem_abre": "mestre"}"#,
    )
}

fn piece(r: &mut Lcg, id: u32) -> Piece {
    let mut dir = (0, 0);
    while dir == (0, 0) {
        dir = (r.range(-40, 41), r.range(-40, 41));
    }
    let movement_cm = r.range(150, 600);
    Piece {
        pos: Point::new(r.range(-2000, 2000), r.range(-2000, 2000))
            .unwrap_or_else(|_| bad("ponto")),
        radius: [25, 50, 100, 4096][(r.next() % 4) as usize],
        facing: Dir::new(dir.0, dir.1).unwrap_or_else(|_| bad("direção")),
        standing: !r.next().is_multiple_of(10),
        side: id % 3,
        overhead_lift: u32::try_from(r.range(0, 400)).unwrap_or(0),
        reach: [0, 100, 150, 300][(r.next() % 4) as usize],
        height: r.range(30, 400),
        support: [Support::Biped, Support::Quadruped, Support::Other][(r.next() % 3) as usize],
        owner: if r.next().is_multiple_of(3) {
            Owner::Master
        } else {
            Owner::Player(u32::try_from(r.range(0, 1_000_000)).unwrap_or(0))
        },
        pace: Pace {
            movement_cm,
            dash_cm: movement_cm + r.range(100, 400),
            run_cm: movement_cm * 2 + r.range(0, 300),
        },
        key: (!r.next().is_multiple_of(5)).then(|| DeclareKey {
            initiative: r.range(-5, 30),
            wits: r.range(-3, 6),
            alertness: r.range(0, 6),
            dexterity: r.range(0, 6),
            roll: u8::try_from(r.range(0, 7)).unwrap_or(0),
        }),
        swarm: None,
    }
}

fn action(r: &mut Lcg) -> Action {
    let lines = [(1, 1, 3), (2, 1, 3), (3, 1, 3), (9, 1, 2), (40, 2, 5)];
    let (w, b, rc) = lines[(r.next() % 5) as usize];
    let mut timing = Timing::new(w, b, rc).unwrap_or_else(|_| bad("régua"));
    if r.next().is_multiple_of(3) {
        timing = timing
            .aim(1 + u32::try_from(r.next() % 3).unwrap_or(0))
            .unwrap_or(timing);
    }
    let kind = match r.next() % 10 {
        0 => ActionKind::Run,
        1 => ActionKind::Jump,
        _ => {
            let ranged = r.next().is_multiple_of(3);
            ActionKind::Strike {
                charge: !ranged && r.next().is_multiple_of(3),
                jumping: r.next().is_multiple_of(4),
                off_hand_guard: r.next().is_multiple_of(4),
                dual: r.next().is_multiple_of(4),
                ranged,
                reload: ranged && r.next().is_multiple_of(2),
            }
        }
    };
    let timing = match kind {
        ActionKind::Strike { .. } => timing,
        _ => Timing::new(2, 1, 0).unwrap_or(timing),
    };
    Action { timing, kind }
}

/// Um evento sorteado da mesa; o espelho vem mais vezes, para as ações terem várias pausas.
fn event(r: &mut Lcg, piece: u32) -> ClockEvent {
    let cm = r.range(50, 400);
    let ticks = 1 + u32::try_from(r.next() % 3).unwrap_or(0);
    match r.next() % 10 {
        0 => ClockEvent::OffBeat {
            piece,
            what: OffBeat::Move { cm },
        },
        1 => ClockEvent::OffBeat {
            piece,
            what: OffBeat::AreaDodge { cm },
        },
        2 => ClockEvent::OffBeat {
            piece,
            what: OffBeat::Other { ticks },
        },
        3 => ClockEvent::Dropped { piece },
        4 => ClockEvent::GiveUp { piece },
        5 => ClockEvent::NoTarget { piece },
        6 => ClockEvent::Fall {
            piece,
            rest: ticks - 1,
        },
        _ => ClockEvent::Delay { piece, ticks },
    }
}

/// O estado lido de volta é o mesmo, com o mesmo hash; e, lido com o mapa, também.
fn round_trip(b: &Board, map: &Map) {
    let bytes = b
        .encode()
        .unwrap_or_else(|e| bad(&format!("devia gravar: {e}")));
    assert_eq!(Board::decode(&bytes).as_ref(), Ok(b));
    assert_eq!(Board::read(&bytes, map).map(|d| d.hash()), Ok(b.hash()));
    // a escrita é uma só: gravar de novo o lido dá os mesmos bytes
    assert_eq!(
        Board::decode(&bytes).and_then(|d| d.encode()),
        Ok(bytes.clone())
    );
}

/// Os relógios sorteados: peças com e sem entrada pela iniciativa, ações de todo tipo, os eventos da mesa e os
/// Ticks, com o estado lido de volta a cada passo.
#[test]
fn the_snapshot_reads_back_the_same_board() {
    let map = room();
    let mut seen_pauses = 0;
    for seed in 1..=24_u64 {
        let mut r = Lcg(seed);
        let tokens = 2 + u32::try_from(r.next() % 12).unwrap_or(0);
        let mode = if seed.is_multiple_of(4) {
            Mode::Simplified
        } else {
            Mode::Pgr
        };
        let mut clock = Clock::new(mode);
        let mut pieces = ById::new();
        let mut bodies = BTreeMap::new();
        let mut paces = ById::new();
        let entries = if seed.is_multiple_of(3) {
            let rolls: Vec<(u32, i32)> = (0..tokens).map(|id| (id * 7, r.range(2, 19))).collect();
            entry(1, &rolls)
        } else {
            ById::new()
        };
        for i in 0..tokens {
            // os números com buracos, e o último grande, para o LEB128 de vários bytes
            let id = if i + 1 == tokens { u32::MAX } else { i * 7 };
            let p = piece(&mut r, id);
            match entries.get(id) {
                Some(e) => clock.join_at(id, *e),
                None => clock.join(id),
            }
            bodies.insert(id, p.body());
            paces.insert(id, p.pace);
            pieces.insert(id, p);
        }
        // uma peça no tabuleiro fora do relógio
        pieces.insert(5, piece(&mut r, 5));
        let mut doors = Doors::new(&map);
        if seed.is_multiple_of(2) {
            let _ = doors.apply(&map, DoorActor::Master, DoorAction::Reveal, 2, &[]);
        }
        if seed.is_multiple_of(5) {
            let _ = doors.apply(&map, DoorActor::Master, DoorAction::Close, 0, &[]);
        }
        let ids: Vec<u32> = pieces.iter().map(|(&id, _)| id).collect();
        let mut seq = seed << 40;
        for _ in 0..12 {
            for &id in &ids {
                let e = if r.next().is_multiple_of(2) {
                    ClockEvent::Declare {
                        piece: id,
                        action: action(&mut r),
                    }
                } else {
                    event(&mut r, id)
                };
                if clock.apply(e).is_ok() {
                    seq += 1;
                }
            }
            let b = Board::from_parts(
                Board::map_hash(&map),
                seq,
                clock.clone(),
                doors.clone(),
                pieces.clone(),
            )
            .unwrap_or_else(|e| bad(&format!("devia montar: {e}")));
            round_trip(&b, &map);
            seen_pauses += usize::from(format!("{:?}", b.clock()).contains("pauses: [("));
            step(
                &mut clock,
                &bodies,
                &BTreeMap::new(),
                Field::default(),
                &paces,
            );
        }
    }
    // os sorteios passaram por ações com pausa do espelho
    assert!(seen_pauses > 10, "{seen_pauses}");
}

/// O combate novo grava e lê; o hash muda com o `seq`, com o mapa e com cada parte.
#[test]
fn the_new_board_and_the_hash() {
    let map = room();
    let b = Board::new(&map, Mode::Pgr);
    assert_eq!(b.seq(), 0);
    assert_eq!(b.map(), Board::map_hash(&map));
    assert_eq!(b.doors(), &Doors::new(&map));
    assert!(b.pieces().is_empty());
    assert_eq!(b.clock(), &Clock::new(Mode::Pgr));
    round_trip(&b, &map);
    let mut r = Lcg(9);
    let mut pieces = ById::new();
    pieces.insert(3, piece(&mut r, 3));
    let with = |seq: u64, map: u64, mode: Mode, pieces: &ById<Piece>| {
        Board::from_parts(
            map,
            seq,
            Clock::new(mode),
            Doors::new(&room()),
            pieces.clone(),
        )
        .unwrap_or_else(|_| bad("montar"))
        .hash()
    };
    let base = with(0, b.map(), Mode::Pgr, &ById::new());
    assert_eq!(base, b.hash());
    let others = [
        with(1, b.map(), Mode::Pgr, &ById::new()),
        with(0, b.map() ^ 1, Mode::Pgr, &ById::new()),
        with(0, b.map(), Mode::Simplified, &ById::new()),
        with(0, b.map(), Mode::Pgr, &pieces),
    ];
    for h in others {
        assert_ne!(h, base);
    }
    // o estado de cada porta e a revelação entram no hash
    let with_doors = |doors: &Doors| {
        Board::from_parts(
            b.map(),
            0,
            Clock::new(Mode::Pgr),
            doors.clone(),
            ById::new(),
        )
        .unwrap_or_else(|_| bad("montar"))
        .hash()
    };
    let mut closed = Doors::new(&map);
    assert_eq!(
        closed.apply(&map, DoorActor::Master, DoorAction::Close, 0, &[]),
        Ok(false)
    );
    let mut opened = Doors::new(&map);
    assert_eq!(
        opened.apply(&map, DoorActor::Master, DoorAction::Open, 2, &[]),
        Ok(false)
    );
    let mut shown = Doors::new(&map);
    assert_eq!(
        shown.apply(&map, DoorActor::Master, DoorAction::Reveal, 2, &[]),
        Ok(true)
    );
    let door_hashes = [
        with_doors(&Doors::new(&map)),
        with_doors(&closed),
        with_doors(&opened),
        with_doors(&shown),
    ];
    assert_eq!(door_hashes[0], base);
    for (k, h) in door_hashes.iter().enumerate() {
        for g in &door_hashes[k + 1..] {
            assert_ne!(h, g);
        }
    }
    // cada campo da peça entra no hash
    let p = piece(&mut r, 3);
    let one = |q: Piece| {
        let mut ps = ById::new();
        ps.insert(3, q);
        with(0, b.map(), Mode::Pgr, &ps)
    };
    let h = one(p);
    let mut changed = vec![
        Piece {
            pos: Point::new(p.pos.x() + 1, p.pos.y()).unwrap_or(p.pos),
            ..p
        },
        Piece {
            pos: Point::new(p.pos.x(), p.pos.y() + 1).unwrap_or(p.pos),
            ..p
        },
        Piece {
            radius: p.radius % 4096 + 1,
            ..p
        },
        Piece {
            facing: Dir::new(7, 3).unwrap_or(p.facing),
            ..p
        },
        Piece {
            facing: Dir::new(3, 7).unwrap_or(p.facing),
            ..p
        },
        Piece {
            standing: !p.standing,
            ..p
        },
        Piece {
            side: p.side + 1,
            ..p
        },
        Piece {
            overhead_lift: p.overhead_lift + 1,
            ..p
        },
        Piece {
            reach: p.reach + 1,
            ..p
        },
        Piece {
            height: p.height + 1,
            ..p
        },
        Piece {
            owner: Owner::Player(77),
            ..p
        },
        Piece {
            owner: Owner::Player(78),
            ..p
        },
        Piece {
            pace: Pace {
                movement_cm: p.pace.movement_cm + 1,
                ..p.pace
            },
            ..p
        },
        Piece {
            pace: Pace {
                dash_cm: p.pace.dash_cm + 1,
                ..p.pace
            },
            ..p
        },
        Piece {
            pace: Pace {
                run_cm: p.pace.run_cm + 1,
                ..p.pace
            },
            ..p
        },
        Piece { key: None, ..p },
        Piece {
            swarm: Some(1),
            ..p
        },
        Piece {
            swarm: Some(2),
            ..p
        },
        Piece {
            swarm: Some(2),
            standing: !p.standing,
            ..p
        },
    ];
    let k = DeclareKey {
        initiative: 1,
        wits: 2,
        alertness: 3,
        dexterity: 4,
        roll: 5,
    };
    changed.extend([
        Piece { key: Some(k), ..p },
        Piece {
            key: Some(DeclareKey { initiative: 9, ..k }),
            ..p
        },
        Piece {
            key: Some(DeclareKey { wits: 9, ..k }),
            ..p
        },
        Piece {
            key: Some(DeclareKey { alertness: 9, ..k }),
            ..p
        },
        Piece {
            key: Some(DeclareKey { dexterity: 9, ..k }),
            ..p
        },
        Piece {
            key: Some(DeclareKey { roll: 6, ..k }),
            ..p
        },
    ]);
    for s in [Support::Biped, Support::Quadruped, Support::Other] {
        changed.push(Piece { support: s, ..p });
    }
    let mut hashes: Vec<u64> = changed.iter().map(|&q| one(q)).collect();
    hashes.push(h);
    let n = hashes.len();
    hashes.sort_unstable();
    hashes.dedup();
    // o apoio sorteado repete um dos três: um hash igual a menos
    assert_eq!(hashes.len(), n - 1);
    for q in changed {
        let mut ps = ById::new();
        ps.insert(3, q);
        let b = Board::from_parts(b.map(), 0, Clock::new(Mode::Pgr), Doors::new(&map), ps)
            .unwrap_or_else(|_| bad("montar"));
        round_trip(&b, &map);
    }
}

/// O enxame no instantâneo: o byte do "de pé" ganha 2, e o raio do indivíduo vem logo depois. A peça comum grava os mesmos
/// bytes de antes. O raio fora de 1 ao da base, e o byte fora de 0 a 3, não se leem.
#[test]
fn the_swarm_in_the_snapshot() {
    let map = room();
    let mut r = Lcg(7);
    let base = Piece {
        standing: true,
        radius: 23,
        side: 5,
        swarm: None,
        ..piece(&mut r, 3)
    };
    let bytes = |q: Piece| {
        let mut ps = ById::new();
        ps.insert(3, q);
        let b = Board::from_parts(
            Board::map_hash(&map),
            0,
            Clock::new(Mode::Pgr),
            Doors::new(&map),
            ps,
        );
        b.and_then(|b| b.encode()).unwrap_or_else(|_| bad("gravar"))
    };
    let (plain, swarm) = (
        bytes(base),
        bytes(Piece {
            swarm: Some(4),
            ..base
        }),
    );
    let at = (0..plain.len())
        .find(|&i| plain[i] != swarm[i])
        .unwrap_or_else(|| bad("iguais"));
    // o raio 4 em zigue-zague é 8
    assert_eq!((plain[at], &swarm[at..at + 2]), (1, &[3, 8][..]));
    assert_eq!(plain[at + 1..], swarm[at + 2..]);
    assert_eq!(
        bytes(Piece {
            swarm: Some(4),
            standing: false,
            ..base
        })[at],
        2
    );
    let read = |change: &dyn Fn(&mut Vec<u8>)| {
        let mut b = swarm.clone();
        change(&mut b);
        Board::decode(&b).map(|b| b.pieces().get(3).and_then(|p| p.swarm))
    };
    assert_eq!(read(&|_| {}), Ok(Some(4)));
    assert_eq!(read(&|b| b[at + 1] = 46), Ok(Some(23)));
    for (i, v) in [(at + 1, 0), (at + 1, 48), (at + 1, 1), (at, 5), (at, 4)] {
        assert_eq!(read(&|b| b[i] = v), Err(BoardError::Invalid), "{i} {v}");
    }
    for (swarm, fits) in [
        (None, true),
        (Some(0), false),
        (Some(1), true),
        (Some(23), true),
        (Some(24), false),
    ] {
        assert_eq!(Piece { swarm, ..base }.is_valid(), fits, "{swarm:?}");
    }
}

/// O instantâneo é de um mapa: outro mapa, ou portas que não são as dele, dão `MapMismatch`.
#[test]
fn the_snapshot_is_of_one_map() {
    let map = room();
    let b = Board::new(&map, Mode::Pgr);
    let bytes = b.encode().unwrap_or_else(|_| bad("gravar"));
    let other = map_of(
        r#"{"de": [100, 100], "ate": [200, 100], "espessura": 10, "tipo": "porta", "estado": "aberta",
        "secreta": false, "quem_abre": "todos"}"#,
    );
    assert_eq!(Board::read(&bytes, &other), Err(BoardError::MapMismatch));
    // as mesmas aberturas, e uma parede a mais: outro mapa pelo hash
    let wider = map_of(
        r#"{"de": [100, 100], "ate": [200, 100], "espessura": 10, "tipo": "porta", "estado": "aberta",
        "secreta": false, "quem_abre": "todos"},
        {"de": [200, 500], "ate": [400, 500], "espessura": 20, "tapa": true},
        {"de": [400, 500], "ate": [600, 500], "espessura": 20, "tipo": "porta", "estado": "fechada",
        "secreta": true, "quem_abre": "mestre"},
        {"de": [700, 700], "ate": [900, 700], "espessura": 20, "tapa": true}"#,
    );
    assert_eq!(Doors::new(&wider), Doors::new(&map));
    assert_eq!(Board::read(&bytes, &wider), Err(BoardError::MapMismatch));
    assert_eq!(Board::read(&bytes, &map).map(|d| d.hash()), Ok(b.hash()));
    // o mapa certo pelo hash, e as portas de outro mapa
    let fake = |doors: Doors| {
        Board::from_parts(b.map(), 0, Clock::new(Mode::Pgr), doors, ById::new())
            .and_then(|d| d.encode())
            .unwrap_or_else(|_| bad("gravar"))
    };
    assert_eq!(
        Board::read(&fake(Doors::new(&other)), &map),
        Err(BoardError::MapMismatch)
    );
    // as mesmas portas, mas revelada a comum
    let mut bytes = fake(Doors::new(&map));
    // as portas, as ordens (nenhuma), as escondidas (nenhuma) e os aliados (nenhum) no fim
    let at = bytes.len() - 10;
    assert_eq!(&bytes[at..], &[0, 0, 0, 2, 1, 0, 0, 0, 0, 0]);
    bytes[at + 2] = 1;
    assert_eq!(Board::read(&bytes, &map), Err(BoardError::MapMismatch));
    // e revelada a secreta, que vale
    bytes[at + 2] = 0;
    bytes[at + 5] = 1;
    assert!(Board::read(&bytes, &map).is_ok());
}

fn n(v: usize) -> u64 {
    u64::try_from(v).unwrap_or(u64::MAX)
}

/// O LEB128 de `v`.
fn leb(mut v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let low = u8::try_from(v % 128).unwrap_or(0);
        v /= 128;
        if v == 0 {
            out.push(low);
            return out;
        }
        out.push(low + 128);
    }
}

/// O zigue-zague de `v`.
fn zz(v: i64) -> Vec<u8> {
    leb(u64::from_ne_bytes(((v << 1) ^ (v >> 63)).to_ne_bytes()))
}

/// A versão do combate sem porta fora de como o mapa a fez.
const PLAIN: u8 = 3;

/// O cabeçalho: a marca, a versão, o mapa e o `seq` 0.
fn head() -> Vec<u8> {
    let mut out = b"CGB".to_vec();
    out.push(PLAIN);
    out.extend_from_slice(&[0; 8]);
    out.push(0);
    out
}

/// O relógio vazio no Tick 1 do P/G/R.
const NO_CLOCK: [u8; 3] = [1, 0, 0];

/// Uma peça do tabuleiro de raio 1, altura 1, de pé, do Mestre, sem chaves, olhando para (1, 0).
fn plain_piece() -> Vec<u8> {
    let mut out = Vec::new();
    for v in [0, 0, 1, 1, 0] {
        out.extend(zz(v));
    }
    out.push(1);
    out.extend([0, 0]);
    out.extend(zz(0));
    out.extend(zz(1));
    out.extend([0, 0]);
    for _ in 0..3 {
        out.extend(zz(0));
    }
    out.push(0);
    out
}

/// O arquivo inteiro com o relógio e as peças dados, sem portas, sem ordens, sem escondidas e sem aliados.
fn file(clock: &[u8], pieces: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = head();
    out.extend_from_slice(clock);
    out.push(0);
    out.extend(leb(n(pieces.len())));
    for (id, p) in pieces {
        out.extend(leb(u64::from(*id)));
        out.extend_from_slice(p);
    }
    // sem ordens pendentes, sem escondidas e sem aliados
    out.extend([0, 0, 0]);
    out
}

/// Uma peça do relógio sem ação, com o resto em zero.
fn idle_clock_piece(id: u32) -> Vec<u8> {
    let mut out = leb(u64::from(id));
    out.extend([0; 9]);
    out
}

/// A leitura e o pico de memória dela, em bytes.
fn read(bytes: &[u8]) -> (Result<Board, BoardError>, u64) {
    let mut out = Err(BoardError::Truncated);
    let info = allocation_counter::measure(|| out = Board::decode(bytes));
    (out, info.bytes_max)
}

/// Cada defeito do arquivo tem o seu erro.
#[test]
fn the_broken_files() {
    let plain = file(&NO_CLOCK, &[(4, plain_piece())]);
    assert!(Board::decode(&plain).is_ok());
    let edit = |at: usize, b: u8| {
        let mut f = plain.clone();
        f[at] = b;
        f
    };
    let piece_at = head().len() + NO_CLOCK.len() + 3;
    let mut cases: Vec<(Vec<u8>, BoardError)> = vec![
        (Vec::new(), BoardError::Magic),
        (b"CG".to_vec(), BoardError::Magic),
        (edit(0, b'X'), BoardError::Magic),
        (edit(3, VERSION + 1), BoardError::Version(VERSION + 1)),
        // a nova sem a parte dela
        (edit(3, VERSION), BoardError::Truncated),
        // sem a contagem dos aliados, ou também sem a das escondidas e a das ordens, acaba no meio; sem mais um
        // byte, a peça já não cabe na contagem; cortado antes da contagem do relógio, acaba no meio
        (plain[..plain.len() - 1].to_vec(), BoardError::Truncated),
        (plain[..plain.len() - 2].to_vec(), BoardError::Truncated),
        (plain[..plain.len() - 3].to_vec(), BoardError::Truncated),
        (plain[..plain.len() - 4].to_vec(), BoardError::Count),
        (plain[..15].to_vec(), BoardError::Truncated),
        (plain[..10].to_vec(), BoardError::Truncated),
        ([plain.clone(), vec![0]].concat(), BoardError::Trailing),
        (vec![0; MAX_BYTES + 1], BoardError::TooBig),
        // o modo que não existe
        (edit(head().len() + 1, 2), BoardError::Invalid),
        // o raio 0 e a altura 0
        (edit(piece_at + 2, 0), BoardError::Invalid),
        (edit(piece_at + 9, 0), BoardError::Invalid),
        // a direção (2, 0), que não é reduzida, e a (0, 0)
        (edit(piece_at + 3, 4), BoardError::Invalid),
        (edit(piece_at + 3, 0), BoardError::Invalid),
        // de pé, o apoio e o dono fora da lista
        (edit(piece_at + 5, 2), BoardError::Invalid),
        (edit(piece_at + 10, 3), BoardError::Invalid),
        (edit(piece_at + 11, 2), BoardError::Invalid),
        (edit(piece_at + 15, 2), BoardError::Invalid),
        // o alcance negativo e os três passos negativos
        (edit(piece_at + 8, 1), BoardError::Invalid),
        (edit(piece_at + 12, 1), BoardError::Invalid),
        (edit(piece_at + 13, 1), BoardError::Invalid),
        (edit(piece_at + 14, 1), BoardError::Invalid),
    ];
    // o seq com byte sobrando, e o que passa de 64 bits
    let mut f = plain.clone();
    f.splice(12..13, [0x80, 0x00]);
    cases.push((f, BoardError::NotMinimal));
    let mut f = plain.clone();
    f.splice(12..13, [0xff; 9].into_iter().chain([0x02]));
    cases.push((f, BoardError::Overflow));
    // o Tick que não cabe em u32
    cases.push((
        file(&[leb(1 << 32), vec![0, 0]].concat(), &[]),
        BoardError::Overflow,
    ));
    // a peça repetida e fora de ordem, no tabuleiro e no relógio
    cases.push((
        file(&NO_CLOCK, &[(4, plain_piece()), (4, plain_piece())]),
        BoardError::Order,
    ));
    cases.push((
        file(&NO_CLOCK, &[(4, plain_piece()), (3, plain_piece())]),
        BoardError::Order,
    ));
    let two = |a: u32, b: u32| [vec![1, 0, 2], idle_clock_piece(a), idle_clock_piece(b)].concat();
    cases.push((file(&two(4, 4), &[(4, plain_piece())]), BoardError::Order));
    // a peça do relógio que não está no tabuleiro
    cases.push((file(&two(4, 6), &[(4, plain_piece())]), BoardError::Invalid));
    assert!(Board::decode(&file(&two(4, 6), &[(4, plain_piece()), (6, plain_piece())])).is_ok());
    // as travas e os sinais da peça do relógio
    let mut clock = [vec![1, 0, 1], idle_clock_piece(4)].concat();
    clock[6] = 4;
    cases.push((file(&clock, &[(4, plain_piece())]), BoardError::Invalid));
    let running = |kind: u8, flags: u8, timing: [u8; 3], pauses: &[(u8, u8)]| {
        let mut out = vec![1, 0, 1, 4, 1, kind, flags];
        out.extend(timing);
        out.push(0);
        out.extend(leb(n(pauses.len())));
        for &(s, l) in pauses {
            out.extend([s, l]);
        }
        out.extend([0; 8]);
        file(&out, &[(4, plain_piece())])
    };
    assert!(Board::decode(&running(0, 63, [1, 1, 1], &[(0, 1), (1, 2), (5, 1)])).is_ok());
    assert!(Board::decode(&running(1, 0, [2, 1, 0], &[])).is_ok());
    cases.extend([
        (running(0, 64, [1, 1, 1], &[]), BoardError::Invalid),
        (running(1, 1, [2, 1, 0], &[]), BoardError::Invalid),
        (running(2, 1, [2, 1, 0], &[]), BoardError::Invalid),
        (running(3, 0, [2, 1, 0], &[]), BoardError::Invalid),
        // a régua sem Preparo
        (running(0, 0, [0, 1, 1], &[]), BoardError::Invalid),
        // a pausa vazia, a que começa dentro da anterior
        (running(0, 0, [1, 1, 1], &[(0, 0)]), BoardError::Invalid),
        (
            running(0, 0, [1, 1, 1], &[(0, 2), (1, 1)]),
            BoardError::Invalid,
        ),
    ]);
    // as pausas que passam do teto do ciclo: 3 de régua e 998 de pausa
    let mut long = vec![1, 0, 1, 4, 1, 0, 0, 1, 1, 1, 0, 2, 0];
    long.extend(leb(500));
    long.extend(leb(500));
    long.extend(leb(498));
    long.extend([0; 8]);
    let mut ok = long.clone();
    cases.push((file(&long, &[(4, plain_piece())]), BoardError::Invalid));
    let at = ok.len() - 8 - 2;
    ok.splice(at..at + 2, leb(497));
    assert!(Board::decode(&file(&ok, &[(4, plain_piece())])).is_ok());
    // as ordens pendentes (fatia 3): a peça 4 no relógio, e a ordem trocada no fim do arquivo
    let in_clock = [vec![1, 0, 1], idle_clock_piece(4)].concat();
    let ordered = |orders: &[u8]| {
        let mut f = file(&in_clock, &[(4, plain_piece()), (6, plain_piece())]);
        f.truncate(f.len() - 3);
        f.extend_from_slice(orders);
        f.extend([0, 0]);
        f
    };
    let go_to =
        |id: u8, speed: i64, jump: u8| [vec![id, 0], zz(10), zz(0), zz(speed), vec![jump]].concat();
    let one = |o: Vec<u8>| [vec![1], o].concat();
    assert!(Board::decode(&ordered(&one(go_to(4, 100, 1)))).is_ok());
    assert!(Board::decode(&ordered(&one([vec![4, 3, 6], zz(100)].concat()))).is_ok());
    assert!(
        Board::decode(&ordered(&one([
            vec![4, 1, 1],
            zz(5),
            zz(5),
            zz(100),
            vec![0]
        ]
        .concat())))
        .is_ok()
    );
    cases.extend([
        // a peça fora do relógio, o tipo que não existe, o passo negativo e acima do teto, o salto fora da lista
        (ordered(&one(go_to(6, 100, 0))), BoardError::Invalid),
        (
            ordered(&one([vec![4, 4, 6], zz(100)].concat())),
            BoardError::Invalid,
        ),
        (ordered(&one(go_to(4, -1, 0))), BoardError::Invalid),
        (ordered(&one(go_to(4, 100_001, 0))), BoardError::Invalid),
        (ordered(&one(go_to(4, 100, 2))), BoardError::Invalid),
        // o alvo que não existe, e a própria peça
        (
            ordered(&one([vec![4, 3, 9], zz(100)].concat())),
            BoardError::Invalid,
        ),
        (
            ordered(&one([vec![4, 2, 4], zz(100), vec![0]].concat())),
            BoardError::Invalid,
        ),
        // a ordem repetida
        (
            ordered(&[vec![2], go_to(4, 100, 0), go_to(4, 100, 0)].concat()),
            BoardError::Order,
        ),
        // o caminho que passa do teto de pontos, e o que não cabe
        (
            ordered(&one([vec![4, 1], leb(257), vec![0; 2 * 257 + 2]].concat())),
            BoardError::TooMany,
        ),
        (
            ordered(&one([vec![4, 1], leb(200), vec![0; 3]].concat())),
            BoardError::Count,
        ),
    ]);
    // as escondidas (fatia d2): a peça 4 do Mestre e a 6 de um jogador, e a lista trocada no fim do arquivo
    let mut player = plain_piece();
    player[11] = 1;
    player.insert(12, 7);
    let hidden = |list: &[u8]| {
        let mut f = file(&NO_CLOCK, &[(4, plain_piece()), (6, player.clone())]);
        f.truncate(f.len() - 2);
        f.extend_from_slice(list);
        f.push(0);
        f
    };
    assert!(Board::decode(&hidden(&[0])).is_ok());
    let read = Board::decode(&hidden(&[1, 4, 1])).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(read.hidden().get(4), Some(&true));
    assert_eq!(read.encode().ok(), Some(hidden(&[1, 4, 1])));
    cases.extend([
        // a marca fora da lista, a peça que não existe, a de jogador, a repetida e fora de ordem
        (hidden(&[1, 4, 2]), BoardError::Invalid),
        (hidden(&[1, 5, 0]), BoardError::Invalid),
        (hidden(&[1, 6, 0]), BoardError::Invalid),
        (hidden(&[2, 4, 0, 4, 0]), BoardError::Order),
        // a contagem que não cabe
        (hidden(&[2, 4, 0]), BoardError::Count),
    ]);
    // os aliados (fatia d3): a lista no fim do arquivo, com as mesmas regras
    let allies = |list: &[u8]| {
        let mut f = file(&NO_CLOCK, &[(4, plain_piece()), (6, player.clone())]);
        f.pop();
        f.extend_from_slice(list);
        f
    };
    let read = Board::decode(&allies(&[1, 4, 0])).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(read.allies().get(4), Some(&false));
    assert_eq!(read.encode().ok(), Some(allies(&[1, 4, 0])));
    // escondida e aliada ao mesmo tempo
    let mut f = hidden(&[1, 4, 1]);
    f.pop();
    f.extend([1, 4, 1]);
    let both = Board::decode(&f).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(both.hidden().get(4), Some(&true));
    assert_eq!(both.allies().get(4), Some(&true));
    cases.extend([
        // as intenções fora da lista, a peça que não existe, a de jogador, a repetida e fora de ordem
        (allies(&[1, 4, 2]), BoardError::Invalid),
        (allies(&[1, 5, 0]), BoardError::Invalid),
        (allies(&[1, 6, 0]), BoardError::Invalid),
        (allies(&[2, 4, 0, 4, 0]), BoardError::Order),
        // a contagem que não cabe
        (allies(&[2, 4, 0]), BoardError::Count),
    ]);
    // a versão 1 acaba nas ordens e a 2 nas escondidas: dão o estado sem o que falta; com as listas, sobra
    for (version, cut) in [(1, 2), (2, 1)] {
        let mut old = plain.clone();
        old[3] = version;
        old.truncate(old.len() - cut);
        let read = Board::decode(&old).unwrap_or_else(|e| bad(&format!("{e}")));
        assert!(read.hidden().is_empty() && read.allies().is_empty());
        assert_eq!(read.encode().ok(), Some(plain.clone()));
        let mut f = plain.clone();
        f[3] = version;
        cases.push((f, BoardError::Trailing));
    }
    // a versão 0 não existe
    cases.push((edit(3, 0), BoardError::Version(0)));
    for (bytes, want) in &cases {
        assert_eq!(Board::decode(bytes).err(), Some(*want), "{bytes:?}");
    }
}

/// A contagem que o arquivo dá e zeros até 4 MiB, depois de `before`.
fn hostile(before: &[u8], count: u64) -> Vec<u8> {
    let mut out = before.to_vec();
    out.extend(leb(count));
    out.resize(MAX_BYTES, 0);
    out
}

/// O arquivo hostil não ocupa memória: a leitura recusa cedo, e o pico fica abaixo de 1 MiB (um quarto do
/// arquivo). O pico vem do `allocation_counter::measure`, que conta só a thread que mede.
#[test]
fn the_hostile_files_are_refused_early_and_small() {
    let left = |before: &[u8]| n(MAX_BYTES - before.len() - 4);
    let clock_head = [head(), vec![1, 0]].concat();
    let one_running = [head(), vec![1, 0, 1, 4, 1, 0, 0, 1, 1, 1, 0]].concat();
    let no_doors = [head(), NO_CLOCK.to_vec()].concat();
    let no_pieces = [head(), NO_CLOCK.to_vec(), vec![0]].concat();
    let cases = [
        // as peças do relógio: a contagem que cabe nos bytes, mas passa do teto; a que não cabe; e o teto
        // cheio de zeros, em que a segunda peça repete a primeira
        (
            hostile(&clock_head, left(&clock_head) / 10),
            BoardError::TooMany,
        ),
        (hostile(&clock_head, left(&clock_head)), BoardError::Count),
        (hostile(&clock_head, n(MAX_PIECES)), BoardError::Order),
        // as pausas de uma ação: a que não cabe, e a que cabe e começa com uma pausa vazia
        (hostile(&one_running, left(&one_running)), BoardError::Count),
        (
            hostile(&one_running, left(&one_running) / 2),
            BoardError::Invalid,
        ),
        // as portas: além do teto, e o teto cheio de zeros (a segunda repete o muro 0)
        (hostile(&no_doors, left(&no_doors) / 3), BoardError::TooMany),
        (hostile(&no_doors, n(MAX_OPENINGS)), BoardError::Order),
        // as peças do tabuleiro: além do teto, a que não cabe, e o teto cheio de zeros (raio 0)
        (
            hostile(&no_pieces, left(&no_pieces) / 17),
            BoardError::TooMany,
        ),
        (hostile(&no_pieces, left(&no_pieces)), BoardError::Count),
        (hostile(&no_pieces, n(MAX_PIECES)), BoardError::Invalid),
    ];
    for (bytes, want) in &cases {
        assert_eq!(bytes.len(), MAX_BYTES);
        let (got, peak) = read(bytes);
        assert_eq!(got.err(), Some(*want));
        assert!(
            peak < 1 << 20,
            "{want:?}: o pico foi de {peak} bytes para um arquivo de {}",
            bytes.len()
        );
    }
    // a conta do alocador funciona: uma peça ocupa memória ao ler
    let (got, peak) = read(&file(&NO_CLOCK, &[(4, plain_piece())]));
    assert_eq!(got.map(|b| b.pieces().len()), Ok(1));
    assert!(peak > 0 && peak < 1024, "{peak}");
}

/// O pior arquivo válido: o teto de peças, todas no relógio e cada uma com o teto de pausas do espelho. Ele cabe
/// nos 4 MiB, e a leitura fica abaixo de 12 MiB.
#[test]
fn the_largest_valid_file_is_bounded() {
    // o teto é do formato (ADR 0017, item 6): uma mesa maior pede outra versão
    assert_eq!(MAX_PIECES, 1024);
    let n = 1024_u32;
    let mut clock = vec![1, 0];
    clock.extend(leb(u64::from(n)));
    for id in 0..n {
        clock.extend(leb(u64::from(id)));
        clock.extend([1, 0, 0, 1, 1, 1, 0]);
        clock.extend(leb(997));
        for s in 0..997_u64 {
            clock.extend(leb(s));
            clock.push(1);
        }
        clock.extend([0; 8]);
    }
    let pieces: Vec<(u32, Vec<u8>)> = (0..n).map(|id| (id, plain_piece())).collect();
    let bytes = file(&clock, &pieces);
    assert!(bytes.len() <= MAX_BYTES, "{}", bytes.len());
    let (got, peak) = read(&bytes);
    assert_eq!(got.map(|b| b.pieces().len()), Ok(1024));
    assert!(peak < 12 << 20, "o pico foi de {peak} bytes");
    // uma peça a mais passa do teto, no relógio e no tabuleiro
    let mut more = vec![1, 0];
    more.extend(leb(1025));
    for id in 0..1025 {
        more.extend(idle_clock_piece(id));
    }
    assert_eq!(
        Board::decode(&file(&more, &[])).err(),
        Some(BoardError::TooMany)
    );
    let plain: Vec<(u32, Vec<u8>)> = (0..1025).map(|id| (id, plain_piece())).collect();
    assert_eq!(
        Board::decode(&file(&NO_CLOCK, &plain)).err(),
        Some(BoardError::TooMany)
    );
    assert_eq!(
        Board::decode(&file(&NO_CLOCK, &plain[..1024])).map(|b| b.pieces().len()),
        Ok(1024)
    );
}
