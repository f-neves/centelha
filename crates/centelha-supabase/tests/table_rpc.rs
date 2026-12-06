//! As funções da mesa e da conta e as linhas das tabelas da mesa. As funções
//! tipadas montam o pedido que o `postgrest-js` do site atual manda (cenários
//! `mesa:*` do tests/parity/postgrest-write.json), entendem a resposta, e as
//! linhas se leem com as colunas que as migrações criam. Sem rede.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    Attachment, CharacterXp, Client, Clock, Config, Error, Mutation, PlaySession, Request,
    Response, Session, TableCreature, TableNote, Transport, create_table_mutation,
    delete_account_mutation, delete_my_account_mutation, join_table_mutation,
    list_accounts_mutation, regenerate_invite_code_mutation,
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

struct Script {
    responses: RefCell<VecDeque<Value>>,
    requests: RefCell<Vec<Request>>,
}

impl Transport for Script {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        self.requests.borrow_mut().push(request);
        let r = self
            .responses
            .borrow_mut()
            .pop_front()
            .expect("o cenário não esperava este pedido");
        if !r["network"].is_null() {
            return Err(Error::Transport("Failed to fetch".into()));
        }
        let body = match r.get("text") {
            Some(t) => t.as_str().unwrap().to_owned(),
            None if r["status"] == json!(204) => String::new(),
            None => r["json"].to_string(),
        };
        Ok(Response {
            status: r["status"].as_u64().unwrap() as u16,
            headers: Vec::new(),
            body,
        })
    }
}

fn reference() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/postgrest-write.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn case<'a>(r: &'a Value, name: &str) -> &'a Value {
    r["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("falta o cenário {name}"))
}

fn request_json(m: &Mutation, r: &Value) -> Value {
    let req = m.request(
        &Config::new("https://abcd.exemplo.invalid", r["anon"].as_str().unwrap()),
        &Session::new(r["token"].as_str().unwrap()),
    );
    let mut headers: Vec<(String, String)> = req
        .headers
        .iter()
        .map(|(k, v)| (k.to_lowercase(), v.clone()))
        .collect();
    headers.sort();
    json!({
        "method": req.method.as_str(),
        "url": req.url,
        "headers": headers.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        "body": req.body,
    })
}

fn client_for(r: &Value, name: &str) -> (Client<Script>, Session) {
    let c = case(r, name);
    let script = Script {
        responses: RefCell::new(c["responses"].as_array().unwrap().iter().cloned().collect()),
        requests: RefCell::new(Vec::new()),
    };
    (
        Client::new(
            Config::new("https://abcd.exemplo.invalid", r["anon"].as_str().unwrap()),
            script,
        ),
        Session::new(r["token"].as_str().unwrap()),
    )
}

#[test]
fn each_function_sends_the_request_the_site_sends() {
    let r = reference();
    let cases: [(Mutation, &str); 8] = [
        (
            create_table_mutation("A mesa", "Cenário, tom,\nhorário"),
            "mesa:criar-mesa:ok",
        ),
        (
            create_table_mutation("", ""),
            "mesa:criar-mesa-sem-descricao:ok",
        ),
        (join_table_mutation("a1b2c3 "), "mesa:entrar-na-mesa:ok"),
        (
            regenerate_invite_code_mutation("00000000-0000-4000-8000-0000000000aa"),
            "mesa:regenerar-codigo:ok",
        ),
        (delete_my_account_mutation(), "mesa:excluir-minha-conta:ok"),
        (list_accounts_mutation(), "mesa:listar-contas:ok"),
        (
            delete_account_mutation("00000000-0000-4000-8000-000000000001"),
            "mesa:excluir-conta:ok",
        ),
        (
            delete_account_mutation("00000000-0000-4000-8000-000000000001"),
            "mesa:excluir-conta:nao-permitido",
        ),
    ];
    for (m, name) in cases {
        assert_eq!(
            request_json(&m, &r),
            case(&r, name)["out"]["request"],
            "{name}"
        );
    }
}

#[test]
fn the_functions_understand_what_the_server_answers() {
    let r = reference();
    // criar a mesa
    let (c, s) = client_for(&r, "mesa:criar-mesa:ok");
    let t = block_on(c.create_table(&s, "A mesa", "")).unwrap();
    assert_eq!(t.name, "A mesa");
    assert_eq!(t.invite_code, "A1B2C3");
    assert_eq!(t.game_master_id, "00000000-0000-4000-8000-000000000001");
    // entrar: código inválido e corpo que não é a mesa
    let (c, s) = client_for(&r, "mesa:entrar-na-mesa:codigo-invalido");
    let e = block_on(c.join_table(&s, "x")).unwrap_err();
    assert_eq!(
        e,
        Error::Http {
            status: 400,
            code: Some("P0001".into()),
            message: "codigo invalido".into()
        }
    );
    let (c, s) = client_for(&r, "mesa:entrar-na-mesa:corpo-lista");
    assert!(matches!(
        block_on(c.join_table(&s, "x")),
        Err(Error::Decode(_))
    ));
    // o código novo
    let (c, s) = client_for(&r, "mesa:regenerar-codigo:ok");
    assert_eq!(
        block_on(c.regenerate_invite_code(&s, "m")).unwrap(),
        "D4E5F6"
    );
    let (c, s) = client_for(&r, "mesa:regenerar-codigo:corpo-objeto");
    assert!(matches!(
        block_on(c.regenerate_invite_code(&s, "m")),
        Err(Error::Decode(_))
    ));
    let (c, s) = client_for(&r, "mesa:regenerar-codigo:nao-permitido");
    assert_eq!(
        block_on(c.regenerate_invite_code(&s, "m")).unwrap_err(),
        Error::Http {
            status: 400,
            code: Some("P0001".into()),
            message: "nao permitido".into()
        }
    );
    // as contas do admin
    let (c, s) = client_for(&r, "mesa:listar-contas:ok");
    let accounts = block_on(c.list_accounts(&s)).unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].email, "jogador@exemplo.invalid");
    assert!(!accounts[0].is_admin);
    for name in ["mesa:listar-contas:vazia", "mesa:listar-contas:sem-corpo"] {
        let (c, s) = client_for(&r, name);
        assert!(block_on(c.list_accounts(&s)).unwrap().is_empty(), "{name}");
    }
    let (c, s) = client_for(&r, "mesa:listar-contas:jwt-vencido");
    assert!(matches!(
        block_on(c.list_accounts(&s)),
        Err(Error::Http { status: 401, .. })
    ));
    // excluir
    let (c, s) = client_for(&r, "mesa:excluir-minha-conta:ok");
    assert_eq!(block_on(c.delete_my_account(&s)), Ok(()));
    let (c, s) = client_for(&r, "mesa:excluir-conta:nao-permitido");
    assert!(block_on(c.delete_account(&s, "u")).is_err());
    let (c, s) = client_for(&r, "mesa:criar-mesa:rede");
    assert!(matches!(
        block_on(c.create_table(&s, "x", "")),
        Err(Error::Transport(_))
    ));
}

#[test]
fn the_rows_read_with_the_columns_the_migrations_create() {
    let xp: CharacterXp = serde_json::from_value(json!({
        "personagem_id": "p1", "xp": 120, "definido_por": null, "atualizado_em": "2026-12-03T12:00:00+00:00"
    }))
    .unwrap();
    assert_eq!(
        (xp.character_id.as_str(), xp.xp, xp.set_by),
        ("p1", 120, None)
    );

    let a: Attachment = serde_json::from_value(json!({
        "id": "a1", "mesa_id": "m1", "personagem_id": null, "dono_id": "u1", "nome": "mapa.png",
        "storage_path": "m1/mapa.png", "bucket": "mesa", "tipo": "image/png", "categoria": "mapa",
        "visivel_jogadores": true, "visivel_para": ["u2"], "url": null, "meta": {"pinos": []},
        "ordem": 2, "criado_em": "2026-12-03T12:00:00+00:00"
    }))
    .unwrap();
    assert_eq!(a.storage_path.as_deref(), Some("m1/mapa.png"));
    assert_eq!(
        (a.bucket.as_str(), a.category.as_str(), a.visible_to.len()),
        ("mesa", "mapa", 1)
    );
    assert_eq!(a.table_id.as_deref(), Some("m1"));
    assert!(a.visible_to_players && a.url.is_none());

    // o anexo que é link: `storage_path` nulo (migracao-7.sql:11) e `url` preenchida
    let link: Attachment = serde_json::from_value(json!({
        "id": "a2", "mesa_id": null, "personagem_id": "p1", "dono_id": "u1", "nome": "ficha online",
        "storage_path": null, "bucket": "personagens", "tipo": "link", "categoria": "",
        "visivel_jogadores": false, "visivel_para": [], "url": "https://exemplo.invalid/a?b=c",
        "meta": {}, "ordem": 0, "criado_em": "2026-12-03T12:00:00+00:00"
    }))
    .unwrap();
    assert_eq!(link.storage_path, None);
    assert_eq!(link.url.as_deref(), Some("https://exemplo.invalid/a?b=c"));
    assert_eq!(link.character_id.as_deref(), Some("p1"));
    // o que o site pede de um anexo sem a coluna também lê
    let bare: Attachment =
        serde_json::from_value(json!({ "id": "a3", "storage_path": null })).unwrap();
    assert_eq!(bare.storage_path, None);

    let c: Clock = serde_json::from_value(json!({
        "id": "r1", "mesa_id": "m1", "nome": "A cheia", "segmentos": 6, "preenchidos": 2,
        "cor": "perigo", "nota": "", "visivel_jogadores": false, "ordem": 0, "criado_em": "x"
    }))
    .unwrap();
    assert_eq!((c.segments, c.filled, c.color.as_str()), (6, 2, "perigo"));

    let s: PlaySession = serde_json::from_value(json!({
        "id": "s1", "mesa_id": "m1", "numero": 3, "titulo": "", "data": "2026-12-03", "resumo": "",
        "notas": "", "ganchos": "o ferreiro", "xp": 2, "visivel_jogadores": false, "criado_em": "x"
    }))
    .unwrap();
    assert_eq!(
        (s.number, s.date.as_deref(), s.hooks.as_str()),
        (3, Some("2026-12-03"), "o ferreiro")
    );

    let n: TableNote = serde_json::from_value(json!({
        "id": "n1", "mesa_id": "m1", "titulo": "Nova nota", "corpo": "", "visivel_jogadores": false,
        "ordem": 0, "criado_em": "x"
    }))
    .unwrap();
    assert_eq!(n.title, "Nova nota");

    let k: TableCreature = serde_json::from_value(json!({
        "id": "k1", "mesa_id": "m1", "monstro_id": "goblin", "notas": "", "apelido": "Zé",
        "dados": {"pv": 9}, "grupo": "A", "visivel_jogadores": true, "ordem": 1, "criado_em": "x"
    }))
    .unwrap();
    assert_eq!(
        (
            k.creature_id.as_str(),
            k.nickname.as_str(),
            k.group.as_str()
        ),
        ("goblin", "Zé", "A")
    );

    // o site pede só algumas colunas: o resto tem valor padrão
    let only: Clock = serde_json::from_value(json!({ "id": "r2" })).unwrap();
    assert_eq!((only.segments, only.filled, only.name.as_str()), (0, 0, ""));
    let few: TableNote = serde_json::from_value(json!({ "id": "n2", "titulo": "t" })).unwrap();
    assert!(!few.visible_to_players && few.body.is_empty());
}

fn client_with(r: &Value, responses: Vec<Value>) -> (Client<Script>, Session) {
    let script = Script {
        responses: RefCell::new(responses.into_iter().collect()),
        requests: RefCell::new(Vec::new()),
    };
    (
        Client::new(
            Config::new("https://abcd.exemplo.invalid", r["anon"].as_str().unwrap()),
            script,
        ),
        Session::new(r["token"].as_str().unwrap()),
    )
}

#[test]
fn every_function_sends_one_request_even_when_the_server_refuses_or_the_network_drops() {
    let r = reference();
    let table = json!({
        "id": "m1", "nome": "A mesa", "descricao": "", "mestre_id": "u1",
        "codigo_convite": "A1B2C3", "criado_em": "2026-12-03T12:00:00+00:00"
    });
    type Call = Box<dyn Fn(&Client<Script>, &Session)>;
    let calls: Vec<(&str, Call, Value)> = vec![
        (
            "create_table",
            Box::new(|c, s| {
                let _ = block_on(c.create_table(s, "A mesa", ""));
            }),
            json!({"status": 200, "json": table}),
        ),
        (
            "join_table",
            Box::new(|c, s| {
                let _ = block_on(c.join_table(s, "A1B2C3"));
            }),
            json!({"status": 200, "json": table}),
        ),
        (
            "regenerate_invite_code",
            Box::new(|c, s| {
                let _ = block_on(c.regenerate_invite_code(s, "m1"));
            }),
            json!({"status": 200, "json": "D4E5F6"}),
        ),
        (
            "delete_my_account",
            Box::new(|c, s| {
                let _ = block_on(c.delete_my_account(s));
            }),
            json!({"status": 204, "text": ""}),
        ),
        (
            "list_accounts",
            Box::new(|c, s| {
                let _ = block_on(c.list_accounts(s));
            }),
            json!({"status": 200, "json": []}),
        ),
        (
            "delete_account",
            Box::new(|c, s| {
                let _ = block_on(c.delete_account(s, "u1"));
            }),
            json!({"status": 204, "text": ""}),
        ),
    ];
    let denied = json!({"status": 400, "json": {
        "code": "P0001", "details": null, "hint": null, "message": "nao permitido"
    }});
    let jwt = json!({"status": 401, "json": {
        "code": "PGRST301", "details": null, "hint": null, "message": "JWT expired"
    }});
    let down = json!({"status": 500, "text": "<html>erro</html>"});
    let network = json!({"network": true});
    for (name, call, ok) in &calls {
        for (what, response) in [
            ("sucesso", ok.clone()),
            ("recusa do banco", denied.clone()),
            ("JWT vencido", jwt.clone()),
            ("servidor fora", down.clone()),
            ("rede caída", network.clone()),
        ] {
            let (c, s) = client_with(&r, vec![response]);
            call(&c, &s);
            let sent = c.transport().requests.borrow();
            assert_eq!(sent.len(), 1, "{name}, {what}: a chamada não se repete");
            assert_eq!(sent[0].method.as_str(), "POST", "{name}, {what}");
        }
    }
}
