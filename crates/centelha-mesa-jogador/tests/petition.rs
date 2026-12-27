//! "Outra coisa…" contra o servidor de mentira: o que sai em cada gesto, e o que cada resposta quer dizer.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod server;

use centelha_grid_view::petition::Gesture;
use centelha_mesa_jogador::petition::petition;
use centelha_mesa_rede::session::{NO_CONNECTION, SESSION_OVER};
use serde_json::{Value, json};
use server::{COMBAT, Reply, Server, URL, block_on, session};

const ID: &str = "00000000-0000-4000-8000-0000000001d1";

fn send(gesture: &Gesture, replies: &[Reply]) -> (Result<String, String>, Server) {
    let s = Server::default();
    s.replies.borrow_mut().extend(replies.iter().cloned());
    let out = block_on(petition(&session(&s, true), gesture));
    (out, s)
}

fn confirm() -> Gesture {
    Gesture::Confirm {
        id: ID.to_owned(),
        offer: 3,
    }
}

#[test]
fn each_gesture_goes_to_its_place_with_exactly_its_fields() {
    let ask = Gesture::Ask {
        id: ID.to_owned(),
        piece: 2,
        at: (560, -20),
        text: "subo na \"mesa\"\n<b>".to_owned(),
    };
    let cancel = Gesture::Cancel { id: ID.to_owned() };
    let act = format!("{URL}/functions/v1/mesa-intencao?acao=");
    let of = format!("combate={COMBAT}&id={ID}");
    for (gesture, url, body) in [
        (
            Gesture::Read,
            format!("{URL}/rest/v1/rpc/grid_pedidos"),
            Some(json!({ "p_combate": COMBAT })),
        ),
        (
            ask,
            format!("{act}pedir&{of}"),
            Some(json!({ "peca": 2, "ponto": [560, -20], "texto": "subo na \"mesa\"\n<b>" })),
        ),
        (confirm(), format!("{act}confirmar&{of}&proposta=3"), None),
        (
            cancel,
            format!("{URL}/rest/v1/rpc/grid_cancelar_pedido"),
            Some(json!({ "p_combate": COMBAT, "p_id": ID })),
        ),
    ] {
        let (out, s) = send(&gesture, &[Some((200, "[]".to_owned()))]);
        assert_eq!(out.as_deref(), Ok("[]"));
        let asked = s.asked.borrow();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].url, url);
        let sent = asked[0].body.as_deref();
        let sent = sent.map(|b| serde_json::from_str::<Value>(b).unwrap());
        assert_eq!(sent, body);
    }
}

#[test]
fn each_error_has_its_phrase_and_only_the_passing_ones_go_again() {
    let own = r#"{"erro":"pedido_invalido","frase":"O texto está vazio."}"#;
    for (status, body, want, times) in [
        (400, own, "O texto está vazio", 1),
        (
            400,
            r#"{"erro":"acao_desconhecida"}"#,
            "a mesa ainda não recebe pedidos",
            1,
        ),
        (401, "{}", SESSION_OVER, 1),
        (
            404,
            r#"{"erro":"pedido_inexistente"}"#,
            "este pedido não existe mais",
            1,
        ),
        (
            500,
            r#"{"code":"P0002","message":"pedido_inexistente"}"#,
            "este pedido não existe mais",
            1,
        ),
        (
            409,
            r#"{"erro":"combate_encerrado"}"#,
            "o Mestre encerrou este combate",
            1,
        ),
        (
            409,
            r#"{"erro":"fila_ocupada"}"#,
            "a mesa está ocupada, tente de novo",
            2,
        ),
        (
            429,
            r#"{"erro":"muitos_pedidos"}"#,
            "foram pedidos demais: espere um instante e tente de novo",
            1,
        ),
        (503, "", "o servidor não respondeu", 2),
    ] {
        let reply = Some((status, body.to_owned()));
        let (out, s) = send(&confirm(), &[reply.clone(), reply]);
        assert_eq!(out, Err(want.to_owned()), "{status} {body}");
        assert_eq!(s.asked.borrow().len(), times, "{status} {body}");
    }
}

#[test]
fn the_lost_gesture_goes_again_with_the_same_id() {
    let (out, s) = send(&confirm(), &[None, Some((200, "{}".to_owned()))]);
    assert_eq!(out.as_deref(), Ok("{}"));
    let asked = s.asked.borrow();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0].url, asked[1].url);
    let (out, _) = send(&confirm(), &[None, None]);
    assert_eq!(out, Err(NO_CONNECTION.to_owned()));
}
