//! O dano que passa para a ficha com o combate encerrado (ADR 0021, item 8): a lista das peças em que a ficha e o combate
//! diferem, o que o Mestre marcou e como cada gravação acabou. Nada passa sem a marca dele.

use super::{Table, array_items, json_string, object_fields};
use crate::combat::{capital, listed};
use crate::life::marks_of;

pub const READING: &str = "Lendo as fichas…";
pub const NOTHING: &str = "Nenhuma ficha tem dano diferente do deste combate.";
pub const PICK_ONE: &str = "Marque pelo menos um personagem.";
pub const SENDING: &str = "Passando…";

/// As três marcas: o não letal, o letal e o agravado.
pub type Marks = [i32; 3];

/// Uma linha da lista: a peça, a ficha dela, o dano que a ficha tem e o do combate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub piece: u32,
    pub sheet: String,
    pub has: Marks,
    pub now: Marks,
}

impl Row {
    /// "Korg: a ficha tem 0; passar 20 não letal e 15 letal?"
    pub fn line(&self, who: &str) -> String {
        let told = |m| {
            let all = marks_of(m);
            if all.is_empty() {
                "0".to_owned()
            } else {
                listed(&all)
            }
        };
        let (has, now) = (told(self.has), told(self.now));
        format!("{}: a ficha tem {has}; passar {now}?", capital(who))
    }
}

/// A ficha de uma peça, com o dano que ela tem.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Kept {
    piece: u32,
    sheet: String,
    has: Marks,
}

/// Lê a lista que [`super::Aside::Harms`] devolve. Uma linha torta derruba a lista: a ficha dela sumiria sem ninguém saber.
fn read_kept(text: &str) -> Option<Vec<Kept>> {
    let read = |item: &String| {
        let row = object_fields(item)?;
        let of = |k: &str| row.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        let has: Option<Vec<i32>> = array_items(of("marcas")?)?
            .iter()
            .map(|n| n.parse().ok())
            .collect();
        Some(Kept {
            piece: of("peca")?.parse().ok()?,
            sheet: json_string(of("ficha")?)?,
            has: has?.try_into().ok()?,
        })
    };
    array_items(text)?.iter().map(read).collect()
}

/// A lista, da leitura à resposta de cada gravação.
#[derive(Debug, Default)]
pub struct Desk {
    kept: Option<Vec<Kept>>,
    /// As linhas marcadas, como estavam quando o Mestre as marcou: a que mudou depois perde a marca.
    picks: Vec<Row>,
    said: String,
    /// Só vale a resposta da última leitura.
    turn: u32,
    /// Quantas gravações estão no ar, e o que as de agora já deram.
    sending: usize,
    done: Vec<String>,
    failed: Vec<(String, String)>,
}

impl Desk {
    /// O que se diz embaixo da lista.
    pub fn said(&self) -> &str {
        &self.said
    }

    pub fn is_sending(&self) -> bool {
        self.sending > 0
    }

    /// Uma leitura vai sair: o número dela. Com gravações no ar, não sai.
    pub fn start_reading(&mut self) -> Option<u32> {
        if self.is_sending() {
            return None;
        }
        READING.clone_into(&mut self.said);
        self.turn = self.turn.wrapping_add(1);
        Some(self.turn)
    }

    /// A leitura voltou. Diz se era a última pedida.
    pub fn read(&mut self, got: Result<String, String>, turn: u32) -> bool {
        if turn != self.turn {
            return false;
        }
        let list = got
            .and_then(|t| read_kept(&t).ok_or_else(|| "a resposta do banco não abre".to_owned()));
        self.said = match &list {
            Ok(_) => String::new(),
            Err(why) => format!(
                "Não deu para ler o dano das fichas: {why}. Feche e abra esta lista para tentar de novo."
            ),
        };
        self.kept = list.ok();
        true
    }

    /// As linhas de agora: as peças com ficha e com Vida em que os dois danos diferem.
    pub fn rows(&self, t: &Table) -> Vec<Row> {
        let row = |k: &Kept| {
            let now = t.harm_of(k.piece)?;
            (now != k.has).then(|| Row {
                piece: k.piece,
                sheet: k.sheet.clone(),
                has: k.has,
                now,
            })
        };
        self.kept.iter().flatten().filter_map(row).collect()
    }

    /// A leitura que deu certo não achou nada a passar.
    pub fn is_calm(&self, t: &Table) -> bool {
        self.kept.is_some() && self.rows(t).is_empty()
    }

    pub fn is_picked(&self, row: &Row) -> bool {
        self.picks.contains(row)
    }

    /// Marca a linha, ou tira a marca. Duas peças da mesma ficha: só uma passa.
    pub fn pick(&mut self, row: &Row, on: bool) {
        self.picks.retain(|p| p.sheet != row.sheet);
        if on {
            self.picks.push(row.clone());
        }
        self.said.clear();
    }

    /// As linhas marcadas, que saem agora, cada uma num pedido. Vazio, se não há nenhuma ou se as de antes não voltaram.
    pub fn pass(&mut self, t: &Table) -> Vec<Row> {
        if self.is_sending() {
            return Vec::new();
        }
        let mut out = self.rows(t);
        out.retain(|r| self.is_picked(r));
        self.said = if out.is_empty() { PICK_ONE } else { SENDING }.to_owned();
        self.sending = out.len();
        self.done.clear();
        self.failed.clear();
        // a leitura que saiu antes traria o dano velho
        self.turn = self.turn.wrapping_add(1);
        out
    }

    /// A gravação de `row` acabou, e `why` diz por que não valeu. Com a última, a frase do que passou e do que não.
    pub fn passed(&mut self, row: &Row, who: &str, why: Option<String>) -> Option<String> {
        if let Some(why) = why {
            self.failed.push((who.to_owned(), why));
        } else {
            let same = |k: &&mut Kept| k.sheet == row.sheet;
            for k in self.kept.iter_mut().flatten().filter(same) {
                k.has = row.now;
            }
            self.picks.retain(|p| p.sheet != row.sheet);
            self.done.push(who.to_owned());
        }
        self.sending = self.sending.saturating_sub(1);
        if self.is_sending() {
            return None;
        }
        let mut told = Vec::new();
        if !self.done.is_empty() {
            told.push(format!("Passou para a ficha: {}.", listed(&self.done)));
        }
        let mut left = std::mem::take(&mut self.failed);
        while let Some((_, why)) = left.first().cloned() {
            let (same, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(|f| f.1 == why);
            let names: Vec<String> = same.into_iter().map(|f| f.0).collect();
            told.push(format!("Não passou: {} ({why}).", listed(&names)));
            left = rest;
        }
        self.said = told.join(" ");
        Some(self.said.clone())
    }
}

impl Table {
    /// O dano da peça que tem Vida.
    fn harm_of(&self, piece: u32) -> Option<Marks> {
        self.vitals(piece).hp.map(crate::life::harm)
    }

    /// Alguma peça tem Vida anotada.
    pub fn has_life(&self) -> bool {
        let mut all = self.board().vitals().iter();
        all.any(|(_, v)| v.hp.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::super::say::tests::{fight, go};
    use super::*;
    use centelha_grid::board::Intent;
    use centelha_grid::wounds::Wounds;

    fn harm(t: &mut Table, piece: u32, marks: Marks) {
        let hp = Wounds::new(50, marks[0], marks[1], marks[2]).ok();
        go(t, &Intent::AdjustHp { piece, hp });
    }

    fn list(rows: &[(u32, &str, Marks)]) -> Result<String, String> {
        let row = |r: &(u32, &str, Marks)| {
            format!(
                r#"{{"peca": {}, "ficha": "{}", "marcas": {:?}}}"#,
                r.0, r.1, r.2
            )
        };
        let rows: Vec<String> = rows.iter().map(row).collect();
        Ok(format!("[{}]", rows.join(", ")))
    }

    /// A mesa com a 1 e a 3 feridas, e a lista lida.
    fn open(rows: &[(u32, &str, Marks)]) -> (Table, Desk) {
        let mut t = fight();
        harm(&mut t, 1, [20, 15, 0]);
        harm(&mut t, 3, [0, 0, 4]);
        let mut d = Desk::default();
        let turn = d.start_reading().unwrap();
        assert_eq!(d.said(), READING);
        assert!(d.read(list(rows), turn));
        assert_eq!(d.said(), "");
        (t, d)
    }

    const BOTH: [(u32, &str, Marks); 2] = [(1, "a", [0; 3]), (3, "b", [1, 2, 3])];

    #[test]
    fn the_line_says_what_the_sheet_has_and_what_would_pass() {
        let (t, d) = open(&BOTH);
        let rows = d.rows(&t);
        let told: Vec<String> = rows.iter().map(|r| r.line(&t.who(r.piece))).collect();
        assert_eq!(
            told,
            [
                "Corvo: a ficha tem 0; passar 20 não letal e 15 letal?",
                "Lobo: a ficha tem 1 não letal, 2 letal e 3 agravado; passar 4 agravado?",
            ]
        );
        assert!(rows.iter().all(|r| !d.is_picked(r)), "nada vem marcado");
        let healed = Row {
            now: [0; 3],
            ..rows[1].clone()
        };
        assert_eq!(
            healed.line("a peça 3"),
            "A peça 3: a ficha tem 1 não letal, 2 letal e 3 agravado; passar 0?"
        );
    }

    /// Só a peça com ficha, com Vida, no tabuleiro, e em que o dano é outro.
    #[test]
    fn only_who_differs_is_listed() {
        let of = |rows: &[(u32, &str, Marks)]| {
            let (t, d) = open(rows);
            let ids: Vec<u32> = d.rows(&t).iter().map(|r| r.piece).collect();
            assert_eq!(d.is_calm(&t), ids.is_empty());
            ids
        };
        assert_eq!(of(&BOTH), [1, 3]);
        assert_eq!(of(&[(1, "a", [20, 15, 0]), (3, "b", [0; 3])]), [3]);
        assert_eq!(of(&[]), [0; 0]);
        assert_eq!(of(&[(99, "c", [1, 0, 0])]), [0; 0], "a que saiu");
        let (mut t, d) = open(&BOTH);
        go(&mut t, &Intent::AdjustHp { piece: 1, hp: None });
        assert_eq!(d.rows(&t).len(), 1, "a que ficou sem Vida");
        assert!(t.has_life());
        go(&mut t, &Intent::AdjustHp { piece: 3, hp: None });
        assert!(!t.has_life());
        let mark = t.toggle_condition(3, "cego", true);
        go(&mut t, &mark);
        assert!(!t.has_life(), "a condição não é Vida");
        assert!(!Desk::default().is_calm(&t), "sem ler, não se sabe");
    }

    /// Cada gravação acaba por si: a que falhou segue marcada, e a frase diz qual foi e por quê.
    #[test]
    fn one_failure_does_not_hold_the_others() {
        let (t, mut d) = open(&BOTH);
        assert!(d.pass(&t).is_empty());
        assert_eq!(d.said(), PICK_ONE);
        for r in d.rows(&t) {
            d.pick(&r, true);
            assert_eq!(d.said(), "");
        }
        let sent = d.pass(&t);
        assert_eq!(sent, d.rows(&t));
        assert_eq!((d.said(), d.is_sending()), (SENDING, true));
        assert!(d.pass(&t).is_empty() && d.start_reading().is_none());
        assert_eq!(d.said(), SENDING);
        assert_eq!(d.passed(&sent[0], "Corvo", Some("caiu".into())), None);
        let told = "Passou para a ficha: Lobo. Não passou: Corvo (caiu).";
        assert_eq!(d.passed(&sent[1], "Lobo", None).as_deref(), Some(told));
        assert_eq!((d.said(), d.is_sending()), (told, false));
        let left = d.rows(&t);
        assert_eq!(left, sent[..1], "a que passou sai da lista");
        assert!(d.is_picked(&left[0]));
        // de novo, só ela
        assert_eq!(d.pass(&t), left);
        let told = "Passou para a ficha: Corvo.";
        assert_eq!(d.passed(&left[0], "Corvo", None).as_deref(), Some(told));
        assert!(d.is_calm(&t));
    }

    #[test]
    fn the_same_reason_is_said_once() {
        for (why, want) in [
            ("caiu", "Não passou: Corvo e Lobo (caiu)."),
            (
                "negou",
                "Não passou: Corvo (caiu). Não passou: Lobo (negou).",
            ),
        ] {
            let (t, mut d) = open(&BOTH);
            for r in d.rows(&t) {
                d.pick(&r, true);
            }
            let sent = d.pass(&t);
            d.passed(&sent[0], "Corvo", Some("caiu".into()));
            let told = d.passed(&sent[1], "Lobo", Some(why.into()));
            assert_eq!(told.as_deref(), Some(want));
        }
    }

    /// O dano que mudou depois da marca pede outra marca, e duas peças da mesma ficha não passam juntas.
    #[test]
    fn a_pick_is_of_the_numbers_that_were_seen() {
        let (mut t, mut d) = open(&[(1, "a", [0; 3]), (3, "a", [0; 3])]);
        let rows = d.rows(&t);
        d.pick(&rows[0], true);
        d.pick(&rows[1], true);
        assert!(!d.is_picked(&rows[0]) && d.is_picked(&rows[1]));
        d.pick(&rows[1], false);
        assert!(!d.is_picked(&rows[1]));
        d.pick(&rows[0], true);
        harm(&mut t, 1, [21, 15, 0]);
        assert!(d.pass(&t).is_empty());
        // com uma passada, a outra se compara com o que a ficha tem agora
        let rows = d.rows(&t);
        d.pick(&rows[0], true);
        let sent = d.pass(&t);
        d.passed(&sent[0], "Corvo", None);
        let left = d.rows(&t);
        assert_eq!(
            (left.len(), left[0].piece, left[0].has),
            (1, 3, [21, 15, 0])
        );
    }

    #[test]
    fn the_reading_that_fails_says_why_and_an_old_one_does_not_count() {
        let (t, mut d) = open(&BOTH);
        let old = d.start_reading().unwrap();
        let last = d.start_reading().unwrap();
        assert!(!d.read(Err("velha".into()), old));
        assert!(d.read(Err("a rede caiu".into()), last));
        assert!(d.said().contains("a rede caiu") && d.rows(&t).is_empty() && !d.is_calm(&t));
        for bad in [
            "null",
            "{}",
            r#"[{"peca":1,"ficha":"a","marcas":[0,0]}]"#,
            r#"[{"peca":1,"ficha":null,"marcas":[0,0,0]}]"#,
            r#"[{"ficha":"a","marcas":[0,0,0]}]"#,
            r#"[{"peca":1,"ficha":"a","marcas":[0,"1",0]}]"#,
        ] {
            assert_eq!(read_kept(bad), None, "{bad}");
        }
        // a leitura que saiu antes da gravação não traz o dano velho de volta
        let turn = d.start_reading().unwrap();
        d.read(list(&BOTH), turn);
        let turn = d.start_reading().unwrap();
        d.pick(&d.rows(&t)[0].clone(), true);
        assert_eq!(d.pass(&t).len(), 1);
        assert!(!d.read(list(&BOTH), turn));
    }
}
