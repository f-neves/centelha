//! O Escudo do mestre contra o site atual (`tests/parity/shield-page.json`, de `tools/parity/shield-page.mjs`): o
//! `<script>` do `mesa.astro` e o painel do `mesa-revelacao.ts` rodando de verdade, com o motor. Para cada cenário
//! o Rust recebe as mesmas respostas, lê pelo cliente do `centelha-supabase`, resume as fichas com o pacote da ficha
//! resumida e escreve o HTML; cada caixa tem de sair igual à do site, com o espaço em branco entre as tags
//! normalizado. Os passos no painel (abrir, escolher, marcar, salvar, cancelar) passam pelo [`Panel`] e pelo fluxo
//! da tela: as caixas, o placar, o resumo, os avisos e o corpo do `update` têm de ser os do site. Sem rede.
//!
//! O "Em cena" fica fora (diferença de propósito): os pedidos de `encontros` e `combatentes` do site não têm par.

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
    Client, Config, Error, GM_COMPENDIUM_TABLE, HooksRead, ImageCache, NameCache, QuickNotesRead,
    ReleasedRead, Remote, Request, Response, Session, ShieldApi, ShieldContext, ShieldGroupRead,
    Transport, set_reveal_error_text,
};
use centelha_telas::escudo::{self, Page, Panel, WOUNDS, ids};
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

fn tables() -> &'static SheetTables {
    static T: std::sync::OnceLock<SheetTables> = std::sync::OnceLock::new();
    T.get_or_init(|| {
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
    })
}

/// A rota de um pedido, como o gerador a separa.
fn route(method: &str, url: &str) -> Option<&'static str> {
    let compendium = format!("/rest/v1/{GM_COMPENDIUM_TABLE}?");
    let has = |s: &str| url.contains(s);
    Some(match method {
        "GET" if has("/rest/v1/personagens?") => "chars",
        "GET" if has("/rest/v1/profiles?") => "names",
        "POST" if has("/storage/v1/object/sign/personagens") => "sign",
        "GET" if has(&format!("{compendium}select=visivel_jogadores")) => "conta-compendio",
        "GET" if has(&compendium) => "ganchos",
        "GET" if has("/rest/v1/mesa_sessoes?select=visivel_jogadores") => "conta-sessoes",
        "GET" if has("/rest/v1/mesa_sessoes?") => "ultima",
        "GET" if has("/rest/v1/mesa_notas?select=visivel_jogadores") => "conta-notas",
        "GET" if has("/rest/v1/mesa_notas?") => "notas",
        "GET" if has("/rest/v1/mesa_criaturas?select=visivel_jogadores") => "conta-criaturas",
        "GET" if has("/rest/v1/arquivos?") && has("categoria=eq.mapa") => "conta-mapas",
        "GET" if has("/rest/v1/arquivos?") && has("categoria=neq.mapa") => "conta-arquivos",
        "PATCH" if has("/rest/v1/mesas?") => "revelar",
        _ => return None,
    })
}

struct Routed {
    queues: RefCell<HashMap<String, VecDeque<Value>>>,
    requests: RefCell<HashMap<&'static str, Vec<Value>>>,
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
            .push(request_json(&request));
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

/// O [`ShieldApi`] com o cliente de verdade e a sessão pronta.
struct Api {
    client: Client<Routed>,
    session: Session,
}

impl ShieldApi for Api {
    async fn group(&self, ctx: &ShieldContext) -> Remote<ShieldGroupRead> {
        let (mut names, mut images) = (NameCache::new(), ImageCache::new());
        Remote::Ready(
            self.client
                .read_shield_group(&self.session, ctx, &mut names, &mut images)
                .await,
        )
    }

    async fn hooks(&self, ctx: &ShieldContext) -> Remote<HooksRead> {
        Remote::Ready(self.client.read_shield_hooks(&self.session, ctx).await)
    }

    async fn quick_notes(&self, ctx: &ShieldContext) -> Remote<QuickNotesRead> {
        Remote::Ready(self.client.read_quick_notes(&self.session, ctx).await)
    }

    async fn released(&self, ctx: &ShieldContext) -> Remote<ReleasedRead> {
        Remote::Ready(self.client.read_released(&self.session, ctx).await)
    }

    async fn save_reveal(&self, ctx: &ShieldContext, reveal: &Value) -> Remote<Result<(), String>> {
        Remote::Ready(
            self.client
                .set_reveal(&self.session, &ctx.table_id, reveal)
                .await
                .map_err(|e| set_reveal_error_text(&e)),
        )
    }
}

/// A página de mentira: o HTML de cada caixa, os `href`, o painel e os avisos.
#[derive(Default)]
struct FakePage {
    html: RefCell<HashMap<String, String>>,
    href: RefCell<HashMap<String, String>>,
    boxes: RefCell<Value>,
    notice_hidden: RefCell<bool>,
    open: RefCell<bool>,
    errors: RefCell<Vec<String>>,
}

impl Page for FakePage {
    fn html(&self, id: &str, html: &str) {
        self.html
            .borrow_mut()
            .insert(id.to_owned(), html.to_owned());
    }

    fn href(&self, id: &str, url: &str) {
        self.href.borrow_mut().insert(id.to_owned(), url.to_owned());
    }

    async fn sheet_summaries(&self, sheets: &str) -> Option<String> {
        let sheets: Value = serde_json::from_str(sheets).unwrap();
        Some(centelha_ficha_card::group_summaries(tables(), &sheets).to_string())
    }

    fn panel(&self, panel: &Panel) {
        let boxes: serde_json::Map<String, Value> = panel
            .boxes()
            .iter()
            .map(|(id, checked, locked)| {
                (
                    (*id).to_owned(),
                    json!({"marcada": checked, "travada": locked, "classe": locked}),
                )
            })
            .collect();
        *self.boxes.borrow_mut() = Value::Object(boxes);
        *self.notice_hidden.borrow_mut() = !panel.locked();
    }

    fn panel_open(&self, open: bool) {
        *self.open.borrow_mut() = open;
    }

    fn error(&self, text: &str) {
        self.errors.borrow_mut().push(text.to_owned());
    }

    fn replace(&self, url: &str) {
        panic!("a página saiu para {url}");
    }

    fn here(&self) -> String {
        "/centelha/mesa?id=x".to_owned()
    }
}

impl FakePage {
    fn get(&self, id: &str) -> String {
        self.html.borrow().get(id).cloned().unwrap_or_default()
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
    let path = repo().join("tests/parity/shield-page.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn check(diffs: &mut Vec<String>, name: &str, what: &str, got: &str, want: &str) {
    let (g, w) = (normalize(got), normalize(want));
    if g != w {
        let at = g.chars().zip(w.chars()).take_while(|(a, b)| a == b).count();
        let from = at.saturating_sub(60);
        diffs.push(format!(
            "{name} {what}: a partir de {at}\n  rust: {}\n  site: {}",
            g.chars().skip(from).take(240).collect::<String>(),
            w.chars().skip(from).take(240).collect::<String>()
        ));
    }
}

fn checked(html: &str, name: &str) -> Value {
    // os valores marcados de um grupo de opções no HTML que a tela escreveu
    let mut out = Vec::new();
    for part in html.split("<input type=\"radio\"").skip(1) {
        let tag = &part[..part.find("/>").unwrap()];
        if tag.contains(&format!("name=\"{name}\"")) && tag.contains(" checked") {
            let v = tag.split("value=\"").nth(1).unwrap();
            out.push(json!(&v[..v.find('"').unwrap()]));
        }
    }
    Value::Array(out)
}

#[test]
fn the_wounds_are_the_ones_of_the_rules() {
    let rules: Value = serde_json::from_str(
        &std::fs::read_to_string(repo().join("content/data/regras.json")).unwrap(),
    )
    .unwrap();
    let list = rules["ferimentos"].as_array().unwrap();
    assert_eq!(list.len(), WOUNDS.len());
    let fallen = &rules["morte"];
    for (w, r) in WOUNDS.iter().zip(list) {
        // a última faixa junta os dois nomes da queda
        let state = if r["estado"] == fallen["estadoQueda"] {
            let nonlethal = fallen["estadoQuedaNaoLetal"].as_str().unwrap();
            json!(format!("{nonlethal} ou {}", r["estado"].as_str().unwrap()))
        } else {
            r["estado"].clone()
        };
        assert_eq!(json!(w.min_pct), r["minPct"]);
        assert_eq!(json!(w.max_pct), r["maxPct"]);
        assert_eq!(json!(w.state), state);
        assert_eq!(json!(w.action), r["penAcao"]);
        assert_eq!(json!(w.action_dice), r["penAcaoDados"]);
        assert_eq!(json!(w.defense), r["penDefesa"]);
    }
}

#[test]
fn the_shield_does_what_the_site_does() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert!(cases.len() >= 40, "só {} cenários", cases.len());
    let session = Session::new(r["token"].as_str().unwrap());
    let base = "/centelha/";
    let mut diffs: Vec<String> = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let scenario = &c["scenario"];
        let out = &c["out"];
        assert_eq!(
            out["threw"],
            Value::Null,
            "{name}: o script do site quebrou"
        );
        let mut queues: HashMap<String, VecDeque<Value>> = HashMap::new();
        for (k, v) in scenario["responses"].as_object().into_iter().flatten() {
            let list: VecDeque<Value> = match v {
                Value::Array(a) => a.iter().cloned().collect(),
                other => VecDeque::from([other.clone()]),
            };
            queues.insert(k.clone(), list);
        }
        let api = Api {
            client: Client::new(
                Config::new(r["url"].as_str().unwrap(), r["anon"].as_str().unwrap()),
                Routed {
                    queues: RefCell::new(queues),
                    requests: RefCell::default(),
                },
            ),
            session: session.clone(),
        };
        let mesa = &scenario["mesa"];
        let ctx = ShieldContext {
            table_id: mesa["id"].as_str().unwrap().to_owned(),
            base: base.to_owned(),
        };
        let mut reveal = mesa.get("revelar").cloned().unwrap_or(Value::Null);
        let page = FakePage::default();
        block_on(escudo::open(&page, &api, base, &ctx, &reveal));

        // os passos no painel
        let mut panel: Option<Panel> = None;
        let steps = scenario["steps"].as_array().cloned().unwrap_or_default();
        for (i, step) in steps.iter().enumerate() {
            let errors_before = page.errors.borrow().len();
            match step["do"].as_str().unwrap() {
                "abrir" => {
                    let mut opened = None;
                    block_on(escudo::open_panel(&page, &api, base, &ctx, &reveal, |p| {
                        opened = Some(p);
                    }));
                    panel = opened;
                }
                "escolher" => {
                    let p = panel.as_mut().unwrap();
                    p.choose(
                        step["name"].as_str().unwrap(),
                        step["value"].as_str().unwrap(),
                    );
                    page.panel(p);
                    // a opção escolhida fica marcada no HTML, como o clique deixa no navegador
                    let (enemies, sheets) = (p.enemies_html(), p.sheets_html());
                    page.html(ids::ENEMIES, &enemies);
                    page.html(ids::SHEETS, &sheets);
                }
                "marcar" => {
                    let p = panel.as_mut().unwrap();
                    p.mark(step["id"].as_str().unwrap(), step["on"].as_bool().unwrap());
                    page.panel(p);
                }
                "salvar" => {
                    let p = panel.clone().unwrap();
                    if let Some(new) = block_on(escudo::save(&page, &api, base, &ctx, &p)) {
                        reveal = new;
                    }
                }
                "cancelar" => page.panel_open(false),
                other => panic!("{name}: passo {other}"),
            }
            let want = &out["steps"][i];
            let wp = &want["panel"];
            let what = format!("passo {i} ({})", step["do"].as_str().unwrap());
            if *page.open.borrow() != wp["aberto"].as_bool().unwrap() {
                diffs.push(format!("{name} {what}: aberto"));
            }
            let (enemies, sheets) = (page.get(ids::ENEMIES), page.get(ids::SHEETS));
            if i == 0 {
                check(
                    &mut diffs,
                    name,
                    &format!("{what} inimigos"),
                    &enemies,
                    wp["inimigos"].as_str().unwrap(),
                );
                check(
                    &mut diffs,
                    name,
                    &format!("{what} fichas"),
                    &sheets,
                    wp["fichas"].as_str().unwrap(),
                );
            }
            if checked(&enemies, ids::ENEMY_RADIO) != wp["vida"] {
                diffs.push(format!(
                    "{name} {what}: vida {} / {}",
                    checked(&enemies, ids::ENEMY_RADIO),
                    wp["vida"]
                ));
            }
            if checked(&sheets, ids::SHEET_RADIO) != wp["ficha"] {
                diffs.push(format!(
                    "{name} {what}: ficha {} / {}",
                    checked(&sheets, ids::SHEET_RADIO),
                    wp["ficha"]
                ));
            }
            if *page.boxes.borrow() != wp["caixas"] {
                diffs.push(format!(
                    "{name} {what}: caixas {} / {}",
                    page.boxes.borrow(),
                    wp["caixas"]
                ));
            }
            if *page.notice_hidden.borrow() != wp["aviso"].as_bool().unwrap() {
                diffs.push(format!("{name} {what}: aviso"));
            }
            check(
                &mut diffs,
                name,
                &format!("{what} placar"),
                &page.get(ids::RELEASED),
                wp["liberado"].as_str().unwrap(),
            );
            check(
                &mut diffs,
                name,
                &format!("{what} resumo"),
                &page.get(ids::SUMMARY),
                want["resumo"].as_str().unwrap(),
            );
            let errors: Vec<Value> = page.errors.borrow()[errors_before..]
                .iter()
                .map(|t| json!({"kind": "erro", "args": [t]}))
                .collect();
            if Value::Array(errors.clone()) != want["dialogs"] {
                diffs.push(format!(
                    "{name} {what}: avisos {errors:?} / {}",
                    want["dialogs"]
                ));
            }
        }

        // as caixas no fim
        let dom = &out["dom"];
        check(
            &mut diffs,
            name,
            "grupo",
            &page.get(ids::GROUP),
            dom["grupo"].as_str().unwrap(),
        );
        check(
            &mut diffs,
            name,
            "resumo",
            &page.get(ids::SUMMARY),
            dom["resumo"].as_str().unwrap(),
        );
        check(
            &mut diffs,
            name,
            "ganchos",
            &page.get(ids::HOOKS),
            dom["ganchos"].as_str().unwrap(),
        );
        check(
            &mut diffs,
            name,
            "notas",
            &page.get(ids::NOTES),
            dom["notas"].as_str().unwrap(),
        );
        for (id, url) in dom["links"].as_object().unwrap() {
            if page.href.borrow().get(id).map(String::as_str) != url.as_str() {
                diffs.push(format!("{name}: atalho {id}"));
            }
        }
        // o revelar da mesa no fim
        if reveal != out["mesa"].get("revelar").cloned().unwrap_or(Value::Null) {
            diffs.push(format!(
                "{name}: revelar {reveal} / {}",
                out["mesa"]["revelar"]
            ));
        }

        // os pedidos, rota a rota (o "Em cena" não tem par)
        let got = api.client.transport().requests.borrow().clone();
        for (route, want) in out["requests"].as_object().unwrap() {
            if route == "encontros" || route == "combatentes" {
                continue;
            }
            let g = Value::Array(got.get(route.as_str()).cloned().unwrap_or_default());
            if &g != want {
                diffs.push(format!(
                    "{name} pedidos {route}:\n  rust: {g}\n  site: {want}"
                ));
            }
        }
    }
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}
