//! As peças postas pelo painel, como o banco as guarda para o Mestre (F7d): o nome que só ele vê, de onde a peça veio e os
//! números dela. Nada disto é evento, nem entra no estado, nem vai aos jogadores.

use centelha_grid::board::{Event, EventKind};

use super::{Table, array_items, comma, json_string, object_fields};
use crate::combat::shown_name;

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
    fn told(self) -> String {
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
    pub height: Option<i64>,
    pub reach: Option<i64>,
    /// O nome de cada ataque e até onde ele chega.
    pub attacks: Vec<(String, Reach)>,
}

/// Uma peça do Mestre, como o banco a guarda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnPiece {
    pub piece: u32,
    pub name: String,
    pub source: Source,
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
    Numbers {
        steps,
        height: cm(f, "altura"),
        reach: cm(f, "alcance"),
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
                Some((of(&a, "nome").and_then(json_string)?, reach))
            })
            .collect(),
    }
}

impl Table {
    /// A peça como o banco a guarda, se ela veio do painel e a leitura já chegou.
    pub fn own(&self, piece: u32) -> Option<&OwnPiece> {
        self.own.iter().find(|p| p.piece == piece)
    }

    /// A linha deste número não é da peça de agora: ela é nova, ou voltou quando o pôr de outra se desfez.
    pub(super) fn forget_own(&mut self, piece: u32) {
        self.own.retain(|p| p.piece != piece);
    }

    /// A lista do banco chegou, e vale no lugar da que havia.
    pub fn read_own(&mut self, list: Vec<OwnPiece>) {
        self.own = list;
    }

    /// O nome que só o Mestre vê, pronto para a tela (vazio: nenhum).
    pub(super) fn own_name(&self, piece: u32) -> String {
        self.own(piece)
            .map(|p| shown_name(&p.name))
            .unwrap_or_default()
    }

    /// Os eventos que entraram mudam as linhas do banco: uma peça posta ganha a dela, e o desfazer do pôr a apaga. O refazer,
    /// quando o motor o tiver, devolve a linha e também conta aqui. Tirar a peça não mexe na linha.
    pub fn own_changed(&self, fresh: &[Event]) -> bool {
        fresh
            .iter()
            .any(|e| matches!(e.kind, EventKind::Placed { .. }) || self.unplaced(&e.kind).is_some())
    }

    /// A peça cujo pôr este evento desfez.
    pub(super) fn unplaced(&self, k: &EventKind) -> Option<u32> {
        let EventKind::Reverted { seq } = *k else {
            return None;
        };
        match self.at(seq)?.1.kind {
            EventKind::Placed { piece, .. } => Some(piece),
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
        if let Some(h) = n.height {
            out.push(("Altura", meters(h)));
        }
        let swarm = !n.attacks.is_empty() && n.attacks.iter().all(|(_, r)| *r == Reach::Inside);
        if swarm {
            out.push(("Alcance", Reach::Inside.told()));
        } else if let Some(r) = n.reach {
            out.push(("Alcance", meters(r)));
        }
        if !n.attacks.is_empty() {
            let each: Vec<String> = n
                .attacks
                .iter()
                .map(|(name, reach)| match shown_name(name) {
                    name if swarm => name,
                    name => format!("{name} ({})", reach.told()),
                })
                .collect();
            out.push(("Ataques", each.join("; ")));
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
    }

    /// O nome do Mestre vem antes; o que o grupo vê fica ao lado, no rótulo inteiro, só quando é outro.
    #[test]
    fn the_masters_name_comes_first() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(30)).unwrap();
        let own = |piece, name: &str| OwnPiece {
            piece,
            name: name.to_owned(),
            source: Source::Creature,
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
            radius: 16,
        };
        let request = wolf.request(number, Point::new(300, 380).unwrap());
        assert!(go(&mut t, &|id| f.answer_placing(&request, id)));
        t.read_own(ask(&f));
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
