//! As mudanças do Grupo (corte (b)) contra o site atual (tests/parity/group-page.json, de tools/parity/group-page.mjs): o
//! `<script>` do `grupo.astro` rodando de verdade contra o `postgrest-js` e o `storage-js` reais. Para cada
//! cenário o Rust recebe as mesmas respostas, tem de pedir o mesmo (método, endereço, cabeçalhos e corpo de cada
//! rota) e dizer o mesmo do que a página escreveu: os cartões (nome, selo, quem, ações, código, recado, retrato,
//! os de fora), o aviso de fichas esperando, o vazio, o erro, as seções escondidas e os membros. O resumo da
//! ficha vem do engine e é conferido na cadeia inteira da tela; aqui ele fica de fora (sem resumo, o cartão é
//! o de "Ficha ainda em branco."). Sem rede.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    ChangeError, Client, Config, Error, GroupChange, GroupContext, Request, Response, Session,
    Transport,
};
use serde_json::{Value, json};

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

/// A rota de um pedido de mudança, como o gerador a separa.
fn route(method: &str, url: &str) -> Option<&'static str> {
    Some(if method == "POST" && url.contains("/rpc/aprovar_ficha") {
        "approve"
    } else if method == "POST" && url.contains("/rpc/devolver_ficha") {
        "return"
    } else if method == "POST" && url.contains("/rpc/reabrir_ficha") {
        "reopen"
    } else if method == "POST" && url.contains("/rpc/regerar_codigo_vaga") {
        "newcode"
    } else if method == "POST" && url.contains("/rpc/liberar_ficha") {
        "release"
    } else if method == "POST" && url.contains("/rpc/atribuir_ficha") {
        "assign"
    } else if method == "POST" && url.contains("/rpc/criar_vaga") {
        "createslot"
    } else if method == "POST" && url.contains("/rpc/reivindicar_ficha") {
        "claim"
    } else if method == "DELETE" && url.contains("/rest/v1/personagens?") {
        "delete"
    } else if method == "PATCH" && url.contains("/rest/v1/mesa_membros?") {
        "role"
    } else if method == "DELETE" && url.contains("/rest/v1/mesa_membros?") {
        "remove"
    } else {
        return None;
    })
}

struct Routed {
    queues: RefCell<HashMap<String, VecDeque<Value>>>,
    requests: RefCell<HashMap<&'static str, Vec<Request>>>,
}

impl Transport for Routed {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        let key = route(request.method.as_str(), &request.url).unwrap_or_else(|| {
            panic!(
                "pedido desconhecido: {} {}",
                request.method.as_str(),
                request.url
            )
        });
        self.requests
            .borrow_mut()
            .entry(key)
            .or_default()
            .push(request);
        let r = {
            let mut queues = self.queues.borrow_mut();
            match queues.get_mut(key) {
                Some(q) if q.len() > 1 => q.pop_front().unwrap(),
                Some(q) if q.len() == 1 => q[0].clone(),
                _ => json!({"status": 599, "json": {"message": "resposta que o cenário não deu"}}),
            }
        };
        if r["network"] == json!(true) {
            return Err(Error::Transport {
                name: "TypeError".into(),
                message: "Failed to fetch".into(),
            });
        }
        let status = r["status"].as_u64().unwrap() as u16;
        let body = match r.get("text") {
            Some(t) => t.as_str().unwrap().to_owned(),
            None if status == 204 => String::new(),
            None => r["json"].to_string(),
        };
        Ok(Response {
            status,
            headers: Vec::new(),
            body,
        })
    }
}

fn reference() -> Value {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/parity/group-page.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn request_json(req: &Request) -> Value {
    let mut headers: Vec<(String, String)> = req
        .headers
        .iter()
        .map(|(k, v)| (k.to_lowercase(), v.clone()))
        .filter(|(k, _)| k != "x-client-info")
        .collect();
    headers.sort();
    json!({
        "method": req.method.as_str(),
        "url": req.url,
        "headers": headers.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        "body": req.body,
    })
}

/// O valor da chave de um filtro do endereço (`coluna=eq.valor`).
fn filter(url: &str, column: &str) -> String {
    let query = url.split_once('?').unwrap().1;
    let part = query
        .split('&')
        .find_map(|p| p.strip_prefix(&format!("{column}=eq.")))
        .unwrap();
    // o endereço guarda o valor codificado como o `postgrest-js` o escreve
    part.replace("%20", " ")
}

fn body_of(req: &Value) -> Value {
    serde_json::from_str(req["body"].as_str().unwrap_or("null")).unwrap_or(Value::Null)
}

#[test]
fn the_changes_ask_what_the_site_does_for_every_click() {
    let r = reference();
    let session = Session::new(r["token"].as_str().unwrap());
    let user = r["uid"].as_str().unwrap();
    let mut diffs: Vec<String> = Vec::new();
    let mut checked = 0;
    for c in r["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        if !name.starts_with("acao/") {
            continue;
        }
        let scenario = &c["scenario"];
        let mesa = &scenario["ctx"]["mesa"];
        let ctx = GroupContext {
            table_id: mesa["id"].as_str().unwrap().to_owned(),
            is_master: scenario["ctx"]["mestre"].as_bool().unwrap(),
            user_id: user.to_owned(),
            owner_id: mesa["mestre_id"].clone(),
            record_strikes: mesa["gravar_lances"] == json!(true),
            starting_xp: mesa["xp_inicial"].clone(),
            creation_limits: None,
            base: "/centelha/".to_owned(),
        };
        for (route_name, recorded) in c["out"]["requests"].as_object().unwrap() {
            let Some(first) = recorded.as_array().and_then(|a| a.first()) else {
                continue;
            };
            if !matches!(
                route_name.as_str(),
                "approve"
                    | "return"
                    | "reopen"
                    | "newcode"
                    | "release"
                    | "assign"
                    | "createslot"
                    | "claim"
                    | "delete"
                    | "role"
                    | "remove"
            ) {
                continue;
            }
            let mut queues: HashMap<String, VecDeque<Value>> = HashMap::new();
            if let Some(v) = scenario["responses"].get(route_name) {
                let list: VecDeque<Value> = match v {
                    Value::Array(a) => a.iter().cloned().collect(),
                    other => VecDeque::from([other.clone()]),
                };
                queues.insert(route_name.clone(), list);
            }
            let client = Client::new(
                Config::new(r["url"].as_str().unwrap(), r["anon"].as_str().unwrap()),
                Routed {
                    queues: RefCell::new(queues),
                    requests: RefCell::new(HashMap::new()),
                },
            );
            let b = body_of(first);
            let url = first["url"].as_str().unwrap();
            let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
            let change = match route_name.as_str() {
                "approve" => Some(GroupChange::Approve {
                    id: text(&b["p_id"]),
                }),
                "return" => Some(GroupChange::Return {
                    id: text(&b["p_id"]),
                    note: text(&b["p_nota"]),
                }),
                "reopen" => Some(GroupChange::Reopen {
                    id: text(&b["p_id"]),
                }),
                "newcode" => Some(GroupChange::NewCode {
                    id: text(&b["p_id"]),
                }),
                "release" => Some(GroupChange::Release {
                    id: text(&b["p_id"]),
                }),
                "assign" => Some(GroupChange::Assign {
                    id: text(&b["p_id"]),
                    user: text(&b["p_user"]),
                }),
                "delete" => Some(GroupChange::Delete {
                    id: filter(url, "id"),
                }),
                "role" => Some(GroupChange::SetRole {
                    user: filter(url, "user_id"),
                    role: text(&b["papel"]),
                }),
                "remove" => Some(GroupChange::RemoveMember {
                    user: filter(url, "user_id"),
                }),
                _ => None,
            };
            let mut created: Option<Option<String>> = None;
            let mut claimed: Option<String> = None;
            let outcome: Result<(), ChangeError> = if let Some(change) = &change {
                block_on(client.change_group(&session, &ctx, change))
            } else if route_name == "createslot" {
                let r = block_on(client.create_group_slot(
                    &session,
                    &ctx,
                    &text(&b["p_nome"]),
                    &text(&b["p_conceito"]),
                    &text(&b["p_vaga"]),
                ));
                if let Ok(code) = &r {
                    created = Some(code.clone());
                }
                r.map(|_| ()).map_err(ChangeError::Db)
            } else {
                let r = block_on(client.claim_group_slot(&session, &text(&b["p_codigo"])));
                if let Ok(id) = &r {
                    claimed = Some(id.clone());
                }
                r.map(|_| ()).map_err(ChangeError::Db)
            };
            // o que a mudança devolve além do ok: o código da vaga criada e o id assumido
            let body_ok = match &scenario["responses"][route_name.as_str()] {
                Value::Array(a) => a.first().cloned().unwrap_or(Value::Null),
                other => other.clone(),
            };
            if let Some(got) = created {
                let want = body_ok["json"]["codigo_vaga"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                if got != want {
                    diffs.push(format!(
                        "{name}: o código da vaga criada: Rust {got:?}, site {want:?}"
                    ));
                }
            }
            if let Some(got) = claimed {
                let want = match &body_ok["json"] {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                if got != want {
                    diffs.push(format!(
                        "{name}: o id assumido: Rust {got:?}, site {want:?}"
                    ));
                }
            }
            checked += 1;
            let sent = client.transport().requests.borrow();
            let seen: Vec<Value> = sent
                .get(route_name.as_str())
                .map(|v| v.iter().map(request_json).collect())
                .unwrap_or_default();
            if seen != vec![first.clone()] {
                diffs.push(format!(
                    "{name}: pedido de {route_name}\n  Rust {seen:?}\n  site {first}"
                ));
            }
            // o resultado concorda com a resposta do cenário: 2xx vale, o resto é erro do banco
            let first_response = match &scenario["responses"][route_name.as_str()] {
                Value::Array(a) => a.first().cloned().unwrap_or(Value::Null),
                other => other.clone(),
            };
            let status = first_response["status"].as_u64().unwrap_or(200);
            let ok_status = (200..300).contains(&status);
            let empty_delete = route_name == "delete" && first_response["json"] == json!([]);
            if empty_delete && outcome != Err(ChangeError::DeleteRefused) {
                diffs.push(format!(
                    "{name}: o delete sem linhas devia ser recusado, deu {outcome:?}"
                ));
            }
            let refused = empty_delete;
            if !refused && outcome.is_ok() != ok_status {
                diffs.push(format!(
                    "{name}: {route_name} respondeu {status} e o resultado foi {outcome:?}"
                ));
            }
        }
    }
    assert!(checked >= 20, "só {checked} mudanças conferidas");
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}
