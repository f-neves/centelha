//! Os desenhos de mapa da mesa (ADR 0023), com o cliente de verdade e respostas de mentira: cada pedido leva os argumentos que o
//! banco nomeia, e cada resposta vira o que a tela distingue.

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
    Client, Config, DrawingError, DrawingFault, DrawingSaved, Error, Request, Response, Session,
    Transport, drawing_name,
};
use serde_json::{Value, json};

/// O texto volta byte a byte: os espaços e a ordem também.
const TEXT: &str = "{\"desenho\":1,  \"nome\":\"Sala à \\\"vista\\\"\"}";
const WHEN: &str = "2027-01-01T08:00:00+00:00";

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

/// Roda um pedido com as respostas dadas (nada: a rede caiu); devolve o resultado e, de cada pedido, a função e o corpo.
fn run<R>(
    replies: &[Option<(u16, Value)>],
    ask: impl AsyncFnOnce(&Client<&Net>, &Session) -> R,
) -> (R, Vec<(String, Value)>) {
    let net = Net::default();
    for r in replies {
        let r = r.as_ref().map(|(s, v)| {
            let body = if v.is_null() {
                String::new()
            } else {
                v.to_string()
            };
            (*s, body)
        });
        net.replies.borrow_mut().push_back(r);
    }
    let client = Client::new(Config::new("https://abc.supabase.co", "anon"), &net);
    let got = block_on(ask(&client, &Session::new("tok")));
    drop(client);
    let asked = net.asked.into_inner().into_iter().map(|r| {
        let name = r.url.rsplit('/').next().unwrap().to_owned();
        let body = r
            .body
            .map_or(Value::Null, |b| serde_json::from_str(&b).unwrap());
        (name, body)
    });
    (got, asked.collect())
}

fn row(version: i64) -> Value {
    json!({ "id": "d1", "nome": "Ponte", "versao": version, "criado_em": WHEN, "mudado_em": WHEN, "tamanho": 42 })
}

fn refusal(status: u16, code: &str, message: &str) -> Option<(u16, Value)> {
    Some((
        status,
        json!({ "code": code, "message": message, "details": null, "hint": null }),
    ))
}

#[test]
fn each_request_carries_the_arguments_the_bank_names() {
    let (list, asked) = run(&[Some((200, json!([row(3)])))], async |c, s| {
        c.table_drawings(s, "m1").await.unwrap()
    });
    assert_eq!(
        asked,
        [(
            "grid_desenhos_da_mesa".to_owned(),
            json!({ "p_mesa": "m1" })
        )]
    );
    assert_eq!(
        (list[0].name.as_str(), list[0].version, list[0].size),
        ("Ponte", 3, 42)
    );

    let mut whole = row(3);
    whole["mesa"] = json!("m1");
    whole["texto"] = json!(TEXT);
    let (one, asked) = run(&[Some((200, whole))], async |c, s| {
        c.read_drawing(s, "d1").await.unwrap()
    });
    assert_eq!(
        asked,
        [("grid_ler_desenho".to_owned(), json!({ "p_desenho": "d1" }))]
    );
    assert_eq!(
        (one.text.as_str(), one.table_id.as_str(), &one.row),
        (TEXT, "m1", &list[0])
    );

    let (made, asked) = run(&[Some((200, row(1)))], async |c, s| {
        c.create_drawing(s, "m1", "d1", "Ponte", TEXT)
            .await
            .unwrap()
    });
    let args = json!({ "p_mesa": "m1", "p_id": "d1", "p_nome": "Ponte", "p_texto": TEXT });
    assert_eq!(asked, [("grid_criar_desenho".to_owned(), args)]);
    assert_eq!(made.version, 1);

    let ((), asked) = run(
        &[Some((204, Value::Null)), Some((204, Value::Null))],
        async |c, s| {
            c.rename_drawing(s, "d1", "Torre").await.unwrap();
            c.delete_drawing(s, "d1").await.unwrap();
        },
    );
    assert_eq!(
        asked,
        [
            (
                "grid_renomear_desenho".to_owned(),
                json!({ "p_desenho": "d1", "p_nome": "Torre" })
            ),
            (
                "grid_apagar_desenho".to_owned(),
                json!({ "p_desenho": "d1" })
            ),
        ]
    );
}

#[test]
fn saving_says_whether_it_is_there_or_another_tab_came_first() {
    let save = |answer: Value| {
        run(&[Some((200, answer))], async |c, s| {
            c.save_drawing(s, "d1", 3, TEXT).await
        })
    };
    let changed = WHEN.to_owned();
    let (ok, asked) = save(json!({ "ok": true, "versao": 4, "mudado_em": WHEN }));
    let args = json!({ "p_desenho": "d1", "p_versao": 3, "p_texto": TEXT });
    assert_eq!(asked, [("grid_salvar_desenho".to_owned(), args)]);
    assert_eq!(
        ok.unwrap(),
        DrawingSaved::Saved {
            version: 4,
            changed: changed.clone()
        }
    );
    let old =
        save(json!({ "ok": false, "recusa": "versao_velha", "versao": 9, "mudado_em": WHEN })).0;
    assert_eq!(
        old.unwrap(),
        DrawingSaved::Stale {
            version: 9,
            changed
        }
    );
    // a recusa que não se conhece não passa por salvo nem por versão velha
    let other = save(json!({ "ok": false, "recusa": "outra", "versao": 9, "mudado_em": WHEN })).0;
    assert_eq!(
        DrawingError::from(&other.unwrap_err()).fault,
        DrawingFault::Refused
    );
    // cortada no caminho: pode ter gravado
    let cut = save(json!({ "ok": true })).0;
    assert_eq!(
        DrawingError::from(&cut.unwrap_err()).fault,
        DrawingFault::Unsure
    );
}

#[test]
fn each_refusal_is_told_apart() {
    use DrawingFault as F;
    let fault = |reply| {
        let (r, _) = run(&[reply], async |c, s| {
            c.create_drawing(s, "m1", "d1", "Ponte", TEXT).await
        });
        let e = DrawingError::from(&r.unwrap_err());
        assert!(e.text.len() > 20 && !e.text.contains('_'), "{e:?}");
        e.fault
    };
    for (status, code, message, want) in [
        (500, "P0002", "mesa_inexistente", F::NotMaster),
        (500, "P0002", "desenho_inexistente", F::Gone),
        (413, "PT413", "desenho_grande", F::TooBig),
        (413, "PT413", "desenhos_demais", F::Full),
        (409, "PT409", "id_recusado", F::IdTaken),
        (400, "23514", "new row violates check", F::BadName),
        (404, "PGRST202", "Could not find the function", F::NotYet),
        (401, "PGRST301", "JWT expired", F::Refused),
    ] {
        assert_eq!(fault(refusal(status, code, message)), want, "{message}");
    }
    assert_eq!(fault(None), F::Unsure);
    for (status, code, message) in [(503, "PGRST002", "sem banco"), (500, "XX000", "caiu")] {
        assert_eq!(fault(refusal(status, code, message)), F::Unsure, "{code}");
    }
}

#[test]
fn a_combat_opens_on_the_copy_the_bank_keeps() {
    let opened = || Some((201, json!({ "combate": "c1", "seq": 0, "hash": "0" })));
    let open = |replies: &[Option<(u16, Value)>]| {
        run(replies, async |c, s| {
            c.new_drawn_combat(s, "m1", "Emboscada", TEXT).await
        })
    };
    let (got, asked) = open(&[Some((200, json!("p7"))), opened()]);
    assert_eq!(got.unwrap(), "c1");
    let args = json!({ "p_mesa": "m1", "p_nome": "Emboscada", "p_texto": TEXT });
    assert_eq!(asked[0], ("grid_guardar_mapa".to_owned(), args));
    // à função vai só o id do mapa
    assert_eq!(
        asked[1].0,
        "mesa-intencao?acao=novo_combate&mesa=m1&mapa=p7&sistema=pgr"
    );
    assert_eq!(asked[1].1, Value::Null);

    // sem a cópia, nada abriu, e a função nem é chamada
    for (reply, says) in [
        (refusal(413, "PT413", "mapas_demais"), "máximo de mapas"),
        (refusal(413, "PT413", "mapas_sem_espaco"), "espaço"),
        (refusal(413, "PT413", "mapa_grande"), "grande demais"),
        (refusal(500, "P0002", "mesa_inexistente"), "Só o Mestre"),
        (refusal(404, "PGRST202", "x"), "ainda não estão ligados"),
        (refusal(500, "XX000", "caiu"), "O servidor falhou"),
        (None, "Sem conexão"),
        (Some((200, json!(null))), "incompleta"),
    ] {
        let (e, asked) = open(&[reply, opened()]);
        let e = e.unwrap_err();
        assert!(!e.maybe && e.text.contains(says), "{e:?}");
        assert_eq!(asked.len(), 1, "{says}");
    }
    // com o pedido na função, a queda deixa a dúvida
    assert!(open(&[Some((200, json!("p7"))), None]).0.unwrap_err().maybe);
}

#[test]
fn a_name_is_checked_as_the_bank_does() {
    assert_eq!(drawing_name("  A ponte "), Some("A ponte"));
    let long = "é".repeat(120);
    assert_eq!(drawing_name(&long), Some(long.as_str()));
    for bad in ["", "   ", "a\nb", "a\u{7}", &"é".repeat(121)] {
        assert_eq!(drawing_name(bad), None, "{bad:?}");
    }
}
