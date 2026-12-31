//! Os pedidos à função `mesa-intencao` e ao banco (as funções `grid_visao_atual`, `grid_eventos_com_avisos` e
//! `grid_anotacoes_do_mestre` e a tabela `grid_mapa`, pelo PostgREST), e a leitura das respostas. Tudo são dados: quem envia é o `Transport` do cliente do
//! Supabase (o `fetch` no navegador, uma resposta gravada nos testes).

use centelha_grid_view::combat::shown_name;
use centelha_grid_view::mesa::{Notice, is_uuid, read_notices};
use centelha_grid_view::petition::Verdict;
use centelha_mesa_rede::endpoint::{Endpoint, JSON, rpc};
use centelha_mesa_rede::session::{Answer, SESSION_OVER};
use centelha_supabase::{Method, Request, Response};
use serde_json::{Value, json};

/// Quantos eventos cada leitura pede (o teto da função do banco).
pub const PAGE: u32 = 200;

/// A chamada da intenção: `POST` na função, com o texto da intenção no corpo, byte a byte. Nada se manda com um
/// combate ou um id que não seja UUID em minúsculas (a função recusaria, e o texto iria para a consulta).
#[must_use]
pub fn intention_request(
    ep: &Endpoint,
    token: &str,
    combat: &str,
    id: &str,
    text: &str,
) -> Option<Request> {
    (is_uuid(combat) && is_uuid(id)).then(|| Request {
        method: Method::Post,
        url: format!(
            "{}/functions/v1/mesa-intencao?acao=intencao&combate={combat}&id={id}",
            ep.url()
        ),
        headers: ep.headers(token, JSON),
        body: Some(text.to_owned()),
        bytes: None,
    })
}

/// O pedido de pôr uma peça (`por_peca`), com as mesmas condições de [`intention_request`]: os números dela são conta do
/// servidor.
#[must_use]
pub fn placing_request(
    ep: &Endpoint,
    token: &str,
    combat: &str,
    id: &str,
    text: &str,
) -> Option<Request> {
    let mut r = intention_request(ep, token, combat, id, text)?;
    r.url = r.url.replacen("?acao=intencao&", "?acao=por_peca&", 1);
    Some(r)
}

/// Grava a anotação do Mestre na peça (vazia, apaga): o texto no corpo, como texto.
#[must_use]
pub fn note_request(ep: &Endpoint, token: &str, combat: &str, piece: u32, text: &str) -> Request {
    Request {
        method: Method::Post,
        url: format!(
            "{}/functions/v1/mesa-intencao?acao=anotacao&combate={combat}&peca={piece}",
            ep.url()
        ),
        headers: ep.headers(token, Some("text/plain")),
        body: Some(text.to_owned()),
        bytes: None,
    }
}

/// O estado de agora do combate (`grid_visao_atual`): o mapa, o sistema, o último evento e o hash.
#[must_use]
pub fn open_request(ep: &Endpoint, token: &str, combat: &str) -> Request {
    rpc(
        ep,
        token,
        "grid_visao_atual",
        &json!({ "p_combate": combat }),
    )
}

/// As anotações do Mestre no combate (`grid_anotacoes_do_mestre`).
#[must_use]
pub fn notes_request(ep: &Endpoint, token: &str, combat: &str) -> Request {
    rpc(
        ep,
        token,
        "grid_anotacoes_do_mestre",
        &json!({ "p_combate": combat }),
    )
}

/// As peças postas pelo painel, com o nome que só o Mestre vê e os números (`grid_pecas_do_mestre`).
#[must_use]
pub fn own_request(ep: &Endpoint, token: &str, combat: &str) -> Request {
    rpc(
        ep,
        token,
        "grid_pecas_do_mestre",
        &json!({ "p_combate": combat }),
    )
}

/// Os pedidos de "Outra coisa…" do combate (`grid_pedidos`).
#[must_use]
pub fn petitions_request(ep: &Endpoint, token: &str, combat: &str) -> Request {
    rpc(ep, token, "grid_pedidos", &json!({ "p_combate": combat }))
}

/// Responde ao pedido `id` (`grid_responder_pedido`), sobre a proposta `offer`, que a tela mostrava.
#[must_use]
pub fn verdict_request(
    ep: &Endpoint,
    token: &str,
    combat: &str,
    (id, offer): (&str, u64),
    verdict: Verdict,
    text: Option<&str>,
) -> Request {
    rpc(
        ep,
        token,
        "grid_responder_pedido",
        &json!({
            "p_combate": combat,
            "p_id": id,
            "p_gesto": verdict.name(),
            "p_proposta": offer,
            "p_regua": verdict.ruler(),
            "p_resposta": text,
        }),
    )
}

/// O que o banco respondeu ao gesto do Mestre num pedido. Repetir o gesto não o faz duas vezes.
#[must_use]
pub fn read_verdict(r: &Response) -> Answer {
    let body = serde_json::from_str::<Value>(&r.body).unwrap_or(Value::Null);
    match (r.status, body["message"].as_str().unwrap_or_default()) {
        (200, _) => Answer::Body(r.body.clone()),
        (_, "pedido_inexistente") => Answer::fail("este pedido não existe mais", false, false),
        (_, "regua_invalida") => Answer::fail("o preço não vale", false, false),
        (_, "resposta_invalida") => Answer::fail("o texto não vale", false, false),
        (502..=504, _) => Answer::fail(&read_error(r), true, false),
        _ => Answer::fail(&read_error(r), false, false),
    }
}

/// Os nomes e as artes que o Mestre escolheu (`grid_aparencias_do_mestre`).
#[must_use]
pub fn looks_request(ep: &Endpoint, token: &str, combat: &str) -> Request {
    rpc(
        ep,
        token,
        "grid_aparencias_do_mestre",
        &json!({ "p_combate": combat }),
    )
}

/// Grava o nome que os jogadores veem da peça (vazio, oculto). A função grava o nome e a arte juntos: a arte vai como
/// está em `looks`, a resposta de [`looks_request`].
#[must_use]
pub fn name_request(
    ep: &Endpoint,
    token: &str,
    combat: &str,
    piece: u32,
    name: &str,
    looks: &str,
) -> Request {
    let art = serde_json::from_str::<Value>(looks)
        .ok()
        .and_then(|v| {
            v.as_array()?
                .iter()
                .find(|l| l["peca"] == piece)
                .map(|l| l["arte"].clone())
        })
        .unwrap_or_else(|| json!({ "modo": "oculta" }));
    let name = if name.is_empty() {
        json!({ "modo": "oculto" })
    } else {
        json!({ "modo": "proprio", "texto": name })
    };
    Request {
        method: Method::Post,
        url: format!(
            "{}/functions/v1/mesa-intencao?acao=aparencia&combate={combat}&peca={piece}",
            ep.url()
        ),
        headers: ep.headers(token, JSON),
        body: Some(json!({ "nome": name, "arte": art }).to_string()),
        bytes: None,
    }
}

/// Os jogadores da mesa, com o número de cada um (`grid_jogadores_da_mesa`: quem ainda não tinha número ganha o dele).
#[must_use]
pub fn players_request(ep: &Endpoint, token: &str, table: &str) -> Request {
    rpc(
        ep,
        token,
        "grid_jogadores_da_mesa",
        &json!({ "p_mesa": table }),
    )
}

/// As fichas da mesa (a tabela `personagens`, que o Mestre dela lê). Da ficha inteira só vem a Raça, que diz o tamanho da base.
#[must_use]
pub fn sheets_request(ep: &Endpoint, token: &str, table: &str) -> Option<Request> {
    is_uuid(table).then(|| Request {
        method: Method::Get,
        url: format!(
            "{}/rest/v1/personagens?select=id,nome,dono_id,status,vaga,raca:ficha->>raca&mesa_id=eq.{table}&order=nome",
            ep.url()
        ),
        headers: ep.headers(token, None),
        body: None,
        bytes: None,
    })
}

/// A ficha inteira de um personagem, com o nome e o retrato. A que o Mestre não lê vem vazia, igual à que não existe.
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

/// O caminho do retrato na resposta de [`sheet_request`].
#[must_use]
pub fn portrait_of(sheet: &Value) -> Option<&str> {
    sheet.get(0)?.get("imagem_path")?.as_str()
}

/// As fichas das peças de `own` (a resposta de [`own_request`]), cada uma uma vez.
fn sheets_of(own: &Value) -> Vec<&str> {
    let mut ids: Vec<&str> = own
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(sheet)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn sheet(piece: &Value) -> Option<&str> {
    piece["ficha"].as_str().filter(|id| is_uuid(id))
}

/// O dano que cada ficha das peças de `own` tem (a tabela `personagem_dano`). Nada, se nenhuma veio de ficha.
#[must_use]
pub fn harms_request(ep: &Endpoint, token: &str, own: &Value) -> Option<Request> {
    let ids = sheets_of(own);
    (!ids.is_empty()).then(|| Request {
        method: Method::Get,
        url: format!(
            "{}/rest/v1/personagem_dano?personagem_id=in.({})&select=personagem_id,nao_letal,letal,agravado",
            ep.url(),
            ids.join(",")
        ),
        headers: ep.headers(token, None),
        body: None,
        bytes: None,
    })
}

/// Grava o dano na ficha `sheet`, no lugar do que ela tinha: um personagem por pedido, que a recusa de um não derruba os
/// outros. Repetir dá o mesmo.
#[must_use]
pub fn harm_request(
    ep: &Endpoint,
    token: &str,
    sheet: &str,
    [nonlethal, lethal, aggravated]: [i32; 3],
) -> Request {
    let mut headers = ep.headers(token, JSON);
    let prefer = "resolution=merge-duplicates,return=minimal";
    headers.push(("Prefer".to_owned(), prefer.to_owned()));
    Request {
        method: Method::Post,
        url: format!(
            "{}/rest/v1/personagem_dano?on_conflict=personagem_id",
            ep.url()
        ),
        headers,
        body: Some(
            json!({ "personagem_id": sheet, "nao_letal": nonlethal, "letal": lethal, "agravado": aggravated })
                .to_string(),
        ),
        bytes: None,
    }
}

/// O que a tabela do dano respondeu, ao ler e ao gravar.
#[must_use]
pub fn read_harm(r: &Response) -> Answer {
    let body = serde_json::from_str::<Value>(&r.body).unwrap_or(Value::Null);
    match (r.status, body["code"].as_str().unwrap_or_default()) {
        (200..=204, _) => Answer::Body(r.body.clone()),
        (404, "PGRST205") => Answer::fail(
            "o servidor ainda não guarda o dano nas fichas",
            false,
            false,
        ),
        (403, _) => Answer::fail("a ficha foi apagada, ou saiu desta mesa", false, false),
        (502..=504, _) => Answer::fail(&read_error(r), true, false),
        _ => Answer::fail(&read_error(r), false, false),
    }
}

/// Os nomes das contas. Só entram os identificadores com a forma de um.
#[must_use]
pub fn accounts_request(ep: &Endpoint, token: &str, ids: &[&str]) -> Request {
    let ids: Vec<&str> = ids.iter().copied().filter(|i| is_uuid(i)).collect();
    Request {
        method: Method::Get,
        url: format!(
            "{}/rest/v1/profiles?select=id,nome&id=in.({})",
            ep.url(),
            ids.join(",")
        ),
        headers: ep.headers(token, None),
        body: None,
        bytes: None,
    }
}

/// Os eventos depois de `since`, com os avisos dos esbarrões (`grid_eventos_com_avisos`), até [`PAGE`] por resposta.
#[must_use]
pub fn events_request(ep: &Endpoint, token: &str, combat: &str, since: u64) -> Request {
    rpc(
        ep,
        token,
        "grid_eventos_com_avisos",
        &json!({ "p_combate": combat, "p_seq": since, "p_limite": PAGE }),
    )
}

/// O texto do mapa do combate (a tabela `grid_mapa`, que só o Mestre da mesa lê).
#[must_use]
pub fn map_request(ep: &Endpoint, token: &str, map: &str) -> Option<Request> {
    is_uuid(map).then(|| Request {
        method: Method::Get,
        url: format!("{}/rest/v1/grid_mapa?id=eq.{map}&select=texto", ep.url()),
        headers: ep.headers(token, None),
        body: None,
        bytes: None,
    })
}

// ------------------------------------------------------------ as respostas

/// Lê a resposta da função: 200 é o corpo (`{"eventos",...}` ou `{"recusa","frase"}`); o resto vira o motivo.
#[must_use]
pub fn read_answer(r: &Response) -> Answer {
    if r.status == 200 {
        return Answer::Body(r.body.clone());
    }
    let body = serde_json::from_str::<Value>(&r.body).unwrap_or(Value::Null);
    let text = |k: &str| body.get(k).and_then(Value::as_str).unwrap_or_default();
    let code = text("erro");
    match (r.status, code) {
        (401, _) => Answer::fail(SESSION_OVER, false, false),
        (404, _) => Answer::fail("este combate não existe, ou não é seu", false, false),
        (409, "combate_encerrado") => Answer::fail(
            "este combate está encerrado, e nada se grava nele",
            false,
            true,
        ),
        (409, _) => Answer::fail(
            "a mesa está ocupada com outro pedido, tente de novo",
            false,
            false,
        ),
        (400, "anotacao_invalida" | "aparencia_invalida") if !text("frase").is_empty() => {
            Answer::fail(text("frase"), false, false)
        }
        (413, "anotacao_grande") => Answer::fail("a anotação é grande demais", false, false),
        (413, "anotacoes_demais") => Answer::fail(
            "o combate já tem anotações demais, apague uma antes",
            false,
            false,
        ),
        (413, "aparencias_demais") => Answer::fail(
            "o combate já tem nomes demais, oculte um antes",
            false,
            false,
        ),
        (413, _) => Answer::fail("a ação é grande demais para a mesa", false, false),
        (400 | 405, _) => Answer::fail(
            &format!("a mesa não entendeu o pedido ({code})"),
            false,
            false,
        ),
        (502..=504, _) => Answer::fail("o banco da mesa não respondeu, tente de novo", true, true),
        (status, _) => Answer::fail(
            &format!("a mesa respondeu com o erro {status}"),
            false,
            true,
        ),
    }
}

/// Lê a resposta de pôr uma peça: a de [`read_answer`], com o pedido que o servidor não aceita virando recusa, para a tela
/// dizer a frase dele e abrir o painel de volta. O servidor de antes desta ação não a conhece.
#[must_use]
pub fn read_placing(r: &Response) -> Answer {
    let body = serde_json::from_str::<Value>(&r.body).unwrap_or(Value::Null);
    let code = body["erro"].as_str().unwrap_or_default();
    let phrase = match (r.status, code) {
        (400, "por_peca_invalida") => body["frase"].as_str().filter(|f| !f.is_empty()),
        (400, "acao_desconhecida") => {
            Some("o servidor ainda não sabe pôr esta peça, tente mais tarde")
        }
        _ => None,
    };
    phrase.map_or_else(
        || read_answer(r),
        |phrase| Answer::Body(json!({ "recusa": code, "frase": phrase }).to_string()),
    )
}

/// Encerrar o combate (`grid_encerrar_combate`), ou reabri-lo. Pedir o que já está não muda nada: vale repetir.
#[must_use]
pub fn end_request(ep: &Endpoint, token: &str, combat: &str, end: bool) -> Request {
    rpc(
        ep,
        token,
        "grid_encerrar_combate",
        &json!({ "p_combate": combat, "p_encerrar": end }),
    )
}

/// O que o banco respondeu ao encerrar ou reabrir.
pub fn read_end(r: &Response) -> Answer {
    match r.status {
        200 => Answer::Body(r.body.clone()),
        413 => Answer::fail(
            "esta mesa já tem 100 combates abertos, encerre um antes",
            false,
            false,
        ),
        _ => Answer::fail(&read_error(r), false, r.status >= 500),
    }
}

/// Por que uma leitura do banco não deu certo, em frase (o PostgREST traduz a falta de acesso ao combate como 500
/// com o código `P0002`).
#[must_use]
pub fn read_error(r: &Response) -> String {
    let v = serde_json::from_str::<Value>(&r.body).unwrap_or(Value::Null);
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
    match r.status {
        401 => SESSION_OVER.to_owned(),
        _ if text("code") == "P0002" || text("message") == "combate_inexistente" => {
            "este combate não existe, ou você não é o Mestre dele".to_owned()
        }
        status => format!("o servidor respondeu com o erro {status}"),
    }
}

/// O combate como o banco o tem agora.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    /// A mesa do combate.
    pub table: String,
    /// O mapa do combate (o `id` em `grid_mapa`).
    pub map: String,
    /// `pgr` ou `simplificado`.
    pub system: String,
    /// O último evento gravado.
    pub seq: u64,
    /// O hash do estado nele, 16 dígitos hexadecimais.
    pub hash: String,
    /// O combate está encerrado. Nada, se o banco não disse.
    pub closed: Option<bool>,
}

/// Lê a resposta de `grid_visao_atual`.
///
/// # Errors
///
/// A resposta que não é a do banco: o motivo em frase.
pub fn read_opened(r: &Response) -> Result<Opened, String> {
    if r.status != 200 {
        return Err(read_error(r));
    }
    let v: Value = serde_json::from_str(&r.body).map_err(|_| "a resposta do banco não abre")?;
    let combat = v.get("combate").ok_or("a resposta não traz o combate")?;
    let text = |o: &Value, k: &str| {
        o.get(k)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| format!("a resposta não traz o campo {k}"))
    };
    Ok(Opened {
        table: text(combat, "mesa")?,
        map: text(combat, "mapa")?,
        system: text(combat, "sistema")?,
        seq: combat
            .get("seq")
            .and_then(Value::as_u64)
            .ok_or("a resposta não traz o último evento")?,
        hash: text(&v, "hash")?,
        closed: v["encerrado"].as_bool(),
    })
}

/// Uma página dos eventos (`grid_eventos_com_avisos`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// O último evento gravado no combate.
    pub seq: u64,
    /// O último evento desta página.
    pub until: u64,
    /// Ainda há eventos depois desta página.
    pub more: bool,
    /// O texto de cada evento, em ordem.
    pub events: Vec<String>,
    /// Os avisos dos eventos desta página (nada: não se leram).
    pub notices: Option<Vec<Notice>>,
    /// O combate está encerrado. Nada, se o banco não disse.
    pub closed: Option<bool>,
}

/// Lê a resposta de `grid_eventos_com_avisos`. Os eventos valem mesmo sem os avisos.
///
/// # Errors
///
/// A resposta que não é a do banco: o motivo em frase.
pub fn read_page(r: &Response) -> Result<Page, String> {
    if r.status != 200 {
        return Err(read_error(r));
    }
    let v: Value = serde_json::from_str(&r.body).map_err(|_| "a resposta do banco não abre")?;
    let number = |k: &str| {
        v.get(k)
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("a resposta não traz o campo {k}"))
    };
    let events = v
        .get("eventos")
        .and_then(Value::as_array)
        .ok_or("a resposta não traz os eventos")?
        .iter()
        .map(Value::to_string)
        .collect();
    Ok(Page {
        seq: number("seq")?,
        until: number("ate")?,
        more: v
            .get("mais")
            .and_then(Value::as_bool)
            .ok_or("a resposta não diz se há mais eventos")?,
        events,
        notices: v.get("avisos").and_then(|a| read_notices(&a.to_string())),
        closed: v["encerrado"].as_bool(),
    })
}

/// Os nomes das peças na forma que a tela lê: a peça e o nome. Só entra o nome que o Mestre mostra: a de
/// nome oculto fica de fora, mesmo que venha com texto (o banco não deixa, e a tela não conta com isso).
#[must_use]
pub fn names_list(looks: &str) -> Option<String> {
    let v: Value = serde_json::from_str(looks).ok()?;
    let list: Vec<Value> = v
        .as_array()?
        .iter()
        .filter(|l| matches!(l["nome"]["modo"].as_str(), Some("proprio" | "bestiario")))
        .filter(|l| l["nome"]["texto"].is_string())
        .map(|l| json!({ "peca": l["peca"], "texto": l["nome"]["texto"] }))
        .collect();
    Some(Value::Array(list).to_string())
}

/// Os jogadores na forma que a tela lê: o número, o nome da conta e se ainda está na mesa (`seq` 1). Sem o nome da
/// conta, vale o número.
#[must_use]
pub fn players_list(players: &Value, accounts: &Value) -> Value {
    let name = |p: &Value| {
        accounts
            .as_array()
            .into_iter()
            .flatten()
            .find(|a| a["id"] == p["usuario"])
            .and_then(|a| a["nome"].as_str())
            .filter(|n| !shown_name(n).is_empty())
            .map_or_else(|| format!("Jogador {}", p["n"]), str::to_owned)
    };
    players
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| json!({ "seq": u8::from(p["na_mesa"] == true), "peca": p["n"], "texto": name(p) }))
        .collect()
}

/// As fichas na forma que a tela lê: o dono é o número do jogador, só de quem ainda está na mesa. Nada, se a resposta não é
/// uma lista.
#[must_use]
pub fn sheets_list(sheets: &Value, players: &Value) -> Option<Value> {
    let owner = |s: &Value| {
        players
            .as_array()
            .into_iter()
            .flatten()
            .find(|p| {
                p["na_mesa"] == true && p["usuario"].is_string() && p["usuario"] == s["dono_id"]
            })
            .map(|p| p["n"].clone())
    };
    let list = sheets.as_array()?.iter().map(|s| {
        json!({ "id": s["id"], "nome": s["nome"], "dono": owner(s), "status": s["status"], "vaga": s["vaga"], "raca": s["raca"] })
    });
    Some(list.collect())
}

/// Lê a resposta da tabela `grid_mapa`: o texto do mapa, byte a byte.
///
/// # Errors
///
/// A resposta sem o mapa (a RLS esconde o de quem não é Mestre da mesa).
pub fn read_map(r: &Response) -> Result<String, String> {
    if r.status != 200 {
        return Err(read_error(r));
    }
    let v: Value = serde_json::from_str(&r.body).map_err(|_| "a resposta do banco não abre")?;
    v.as_array()
        .and_then(|rows| rows.first())
        .and_then(|row| row.get("texto"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "o mapa do combate não está visível para você".to_owned())
}

/// As peças de `own` que vieram de ficha, com o dano que ela tem em `harms`. A ficha sem linha está inteira.
#[must_use]
pub fn harms_list(own: &Value, harms: &Value) -> Option<Value> {
    let harms = harms.as_array()?;
    let row = |p: &Value| {
        let sheet = sheet(p)?;
        let has = harms.iter().find(|h| h["personagem_id"] == sheet);
        let marks =
            ["nao_letal", "letal", "agravado"].map(|k| has.map_or(json!(0), |h| h[k].clone()));
        Some(json!({ "peca": p["peca"], "ficha": sheet, "marcas": marks }))
    };
    Some(own.as_array()?.iter().filter_map(row).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMBAT: &str = "00000000-0000-4000-8000-000000000136";
    const ID: &str = "11111111-1111-4111-8111-111111111111";

    fn ep() -> Endpoint {
        Endpoint::new(" https://abc.supabase.co/ ", "chave-publica")
    }

    fn res(status: u16, body: &str) -> Response {
        Response {
            status,
            headers: Vec::new(),
            body: body.to_owned(),
        }
    }

    /// A conta sem nome, ou com um que não se vê, aparece pelo número do jogador.
    #[test]
    fn an_account_without_a_visible_name_goes_by_its_number() {
        let players = json!([{ "n": 7, "usuario": "a" }, { "n": 8, "usuario": "b" }]);
        for name in [json!(null), json!("  "), json!("\u{200f}\u{200b}")] {
            let accounts = json!([{ "id": "a", "nome": name }, { "id": "b", "nome": "Beto" }]);
            let list = players_list(&players, &accounts).to_string();
            assert!(
                list.contains("Jogador 7") && list.contains("Beto"),
                "{list}"
            );
        }
    }

    /// O nome oculto nunca vira rótulo, nem se a linha trouxer o texto dele.
    #[test]
    fn a_hidden_name_never_reaches_the_screen() {
        let looks = json!([
            { "peca": 3, "nome": { "modo": "proprio", "texto": "Lobo" } },
            { "peca": 4, "nome": { "modo": "oculto", "texto": null } },
            { "peca": 5, "nome": { "modo": "oculto", "texto": "SEGREDO" } },
            { "peca": 6, "nome": { "modo": "bestiario", "texto": "Aboleth" } },
            { "peca": 8, "nome": { "modo": "outro", "texto": "SEGREDO" } },
            { "peca": 9, "nome": { "texto": "SEGREDO" } },
        ]);
        assert_eq!(
            names_list(&looks.to_string()).unwrap(),
            r#"[{"peca":3,"texto":"Lobo"},{"peca":6,"texto":"Aboleth"}]"#
        );
    }

    #[test]
    fn the_intention_goes_to_the_function_with_the_exact_text() {
        let text = r#"{"v":1,"tipo":"fechar_tick"}"#;
        let r = intention_request(&ep(), "tok", COMBAT, ID, text).unwrap();
        assert_eq!(r.method, Method::Post);
        assert_eq!(
            r.url,
            format!(
                "https://abc.supabase.co/functions/v1/mesa-intencao?acao=intencao&combate={COMBAT}&id={ID}"
            )
        );
        assert_eq!(r.body.as_deref(), Some(text));
        assert_eq!(r.header("authorization"), Some("Bearer tok"));
        assert_eq!(r.header("apikey"), Some("chave-publica"));
        assert!(
            r.header("content-type")
                .unwrap()
                .starts_with("application/json")
        );
    }

    #[test]
    fn nothing_goes_out_with_an_id_that_is_not_a_uuid() {
        assert!(intention_request(&ep(), "t", COMBAT, "nao", "{}").is_none());
        assert!(intention_request(&ep(), "t", "nao", ID, "{}").is_none());
        // maiúsculas: a função recusaria
        assert!(
            intention_request(
                &ep(),
                "t",
                COMBAT,
                "ABCDEF01-1111-4111-8111-111111111111",
                "{}"
            )
            .is_none()
        );
        assert!(map_request(&ep(), "t", "x&select=*").is_none());
    }

    #[test]
    fn the_database_reads_are_the_rpc_calls_and_the_map_row() {
        let o = open_request(&ep(), "tok", COMBAT);
        assert_eq!(
            o.url,
            "https://abc.supabase.co/rest/v1/rpc/grid_visao_atual"
        );
        assert_eq!(
            o.body.as_deref(),
            Some(&*format!(r#"{{"p_combate":"{COMBAT}"}}"#))
        );
        assert_eq!(o.header("authorization"), Some("Bearer tok"));
        let e = events_request(&ep(), "tok", COMBAT, 41);
        assert_eq!(
            e.url,
            "https://abc.supabase.co/rest/v1/rpc/grid_eventos_com_avisos"
        );
        assert_eq!(
            e.body.as_deref(),
            Some(&*format!(
                r#"{{"p_combate":"{COMBAT}","p_seq":41,"p_limite":200}}"#
            ))
        );
        let m = map_request(&ep(), "tok", ID).unwrap();
        assert_eq!(m.method, Method::Get);
        assert_eq!(
            m.url,
            format!("https://abc.supabase.co/rest/v1/grid_mapa?id=eq.{ID}&select=texto")
        );
        assert_eq!(m.body, None);
    }

    #[test]
    fn the_function_answers_are_the_body_or_a_clear_reason() {
        let ok = r#"{"eventos":[],"hash":"0000000000000000","seq":3}"#;
        assert_eq!(read_answer(&res(200, ok)), Answer::Body(ok.to_owned()));
        // a recusa do motor também é 200: quem a lê é a tela
        let refused = r#"{"recusa":"lugar_ocupado","frase":"x"}"#;
        assert_eq!(
            read_answer(&res(200, refused)),
            Answer::Body(refused.to_owned())
        );
        let fail = |s, b| match read_answer(&res(s, b)) {
            Answer::Fail {
                message,
                retry,
                uncertain,
            } => (message, retry, uncertain),
            Answer::Body(b) => panic!("era para falhar, veio o corpo {b}"),
        };
        assert_eq!(
            fail(401, r#"{"erro":"jwt_invalido"}"#),
            (SESSION_OVER.to_owned(), false, false)
        );
        assert_eq!(
            fail(404, r#"{"erro":"combate_inexistente"}"#).0,
            "este combate não existe, ou não é seu"
        );
        assert_eq!(
            fail(409, r#"{"erro":"fila_ocupada"}"#),
            (
                "a mesa está ocupada com outro pedido, tente de novo".to_owned(),
                false,
                false
            )
        );
        assert_eq!(
            fail(413, r#"{"erro":"intencao_grande"}"#).0,
            "a ação é grande demais para a mesa"
        );
        assert_eq!(
            fail(400, r#"{"erro":"pedido_invalido"}"#).0,
            "a mesa não entendeu o pedido (pedido_invalido)"
        );
        assert_eq!(
            fail(503, r#"{"erro":"banco_indisponivel"}"#),
            (
                "o banco da mesa não respondeu, tente de novo".to_owned(),
                true,
                true
            )
        );
        assert_eq!(
            fail(500, r#"{"erro":"erro_interno"}"#),
            ("a mesa respondeu com o erro 500".to_owned(), false, true)
        );
        // corpo que não é JSON (a página de erro do gateway)
        assert!(fail(502, "<html>").2);
    }

    #[test]
    fn the_open_reply_gives_the_map_the_system_and_the_last_event() {
        let body = format!(
            r#"{{"combate": {{"id": "{COMBAT}", "mesa": "{ID}", "mapa": "{ID}", "sistema": "pgr", "seq": 12}}, "hash": "0123456789abcdef", "instantaneo": "AAAA"}}"#
        );
        let o = read_opened(&res(200, &body)).unwrap();
        assert_eq!(
            o,
            Opened {
                table: ID.to_owned(),
                map: ID.to_owned(),
                system: "pgr".to_owned(),
                seq: 12,
                hash: "0123456789abcdef".to_owned(),
                closed: None,
            }
        );
        // o PostgREST traduz o P0002 como 500
        let gone = res(
            500,
            r#"{"code":"P0002","details":null,"hint":null,"message":"combate_inexistente"}"#,
        );
        assert_eq!(
            read_opened(&gone).unwrap_err(),
            "este combate não existe, ou você não é o Mestre dele"
        );
        // só o código, ou só a frase: o mesmo aviso
        for body in [
            r#"{"code":"P0002"}"#,
            r#"{"message":"combate_inexistente"}"#,
        ] {
            assert_eq!(
                read_opened(&res(500, body)).unwrap_err(),
                "este combate não existe, ou você não é o Mestre dele"
            );
        }
        assert_eq!(
            read_opened(&res(500, "{}")).unwrap_err(),
            "o servidor respondeu com o erro 500"
        );
        assert_eq!(read_opened(&res(401, "{}")).unwrap_err(), SESSION_OVER);
        assert!(read_opened(&res(200, "{}")).is_err());
        assert!(read_opened(&res(200, "nada")).is_err());
        // cada campo é obrigatório
        for missing in ["mesa", "mapa", "sistema", "seq"] {
            let mut v: Value = serde_json::from_str(&body).unwrap();
            v["combate"].as_object_mut().unwrap().shift_remove(missing);
            assert!(
                read_opened(&res(200, &v.to_string())).is_err(),
                "sem {missing}"
            );
        }
        let mut v: Value = serde_json::from_str(&body).unwrap();
        v.as_object_mut().unwrap().shift_remove("hash");
        assert!(read_opened(&res(200, &v.to_string())).is_err());
    }

    #[test]
    fn the_page_reads_the_events_the_way_the_database_spaces_them() {
        let body = r#"{"seq": 7, "ate": 6, "mais": true, "eventos": [{"v": 1, "seq": 5, "tipo": "tick"}, {"v": 1, "seq": 6, "tipo": "tick"}]}"#;
        let p = read_page(&res(200, body)).unwrap();
        assert_eq!(p.seq, 7);
        assert_eq!(p.until, 6);
        assert!(p.more);
        assert_eq!(
            p.events,
            vec![
                r#"{"v":1,"seq":5,"tipo":"tick"}"#.to_owned(),
                r#"{"v":1,"seq":6,"tipo":"tick"}"#.to_owned()
            ]
        );
        let empty = read_page(&res(200, r#"{"seq":0,"ate":0,"mais":false,"eventos":[]}"#)).unwrap();
        assert!(empty.events.is_empty() && !empty.more);
        assert!(read_page(&res(200, r#"{"seq":0,"ate":0,"eventos":[]}"#)).is_err());
        assert_eq!(read_page(&res(401, "{}")).unwrap_err(), SESSION_OVER);
    }

    #[test]
    fn the_map_is_the_text_of_the_first_row_and_nothing_hides_behind_the_rls() {
        let map = r#"{"v":1,"nome":"sala"}"#;
        let body = format!(r#"[{{"texto": {}}}]"#, serde_json::to_string(map).unwrap());
        assert_eq!(read_map(&res(200, &body)).unwrap(), map);
        assert_eq!(
            read_map(&res(200, "[]")).unwrap_err(),
            "o mapa do combate não está visível para você"
        );
        assert!(read_map(&res(200, "{}")).is_err());
        assert_eq!(read_map(&res(401, "{}")).unwrap_err(), SESSION_OVER);
    }

    #[test]
    fn ending_goes_to_the_bank_and_each_refusal_has_a_phrase() {
        let r = end_request(&ep(), "tok", COMBAT, true);
        assert_eq!(
            r.url,
            "https://abc.supabase.co/rest/v1/rpc/grid_encerrar_combate"
        );
        assert_eq!(
            r.body.as_deref(),
            Some(&*format!(r#"{{"p_combate":"{COMBAT}","p_encerrar":true}}"#))
        );
        let of = |status, body: &str| match read_end(&res(status, body)) {
            Answer::Body(b) => b,
            Answer::Fail { message, .. } => message,
        };
        assert_eq!(of(200, "{}"), "{}");
        assert!(of(413, r#"{"message":"combates_demais"}"#).contains("100 combates"));
        assert!(of(500, r#"{"code":"P0002"}"#).contains("não é o Mestre dele"));
        assert_eq!(of(401, ""), SESSION_OVER);
    }
}
