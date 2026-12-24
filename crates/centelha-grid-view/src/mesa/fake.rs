//! O servidor de mentira dos combates de teste. Só os testes e o pacote de prova o compilam: o pacote publicado não o
//! leva (`tools/ci/canario-publicado.mjs` confere).

use std::cell::RefCell;

use centelha_grid::board::{Bump, EventKind, Intent, wire};
use centelha_grid::clock::Mode;

use super::{
    Aside, Pending, ROLE, Reply, Table, Transport, array_items, count_text, is_uuid, json_quoted,
    read_reply,
};

/// O servidor de mentira: as chamadas do servidor do motor (`wire::intent` e `wire::undo_by_intent`, as da função
/// `mesa-intencao`) sobre o estado dele, com o papel do Mestre. Responde como a função: `{"eventos","hash","seq"}`
/// ou `{"recusa","frase"}`; o mesmo identificador devolve a mesma resposta.
#[derive(Debug)]
pub struct FakeServer {
    map_json: String,
    pub(super) state: RefCell<FakeState>,
}

#[derive(Debug)]
pub(super) struct FakeState {
    pub(super) table: Table,
    /// Os textos dos eventos, na ordem do histórico (o `eventos_desde` do desfazer).
    pub(super) log: Vec<String>,
    /// As respostas já dadas, pelo identificador.
    answered: Vec<(String, String)>,
    /// As intenções recebidas, em ordem (para a P2).
    pub(super) received: Vec<String>,
    /// As anotações: a peça, o texto e o último evento quando ela nasceu.
    notes: Vec<(u32, String, u64)>,
    /// Os nomes que os jogadores veem.
    names: Vec<(u32, String)>,
}

impl FakeServer {
    /// O servidor com o combate do mapa e da lista de eventos (o mesmo `replay` da tela).
    pub fn new(map_json: &str, mode: Mode, log_json: &str) -> Result<Self, String> {
        let table = Table::open(map_json, mode, log_json)?;
        let log = array_items(log_json).ok_or("os eventos não são uma lista")?;
        Ok(Self {
            map_json: map_json.to_owned(),
            state: RefCell::new(FakeState {
                table,
                log,
                answered: Vec::new(),
                received: Vec::new(),
                notes: Vec::new(),
                names: Vec::new(),
            }),
        })
    }

    /// A resposta à intenção, como a função a daria: com os avisos dos esbarrões em peça anotada, se houver.
    pub fn answer(&self, intent: &str, id: &str) -> String {
        let reply = self.run(intent, id);
        let Ok(Reply::Events { events, .. }) = read_reply(&reply) else {
            return reply;
        };
        let s = self.state.borrow();
        let mut notices = Vec::new();
        for e in &events {
            let EventKind::Bumped {
                into: Bump::Piece(p),
                ..
            } = e.kind
            else {
                continue;
            };
            for (q, text, since) in &s.notes {
                if *q == p && *since < e.seq {
                    notices.push(format!(
                        "{{\"seq\":{},\"peca\":{p},\"texto\":{}}}",
                        e.seq,
                        json_quoted(text)
                    ));
                }
            }
        }
        match reply.strip_suffix('}') {
            Some(open) if !notices.is_empty() => {
                format!("{open},\"avisos\":[{}]}}", notices.join(","))
            }
            _ => reply,
        }
    }

    /// Grava a anotação da peça, com as recusas da função.
    pub fn note(&self, piece: u32, text: &str) -> Result<(), String> {
        let mut s = self.state.borrow_mut();
        if text.trim().is_empty() {
            s.notes.retain(|(p, _, _)| *p != piece);
            return Ok(());
        }
        if !count_text(text).1 {
            return Err("a anotação tem de ter até 2.000 letras".to_owned());
        }
        if text
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            return Err("a anotação não leva caractere de controle".to_owned());
        }
        let now = s.table.seq();
        if let Some(n) = s.notes.iter_mut().find(|(p, _, _)| *p == piece) {
            text.clone_into(&mut n.1);
        } else {
            s.notes.push((piece, text.to_owned(), now));
        }
        Ok(())
    }

    /// Grava o nome da peça, com a recusa da função.
    fn name(&self, piece: u32, text: String) -> Result<(), String> {
        if text.chars().any(char::is_control) {
            return Err("o nome não leva caractere de controle".to_owned());
        }
        let mut s = self.state.borrow_mut();
        s.names.retain(|(p, _)| *p != piece);
        if !text.is_empty() {
            s.names.push((piece, text));
        }
        Ok(())
    }

    fn run(&self, intent: &str, id: &str) -> String {
        let mut s = self.state.borrow_mut();
        s.received.push(intent.to_owned());
        if !is_uuid(id) {
            // a função responde 400 a um id que não é UUID, sem rodar nada
            return error_json("pedido_invalido", "o id do pedido não é um UUID");
        }
        if let Some((_, r)) = s.answered.iter().find(|(k, _)| k == id) {
            return r.clone();
        }
        let raw = match s.table.board().encode() {
            Err(e) => error_json("estado_grande", &e.to_string()),
            Ok(_) if matches!(wire::intent_from_json(intent), Ok(Intent::Undo { .. })) => {
                let base = s.table.base.encode().unwrap_or_default();
                let log = format!("[{}]", s.log.join(","));
                wire::undo_by_intent(&base, &self.map_json, ROLE, &log, intent)
            }
            Ok(snapshot) => wire::intent(&snapshot, &self.map_json, ROLE, intent),
        };
        let reply = match read_reply(&raw) {
            Ok(Reply::Events {
                events,
                texts,
                hash,
                ..
            }) => match s.table.take(&events) {
                Ok(()) => {
                    for e in &events {
                        if let EventKind::Placed { piece, .. } = e.kind {
                            s.notes.retain(|(p, _, _)| *p != piece);
                            s.names.retain(|(p, _)| *p != piece);
                        }
                    }
                    s.log.extend(texts.iter().cloned());
                    format!(
                        "{{\"eventos\":[{}],\"hash\":\"{hash}\",\"seq\":{}}}",
                        texts.join(","),
                        s.table.board().seq()
                    )
                }
                Err(e) => error_json("erro_interno", &e),
            },
            Ok(Reply::Refused { .. }) => raw,
            Err(e) => error_json("erro_interno", &e.to_string()),
        };
        s.answered.push((id.to_owned(), reply.clone()));
        reply
    }

    /// As intenções recebidas até agora, em ordem.
    pub fn received(&self) -> Vec<String> {
        self.state.borrow().received.clone()
    }

    /// O hash do estado do servidor.
    pub fn hash_text(&self) -> String {
        self.state.borrow().table.hash_text()
    }
}

impl Transport for FakeServer {
    fn send(&self, intent: String, id: String) -> Pending {
        let reply = self.answer(&intent, &id);
        Box::pin(std::future::ready(Ok(reply)))
    }

    fn aside(&self, what: Aside) -> Pending {
        let list = |items: Vec<(u32, String, u64)>| {
            let items: Vec<String> = items
                .iter()
                .map(|(p, t, seq)| {
                    format!(
                        "{{\"seq\":{seq},\"peca\":{p},\"texto\":{}}}",
                        json_quoted(t)
                    )
                })
                .collect();
            Ok(format!("[{}]", items.join(",")))
        };
        let done = match what {
            Aside::Notes => {
                let notes = &self.state.borrow().notes;
                list(notes.iter().map(|(p, t, _)| (*p, t.clone(), 0)).collect())
            }
            Aside::Names => {
                let names = &self.state.borrow().names;
                list(names.iter().map(|(p, t)| (*p, t.clone(), 0)).collect())
            }
            // os donos das peças das fixtures, e um que saiu da mesa
            Aside::Players => list(vec![
                (7, "Ana".to_owned(), 1),
                (8, "Beto".to_owned(), 1),
                (9, "Caio".to_owned(), 0),
            ]),
            Aside::End(_) => Ok(String::new()),
            Aside::Note(piece, text) => self.note(piece, &text).map(|()| String::new()),
            Aside::Name(piece, text) => self.name(piece, text).map(|()| String::new()),
        };
        Box::pin(std::future::ready(done))
    }
}

fn error_json(code: &str, phrase: &str) -> String {
    let mut o = String::from("{\"erro\":\"");
    o.push_str(code);
    o.push_str("\",\"frase\":\"");
    o.push_str(&phrase.replace('\\', "\\\\").replace('"', "\\\""));
    o.push_str("\"}");
    o
}

/// O combate de teste (`?fixture=`): `passo-` e dois algarismos, o estado depois daquele passo do cenário das
/// fixtures da mesa.
pub fn fixture_name(t: &str) -> bool {
    t.strip_prefix("passo-")
        .is_some_and(|n| n.len() == 2 && n.bytes().all(|b| b.is_ascii_digit()))
}
