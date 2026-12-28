//! A tela das criaturas da mesa (F7) contra o site atual (`tests/parity/creatures-page.json`, de
//! `tools/parity/creatures-page.mjs`): o `<script>` do `criaturas.astro` rodando de verdade, com a busca, as
//! anotações, o liberar, o remover e a variante de cada cenário, contra o `postgrest-js` real. Para cada cenário, as
//! respostas passam pelo cliente do `centelha-supabase` e por esta tela, e tem de ser o que o site atual faz: os
//! pedidos de cada rota, as linhas guardadas, o texto de erro ou de vazio da grade, os diálogos, o que a janela da
//! variante tinha ao abrir e ao salvar, os achados da busca e as esperas.
//!
//! A rota do encontro ativo (`enc`) fica de fora: ela só serve ao "⚔ pro combate", que é da fase 5. Os modelos
//! das criaturas de cada cenário entram como o bestiário magro (têm os campos do `monsters-mesa.json`).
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
    Client, Config, Error, Remote, Request, Response, RosterApi, RosterContext, RosterEdit,
    RosterRead, RosterRow, RosterWrite, Session, Transport, VariantFields,
};
use centelha_telas::criaturas::{
    Creatures, Event, FORM_KEY, IMAGE_KEY, Page, VariantChoice, VariantOpen, WORN_KEY, ids, norm,
    open,
};
use serde_json::{Map, Value, json};

const BASE: &str = "/centelha/";

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

fn route(method: &str, url: &str) -> Option<&'static str> {
    Some(match method {
        "GET" if url.contains("/rest/v1/mesa_criaturas?") => "lista",
        "GET" if url.contains("/rest/v1/criatura_visao?") => "visao",
        "POST" if url.contains("/rest/v1/mesa_criaturas") => "insere",
        "PATCH" if url.contains("/rest/v1/mesa_criaturas?") => "atualiza",
        "DELETE" if url.contains("/rest/v1/mesa_criaturas?") => "apaga",
        _ => return None,
    })
}

fn request_json(req: &Request) -> Value {
    let mut headers: Vec<(String, String)> = req
        .headers
        .iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.clone()))
        .filter(|(k, _)| k != "x-client-info")
        .collect();
    headers.sort();
    json!({"method": req.method.as_str(), "url": req.url, "headers": headers.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(), "body": req.body})
}

struct Routed {
    queues: RefCell<HashMap<String, VecDeque<Value>>>,
    requests: RefCell<HashMap<&'static str, Vec<Value>>>,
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
                Some(q) if !q.is_empty() => q[0].clone(),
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

/// O `RosterApi` da página de verdade, sobre o cliente com as respostas do cenário (a sessão sempre válida).
struct Api<'a> {
    client: Client<Routed>,
    session: &'a Session,
}

impl RosterApi for Api<'_> {
    async fn roster_read(&self, ctx: &RosterContext) -> Remote<RosterRead> {
        Remote::Ready(self.client.read_roster(self.session, ctx).await)
    }
    async fn roster_add(&self, ctx: &RosterContext, creature_id: &str) -> Remote<RosterWrite> {
        Remote::Ready(
            self.client
                .add_creature_to_table(self.session, ctx, creature_id)
                .await,
        )
    }
    async fn roster_toggle_visible(&self, row_id: &str, current: bool) -> Remote<RosterWrite> {
        Remote::Ready(
            self.client
                .toggle_creature_visible(self.session, row_id, current)
                .await,
        )
    }
    async fn roster_save_variant(
        &self,
        row_id: &str,
        fields: &VariantFields,
        base_soak: Option<&Map<String, Value>>,
    ) -> Remote<RosterWrite> {
        Remote::Ready(
            self.client
                .save_variant(self.session, row_id, fields, base_soak)
                .await,
        )
    }
    async fn roster_edit(&self, edit: &RosterEdit) -> Remote<()> {
        self.client
            .write_roster_quietly(self.session, &edit.mutation())
            .await;
        Remote::Ready(())
    }
}

/// A página de mentira.
#[derive(Default)]
struct Fake {
    html: RefCell<HashMap<String, String>>,
    hidden: RefCell<HashMap<String, bool>>,
    values: RefCell<HashMap<String, String>>,
    texts: RefCell<HashMap<String, String>>,
    button: RefCell<Option<(String, String, bool)>>,
    dialogs: RefCell<Vec<Value>>,
    delays: RefCell<Vec<u32>>,
    /// As chaves das esperas: uma espera nova com a mesma chave troca a anterior.
    delay_keys: RefCell<Vec<String>>,
    /// Os eventos que o `debounce` entrega depois da ação.
    pending: RefCell<Vec<Event>>,
    replaced: RefCell<Vec<String>>,
    /// O card: aberto ou não, o HTML e os arquivos que a página serve (por endereço) e os pedidos.
    card_open: RefCell<bool>,
    card_html: RefCell<String>,
    files: RefCell<HashMap<String, String>>,
    fetched: RefCell<Vec<String>>,
    storage: RefCell<HashMap<String, String>>,
    bestiary: RefCell<Option<String>>,
    /// As respostas do confirmar, em ordem (sem resposta: confirma).
    answers: RefCell<VecDeque<bool>>,
    /// O que a janela da variante devolve, em ordem; e o que ela mostrou ao abrir.
    variant_answers: RefCell<VecDeque<VariantChoice>>,
    variant_opened: RefCell<Option<VariantOpen>>,
    /// Os campos que a pessoa troca antes de salvar (`campos` do cenário).
    variant_edit: RefCell<Map<String, Value>>,
    variant_saved: RefCell<Option<VariantFields>>,
    variant_closed: RefCell<usize>,
}

fn fields_json(f: &VariantFields) -> Value {
    json!({"apelido": f.nickname, "grupo": f.group, "pv": f.hp, "defesa": f.defense,
           "velocidade": f.speed, "ataque": f.attack, "dano": f.damage, "absI": f.absorb_impact,
           "absC": f.absorb_cut, "absP": f.absorb_pierce, "notas": f.notes})
}

fn edited(f: &VariantFields, campos: &Map<String, Value>) -> VariantFields {
    let mut f = f.clone();
    for (k, v) in campos {
        let v = v.as_str().unwrap().to_owned();
        match k.as_str() {
            "apelido" => f.nickname = v,
            "grupo" => f.group = v,
            "pv" => f.hp = v,
            "defesa" => f.defense = v,
            "velocidade" => f.speed = v,
            "ataque" => f.attack = v,
            "dano" => f.damage = v,
            "absI" => f.absorb_impact = v,
            "absC" => f.absorb_cut = v,
            "absP" => f.absorb_pierce = v,
            "notas" => f.notes = v,
            other => panic!("campo {other}"),
        }
    }
    f
}

impl Page for Fake {
    fn html(&self, id: &str, html: &str) {
        self.html
            .borrow_mut()
            .insert(id.to_owned(), html.to_owned());
    }
    fn hidden(&self, id: &str, hidden: bool) {
        self.hidden.borrow_mut().insert(id.to_owned(), hidden);
    }
    fn text(&self, id: &str, text: &str) {
        self.texts
            .borrow_mut()
            .insert(id.to_owned(), text.to_owned());
    }
    fn value(&self, id: &str) -> String {
        self.values.borrow().get(id).cloned().unwrap_or_default()
    }
    fn set_value(&self, id: &str, value: &str) {
        self.values
            .borrow_mut()
            .insert(id.to_owned(), value.to_owned());
    }
    fn cycle_button(&self, label: &str, title: &str, primary: bool) {
        *self.button.borrow_mut() = Some((label.to_owned(), title.to_owned(), primary));
    }
    async fn confirm(&self, text: &str, title: &str, ok: &str, danger: bool) -> bool {
        let mut opts = json!({"titulo": title, "ok": ok});
        if danger {
            opts["perigo"] = json!(true);
        }
        self.dialogs
            .borrow_mut()
            .push(json!({"confirmar": text, "opts": opts}));
        self.answers.borrow_mut().pop_front().unwrap_or(true)
    }
    fn error(&self, text: &str) {
        self.dialogs.borrow_mut().push(json!({"erro": text}));
    }
    async fn variant(&self, open: Option<&VariantOpen>) -> VariantChoice {
        if let Some(o) = open {
            *self.variant_opened.borrow_mut() = Some(o.clone());
        }
        let choice = self
            .variant_answers
            .borrow_mut()
            .pop_front()
            .unwrap_or(VariantChoice::Cancel);
        if let VariantChoice::Save(_) = choice {
            let shown = self.variant_opened.borrow().clone().unwrap().fields;
            let f = edited(&shown, &self.variant_edit.borrow());
            *self.variant_saved.borrow_mut() = Some(f.clone());
            return VariantChoice::Save(Box::new(f));
        }
        choice
    }
    fn close_variant(&self) {
        *self.variant_closed.borrow_mut() += 1;
    }
    fn later(&self, key: &str, ms: u32, event: Event) {
        self.delays.borrow_mut().push(ms);
        self.delay_keys.borrow_mut().push(key.to_owned());
        self.pending.borrow_mut().push(event);
    }
    fn open_card(&self, html: &str) {
        *self.card_open.borrow_mut() = true;
        html.clone_into(&mut self.card_html.borrow_mut());
    }
    fn card_body(&self, html: &str) {
        html.clone_into(&mut self.card_html.borrow_mut());
    }
    fn card_open(&self) -> bool {
        *self.card_open.borrow()
    }
    async fn fetch_text(&self, url: &str) -> Option<String> {
        self.fetched.borrow_mut().push(url.to_owned());
        self.files.borrow().get(url).cloned()
    }
    fn stored(&self, key: &str) -> Option<String> {
        self.storage.borrow().get(key).cloned()
    }
    fn store(&self, key: &str, value: &str) {
        self.storage
            .borrow_mut()
            .insert(key.to_owned(), value.to_owned());
    }
    async fn bestiary(&self) -> Option<String> {
        self.bestiary.borrow().clone()
    }
    fn replace(&self, url: &str) {
        self.replaced.borrow_mut().push(url.to_owned());
    }
    fn here(&self) -> String {
        "/centelha/mesa/criaturas/?id=x".to_owned()
    }
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// O texto de `<p class="...">` da grade, se ela é só isso.
fn grid_text(page: &Fake, class: &str) -> Value {
    let html = page
        .html
        .borrow()
        .get(ids::GRID)
        .cloned()
        .unwrap_or_default();
    let open = format!("<p class=\"{class}\">");
    html.strip_prefix(&open)
        .and_then(|r| r.strip_suffix("</p>"))
        .map_or(Value::Null, |t| json!(unescape(t)))
}

fn rows_json(rows: &[RosterRow]) -> Value {
    json!(
        rows.iter()
            .map(
                |r| json!({"id": r.id, "monstro_id": r.creature_id, "apelido": r.nickname,
                            "notas": r.notes, "grupo": r.group, "dados": r.data,
                            "visivel_jogadores": r.visible_to_players})
            )
            .collect::<Vec<_>>()
    )
}

/// Os `data-mon` dos achados da busca, em ordem.
fn results(page: &Fake) -> Vec<String> {
    let html = page
        .html
        .borrow()
        .get(ids::RESULTS)
        .cloned()
        .unwrap_or_default();
    if page.hidden.borrow().get(ids::RESULTS) != Some(&false) {
        return Vec::new();
    }
    html.split("<li data-mon=\"")
        .skip(1)
        .map(|s| unescape(&s[..s.find('"').unwrap()]))
        .collect()
}

fn reference() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/creatures-page.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_creatures_screen_does_what_the_site_does_for_every_scenario() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    assert_eq!(cases.len(), 74);
    let session = Session::new(r["token"].as_str().unwrap());
    let mut diffs: Vec<String> = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let scenario = &c["scenario"];
        let out = &c["out"];
        let mut queues: HashMap<String, VecDeque<Value>> = HashMap::new();
        for (k, v) in scenario["responses"].as_object().unwrap() {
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
                    requests: RefCell::new(HashMap::new()),
                },
            ),
            session: &session,
        };
        let master = scenario["master"] == json!(true);
        let ctx = RosterContext {
            table_id: r["mesa"].as_str().unwrap().to_owned(),
            is_master: master,
        };
        let page = Fake::default();
        let models: Vec<Value> = scenario["models"]
            .as_object()
            .unwrap()
            .values()
            .cloned()
            .collect();
        *page.bestiary.borrow_mut() = Some(Value::Array(models).to_string());
        page.set_value(ids::FILTER_ORDER, "nome");
        if let Some(a) = scenario["confirm"].as_array() {
            *page.answers.borrow_mut() = a.iter().map(|v| v == &json!(true)).collect();
        }

        let mut screen: Creatures = block_on(open(&page, &api, BASE, ctx)).expect("abriu");
        let facts = |page: &Fake, screen: &Creatures| {
            json!({"erro": grid_text(page, "erro"), "vazio": grid_text(page, "vazio"),
                   "linhas": rows_json(&screen.rows)})
        };
        let open_out = &out["open"];
        let got = facts(&page, &screen);
        if got != *open_out {
            diffs.push(format!("{name}: ao abrir\n  Rust {got}\n  site {open_out}"));
        }

        for (i, a) in scenario["actions"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            let want = &out["actions"][i];
            page.dialogs.borrow_mut().clear();
            page.delays.borrow_mut().clear();
            *page.variant_opened.borrow_mut() = None;
            *page.variant_saved.borrow_mut() = None;
            let idx = a["i"].as_u64().map(|n| usize::try_from(n).unwrap());
            // o índice é o do botão (ou da caixa) na grade, na ordem pintada
            let class = match a["do"].as_str().unwrap() {
                "nota" => "cri-notas",
                "liberar" => "cri-vis",
                "remover" => "cri-rm",
                _ => "cri-edit",
            };
            let row_id = idx.and_then(|k| nth(&page, class, k));
            let mut log = json!({"delays": [], "variante": null});
            let ev = |screen: &mut Creatures, e: Event| block_on(screen.handle(&page, &api, e));
            match a["do"].as_str().unwrap() {
                "buscar" => {
                    let q = a["q"].as_str().unwrap().to_owned();
                    page.set_value(ids::SEARCH, &q);
                    ev(&mut screen, Event::Search(q));
                    let hits = results(&page);
                    log["resultados"] = json!(hits);
                    if let Some(k) = idx {
                        ev(&mut screen, Event::Add(hits[k].clone()));
                    }
                }
                "nota" => {
                    let id = row_id.clone().unwrap();
                    log["id"] = json!(id);
                    let value = a["value"].as_str().unwrap().to_owned();
                    ev(&mut screen, Event::NotesInput { id, value });
                }
                "liberar" => {
                    log["id"] = json!(row_id);
                    ev(&mut screen, Event::ToggleVisible(row_id.clone().unwrap()));
                }
                "remover" => {
                    log["id"] = json!(row_id);
                    ev(&mut screen, Event::Remove(row_id.clone().unwrap()));
                }
                "variante" => {
                    log["id"] = json!(row_id);
                    *page.variant_edit.borrow_mut() = a["campos"].as_object().cloned().unwrap();
                    *page.variant_answers.borrow_mut() =
                        VecDeque::from([VariantChoice::Save(Box::default())]);
                    ev(&mut screen, Event::Variant(row_id.clone().unwrap()));
                }
                "variante-limpar" => {
                    log["id"] = json!(row_id);
                    *page.variant_answers.borrow_mut() =
                        VecDeque::from([VariantChoice::Clear, VariantChoice::Cancel]);
                    ev(&mut screen, Event::Variant(row_id.clone().unwrap()));
                }
                other => panic!("ação {other}"),
            }
            for e in page.pending.borrow_mut().drain(..).collect::<Vec<_>>() {
                ev(&mut screen, e);
            }
            log["delays"] = json!(*page.delays.borrow());
            // a janela como estava quando a pessoa a deixou (com os campos do cenário)
            if let Some(o) = page.variant_opened.borrow().as_ref()
                && want["log"].get("aberta").is_some()
            {
                log["aberta"] = fields_json(&edited(&o.fields, &page.variant_edit.borrow()));
            }
            if let Some(s) = page.variant_saved.borrow().as_ref() {
                log["variante"] = fields_json(s);
            }
            let mut got = facts(&page, &screen);
            got["dialogos"] = json!(*page.dialogs.borrow());
            got["log"] = log;
            let mut wanted = json!({"erro": want["erro"], "vazio": want["vazio"], "linhas": want["linhas"],
                                    "dialogos": want["dialogos"], "log": want["log"]});
            if wanted["log"].get("aberta").is_none()
                && let Some(l) = got["log"].as_object_mut()
            {
                l.shift_remove("aberta");
            }
            if wanted["log"]["variante"].is_null()
                && let Some(l) = wanted["log"].as_object_mut()
            {
                l.insert("variante".into(), Value::Null);
            }
            if got != wanted {
                diffs.push(format!("{name}: ação {i}\n  Rust {got}\n  site {wanted}"));
            }
            if want["thrown"] != Value::Null {
                diffs.push(format!("{name}: o site lançou {}", want["thrown"]));
            }
        }
        if !page.replaced.borrow().is_empty() {
            diffs.push(format!("{name}: foi para {:?}", page.replaced.borrow()));
        }
        // os pedidos, rota por rota (menos o encontro ativo, da fase 5)
        let sent = api.client.transport().requests.borrow();
        for (key, wanted) in out["requests"].as_object().unwrap() {
            if key == "enc" {
                continue;
            }
            let wanted: Vec<Value> = wanted
                .as_array()
                .unwrap()
                .iter()
                .map(|q| json!({"method": q["method"], "url": q["url"], "headers": q["headers"], "body": q["body"]}))
                .collect();
            let got: Vec<Value> = sent.get(key.as_str()).cloned().unwrap_or_default();
            if got != wanted {
                diffs.push(format!(
                    "{name}: pedidos de {key}\n  Rust {got:?}\n  site {wanted:?}"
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

// ------------------------------------------------------------ a grade, os filtros e as escolhas do aparelho

fn bestiary() -> String {
    json!([
        {"id": "goblin", "nome": "Goblin", "nomeIngles": "Goblin", "categoria": "humanoide", "ameaca": 2,
         "tamanho": "Pequeno", "imagens": ["bestiario/goblin.webp", "bestiario/goblin-2.webp"],
         "combate": {"pv": 10, "defesa": 12, "absorcao": {"impacto": 1, "corte": 1, "perfuracao": 0},
                     "fraquezas": ["fogo"], "ataques": [{"nome": "Adaga", "pool": "3d6", "dano": "1d6+1 corte", "speed": 3}]}},
        {"id": "dragao", "nome": "Dragão Ácido", "nomeIngles": "Acid Dragon", "categoria": "dragão", "ameaca": 5,
         "centelha": 3, "imagens": [],
         "combate": {"pv": 90, "defesa": 14, "absorcao": {"impacto": 5, "corte": 5, "perfuracao": 5},
                     "resistenciaPerfuracao": 2,
                     "vestida": {"defesa": 18, "absorcao": {"impacto": 8, "corte": 8, "perfuracao": 8}, "nivel": 3,
                                 "penalidade": 2, "pools": ["5d6 +2"]},
                     "ataques": [{"nome": "Mordida", "pool": "5d6 +4", "dano": "3d6", "speed": 6}]},
         "formaPrincipal": {"id": "base", "nome": "forma de dragão"},
         "formas": [{"id": "humana", "nome": "forma humana",
                     "criatura": {"id": "dragao-humana", "nome": "Dragão (humano)", "ameaca": 5,
                                  "combate": {"pv": 40, "defesa": 11}}}]},
        {"id": "ogro", "nome": "Ogro", "ameaca": 3, "imagens": [],
         "combate": {"pv": 50, "defesa": 15, "vestida": {"defesa": 13}}}
    ])
    .to_string()
}

fn row(id: &str, monster: &str, extra: Value) -> RosterRow {
    let mut v = json!({"id": id, "monstro_id": monster, "notas": "", "apelido": "", "grupo": "", "dados": {},
                       "visivel_jogadores": false});
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    serde_json::from_value(v).unwrap()
}

/// Uma API que só devolve a lista dada e conta o que gravaria.
struct Fixed(Vec<RosterRow>, RefCell<Vec<String>>);

impl RosterApi for Fixed {
    async fn roster_read(&self, _: &RosterContext) -> Remote<RosterRead> {
        Remote::Ready(RosterRead::Rows(self.0.clone()))
    }
    async fn roster_add(&self, _: &RosterContext, id: &str) -> Remote<RosterWrite> {
        self.1.borrow_mut().push(format!("add {id}"));
        Remote::Ready(RosterWrite::Done)
    }
    async fn roster_toggle_visible(&self, id: &str, cur: bool) -> Remote<RosterWrite> {
        self.1.borrow_mut().push(format!("vis {id} {cur}"));
        Remote::Ready(RosterWrite::Done)
    }
    async fn roster_save_variant(
        &self,
        id: &str,
        _: &VariantFields,
        _: Option<&Map<String, Value>>,
    ) -> Remote<RosterWrite> {
        self.1.borrow_mut().push(format!("var {id}"));
        Remote::Ready(RosterWrite::Done)
    }
    async fn roster_edit(&self, e: &RosterEdit) -> Remote<()> {
        self.1.borrow_mut().push(format!("{e:?}"));
        Remote::Ready(())
    }
}

fn opened(rows: Vec<RosterRow>, master: bool) -> (Fake, Fixed, Creatures) {
    let page = Fake::default();
    *page.bestiary.borrow_mut() = Some(bestiary());
    opened_on(page, rows, master)
}

fn opened_on(page: Fake, rows: Vec<RosterRow>, master: bool) -> (Fake, Fixed, Creatures) {
    page.set_value(ids::FILTER_ORDER, "nome");
    let api = Fixed(rows, RefCell::new(Vec::new()));
    let ctx = RosterContext {
        table_id: "m".into(),
        is_master: master,
    };
    let s = block_on(open(&page, &api, BASE, ctx)).unwrap();
    (page, api, s)
}

fn grid(page: &Fake) -> String {
    page.html
        .borrow()
        .get(ids::GRID)
        .cloned()
        .unwrap_or_default()
}

/// O `data-cr` do `k`-ésimo elemento da classe na grade.
fn nth(page: &Fake, class: &str, k: usize) -> Option<String> {
    let needle = format!("{class}\" data-cr=\"");
    let s = grid(page).split(needle.as_str()).nth(k + 1)?.to_owned();
    Some(unescape(&s[..s.find('"')?]))
}

/// Os `data-cr` dos cartões, na ordem da grade.
fn order(page: &Fake) -> Vec<String> {
    grid(page)
        .split("<article class=\"cri-card")
        .skip(1)
        .map(|s| {
            let at = s.find("data-cr=\"").unwrap() + 9;
            s[at..at + s[at..].find('"').unwrap()].to_owned()
        })
        .collect()
}

#[test]
fn the_master_card_shows_the_summary_and_the_controls() {
    let rows = vec![
        row(
            "c1",
            "goblin",
            json!({"notas": "<foge>", "dados": {"soak": {"corte": 4}}}),
        ),
        row("c2", "sumiu", json!({})),
    ];
    let (page, _, _) = opened(rows, true);
    let h = grid(&page);
    assert!(h.contains("<article class=\"cri-card privada\" data-cr=\"c1\">"));
    assert!(h.contains("<img src=\"/centelha/bestiario/goblin.webp\" alt=\"Goblin\""));
    assert!(h.contains("<span class=\"cri-am\" title=\"Ameaça 2/6\">★★☆☆☆☆</span>"));
    assert!(h.contains("<span class=\"cri-var\">variante</span>"));
    assert!(h.contains("Adaga: <b>3d6</b> · dano <b>1d6+1 (C)</b> · vel 3"));
    assert!(h.contains("Abs <b>1/4/0</b></div>"));
    assert!(h.contains("<span class=\"el el-fraco\" title=\"Fraqueza\">▼ fogo</span>"));
    assert!(h.contains(">&lt;foge&gt;</textarea>"));
    assert!(h.contains("title=\"Liberar para os jogadores\">🙈 só você</button>"));
    assert!(h.contains(
        "<button class=\"btn mini ver-card\" data-mon=\"goblin\" data-forma-card=\"\">Card ›</button>"
    ));
    assert!(h.contains("<figure class=\"cri-arte\" data-mon=\"goblin\" data-forma-card=\"\"><img"));
    assert!(h.contains("Criatura fora do bestiário (sumiu)"));
    assert!(h.contains("btn mini perigo cri-rm\" data-cr=\"c2\">Remover</button>"));
    assert_eq!(page.texts.borrow()[ids::COUNT], "2 de 2 · 0 liberada(s)");
    assert!(!page.hidden.borrow()[ids::FILTERS]);
    assert_eq!(
        *page.button.borrow(),
        Some((
            "Todas as criaturas".into(),
            centelha_telas::criaturas::VISIBLE_CYCLE[0].1.into(),
            false
        ))
    );
}

#[test]
fn the_player_card_has_no_controls_and_no_notes() {
    let rows = vec![row(
        "c1",
        "goblin",
        json!({"visivel_jogadores": true, "notas": "segredo"}),
    )];
    let (page, _, _) = opened(rows, false);
    let h = grid(&page);
    assert!(h.contains("<article class=\"cri-card\" data-cr=\"c1\">"));
    assert!(!h.contains("textarea") && !h.contains("cri-vis") && !h.contains("cri-rm"));
    assert!(!h.contains("segredo"));
    assert_eq!(page.texts.borrow()[ids::COUNT], "1 de 1");
    assert!(!page.hidden.borrow().contains_key(ids::SEARCH_WRAP));
}

/// "com" e "sem" guardados valem nos dois sentidos; o que não é nenhum dos dois, e o JSON quebrado, caem no padrão
/// (o conjunto da maior Defesa).
#[test]
fn the_worn_choice_overrides_the_default_and_bad_values_fall_back() {
    let rows = vec![row("c1", "ogro", json!({})), row("c2", "dragao", json!({}))];
    let (page, api, mut s) = opened(rows, true);
    let defs = |page: &Fake| {
        let h = grid(page);
        let ogre = h.contains("Def 15 <span") && h.contains("(13)</span>");
        let dragon = h.contains("Def 18 <span") && h.contains("(14)</span>");
        (ogre, dragon)
    };
    // o padrão: sem o equipamento no ogro, com no dragão
    assert_eq!(defs(&page), (true, true), "{}", grid(&page));
    page.store(WORN_KEY, "{\"ogro\":\"com\",\"dragao\":\"sem\"}");
    block_on(s.handle(&page, &api, Event::Repaint));
    let h = grid(&page);
    assert!(
        h.contains("Def 13 <span") && h.contains("(15)</span>"),
        "{h}"
    );
    assert!(
        h.contains("Def 14 <span") && h.contains("(18)</span>"),
        "{h}"
    );
    for bad in [
        "{\"ogro\":\"xyz\",\"dragao\":\"xyz\"}",
        "{\"ogro\":1,\"dragao\":0}",
        "{\"ogro\":{},\"dragao\":[]}",
        "{\"ogro\":\"com\"",
        "[\"com\"]",
    ] {
        page.store(WORN_KEY, bad);
        block_on(s.handle(&page, &api, Event::Repaint));
        assert_eq!(defs(&page), (true, true), "{bad}: {}", grid(&page));
    }
}

/// O que a variante grava (a velocidade e a resistência à perfuração) chega escapado ao cartão do jogador.
#[test]
fn the_variant_values_are_escaped_on_the_card() {
    let rows = vec![row(
        "c1",
        "goblin",
        json!({"visivel_jogadores": true, "dados": {"velocidade": "<v>", "resistPerf": "<p>", "defesa": "<d>"}}),
    )];
    let (page, _, _) = opened(rows, false);
    let h = grid(&page);
    assert!(
        !h.contains("<v>") && !h.contains("<p>") && !h.contains("<d>"),
        "{h}"
    );
    assert!(
        h.contains("vel &lt;v&gt;") && h.contains("gate N&lt;p&gt;"),
        "{h}"
    );
}

#[test]
fn the_worn_defense_and_the_form_follow_the_choices_of_the_device() {
    let rows = vec![row("c1", "dragao", json!({}))];
    let (page, api, mut s) = opened(rows, true);
    // sem escolha: o conjunto da maior Defesa (o vestido), e a outra entre parênteses
    let h = grid(&page);
    assert!(h.contains("Def 18 <span class=\"muted\""), "{h}");
    assert!(h.contains("(14)</span>"));
    assert!(h.contains("Mordida: <b>5d6 +2</b>"));
    assert!(h.contains("Abs <b>8/8/8</b> · gate N3"));
    assert!(h.contains("<span class=\"cap\">D</span>"));
    assert!(h.contains("<span class=\"cri-b\">Cent 3</span>"));
    // a escolha do Mestre guardada no aparelho
    page.store("centelha:mesa:vestida", "{\"dragao\":\"sem\"}");
    block_on(s.handle(&page, &api, Event::Repaint));
    let h = grid(&page);
    assert!(h.contains("Def 14 <span"));
    assert!(h.contains("(18)</span>"));
    assert!(h.contains("Mordida: <b>5d6 +4</b>"));
    // o seletor de forma e a troca
    assert!(h.contains("<option value=\"base\" selected>forma de dragão</option><option value=\"humana\">forma humana</option>"));
    assert!(h.contains("PV da forma 90"));
    block_on(s.handle(
        &page,
        &api,
        Event::Form {
            row: "c1".into(),
            monster: "dragao".into(),
            form: "humana".into(),
        },
    ));
    let h = grid(&page);
    assert!(h.contains("PV 40"), "{h}");
    assert!(h.contains("Dragão (humano)"));
    assert_eq!(
        page.stored(FORM_KEY).as_deref(),
        Some("{\"c1\":\"humana\"}")
    );
    // a forma que não existe não é guardada
    block_on(s.handle(
        &page,
        &api,
        Event::Form {
            row: "c1".into(),
            monster: "dragao".into(),
            form: "nenhuma".into(),
        },
    ));
    assert_eq!(
        page.stored(FORM_KEY).as_deref(),
        Some("{\"c1\":\"humana\"}")
    );
}

#[test]
fn the_filters_sort_and_count() {
    let rows = vec![
        row(
            "c1",
            "goblin",
            json!({"grupo": "Estrada", "visivel_jogadores": true}),
        ),
        row("c2", "dragao", json!({"apelido": "Velho Verde"})),
        row(
            "c3",
            "goblin",
            json!({"apelido": "Árbitro", "dados": {"pv": 50}}),
        ),
    ];
    let (page, api, mut s) = opened(rows, true);
    assert_eq!(order(&page), ["c3", "c1", "c2"]);
    page.set_value(ids::FILTER_ORDER, "ameaca");
    block_on(s.handle(&page, &api, Event::Repaint));
    assert_eq!(order(&page), ["c2", "c1", "c3"]);
    page.set_value(ids::FILTER_ORDER, "pv");
    block_on(s.handle(&page, &api, Event::Repaint));
    assert_eq!(order(&page), ["c2", "c3", "c1"]);
    page.set_value(ids::FILTER_ORDER, "grupo");
    block_on(s.handle(&page, &api, Event::Repaint));
    assert_eq!(order(&page), ["c1", "c2", "c3"]);
    assert!(grid(&page).starts_with("<h3 class=\"cri-secao\">Estrada</h3>"));
    assert!(grid(&page).contains("<h3 class=\"cri-secao\">sem grupo</h3>"));
    // o texto sem acento, sobre o apelido, o nome em inglês, a categoria, as notas e o grupo
    page.set_value(ids::FILTER_TEXT, "  ARBITRO ");
    block_on(s.handle(&page, &api, Event::Repaint));
    assert_eq!(order(&page), ["c3"]);
    page.set_value(ids::FILTER_TEXT, "acid");
    block_on(s.handle(&page, &api, Event::Repaint));
    assert_eq!(order(&page), ["c2"]);
    assert_eq!(page.texts.borrow()[ids::COUNT], "1 de 3 · 1 liberada(s)");
    page.set_value(ids::FILTER_TEXT, "zzz");
    block_on(s.handle(&page, &api, Event::Repaint));
    assert_eq!(grid(&page), "<p class=\"vazio\">Nada com esse filtro.</p>");
    page.set_value(ids::FILTER_TEXT, "");
    // o grupo do filtro
    assert!(
        page.html.borrow()[ids::FILTER_GROUP]
            .contains("<option value=\"Estrada\">Estrada</option>")
    );
    page.set_value(ids::FILTER_GROUP, "Estrada");
    block_on(s.handle(&page, &api, Event::Repaint));
    assert_eq!(order(&page), ["c1"]);
    page.set_value(ids::FILTER_GROUP, "");
    // o botão de três estados
    block_on(s.handle(&page, &api, Event::CycleVisible));
    assert_eq!(order(&page).len(), 1);
    assert!(page.button.borrow().as_ref().unwrap().2);
    block_on(s.handle(&page, &api, Event::CycleVisible));
    assert_eq!(order(&page).len(), 2);
    block_on(s.handle(&page, &api, Event::CycleVisible));
    assert_eq!(order(&page).len(), 3);
    assert!(!page.button.borrow().as_ref().unwrap().2);
}

#[test]
fn the_search_finds_without_accents_and_adds() {
    let (page, api, mut s) = opened(Vec::new(), true);
    assert_eq!(
        grid(&page),
        format!(
            "<p class=\"vazio\">{}</p>",
            centelha_supabase::EMPTY_ROSTER_MASTER
        )
    );
    assert!(page.hidden.borrow()[ids::FILTERS]);
    block_on(s.handle(&page, &api, Event::Search("d".into())));
    assert!(page.hidden.borrow()[ids::RESULTS]);
    block_on(s.handle(&page, &api, Event::Search("dragao".into())));
    assert_eq!(results(&page), ["dragao"]);
    let html = page.html.borrow()[ids::RESULTS].clone();
    assert!(
        html.contains("A5 · PV 90 · Def 18 <span class=\"muted\""),
        "{html}"
    );
    assert!(html.contains("<span class=\"av av-vazio av-besta av-p\" style=\"--av-h:"));
    block_on(s.handle(&page, &api, Event::Search("zzz".into())));
    assert!(page.html.borrow()[ids::RESULTS].contains("nada encontrado"));
    page.set_value(ids::SEARCH, "dragao");
    block_on(s.handle(&page, &api, Event::Add("dragao".into())));
    assert_eq!(*api.1.borrow(), ["add dragao"]);
    assert_eq!(page.value(ids::SEARCH), "");
    assert!(page.hidden.borrow()[ids::RESULTS]);
}

#[test]
fn the_notes_wait() {
    let (page, api, mut s) = opened(vec![row("c1", "goblin", json!({}))], true);
    block_on(s.handle(
        &page,
        &api,
        Event::NotesInput {
            id: "c1".into(),
            value: "x".into(),
        },
    ));
    assert_eq!(*page.delays.borrow(), [700]);
    assert!(api.1.borrow().is_empty(), "só grava depois da espera");
    // cada linha espera por conta própria: a nota de outra criatura não apaga a que está esperando
    block_on(s.handle(
        &page,
        &api,
        Event::NotesInput {
            id: "c2".into(),
            value: "y".into(),
        },
    ));
    let keys = page.delay_keys.borrow();
    assert_eq!(keys.len(), 2);
    assert_ne!(keys[0], keys[1]);
}

/// A criatura inteira do goblin, como o bestiário publica (`dados/criatura/goblin.json`).
fn whole_goblin() -> String {
    json!({"id": "goblin", "nome": "Goblin", "ameaca": 2, "imagens": ["bestiario/goblin.webp", "bestiario/goblin-2.webp"],
           "descricao": "Pequeno e <ladino>.", "atributos": {"forca": 1, "vigor": 2},
           "habilidadesEspeciais": [{"nome": "Faísca", "descricao": "arde", "base": {"arte": "ignis", "nivel": 2}}],
           "combate": {"pv": 10, "defesa": 12, "defesaSocial": 9}})
    .to_string()
}

#[test]
fn the_card_opens_with_the_slim_creature_and_then_the_whole_one() {
    let (page, api, mut s) = opened(vec![row("c1", "goblin", json!({}))], true);
    page.files.borrow_mut().insert(
        "/centelha/dados/mesa-card.json".into(),
        json!({"artes": {"ignis": "Ignis"}, "linhasPV": [], "densidadeIncorporeoKgM3": 1010})
            .to_string(),
    );
    page.files.borrow_mut().insert(
        "/centelha/dados/criatura/goblin.json".into(),
        whole_goblin(),
    );
    let open = Event::OpenCard {
        id: "goblin".into(),
        form: String::new(),
    };
    block_on(s.handle(&page, &api, open.clone()));
    assert!(*page.card_open.borrow());
    let html = page.card_html.borrow().clone();
    assert!(html.contains("Pequeno e &lt;ladino&gt;."), "{html}");
    assert!(html.contains("<dt>Def. Social</dt><dd>9</dd>"));
    assert!(html.contains("arde · base: Ignis 2"));
    assert!(html.contains("<span class=\"arte-selo\">1/2</span>"));
    assert_eq!(
        *page.fetched.borrow(),
        [
            "/centelha/dados/mesa-card.json",
            "/centelha/dados/criatura/goblin.json"
        ]
    );
    // a segunda abertura não busca de novo
    block_on(s.handle(&page, &api, open));
    assert_eq!(page.fetched.borrow().len(), 2);
}

#[test]
fn without_the_whole_creature_the_card_stays_slim_and_tries_again() {
    let (page, api, mut s) = opened(vec![row("c1", "goblin", json!({}))], true);
    let open = Event::OpenCard {
        id: "goblin".into(),
        form: String::new(),
    };
    block_on(s.handle(&page, &api, open.clone()));
    let html = page.card_html.borrow().clone();
    assert!(
        html.starts_with("<article class=\"besta cc-besta\">"),
        "{html}"
    );
    assert!(html.contains("<dt>PV</dt><dd>10</dd>"));
    assert!(!html.contains("Def. Social</dt><dd>9"));
    block_on(s.handle(&page, &api, open));
    assert_eq!(page.fetched.borrow().len(), 4, "a falha não fica guardada");
    // fora do bestiário, nada abre
    *page.card_open.borrow_mut() = false;
    block_on(s.handle(
        &page,
        &api,
        Event::OpenCard {
            id: "sumiu".into(),
            form: String::new(),
        },
    ));
    assert!(!*page.card_open.borrow());
}

#[test]
fn an_unknown_creature_opens_nothing_and_fetches_nothing() {
    let (page, api, mut s) = opened(vec![row("c1", "goblin", json!({}))], true);
    block_on(s.handle(
        &page,
        &api,
        Event::OpenCard {
            id: "sumiu".into(),
            form: String::new(),
        },
    ));
    assert!(!*page.card_open.borrow());
    assert!(page.card_html.borrow().is_empty());
    assert!(
        page.fetched.borrow().is_empty(),
        "{:?}",
        page.fetched.borrow()
    );
}

#[test]
fn the_card_opens_in_the_form_of_the_row() {
    let (page, api, mut s) = opened(vec![row("c1", "dragao", json!({}))], true);
    block_on(s.handle(
        &page,
        &api,
        Event::OpenCard {
            id: "dragao".into(),
            form: "humana".into(),
        },
    ));
    let html = page.card_html.borrow().clone();
    assert!(html.contains("Dragão (humano)"), "{html}");
    assert!(html.contains("<dt>PV</dt><dd>40</dd>"));
}

#[test]
fn the_card_swaps_the_worn_defense_and_the_list_follows() {
    let (page, api, mut s) = opened(vec![row("c1", "dragao", json!({}))], true);
    block_on(s.handle(
        &page,
        &api,
        Event::OpenCard {
            id: "dragao".into(),
            form: String::new(),
        },
    ));
    // sem escolha vale a maior Defesa: com o equipamento (18)
    assert!(
        page.card_html
            .borrow()
            .contains("A mesa usa: com o equipamento · trocar")
    );
    assert!(grid(&page).contains("Def 18 <span class=\"muted\""));
    block_on(s.handle(&page, &api, Event::CardWorn("dragao".into())));
    assert!(
        page.card_html
            .borrow()
            .contains("A mesa usa: sem o equipamento · trocar")
    );
    assert!(
        page.card_html
            .borrow()
            .contains("<b>5d6 +4</b> sem o equipamento · 5d6 +2 com")
    );
    assert_eq!(
        page.stored(WORN_KEY).as_deref(),
        Some("{\"dragao\":\"sem\"}")
    );
    assert!(
        grid(&page).contains("Def 14 <span class=\"muted\""),
        "{}",
        grid(&page)
    );
    // de volta à escolha padrão, a chave sai do aparelho
    block_on(s.handle(&page, &api, Event::CardWorn("dragao".into())));
    assert_eq!(page.stored(WORN_KEY).as_deref(), Some("{}"));
    // quem não veste nada não troca
    block_on(s.handle(&page, &api, Event::CardWorn("goblin".into())));
    assert_eq!(page.stored(WORN_KEY).as_deref(), Some("{}"));
}

/// A galeria nova: a lista oferece a miniatura e a grande, a busca usa a miniatura, e o card fica com a galeria
/// também quando chega a criatura inteira, que traz a imagem antiga.
#[test]
fn the_gallery_shows_in_the_list_the_search_and_the_card() {
    let page = Fake::default();
    let images = json!([
        "bestiario-galeria/goblin_01.webp",
        "bestiario-galeria/goblin_02.webp"
    ]);
    *page.bestiary.borrow_mut() = Some(
        json!([{"id": "goblin", "nome": "Goblin", "ameaca": 2, "imagens": images,
                "combate": {"pv": 10, "defesa": 12},
                "formas": [{"id": "lobo", "nome": "Lobo", "criatura": {"id": "goblin", "nome": "Goblin lobo",
                            "imagens": images, "combate": {"pv": 9}}}]}])
        .to_string(),
    );
    // uma escolha antiga, de número que não existe mais
    page.store(IMAGE_KEY, "{\"goblin\":7}");
    let whole = json!({"id": "goblin", "nome": "Goblin", "imagens": ["bestiario/goblin_criatura.webp"],
                       "descricao": "Inteira.", "combate": {"pv": 10},
                       "formas": [{"id": "lobo", "nome": "Lobo", "criatura": {"id": "goblin",
                                   "nome": "Goblin lobo", "descricao": "Inteira, em lobo.",
                                   "imagens": ["bestiario/goblin_criatura.webp"]}}]});
    page.files.borrow_mut().insert(
        "/centelha/dados/criatura/goblin.json".into(),
        whole.to_string(),
    );
    let (page, api, mut s) = opened_on(page, vec![row("c1", "goblin", json!({}))], true);
    let list = grid(&page);
    assert!(
        list.contains(
            "<img src=\"/centelha/bestiario-galeria/goblin_01.webp\" srcset=\"/centelha/bestiario-galeria/goblin_01_mini.webp 384w, /centelha/bestiario-galeria/goblin_01.webp 1200w\""
        ),
        "{list}"
    );
    block_on(s.handle(&page, &api, Event::Search("gob".into())));
    let found = page.html.borrow()[ids::RESULTS].clone();
    assert!(
        found.contains("<img src=\"/centelha/bestiario-galeria/goblin_01_mini.webp\""),
        "{found}"
    );
    for (form, text) in [("", "Inteira."), ("lobo", "Inteira, em lobo.")] {
        let open = Event::OpenCard {
            id: "goblin".into(),
            form: form.into(),
        };
        block_on(s.handle(&page, &api, open));
        let html = page.card_html.borrow().clone();
        assert!(html.contains(text), "{html}");
        assert!(
            html.contains("src=\"/centelha/bestiario-galeria/goblin_01.webp\""),
            "{html}"
        );
        assert!(html.contains("<span class=\"arte-selo\">1/2</span>"));
    }
    // a troca parte da que está à vista, não do número velho
    block_on(s.handle(&page, &api, Event::CardImage("goblin".into())));
    assert_eq!(page.stored(IMAGE_KEY).as_deref(), Some("{\"goblin\":2}"));
}

#[test]
fn the_card_swaps_the_image_and_the_list_follows() {
    let (page, api, mut s) = opened(vec![row("c1", "goblin", json!({}))], true);
    block_on(s.handle(
        &page,
        &api,
        Event::OpenCard {
            id: "goblin".into(),
            form: String::new(),
        },
    ));
    block_on(s.handle(&page, &api, Event::CardImage("goblin".into())));
    let html = page.card_html.borrow().clone();
    assert!(
        html.contains("src=\"/centelha/bestiario/goblin-2.webp\""),
        "{html}"
    );
    assert!(html.contains("<span class=\"arte-selo\">2/2</span>"));
    assert_eq!(page.stored(IMAGE_KEY).as_deref(), Some("{\"goblin\":2}"));
    assert!(grid(&page).contains("<img src=\"/centelha/bestiario/goblin-2.webp\""));
    block_on(s.handle(&page, &api, Event::CardImage("goblin".into())));
    assert_eq!(page.stored(IMAGE_KEY).as_deref(), Some("{}"));
    // uma imagem só: nada troca
    block_on(s.handle(&page, &api, Event::CardImage("dragao".into())));
    assert_eq!(page.stored(IMAGE_KEY).as_deref(), Some("{}"));
}

#[test]
fn norm_matches_the_browser() {
    assert_eq!(norm("Ação Élfica"), "acao elfica");
}

/// Sem sessão, a tela vai para a entrada com a volta para a página.
#[test]
fn without_a_session_the_screen_goes_to_login() {
    struct Gone;
    impl RosterApi for Gone {
        async fn roster_read(&self, _: &RosterContext) -> Remote<RosterRead> {
            Remote::NoSession
        }
        async fn roster_add(&self, _: &RosterContext, _: &str) -> Remote<RosterWrite> {
            Remote::NoSession
        }
        async fn roster_toggle_visible(&self, _: &str, _: bool) -> Remote<RosterWrite> {
            Remote::NoSession
        }
        async fn roster_save_variant(
            &self,
            _: &str,
            _: &VariantFields,
            _: Option<&Map<String, Value>>,
        ) -> Remote<RosterWrite> {
            Remote::NoSession
        }
        async fn roster_edit(&self, _: &RosterEdit) -> Remote<()> {
            Remote::NoSession
        }
    }
    let page = Fake::default();
    *page.bestiary.borrow_mut() = Some(bestiary());
    let ctx = RosterContext {
        table_id: "m".into(),
        is_master: true,
    };
    assert!(block_on(open(&page, &Gone, BASE, ctx)).is_none());
    assert_eq!(
        *page.replaced.borrow(),
        ["/centelha/entrar/?proximo=%2Fcentelha%2Fmesa%2Fcriaturas%2F%3Fid%3Dx"]
    );
}

#[test]
fn without_the_bestiary_the_screen_says_so() {
    let page = Fake::default();
    let api = Fixed(
        vec![row("c1", "goblin", json!({}))],
        RefCell::new(Vec::new()),
    );
    let ctx = RosterContext {
        table_id: "m".into(),
        is_master: false,
    };
    block_on(open(&page, &api, BASE, ctx)).unwrap();
    assert_eq!(
        *page.dialogs.borrow(),
        [json!({"erro": centelha_telas::criaturas::BESTIARY_FAILED_TEXT})]
    );
}
