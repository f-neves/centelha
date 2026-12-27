//! A mesa de verdade do lado do Mestre (tarefa 135, passos 2 e 3 do levantamento da mesa): a parte pura da tela de
//! `mesa/combate/`, testada no nativo. O que ela divide com a página do jogador está em [`crate::combat`].
//!
//! - O estado é o [`Board`] do motor, montado pelo `replay` dos eventos do combate ([`Table::open`]). A cena, a
//!   fita, as ordens e as portas saem dele, e não da sala de teste local.
//! - Cada gesto do Mestre vira uma [`Intent`] (as funções `*_intent` e [`floor_intent`]), em JSON pelo
//!   `intent_to_json` do motor, entregue a um [`Transport`]. A resposta ([`read_reply`]) traz os eventos, que a
//!   tela aplica ([`Table::take`]), ou a recusa com a frase do motor.
//! - A prévia (a régua, o custo e o "se eu fizer isto") é o `validate` do motor sobre o `Board` recebido
//!   ([`Table::preview`]), o mesmo que o servidor roda.
//! - O transporte é o [`Transport`]: o de verdade (a função e o canal do combate) mora no pacote
//!   `centelha-mesa-combate` (tarefa 136) e não mexe na tela. O de mentira (`fake.rs`) roda as chamadas do servidor sobre
//!   o próprio estado: só os testes e o pacote de prova o têm, e o publicado, não.

use std::future::Future;
use std::pin::Pin;

use std::cell::RefCell;

use centelha_grid::board::wire;
use centelha_grid::board::{
    Board, Bump, Event, EventKind, Going, Intent, Owner, Piece, Refusal, Role, history, redo_piece,
    replay, restore, starts_after, undo, undo_piece, validate,
};
use centelha_grid::clock::{DeclareKey, Mode, Pace};
use centelha_grid::door::DoorAction;
use centelha_grid::ground::Support;
use centelha_grid::map::DoorState;
use centelha_grid::map::Map;
use centelha_grid::tick::Order;
use centelha_grid::{Dir, Point};

use crate::combat::{self, capital, comma, ids_of, shown_name};
use crate::scene::{Art, Scene};
use crate::unread::Unread;

mod act;
#[cfg(any(test, feature = "prova"))]
mod fake;
mod links;
mod menu;
mod notes;
mod own;
mod people;
pub mod place;
mod repeat;
mod tell;
mod undo;

pub use crate::combat::{fita_columns, intent_text, is_uuid, json_quoted, refusal_line};

pub use act::{
    Acting, Choice, Form, Sent as Declared, declare_intent, declared_line, give_up_intent,
};
#[cfg(any(test, feature = "prova"))]
pub use fake::{FakeServer, fixture_name};
pub use links::{Link, Row};
pub use notes::{
    Batch, NOTE_MAX, Notebook, Notice, count_text, notice_line, omitted_note, read_notes,
    read_notices,
};
pub use own::{ALLY_TELLS, Attack, Numbers, OwnPiece, Reach, Source, read_own, roll_initiative};
pub use people::{NAME_MAX, People, Player, clean_name, player_link};

/// O passo da grade em que a peça nova cai, em cm: o clique do Mestre vira um ponto redondo.
pub const SNAP_CM: i32 = 10;

/// O papel de quem usa esta tela: só o Mestre, até a frente 3.
pub const ROLE: &str = "mestre";

/// O corpo de teste da peça nova (os nomes e as fichas vêm da tabela de peças, numa tarefa futura): o mesmo das peças das fixtures da
/// mesa, de pé, olhando para +x.
pub const RADIUS_CM: i32 = 25;
pub const LIFT: u32 = 10;
pub const REACH_CM: i32 = 100;
pub const HEIGHT_CM: i32 = 170;
pub const PACE: Pace = Pace {
    movement_cm: 250,
    dash_cm: 600,
    run_cm: 900,
};
/// As chaves de teste da ordem de declaração (Raciocínio 3, Prontidão 2, Destreza 4).
pub const KEY: DeclareKey = DeclareKey {
    initiative: 0,
    wits: 3,
    alertness: 2,
    dexterity: 4,
    roll: 0,
};

/// O combate na tela do Mestre: o mapa, o combate novo (a base do desfazer), o estado de agora e o histórico.
#[derive(Debug, Clone)]
pub struct Table {
    map: Map,
    base: Board,
    board: Board,
    log: Vec<Event>,
    /// Os jogadores e os nomes das peças: só para os rótulos, fora do estado.
    people: People,
    /// As peças postas pelo painel ([`own`]): também só para a tela.
    own: Vec<OwnPiece>,
    /// Os esbarrões do último Tick de que se perguntou ([`links`]).
    tick_bumps: RefCell<Option<links::TickBumps>>,
}

impl Table {
    /// O combate pelo mapa do Mestre e pela lista dos eventos desde o combate novo (`[...]`, a do `eventos_desde`):
    /// o `replay` do motor.
    pub fn open(map_json: &str, mode: Mode, log_json: &str) -> Result<Self, Unread> {
        let map = Map::from_json(map_json).map_err(|e| Unread::map(&e))?;
        let log =
            wire::log_from_json(log_json).map_err(|e| Unread::wire("os eventos não abrem", e))?;
        let base = Board::new(&map, mode);
        let board = replay(&base, &map, &log).map_err(|e| format!("os eventos não casam: {e}"))?;
        Ok(Self {
            map,
            base,
            board,
            log,
            people: People::default(),
            own: Vec::new(),
            tick_bumps: RefCell::new(None),
        })
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn log(&self) -> &[Event] {
        &self.log
    }

    /// O hash do estado em 16 dígitos hexadecimais, o mesmo que o servidor responde.
    pub fn hash_text(&self) -> String {
        wire::hash_text(&self.board)
    }

    /// O número do último evento que a tela conhece (0 no combate novo): de onde se pedem os eventos que faltam.
    pub fn seq(&self) -> u64 {
        self.board.seq()
    }

    /// Os números das peças, em ordem.
    pub fn ids(&self) -> Vec<u32> {
        ids_of(&self.board)
    }

    pub fn piece(&self, id: u32) -> Option<&Piece> {
        self.board.pieces().get(id)
    }

    pub fn hidden(&self, id: u32) -> bool {
        self.board.hidden().contains(id)
    }

    /// A peça é aliada do grupo: `Some(true)` se o grupo vê também as intenções dela.
    pub fn ally(&self, id: u32) -> Option<bool> {
        self.board.allies().get(id).copied()
    }

    /// O rótulo da peça, com o que o Mestre precisa saber dela: o nome que só ele vê ou, sem ele, o que os jogadores veem.
    pub fn label(&self, id: u32) -> String {
        let own = self.own_name(id);
        let name = if own.is_empty() {
            shown_name(self.people.name(id))
        } else {
            own
        };
        let player = match self.piece(id).map(|p| p.owner) {
            Some(Owner::Player(n)) => shown_name(self.people.player(n).unwrap_or_default()),
            _ => String::new(),
        };
        // a peça de jogador diz também de quem é, que o nome dado pelo Mestre não diz
        let who = match (name.is_empty(), player.is_empty()) {
            (true, _) => player,
            (false, true) => name,
            (false, false) => format!("{name} ({player})"),
        };
        label(id, &who, self.hidden(id), self.ally(id))
    }

    /// O mesmo rótulo, com o nome que o grupo vê, se é outro, e o Tick em que a peça entra na luta, se ela ainda não entrou. A fita usa o outro: ela já
    /// mostra a entrada, e a coluna do nome é estreita.
    pub fn full_label(&self, id: u32) -> String {
        let mut t = self.label(id);
        let (own, seen) = (self.own_name(id), shown_name(self.people.name(id)));
        if !own.is_empty() && !seen.is_empty() && own != seen {
            t.push_str(&format!(" · o grupo vê {seen}"));
        }
        if let Some(tick) = self.enters_at(id) {
            t.push_str(&format!(" · entra no Tick {tick}"));
        }
        t
    }

    pub fn people(&self) -> &People {
        &self.people
    }

    pub fn people_mut(&mut self) -> &mut People {
        &mut self.people
    }

    /// A lista dos jogadores da mesa chegou. Diz se ela mudou.
    pub fn meet(&mut self, players: Vec<Player>) -> bool {
        let new = players != self.people.players;
        self.people.players = players;
        new
    }

    /// A peça está no relógio (na luta): anda pela ordem do Tick.
    pub fn in_clock(&self, id: u32) -> bool {
        self.board.clock().piece(id).is_some()
    }

    /// O número da peça nova: um depois do maior que o combate já teve. O da peça tirada não volta: o banco apagaria o nome,
    /// a anotação e a aparência dela, e o desfazer a traria sem nada disso.
    pub fn next_number(&self) -> u32 {
        let placed = self.log.iter().filter_map(|e| match e.kind {
            EventKind::Placed { piece, .. } => Some(piece),
            _ => None,
        });
        let last = placed.chain(self.ids().last().copied()).max();
        last.map_or(1, |n| n.saturating_add(1))
    }

    /// Os eventos chegaram: entram no histórico e no estado. O `desfeito` e o `restaurado` refazem o estado pelo histórico
    /// (o motor não os aplica sozinhos). Se algum não casa, nada muda e a recusa volta em texto.
    pub fn take(&mut self, events: &[Event]) -> Result<(), String> {
        let mut log = self.log.clone();
        log.extend(events.iter().cloned());
        let board = if events.iter().any(|e| {
            matches!(
                e.kind,
                EventKind::Reverted { .. } | EventKind::Restored { .. }
            )
        }) {
            replay(&self.base, &self.map, &log).map_err(|e| e.to_string())?
        } else {
            let mut b = self.board.clone();
            for e in events {
                centelha_grid::board::apply(&mut b, &self.map, e).map_err(|e| e.to_string())?;
            }
            b
        };
        self.log = log;
        self.board = board;
        Ok(())
    }

    /// Os eventos que chegaram, sem os que a tela já tem: o pedido que voltou pela função e o mesmo evento que o
    /// canal já trouxe não entram duas vezes. Só entram os que seguem o último conhecido, de um em um; se faltar
    /// algum no meio, nada muda e a recusa volta em texto. Devolve os que entraram.
    pub fn take_fresh(&mut self, events: Vec<Event>) -> Result<Vec<Event>, String> {
        let known = self.board.seq();
        let fresh: Vec<Event> = events.into_iter().filter(|e| e.seq > known).collect();
        let mut want = known;
        for e in &fresh {
            want = want.saturating_add(1);
            if e.seq != want {
                return Err(format!(
                    "faltam eventos: a tela está no {known} e chegou o {}",
                    e.seq
                ));
            }
        }
        self.take(&fresh)?;
        for e in &fresh {
            // a peça nova começa sem nome, como no servidor
            if let EventKind::Placed { piece, .. } = e.kind {
                self.people.forget(piece);
                self.forget_own(piece);
            }
            // o servidor apaga a linha da peça cujo pôr se desfez, e a devolve no refazer: a que a tela tem com o número
            // pode ser de outra, até a lista ser lida de novo
            if let Some(piece) = self.placing_turned(&e.kind) {
                self.forget_own(piece);
            }
        }
        Ok(fresh)
    }

    /// O hash do estado refeito do zero pelo `replay` do histórico (para a P2 conferir o estado que a tela montou
    /// evento a evento).
    pub fn replayed_hash(&self) -> Option<String> {
        replay(&self.base, &self.map, &self.log)
            .ok()
            .map(|b| wire::hash_text(&b))
    }

    /// O que o Desfazer faria agora, em texto, e se passa: o evento que ele desfaz, ou a recusa do motor.
    pub fn undo_preview(&self) -> (String, bool) {
        let Some(seq) = self.last_valid() else {
            return ("Nada a desfazer.".to_owned(), false);
        };
        if let Some(text) = self.undo_block_line() {
            return (text, true);
        }
        match self.preview(&self.undo_ask(seq)) {
            Err(why) => (capital(&why.to_string()), false),
            Ok(_) => (self.undo_line(seq), true),
        }
    }

    /// O último evento que ainda vale, o que o Desfazer desfaz: o mais novo que não é um `desfeito` nem foi
    /// desfeito.
    pub fn last_valid(&self) -> Option<u64> {
        self.valid().last().copied()
    }

    /// O pedido de desfazer o `seq`, o último que ainda vale. A ação na porta que veio com a ordem de parar sai junto com
    /// ela, para o Desfazer ser um só.
    pub fn undo_ask(&self, seq: u64) -> Intent {
        let kind = |n: u64| self.log.iter().find(|e| e.seq == n).map(|e| &e.kind);
        let valid = self.valid();
        let before = valid.iter().rev().nth(1).copied();
        match before.filter(|&n| n.checked_add(1) == Some(seq)) {
            Some(stop)
                if kind(stop)
                    .zip(kind(seq))
                    .is_some_and(|(a, b)| starts_after(a, b)) =>
            {
                Intent::Undo {
                    seq: stop,
                    until: Some(seq),
                }
            }
            _ => undo_intent(seq),
        }
    }

    /// O evento `seq` é um `completada`: os `esbarrou` que vêm com ele são dele, como os do Tick.
    fn completes(&self, seq: u64) -> bool {
        self.at(seq)
            .is_some_and(|(_, e)| matches!(e.kind, EventKind::Completed { .. }))
    }

    /// Os eventos que ainda valem, em ordem.
    fn valid(&self) -> Vec<u64> {
        // o histórico da tela já passou pelo motor
        history(self.base.seq(), &self.log)
            .unwrap_or_default()
            .valid
    }

    /// A prévia: o que o motor responderia à intenção do Mestre no estado de agora (o `validate`, ou o `undo` com o
    /// histórico), sem mudar nada.
    pub fn preview(&self, intent: &Intent) -> Result<Vec<Event>, Refusal> {
        match intent {
            Intent::Undo { seq, until } => {
                undo(&self.base, &self.map, Role::Master, &self.log, *seq, *until).map(|(e, _)| e)
            }
            Intent::Restore { seq } => {
                restore(&self.base, &self.map, Role::Master, &self.log, *seq).map(|(e, _)| e)
            }
            Intent::UndoPiece { piece } => {
                undo_piece(&self.base, &self.map, Role::Master, &self.log, *piece).map(|(e, _)| e)
            }
            Intent::RedoPiece { piece } => {
                redo_piece(&self.base, &self.map, Role::Master, &self.log, *piece).map(|(e, _)| e)
            }
            _ => validate(&self.board, &self.map, Role::Master, intent),
        }
    }
}

/// A resposta da mesa a uma intenção: os eventos (com o texto de cada um, como chegou, e o hash do estado depois
/// deles), ou a recusa com o código estável e a frase do motor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Events {
        events: Vec<Event>,
        texts: Vec<String>,
        hash: String,
        /// Os avisos dos esbarrões (nada: a mesa gravou, mas não leu os avisos).
        notices: Option<Vec<Notice>>,
    },
    Refused {
        code: String,
        phrase: String,
    },
}

/// O que a tela fez com os eventos que chegaram de fora (o canal, o pulso, a volta de uma queda).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fed {
    /// Entraram tantos eventos novos (os que a tela já tinha ficam de fora).
    Applied(usize),
    /// A tela espera uma resposta ou anima: quem trouxe os eventos tenta de novo daqui a pouco.
    Busy,
    /// A mesa mandou o que esta página não conhece: ela é mais antiga.
    Old,
    /// Os eventos não casam com o estado da tela (faltam eventos no meio, ou o motor não os aceita).
    Failed,
}

/// Os eventos de uma lista de textos (um evento cada), pela leitura estrita do motor.
pub fn read_events(texts: &[String]) -> Result<Vec<Event>, Unread> {
    texts
        .iter()
        .map(|t| wire::event_from_json(t).map_err(|e| Unread::wire("um evento não abre", e)))
        .collect()
}

/// Lê o corpo da resposta da função (`{"eventos":[...],"hash","seq"}` ou `{"recusa","frase"}`; o `{"erro","frase"}`
/// do motor conta como recusa). Os eventos passam pela leitura estrita do motor.
pub fn read_reply(text: &str) -> Result<Reply, Unread> {
    let fields = object_fields(text).ok_or("a resposta não é um objeto JSON")?;
    let get = |k: &str| fields.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let string = |k: &str| get(k).and_then(json_string);
    if let Some(list) = get("eventos") {
        let texts = array_items(list).ok_or("os eventos não são uma lista")?;
        let events = read_events(&texts)?;
        let hash = string("hash").ok_or("a resposta não traz o hash")?;
        return Ok(Reply::Events {
            events,
            texts,
            hash,
            notices: get("avisos").map_or_else(|| Some(Vec::new()), read_notices),
        });
    }
    let code = string("recusa")
        .or_else(|| string("erro"))
        .ok_or("a resposta não traz eventos nem recusa")?;
    Ok(Reply::Refused {
        code,
        phrase: string("frase").unwrap_or_default(),
    })
}

/// Os eventos do combate de teste depois do passo `upto` do cenário das fixtures da mesa (`steps`, o texto de cada
/// `cenario/NN-*.json`, em ordem): os eventos das respostas das chamadas `intencao` e `desfazer` até ele, em lista,
/// com o texto de cada evento como a fixture o tem. É o `passo-NN.json` que o gerador grava para a página.
pub fn step_log(steps: &[&str], upto: usize) -> Result<String, String> {
    let mut out = Vec::new();
    for (n, text) in steps.iter().enumerate().take(upto.saturating_add(1)) {
        let fields = object_fields(text).ok_or_else(|| format!("o passo {n} não é um objeto"))?;
        let get = |k: &str| fields.iter().find(|(f, _)| f == k).map(|(_, v)| v.as_str());
        let call = get("chamada").and_then(json_string).unwrap_or_default();
        if !matches!(call.as_str(), "intencao" | "desfazer") {
            continue;
        }
        let reply = get("resposta").ok_or_else(|| format!("o passo {n} não tem resposta"))?;
        let reply = object_fields(reply).ok_or_else(|| format!("a resposta do passo {n} torta"))?;
        if let Some((_, list)) = reply.iter().find(|(f, _)| f == "eventos") {
            out.extend(array_items(list).ok_or_else(|| format!("os eventos do passo {n}"))?);
        }
    }
    Ok(format!("[{}]", out.join(",")))
}

/// Um passo da leitura do JSON: o fim do valor que começa em `i` (pulando o valor inteiro), ou `None` se o texto
/// está torto. Só o bastante para separar os campos da resposta; quem lê cada valor de verdade é o motor.
fn skip_value(b: &[u8], mut i: usize) -> Option<usize> {
    i = skip_ws(b, i);
    match *b.get(i)? {
        b'"' => skip_string(b, i),
        b'{' | b'[' => {
            let mut depth = 0usize;
            while i < b.len() {
                match b[i] {
                    b'"' => {
                        i = skip_string(b, i)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(i + 1);
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            None
        }
        _ => {
            let start = i;
            while i < b.len() && !matches!(b[i], b',' | b'}' | b']') && !b[i].is_ascii_whitespace()
            {
                i += 1;
            }
            (i > start).then_some(i)
        }
    }
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// O fim do texto entre aspas que começa em `i` (a aspa de abertura).
fn skip_string(b: &[u8], mut i: usize) -> Option<usize> {
    i += 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

/// Os campos do objeto JSON de cima, cada um com o texto do valor como veio.
fn object_fields(text: &str) -> Option<Vec<(String, String)>> {
    let b = text.as_bytes();
    let mut i = skip_ws(b, 0);
    if b.get(i) != Some(&b'{') {
        return None;
    }
    i = skip_ws(b, i + 1);
    let mut out = Vec::new();
    if b.get(i) == Some(&b'}') {
        return (skip_ws(b, i + 1) == b.len()).then_some(out);
    }
    loop {
        let end = skip_string(b, i).filter(|_| b.get(i) == Some(&b'"'))?;
        let name = json_string(&text[i..end])?;
        i = skip_ws(b, end);
        if b.get(i) != Some(&b':') {
            return None;
        }
        let from = skip_ws(b, i + 1);
        let to = skip_value(b, from)?;
        out.push((name, text[from..to].to_owned()));
        i = skip_ws(b, to);
        match b.get(i)? {
            b',' => i = skip_ws(b, i + 1),
            b'}' => return (skip_ws(b, i + 1) == b.len()).then_some(out),
            _ => return None,
        }
    }
}

/// Os itens da lista JSON, cada um com o texto como veio.
fn array_items(text: &str) -> Option<Vec<String>> {
    let b = text.as_bytes();
    let mut i = skip_ws(b, 0);
    if b.get(i) != Some(&b'[') {
        return None;
    }
    i = skip_ws(b, i + 1);
    let mut out = Vec::new();
    if b.get(i) == Some(&b']') {
        return Some(out);
    }
    loop {
        let to = skip_value(b, i)?;
        out.push(text[i..to].to_owned());
        i = skip_ws(b, to);
        match b.get(i)? {
            b',' => i = skip_ws(b, i + 1),
            b']' => return Some(out),
            _ => return None,
        }
    }
}

/// O texto de um valor JSON entre aspas, com os escapes lidos; `None` se não é texto.
fn json_string(v: &str) -> Option<String> {
    let v = v.trim();
    let inner = v.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            'u' => {
                let hex = |cs: &mut std::str::Chars<'_>| -> Option<u32> {
                    let s: String = cs.by_ref().take(4).collect();
                    (s.len() == 4).then(|| u32::from_str_radix(&s, 16).ok())?
                };
                let hi = hex(&mut chars)?;
                let code = if (0xD800..0xDC00).contains(&hi) {
                    if chars.next()? != '\\' || chars.next()? != 'u' {
                        return None;
                    }
                    let lo = hex(&mut chars)?;
                    0x10000 + ((hi - 0xD800) << 10) + (lo.checked_sub(0xDC00)?)
                } else {
                    hi
                };
                out.push(char::from_u32(code)?);
            }
            other => out.push(other),
        }
    }
    Some(out)
}

/// A resposta que ainda vai chegar: o corpo da resposta da função, ou o erro de transporte em texto.
pub type Pending = Pin<Box<dyn Future<Output = Result<String, String>>>>;

/// As linhas do registro que dizem por que o gesto não saiu.
pub const CLOSED: &str = "O combate está encerrado: nada se grava nele até reabrir.";
pub const BUSY: &str = "A mesa ainda está respondendo: espere um instante e faça de novo.";

/// Por que nenhum gesto sai agora, se é o caso. `stuck`: o que só recarregar resolve (a página antiga, o estado que não bate).
/// Vem antes de tudo: a intenção de antes pode ter valido sem a tela saber, e outra a repetiria.
pub fn held(stuck: Option<&'static str>, closed: bool, busy: bool) -> Option<&'static str> {
    stuck.or(closed.then_some(CLOSED)).or(busy.then_some(BUSY))
}

/// O transporte da mesa: manda a intenção (o texto exato, byte a byte, e o identificador do cliente, que faz a
/// repetição devolver a mesma resposta) e recebe o corpo da resposta. O servidor de mentira das provas responde no navegador; o
/// transporte de verdade fala com a função `mesa-intencao`.
pub trait Transport {
    fn send(&self, intent: String, id: String) -> Pending;
    /// Pede a peça nova ([`place::Placing::request`]), com o identificador do cliente. A resposta traz os eventos, como a
    /// de um gesto, e a peça ([`place::read_placed`]).
    fn place(&self, request: String, id: String) -> Pending;
    /// O que o Mestre pede fora do combate. A recusa volta em frase, sem ponto final.
    fn aside(&self, what: Aside) -> Pending;
}

/// O que o Mestre lê e grava ao lado do combate: não é intenção, não gera evento e não muda o estado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aside {
    /// Todas as anotações ([`read_notes`]).
    Notes,
    /// Grava a anotação da peça (vazia ou só espaço, apaga).
    Note(u32, String),
    /// Os nomes que os jogadores veem ([`read_notes`]: a peça e o nome; a que não vem está oculta).
    Names,
    /// Grava o nome da peça (vazio, oculta).
    Name(u32, String),
    /// Os jogadores da mesa ([`read_players`]: o número, o nome, e o `seq` 1 em quem ainda está nela).
    Players,
    /// As fichas da mesa ([`place::read_sheets`]).
    Sheets,
    /// As peças postas pelo painel, com o nome que só o Mestre vê e os números ([`read_own`]).
    Own,
    /// Encerra o combate (`true`), ou o reabre. Só quem o abriu, e é sempre quem está nesta tela.
    End(bool),
}

/// Lê a lista dos jogadores que [`Aside::Players`] devolve.
pub fn read_players(list: &str) -> Option<Vec<Player>> {
    Some(
        read_notes(list)?
            .into_iter()
            .map(|p| Player {
                number: p.piece,
                name: p.text,
                here: p.seq == 1,
            })
            .collect(),
    )
}

/// O ponto na grade de [`SNAP_CM`] mais perto.
pub fn snap(p: Point) -> Option<Point> {
    let r = |v: i32| (v + SNAP_CM / 2).div_euclid(SNAP_CM) * SNAP_CM;
    Point::new(r(p.x()), r(p.y())).ok()
}

/// A peça de teste: onde (na grade), o lado e o dono, e se entra escondida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewPiece {
    pub at: Point,
    pub side: u32,
    pub owner: Owner,
    pub hidden: bool,
}

/// O corpo de teste da peça nova (o mesmo das fixtures), de pé, olhando para +x.
pub fn body(p: &NewPiece) -> Option<Piece> {
    Some(Piece {
        pos: p.at,
        radius: RADIUS_CM,
        facing: Dir::new(1, 0).ok()?,
        standing: true,
        side: p.side,
        overhead_lift: LIFT,
        reach: REACH_CM,
        height: HEIGHT_CM,
        support: Support::Biped,
        owner: p.owner,
        pace: PACE,
        key: Some(KEY),
        swarm: None,
    })
}

/// Pôr: a peça `number` no ponto, ou já escondida (`por_escondida`).
pub fn place_intent(number: u32, p: &NewPiece) -> Option<Intent> {
    let body = body(p)?;
    Some(if p.hidden {
        Intent::PlaceHidden {
            piece: number,
            body,
        }
    } else {
        Intent::Place {
            piece: number,
            body,
        }
    })
}

pub fn remove_intent(piece: u32) -> Intent {
    Intent::Remove { piece }
}

pub fn reposition_intent(piece: u32, to: Point) -> Intent {
    Intent::Reposition { piece, to }
}

/// O que pôr a peça em `at` manda no modo livre do Mestre: o reposicionar, na grade. Nada se ela já está ali.
pub fn free_move(table: &Table, piece: u32, at: Point) -> Option<Intent> {
    let to = snap(at)?;
    let moves = table.piece(piece)?.pos != to;
    moves.then(|| reposition_intent(piece, to))
}

pub fn close_tick_intent() -> Intent {
    Intent::CloseTick
}

pub fn undo_intent(seq: u64) -> Intent {
    Intent::Undo { seq, until: None }
}

/// A recusa da peça nova cujo dono não é jogador da mesa. É da função do servidor, e não do motor.
pub const OWNER_GONE: &str = "dono_invalido";
/// O código da recusa de desfazer um evento que não é o último que vale.
pub const NOT_LAST: &str = "nao_e_o_ultimo";

/// O último evento que a intenção pede para desfazer, se ela é o desfazer.
pub fn undo_target(intent: &str) -> Option<u64> {
    match wire::intent_from_json(intent) {
        Ok(Intent::Undo { seq, until }) => Some(until.unwrap_or(seq)),
        _ => None,
    }
}

pub fn hide_intent(piece: u32, mark: bool) -> Intent {
    Intent::Hide { piece, mark }
}

pub fn show_intent(piece: u32) -> Intent {
    Intent::Show { piece }
}

/// Aliar o NPC do Mestre: ele dá vista ao grupo; `shows_intents`, o grupo vê também as intenções dele.
pub fn ally_intent(piece: u32, shows_intents: bool) -> Intent {
    Intent::Ally {
        piece,
        shows_intents,
    }
}

pub fn unally_intent(piece: u32) -> Intent {
    Intent::Unally { piece }
}

/// A Iniciativa rolada: cada peça com a iniciativa e o 1d6 de desempate (0 sem desempate), em ordem de peça.
pub fn initiative_intent(rolls: &[(u32, i32, u8)]) -> Option<Intent> {
    if rolls.is_empty() {
        return None;
    }
    let mut rolls = rolls.to_vec();
    rolls.sort_by_key(|r| r.0);
    Some(Intent::Initiative { rolls })
}

/// O clique num muro: com "Revelar" armado, o Mestre revela; senão a peça escolhida (ou o Mestre, sem peça) abre a
/// porta fechada e fecha a aberta. `open` é o estado de agora da abertura (`None`: o muro não é abertura, e o motor
/// recusa com a frase dele).
pub fn door_intent(piece: Option<u32>, wall: usize, open: Option<bool>, reveal: bool) -> Intent {
    let action = if reveal {
        DoorAction::Reveal
    } else if open == Some(true) {
        DoorAction::Close
    } else {
        DoorAction::Open
    };
    Intent::Door {
        piece: if reveal { None } else { piece },
        wall,
        action,
    }
}

/// O clique no chão com a peça escolhida ([`combat::floor_intent`]).
pub fn floor_intent(table: &Table, piece: u32, route: &[Point], jump: bool) -> Option<Intent> {
    combat::floor_intent(&table.board, piece, route, jump)
}

/// A régua do Mestre: o que o motor responderia ao gesto (o `validate`), em texto, e se passa.
pub fn preview_text(r: &Result<Vec<Event>, Refusal>) -> (String, bool) {
    match r {
        Err(why) => (capital(&why.to_string()), false),
        Ok(events) => {
            let text = events
                .iter()
                .enumerate()
                .map(|(i, e)| match &e.kind {
                    EventKind::Moved { cost, .. } => {
                        format!(
                            "anda {} m de passo",
                            comma(i64::try_from(*cost).unwrap_or(i64::MAX), 100_000, 2)
                        )
                    }
                    // a ordem que não é o primeiro evento é a de quem perdeu o alvo de vista
                    EventKind::Ordered { piece, .. } if i > 0 => {
                        format!("A peça {piece} perde o alvo de vista e vai até a marca.")
                    }
                    EventKind::Ordered { .. } => "clique para dar a ordem".to_owned(),
                    other => event_line(other),
                })
                .collect::<Vec<_>>()
                .join(" ");
            (capital(&text), true)
        }
    }
}

/// A cena do combate do Mestre: o mapa inteiro, com o rótulo provisório de cada peça.
pub fn scene_of(table: &Table, arts: &[Art]) -> (Scene, Vec<u32>) {
    combat::scene_of(table.board(), table.map(), &|id| table.full_label(id), arts)
}

/// O rótulo da peça: o número do motor, quem ela é (`who`, já pronto para mostrar: o nome que os jogadores veem, o jogador
/// dono dela, ou os dois), e se ela está escondida ou é aliada (com as intenções à vista do grupo ou não).
pub fn label(id: u32, who: &str, hidden: bool, ally: Option<bool>) -> String {
    let mut t = format!("Peça {id}");
    if !who.is_empty() {
        t.push_str(" · ");
        t.push_str(who);
    }
    if hidden {
        t.push_str(" · escondida");
    }
    match ally {
        Some(true) => t.push_str(" · aliada, com as intenções"),
        Some(false) => t.push_str(" · aliada"),
        None => {}
    }
    t
}

fn door_word(s: DoorState) -> &'static str {
    match s {
        DoorState::Open => "aberta",
        DoorState::Closed => "fechada",
    }
}

/// As linhas do registro depois da do Tick fechado: as ordens que seguem no Tick seguinte, e quem perdeu o alvo de
/// vista. Sem ordem que siga, nenhuma. Do completar e da peça que volta, só quem perdeu o alvo.
pub fn going_lines(k: &EventKind) -> Vec<String> {
    let going = match k {
        EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. } => &more.going,
        EventKind::PieceBack { going, .. } => going,
        _ => return Vec::new(),
    };
    let mut lines = Vec::new();
    // no completar e na peça que volta, as outras ordens ficam como estavam, e só a que virou a ida à marca vem no evento
    let tick = matches!(k, EventKind::TickClosed { .. });
    let ids: Vec<String> = going
        .iter()
        .filter(|_| tick)
        .map(|g| g.piece().to_string())
        .collect();
    match &ids[..] {
        [] => {}
        [one] => lines.push(format!("Segue com a ordem: peça {one}.")),
        [rest @ .., last] if ids.len() <= GOING_NAMED => lines.push(format!(
            "Seguem com a ordem: peças {} e {last}.",
            rest.join(", ")
        )),
        _ => lines.push(format!("Seguem com a ordem: {} peças.", ids.len())),
    }
    for g in going {
        if let Going::ToMark { piece, mark } = g {
            lines.push(format!(
                "A peça {piece} perdeu o alvo de vista e vai até onde o viu, em ({}, {}).",
                mark.x(),
                mark.y()
            ));
        }
    }
    lines
}

/// A mudança de uma porta, no registro.
fn door_line(wall: usize, state: DoorState, revealed: bool) -> String {
    let shown = if revealed {
        ", revelada aos jogadores"
    } else {
        ""
    };
    format!("Porta do muro {wall} {}{shown}.", door_word(state))
}

/// As linhas do registro com o que as portas fizeram no Tick fechado: quem chegou a uma e começa a agir, e as que
/// mudaram.
pub fn door_lines(k: &EventKind) -> Vec<String> {
    let (EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. }) = k else {
        return Vec::new();
    };
    let users = more
        .users
        .iter()
        .map(|id| format!("A peça {id} chegou à porta: a ação começa no Tick seguinte."));
    let doors = more
        .doors
        .iter()
        .map(|&(wall, state, revealed)| door_line(wall, state, revealed));
    users.chain(doors).collect()
}

/// Os avisos do Tick fechado, que só o Mestre recebe, com a peça de cada um para o destaque: o barulho de quem fechou a
/// porta depressa, e a peça sobre a qual uma porta se fechou. O que vem depois, quem mestra decide.
pub fn door_notices(k: &EventKind) -> Vec<(String, u32)> {
    let (EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. }) = k else {
        return Vec::new();
    };
    let noise = more.noise.iter().map(|&(wall, id)| {
        let text = format!(
            "Aviso: a peça {id} fechou depressa a porta do muro {wall}, com barulho. Os jogadores não recebem nada: decida quem ouviu."
        );
        (text, id)
    });
    let in_gap = more.in_gap.iter().map(|&(wall, id)| {
        let text = format!(
            "Aviso: a porta do muro {wall} se fechou com a peça {id} no vão. Os jogadores não recebem nada: decida o que acontece."
        );
        (text, id)
    });
    noise.chain(in_gap).collect()
}

/// O evento mudou alguma porta: o desenho delas se refaz. O desfazer e o refazer podem ter mexido numa.
pub fn doors_changed(k: &EventKind) -> bool {
    match k {
        EventKind::Door { .. } | EventKind::Reverted { .. } | EventKind::Restored { .. } => true,
        EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. } => {
            !more.doors.is_empty()
        }
        _ => false,
    }
}

/// Até quantas peças a linha das ordens que seguem diz uma a uma.
const GOING_NAMED: usize = 12;

/// A linha do registro de um evento.
pub fn event_line(k: &EventKind) -> String {
    match k {
        EventKind::Placed { piece, .. } => format!("Peça {piece} posta."),
        EventKind::Removed { piece } => format!("Peça {piece} tirada."),
        EventKind::Moved { piece, cost, .. } => format!(
            "Peça {piece} andou ({} m de passo).",
            comma(i64::try_from(*cost).unwrap_or(i64::MAX), 100_000, 2)
        ),
        EventKind::Repositioned { piece, to } => {
            format!("Peça {piece} reposicionada em ({}, {}).", to.x(), to.y())
        }
        EventKind::Faced { piece, .. } => format!("Peça {piece} virou."),
        EventKind::Clock(e) => act::clock_line(e),
        EventKind::Door {
            wall,
            state,
            revealed,
        } => door_line(*wall, *state, *revealed),
        EventKind::Entered { entries } => {
            let list = entries
                .iter()
                .map(|e| format!("peça {} no Tick {}", e.piece, e.entry.tick))
                .collect::<Vec<_>>()
                .join(", ");
            format!("Na luta: {list}.")
        }
        EventKind::Ordered {
            piece,
            order: Order::GoAlong { path, .. },
        } if path.is_empty() => format!("Peça {piece} parada: não tem mais ordem."),
        EventKind::Ordered { piece, .. } => format!("Peça {piece} com ordem."),
        EventKind::TickClosed {
            tick,
            positions,
            refused,
            ..
        } => {
            // só quem saiu do lugar está em `positions`: quem tinha ordem e não andou não aparece aqui
            let mut t = if positions.is_empty() {
                format!("Tick {tick} fechado: nenhuma peça andou")
            } else {
                format!("Tick {tick} fechado: {} peça(s) andaram", positions.len())
            };
            if !refused.is_empty() {
                t.push_str(&format!(", {} ordem(ns) recusada(s)", refused.len()));
            }
            t.push('.');
            t
        }
        EventKind::Completed {
            piece, to, drops, ..
        } => {
            let mut t = match to {
                Some(at) => format!(
                    "Peça {piece} completou já o que fazia, e terminou em ({}, {})",
                    at.x(),
                    at.y()
                ),
                None => format!("Peça {piece} completou já o que fazia"),
            };
            for (_, d) in drops {
                t.push_str(&format!(", com uma queda de {} cm", d.height));
            }
            t.push('.');
            t
        }
        EventKind::PieceBack {
            piece,
            seq,
            redo,
            state,
            ..
        } => {
            let how = if *redo { "refeito" } else { "desfeito" };
            let end = match state {
                Some(s) => format!("está em ({}, {})", s.body.pos.x(), s.body.pos.y()),
                None => "saiu do mapa".to_owned(),
            };
            format!("Peça {piece}: {how} só nela o evento {seq}, e ela {end}.")
        }
        EventKind::Reverted { seq } => format!("Desfeito o evento {seq}."),
        EventKind::Restored { seq } => format!("Refeito o evento {seq}."),
        EventKind::Hidden { piece, mark } => {
            if *mark {
                format!("Peça {piece} escondida, com a marca.")
            } else {
                format!("Peça {piece} escondida, sem marca.")
            }
        }
        EventKind::Shown { piece } => format!("Peça {piece} mostrada."),
        EventKind::Allied {
            piece,
            shows_intents,
        } => {
            if *shows_intents {
                format!("Peça {piece} aliada, com as intenções à vista do grupo.")
            } else {
                format!("Peça {piece} aliada, sem as intenções.")
            }
        }
        EventKind::Unallied { piece } => format!("Peça {piece} deixou de ser aliada."),
        EventKind::Bumped { piece, into, pos } => {
            let (x, y) = (pos.x(), pos.y());
            match into {
                Bump::Piece(other) => {
                    format!("A peça {piece} esbarrou na peça {other} e parou em ({x}, {y}).")
                }
                Bump::Wall(wall) => {
                    format!(
                        "A peça {piece} esbarrou na porta do muro {wall} e parou em ({x}, {y})."
                    )
                }
            }
        }
        EventKind::BumpsOmitted { count } => {
            format!("Esbarrões deste Tick fora da lista: {count}.")
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const DIR: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../centelha-grid/tests/fixtures/mesa"
    );

    fn read(path: &str) -> String {
        std::fs::read_to_string(format!("{DIR}/{path}")).unwrap()
    }

    /// Os passos do cenário: (nome, o JSON do passo).
    fn steps() -> Vec<(String, serde_json::Value)> {
        let mut names: Vec<String> = std::fs::read_dir(format!("{DIR}/cenario"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
            .into_iter()
            .map(|n| {
                let v = serde_json::from_str(&read(&format!("cenario/{n}"))).unwrap();
                (n, v)
            })
            .collect()
    }

    /// Os eventos das respostas até o passo `upto` (incluído), em lista JSON.
    pub(crate) fn log_through(upto: usize) -> String {
        let texts: Vec<String> = steps()
            .iter()
            .map(|(n, _)| read(&format!("cenario/{n}")))
            .collect();
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        step_log(&refs, upto).unwrap()
    }

    pub(crate) fn map() -> String {
        read("mapa.json")
    }

    pub(super) fn uid(n: usize) -> String {
        format!("0000{n:04x}-0000-4000-8000-000000000135")
    }

    fn block_on(mut f: Pending) -> Result<String, String> {
        let waker = std::task::Waker::noop();
        let mut cx = std::task::Context::from_waker(waker);
        match f.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(v) => v,
            std::task::Poll::Pending => panic!("o transporte falso não respondeu na hora"),
        }
    }

    /// O que só recarregar resolve segura todo gesto, e vem antes do resto: ele não passa quando a mesa responde ou reabre.
    #[test]
    fn nothing_leaves_a_screen_that_only_a_reload_fixes() {
        use crate::unread::{APART, OLD_PAGE};
        assert_eq!(held(None, false, false), None);
        assert_eq!(held(None, false, true), Some(BUSY));
        assert_eq!(held(None, true, true), Some(CLOSED));
        for why in [OLD_PAGE, APART] {
            for (closed, busy) in [(false, false), (true, false), (false, true), (true, true)] {
                assert_eq!(held(Some(why), closed, busy), Some(why));
            }
        }
    }

    #[test]
    fn the_table_opened_by_replay_has_the_hash_of_each_step() {
        for (i, (name, s)) in steps().iter().enumerate() {
            let Some(hash) = s["resposta"]["hash"].as_str() else {
                continue;
            };
            let t = Table::open(&map(), Mode::Pgr, &log_through(i)).unwrap();
            assert_eq!(t.hash_text(), hash, "{name}");
        }
    }

    /// Cada intenção do Mestre no cenário, mandada ao servidor de mentira no estado do passo de antes: a mesma
    /// resposta da fixture (os eventos byte a byte e o hash, ou a recusa e a frase).
    #[test]
    fn the_fake_server_answers_each_master_step_like_the_fixture() {
        let mut checked = 0;
        for (i, (name, s)) in steps().iter().enumerate() {
            let call = s["chamada"].as_str().unwrap();
            if !matches!(call, "intencao" | "desfazer") || s["papel"] != "mestre" {
                continue;
            }
            let fake = FakeServer::new(&map(), Mode::Pgr, &log_through(i - 1)).unwrap();
            let intent = serde_json::to_string(&s["intencao"]).unwrap();
            let got = block_on(fake.send(intent.clone(), uid(i))).unwrap();
            let got: serde_json::Value = serde_json::from_str(&got).unwrap();
            let want = &s["resposta"];
            if let Some(events) = want.get("eventos") {
                assert_eq!(got["eventos"], *events, "{name}");
                assert_eq!(got["hash"], want["hash"], "{name}");
                assert_eq!(fake.hash_text(), want["hash"].as_str().unwrap(), "{name}");
            } else {
                assert_eq!(got["recusa"], want["recusa"], "{name}");
                assert_eq!(got["frase"], want["frase"], "{name}");
            }
            assert_eq!(fake.received(), vec![intent], "{name}");
            checked += 1;
        }
        assert_eq!(checked, 55);
    }

    /// O servidor de mentira guarda o histórico do que respondeu: o desfazer depois de um Tick fechado por ele
    /// mesmo acha o evento (o `eventos_desde` da função).
    #[test]
    fn the_fake_server_undoes_what_it_answered_itself() {
        let fake = FakeServer::new(&map(), Mode::Pgr, &log_through(15)).unwrap();
        let all = steps();
        for n in [16, 17, 18, 19] {
            let intent = serde_json::to_string(&all[n].1["intencao"]).unwrap();
            let got: serde_json::Value =
                serde_json::from_str(&fake.answer(&intent, &uid(n))).unwrap();
            assert_eq!(got["eventos"], all[n].1["resposta"]["eventos"], "passo {n}");
            assert_eq!(
                fake.hash_text(),
                all[n].1["resposta"]["hash"].as_str().unwrap()
            );
        }
    }

    #[test]
    fn the_same_id_gets_the_same_answer_without_running_again() {
        let fake = FakeServer::new(&map(), Mode::Pgr, &log_through(4)).unwrap();
        let close = intent_text(&close_tick_intent()).unwrap();
        let hide = intent_text(&hide_intent(3, true)).unwrap();
        let a = fake.answer(&hide, &uid(1));
        let h = fake.hash_text();
        assert_eq!(fake.answer(&hide, &uid(1)), a);
        assert_eq!(fake.hash_text(), h);
        assert!(fake.answer(&hide, &uid(2)).contains("ja_escondida"));
        assert!(fake.answer(&close, &uid(3)).contains("\"tipo\":\"tick\""));
    }

    #[test]
    fn the_reply_reader_reads_events_refusals_and_refuses_the_rest() {
        let ok = read_reply(
            "{\"eventos\":[{\"v\":1,\"seq\":11,\"tipo\":\"desfeito\",\"evento\":10}],\"hash\":\"ab\",\"seq\":11}",
        )
        .unwrap();
        match ok {
            Reply::Events {
                events,
                texts,
                hash,
                notices,
            } => {
                assert_eq!(notices, Some(Vec::new()));
                assert_eq!(events.len(), 1);
                assert_eq!(
                    texts,
                    vec!["{\"v\":1,\"seq\":11,\"tipo\":\"desfeito\",\"evento\":10}"]
                );
                assert_eq!(hash, "ab");
            }
            Reply::Refused { .. } => panic!(),
        }
        assert_eq!(
            read_reply("{\"recusa\":\"so_mestre\",\"frase\":\"s\\u00f3 o \\\"Mestre\\\"\"}")
                .unwrap(),
            Reply::Refused {
                code: "so_mestre".into(),
                phrase: "só o \"Mestre\"".into()
            }
        );
        assert_eq!(
            read_reply(" { \"erro\" : \"x\" , \"frase\" : \"y\" } ").unwrap(),
            Reply::Refused {
                code: "x".into(),
                phrase: "y".into()
            }
        );
        assert!(read_reply("{\"eventos\":[{\"v\":1}],\"hash\":\"a\"}").is_err());
        assert!(read_reply("{\"eventos\":[]}").is_err());
        assert!(read_reply("{}").is_err());
        assert!(read_reply("[]").is_err());
        assert!(read_reply("{\"recusa\":\"a\"} x").is_err());
        assert!(read_reply("").is_err());
    }

    /// Os gestos que a fixture tem: a intenção da tela é a mesma, byte a byte.
    #[test]
    fn each_gesture_writes_the_intent_of_the_fixture() {
        let all = steps();
        let fixture = |n: &str| {
            let s = &all.iter().find(|(name, _)| name.starts_with(n)).unwrap().1;
            serde_json::to_string(&s["intencao"]).unwrap()
        };
        let t = |i: Intent| intent_text(&i).unwrap();
        assert_eq!(t(door_intent(None, 2, Some(false), false)), fixture("01"));
        assert_eq!(
            t(initiative_intent(&[(3, 12, 5), (1, 12, 3), (2, 10, 0)]).unwrap()),
            fixture("14")
        );
        assert_eq!(t(close_tick_intent()), fixture("17"));
        assert_eq!(t(undo_intent(10)), fixture("18"));
        assert_eq!(t(hide_intent(3, true)), fixture("22"));
        assert_eq!(t(show_intent(3)), fixture("24"));
        assert_eq!(t(hide_intent(3, false)), fixture("25"));
        assert_eq!(t(show_intent(4)), fixture("31"));
        assert_eq!(t(undo_intent(62)), fixture("78"));
        assert_eq!(t(ally_intent(4, true)), fixture("32"));
        assert_eq!(t(ally_intent(4, false)), fixture("34"));
        assert_eq!(t(ally_intent(1, true)), fixture("36"));
        assert_eq!(t(unally_intent(4)), fixture("38"));
        let p4 = |side, owner, hidden| {
            t(place_intent(
                4,
                &NewPiece {
                    at: Point::new(300, 380).unwrap(),
                    side,
                    owner,
                    hidden,
                },
            )
            .unwrap())
        };
        assert_eq!(p4(1, Owner::Master, true), fixture("30"));
        assert_eq!(p4(0, Owner::Player(7), true), fixture("29"));
        let p3 = t(place_intent(
            3,
            &NewPiece {
                at: Point::new(700, 200).unwrap(),
                side: 1,
                owner: Owner::Master,
                hidden: false,
            },
        )
        .unwrap());
        assert_eq!(p3, fixture("04"));
        assert_eq!(
            t(door_intent(Some(1), 1, Some(false), false)),
            fixture("07")
        );
    }

    #[test]
    fn the_door_click_closes_the_open_reveals_without_piece_and_opens_the_rest() {
        let act = |i: Intent| match i {
            Intent::Door { piece, action, .. } => (piece, action),
            _ => panic!(),
        };
        assert_eq!(
            act(door_intent(Some(1), 1, Some(true), false)),
            (Some(1), DoorAction::Close)
        );
        assert_eq!(
            act(door_intent(Some(1), 1, None, false)),
            (Some(1), DoorAction::Open)
        );
        assert_eq!(
            act(door_intent(Some(1), 2, Some(false), true)),
            (None, DoorAction::Reveal)
        );
        assert_eq!(
            act(door_intent(Some(1), 2, Some(true), true)),
            (None, DoorAction::Reveal)
        );
    }

    #[test]
    fn the_floor_click_moves_out_of_the_clock_and_orders_in_it() {
        let a = Point::new(300, 200).unwrap();
        let b = Point::new(440, 450).unwrap();
        let out = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        assert_eq!(
            intent_text(&floor_intent(&out, 1, &[a, b], false).unwrap()).unwrap(),
            serde_json::to_string(&steps()[6].1["intencao"]).unwrap()
        );
        assert_eq!(floor_intent(&out, 1, &[a], false), None);
        assert_eq!(floor_intent(&out, 99, &[a, b], false), None);
        let fight = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let c = Point::new(440, 300).unwrap();
        let p = Point::new(450, 320).unwrap();
        assert_eq!(
            floor_intent(&fight, 1, &[b, c, p], true),
            Some(Intent::Order {
                piece: 1,
                order: Order::GoAlong {
                    path: vec![c, p],
                    speed: 250,
                    jump: true
                }
            })
        );
    }

    #[test]
    fn the_preview_is_the_engine_answer_and_the_undo_goes_by_the_history() {
        let t = Table::open(&map(), Mode::Pgr, &log_through(17)).unwrap();
        assert_eq!(t.last_valid(), Some(10));
        let undo = t.preview(&undo_intent(10)).unwrap();
        assert!(matches!(undo[0].kind, EventKind::Reverted { seq: 10 }));
        assert_eq!(t.preview(&undo_intent(9)), Err(Refusal::NotLast));
        assert_eq!(t.preview(&hide_intent(1, true)), Err(Refusal::PlayerPiece));
        let (text, ok) = preview_text(&t.preview(&hide_intent(1, true)));
        assert_eq!(
            (text.as_str(), ok),
            ("A peça de jogador não se esconde nem é aliada", false)
        );
        let after = Table::open(&map(), Mode::Pgr, &log_through(18)).unwrap();
        assert_eq!(after.last_valid(), Some(9));
        let out = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        let mv = floor_intent(
            &out,
            1,
            &[Point::new(300, 200).unwrap(), Point::new(440, 450).unwrap()],
            false,
        )
        .unwrap();
        assert_eq!(
            preview_text(&out.preview(&mv)),
            ("Anda 2,87 m de passo".to_owned(), true)
        );
    }

    #[test]
    fn the_door_and_the_stop_are_undone_together() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let ask = |t: &mut Table, i: &Intent| {
            let events = t.preview(i).unwrap();
            t.take(&events).unwrap();
            events.len()
        };
        let path = |path| Intent::Order {
            piece: 1,
            order: Order::GoAlong {
                path,
                speed: 100,
                jump: false,
            },
        };
        ask(&mut t, &path(vec![Point::new(300, 450).unwrap()]));
        let walking = t.hash_text();
        let one = t.last_valid().unwrap();
        assert_eq!(t.undo_ask(one), undo_intent(one));
        assert_eq!(ask(&mut t, &door_intent(Some(1), 1, Some(true), false)), 2);
        let last = t.last_valid().unwrap();
        let both = Intent::Undo {
            seq: last - 1,
            until: Some(last),
        };
        assert_eq!(t.undo_ask(last), both);
        assert_eq!(t.undo_next(), Some(both.clone()));
        assert!(t.undo_preview().1);
        assert_eq!(ask(&mut t, &both), 2);
        assert_eq!(t.board().orders().len(), 1);
        assert_eq!(t.board().clock().action(1), None);
        assert_ne!(t.hash_text(), walking, "os números dos eventos seguem");
        // sozinha, a ação se desfaz só
        ask(&mut t, &undo_intent(one));
        assert_eq!(ask(&mut t, &door_intent(Some(1), 1, Some(true), false)), 1);
        let last = t.last_valid().unwrap();
        assert_eq!(t.undo_ask(last), undo_intent(last));
    }

    /// A peça posta escondida é um gesto só: um pedido, uma prévia e uma linha. O Tick com esbarrão depois dela é outro.
    #[test]
    fn the_piece_put_hidden_leaves_in_one_gesture() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(76)).unwrap();
        let pieces = t.ids();
        let piece = NewPiece {
            at: Point::new(250, 200).unwrap(),
            side: 1,
            owner: Owner::Master,
            hidden: true,
        };
        let events = t.preview(&place_intent(9, &piece).unwrap()).unwrap();
        assert_eq!(events.len(), 2);
        t.take(&events).unwrap();
        let last = t.last_valid().unwrap();
        assert_eq!(t.undo_next(), Some(undo_intent(last)));
        let line = |did: &str| format!("{did} o evento {last} e o de antes: a peça 9 ");
        assert_eq!(t.undo_preview(), (line("Desfaz") + "sai do mapa.", true));
        let undone = t.preview(&undo_intent(last)).unwrap();
        t.take(&undone).unwrap();
        assert_eq!(t.ids(), pieces);
        let rows = t.rows(&undone);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].text, line("Desfeito") + "saiu do mapa.");
        assert_eq!(rows[0].seqs.len(), 2);
        let mut again = t.clone();
        assert_eq!(
            again.redo_preview(),
            (line("Refaz") + "volta ao mapa.", true)
        );
        let back = again.preview(&again.redo_next().unwrap()).unwrap();
        again.take(&back).unwrap();
        let rows = again.rows(&back);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].text, line("Refeito") + "voltou ao mapa.");
        assert!(again.hidden(9));
        // só o esconder desfeito, num histórico de antes desta regra, é a linha de sempre
        assert_eq!(
            t.rows(&undone[..1])[0].text,
            format!("Desfeito o evento {last}.")
        );
    }

    #[test]
    fn take_applies_and_undo_replays_and_a_bad_event_changes_nothing() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(16)).unwrap();
        let tick = t.preview(&close_tick_intent()).unwrap();
        t.take(&tick).unwrap();
        assert_eq!(
            t.hash_text(),
            steps()[17].1["resposta"]["hash"].as_str().unwrap()
        );
        let back = t.preview(&undo_intent(10)).unwrap();
        t.take(&back).unwrap();
        assert_eq!(
            t.hash_text(),
            steps()[18].1["resposta"]["hash"].as_str().unwrap()
        );
        let before = t.hash_text();
        assert!(t.take(&tick).is_err());
        assert_eq!(t.hash_text(), before);
        assert_eq!(t.log().len(), 11);
        assert_eq!(t.next_number(), 4);
        assert!(t.in_clock(1) && !t.in_clock(99));
    }

    #[test]
    fn the_preview_of_the_block_undoes_the_tick_and_its_bumps() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(16)).unwrap();
        let tick = t.preview(&close_tick_intent()).unwrap();
        t.take(&tick).unwrap();
        let pos = t.board().pieces().get(1).unwrap().pos;
        let other = *t
            .board()
            .pieces()
            .iter()
            .find(|(id, _)| **id != 1)
            .unwrap()
            .0;
        let bump = |seq| {
            let kind = EventKind::Bumped {
                piece: 1,
                into: Bump::Piece(other),
                pos,
            };
            let v = kind.version();
            Event { v, seq, kind }
        };
        t.take(&[bump(11), bump(12)]).unwrap();
        let undo = |until| t.preview(&Intent::Undo { seq: 10, until });
        assert_eq!(undo(None), Err(Refusal::NotLast));
        let back = undo(Some(12)).unwrap();
        let of = |e: &Event| match e.kind {
            EventKind::Reverted { seq } => (e.seq, seq),
            _ => (e.seq, 0),
        };
        let all: Vec<(u64, u64)> = back.iter().map(of).collect();
        assert_eq!(all, [(13, 12), (14, 11), (15, 10)]);
        t.take(&back).unwrap();
        assert_eq!(t.last_valid(), Some(9));
    }

    #[test]
    fn the_events_that_arrive_twice_or_out_of_order_do_not_enter_twice() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(16)).unwrap();
        assert_eq!(t.seq(), 9);
        let tick = t.preview(&close_tick_intent()).unwrap();
        assert_eq!(tick[0].seq, 10);
        // o evento novo entra uma vez; o mesmo de novo (o canal e a resposta trouxeram os dois) não entra
        let fresh = t.take_fresh(tick.clone()).unwrap();
        assert_eq!((fresh.len(), t.seq()), (1, 10));
        let hash = t.hash_text();
        assert!(t.take_fresh(tick.clone()).unwrap().is_empty());
        assert_eq!((t.seq(), t.hash_text()), (10, hash.clone()));
        assert_eq!(t.log().len(), 10);
        // os velhos e o novo juntos: só o novo entra
        let back = t.preview(&undo_intent(10)).unwrap();
        let mixed = vec![tick[0].clone(), back[0].clone()];
        assert_eq!(t.take_fresh(mixed).unwrap().len(), 1);
        assert_eq!(t.seq(), 11);
        // faltando um no meio: nada muda
        let mut t2 = Table::open(&map(), Mode::Pgr, &log_through(16)).unwrap();
        let mut skipped = tick[0].clone();
        skipped.seq = 12;
        let before = t2.hash_text();
        let why = t2.take_fresh(vec![skipped]).unwrap_err();
        assert_eq!(why, "faltam eventos: a tela está no 9 e chegou o 12");
        assert_eq!((t2.seq(), t2.hash_text()), (9, before));
        assert!(t2.take_fresh(Vec::new()).unwrap().is_empty());
    }

    #[test]
    fn the_events_come_from_their_texts_by_the_strict_reader() {
        let texts = vec![
            r#"{"v":1,"seq":1,"tipo":"porta","muro":2,"estado":"aberta","revelou":false}"#
                .to_owned(),
        ];
        let events = read_events(&texts).unwrap();
        assert_eq!((events.len(), events[0].seq), (1, 1));
        // o espaçamento que o Postgres devolve também abre
        let spaced = vec![
            r#"{"v": 1, "seq": 1, "tipo": "porta", "muro": 2, "estado": "aberta", "revelou": false}"#
                .to_owned(),
        ];
        assert_eq!(read_events(&spaced).unwrap(), events);
        assert!(read_events(&["{}".to_owned()]).is_err());
        // a lista inteira, em ordem
        let two = vec![
            texts[0].clone(),
            spaced[0].replace("\"seq\": 1", "\"seq\": 2"),
        ];
        let events = read_events(&two).unwrap();
        assert_eq!(events.iter().map(|e| e.seq).collect::<Vec<_>>(), vec![1, 2]);
    }

    #[test]
    fn the_scene_has_the_pieces_and_doors_of_the_board() {
        let t = Table::open(&map(), Mode::Pgr, &log_through(30)).unwrap();
        let (s, ids) = scene_of(&t, &[]);
        assert_eq!(ids, vec![1, 2, 3, 4]);
        assert_eq!(s.pieces.len(), 4);
        assert_eq!(s.pieces[0].cm, (440, 300));
        assert_eq!(s.pieces[3].name, "Peça 4 · escondida");
        assert_eq!(s.pieces[3].side, 1);
        let d = s.doors.as_ref().unwrap();
        assert!(d.at(1).unwrap().is_open());
        assert!(d.at(2).unwrap().is_open());
        assert!(!d.at(4).unwrap().is_open());
    }

    #[test]
    fn the_id_is_a_uuid_and_the_fixture_a_step() {
        assert!(is_uuid("00000000-0000-4000-8000-000000000135"));
        assert!(!is_uuid("00000000-0000-4000-8000-00000000013"));
        assert!(!is_uuid("00000000x0000-4000-8000-000000000135"));
        assert!(!is_uuid("0000000g-0000-4000-8000-000000000135"));
        // a função aceita só minúsculas
        assert!(is_uuid("abcdef01-0000-4000-8000-00000000013f"));
        assert!(!is_uuid("ABCDEF01-0000-4000-8000-000000000135"));
        assert!(!is_uuid("00000000-0000-4000-8000-00000000013F"));
        assert!(fixture_name("passo-07"));
        assert!(!fixture_name("passo-7"));
        assert!(!fixture_name("passo-007"));
        assert!(!fixture_name("passo-0a"));
        assert!(!fixture_name("../mapa"));
    }

    #[test]
    fn the_step_log_takes_only_the_events_of_intents_and_undos() {
        let steps = [
            r#"{"chamada":"novo_combate","resposta":{"hash":"a"}}"#,
            r#"{"chamada":"intencao","resposta":{"eventos":[{"a":1},{"b":[2,"]"]}],"hash":"b"}}"#,
            r#"{"chamada":"intencao","resposta":{"recusa":"x","frase":"y"}}"#,
            r#"{"chamada":"aplicar","evento":{},"resposta":{"eventos":[{"c":3}]}}"#,
            r#"{"chamada":"desfazer","resposta":{"eventos":[ {"d":4} ]}}"#,
        ];
        assert_eq!(step_log(&steps, 0).unwrap(), "[]");
        assert_eq!(step_log(&steps, 1).unwrap(), r#"[{"a":1},{"b":[2,"]"]}]"#);
        assert_eq!(
            step_log(&steps, 4).unwrap(),
            r#"[{"a":1},{"b":[2,"]"]},{"d":4}]"#
        );
        assert_eq!(step_log(&steps, 99).unwrap(), step_log(&steps, 4).unwrap());
        assert!(step_log(&["[]"], 0).is_err());
        assert!(step_log(&[r#"{"chamada":"intencao"}"#], 0).is_err());
    }

    #[test]
    fn the_new_piece_falls_on_the_grid() {
        let p = |x, y| Point::new(x, y).unwrap();
        assert_eq!(snap(p(304, 196)), Some(p(300, 200)));
        assert_eq!(snap(p(305, 195)), Some(p(310, 200)));
        assert_eq!(snap(p(0, 4)), Some(p(0, 0)));
    }

    #[test]
    fn the_log_lines_and_the_fita_come_from_the_board() {
        let t = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let cols = fita_columns(t.board().clock(), &t.ids(), 4);
        assert_eq!(cols.len(), 4);
        assert_eq!(cols[0].tick, t.board().clock().tick());
        assert_eq!(cols[0].cells.len(), 3);
        assert!(cols[0].cells.iter().all(Option::is_some));
        let all: Vec<String> = t.log().iter().map(|e| event_line(&e.kind)).collect();
        assert_eq!(all[0], "Porta do muro 2 aberta.");
        assert_eq!(all[1], "Peça 1 posta.");
        assert_eq!(all[4], "Peça 1 andou (2,87 m de passo).");
        assert_eq!(
            all[6],
            "Na luta: peça 1 no Tick 1, peça 2 no Tick 2, peça 3 no Tick 1."
        );
        let ordered = |path: Vec<Point>| {
            event_line(&EventKind::Ordered {
                piece: 3,
                order: Order::GoAlong {
                    path,
                    speed: 100,
                    jump: false,
                },
            })
        };
        assert_eq!(ordered(vec![]), "Peça 3 parada: não tem mais ordem.");
        assert_eq!(
            ordered(vec![Point::new(300, 200).unwrap()]),
            "Peça 3 com ordem."
        );
        assert_eq!(
            refusal_line("a peça já está escondida"),
            "Recusado: a peça já está escondida."
        );
        assert_eq!(label(3, "", true, None), "Peça 3 · escondida");
        assert_eq!(label(3, "", false, Some(false)), "Peça 3 · aliada");
        assert_eq!(
            label(4, "", true, Some(true)),
            "Peça 4 · escondida · aliada, com as intenções"
        );
        let allied = Table::open(&map(), Mode::Pgr, &log_through(32)).unwrap();
        assert_eq!(allied.label(4), "Peça 4 · aliada, com as intenções");
        assert_eq!(allied.label(1), "Peça 1");
        let lines: Vec<String> = (32..=38)
            .filter_map(|n| Table::open(&map(), Mode::Pgr, &log_through(n)).ok())
            .filter_map(|t| t.log().last().map(|e| event_line(&e.kind)))
            .collect();
        assert!(lines.contains(&"Peça 4 aliada, com as intenções à vista do grupo.".to_owned()));
        assert!(lines.contains(&"Peça 4 aliada, sem as intenções.".to_owned()));
        assert!(lines.contains(&"Peça 4 deixou de ser aliada.".to_owned()));
    }

    /// O id do pedido que não é UUID volta como a função o devolve (`pedido_invalido`), sem rodar a intenção.
    #[test]
    fn the_fake_server_refuses_an_id_that_is_not_a_uuid() {
        let fake = FakeServer::new(&map(), Mode::Pgr, &log_through(4)).unwrap();
        let hide = intent_text(&hide_intent(3, true)).unwrap();
        let h = fake.hash_text();
        let r = fake.answer(&hide, "1734700000000-1");
        assert!(r.contains("\"erro\":\"pedido_invalido\""), "{r}");
        assert_eq!(fake.hash_text(), h);
        assert!(fake.answer(&hide, &uid(7)).contains("\"escondida\""));
    }

    /// O modo livre na luta: uma mudança atrás da outra, com o relógio e as outras peças como estavam. O lugar ocupado
    /// segue recusado, e pôr a peça onde ela já está não manda nada.
    #[test]
    fn the_free_mode_moves_pieces_and_doors_without_the_clock() {
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let f = FakeServer::new(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let p = |x, y| Point::new(x, y).unwrap();
        let clock = format!("{:?}", t.board().clock());
        let others = |t: &Table| (t.piece(1).unwrap().pos, t.piece(2).unwrap().pos);
        let still = others(&t);
        let moves = [
            free_move(&t, 3, p(702, 297)).unwrap(),
            door_intent(None, 4, Some(false), false),
            free_move(&t, 3, p(850, 420)).unwrap(),
        ];
        for (n, i) in moves.iter().enumerate() {
            let raw = f.answer(&intent_text(i).unwrap(), &uid(n + 1));
            let Ok(Reply::Events { events, hash, .. }) = read_reply(&raw) else {
                panic!("{raw}");
            };
            t.take(&events).unwrap();
            assert_eq!(t.hash_text(), hash);
            assert_eq!(format!("{:?}", t.board().clock()), clock);
            if n == 0 {
                // na grade
                assert_eq!(t.piece(3).unwrap().pos, p(700, 300));
                assert_eq!(free_move(&t, 3, p(698, 304)), None);
            }
        }
        assert_eq!(t.piece(3).unwrap().pos, p(850, 420));
        assert_eq!(others(&t), still);
        let onto = free_move(&t, 3, still.0).unwrap();
        assert!(t.preview(&onto).is_err());
        assert_eq!(free_move(&t, 99, p(100, 100)), None);
    }

    /// Tirar e Reposicionar: o texto do wire (os das fixtures de intenção), e o servidor de mentira responde com o
    /// `wire::intent` do motor: o evento, o hash igual ao do `replay` e a recusa do lugar ocupado.
    #[test]
    fn remove_and_reposition_write_the_wire_text_and_get_the_engine_answer() {
        assert_eq!(
            intent_text(&remove_intent(3)).unwrap(),
            read("intencoes/tirar.json").trim()
        );
        assert_eq!(
            intent_text(&reposition_intent(3, Point::new(700, 300).unwrap())).unwrap(),
            read("intencoes/reposicionar.json").trim()
        );
        let fake = FakeServer::new(&map(), Mode::Pgr, &log_through(4)).unwrap();
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        let to = intent_text(&reposition_intent(3, Point::new(700, 300).unwrap())).unwrap();
        let Ok(Reply::Events { events, hash, .. }) = read_reply(&fake.answer(&to, &uid(1))) else {
            panic!("o reposicionar foi recusado");
        };
        assert!(
            matches!(events[0].kind, EventKind::Repositioned { piece: 3, to } if to == Point::new(700, 300).unwrap())
        );
        t.take(&events).unwrap();
        assert_eq!(t.hash_text(), hash);
        assert_eq!(t.replayed_hash(), Some(hash));
        assert_eq!(t.piece(3).unwrap().pos, Point::new(700, 300).unwrap());
        // em cima da peça 1
        let on = intent_text(&reposition_intent(3, t.piece(1).unwrap().pos)).unwrap();
        assert_eq!(
            read_reply(&fake.answer(&on, &uid(2))),
            Ok(Reply::Refused {
                code: "lugar_ocupado".to_owned(),
                phrase: Refusal::Occupied.to_string()
            })
        );
        let off = intent_text(&remove_intent(3)).unwrap();
        let Ok(Reply::Events { events, hash, .. }) = read_reply(&fake.answer(&off, &uid(3))) else {
            panic!("o tirar foi recusado");
        };
        assert!(matches!(
            events[..],
            [Event {
                kind: EventKind::Removed { piece: 3 },
                ..
            }]
        ));
        t.take(&events).unwrap();
        assert_eq!(t.replayed_hash(), Some(hash));
        assert!(t.piece(3).is_none());
        // o número da peça tirada não se repete
        assert_eq!(t.next_number(), 4);
    }

    /// Pôr a 4 e tirar: a próxima é a 5. Desfeitos os gestos, a 4 volta, e a próxima continua sem repetir.
    #[test]
    fn the_number_of_a_removed_piece_is_not_given_again() {
        let log = log_through(4);
        let mut t = Table::open(&map(), Mode::Pgr, &log).unwrap();
        let go = |t: &mut Table, i: &Intent| {
            let events = t.preview(i).unwrap();
            t.take(&events).unwrap();
        };
        let piece = |x| NewPiece {
            at: Point::new(x, 650).unwrap(),
            side: 1,
            owner: Owner::Master,
            hidden: false,
        };
        assert_eq!(t.next_number(), 4);
        go(&mut t, &place_intent(4, &piece(700)).unwrap());
        let put = t.last_valid().unwrap();
        go(&mut t, &remove_intent(4));
        let off = t.last_valid().unwrap();
        assert!(t.piece(4).is_none());
        assert_eq!(t.next_number(), 5);
        go(&mut t, &place_intent(5, &piece(900)).unwrap());
        let five = t.last_valid().unwrap();
        go(&mut t, &undo_intent(five));
        assert_eq!(t.next_number(), 6);
        go(&mut t, &undo_intent(off));
        assert!(t.piece(4).is_some() && t.piece(5).is_none());
        assert_eq!(t.next_number(), 6);
        go(&mut t, &undo_intent(put));
        assert!(t.piece(4).is_none());
        assert_eq!(t.next_number(), 6);
    }

    /// A peça nova do combate vazio é a 1, e a do combate com peças, a seguinte à maior.
    #[test]
    fn the_new_number_is_one_in_the_empty_combat() {
        let empty = Table::open(&map(), Mode::Pgr, "[]").unwrap();
        assert!(empty.ids().is_empty());
        assert_eq!(empty.next_number(), 1);
        let three = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        assert_eq!(three.next_number(), 4);
    }

    /// A régua da ordem na luta e a prévia do Desfazer (o evento que ele desfaz, ou a recusa).
    #[test]
    fn the_order_preview_and_the_undo_preview_say_what_happens() {
        let t = Table::open(&map(), Mode::Pgr, &log_through(15)).unwrap();
        let p = t.piece(3).unwrap().pos;
        let order =
            floor_intent(&t, 3, &[p, Point::new(p.x() - 100, p.y()).unwrap()], false).unwrap();
        assert!(matches!(order, Intent::Order { .. }));
        assert_eq!(
            preview_text(&t.preview(&order)),
            ("Clique para dar a ordem".to_owned(), true)
        );
        let seq = t.last_valid().unwrap();
        let what = event_line(&t.log().iter().find(|e| e.seq == seq).unwrap().kind);
        assert_eq!(
            t.undo_preview(),
            (format!("Desfaz o evento {seq}: {what}"), true)
        );
        // o que foi refeito por fora volta a ser o último que vale, e a tela lê os eventos
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(77)).unwrap();
        let (seq, hash) = (t.last_valid().unwrap(), t.board().pieces().clone());
        t.take(&t.preview(&undo_intent(seq)).unwrap()).unwrap();
        let back = t.preview(&Intent::Restore { seq: seq - 1 }).unwrap();
        assert_eq!(
            event_line(&back[0].kind),
            format!("Refeito o evento {}.", seq - 1)
        );
        t.take(&back).unwrap();
        assert_eq!((t.last_valid(), t.board().pieces()), (Some(seq), &hash));
        assert!(t.hidden(9));
        assert_eq!(t.replayed_hash(), Some(t.hash_text()));
        // a peça posta escondida: a tela pede o esconder, e o pôr sai junto
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(77)).unwrap();
        let seq = t.last_valid().unwrap();
        assert_eq!(
            t.undo_preview(),
            (
                format!("Desfaz o evento {seq} e o de antes: a peça 9 sai do mapa."),
                true
            )
        );
        let ask = t.undo_ask(seq);
        assert_eq!(ask, undo_intent(seq));
        t.take(&t.preview(&ask).unwrap()).unwrap();
        assert!(t.piece(9).is_none());
        assert_eq!(t.last_valid(), Some(seq - 2));
        assert_eq!(
            Table::open(&map(), Mode::Pgr, "[]").unwrap().undo_preview(),
            ("Nada a desfazer.".to_owned(), false)
        );
    }

    /// O clique no chão manda a rota a partir de onde o motor tem a peça, mesmo que a tela a desenhe em outro lugar.
    #[test]
    fn the_move_expects_the_board_position() {
        let t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        let at = t.piece(1).unwrap().pos;
        let drawn = Point::new(at.x() + 30, at.y()).unwrap();
        let goal = Point::new(440, 450).unwrap();
        let Some(Intent::Move { route, expect, .. }) = floor_intent(&t, 1, &[drawn, goal], false)
        else {
            panic!("não é mover");
        };
        assert_eq!(expect, at);
        assert_eq!(route, vec![at, goal]);
    }

    /// O esbarrou (só o Mestre o vê): a linha diz quem esbarrou em quem e onde parou. Sem curinga no `event_line`,
    /// um tipo novo do motor quebra a compilação.
    #[test]
    fn the_bump_has_its_own_line() {
        let k = EventKind::Bumped {
            piece: 2,
            into: Bump::Piece(5),
            pos: Point::new(310, 450).unwrap(),
        };
        assert_eq!(
            event_line(&k),
            "A peça 2 esbarrou na peça 5 e parou em (310, 450)."
        );
        let w = EventKind::Bumped {
            piece: 2,
            into: Bump::Wall(6),
            pos: Point::new(230, 55).unwrap(),
        };
        assert_eq!(
            event_line(&w),
            "A peça 2 esbarrou na porta do muro 6 e parou em (230, 55)."
        );
        assert_eq!(
            event_line(&EventKind::BumpsOmitted { count: 237 }),
            "Esbarrões deste Tick fora da lista: 237."
        );
    }
}
