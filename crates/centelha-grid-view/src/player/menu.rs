//! O menu do jogador. Tudo sai do [`Seat`], isto é, da vista e do mapa do grupo: a porta secreta que ele não conhece é
//! muro, e muro não tem menu; o chão com uma peça escondida em cima é chão. Se algo escondido faria a mesa recusar ou
//! cortar o gesto, a linha fica acesa, e a resposta vem depois, como no clique.

use centelha_grid::board::Intent;

use super::{Aim, Seat};
use crate::menu::{Does, Ground, Line, Menu, Under, door_text, door_uses, opening_title};

impl Seat {
    /// O menu do que está sob o ponteiro. `chosen` é a peça escolhida: o lugar dela na cena e o número. Nada, se não há o
    /// que fazer ali.
    pub fn menu(&self, ground: Ground, chosen: Option<(usize, u32)>, under: Under) -> Option<Menu> {
        let chosen = chosen.filter(|&(_, id)| self.is_mine(id));
        let ask = |text: &str, i: Intent, cost: Option<u64>| {
            let told = self.tell(&i, cost);
            Line::ask(text, i, told, cost)
        };
        match under {
            Under::Piece(id) => {
                let me = chosen.map(|(_, me)| me);
                let mut lines = Vec::new();
                if self.is_mine(id) && me != Some(id) {
                    lines.push(Line::here("Escolher", Does::Choose(id)));
                }
                for (text, how) in [("Seguir", Aim::Follow), ("Ir ao encontro", Aim::Approach)] {
                    let order = me.and_then(|me| self.aim(me, id, how));
                    lines.extend(order.map(|i| ask(text, i, None)));
                }
                let stop = crate::orders::stop_intent(self.board(), id);
                let stop = stop.filter(|_| self.is_mine(id));
                lines.extend(stop.map(|i| ask("Parar", i, None)));
                Menu::new(self.label(id), lines)
            }
            Under::Wall(wall) => {
                let title = opening_title(self.board(), self.map(), wall)?;
                let (at, me) = chosen?;
                let state = (self.board(), self.map());
                let uses = door_uses(state, ground, (at, me), wall, self.door(me, wall));
                let line = |i: Intent| Some(ask(door_text(&i)?, i, None));
                Menu::new(title, uses.into_iter().filter_map(line).collect())
            }
            Under::Floor { at, stop, pass } => {
                let (_, me) = chosen?;
                let mut lines = Vec::new();
                let walk = stop.and_then(|r| Some((self.go(me, &r.points)?, r.cost)));
                lines.extend(walk.map(|(i, cost)| ask("Andar até aqui", i, cost)));
                lines.extend(Line::way_point(at, pass));
                let face = self.face(me, at);
                lines.extend(face.map(|i| ask("Virar para cá", i, None)));
                Menu::new("Chão".to_owned(), lines)
            }
        }
    }
}

#[cfg(test)]
#[cfg(feature = "mestre")]
mod tests {
    use centelha_grid::Point;
    use centelha_grid::board::view::{Audience, project};
    use centelha_grid::clock::Mode;
    use proptest::prelude::*;

    use super::*;
    use crate::mesa::tests::{log_through, map};
    use crate::mesa::{Table, door_intent};

    /// O lugar do jogador 7 no combate do Mestre: a vista do grupo e o mapa dos jogadores, pelo motor.
    fn seat(t: &Table) -> Seat {
        let view = project(t.board(), t.map(), Audience::Players, None);
        let (map, _) = t.board().doors().players_map(t.map());
        Seat {
            board: centelha_grid::board::preview::board_of(&view, &map),
            view,
            map,
            me: Some(7),
            names: Vec::new(),
            tags: Default::default(),
        }
    }

    fn fight(map: &str) -> Table {
        Table::open(map, Mode::Pgr, &log_through(14)).unwrap()
    }

    fn act(t: &mut Table, i: &Intent) {
        let events = t.preview(i).unwrap();
        t.take(&events).unwrap();
    }

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap()
    }

    /// O menu com a peça `me` escolhida; no chão, com o caminho que a régua acha.
    fn menu(s: &Seat, me: Option<u32>, what: Under) -> Option<Menu> {
        let (scene, ids) = s.scene(&[]);
        menu_on(
            s,
            (&crate::board::Board::new(&scene), &scene),
            &ids,
            me,
            what,
        )
    }

    fn menu_on(
        s: &Seat,
        (tiles, scene): Ground,
        ids: &[u32],
        me: Option<u32>,
        what: Under,
    ) -> Option<Menu> {
        let me = me.and_then(|id| Some((ids.iter().position(|&n| n == id)?, id)));
        let way = |stop| match (what, me) {
            (Under::Floor { at, .. }, Some((i, _))) => tiles.route_on(scene, i, &[], at, stop),
            _ => None,
        };
        let (stop, pass) = (way(true), way(false));
        let what = match what {
            Under::Floor { at, .. } => Under::Floor {
                at,
                stop: stop.as_ref(),
                pass: pass.as_ref(),
            },
            _ => what,
        };
        s.menu((tiles, scene), me, what)
    }

    fn floor(at: Point) -> Under<'static> {
        Under::Floor {
            at,
            stop: None,
            pass: None,
        }
    }

    /// As linhas em texto: "texto | preço", e a recusa da apagada depois de um "x".
    fn said(m: Option<Menu>) -> Vec<String> {
        let Some(m) = m else { return Vec::new() };
        let line = |l: Line| {
            assert!(!l.master);
            let price = l.price.map(|p| format!(" | {p}")).unwrap_or_default();
            let why = l.refused.map(|w| format!(" x {w}")).unwrap_or_default();
            format!("{}{price}{why}", l.text)
        };
        std::iter::once(m.title)
            .chain(m.lines.into_iter().map(line))
            .collect()
    }

    #[test]
    fn each_thing_has_its_lines() {
        let t = fight(&map());
        let s = seat(&t);
        let see = |me, what| said(menu(&s, me, what));
        assert_eq!(see(None, Under::Piece(1)), ["Sua peça", "Escolher"]);
        assert_eq!(
            see(Some(1), Under::Piece(3)),
            ["Desconhecido", "Seguir", "Ir ao encontro"]
        );
        assert_eq!(
            see(Some(1), Under::Wall(1)),
            [
                "Porta aberta",
                "Fechar | 2 Ticks",
                "Fechar depressa | 1 Tick, faz barulho"
            ]
        );
        assert_eq!(
            see(Some(1), Under::Wall(3)),
            ["Janela fechada", "Abrir x A peça não alcança a janela"]
        );
        let walk = [
            "Chão",
            "Andar até aqui | 2,05 m",
            "Pôr ponto de passagem | 2,05 m",
            "Virar para cá",
        ];
        assert_eq!(see(Some(1), floor(p(300, 300))), walk);
        // o muro no meio: a ordem de andar sai e para antes, e o ponto de passagem diz por que não entra
        let barred = [
            "Chão".to_owned(),
            "Andar até aqui".to_owned(),
            format!("Pôr ponto de passagem x {}", crate::way::NO_WAY),
            "Virar para cá".to_owned(),
        ];
        let mut shut = t.clone();
        act(&mut shut, &door_intent(None, 1, Some(true), false));
        assert_eq!(
            said(menu(&seat(&shut), Some(1), floor(p(700, 200)))),
            barred
        );
        // sem nada a fazer não há menu: o muro, a própria peça parada, a dos outros sem peça escolhida, e a que não se vê
        for (me, what) in [
            (Some(1), Under::Wall(0)),
            (Some(1), Under::Wall(2)),
            (Some(1), Under::Piece(1)),
            (Some(1), Under::Piece(99)),
            (None, Under::Piece(3)),
            (None, Under::Wall(1)),
            (None, floor(p(300, 300))),
            // a peça de outro jogador não age por quem olha
            (Some(2), Under::Wall(1)),
            (Some(2), Under::Piece(3)),
            (Some(2), floor(p(200, 300))),
        ] {
            assert_eq!(menu(&s, me, what), None, "{me:?} {what:?}");
        }
        // a ordem dada se para, na peça de quem olha, e só nela
        let mut t = t;
        act(&mut t, &Intent::CloseTick);
        for piece in [1, 2] {
            let pos = t.piece(piece).unwrap().pos;
            let way = [pos, p(pos.x() - 50, pos.y())];
            let go = crate::mesa::floor_intent(&t, piece, &way, false).unwrap();
            act(&mut t, &go);
        }
        let s = seat(&t);
        assert_eq!(
            said(menu(&s, Some(1), Under::Piece(1))),
            ["Sua peça", "Parar"]
        );
        assert!(s.board().orders().get(2).is_some());
        assert_eq!(
            said(menu(&s, Some(1), Under::Piece(2))),
            ["Do grupo", "Seguir", "Ir ao encontro"]
        );
        // a peça de outro jogador ao lado da porta também não a usa por quem olha
        for (piece, to) in [(1, p(200, 900)), (2, p(440, 450))] {
            act(&mut t, &Intent::Reposition { piece, to });
        }
        assert_eq!(menu(&seat(&t), Some(2), Under::Wall(1)), None);
    }

    /// Nenhuma linha do jogador é das que só o Mestre pede: a chamada do servidor, com o estado e o mapa de verdade e os
    /// números da vista.
    #[test]
    fn every_line_is_one_the_player_may_ask() {
        use centelha_grid::board::wire;
        const KEY: &str = "000102030405060708090a0b0c0d0e0f";
        let read = |t: &str| serde_json::from_str::<serde_json::Value>(t).unwrap();
        let mut taken = 0;
        for step in [12, 14] {
            let t = Table::open(&map(), Mode::Pgr, &log_through(step)).unwrap();
            let snap = t.board().encode().unwrap();
            let seen = read(&wire::view(&snap, &map(), "jogadores", "", KEY));
            let view = wire::view_from_json(&seen["vista"].to_string()).unwrap();
            let mut s = seat(&t);
            s.board = centelha_grid::board::preview::board_of(&view, &s.map);
            s.view = view;
            let me = s.ids().into_iter().find(|&id| s.is_mine(id)).unwrap();
            let asks = |i: &Intent| {
                let text = crate::combat::intent_text(i).unwrap();
                let r = read(&wire::player_intent(&snap, &map(), "jogador:7", &text, KEY));
                r["recusa"].as_str().map(str::to_owned)
            };
            for (what, m) in everything(&s, me) {
                for l in m.into_iter().flat_map(|m| m.lines) {
                    let Does::Ask(i) = l.does else { continue };
                    let said = asks(&i);
                    // a acesa passa, que nesta cena não há nada escondido
                    assert_eq!(said.is_none(), l.refused.is_none(), "{what} {i:?} {said:?}");
                    let code = said.unwrap_or_default();
                    assert!(!["so_mestre", "mestre_declara"].contains(&code.as_str()));
                    taken += usize::from(code.is_empty());
                }
            }
            // a prova vê a diferença
            let done = asks(&Intent::Complete { piece: me });
            assert_eq!(done.as_deref(), Some("so_mestre"));
            let give_up = asks(&Intent::GiveUp { piece: me });
            assert_eq!(give_up.as_deref(), Some("mestre_declara"));
        }
        assert!(taken > 30, "{taken}");
    }

    /// O menu de cada peça, muro e lugar do chão, com e sem a peça `mine` escolhida.
    fn everything(s: &Seat, mine: u32) -> Vec<(String, Option<Menu>)> {
        let mut out = Vec::new();
        let (scene, ids) = s.scene(&[]);
        let ground = (&crate::board::Board::new(&scene), &scene);
        for me in [None, Some(mine)] {
            let walls = (0..8).map(Under::Wall);
            let pieces = (0..25).chain(s.ids()).map(Under::Piece);
            let places = (0..9).map(|n| floor(p(100 + 400 * (n % 3), 100 + 400 * (n / 3))));
            for what in walls.chain(pieces).chain(places) {
                let m = menu_on(s, ground, &ids, me, what);
                out.push((format!("{me:?} {what:?}"), m));
            }
        }
        out
    }

    /// O mapa em que a porta secreta é muro mesmo: ela e o muro seguinte, num só.
    fn walled() -> String {
        let m = map();
        let secret = concat!(
            r#"{"de":[500,500],"ate":[500,600],"espessura":10,"tipo":"porta","estado":"fechada","#,
            r#""secreta":true,"quem_abre":"todos"},{"de":[500,600],"#
        );
        assert_eq!(m.matches(secret).count(), 1);
        m.replace(secret, r#"{"de":[500,500],"#)
    }

    /// Onde há uma peça escondida, o menu é o do chão vazio, aceso, mesmo que a mesa vá cortar o caminho.
    #[test]
    fn the_hidden_piece_on_the_floor_is_floor() {
        let empty = fight(&map());
        let mut taken = empty.clone();
        let body = *taken.piece(3).unwrap();
        let body = centelha_grid::board::Piece {
            pos: p(300, 300),
            ..body
        };
        act(&mut taken, &Intent::PlaceHidden { piece: 20, body });
        let at = floor(p(300, 300));
        let (a, b) = (seat(&empty), seat(&taken));
        let m = menu(&b, Some(1), at);
        assert_eq!(m, menu(&a, Some(1), at));
        assert!(m.unwrap().lines.iter().all(|l| l.refused.is_none()));
        // o Mestre vê a peça ali
        assert!(taken.piece(20).is_some() && !b.ids().contains(&20));
        assert_eq!(menu(&b, Some(1), Under::Piece(20)), None);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(128))]

        /// Dois mundos: no segundo a porta secreta é muro, ou há peças escondidas, com ordem ou não. Com a mesma vista, o menu
        /// de tudo o que há na tela é igual, linha a linha, com o preço e a recusa.
        #[test]
        fn the_menu_in_two_worlds(
            wall in any::<bool>(),
            shut in any::<bool>(),
            hidden in prop::collection::vec((30..970_i32, 30..970_i32, any::<bool>()), 0..5),
            target in (30..470_i32, 30..970_i32),
        ) {
            let mut a = fresh(&map());
            let mut b = fresh(&if wall { walled() } else { map() });
            if shut {
                for t in [&mut a, &mut b] {
                    act(t, &door_intent(None, 1, Some(true), false));
                }
            }
            let body = *a.piece(3).unwrap();
            for (n, (x, y, goes)) in (20..).zip(&hidden) {
                let body = centelha_grid::board::Piece { pos: p(*x, *y), ..body };
                let put = Intent::PlaceHidden { piece: n, body };
                if let Ok(events) = b.preview(&put) {
                    b.take(&events).unwrap();
                    if *goes {
                        act(&mut b, &Intent::Initiative { rolls: vec![(n, 12, 1)] });
                        let way = [body.pos, p(*x + 20, *y)];
                        let go = crate::mesa::floor_intent(&b, n, &way, false).unwrap();
                        act(&mut b, &go);
                        prop_assert!(b.board().orders().get(n).is_some());
                    }
                }
            }
            let (a, b) = (seat(&a), seat(&b));
            prop_assert_eq!(&a.view, &b.view);
            prop_assert_eq!(&a.map, &b.map);
            prop_assert_eq!(everything(&a, 1), everything(&b, 1));
            let at = floor(p(target.0, target.1));
            prop_assert_eq!(menu(&a, Some(1), at), menu(&b, Some(1), at));
        }
    }

    /// A cena da luta sobre o mapa `map`, montada do zero: as três peças, a porta 1 aberta e a Iniciativa.
    fn fresh(map: &str) -> Table {
        let like = fight(&self::map());
        let mut t = Table::open(map, Mode::Pgr, "[]").unwrap();
        for piece in like.ids() {
            let body = *like.piece(piece).unwrap();
            act(&mut t, &Intent::Place { piece, body });
        }
        act(&mut t, &door_intent(None, 1, Some(false), false));
        let rolls = vec![(1, 12, 3), (2, 10, 0), (3, 12, 5)];
        act(&mut t, &Intent::Initiative { rolls });
        t
    }
}
