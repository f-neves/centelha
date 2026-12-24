//! L13: a entrada na luta pela iniciativa e o contrapé (combate.md, "A linha do tempo: Ticks, Velocidade e
//! Iniciativa" e "O contrapé desce sozinho"), com as leituras Q2 (antes de entrar, a peça não declara, não anda e
//! não reage, com a Defesa inteira), Q3 (acima de 18 pontos, a mesma conta) e Q4 (o Tick base vem da mesa).

use std::collections::BTreeMap;

use centelha_grid::Point;
use centelha_grid::clock::{
    Action, ActionKind, ById, Clock, ClockEvent, ClockRefusal, Entry, Mode, MoveRefusal, OffBeat,
    Pace, entry, step,
};
use centelha_grid::ground::Support;
use centelha_grid::hash::Canonical;
use centelha_grid::tick::{Body, Field, Order};
use centelha_grid::timing::{Timing, TimingPhase};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn strike() -> Action {
    Action {
        timing: Timing::new(2, 1, 1).unwrap_or_else(|_| bad("régua")),
        kind: ActionKind::Strike {
            charge: false,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: false,
            reload: false,
        },
    }
}

fn idle_tick(c: &mut Clock) {
    step(
        c,
        &BTreeMap::new(),
        &BTreeMap::new(),
        Field::default(),
        &ById::new(),
    );
}

/// O Tick e os degraus de cada peça, na ordem das peças.
fn ticks_and_steps(base: u32, rolls: &[(u32, i32)]) -> Vec<(u32, u32, u32)> {
    entry(base, rolls)
        .iter()
        .map(|(&id, e)| (id, e.tick, e.steps))
        .collect()
}

/// O exemplo do livro: 13, 12, 10, 9 e 5. O 13 entra sozinho no Tick 1; o 12, o 10 e o 9, de 1 a 4 atrás, no
/// Tick 2 com −1d6; o 5, 8 atrás, no Tick 3 com −2d6.
#[test]
fn the_book_example() {
    assert_eq!(
        ticks_and_steps(1, &[(1, 13), (2, 12), (3, 10), (4, 9), (5, 5)]),
        [(1, 1, 0), (2, 2, 1), (3, 2, 1), (4, 2, 1), (5, 3, 2)]
    );
}

/// A tabela do livro, borda a borda (o atraso conta da maior, não de quem veio antes), o empate na maior, e acima
/// de 18 pontos a mesma conta (leitura Q3).
#[test]
fn the_table_edges_and_the_tie() {
    let rolls = [
        (1, 20),
        (2, 20),
        (3, 19),
        (4, 14),
        (5, 13),
        (6, 8),
        (7, 7),
        (8, 2),
    ];
    assert_eq!(
        ticks_and_steps(1, &rolls),
        [
            (1, 1, 0),
            (2, 1, 0),
            (3, 2, 1),
            (4, 2, 1),
            (5, 3, 2),
            (6, 3, 2),
            (7, 4, 3),
            (8, 4, 3)
        ]
    );
    // com bônus: 19 a 24 atrás, Tick 5 e −4d6; 25, Tick 6 e −5d6
    assert_eq!(
        ticks_and_steps(1, &[(1, 30), (2, 11), (3, 6), (4, 5)]),
        [(1, 1, 0), (2, 5, 4), (3, 5, 4), (4, 6, 5)]
    );
    // em cadeia, de 5 em 5: cada um conta da maior, e não do anterior
    assert_eq!(
        ticks_and_steps(1, &[(1, 18), (2, 13), (3, 8), (4, 3)]),
        [(1, 1, 0), (2, 2, 1), (3, 3, 2), (4, 4, 3)]
    );
}

/// O Tick base (leitura Q4), a peça repetida (vale a última), a lista vazia e as pontas do i32.
#[test]
fn the_base_tick_and_the_edges() {
    assert_eq!(
        ticks_and_steps(7, &[(1, 13), (2, 5)]),
        [(1, 7, 0), (2, 9, 2)]
    );
    assert_eq!(
        ticks_and_steps(1, &[(1, 13), (2, 5), (1, 4)]),
        [(1, 2, 1), (2, 1, 0)]
    );
    assert!(entry(1, &[]).is_empty());
    let far = entry(1, &[(1, i32::MAX), (2, i32::MIN)]);
    let e = far.get(2).copied().unwrap_or_else(|| bad("entrada"));
    assert_eq!(e.steps, 715_827_883, "⌈(2³² − 1) / 6⌉");
    assert_eq!(e.tick, 715_827_884);
    assert_eq!(
        entry(u32::MAX, &[(1, 10), (2, 0)]).get(2).map(|e| e.tick),
        Some(u32::MAX)
    );
}

/// O contrapé cai 1d6 a cada Tick que passa, pelo relógio e seja qual for a ação: quem entra no Tick 3 com −2d6
/// bate no 3 por −2d6, no 4 por −1d6 ou no 5 inteiro. Antes da entrada, os degraus inteiros; pelo `join`, nenhum.
#[test]
fn the_off_balance_falls_by_itself() {
    let mut c = Clock::new(Mode::Pgr);
    c.join_at(1, Entry { tick: 3, steps: 2 });
    c.join(2);
    let at: Vec<Option<u32>> = (1..=6).map(|t| c.off_balance(1, t)).collect();
    assert_eq!(at, [Some(2), Some(2), Some(2), Some(1), Some(0), Some(0)]);
    assert_eq!(c.off_balance(2, 1), Some(0));
    assert_eq!(c.off_balance(9, 1), None);
    // a ação não muda o contrapé: entra no 3, declara no 3, e no 4 ainda tem −1d6
    idle_tick(&mut c);
    idle_tick(&mut c);
    assert_eq!(c.tick(), 3);
    assert_eq!(
        c.apply(ClockEvent::Declare {
            piece: 1,
            action: strike()
        }),
        Ok(())
    );
    assert_eq!(c.off_balance(1, 3), Some(2));
    assert_eq!(c.off_balance(1, 4), Some(1));
    assert_eq!(c.entry(1), Some(Entry { tick: 3, steps: 2 }));
    assert_eq!(c.entry(2), None);
}

/// Resposta do autor, "Contrapé no P/G/R (19/12/2026)": vale o contrapé do Tick em que a ação é declarada, nos dois
/// sistemas, e no P/G/R o Preparo que vem depois não o desconta. A frase está no livro, e quem chama passa ao
/// `off_balance` o Tick da declaração: quem entra no Tick 3 com −2d6 e declara ali um ataque de Preparo 2 golpeia
/// no Tick 5 ainda com −2d6, embora o relógio já marque 0 no Tick 5.
#[test]
fn the_off_balance_is_the_declaration_tick() {
    let book = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/chapters/combate.md"),
    )
    .unwrap_or_else(|_| bad("o capítulo não abriu"));
    let at = book
        .find("### O contrapé desce sozinho")
        .unwrap_or_else(|| bad("a seção do contrapé não está no capítulo"));
    let rule = "Vale o contrapé do Tick em que a ação é declarada, nos dois sistemas: no P/G/R, o Preparo que vem depois não o desconta.";
    let section = &book[at..];
    let end = section[4..].find("\n#").map_or(section.len(), |e| e + 4);
    assert!(section[..end].contains(rule), "a frase não está na seção");
    assert!(
        section[..end].find(rule) > section[..end].find("Quem entrou no Tick 3 com −2d6"),
        "a frase vem depois do exemplo"
    );

    for mode in [Mode::Pgr, Mode::Simplified] {
        let mut c = Clock::new(mode);
        c.join_at(1, Entry { tick: 3, steps: 2 });
        idle_tick(&mut c);
        idle_tick(&mut c);
        let declared = c.tick();
        assert_eq!(
            c.apply(ClockEvent::Declare {
                piece: 1,
                action: strike()
            }),
            Ok(())
        );
        idle_tick(&mut c);
        idle_tick(&mut c);
        assert_eq!(c.tick(), 5);
        assert_eq!(c.phase(1), Some(TimingPhase::Blow(0)), "{mode:?}");
        assert_eq!(c.off_balance(1, declared), Some(2), "{mode:?}");
        assert_eq!(c.off_balance(1, c.tick()), Some(0), "{mode:?}");
    }
}

/// Antes de entrar (leitura Q2): fora da luta, não declara, não reage (nem o desvio de área), nada lhe acontece
/// no relógio, não anda, e a Defesa fica inteira. No Tick da entrada, está livre e declara.
#[test]
fn before_the_entry_the_piece_is_out_of_combat() {
    let mut c = Clock::new(Mode::Pgr);
    c.join_at(1, Entry { tick: 3, steps: 2 });
    for _ in 0..2 {
        assert_eq!(c.phase(1), Some(TimingPhase::OutOfCombat));
        assert_eq!(c.guard(1), Some(0));
        let events = [
            ClockEvent::Declare {
                piece: 1,
                action: strike(),
            },
            ClockEvent::OffBeat {
                piece: 1,
                what: OffBeat::Move { cm: 100 },
            },
            ClockEvent::OffBeat {
                piece: 1,
                what: OffBeat::AreaDodge { cm: 100 },
            },
            ClockEvent::OffBeat {
                piece: 1,
                what: OffBeat::Other { ticks: 1 },
            },
            ClockEvent::Delay { piece: 1, ticks: 1 },
            ClockEvent::Dropped { piece: 1 },
            ClockEvent::GiveUp { piece: 1 },
            ClockEvent::NoTarget { piece: 1 },
            ClockEvent::Fall { piece: 1, rest: 2 },
        ];
        for e in events {
            let before = c.clone();
            assert_eq!(c.apply(e), Err(ClockRefusal::NotEntered), "{e:?}");
            assert_eq!(c, before);
        }
        let bodies = BTreeMap::from([(
            1,
            Body {
                pos: p(0, 0),
                radius: 50,
                side: 0,
                standing: true,
                overhead_lift: 10,
                reach: 100,
                height: 170,
                support: Support::Biped,
                swarm: None,
            },
        )]);
        let orders = BTreeMap::from([(
            1,
            Order::GoTo {
                dest: p(500, 0),
                speed: 300,
                jump: false,
            },
        )]);
        let paces: ById<Pace> = [(
            1,
            Pace {
                movement_cm: 250,
                dash_cm: 600,
                run_cm: 900,
            },
        )]
        .into_iter()
        .collect();
        let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
        assert_eq!(out.refused.get(1), Some(&MoveRefusal::NotEntered));
        assert_eq!(out.tick.positions.get(&1), Some(&p(0, 0)));
    }
    assert_eq!(c.tick(), 3);
    assert_eq!(c.phase(1), Some(TimingPhase::Idle));
    assert_eq!(
        c.apply(ClockEvent::Declare {
            piece: 1,
            action: strike()
        }),
        Ok(())
    );
    assert_eq!(c.phase(1), Some(TimingPhase::Windup));
    assert_eq!(
        ClockRefusal::NotEntered.to_string(),
        "a peça ainda não entrou na luta"
    );
    assert_eq!(
        MoveRefusal::NotEntered.to_string(),
        "a peça ainda não entrou na luta"
    );
    assert_eq!(
        ClockRefusal::Busy(TimingPhase::OutOfCombat).to_string(),
        "só quem está livre declara, e a peça está em fora da luta"
    );
}

/// A entrada no Tick de agora e sem degrau é a mesma coisa que o `join` para a fase, mas o hash a distingue; e o
/// `join_at` numa peça que já está não muda nada.
#[test]
fn the_entry_reaches_the_hash() {
    let hash = |c: &Clock| {
        let mut w = Canonical::new();
        c.write(&mut w);
        w.hash()
    };
    let mut plain = Clock::new(Mode::Pgr);
    plain.join(1);
    let mut now = Clock::new(Mode::Pgr);
    now.join_at(1, Entry { tick: 1, steps: 0 });
    let mut late = Clock::new(Mode::Pgr);
    late.join_at(1, Entry { tick: 1, steps: 1 });
    let mut later = Clock::new(Mode::Pgr);
    later.join_at(1, Entry { tick: 2, steps: 1 });
    assert_eq!(now.phase(1), plain.phase(1));
    let all = [hash(&plain), hash(&now), hash(&late), hash(&later)];
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            assert_ne!(a, b);
        }
    }
    let before = later.clone();
    later.join_at(1, Entry { tick: 9, steps: 9 });
    later.join(1);
    assert_eq!(later, before);
    let before = plain.clone();
    plain.join_at(1, Entry { tick: 9, steps: 9 });
    assert_eq!(plain, before);
}
