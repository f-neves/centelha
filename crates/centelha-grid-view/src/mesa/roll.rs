//! A jogada, o dano e o alcance dos ataques da peça (ADR 0022), em frase, só para o Mestre. Quem os calcula é o módulo das
//! fichas; quem rola é a mesa. A penalidade de Ferimento vai ao lado, sem entrar na conta.

use centelha_grid::board::{EventKind, history};
use centelha_grid::clock::ClockEvent;

use super::{Attack, Declared, Table, declare_intent};
use crate::combat::{capital, on_blow};
use crate::fita::Declaration;
use crate::life;
use crate::menu::{Does, Line, Menu};
use crate::mesa::{Choice, Form};

/// Um texto pronto dos `numeros`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Roll {
    Text(String),
    /// O ataque não a tem: a área não se joga, e a Rede não fere.
    Without,
    /// Os números não dizem: a peça é de antes deles, ou a ficha não faz essa conta.
    #[default]
    Unknown,
}

/// O que se rola num ataque.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rolls {
    pub hit: Roll,
    /// A jogada com a armadura que a criatura veste.
    pub armored: Option<String>,
    pub harm: Roll,
}

/// O que diz a peça que não traz a rolagem.
const BY_SHEET: &str = "role pela ficha";

impl Rolls {
    /// "3d6 · Grave: −1d6; dano 1d6 +3 (P)". `wound` é a penalidade de quem ataca.
    pub fn told(&self, wound: Option<&str>) -> String {
        let beside = wound.map(|w| format!(" · {w}")).unwrap_or_default();
        let hit = match &self.hit {
            Roll::Text(t) => {
                let armored = self.armored.as_ref();
                let armored = armored.map(|a| format!(" (de armadura, {a})"));
                format!("{t}{}{beside}", armored.unwrap_or_default())
            }
            Roll::Without => "sem jogada".to_owned(),
            Roll::Unknown if self.harm == Roll::Unknown => return format!("{BY_SHEET}{beside}"),
            Roll::Unknown => format!("{BY_SHEET} a jogada{beside}"),
        };
        match &self.harm {
            Roll::Text(t) => format!("{hit}; dano {t}"),
            Roll::Without => format!("{hit}; sem dano"),
            Roll::Unknown => format!("{hit}; {BY_SHEET} o dano"),
        }
    }
}

/// O ataque com que uma declaração desta tela foi feita: o evento só guarda a régua.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Wielded {
    seq: u64,
    name: String,
    rolls: Rolls,
}

impl Table {
    /// A penalidade de Ferimento de quem ataca, "Grave: −1d6". Quem segue de pé em 0 ou menos não tem uma no livro: vai a Vida.
    pub fn wound_note(&self, piece: u32) -> Option<String> {
        let hp = self.vitals(piece).hp?;
        let state = hp.state();
        match life::on_the_roll(state) {
            _ if hp.is_out() => Some(format!("Vida {}", life::left(hp))),
            "" => None,
            less => Some(format!("{}: {less}", life::state_name(state))),
        }
    }

    fn attacks(&self, piece: u32) -> &[Attack] {
        self.own(piece).map_or(&[], |p| &p.numbers.attacks)
    }

    /// Os ataques da peça, na ordem da ficha: "Mordida, 0,47 m: 3d6; dano 1d6 +3 (P)".
    pub fn attack_lines(&self, piece: u32) -> Vec<String> {
        let wound = self.wound_note(piece);
        let line = |a: &Attack| {
            let told = a.rolls.told(wound.as_deref());
            format!("{}, {}: {told}", a.weapon.name, a.reach.told())
        };
        self.attacks(piece).iter().map(line).collect()
    }

    /// A declaração `sent` entrou como o evento `seq`.
    pub fn declared_with(&mut self, seq: u64, sent: &Declared) {
        let own = sent.own.and_then(|i| self.attacks(sent.piece).get(i));
        let rolls = own.map(|a| a.rolls.clone()).unwrap_or_default();
        let name = sent.weapon.clone();
        self.wielded.push(Wielded { seq, name, rolls });
    }

    /// O ataque em curso da peça, se foi esta tela que o declarou: "Mordida: 3d6; dano 1d6 +3 (P)".
    pub(super) fn wielding(&self, piece: u32) -> Option<String> {
        let action = self.board().clock().action(piece)?;
        let valid = history(self.base.seq(), &self.log).ok()?.valid;
        let last = valid.iter().rev().find_map(|&seq| {
            let kind = &self.at(seq)?.1.kind;
            match kind {
                EventKind::Clock(ClockEvent::Declare {
                    piece: who,
                    action: what,
                }) if *who == piece => Some((seq, *what)),
                _ => None,
            }
        });
        let (seq, _) = last.filter(|(_, what)| *what == action)?;
        let with = self.wielded.iter().rev().find(|w| w.seq == seq)?;
        let told = with.rolls.told(self.wound_note(piece).as_deref());
        Some(format!("{}: {told}", with.name))
    }

    /// O que rolar nos golpes deste Tick. Com mais de um, cada frase diz de quem é.
    pub(super) fn rolls_now(&self) -> String {
        let blows = on_blow(self.board());
        let each = blows.iter().filter_map(|&id| {
            let told = self.wielding(id)?;
            Some(match blows.len() {
                1 => format!(" {told}."),
                _ => format!(" {}, {told}.", capital(&self.who(id))),
            })
        });
        each.collect()
    }

    /// A linha "Atacar com…" da peça, que leva a um ataque dela já escolhido no painel. Nada, se ela não tem ataque próprio.
    pub(super) fn attack_line(&self, id: u32) -> Option<Line> {
        let own = self.own_weapons(id);
        let lines = own.iter().enumerate().map(|(i, w)| {
            let form = Form {
                choice: Choice::Own(i),
                ..Form::default()
            };
            let action = form.action(&[], &own);
            let refused = action.and_then(|a| match a {
                Ok(a) => self
                    .preview(&declare_intent(id, a))
                    .err()
                    .map(|e| e.to_string()),
                Err(why) => Some(why),
            });
            Line {
                price: self.attacks(id).get(i).map(|a| a.reach.told()),
                refused: refused.map(|why| capital(&why)),
                ..Line::here(&w.name, Does::Attack { piece: id, with: i })
            }
        });
        let title = format!("Atacar com {}", self.who(id));
        let menu = Menu::new(title, lines.collect())?;
        let refused = if self.board().clock().phase(id).is_none() {
            Some("A peça está fora da luta")
        } else if self.is_faint(id) {
            Some("A peça está desmaiada")
        } else {
            (!self.acting(id).free).then_some("A peça não está livre neste Tick")
        };
        Some(Line {
            refused: refused.map(str::to_owned),
            ..Line::here("Atacar com…", Does::Menu(Box::new(menu)))
        })
    }
}

/// O formulário com o ataque `with` da peça escolhido. O que já estava nele fica, se o ataque é o mesmo.
pub fn attack_form(was: Form, with: usize) -> Form {
    let choice = Choice::Own(with);
    if was.choice == choice {
        return was;
    }
    Form {
        choice,
        with: Declaration {
            flurry: 1,
            aim: 0,
            charge: false,
        },
        ..was
    }
}

#[cfg(test)]
mod tests {
    use centelha_grid::board::Intent;
    use centelha_grid::clock::Mode;
    use centelha_grid::wounds::Wounds;

    use super::super::tests::{log_through, map};
    use super::super::{declared_line, read_own, undo_one_intent};
    use super::*;

    fn text(t: &str) -> Roll {
        Roll::Text(t.to_owned())
    }

    fn act(t: &mut Table, i: &Intent) -> Vec<centelha_grid::board::Event> {
        let events = t.preview(i).unwrap();
        t.take(&events).unwrap();
        events
    }

    /// O passo 14, com a 1 e a 3 livres no Tick, e os ataques da 3: um inteiro, a área, a Rede, o que veste armadura e o de antes.
    fn fight() -> Table {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let one = |name: &str, more: &str| {
            format!(r#"{{"nome":"{name}","regua":[2,1,3],"teto":3,"alcance":47{more}}}"#)
        };
        let all = [
            one("Mordida", r#","jogada":"3d6","dano":"1d6 +3 (P)""#),
            one("Sopro", r#","jogada":null,"dano":"4d6 (C)""#),
            one("Rede", r#","jogada":"2d6 +1","dano":null"#),
            one(
                "Lança",
                r#","jogada":"4d6","jogada_vestida":"3d6","dano":"1d6""#,
            ),
            one("Punhos", ""),
            one("Adaga", r#","jogada":7,"dano":"1d6""#),
            one("Clava", r#","jogada":"3d6""#),
        ];
        let list = format!(
            r#"[{{"peca":3,"nome":"Lobo","origem":"criatura","numeros":{{"ataques":[{}]}}}}]"#,
            all.join(",")
        );
        t.read_own(read_own(&list).unwrap());
        t
    }

    #[test]
    fn each_attack_says_what_to_roll() {
        let mut t = fight();
        let says = |t: &Table| -> Vec<String> {
            let l = t.attack_lines(3);
            l.iter().map(|l| l.replace(", 0,47 m: ", " = ")).collect()
        };
        assert_eq!(
            says(&t),
            [
                "Mordida = 3d6; dano 1d6 +3 (P)",
                "Sopro = sem jogada; dano 4d6 (C)",
                "Rede = 2d6 +1; sem dano",
                "Lança = 4d6 (de armadura, 3d6); dano 1d6",
                "Punhos = role pela ficha",
                "Adaga = role pela ficha a jogada; dano 1d6",
                "Clava = 3d6; role pela ficha o dano",
            ]
        );
        assert!(t.attack_lines(1).is_empty());
        // o Ferimento vai ao lado da jogada, e não na área
        let hp = |lethal| Some(Wounds::new(30, 0, lethal, 0).unwrap());
        act(
            &mut t,
            &Intent::AdjustHp {
                piece: 3,
                hp: hp(0),
            },
        );
        assert_eq!(t.wound_note(3), None);
        act(
            &mut t,
            &Intent::AdjustHp {
                piece: 3,
                hp: hp(18),
            },
        );
        let note = t.wound_note(3).unwrap();
        assert!(["Machucado: −2", "Grave: −1d6"].contains(&note.as_str()));
        assert_eq!(
            says(&t)[0],
            format!("Mordida = 3d6 · {note}; dano 1d6 +3 (P)")
        );
        assert_eq!(says(&t)[1], "Sopro = sem jogada; dano 4d6 (C)");
        assert_eq!(says(&t)[4], format!("Punhos = role pela ficha · {note}"));
        act(
            &mut t,
            &Intent::AdjustHp {
                piece: 3,
                hp: hp(35),
            },
        );
        assert_eq!(t.wound_note(3).unwrap(), "Vida −5 de 30");
        assert_eq!((t.wound_note(1), t.wound_note(99)), (None, None));
    }

    /// Declara o ataque `with` da peça 3, como a tela faz.
    fn declare(t: &mut Table, with: usize) {
        let own = t.own_weapons(3);
        let form = attack_form(Form::default(), with);
        let action = form.action(&[], &own).unwrap().unwrap();
        let sent = Declared {
            piece: 3,
            action,
            weapon: own[with].name.clone(),
            own: Some(with),
        };
        let events = act(t, &declare_intent(3, action));
        let e = events.last().unwrap();
        assert!(declared_line(t, e, &sent).is_some());
        t.declared_with(e.seq, &sent);
    }

    #[test]
    fn the_blow_says_what_to_roll() {
        let mut t = fight();
        declare(&mut t, 1);
        assert_eq!(t.wielding(3).unwrap(), "Sopro: sem jogada; dano 4d6 (C)");
        // desfeita a declaração, e feita outra igual na régua por outra tela, a de antes não vale
        act(&mut t, &undo_one_intent(3));
        assert_eq!(t.wielding(3), None);
        let own = t.own_weapons(3);
        let form = attack_form(Form::default(), 0);
        let same = form.action(&[], &own).unwrap().unwrap();
        act(&mut t, &declare_intent(3, same));
        assert_eq!(t.wielding(3), None);
        let line = |t: &Table| t.strike_line();
        for _ in 0..2 {
            act(&mut t, &super::super::close_tick_intent());
        }
        let plain = line(&t).unwrap();
        assert!(plain.ends_with(" neste Tick: hora de rolar."), "{plain}");

        let mut t = fight();
        declare(&mut t, 0);
        assert_eq!(line(&t), None);
        // o completar faz o golpe contar já, e diz o que rolar; o golpe já anunciado não se diz de novo
        let done = |t: &Table| t.tell(&super::super::complete_intent(3), None).0;
        let bite = " hora de rolar. Mordida: 3d6; dano 1d6 +3 (P).";
        assert!(done(&t).contains(bite), "{}", done(&t));
        for _ in 0..2 {
            act(&mut t, &super::super::close_tick_intent());
        }
        assert!(!done(&t).contains("Mordida"), "{}", done(&t));
        assert_eq!(
            line(&t).unwrap(),
            format!("{plain} Mordida: 3d6; dano 1d6 +3 (P).")
        );
        // com outro golpe no mesmo Tick, cada frase diz de quem é, e a arma do livro manda rolar pela ficha
        let mut t = fight();
        declare(&mut t, 0);
        let sent = Declared {
            piece: 1,
            action: same,
            weapon: "Espada Longa".to_owned(),
            own: None,
        };
        let seq = act(&mut t, &declare_intent(1, same)).last().unwrap().seq;
        t.declared_with(seq, &sent);
        for _ in 0..2 {
            act(&mut t, &super::super::close_tick_intent());
        }
        let said = line(&t).unwrap();
        let [one, three] = [1, 3].map(|id| capital(&t.who(id)));
        assert!(
            said.ends_with(&format!(
                " hora de rolar. {one}, Espada Longa: role pela ficha. {three}, Mordida: 3d6; dano 1d6 +3 (P)."
            )),
            "{said}"
        );
    }

    #[test]
    fn attack_with_opens_the_panel_and_sends_nothing() {
        let mut t = fight();
        let line = t.attack_line(3).unwrap();
        assert_eq!((line.text.as_str(), &line.refused), ("Atacar com…", &None));
        let Does::Menu(menu) = line.does else {
            panic!("{line:?}")
        };
        assert_eq!(menu.lines.len(), 7);
        assert_eq!(menu.lines[2].text, "Rede");
        assert_eq!(menu.lines[2].price.as_deref(), Some("0,47 m"));
        assert_eq!(menu.lines[2].does, Does::Attack { piece: 3, with: 2 });
        assert!(menu.lines.iter().all(|l| l.refused.is_none() && !l.master));
        assert_eq!(t.attack_line(1), None, "sem ataque próprio");
        // no menu da peça, escolhida ou não
        let (scene, _) = crate::mesa::scene_of(&t, &[], &mut Default::default());
        let tiles = crate::board::Board::new(&scene);
        let has = |id| {
            let menu = t.menu((&tiles, &scene), None, crate::menu::Under::Piece(id));
            let lines = menu.unwrap().lines;
            lines.iter().any(|l| l.text == "Atacar com…")
        };
        assert_eq!((has(3), has(1)), (true, false));
        // ocupada, desmaiada ou fora da luta, a linha diz por que não
        declare(&mut t, 0);
        let why = |t: &Table| t.attack_line(3).unwrap().refused.unwrap();
        assert_eq!(why(&t), "A peça não está livre neste Tick");
        let mut t = fight();
        let hp = Some(Wounds::new(10, 0, 12, 0).unwrap());
        act(&mut t, &Intent::AdjustHp { piece: 3, hp });
        assert_eq!(why(&t), "A peça está desmaiada");
        // o ataque sem régua fica apagado
        let list = r#"[{"peca":1,"nome":"","origem":"criatura","numeros":{"ataques":[{"nome":"Cauda","regua":null}]}}]"#;
        t.read_own(read_own(list).unwrap());
        let Does::Menu(menu) = t.attack_line(1).unwrap().does else {
            panic!()
        };
        assert!(
            menu.lines[0]
                .refused
                .as_ref()
                .unwrap()
                .starts_with("Sem linha no livro")
        );
        // o mesmo ataque guarda a Rajada; outro começa do zero
        let mut form = attack_form(Form::default(), 0);
        form.with.flurry = 3;
        assert_eq!(attack_form(form, 0), form);
        assert_eq!(attack_form(form, 1).with.flurry, 1);
        assert_eq!(attack_form(form, 1).choice, Choice::Own(1));
    }

    #[test]
    fn the_three_states_are_read_apart() {
        let t = fight();
        let hits: Vec<Roll> = t.attacks(3).iter().map(|a| a.rolls.hit.clone()).collect();
        assert_eq!(hits[0], text("3d6"));
        assert_eq!((&hits[1], &hits[4]), (&Roll::Without, &Roll::Unknown));
    }
}
