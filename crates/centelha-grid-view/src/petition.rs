//! "Outra coisa…": o jogador escreve o que a peça dele quer tentar, e o Mestre responde (CONTRACTS, "O pedido de outra
//! coisa"). Aqui fica o que as duas telas dividem: a leitura do pedido, as frases de cada estado, as contas do texto e da
//! régua, e a lista que não troca de ordem sozinha.
//!
//! O texto do pedido e o da resposta são de gente: a tela só os escreve como texto.

use std::future::Future;
use std::pin::Pin;

use serde_json::{Value, json};

/// Quantas letras cabem no pedido e na resposta.
pub const LETTERS: usize = 300;
/// A régua que a tela sugere ao Mestre: Preparo, Ação e Recuperação.
pub const SUGGESTED: [u32; 3] = [2, 1, 1];
/// O teto da soma da régua, em Ticks.
pub const MOST_TICKS: u32 = 60;
/// Depois que a lista muda, por quanto tempo o clique que já vinha não vale, em milissegundos.
pub const SETTLE_MS: f64 = 600.0;
/// O que se diz desse clique.
pub const MOVED: &str = "O pedido acabou de mudar: confira e clique de novo.";

/// A sessão que não vale mais, sem ponto final: as telas a reconhecem, porque ler de novo não adianta.
pub const SESSION_OVER: &str = "a sessão acabou ou não vale mais, entre de novo";

/// O que se diz da leitura dos pedidos que não deu certo por `why`.
pub fn unread(why: &str) -> String {
    if why == SESSION_OVER {
        format!("Não deu para ler os pedidos: {SESSION_OVER}.")
    } else {
        "Não deu para ler os pedidos agora. A tela tenta de novo sozinha.".to_owned()
    }
}

/// Como o pedido está.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Waiting,
    Offered,
    Accepted,
    Refused,
    Cancelled,
}

/// Um pedido, como o servidor o devolve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Petition {
    pub id: String,
    /// O número da peça: o da vista, para quem joga; o do motor, para o Mestre.
    pub piece: u32,
    pub at: (i32, i32),
    pub text: String,
    pub state: State,
    /// O que o Mestre escreveu.
    pub answer: Option<String>,
    /// O preço: Preparo, Ação e Recuperação.
    pub ruler: Option<[u32; 3]>,
    /// Quantas vezes o Mestre mexeu no preço: todo gesto leva a que a tela mostrava.
    pub offer: u64,
    /// A peça já não está no mapa como de quem pediu.
    pub away: bool,
    /// O número do jogador. Só o Mestre o recebe.
    pub by: Option<u32>,
}

/// A resposta que ainda vai chegar: o corpo, ou a frase do que impediu, sem ponto final.
pub type Answering = Pin<Box<dyn Future<Output = Result<String, String>>>>;

/// O que a tela de quem joga pede ao servidor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gesture {
    /// Os pedidos de quem olha.
    Read,
    Ask {
        id: String,
        piece: u32,
        at: (i32, i32),
        text: String,
    },
    /// Aceita o preço da proposta que a tela mostrava.
    Confirm {
        id: String,
        offer: u64,
    },
    Cancel {
        id: String,
    },
}

/// O que o Mestre responde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Refuse,
    Free,
    Price([u32; 3]),
    Withdraw,
}

impl Verdict {
    /// O nome do gesto no banco.
    pub fn name(self) -> &'static str {
        match self {
            Self::Refuse => "recusar",
            Self::Free => "de_graca",
            Self::Price(_) => "preco",
            Self::Withdraw => "retirar",
        }
    }

    pub fn ruler(self) -> Option<[u32; 3]> {
        match self {
            Self::Price(r) => Some(r),
            _ => None,
        }
    }

    /// O pedido `p`, que voltou do servidor, é o que este gesto fez sobre a proposta `offer`? Se não, ele já tinha mudado.
    pub fn did(self, p: &Petition, offer: u64) -> bool {
        match self {
            Self::Refuse => p.state == State::Refused,
            Self::Free => p.state == State::Accepted && p.ruler.is_none(),
            // o mesmo preço com a mesma resposta não muda nada no servidor, e está feito
            Self::Price(r) => {
                p.state == State::Offered
                    && p.ruler == Some(r)
                    && (p.offer == offer || p.offer == offer + 1)
            }
            Self::Withdraw => p.state == State::Waiting && p.offer == offer + 1,
        }
    }
}

/// A resposta do servidor a um gesto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// O pedido como está agora. `done`: o gesto valeu.
    Now { petition: Petition, done: bool },
    /// A frase da recusa.
    Refused(String),
}

fn read(v: &Value) -> Option<Petition> {
    let int = |v: &Value| v.as_i64().and_then(|n| i32::try_from(n).ok());
    let count = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
    let ruler = match v["regua"].as_array() {
        Some(r) => match &r[..] {
            [a, b, c] => Some([count(a)?, count(b)?, count(c)?]),
            _ => return None,
        },
        None => None,
    };
    Some(Petition {
        id: v["id"].as_str()?.to_owned(),
        piece: count(&v["peca"])?,
        at: (int(&v["ponto"][0])?, int(&v["ponto"][1])?),
        text: v["texto"].as_str()?.to_owned(),
        state: match v["estado"].as_str()? {
            "esperando" => State::Waiting,
            "proposto" => State::Offered,
            "aceito" => State::Accepted,
            "recusado" => State::Refused,
            "cancelado" => State::Cancelled,
            _ => return None,
        },
        answer: v["resposta"].as_str().map(str::to_owned),
        ruler,
        offer: v["proposta"].as_u64()?,
        away: v["peca_fora"] == true,
        by: count(&v["n"]),
    })
}

/// A lista dos pedidos. Nada, se o texto não é uma; o pedido que não se lê fica de fora.
pub fn read_list(body: &str) -> Option<Vec<Petition>> {
    let v: Value = serde_json::from_str(body).ok()?;
    Some(v.as_array()?.iter().filter_map(read).collect())
}

/// A resposta a um gesto: `{"ok","pedido"}`, `{"recusa","frase"}` ou, nas chamadas diretas ao banco, o pedido.
pub fn read_reply(body: &str) -> Option<Reply> {
    let v: Value = serde_json::from_str(body).ok()?;
    if v["recusa"].is_string() {
        let phrase = v["frase"].as_str().unwrap_or("isso não vale agora");
        return Some(Reply::Refused(phrase.to_owned()));
    }
    let inside = v.get("pedido");
    Some(Reply::Now {
        petition: read(inside.unwrap_or(&v))?,
        done: inside.is_none() || v["ok"] == true,
    })
}

/// O corpo do pedido novo.
pub fn ask_body(piece: u32, at: (i32, i32), text: &str) -> String {
    json!({ "peca": piece, "ponto": [at.0, at.1], "texto": text }).to_string()
}

/// Quantas letras o texto tem, para a tela, e se ele pode ir. As contas são as do servidor.
pub fn count_letters(text: &str) -> (String, bool) {
    let n = text.chars().count();
    (
        format!("{n} de {LETTERS} letras"),
        n <= LETTERS && !text.trim().is_empty(),
    )
}

/// A régua digitada, ou por que ela não vale.
///
/// # Errors
///
/// A frase, com ponto final.
pub fn typed_ruler(windup: &str, recovery: &str) -> Result<[u32; 3], &'static str> {
    let read = |t: &str| t.trim().parse::<u32>().ok();
    let windup = read(windup)
        .filter(|&n| n >= 1)
        .ok_or("O Preparo é um número de 1 em diante.")?;
    let recovery = read(recovery).ok_or("A Recuperação é um número de 0 em diante.")?;
    let all = windup.checked_add(1).and_then(|n| n.checked_add(recovery));
    if all.is_none_or(|n| n > MOST_TICKS) {
        return Err("O preço todo é de até 60 Ticks.");
    }
    Ok([windup, 1, recovery])
}

/// O preço em frase: "4 Ticks (2 de Preparo, 1 de Ação e 1 de Recuperação)".
pub fn price(ruler: [u32; 3]) -> String {
    let [windup, act, recovery] = ruler;
    let all = ruler.iter().fold(0u32, |a, &n| a.saturating_add(n));
    format!("{all} Ticks ({windup} de Preparo, {act} de Ação e {recovery} de Recuperação)")
}

impl Petition {
    pub fn is_open(&self) -> bool {
        matches!(self.state, State::Waiting | State::Offered)
    }

    /// Há um preço que quem pediu pode aceitar agora.
    pub fn can_confirm(&self) -> bool {
        self.state == State::Offered && !self.away
    }

    fn told(&self) -> Option<String> {
        self.ruler.map(price)
    }

    /// O estado, para quem pediu.
    pub fn to_player(&self) -> String {
        let price = self.told();
        let now = match (self.state, price) {
            (State::Waiting, _) => "Esperando a resposta do Mestre.".to_owned(),
            (State::Offered, p) => {
                format!("O Mestre pôs um preço: {}.", p.unwrap_or_default())
            }
            (State::Accepted, Some(p)) => format!("Aceito: a ação foi declarada, por {p}."),
            (State::Accepted, None) => "O Mestre deixou, sem gastar Tick.".to_owned(),
            (State::Refused, _) => "O Mestre recusou.".to_owned(),
            (State::Cancelled, _) => "Cancelado.".to_owned(),
        };
        if self.is_open() && self.away {
            format!("A sua peça está fora do mapa. {now}")
        } else {
            now
        }
    }

    /// `state`, com o aviso de que a peça está desmaiada, se o pedido ainda espera algo dela.
    pub fn with_faint(&self, faint: bool, state: String) -> String {
        if faint && self.is_open() && !self.away {
            format!("A peça está desmaiada, e não age até acordar. {state}")
        } else {
            state
        }
    }

    /// O estado, para o Mestre.
    pub fn to_master(&self) -> String {
        let now = match (self.state, self.told()) {
            (State::Waiting, _) => "Espera a sua resposta.".to_owned(),
            (State::Offered, p) => format!(
                "Preço posto: {}. Falta quem pediu confirmar.",
                p.unwrap_or_default()
            ),
            (State::Accepted, Some(p)) => format!("Aceito, por {p}."),
            (State::Accepted, None) => "Aceito, de graça.".to_owned(),
            (State::Refused, _) => "Recusado.".to_owned(),
            (State::Cancelled, _) => "Cancelado.".to_owned(),
        };
        if self.is_open() && self.away {
            format!("A peça está fora do mapa. {now}")
        } else {
            now
        }
    }
}

/// Os pedidos que a tela mostra. A ordem é a de chegada nela, e não muda sozinha. Um gesto por vez, e a leitura que saiu
/// antes do fim de um gesto não vale: ela pode trazer o pedido de antes dele. Uma leitura por vez, também.
#[derive(Debug, Default)]
pub struct Desk {
    list: Vec<Petition>,
    turn: u32,
    busy: bool,
    /// A leitura que está no ar.
    reading: Option<u32>,
}

impl Desk {
    pub fn list(&self) -> &[Petition] {
        &self.list
    }

    pub fn has_open(&self) -> bool {
        self.list.iter().any(Petition::is_open)
    }

    pub fn find(&self, id: &str) -> Option<&Petition> {
        self.list.iter().find(|p| p.id == id)
    }

    /// Um gesto está com o servidor.
    pub fn busy(&self) -> bool {
        self.busy
    }

    /// Um gesto sai. Não, se outro ainda está no ar.
    pub fn start(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        self.turn = self.turn.wrapping_add(1);
        true
    }

    /// O gesto acabou, com o pedido como ele ficou, se o servidor disse.
    pub fn finish(&mut self, now: Option<Petition>) {
        self.busy = false;
        self.turn = self.turn.wrapping_add(1);
        let Some(now) = now else { return };
        match self.list.iter_mut().find(|p| p.id == now.id) {
            Some(p) => *p = now,
            None => self.list.push(now),
        }
    }

    /// Uma leitura sai, com este número. Nada, com um gesto no ar ou com outra leitura que ainda vale.
    pub fn start_reading(&mut self) -> Option<u32> {
        if self.busy || self.reading == Some(self.turn) {
            return None;
        }
        self.reading = Some(self.turn);
        self.reading
    }

    /// A leitura de número `turn` voltou, com a lista ou sem ela. Diz se ela ainda vale.
    pub fn end_reading(&mut self, turn: u32) -> bool {
        if self.reading == Some(turn) {
            self.reading = None;
        }
        !self.busy && turn == self.turn
    }

    /// A leitura de número `turn` chegou. Diz os que são novos ou mudaram de estado ou de proposta; nada, se ela não vale.
    pub fn read(&mut self, turn: u32, mut fresh: Vec<Petition>) -> Option<Vec<Petition>> {
        if !self.end_reading(turn) {
            return None;
        }
        let place = |p: &Petition| self.list.iter().position(|q| q.id == p.id);
        fresh.sort_by_key(|p| place(p).unwrap_or(usize::MAX));
        let same = |p: &&Petition| {
            self.find(&p.id)
                .is_some_and(|q| (q.state, q.offer) == (p.state, p.offer))
        };
        let changed = fresh.iter().filter(|p| !same(p)).cloned().collect();
        self.list = fresh;
        Some(changed)
    }

    /// Só os abertos ficam (a tela do Mestre).
    #[cfg(feature = "mestre")]
    pub fn keep_open(&mut self) {
        self.list.retain(Petition::is_open);
    }

    /// A linha "Outra coisa…" do menu, com a peça `piece` e o ponto apontado.
    #[cfg(feature = "jogador")]
    pub fn line(&self, piece: u32, at: (i32, i32), faint: bool) -> crate::menu::Line {
        use crate::menu::{Does, Line};
        let taken = self.list.iter().any(|p| p.is_open() && p.piece == piece);
        Line {
            refused: match (faint, taken) {
                (true, _) => Some("A peça está desmaiada".to_owned()),
                (_, true) => Some("Já há um pedido desta peça".to_owned()),
                _ => None,
            },
            ..Line::here("Outra coisa…", Does::Other { piece, at })
        }
    }
}

/// O clique apertado em `press` vinha de antes da mudança de `changed`, em milissegundos: a pessoa pode não ter visto o que
/// está agora debaixo do dedo.
pub fn too_early(press: f64, changed: f64) -> bool {
    press - changed < SETTLE_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, state: &str, offer: u32) -> Value {
        json!({ "id": id, "peca": 3, "ponto": [560, -20], "texto": "<b>subo</b>\nna mesa", "estado": state,
            "resposta": null, "regua": null, "proposta": offer, "peca_fora": false,
            "criado_em": "2026-12-27T10:00:00Z", "mudou_em": "2026-12-27T10:00:00Z" })
    }

    fn one(id: &str, state: &str, offer: u32) -> Petition {
        read(&row(id, state, offer)).unwrap()
    }

    #[test]
    fn a_petition_is_read_as_the_server_writes_it() {
        let mut v = row("a", "proposto", 2);
        v["regua"] = json!([2, 1, 0]);
        v["resposta"] = json!("Teste de Acrobacia");
        v["n"] = json!(7);
        let p = read(&v).unwrap();
        assert_eq!((p.piece, p.at, p.offer, p.by), (3, (560, -20), 2, Some(7)));
        assert_eq!(p.text, "<b>subo</b>\nna mesa");
        assert_eq!(p.answer.as_deref(), Some("Teste de Acrobacia"));
        assert_eq!(
            p.to_player(),
            "O Mestre pôs um preço: 3 Ticks (2 de Preparo, 1 de Ação e 0 de Recuperação)."
        );
        assert!(p.can_confirm());
        // um estado que a página não conhece não vira outro
        assert_eq!(read(&row("a", "suspenso", 0)), None);
        let list = json!([row("a", "suspenso", 0), row("b", "esperando", 0)]);
        assert_eq!(read_list(&list.to_string()).unwrap().len(), 1);
        assert_eq!(read_list("{\"message\":\"x\"}"), None);
    }

    #[test]
    fn a_reply_is_the_petition_a_done_gesture_or_a_refusal() {
        let p = one("a", "esperando", 0);
        let bare = read_reply(&row("a", "esperando", 0).to_string());
        let now = |done| {
            Some(Reply::Now {
                petition: p.clone(),
                done,
            })
        };
        assert_eq!(bare, now(true));
        for done in [true, false] {
            let body = json!({ "ok": done, "pedido": row("a", "esperando", 0) });
            assert_eq!(read_reply(&body.to_string()), now(done));
        }
        let no = json!({ "recusa": "agora_nao", "frase": "Agora não dá. Fale com o Mestre." });
        assert_eq!(
            read_reply(&no.to_string()),
            Some(Reply::Refused(
                "Agora não dá. Fale com o Mestre.".to_owned()
            ))
        );
        assert_eq!(read_reply("nada"), None);
    }

    #[test]
    fn the_open_petition_says_the_piece_fainted() {
        let state = "Espera a sua resposta.".to_owned();
        let mut p = one("a", "esperando", 0);
        assert_eq!(p.with_faint(false, state.clone()), state);
        let want = format!("A peça está desmaiada, e não age até acordar. {state}");
        assert_eq!(p.with_faint(true, state.clone()), want);
        p.away = true;
        assert_eq!(p.with_faint(true, state.clone()), state);
        let done = one("a", "aceito", 1);
        assert_eq!(done.with_faint(true, state.clone()), state);
    }

    #[test]
    fn the_away_piece_keeps_the_petition_and_blocks_the_confirm() {
        let mut p = one("a", "proposto", 1);
        p.ruler = Some(SUGGESTED);
        p.away = true;
        assert!(!p.can_confirm());
        assert!(
            p.to_player()
                .starts_with("A sua peça está fora do mapa. O Mestre pôs um preço: 4 Ticks")
        );
        assert!(p.to_master().starts_with("A peça está fora do mapa. "));
        p.state = State::Refused;
        assert_eq!(p.to_player(), "O Mestre recusou.");
        p.state = State::Accepted;
        p.ruler = None;
        assert_eq!(p.to_player(), "O Mestre deixou, sem gastar Tick.");
    }

    #[test]
    fn the_text_and_the_ruler_follow_the_rules_of_the_server() {
        assert!(!count_letters(" \n ").1);
        assert_eq!(
            count_letters(&"é".repeat(300)),
            ("300 de 300 letras".to_owned(), true)
        );
        assert!(!count_letters(&"é".repeat(301)).1);
        assert_eq!(typed_ruler("2", "1"), Ok(SUGGESTED));
        assert_eq!(typed_ruler("1", "0"), Ok([1, 1, 0]));
        assert_eq!(typed_ruler("58", "1"), Ok([58, 1, 1]));
        for (a, b) in [
            ("0", "1"),
            ("", "1"),
            ("2", ""),
            ("2", "-1"),
            ("59", "1"),
            ("4294967295", "1"),
        ] {
            assert!(typed_ruler(a, b).is_err(), "{a} e {b}");
        }
        assert_eq!(
            ask_body(1, (5, -6), "a \"b\"\n"),
            r#"{"peca":1,"ponto":[5,-6],"texto":"a \"b\"\n"}"#
        );
    }

    #[test]
    fn the_verdict_knows_when_the_petition_had_already_changed() {
        let price = Verdict::Price(SUGGESTED);
        let mut p = one("a", "proposto", 1);
        p.ruler = Some(SUGGESTED);
        assert!(price.did(&p, 0));
        // o mesmo preço outra vez: o servidor não mexe em nada, e está feito
        assert!(price.did(&p, 1));
        assert!(!price.did(&p, 2));
        assert!(!Verdict::Price([3, 1, 1]).did(&p, 1));
        assert!(!Verdict::Refuse.did(&p, 1));
        assert!(Verdict::Withdraw.did(&one("a", "esperando", 2), 1));
        assert!(Verdict::Free.did(&one("a", "aceito", 0), 0));
        assert!(Verdict::Refuse.did(&one("a", "recusado", 0), 0));
        assert_eq!((price.name(), price.ruler()), ("preco", Some(SUGGESTED)));
    }

    #[test]
    fn the_list_keeps_its_order_and_drops_the_old_reading() {
        let mut d = Desk::default();
        let t = d.turn;
        let both = vec![one("a", "esperando", 0), one("b", "esperando", 0)];
        assert_eq!(d.read(t, both.clone()).unwrap().len(), 2);
        // nada mudou
        assert_eq!(d.read(d.turn, both.clone()), Some(Vec::new()));
        // o servidor põe os fechados depois: aqui o lugar é o de antes, e o novo vai para o fim
        let next = vec![
            one("b", "esperando", 0),
            one("c", "esperando", 0),
            one("a", "recusado", 0),
        ];
        let changed = d.read(d.turn, next).unwrap();
        let ids = |l: &[Petition]| l.iter().map(|p| p.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(d.list()), ["a", "b", "c"]);
        assert_eq!(ids(&changed), ["a", "c"]);
        // a leitura que cruzou com um gesto não vale, nem durante nem depois
        let old = d.turn;
        assert!(d.start());
        assert!(!d.start());
        assert_eq!(d.read(old, Vec::new()), None);
        assert_eq!(d.read(d.turn, Vec::new()), None);
        d.finish(Some(one("b", "cancelado", 0)));
        assert_eq!(d.read(old, Vec::new()), None);
        assert_eq!(d.find("b").unwrap().state, State::Cancelled);
        assert!(d.has_open());
        assert_eq!(d.read(d.turn, Vec::new()), Some(Vec::new()));
        assert!(!d.has_open());
    }

    #[test]
    fn one_reading_goes_at_a_time() {
        let mut d = Desk::default();
        let slow = d.start_reading().unwrap();
        assert_eq!(d.start_reading(), None);
        // o gesto passa na frente, e a leitura de depois dele não espera a velha
        assert!(d.start());
        assert_eq!(d.start_reading(), None);
        d.finish(Some(one("a", "esperando", 0)));
        let new = d.start_reading().unwrap();
        assert_eq!(d.read(slow, Vec::new()), None);
        assert_eq!(d.start_reading(), None);
        // a que falhou também abre a vez
        assert!(d.end_reading(new));
        assert!(d.start_reading().is_some());
    }

    #[test]
    fn the_failed_reading_says_when_trying_again_does_not_help() {
        assert!(unread(SESSION_OVER).contains("entre de novo"));
        assert!(!unread(SESSION_OVER).contains("sozinha"));
        assert!(unread("o servidor não respondeu").contains("tenta de novo sozinha"));
    }

    #[test]
    #[cfg(feature = "jogador")]
    fn the_line_is_dim_while_the_piece_has_an_open_petition() {
        let mut d = Desk::default();
        assert_eq!(d.line(3, (1, 2), false).refused, None);
        d.finish(Some(one("a", "proposto", 1)));
        assert!(d.line(3, (1, 2), false).refused.is_some());
        assert_eq!(d.line(4, (1, 2), false).refused, None);
        d.finish(Some(one("a", "recusado", 1)));
        assert_eq!(d.line(3, (1, 2), false).refused, None);
        let why = d.line(3, (1, 2), true).refused;
        assert_eq!(why.as_deref(), Some("A peça está desmaiada"));
    }

    #[test]
    fn the_click_that_was_already_coming_does_not_count() {
        assert!(too_early(1000.0, 900.0));
        // apertou antes da mudança e soltou depois
        assert!(too_early(800.0, 900.0));
        assert!(!too_early(1500.0, 900.0));
        assert!(!too_early(5.0, f64::NEG_INFINITY));
    }
}
