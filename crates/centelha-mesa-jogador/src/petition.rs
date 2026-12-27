//! "Outra coisa…" (CONTRACTS, "O pedido de outra coisa"): o que a tela pede vira um pedido à função ou ao banco, e a resposta
//! volta como texto, para a tela ler. Repetir com o mesmo id não faz nada duas vezes.

use centelha_grid_view::petition::{Gesture, ask_body};
use centelha_mesa_rede::endpoint::{Endpoint, rpc};
use centelha_mesa_rede::session::{Answer, SESSION_OVER, Session};
use centelha_supabase::{Method, Request, Response, SessionStorage, Transport};
use serde_json::{Value, json};

/// O pedido de cada gesto.
#[must_use]
pub fn petition_request(ep: &Endpoint, token: &str, combat: &str, gesture: &Gesture) -> Request {
    let post = |query: String, body: Option<String>| Request {
        method: Method::Post,
        url: format!("{}/functions/v1/mesa-intencao?{query}", ep.url()),
        headers: ep.headers(token, body.as_ref().map(|_| "application/json")),
        body,
        bytes: None,
    };
    match gesture {
        Gesture::Read => rpc(ep, token, "grid_pedidos", &json!({ "p_combate": combat })),
        Gesture::Ask {
            id,
            piece,
            at,
            text,
        } => post(
            format!("acao=pedir&combate={combat}&id={id}"),
            Some(ask_body(*piece, *at, text)),
        ),
        Gesture::Confirm { id, offer } => post(
            format!("acao=confirmar&combate={combat}&id={id}&proposta={offer}"),
            None,
        ),
        Gesture::Cancel { id } => rpc(
            ep,
            token,
            "grid_cancelar_pedido",
            &json!({ "p_combate": combat, "p_id": id }),
        ),
    }
}

/// O corpo de uma resposta que serve, ou a frase do que impediu, sem ponto final.
#[must_use]
pub fn read_petition(r: &Response) -> Answer {
    if r.status == 200 {
        return Answer::Body(r.body.clone());
    }
    let body = serde_json::from_str::<Value>(&r.body).unwrap_or(Value::Null);
    let of = |k: &str| body[k].as_str().unwrap_or_default();
    let fail = |t: &str| Answer::fail(t, false, false);
    // a função diz o erro em `erro`; o banco, em `message`
    match (r.status, of("erro"), of("message")) {
        (401, ..) => fail(SESSION_OVER),
        (_, "pedido_inexistente", _) | (_, _, "pedido_inexistente") => {
            fail("este pedido não existe mais")
        }
        (404, ..) | (_, _, "combate_inexistente") => {
            fail("este combate não existe, ou você não está na mesa dele")
        }
        (409, "combate_encerrado", _) => fail("o Mestre encerrou este combate"),
        (409, ..) => Answer::fail("a mesa está ocupada, tente de novo", true, false),
        (413, ..) => fail("o texto é grande demais"),
        (429, ..) => fail("foram pedidos demais: espere um instante e tente de novo"),
        (400, "acao_desconhecida", _) => fail("a mesa ainda não recebe pedidos"),
        (400, "pedido_invalido", _) if !of("frase").is_empty() => {
            fail(of("frase").trim_end_matches('.'))
        }
        (400 | 405, ..) => fail("a mesa não entendeu o pedido"),
        (502..=504, ..) => Answer::fail("o servidor não respondeu", true, true),
        (status, ..) => Answer::fail(
            &format!("o servidor respondeu com o erro {status}"),
            false,
            true,
        ),
    }
}

/// Manda o gesto e devolve o corpo da resposta. A fila ocupada e a rede que caiu mandam de novo uma vez.
///
/// # Errors
///
/// A frase do que impediu.
pub async fn petition<T: Transport, S: SessionStorage>(
    s: &Session<T, S>,
    gesture: &Gesture,
) -> Result<String, String> {
    let token = s.token().await?;
    let request = petition_request(s.endpoint(), &token, s.combat(), gesture);
    s.ask(request, read_petition, &|| {}).await
}
