//! O corpo da aba Grupo contra o site atual (`tests/parity/group-page.json`, de `tools/parity/group-page.mjs`): o
//! `grupo.astro` rodando de verdade, com o motor. Para cada cenário o Rust recebe as mesmas respostas, lê pelo
//! cliente do `centelha-supabase` (`read_group`, `read_members`), calcula o resumo de cada ficha com o motor e
//! escreve o HTML; cada caixa tem de sair igual à do site, com o espaço em branco entre as tags normalizado (o
//! modelo do site deixa quebras de linha e recuo que o navegador não desenha). Sem rede.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_engine::sheet::{Catalog, SheetTables};
use centelha_supabase::{
    Client, Config, Error, GroupContext, ImageCache, NameCache, Request, Response, Session,
    Transport,
};
use centelha_telas::mesa::group::{group_view, members_html, summaries};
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

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tables() -> SheetTables {
    let content = repo().join("content");
    let read = |name: &str| std::fs::read_to_string(content.join("data").join(name)).unwrap();
    SheetTables::new(
        centelha_data::load_rules(&content).unwrap(),
        centelha_data::load_ancestries(&content).unwrap(),
        Catalog::from_json(
            &read("armas.json"),
            &read("armaduras.json"),
            &read("escudos.json"),
        )
        .unwrap(),
    )
}

/// A rota de um pedido, como o gerador a separa.
fn route(method: &str, url: &str) -> Option<&'static str> {
    Some(match method {
        "GET" if url.contains("/rest/v1/personagens?select=dono_id") => "counts",
        "GET" if url.contains("/rest/v1/personagens?") => "chars",
        "PATCH" if url.contains("/rest/v1/personagens?") => "cache",
        "POST" if url.contains("/rest/v1/rpc/grupo_visivel") => "group",
        "GET" if url.contains("/rest/v1/mesa_membros?") => "members",
        "GET" if url.contains("/rest/v1/profiles?") => "names",
        "POST" if url.contains("/storage/v1/object/sign/personagens") => "sign",
        _ => return None,
    })
}

struct Routed {
    queues: RefCell<HashMap<String, VecDeque<Value>>>,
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
        let status = u16::try_from(r["status"].as_u64().unwrap()).unwrap();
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

/// O HTML sem o espaço em branco que o modelo do site deixa entre as tags e dentro delas.
fn normalize(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut space = false;
    for c in html.chars() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space {
            let last = out.chars().last();
            if !(c == '<' && last == Some('>')) && c != '>' && last != Some('>') && !out.is_empty()
            {
                out.push(' ');
            }
            space = false;
        }
        out.push(c);
    }
    out
}

fn reference() -> Value {
    let path = repo().join("tests/parity/group-page.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_normalization_keeps_the_text() {
    assert_eq!(
        normalize("<p>\n  <b>a  b</b> <i>c</i>\n</p><span class=\"x\" >d</span>"),
        "<p><b>a b</b><i>c</i></p><span class=\"x\">d</span>"
    );
}

#[test]
fn the_group_writes_what_the_site_does() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert!(cases.len() >= 13, "só {} cenários", cases.len());
    let t = tables();
    let session = Session::new(r["token"].as_str().unwrap());
    let user = r["uid"].as_str().unwrap();
    let mut diffs: Vec<String> = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let scenario = &c["scenario"];
        let mut queues: HashMap<String, VecDeque<Value>> = HashMap::new();
        for (k, v) in scenario["responses"].as_object().into_iter().flatten() {
            let list: VecDeque<Value> = match v {
                Value::Array(a) => a.iter().cloned().collect(),
                other => VecDeque::from([other.clone()]),
            };
            queues.insert(k.clone(), list);
        }
        let client = Client::new(
            Config::new(r["url"].as_str().unwrap(), r["anon"].as_str().unwrap()),
            Routed {
                queues: RefCell::new(queues),
            },
        );
        let mesa = &scenario["ctx"]["mesa"];
        let ctx = GroupContext {
            table_id: mesa["id"].as_str().unwrap().to_owned(),
            is_master: scenario["ctx"]["mestre"] == json!(true),
            user_id: user.to_owned(),
            owner_id: mesa.get("mestre_id").cloned().unwrap_or(Value::Null),
            record_strikes: mesa.get("gravar_lances") == Some(&json!(true)),
            starting_xp: mesa.get("xp_inicial").cloned().unwrap_or(Value::Null),
            base: "/centelha/".to_owned(),
        };
        let mut names = NameCache::default();
        let mut images = ImageCache::new();
        let read = block_on(client.read_group(
            &session,
            &ctx,
            &mut names,
            &mut images,
            centelha_engine::collate::compare,
        ));
        let members = block_on(client.read_members(&session, &ctx, &mut names));
        let view = group_view(&read, &summaries(&t, &read), &ctx);
        let dom = &c["out"]["dom"];
        let check = |diffs: &mut Vec<String>, what: &str, got: &str, want: &Value| {
            let (g, w) = (normalize(got), normalize(want.as_str().unwrap_or("")));
            if g != w {
                let at = g.chars().zip(w.chars()).take_while(|(a, b)| a == b).count();
                let from = at.saturating_sub(60);
                diffs.push(format!(
                    "{name} {what}: a partir de {at}\n  rust: {}\n  site: {}",
                    g.chars().skip(from).take(220).collect::<String>(),
                    w.chars().skip(from).take(220).collect::<String>()
                ));
            }
        };
        check(&mut diffs, "grade", &view.grid, &dom["grade"]);
        check(&mut diffs, "aviso", &view.notice, &dom["aviso"]);
        // as tabelas do mestre: a caixa só é escrita quando a seção aparece
        if dom["hidden"]["sec-passivos"] == json!(false) {
            check(
                &mut diffs,
                "passivos",
                view.passives.as_deref().unwrap_or(""),
                &dom["passivos"],
            );
        } else if view.passives.is_some() {
            diffs.push(format!("{name}: a seção de passivos devia ficar escondida"));
        }
        if dom["hidden"]["sec-visao"] == json!(false) {
            check(
                &mut diffs,
                "visao",
                view.overview.as_deref().unwrap_or(""),
                &dom["visao"],
            );
        } else if view.overview.is_some() {
            diffs.push(format!("{name}: a visão geral devia ficar escondida"));
        }
        check(
            &mut diffs,
            "membros",
            &members_html(&members),
            &dom["membros"],
        );
        let hidden_slots = dom["hidden"]["assumir-cod"] == json!(true);
        if read.hide_slot_buttons != hidden_slots {
            diffs.push(format!("{name}: os botões de vaga escondidos"));
        }
    }
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
}
