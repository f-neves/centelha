//! Agir (tarefa 145, fatia 4): os gestos do jogador em intenções, com os números da vista, e a prévia do motor para cada
//! um. A prévia só sabe o que o grupo vê: o servidor pode parar a peça antes, e a tela diz só que ela parou, nunca por quê.

use centelha_grid::board::floor::SeenFloor;
use centelha_grid::board::preview::preview;
use centelha_grid::board::{EventKind, Intent, Refusal, Role};
use centelha_grid::door::DoorAction;
use centelha_grid::map::DoorState;
use centelha_grid::tick::Order;
use centelha_grid::{Dir, Point};

use super::Seat;
use crate::combat::{self, capital, meters};
use crate::menu::{name_opening, opening_noun};
#[cfg(test)]
use crate::orders::{Aim, aim};

/// O que se diz do caminho que passa por chão não visto: nem o preço nem a recusa, que contariam a altura de lá.
pub(super) const UNSEEN_WAY: &str =
    "Não dá para ver todo o chão do caminho: a peça vai até onde der";

/// O salto para um chão que o grupo não viu.
pub(super) const DARK_JUMP: &str =
    "Para saltar, o grupo precisa ver o chão logo abaixo: chegue mais perto da beira";

/// A porta a que a peça não tem como ir.
const NO_WAY: &str = "não há caminho até a porta, pelo que você vê";

impl Seat {
    /// A peça é de quem olha e está na luta: só aí valem as ordens com alvo.
    pub fn fights(&self, id: u32) -> bool {
        self.is_mine(id) && self.board.clock().piece(id).is_some()
    }

    /// Andar pelo caminho que a régua achou.
    pub fn go(&self, piece: u32, route: &[Point]) -> Option<Intent> {
        self.is_mine(piece)
            .then(|| combat::floor_intent(&self.board, piece, route, false))?
    }

    /// Saltar para baixo pela rota que a régua achou. No erro, por que não: o chão de baixo que o grupo não viu não tem altura
    /// na tela, e por isso ninguém salta para lá.
    pub fn jump(
        &self,
        piece: u32,
        route: Option<&crate::board::Route>,
    ) -> Result<Intent, &'static str> {
        if !self.is_mine(piece) {
            return Err(combat::NO_JUMP);
        }
        // a rota do salto acaba no pouso: o chão que importa é o de até ali
        let known = self.view.floor.as_ref().map(SeenFloor::known);
        if let (Some(r), Some(known)) = (route, known)
            && known.misses(&r.points)
        {
            return Err(DARK_JUMP);
        }
        combat::jump_intent(&self.board, piece, route)
    }

    /// Abrir a porta fechada do muro `wall`, ou fechar a aberta. Nada, se ali não há porta.
    pub fn door(&self, piece: u32, wall: usize) -> Option<Intent> {
        let action = match self.board.doors().get(wall)?.state {
            DoorState::Open => DoorAction::Close,
            DoorState::Closed => DoorAction::Open,
        };
        self.is_mine(piece).then_some(Intent::Door {
            piece: Some(piece),
            wall,
            action,
        })
    }

    /// Virar para o ponto. Nada, se é o lugar da própria peça.
    pub fn face(&self, piece: u32, to: Point) -> Option<Intent> {
        let from = self.piece(piece).filter(|_| self.is_mine(piece))?.pos;
        let facing = Dir::between(from, to).ok()?;
        Some(Intent::Face { piece, facing })
    }

    /// A ordem com alvo: outra peça da vista, no passo de Batalha.
    #[cfg(test)]
    pub fn aim(&self, piece: u32, target: u32, how: Aim) -> Option<Intent> {
        self.is_mine(piece)
            .then(|| aim(&self.board, piece, target, how))?
    }

    /// O que o servidor responderia, pelo que o grupo vê.
    pub fn preview(&self, intent: &Intent) -> Result<Vec<EventKind>, Refusal> {
        let role = self.me.map_or(Role::Player(0), Role::Player);
        preview(&self.view, &self.map, role, intent)
    }

    /// A prévia de andar pelo caminho `route` com `intent`, e se sai.
    pub fn tell_walk(&self, intent: &Intent, route: &crate::board::Route) -> (String, bool) {
        crate::way::tell_walk(intent, route, |i, cost| self.tell(i, cost))
    }

    /// A prévia do gesto, em texto, e se ele passa. `cost` é o custo do caminho até o ponteiro, em milésimos de
    /// centímetro.
    pub fn tell(&self, intent: &Intent, cost: Option<u64>) -> (String, bool) {
        let dark = self.crosses_unseen(intent);
        let events = match self.preview(intent) {
            Ok(_) | Err(Refusal::Climb(_)) if dark => return (UNSEEN_WAY.to_owned(), true),
            Ok(e) => e,
            Err(why) => return (capital(&self.refused(intent, &why)), false),
        };
        let text = match intent {
            Intent::Move { .. } => walk_text(&events),
            Intent::Order {
                order: Order::GoAlong { speed, .. },
                ..
            } => cost.map_or_else(
                // sem custo, o motor não aceita o caminho inteiro: algo que o grupo vê está nele
                || "Algo à vista barra o caminho: a peça deve parar antes".to_owned(),
                |c| combat::order_text(c, *speed),
            ),
            Intent::Order { order, .. } => match order {
                Order::Follow { target, .. } => format!("Seguir: {}", self.label(*target)),
                Order::Approach { target, .. } => {
                    format!("Ir ao encontro: {}", self.label(*target))
                }
                Order::Use {
                    wall, what, path, ..
                } => crate::orders::use_text((&self.map, *wall), *what, path, &events),
                _ => "Clique para dar a ordem".to_owned(),
            },
            Intent::Door { wall, action, .. } => {
                let does = match action {
                    DoorAction::Pass => return ("Clique para passar pela janela".to_owned(), true),
                    DoorAction::Close => "fechar",
                    _ => "abrir",
                };
                let what = opening_noun(&self.map, *wall);
                format!(
                    "Clique para {does} a {what}{}",
                    crate::window::hint(&self.map, *wall, *action == DoorAction::Open)
                )
            }
            Intent::Face { .. } => "Clique para virar para cá".to_owned(),
            _ => String::new(),
        };
        (text, true)
    }

    /// O caminho do gesto passa por chão que o grupo ainda não viu: a altura dali não está na conta.
    pub(super) fn crosses_unseen(&self, intent: &Intent) -> bool {
        let Some(known) = self.view.floor.as_ref().map(SeenFloor::known) else {
            return false;
        };
        let (piece, path) = match intent {
            Intent::Move { piece, route, .. } => (piece, route),
            Intent::Order {
                piece,
                order: Order::GoAlong { path, .. } | Order::Use { path, .. },
            } => (piece, path),
            _ => return false,
        };
        let from = self.piece(*piece).map(|p| p.pos);
        let points: Vec<Point> = from.into_iter().chain(path.iter().copied()).collect();
        known.misses(&points)
    }

    /// Na luta, o gesto na porta vira a ordem de ir até ela. O que chega aqui recusado pela distância é o de quem não tem
    /// caminho: por algo à vista no meio, ou por chão que o grupo não viu. A frase é a mesma.
    fn no_way(&self, intent: &Intent, phrase: &str) -> bool {
        combat::is_far_door(intent, phrase, |id| self.fights(id))
    }

    /// A recusa do servidor ao gesto `intent`, na frase dele ou numa que diz mais.
    pub fn refusal(&self, intent: &Intent, phrase: &str) -> String {
        let phrase = if self.no_way(intent, phrase) {
            NO_WAY
        } else {
            phrase
        };
        name_opening(&self.map, intent, phrase)
    }

    /// De que peça é o "Outra coisa…" do menu aberto em `on`: a própria, mesmo sem escolher antes, ou a escolhida.
    pub fn asker(&self, chosen: Option<u32>, on: Option<u32>) -> Option<u32> {
        let mine = |id: &u32| self.is_mine(*id);
        on.filter(mine).or(chosen.filter(mine))
    }

    /// A recusa, com o Tick em que a peça entra na luta, se é por isso.
    fn refused(&self, intent: &Intent, why: &Refusal) -> String {
        let (Intent::Order { piece, .. } | Intent::Move { piece, .. }) = intent else {
            return self.refusal(intent, &why.to_string());
        };
        combat::enters_at(&self.board, *piece)
            .filter(|_| combat::not_entered(why))
            .map_or_else(
                || name_opening(&self.map, intent, &why.to_string()),
                |t| format!("sua peça só entra na luta no Tick {t}"),
            )
    }
}

/// Quanto a peça anda agora, pelo que o grupo vê.
fn walk_text(events: &[EventKind]) -> String {
    let cost = events.iter().find_map(|k| match k {
        EventKind::Moved { cost, .. } => Some(*cost),
        _ => None,
    });
    let Some(cost) = cost else {
        return "A peça não sai do lugar".to_owned();
    };
    let cost = meters(cost);
    if events.iter().any(|k| matches!(k, EventKind::Bumped { .. })) {
        format!("Para no caminho: gasta {cost} m de movimento")
    } else {
        format!("O caminho custa {cost} m de movimento, pelo que você vê")
    }
}

#[cfg(test)]
mod tests {
    use centelha_grid::board::{Bump, wire};
    use serde_json::Value;

    use super::super::tests::{DIR, fixture, map, view};
    use super::*;

    fn seat(step: &str, me: Option<u32>) -> Seat {
        let (v, h) = view(step);
        let names = ["04", "47"];
        let open = |m: &&str| Seat::open(&v, &h, &map(m), me, Vec::new()).ok();
        names.iter().find_map(open).unwrap()
    }

    fn text(i: &Intent) -> String {
        combat::intent_text(i).unwrap()
    }

    /// Cada prévia das fixtures, pela tela: os eventos ou a recusa são os do motor.
    #[test]
    fn every_preview_of_the_fixtures_goes_through_the_seat() {
        let mut names: Vec<String> = std::fs::read_dir(format!("{DIR}/previa"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert!(names.len() > 10);
        for n in names {
            let q = fixture(&format!("previa/{n}"));
            let me = q["papel"]
                .as_str()
                .unwrap()
                .strip_prefix("jogador:")
                .unwrap();
            let step = format!("{:02}", q["vista_passo"].as_u64().unwrap());
            let s = seat(&step, me.parse().ok());
            let intent = wire::intent_from_json(&q["intencao"].to_string()).unwrap();
            let want = &q["resposta"];
            match s.preview(&intent) {
                Ok(events) => assert_eq!(
                    events.len(),
                    want["eventos"].as_array().map_or(0, Vec::len),
                    "{n}"
                ),
                Err(why) => {
                    assert_eq!(want["frase"], why.to_string(), "{n}");
                    let (t, ok) = s.tell(&intent, None);
                    assert_eq!((t, ok), (capital(&why.to_string()), false), "{n}");
                }
            }
        }
    }

    /// Os gestos dão as intenções da partida das fixtures, byte a byte, com os números da vista.
    #[test]
    fn each_gesture_writes_the_intent_of_the_fixture() {
        let want = |n: &str| fixture(&format!("previa/{n}.json"))["intencao"].to_string();
        let p = |x, y| Point::new(x, y).unwrap();
        // andar, fora da luta
        let s = seat("05", Some(7));
        let me = s.ids().into_iter().find(|&i| s.is_mine(i)).unwrap();
        let end = &fixture("previa/06-mover.json")["intencao"]["rota"][1];
        let cm = |i: usize| i32::try_from(end[i].as_i64().unwrap()).unwrap();
        let route = [p(1, 1), p(cm(0), cm(1))];
        assert_eq!(text(&s.go(me, &route).unwrap()), want("06-mover"));
        assert_eq!(s.go(me, &route[..1]), None);
        // abrir a porta de longe: a intenção é a mesma, e a prévia recusa
        let door = s.door(me, 1).unwrap();
        assert_eq!(text(&door), want("05-porta-longe"));
        assert_eq!(
            s.tell(&door, None),
            ("A peça não alcança a porta".to_owned(), false)
        );
        // ali não há porta
        assert_eq!(s.door(me, 0), None);
        // virar
        let from = s.piece(me).unwrap().pos;
        let face = s.face(me, p(from.x(), from.y() + 40)).unwrap();
        let v: Value = serde_json::from_str(&text(&face)).unwrap();
        assert_eq!(
            (&v["tipo"], &v["direcao"]),
            (&"virar".into(), &serde_json::json!([0, 1]))
        );
        assert_eq!(s.face(me, from), None);
        assert_eq!(
            s.tell(&face, None),
            ("Clique para virar para cá".to_owned(), true)
        );
    }

    #[test]
    fn the_door_and_the_walk_say_what_the_click_does() {
        let s = seat("07", Some(7));
        let me = s.ids().into_iter().find(|&i| s.is_mine(i)).unwrap();
        let close = s.door(me, 1).unwrap();
        assert_eq!(
            s.tell(&close, None),
            ("Clique para fechar a porta".to_owned(), true)
        );
        let before = seat("06", Some(7));
        let open = before.door(me, 1).unwrap();
        assert_eq!(
            before.tell(&open, None),
            ("Clique para abrir a porta".to_owned(), true)
        );
        let at = s.piece(me).unwrap().pos;
        let near = [at, Point::new(at.x() - 40, at.y()).unwrap()];
        assert_eq!(
            s.tell(&s.go(me, &near).unwrap(), Some(40_000)),
            (
                "O caminho custa 0,40 m de movimento, pelo que você vê".to_owned(),
                true
            )
        );
        assert_eq!(walk_text(&[]), "A peça não sai do lugar");
        // a rota cortada numa porta que o mapa do grupo traz fechada: a régua diz que para, e quanto gasta
        let walked = EventKind::Moved {
            piece: me,
            path: near.to_vec(),
            cost: 40_000,
            hold: None,
        };
        let bumped = EventKind::Bumped {
            piece: me,
            into: Bump::Wall(1),
            pos: near[1],
        };
        assert_eq!(
            walk_text(&[walked, bumped]),
            "Para no caminho: gasta 0,40 m de movimento"
        );
    }

    /// Só a peça de quem olha tem gesto: nem a do grupo, nem a do Mestre, nem nada para quem só assiste.
    #[test]
    fn only_ones_own_piece_acts() {
        let s = seat("44", Some(7));
        let mine: Vec<u32> = s.ids().into_iter().filter(|&i| s.is_mine(i)).collect();
        let fighter = *mine.iter().find(|&&i| s.fights(i)).unwrap();
        let idle = *mine.iter().find(|&&i| !s.fights(i)).unwrap();
        let at = |i: u32| s.piece(i).unwrap().pos;
        let to = |i: u32| Point::new(at(i).x() + 30, at(i).y()).unwrap();
        for id in s.ids() {
            let acts = (
                s.go(id, &[at(id), to(id)]).is_some(),
                s.door(id, 1).is_some(),
                s.face(id, to(id)).is_some(),
            );
            let own = mine.contains(&id);
            assert_eq!(acts, (own, own, own), "{id}");
        }
        // o alvo: outra peça à vista, e só na luta
        let foe = s.ids().into_iter().find(|i| !mine.contains(i)).unwrap();
        for (how, kind) in [(Aim::Follow, "seguir"), (Aim::Approach, "encontro")] {
            let i = s.aim(fighter, foe, how).unwrap();
            let v: Value = serde_json::from_str(&text(&i)).unwrap();
            assert_eq!(
                (&v["ordem"]["tipo"], &v["ordem"]["alvo"]),
                (&kind.into(), &foe.into())
            );
            assert_eq!(s.aim(idle, foe, how), None);
            assert_eq!(s.aim(foe, fighter, how), None);
            assert_eq!(s.aim(fighter, fighter, how), None);
            assert_eq!(s.aim(fighter, 5, how), None);
        }
        let i = s.aim(fighter, foe, Aim::Follow).unwrap();
        assert_eq!(
            s.tell(&i, None),
            (format!("Seguir: {}", s.label(foe)), true)
        );
        for watcher in [None, Some(99)] {
            let s = seat("44", watcher);
            assert!(s.ids().into_iter().all(|id| {
                !s.fights(id) && s.go(id, &[at(id), to(id)]).is_none() && s.door(id, 1).is_none()
            }));
        }
    }

    /// Todo gesto da tela está no que o servidor deixa o jogador pedir: sem mapa e sem instantâneo, a chamada do
    /// servidor passa da conferência do pedido e só para no mapa. O que é do Mestre declarar para antes.
    #[test]
    fn every_gesture_is_one_the_player_may_ask() {
        const KEY: &str = "000102030405060708090a0b0c0d0e0f";
        let asks = |text: &str| -> Value {
            let r = wire::player_intent(b"", "{}", "jogador:7", text, KEY);
            serde_json::from_str::<Value>(&r).unwrap()["recusa"].clone()
        };
        let s = seat("44", Some(7));
        let mine: Vec<u32> = s.ids().into_iter().filter(|&i| s.is_mine(i)).collect();
        let fighter = *mine.iter().find(|&&i| s.fights(i)).unwrap();
        let idle = *mine.iter().find(|&&i| !s.fights(i)).unwrap();
        let foe = s.ids().into_iter().find(|i| !mine.contains(i)).unwrap();
        let at = |i: u32| s.piece(i).unwrap().pos;
        let to = |i: u32| Point::new(at(i).x() + 30, at(i).y()).unwrap();
        let mut kinds = Vec::new();
        for gesture in [
            s.go(idle, &[at(idle), to(idle)]),
            s.go(fighter, &[at(fighter), to(fighter)]),
            s.aim(fighter, foe, Aim::Follow),
            s.aim(fighter, foe, Aim::Approach),
            s.face(fighter, to(fighter)),
            s.door(fighter, 1),
        ] {
            let text = text(&gesture.unwrap());
            assert_eq!(asks(&text), "mapa_invalido", "{text}");
            let v: Value = serde_json::from_str(&text).unwrap();
            kinds.push(v["tipo"].as_str().unwrap().to_owned());
        }
        assert_eq!(
            kinds,
            ["mover", "ordem", "ordem", "ordem", "virar", "porta"]
        );
        let give_up = text(&Intent::GiveUp { piece: fighter });
        assert_eq!(asks(&give_up), "mestre_declara");
    }

    /// A rota que o servidor vai cortar em algo que o grupo não vê passa na prévia, sem sinal nenhum de que há algo ali.
    #[test]
    fn what_the_group_does_not_see_is_not_hinted() {
        let q = fixture("previa/43-rota-que-esbarra.json");
        let s = seat("42", Some(7));
        let intent = wire::intent_from_json(&q["intencao"].to_string()).unwrap();
        let (t, ok) = s.tell(&intent, None);
        assert!(
            ok && t.starts_with("O caminho custa ") && t.ends_with(", pelo que você vê"),
            "{t}"
        );
        // e de fato o servidor a corta: a peça para antes do fim da rota
        let after = seat("43", Some(7));
        let Intent::Move { piece, route, .. } = &intent else {
            panic!("não é uma rota");
        };
        assert_ne!(after.piece(*piece).unwrap().pos, route[route.len() - 1]);
    }

    #[test]
    fn the_order_of_the_tick_tells_the_cost_and_who_has_not_entered_says_when() {
        // o passo 14: o jogador 7 já está na luta, e o 8 entra no Tick 2
        let order = |s: &Seat| {
            let me = s.ids().into_iter().find(|&i| s.fights(i)).unwrap();
            let at = s.piece(me).unwrap().pos;
            s.go(me, &[at, Point::new(at.x() - 40, at.y()).unwrap()])
                .unwrap()
        };
        let s = seat("14", Some(7));
        assert_eq!(
            s.tell(&order(&s), Some(40_000)),
            (combat::order_text(40_000, 250), true)
        );
        assert_eq!(
            s.tell(&order(&s), None).0,
            "Algo à vista barra o caminho: a peça deve parar antes"
        );
        let late = seat("14", Some(8));
        assert_eq!(
            late.tell(&order(&late), Some(40_000)),
            ("Sua peça só entra na luta no Tick 2".to_owned(), false)
        );
    }
}
