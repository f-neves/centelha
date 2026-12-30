//! A bancada S2 versionada: os cenários fixos por semente, com o relógio da mesa (fita, b1 e b2), e os hashes
//! conferidos como constantes. Mudou o motor e o hash mudou: o PR diz por quê e troca a constante.
//!
//! Cada cenário tem `tokens` peças em dois lados num campo de 40 m (raios de 25, 50 e 100 cm; 10% caídas), 4
//! muros de 20 cm e 3 manchas de lama de 3 m. 80% das peças recebem ordem (ir a um ponto, ir de encontro ou
//! seguir, com passo de 1 a 12 m). Todas entram no relógio (P/G/R; na versão simplificada nas sementes múltiplas
//! de 4) com os passos da ficha sorteados (nas sementes múltiplas de 3, pela entrada da iniciativa sorteada, com o
//! contrapé de cada Tick no hash), e metade declara uma ação: um ataque da tabela do livro (1/1/3, 2/1/3,
//! 3/1/3 ou 9/1/2), com Rajada de 2, Mirar de 1 a 3 ou a dupla (`cicloExtra` 0 ou 1) sorteados e Investida, Golpe
//! saltando, guarda da outra mão e tiro (metade com recarga) em alguns, ou, numa em oito, uma Corrida ou um Salto
//! de 3 Ticks; a resposta da declaração entra no hash (a Investida a distância é recusada). Quatro Ticks seguidos
//! pelo `step`, com as
//! mesmas ordens; antes de cada Tick, cada peça recebe um evento sorteado da mesa em três de cada dez (a ação fora
//! de hora dos três tipos, o espelho, o limiar, a desistência, a falta de alvo ou a queda), e a resposta do
//! relógio entra no hash. Antes de cada Tick, a ordem de declaração (N4) das peças livres, com as chaves sorteadas
//! num gerador à parte (uma peça em dez sem chave), também entra. O hash leva a Defesa de cada peça em cada Tick, as respostas aos eventos, as recusas
//! de passo, o relógio no fim e, por peça, a posição final, a fração dentro de uma explosão de 3 m no meio e o
//! custo do caminho do começo ao fim.
//! Os hashes dos cenários se encadeiam (`acc.rotate_left(5) ^ cenário`), da semente 1 em diante.
//!
//! A medida de tempo e a conferência no wasm ficam na bancada de fora do repositório.

use std::collections::BTreeMap;

use centelha_grid::area::{Area, fraction_inside};
use centelha_grid::clock::{
    Action, ActionKind, ById, Clock, ClockEvent, ClockRefusal, DeclareKey, Mode, MoveRefusal,
    OffBeat, Pace, entry, step,
};
use centelha_grid::ground::Support;
use centelha_grid::hash::Canonical;
use centelha_grid::path::{Wall, check_path};
use centelha_grid::tick::{Body, Field, Order};
use centelha_grid::timing::Timing;
use centelha_grid::{Point, Shape};

/// 100 sementes com 40 peças.
const S2_100X40: u64 = 0x98a8_2c9b_c553_78e4;
/// 20 sementes com 200 peças.
const S2_20X200: u64 = 0x4120_0a07_072b_ae16;

/// O gerador da bancada (congruencial de 64 bits; os 31 bits de cima).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32
    }

    fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.next() % (hi - lo) as u32) as i32
    }
}

#[allow(clippy::panic)]
fn pt(x: i32, y: i32) -> Point {
    // os cenários ficam em ±2.600 cm, dentro do mapa
    Point::new(x, y).unwrap_or_else(|_| panic!("ponto fora do mapa: {x}, {y}"))
}

fn refusal_byte(why: MoveRefusal) -> u8 {
    match why {
        MoveRefusal::Blow => 0,
        MoveRefusal::Recovery => 1,
        MoveRefusal::NoPace => 2,
        MoveRefusal::Debt => 3,
        MoveRefusal::FallRest => 4,
        MoveRefusal::NotFirstTick => 5,
        MoveRefusal::Reload => 6,
        MoveRefusal::NotEntered => 7,
        MoveRefusal::Door => 8,
        MoveRefusal::Rising => 9,
        MoveRefusal::Toppling => 10,
    }
}

/// A resposta do relógio a um evento, num byte: 0 aceito, e cada recusa com o seu número.
fn answer_byte(answer: Result<(), ClockRefusal>) -> u8 {
    match answer {
        Ok(()) => 0,
        Err(why) => match why {
            ClockRefusal::UnknownPiece => 1,
            ClockRefusal::Busy(_) => 2,
            ClockRefusal::AttackAfterGiveUp => 3,
            ClockRefusal::WindupDoesNotReact => 4,
            ClockRefusal::BeforeFirstAction => 5,
            ClockRefusal::OneOffBeatPerAction => 6,
            ClockRefusal::NoOffBeatNow(_) => 7,
            ClockRefusal::NoAction => 8,
            ClockRefusal::NotDelayable(_) => 9,
            ClockRefusal::PastTheWindup(_) => 10,
            ClockRefusal::BetweenBlows => 11,
            ClockRefusal::JumpCannotStop => 12,
            ClockRefusal::OnlyInPgr => 13,
            ClockRefusal::NotInBlow(_) => 14,
            ClockRefusal::NoTicks => 15,
            ClockRefusal::TooLong => 16,
            ClockRefusal::ChargeNeedsMelee => 17,
            ClockRefusal::NotEntered => 18,
            ClockRefusal::DoorByOrder => 19,
            ClockRefusal::OneActionTick => 20,
        },
    }
}

/// O evento sorteado da mesa para a peça, em três de cada dez.
fn event(r: &mut Lcg, piece: u32) -> Option<ClockEvent> {
    let roll = r.next() % 30;
    let cm = r.range(50, 400);
    let ticks = 1 + r.next() % 3;
    Some(match roll {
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
        3 => ClockEvent::Delay { piece, ticks },
        4 => ClockEvent::Dropped { piece },
        5 => ClockEvent::GiveUp { piece },
        6 | 7 => ClockEvent::NoTarget { piece },
        8 => ClockEvent::Fall {
            piece,
            rest: ticks - 1,
        },
        _ => return None,
    })
}

fn scenario(seed: u64, tokens: u32) -> u64 {
    let mut r = Lcg(seed);
    let mut bodies = BTreeMap::new();
    for id in 0..tokens {
        let b = Body {
            pos: pt(r.range(-2000, 2000), r.range(-2000, 2000)),
            radius: [25, 25, 50, 100][(r.next() % 4) as usize],
            side: id % 2,
            standing: !r.next().is_multiple_of(10),
            overhead_lift: r.next() % 400,
            reach: [100, 150, 300][(r.next() % 3) as usize],
            height: 170,
            support: Support::Biped,
            swarm: None,
        };
        bodies.insert(id, b);
    }
    let mut orders = BTreeMap::new();
    for id in 0..tokens {
        if r.next().is_multiple_of(5) {
            continue;
        }
        let speed = r.range(100, 1200);
        let other = r.next() % tokens;
        let o = match r.next() % 3 {
            0 => Order::GoTo {
                dest: pt(r.range(-2000, 2000), r.range(-2000, 2000)),
                speed,
                jump: false,
            },
            1 => Order::Approach {
                target: other,
                speed,
                jump: false,
            },
            _ => Order::Follow {
                target: other,
                speed,
            },
        };
        orders.insert(id, o);
    }
    let walls: Vec<Wall> = (0..4)
        .filter_map(|_| {
            let (x, y) = (r.range(-1800, 1800), r.range(-1800, 1800));
            Wall::new(
                pt(x, y),
                pt(x + r.range(-600, 600), y + r.range(-600, 600)),
                20,
            )
            .ok()
        })
        .collect();
    let mud: Vec<Vec<Point>> = (0..3)
        .map(|_| {
            let (x, y) = (r.range(-1800, 1500), r.range(-1800, 1500));
            vec![
                pt(x, y),
                pt(x + 300, y),
                pt(x + 300, y + 300),
                pt(x, y + 300),
            ]
        })
        .collect();
    let mode = if seed.is_multiple_of(4) {
        Mode::Simplified
    } else {
        Mode::Pgr
    };
    let mut clock = Clock::new(mode);
    let mut steps = Canonical::new();
    let mut paces = ById::new();
    // nas sementes múltiplas de 3, a entrada pela iniciativa (2 a 18 e, numa em dez, com bônus até 30): quem
    // entra depois fica fora da luta até o Tick dela
    let entries = if seed.is_multiple_of(3) {
        let rolls: Vec<(u32, i32)> = (0..tokens)
            .map(|id| {
                let bonus = if r.next().is_multiple_of(10) {
                    r.range(1, 13)
                } else {
                    0
                };
                (id, r.range(2, 19) + bonus)
            })
            .collect();
        entry(1, &rolls)
    } else {
        ById::new()
    };
    for id in 0..tokens {
        match entries.get(id) {
            Some(e) => clock.join_at(id, *e),
            None => clock.join(id),
        }
        let movement_cm = r.range(150, 600);
        paces.insert(
            id,
            Pace {
                movement_cm,
                dash_cm: movement_cm + r.range(100, 400),
                run_cm: movement_cm * 2 + r.range(0, 300),
            },
        );
        if r.next().is_multiple_of(2) {
            continue;
        }
        let lines = [(1, 1, 3), (2, 1, 3), (3, 1, 3), (9, 1, 2)];
        let (w, b, rc) = lines[(r.next() % 4) as usize];
        let Ok(mut t) = Timing::new(w, b, rc) else {
            continue;
        };
        let mut dual = false;
        match r.next() % 4 {
            0 => t = t.flurry(1 + r.next() % 2, 2).unwrap_or(t),
            1 => t = t.aim(1 + r.next() % 3).unwrap_or(t),
            2 => {
                if let Ok(d) = t.dual(r.next() % 2) {
                    t = d;
                    dual = true;
                }
            }
            _ => {}
        }
        let kind = match r.next() % 16 {
            0 => ActionKind::Run,
            1 => ActionKind::Jump,
            _ => {
                // o tiro em um de cada quatro, e metade com recarga; a Investida a distância é recusada
                let ranged = r.next().is_multiple_of(4);
                ActionKind::Strike {
                    charge: r.next().is_multiple_of(4),
                    jumping: r.next().is_multiple_of(8),
                    off_hand_guard: r.next().is_multiple_of(8),
                    dual,
                    ranged,
                    reload: ranged && r.next().is_multiple_of(2),
                }
            }
        };
        let timing = match kind {
            ActionKind::Strike { .. } => t,
            _ => Timing::new(2, 1, 0).unwrap_or(t),
        };
        let action = Action { timing, kind };
        steps.u32(id).u8(answer_byte(
            clock.apply(ClockEvent::Declare { piece: id, action }),
        ));
    }
    let field = Field {
        walls: &walls,
        difficult: &mud,
        ground: None,
    };
    // as chaves da ordem de declaração (N4), de um gerador à parte, com empates de propósito e uma peça em dez
    // sem chave
    let mut k = Lcg(seed ^ 0x6f72_6465_6d00);
    let mut keys = ById::new();
    for id in 0..tokens {
        if k.next().is_multiple_of(10) {
            continue;
        }
        let roll = if k.next().is_multiple_of(4) {
            u8::try_from(k.range(1, 7)).unwrap_or(0)
        } else {
            0
        };
        keys.insert(
            id,
            DeclareKey {
                initiative: k.range(2, 19),
                wits: k.range(0, 6),
                alertness: k.range(0, 6),
                dexterity: k.range(0, 6),
                roll,
            },
        );
    }
    let mut now = bodies.clone();
    for _ in 0..4 {
        for id in 0..tokens {
            if let Some(e) = event(&mut r, id) {
                steps.u32(id).u8(answer_byte(clock.apply(e)));
            }
        }
        let order = clock.declaration_order(&keys);
        steps.u32(u32::try_from(order.len()).unwrap_or(u32::MAX));
        for id in order {
            steps.u32(id);
        }
        for id in 0..tokens {
            steps
                .u32(id)
                .i32(clock.guard(id).unwrap_or(i32::MIN))
                .u32(clock.off_balance(id, clock.tick()).unwrap_or(u32::MAX));
        }
        let s = step(&mut clock, &now, &orders, field, &paces);
        for (id, why) in &s.refused {
            steps.u32(*id).u8(refusal_byte(*why));
        }
        for (id, p) in &s.tick.positions {
            if let Some(b) = now.get_mut(id) {
                b.pos = *p;
            }
        }
    }
    clock.write(&mut steps);
    let out: BTreeMap<u32, Point> = now.iter().map(|(id, b)| (*id, b.pos)).collect();
    let mut c = Canonical::new();
    c.u64(steps.hash());
    for (id, p) in &out {
        c.u32(*id);
        c.i32(p.x());
        c.i32(p.y());
    }
    if let Ok(area) = Area::burst(pt(0, 0), 300) {
        for (id, p) in &out {
            if let Some(b) = bodies.get(id)
                && let Ok(s) = Shape::circle(*p, b.radius)
            {
                c.u32(fraction_inside(s, area));
                let cost =
                    check_path(b.radius, &[b.pos, *p], &walls, &[], &mud).unwrap_or(u64::MAX);
                c.u64(cost);
            }
        }
    }
    c.hash()
}

fn chain(runs: u32, tokens: u32) -> u64 {
    let mut acc = 0_u64;
    for s in 1..=u64::from(runs) {
        acc = acc.rotate_left(5) ^ scenario(s, tokens);
    }
    acc
}

#[test]
fn s2_with_40_pieces() {
    assert_eq!(chain(100, 40), S2_100X40, "{:016x}", chain(100, 40));
}

#[test]
fn s2_with_200_pieces() {
    assert_eq!(chain(20, 200), S2_20X200, "{:016x}", chain(20, 200));
}
