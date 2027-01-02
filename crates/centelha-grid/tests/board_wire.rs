//! O JSON da mesa (ADR 0017, fatia 4): a leitura estrita, os inteiros seguros para o JavaScript, o papel, os
//! códigos das recusas, os tetos e as respostas das chamadas nos casos que o cenário das fixtures não cobre.

use centelha_grid::board::wire::{
    self, MAX_JSON_BYTES, MAX_LOG_BYTES, MAX_LOG_EVENTS, MAX_SAFE, WireError, base64,
    event_from_json, event_to_json, intent_from_json, log_from_json, refusal_code, role_from_text,
};
use centelha_grid::board::{
    Board, Entering, Event, EventKind, Intent, Owner, Piece, Refusal, Role, TickMore, apply,
    validate,
};
use centelha_grid::clock::{
    Action, ActionKind, ById, Clock, ClockEvent, ClockRefusal, DeclareKey, Entry, Mode,
    MoveRefusal, OffBeat, Pace,
};
use centelha_grid::door::{DoorAction, DoorRefusal, Doors};
use centelha_grid::ground::{JumpDown, Support};
use centelha_grid::map::{DoorState, Map};
use centelha_grid::tick::Order;
use centelha_grid::timing::{Timing, TimingPhase};
use centelha_grid::{Dir, Point};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

const MAP: &str = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000,
    "altura": 1000, "regioes": [], "muros": [], "beiras": []}"#;

fn map() -> Map {
    Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")))
}

fn piece(x: i32, y: i32) -> Piece {
    Piece {
        pos: p(x, y),
        radius: 25,
        facing: Dir::new(1, 0).unwrap_or_else(|_| bad("direção")),
        standing: true,
        side: 0,
        overhead_lift: 10,
        reach: 100,
        height: 170,
        support: Support::Biped,
        owner: Owner::Player(7),
        pace: Pace {
            movement_cm: 250,
            dash_cm: 600,
            run_cm: 900,
        },
        key: Some(DeclareKey {
            initiative: 0,
            wits: 3,
            alertness: 2,
            dexterity: 4,
            roll: 0,
        }),
        swarm: None,
    }
}

fn code(reply: &str, key: &str) -> String {
    let start = format!("{{\"{key}\":\"");
    reply
        .strip_prefix(&start)
        .and_then(|r| r.split('"').next())
        .unwrap_or_else(|| bad(&format!("sem {key}: {reply}")))
        .to_string()
}

/// O papel: `mestre` ou `jogador:N`, sem espaço, sem sinal, sem zero à esquerda (só o 0) e dentro do `u32`.
#[test]
fn the_role() {
    assert_eq!(role_from_text("mestre"), Some(Role::Master));
    assert_eq!(role_from_text("jogador:0"), Some(Role::Player(0)));
    assert_eq!(role_from_text("jogador:7"), Some(Role::Player(7)));
    assert_eq!(
        role_from_text("jogador:4294967295"),
        Some(Role::Player(u32::MAX))
    );
    for bad in [
        "",
        "Mestre",
        " mestre",
        "mestre ",
        "jogador",
        "jogador:",
        "jogador:07",
        "jogador:00",
        "jogador:+7",
        "jogador:-7",
        "jogador: 7",
        "jogador:7 ",
        "jogador:4294967296",
        "jogador:1e3",
        "jogador:٣",
        "Jogador:7",
    ] {
        assert_eq!(role_from_text(bad), None, "{bad:?}");
    }
    for r in [Role::Master, Role::Player(0), Role::Player(u32::MAX)] {
        assert_eq!(role_from_text(&wire::role_to_text(r)), Some(r));
    }
}

/// Os números: fora de ±(2^53 − 1) não entram nem saem, mesmo que caibam no campo.
#[test]
fn the_safe_integers() {
    let undo = |n: &str| intent_from_json(&format!(r#"{{"v":1,"tipo":"desfazer","evento":{n}}}"#));
    assert_eq!(
        undo("9007199254740991"),
        Ok(Intent::Undo {
            seq: MAX_SAFE,
            until: None
        })
    );
    assert_eq!(
        undo("9007199254740992"),
        Err(WireError::OutOfRange("evento"))
    );
    assert_eq!(undo("-1"), Err(WireError::OutOfRange("evento")));
    assert_eq!(undo("1.0"), Err(WireError::NotInteger));
    assert_eq!(undo("1e2"), Err(WireError::NotInteger));
    assert_eq!(
        undo("99999999999999999999"),
        Err(WireError::OutOfRange("número"))
    );
    let removed = |seq: u64| Event {
        v: 1,
        seq,
        kind: EventKind::Removed { piece: 1 },
    };
    let text = event_to_json(&removed(MAX_SAFE)).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(
        text,
        r#"{"v":1,"seq":9007199254740991,"tipo":"retirada","peca":1}"#
    );
    assert_eq!(event_from_json(&text), Ok(removed(MAX_SAFE)));
    assert_eq!(
        event_to_json(&removed(MAX_SAFE + 1)),
        Err(WireError::Unsafe)
    );
    assert_eq!(
        event_from_json(r#"{"v":1,"seq":9007199254740992,"tipo":"retirada","peca":1}"#),
        Err(WireError::OutOfRange("seq"))
    );
    let moved = |cost: u64| Event {
        v: 1,
        seq: 1,
        kind: EventKind::Moved {
            piece: 1,
            path: vec![p(0, 0), p(1, 0)],
            cost,
            hold: None,
        },
    };
    assert_eq!(event_to_json(&moved(MAX_SAFE + 1)), Err(WireError::Unsafe));
    assert!(event_to_json(&moved(MAX_SAFE)).is_ok());
    // a chamada recusa o evento que passaria do teto, sem aplicar nada
    let m = map();
    let b = Board::from_parts(
        Board::map_hash(&m),
        MAX_SAFE,
        Clock::new(Mode::Pgr),
        Doors::new(&m),
        ById::new(),
    )
    .unwrap_or_else(|e| bad(&format!("{e}")));
    let snap = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    let it = wire::intent_to_json(&Intent::Place {
        piece: 1,
        body: piece(100, 100),
    })
    .unwrap_or_else(|e| bad(&format!("{e}")));
    let reply = wire::intent(&snap, MAP, "mestre", &it);
    assert_eq!(code(&reply, "recusa"), "numero_grande", "{reply}");
}

/// A leitura estrita: cada recusa com o campo que a causou.
#[test]
fn the_strict_reading() {
    let cases: &[(&str, WireError)] = &[
        (r#"{"tipo":"tirar","peca":1}"#, WireError::MissingField("v")),
        (r#"{"v":1,"peca":1}"#, WireError::MissingField("tipo")),
        (
            r#"{"v":"1","tipo":"tirar","peca":1}"#,
            WireError::WrongType("v"),
        ),
        (r#"{"v":0,"tipo":"tirar","peca":1}"#, WireError::Version),
        // cada tipo tem uma versão só: o velho na 2 e o novo (fatia d2) na 1, e a versão que não existe
        (r#"{"v":2,"tipo":"tirar","peca":1}"#, WireError::Version),
        (
            r#"{"v":1,"tipo":"esconder","peca":1,"marca":true}"#,
            WireError::Version,
        ),
        (r#"{"v":1,"tipo":"mostrar","peca":1}"#, WireError::Version),
        (r#"{"v":3,"tipo":"mostrar","peca":1}"#, WireError::Version),
        // e os da fatia d3
        (
            r#"{"v":1,"tipo":"aliar","peca":1,"mostra_intencoes":true}"#,
            WireError::Version,
        ),
        (r#"{"v":1,"tipo":"desaliar","peca":1}"#, WireError::Version),
        (r#"{"v":1,"tipo":1,"peca":1}"#, WireError::WrongType("tipo")),
        (
            r#"{"v":1,"tipo":"Tirar","peca":1}"#,
            WireError::BadValue("tipo"),
        ),
        (r#"[]"#, WireError::WrongType("intencao")),
        (
            r#"{"v":1,"tipo":"tirar","peca":"1"}"#,
            WireError::WrongType("peca"),
        ),
        (
            r#"{"v":1,"tipo":"tirar","peca":4294967296}"#,
            WireError::OutOfRange("peca"),
        ),
        (
            r#"{"v":1,"tipo":"virar","peca":1,"direcao":[0,0]}"#,
            WireError::BadValue("direcao"),
        ),
        (
            r#"{"v":1,"tipo":"virar","peca":1,"direcao":[3,6]}"#,
            WireError::BadValue("direcao"),
        ),
        (
            r#"{"v":1,"tipo":"virar","peca":1,"direcao":[1]}"#,
            WireError::WrongType("direcao"),
        ),
        (
            r#"{"v":1,"tipo":"reposicionar","peca":1,"destino":[32768,0]}"#,
            WireError::OutOfRange("destino"),
        ),
        (
            r#"{"v":1,"tipo":"mover","peca":1,"rota":[[0,0],"x"],"visto":[0,0]}"#,
            WireError::WrongType("rota"),
        ),
        (
            r#"{"v":1,"tipo":"porta","peca":null,"muro":1,"acao":"quebrar"}"#,
            WireError::BadValue("acao"),
        ),
        (
            r#"{"v":1,"tipo":"porta","peca":true,"muro":1,"acao":"abrir"}"#,
            WireError::WrongType("peca"),
        ),
        (
            r#"{"v":1,"tipo":"porta","muro":1,"acao":"abrir"}"#,
            WireError::MissingField("peca"),
        ),
        (
            r#"{"v":1,"tipo":"iniciativa","rolagens":[{"peca":1,"iniciativa":2,"d6":256}]}"#,
            WireError::OutOfRange("d6"),
        ),
        (
            r#"{"v":1,"tipo":"iniciativa","rolagens":[{"peca":1,"iniciativa":2}]}"#,
            WireError::MissingField("d6"),
        ),
        (
            r#"{"v":1,"tipo":"ordem","peca":1,"ordem":{"tipo":"voar","alvo":2,"passo":1}}"#,
            WireError::UnknownField("ordem"),
        ),
        (
            r#"{"v":1,"tipo":"ordem","peca":1,"ordem":{"tipo":"voar"}}"#,
            WireError::BadValue("tipo"),
        ),
        (
            r#"{"v":1,"tipo":"ordem","peca":1,"ordem":{"tipo":"seguir","alvo":2,"passo":1,"salto":false}}"#,
            WireError::UnknownField("ordem"),
        ),
        (
            r#"{"v":1,"tipo":"ordem","peca":1,"ordem":{"tipo":"ir","destino":[1,1],"passo":1}}"#,
            WireError::MissingField("salto"),
        ),
        (
            r#"{"v":1,"tipo":"fechar_tick","peca":1}"#,
            WireError::UnknownField("intencao"),
        ),
        (
            r#"{"v":1,"tipo":"declarar","peca":1,"acao":{"regua":[0,1,1],"tipo":"ataque","investida":false,"saltando":false,"guarda_outra_mao":false,"dupla":false,"distancia":false,"recarga":false}}"#,
            WireError::BadValue("regua"),
        ),
        (
            r#"{"v":1,"tipo":"declarar","peca":1,"acao":{"regua":[2,1],"tipo":"ataque","investida":false,"saltando":false,"guarda_outra_mao":false,"dupla":false,"distancia":false,"recarga":false}}"#,
            WireError::WrongType("regua"),
        ),
        (
            r#"{"v":1,"tipo":"declarar","peca":1,"acao":{"regua":[2,1,0],"tipo":"corrida","investida":true,"saltando":false,"guarda_outra_mao":false,"dupla":false,"distancia":false,"recarga":false}}"#,
            WireError::BadValue("acao"),
        ),
        (
            r#"{"v":1,"tipo":"declarar","peca":1,"acao":{"regua":[2,1,0],"tipo":"corrida"}}"#,
            WireError::MissingField("investida"),
        ),
    ];
    for (text, want) in cases {
        assert_eq!(intent_from_json(text).err(), Some(*want), "{text}");
    }
    let corpo = r#"{"pos":[1,1],"raio":25,"direcao":[1,0],"de_pe":true,"lado":0,"fah":0,"alcance":0,"altura":1,"apoio":"bipede","dono":"mestre","passos":{"batalha":0,"arranque":0,"corrida":0},"chaves":null}"#;
    let place =
        |c: &str| intent_from_json(&format!(r#"{{"v":1,"tipo":"por","peca":1,"corpo":{c}}}"#));
    assert!(place(corpo).is_ok());
    assert_eq!(
        place(&corpo.replace("\"mestre\"", "\"jogador\"")),
        Err(WireError::BadValue("dono"))
    );
    assert_eq!(
        place(&corpo.replace("\"mestre\"", "-1")),
        Err(WireError::OutOfRange("dono"))
    );
    assert_eq!(
        place(&corpo.replace("\"mestre\"", "null")),
        Err(WireError::WrongType("dono"))
    );
    assert_eq!(
        place(&corpo.replace("bipede", "voador")),
        Err(WireError::BadValue("apoio"))
    );
    assert_eq!(
        place(&corpo.replace("\"chaves\":null", "\"chaves\":{}")),
        Err(WireError::MissingField("iniciativa"))
    );
    assert_eq!(
        place(&corpo.replace(",\"corrida\":0", "")),
        Err(WireError::MissingField("corrida"))
    );
    assert_eq!(
        place(&corpo.replace("\"lado\":0", "\"lado\":0,\"cor\":1")),
        Err(WireError::UnknownField("corpo"))
    );
    // a medida fora do limite da peça passa na leitura: a recusa é a da mesa (`peca_invalida`)
    assert!(place(&corpo.replace("\"raio\":25", "\"raio\":0")).is_ok());
    // o evento
    let events: &[(&str, WireError)] = &[
        (
            r#"{"v":1,"tipo":"retirada","peca":1}"#,
            WireError::MissingField("seq"),
        ),
        (
            r#"{"v":1,"seq":1,"tipo":"relogio","peca":1,"evento":"pular"}"#,
            WireError::BadValue("evento"),
        ),
        (
            r#"{"v":1,"seq":1,"tipo":"relogio","peca":1,"evento":"limiar","ticks":1}"#,
            WireError::UnknownField("relogio"),
        ),
        (
            r#"{"v":1,"seq":1,"tipo":"relogio","peca":1,"evento":"espelho"}"#,
            WireError::MissingField("ticks"),
        ),
        (
            r#"{"v":1,"seq":1,"tipo":"tick","tick":1,"posicoes":[],"recusas":[{"peca":1,"motivo":"cansaco"}],"saltos":[]}"#,
            WireError::BadValue("motivo"),
        ),
        (
            r#"{"v":1,"seq":1,"tipo":"porta","muro":1,"estado":"entreaberta","revelou":false}"#,
            WireError::BadValue("estado"),
        ),
        (
            r#"{"v":1,"seq":1,"tipo":"desfeito","evento":1,"peca":1}"#,
            WireError::UnknownField("evento"),
        ),
        (
            r#"{"v":1,"seq":1,"tipo":"por","peca":1}"#,
            WireError::BadValue("tipo"),
        ),
    ];
    for (text, want) in events {
        assert_eq!(event_from_json(text).err(), Some(*want), "{text}");
    }
    // a ordem e o espaço não importam na leitura
    let loose = " { \"peca\" : 3 ,\n\"tipo\":\"tirar\", \"v\" : 1 } ";
    assert_eq!(intent_from_json(loose), Ok(Intent::Remove { piece: 3 }));
}

/// O pior caso do formato, medido com os números mais longos que o mapa e os tipos deixam: o `tick` com 1.024
/// peças andando e saltando, e o Tick cheio no histórico (uma ordem por peça, com o caminho de 256 pontos, e o
/// `tick`).
#[test]
fn the_worst_cases() {
    // como o `jsonb` devolve o texto, com espaço depois de vírgula e de dois-pontos
    let spaced = |s: String| s.replace(',', ", ").replace(':', ": ");
    let far = p(-32_767, -32_767);
    let tick = Event {
        v: 1,
        seq: MAX_SAFE,
        kind: EventKind::TickClosed {
            tick: u32::MAX,
            positions: (0..1024).map(|k| (u32::MAX - k, far)).collect(),
            refused: Vec::new(),
            drops: (0..1024)
                .map(|k| {
                    (
                        u32::MAX - k,
                        JumpDown {
                            segment: u32::MAX,
                            edge: far,
                            land: far,
                            height: i32::MIN,
                        },
                    )
                })
                .collect(),
            more: TickMore::default(),
        },
    };
    let tick_text = spaced(event_to_json(&tick).unwrap_or_else(|e| bad(&format!("{e}"))));
    let order = Event {
        v: 1,
        seq: MAX_SAFE,
        kind: EventKind::Ordered {
            piece: u32::MAX,
            order: Order::GoAlong {
                path: vec![far; 256],
                speed: i32::MIN,
                jump: false,
            },
        },
    };
    let order_text = spaced(event_to_json(&order).unwrap_or_else(|e| bad(&format!("{e}"))));
    let full_tick = 1024 * (order_text.len() + 1) + tick_text.len() + 1;
    println!(
        "tick: {} bytes; ordem: {} bytes; Tick cheio: {} bytes",
        tick_text.len(),
        order_text.len(),
        full_tick
    );
    assert!(tick_text.len() <= MAX_JSON_BYTES);
    assert!(3 * full_tick <= MAX_LOG_BYTES);
    assert_eq!(event_from_json(&tick_text), Ok(tick));
    // a lista com três Ticks cheios passa
    let one = format!("{},", order_text);
    let mut log = String::from("[");
    for _ in 0..3 {
        log.push_str(&one.repeat(1024));
        log.push_str(&tick_text);
        log.push(',');
    }
    log.pop();
    log.push(']');
    assert!(log.len() <= MAX_LOG_BYTES);
    assert_eq!(log_from_json(&log).map(|l| l.len()), Ok(3 * 1025));
}

/// Os tetos da lista do histórico: o número de eventos, o tamanho de cada um e o total.
#[test]
fn the_log_limits() {
    let removed = r#"{"v":1,"seq":1,"tipo":"retirada","peca":1}"#;
    let list = |n: usize| format!("[{}]", vec![removed; n].join(","));
    assert_eq!(log_from_json("[]"), Ok(Vec::new()));
    assert_eq!(
        log_from_json(&list(MAX_LOG_EVENTS)).map(|l| l.len()),
        Ok(MAX_LOG_EVENTS)
    );
    assert_eq!(
        log_from_json(&list(MAX_LOG_EVENTS + 1)),
        Err(WireError::TooManyEvents)
    );
    // um evento acima do teto de um evento, dentro do teto da lista
    let long: Vec<String> = (0..30_000).map(|k| format!("[{},0]", k % 30_000)).collect();
    let big = format!(
        r#"[{{"v":1,"seq":1,"tipo":"movida","peca":1,"caminho":[{}],"custo":1}}]"#,
        long.join(",")
    );
    assert!(big.len() > MAX_JSON_BYTES && big.len() < MAX_LOG_BYTES);
    assert_eq!(log_from_json(&big), Err(WireError::TooLarge));
    let huge = format!("[{}]", " ".repeat(MAX_LOG_BYTES));
    assert_eq!(log_from_json(&huge), Err(WireError::TooLarge));
    assert_eq!(log_from_json("{}"), Err(WireError::Syntax { at: 0 }));
    assert_eq!(
        log_from_json(r#"[{"v":1,"seq":1,"tipo":"retirada"}]"#),
        Err(WireError::MissingField("peca"))
    );
}

/// Os códigos das recusas: um por recusa, sem repetir, em minúsculas com sublinhado. A peça de outro e a que não
/// existe dão o mesmo código ao jogador porque são a mesma recusa (`NotYours`).
#[test]
fn the_refusal_codes() {
    let phases = [TimingPhase::Windup];
    let mut all: Vec<Refusal> = vec![
        Refusal::MapMismatch,
        Refusal::MasterOnly,
        Refusal::NotYours,
        Refusal::UnknownPiece,
        Refusal::Taken,
        Refusal::TooMany,
        Refusal::BadPiece,
        Refusal::Occupied,
        Refusal::Moved,
        Refusal::BadRoute,
        Refusal::InCombat,
        Refusal::Blocked { segment: 0 },
        Refusal::OnAlly,
        Refusal::TooLong,
        Refusal::Reach,
        Refusal::NeedsPiece,
        Refusal::Overflow,
        Refusal::AlreadyIn,
        Refusal::Repeated,
        Refusal::BadRoll,
        Refusal::BadOrder,
        Refusal::NeedsHistory,
        Refusal::BadHistory,
        Refusal::OlderBase,
        Refusal::NothingToUndo,
        Refusal::NotLast,
        Refusal::UndoUndo,
        Refusal::NothingToRedo,
        Refusal::NotLastUndone,
        Refusal::NothingToComplete,
    ];
    for ph in phases {
        all.extend(
            [
                ClockRefusal::UnknownPiece,
                ClockRefusal::Busy(ph),
                ClockRefusal::AttackAfterGiveUp,
                ClockRefusal::WindupDoesNotReact,
                ClockRefusal::BeforeFirstAction,
                ClockRefusal::OneOffBeatPerAction,
                ClockRefusal::NoOffBeatNow(ph),
                ClockRefusal::NoAction,
                ClockRefusal::NotEntered,
                ClockRefusal::NotDelayable(ph),
                ClockRefusal::PastTheWindup(ph),
                ClockRefusal::BetweenBlows,
                ClockRefusal::JumpCannotStop,
                ClockRefusal::OnlyInPgr,
                ClockRefusal::NotInBlow(ph),
                ClockRefusal::NoTicks,
                ClockRefusal::TooLong,
                ClockRefusal::ChargeNeedsMelee,
            ]
            .map(Refusal::Clock),
        );
    }
    all.extend(
        [
            DoorRefusal::NotAnOpening,
            DoorRefusal::MasterOpens,
            DoorRefusal::AlreadyOpen,
            DoorRefusal::AlreadyClosed,
            DoorRefusal::MasterReveals,
            DoorRefusal::NotSecret,
            DoorRefusal::AlreadyRevealed,
            DoorRefusal::Locked,
            DoorRefusal::Broken,
            DoorRefusal::LockNeedsShut,
            DoorRefusal::BadNumbers,
            DoorRefusal::Unchanged,
        ]
        .map(Refusal::Door),
    );
    all.extend(
        [
            MoveRefusal::Blow,
            MoveRefusal::Recovery,
            MoveRefusal::Debt,
            MoveRefusal::FallRest,
            MoveRefusal::NotFirstTick,
            MoveRefusal::NoPace,
            MoveRefusal::Reload,
            MoveRefusal::NotEntered,
        ]
        .map(Refusal::Move),
    );
    let mut codes: Vec<String> = all.iter().map(refusal_code).collect();
    for c in &codes {
        assert!(
            !c.is_empty()
                && c.bytes()
                    .all(|b| b.is_ascii_lowercase() || b == b'_' || b.is_ascii_digit()),
            "{c}"
        );
    }
    let n = codes.len();
    codes.sort();
    codes.dedup();
    assert_eq!(codes.len(), n, "códigos repetidos");
    // a fase não muda o código, só a frase
    assert_eq!(
        refusal_code(&Refusal::Clock(ClockRefusal::Busy(TimingPhase::Windup))),
        refusal_code(&Refusal::Clock(ClockRefusal::Busy(TimingPhase::Recovery)))
    );
}

#[test]
fn the_base64() {
    for (bytes, text) in [
        (&b""[..], ""),
        (b"f", "Zg=="),
        (b"fo", "Zm8="),
        (b"foo", "Zm9v"),
        (b"foob", "Zm9vYg=="),
        (b"fooba", "Zm9vYmE="),
        (b"foobar", "Zm9vYmFy"),
        (&[0xff, 0xfe, 0xfd], "//79"),
    ] {
        assert_eq!(base64(bytes), text);
    }
}

/// As respostas de erro das chamadas, nos casos que o cenário das fixtures não cobre.
#[test]
fn the_call_errors() {
    let m = map();
    assert_eq!(
        code(&wire::new_combat(MAP, "dnd"), "recusa"),
        "sistema_invalido"
    );
    assert_eq!(
        code(&wire::new_combat("{}", "pgr"), "recusa"),
        "mapa_invalido"
    );
    for (word, mode) in [("pgr", Mode::Pgr), ("simplificado", Mode::Simplified)] {
        let b = Board::new(&m, mode);
        let snap = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
        assert_eq!(
            wire::new_combat(MAP, word),
            format!(
                r#"{{"hash":"{}","instantaneo":"{}"}}"#,
                wire::hash_text(&b),
                base64(&snap)
            )
        );
    }
    let b = Board::new(&m, Mode::Pgr);
    let snap = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    let close = r#"{"v":1,"tipo":"fechar_tick"}"#;
    let other = MAP.replace("\"m\"", "\"outro\"");
    assert_eq!(
        code(&wire::intent(&snap, &other, "mestre", close), "recusa"),
        "mapa_errado"
    );
    assert_eq!(
        code(&wire::intent(b"CGB", MAP, "mestre", close), "recusa"),
        "instantaneo_invalido"
    );
    assert_eq!(
        code(&wire::intent(&snap, MAP, "mestre", "{"), "recusa"),
        "json_invalido"
    );
    let ok = wire::intent(&snap, MAP, "mestre", close);
    assert!(
        ok.starts_with("{\"eventos\":[{\"v\":1,\"seq\":1,\"tipo\":\"tick\""),
        "{ok}"
    );
    // o desfazer: só o Mestre, e o histórico tem de casar
    let log = r#"[{"v":1,"seq":1,"tipo":"tick","tick":1,"posicoes":[],"recusas":[],"saltos":[]}]"#;
    assert_eq!(
        code(&wire::undo(&snap, MAP, "jogador:1", log, 1), "recusa"),
        "so_mestre"
    );
    assert_eq!(
        code(&wire::undo(&snap, MAP, "mestre", "[]", 1), "recusa"),
        "nada_a_desfazer"
    );
    assert_eq!(
        code(&wire::undo(&snap, MAP, "mestre", log, 2), "recusa"),
        "nao_e_o_ultimo"
    );
    let gap = log.replace("\"seq\":1", "\"seq\":2");
    assert_eq!(
        code(&wire::undo(&snap, MAP, "mestre", &gap, 2), "recusa"),
        "historico_quebrado"
    );
    assert_eq!(
        code(&wire::undo(&snap, MAP, "x", log, 1), "recusa"),
        "papel_invalido"
    );
    // o refazer e o aplicar respondem com `erro`
    assert_eq!(
        code(&wire::replay(&snap, MAP, &gap), "erro"),
        "fora_de_ordem"
    );
    assert_eq!(
        code(&wire::replay(&snap, MAP, "[1]"), "erro"),
        "json_invalido"
    );
    let reverted = r#"{"v":1,"seq":1,"tipo":"desfeito","evento":1}"#;
    assert_eq!(
        code(&wire::apply(&snap, MAP, reverted), "erro"),
        "pede_historico"
    );
    let v2 = r#"{"v":2,"seq":1,"tipo":"retirada","peca":1}"#;
    assert_eq!(code(&wire::apply(&snap, MAP, v2), "erro"), "json_invalido");
    let removed = r#"{"v":1,"seq":1,"tipo":"retirada","peca":1}"#;
    assert_eq!(code(&wire::apply(&snap, MAP, removed), "erro"), "nao_casa");
    let hidden_v1 = r#"{"v":1,"seq":1,"tipo":"escondida","peca":1,"marca":false}"#;
    assert_eq!(
        code(&wire::apply(&snap, MAP, hidden_v1), "erro"),
        "json_invalido"
    );
    for text in [
        r#"{"v":1,"seq":1,"tipo":"aliado","peca":1,"mostra_intencoes":false}"#,
        r#"{"v":1,"seq":1,"tipo":"sem_aliado","peca":1}"#,
        r#"{"v":1,"seq":1,"tipo":"esbarroes_omitidos","quantos":3}"#,
        r#"{"v":2,"seq":1,"tipo":"esbarroes_omitidos"}"#,
        r#"{"v":2,"seq":1,"tipo":"esbarroes_omitidos","quantos":-1}"#,
        r#"{"v":2,"seq":1,"tipo":"esbarroes_omitidos","quantos":3,"peca":1}"#,
    ] {
        assert_eq!(
            code(&wire::apply(&snap, MAP, text), "erro"),
            "json_invalido"
        );
    }
    let late = r#"{"v":1,"seq":2,"tipo":"retirada","peca":1}"#;
    assert_eq!(
        code(&wire::apply(&snap, MAP, late), "erro"),
        "fora_de_ordem"
    );
    // a peça de outro e a que não existe, pelo texto: o mesmo código e a mesma frase
    let mut b = b;
    let place = Intent::Place {
        piece: 1,
        body: piece(100, 100),
    };
    for e in validate(&b, &m, Role::Master, &place).unwrap_or_else(|e| bad(&format!("{e}"))) {
        apply(&mut b, &m, &e).unwrap_or_else(|e| bad(&format!("{e}")));
    }
    let snap = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    let face = |id: u32| format!(r#"{{"v":1,"tipo":"virar","peca":{id},"direcao":[0,1]}}"#);
    let theirs = wire::intent(&snap, MAP, "jogador:8", &face(1));
    let missing = wire::intent(&snap, MAP, "jogador:8", &face(2));
    assert_eq!(theirs, missing);
    assert_eq!(code(&theirs, "recusa"), "nao_e_sua");
    assert!(wire::intent(&snap, MAP, "jogador:7", &face(1)).starts_with("{\"eventos\""));
}

/// O desfazer pela intenção: a mesma resposta do desfazer pelo número, e a ordem da conferência (a leitura
/// estrita, o tipo, o papel e as regras do desfazer, com o mapa, o instantâneo e o histórico).
#[test]
fn the_undo_by_intent() {
    let b = Board::new(&map(), Mode::Pgr);
    let snap = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    let log = r#"[{"v":1,"seq":1,"tipo":"tick","tick":1,"posicoes":[],"recusas":[],"saltos":[]}]"#;
    let undo = |n: u64| format!(r#"{{"v":1,"tipo":"desfazer","evento":{n}}}"#);
    let by = |snap: &[u8], map: &str, role: &str, log: &str, it: &str| {
        code(&wire::undo_by_intent(snap, map, role, log, it), "recusa")
    };
    // a mesma resposta do desfazer pelo número, a que vale e as recusas das regras
    for (n, log) in [(1, log), (2, log), (1, "[]")] {
        assert_eq!(
            wire::undo_by_intent(&snap, MAP, "mestre", log, &undo(n)),
            wire::undo(&snap, MAP, "mestre", log, n)
        );
    }
    let ok = wire::undo_by_intent(&snap, MAP, "mestre", log, &undo(1));
    assert!(
        ok.starts_with(r#"{"eventos":[{"v":1,"seq":2,"tipo":"desfeito","evento":1}],"hash":""#),
        "{ok}"
    );
    assert_eq!(by(&snap, MAP, "mestre", log, &undo(2)), "nao_e_o_ultimo");
    // a ordem: a leitura estrita, o tipo, o papel e então o resto
    let close = r#"{"v":1,"tipo":"fechar_tick"}"#;
    let minus_zero = r#"{"v":1,"tipo":"desfazer","evento":-0}"#;
    assert_eq!(by(&snap, MAP, "x", log, minus_zero), "json_invalido");
    assert_eq!(by(&snap, MAP, "x", log, close), "nao_e_desfazer");
    assert_eq!(by(&snap, MAP, "jogador:1", log, close), "nao_e_desfazer");
    assert_eq!(by(&snap, MAP, "mestre", log, close), "nao_e_desfazer");
    assert_eq!(by(&snap, "{}", "x", "[1]", &undo(1)), "papel_invalido");
    assert_eq!(by(b"CGB", "{}", "jogador:1", "[1]", &undo(1)), "so_mestre");
    assert_eq!(by(b"CGB", "{}", "mestre", "[1]", &undo(1)), "mapa_invalido");
    assert_eq!(
        by(b"CGB", MAP, "mestre", "[1]", &undo(1)),
        "instantaneo_invalido"
    );
    assert_eq!(by(&snap, MAP, "mestre", "[1]", &undo(1)), "json_invalido");
    let other = MAP.replace("\"m\"", "\"outro\"");
    assert_eq!(by(&snap, &other, "mestre", log, &undo(1)), "mapa_errado");
    assert_eq!(
        wire::undo_by_intent(&snap, MAP, "mestre", log, close),
        r#"{"recusa":"nao_e_desfazer","frase":"a chamada desfazer pede a intenção desfazer ou restaurar"}"#
    );
}

/// A ida e volta de cada variante: escrever e ler dá o mesmo valor, e ler e escrever dá o mesmo texto. Cada
/// palavra e cada sinal na sua posição (o apoio, o dono, as chaves, o tipo da ação e os seis sinais do ataque, a
/// porta, a ordem, o motivo do passo).
#[test]
fn the_round_trip_of_every_variant() {
    let dir = |x, y| Dir::new(x, y).unwrap_or_else(|_| bad("direção"));
    let mut kinds: Vec<EventKind> = Vec::new();
    for (k, support) in [Support::Biped, Support::Quadruped, Support::Other]
        .into_iter()
        .enumerate()
    {
        let n = i32::try_from(k).unwrap_or(0);
        let body = Piece {
            pos: p(-32_767, 32_767),
            radius: -n,
            facing: dir(-3, 2 + n),
            standing: k == 1,
            side: u32::MAX,
            overhead_lift: 7 + u32::try_from(k).unwrap_or(0),
            reach: i32::MIN,
            height: i32::MAX,
            support,
            owner: if k == 0 {
                Owner::Master
            } else {
                Owner::Player(u32::MAX - 1)
            },
            pace: Pace {
                movement_cm: 1 + n,
                dash_cm: -2,
                run_cm: 3,
            },
            key: (k != 2).then_some(DeclareKey {
                initiative: -5,
                wits: 6,
                alertness: 7,
                dexterity: -8,
                roll: u8::MAX,
            }),
            swarm: (k == 1).then_some(-3),
        };
        kinds.push(EventKind::Placed {
            piece: 9,
            body,
            hp: None,
            climbing: None,
        });
    }
    let timing = Timing::new(3, 2, 1).unwrap_or_else(|_| bad("régua"));
    let mut actions = vec![
        Action {
            timing,
            kind: ActionKind::Run,
        },
        Action {
            timing,
            kind: ActionKind::Jump,
        },
    ];
    for bit in 0..6 {
        let on = |b: u32| bit == b;
        actions.push(Action {
            timing,
            kind: ActionKind::Strike {
                charge: on(0),
                jumping: on(1),
                off_hand_guard: on(2),
                dual: on(3),
                ranged: on(4),
                reload: on(5),
            },
        });
    }
    for action in &actions {
        kinds.push(EventKind::Clock(ClockEvent::Declare {
            piece: 1,
            action: *action,
        }));
    }
    for what in [
        OffBeat::Move { cm: -4 },
        OffBeat::AreaDodge { cm: 5 },
        OffBeat::Other { ticks: 6 },
    ] {
        kinds.push(EventKind::Clock(ClockEvent::OffBeat { piece: 2, what }));
    }
    kinds.extend([
        EventKind::Clock(ClockEvent::Delay { piece: 3, ticks: 4 }),
        EventKind::Clock(ClockEvent::Dropped { piece: 3 }),
        EventKind::Clock(ClockEvent::GiveUp { piece: 3 }),
        EventKind::Clock(ClockEvent::NoTarget { piece: 3 }),
        EventKind::Clock(ClockEvent::Fall { piece: 3, rest: 8 }),
        EventKind::Door {
            wall: 4,
            state: DoorState::Open,
            revealed: true,
            told: None,
        },
        EventKind::Door {
            wall: 5,
            state: DoorState::Closed,
            revealed: false,
            told: None,
        },
        EventKind::Entered {
            entries: vec![Entering {
                piece: 1,
                entry: Entry { tick: 2, steps: 3 },
                initiative: -4,
                roll: 5,
            }],
        },
        EventKind::Entered {
            entries: Vec::new(),
        },
        EventKind::Repositioned {
            piece: 1,
            to: p(0, 0),
            hold: None,
        },
        EventKind::Faced {
            piece: 1,
            facing: dir(0, -1),
        },
        EventKind::Removed { piece: 0 },
        EventKind::Reverted { seq: 0 },
        EventKind::Restored { seq: 0 },
        EventKind::Moved {
            piece: 1,
            path: Vec::new(),
            cost: 0,
            hold: None,
        },
    ]);
    let orders = [
        Order::GoTo {
            dest: p(1, 2),
            speed: 3,
            jump: true,
        },
        Order::GoAlong {
            path: vec![p(1, 2)],
            speed: -3,
            jump: false,
        },
        Order::Approach {
            target: 4,
            speed: 5,
            jump: true,
        },
        Order::Follow {
            target: 6,
            speed: 7,
        },
    ];
    for order in &orders {
        kinds.push(EventKind::Ordered {
            piece: 1,
            order: order.clone(),
        });
    }
    kinds.push(EventKind::TickClosed {
        tick: 3,
        positions: vec![(1, p(1, 1))],
        refused: [
            MoveRefusal::Blow,
            MoveRefusal::Recovery,
            MoveRefusal::Debt,
            MoveRefusal::FallRest,
            MoveRefusal::NotFirstTick,
            MoveRefusal::NoPace,
            MoveRefusal::Reload,
            MoveRefusal::NotEntered,
        ]
        .into_iter()
        .zip(10..)
        .map(|(r, id)| (id, r))
        .collect(),
        drops: vec![(
            2,
            JumpDown {
                segment: 1,
                edge: p(2, 3),
                land: p(4, 5),
                height: -6,
            },
        )],
        more: TickMore::default(),
    });
    // os da versão 2: esconder e mostrar (fatia d2), aliar e desaliar (fatia d3)
    for flag in [false, true] {
        kinds.push(EventKind::Hidden {
            piece: 5,
            mark: flag,
        });
        kinds.push(EventKind::Allied {
            piece: 5,
            shows_intents: flag,
        });
    }
    kinds.push(EventKind::Shown { piece: 5 });
    kinds.push(EventKind::Unallied { piece: 5 });
    kinds.push(EventKind::BumpsOmitted { count: 1 });
    kinds.push(EventKind::BumpsOmitted { count: u32::MAX });
    let mut texts = Vec::new();
    for (k, kind) in kinds.into_iter().enumerate() {
        let e = Event {
            v: kind.version(),
            seq: u64::try_from(k).unwrap_or(0),
            kind,
        };
        let text = event_to_json(&e).unwrap_or_else(|why| bad(&format!("{why}")));
        assert_eq!(event_from_json(&text), Ok(e), "{text}");
        texts.push(text);
    }
    let mut sorted = texts.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), texts.len(), "dois valores com o mesmo texto");
    // as intenções
    let mut intents: Vec<Intent> = actions
        .iter()
        .map(|a| Intent::Declare {
            piece: 1,
            action: *a,
        })
        .collect();
    for action in [DoorAction::Open, DoorAction::Close, DoorAction::Reveal] {
        intents.push(Intent::Door {
            piece: Some(0),
            wall: 1,
            action,
        });
        intents.push(Intent::Door {
            piece: None,
            wall: 1,
            action,
        });
    }
    for order in orders {
        intents.push(Intent::Order { piece: 1, order });
    }
    intents.extend([
        Intent::OffBeatMove {
            piece: 1,
            route: vec![p(0, 0), p(1, 0)],
            expect: p(0, 0),
            area: true,
        },
        Intent::Initiative {
            rolls: vec![(1, -2, 3), (4, 5, 6)],
        },
        Intent::Undo {
            seq: 0,
            until: None,
        },
        Intent::Restore { seq: 0 },
        Intent::Show { piece: 5 },
        Intent::Unally { piece: 5 },
    ]);
    for flag in [false, true] {
        intents.push(Intent::Hide {
            piece: 5,
            mark: flag,
        });
        intents.push(Intent::Ally {
            piece: 5,
            shows_intents: flag,
        });
    }
    for i in intents {
        let text = wire::intent_to_json(&i).unwrap_or_else(|why| bad(&format!("{why}")));
        assert_eq!(intent_from_json(&text), Ok(i), "{text}");
    }
}

/// Os tetos fixados: mudar um deles é decisão, não acidente.
#[test]
fn the_limits_are_fixed() {
    assert_eq!(MAX_LOG_EVENTS, 100_000);
    assert_eq!(MAX_LOG_BYTES, 16 * 1024 * 1024);
    assert_eq!(MAX_LOG_BYTES, 16_777_216);
    assert_eq!(MAX_JSON_BYTES, 256 * 1024);
    assert_eq!(MAX_JSON_BYTES, 262_144);
    assert_eq!(MAX_SAFE, 9_007_199_254_740_991);
    assert_eq!(MAX_SAFE, (1_u64 << 53) - 1);
}

/// As grafias que a versão 1 lê: a ordem dos campos, o espaço entre os tokens e os escapes precisos, sim; o
/// `-0`, o BOM, o `\u` sem precisão e o `\/`, não.
#[test]
fn the_spellings() {
    let canonical = r#"{"v":1,"tipo":"virar","peca":3,"direcao":[-1,0]}"#;
    let want = intent_from_json(canonical).unwrap_or_else(|e| bad(&format!("{e}")));
    for ok in [
        "{\"direcao\": [-1, 0], \"peca\": 3, \"tipo\": \"virar\", \"v\": 1}",
        "\n\t{ \"v\":1 ,\r\n \"tipo\" :\"virar\",\"peca\":3,\"direcao\":[ -1 ,0 ] }\n",
    ] {
        assert_eq!(intent_from_json(ok).as_ref(), Ok(&want), "{ok:?}");
        assert_eq!(wire::intent_to_json(&want).as_deref(), Ok(canonical));
    }
    // o escape curto e o \u00XX de controle são lidos: a recusa é a da palavra
    for read in [
        r#"{"v":1,"tipo":"vir\nar","peca":3,"direcao":[-1,0]}"#,
        r#"{"v":1,"tipo":"vir\u000aar","peca":3,"direcao":[-1,0]}"#,
        r#"{"v":1,"tipo":"vir\tar","peca":3,"direcao":[-1,0]}"#,
        r#"{"v":1,"tipo":"vir\"ar","peca":3,"direcao":[-1,0]}"#,
        r#"{"v":1,"tipo":"vir\\ar","peca":3,"direcao":[-1,0]}"#,
    ] {
        assert_eq!(
            intent_from_json(read),
            Err(WireError::BadValue("tipo")),
            "{read}"
        );
    }
    for (bad, at) in [
        (r#"{"v":1,"tipo":"virar","peca":3,"direcao":[-0,1]}"#, 42),
        (
            "\u{feff}{\"v\":1,\"tipo\":\"virar\",\"peca\":3,\"direcao\":[-1,0]}",
            0,
        ),
        (
            r#"{"v":1,"tipo":"\u0076irar","peca":3,"direcao":[-1,0]}"#,
            15,
        ),
        (r#"{"v":1,"tipo":"vi\/rar","peca":3,"direcao":[-1,0]}"#, 18),
    ] {
        assert_eq!(
            intent_from_json(bad),
            Err(WireError::Syntax { at }),
            "{bad}"
        );
    }
    // no evento sozinho (o aplicar)
    assert_eq!(
        event_from_json(r#"{"v":1,"seq":1,"tipo":"retirada","peca":-0}"#),
        Err(WireError::Syntax { at: 40 })
    );
    assert_eq!(
        event_from_json(r#"{"v":1,"seq":1,"tipo":"retir\u0061da","peca":1}"#),
        Err(WireError::Syntax { at: 28 })
    );
    // na lista do histórico também
    assert_eq!(
        log_from_json("\u{feff}[]"),
        Err(WireError::Syntax { at: 0 })
    );
    assert_eq!(
        log_from_json(r#"[{"v":1,"seq":1,"tipo":"retirada","peca":-0}]"#),
        Err(WireError::Syntax { at: 41 })
    );
}

/// O que o jogador pede pela porta dele (ADR 0018, item 11): cada intenção do motor, com a peça dele, com a de outro e
/// com a que não existe. Mover, a ordem nos quatro tipos, virar e a porta seguem para as regras; o que é do relógio dá
/// `mestre_declara`, a mesma resposta byte a byte para qualquer peça e sem ler o mapa nem o instantâneo; o resto segue
/// com `so_mestre`. A prévia dá o mesmo código. O Mestre segue declarando.
#[test]
fn what_the_player_may_ask() {
    const KEY: &str = "000102030405060708090a0b0c0d0e0f";
    let m = map();
    let mut b = Board::new(&m, Mode::Pgr);
    for (id, x, owner) in [
        (1, 100, Owner::Player(7)),
        (2, 300, Owner::Player(8)),
        (3, 500, Owner::Master),
    ] {
        let body = Piece {
            owner,
            ..piece(x, 100)
        };
        run(&mut b, &m, &Intent::Place { piece: id, body });
    }
    let rolls = vec![(1, 12, 3), (2, 12, 2), (3, 12, 1)];
    run(&mut b, &m, &Intent::Initiative { rolls });
    let snapshot = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    let view: serde_json::Value =
        serde_json::from_str(&wire::view(&snapshot, MAP, "jogadores", "", KEY))
            .unwrap_or_else(|e| bad(&format!("{e}")));
    let view = view["vista"].to_string();
    let number = |id: u32| {
        let r: serde_json::Value =
            serde_json::from_str(&wire::audience_number(KEY, "jogadores", id))
                .unwrap_or_else(|e| bad(&format!("{e}")));
        r["numero"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or_else(|| bad("número"))
    };
    let action = Action {
        timing: Timing::new(2, 1, 2).unwrap_or_else(|_| bad("régua")),
        kind: ActionKind::Run,
    };
    let route = vec![p(100, 100), p(100, 200)];
    // (nome, a intenção, o código esperado: `None` segue para as regras)
    let all = |id: u32| -> Vec<(Intent, Option<&'static str>)> {
        let order = |order: Order| Intent::Order { piece: id, order };
        let (declares, master) = (Some("mestre_declara"), Some("so_mestre"));
        vec![
            (
                Intent::Move {
                    piece: id,
                    route: route.clone(),
                    expect: route[0],
                },
                None,
            ),
            (
                order(Order::GoTo {
                    dest: p(100, 200),
                    speed: 100,
                    jump: false,
                }),
                None,
            ),
            (
                order(Order::GoAlong {
                    path: vec![p(100, 200)],
                    speed: 100,
                    jump: false,
                }),
                None,
            ),
            (
                order(Order::Approach {
                    target: number(2),
                    speed: 100,
                    jump: false,
                }),
                None,
            ),
            (
                order(Order::Follow {
                    target: number(2),
                    speed: 100,
                }),
                None,
            ),
            (
                Intent::Face {
                    piece: id,
                    facing: Dir::new(0, 1).unwrap_or_else(|_| bad("direção")),
                },
                None,
            ),
            (
                Intent::Door {
                    piece: Some(id),
                    wall: 0,
                    action: DoorAction::Open,
                },
                None,
            ),
            (Intent::Declare { piece: id, action }, declares),
            (Intent::GiveUp { piece: id }, declares),
            (
                Intent::OffBeat {
                    piece: id,
                    ticks: 1,
                },
                declares,
            ),
            (
                Intent::OffBeatMove {
                    piece: id,
                    route: route.clone(),
                    expect: route[0],
                    area: false,
                },
                declares,
            ),
            (
                Intent::OffBeatMove {
                    piece: id,
                    route: route.clone(),
                    expect: route[0],
                    area: true,
                },
                declares,
            ),
            (
                Intent::Place {
                    piece: id,
                    body: piece(700, 700),
                },
                master,
            ),
            (
                Intent::PlaceHidden {
                    piece: id,
                    body: piece(700, 700),
                },
                master,
            ),
            (Intent::Remove { piece: id }, master),
            (
                Intent::Reposition {
                    piece: id,
                    to: p(700, 700),
                },
                master,
            ),
            (
                Intent::Hide {
                    piece: id,
                    mark: false,
                },
                master,
            ),
            (Intent::Show { piece: id }, master),
            (
                Intent::Ally {
                    piece: id,
                    shows_intents: true,
                },
                master,
            ),
            (Intent::Unally { piece: id }, master),
            (
                Intent::Delay {
                    piece: id,
                    ticks: 1,
                },
                master,
            ),
            (Intent::Dropped { piece: id }, master),
            (Intent::NoTarget { piece: id }, master),
            (Intent::Fall { piece: id, rest: 1 }, master),
            (
                Intent::Initiative {
                    rolls: vec![(id, 1, 1)],
                },
                master,
            ),
            (Intent::CloseTick, master),
            (
                Intent::Undo {
                    seq: 1,
                    until: None,
                },
                master,
            ),
            (Intent::Restore { seq: 1 }, master),
        ]
    };
    let text = |i: &Intent| wire::intent_to_json(i).unwrap_or_else(|e| bad(&format!("{e}")));
    let of = |reply: &str| -> serde_json::Value {
        serde_json::from_str(reply).unwrap_or_else(|e| bad(&format!("{e}")))
    };
    let lists = [number(1), number(2), number(3), 4_000_000_001].map(all);
    for row in 0..lists[0].len() {
        let mut replies = Vec::new();
        for (which, list) in lists.iter().enumerate() {
            let (intent, want) = &list[row];
            let json = text(intent);
            let reply = wire::player_intent(&snapshot, MAP, "jogador:7", &json, KEY);
            let got = of(&reply);
            let ours = of(&wire::preview(&view, MAP, "jogador:7", &json));
            match want {
                Some(code) => {
                    assert_eq!(got["recusa"], *code, "{json}: {reply}");
                    assert_eq!(got["jogador"]["recusa"], *code, "{json}: {reply}");
                    assert_eq!(got["jogador"]["frase"], got["frase"], "{json}: {reply}");
                    assert_eq!(ours["recusa"], *code, "{json}: {ours}");
                    assert_eq!(ours["frase"], got["frase"], "{json}: {ours}");
                    replies.push(reply);
                }
                None => {
                    for r in [&got, &ours] {
                        let code = r["recusa"].as_str().unwrap_or("");
                        assert!(
                            !["mestre_declara", "so_mestre"].contains(&code),
                            "{json}: {r}"
                        );
                    }
                    // a peça dele, na luta: a ordem e o virar valem
                    if which == 0 && matches!(intent, Intent::Order { .. } | Intent::Face { .. }) {
                        assert_eq!(got["jogador"], serde_json::json!({"ok": true}), "{json}");
                    }
                }
            }
            // sem mapa e sem instantâneo: só o que o Mestre declara já tem resposta
            let blind = wire::player_intent(b"", "{}", "jogador:7", &json, KEY);
            if *want == Some("mestre_declara") {
                assert_eq!(replies.last(), Some(&blind), "{json}");
            } else {
                assert_eq!(of(&blind)["recusa"], "mapa_invalido", "{json}: {blind}");
            }
        }
        replies.dedup();
        assert!(replies.len() <= 1, "{replies:?}");
    }
    // o Mestre declara pela peça do jogador
    let declare = text(&Intent::Declare { piece: 1, action });
    let r = of(&wire::intent(&snapshot, MAP, "mestre", &declare));
    assert!(r["eventos"].is_array(), "{r}");
    // e a prévia deixa também
    let declare = text(&Intent::Declare {
        piece: number(1),
        action,
    });
    let r = of(&wire::preview(&view, MAP, "mestre", &declare));
    assert!(r["eventos"].is_array(), "{r}");
}

/// O Mestre faz `intent`, que tem de valer.
fn run(b: &mut Board, m: &Map, intent: &Intent) {
    let events = validate(b, m, Role::Master, intent).unwrap_or_else(|e| bad(&format!("{e}")));
    for e in &events {
        apply(b, m, e).unwrap_or_else(|e| bad(&format!("{e}")));
    }
}
