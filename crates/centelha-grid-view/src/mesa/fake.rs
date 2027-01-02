//! O servidor de mentira dos combates de teste. Só os testes e o pacote de prova o compilam: o pacote publicado não o
//! leva (`tools/ci/canario-publicado.mjs` confere).

use std::cell::RefCell;

use centelha_grid::Point;
use centelha_grid::board::{Bump, Climbing, EventKind, Intent, Owner, wire};
use centelha_grid::clock::{Mode, Pace};
use serde_json::{Value, json};

use super::place::read_climb;
use super::{
    Aside, NewPiece, Pending, ROLE, Reply, Table, Transport, array_items, count_text, intent_text,
    is_uuid, json_quoted, place_intent, read_reply,
};

/// O servidor de mentira: as chamadas do servidor do motor (`wire::intent` e `wire::undo_by_intent`, as da função
/// `mesa-intencao`) sobre o estado dele, com o papel do Mestre. Responde como a função: `{"eventos","hash","seq"}`
/// ou `{"recusa","frase"}`; o mesmo identificador devolve a mesma resposta.
#[derive(Debug)]
pub struct FakeServer {
    map_json: String,
    /// Os pedidos de pôr uma peça gravados com o servidor de verdade, e as fichas deles.
    placings: Value,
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
    /// As linhas das peças postas pelo painel, cada uma com o evento que a pôs.
    own: Vec<(u64, Value)>,
    /// As linhas que o desfazer do pôr tirou, até o próximo evento comum: o refazer as devolve.
    kept: Vec<(u64, Value)>,
    /// O dano que passou para cada ficha, em ordem.
    harms: Vec<(String, [i32; 3])>,
}

impl FakeServer {
    /// O servidor com o combate do mapa e da lista de eventos (o mesmo `replay` da tela).
    pub fn new(map_json: &str, mode: Mode, log_json: &str) -> Result<Self, String> {
        let table = Table::open(map_json, mode, log_json)?;
        let log = array_items(log_json).ok_or("os eventos não são uma lista")?;
        Ok(Self {
            map_json: map_json.to_owned(),
            placings: Value::Null,
            state: RefCell::new(FakeState {
                table,
                log,
                answered: Vec::new(),
                received: Vec::new(),
                notes: Vec::new(),
                names: Vec::new(),
                own: Vec::new(),
                kept: Vec::new(),
                harms: Vec::new(),
            }),
        })
    }

    /// Com os pedidos de pôr uma peça gravados (`por-peca.json`): os números de cada ficha e de cada criatura saem dele.
    pub fn with_placings(mut self, text: &str) -> Result<Self, String> {
        self.placings = serde_json::from_str(text).map_err(|e| e.to_string())?;
        Ok(self)
    }

    /// A resposta ao pedido de pôr uma peça, como a função a daria. A origem tem de estar no arquivo gravado: dele saem os
    /// números, e do motor, se a peça entra ali. A improvisada de números não gravados é recusada: aqui não se inventa um corpo.
    pub fn answer_placing(&self, request: &str, id: &str) -> String {
        if let Some((_, r)) = self.state.borrow().answered.iter().find(|(k, _)| k == id) {
            return r.clone();
        }
        let ask: Value = serde_json::from_str(request).unwrap_or_default();
        let same = |r: &&Value| {
            let old = &r["pedido"];
            old["origem"] == ask["origem"] && old.get("alcance") == ask.get("alcance")
        };
        let known: Vec<&Value> = self.placings["respostas"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(same)
            .map(|r| &r["resposta"])
            .collect();
        let refused = |code: &str, phrase: &str| json!({ "recusa": code, "frase": phrase });
        let vacant = self.placings["fichas"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|f| f["id"] == ask["origem"]["id"] && f["vaga"].is_string());
        let done = known.iter().find(|r| r["eventos"].is_array());
        let denied = known.iter().find(|r| r["recusa"].is_string());
        let out = match (done, denied) {
            (_, Some(no)) if vacant && ask["dono"].is_number() => (*no).clone(),
            (Some(yes), _) => self.put(&ask, yes, id),
            (None, Some(no)) => (*no).clone(),
            (None, None) => match ask["origem"]["tipo"].as_str() {
                Some("improvisada") => refused(
                    "improvisada_sem_gravacao",
                    "o servidor de teste não tem o corpo destes números: grave-os em por-peca.json",
                ),
                Some("ficha") => refused("ficha_desconhecida", "a mesa não tem esta ficha"),
                _ => refused("criatura_desconhecida", "o bestiário não tem esta criatura"),
            },
        }
        .to_string();
        let mut s = self.state.borrow_mut();
        s.answered.retain(|(k, _)| k != id);
        s.answered.push((id.to_owned(), out.clone()));
        out
    }

    /// Põe a peça pedida em `ask` pelo motor, com os números da resposta gravada `like`.
    fn put(&self, ask: &Value, like: &Value, id: &str) -> Value {
        let int = |v: &Value| v.as_i64().and_then(|n| i32::try_from(n).ok());
        let count = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
        // a escalada do pedido, ou a da criatura
        let own = &like["peca"]["numeros"]["escalada"];
        let climb = ask.get("escalada").unwrap_or(own);
        let intent = || {
            let at = Point::new(int(&ask["pos"][0])?, int(&ask["pos"][1])?).ok()?;
            let new = NewPiece {
                at,
                side: count(&ask["lado"])?,
                owner: count(&ask["dono"]).map_or(Owner::Master, Owner::Player),
                hidden: ask["escondida"] == true,
            };
            let mut intent = place_intent(count(&ask["peca"])?, &new)?;
            if let Intent::Place { body, .. } | Intent::PlaceHidden { body, .. } = &mut intent {
                let old = wire::event_from_json(&like["eventos"][0].to_string()).ok()?;
                let EventKind::Placed { body: numbers, .. } = old.kind else {
                    return None;
                };
                *body = numbers;
                (body.pos, body.side, body.owner) = (at, new.side, new.owner);
                if let Some(c) = read_climb(&climb.to_string()) {
                    let step = |cm| i32::try_from(cm).ok();
                    intent = Intent::PlaceClimber {
                        piece: count(&ask["peca"])?,
                        body: *body,
                        climbing: Climbing {
                            pace: Pace {
                                movement_cm: step(c.battle)?,
                                dash_cm: step(c.dash)?,
                                run_cm: step(c.run)?,
                            },
                            ceiling: c.ceiling,
                        },
                        hp: None,
                        hidden: new.hidden,
                    };
                }
            }
            intent_text(&intent)
        };
        let Some(text) = intent() else {
            return json!({ "recusa": "por_peca_invalida", "frase": "o pedido não se lê" });
        };
        let mut out: Value = serde_json::from_str(&self.run(&text, id)).unwrap_or_default();
        if out["eventos"].is_array() {
            let mut piece = like["peca"].clone();
            piece["peca"] = ask["peca"].clone();
            piece["nome"] = ask["nome"].clone();
            if let Some(n) = piece["numeros"].as_object_mut() {
                n.shift_remove("escalada");
                if climb.is_object() {
                    n.insert("escalada".to_owned(), climb.clone());
                }
            }
            let seq = out["eventos"][0]["seq"].as_u64().unwrap_or_default();
            self.state.borrow_mut().own.push((seq, piece.clone()));
            out["peca"] = piece;
        }
        out
    }

    /// As fichas da mesa, como a página as lê: o dono pelo número. Nas gravadas, o fim do id da conta é o número do jogador.
    fn sheets(&self) -> String {
        let list: Vec<Value> = self.placings["fichas"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| {
                let owner = f["dono_id"]
                    .as_str()
                    .and_then(|d| d.rsplit('-').next()?.parse::<u32>().ok())
                    .filter(|n| matches!(n, 7 | 8) && !f["vaga"].is_string());
                json!({ "id": f["id"], "nome": f["nome"], "dono": owner, "status": f["status"], "vaga": f["vaga"], "raca": f["raca"] })
            })
            .collect();
        Value::Array(list).to_string()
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
            Ok(_)
                if matches!(
                    wire::intent_from_json(intent),
                    Ok(Intent::Undo { .. }
                        | Intent::Restore { .. }
                        | Intent::UndoPiece { .. }
                        | Intent::RedoPiece { .. })
                ) =>
            {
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
                            s.own.retain(|(_, row)| row["peca"] != piece);
                        }
                        // desfazer o pôr guarda a linha, e refazer a devolve; tirar a peça não mexe nela
                        match e.kind {
                            EventKind::Reverted { seq }
                            | EventKind::PieceBack {
                                seq, redo: false, ..
                            } => {
                                let out = s.own.extract_if(.., |(placed, _)| *placed == seq);
                                let out: Vec<_> = out.collect();
                                s.kept.extend(out);
                            }
                            EventKind::Restored { seq }
                            | EventKind::PieceBack {
                                seq, redo: true, ..
                            } => {
                                let back = s.kept.extract_if(.., |(placed, _)| *placed == seq);
                                let back: Vec<_> = back.collect();
                                for (_, row) in &back {
                                    s.own.retain(|(_, r)| r["peca"] != row["peca"]);
                                }
                                s.own.extend(back);
                            }
                            _ => s.kept.clear(),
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
    fn send(&self, intent: String, id: String, _: Option<u32>) -> Pending {
        let reply = self.answer(&intent, &id);
        Box::pin(std::future::ready(Ok(reply)))
    }

    fn place(&self, request: String, id: String) -> Pending {
        let reply = self.answer_placing(&request, &id);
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
            Aside::Sheets => Ok(self.sheets()),
            Aside::Sheet(id) => {
                let sheets = self.placings["fichas"].as_array();
                let row = sheets.into_iter().flatten().find(|f| f["id"] == id);
                let row = row.map(|f| json!({ "nome": f["nome"], "ficha": {} }));
                Ok(Value::Array(row.into_iter().collect()).to_string())
            }
            Aside::Own => {
                let own = &self.state.borrow().own;
                Ok(Value::Array(own.iter().map(|(_, row)| row.clone()).collect()).to_string())
            }
            Aside::Harms => {
                let s = self.state.borrow();
                let row = |(_, r): &(u64, Value)| {
                    let sheet = r["ficha"].as_str()?;
                    let kept = s.harms.iter().rev().find(|h| h.0 == sheet);
                    let marks = kept.map_or([0; 3], |h| h.1);
                    Some(json!({ "peca": r["peca"], "ficha": sheet, "marcas": marks }))
                };
                Ok(Value::Array(s.own.iter().filter_map(row).collect()).to_string())
            }
            Aside::PassHarm(row) => {
                self.state.borrow_mut().harms.push((row.sheet, row.now));
                Ok(String::new())
            }
            Aside::End(_) => Ok(String::new()),
            // os combates de teste não têm quem peça
            Aside::Petitions => Ok("[]".to_owned()),
            Aside::Verdict { .. } => Err("o servidor de teste não tem pedidos".to_owned()),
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
