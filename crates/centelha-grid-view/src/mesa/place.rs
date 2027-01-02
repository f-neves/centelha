//! Pôr uma peça (F7d): de onde ela vem (a ficha da mesa, a criatura do bestiário ou a improvisada), o pedido que a tela
//! manda, as listas que o painel mostra e o que dizer da resposta. Os números da peça são conta do servidor: aqui só há o
//! raio da base, para a prévia no tabuleiro.

use centelha_grid::Point;
use centelha_grid::board::{Intent, Owner};

use super::{
    NAME_MAX, NewPiece, array_items, comma, json_quoted, json_string, object_fields, place_intent,
};
use crate::art::folded;
use crate::combat::shown_name;

/// O raio da base de quem é Médio, e o de quem é Pequeno, em centímetros.
pub const MEDIUM_CM: i32 = 23;
pub const SMALL_CM: i32 = 15;

/// O maior alcance que o servidor aceita, em centímetros.
pub const REACH_MAX: u32 = 100_000;

/// Os limites da improvisada: o Raciocínio e a Prontidão vão de 0 a 6, e a Destreza, de 1 a 7.
pub const TRAIT_MAX: u32 = 6;
pub const DEXTERITY_MAX: u32 = 7;

/// O servidor não sabe o alcance da criatura: quem diz é o Mestre.
pub const REACH_MISSING: &str = "falta_alcance";

/// De onde a peça vem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// A ficha, pelo id do personagem.
    Sheet(String),
    /// A criatura, pelo id do bestiário.
    Creature(String),
    /// Os três números que o Mestre digitou.
    Improvised {
        wits: u32,
        alertness: u32,
        dexterity: u32,
    },
}

/// A peça que o Mestre preparou no painel. Falta só o lugar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placing {
    /// O nome que só o Mestre vê.
    pub name: String,
    pub side: u32,
    pub owner: Owner,
    pub hidden: bool,
    pub origin: Origin,
    /// O alcance em centímetros, só depois de o servidor o pedir.
    pub reach: Option<u32>,
    /// A escalada que o Mestre viu no painel, mudada ou não; `Some(None)` a tira. Nada, se a tela não sabe se a criatura escala: vale a
    /// que o servidor tem.
    pub climb: Option<Option<Climb>>,
    /// O raio da base, para a prévia.
    pub radius: i32,
}

/// Como a peça anda na parede, em centímetros por Tick, e se vai ao teto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Climb {
    pub battle: u32,
    pub dash: u32,
    pub run: u32,
    pub ceiling: bool,
}

impl Climb {
    /// Com o passo de batalha `battle`. Mudado, vale também correndo, como na criatura que só tem um.
    #[must_use]
    pub fn with(self, battle: u32, ceiling: bool) -> Self {
        let same = battle == self.battle;
        Self {
            battle,
            dash: if same { self.dash } else { battle },
            run: if same { self.run } else { battle },
            ceiling,
        }
    }

    /// "2,00 m, na parede e no teto".
    pub fn told(self) -> String {
        let m = |cm: u32| format!("{} m", comma(i64::from(cm), 100, 2));
        let steps = if self.dash == self.battle && self.run == self.battle {
            m(self.battle)
        } else {
            format!(
                "{} no passo de batalha, {} no arranque e {} na corrida",
                m(self.battle),
                m(self.dash),
                m(self.run)
            )
        };
        let end = if self.ceiling {
            "na parede e no teto"
        } else {
            "só na parede"
        };
        format!("{steps}, {end}")
    }
}

/// A `escalada` dos números da peça.
pub fn read_climb(text: &str) -> Option<Climb> {
    let f = object_fields(text)?;
    let cm = |k| value_of(&f, k)?.parse().ok();
    Some(Climb {
        battle: cm("batalha")?,
        dash: cm("arranque")?,
        run: cm("corrida")?,
        ceiling: value_of(&f, "teto")? == "true",
    })
}

impl Placing {
    /// O que ainda falta para mandar, em frase.
    ///
    /// # Errors
    ///
    /// A frase do que falta.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.name.is_empty() {
            return Err("Escreva o nome da peça.");
        }
        match &self.origin {
            Origin::Sheet(id) if id.is_empty() => return Err("Escolha a ficha."),
            Origin::Creature(id) if id.is_empty() => return Err("Escolha a criatura."),
            Origin::Improvised {
                wits,
                alertness,
                dexterity,
            } if *wits > TRAIT_MAX
                || *alertness > TRAIT_MAX
                || !(1..=DEXTERITY_MAX).contains(dexterity) =>
            {
                return Err("Raciocínio e Prontidão vão de 0 a 6, e a Destreza, de 1 a 7.");
            }
            _ => {}
        }
        if self.reach.is_some_and(|r| !(1..=REACH_MAX).contains(&r)) {
            return Err("O alcance vai de 1 a 100.000 centímetros.");
        }
        if let Some(Some(c)) = self.climb
            && !(1..=REACH_MAX).contains(&c.battle)
        {
            return Err("O passo na parede vai de 1 a 100.000 centímetros.");
        }
        Ok(())
    }

    /// O corpo do pedido: a peça `number` no ponto `at`.
    pub fn request(&self, number: u32, at: Point) -> String {
        let owner = match self.owner {
            Owner::Master => "\"mestre\"".to_owned(),
            Owner::Player(n) => n.to_string(),
        };
        let origin = match &self.origin {
            Origin::Sheet(id) => format!("{{\"tipo\":\"ficha\",\"id\":{}}}", json_quoted(id)),
            Origin::Creature(id) => format!("{{\"tipo\":\"criatura\",\"id\":{}}}", json_quoted(id)),
            Origin::Improvised {
                wits,
                alertness,
                dexterity,
            } => format!(
                "{{\"tipo\":\"improvisada\",\"raciocinio\":{wits},\"prontidao\":{alertness},\"destreza\":{dexterity}}}"
            ),
        };
        let reach = self
            .reach
            .map(|r| format!(",\"alcance\":{r}"))
            .unwrap_or_default();
        let climb = match self.climb {
            None => String::new(),
            Some(None) => ",\"escalada\":null".to_owned(),
            Some(Some(c)) => format!(
                ",\"escalada\":{{\"batalha\":{},\"arranque\":{},\"corrida\":{},\"teto\":{}}}",
                c.battle, c.dash, c.run, c.ceiling
            ),
        };
        format!(
            "{{\"peca\":{number},\"nome\":{},\"pos\":[{},{}],\"direcao\":[1,0],\"lado\":{},\"dono\":{owner},\"escondida\":{},\"origem\":{origin}{reach}{climb}}}",
            json_quoted(&self.name),
            at.x(),
            at.y(),
            self.side,
            self.hidden,
        )
    }

    /// O gesto que o motor confere na prévia: um corpo provisório com o lado, o dono e a base desta peça.
    pub fn trial(&self, number: u32, at: Point) -> Option<Intent> {
        let mut trial = place_intent(
            number,
            &NewPiece {
                at,
                side: self.side,
                owner: self.owner,
                hidden: self.hidden,
            },
        )?;
        if let Intent::Place { body, .. } | Intent::PlaceHidden { body, .. } = &mut trial {
            body.radius = self.radius;
        }
        Some(trial)
    }
}

// ------------------------------------------------------------ as listas do painel

/// Uma criatura do bestiário, na lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Creature {
    pub id: String,
    pub name: String,
    pub radius: i32,
}

/// Uma ficha da mesa, na lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub id: String,
    pub name: String,
    /// O número do jogador dono dela, se ele está na mesa.
    pub owner: Option<u32>,
    pub status: String,
    /// O nome da vaga: ficha sem jogador, que só entra como peça do Mestre.
    pub opening: Option<String>,
    pub radius: i32,
}

/// O campo `k` de um objeto, como texto (nada, se não é texto).
fn text_of(fields: &[(String, String)], k: &str) -> Option<String> {
    json_string(value_of(fields, k)?)
}

fn value_of<'a>(fields: &'a [(String, String)], k: &str) -> Option<&'a str> {
    fields.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

/// As criaturas de `dados/mesa-bestiario.json`. Nada, se o texto não é uma lista.
pub fn read_creatures(text: &str) -> Option<Vec<Creature>> {
    let list = array_items(text)?
        .iter()
        .filter_map(|c| {
            let f = object_fields(c)?;
            Some(Creature {
                id: text_of(&f, "id")?,
                name: text_of(&f, "nome")?,
                radius: value_of(&f, "raio")
                    .and_then(|r| r.parse().ok())
                    .unwrap_or(MEDIUM_CM),
            })
        })
        .collect();
    Some(list)
}

/// As fichas que [`super::Aside::Sheets`] devolve. Nada, se o texto não é uma lista.
pub fn read_sheets(text: &str) -> Option<Vec<Sheet>> {
    let list = array_items(text)?
        .iter()
        .filter_map(|s| {
            let f = object_fields(s)?;
            Some(Sheet {
                id: text_of(&f, "id")?,
                name: text_of(&f, "nome").unwrap_or_default(),
                owner: value_of(&f, "dono").and_then(|n| n.parse().ok()),
                status: text_of(&f, "status").unwrap_or_default(),
                opening: text_of(&f, "vaga"),
                radius: ancestry_radius(&text_of(&f, "raca").unwrap_or_default()),
            })
        })
        .collect();
    Some(list)
}

/// O raio da base pela Raça da ficha: as Pequenas, e o Médio para todas as outras (e para a ficha sem Raça).
pub fn ancestry_radius(ancestry: &str) -> i32 {
    match ancestry {
        "gnomo" | "halfling" => SMALL_CM,
        _ => MEDIUM_CM,
    }
}

impl Sheet {
    /// O nome que a tela sugere para a peça.
    pub fn suggested(&self) -> &str {
        let own = self.name.trim();
        match &self.opening {
            Some(o) if own.is_empty() => o.trim(),
            _ => own,
        }
    }

    /// A linha da ficha na lista: o nome, de quem ela é (`player`) e a situação.
    pub fn label(&self, player: Option<&str>) -> String {
        let name = shown_name(self.suggested());
        let mut t = if name.is_empty() {
            "Ficha sem nome".to_owned()
        } else {
            name
        };
        if self.opening.is_some() {
            t.push_str(" · vaga");
        } else if let Some(p) = player.map(shown_name).filter(|p| !p.is_empty()) {
            t.push_str(" · ");
            t.push_str(&p);
        }
        if !self.status.is_empty() {
            t.push_str(" · ");
            t.push_str(&self.status);
        }
        t
    }
}

/// As criaturas cujo nome tem o que se procura, sem ligar para acento nem maiúscula: primeiro as que começam por ele.
/// Procurar por nada dá todas.
pub fn search<'a>(list: &'a [Creature], what: &str) -> Vec<&'a Creature> {
    let what = folded(what.trim());
    let (mut first, mut rest) = (Vec::new(), Vec::new());
    for c in list {
        let name = folded(&c.name);
        if name.starts_with(&what) {
            first.push(c);
        } else if name.contains(&what) {
            rest.push(c);
        }
    }
    first.append(&mut rest);
    first
}

/// O nome no tamanho que o servidor aceita, sem caractere de controle nem espaço nas pontas.
pub fn fit_name(text: &str) -> String {
    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
    let cut: String = clean.trim().chars().take(NAME_MAX).collect();
    cut.trim_end().to_owned()
}

/// O nome para a próxima peça: `name`, ou, se já há uma com ele, com o número seguinte ("Lobo", "Lobo 2", "Lobo 3").
pub fn next_name(name: &str, used: &[String]) -> String {
    let name = fit_name(name);
    if name.is_empty() || !used.contains(&name) {
        return name;
    }
    let stem = match name.rsplit_once(' ') {
        Some((stem, n)) if !stem.is_empty() && n.parse::<u32>().is_ok_and(|n| n > 1) => stem,
        _ => &name,
    };
    (2u32..)
        .map(|n| {
            let tail = format!(" {n}");
            let room = NAME_MAX.saturating_sub(tail.len());
            let cut: String = stem.chars().take(room).collect();
            cut.trim_end().to_owned() + &tail
        })
        .find(|t| !used.contains(t))
        .unwrap_or(name)
}

// ------------------------------------------------------------ a resposta

/// A peça que o servidor pôs: o número, o nome e o que ele avisa dela, em frases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub piece: u32,
    pub name: String,
    pub notes: Vec<String>,
}

impl Placed {
    /// A linha do registro.
    pub fn line(&self) -> String {
        let name = shown_name(&self.name);
        if name.is_empty() {
            format!("A peça {} não tem nome.", self.piece)
        } else {
            format!("A peça {} é {name}. Só você vê este nome.", self.piece)
        }
    }
}

/// A peça na resposta do servidor. Nada na repetição de um pedido cuja peça já saiu, e na recusa.
pub fn read_placed(reply: &str) -> Option<Placed> {
    let fields = object_fields(reply)?;
    let piece = object_fields(value_of(&fields, "peca")?)?;
    let numbers = object_fields(value_of(&piece, "numeros")?).unwrap_or_default();
    let height = value_of(&numbers, "altura").and_then(|v| v.parse().ok());
    let notes = value_of(&numbers, "avisos")
        .and_then(array_items)
        .unwrap_or_default();
    Some(Placed {
        piece: value_of(&piece, "peca")?.parse().ok()?,
        name: text_of(&piece, "nome").unwrap_or_default(),
        notes: notes
            .iter()
            .filter_map(|n| note_line(&object_fields(n)?, height))
            .collect(),
    })
}

/// O aviso do servidor, em frase. O que esta página não conhece fica de fora: ele não impede nada.
fn note_line(note: &[(String, String)], height: Option<i64>) -> Option<String> {
    let attack = text_of(note, "ataque").map(|a| shown_name(&a));
    let attack = attack.as_deref().unwrap_or("O ataque");
    Some(match text_of(note, "codigo")?.as_str() {
        "altura_padrao" => match height {
            Some(h) => format!("A ficha não diz a altura; entrou {} m.", comma(h, 100, 2)),
            None => "A ficha não diz a altura; entrou a da Raça.".to_owned(),
        },
        "passos_de_outro_modo" => match text_of(note, "modo").map(|m| shown_name(&m)) {
            Some(mode) => format!("Não anda em terra; os passos são os de {mode}."),
            None => "Não anda em terra; os passos são os de outro modo.".to_owned(),
        },
        "corpo_de_um_individuo" => "É um enxame; a altura é a de um só.".to_owned(),
        "sem_alcance" => "A fonte não diz o alcance; vale o que você digitou.".to_owned(),
        "sem_ataque" => "Não tem ataque na fonte.".to_owned(),
        "ataque_sem_alcance" => format!("{attack}: a fonte não diz o alcance deste ataque."),
        "ataque_sem_regua" => {
            format!("{attack}: este ataque não tem linha no livro; digite a régua.")
        }
        "arma_diferente_do_livro" => {
            format!("{attack}: a arma da ficha não é igual à do livro; confira a régua.")
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use centelha_grid::clock::Mode;
    use serde_json::Value;

    use super::super::tests::{log_through, map, uid};
    use super::super::{FakeServer, Reply, read_reply};
    use super::*;

    const RECORDED: &str =
        include_str!("../../../centelha-fichas-wasm/tests/fixtures/por-peca.json");

    fn recorded() -> Value {
        serde_json::from_str(RECORDED).unwrap()
    }

    fn placing_of(request: &Value) -> Placing {
        let origin = &request["origem"];
        let id = || origin["id"].as_str().unwrap().to_owned();
        let n = |v: &Value| u32::try_from(v.as_u64().unwrap()).unwrap();
        Placing {
            name: request["nome"].as_str().unwrap().to_owned(),
            side: n(&request["lado"]),
            owner: request["dono"]
                .as_u64()
                .map_or(Owner::Master, |n| Owner::Player(u32::try_from(n).unwrap())),
            hidden: request["escondida"].as_bool().unwrap(),
            origin: match origin["tipo"].as_str().unwrap() {
                "ficha" => Origin::Sheet(id()),
                "criatura" => Origin::Creature(id()),
                _ => Origin::Improvised {
                    wits: n(&origin["raciocinio"]),
                    alertness: n(&origin["prontidao"]),
                    dexterity: n(&origin["destreza"]),
                },
            },
            reach: request.get("alcance").map(n),
            climb: None,
            radius: MEDIUM_CM,
        }
    }

    fn body_of(request: &Value) -> String {
        let at = |i: usize| i32::try_from(request["pos"][i].as_i64().unwrap()).unwrap();
        let number = u32::try_from(request["peca"].as_u64().unwrap()).unwrap();
        placing_of(request).request(number, Point::new(at(0), at(1)).unwrap())
    }

    /// O corpo de cada pedido é o do arquivo gravado com o servidor, campo a campo e na mesma ordem.
    #[test]
    fn every_request_is_the_recorded_one() {
        let all = recorded();
        let list = all["respostas"].as_array().unwrap();
        assert!(list.len() >= 20);
        for r in list {
            assert_eq!(
                body_of(&r["pedido"]),
                r["pedido"].to_string(),
                "{}",
                r["nome"]
            );
        }
    }

    /// O servidor de mentira responde a cada pedido gravado o que o de verdade respondeu, em ordem.
    #[test]
    fn the_fake_server_answers_as_the_recorded_one() {
        let all = recorded();
        let step = usize::try_from(all["partida"]["passo"].as_u64().unwrap()).unwrap();
        let f = FakeServer::new(&map(), Mode::Pgr, &log_through(step))
            .unwrap()
            .with_placings(RECORDED)
            .unwrap();
        assert_eq!(f.hash_text(), all["partida"]["hash"].as_str().unwrap());
        for (i, r) in all["respostas"].as_array().unwrap().iter().enumerate() {
            let got = f.answer_placing(&body_of(&r["pedido"]), &uid(i + 1));
            let got: Value = serde_json::from_str(&got).unwrap();
            assert_eq!(got, r["resposta"], "{}", r["nome"]);
        }
    }

    /// A improvisada de números não gravados não entra com um corpo inventado.
    #[test]
    fn the_fake_server_does_not_make_up_a_body() {
        let f = FakeServer::new(&map(), Mode::Pgr, &log_through(4))
            .unwrap()
            .with_placings(RECORDED)
            .unwrap();
        let ask = |dexterity, n| {
            let mut p = placing_of(&recorded()["respostas"][6]["pedido"]);
            p.origin = Origin::Improvised {
                wits: 3,
                alertness: 2,
                dexterity,
            };
            let body = p.request(9, Point::new(300, 380).unwrap());
            serde_json::from_str::<Value>(&f.answer_placing(&body, &uid(n))).unwrap()
        };
        assert_eq!(ask(5, 1)["recusa"], "improvisada_sem_gravacao");
        // a da prova da tela: a base que a prévia desenha é a que entra
        assert_eq!(ask(4, 2)["eventos"][0]["corpo"]["raio"], MEDIUM_CM);
    }

    /// A resposta gravada se lê como a de qualquer gesto, com a peça e os avisos em frase.
    #[test]
    fn the_answers_read_as_events_and_as_phrases() {
        let all = recorded();
        let answer = |name: &str| {
            all["respostas"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["nome"] == name)
                .unwrap()["resposta"]
                .to_string()
        };
        let notes = |name: &str| read_placed(&answer(name)).unwrap().notes;
        let wolf = read_placed(&answer("criatura")).unwrap();
        assert_eq!((wolf.piece, wolf.name.as_str()), (22, "Lobo cinzento"));
        assert_eq!(
            wolf.line(),
            "A peça 22 é Lobo cinzento. Só você vê este nome."
        );
        assert!(wolf.notes.is_empty());
        assert!(matches!(
            read_reply(&answer("criatura")),
            Ok(Reply::Events { events, .. }) if events.len() == 2
        ));
        assert_eq!(
            notes("ficha-rascunho"),
            ["A ficha não diz a altura; entrou 1,00 m."]
        );
        assert_eq!(notes("enxame"), ["É um enxame; a altura é a de um só."]);
        assert_eq!(
            notes("alcance-digitado"),
            [
                "A fonte não diz o alcance; vale o que você digitou.",
                "Garras: a fonte não diz o alcance deste ataque.",
                "Mordida: a fonte não diz o alcance deste ataque.",
            ]
        );
        assert_eq!(
            notes("ficha-com-marcacao"),
            ["<script>alert(1)</script>: a arma da ficha não é igual à do livro; confira a régua."]
        );
        assert_eq!(read_placed(&answer("falta-alcance")), None);
        assert!(matches!(
            read_reply(&answer("falta-alcance")),
            Ok(Reply::Refused { code, .. }) if code == REACH_MISSING
        ));
        // a repetição de um pedido cuja peça já não está guardada
        assert_eq!(
            read_placed(r#"{"eventos":[],"hash":"0","seq":1,"peca":null}"#),
            None
        );
    }

    /// Cada aviso do contrato tem frase; o que a página não conhece não vira linha.
    #[test]
    fn every_note_of_the_contract_has_a_phrase() {
        let line = |note: &str, height| note_line(&object_fields(note).unwrap(), height);
        for (note, want) in [
            (
                r#"{"codigo":"altura_padrao"}"#,
                "A ficha não diz a altura; entrou 1,85 m.",
            ),
            (
                r#"{"codigo":"passos_de_outro_modo","modo":"voo"}"#,
                "Não anda em terra; os passos são os de voo.",
            ),
            (r#"{"codigo":"sem_ataque"}"#, "Não tem ataque na fonte."),
            (
                r#"{"codigo":"ataque_sem_regua","ataque":"Cauda"}"#,
                "Cauda: este ataque não tem linha no livro; digite a régua.",
            ),
        ] {
            assert_eq!(line(note, Some(185)).as_deref(), Some(want));
        }
        assert_eq!(line(r#"{"codigo":"do_futuro"}"#, None), None);
    }

    #[test]
    fn what_is_missing_is_said_before_sending() {
        let good = Placing {
            name: "Lobo".to_owned(),
            side: 1,
            owner: Owner::Master,
            hidden: true,
            origin: Origin::Creature("lobo".to_owned()),
            reach: None,
            climb: None,
            radius: 16,
        };
        assert_eq!(good.check(), Ok(()));
        let with = |f: &dyn Fn(&mut Placing)| {
            let mut p = good.clone();
            f(&mut p);
            p.check().is_err()
        };
        let made = |wits, alertness, dexterity| Origin::Improvised {
            wits,
            alertness,
            dexterity,
        };
        assert!(with(&|p| p.name.clear()));
        assert!(with(&|p| p.origin = Origin::Creature(String::new())));
        assert!(with(&|p| p.origin = Origin::Sheet(String::new())));
        assert!(with(&|p| p.reach = Some(0)));
        assert!(with(&|p| p.reach = Some(REACH_MAX + 1)));
        assert!(!with(&|p| p.reach = Some(REACH_MAX)));
        assert!(!with(&|p| p.origin = made(0, 0, 1)));
        assert!(!with(&|p| p.origin = made(6, 6, 7)));
        for bad in [made(7, 0, 1), made(0, 7, 1), made(0, 0, 0), made(0, 0, 8)] {
            assert!(with(&|p| p.origin = bad.clone()), "{bad:?}");
        }
    }

    #[test]
    fn the_search_ignores_accents_and_case() {
        let list = read_creatures(
            r#"[{"id":"a","nome":"Dragão Ancião","raio":120},{"id":"b","nome":"Ancião da Mata"},{"id":"c","nome":"Lobo","raio":16,"combate":{"pv":1}},{"nome":"sem id"}]"#,
        )
        .unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!((list[0].radius, list[1].radius), (120, MEDIUM_CM));
        let found = |what: &str| -> Vec<String> {
            search(&list, what).iter().map(|c| c.id.clone()).collect()
        };
        // quem começa pelo que se procura vem antes
        assert_eq!(found("ANCIAO"), ["b", "a"]);
        assert_eq!(found(" lobo "), ["c"]);
        assert_eq!(found("ancia\u{303}o"), ["b", "a"]);
        assert_eq!(found("").len(), 3);
        assert!(found("xorn").is_empty());
        assert_eq!(read_creatures("{}"), None);
    }

    #[test]
    fn the_next_equal_name_gets_a_number() {
        let used = |l: &[&str]| -> Vec<String> { l.iter().map(|s| (*s).to_owned()).collect() };
        assert_eq!(next_name("Lobo", &[]), "Lobo");
        assert_eq!(next_name("Lobo", &used(&["Lobo"])), "Lobo 2");
        assert_eq!(next_name("Lobo 2", &used(&["Lobo", "Lobo 2"])), "Lobo 3");
        assert_eq!(next_name("Lobo", &used(&["Lobo", "Lobo 3"])), "Lobo 2");
        assert_eq!(next_name("Guarda 1", &used(&["Guarda 1"])), "Guarda 1 2");
        // no teto de letras, quem encurta é o nome
        let long = "é".repeat(NAME_MAX);
        let next = next_name(&long, std::slice::from_ref(&long));
        assert_eq!(next.chars().count(), NAME_MAX);
        assert!(next.ends_with("é 2"));
        assert_eq!(fit_name(" a\u{1}b\n "), "ab");
        assert_eq!(fit_name(&"x".repeat(200)).len(), NAME_MAX);
    }

    /// A lista das fichas: o dono, a vaga, a situação, e a base pela Raça.
    #[test]
    fn the_sheets_say_whose_they_are() {
        let list = read_sheets(
            r#"[{"id":"1","nome":"Ana","dono":7,"status":"aprovado","vaga":null,"raca":"humano"},{"id":"2","nome":"","dono":null,"status":"rascunho","vaga":"Vaga do arqueiro","raca":"halfling"},{"id":"3","nome":null,"dono":null,"status":"","vaga":null,"raca":null}]"#,
        )
        .unwrap();
        assert_eq!(list[0].label(Some("Beto")), "Ana · Beto · aprovado");
        assert_eq!(list[1].label(None), "Vaga do arqueiro · vaga · rascunho");
        assert_eq!(list[1].suggested(), "Vaga do arqueiro");
        assert_eq!(list[2].label(None), "Ficha sem nome");
        assert_eq!((list[0].owner, list[1].owner), (Some(7), None));
        assert_eq!(
            (list[0].radius, list[1].radius, list[2].radius),
            (23, 15, 23)
        );
    }

    /// A base de cada Raça é a que o motor de regras dá ao Tamanho dela.
    #[test]
    fn the_base_of_every_ancestry_is_the_one_of_its_size() {
        use centelha_data::bestiary::Size;
        use centelha_engine::body::radius_of;
        let text = include_str!("../../../../content/data/racas.json");
        let all: Value = serde_json::from_str(text).unwrap();
        let mut seen = 0;
        for a in all.as_array().unwrap() {
            let size = match a["porte"].as_str().unwrap() {
                "pequeno" => Size::Small,
                "medio" => Size::Medium,
                other => panic!("um porte que a tela não conhece: {other}"),
            };
            let id = a["id"].as_str().unwrap();
            assert_eq!(
                u32::try_from(ancestry_radius(id)),
                Ok(radius_of(size)),
                "{id}"
            );
            seen += 1;
        }
        assert!(seen >= 7);
    }

    /// A prévia leva a base da peça que vai entrar, e não a do corpo provisório, à vista ou escondida.
    #[test]
    fn the_trial_has_the_base_of_the_piece() {
        for (radius, hidden) in [(SMALL_CM, false), (60, true)] {
            let placing = Placing {
                name: "Lobo".to_owned(),
                side: 1,
                owner: Owner::Master,
                hidden,
                origin: Origin::Creature("lobo".to_owned()),
                reach: None,
                climb: None,
                radius,
            };
            let at = Point::new(300, 300).unwrap();
            let (body, unseen) = match placing.trial(4, at).unwrap() {
                Intent::Place { body, .. } => (body, false),
                Intent::PlaceHidden { body, .. } => (body, true),
                other => panic!("{other:?}"),
            };
            assert_eq!((body.radius, unseen), (radius, hidden));
        }
    }

    /// A escalada vai no pedido só quando a tela a conhece: a da criatura, a que o Mestre mudou, ou nenhuma. A resposta a traz de volta, e
    /// ela aparece no quadro da peça.
    #[test]
    fn the_climb_goes_and_comes() {
        // a resposta do lobo, como se ele escalasse
        let own = r#"{"batalha":200,"arranque":200,"corrida":200,"teto":true}"#;
        let mut all = recorded();
        for r in all["respostas"].as_array_mut().unwrap() {
            if r["pedido"]["origem"]["id"] == "lobo" && r["resposta"]["peca"].is_object() {
                r["resposta"]["peca"]["numeros"]["escalada"] = serde_json::from_str(own).unwrap();
            }
        }
        let step = usize::try_from(all["partida"]["passo"].as_u64().unwrap()).unwrap();
        let f = FakeServer::new(&map(), Mode::Pgr, &log_through(step))
            .unwrap()
            .with_placings(&all.to_string())
            .unwrap();
        let known = read_climb(own).unwrap();
        assert_eq!(known.told(), "2,00 m, na parede e no teto");
        let mut wolf = Placing {
            name: "Lobo".to_owned(),
            side: 1,
            owner: Owner::Master,
            hidden: true,
            origin: Origin::Creature("lobo".to_owned()),
            reach: None,
            climb: None,
            radius: MEDIUM_CM,
        };
        let slow = known.with(150, false);
        assert_eq!(slow.told(), "1,50 m, só na parede");
        let all_three = Climb { dash: 300, ..known };
        assert_eq!(all_three.with(200, false).dash, 300);
        assert_eq!(all_three.with(100, true).dash, 100);
        assert!(all_three.told().contains("3,00 m no arranque"));
        let tries = [
            (None, "", Some(known)),
            (Some(None), ",\"escalada\":null", None),
            (Some(Some(known)), own, Some(known)),
            (
                Some(Some(slow)),
                r#""batalha":150,"arranque":150,"corrida":150,"teto":false"#,
                Some(slow),
            ),
        ];
        for (n, (climb, sent, back)) in (20..).zip(tries) {
            wolf.climb = climb;
            assert_eq!(wolf.check(), Ok(()));
            let at = Point::new(900, 100).unwrap();
            let request = wolf.request(n, at);
            assert!(request.contains(sent), "{request}");
            assert_eq!(request.contains("escalada"), climb.is_some());
            let reply = f.answer_placing(&request, &uid(usize::try_from(n).unwrap()));
            let got: Value = serde_json::from_str(&reply).unwrap();
            assert!(got["eventos"].is_array(), "{reply}");
            let row = super::super::read_own(&format!("[{}]", got["peca"])).unwrap();
            assert_eq!(row[0].numbers.climb, back);
            let placed = &got["eventos"][0]["corpo"];
            assert_eq!(placed.get("escalada").is_some(), back.is_some(), "{reply}");
            let gone = f.answer(
                &intent_of(&super::super::remove_intent(n)),
                &uid(100 + usize::try_from(n).unwrap()),
            );
            assert!(gone.contains("eventos"), "{gone}");
        }
        wolf.climb = Some(Some(known.with(0, true)));
        assert!(wolf.check().is_err());
    }

    fn intent_of(i: &Intent) -> String {
        super::super::intent_text(i).unwrap()
    }
}
