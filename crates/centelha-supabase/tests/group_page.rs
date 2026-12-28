//! O corpo do Grupo contra o site atual (tests/parity/group-page.json, de tools/parity/group-page.mjs): o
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
    Client, Config, Error, GroupAction, GroupBody, GroupContext, ImageCache, MembersRead,
    NameCache, Request, Response, Session, Transport, Who, group_cards, outside_cards,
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
        if method == "GET"
            && url.contains("/rest/v1/personagens?")
            && url.contains("select=dono_id")
        {
            "counts"
        } else if method == "GET" && url.contains("/rest/v1/personagens?") {
            "chars"
        } else if method == "PATCH" && url.contains("/rest/v1/personagens?") {
            "cache"
        } else if method == "POST" && url.contains("/rest/v1/rpc/grupo_visivel") {
            "group"
        } else if method == "GET" && url.contains("/rest/v1/mesa_membros?") {
            "members"
        } else if method == "GET" && url.contains("/rest/v1/profiles?") {
            "names"
        } else if method == "POST" && url.contains("/storage/v1/object/sign/") {
            "sign"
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

// ------------------------------------------------------------ o HTML da página, lido

fn decode(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode(&out)
}

/// O texto entre `open` e `close` (a primeira vez).
fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let i = s.find(open)? + open.len();
    let j = s[i..].find(close)? + i;
    Some(&s[i..j])
}

fn attr(s: &str, name: &str) -> Option<String> {
    between(s, &format!("{name}=\""), "\"").map(decode)
}

/// O que se compara de um cartão, lido do HTML da página ou dos dados do Rust.
#[derive(Debug, PartialEq)]
struct Face {
    outside: bool,
    slot: bool,
    from_party: bool,
    name: String,
    href: Option<String>,
    badge: String,
    badge_class: String,
    badge_title: Option<String>,
    /// A linha de baixo do nome sem a raça (que vem do resumo).
    sub: String,
    actions: Vec<String>,
    code: Option<String>,
    revision: Option<String>,
    image: Option<String>,
    physical: Vec<(String, String)>,
    notice: Option<String>,
    pills: Vec<(String, String)>,
}

fn parse_cards(grade: &str) -> Vec<Face> {
    grade
        .split("<article class=\"pc-card")
        .skip(1)
        .map(|b| {
            let classes = between(b, "", "\"").unwrap_or("");
            let outside = classes.contains("de-fora") && !b.contains("data-");
            let name_link = b.contains("<a class=\"pc-nome\"");
            let name_html = if name_link {
                between(b, "<a class=\"pc-nome\"", "</a>").unwrap()
            } else {
                between(b, "<span class=\"pc-nome\">", "</span>").unwrap()
            };
            let name = strip_tags(name_html.split_once('>').map_or(name_html, |(_, t)| t));
            let href = name_link.then(|| attr(name_html, "href")).flatten();
            let selo = between(b, "<span class=\"selo ", "</span>").unwrap();
            let badge_class = selo
                .split_whitespace()
                .next()
                .unwrap()
                .trim_matches('"')
                .to_owned();
            let badge = strip_tags(selo.split_once('>').unwrap().1);
            let badge_title = selo
                .split_once('>')
                .and_then(|(open, _)| attr(open, "title"));
            let sub_full = strip_tags(
                between(b, "<span class=\"pc-sub\">", "</span>\n")
                    .unwrap_or_else(|| between(b, "<span class=\"pc-sub\">", "</span>").unwrap()),
            );
            let mut actions = Vec::new();
            for piece in b.split('<').skip(1) {
                if piece.starts_with("a class=\"btn mini\" href=") {
                    actions.push("abrir".to_owned());
                } else if piece.contains("data-atrib=")
                    && piece.starts_with("button class=\"btn mini primary\"")
                {
                    actions.push("atribuir".to_owned());
                } else if piece.starts_with("button class=\"btn mini ok\" data-ap=") {
                    actions.push("aprovar".to_owned());
                } else if piece.starts_with("button class=\"btn mini\" data-dev=") {
                    actions.push("devolver".to_owned());
                } else if piece.starts_with("button class=\"btn mini\" data-reab=") {
                    actions.push("reabrir".to_owned());
                } else if piece.contains("data-atrib=")
                    && piece.starts_with("button class=\"btn-fant\"")
                {
                    actions.push("transferir".to_owned());
                } else if piece.starts_with("button class=\"btn-fant\" data-liberar=") {
                    actions.push("virar-vaga".to_owned());
                } else if piece.starts_with("button class=\"btn-fant perigo\" data-rm=") {
                    actions.push("excluir".to_owned());
                } else if piece.starts_with("button class=\"btn mini primary\" data-assumir=") {
                    actions.push(format!(
                        "assumir:{}",
                        attr(piece, "data-cod").unwrap_or_default()
                    ));
                }
            }
            let image = between(b, "<img src=\"", "\"").map(decode);
            let physical = b
                .split("<span class=\"atr-cel\">")
                .skip(1)
                .map(|c| {
                    (
                        strip_tags(between(c, "<span>", "</span>").unwrap()),
                        strip_tags(between(c, "<b>", "</b>").unwrap()),
                    )
                })
                .collect();
            let notice = between(b, "<p class=\"muted\" role=\"status\">", "</p>").map(decode);
            let pills = if outside {
                b.split("<span class=\"pl\">")
                    .skip(1)
                    .map(|c| {
                        (
                            strip_tags(between(c, "<span class=\"pl-l\">", "</span>").unwrap()),
                            strip_tags(between(c, "<span class=\"pl-v\">", "</span>").unwrap()),
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
            Face {
                outside,
                slot: classes.contains("vaga"),
                from_party: classes.contains("de-fora") && !outside,
                name,
                href,
                badge,
                badge_class,
                badge_title,
                sub: sub_full,
                actions,
                code: between(b, "<code>", "</code>").map(decode),
                revision: between(b, "Devolvida: ", "</p>").map(decode),
                image,
                physical,
                notice,
                pills,
            }
        })
        .collect()
}

fn who_text(who: &Who) -> String {
    match who {
        Who::Slot(label) => format!("{label} · sem dono"),
        Who::Mine => "seu personagem".to_owned(),
        Who::Player(name) => name.clone(),
    }
}

#[test]
fn the_group_reads_and_decides_what_the_site_does_for_every_answer() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    let session = Session::new(r["token"].as_str().unwrap());
    let user = r["uid"].as_str().unwrap();
    let mut diffs: Vec<String> = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap();
        // os cenários de clique (`acao/`) têm as mudanças e as releituras: são do teste das mudanças
        if name.starts_with("acao/") {
            continue;
        }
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
        let mesa = &scenario["ctx"]["mesa"];
        let is_master = scenario["ctx"]["mestre"].as_bool().unwrap();
        let ctx = GroupContext {
            table_id: mesa["id"].as_str().unwrap().to_owned(),
            is_master,
            user_id: user.to_owned(),
            owner_id: mesa["mestre_id"].clone(),
            record_strikes: mesa["gravar_lances"] == json!(true),
            starting_xp: mesa["xp_inicial"].clone(),
            creation_limits: None,
            base: "/centelha/".to_owned(),
        };
        // a página abre as fichas e os membros ao mesmo tempo. O mestre pede os nomes dos dois com a lista cheia
        // (nenhuma resposta voltou ainda), o das fichas primeiro, ou o dos membros primeiro se as fichas gastaram
        // um pedido a mais (a volta da migração 12). O jogador espera o `grupo_visivel` nas fichas: os membros
        // pedem e guardam os nomes antes, e as fichas já os acham guardados (o `CACHE_NOMES` é um só).
        let compare = centelha_engine::collate::compare;
        let mut names_cards = NameCache::new();
        let mut names_members = NameCache::new();
        let mut images = ImageCache::new();
        let fallback = scenario["responses"]["chars"]
            .as_array()
            .is_some_and(|a| a.len() > 1);
        let (read, members) = if !is_master {
            let members = block_on(client.read_members(&session, &ctx, &mut names_cards));
            let read =
                block_on(client.read_group(&session, &ctx, &mut names_cards, &mut images, compare));
            (read, members)
        } else if fallback {
            let members = block_on(client.read_members(&session, &ctx, &mut names_members));
            let read =
                block_on(client.read_group(&session, &ctx, &mut names_cards, &mut images, compare));
            (read, members)
        } else {
            let read =
                block_on(client.read_group(&session, &ctx, &mut names_cards, &mut images, compare));
            let members = block_on(client.read_members(&session, &ctx, &mut names_members));
            (read, members)
        };

        // ---- a grade
        let dom = &out["dom"];
        let grade = dom["grade"].as_str().unwrap();
        match &read.body {
            GroupBody::Failed(msg) => {
                let want = "<p class=\"erro\">";
                if !grade.starts_with(want) || strip_tags(grade) != *msg {
                    diffs.push(format!(
                        "{name}: o erro das fichas\n  Rust {msg:?}\n  site {grade:?}"
                    ));
                }
            }
            GroupBody::Empty(text) => {
                if !grade.contains("class=\"vazio\"") || strip_tags(grade) != *text {
                    diffs.push(format!(
                        "{name}: o vazio\n  Rust {text:?}\n  site {grade:?}"
                    ));
                }
            }
            GroupBody::Cards => {
                let summaries = HashMap::new();
                let own = group_cards(&read, &summaries, &ctx);
                let outside = outside_cards(&read);
                let mut got: Vec<Face> = own
                    .iter()
                    .map(|c| Face {
                        outside: false,
                        slot: matches!(c.who, Who::Slot(_)),
                        from_party: c.from_party,
                        name: c.name.clone(),
                        href: c
                            .name_is_link
                            .then(|| format!("/centelha/personagem?id={}", c.id)),
                        badge: c.badge.label.to_owned(),
                        badge_class: c.badge.class.to_owned(),
                        badge_title: c.badge.title.map(str::to_owned),
                        sub: format!(
                            "{}{}{}",
                            c.concept,
                            if c.concept.is_empty() { "" } else { " · " },
                            who_text(&c.who)
                        ),
                        actions: c
                            .actions
                            .iter()
                            .map(|a| match a {
                                GroupAction::OpenSheet => "abrir".to_owned(),
                                GroupAction::Assign => "atribuir".to_owned(),
                                GroupAction::Approve => "aprovar".to_owned(),
                                GroupAction::Return => "devolver".to_owned(),
                                GroupAction::Reopen => "reabrir".to_owned(),
                                GroupAction::Transfer => "transferir".to_owned(),
                                GroupAction::BecomeSlot => "virar-vaga".to_owned(),
                                GroupAction::Delete => "excluir".to_owned(),
                                GroupAction::Claim { code } => format!("assumir:{code}"),
                            })
                            .collect(),
                        code: c.slot_code.clone(),
                        revision: c.revision_note.clone(),
                        image: c.image.clone(),
                        physical: Vec::new(),
                        notice: None,
                        pills: Vec::new(),
                    })
                    .collect();
                got.extend(outside.iter().map(|o| {
                    Face {
                        outside: true,
                        slot: false,
                        from_party: false,
                        name: o.name.clone(),
                        href: None,
                        badge: "De fora".to_owned(),
                        badge_class: "s-fora".to_owned(),
                        badge_title: Some(o.hint.to_owned()),
                        sub: format!(
                            "{}{}{}",
                            o.concept,
                            if o.concept.is_empty() { "" } else { " · " },
                            o.player
                        ),
                        actions: Vec::new(),
                        code: None,
                        revision: None,
                        image: o.image.clone(),
                        physical: o
                            .physical
                            .iter()
                            .map(|(k, v)| ((*k).to_owned(), v.to_string()))
                            .collect(),
                        notice: o.physical_notice.map(str::to_owned),
                        pills: o
                            .pills
                            .iter()
                            .map(|(k, v)| ((*k).to_owned(), v.clone()))
                            .collect(),
                    }
                }));
                let mut want = parse_cards(grade);
                // a raça vem do resumo: na linha de baixo, tira o que sobra depois do quem
                for (w, g) in want.iter_mut().zip(got.iter()) {
                    if let Some(rest) = w.sub.strip_prefix(&g.sub)
                        && rest.starts_with(" · ")
                    {
                        w.sub = g.sub.clone();
                    }
                }
                if want != got {
                    diffs.push(format!(
                        "{name}: os cartões ({} no Rust, {} no site)",
                        got.len(),
                        want.len()
                    ));
                    for (i, (g, w)) in got.iter().zip(want.iter()).enumerate() {
                        for (field, a, b) in [
                            (
                                "outside",
                                format!("{:?}", g.outside),
                                format!("{:?}", w.outside),
                            ),
                            ("slot", format!("{:?}", g.slot), format!("{:?}", w.slot)),
                            (
                                "from_party",
                                format!("{:?}", g.from_party),
                                format!("{:?}", w.from_party),
                            ),
                            ("name", format!("{:?}", g.name), format!("{:?}", w.name)),
                            ("href", format!("{:?}", g.href), format!("{:?}", w.href)),
                            ("badge", format!("{:?}", g.badge), format!("{:?}", w.badge)),
                            (
                                "badge_class",
                                format!("{:?}", g.badge_class),
                                format!("{:?}", w.badge_class),
                            ),
                            (
                                "badge_title",
                                format!("{:?}", g.badge_title),
                                format!("{:?}", w.badge_title),
                            ),
                            ("sub", format!("{:?}", g.sub), format!("{:?}", w.sub)),
                            (
                                "actions",
                                format!("{:?}", g.actions),
                                format!("{:?}", w.actions),
                            ),
                            ("code", format!("{:?}", g.code), format!("{:?}", w.code)),
                            (
                                "revision",
                                format!("{:?}", g.revision),
                                format!("{:?}", w.revision),
                            ),
                            ("image", format!("{:?}", g.image), format!("{:?}", w.image)),
                            (
                                "physical",
                                format!("{:?}", g.physical),
                                format!("{:?}", w.physical),
                            ),
                            (
                                "notice",
                                format!("{:?}", g.notice),
                                format!("{:?}", w.notice),
                            ),
                            ("pills", format!("{:?}", g.pills), format!("{:?}", w.pills)),
                        ] {
                            if a != b {
                                diffs.push(format!("    cartão {i} {field}: Rust {a} | site {b}"));
                            }
                        }
                    }
                }
            }
        }
        // ---- o aviso
        let want_notice = strip_tags(dom["aviso"].as_str().unwrap());
        let got_notice = read.waiting.clone().unwrap_or_default();
        if want_notice != got_notice {
            diffs.push(format!(
                "{name}: o aviso\n  Rust {got_notice:?}\n  site {want_notice:?}"
            ));
        }
        // ---- os botões de vaga
        let hidden = &dom["hidden"];
        if hidden["assumir-cod"] != json!(read.hide_slot_buttons) {
            diffs.push(format!(
                "{name}: assumir-cod escondido: site {}, Rust {}",
                hidden["assumir-cod"], read.hide_slot_buttons
            ));
        }
        // ---- os membros
        let html = dom["membros"].as_str().unwrap();
        match &members {
            MembersRead::Failed(msg) => {
                if !html.contains("class=\"erro\"") || strip_tags(html) != *msg {
                    diffs.push(format!(
                        "{name}: o erro dos membros\n  Rust {msg:?}\n  site {html:?}"
                    ));
                }
            }
            MembersRead::List(list) => {
                let want: Vec<String> = html
                    .split("<li>")
                    .skip(1)
                    .map(|li| {
                        let role = strip_tags(
                            between(li, "<span class=\"papel ", "</span>")
                                .unwrap()
                                .split_once('>')
                                .unwrap()
                                .1,
                        );
                        let nm = strip_tags(
                            between(li, "<span class=\"membro-nome\">", "</span>").unwrap(),
                        );
                        let sheets = between(
                            li,
                            "<span class=\"muted\" style=\"font-size:var(--fs-micro)\">",
                            "</span>",
                        )
                        .map(strip_tags)
                        .unwrap_or_default();
                        let acts = li.contains("data-act=\"papel\"");
                        format!("{role}|{nm}|{sheets}|{acts}")
                    })
                    .collect();
                let got: Vec<String> = list
                    .iter()
                    .map(|m| {
                        format!(
                            "{}|{}{}|{}|{}",
                            if m.is_master_label {
                                "Mestre"
                            } else {
                                "Jogador"
                            },
                            m.name,
                            if m.is_me { " (você)" } else { "" },
                            m.sheets
                                .map(|n| format!("{n} ficha(s)"))
                                .unwrap_or_default(),
                            m.can_act
                        )
                    })
                    .collect();
                if want != got {
                    diffs.push(format!(
                        "{name}: os membros\n  Rust {got:?}\n  site {want:?}"
                    ));
                }
            }
        }
        // ---- os pedidos, rota por rota (o cache do resumo é do corte (c))
        let sent = client.transport().requests.borrow();
        for (key, wanted) in out["requests"].as_object().unwrap() {
            if key == "cache" {
                continue;
            }
            let wanted = wanted.as_array().unwrap();
            let seen: Vec<Value> = sent
                .get(key.as_str())
                .map(|v| v.iter().map(request_json).collect())
                .unwrap_or_default();
            if &seen != wanted {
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
