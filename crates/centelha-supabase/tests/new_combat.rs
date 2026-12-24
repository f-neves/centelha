//! Abrir um combate (tarefa 145, F6c), com o cliente de verdade e respostas de mentira: o mapa que a mesa já guarda se usa de
//! novo, a função recebe o pedido certo, e cada resposta vira uma frase que diz se o combate pode ter aberto.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    Client, Config, Error, Method, NotOpened, Request, Response, Session, Transport,
};
use serde_json::{Value, json};

const TEXT: &str = r#"{"version":4,  "nome":"Sala"}"#;

#[derive(Default)]
struct Net {
    replies: RefCell<VecDeque<Option<(u16, String)>>>,
    asked: RefCell<Vec<Request>>,
}

impl Transport for &Net {
    fn send(&self, r: Request) -> impl Future<Output = Result<Response, Error>> {
        self.asked.borrow_mut().push(r);
        let out = match self.replies.borrow_mut().pop_front().flatten() {
            Some((status, body)) => Ok(Response {
                status,
                headers: Vec::new(),
                body,
            }),
            None => Err(Error::transport("Failed to fetch")),
        };
        async move { out }
    }
    async fn sleep(&self, _: f64) {}
}

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

/// Abre com as respostas dadas (nada: a rede caiu) e devolve o resultado e os pedidos.
fn open(replies: &[Option<(u16, Value)>]) -> (Result<String, NotOpened>, Vec<Request>) {
    let net = Net::default();
    for r in replies {
        net.replies
            .borrow_mut()
            .push_back(r.as_ref().map(|(s, v)| (*s, v.to_string())));
    }
    let client = Client::new(Config::new("https://abc.supabase.co", "anon"), &net);
    let got = block_on(client.new_combat(&Session::new("tok"), "u1", "m1", "Sala", TEXT));
    drop(client);
    (got, net.asked.into_inner())
}

fn opened() -> Option<(u16, Value)> {
    Some((201, json!({ "combate": "c1", "seq": 0, "hash": "0" })))
}

#[test]
fn a_new_map_is_stored_and_the_combat_opens_on_it() {
    // o mapa de mesmo nome e outro texto não serve
    let (got, asked) = open(&[
        Some((200, json!([{ "id": "velho", "texto": "{}" }]))),
        Some((201, json!({ "id": "p1" }))),
        opened(),
    ]);
    assert_eq!(got.unwrap(), "c1");
    assert_eq!(asked.len(), 3);
    // só os mapas desta mesa, com este nome: o de outra mesa abriria o combate no mapa dela, ou seria recusado
    let filters = asked[0].url.split_once('?').unwrap().1;
    assert_eq!(asked[0].method, Method::Get);
    for want in ["mesa_id=eq.m1", "nome=eq.Sala"] {
        assert!(filters.split('&').any(|f| f == want), "{filters}");
    }
    let body: Value = serde_json::from_str(asked[1].body.as_deref().unwrap()).unwrap();
    assert_eq!(
        body,
        json!({ "mesa_id": "m1", "nome": "Sala", "texto": TEXT, "criado_por": "u1" })
    );
    assert_eq!(asked[2].method, Method::Post);
    assert_eq!(
        asked[2].url,
        "https://abc.supabase.co/functions/v1/mesa-intencao?acao=novo_combate&mesa=m1&mapa=p1&sistema=pgr"
    );
    assert!(asked[2].body.is_none());
    assert!(
        asked[2]
            .headers
            .contains(&("Authorization".to_owned(), "Bearer tok".to_owned()))
    );
}

#[test]
fn the_map_already_there_is_used_again() {
    let (got, asked) = open(&[
        Some((
            200,
            json!([{ "id": "velho", "texto": "{}" }, { "id": "p7", "texto": TEXT }]),
        )),
        opened(),
    ]);
    assert_eq!(got.unwrap(), "c1");
    assert_eq!(asked.len(), 2);
    assert!(asked[1].url.contains("&mapa=p7&"));
}

#[test]
fn each_failure_says_whether_the_combat_may_exist() {
    let there = || Some((200, json!([{ "id": "p7", "texto": TEXT }])));
    let fail = |replies: &[Option<(u16, Value)>]| open(replies).0.unwrap_err();
    // a rede que cai antes da função: nada abriu
    let before = fail(&[]);
    assert!(!before.maybe && before.text.starts_with("Sem conexão"));
    let maps = fail(&[
        Some((200, json!([]))),
        Some((413, json!({ "code": "PT413", "message": "mapas_demais" }))),
    ]);
    assert!(!maps.maybe && maps.text.contains("máximo de mapas"));
    // o mapa que entrou sem `id` não abre nada, e a função nem é chamada
    let (no_id, asked) = open(&[Some((200, json!([]))), Some((201, json!({}))), opened()]);
    assert!(!no_id.unwrap_err().maybe);
    assert_eq!(asked.len(), 2);
    // com o pedido na função, a queda e a falha dela deixam a dúvida
    assert!(fail(&[there(), None]).maybe);
    assert!(fail(&[there(), Some((500, json!({ "erro": "erro_interno" })))]).maybe);
    assert!(fail(&[there(), Some((201, json!({ "seq": 0 })))]).maybe);
    // a recusa é certa, com a frase do motor quando há
    let engine = fail(&[
        there(),
        Some((
            200,
            json!({ "recusa": "mapa", "frase": "O mapa não vale." }),
        )),
    ]);
    assert_eq!(engine.text, "O combate não abriu. O mapa não vale.");
    for (status, code, says) in [
        (413, "combates_demais", "contando os encerrados"),
        (422, "outra_coisa", "não aceitou abrir"),
        (404, "mapa_inexistente", "Só o Mestre"),
        (401, "jwt_invalido", "sessão"),
    ] {
        let e = fail(&[there(), Some((status, json!({ "erro": code })))]);
        assert!(!e.maybe && e.text.contains(says), "{status}: {e:?}");
    }
}
