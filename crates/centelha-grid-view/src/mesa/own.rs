//! As peças postas pelo painel, como o banco as guarda para o Mestre (F7d): o nome que só ele vê, de onde a peça veio e os
//! números dela. Nada disto é evento, nem entra no estado, nem vai aos jogadores.

use centelha_grid::board::{Event, EventKind};
use centelha_grid::wounds::Harm;

use super::act::{Choice, Form};
use super::place::{Climb, read_climb};
use super::{Roll, Rolls, Table, array_items, comma, json_string, object_fields};
use crate::aim::{Far, With};
use crate::art::Gallery;
use crate::combat::shown_name;
use crate::fita::Weapon;
use crate::life;

/// Por que o ataque da peça não se declara pelo nome.
const NO_LINE: &str = "sem linha no livro: declare por “Outro ataque”";

/// O aviso no quadro, com "o grupo vê as intenções" marcado, para a peça que veio de ficha ou do bestiário.
pub const ALLY_TELLS: &str = "Aliada com as intenções à mostra, o grupo vai saber a altura, o alcance e os passos dela, e pode descobrir o que ela é.";

/// De onde a peça veio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Sheet,
    Creature,
    Improvised,
}

impl Source {
    fn told(self) -> &'static str {
        match self {
            Self::Sheet => "ficha da mesa",
            Self::Creature => "bestiário",
            Self::Improvised => "improvisada",
        }
    }
}

/// Até onde o ataque chega.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Cm(i64),
    /// O enxame ataca quem está no espaço dele.
    Inside,
    /// O arco, o arremesso, o sopro: a fonte não dá um número.
    Ranged,
    /// A fonte não diz.
    Unknown,
}

impl Reach {
    pub(super) fn told(self) -> String {
        match self {
            Self::Cm(cm) => meters(cm),
            Self::Inside => "no espaço do alvo".to_owned(),
            Self::Ranged => "à distância".to_owned(),
            Self::Unknown => "a fonte não diz o alcance".to_owned(),
        }
    }
}

/// Os números que o servidor calculou, em centímetros. O que falta não aparece.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Numbers {
    /// O passo de batalha, o arranque e a corrida, por Tick.
    pub steps: Option<[i64; 3]>,
    /// Como ela anda na parede; nada em quem não escala, e em toda peça enquanto o servidor não a manda.
    pub climb: Option<Climb>,
    pub height: Option<i64>,
    pub reach: Option<i64>,
    /// O que se soma ao 1d6 da Iniciativa: Raciocínio + Prontidão.
    pub initiative: Option<i32>,
    pub attacks: Vec<Attack>,
    /// A Vida máxima e a metade dela, já arredondada, para o limite da morte.
    pub life: Option<(i32, i32)>,
}

/// Um ataque da peça.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attack {
    pub reach: Reach,
    /// O nome, a régua e o teto da Rajada, como as armas do livro.
    pub weapon: Weapon,
    /// A jogada e o dano.
    pub rolls: Rolls,
}

/// Uma peça do Mestre, como o banco a guarda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnPiece {
    pub piece: u32,
    pub name: String,
    pub source: Source,
    /// O id da ficha, quando ela veio de uma.
    pub sheet: Option<String>,
    /// O id da criatura do bestiário, quando ela veio de uma.
    pub creature: Option<String>,
    pub numbers: Numbers,
}

fn meters(cm: i64) -> String {
    format!("{} m", comma(cm, 100, 2))
}

/// As peças que [`super::Aside::Own`] devolve. Nada, se o texto não é uma lista; a linha que não se lê fica de fora.
pub fn read_own(text: &str) -> Option<Vec<OwnPiece>> {
    Some(
        array_items(text)?
            .iter()
            .filter_map(|t| read_piece(t))
            .collect(),
    )
}

fn read_piece(text: &str) -> Option<OwnPiece> {
    let row = object_fields(text)?;
    let numbers = of(&row, "numeros")
        .and_then(object_fields)
        .unwrap_or_default();
    Some(OwnPiece {
        piece: of(&row, "peca")?.parse().ok()?,
        name: of(&row, "nome").and_then(json_string).unwrap_or_default(),
        source: match of(&row, "origem").and_then(json_string)?.as_str() {
            "ficha" => Source::Sheet,
            "criatura" => Source::Creature,
            "improvisada" => Source::Improvised,
            _ => return None,
        },
        sheet: of(&row, "ficha").and_then(json_string),
        creature: of(&row, "criatura").and_then(json_string),
        numbers: read_numbers(&numbers),
    })
}

fn of<'a>(fields: &'a [(String, String)], k: &str) -> Option<&'a str> {
    fields.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

fn read_numbers(f: &[(String, String)]) -> Numbers {
    let cm = |f: &[(String, String)], k: &str| of(f, k)?.parse::<i64>().ok();
    let steps = of(f, "passos")
        .and_then(object_fields)
        .and_then(|s| Some([cm(&s, "batalha")?, cm(&s, "arranque")?, cm(&s, "corrida")?]));
    let attacks = of(f, "ataques").and_then(array_items).unwrap_or_default();
    let life = of(f, "vida").and_then(object_fields).and_then(|l| {
        let n = |k| of(&l, k)?.parse::<i32>().ok();
        Some((n("maxima")?, n("metade")?))
    });
    Numbers {
        life,
        steps,
        climb: of(f, "escalada").and_then(read_climb),
        height: cm(f, "altura"),
        reach: cm(f, "alcance"),
        initiative: cm(f, "raciocinio")
            .zip(cm(f, "prontidao"))
            .and_then(|(wits, alertness)| i32::try_from(wits.checked_add(alertness)?).ok()),
        attacks: attacks
            .iter()
            .filter_map(|a| {
                let a = object_fields(a)?;
                let on = |k| of(&a, k) == Some("true");
                let reach = match cm(&a, "alcance") {
                    _ if on("no_espaco") => Reach::Inside,
                    Some(n) => Reach::Cm(n),
                    None if on("distancia") => Reach::Ranged,
                    None => Reach::Unknown,
                };
                Some(Attack {
                    reach,
                    weapon: read_weapon(&a)?,
                    rolls: Rolls {
                        hit: read_roll(&a, "jogada"),
                        armored: match read_roll(&a, "jogada_vestida") {
                            Roll::Text(t) => Some(t),
                            _ => None,
                        },
                        harm: read_roll(&a, "dano"),
                    },
                })
            })
            .collect(),
    }
}

/// O texto, o `null` e a falta do campo são três coisas. O que não é texto se lê como a falta.
fn read_roll(a: &[(String, String)], k: &str) -> Roll {
    match of(a, k) {
        Some("null") => Roll::Without,
        Some(t) => json_string(t)
            .map(|t| shown_name(&t))
            .filter(|t| !t.is_empty())
            .map_or(Roll::Unknown, Roll::Text),
        None => Roll::Unknown,
    }
}

fn read_weapon(a: &[(String, String)]) -> Option<Weapon> {
    let count = |t: &String| t.parse::<u32>().ok();
    let line = of(a, "regua")
        .and_then(array_items)
        .and_then(|l| match &l[..] {
            [windup, blow, recovery] => Some((count(windup)?, count(blow)?, count(recovery)?)),
            _ => None,
        });
    let on = |k: &str| of(a, k) == Some("true");
    Some(Weapon {
        name: shown_name(&of(a, "nome").and_then(json_string)?),
        line: line.ok_or_else(|| NO_LINE.to_owned()),
        flurry_cap: of(a, "teto").and_then(|t| t.parse().ok()).unwrap_or(1),
        ranged: on("distancia"),
        reload: on("recarga"),
        effective: None,
    })
}

/// A rolagem da Iniciativa com `bonus`, e o dado que saiu. `random` vai de 0 a 1, sem o 1, como o do navegador.
pub fn roll_initiative(bonus: i32, random: f64) -> (i32, u8) {
    let die = 1 + (random * 6.0).clamp(0.0, 5.0) as u8;
    (bonus + i32::from(die), die)
}

impl Table {
    /// A imagem da peça: a da criatura de que ela veio, qualquer que seja o nome à mostra. Sem criatura, a do nome que os
    /// jogadores veem, como na tela deles. Enquanto não se leu de onde ela veio, nenhuma: o nome à mostra pode ser o de outra.
    pub fn picture<'a>(&self, piece: u32, gallery: &'a Gallery) -> Option<&'a str> {
        if self.unread.as_ref().is_none_or(|u| u.contains(&piece)) {
            return None;
        }
        match self.own(piece).and_then(|p| p.creature.as_ref()) {
            Some(id) => gallery.of_creature(id),
            None => gallery.of_name(self.people.name(piece)),
        }
    }

    /// Os ataques da peça, para a lista de ações, na ordem da ficha.
    pub fn own_weapons(&self, piece: u32) -> Vec<Weapon> {
        self.own(piece).map_or_else(Vec::new, |p| {
            p.numbers.attacks.iter().map(|a| a.weapon.clone()).collect()
        })
    }

    /// Com que a peça golpearia, pelo formulário `form` dela, e até onde isso vai: a régua fala dele. `book` são as armas do
    /// livro. O ataque da peça diz o próprio alcance, e a arma de longe vai pela Efetiva do livro, achada pelo nome. Da arma
    /// corpo a corpo do livro a tela não sabe o alcance, que depende do corpo: vale o da peça.
    pub fn armed_with(&self, piece: u32, form: &Form, book: &[Weapon]) -> With {
        let none = || With {
            name: String::new(),
            far: Far::Body,
        };
        let attacks = self.own(piece).map_or(&[][..], |p| &p.numbers.attacks);
        let of = |w: &Weapon, reach: Option<Reach>| With {
            name: w.name.clone(),
            far: match reach {
                Some(Reach::Cm(cm)) => i32::try_from(cm).map_or(Far::Unknown, Far::Blow),
                _ if w.ranged => {
                    let same = book.iter().find(|b| b.ranged && b.name == w.name);
                    let far = same.and_then(|b| b.effective);
                    far.map_or(Far::Unknown, Far::Effective)
                }
                _ => Far::Body,
            },
        };
        let found = match form.choice {
            Choice::Own(i) => attacks.get(i).map(|a| of(&a.weapon, Some(a.reach))),
            Choice::Weapon(i) => book.get(i).map(|w| {
                let mine = attacks.iter().find(|a| a.weapon.name == w.name);
                of(w, mine.map(|a| a.reach))
            }),
            Choice::Other if form.ranged => Some(With {
                name: String::new(),
                far: Far::Unknown,
            }),
            _ => None,
        };
        found.unwrap_or_else(none)
    }

    /// Se a lista de ações da peça mostra as armas do livro atrás de um item só: a criatura luta com os ataques dela. Abertas pelo
    /// Mestre, ou com uma delas escolhida, aparecem todas.
    pub fn folds_book(&self, piece: u32, form: &Form) -> bool {
        let creature = self
            .own(piece)
            .is_some_and(|p| p.source == Source::Creature && !p.numbers.attacks.is_empty());
        creature && !form.book && !matches!(form.choice, Choice::Weapon(_))
    }

    /// O que se soma ao 1d6 da Iniciativa da peça, se o banco o diz.
    pub fn initiative_bonus(&self, piece: u32) -> Option<i32> {
        self.own(piece)?.numbers.initiative
    }

    /// A peça como o banco a guarda, se ela veio do painel e a leitura já chegou.
    pub fn own(&self, piece: u32) -> Option<&OwnPiece> {
        self.own.iter().find(|p| p.piece == piece)
    }

    /// A linha deste número não é da peça de agora: ela é nova, ou voltou quando o pôr de outra se desfez.
    pub(super) fn forget_own(&mut self, piece: u32) {
        self.own.retain(|p| p.piece != piece);
    }

    /// O pôr da peça se desfez, e a linha dela vai sair: as frases ainda precisam do nome.
    pub(super) fn keep_gone(&mut self, piece: u32) {
        if let Some(p) = self.own(piece).cloned() {
            self.gone.retain(|g| g.piece != piece);
            self.gone.push(p);
        }
    }

    /// A linha da peça cujo pôr se desfez, enquanto o número não é de outra.
    pub(super) fn gone(&self, piece: u32) -> Option<&OwnPiece> {
        self.gone.iter().find(|p| p.piece == piece)
    }

    /// A lista do banco chegou, e vale no lugar da que havia.
    pub fn read_own(&mut self, list: Vec<OwnPiece>) {
        self.own = list;
        self.unread = Some(Vec::new());
    }

    /// O nome que só o Mestre vê, pronto para a tela (vazio: nenhum).
    pub(super) fn own_name(&self, piece: u32) -> String {
        self.own(piece)
            .map(|p| shown_name(&p.name))
            .unwrap_or_default()
    }

    /// Os eventos que entraram mudam as linhas do banco: uma peça posta ganha a dela, o desfazer do pôr a apaga, e o
    /// refazer a devolve. Tirar a peça não mexe na linha.
    pub fn own_changed(&mut self, fresh: &[Event]) -> bool {
        let turned: Vec<u32> = fresh
            .iter()
            .filter_map(|e| match &e.kind {
                EventKind::Placed { piece, .. } => Some(*piece),
                other => self.placing_turned(other),
            })
            .collect();
        if let Some(unread) = &mut self.unread {
            unread.extend(&turned);
        }
        !turned.is_empty()
    }

    /// A peça cujo pôr este evento desfez ou refez, em todas ou só nela. O evento desfeito pode ser, ele mesmo, a volta de
    /// uma peça.
    pub(super) fn placing_turned(&self, k: &EventKind) -> Option<u32> {
        let (EventKind::Reverted { seq }
        | EventKind::Restored { seq }
        | EventKind::PieceBack { seq, .. }) = *k
        else {
            return None;
        };
        match &self.at(seq)?.1.kind {
            EventKind::Placed { piece, .. } => Some(*piece),
            back @ EventKind::PieceBack { .. } => self.placing_turned(back),
            _ => None,
        }
    }

    /// O quadro da peça: o nome de cada linha e o que ela diz. Vazio, se ela não veio do painel.
    pub fn sheet_lines(&self, piece: u32) -> Vec<(&'static str, String)> {
        let Some(own) = self.own(piece) else {
            return Vec::new();
        };
        let n = &own.numbers;
        let mut out = vec![("De onde veio", own.source.told().to_owned())];
        let seen = self.people.known_name(piece).map(shown_name);
        out.push((
            "O grupo vê",
            match seen {
                None => "ainda não se leu".to_owned(),
                Some(name) if name.is_empty() => "nenhum nome".to_owned(),
                Some(name) => name,
            },
        ));
        if let Some([battle, dash, run]) = n.steps {
            out.push((
                "Anda por Tick",
                format!(
                    "{} no passo de batalha, {} no arranque e {} na corrida",
                    meters(battle),
                    meters(dash),
                    meters(run)
                ),
            ));
        }
        if let Some(c) = n.climb {
            out.push(("Escala por Tick", c.told()));
        }
        if let Some(h) = n.height {
            out.push(("Altura", meters(h)));
        }
        let swarm = !n.attacks.is_empty() && n.attacks.iter().all(|a| a.reach == Reach::Inside);
        if swarm {
            out.push(("Alcance", Reach::Inside.told()));
        } else if let Some(r) = n.reach {
            out.push(("Alcance", meters(r)));
        }
        if !n.attacks.is_empty() {
            let each: Vec<String> = n
                .attacks
                .iter()
                .map(|a| match &a.weapon.name {
                    name if swarm => name.clone(),
                    name => format!("{name} ({})", a.reach.told()),
                })
                .collect();
            out.push(("Ataques", each.join("; ")));
        }
        out
    }

    /// A Vida da peça, no mesmo quadro. Vazio, se ela não tem Vida nem o "não desmaia".
    pub fn life_lines(&self, piece: u32) -> Vec<(&'static str, String)> {
        let v = self.vitals(piece);
        let mut out = Vec::new();
        if let Some(hp) = v.hp {
            let marks = [Harm::Nonlethal, Harm::Lethal, Harm::Aggravated].map(|h| hp.mark(h));
            let [nonlethal, lethal, aggravated] = marks;
            out.push(("Vida", life::left(hp)));
            let marks = format!("{nonlethal} não letal, {lethal} letal e {aggravated} agravado");
            out.push(("Dano", marks));
            out.push(("Estado", life::state_name(hp.state()).to_owned()));
            out.push(("Penalidade", life::penalty(hp.state()).to_owned()));
            let line = life::signed(self.death_line(piece, hp));
            out.push(("Limite da morte", format!("Vida em {line} ou menos")));
        }
        if v.stays_up {
            let on = "ligado: ela não cai nem para em 0 ou menos";
            out.push(("Não desmaia", on.to_owned()));
        }
        out
    }

    /// Aliada com as intenções à mostra, a peça diz ao grupo o que ela é: só conta a que veio de ficha ou do bestiário.
    pub fn ally_tells(&self, piece: u32) -> bool {
        self.own(piece)
            .is_some_and(|p| p.source != Source::Improvised)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::place::{Origin, Placing};
    use super::super::tests::{log_through, map, uid};
    use super::super::*;
    use super::*;

    const RECORDED: &str =
        include_str!("../../../centelha-fichas-wasm/tests/fixtures/por-peca.json");

    fn recorded() -> Vec<OwnPiece> {
        let all: Value = serde_json::from_str(RECORDED).unwrap();
        let list = read_own(&all["lista"].to_string()).unwrap();
        assert_eq!(list.len(), all["lista"].as_array().unwrap().len());
        list
    }

    fn ask(f: &FakeServer) -> Vec<OwnPiece> {
        let mut p = f.aside(Aside::Own);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        match p.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(v) => read_own(&v.unwrap()).unwrap(),
            std::task::Poll::Pending => panic!("não respondeu na hora"),
        }
    }

    /// A lista gravada da conta do servidor, em linhas prontas para a tela.
    #[test]
    fn the_recorded_list_reads_as_lines() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        t.read_own(recorded());
        t.people_mut().read_names(Vec::new());
        let line = |piece, what: &str| {
            let all = t.sheet_lines(piece);
            all.into_iter().find(|(k, _)| *k == what).map(|(_, v)| v)
        };
        let said = |piece, what| line(piece, what).unwrap();
        let keys: Vec<&str> = t.sheet_lines(20).iter().map(|(k, _)| *k).collect();
        assert_eq!(
            keys,
            [
                "De onde veio",
                "O grupo vê",
                "Anda por Tick",
                "Altura",
                "Alcance",
                "Ataques"
            ]
        );
        assert_eq!(said(20, "De onde veio"), "ficha da mesa");
        assert_eq!(said(22, "De onde veio"), "bestiário");
        assert_eq!(said(25, "De onde veio"), "improvisada");
        assert_eq!(said(20, "O grupo vê"), "nenhum nome");
        assert_eq!(
            said(20, "Anda por Tick"),
            "4,00 m no passo de batalha, 5,00 m no arranque e 8,00 m na corrida"
        );
        assert_eq!(
            (said(20, "Altura"), said(20, "Alcance")),
            ("1,78 m".into(), "0,71 m".into())
        );
        assert_eq!(said(20, "Ataques"), "Punhos (0,71 m)");
        // o enxame ataca quem está no espaço dele
        assert_eq!(said(23, "Alcance"), "no espaço do alvo");
        assert_eq!(said(23, "Ataques"), "Mordida do enxame");
        assert_eq!(
            said(24, "Ataques"),
            "Garras (a fonte não diz o alcance); Mordida (a fonte não diz o alcance)"
        );
        // o arremesso não tem número na fonte, mas ela diz que é à distância
        let name = "<script>alert(1)</script>";
        let thrown = format!("{name} (2,28 m); {name} (no arremesso) (à distância)");
        assert!(
            said(26, "Ataques").starts_with(&thrown),
            "{}",
            said(26, "Ataques")
        );
        assert!(t.sheet_lines(1).is_empty(), "a que não veio do painel");
        // só a de ficha e a de criatura contam ao grupo o que são
        assert_eq!(
            [20, 22, 25, 1].map(|p| t.ally_tells(p)),
            [true, true, false, false]
        );
    }

    /// Na criatura as armas do livro ficam fechadas, até o Mestre as abrir ou uma delas estar escolhida. Na ficha e em quem não
    /// tem ataque seu, a lista é inteira.
    #[test]
    fn the_book_is_folded_only_for_the_creature() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        t.read_own(recorded());
        let new = Form::default();
        let creature = |id: u32| t.own(id).unwrap().source == Source::Creature;
        let armed = |id: u32| !t.own_weapons(id).is_empty();
        let (mut shut, mut open) = (0, 0);
        for id in t.own.iter().map(|p| p.piece) {
            assert_eq!(t.folds_book(id, &new), creature(id) && armed(id), "{id}");
            if t.folds_book(id, &new) {
                shut += 1
            } else {
                open += 1
            }
        }
        assert!(shut > 0 && open > 0);
        assert!(t.folds_book(22, &new) && !t.folds_book(1, &new));
        let pick = |choice, was: Form| Form { choice, ..new }.after(was);
        let opened = pick(Choice::Book, new);
        assert_eq!((opened.choice, opened.book), (Choice::Nothing, true));
        assert!(!t.folds_book(22, &opened));
        // aberta, fica aberta
        assert!(!t.folds_book(22, &pick(Choice::Own(0), opened)));
        assert!(t.folds_book(22, &pick(Choice::Own(0), new)));
        assert!(!t.folds_book(22, &pick(Choice::Weapon(3), new)));
    }

    /// Os ataques da ficha se declaram como as armas do livro, e o que não tem régua diz o que fazer.
    #[test]
    fn the_attacks_of_the_sheet_are_declared_by_name() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        t.read_own(recorded());
        let bite = t.own_weapons(22);
        assert_eq!(bite.len(), 1);
        assert_eq!(
            (bite[0].name.as_str(), bite[0].line.clone()),
            ("Mordida", Ok((2, 1, 3)))
        );
        assert_eq!((bite[0].flurry_cap, bite[0].ranged), (3, false));
        assert!(t.own_weapons(26)[1].ranged, "o arremesso");
        assert!(t.own_weapons(1).is_empty());
        let form = |choice| Form {
            choice,
            ..Form::default()
        };
        let mut f = form(Choice::Own(0));
        let plan = f.action(&[], &bite).unwrap().unwrap().timing;
        assert_eq!((plan.windup(), plan.blows(), plan.recovery()), (2, 1, 3));
        assert_eq!(f.weapon(&[], &bite), Some("Mordida"));
        f.with.flurry = 4;
        assert!(
            f.action(&[], &bite).unwrap().is_err(),
            "passou do teto do ataque"
        );
        assert!(form(Choice::Own(1)).action(&[], &bite).is_none());
        // o que o servidor manda sem régua
        let list = r#"[{"peca":3,"nome":"","origem":"criatura","numeros":{"ataques":[{"nome":"Cauda","regua":null,"alcance":90}]}}]"#;
        t.read_own(read_own(list).unwrap());
        let tail = t.own_weapons(3);
        assert_eq!(
            form(Choice::Own(0)).action(&[], &tail),
            Some(Err(NO_LINE.to_owned()))
        );
        assert_eq!(tail[0].flurry_cap, 1);
    }

    /// A régua diz de que alcance fala: o do ataque escolhido, a Efetiva da arma de longe, ou, sem nada escolhido, o da peça.
    #[test]
    fn the_ruler_speaks_of_the_chosen_weapon() {
        use crate::mesa::scene_of;
        use crate::names::Tags;
        let weapon = |name: &str, ranged, effective| Weapon {
            name: name.to_owned(),
            line: Ok((3, 1, 1)),
            flurry_cap: 1,
            ranged,
            reload: false,
            effective,
        };
        let book = [
            weapon("Arco Curto", true, Some(3000)),
            weapon("Espada", false, None),
            weapon("Zarabatana", true, None),
        ];
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(30)).unwrap();
        // a mordida do lobo gravado, na peça 1
        let mut wolf = recorded();
        wolf.retain(|p| p.piece == 22);
        wolf[0].piece = 1;
        t.read_own(wolf);
        let (scene, ids) = scene_of(&t, &[], &mut Tags::default());
        let tiles = crate::board::Board::new(&scene);
        let at = |id| ids.iter().position(|&n| n == id).unwrap();
        let said = |choice, ranged| {
            let form = Form {
                choice,
                ranged,
                ..Form::default()
            };
            let mut aim = crate::aim::Aim::default();
            aim.with = Some(t.armed_with(1, &form, &book));
            let far = (0..scene.pieces.len())
                .filter(|&i| i != at(1))
                .max_by_key(|&i| {
                    let (a, b) = (scene.pieces[at(1)].cm, scene.pieces[i].cm);
                    (a.0 - b.0).pow(2) + (a.1 - b.1).pow(2)
                });
            aim.read_strike(&scene, &tiles, tiles.sight(), Some((at(1), far.unwrap())));
            let text = aim.strike_text(&scene).unwrap();
            text.split(" · ").nth(1).unwrap().to_owned()
        };
        let body = format!(
            "{},{:02}",
            scene.pieces[at(1)].reach / 100,
            scene.pieces[at(1)].reach % 100
        );
        assert_eq!(said(Choice::Own(0), false), "Mordida: não alcança (0,47 m)");
        assert_eq!(
            said(Choice::Weapon(0), false),
            "Arco Curto: dentro da Efetiva (30,00 m)"
        );
        assert_eq!(
            said(Choice::Weapon(1), false),
            format!("não alcança com o alcance da peça ({body} m, sem contar Espada)")
        );
        assert_eq!(
            said(Choice::Weapon(2), false),
            "Zarabatana: de longe, de alcance não dito"
        );
        assert_eq!(
            said(Choice::Other, true),
            "arma de longe, de alcance não dito"
        );
        assert_eq!(
            said(Choice::Other, false),
            format!("não alcança com o alcance da peça ({body} m)")
        );
    }

    #[test]
    fn the_initiative_is_a_die_and_the_sheet() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        t.read_own(recorded());
        // Raciocínio 2 e Prontidão 3
        assert_eq!(
            (t.initiative_bonus(22), t.initiative_bonus(1)),
            (Some(5), None)
        );
        assert_eq!(roll_initiative(5, 0.0), (6, 1));
        assert_eq!(roll_initiative(5, 0.5), (9, 4));
        assert_eq!(roll_initiative(5, 0.999_999), (11, 6));
        assert_eq!(roll_initiative(5, 1.0), (11, 6));
        let mut faces = [0; 6];
        for n in 0..600 {
            faces[usize::from(roll_initiative(0, f64::from(n) / 600.0).1) - 1] += 1;
        }
        assert_eq!(faces, [100; 6]);
    }

    /// O que falta não vira linha, e a linha que não se lê não leva as outras.
    #[test]
    fn what_is_missing_does_not_break_the_list() {
        let list = json!([
            { "peca": 1, "nome": "A", "origem": "ficha", "numeros": null },
            { "peca": 2, "nome": "B", "origem": "do_futuro", "numeros": {} },
            { "nome": "sem número", "origem": "ficha" },
            { "peca": 3, "nome": null, "origem": "criatura", "numeros": { "altura": 90 } },
        ]);
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        t.read_own(read_own(&list.to_string()).unwrap());
        assert_eq!(t.sheet_lines(1).len(), 2);
        assert!(t.sheet_lines(2).is_empty());
        assert_eq!(
            t.sheet_lines(3).last(),
            Some(&("Altura", "0,90 m".to_owned()))
        );
        assert_eq!(t.label(3), "Peça 3");
        // um ataque do enxame não faz dos outros um alcance só
        let mixed = r#"[{"peca":3,"nome":"","origem":"criatura","numeros":{"alcance":50,"ataques":[{"nome":"Nuvem","alcance":10,"no_espaco":true},{"nome":"Garra","alcance":50,"no_espaco":false}]}}]"#;
        t.read_own(read_own(mixed).unwrap());
        assert_eq!(
            t.sheet_lines(3)[2..],
            [
                ("Alcance", "0,50 m".to_owned()),
                (
                    "Ataques",
                    "Nuvem (no espaço do alvo); Garra (0,50 m)".to_owned()
                )
            ]
        );
        assert_eq!(read_own("null"), None);
        assert_eq!(read_own(r#"{"message":"x"}"#), None);
    }

    /// Os nomes públicos vêm de outra leitura: sem ela, o quadro não diz que não há nome.
    #[test]
    fn the_name_the_group_sees_waits_for_its_own_read() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        t.read_own(recorded());
        let seen = |t: &Table, piece| t.sheet_lines(piece)[1].1.clone();
        assert_eq!(seen(&t, 20), "ainda não se leu");
        // o gravado nesta tela aparece antes da leitura, e o apagado também
        t.people_mut().named(20, "Fera");
        t.people_mut().named(21, "");
        assert_eq!(seen(&t, 20), "Fera");
        assert_eq!(seen(&t, 21), "nenhum nome");
        assert_eq!(seen(&t, 22), "ainda não se leu");
        let names = read_notes(r#"[{"peca":22,"texto":"Vulto"}]"#).unwrap();
        t.people_mut().read_names(names);
        assert_eq!(seen(&t, 22), "Vulto");
        assert_eq!(seen(&t, 23), "nenhum nome");
    }

    /// O número reusado num histórico de antes: tirar a peça, pôr outra com o número dela e desfazer as duas coisas. A leitura
    /// da lista falha depois do desfazer, e a peça de antes volta sem o nome nem os números da outra.
    #[test]
    fn the_piece_that_returns_does_not_take_the_row_of_the_other() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        let piece = 2;
        let go = |t: &mut Table, i: &Intent| {
            let events = t.preview(i).unwrap();
            let fresh = t.take_fresh(events).unwrap();
            t.own_changed(&fresh)
        };
        go(&mut t, &remove_intent(piece));
        let new = NewPiece {
            at: Point::new(300, 380).unwrap(),
            side: 1,
            owner: Owner::Master,
            hidden: false,
        };
        assert!(go(&mut t, &place_intent(piece, &new).unwrap()));
        let mut row = recorded().remove(2);
        row.piece = piece;
        t.read_own(vec![row]);
        assert_eq!(t.label(piece), "Peça 2 · Lobo cinzento");
        for asks in [true, false] {
            let undo = undo_intent(t.last_valid().unwrap());
            assert_eq!(go(&mut t, &undo), asks);
        }
        assert!(t.piece(piece).is_some());
        assert_eq!(t.label(piece), "Peça 2");
        assert!(t.sheet_lines(piece).is_empty());
        // refazer o tirar não mexe na linha; refazer o pôr a devolve, e a lista se lê de novo
        for asks in [false, true] {
            let undone = history(0, t.log()).unwrap().undone;
            let redo = Intent::Restore {
                seq: *undone.last().unwrap(),
            };
            assert_eq!(go(&mut t, &redo), asks);
        }
        assert!(t.piece(piece).is_some());
        assert_eq!(t.label(piece), "Peça 2");
    }

    /// O pôr que se desfaz só na peça: ela sai com o nome na frase, e a linha dela se lê de novo. Também quando se desfaz esse
    /// desfazer. A volta de outra mudança não mexe na linha.
    #[test]
    fn the_piece_that_leaves_alone_keeps_its_name_in_the_words() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        let go = |t: &mut Table, i: &Intent| {
            let events = t.preview(i).unwrap();
            let fresh = t.take_fresh(events).unwrap();
            let last = capital(&t.event_line(&fresh[0].kind));
            (t.own_changed(&fresh), last)
        };
        let piece = t.next_number();
        let new = NewPiece {
            at: Point::new(300, 380).unwrap(),
            side: 1,
            owner: Owner::Master,
            hidden: false,
        };
        go(&mut t, &place_intent(piece, &new).unwrap());
        let mut row = recorded().remove(2);
        row.piece = piece;
        t.read_own(vec![row.clone()]);
        let undo = Intent::UndoPiece { piece };
        let redo = Intent::RedoPiece { piece };
        let out = "Só em Lobo cinzento, desfeito: Lobo cinzento entrou no mapa. Lobo cinzento saiu do mapa.";
        assert_eq!(go(&mut t, &undo), (true, out.to_owned()));
        assert!(t.own(piece).is_none() && t.piece(piece).is_none());
        let back = "Só em Lobo cinzento, refeito: Lobo cinzento entrou no mapa.";
        assert_eq!(go(&mut t, &redo), (true, back.to_owned()));
        t.read_own(vec![row]);
        // o desfazer de todos sobre a volta dela
        let all = undo_intent(t.last_valid().unwrap());
        assert!(go(&mut t, &all).0);
        assert!(t.piece(piece).is_none() && t.own(piece).is_none());
        let all = undo_intent(t.last_valid().unwrap());
        assert!(go(&mut t, &all).0);
        assert!(t.piece(piece).is_some());
        // a escondida que se mostra
        go(&mut t, &hide_intent(piece, false));
        assert!(!go(&mut t, &undo).0);
    }

    /// O nome do Mestre vem antes; o que o grupo vê fica ao lado, no rótulo inteiro, só quando é outro.
    #[test]
    fn the_masters_name_comes_first() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(30)).unwrap();
        let own = |piece, name: &str| OwnPiece {
            piece,
            name: name.to_owned(),
            source: Source::Creature,
            sheet: None,
            creature: None,
            numbers: Numbers::default(),
        };
        t.read_own(vec![own(1, "Corvo"), own(4, "Lobo")]);
        t.meet(read_players(r#"[{"seq":1,"peca":7,"texto":"Ana"}]"#).unwrap());
        assert_eq!(t.label(1), "Peça 1 · Corvo (Ana)");
        assert_eq!(t.full_label(4), "Peça 4 · Lobo · escondida");
        t.people_mut().named(4, "Fera");
        assert_eq!(t.label(4), "Peça 4 · Lobo · escondida");
        assert_eq!(
            t.full_label(4),
            "Peça 4 · Lobo · escondida · o grupo vê Fera"
        );
        assert_eq!(t.sheet_lines(4)[1], ("O grupo vê", "Fera".to_owned()));
        t.people_mut().named(4, "Lobo");
        assert_eq!(t.full_label(4), "Peça 4 · Lobo · escondida");
        // sem nome do Mestre, vale o que o grupo vê
        t.read_own(Vec::new());
        assert_eq!(t.full_label(4), "Peça 4 · Lobo · escondida");
    }

    /// O Mestre vê a imagem da criatura de que a peça veio, seja qual for o nome à mostra; na que não veio de uma, a do nome
    /// que o grupo vê.
    #[test]
    fn the_picture_is_of_the_creature_or_of_the_name_on_show() {
        let row = |id: &str, name: &str, src: &str| [id, name, src].map(str::to_owned);
        let gallery = Gallery::new([row("lobo", "Lobo", "/lobo"), row("xorn", "Xorn", "/xorn")]);
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(30)).unwrap();
        let mut wolf = recorded().remove(2);
        assert_eq!(wolf.creature.as_deref(), Some("lobo"));
        let mut made = recorded().remove(5);
        assert_eq!(made.creature, None);
        (wolf.piece, made.piece) = (4, 1);
        t.people_mut().named(4, "Xorn");
        assert_eq!(t.picture(4, &gallery), None, "antes da primeira leitura");
        t.read_own(vec![wolf, made]);
        assert_eq!(t.picture(4, &gallery), Some("/lobo"));
        assert_eq!(t.picture(1, &gallery), None);
        for piece in [1, 4] {
            t.people_mut().named(piece, "Xorn 2");
        }
        assert_eq!(t.picture(4, &gallery), Some("/lobo"));
        assert_eq!(t.picture(1, &gallery), Some("/xorn"));
        t.people_mut().named(1, "Fera");
        assert_eq!(t.picture(1, &gallery), None);
    }

    /// A leitura se repete quando uma peça entra e quando o pôr dela se desfaz, e só então. Tirar guarda a linha.
    #[test]
    fn placing_and_undoing_it_read_the_list_again() {
        let f = FakeServer::new(&map(), Mode::Pgr, &log_through(4))
            .unwrap()
            .with_placings(RECORDED)
            .unwrap();
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        let mut turn = 0;
        let mut go = |t: &mut Table, reply: &dyn Fn(&str) -> String| {
            turn += 1;
            let Ok(Reply::Events { events, .. }) = read_reply(&reply(&uid(turn))) else {
                panic!("recusado");
            };
            let fresh = t.take_fresh(events).unwrap();
            t.own_changed(&fresh)
        };
        let number = t.next_number();
        let wolf = Placing {
            name: "Lobo".to_owned(),
            side: 1,
            owner: Owner::Master,
            hidden: true,
            origin: Origin::Creature("lobo".to_owned()),
            reach: None,
            climb: None,
            radius: 16,
        };
        let request = wolf.request(number, Point::new(300, 380).unwrap());
        // a criatura posta com o nome público de outra: nenhuma imagem até a leitura dela chegar
        let row = |id: &str, name: &str| [id, name, id].map(str::to_owned);
        let gallery = Gallery::new([row("lobo", "Lobo"), row("xorn", "Xorn")]);
        t.read_own(Vec::new());
        assert!(go(&mut t, &|id| f.answer_placing(&request, id)));
        t.people_mut().named(number, "Xorn");
        t.people_mut().named(1, "Xorn");
        assert_eq!(t.picture(number, &gallery), None);
        assert_eq!(t.picture(1, &gallery), Some("xorn"), "a que já se leu");
        t.read_own(ask(&f));
        assert_eq!(t.picture(number, &gallery), Some("lobo"));
        t.people_mut().named(number, "");
        assert_eq!(t.label(number), format!("Peça {number} · Lobo · escondida"));
        let send = |i: Intent| {
            let text = intent_text(&i).unwrap();
            let f = &f;
            move |id: &str| f.answer(&text, id)
        };
        assert!(!go(&mut t, &send(remove_intent(number))));
        assert_eq!(ask(&f).len(), 1, "a tirada guarda a linha");
        let undo = |t: &Table| send(undo_intent(t.last_valid().unwrap()));
        let back = undo(&t);
        assert!(!go(&mut t, &back), "desfazer o tirar não mexe na linha");
        let gone = undo(&t);
        assert!(go(&mut t, &gone), "desfazer o pôr apaga a linha");
        assert!(ask(&f).is_empty());
        let redo = |t: &Table| send(t.redo_next().unwrap());
        let back = redo(&t);
        assert!(go(&mut t, &back), "refazer o pôr devolve a linha");
        t.read_own(ask(&f));
        assert_eq!(t.label(number), format!("Peça {number} · Lobo · escondida"));
    }

    /// A peça nova com o número de outra não herda a linha dela enquanto a leitura não chega.
    #[test]
    fn a_new_piece_does_not_inherit_the_row() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        let mut row = recorded().remove(0);
        row.piece = 9;
        t.read_own(vec![row]);
        let new = NewPiece {
            at: Point::new(300, 380).unwrap(),
            side: 1,
            owner: Owner::Master,
            hidden: false,
        };
        let events = t.preview(&place_intent(9, &new).unwrap()).unwrap();
        t.take_fresh(events).unwrap();
        assert_eq!(t.own(9), None);
    }
}
