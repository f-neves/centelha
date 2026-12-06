//! O Grupo da mesa: as cinco funções de vaga e as escritas do mestre. Cada
//! cenário `grupo:*` do tests/parity/postgrest-write.json vem do `postgrest-js`
//! 2.112.3 (pedido e resposta); aqui o pedido tem de sair igual e a resposta
//! tem de ser entendida do mesmo jeito. Sem rede.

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
    Client, Config, Error, MemberRole, Mutation, Request, Response, Session, Transport,
    assign_sheet_mutation, claim_sheet_mutation, create_slot_mutation, delete_character_mutation,
    regenerate_slot_code_mutation, release_sheet_mutation, remove_member_mutation,
    set_member_role_mutation, set_record_strikes_mutation, set_reveal_mutation,
    set_starting_xp_mutation,
};
use serde_json::{Value, json};

const MID: &str = "00000000-0000-4000-8000-0000000000aa";
const PID: &str = "00000000-0000-4000-8000-000000000031";
const UID: &str = "00000000-0000-4000-8000-000000000001";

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

fn group_cases(r: &Value) -> Vec<&Value> {
    r["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["name"].as_str().unwrap().starts_with("grupo:"))
        .collect()
}

fn case<'a>(r: &'a Value, name: &str) -> &'a Value {
    group_cases(r)
        .into_iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("falta o cenário {name}"))
}

fn config(r: &Value) -> Config {
    Config::new("https://abcd.exemplo.invalid", r["anon"].as_str().unwrap())
}

fn session(r: &Value) -> Session {
    Session::new(r["token"].as_str().unwrap())
}

fn request_json(m: &Mutation, r: &Value) -> Value {
    let req = m.request(&config(r), &session(r));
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

/// O cliente com as respostas do cenário.
fn client_for(r: &Value, name: &str) -> Client<Script> {
    let c = case(r, name);
    let script = Script {
        responses: RefCell::new(c["responses"].as_array().unwrap().iter().cloned().collect()),
        requests: RefCell::new(Vec::new()),
    };
    Client::new(config(r), script)
}

/// A mutação de cada cenário, pelo nome do meio (`grupo:<função>:<resposta>`).
fn mutation_of(function: &str) -> Mutation {
    match function {
        "criar-vaga" => create_slot_mutation(MID, "Kael", "Ladino", "Guerreiro"),
        "criar-vaga-vazia" => create_slot_mutation(MID, "", "", "Vaga"),
        "atribuir-ficha" => assign_sheet_mutation(PID, UID),
        "liberar-ficha" => release_sheet_mutation(PID, "Vaga"),
        "liberar-ficha-com-rotulo" => release_sheet_mutation(PID, "Arqueira de Ç\"\\\n"),
        "reivindicar-ficha" => claim_sheet_mutation("A1B2C3"),
        "reivindicar-ficha-minuscula" => claim_sheet_mutation("a1b2c3 "),
        "regerar-codigo-vaga" => regenerate_slot_code_mutation(PID),
        "gravar-lances-ligar" => set_record_strikes_mutation(MID, true),
        "gravar-lances-desligar" => set_record_strikes_mutation(MID, false),
        "xp-inicial" => set_starting_xp_mutation(MID, 10.0),
        "xp-inicial-zero" => set_starting_xp_mutation(MID, 0.0),
        "xp-inicial-fracao" => set_starting_xp_mutation(MID, 1.5),
        "revelar" => set_reveal_mutation(
            MID,
            &json!({ "vida": "estado", "ficha": "fisico", "energiaColegas": true }),
        ),
        "revelar-vazio" => set_reveal_mutation(MID, &json!({})),
        "membro-promover" => set_member_role_mutation(MID, UID, MemberRole::GameMaster),
        "membro-rebaixar" => set_member_role_mutation(MID, UID, MemberRole::Player),
        "membro-tirar" => remove_member_mutation(MID, UID),
        "ficha-excluir" => delete_character_mutation(PID),
        other => panic!("cenário sem mutação: {other}"),
    }
}

fn function_of(name: &str) -> &str {
    name.split(':').nth(1).unwrap()
}

#[test]
fn every_call_sends_the_request_the_site_sends_and_reads_the_answer_the_same_way() {
    let r = reference();
    let cases = group_cases(&r);
    assert!(cases.len() >= 100, "só {} cenários do Grupo", cases.len());
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let m = mutation_of(function_of(name));
        assert_eq!(request_json(&m, &r), c["out"]["request"], "{name}");

        let client = client_for(&r, name);
        let got = block_on(client.write(&session(&r), &m));
        // um pedido só, sem nova tentativa
        assert_eq!(client.transport().requests.borrow().len(), 1, "{name}");
        let want = &c["out"]["result"];
        match (&got, &want["error"]) {
            (Ok(w), Value::Null) => {
                assert_eq!(
                    u64::from(w.status),
                    want["status"].as_u64().unwrap(),
                    "{name}"
                );
                assert_eq!(w.data, want["data"], "{name}");
            }
            (Err(Error::Transport(_)), e) if e["transport"] == json!(true) => {}
            (
                Err(Error::Http {
                    status,
                    code,
                    message,
                }),
                e,
            ) if e["transport"] == json!(false) => {
                assert_eq!(
                    u64::from(*status),
                    want["status"].as_u64().unwrap(),
                    "{name}"
                );
                assert_eq!(message, e["message"].as_str().unwrap(), "{name}");
                assert_eq!(code.as_deref(), e["code"].as_str(), "{name}");
            }
            _ => panic!("{name}: o Rust deu {got:?}, o postgrest-js deu {want}"),
        }
    }
}

fn denied(message: &str) -> Error {
    Error::Http {
        status: 400,
        code: Some("P0001".into()),
        message: message.into(),
    }
}

#[test]
fn the_slot_functions_return_what_the_database_returns() {
    let r = reference();
    let s = session(&r);

    // criar_vaga devolve a ficha com o código
    let c = client_for(&r, "grupo:criar-vaga:ok");
    let slot = block_on(c.create_slot(&s, MID, "Kael", "Ladino", "Guerreiro")).unwrap();
    assert_eq!(slot.id, PID);
    assert_eq!(slot.owner_id, UID);
    assert_eq!(slot.slot.as_deref(), Some("Guerreiro"));
    assert_eq!(slot.slot_code.as_deref(), Some("A1B2C3"));
    let c = client_for(&r, "grupo:criar-vaga:corpo-lista");
    assert!(matches!(
        block_on(c.create_slot(&s, MID, "Kael", "Ladino", "Guerreiro")),
        Err(Error::Decode(_))
    ));
    let c = client_for(&r, "grupo:criar-vaga:nao-permitido");
    assert_eq!(
        block_on(c.create_slot(&s, MID, "x", "", "Vaga")).unwrap_err(),
        denied("nao permitido")
    );

    // atribuir_ficha não devolve nada (204 e o `null` de texto valem)
    for name in [
        "grupo:atribuir-ficha:ok-sem-corpo",
        "grupo:atribuir-ficha:ok-null",
    ] {
        let c = client_for(&r, name);
        assert_eq!(block_on(c.assign_sheet(&s, PID, UID)), Ok(()), "{name}");
    }
    let c = client_for(&r, "grupo:atribuir-ficha:fora-da-mesa");
    assert_eq!(
        block_on(c.assign_sheet(&s, PID, UID)).unwrap_err(),
        denied("essa pessoa nao esta na mesa")
    );

    // liberar_ficha e regerar_codigo_vaga devolvem o código novo
    let c = client_for(&r, "grupo:liberar-ficha:ok");
    assert_eq!(
        block_on(c.release_sheet(&s, PID, "Vaga")).unwrap(),
        "D4E5F6"
    );
    let c = client_for(&r, "grupo:liberar-ficha:corpo-objeto");
    assert!(matches!(
        block_on(c.release_sheet(&s, PID, "Vaga")),
        Err(Error::Decode(_))
    ));
    let c = client_for(&r, "grupo:regerar-codigo-vaga:ok");
    assert_eq!(block_on(c.regenerate_slot_code(&s, PID)).unwrap(), "D4E5F6");
    let c = client_for(&r, "grupo:regerar-codigo-vaga:nao-e-vaga");
    assert_eq!(
        block_on(c.regenerate_slot_code(&s, PID)).unwrap_err(),
        denied("essa ficha nao e uma vaga")
    );

    // reivindicar_ficha devolve o id da ficha
    let c = client_for(&r, "grupo:reivindicar-ficha:ok");
    assert_eq!(block_on(c.claim_sheet(&s, "A1B2C3")).unwrap(), PID);
    for (name, message) in [
        (
            "grupo:reivindicar-ficha:codigo-invalido",
            "codigo invalido ou ficha ja assumida",
        ),
        (
            "grupo:reivindicar-ficha:fora-da-mesa",
            "entre na mesa antes de assumir a ficha",
        ),
        ("grupo:reivindicar-ficha:nao-autenticado", "nao autenticado"),
    ] {
        let c = client_for(&r, name);
        assert_eq!(
            block_on(c.claim_sheet(&s, "A1B2C3")).unwrap_err(),
            denied(message),
            "{name}"
        );
    }
    let c = client_for(&r, "grupo:reivindicar-ficha:corpo-nulo");
    assert!(matches!(
        block_on(c.claim_sheet(&s, "A1B2C3")),
        Err(Error::Decode(_))
    ));
}

#[test]
fn every_function_fails_the_same_way_with_an_expired_token_a_server_down_or_no_network() {
    let r = reference();
    let s = session(&r);
    for function in [
        "criar-vaga",
        "atribuir-ficha",
        "liberar-ficha",
        "reivindicar-ficha",
        "regerar-codigo-vaga",
        "gravar-lances-ligar",
        "xp-inicial",
        "revelar",
        "membro-promover",
        "membro-tirar",
        "ficha-excluir",
    ] {
        let run = |name: &str| -> Result<(), Error> {
            let c = client_for(&r, name);
            let out = match function {
                "criar-vaga" => {
                    block_on(c.create_slot(&s, MID, "Kael", "Ladino", "Guerreiro")).map(|_| ())
                }
                "atribuir-ficha" => block_on(c.assign_sheet(&s, PID, UID)),
                "liberar-ficha" => block_on(c.release_sheet(&s, PID, "Vaga")).map(|_| ()),
                "reivindicar-ficha" => block_on(c.claim_sheet(&s, "A1B2C3")).map(|_| ()),
                "regerar-codigo-vaga" => block_on(c.regenerate_slot_code(&s, PID)).map(|_| ()),
                "gravar-lances-ligar" => block_on(c.set_record_strikes(&s, MID, true)),
                "xp-inicial" => block_on(c.set_starting_xp(&s, MID, 10.0)),
                "revelar" => block_on(c.set_reveal(
                    &s,
                    MID,
                    &json!({ "vida": "estado", "ficha": "fisico", "energiaColegas": true }),
                )),
                "membro-promover" => {
                    block_on(c.set_member_role(&s, MID, UID, MemberRole::GameMaster))
                }
                "membro-tirar" => block_on(c.remove_member(&s, MID, UID)),
                "ficha-excluir" => block_on(c.delete_character(&s, PID)).map(|_| ()),
                other => panic!("função sem chamada: {other}"),
            };
            assert_eq!(
                c.transport().requests.borrow().len(),
                1,
                "{name}: sem nova tentativa"
            );
            out
        };
        let name = |reply: &str| format!("grupo:{function}:{reply}");
        assert!(
            matches!(run(&name("jwt-vencido")), Err(Error::Http { status: 401, code: Some(c), .. }) if c == "PGRST301"),
            "{function}: JWT vencido"
        );
        assert!(
            matches!(run(&name("servidor-500")), Err(Error::Http { status: 500, code: None, message }) if message == "<html>erro</html>"),
            "{function}: servidor fora"
        );
        assert_eq!(
            run(&name("rede")).unwrap_err(),
            Error::Transport("Failed to fetch".into()),
            "{function}: rede caída"
        );
    }
}

#[test]
fn the_writes_on_the_tables_say_what_the_database_did() {
    let r = reference();
    let s = session(&r);
    // a policy que esconde a linha não dá erro: a escrita volta Ok e nada muda
    type Run<'a> = Box<dyn Fn(&Client<Script>) -> Result<(), Error> + 'a>;
    let hidden: Vec<(&str, Run<'_>)> = vec![
        (
            "grupo:gravar-lances-ligar:policy-esconde",
            Box::new(|c| block_on(c.set_record_strikes(&s, MID, true))),
        ),
        (
            "grupo:xp-inicial:policy-esconde",
            Box::new(|c| block_on(c.set_starting_xp(&s, MID, 10.0))),
        ),
        (
            "grupo:membro-rebaixar:policy-esconde",
            Box::new(|c| block_on(c.set_member_role(&s, MID, UID, MemberRole::Player))),
        ),
        (
            "grupo:membro-tirar:policy-esconde",
            Box::new(|c| block_on(c.remove_member(&s, MID, UID))),
        ),
    ];
    for (name, run) in hidden {
        let c = client_for(&r, name);
        assert_eq!(run(&c), Ok(()), "{name}");
    }
    // o RLS recusa (403) e o banco anterior à migração não tem a coluna (PGRST204)
    let c = client_for(&r, "grupo:revelar:recusado");
    assert!(matches!(
        block_on(c.set_reveal(&s, MID, &json!({}))),
        Err(Error::Http { status: 403, .. })
    ));
    let c = client_for(&r, "grupo:gravar-lances-ligar:coluna-nao-existe");
    let e = block_on(c.set_record_strikes(&s, MID, true)).unwrap_err();
    assert!(
        matches!(&e, Error::Http { status: 400, code: Some(c), message } if c == "PGRST204" && message.contains("gravar_lances"))
    );
    let c = client_for(&r, "grupo:xp-inicial-fracao:inteiro-invalido");
    assert!(matches!(
        block_on(c.set_starting_xp(&s, MID, 1.5)),
        Err(Error::Http { status: 400, .. })
    ));
    // excluir a ficha: diz se apagou alguma
    let c = client_for(&r, "grupo:ficha-excluir:ok");
    assert_eq!(block_on(c.delete_character(&s, PID)), Ok(true));
    let c = client_for(&r, "grupo:ficha-excluir:policy-esconde");
    assert_eq!(block_on(c.delete_character(&s, PID)), Ok(false));
}

#[test]
fn the_member_role_is_the_text_of_the_column() {
    assert_eq!(MemberRole::GameMaster.as_str(), "mestre");
    assert_eq!(MemberRole::Player.as_str(), "jogador");
}
