//! O retrato e os arquivos da ficha salva contra o site atual (tests/parity/character-files.json, de
//! tools/parity/character-files.mjs): o `<script>` do `personagem.astro` rodando de verdade (o `main()`, as funções
//! do retrato e dos arquivos e os ouvintes da lista e da barra de zoom) contra o `postgrest-js` e o `storage-js`
//! reais. Para cada cenário o Rust recebe as mesmas respostas e tem de pedir o mesmo (método, endereço,
//! cabeçalhos, corpo e multipart de cada rota) e dizer o mesmo (o retrato, o enquadramento, a lista, os avisos, o
//! que se abre). Sem rede e sem Storage de verdade.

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
    AttachmentUpload, CharacterView, Client, Config, EMPTY_FILES_TEXT, Error, FileItem, FileKind,
    FileList, FileUpload, INVALID_LINK_TEXT, INVALID_LINK_TITLE, LinkAdd, Opened, PortraitPosition,
    PortraitUpload, Request, Response, Session, Target, Transport, safe_link,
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

/// A rota de um pedido, como o gerador a separa.
fn route(method: &str, url: &str) -> Option<&'static str> {
    Some(
        if method == "GET" && url.contains("/rest/v1/personagens?") {
            "pers"
        } else if method == "GET" && url.contains("/rest/v1/mesas?") {
            "mesa"
        } else if method == "GET" && url.contains("/rest/v1/personagem_xp?") {
            "xp"
        } else if method == "PATCH" && url.contains("/rest/v1/personagens?") {
            "atualiza"
        } else if method == "GET" && url.contains("/rest/v1/arquivos?") {
            "lista"
        } else if method == "POST" && url.contains("/rest/v1/arquivos") {
            "registra"
        } else if method == "DELETE" && url.contains("/rest/v1/arquivos?") {
            "apaga"
        } else if method == "POST" && url.contains("/storage/v1/object/sign/") {
            "assina"
        } else if method == "DELETE" && url.contains("/storage/v1/object/") {
            "remove"
        } else if method == "POST" && url.contains("/storage/v1/object/") {
            "envia"
        } else {
            return None;
        },
    )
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
                _ if key == "lista" => json!({"status": 200, "json": []}),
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
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/character-files.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Cada byte como o caractere de mesmo valor (o `latin1` do gerador).
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|b| char::from(*b)).collect()
}

fn request_json(req: &Request) -> Value {
    let mut headers: Vec<(String, String)> = req
        .headers
        .iter()
        .map(|(k, v)| (k.to_lowercase(), v.clone()))
        .filter(|(k, _)| k != "x-client-info")
        .collect();
    headers.sort();
    let mut v = json!({"method": req.method.as_str(), "url": req.url});
    if let Some(bytes) = &req.bytes {
        // o envio: o Content-Type leva a fronteira (o `fetch` do navegador a põe; o gerador não a vê)
        let at = headers
            .iter()
            .position(|(k, _)| k == "content-type")
            .unwrap();
        let ct = headers.remove(at).1;
        let boundary = ct
            .strip_prefix("multipart/form-data; boundary=")
            .unwrap()
            .to_owned();
        v["body"] = Value::Null;
        v["multipart"] = json!(latin1(bytes).replace(&boundary, "BOUNDARY"));
    } else {
        v["body"] = json!(req.body);
    }
    v["headers"] = json!(
        headers
            .iter()
            .map(|(k, v)| json!([k, v]))
            .collect::<Vec<_>>()
    );
    v
}

fn want_request(rq: &Value) -> Value {
    let mut v = json!({"method": rq["method"], "url": rq["url"], "headers": rq["headers"], "body": rq["body"]});
    if let Some(m) = rq.get("multipart") {
        v["multipart"] = m.clone();
    }
    v
}

// ------------------------------------------------------------ o que a página mostra, dito do que o Rust entrega

/// O que a tela guarda do que a página escreve: o retrato, os botões, o enquadramento, a lista, os campos do link.
#[derive(Clone)]
struct Dom {
    src: String,
    flags: [bool; 5],
    style: Option<(String, String, String, String)>,
    list: Value,
    url_field: String,
    name_field: String,
}

const DEFAULT_FLAGS: [bool; 5] = [true, true, false, true, true];

/// `estadoRetrato(temImg, pode)`: o quadro, o botão de enviar, a caixa dele, a faixa e o par de baixo (cada um é
/// "oculto").
fn photo_state(has_image: bool, can_edit: bool) -> [bool; 5] {
    let show_send = can_edit && !has_image;
    [
        !has_image,
        !show_send,
        !show_send,
        !(can_edit && has_image),
        !(can_edit && has_image),
    ]
}

fn flags_json(f: &[bool; 5]) -> Value {
    json!({
        "quadroOculto": f[0],
        "enviarOculto": f[1],
        "acoesOculto": f[2],
        "barraOculta": f[3],
        "foraOculto": f[4],
    })
}

fn item_json(i: &FileItem, owner: bool) -> Value {
    match &i.kind {
        FileKind::Link { href } => json!({
            "id": i.id, "link": true, "href": href, "nome": i.name, "tipo": "link",
            "caminho": null, "balde": null, "remover": owner,
        }),
        FileKind::Stored {
            path,
            bucket,
            type_label,
        } => json!({
            "id": i.id, "link": false, "href": null, "nome": i.name, "tipo": type_label,
            "caminho": path, "balde": bucket, "remover": owner,
        }),
    }
}

fn list_json(list: &FileList, owner: bool) -> Value {
    match list {
        FileList::Failed(m) => json!({"erro": m}),
        FileList::Empty => json!({"vazio": EMPTY_FILES_TEXT}),
        FileList::Items(items) => {
            json!({"itens": items.iter().map(|i| item_json(i, owner)).collect::<Vec<_>>()})
        }
    }
}

fn style_tuple(p: &PortraitPosition) -> (String, String, String, String) {
    let s = p.style();
    (s.object_position, s.transform_origin, s.transform, s.zoom)
}

fn snapshot(dom: &Dom, owner: bool) -> Value {
    let (op, to, tr, zoom) = dom.style.clone().map_or(
        (Value::Null, Value::Null, Value::Null, json!("")),
        |(a, b, c, d)| (json!(a), json!(b), json!(c), json!(d)),
    );
    json!({
        "retrato": {"src": dom.src, "ampliada": dom.src},
        "flags": flags_json(&dom.flags),
        "estilo": {"objectPosition": op, "transformOrigin": to, "transform": tr, "zoom": zoom},
        "lista": dom.list,
        "ferramentas": owner,
    })
}

fn file_of(f: &Value) -> (String, String, Vec<u8>) {
    (
        f["name"].as_str().unwrap().to_owned(),
        f["type"].as_str().unwrap().to_owned(),
        f["bytes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| u8::try_from(b.as_u64().unwrap()).unwrap())
            .collect(),
    )
}

/// `parseFloat(valor) || 1`.
fn parse_float_or_one(text: &str) -> f64 {
    // o que o `parseFloat` lê: o número do começo do texto
    let t = text.trim_start();
    let end = (1..=t.len())
        .filter(|i| t.is_char_boundary(*i))
        .rev()
        .find(|i| t[..*i].parse::<f64>().is_ok())
        .unwrap_or(0);
    match t[..end].parse::<f64>() {
        Ok(v) if v != 0.0 && v.is_finite() => v,
        _ => 1.0,
    }
}

#[test]
fn the_portrait_and_the_files_do_what_the_site_does_for_every_answer() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    assert!(cases.len() >= 90, "só {} cenários", cases.len());
    let session = Session::new(r["token"].as_str().unwrap());
    let user = r["uid"].as_str().unwrap();
    let now = r["now"].as_i64().unwrap();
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
        let client = Client::new(
            Config::new(r["url"].as_str().unwrap(), r["anon"].as_str().unwrap()),
            Routed {
                queues: RefCell::new(queues),
                requests: RefCell::new(HashMap::new()),
            },
        );
        let id = scenario["query"]["id"].as_str().unwrap();

        // ---- abrir: o personagem e, com ele, o retrato e a lista
        let opened = block_on(client.open_character(&session, user, &Target::Existing(id.into())));
        let Opened::Ready(view) = opened else {
            diffs.push(format!("{name}: a ficha não abriu: {opened:?}"));
            continue;
        };
        let view: &CharacterView = &view;
        let owner = view.is_owner;
        let can = view.can_edit_portrait();
        let url = view
            .portrait_path
            .as_deref()
            .and_then(|p| block_on(client.portrait_url(&session, p)));
        let list = block_on(client.list_files(&session, id));
        let mut dom = Dom {
            src: url.clone().unwrap_or_default(),
            flags: match (&view.portrait_path, &url) {
                (Some(_), Some(_)) => photo_state(true, can),
                (Some(_), None) => DEFAULT_FLAGS,
                (None, _) => photo_state(false, can),
            },
            style: view
                .portrait_path
                .as_ref()
                .map(|_| style_tuple(&view.portrait_position)),
            list: list_json(&list, owner),
            url_field: String::new(),
            name_field: String::new(),
        };
        let mut current = list;
        let mut position = view.portrait_position.clone();
        let mut got_open = json!({"pagina": true, "erro": null});
        for (k, v) in snapshot(&dom, owner).as_object().unwrap() {
            got_open[k] = v.clone();
        }
        if got_open != out["open"] {
            diffs.push(format!(
                "{name}: ao abrir\n  Rust {got_open}\n  site {}",
                out["open"]
            ));
        }

        // ---- as ações, em ordem
        let mut confirms: VecDeque<bool> = scenario["confirm"]
            .as_array()
            .map(|a| a.iter().map(|b| b.as_bool().unwrap()).collect())
            .unwrap_or_default();
        for (i, a) in scenario["actions"].as_array().unwrap().iter().enumerate() {
            let mut notices: Vec<Value> = Vec::new();
            let mut opened_urls: Vec<Value> = Vec::new();
            let mut result = Value::Null;
            match a["do"].as_str().unwrap() {
                "subirRetrato" => {
                    let (n, t, bytes) = file_of(&a["file"]);
                    let file = FileUpload {
                        file_name: &n,
                        content_type: &t,
                        bytes: &bytes,
                    };
                    match block_on(client.upload_portrait(&session, id, &file, now)) {
                        PortraitUpload::Done { path, url } => {
                            result = json!(path);
                            if let Some(u) = url {
                                dom.src = u;
                                dom.flags = photo_state(true, true);
                            }
                        }
                        PortraitUpload::Failed(text) => notices.push(json!(["erro", text])),
                    }
                }
                "excluirRetrato" => {
                    match block_on(client.remove_portrait(
                        &session,
                        id,
                        a["path"].as_str().unwrap(),
                    )) {
                        Ok(()) => {
                            dom.src = String::new();
                            dom.flags = photo_state(false, true);
                        }
                        Err(text) => notices.push(json!(["erro", text])),
                    }
                }
                "subirArquivo" => {
                    let (n, t, bytes) = file_of(&a["file"]);
                    let file = FileUpload {
                        file_name: &n,
                        content_type: &t,
                        bytes: &bytes,
                    };
                    match block_on(client.upload_attachment(
                        &session,
                        user,
                        id,
                        view.table_id.as_deref(),
                        &file,
                        now,
                    )) {
                        AttachmentUpload::Done => {
                            current = block_on(client.list_files(&session, id));
                            dom.list = list_json(&current, owner);
                        }
                        AttachmentUpload::Failed(text) => notices.push(json!(["erro", text])),
                    }
                }
                "subirLink" => {
                    dom.url_field = a["url"].as_str().unwrap().to_owned();
                    dom.name_field = a["nome"].as_str().unwrap().to_owned();
                    match block_on(client.add_link(
                        &session,
                        user,
                        id,
                        view.table_id.as_deref(),
                        &dom.url_field.clone(),
                        &dom.name_field.clone(),
                    )) {
                        LinkAdd::Done => {
                            dom.url_field.clear();
                            dom.name_field.clear();
                            current = block_on(client.list_files(&session, id));
                            dom.list = list_json(&current, owner);
                        }
                        LinkAdd::Invalid => {
                            notices.push(json!(["aviso", INVALID_LINK_TEXT, INVALID_LINK_TITLE]))
                        }
                        LinkAdd::Failed(text) => notices.push(json!(["erro", text])),
                    }
                }
                "abrir" => {
                    let FileList::Items(items) = &current else {
                        panic!("{name}: sem lista para abrir")
                    };
                    let stored: Vec<&FileItem> = items
                        .iter()
                        .filter(|i| matches!(i.kind, FileKind::Stored { .. }))
                        .collect();
                    let FileKind::Stored { path, bucket, .. } =
                        &stored[a["index"].as_u64().unwrap() as usize].kind
                    else {
                        panic!("o item não é um arquivo")
                    };
                    if let Some(u) = block_on(client.open_file(&session, bucket, path)) {
                        opened_urls.push(json!([u, "_blank"]));
                    }
                }
                "remover" => {
                    let FileList::Items(items) = current.clone() else {
                        panic!("{name}: sem lista para remover")
                    };
                    let item = &items[a["index"].as_u64().unwrap() as usize];
                    notices.push(json!(["confirma", "Remover este item?", "Remover"]));
                    if confirms.pop_front().unwrap_or(true) {
                        block_on(client.remove_file(&session, item));
                        current = block_on(client.list_files(&session, id));
                        dom.list = list_json(&current, owner);
                    }
                }
                "posicao" => {
                    let z = parse_float_or_one(a["z"].as_str().unwrap());
                    let (x, y, _) = position.numbers();
                    block_on(client.save_position(&session, id, (x, y, z)));
                    position.z = json!(z);
                    dom.style = Some(style_tuple(&position));
                }
                other => panic!("ação {other}"),
            }
            let mut got = json!({
                "do": a["do"],
                "result": result,
                "avisos": notices,
                "abertas": opened_urls,
                "campos": {"url": dom.url_field, "nome": dom.name_field},
                "thrown": null,
            });
            for (k, v) in snapshot(&dom, owner).as_object().unwrap() {
                got[k] = v.clone();
            }
            if got != out["actions"][i] {
                diffs.push(format!(
                    "{name}: ação {i}\n  Rust {got}\n  site {}",
                    out["actions"][i]
                ));
            }
        }

        // ---- os pedidos, rota por rota
        let sent = client.transport().requests.borrow();
        for (key, wanted) in out["requests"].as_object().unwrap() {
            let wanted: Vec<Value> = wanted
                .as_array()
                .unwrap()
                .iter()
                .map(want_request)
                .collect();
            let seen: Vec<Value> = sent
                .get(key.as_str())
                .map(|v| v.iter().map(request_json).collect())
                .unwrap_or_default();
            if seen != wanted {
                diffs.push(format!(
                    "{name}: pedidos de {key}\n  Rust {seen:?}\n  site {wanted:?}"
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

#[test]
fn the_link_is_safe_only_with_http_or_https_like_the_page() {
    assert_eq!(safe_link("  https://a.b  "), "https://a.b");
    assert_eq!(safe_link("ftp://a"), "");
}
