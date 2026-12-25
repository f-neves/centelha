//! O relógio da mesa (a fita do tempo, partes b1 e b2): as fases Tick a Tick pelos exemplos do capítulo (L2), a
//! Defesa de cada fase (L7), o passo de cada fase (L11), os eventos da mesa (a ação fora de hora, o espelho, o
//! limiar, a desistência, o corte da Rajada e a queda), a Corrida e o Salto, e o hash do relógio.

use std::collections::BTreeMap;

use centelha_grid::Point;
use centelha_grid::clock::{
    Action, ActionKind, ById, Clock, ClockEvent, ClockRefusal, Entry, Mode, MoveRefusal, Pace, step,
};
use centelha_grid::ground::Support;
use centelha_grid::hash::Canonical;
use centelha_grid::tick::{Body, Field, Order};
use centelha_grid::timing::{Timing, TimingPhase};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn timing(w: u32, b: u32, r: u32) -> Timing {
    Timing::new(w, b, r).unwrap_or_else(|_| bad("régua"))
}

fn strike(t: Timing) -> Action {
    with(t, false, false, false)
}

fn with(t: Timing, charge: bool, jumping: bool, off_hand_guard: bool) -> Action {
    Action {
        timing: t,
        kind: ActionKind::Strike {
            charge,
            jumping,
            off_hand_guard,
            dual: false,
            ranged: false,
            reload: false,
        },
    }
}

fn body(x: i32, side: u32) -> Body {
    Body {
        pos: p(x, 0),
        radius: 50,
        side,
        standing: true,
        overhead_lift: 10,
        reach: 100,
        height: 170,
        support: Support::Biped,
        swarm: None,
    }
}

fn go(x: i32, speed: i32) -> Order {
    Order::GoTo {
        dest: p(x, 0),
        speed,
        jump: false,
    }
}

const PACE: Pace = Pace {
    movement_cm: 250,
    dash_cm: 600,
    run_cm: 900,
};

fn declare(c: &mut Clock, piece: u32, action: Action) {
    c.apply(ClockEvent::Declare { piece, action })
        .unwrap_or_else(|e| bad(&format!("declarar: {e}")));
}

/// Um Tick sem ninguém andando.
fn idle_tick(c: &mut Clock) {
    step(
        c,
        &BTreeMap::new(),
        &BTreeMap::new(),
        Field::default(),
        &ById::new(),
    );
}

/// A Besta Média (Preparo 9, Golpe 1, Recuperação 2) declarada no Tick 1: Preparo do 1 ao 9, Golpe no 10,
/// Recuperação no 11 e no 12, livre no 13 (combate.md: "dos Ticks 0 ao 8 em Preparo", com a contagem do Grid
/// começando no 1, L2).
#[test]
fn the_crossbow_runs_tick_by_tick() {
    let mut c = Clock::new(Mode::Pgr);
    assert_eq!(c.tick(), 1);
    c.join(7);
    declare(&mut c, 7, strike(timing(9, 1, 2)));
    let mut seen = Vec::new();
    for _ in 0..13 {
        seen.push((c.tick(), c.phase(7)));
        idle_tick(&mut c);
    }
    let mut want: Vec<(u32, Option<TimingPhase>)> =
        (1..=9).map(|t| (t, Some(TimingPhase::Windup))).collect();
    want.extend([
        (10, Some(TimingPhase::Blow(0))),
        (11, Some(TimingPhase::Recovery)),
        (12, Some(TimingPhase::Recovery)),
        (13, Some(TimingPhase::Idle)),
    ]);
    assert_eq!(seen, want);
    assert_eq!(c.action(7), None);
    // livre no 13, declara de novo
    assert_eq!(c.tick(), 14);
    declare(&mut c, 7, strike(timing(1, 1, 3)));
}

/// O Tick da declaração da ação em curso: o mesmo do começo ao fim da ação, também com o espelho, e `None` sem
/// ação em curso ou fora do relógio.
#[test]
fn the_declared_tick() {
    for mode in [Mode::Pgr, Mode::Simplified] {
        let mut c = Clock::new(mode);
        c.join(7);
        c.join(8);
        assert_eq!(c.declared_at(7), None);
        assert_eq!(c.declared_at(9), None);
        idle_tick(&mut c);
        idle_tick(&mut c);
        declare(&mut c, 7, strike(timing(3, 1, 2)));
        assert_eq!(c.declared_at(7), Some(3));
        assert_eq!(c.declared_at(8), None);
        idle_tick(&mut c);
        c.apply(ClockEvent::Delay { piece: 7, ticks: 2 })
            .unwrap_or_else(|e| bad(&format!("espelho: {e}")));
        let mut acting = 0;
        for _ in 0..12 {
            assert_eq!(
                c.declared_at(7),
                c.action(7).map(|_| 3),
                "Tick {} {mode:?}",
                c.tick()
            );
            acting += usize::from(c.action(7).is_some());
            idle_tick(&mut c);
        }
        // do Tick 4 ao 10: o Preparo de 3 com mais 2 do espelho, o Golpe e a Recuperação
        assert_eq!(acting, 7, "{mode:?}");
        assert_eq!(c.declared_at(7), None);
        let now = c.tick();
        declare(&mut c, 7, strike(timing(1, 1, 1)));
        assert_eq!(c.declared_at(7), Some(now));
    }
}

/// Duas adagas declaradas no Tick 3 golpeiam no Tick 4 (combate.md).
#[test]
fn daggers_declared_on_3_strike_on_4() {
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    c.join(2);
    idle_tick(&mut c);
    idle_tick(&mut c);
    assert_eq!(c.tick(), 3);
    declare(&mut c, 1, strike(timing(1, 1, 3)));
    declare(&mut c, 2, strike(timing(1, 1, 3)));
    idle_tick(&mut c);
    assert_eq!(
        (c.tick(), c.phase(1), c.phase(2)),
        (4, Some(TimingPhase::Blow(0)), Some(TimingPhase::Blow(0)))
    );
}

/// Só quem está livre declara; a recusa diz a fase. A peça fora do relógio é recusada.
#[test]
fn only_idle_pieces_declare() {
    let mut c = Clock::new(Mode::Pgr);
    let flurry = timing(1, 1, 3)
        .flurry(2, 3)
        .unwrap_or_else(|_| bad("rajada"));
    let declare_now = |c: &mut Clock| {
        c.apply(ClockEvent::Declare {
            piece: 1,
            action: strike(flurry),
        })
    };
    assert_eq!(declare_now(&mut c), Err(ClockRefusal::UnknownPiece));
    c.join(1);
    assert_eq!(declare_now(&mut c), Ok(()));
    let before = c.clone();
    assert_eq!(
        declare_now(&mut c),
        Err(ClockRefusal::Busy(TimingPhase::Windup))
    );
    assert_eq!(c, before, "a recusa não muda nada");
    idle_tick(&mut c);
    assert_eq!(
        declare_now(&mut c),
        Err(ClockRefusal::Busy(TimingPhase::Blow(0)))
    );
    idle_tick(&mut c);
    assert_eq!(
        declare_now(&mut c),
        Err(ClockRefusal::Busy(TimingPhase::Blow(1)))
    );
    idle_tick(&mut c);
    assert_eq!(
        declare_now(&mut c),
        Err(ClockRefusal::Busy(TimingPhase::Recovery))
    );
    assert_eq!(
        ClockRefusal::Busy(TimingPhase::Recovery).to_string(),
        "só quem está livre declara, e a peça está em Recuperação"
    );
    // join de novo não tira a ação
    c.join(1);
    assert_eq!(c.phase(1), Some(TimingPhase::Recovery));
}

/// A Defesa de cada Tick da ação, do primeiro ao livre.
fn guards(mode: Mode, action: Action) -> Vec<i32> {
    let mut c = Clock::new(mode);
    c.join(1);
    declare(&mut c, 1, action);
    let mut out = Vec::new();
    for _ in 0..=action.timing.speed() {
        out.push(c.guard(1).unwrap_or_else(|| bad("guarda")));
        idle_tick(&mut c);
    }
    out
}

/// L7: Preparo −2, Golpe −4, Recuperação −2 por golpe pendurado; os acréscimos da Investida, do Golpe saltando e
/// da guarda da outra mão; na versão simplificada, o custo nos Ticks da ação é 2 × Velocidade + 2, e o −2 por
/// golpe fica até a próxima ação.
#[test]
fn the_guard_of_each_phase() {
    let light = timing(1, 1, 3);
    assert_eq!(
        guards(Mode::Pgr, strike(light)),
        vec![-2, -4, -2, -2, -2, 0]
    );
    let flurry = light.flurry(3, 3).unwrap_or_else(|_| bad("rajada"));
    assert_eq!(
        guards(Mode::Pgr, strike(flurry)),
        vec![-2, -4, -4, -4, -6, -6, -6, -6, -6, 0]
    );
    let dual = light.dual(0).unwrap_or_else(|_| bad("dupla"));
    assert_eq!(guards(Mode::Pgr, strike(dual)), vec![-2, -4, -4, -4, -4, 0]);
    let medium = timing(2, 1, 3);
    let charge = with(medium, true, false, false);
    assert_eq!(guards(Mode::Pgr, charge), vec![-4, -4, -4, -2, -2, -2, 0]);
    let jumping = with(medium, false, true, false);
    assert_eq!(guards(Mode::Pgr, jumping), vec![-4, -4, -6, -4, -4, -4, 0]);
    // correr, saltar e golpear: os dois −2 a mais somam (−4 a mais no Preparo)
    let both = with(medium, true, true, false);
    assert_eq!(guards(Mode::Pgr, both)[0], -6);
    let guarded = with(medium, false, false, true);
    assert_eq!(guards(Mode::Pgr, guarded), vec![-2, -2, -2, -2, -2, -2, 0]);
    // versão simplificada: −2 em cada Tick de Recuperação, e o total nos Ticks da ação é 2V + 2; livre, o −2 fica
    for t in [
        light,
        medium,
        timing(3, 1, 3),
        timing(12, 1, 2),
        timing(3, 1, 1),
    ] {
        let g = guards(Mode::Simplified, strike(t));
        let (free, during) = g.split_last().unwrap_or_else(|| bad("guarda"));
        let total: i32 = during.iter().sum();
        let v = i32::try_from(t.speed()).unwrap_or(0);
        assert_eq!(total, -(2 * v + 2), "{t:?}");
        assert_eq!(*free, -2, "{t:?}");
    }
    // na simplificada, cada golpe dado conta (combate.md, "Rajada": "−6 até a sua próxima ação" com 3 golpes, −4
    // com 2), na Recuperação e livre até a próxima ação
    assert_eq!(
        guards(Mode::Simplified, strike(flurry)),
        vec![-2, -4, -4, -4, -6, -6, -6, -6, -6, -6]
    );
    assert_eq!(
        guards(Mode::Simplified, strike(dual)),
        vec![-2, -4, -4, -4, -4, -4]
    );
    // o Golpe saltando não fica depois da ação
    assert_eq!(
        guards(Mode::Simplified, with(light, false, true, false)),
        vec![-4, -6, -4, -4, -4, -2]
    );
    // a próxima ação zera o que ficou
    let mut c = Clock::new(Mode::Simplified);
    c.join(1);
    declare(&mut c, 1, strike(flurry));
    for _ in 0..flurry.speed() {
        idle_tick(&mut c);
    }
    assert_eq!(c.guard(1), Some(-6));
    idle_tick(&mut c);
    assert_eq!(c.guard(1), Some(-6), "livre, o −6 fica");
    declare(&mut c, 1, strike(light));
    assert_eq!(c.guard(1), Some(-2));
    // fora do relógio
    assert_eq!(Clock::new(Mode::Pgr).guard(9), None);
}

/// L11: o passo de cada fase.
#[test]
fn the_step_of_each_phase() {
    let bodies: BTreeMap<u32, Body> =
        [(1, body(0, 1)), (2, body(-5000, 2)), (3, body(5000, 2))].into();
    let paces: ById<Pace> = [(1, PACE)].into_iter().collect();
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    c.join(3);
    declare(&mut c, 1, strike(timing(2, 1, 1)));
    let orders: BTreeMap<u32, Order> =
        [(1, go(3000, 1000)), (2, go(-9000, 700)), (3, go(9000, 700))].into();
    // Preparo: o passo é cortado no Deslocamento; a peça fora do relógio e a livre andam a ordem inteira; a peça
    // 3 está no relógio, livre, e anda sem teto
    let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
    assert!(out.refused.is_empty());
    assert_eq!(out.tick.positions.get(&1), Some(&p(250, 0)));
    assert_eq!(out.tick.positions.get(&2), Some(&p(-5700, 0)));
    assert_eq!(out.tick.positions.get(&3), Some(&p(5700, 0)));
    // a ordem mais curta que o Deslocamento anda inteira
    let short: BTreeMap<u32, Order> = [(1, go(3000, 100))].into();
    let out = step(&mut c, &bodies, &short, Field::default(), &paces);
    assert_eq!(out.tick.positions.get(&1), Some(&p(100, 0)));
    // Golpe e Recuperação: não anda
    assert_eq!(c.phase(1), Some(TimingPhase::Blow(0)));
    let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
    assert_eq!(out.refused.get(1), Some(&MoveRefusal::Blow));
    assert_eq!(out.tick.positions.get(&1), Some(&p(0, 0)));
    let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
    assert_eq!(out.refused.get(1), Some(&MoveRefusal::Recovery));
    assert_eq!(out.tick.positions.get(&1), Some(&p(0, 0)));
    // livre: a ordem inteira
    assert_eq!(c.phase(1), Some(TimingPhase::Idle));
    let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
    assert_eq!(out.tick.positions.get(&1), Some(&p(1000, 0)));
    // sem os passos da ficha, o Preparo não anda
    declare(&mut c, 1, strike(timing(2, 1, 1)));
    let out = step(&mut c, &bodies, &orders, Field::default(), &ById::new());
    assert_eq!(out.refused.get(1), Some(&MoveRefusal::NoPace));
}

/// A Investida corre o Preparo: Arranque nos 3 primeiros Ticks da ação, Corrida depois.
#[test]
fn the_charge_runs_the_windup() {
    let bodies: BTreeMap<u32, Body> = [(1, body(0, 1))].into();
    let paces: ById<Pace> = [(1, PACE)].into_iter().collect();
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    // a Besta Grande não investe, mas a régua longa mostra o Arranque e a Corrida
    declare(&mut c, 1, with(timing(5, 1, 1), true, false, false));
    let mut walked = Vec::new();
    for _ in 0..5 {
        let orders: BTreeMap<u32, Order> = [(1, go(30_000, 5000))].into();
        let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
        walked.push(out.tick.positions.get(&1).map(|q| q.x()));
    }
    assert_eq!(
        walked,
        vec![Some(600), Some(600), Some(600), Some(900), Some(900)]
    );
}

/// O hash do relógio: a ordem dos bytes é a do contrato.
#[test]
fn the_clock_hash_writes_its_fields() {
    let mut c = Clock::new(Mode::Simplified);
    c.join(5);
    c.join(2);
    c.join_at(7, Entry { tick: 3, steps: 2 });
    declare(&mut c, 5, with(timing(2, 1, 3), true, false, true));
    let mut w = Canonical::new();
    c.write(&mut w);
    let mut want = Canonical::new();
    want.u32(1).u8(1).u32(3);
    // a peça 2: sem ação, sem dívida, sem travas, sem Corrida, sem Defesa que fica, sem desistência, nada pago,
    // sem queda, entrou pelo `join`
    want.u32(2).u8(0);
    want.u32(0).u8(0).u32(0).i32(0).u8(0).i32(0).u8(0).u8(0);
    // a peça 5: ataque 2/1/3 declarado no 1, Investida e guarda da outra mão, sem pausa; já agiu
    want.u32(5)
        .u8(1)
        .u8(0)
        .u32(2)
        .u32(1)
        .u32(3)
        .u32(1)
        .u8(0b101)
        .u32(0);
    want.u32(0).u8(0b10).u32(0).i32(0).u8(0).i32(0).u8(0).u8(0);
    // a peça 7: fora da luta até o Tick 3, com 2 degraus
    want.u32(7).u8(0);
    want.u32(0).u8(0).u32(0).i32(0).u8(0).i32(0).u8(0);
    want.u8(1).u32(3).u32(2);
    assert_eq!(w.as_bytes(), want.as_bytes());
    // o Tick que anda muda o hash; dois relógios iguais dão o mesmo
    let same = c.clone();
    let mut a = Canonical::new();
    same.write(&mut a);
    assert_eq!(a.hash(), w.hash());
    idle_tick(&mut c);
    let mut b = Canonical::new();
    c.write(&mut b);
    assert_ne!(b.hash(), w.hash());
    let mut pgr = Clock::new(Mode::Pgr);
    pgr.join(2);
    let mut x = Canonical::new();
    pgr.write(&mut x);
    let mut y = Canonical::new();
    y.u32(1).u8(0).u32(1).u32(2).u8(0);
    y.u32(0).u8(0).u32(0).i32(0).u8(0).i32(0).u8(0).u8(0);
    assert_eq!(x.as_bytes(), y.as_bytes());
    // os outros dois sinais
    let mut s = Clock::new(Mode::Pgr);
    s.join(1);
    declare(&mut s, 1, with(timing(1, 1, 3), false, true, false));
    let mut z = Canonical::new();
    s.write(&mut z);
    let mut want = Canonical::new();
    want.u32(1).u8(0).u32(1).u32(1);
    want.u8(1)
        .u8(0)
        .u32(1)
        .u32(1)
        .u32(3)
        .u32(1)
        .u8(0b010)
        .u32(0);
    want.u32(0).u8(0b10).u32(0).i32(0).u8(0).i32(0).u8(0).u8(0);
    assert_eq!(z.as_bytes(), want.as_bytes());
}

proptest! {
    // declarações e Ticks quaisquer: a Defesa nunca é positiva, a fase só anda para a frente e a peça fica livre
    // exatamente na Velocidade
    #[test]
    fn the_clock_keeps_its_order(
        lines in prop::collection::vec((1..=12_u32, 1..=3_u32, 0..=4_u32, any::<bool>(), any::<bool>(), any::<bool>()), 1..6),
        gaps in prop::collection::vec(0..4_u32, 1..6),
        simplified in any::<bool>(),
    ) {
        let mut c = Clock::new(if simplified { Mode::Simplified } else { Mode::Pgr });
        c.join(1);
        for ((w, b, r, charge, jumping, guard), gap) in lines.iter().zip(gaps.iter().cycle()) {
            for _ in 0..*gap {
                idle_tick(&mut c);
            }
            let t = Timing::new(*w, *b, *r).unwrap_or_else(|_| bad("régua"));
            let start = c.tick();
            prop_assert_eq!(c.phase(1), Some(TimingPhase::Idle));
            c.apply(ClockEvent::Declare { piece: 1, action: with(t, *charge, *jumping, *guard) })
                .unwrap_or_else(|e| bad(&format!("{e}")));
            let mut last = 0_u8;
            while c.tick() < start + t.speed() {
                let rank = match c.phase(1) {
                    Some(TimingPhase::Windup) => 1,
                    Some(TimingPhase::Blow(_)) => 2,
                    Some(TimingPhase::Recovery) => 3,
                    other => bad(&format!("fase fora da ação: {other:?}")),
                };
                prop_assert!(rank >= last);
                last = rank;
                let g = c.guard(1).unwrap_or(1);
                prop_assert!((-10..=-2).contains(&g), "{}", g);
                idle_tick(&mut c);
            }
            prop_assert_eq!(c.phase(1), Some(TimingPhase::Idle));
            let after = if simplified { -2 * i32::try_from(*b).unwrap_or(0) } else { 0 };
            prop_assert_eq!(c.guard(1), Some(after));
            prop_assert_eq!(c.action(1), None);
        }
    }
}
