//! O menu do jogador. Tudo sai do [`Seat`], isto é, da vista e do mapa do grupo: a porta secreta que ele não conhece é
//! muro, e muro não tem menu; o chão com uma peça escondida em cima é chão. Se algo escondido faria a mesa recusar ou
//! cortar o gesto, a linha fica acesa, e a resposta vem depois, como no clique.

use centelha_grid::board::preview::{place_to_stand, window_ahead};
use centelha_grid::board::{Intent, Landing, Rise};

use super::Seat;
use crate::breach::{Struck, lock_uses, strike_line};
use crate::menu::{
    Does, Ground, Line, Menu, Under, door_text, door_uses, opening_title, rise, strike_title,
};
use crate::orders::aim_lines;

impl Seat {
    /// O que se diz do objeto `id`, que é o lugar dele na vista.
    fn thing(&self, id: u32) -> Option<String> {
        let known = self.view.objects.get(usize::try_from(id).ok()?)?;
        let s = self
            .board()
            .objects()
            .standing(self.map())
            .find(|s| s.id == id)?;
        Some(crate::things::title(&s, known.remembered))
    }

    /// "Levantar-se", na peça de quem olha que está no chão. O lugar é o da prévia do motor, que só conta o que o grupo vê, e sem o
    /// relevo: a altura do chão que ele não viu não pode mudar a linha. Por isso ela diz que é ao lado, e não a quanto.
    fn rise_line(&self, id: u32) -> Option<Line> {
        if !self.is_mine(id) || self.piece(id)?.standing {
            return None;
        }
        let seat = Self {
            map: self.map.without_floor(),
            ..self.clone()
        };
        let from = self.piece(id)?.pos;
        let to = place_to_stand(&seat.view, &seat.map, id).filter(|&to| to != from);
        let who = (id, Rise::Action);
        let (text, i, price) = rise("Levantar-se", who, self.fights(id), (to, None));
        let told = seat.tell(&i, None);
        Some(Line {
            price,
            ..Line::ask(&text, i, told, None)
        })
    }

    /// O menu do que está sob o ponteiro. `chosen` é a peça escolhida: o lugar dela na cena e o número. Nada, se não há o
    /// que fazer ali.
    pub fn menu(&self, ground: Ground, chosen: Option<(usize, u32)>, under: Under) -> Option<Menu> {
        let chosen = chosen.filter(|&(_, id)| self.is_mine(id));
        let ask = |text: &str, i: Intent, cost: Option<u64>| {
            let told = self.tell(&i, cost);
            Line::ask(text, i, told, cost)
        };
        let walk_line = |(i, r): (Intent, &crate::board::Route)| {
            let told = self.tell_walk(&i, r);
            Line::ask("Andar até aqui", i, told, r.cost)
        };
        match under {
            Under::Piece(id) => {
                let me = chosen.map(|(_, me)| me);
                let mut lines = Vec::new();
                if self.is_mine(id) && me != Some(id) {
                    lines.push(Line::here("Escolher", Does::Choose(id)));
                }
                if let Some(who) = chosen {
                    let tell = |i: &Intent, cost| self.tell(i, cost);
                    lines.extend(aim_lines(self.board(), ground, who, id, &tell));
                }
                let stop = crate::orders::stop_intent(self.board(), id);
                let stop = stop.filter(|_| self.is_mine(id));
                lines.extend(stop.map(|i| ask("Parar", i, None)));
                lines.extend(self.rise_line(id));
                // se a peça tem ficha, só o banco sabe: a vista não diz de onde ela veio
                if self.is_mine(id) {
                    lines.push(Line::here(crate::card::SEE, Does::See(id)));
                }
                Menu::new(self.label(id), lines)
            }
            Under::Wall(wall) => {
                let state = (self.board(), self.map());
                let now = state.0.doors().condition(state.1, wall)?;
                // a tranca de verdade a vista não traz: aqui só há o que o grupo sabe
                let title = opening_title(state.0, state.1, wall, now.told)?;
                let (at, me) = chosen?;
                let uses = door_uses(state, ground, (at, me), wall, self.door(me, wall));
                let lock = uses.first();
                let lock = lock.and_then(|i| lock_uses(state, wall, now.told, i));
                let line = |i: Intent| Some(ask(door_text(&i)?, i, None));
                let passing = crate::window::pass(state, ground, (at, me), wall);
                let passing = passing.and_then(|(i, from)| {
                    let ahead = window_ahead(&self.view, self.map(), (me, from), wall);
                    // o motor recusa a subida antes de olhar as peças: com o relevo, a peça à vista no lugar de chegada
                    // barraria ou não conforme a altura do chão que o grupo não vê
                    let told = if ahead == Ok(Landing::Unseen) {
                        let map = self.map.without_floor();
                        Seat {
                            map,
                            ..self.clone()
                        }
                        .tell(&i, None)
                    } else {
                        self.tell(&i, None)
                    };
                    crate::window::line(self.board(), wall, i, ahead, told)
                });
                let uses = uses.into_iter().chain(lock).filter_map(line);
                let strike = (!now.broken()).then(|| {
                    let tell = |i: &Intent| self.tell(i, None);
                    let title = strike_title(state.1, wall);
                    strike_line(title, me, Struck::Door(wall), &tell, false)
                });
                Menu::new(title, uses.chain(passing).chain(strike).collect())
            }
            Under::Thing(id) => {
                let title = self.thing(id)?;
                let state = (self.board(), self.map());
                let tell = |i: &Intent| self.tell(i, None);
                let blow =
                    chosen.and_then(|(_, me)| crate::things::strike(state, id, me, &tell, false));
                let lines = blow.into_iter().collect();
                Some(Menu { title, lines })
            }
            Under::Remembered { id, stop } => {
                let title = self.thing(id)?;
                let walk = chosen.zip(stop);
                let walk = walk.and_then(|((_, me), r)| Some((self.go(me, &r.points)?, r)));
                let walk = walk.map(walk_line);
                Some(Menu {
                    title,
                    lines: walk.into_iter().collect(),
                })
            }
            Under::Floor { at, stop, pass } => {
                let (_, me) = chosen?;
                let mut lines = Vec::new();
                let walk = stop.and_then(|r| Some((self.go(me, &r.points)?, r)));
                lines.extend(walk.map(walk_line));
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
    use centelha_grid::wounds::Wounds;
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
            sent: map.clone(),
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
        let (mut stop, pass) = (way(true), way(false));
        let what = match what {
            Under::Floor { at, .. } => Under::Floor {
                at,
                stop: stop.as_ref(),
                pass: pass.as_ref(),
            },
            Under::Remembered { id, .. } => {
                let at = scene.things.iter().find(|t| t.id == id).unwrap().middle();
                let at = p((at.0 * 100.0) as i32, (at.1 * 100.0) as i32);
                stop = me.and_then(|(i, _)| tiles.route_on(scene, i, &[], at, true));
                Under::Remembered {
                    id,
                    stop: stop.as_ref(),
                }
            }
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

    /// O objeto diz ao jogador o que se vê, e nunca a madeira, o peso ou a Vida; o que ele só lembra se desenha à parte.
    #[test]
    fn an_object_tells_only_what_shows() {
        use crate::scene::ThingLook;
        let mut json: serde_json::Value = serde_json::from_str(&map()).unwrap();
        json["version"] = 6.into();
        let outline = [[60, 60], [140, 60], [140, 120], [60, 120]];
        json["objetos"] =
            serde_json::json!([{ "tipo": "bau-com-ferragens", "pontos": outline, "altura": 60 }]);
        let mut t = fight(&json.to_string());
        let is = crate::things::now(t.board(), t.map(), 0).unwrap();
        let to = centelha_grid::board::objects::Arranged {
            left: Some(3),
            ..is
        };
        act(&mut t, &Intent::ArrangeObject { id: 0, to });
        let mut s = seat(&t);
        assert_eq!(s.view.objects.len(), 1);
        let shown = |s: &Seat| {
            let m = menu(s, Some(1), Under::Thing(0)).unwrap();
            // o golpe não conta a madeira nem os números
            let lines: Vec<_> = m.lines.iter().map(|l| l.text.as_str()).collect();
            assert_eq!(lines, ["Golpear…"]);
            let Does::Form(f) = &m.lines[0].does else {
                panic!("a caixa do golpe")
            };
            assert_eq!(f.title, "Golpear: caixote ou baú");
            assert!(menu(s, None, Under::Thing(0)).unwrap().lines.is_empty());
            (m.title, s.scene(&[]).0.things[0].look)
        };
        let title = "Caixote ou baú · com estrago";
        assert_eq!(shown(&s), (title.to_owned(), ThingLook::Wood));
        let before = s.clone();
        s.view.objects[0].remembered = true;
        assert!(s.walls_differ(&before));
        let title = format!("{title} · visto antes");
        assert_eq!(shown(&s), (title, ThingLook::Remembered));
        assert!(menu(&s, Some(1), Under::Thing(1)).is_none());
        // no lugar do lembrado, a peça escolhida pode tentar ir; sem peça, só o título
        let memory = Under::Remembered { id: 0, stop: None };
        let said = said(menu(&s, Some(1), memory));
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(
            said[1].starts_with("Andar até aqui") && !said[1].contains(" x "),
            "{said:?}"
        );
        assert!(menu(&s, None, memory).unwrap().lines.is_empty());
    }

    #[test]
    fn each_thing_has_its_lines() {
        let t = fight(&map());
        let s = seat(&t);
        let see = |me, what| said(menu(&s, me, what));
        assert_eq!(
            see(None, Under::Piece(1)),
            ["Sua peça", "Escolher", "Ver a ficha"]
        );
        // a de outro não tem a linha
        assert!(!see(None, Under::Piece(3)).contains(&"Ver a ficha".to_owned()));
        assert_eq!(
            see(Some(1), Under::Piece(3)),
            [
                "Desconhecido",
                "Seguir, dando a volta | 2,33 m",
                "Ir ao encontro, dando a volta | 2,33 m"
            ]
        );
        assert_eq!(
            see(Some(1), Under::Wall(1)),
            [
                "Porta aberta",
                "Fechar | 2 Ticks",
                "Fechar depressa | 1 Tick, faz barulho",
                "Golpear… x A peça não está no Tick do golpe"
            ]
        );
        assert_eq!(
            see(Some(1), Under::Wall(3)),
            [
                "Janela fechada",
                "Ir até lá e abrir | 2 Ticks ao chegar",
                "Ir até lá e forçar a fechadura | 10 Ticks ao chegar",
                "Ir até lá e passar pela janela | 2 Ticks ao chegar x Está fechada",
                "Golpear… x A peça não está no Tick do golpe"
            ]
        );
        let walk = [
            "Chão",
            "Andar até aqui | 2,05 m",
            "Pôr ponto de passagem | 2,05 m",
            "Virar para cá",
        ];
        assert_eq!(see(Some(1), floor(p(300, 300))), walk);
        // a porta fechada no meio: nem a ordem de andar sai, nem o ponto de passagem entra, e a linha diz por quê
        let barred = [
            "Chão".to_owned(),
            "Andar até aqui x Não há caminho até aí: escolha outro lugar.".to_owned(),
            format!("Pôr ponto de passagem x {}", crate::way::NO_WAY),
            "Virar para cá".to_owned(),
        ];
        let mut shut = t.clone();
        act(&mut shut, &door_intent(None, 1, Some(true), false));
        assert_eq!(
            said(menu(&seat(&shut), Some(1), floor(p(700, 200)))),
            barred
        );
        assert_eq!(see(Some(1), Under::Piece(1)), ["Sua peça", "Ver a ficha"]);
        // sem nada a fazer não há menu: o muro, a peça dos outros sem peça escolhida, e a que não se vê
        for (me, what) in [
            (Some(1), Under::Wall(0)),
            (Some(1), Under::Wall(2)),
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
            ["Sua peça", "Parar", "Ver a ficha"]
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

    /// O que o grupo sabe da tranca muda as linhas; a chave, só com a peça à porta.
    #[test]
    fn the_lock_shows_what_the_group_knows() {
        let mut t = fight(&map());
        act(&mut t, &door_intent(None, 1, Some(true), false));
        let set = |locked, key, told| Intent::AdjustDoor {
            wall: 1,
            make: centelha_grid::map::DoorMake {
                locked,
                key,
                ..centelha_grid::map::DoorMake::usual(centelha_grid::map::OpeningKind::Door)
            },
            left: None,
            told: Some(told),
        };
        let see = |t: &Table| said(menu(&seat(t), Some(1), Under::Wall(1)));
        let plain = see(&t);
        assert_eq!(
            plain[..3],
            [
                "Porta fechada",
                "Abrir | 2 Ticks",
                "Forçar a fechadura | 10 Ticks"
            ]
        );
        act(&mut t, &set(true, false, false));
        assert_eq!(see(&t), plain);
        act(&mut t, &set(true, false, true));
        assert_eq!(see(&t)[0], "Porta fechada · trancada");
        act(&mut t, &set(true, true, true));
        assert_eq!(see(&t)[2], "Destrancar | 2 Ticks");
        act(&mut t, &set(true, true, false));
        assert_eq!(see(&t)[2], "Trancar | 2 Ticks");
        // na quebrada não se bate
        let mut broken = t.clone();
        let mut hit = set(false, true, false);
        if let Intent::AdjustDoor { left, .. } = &mut hit {
            *left = Some(0);
        }
        act(&mut broken, &hit);
        let now = see(&broken);
        assert_eq!(now[0], "Porta quebrada");
        assert!(now.iter().all(|l| !l.starts_with("Golpear")));
        // de longe, a chave não aparece
        act(
            &mut t,
            &Intent::Reposition {
                piece: 1,
                to: p(200, 900),
            },
        );
        let far = see(&t);
        act(&mut t, &set(false, false, false));
        assert_eq!(see(&t), far);
        assert_eq!(
            far[2],
            "Ir até lá e forçar a fechadura | 10 Ticks ao chegar"
        );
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
                    // de longe, a mesa ainda guardaria a ordem pela janela fechada, e a tela já diz que ela está assim
                    let shut = l.refused.as_deref().is_some_and(|why| {
                        // e a ordem de andar sem caminho, que ela também guardaria
                        why == "Está fechada" || why.ends_with("escolha outro lugar.")
                    });
                    if shut && matches!(i, Intent::Order { .. }) {
                        continue;
                    }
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

    /// Um corredor de 1 m de largura, com uma porta no fim, e quem barra no meio: ninguém, uma peça à vista ou uma escondida.
    fn corridor(blocker: Option<bool>, fighting: bool) -> Table {
        let room = r#"{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":1000,
            "regioes":[{"tipo":"piso","pontos":[[0,0],[2000,0],[2000,1000],[0,1000]]}],"muros":[
            {"de":[1000,90],"ate":[1000,110],"espessura":10,"tapa":true},
            {"de":[1000,10],"ate":[1000,90],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},
            {"de":[0,110],"ate":[2000,110],"espessura":10,"tapa":true}],"beiras":[]}"#;
        let mut t = Table::open(room, Mode::Pgr, "[]").unwrap();
        let body = *fight(&map()).piece(1).unwrap();
        let put = |x, owner| centelha_grid::board::Piece {
            pos: p(x, 52),
            owner,
            side: u32::from(owner == centelha_grid::board::Owner::Master),
            ..body
        };
        let player = put(200, centelha_grid::board::Owner::Player(7));
        act(
            &mut t,
            &Intent::Place {
                piece: 1,
                body: player,
            },
        );
        let foe = put(600, centelha_grid::board::Owner::Master);
        match blocker {
            Some(true) => act(
                &mut t,
                &Intent::PlaceHidden {
                    piece: 3,
                    body: foe,
                },
            ),
            Some(false) => act(
                &mut t,
                &Intent::Place {
                    piece: 3,
                    body: foe,
                },
            ),
            None => {}
        }
        if fighting {
            act(
                &mut t,
                &Intent::Initiative {
                    rolls: vec![(1, 30, 6)],
                },
            );
        }
        t
    }

    /// A porta longe com o caminho tapado fala do caminho, e não do alcance, na prévia e na recusa do servidor. Com quem barra
    /// escondido, a tela é a mesma de sem ninguém.
    #[test]
    fn the_far_door_behind_someone_speaks_of_the_way() {
        let open = |t: &Table| {
            let m = menu(&seat(t), Some(1), Under::Wall(1)).unwrap();
            m.lines
                .into_iter()
                .find(|l| l.text.contains("brir"))
                .unwrap()
        };
        let (shown, hidden, none) = (Some(false), Some(true), None);
        let why = open(&corridor(shown, true)).refused;
        assert_eq!(
            why.as_deref(),
            Some("Não há caminho até a porta, pelo que você vê")
        );
        assert_eq!(open(&corridor(none, true)).refused, None);
        assert_eq!(open(&corridor(hidden, true)), open(&corridor(none, true)));
        // fora da luta a peça não vai até a porta: falta é chegar perto
        let calm = corridor(shown, false);
        assert_eq!(
            open(&calm).refused.as_deref(),
            Some("A peça não alcança a porta")
        );

        let far = centelha_grid::board::Refusal::Reach.to_string();
        let ask = |t: &Table| {
            let s = seat(t);
            s.refusal(&s.door(1, 1).unwrap(), &far)
        };
        assert_eq!(
            ask(&corridor(shown, true)),
            "não há caminho até a porta, pelo que você vê"
        );
        assert_eq!(ask(&corridor(hidden, true)), ask(&corridor(none, true)));
        assert_eq!(ask(&calm), far);
        let s = seat(&corridor(shown, true));
        assert_eq!(
            s.refusal(&s.door(1, 1).unwrap(), "outra coisa"),
            "outra coisa"
        );

        // no Mestre, a frase é a dele
        let t = corridor(shown, true);
        let door = door_intent(Some(1), 1, Some(true), false);
        assert_eq!(
            t.tell(&door, None),
            ("Não há caminho livre até a porta".to_owned(), false)
        );
        let text = crate::combat::intent_text(&door).unwrap();
        assert_eq!(
            t.refused(&text, &far),
            "Recusado: não há caminho livre até a porta."
        );
    }

    /// "Outra coisa…" na própria peça é dela, sem a escolher antes; em qualquer outro lugar, da escolhida.
    #[test]
    fn the_other_thing_is_asked_by_the_own_piece() {
        let s = seat(&fight(&map()));
        assert!(s.is_mine(1) && !s.is_mine(3));
        for (chosen, on, who) in [
            (None, Some(1), Some(1)),
            (Some(1), Some(3), Some(1)),
            (Some(1), None, Some(1)),
            (None, Some(3), None),
            (Some(3), None, None),
            (None, None, None),
        ] {
            assert_eq!(s.asker(chosen, on), who, "{chosen:?} {on:?}");
        }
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

    /// A peça 1 no chão. Com `under`, a 3 fica em cima dela; com `calm`, a 1 está fora da luta.
    fn fell(t: &mut Table, (under, calm): (bool, bool)) {
        if calm {
            let body = *t.piece(1).unwrap();
            act(t, &Intent::Remove { piece: 1 });
            act(t, &Intent::Place { piece: 1, body });
        }
        act(t, &Intent::Down { piece: 1 });
        if under {
            let to = t.piece(1).unwrap().pos;
            act(t, &Intent::Reposition { piece: 3, to });
        }
    }

    /// Quem joga se levanta pela própria peça: o preço na luta, e o lugar, se há alguém à vista em cima. A de outro, não, nem a
    /// desmaiada.
    #[test]
    fn my_fallen_piece_stands_up() {
        let on = |t: &Table, id| said(menu(&seat(t), Some(1), Under::Piece(id)));
        assert_eq!(on(&fight(&map()), 1), ["Sua peça", "Ver a ficha"]);
        for (how, want) in [
            ((false, false), "Levantar-se | 3 Ticks"),
            ((true, false), "Levantar-se ao lado | 3 Ticks"),
            ((false, true), "Levantar-se"),
        ] {
            let mut t = fight(&map());
            fell(&mut t, how);
            assert_eq!(on(&t, 1)[1..], [want, "Ver a ficha"]);
        }
        // fora da luta, vale na hora
        let mut t = fight(&map());
        fell(&mut t, (true, true));
        let from = t.piece(1).unwrap().pos;
        let line = menu(&seat(&t), Some(1), Under::Piece(1)).unwrap();
        let line = line.lines[0].clone();
        assert_eq!((&line.price, &line.refused), (&None, &None));
        let Does::Ask(i) = line.does.clone() else {
            panic!("{line:?}")
        };
        let how = Rise::Action;
        assert_eq!(i, Intent::Stand { piece: 1, how });
        act(&mut t, &i);
        let to = t.piece(1).unwrap().pos;
        assert!(to.x() < from.x() && to.y() == from.y());
        assert_eq!(line.text, "Levantar-se ao lado");
        // cercada de degraus altos demais, a mesa recusa; a linha não sabe do chão, e segue acesa
        let step = |z: i32| {
            let pit = format!(
                r#""regioes":[{{"tipo":"piso","altura":{z},"pontos":[[0,0],[1000,0],[1000,1000],[0,1000]]}},{{"tipo":"piso","altura":0,"pontos":[[{},{}],[{},{}],[{},{}],[{},{}]]}}],"#,
                from.x() - 27,
                from.y() - 27,
                from.x() + 27,
                from.y() - 27,
                from.x() + 27,
                from.y() + 27,
                from.x() - 27,
                from.y() + 27,
            );
            let m = map();
            let start = m.find(r#""regioes":["#).unwrap();
            let end = start + m[start..].find(r#"]}],"#).unwrap() + 4;
            let mut t = fresh(&format!("{}{pit}{}", &m[..start], &m[end..]));
            fell(&mut t, (true, true));
            t
        };
        let (flat, deep) = (step(0), step(300));
        let now = Intent::Stand { piece: 1, how };
        assert!(flat.preview(&now).is_ok() && deep.preview(&now).is_err());
        assert_eq!(on(&deep, 1), on(&flat, 1));
        assert_eq!(on(&deep, 1)[1..], ["Levantar-se ao lado", "Ver a ficha"]);
        // a de outro, só o que já havia
        let mut t = fight(&map());
        act(&mut t, &Intent::Down { piece: 3 });
        assert!(!on(&t, 3).iter().any(|l| l.contains("Levantar")));
        // desmaiada, a linha diz por que não, e o relógio não a dá por livre
        let mut t = fight(&map());
        let hp = Some(Wounds::new(10, 0, 12, 0).unwrap());
        act(&mut t, &Intent::AdjustHp { piece: 1, hp });
        let s = seat(&t);
        assert_eq!((s.posture(1), s.posture(2)), ("desmaiada", ""));
        assert!(s.is_faint(1) && !s.is_faint(2) && !s.is_faint(99));
        assert_eq!(
            on(&t, 1)[1..],
            [
                "Levantar-se | 3 Ticks x A peça está desmaiada",
                "Ver a ficha"
            ]
        );
        let walk = said(menu(&s, Some(1), floor(p(300, 420))));
        assert!(walk[1].ends_with(" x A peça está desmaiada"), "{walk:?}");
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(128))]

        /// Dois mundos: no segundo a porta secreta é muro, ou há peças escondidas, com ordem ou não. Com a mesma vista, o menu
        /// de tudo o que há na tela é igual, linha a linha, com o preço e a recusa.
        #[test]
        fn the_menu_in_two_worlds(
            wall in any::<bool>(),
            shut in any::<bool>(),
            made in (any::<bool>(), 0..6_usize, 1..25_u32),
            hidden in prop::collection::vec((30..970_i32, 30..970_i32, any::<bool>()), 0..5),
            near in prop::collection::vec((-120..120_i32, -120..120_i32), 0..4),
            down in prop::option::of((any::<bool>(), any::<bool>())),
            target in (30..470_i32, 30..970_i32),
        ) {
            let mut a = fresh(&map());
            let mut b = fresh(&if wall { walled() } else { map() });
            // no chão, com escondidas em volta: o lugar de se levantar não muda por causa delas
            let mut hidden = hidden;
            if let Some(how) = down {
                fell(&mut a, how);
                fell(&mut b, how);
                let at = a.piece(1).unwrap().pos;
                hidden.extend(near.iter().map(|&(x, y)| (at.x() + x, at.y() + y, false)));
            }
            if shut {
                for t in [&mut a, &mut b] {
                    act(t, &door_intent(None, 1, Some(true), false));
                }
            }
            // a tranca que o grupo não descobriu, o material e a Vida não mudam linha nenhuma
            if shut {
                let (locked, material, left) = made;
                for (t, locked, m, left) in [(&mut a, false, 0, 1), (&mut b, locked, material, left)] {
                    let make = centelha_grid::map::DoorMake {
                        material: crate::breach::MATERIALS[m].0,
                        own: Some(centelha_grid::map::Toughness { absorption: left, life: 30 }),
                        locked,
                        key: false,
                    };
                    act(t, &Intent::AdjustDoor { wall: 1, make, left: Some(left), told: None });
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

    /// O mapa com a janela 4 aberta, o peitoril em `sill` e o chão do lado de lá em `z`.
    fn beyond(sill: i32, z: i32) -> String {
        let was = r#""tipo":"janela","estado":"fechada","#;
        let m = map().replace(
            was,
            &format!(r#""tipo":"janela","estado":"aberta","base":{sill},"#),
        );
        let low = format!(
            r#""regioes":[{{"tipo":"piso","altura":{z},"pontos":[[506,0],[1000,0],[1000,1000],[506,1000]]}},"#
        );
        // o último nível é o que vale
        let m = m.replacen(r#""regioes":["#, r#""regioes":[@"#, 1);
        let at = m.find("[@").unwrap();
        let first = m[at + 2..].find("]]},").unwrap() + at + 6;
        let low = low.trim_start_matches(r#""regioes":["#);
        format!("{}[{}{low}{}", &m[..at], &m[at + 2..first], &m[first..])
    }

    /// A luta com a peça 1 em `at`, e a 3 em `foe`.
    fn by_the_window(map: &str, at: Point, foe: Point) -> Table {
        let mut t = fresh(map);
        for (piece, to) in [(3, foe), (2, p(100, 100)), (1, at)] {
            act(&mut t, &Intent::Reposition { piece, to });
        }
        t
    }

    fn window(t: &Table) -> Line {
        let m = menu(&seat(t), Some(1), Under::Wall(3)).unwrap();
        assert_eq!(m.title, "Janela aberta");
        // na luta, fecha-se também depressa, como a porta
        let shuts: Vec<_> = m
            .lines
            .iter()
            .filter(|l| l.text.contains("echar"))
            .collect();
        assert_eq!(shuts.len(), 1 + usize::from(seat(t).fights(1)));
        assert_eq!(m.lines.len(), shuts.len() + 2);
        m.lines[shuts.len()].clone()
    }

    const NEAR: (i32, i32) = (450, 850);
    const FAR: (i32, i32) = (700, 200);

    #[test]
    fn passing_through_the_window() {
        let (near, far) = (p(NEAR.0, NEAR.1), p(FAR.0, FAR.1));
        // sem queda, um clique
        let flat = by_the_window(&beyond(0, 0), near, far);
        let l = window(&flat);
        assert_eq!(
            (l.text.as_str(), l.price.as_deref(), &l.refused),
            ("Passar pela janela", Some("2 Ticks"), &None)
        );
        let Does::Ask(Intent::Order { piece: 1, order }) = l.does else {
            panic!("{l:?}")
        };
        assert!(
            matches!(&order, centelha_grid::tick::Order::Use { wall: 3, path, .. } if path.is_empty())
        );
        // de longe, vai até lá; e o que há lá é visto de onde a peça vai passar
        let l = window(&by_the_window(&beyond(0, 0), p(300, 850), far));
        assert_eq!(l.text, "Ir até lá e passar pela janela");
        assert!(matches!(l.does, Does::Ask(_)));
        // alta demais: apagada, também de longe
        for at in [near, p(300, 850)] {
            let l = window(&by_the_window(&beyond(120, 0), at, far));
            assert_eq!(
                l.refused.as_deref(),
                Some("É alta demais: passar por ela é Escalar")
            );
        }
        // a queda que um companheiro vê lá embaixo pede confirmação, com a altura
        let mut low = by_the_window(&beyond(0, -250), near, far);
        assert_eq!(asked(&low), crate::window::UNSEEN);
        act(
            &mut low,
            &Intent::Reposition {
                piece: 2,
                to: p(800, 850),
            },
        );
        assert_eq!(asked(&low), "Do outro lado há uma queda de 2,50 m.");
        // a peça à vista no lugar de chegada barra, com a frase dela
        let l = window(&by_the_window(&beyond(0, 0), near, p(560, 850)));
        assert_eq!(l.refused.as_deref(), Some("O lugar tem muro ou peça"));
        // fora da luta, de onde alcança, passa na hora; de longe, não
        let calm = |at| {
            let mut t = Table::open(&beyond(0, 0), Mode::Pgr, "[]").unwrap();
            let like = fight(&map());
            let body = centelha_grid::board::Piece {
                pos: at,
                ..*like.piece(1).unwrap()
            };
            act(&mut t, &Intent::Place { piece: 1, body });
            window(&t)
        };
        let l = calm(near);
        assert_eq!((l.price, l.refused), (None, None));
        assert!(matches!(l.does, Does::Ask(Intent::Door { .. })));
        assert_eq!(
            calm(p(300, 850)).refused.as_deref(),
            Some("A peça não alcança a janela")
        );
    }

    /// O aviso da pergunta, que não abre em cima do que gasta e manda a mesma intenção.
    fn asked(t: &Table) -> String {
        let l = window(t);
        assert_eq!((l.price.as_deref(), &l.refused), (Some("2 Ticks"), &None));
        let Does::Sure(intent, warning) = l.does else {
            panic!("{l:?}")
        };
        let (m, what) = crate::window::sure(intent.clone(), warning);
        assert_eq!(what, "Passar pela janela");
        assert_eq!(
            (m.lines[0].does.clone(), &m.lines[0].price),
            (Does::Stay, &None)
        );
        assert_eq!(m.lines[1].does, Does::Ask(intent));
        assert_eq!(m.lines[1].price.as_deref(), Some("2 Ticks"));
        m.title
    }

    /// De onde a peça 1 passaria, o grupo não vê o chão do outro lado.
    fn blind(s: &Seat) -> bool {
        let (scene, ids) = s.scene(&[]);
        let me = ids.iter().position(|&n| n == 1).unwrap();
        let ground = (&crate::board::Board::new(&scene), &scene);
        let (_, from) = crate::window::pass((s.board(), s.map()), ground, (me, 1), 3).unwrap();
        let ahead = window_ahead(&s.view, s.map(), (1, from), 3);
        !matches!(
            ahead,
            Ok(Landing::Level | Landing::Falls(_)) | Err(centelha_grid::board::Refusal::Climb(_))
        )
    }

    /// De onde não se vê o chão de lá, a linha é a mesma com ele no nível, embaixo ou no alto demais para subir. A prévia, com o
    /// mapa inteiro, sabe da subida, e fora da luta, da queda: a tela não o diz.
    #[test]
    fn the_floor_out_of_sight_is_not_told() {
        let world = |z| by_the_window(&beyond(0, z), p(300, 300), p(FAR.0, FAR.1));
        let (flat, deep, high) = (world(0), world(-250), world(110));
        for t in [&flat, &deep, &high] {
            assert!(blind(&seat(t)));
            assert_eq!(window(t), window(&flat));
        }
        let l = window(&flat);
        assert_eq!(
            (l.text.as_str(), l.price.as_deref(), &l.refused),
            (
                "Ir até lá e passar pela janela",
                Some("2 Ticks ao chegar"),
                &None
            )
        );
        let Does::Sure(i, said) = l.does else {
            panic!("{l:?}")
        };
        assert_eq!(said, crate::window::UNSEEN);
        assert!(seat(&flat).preview(&i).is_ok() && seat(&high).preview(&i).is_err());
        let calm = |z| {
            let mut t = by_the_window(&beyond(0, z), p(NEAR.0, NEAR.1), p(FAR.0, FAR.1));
            let body = *t.piece(1).unwrap();
            act(&mut t, &Intent::Remove { piece: 1 });
            act(&mut t, &Intent::Place { piece: 1, body });
            let l = window(&t);
            assert_eq!((&l.refused, &l.price), (&None, &None));
            let Does::Sure(i, _) = &l.does else {
                panic!("{l:?}")
            };
            assert!(seat(&t).preview(i).is_err());
            l
        };
        assert_eq!(calm(-250), calm(-400));
    }

    /// A peça à vista no lugar de chegada barra igual, seja qual for a altura do chão de lá, que ninguém do grupo vê. Com ele à
    /// vista, a recusa é a da subida.
    #[test]
    fn who_stands_beyond_bars_at_any_height() {
        let world = |z, at: (i32, i32), foe: (i32, i32), calm| {
            let mut t = by_the_window(&beyond(0, z), p(at.0, at.1), p(foe.0, foe.1));
            if calm {
                let body = *t.piece(1).unwrap();
                act(&mut t, &Intent::Remove { piece: 1 });
                act(&mut t, &Intent::Place { piece: 1, body });
            }
            t
        };
        for (calm, why) in [
            (false, "O lugar tem muro ou peça"),
            (true, "O caminho bate num muro ou numa peça"),
        ] {
            let there = |z| world(z, (425, 737), (560, 834), calm);
            let flat = there(0);
            assert_eq!(window(&flat).refused.as_deref(), Some(why));
            for z in [0, 49, 50, 51, 119] {
                let t = there(z);
                assert!(blind(&seat(&t)));
                assert_eq!(seat(&t).view.pieces.len(), 3, "{z}");
                assert_eq!(window(&t), window(&flat), "{z}");
            }
            let seen = world(119, NEAR, FAR, calm);
            assert!(!blind(&seat(&seen)));
            let l = window(&seen);
            assert_eq!(
                l.refused.as_deref(),
                Some("O caminho não sobe ou não desce ali")
            );
            assert!(matches!(l.does, Does::Ask(_)));
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(128))]

        /// Dois mundos que só diferem na altura do chão do outro lado da janela, que ninguém do grupo vê: o menu dela é o mesmo,
        /// com o preço, o aviso e a pergunta, dentro e fora da luta. A mesa, com o mapa inteiro, responde diferente.
        #[test]
        fn the_unseen_floor_beyond_the_window(
            (za, zb) in (-600..120_i32, -600..120_i32),
            sill in 0..=100_i32,
            at in (250..445_i32, 200..880_i32),
            foe in (560..700_i32, 700..950_i32),
            ahead in any::<bool>(),
            calm in any::<bool>(),
            down in prop::option::of(any::<bool>()),
        ) {
            // em metade dos casos, a peça alcança a janela de viés, sem ver o chão de lá; a inimiga está no lugar de chegada ou
            // perto dele; e um dos dois chãos é alto demais para subir
            let (za, zb, at, foe) = if ahead {
                let foe = (531 + foe.0 % 45, 830 + foe.1 % 41 - 20);
                (za.rem_euclid(51), 51 + zb.rem_euclid(69), (400 + at.0 % 45, 700 + at.1 % 60), foe)
            } else {
                (za, zb, at, foe)
            };
            let world = |z| {
                let mut t = by_the_window(&beyond(sill, z), p(at.0, at.1), p(foe.0, foe.1));
                if calm {
                    act(&mut t, &Intent::Remove { piece: 1 });
                    let body = *fight(&map()).piece(1).unwrap();
                    let body = centelha_grid::board::Piece { pos: p(at.0, at.1), ..body };
                    act(&mut t, &Intent::Place { piece: 1, body });
                }
                if let Some(under) = down {
                    fell(&mut t, (under, false));
                }
                t
            };
            let (a, b) = (world(za), world(zb));
            let (a, b) = (seat(&a), seat(&b));
            prop_assume!(a.view == b.view);
            prop_assume!(blind(&a) && blind(&b));
            prop_assert_eq!(menu(&a, Some(1), Under::Wall(3)), menu(&b, Some(1), Under::Wall(3)));
            prop_assert_eq!(menu(&a, Some(1), Under::Piece(1)), menu(&b, Some(1), Under::Piece(1)));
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
