//! O menu do Mestre: o que a peça escolhida faz com o que está sob o ponteiro, e a parte dele, que vale na hora e não
//! gasta Tick.

use centelha_grid::board::view::{Audience, seen};
use centelha_grid::board::{EventKind, Intent, Owner, Piece, Rise, window_ahead};
use centelha_grid::clock::ActionKind;
use centelha_grid::map::DoorState;
use centelha_grid::timing::TimingPhase;
use centelha_grid::{Dir, Point};

use super::{
    Table, ally_intent, door_intent, floor_intent, free_move, give_up_intent, hide_intent,
    show_intent, unally_intent,
};
use crate::board::Route;
use crate::breach::{Struck, adjust_menu, lock_uses, strike_line};
use crate::combat::capital;
use crate::menu::{
    Does, Ground, Line, Menu, Under, door_text, door_uses, opening_title, rise, strike_title,
};
use crate::orders::{aim_lines, stop_intent};
use crate::things;

impl Table {
    /// O menu do que está sob o ponteiro. `chosen` é a peça escolhida: o lugar dela na cena e o número. Nada, se não há o
    /// que fazer ali.
    pub fn menu(&self, ground: Ground, chosen: Option<(usize, u32)>, under: Under) -> Option<Menu> {
        match under {
            Under::Piece(id) => self.piece_menu(ground, chosen, id),
            Under::Wall(wall) => self.wall_menu(ground, chosen, wall),
            // o Mestre vê todos, e não lembra nenhum
            Under::Thing(id) | Under::Remembered { id, .. } => {
                let line = |text: &str, i| self.by_master(text, i);
                let state = (self.board(), self.map());
                let mut menu = things::menu(state, id, &line)?;
                let tell = |i: &Intent| self.tell(i, None);
                let blow = chosen.and_then(|(_, me)| things::strike(state, id, me, &tell, true));
                menu.lines.splice(0..0, blow);
                Some(menu)
            }
            Under::Floor { at, stop, pass } => {
                let mut lines = Vec::new();
                let me = chosen.map(|(_, me)| me);
                lines.extend(
                    me.into_iter()
                        .flat_map(|me| self.walk_lines(me, (at, stop, pass))),
                );
                let line = |text: &str, i| self.by_master(text, i);
                let state = (self.board(), self.map());
                if things::allowed(state.0, state.1) {
                    let does = Does::Menu(Box::new(things::put_menu(at, &line)));
                    lines.push(Line::here("Pôr um objeto…", does).by_master());
                }
                if let Some((id, name)) = things::rubble_at(state.0, state.1, at)
                    && let Some(m) = things::menu(state, id, &line)
                {
                    let text = format!("Escombros: {}…", name.to_lowercase());
                    lines.push(Line::here(&text, Does::Menu(Box::new(m))).by_master());
                }
                Menu::new("Chão".to_owned(), lines)
            }
        }
    }

    /// As linhas da peça `me` no chão.
    fn walk_lines(
        &self,
        me: u32,
        (at, stop, pass): (Point, Option<&Route>, Option<&Route>),
    ) -> Vec<Line> {
        let mut lines = Vec::new();
        let walk = stop.and_then(|r| Some((floor_intent(self, me, &r.points, false)?, r)));
        lines.extend(walk.map(|(i, r)| {
            let told = self.tell_walk(&i, r);
            Line::ask("Andar até aqui", i, told, r.cost)
        }));
        lines.extend(Line::way_point(at, pass));
        let from = self.piece(me).map(|p| p.pos);
        let face = from.and_then(|from| Dir::between(from, at).ok());
        let face = face.map(|facing| Intent::Face { piece: me, facing });
        lines.extend(face.map(|i| self.menu_line("Virar para cá", i, None)));
        let put = free_move(self, me, at);
        lines.extend(put.map(|i| self.by_master("Pôr aqui, sem andar", i)));
        lines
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
        let now = board.doors().condition(map, wall)?;
        let locked = now.make.locked;
        let mut title = opening_title(board, map, wall, locked)?;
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
            let uses = door_uses((board, map), ground, who, wall, Some(plain));
            let lock = uses.first();
            let lock = lock.and_then(|i| lock_uses((board, map), wall, locked, i));
            for i in uses.into_iter().chain(lock) {
                lines.extend(door_text(&i).map(|t| self.menu_line(t, i.clone(), None)));
            }
            if let Some((i, from)) = crate::window::pass((board, map), ground, who, wall) {
                let ahead = window_ahead(board, map, (who.1, from), wall);
                let told = self.tell(&i, None);
                let line = crate::window::line(board, wall, i, ahead, told);
                lines.extend(line);
            }
            if !now.broken() {
                let tell = |i: &Intent| self.tell(i, None);
                let title = strike_title(map, wall);
                lines.push(strike_line(title, who.1, Struck::Door(wall), &tell, true));
            }
        }
        let now = if open { "Fechar agora" } else { "Abrir agora" };
        lines.push(self.by_master(now, door_intent(None, wall, Some(open), false)));
        if unknown {
            let reveal = door_intent(None, wall, Some(open), true);
            lines.push(self.by_master("Revelar aos jogadores", reveal));
        }
        if let Some(m) = adjust_menu(board, map, wall) {
            let does = Does::Menu(Box::new(m));
            lines.push(Line::here("Ajustar…", does).by_master());
        }
        Menu::new(title, lines)
    }

    /// As linhas de quem está no chão. A ação de se levantar, ou os mesmos Ticks fora de hora, só na luta: fora dela, tudo é
    /// na hora. A desmaiada e a que já se levanta só têm a do Mestre.
    fn rise_lines(&self, id: u32, body: &Piece) -> Vec<Line> {
        if body.standing {
            return Vec::new();
        }
        let events = |how| self.preview(&Intent::Stand { piece: id, how });
        let now = events(Rise::Now).unwrap_or_default();
        let to = now.iter().find_map(|e| match e.kind {
            EventKind::Stood { to, .. } => to,
            _ => None,
        });
        let clock = self.board().clock();
        let phase = clock.phase(id);
        let line = |text: &str, how| {
            let at = (to, Some(body.pos));
            let (text, i, price) = rise(text, (id, how), phase.is_some(), at);
            Line {
                price,
                ..self.menu_line(&text, i, None)
            }
        };
        let rising = matches!(phase, Some(TimingPhase::Windup | TimingPhase::Blow(_)))
            && clock
                .action(id)
                .is_some_and(|a| a.kind == ActionKind::Stand);
        let mut lines = Vec::new();
        if phase.is_some() && !rising && !self.is_faint(id) {
            lines.push(if events(Rise::OffBeat).is_ok() {
                line("Levantar-se fora de hora", Rise::OffBeat)
            } else {
                line("Levantar-se", Rise::Action)
            });
        }
        lines.push(line("Levantar-se agora", Rise::Now).by_master());
        lines
    }

    fn piece_menu(&self, ground: Ground, chosen: Option<(usize, u32)>, id: u32) -> Option<Menu> {
        let me = chosen.map(|(_, me)| me);
        let body = self.piece(id)?;
        let board = self.board();
        let mut lines = Vec::new();
        if me != Some(id) {
            lines.push(Line::here("Escolher", Does::Choose(id)));
        }
        if let Some(card) = self.card(id) {
            lines.push(Line::here(card.verb(), Does::See(id)).by_master());
        }
        lines.extend(self.attack_line(id));
        if let Some(who) = chosen {
            lines.extend(aim_lines(board, ground, who, id, &|i, cost| {
                self.tell(i, cost)
            }));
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
        if let Some((rest, i)) = self.fall_rest(id) {
            let text = format!("Dar a Recuperação da queda ({})", crate::board::ticks(rest));
            lines.push(self.by_master(&text, i));
        }
        lines.extend(self.rise_lines(id, body));
        if body.standing && body.swarm.is_none() {
            lines.push(self.by_master("Cair", Intent::Down { piece: id }));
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
        // o que gasta Tick fica antes da parte do Mestre
        lines.sort_by_key(|l| l.master);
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
        assert_eq!(
            door(None, 1),
            ["Porta aberta", "*Fechar agora", "*Ajustar…"]
        );
        assert_eq!(
            door(Some(1), 1),
            [
                "Porta aberta",
                "Fechar | 2 Ticks",
                "Fechar depressa | 1 Tick, faz barulho",
                "Golpear… x A peça não está no Tick do golpe",
                "*Fechar agora",
                "*Ajustar…"
            ]
        );
        assert_eq!(
            door(Some(3), 1),
            [
                "Porta aberta",
                "Ir até lá e fechar | 2 Ticks ao chegar",
                "Ir até lá e fechar depressa | 1 Tick ao chegar, faz barulho",
                "Golpear… x A peça não está no Tick do golpe",
                "*Fechar agora",
                "*Ajustar…"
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
                "*Revelar aos jogadores",
                "*Ajustar…"
            ]
        );
        assert_eq!(door(Some(3), 2).len(), 7);
        assert_eq!(
            door(Some(1), 4),
            [
                "Janela fechada",
                "Ir até lá e abrir | 2 Ticks ao chegar",
                "Ir até lá e forçar a fechadura | 10 Ticks ao chegar",
                "Ir até lá e passar pela janela | 2 Ticks ao chegar x Está fechada",
                "Golpear… x A peça não está no Tick do golpe",
                "*Abrir agora",
                "*Ajustar…"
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
        assert_eq!((now.len(), now[4].as_str()), (6, "*Fechar agora"));
        // a mão do Mestre não leva peça, e a porta fechada só tem um jeito de abrir
        let shut = ask(menu(&t, Some(1), Under::Wall(1)), "Fechar agora");
        assert_eq!(shut, door_intent(None, 1, Some(true), false));
        act(&mut t, &shut);
        assert_eq!(
            said(menu(&t, Some(1), Under::Wall(1))),
            [
                "Porta fechada",
                "Abrir | 2 Ticks",
                "Forçar a fechadura | 10 Ticks",
                "Golpear… x A peça não está no Tick do golpe",
                "*Abrir agora",
                "*Ajustar…"
            ]
        );
        // fora da luta, o gesto de sempre, sem preço
        assert_eq!(
            said(menu(&at(12), Some(1), Under::Wall(1))),
            [
                "Porta aberta",
                "Fechar",
                "Golpear…",
                "*Fechar agora",
                "*Ajustar…"
            ]
        );
    }

    /// A linha `text` do menu da porta 1, pelo que ela faz.
    fn does(t: &Table, me: Option<u32>, text: &str) -> Does {
        let m = menu(t, me, Under::Wall(1)).unwrap();
        m.lines.into_iter().find(|l| l.text == text).unwrap().does
    }

    fn adjusts(t: &Table) -> Menu {
        match does(t, None, "Ajustar…") {
            Does::Menu(m) => *m,
            other => panic!("{other:?}"),
        }
    }

    /// A tranca, a chave, o que o grupo sabe e a Vida, cada um pelo menu do Mestre, na hora.
    #[test]
    fn the_master_adjusts_the_door() {
        let mut t = at(14);
        act(&mut t, &door_intent(None, 1, Some(true), false));
        let pick = |t: &mut Table, text: &str| {
            let i = ask(Some(adjusts(t)), text);
            act(t, &i);
        };
        let door = |t: &Table, me| said(menu(t, me, Under::Wall(1)));
        assert_eq!(
            said(Some(adjusts(&t))),
            [
                "Porta: tábuas, Absorção 4, Vida 25",
                "*Trancar",
                "*Pôr a chave na fechadura",
                "*Quebrar",
                "*Mudar o material…",
                "*Mudar a Absorção e a Vida…"
            ]
        );
        pick(&mut t, "Trancar");
        assert_eq!(door(&t, None)[0], "Porta fechada · trancada");
        assert_eq!(door(&t, Some(1))[2], "Forçar a fechadura | 10 Ticks");
        pick(&mut t, "Pôr a chave na fechadura");
        assert_eq!(door(&t, Some(1))[2], "Destrancar | 2 Ticks");
        pick(&mut t, "O grupo sabe que está trancada");
        pick(&mut t, "O grupo não a tem mais por trancada");
        pick(&mut t, "Destrancar");
        assert_eq!(door(&t, Some(1))[2], "Trancar | 2 Ticks");
        pick(&mut t, "Tirar a chave da fechadura");
        // o material, no terceiro menu, com os números dele
        let Does::Menu(m) = adjusts(&t).lines.remove(3).does else {
            panic!("material")
        };
        assert_eq!(m.lines.len(), 5);
        assert_eq!(m.lines[2].price.as_deref(), Some("Absorção 9, Vida 45"));
        act(&mut t, &ask(Some(*m), "Carvalho com barra"));
        assert_eq!(
            adjusts(&t).title,
            "Porta: carvalho com barra, Absorção 9, Vida 45"
        );
        // os números dela, na caixa
        let form = |t: &Table| match adjusts(t).lines.pop().unwrap().does {
            Does::Form(f) => f,
            other => panic!("{other:?}"),
        };
        let write = |f: &crate::breach::Form, n: [&str; 3]| f.intent(&n.map(str::to_owned));
        let f = form(&t);
        act(&mut t, &write(&f, ["99", "50", "12"]).unwrap());
        assert_eq!(
            adjusts(&t).title,
            "Porta: carvalho com barra, Absorção 99, Vida 12 de 50"
        );
        assert_eq!(door(&t, None)[0], "Porta fechada · danificada");
        assert!(write(&f, ["9", "45", "46"]).is_err());
        pick(&mut t, "Consertar");
        pick(&mut t, "Quebrar");
        assert_eq!(
            door(&t, Some(1)),
            [
                "Porta quebrada",
                "Fechar | 2 Ticks x Está quebrada",
                "Fechar depressa | 1 Tick, faz barulho x Está quebrada",
                "*Fechar agora x Está quebrada",
                "*Ajustar…"
            ]
        );
        pick(&mut t, "Consertar");
        assert_eq!(door(&t, None)[0], "Porta aberta");
        // o que a tabela já diz não fica como número próprio
        let f = form(&t);
        act(&mut t, &write(&f, ["9", "45", "45"]).unwrap());
        let now = t.board().doors().condition(t.map(), 1).unwrap();
        assert_eq!((now.make.own, now.hurt), (None, None));
    }

    /// O que não cabe na porta não chega à mesa: a trancada se quebra num clique só, e o material novo leva os números dele.
    #[test]
    fn the_adjustments_fit_the_door() {
        let mut shut = at(14);
        act(&mut shut, &door_intent(None, 1, Some(true), false));
        let lock = ask(Some(adjusts(&shut)), "Trancar");
        act(&mut shut, &lock);
        let write = |t: &Table, n: [&str; 3]| match adjusts(t).lines.pop().unwrap().does {
            Does::Form(f) => f.intent(&n.map(str::to_owned)),
            other => panic!("{other:?}"),
        };
        for broken in [
            ask(Some(adjusts(&shut)), "Quebrar"),
            write(&shut, ["4", "25", "0"]).unwrap(),
        ] {
            let mut t = shut.clone();
            act(&mut t, &broken);
            assert_eq!(said(menu(&t, None, Under::Wall(1)))[0], "Porta quebrada");
        }
        assert!(write(&shut, ["10001", "25", "25"]).is_err());
        assert!(write(&shut, ["10000", "25", "25"]).is_ok());
        let made = |t: &Table, text: &str| {
            let m = adjusts(t).lines.into_iter();
            let line = m.into_iter().find(|l| l.text == "Mudar o material…");
            match line.unwrap().does {
                Does::Menu(m) => ask(Some(*m), text),
                other => panic!("{other:?}"),
            }
        };
        // 22 de 25 de tábuas não cabe nos 20 da leve: ela fica inteira
        let mut t = shut.clone();
        act(&mut t, &write(&shut, ["7", "25", "22"]).unwrap());
        let light = made(&t, "Madeira leve");
        act(&mut t, &light);
        let title = "Porta: madeira leve, Absorção 2, Vida 20";
        assert_eq!(adjusts(&t).title, title);
        // da secreta que o grupo não conhece não há o que ele saiba
        let mut t = at(14);
        act(&mut t, &door_intent(None, 2, Some(true), false));
        let secret = |t: &Table| {
            let m = menu(t, None, Under::Wall(2)).unwrap();
            match m.lines.into_iter().last().unwrap().does {
                Does::Menu(m) => *m,
                other => panic!("{other:?}"),
            }
        };
        let lock = ask(Some(secret(&t)), "Trancar");
        act(&mut t, &lock);
        assert!(secret(&t).lines.iter().all(|l| !l.text.contains("grupo")));
    }

    /// Um ataque de 1 Tick de Preparo, 1 de Golpe e 3 de Recuperação.
    fn strike() -> centelha_grid::clock::Action {
        use centelha_grid::clock::{Action, ActionKind};
        use centelha_grid::timing::Timing;
        Action {
            timing: Timing::new(1, 1, 3).unwrap(),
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

    /// O golpe se dá no Tick dele, ou fora de hora, com o preço que o Mestre escreve.
    #[test]
    fn the_strike_asks_the_numbers() {
        let mut t = at(14);
        act(&mut t, &door_intent(None, 1, Some(true), false));
        let action = strike();
        act(&mut t, &Intent::Declare { piece: 1, action });
        act(&mut t, &Intent::CloseTick);
        let line = |t: &Table| {
            let m = menu(t, Some(1), Under::Wall(1)).unwrap();
            m.lines.into_iter().find(|l| l.text == "Golpear…").unwrap()
        };
        let write = |t: &Table, said: &[&str]| {
            let Does::Form(f) = line(t).does else {
                panic!("a caixa do golpe")
            };
            assert_eq!(f.fields.len(), said.len());
            f.intent(&said.iter().map(|&s| s.to_owned()).collect::<Vec<_>>())
        };
        assert_eq!((line(&t).refused, line(&t).price), (None, None));
        for wrong in [
            ["", "0", "0"],
            ["-1", "0", "0"],
            ["3", "9", "0"],
            ["3", "0", "x"],
        ] {
            assert!(write(&t, &wrong).is_err(), "{wrong:?}");
        }
        let hit = write(&t, &["12", "2", "3"]).unwrap();
        assert_eq!(
            hit,
            Intent::StrikeDoor {
                piece: 1,
                wall: 1,
                blow: centelha_grid::board::DoorBlow {
                    damage: 12,
                    bonus: 3,
                    weapon: centelha_grid::door::Weapon::Other,
                },
                price: None,
            }
        );
        act(&mut t, &hit);
        // 12 pela metade, mais 3, menos 4
        assert!(adjusts(&t).title.ends_with("Vida 20 de 25"));
        // a linha do golpe oferece o Desfazer enquanto ele é o último que vale
        let first = t.last_valid().unwrap();
        assert!(t.undoes(first) && !t.undoes(first - 1));
        act(&mut t, &Intent::CloseTick);
        assert!(!t.undoes(first));
        assert!(t.may_be_last().contains(&first));
        assert_eq!(line(&t).price.as_deref(), Some("fora de hora"));
        let paid = write(&t, &["12", "0", "0", "3"]).unwrap();
        act(&mut t, &paid);
        assert!(adjusts(&t).title.ends_with("Vida 12 de 25"));
        // o preço e o golpe saem num Desfazer só
        let second = t.last_valid().unwrap();
        assert!(t.undoes(second) && t.undoes(second - 1) && !t.undoes(first));
        let undo = t.undo_ask(second);
        act(&mut t, &undo);
        // o desfeito ainda volta pelo Refazer, até algo novo acontecer
        assert!(t.may_be_last().contains(&second));
        let mut later = t.clone();
        act(&mut later, &Intent::CloseTick);
        assert!(!later.may_be_last().contains(&second) && later.may_be_last().contains(&first));
        assert!(adjusts(&t).title.ends_with("Vida 20 de 25"));
        assert_eq!(line(&t).price.as_deref(), Some("fora de hora"));
    }

    /// Quem vê a porta de longe pode atirar nela fora de hora: a linha do golpe não se apaga por alcance, e quem decide, na
    /// caixa, é a arma escolhida.
    #[test]
    fn the_far_archer_may_strike_the_door() {
        let mut t = at(14);
        act(&mut t, &door_intent(None, 1, Some(true), false));
        let action = strike();
        for i in [
            Intent::Declare { piece: 1, action },
            Intent::CloseTick,
            Intent::CloseTick,
        ] {
            act(&mut t, &i);
        }
        let away = Intent::Reposition {
            piece: 1,
            to: Point::new(100, 450).unwrap(),
        };
        act(&mut t, &away);
        let m = menu(&t, Some(1), Under::Wall(1)).unwrap();
        let line = m.lines.into_iter().find(|l| l.text == "Golpear…").unwrap();
        assert_eq!(line.refused, None);
        assert_eq!(line.price.as_deref(), Some("fora de hora"));
        let Does::Form(f) = line.does else {
            panic!("a caixa do golpe")
        };
        let with = |weapon: &str| {
            let i = f.intent(&["12", weapon, "0", "3"].map(str::to_owned));
            t.tell(&i.unwrap(), None)
        };
        assert!(with("3").1);
        let (why, fits) = with("2");
        assert!(!fits && why.contains("alcan"), "{why}");
    }

    /// A caixa dos números não desfaz calada o que mudou na porta com ela aberta: avisa uma vez, e conta com a porta de agora.
    #[test]
    fn the_numbers_follow_the_door_that_changed() {
        let mut t = at(14);
        act(&mut t, &door_intent(None, 1, Some(true), false));
        let Does::Form(mut f) = adjusts(&t).lines.pop().unwrap().does else {
            panic!("a caixa dos números")
        };
        assert!(!f.of_the_piece());
        assert_eq!(f.renew(t.board(), t.map()), None);
        let lock = ask(Some(adjusts(&t)), "Trancar");
        act(&mut t, &lock);
        let said = f.renew(t.board(), t.map()).unwrap();
        assert!(
            said.contains("Agora: tábuas, Absorção 4, Vida 25, trancada."),
            "{said}"
        );
        assert_eq!(f.renew(t.board(), t.map()), None);
        let i = f.intent(&["4", "25", "20"].map(str::to_owned)).unwrap();
        act(&mut t, &i);
        assert!(adjusts(&t).title.ends_with("Vida 20 de 25"));
        assert!(adjusts(&t).lines.iter().any(|l| l.text == "Destrancar"));
    }

    /// No modo livre nada gasta Tick: ficam só as linhas que valem na hora.
    #[test]
    fn the_free_mode_keeps_only_what_the_master_does_at_once() {
        let t = at(14);
        let free = |me, under| said(menu(&t, me, under).and_then(Menu::at_once));
        assert_eq!(
            free(Some(1), Under::Wall(1)),
            ["Porta aberta", "*Fechar agora", "*Ajustar…"]
        );
        let floor = Under::Floor {
            at: Point::new(300, 420).unwrap(),
            stop: None,
            pass: None,
        };
        assert_eq!(free(Some(1), floor), ["Chão", "*Pôr aqui, sem andar"]);
        assert!(
            free(Some(1), Under::Piece(3))[1..]
                .iter()
                .all(|l| l.starts_with('*'))
        );
        assert_eq!(free(Some(3), Under::Piece(1)), ["A peça 1", "*Cair"]);
    }

    #[test]
    fn the_piece_has_what_the_chosen_one_does_and_what_the_master_does() {
        let mut t = at(14);
        let on = |t: &Table, me, id| said(menu(t, me, Under::Piece(id)));
        assert_eq!(on(&t, None, 1), ["A peça 1", "Escolher", "*Cair"]);
        assert_eq!(on(&t, Some(1), 1), ["A peça 1", "*Cair"]);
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
                "Seguir, dando a volta | 2,33 m",
                "Ir ao encontro, dando a volta | 2,33 m",
                "*Cair",
                hides[0],
                hides[1],
                "*Aliar"
            ]
        );
        assert_eq!(
            on(&t, Some(3), 3),
            ["A peça 3", "*Cair", hides[0], hides[1], "*Aliar"]
        );
        // com nome, o título é ele
        let mut named = t.clone();
        named.people_mut().named(3, "Lobo");
        assert_eq!(on(&named, None, 3)[0], "Lobo");
        // fora da luta não há ordem com alvo
        assert_eq!(on(&at(12), Some(1), 2), ["A peça 2", "Escolher", "*Cair"]);
        // seguir, com a linha reta livre, dá a ordem, que se para e se completa
        let near = Intent::Reposition {
            piece: 3,
            to: Point::new(200, 300).unwrap(),
        };
        act(&mut t, &near);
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
            ["A peça 1", "Parar", "*Completar a ação", "*Cair"]
        );
        let stop = ask(menu(&t, None, Under::Piece(1)), "Parar");
        act(&mut t, &stop);
        assert_eq!(on(&t, Some(1), 1), ["A peça 1", "*Cair"]);
        // a ação em curso
        let shut = ask(menu(&t, Some(1), Under::Wall(1)), "Fechar");
        act(&mut t, &shut);
        assert_eq!(
            on(&t, Some(1), 1),
            ["A peça 1", "Desistir da ação", "*Completar a ação", "*Cair"]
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
        assert_eq!(on(&t, Some(3), 3)[4], "*Desaliar");
        let mut t = at(14);
        act(&mut t, &hide_intent(3, false));
        assert_eq!(
            on(&t, None, 3),
            [
                "A peça 3 · escondida",
                "Escolher",
                "*Cair",
                "*Mostrar",
                "*Aliar"
            ]
        );
        // fora da vista do grupo, não há marca a deixar
        act(&mut t, &show_intent(3));
        act(&mut t, &door_intent(None, 1, Some(true), false));
        act(&mut t, &door_intent(None, 2, Some(true), false));
        let gone = on(&t, None, 3);
        assert_eq!(gone, ["A peça 3", "Escolher", "*Cair", hides[1], "*Aliar"]);
    }

    /// Quem está no chão se levanta: pela ação, fora de hora na Recuperação, e na hora pela mão do Mestre. A linha diz se há
    /// alguém em cima, e a que vale na hora, a que distância ela fica.
    #[test]
    fn the_fallen_stands_up() {
        let mut t = at(14);
        let on = |t: &Table| said(menu(t, Some(1), Under::Piece(1)));
        let down = ask(menu(&t, None, Under::Piece(1)), "Cair");
        assert_eq!(down, Intent::Down { piece: 1 });
        act(&mut t, &down);
        assert_eq!((t.posture(1), t.posture(3)), ("caída", ""));
        assert_eq!(t.acting(1).text, "Peça 1 está livre neste Tick, e caída.");
        assert_eq!(
            on(&t),
            ["A peça 1", "Levantar-se | 3 Ticks", "*Levantar-se agora"]
        );
        let m = menu(&t, None, Under::Piece(1));
        for (text, how) in [
            ("Levantar-se", Rise::Action),
            ("Levantar-se agora", Rise::Now),
        ] {
            assert_eq!(ask(m.clone(), text), Intent::Stand { piece: 1, how });
        }
        // com outra em cima, o lugar é o do motor
        let mut under = t.clone();
        let at1 = under.piece(1).unwrap().pos;
        act(&mut under, &super::super::reposition_intent(3, at1));
        let now = Intent::Stand {
            piece: 1,
            how: Rise::Now,
        };
        let to = under.preview(&now).unwrap()[0].kind.clone();
        let EventKind::Stood { to: Some(to), .. } = to else {
            panic!("{to:?}")
        };
        assert!(to.x() < at1.x() && to.y() == at1.y());
        let far = f64::from(at1.x() - to.x()) / 100.0;
        let far = format!("*Levantar-se agora, a {far:.2} m daqui").replace('.', ",");
        assert_eq!(
            on(&under),
            ["A peça 1", "Levantar-se ao lado | 3 Ticks", &far]
        );
        // já se levantando, só a mão do Mestre
        let mut rising = t.clone();
        act(&mut rising, &ask(m, "Levantar-se"));
        assert_eq!(
            on(&rising),
            [
                "A peça 1",
                "Desistir da ação",
                "*Completar a ação",
                "*Levantar-se agora"
            ]
        );
        for _ in 0..2 {
            act(&mut rising, &Intent::CloseTick);
        }
        assert_eq!(rising.posture(1), "");
        assert!(on(&rising).contains(&"*Cair".to_owned()));
        // no Preparo de outra ação ela espera; na Recuperação, paga fora de hora
        let action = strike();
        act(&mut t, &Intent::Declare { piece: 1, action });
        assert_eq!(
            on(&t)[2],
            "Levantar-se | 3 Ticks x Só quem está livre declara, e a peça está em Preparo"
        );
        while t.board().clock().phase(1) != Some(TimingPhase::Recovery) {
            act(&mut t, &Intent::CloseTick);
        }
        let m = menu(&t, None, Under::Piece(1));
        let how = Rise::OffBeat;
        assert_eq!(
            ask(m, "Levantar-se fora de hora"),
            Intent::Stand { piece: 1, how }
        );
        assert!(on(&t).contains(&"Levantar-se fora de hora | 3 Ticks".to_owned()));
        // o enxame não cai
        let mut t = at(12);
        let body = Piece {
            swarm: Some(5),
            pos: Point::new(300, 300).unwrap(),
            ..*t.piece(3).unwrap()
        };
        act(&mut t, &Intent::Place { piece: 9, body });
        let m = said(menu(&t, None, Under::Piece(9)));
        assert!(m.len() > 2 && !m.contains(&"*Cair".to_owned()), "{m:?}");
        // fora da luta, tudo é na hora
        let mut t = at(12);
        act(&mut t, &Intent::Down { piece: 1 });
        assert_eq!(on(&t), ["A peça 1", "*Levantar-se agora"]);
    }

    /// A desmaiada não está livre, e nada dela se oferece: nem a declaração, nem levantar-se.
    #[test]
    fn the_fainted_is_not_free() {
        use centelha_grid::board::HpGesture;
        use centelha_grid::wounds::{Harm, Wounds};
        let mut t = at(14);
        let hp = Some(Wounds::new(10, 0, 0, 0).unwrap());
        act(&mut t, &Intent::AdjustHp { piece: 1, hp });
        let does = |gesture| Intent::Hp { piece: 1, gesture };
        assert_eq!(t.free(), [1, 3]);
        act(&mut t, &does(HpGesture::Hurt(Harm::Lethal, 12)));
        assert_eq!((t.free(), t.posture(1)), (vec![3], "desmaiada"));
        let now = t.acting(1);
        assert_eq!(
            now.text,
            "Peça 1 está desmaiada: não age até ter Vida 1 ou mais."
        );
        assert!(!now.free);
        let m = said(menu(&t, Some(1), Under::Piece(1)));
        assert_eq!(m.len(), 2, "{m:?}");
        assert_eq!(m[1], "*Levantar-se agora x A peça está desmaiada");
        // na fita, o Tick em que estaria livre
        let ids = [1, 3];
        let mut columns = crate::combat::fita_columns(t.board().clock(), &ids, 2);
        crate::combat::mark_faint(&mut columns, &ids, &|id| t.is_faint(id));
        for c in &columns {
            let look = |i: usize| c.cells[i].map(|c| (c.letter(), c.name(), c.class()));
            assert_eq!(look(0), Some(("×", "desmaiada", "fita-fora")));
            assert_eq!(look(1), Some(("", "livre", "fita-livre")));
        }
        // o que ela ainda paga continua a ser o que é
        let mut paying = columns[0].cells[0].unwrap();
        paying.phase = TimingPhase::Debt;
        assert_eq!((paying.letter(), paying.name()), ("D", "Dívida"));
        assert_eq!(crate::life::posture(true, true), "desmaiada");
        // acordada, segue no chão até se levantar
        act(&mut t, &does(HpGesture::Heal(5)));
        assert_eq!((t.free(), t.posture(1)), (vec![1, 3], "caída"));
        assert!(t.acting(1).free);
        // fora da luta, o painel diz também como entrar
        let mut t = at(12);
        act(&mut t, &Intent::AdjustHp { piece: 1, hp });
        act(&mut t, &does(HpGesture::Hurt(Harm::Lethal, 12)));
        assert!(t.acting(1).text.ends_with("dê a Iniciativa dela, abaixo."));
    }

    #[test]
    fn the_floor_walks_turns_and_puts() {
        let t = at(14);
        let p = |x, y| Point::new(x, y).unwrap();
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

    /// "Ver a ficha" abre a parte do Mestre, em qualquer peça que tenha cartão, e fica no modo livre: não gasta Tick.
    #[test]
    fn the_piece_with_a_card_offers_it() {
        let mut t = at(30);
        let see = |t: &Table, me, id| {
            let lines = menu(t, me, Under::Piece(id)).unwrap().lines;
            let at = lines.iter().position(|l| l.does == Does::See(id))?;
            assert!(lines[at].master && lines[at].refused.is_none() && lines[at].price.is_none());
            assert!(
                lines[..at].iter().all(|l| !l.master),
                "a primeira do Mestre"
            );
            Some(lines[at].text.clone())
        };
        assert_eq!(see(&t, None, 1), None, "antes da leitura");
        let row = |id, source: &str, sheet: &str, creature: &str| {
            format!(
                r#"{{"peca":{id},"nome":"","origem":"{source}","ficha":{sheet},"criatura":{creature},"numeros":{{}}}}"#
            )
        };
        let sheet = "\"00000000-0000-4000-9000-000000000001\"";
        let rows = [
            row(1, "ficha", sheet, "null"),
            row(3, "criatura", "null", "\"lobo\""),
            row(4, "improvisada", "null", "null"),
        ];
        t.read_own(super::super::read_own(&format!("[{}]", rows.join(","))).unwrap());
        for me in [None, Some(1), Some(3)] {
            assert_eq!(see(&t, me, 1).as_deref(), Some("Ver a ficha"));
            assert_eq!(see(&t, me, 3).as_deref(), Some("Ver o cartão do bestiário"));
            assert_eq!(see(&t, me, 4), None);
        }
        let free = menu(&t, None, Under::Piece(1)).unwrap().at_once().unwrap();
        assert!(free.lines.iter().any(|l| l.does == Does::See(1)));
    }
}
