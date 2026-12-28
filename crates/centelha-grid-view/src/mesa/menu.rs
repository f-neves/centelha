//! O menu do Mestre: o que a peça escolhida faz com o que está sob o ponteiro, e a parte dele, que vale na hora e não
//! gasta Tick.

use centelha_grid::Dir;
use centelha_grid::board::view::{Audience, seen};
use centelha_grid::board::{Intent, Owner, window_ahead};
use centelha_grid::map::DoorState;

use super::{
    Table, ally_intent, door_intent, floor_intent, free_move, give_up_intent, hide_intent,
    show_intent, unally_intent,
};
use crate::combat::capital;
use crate::menu::{Does, Ground, Line, Menu, Under, door_text, door_uses, opening_title};
use crate::orders::{Aim, aim, stop_intent};

impl Table {
    /// O menu do que está sob o ponteiro. `chosen` é a peça escolhida: o lugar dela na cena e o número. Nada, se não há o
    /// que fazer ali.
    pub fn menu(&self, ground: Ground, chosen: Option<(usize, u32)>, under: Under) -> Option<Menu> {
        match under {
            Under::Piece(id) => self.piece_menu(chosen.map(|(_, me)| me), id),
            Under::Wall(wall) => self.wall_menu(ground, chosen, wall),
            Under::Floor { at, stop, pass } => {
                let (_, me) = chosen?;
                let mut lines = Vec::new();
                let walk =
                    stop.and_then(|r| Some((floor_intent(self, me, &r.points, false)?, r.cost)));
                lines.extend(walk.map(|(i, cost)| self.menu_line("Andar até aqui", i, cost)));
                lines.extend(Line::way_point(at, pass));
                let from = self.piece(me)?.pos;
                let face = Dir::between(from, at).ok();
                let face = face.map(|facing| Intent::Face { piece: me, facing });
                lines.extend(face.map(|i| self.menu_line("Virar para cá", i, None)));
                let put = free_move(self, me, at);
                lines.extend(put.map(|i| self.by_master("Pôr aqui, sem andar", i)));
                Menu::new("Chão".to_owned(), lines)
            }
        }
    }

    fn menu_line(&self, text: &str, i: Intent, cost: Option<u64>) -> Line {
        let told = self.tell(&i, cost);
        Line::ask(text, i, told, cost)
    }

    /// A linha da parte do Mestre.
    fn by_master(&self, text: &str, i: Intent) -> Line {
        self.menu_line(text, i, None).by_master()
    }

    fn wall_menu(&self, ground: Ground, chosen: Option<(usize, u32)>, wall: usize) -> Option<Menu> {
        let (board, map) = (self.board(), self.map());
        let mut title = opening_title(board, map, wall)?;
        let door = board.doors().get(wall)?;
        let open = door.state == DoorState::Open;
        let secret = map
            .openings()
            .iter()
            .any(|o| o.wall() == wall && o.secret());
        let unknown = secret && !door.revealed;
        if unknown {
            title.push_str(" · secreta");
        }
        let mut lines = Vec::new();
        // a peça de jogador não usa a porta que o grupo não conhece
        let players = |id| self.piece(id).is_some_and(|p| p.owner != Owner::Master);
        if let Some(who) = chosen.filter(|&(_, id)| !(unknown && players(id))) {
            let plain = door_intent(Some(who.1), wall, Some(open), false);
            for i in door_uses((board, map), ground, who, wall, Some(plain)) {
                lines.extend(door_text(&i).map(|t| self.menu_line(t, i.clone(), None)));
            }
            if let Some((i, from)) = crate::window::pass((board, map), ground, who, wall) {
                let ahead = window_ahead(board, map, (who.1, from), wall);
                let told = (self.tell(&i, None), self.preview(&i).err());
                let line = crate::window::line(board, wall, i, ahead, told);
                lines.extend(line);
            }
        }
        let now = if open { "Fechar agora" } else { "Abrir agora" };
        lines.push(self.by_master(now, door_intent(None, wall, Some(open), false)));
        if unknown {
            let reveal = door_intent(None, wall, Some(open), true);
            lines.push(self.by_master("Revelar aos jogadores", reveal));
        }
        Menu::new(title, lines)
    }

    fn piece_menu(&self, me: Option<u32>, id: u32) -> Option<Menu> {
        let body = self.piece(id)?;
        let board = self.board();
        let mut lines = Vec::new();
        if me != Some(id) {
            lines.push(Line::here("Escolher", Does::Choose(id)));
        }
        for (text, how) in [("Seguir", Aim::Follow), ("Ir ao encontro", Aim::Approach)] {
            let order = me.and_then(|me| aim(board, me, id, how));
            lines.extend(order.map(|i| self.menu_line(text, i, None)));
        }
        let stop = stop_intent(board, id);
        let (ordered, acting) = (stop.is_some(), board.clock().action(id).is_some());
        lines.extend(stop.map(|i| self.menu_line("Parar", i, None)));
        if acting {
            lines.push(self.menu_line("Desistir da ação", give_up_intent(id), None));
        }
        if ordered || acting {
            let done = Intent::Complete { piece: id };
            lines.push(self.by_master("Completar a ação", done));
        }
        if body.owner == Owner::Master {
            if self.hidden(id) {
                lines.push(self.by_master("Mostrar", show_intent(id)));
            } else {
                // a marca é de quem o grupo está vendo
                if seen(board, self.map(), Audience::Players).contains(&id) {
                    let hide = hide_intent(id, true);
                    lines.push(self.by_master("Esconder, com a marca de onde estava", hide));
                }
                lines.push(self.by_master("Esconder sem rastro", hide_intent(id, false)));
            }
            lines.push(if self.ally(id).is_some() {
                self.by_master("Desaliar", unally_intent(id))
            } else {
                self.by_master("Aliar", ally_intent(id, false))
            });
        }
        let mut title = capital(&self.who(id));
        if self.hidden(id) {
            title.push_str(" · escondida");
        }
        Menu::new(title, lines)
    }
}

#[cfg(test)]
mod tests {
    use centelha_grid::clock::Mode;
    use centelha_grid::tick::Order;

    use super::super::tests::{log_through, map};
    use super::*;

    fn at(step: usize) -> Table {
        Table::open(&map(), Mode::Pgr, &log_through(step)).unwrap()
    }

    fn act(t: &mut Table, i: &Intent) {
        let events = t.preview(i).unwrap();
        t.take(&events).unwrap();
    }

    fn menu(t: &Table, me: Option<u32>, under: Under) -> Option<Menu> {
        let (scene, ids) = crate::mesa::scene_of(t, &[], &mut Default::default());
        let tiles = crate::board::Board::new(&scene);
        let me = me.map(|id| (ids.iter().position(|&n| n == id).unwrap(), id));
        t.menu((&tiles, &scene), me, under)
    }

    /// O título e as linhas em texto: "texto | preço", a recusa depois de um "x", e um "*" na parte do Mestre.
    fn said(m: Option<Menu>) -> Vec<String> {
        let Some(m) = m else { return Vec::new() };
        let line = |l: Line| {
            let star = if l.master { "*" } else { "" };
            let price = l.price.map(|p| format!(" | {p}")).unwrap_or_default();
            let why = l.refused.map(|w| format!(" x {w}")).unwrap_or_default();
            format!("{star}{}{price}{why}", l.text)
        };
        std::iter::once(m.title)
            .chain(m.lines.into_iter().map(line))
            .collect()
    }

    fn ask(m: Option<Menu>, text: &str) -> Intent {
        let line = m.unwrap().lines.into_iter().find(|l| l.text == text);
        match line.unwrap().does {
            Does::Ask(i) => i,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_door_has_the_piece_first_and_then_the_master() {
        let t = at(14);
        let door = |me, wall| said(menu(&t, me, Under::Wall(wall)));
        assert_eq!(door(None, 1), ["Porta aberta", "*Fechar agora"]);
        assert_eq!(
            door(Some(1), 1),
            [
                "Porta aberta",
                "Fechar | 2 Ticks",
                "Fechar depressa | 1 Tick, faz barulho",
                "*Fechar agora"
            ]
        );
        assert_eq!(
            door(Some(3), 1),
            [
                "Porta aberta",
                "Ir até lá e fechar | 2 Ticks ao chegar",
                "Ir até lá e fechar depressa | 1 Tick ao chegar, faz barulho",
                "*Fechar agora"
            ]
        );
        // depressa é o mesmo gesto do Shift, pelo mesmo caminho
        let (scene, ids) = crate::mesa::scene_of(&t, &[], &mut Default::default());
        let tiles = crate::board::Board::new(&scene);
        let who = (ids.iter().position(|&n| n == 3).unwrap(), 3);
        let state = (t.board(), t.map());
        let shift = crate::orders::use_door(state, (&tiles, &scene), who, 1, true).unwrap();
        let fast = menu(&t, Some(3), Under::Wall(1));
        assert_eq!(ask(fast, "Ir até lá e fechar depressa"), shift);
        // a secreta: a peça de jogador não a usa, a do Mestre sim
        assert_eq!(
            door(Some(1), 2),
            [
                "Porta aberta · secreta",
                "*Fechar agora",
                "*Revelar aos jogadores"
            ]
        );
        assert_eq!(door(Some(3), 2).len(), 5);
        assert_eq!(
            door(Some(1), 4),
            [
                "Janela fechada",
                "Ir até lá e abrir | 2 Ticks ao chegar",
                "Ir até lá e passar pela janela | 2 Ticks ao chegar x Está fechada",
                "*Abrir agora"
            ]
        );
        for wall in [0, 3, 5, 99] {
            assert_eq!(menu(&t, Some(1), Under::Wall(wall)), None);
        }
        // revelada, é porta comum, e a peça de jogador a usa
        let mut t = t;
        let reveal = ask(menu(&t, None, Under::Wall(2)), "Revelar aos jogadores");
        act(&mut t, &reveal);
        let now = said(menu(&t, Some(1), Under::Wall(2)));
        assert_eq!(now[0], "Porta aberta");
        assert_eq!((now.len(), now[3].as_str()), (4, "*Fechar agora"));
        // a mão do Mestre não leva peça, e a porta fechada só tem um jeito de abrir
        let shut = ask(menu(&t, Some(1), Under::Wall(1)), "Fechar agora");
        assert_eq!(shut, door_intent(None, 1, Some(true), false));
        act(&mut t, &shut);
        assert_eq!(
            said(menu(&t, Some(1), Under::Wall(1))),
            ["Porta fechada", "Abrir | 2 Ticks", "*Abrir agora"]
        );
        // fora da luta, o gesto de sempre, sem preço
        assert_eq!(
            said(menu(&at(12), Some(1), Under::Wall(1))),
            ["Porta aberta", "Fechar", "*Fechar agora"]
        );
    }

    /// No modo livre nada gasta Tick: ficam só as linhas que valem na hora.
    #[test]
    fn the_free_mode_keeps_only_what_the_master_does_at_once() {
        let t = at(14);
        let free = |me, under| said(menu(&t, me, under).and_then(Menu::at_once));
        assert_eq!(
            free(Some(1), Under::Wall(1)),
            ["Porta aberta", "*Fechar agora"]
        );
        let floor = Under::Floor {
            at: centelha_grid::Point::new(300, 420).unwrap(),
            stop: None,
            pass: None,
        };
        assert_eq!(free(Some(1), floor), ["Chão", "*Pôr aqui, sem andar"]);
        assert!(
            free(Some(1), Under::Piece(3))[1..]
                .iter()
                .all(|l| l.starts_with('*'))
        );
        // a peça de jogador sem ordem não tem o que se faça na hora
        assert_eq!(free(Some(3), Under::Piece(1)), [""; 0]);
    }

    #[test]
    fn the_piece_has_what_the_chosen_one_does_and_what_the_master_does() {
        let mut t = at(14);
        let on = |t: &Table, me, id| said(menu(t, me, Under::Piece(id)));
        assert_eq!(on(&t, None, 1), ["A peça 1", "Escolher"]);
        assert_eq!(on(&t, Some(1), 1), [""; 0]);
        assert_eq!(on(&t, None, 99), [""; 0]);
        let hides = [
            "*Esconder, com a marca de onde estava",
            "*Esconder sem rastro",
        ];
        assert_eq!(
            on(&t, Some(1), 3),
            [
                "A peça 3",
                "Escolher",
                "Seguir",
                "Ir ao encontro",
                hides[0],
                hides[1],
                "*Aliar"
            ]
        );
        assert_eq!(
            on(&t, Some(3), 3),
            ["A peça 3", hides[0], hides[1], "*Aliar"]
        );
        // com nome, o título é ele
        let mut named = t.clone();
        named.people_mut().named(3, "Lobo");
        assert_eq!(on(&named, None, 3)[0], "Lobo");
        // fora da luta não há ordem com alvo
        assert_eq!(on(&at(12), Some(1), 2), ["A peça 2", "Escolher"]);
        // seguir dá a ordem, que se para e se completa
        let follow = ask(menu(&t, Some(1), Under::Piece(3)), "Seguir");
        let Intent::Order { piece: 1, order } = &follow else {
            panic!("{follow:?}")
        };
        assert_eq!(
            order,
            &Order::Follow {
                target: 3,
                speed: 250
            }
        );
        let meet = ask(menu(&t, Some(1), Under::Piece(3)), "Ir ao encontro");
        let meet_order = Order::Approach {
            target: 3,
            speed: 250,
            jump: false,
        };
        assert_eq!(
            meet,
            Intent::Order {
                piece: 1,
                order: meet_order
            }
        );
        act(&mut t, &follow);
        assert_eq!(
            on(&t, Some(1), 1),
            ["A peça 1", "Parar", "*Completar a ação"]
        );
        let stop = ask(menu(&t, None, Under::Piece(1)), "Parar");
        act(&mut t, &stop);
        assert_eq!(on(&t, Some(1), 1), [""; 0]);
        // a ação em curso
        let shut = ask(menu(&t, Some(1), Under::Wall(1)), "Fechar");
        act(&mut t, &shut);
        assert_eq!(
            on(&t, Some(1), 1),
            ["A peça 1", "Desistir da ação", "*Completar a ação"]
        );
        let done = ask(menu(&t, None, Under::Piece(1)), "Completar a ação");
        assert_eq!(done, Intent::Complete { piece: 1 });
        // esconder e mostrar, aliar e desaliar
        let mut t = at(14);
        for (text, i) in [
            (&hides[0][1..], hide_intent(3, true)),
            (&hides[1][1..], hide_intent(3, false)),
            ("Aliar", ally_intent(3, false)),
        ] {
            assert_eq!(ask(menu(&t, None, Under::Piece(3)), text), i);
        }
        act(&mut t, &ally_intent(3, false));
        assert_eq!(on(&t, Some(3), 3)[3], "*Desaliar");
        let mut t = at(14);
        act(&mut t, &hide_intent(3, false));
        assert_eq!(
            on(&t, None, 3),
            ["A peça 3 · escondida", "Escolher", "*Mostrar", "*Aliar"]
        );
        // fora da vista do grupo, não há marca a deixar
        act(&mut t, &show_intent(3));
        act(&mut t, &door_intent(None, 1, Some(true), false));
        act(&mut t, &door_intent(None, 2, Some(true), false));
        let gone = on(&t, None, 3);
        assert_eq!(gone, ["A peça 3", "Escolher", hides[1], "*Aliar"]);
    }

    #[test]
    fn the_floor_walks_turns_and_puts() {
        let t = at(14);
        let p = |x, y| centelha_grid::Point::new(x, y).unwrap();
        let from = t.piece(1).unwrap().pos;
        let to = p(from.x() - 100, from.y());
        let (scene, ids) = crate::mesa::scene_of(&t, &[], &mut Default::default());
        let tiles = crate::board::Board::new(&scene);
        let me = ids.iter().position(|&n| n == 1).unwrap();
        let way = |at, stop| tiles.route_on(&scene, me, &[], at, stop).unwrap();
        let floor = |at, stop, pass| Under::Floor { at, stop, pass };
        let (there, by) = (way(to, true), way(to, false));
        let m = menu(&t, Some(1), floor(to, Some(&there), Some(&by)));
        assert_eq!(
            said(m.clone()),
            [
                "Chão",
                "Andar até aqui | 1,00 m",
                "Pôr ponto de passagem | 1,00 m",
                "Virar para cá",
                "*Pôr aqui, sem andar"
            ]
        );
        assert_eq!(m.as_ref().unwrap().lines[1].does, Does::WayPoint(to));
        let walk = floor_intent(&t, 1, &there.points, false).unwrap();
        assert_eq!(ask(m.clone(), "Andar até aqui"), walk);
        let facing = Dir::new(-1, 0).unwrap();
        assert_eq!(
            ask(m.clone(), "Virar para cá"),
            Intent::Face { piece: 1, facing }
        );
        assert_eq!(
            ask(m, "Pôr aqui, sem andar"),
            super::super::reposition_intent(1, to)
        );
        // sem peça, nada; no lugar dela, também
        assert_eq!(menu(&t, None, floor(to, None, None)), None);
        let mut still = there.clone();
        still.points.truncate(1);
        assert_eq!(
            menu(&t, Some(1), floor(from, Some(&still), Some(&still))),
            None
        );
        // o caminho com pontos demais
        let mut long = by.clone();
        long.points = vec![to; centelha_grid::board::ROUTE_MAX + 1];
        let long = said(menu(&t, Some(1), floor(to, None, Some(&long))));
        let why = format!("Pôr ponto de passagem x {}", crate::way::TOO_LONG);
        assert_eq!(long[1], why);
        // em cima de outra peça, o motor diz por que não dá
        let on = t.piece(2).unwrap().pos;
        let put = said(menu(&t, Some(1), floor(on, None, None)));
        assert_eq!(put.len(), 3);
        assert!(put[2].starts_with("*Pôr aqui, sem andar x "), "{put:?}");
    }
}
