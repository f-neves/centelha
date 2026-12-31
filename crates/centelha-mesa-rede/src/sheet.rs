//! A ficha que se abre pela peça (ADR 0022), nas duas páginas: a linha de `personagens`, com as permissões do site, e o endereço
//! assinado do retrato.

use centelha_grid_view::combat::is_uuid;
use centelha_supabase::{Method, Request, Response, SessionStorage, Transport};
use serde_json::Value;

use crate::endpoint::Endpoint;
use crate::session::{Answer, Session};

/// A ficha inteira de um personagem, com o nome e o retrato. A que quem pede não lê vem vazia, igual à que não existe.
#[must_use]
pub fn sheet_request(ep: &Endpoint, token: &str, id: &str) -> Option<Request> {
    is_uuid(id).then(|| Request {
        method: Method::Get,
        url: format!(
            "{}/rest/v1/personagens?select=nome,ficha,imagem_path,imagem_pos&id=eq.{id}",
            ep.url()
        ),
        headers: ep.headers(token, None),
        body: None,
        bytes: None,
    })
}

/// Lê a ficha `id`: a lista que o banco deu, com o endereço do retrato em `retrato` e o id em `id`.
///
/// # Errors
///
/// A frase do que impediu, sem ponto final.
pub async fn read_sheet<T: Transport, S: SessionStorage>(
    s: &Session<T, S>,
    token: &str,
    id: &str,
    read: fn(&Response) -> Answer,
) -> Result<String, String> {
    let request = sheet_request(s.endpoint(), token, id).ok_or("a ficha não tem um id válido")?;
    let text = s.ask(request, read, &|| {}).await?;
    let Ok(mut sheet) = serde_json::from_str::<Value>(&text) else {
        return Ok(text);
    };
    let Some(row) = sheet.get_mut(0).and_then(Value::as_object_mut) else {
        return Ok(text);
    };
    let path = row.get("imagem_path").and_then(Value::as_str);
    let url = match path {
        Some(path) => s.portrait(path).await,
        None => None,
    };
    row.insert("id".to_owned(), id.into());
    // sem o endereço, a ficha abre com a inicial no lugar do retrato
    if let Some(url) = url {
        row.insert("retrato".to_owned(), url.into());
    }
    Ok(sheet.to_string())
}
