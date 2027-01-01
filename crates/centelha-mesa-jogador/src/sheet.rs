//! A ficha da própria peça (ADR 0022): o banco diz de que ficha ela veio, e só ao dono dela; depois, a ficha se lê com as
//! permissões do site. O que não dá ficha, por qualquer motivo, volta como a mesma lista vazia.

use centelha_mesa_rede::endpoint::{Endpoint, rpc};
use centelha_mesa_rede::session::{Answer, SESSION_OVER, Session};
use centelha_mesa_rede::sheet::read_sheet;
use centelha_supabase::{Request, Response, SessionStorage, Transport};
use serde_json::{Value, json};

/// Nenhuma ficha.
const NOTHING: &str = "[]";

/// De que ficha a peça veio. `piece` é o número dela na vista.
#[must_use]
pub fn sheet_of_request(ep: &Endpoint, token: &str, combat: &str, piece: u32) -> Request {
    let args = json!({ "p_combate": combat, "p_peca": piece });
    rpc(ep, token, "grid_ficha_da_peca", &args)
}

/// O corpo de uma resposta que serve, ou a frase do que impediu, sem ponto final.
fn read(r: &Response) -> Answer {
    match r.status {
        200 => Answer::Body(r.body.clone()),
        // o banco que ainda não tem a função
        404 => Answer::Body("null".to_owned()),
        401 => Answer::fail(SESSION_OVER, false, false),
        502..=504 => Answer::fail("o servidor não respondeu", true, false),
        status => Answer::fail(
            &format!("o servidor respondeu com o erro {status}"),
            false,
            false,
        ),
    }
}

/// A ficha da peça, numa lista: vazia, se não há uma que quem joga possa abrir.
///
/// # Errors
///
/// A frase do que impediu.
pub async fn sheet<T: Transport, S: SessionStorage>(
    s: &Session<T, S>,
    piece: u32,
) -> Result<String, String> {
    let token = s.token().await?;
    let request = sheet_of_request(s.endpoint(), &token, s.combat(), piece);
    let told = s.ask(request, read, &|| {}).await?;
    let told: Value = serde_json::from_str(&told).unwrap_or(Value::Null);
    match told.as_str() {
        None => Ok(NOTHING.to_owned()),
        Some(id) => read_sheet(s, &token, id, read).await,
    }
}
