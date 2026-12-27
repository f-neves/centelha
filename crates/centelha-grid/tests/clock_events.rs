//! Os eventos da mesa no relógio (a fita do tempo, parte b2): a ação fora de hora com a dívida e as travas, o
//! espelho, o limiar, a desistência, a Rajada sem alvo, a Corrida, o Salto, a Recuperação da queda (L9), a
//! recarga e a Investida só corpo a corpo (L10).

use std::collections::BTreeMap;

use centelha_grid::Point;
use centelha_grid::clock::{
    Action, ActionKind, ById, Clock, ClockEvent, ClockRefusal, Mode, MoveRefusal, OffBeat, Pace,
    Stride, step,
};
use centelha_grid::ground::Support;
use centelha_grid::hash::Canonical;
use centelha_grid::tick::{Body, Field, Order};
use centelha_grid::timing::{MOVEMENT_TIMING, Timing, TimingPhase};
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
    Action {
        timing: t,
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

/// O tiro: a distância, com ou sem recarga (a besta).
fn shot(t: Timing, reload: bool) -> Action {
    Action {
        timing: t,
        kind: ActionKind::Strike {
            charge: false,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: true,
            reload,
        },
    }
}

fn run(t: Timing) -> Action {
    Action {
        timing: t,
        kind: ActionKind::Run,
    }
}

fn jump(t: Timing) -> Action {
    Action {
        timing: t,
        kind: ActionKind::Jump,
    }
}

fn body(x: i32) -> Body {
    Body {
        pos: p(x, 0),
        radius: 50,
        side: 1,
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

fn ok(c: &mut Clock, e: ClockEvent) {
    c.apply(e)
        .unwrap_or_else(|why| bad(&format!("{e:?}: {why}")));
}

fn declare(c: &mut Clock, piece: u32, action: Action) {
    ok(c, ClockEvent::Declare { piece, action });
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

/// As fases da peça 1 a partir do Tick de agora, por `n` Ticks.
fn phases(c: &mut Clock, n: usize) -> Vec<TimingPhase> {
    let mut out = Vec::new();
    for _ in 0..n {
        out.push(c.phase(1).unwrap_or_else(|| bad("fase")));
        idle_tick(c);
    }
    out
}

use TimingPhase::{Blow, Debt, FallRest, Idle, Recovery, Windup};

/// A ação fora de hora: na Recuperação, 1 Tick por metro começado vai para a dívida, que se paga depois da
/// Recuperação; uma por ação; o desvio de área não conta na trava e soma os Ticks.
#[test]
fn the_off_beat_goes_into_debt() {
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    declare(&mut c, 1, strike(timing(1, 1, 3)));
    // no Preparo não se reage
    assert_eq!(
        c.apply(ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Move { cm: 100 },
        }),
        Err(ClockRefusal::WindupDoesNotReact)
    );
    idle_tick(&mut c);
    // no Golpe, só o desvio de área
    assert_eq!(
        c.apply(ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Other { ticks: 3 },
        }),
        Err(ClockRefusal::NoOffBeatNow(Blow(0)))
    );
    ok(
        &mut c,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::AreaDodge { cm: 150 },
        },
    );
    assert_eq!(c.debt(1), Some(2));
    idle_tick(&mut c);
    // Recuperação: anda 2,5 m (3 Ticks), e a segunda ação fora de hora é recusada
    ok(
        &mut c,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Move { cm: 250 },
        },
    );
    assert_eq!(c.debt(1), Some(5));
    let before = c.clone();
    assert_eq!(
        c.apply(ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Other { ticks: 3 },
        }),
        Err(ClockRefusal::OneOffBeatPerAction)
    );
    assert_eq!(c, before, "a recusa não muda nada");
    // o desvio de área ainda cabe, e soma
    ok(
        &mut c,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::AreaDodge { cm: 100 },
        },
    );
    assert_eq!(c.debt(1), Some(6));
    // preço zero
    assert_eq!(
        c.apply(ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::AreaDodge { cm: 0 },
        }),
        Err(ClockRefusal::NoTicks)
    );
    // o resto da Recuperação (Ticks 3 a 5), os 6 Ticks de dívida (6 a 11) e livre no 12
    let seen = phases(&mut c, 9);
    assert_eq!(
        seen,
        vec![
            Recovery, Recovery, Recovery, Debt, Debt, Debt, Debt, Debt, Debt
        ]
    );
    assert_eq!(c.tick(), 12);
    assert_eq!(c.phase(1), Some(Idle));
    // na dívida, uma ação fora de hora nova só depois da próxima ação: a trava ainda é da mesma
    let mut d = Clock::new(Mode::Pgr);
    d.join(1);
    declare(&mut d, 1, strike(timing(1, 1, 1)));
    idle_tick(&mut d);
    idle_tick(&mut d);
    ok(
        &mut d,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Other { ticks: 3 },
        },
    );
    idle_tick(&mut d);
    assert_eq!(d.phase(1), Some(Debt));
    assert_eq!(
        d.apply(ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Move { cm: 50 },
        }),
        Err(ClockRefusal::OneOffBeatPerAction)
    );
    // a ação seguinte solta a trava
    idle_tick(&mut d);
    idle_tick(&mut d);
    idle_tick(&mut d);
    declare(&mut d, 1, strike(timing(1, 1, 1)));
    idle_tick(&mut d);
    idle_tick(&mut d);
    ok(
        &mut d,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Move { cm: 50 },
        },
    );
    assert_eq!(
        ClockRefusal::OneOffBeatPerAction.to_string(),
        "é uma ação fora de hora por ação"
    );
}

/// Livre, só o desvio de área (quem ainda não entrou na luta também desvia); a outra ação fora de hora, não.
/// Na Recuperação da queda, antes da primeira ação, só o desvio de área.
#[test]
fn before_the_first_action_only_the_area_dodge() {
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    assert_eq!(
        c.apply(ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Move { cm: 100 },
        }),
        Err(ClockRefusal::NoOffBeatNow(Idle))
    );
    ok(
        &mut c,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::AreaDodge { cm: 300 },
        },
    );
    assert_eq!(c.phase(1), Some(Debt));
    // caiu antes de agir: na Recuperação da queda, a ação fora de hora barra na trava da primeira ação
    let mut f = Clock::new(Mode::Pgr);
    f.join(1);
    ok(&mut f, ClockEvent::Fall { piece: 1, rest: 2 });
    assert_eq!(
        f.apply(ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Other { ticks: 3 },
        }),
        Err(ClockRefusal::BeforeFirstAction)
    );
    ok(
        &mut f,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::AreaDodge { cm: 100 },
        },
    );
    assert_eq!(phases(&mut f, 4), vec![FallRest, FallRest, Debt, Idle]);
}

/// A queda aceita agora, com os Ticks que valem.
fn fall(c: &mut Clock, rest: u32) {
    let rest = c.fall_rest(1, rest);
    ok(c, ClockEvent::Fall { piece: 1, rest });
}

/// Duas quedas não somam: vale a Recuperação que acaba mais tarde, seja qual for a primeira, no mesmo Tick ou com a segunda
/// ainda na Recuperação da primeira. A sem Recuperação não apaga a que há.
#[test]
fn two_falls_keep_the_later_end() {
    // os Ticks de cada queda, quantos passam entre as duas, e quantos a peça fica ao todo
    for (first, between, second, all) in [
        (3, 0, 1, 3),
        (1, 0, 3, 3),
        (3, 0, 3, 3),
        (3, 0, 0, 3),
        (3, 2, 3, 5),
        (3, 2, 1, 3),
        (4, 1, 1, 4),
        (3, 2, 0, 3),
        // a primeira já acabou
        (1, 2, 2, 4),
    ] {
        let mut c = Clock::new(Mode::Pgr);
        c.join(1);
        fall(&mut c, first);
        let mut seen = phases(&mut c, between);
        fall(&mut c, second);
        seen.extend(phases(&mut c, 8));
        // caída do primeiro ao último Tick; livre depois, e antes da segunda queda se a primeira já acabou
        let mut want = vec![FallRest; all];
        for f in want.iter_mut().take(between).skip(first as usize) {
            *f = Idle;
        }
        want.resize(between + 8, Idle);
        assert_eq!(seen, want, "{first} {between} {second}");
    }
}

/// Na dívida e na Recuperação, a ordem de andar só anda os centímetros pagos naquele Tick.
#[test]
fn the_paid_move_walks() {
    let bodies: BTreeMap<u32, Body> = [(1, body(0))].into();
    let paces: ById<Pace> = [(1, PACE)].into_iter().collect();
    let orders: BTreeMap<u32, Order> = [(1, go(5000, 1000))].into();
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    declare(&mut c, 1, strike(timing(1, 1, 2)));
    idle_tick(&mut c);
    idle_tick(&mut c);
    assert_eq!(c.phase(1), Some(Recovery));
    ok(
        &mut c,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Move { cm: 180 },
        },
    );
    let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
    assert!(out.refused.is_empty());
    assert_eq!(out.tick.positions.get(&1), Some(&p(180, 0)));
    // o pago vale só no Tick do pagamento
    let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
    assert_eq!(out.refused.get(1), Some(&MoveRefusal::Recovery));
    assert_eq!(c.phase(1), Some(Debt));
    let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
    assert_eq!(out.refused.get(1), Some(&MoveRefusal::Debt));
    // o desvio de área no Golpe também anda
    let mut g = Clock::new(Mode::Pgr);
    g.join(1);
    declare(&mut g, 1, strike(timing(1, 1, 2)));
    idle_tick(&mut g);
    ok(
        &mut g,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::AreaDodge { cm: 300 },
        },
    );
    let out = step(&mut g, &bodies, &orders, Field::default(), &paces);
    assert_eq!(out.tick.positions.get(&1), Some(&p(300, 0)));
    // duas no mesmo Tick: os centímetros somam
    let mut h = Clock::new(Mode::Pgr);
    h.join(1);
    declare(&mut h, 1, strike(timing(1, 1, 2)));
    idle_tick(&mut h);
    idle_tick(&mut h);
    ok(
        &mut h,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Move { cm: 100 },
        },
    );
    ok(
        &mut h,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::AreaDodge { cm: 200 },
        },
    );
    let out = step(&mut h, &bodies, &orders, Field::default(), &paces);
    assert_eq!(out.tick.positions.get(&1), Some(&p(300, 0)));
}

/// A dívida não passa do teto da régua.
#[test]
fn the_debt_has_a_ceiling() {
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    declare(&mut c, 1, strike(timing(1, 1, 2)));
    idle_tick(&mut c);
    idle_tick(&mut c);
    ok(
        &mut c,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Other { ticks: 1_000 },
        },
    );
    assert_eq!(
        c.apply(ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::AreaDodge { cm: 100 },
        }),
        Err(ClockRefusal::TooLong)
    );
    assert_eq!(c.debt(1), Some(1_000));
}

fn hash(c: &Clock) -> u64 {
    let mut w = Canonical::new();
    c.write(&mut w);
    w.hash()
}

/// Cada campo do tempo da peça entra no hash: relógios que só diferem num deles dão hashes diferentes.
#[test]
fn every_field_reaches_the_hash() {
    let base = || {
        let mut c = Clock::new(Mode::Pgr);
        c.join(1);
        c
    };
    let mut all = vec![hash(&base())];
    // a pausa do espelho, curta e longa
    for ticks in [1, 2] {
        let mut c = base();
        declare(&mut c, 1, strike(timing(3, 1, 1)));
        ok(&mut c, ClockEvent::Delay { piece: 1, ticks });
        all.push(hash(&c));
    }
    // a dívida e a trava, e só o desvio (dívida sem trava)
    let mut d = base();
    declare(&mut d, 1, strike(timing(1, 1, 2)));
    idle_tick(&mut d);
    idle_tick(&mut d);
    let recovering = d.clone();
    all.push(hash(&recovering));
    // andar 1 m e desviar 1 m: a mesma dívida e os mesmos centímetros, só a trava muda
    ok(
        &mut d,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Move { cm: 100 },
        },
    );
    all.push(hash(&d));
    let mut e = recovering.clone();
    ok(
        &mut e,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::AreaDodge { cm: 100 },
        },
    );
    all.push(hash(&e));
    // a desistência
    let mut g = base();
    declare(&mut g, 1, strike(timing(3, 1, 1)));
    ok(&mut g, ClockEvent::GiveUp { piece: 1 });
    all.push(hash(&g));
    // a queda
    for rest in [1, 2] {
        let mut f = base();
        ok(&mut f, ClockEvent::Fall { piece: 1, rest });
        all.push(hash(&f));
    }
    // a Corrida que ficou (o −4) e os Ticks correndo
    let mut r = base();
    declare(&mut r, 1, run(timing(1, 1, 0)));
    idle_tick(&mut r);
    all.push(hash(&r));
    idle_tick(&mut r);
    all.push(hash(&r));
    // o Salto e a Corrida declarados
    let mut j = base();
    declare(&mut j, 1, jump(timing(1, 1, 0)));
    all.push(hash(&j));
    let mut k = base();
    declare(&mut k, 1, run(timing(1, 1, 0)));
    all.push(hash(&k));
    // a dupla
    let mut s = base();
    declare(&mut s, 1, strike(timing(1, 2, 2)));
    all.push(hash(&s));
    let mut dw = base();
    declare(
        &mut dw,
        1,
        Action {
            timing: timing(1, 2, 2),
            kind: ActionKind::Strike {
                charge: false,
                jumping: false,
                off_hand_guard: false,
                dual: true,
                ranged: false,
                reload: false,
            },
        },
    );
    all.push(hash(&dw));
    // o tiro, e o tiro com recarga
    for reload in [false, true] {
        let mut sh = base();
        declare(&mut sh, 1, shot(timing(1, 2, 2), reload));
        all.push(hash(&sh));
    }
    // a desistência não fica depois do Tick: igual a quem caiu pelo limiar no mesmo Tick
    let mut dropped = base();
    declare(&mut dropped, 1, strike(timing(3, 1, 1)));
    ok(&mut dropped, ClockEvent::Dropped { piece: 1 });
    idle_tick(&mut g);
    idle_tick(&mut dropped);
    assert_eq!(hash(&g), hash(&dropped));
    let n = all.len();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), n, "dois relógios diferentes com o mesmo hash");
}

/// O espelho: no Preparo, o Preparo cresce; entre os golpes da Rajada, empurra os que faltam (a espera conta como
/// Preparo, −2); no Golpe de uma ação de golpe só, não atrasa.
#[test]
fn the_mirror_delays() {
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    declare(&mut c, 1, strike(timing(2, 1, 1)));
    idle_tick(&mut c);
    ok(&mut c, ClockEvent::Delay { piece: 1, ticks: 2 });
    let mut seen = vec![Windup];
    seen.extend(phases(&mut c, 5));
    assert_eq!(
        seen,
        vec![Windup, Windup, Windup, Windup, Blow(0), Recovery]
    );
    assert_eq!(c.phase(1), Some(Idle));
    // a Rajada de 3: o espelho no segundo golpe empurra o segundo e o terceiro
    let flurry = timing(1, 1, 3)
        .flurry(3, 3)
        .unwrap_or_else(|_| bad("rajada"));
    let mut r = Clock::new(Mode::Pgr);
    r.join(1);
    declare(&mut r, 1, strike(flurry));
    idle_tick(&mut r);
    assert_eq!(
        r.apply(ClockEvent::Delay { piece: 1, ticks: 1 }),
        Err(ClockRefusal::NotDelayable(Blow(0)))
    );
    idle_tick(&mut r);
    assert_eq!(r.phase(1), Some(Blow(1)));
    ok(&mut r, ClockEvent::Delay { piece: 1, ticks: 2 });
    assert_eq!(r.guard(1), Some(-2));
    // na espera, o espelho de novo estica a mesma espera
    idle_tick(&mut r);
    ok(&mut r, ClockEvent::Delay { piece: 1, ticks: 1 });
    // na espera não se desiste nem cai pelo limiar
    assert_eq!(
        r.apply(ClockEvent::GiveUp { piece: 1 }),
        Err(ClockRefusal::BetweenBlows)
    );
    assert_eq!(
        r.apply(ClockEvent::Dropped { piece: 1 }),
        Err(ClockRefusal::BetweenBlows)
    );
    let seen = phases(&mut r, 10);
    assert_eq!(
        seen,
        vec![
            Windup,
            Windup,
            Blow(1),
            Blow(2),
            Recovery,
            Recovery,
            Recovery,
            Recovery,
            Recovery,
            Idle
        ]
    );
    // na Recuperação não atrasa
    let mut q = Clock::new(Mode::Pgr);
    q.join(1);
    declare(&mut q, 1, strike(timing(1, 1, 2)));
    idle_tick(&mut q);
    idle_tick(&mut q);
    assert_eq!(
        q.apply(ClockEvent::Delay { piece: 1, ticks: 1 }),
        Err(ClockRefusal::NotDelayable(Recovery))
    );
    assert_eq!(
        q.apply(ClockEvent::Delay { piece: 1, ticks: 0 }),
        Err(ClockRefusal::NoTicks)
    );
    let mut free = Clock::new(Mode::Pgr);
    free.join(1);
    assert_eq!(
        free.apply(ClockEvent::Delay { piece: 1, ticks: 1 }),
        Err(ClockRefusal::NoAction)
    );
    // o teto da régua
    let mut long = Clock::new(Mode::Pgr);
    long.join(1);
    declare(&mut long, 1, strike(timing(2, 1, 1)));
    assert_eq!(
        long.apply(ClockEvent::Delay {
            piece: 1,
            ticks: 997,
        }),
        Err(ClockRefusal::TooLong)
    );
    ok(
        &mut long,
        ClockEvent::Delay {
            piece: 1,
            ticks: 996,
        },
    );
}

/// O limiar: só no P/G/R e só no Preparo; a ação cai, e a peça está livre no Tick de agora.
#[test]
fn the_threshold_drops_the_action() {
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    declare(&mut c, 1, strike(timing(2, 1, 1)));
    idle_tick(&mut c);
    ok(&mut c, ClockEvent::Dropped { piece: 1 });
    assert_eq!((c.phase(1), c.action(1)), (Some(Idle), None));
    // pode declarar ataque no mesmo Tick (caiu, não desistiu)
    declare(&mut c, 1, strike(timing(2, 1, 1)));
    idle_tick(&mut c);
    idle_tick(&mut c);
    assert_eq!(
        c.apply(ClockEvent::Dropped { piece: 1 }),
        Err(ClockRefusal::PastTheWindup(Blow(0)))
    );
    let mut s = Clock::new(Mode::Simplified);
    s.join(1);
    declare(&mut s, 1, strike(timing(2, 1, 1)));
    assert_eq!(
        s.apply(ClockEvent::Dropped { piece: 1 }),
        Err(ClockRefusal::OnlyInPgr)
    );
    let mut j = Clock::new(Mode::Pgr);
    j.join(1);
    declare(&mut j, 1, jump(timing(2, 1, 0)));
    assert_eq!(
        j.apply(ClockEvent::Dropped { piece: 1 }),
        Err(ClockRefusal::JumpCannotStop)
    );
}

/// A desistência: no Preparo, livre no Tick de agora, sem atacar nesse Tick; o Salto não desiste; a Corrida para a
/// qualquer Tick.
#[test]
fn giving_up() {
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    declare(&mut c, 1, strike(timing(3, 1, 1)));
    idle_tick(&mut c);
    ok(&mut c, ClockEvent::GiveUp { piece: 1 });
    assert_eq!(c.phase(1), Some(Idle));
    let before = c.clone();
    assert_eq!(
        c.apply(ClockEvent::Declare {
            piece: 1,
            action: strike(timing(1, 1, 1)),
        }),
        Err(ClockRefusal::AttackAfterGiveUp)
    );
    assert_eq!(c, before);
    // mover, sim (a Corrida); e no Tick seguinte, atacar também
    declare(&mut c, 1, run(timing(2, 1, 0)));
    ok(&mut c, ClockEvent::GiveUp { piece: 1 });
    assert_eq!(c.guard(1), Some(0), "não chegou a correr");
    idle_tick(&mut c);
    declare(&mut c, 1, strike(timing(1, 1, 1)));
    idle_tick(&mut c);
    assert_eq!(
        c.apply(ClockEvent::GiveUp { piece: 1 }),
        Err(ClockRefusal::PastTheWindup(Blow(0)))
    );
    let mut j = Clock::new(Mode::Pgr);
    j.join(1);
    declare(&mut j, 1, jump(timing(2, 1, 0)));
    assert_eq!(
        j.apply(ClockEvent::GiveUp { piece: 1 }),
        Err(ClockRefusal::JumpCannotStop)
    );
    assert_eq!(
        j.apply(ClockEvent::Delay { piece: 1, ticks: 1 }),
        Err(ClockRefusal::JumpCannotStop)
    );
    assert_eq!(j.guard(1), Some(0), "o Salto não muda a Defesa");
    // a Corrida no último Tick ainda para
    let mut r = Clock::new(Mode::Pgr);
    r.join(1);
    declare(&mut r, 1, run(timing(2, 1, 0)));
    idle_tick(&mut r);
    idle_tick(&mut r);
    assert_eq!(r.phase(1), Some(Blow(0)));
    ok(&mut r, ClockEvent::GiveUp { piece: 1 });
    assert_eq!(
        r.guard(1),
        Some(-4),
        "quem correu fica em −4 até a próxima ação"
    );
    assert_eq!(
        Clock::new(Mode::Pgr).apply(ClockEvent::GiveUp { piece: 1 }),
        Err(ClockRefusal::UnknownPiece)
    );
}

/// A Rajada sem alvo (combate.md, "Rajada"): a Rajada Leve de três golpes do Tick 1, sem alvo depois do primeiro,
/// termina no Tick 5, e a próxima ação começa no 6. Sem alvo no primeiro golpe, ele sai no ar e conta.
#[test]
fn no_target_cuts_the_flurry() {
    let flurry = timing(1, 1, 3)
        .flurry(3, 3)
        .unwrap_or_else(|_| bad("rajada"));
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    declare(&mut c, 1, strike(flurry));
    assert_eq!(
        c.apply(ClockEvent::NoTarget { piece: 1 }),
        Err(ClockRefusal::NotInBlow(Windup))
    );
    idle_tick(&mut c);
    idle_tick(&mut c);
    assert_eq!((c.tick(), c.phase(1)), (3, Some(Blow(1))));
    ok(&mut c, ClockEvent::NoTarget { piece: 1 });
    assert_eq!(c.guard(1), Some(-2), "um golpe dado, −2");
    let seen = phases(&mut c, 4);
    assert_eq!(seen, vec![Recovery, Recovery, Recovery, Idle]);
    assert_eq!(c.tick(), 7);
    // sem alvo no primeiro golpe: ele sai no ar e conta, e os outros dois se perdem
    let mut f = Clock::new(Mode::Pgr);
    f.join(1);
    declare(&mut f, 1, strike(flurry));
    idle_tick(&mut f);
    ok(&mut f, ClockEvent::NoTarget { piece: 1 });
    assert_eq!(f.guard(1), Some(-4));
    assert_eq!(
        phases(&mut f, 5),
        vec![Blow(0), Recovery, Recovery, Recovery, Idle]
    );
    // a dupla de leves (1/2/2) sem alvo no segundo golpe: o golpe perdido vira Recuperação, 1/1/3, e o ciclo
    // fica em 5 (Ticks 1 a 5, livre no 6); a conta da Rajada daria 1/1/1
    let dual = Action {
        timing: timing(1, 2, 2),
        kind: ActionKind::Strike {
            charge: false,
            jumping: false,
            off_hand_guard: false,
            dual: true,
            ranged: false,
            reload: false,
        },
    };
    for (action, want) in [
        (dual, vec![Recovery, Recovery, Recovery, Idle]),
        (strike(timing(1, 2, 2)), vec![Recovery, Idle, Idle, Idle]),
    ] {
        let mut d = Clock::new(Mode::Pgr);
        d.join(1);
        declare(&mut d, 1, action);
        idle_tick(&mut d);
        idle_tick(&mut d);
        assert_eq!((d.tick(), d.phase(1)), (3, Some(Blow(1))));
        ok(&mut d, ClockEvent::NoTarget { piece: 1 });
        assert_eq!(d.guard(1), Some(-2), "um golpe dado");
        assert_eq!(phases(&mut d, 4), want, "{action:?}");
    }
    // a Corrida não tem alvo
    let mut r = Clock::new(Mode::Pgr);
    r.join(1);
    declare(&mut r, 1, run(timing(1, 1, 0)));
    idle_tick(&mut r);
    assert_eq!(
        r.apply(ClockEvent::NoTarget { piece: 1 }),
        Err(ClockRefusal::NotInBlow(Blow(0)))
    );
    assert_eq!(
        ClockRefusal::NotInBlow(Blow(0)).to_string(),
        "o sem alvo só vale no ataque"
    );
}

/// A Corrida: Arranque nos 3 primeiros Ticks seguidos correndo, Corrida depois, também numa Corrida declarada logo
/// depois de outra; −4 de Defesa enquanto corre e até a próxima ação.
#[test]
fn the_run_keeps_its_streak() {
    let bodies: BTreeMap<u32, Body> = [(1, body(0))].into();
    let paces: ById<Pace> = [(1, PACE)].into_iter().collect();
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    let mut walked = Vec::new();
    let mut guards = Vec::new();
    for _ in 0..2 {
        declare(&mut c, 1, run(timing(2, 1, 0)));
        for _ in 0..3 {
            guards.push(c.guard(1));
            let orders: BTreeMap<u32, Order> = [(1, go(30_000, 5000))].into();
            let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
            walked.push(out.tick.positions.get(&1).map(|q| q.x()));
        }
    }
    assert_eq!(
        walked,
        vec![
            Some(600),
            Some(600),
            Some(600),
            Some(900),
            Some(900),
            Some(900)
        ]
    );
    assert!(guards.iter().all(|g| *g == Some(-4)));
    assert_eq!((c.phase(1), c.guard(1)), (Some(Idle), Some(-4)));
    // parado um Tick, a conta recomeça
    idle_tick(&mut c);
    declare(&mut c, 1, run(timing(2, 1, 0)));
    let orders: BTreeMap<u32, Order> = [(1, go(30_000, 5000))].into();
    let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
    assert_eq!(out.tick.positions.get(&1), Some(&p(600, 0)));
    // o ataque zera o −4, mesmo que caia pelo limiar
    idle_tick(&mut c);
    idle_tick(&mut c);
    declare(&mut c, 1, strike(timing(1, 1, 1)));
    assert_eq!(c.guard(1), Some(-2));
    ok(&mut c, ClockEvent::Dropped { piece: 1 });
    assert_eq!((c.phase(1), c.guard(1)), (Some(Idle), Some(0)));
    // sem os passos da ficha, a Corrida não anda; o Salto anda a ordem inteira
    let mut n = Clock::new(Mode::Pgr);
    n.join(1);
    declare(&mut n, 1, run(timing(2, 1, 0)));
    let out = step(&mut n, &bodies, &orders, Field::default(), &ById::new());
    assert_eq!(out.refused.get(1), Some(&MoveRefusal::NoPace));
    let mut j = Clock::new(Mode::Pgr);
    j.join(1);
    declare(&mut j, 1, jump(timing(2, 1, 0)));
    let out = step(&mut j, &bodies, &orders, Field::default(), &ById::new());
    assert_eq!(out.tick.positions.get(&1), Some(&p(5000, 0)));
}

/// L12 para a tela: o `stride` diz o passo que a peça corre no Tick, o mesmo que o `step` anda. Arranque nos 3
/// primeiros Ticks seguidos, Corrida na Corrida emendada e depois; a Investida só no Preparo; quem não corre, ou
/// não está no relógio, `None`. A cópia do relógio dá o dos Ticks futuros.
#[test]
fn the_stride_is_the_step() {
    use Stride::{Dash, Run};
    let bodies: BTreeMap<u32, Body> = [(1, body(0))].into();
    let paces: ById<Pace> = [(1, PACE)].into_iter().collect();
    let orders: BTreeMap<u32, Order> = [(1, go(30_000, 5000))].into();
    let cm = |s: Option<Stride>| match s {
        Some(Dash) => Some(PACE.dash_cm),
        Some(Run) => Some(PACE.run_cm),
        None => None,
    };
    let charge = Action {
        timing: timing(4, 1, 1),
        kind: ActionKind::Strike {
            charge: true,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: false,
            reload: false,
        },
    };
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    assert_eq!((c.stride(1), c.stride(9)), (None, None));
    let mut strides = Vec::new();
    let mut x = 0;
    // duas Corridas emendadas, um Tick parado, e uma Investida de Preparo 4
    for action in [
        Some(run(MOVEMENT_TIMING)),
        Some(run(MOVEMENT_TIMING)),
        None,
        Some(charge),
    ] {
        if let Some(a) = action {
            declare(&mut c, 1, a);
        }
        let ticks = if action.is_some_and(|a| a.kind == ActionKind::Run) {
            3
        } else if action.is_some() {
            6
        } else {
            1
        };
        for _ in 0..ticks {
            let s = c.stride(1);
            let here: BTreeMap<u32, Body> = [(
                1,
                Body {
                    pos: p(x, 0),
                    ..bodies[&1]
                },
            )]
            .into();
            let out = step(&mut c, &here, &orders, Field::default(), &paces);
            let to = out.tick.positions.get(&1).map_or(x, |q| q.x());
            if let Some(want) = cm(s) {
                assert_eq!(to - x, want, "{s:?}");
            }
            x = to;
            strides.push(s);
        }
    }
    assert_eq!(
        strides,
        [
            Some(Dash),
            Some(Dash),
            Some(Dash),
            Some(Run),
            Some(Run),
            Some(Run),
            None,
            Some(Dash),
            Some(Dash),
            Some(Dash),
            Some(Run),
            None,
            None
        ]
    );
    // o futuro sai da cópia: a Corrida declarada agora, vista dois Ticks à frente
    let mut f = Clock::new(Mode::Pgr);
    f.join(1);
    declare(&mut f, 1, run(MOVEMENT_TIMING));
    let mut ahead = f.clone();
    for _ in 0..2 {
        step(
            &mut ahead,
            &bodies,
            &BTreeMap::new(),
            Field::default(),
            &paces,
        );
    }
    assert_eq!((f.stride(1), ahead.stride(1)), (Some(Dash), Some(Dash)));
    // o Salto e o ataque comum não correm
    let mut j = Clock::new(Mode::Pgr);
    j.join(1);
    declare(&mut j, 1, jump(MOVEMENT_TIMING));
    assert_eq!(j.stride(1), None);
    let mut a = Clock::new(Mode::Pgr);
    a.join(1);
    declare(&mut a, 1, strike(timing(3, 1, 1)));
    assert_eq!(a.stride(1), None);
    // a régua da Corrida e do Salto: Velocidade 3, sem Recuperação
    assert_eq!(
        (
            MOVEMENT_TIMING.windup(),
            MOVEMENT_TIMING.blows(),
            MOVEMENT_TIMING.recovery(),
            MOVEMENT_TIMING.speed()
        ),
        (2, 1, 0, 3)
    );
    assert_eq!(Timing::new(2, 1, 0), Ok(MOVEMENT_TIMING));
    // com essa régua, o livro continua valendo em cada um dos 3 Ticks: o Salto não se interrompe (nem pela
    // desistência, nem pelo espelho, nem pelo limiar), e a Corrida tem −4 e para em qualquer um deles
    for at in 0..3 {
        let mut j = Clock::new(Mode::Pgr);
        j.join(1);
        declare(&mut j, 1, jump(MOVEMENT_TIMING));
        let mut r = Clock::new(Mode::Pgr);
        r.join(1);
        declare(&mut r, 1, run(MOVEMENT_TIMING));
        for _ in 0..at {
            idle_tick(&mut j);
            idle_tick(&mut r);
        }
        for e in [
            ClockEvent::GiveUp { piece: 1 },
            ClockEvent::Delay { piece: 1, ticks: 1 },
            ClockEvent::Dropped { piece: 1 },
        ] {
            assert_eq!(
                j.apply(e),
                Err(ClockRefusal::JumpCannotStop),
                "Tick {at}: {e:?}"
            );
        }
        assert_eq!(r.guard(1), Some(-4), "Tick {at}");
        ok(&mut r, ClockEvent::GiveUp { piece: 1 });
        assert_eq!(r.phase(1), Some(Idle), "Tick {at}");
    }
}

/// L9: a queda com Recuperação interrompe a ação; a Recuperação da queda vem antes da dívida, não
/// muda a Defesa e não anda sem pagar.
#[test]
fn the_fall_rest_comes_before_the_debt() {
    let bodies: BTreeMap<u32, Body> = [(1, body(0))].into();
    let paces: ById<Pace> = [(1, PACE)].into_iter().collect();
    let orders: BTreeMap<u32, Order> = [(1, go(5000, 1000))].into();
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    declare(&mut c, 1, strike(timing(1, 1, 2)));
    idle_tick(&mut c);
    idle_tick(&mut c);
    ok(
        &mut c,
        ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Other { ticks: 1 },
        },
    );
    let before = c.clone();
    ok(&mut c, ClockEvent::Fall { piece: 1, rest: 0 });
    assert_eq!(c, before, "sem Recuperação, nada muda");
    ok(&mut c, ClockEvent::Fall { piece: 1, rest: 2 });
    assert_eq!((c.action(1), c.guard(1)), (None, Some(0)));
    // quem correu e caiu: na Recuperação da queda, a Defesa não leva o −4
    let mut r = Clock::new(Mode::Pgr);
    r.join(1);
    declare(&mut r, 1, run(timing(1, 1, 0)));
    idle_tick(&mut r);
    idle_tick(&mut r);
    assert_eq!(r.guard(1), Some(-4));
    ok(&mut r, ClockEvent::Fall { piece: 1, rest: 1 });
    assert_eq!(r.guard(1), Some(0));
    let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
    assert_eq!(out.refused.get(1), Some(&MoveRefusal::FallRest));
    assert_eq!(phases(&mut c, 3), vec![FallRest, Debt, Idle]);
    assert_eq!(
        c.apply(ClockEvent::Fall {
            piece: 1,
            rest: 1001,
        }),
        Err(ClockRefusal::TooLong)
    );
}

/// Na versão simplificada, o ataque anda de graça só no primeiro Tick (combate.md, "Movimento": "O primeiro Tick
/// é de graça durante outra ação"; L11); no P/G/R, o Preparo inteiro anda. A Investida corre o Preparo nos dois.
#[test]
fn the_simplified_mode_walks_only_the_first_tick() {
    let bodies: BTreeMap<u32, Body> = [(1, body(0))].into();
    let paces: ById<Pace> = [(1, PACE)].into_iter().collect();
    let orders: BTreeMap<u32, Order> = [(1, go(5000, 1000))].into();
    let walk = |mode: Mode, action: Action| {
        let mut c = Clock::new(mode);
        c.join(1);
        declare(&mut c, 1, action);
        (0..3)
            .map(|_| {
                let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
                (
                    out.tick.positions.get(&1).map(|q| q.x()),
                    out.refused.get(1).copied(),
                )
            })
            .collect::<Vec<_>>()
    };
    let slow = strike(timing(3, 1, 1));
    assert_eq!(
        walk(Mode::Simplified, slow),
        vec![
            (Some(250), None),
            (Some(0), Some(MoveRefusal::NotFirstTick)),
            (Some(0), Some(MoveRefusal::NotFirstTick)),
        ]
    );
    assert_eq!(
        walk(Mode::Pgr, slow),
        vec![(Some(250), None), (Some(250), None), (Some(250), None)]
    );
    let charge = Action {
        timing: timing(3, 1, 1),
        kind: ActionKind::Strike {
            charge: true,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: false,
            reload: false,
        },
    };
    assert_eq!(
        walk(Mode::Simplified, charge),
        vec![(Some(600), None), (Some(600), None), (Some(600), None)]
    );
    // livre, a ordem inteira; e a recusa diz a regra
    let mut c = Clock::new(Mode::Simplified);
    c.join(1);
    let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
    assert_eq!(out.tick.positions.get(&1), Some(&p(1000, 0)));
    assert_eq!(
        MoveRefusal::NotFirstTick.to_string(),
        "na versão simplificada só o primeiro Tick da ação anda de graça"
    );
}

/// L10: a besta recarrega parada. O Preparo com recarga não anda nos dois sistemas, nem no primeiro Tick de graça,
/// e diz por quê; o arco (a distância, sem recarga) anda como qualquer ataque. Para andar, a peça desiste da
/// recarga, e no mesmo Tick já anda livre.
#[test]
fn the_crossbow_reloads_standing_still() {
    let bodies: BTreeMap<u32, Body> = [(1, body(0))].into();
    let paces: ById<Pace> = [(1, PACE)].into_iter().collect();
    let orders: BTreeMap<u32, Order> = [(1, go(5000, 1000))].into();
    let walk = |mode: Mode, action: Action| {
        let mut c = Clock::new(mode);
        c.join(1);
        declare(&mut c, 1, action);
        (0..3)
            .map(|_| {
                let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
                (
                    out.tick.positions.get(&1).map(|q| q.x()),
                    out.refused.get(1).copied(),
                )
            })
            .collect::<Vec<_>>()
    };
    let still = vec![(Some(0), Some(MoveRefusal::Reload)); 3];
    let crossbow = shot(timing(3, 1, 1), true);
    assert_eq!(walk(Mode::Simplified, crossbow), still);
    assert_eq!(walk(Mode::Pgr, crossbow), still);
    let bow = shot(timing(3, 1, 1), false);
    assert_eq!(
        walk(Mode::Pgr, bow),
        vec![(Some(250), None), (Some(250), None), (Some(250), None)]
    );
    assert_eq!(walk(Mode::Simplified, bow)[0], (Some(250), None));
    // desiste no segundo Tick e anda a ordem inteira, livre
    for mode in [Mode::Pgr, Mode::Simplified] {
        let mut c = Clock::new(mode);
        c.join(1);
        declare(&mut c, 1, crossbow);
        let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
        assert_eq!(out.refused.get(1), Some(&MoveRefusal::Reload));
        ok(&mut c, ClockEvent::GiveUp { piece: 1 });
        let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
        assert_eq!(out.refused.get(1), None);
        assert_eq!(out.tick.positions.get(&1), Some(&p(1000, 0)));
    }
    // no Golpe e na Recuperação, a recusa é a de sempre
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    declare(&mut c, 1, shot(timing(1, 1, 1), true));
    let refused: Vec<_> = (0..3)
        .map(|_| {
            step(&mut c, &bodies, &orders, Field::default(), &paces)
                .refused
                .get(1)
                .copied()
        })
        .collect();
    assert_eq!(
        refused,
        [
            Some(MoveRefusal::Reload),
            Some(MoveRefusal::Blow),
            Some(MoveRefusal::Recovery)
        ]
    );
    assert_eq!(
        MoveRefusal::Reload.to_string(),
        "a besta recarrega parada: para andar, desista da recarga"
    );
}

/// A Investida é só corpo a corpo: arco, besta e arremesso não investem, e a recusa vem na declaração, sem mudar
/// nada. A Investida corpo a corpo segue valendo.
#[test]
fn the_charge_is_melee_only() {
    let charge = |ranged: bool, reload: bool| Action {
        timing: timing(3, 1, 1),
        kind: ActionKind::Strike {
            charge: true,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged,
            reload,
        },
    };
    for mode in [Mode::Pgr, Mode::Simplified] {
        for (ranged, reload) in [(true, false), (true, true), (false, true)] {
            let mut c = Clock::new(mode);
            c.join(1);
            let before = c.clone();
            assert_eq!(
                c.apply(ClockEvent::Declare {
                    piece: 1,
                    action: charge(ranged, reload)
                }),
                Err(ClockRefusal::ChargeNeedsMelee),
                "{mode:?} {ranged} {reload}"
            );
            assert_eq!(c, before);
        }
        let mut c = Clock::new(mode);
        c.join(1);
        declare(&mut c, 1, charge(false, false));
        assert_eq!(c.phase(1), Some(Windup));
    }
    // o tiro sem Investida se declara
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    declare(&mut c, 1, shot(timing(3, 1, 1), true));
    assert_eq!(
        ClockRefusal::ChargeNeedsMelee.to_string(),
        "a Investida é só corpo a corpo"
    );
}

proptest! {
    // eventos e Ticks quaisquer: nada entra em pânico, a Defesa fica entre −10 e 0, a recusa não muda nada, a
    // dívida não passa do teto e, sem eventos novos, a peça fica livre
    #[test]
    fn the_events_keep_the_clock_sane(
        events in prop::collection::vec((0..9_u8, 0..400_i32, 0..4_u32, 0..4_u32), 1..40),
        simplified in any::<bool>(),
    ) {
        let mut c = Clock::new(if simplified { Mode::Simplified } else { Mode::Pgr });
        c.join(1);
        for (kind, cm, ticks, line) in events {
            let t = [timing(1, 1, 3), timing(2, 1, 3), timing(1, 3, 5), timing(9, 1, 2)][line as usize];
            let e = match kind {
                0 => ClockEvent::Declare { piece: 1, action: strike(t) },
                1 => ClockEvent::Declare { piece: 1, action: if ticks % 2 == 0 { run(t) } else { jump(t) } },
                2 => ClockEvent::OffBeat { piece: 1, what: OffBeat::Move { cm } },
                3 => ClockEvent::OffBeat { piece: 1, what: OffBeat::AreaDodge { cm } },
                4 => ClockEvent::OffBeat { piece: 1, what: OffBeat::Other { ticks } },
                5 => ClockEvent::Delay { piece: 1, ticks },
                6 => ClockEvent::Dropped { piece: 1 },
                7 => ClockEvent::GiveUp { piece: 1 },
                _ => ClockEvent::NoTarget { piece: 1 },
            };
            let before = c.clone();
            if c.apply(e).is_err() {
                prop_assert_eq!(&c, &before);
            }
            let g = c.guard(1).unwrap_or(1);
            prop_assert!((-10..=0).contains(&g), "{}", g);
            prop_assert!(c.debt(1).unwrap_or(u32::MAX) <= 1_000);
            idle_tick(&mut c);
        }
        for _ in 0..2_100 {
            if c.phase(1) == Some(Idle) {
                break;
            }
            idle_tick(&mut c);
        }
        prop_assert_eq!(c.phase(1), Some(Idle));
        prop_assert_eq!(c.debt(1), Some(0));
    }
}

fn other(t: Timing) -> Action {
    Action {
        timing: t,
        kind: ActionKind::Other,
    }
}

/// A outra ação só tem um Tick de Ação, e é a do ataque de 2/1/1: −2, −2, −4 e −2, andando só no Preparo.
#[test]
fn the_other_action_has_one_action_tick() {
    for mode in [Mode::Pgr, Mode::Simplified] {
        let mut c = Clock::new(mode);
        c.join(1);
        let two = ClockEvent::Declare {
            piece: 1,
            action: other(timing(2, 2, 1)),
        };
        assert_eq!(c.apply(two), Err(ClockRefusal::OneActionTick));
        declare(&mut c, 1, other(timing(2, 1, 1)));
        let mut seen = Vec::new();
        let mut bodies = BTreeMap::from([(1, body(0))]);
        for x in [100, 200, 300, 400] {
            let orders = BTreeMap::from([(1, go(x, 100))]);
            let guard = c.guard(1);
            let paces: ById<Pace> = [(1, PACE)].into_iter().collect();
            let out = step(&mut c, &bodies, &orders, Field::default(), &paces);
            let to = out.tick.positions[&1];
            seen.push((guard, to.x()));
            if let Some(b) = bodies.get_mut(&1) {
                b.pos = to;
            }
        }
        let walks = if mode == Mode::Pgr { 200 } else { 100 };
        let want = [(-2, 100), (-2, walks), (-4, walks), (-2, walks)];
        assert_eq!(seen, want.map(|(g, x)| (Some(g), x)), "{mode:?}");
        assert_eq!(c.phase(1), Some(Idle));
        // na simplificada, a Defesa de quem agiu fica até a próxima ação, como no ataque
        let left = if mode == Mode::Pgr { 0 } else { -2 };
        assert_eq!(c.guard(1), Some(left), "{mode:?}");
    }
}

proptest! {
    /// Regra do autor (26/12/2026): a outra ação tem o passo e a Defesa do ataque comum. As duas, com a mesma régua e os
    /// mesmos eventos da mesa, dão a mesma resposta, a mesma fase e a mesma Defesa em todo Tick.
    #[test]
    fn the_other_action_is_timed_like_a_strike(
        simple in any::<bool>(),
        (w, r) in (1..6_u32, 0..5_u32),
        events in prop::collection::vec((0..6_u8, 1..4_u32), 1..14),
    ) {
        let mode = if simple { Mode::Simplified } else { Mode::Pgr };
        let mut both = [strike(timing(w, 1, r)), other(timing(w, 1, r))].map(|a| {
            let mut c = Clock::new(mode);
            c.join(1);
            declare(&mut c, 1, a);
            c
        });
        for (kind, n) in events {
            let event = match kind {
                0 => Some(ClockEvent::Delay { piece: 1, ticks: n }),
                1 => Some(ClockEvent::Dropped { piece: 1 }),
                2 => Some(ClockEvent::GiveUp { piece: 1 }),
                3 => Some(ClockEvent::OffBeat { piece: 1, what: OffBeat::Move { cm: 100 } }),
                4 => Some(ClockEvent::Fall { piece: 1, rest: n }),
                _ => None,
            };
            let [a, b] = both.each_mut().map(|c| {
                let answer = event.map(|e| c.apply(e));
                let now = (c.phase(1), c.guard(1), c.debt(1), c.stride(1));
                let bodies = BTreeMap::from([(1, body(0))]);
                let orders = BTreeMap::from([(1, go(500, 400))]);
                let paces: ById<Pace> = [(1, PACE)].into_iter().collect();
                let out = step(c, &bodies, &orders, Field::default(), &paces);
                (answer, now, out.tick.positions[&1], c.guard(1))
            });
            prop_assert_eq!(a, b);
        }
    }
}
