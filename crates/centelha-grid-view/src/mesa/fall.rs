//! O salto para baixo no registro do Mestre: de que altura a peça caiu, o teste do Aterrissar e o dano, pela escada do livro
//! (`centelha_engine::fall`). O motor da mesa guarda só a altura: quem rola e aplica é o Mestre.
//!
//! A mesa não guarda o Tamanho nem a Centelha de ninguém. A conta é a de um corpo Médio, antes da Centelha, e a linha o diz.

use centelha_data::bestiary::Size;
use centelha_grid::board::{EventKind, Fall, Intent};
use centelha_grid::clock::ClockEvent;
use centelha_grid::ground::JumpDown;

use super::Table;
use crate::board::{JumpFall, damage_text, jump_fall};
use crate::combat::{capital, comma};

/// O corpo Médio, quando a peça já saiu do mapa.
const BODY_CM: i32 = 170;

fn drops(k: &EventKind) -> &[(u32, JumpDown)] {
    match k {
        EventKind::TickClosed { drops, .. } | EventKind::Completed { drops, .. } => drops,
        _ => &[],
    }
}

/// O teste e o dano, em frase.
fn landing(f: &JumpFall) -> String {
    let harm = damage_text(f.damage);
    let harm = harm.trim_end_matches(" de dano");
    let Some(d) = f.difficulty else {
        return "Sem teste e sem dano.".to_owned();
    };
    let mut t = format!("Aterrissar, Dificuldade {d}: abaixo dela, a peça fica Caída.");
    match f.clean {
        _ if harm == "sem dano" => t.push_str(" Sem dano."),
        Some(total) => {
            t.push_str(&format!(" Dano: {harm}"));
            if f.damage.dice > 1 {
                t.push_str(", menos 1d6 a cada 6 acima da Dificuldade");
            }
            t.push_str(&format!(", e nenhum com {total} ou mais"));
        }
        None => t.push_str(&format!(" Dano: {harm}")),
    }
    if harm != "sem dano" {
        t.push_str(" (corpo Médio, antes da Centelha).");
    }
    if f.recovery > 0 {
        t.push_str(&format!(" Recuperação da queda: {}.", f.recovery));
    }
    t
}

/// O dano de quem não pode agir, em frase.
fn plummet(f: &JumpFall) -> String {
    let harm = damage_text(f.plummet.damage);
    match harm.trim_end_matches(" de dano") {
        "sem dano" => "Despenca, sem teste e sem dano.".to_owned(),
        harm => format!("Despenca, sem teste. Dano: {harm} (corpo Médio, antes da Centelha)."),
    }
}

impl Table {
    fn fall_of(&self, piece: u32, height: i32) -> JumpFall {
        let tall = self.piece(piece).map_or(BODY_CM, |p| p.height);
        jump_fall(height, Size::Medium, tall)
    }

    /// As linhas do registro com quem caiu neste evento, o fechamento de um Tick ou o completar.
    pub fn fall_lines(&self, k: &EventKind) -> Vec<String> {
        let through = match k {
            EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. } => {
                &more.windows[..]
            }
            _ => &[],
        };
        let line = |&(id, d): &(u32, JumpDown)| {
            let how = if through.iter().any(|w| w.0 == id) {
                "caiu do outro lado da janela"
            } else {
                "saltou para baixo"
            };
            let high = comma(i64::from(d.height), 100, 2);
            let told = landing(&self.fall_of(id, d.height));
            format!("{} {how}, de {high} m. {told}", capital(&self.who(id)))
        };
        drops(k).iter().map(line).collect()
    }

    /// A queda da parede ou do teto, em frase. Quem não pode agir despenca, sem teste.
    pub(super) fn fell(&self, f: &Fall) -> String {
        let high = comma(i64::from(f.height), 100, 2);
        let beside = f.to.map_or("", |_| ", para o lugar livre mais perto");
        let fall = self.fall_of(f.piece, f.height);
        let faint = self.board.vitals().get(f.piece);
        let told = if faint.is_some_and(centelha_grid::board::Vitals::is_faint) {
            plummet(&fall)
        } else {
            landing(&fall)
        };
        let who = capital(&self.who(f.piece));
        let down = if f.down {
            " Sem lugar livre, a peça ficou Caída."
        } else {
            ""
        };
        format!("{who} caiu de {high} m, da parede ou do teto{beside}.{down} {told}")
    }

    /// A Recuperação que a queda da peça `id` pede e ainda não se deu, se ela caiu no último Tick: os Ticks e a intenção.
    pub(super) fn fall_rest(&self, id: u32) -> Option<(u32, Intent)> {
        let now = self.valid_before(u64::MAX);
        for e in now.iter().rev() {
            match &e.kind {
                EventKind::Clock(ClockEvent::Fall { piece, .. }) if *piece == id => return None,
                EventKind::Fell { falls } => {
                    if let Some(f) = falls.iter().find(|f| f.piece == id) {
                        let rest = self.fall_of(id, f.height).recovery;
                        return (rest > 0).then_some((rest, Intent::Fall { piece: id, rest }));
                    }
                }
                EventKind::TickClosed { .. } | EventKind::Completed { .. } => {
                    let fell = drops(&e.kind).iter().find(|d| d.0 == id);
                    if let Some((_, d)) = fell {
                        let rest = self.fall_of(id, d.height).recovery;
                        return (rest > 0).then_some((rest, Intent::Fall { piece: id, rest }));
                    }
                    if matches!(e.kind, EventKind::TickClosed { .. }) {
                        return None;
                    }
                }
                _ => {}
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use centelha_grid::Point;
    use centelha_grid::board::{Climbing, Event, Hold, HpGesture, Owner};
    use centelha_grid::clock::Mode;
    use centelha_grid::wounds::{Harm, Wounds};

    use super::super::{NewPiece, close_tick_intent, place_intent, scene_of, undo_intent};
    use super::*;
    use crate::board::Board as Tiles;
    use crate::combat::{NO_JUMP, jump_intent, jump_text};

    const COURT: &str = include_str!("../../../centelha-web/art/grid/mapas/patio-do-castelo.json");

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap()
    }

    fn go(t: &mut Table, i: &Intent) -> Vec<Event> {
        let events = t.preview(i).unwrap();
        t.take_fresh(events).unwrap()
    }

    /// A passarela do Pátio, a 4 m do chão: a ordem da tela acaba no pouso, a mesa diz a altura, e a linha, o teste e o dano.
    #[test]
    fn the_jump_from_the_walkway_lands_and_tells_the_fall() {
        let mut t = Table::open(COURT, Mode::Pgr, "[]").unwrap();
        let new = NewPiece {
            at: p(1000, 2100),
            side: 0,
            owner: Owner::Master,
            hidden: false,
        };
        go(&mut t, &place_intent(1, &new).unwrap());
        t.people_mut().named(1, "Ana");
        let (scene, _) = scene_of(&t, &[], &mut crate::names::Tags::default());
        let tiles = Tiles::new(&scene);
        let way = |to, jump| tiles.route_with(&scene, 0, to, jump);
        let down = way(p(1000, 1700), true);
        assert!(jump_intent(t.board(), 1, down.as_ref()).is_err());
        go(
            &mut t,
            &Intent::Initiative {
                rolls: vec![(1, 30, 6)],
            },
        );
        for _ in 0..3 {
            go(&mut t, &close_tick_intent());
        }
        assert_eq!(
            jump_text(down.as_ref()),
            "Saltar para baixo, de 4,00 m · 1 Tick no ar · D10 de pé · 1d6 · sem dano com 16"
        );
        // sem beira no caminho, não há salto
        for to in [p(800, 2100), p(1200, 2100)] {
            let flat = way(to, true);
            assert_eq!(jump_intent(t.board(), 1, flat.as_ref()), Err(NO_JUMP));
        }
        let order = jump_intent(t.board(), 1, down.as_ref()).unwrap();
        go(&mut t, &order);
        let closed = go(&mut t, &close_tick_intent());
        let told = "Ana saltou para baixo, de 4,00 m. Aterrissar, Dificuldade 10: abaixo dela, a peça fica Caída. Dano: 1d6, e nenhum com 16 ou mais (corpo Médio, antes da Centelha).";
        assert_eq!(t.fall_lines(&closed[0].kind), [told]);
        assert_eq!(Some(&t.piece(1).unwrap().pos), down.unwrap().points.last());
        assert!(t.board().orders().get(1).is_none());
        // a página que recarrega diz o mesmo
        let rows = t.past_rows(0, t.seq());
        assert!(rows.iter().any(|r| r.text == told));
        // o salto desfeito devolve a peça
        let seq = t.last_valid().unwrap();
        go(&mut t, &undo_intent(seq));
        assert_eq!(t.piece(1).unwrap().pos, p(1000, 2100));
    }

    /// A queda de 7 m pede 1 Tick de Recuperação: o menu o oferece até ser dado, e só no Tick da queda.
    #[test]
    fn the_rest_of_a_high_fall_is_given_once() {
        // a passarela do pátio, erguida a 7 m
        let map = COURT.replace("\"altura\":400", "\"altura\":700");
        let mut t = Table::open(&map, Mode::Pgr, "[]").unwrap();
        let new = NewPiece {
            at: p(1000, 2100),
            side: 0,
            owner: Owner::Master,
            hidden: false,
        };
        go(&mut t, &place_intent(1, &new).unwrap());
        go(
            &mut t,
            &Intent::Initiative {
                rolls: vec![(1, 30, 6)],
            },
        );
        for _ in 0..3 {
            go(&mut t, &close_tick_intent());
        }
        assert_eq!(t.fall_rest(1), None);
        let (scene, _) = scene_of(&t, &[], &mut crate::names::Tags::default());
        let way = Tiles::new(&scene).route_with(&scene, 0, p(1000, 1700), true);
        let order = jump_intent(t.board(), 1, way.as_ref()).unwrap();
        go(&mut t, &order);
        go(&mut t, &close_tick_intent());
        let (rest, gives) = t.fall_rest(1).unwrap();
        assert_eq!(rest, 1);
        let mut late = t.clone();
        go(&mut late, &close_tick_intent());
        assert_eq!(late.fall_rest(1), None);
        go(&mut t, &gives);
        assert_eq!(t.fall_rest(1), None);
    }

    /// Derrubada do teto de 3,5 m, ou desacordada lá: a linha diz a altura, e o Desfazer leva a queda com o que a causou.
    #[test]
    fn who_falls_from_the_ceiling_is_told() {
        const ROOM: &str = r#"{"version": 7, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
            "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]], "teto": 350}], "beiras": [], "muros": []}"#;
        let mut t = Table::open(ROOM, Mode::Pgr, "[]").unwrap();
        let mut give = |kind: EventKind| {
            let (v, seq) = (kind.version(), t.seq() + 1);
            t.take_fresh(vec![Event { v, seq, kind }]).unwrap();
        };
        let new = NewPiece {
            at: p(500, 500),
            side: 0,
            owner: Owner::Master,
            hidden: false,
        };
        let Some(Intent::Place { piece, mut body }) = place_intent(1, &new) else {
            panic!("peça");
        };
        body.height = 50;
        let pace = body.pace;
        let climbing = Some(Climbing {
            pace,
            ceiling: true,
        });
        let hp = Wounds::new(5, 0, 0, 0).ok();
        give(EventKind::Placed {
            piece,
            body,
            hp,
            climbing,
        });
        give(EventKind::Repositioned {
            piece,
            to: body.pos,
            hold: Some(Hold::Ceiling { z: 350 }),
        });
        t.people_mut().named(1, "Aranha");
        let faint = Intent::Hp {
            piece,
            gesture: HpGesture::Hurt(Harm::Lethal, 9),
        };
        for (act, told) in [
            (
                Intent::Down { piece },
                "Aranha caiu de 3,00 m, da parede ou do teto. Aterrissar, Dificuldade 5: abaixo dela, a peça fica Caída. Dano: 2, e nenhum com 11 ou mais (corpo Médio, antes da Centelha).",
            ),
            (
                faint,
                "Aranha caiu de 3,00 m, da parede ou do teto. Despenca, sem teste. Dano: 2 (corpo Médio, antes da Centelha).",
            ),
        ] {
            let events = go(&mut t, &act);
            assert_eq!(events.len(), 2);
            let rows = t.rows(&events);
            let text = rows.last().map(|r| r.text.as_str());
            assert_eq!(
                text.and_then(|t| t.strip_prefix("Por causa disso: ")),
                Some(told)
            );
            let back = t.undo_next().unwrap();
            assert_eq!(go(&mut t, &back).len(), 2);
            assert!(t.board().climbers().get(1).unwrap().hold.is_some());
            let again = t.redo_next().unwrap();
            assert_eq!(go(&mut t, &again).len(), 2);
            let back = t.undo_next().unwrap();
            go(&mut t, &back);
        }
    }

    /// A escada inteira em frase, e a Recuperação da queda grande no menu, até ela ser dada.
    #[test]
    fn the_landing_says_what_the_book_says() {
        let of = |cm| landing(&jump_fall(cm, Size::Medium, BODY_CM));
        assert_eq!(
            of(220),
            "Aterrissar, Dificuldade 5: abaixo dela, a peça fica Caída. Sem dano."
        );
        assert!(
            of(300).contains("Dano: 2, e nenhum com 11 ou mais"),
            "{}",
            of(300)
        );
        assert!(
            of(700).contains(
                "Dano: 3d6, menos 1d6 a cada 6 acima da Dificuldade, e nenhum com 28 ou mais"
            ),
            "{}",
            of(700)
        );
        assert!(of(700).contains("Recuperação da queda: 1."), "{}", of(700));
    }
}
