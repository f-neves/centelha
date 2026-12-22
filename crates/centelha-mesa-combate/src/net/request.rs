//! Os pedidos à função `mesa-intencao` e ao banco (as funções `grid_visao_atual`, `grid_eventos_com_avisos` e
//! `grid_anotacoes_do_mestre` e a tabela `grid_mapa`, pelo PostgREST), e a leitura das respostas. Tudo são dados: quem envia é o `Transport` do cliente do
//! Supabase (o `fetch` no navegador, uma resposta gravada nos testes).

use std::fmt;

use centelha_grid_view::mesa::{Notice, is_uuid, read_notices};
use centelha_supabase::{Method, Request, Response};
use serde_json::{Value, json};

/// Quantos eventos cada leitura pede (o teto da função do banco).
pub const PAGE: u32 = 200;

/// O endereço do projeto (sem a barra do fim) e a chave publicável, que chegam dos `<meta>` da página.
#[derive(Clone, PartialEq, Eq)]
pub struct Endpoint {
    url: String,
    anon: String,
}

impl Endpoint {
    #[must_use]
    pub fn new(url: &str, anon: &str) -> Self {
        Self {
            url: url.trim().trim_end_matches('/').to_owned(),
            anon: anon.trim().to_owned(),
        }
    }

    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// O endereço do canal de tempo real (o WebSocket do projeto), com a chave na consulta como o `supabase-js`.
    #[must_use]
    pub fn socket_url(&self) -> String {
        let rest = self
            .url
            .split_once("://")
            .map_or(self.url.as_str(), |(_, r)| r);
        let scheme = if self.url.starts_with("https://") {
            "wss"
        } else {
            "ws"
        };
        format!(
            "{scheme}://{rest}/realtime/v1/websocket?apikey={}&vsn=1.0.0",
            percent(&self.anon)
        )
    }

    fn headers(&self, token: &str, body: Option<&str>) -> Vec<(String, String)> {
        let mut h = Vec::new();
        if let Some(kind) = body {
            h.push(("Content-Type".to_owned(), format!("{kind};charset=UTF-8")));
        }
        h.push(("Authorization".to_owned(), format!("Bearer {token}")));
        h.push(("apikey".to_owned(), self.anon.clone()));
        h.push(("Accept".to_owned(), "application/json".to_owned()));
        h
    }
}

// À mão: o derive mostraria a chave publicável num log.
impl fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Endpoint")
            .field("url", &self.url)
            .field("anon", &"<oculta>")
            .finish()
    }
}

/// O texto na consulta de um endereço: só as letras, os números e `-._~` passam como estão.
fn percent(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    for b in t.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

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
            ep.url
        ),
        headers: ep.headers(token, JSON),
        body: Some(text.to_owned()),
        bytes: None,
    })
}

/// Grava a anotação do Mestre na peça (vazia, apaga): o texto no corpo, como texto.
#[must_use]
pub fn note_request(ep: &Endpoint, token: &str, combat: &str, piece: u32, text: &str) -> Request {
    Request {
        method: Method::Post,
        url: format!(
            "{}/functions/v1/mesa-intencao?acao=anotacao&combate={combat}&peca={piece}",
            ep.url
        ),
        headers: ep.headers(token, Some("text/plain")),
        body: Some(text.to_owned()),
        bytes: None,
    }
}

const JSON: Option<&str> = Some("application/json");

fn rpc(ep: &Endpoint, token: &str, name: &str, args: &Value) -> Request {
    Request {
        method: Method::Post,
        url: format!("{}/rest/v1/rpc/{name}", ep.url),
        headers: ep.headers(token, JSON),
        body: Some(args.to_string()),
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
        url: format!("{}/rest/v1/grid_mapa?id=eq.{map}&select=texto", ep.url),
        headers: ep.headers(token, None),
        body: None,
        bytes: None,
    })
}

// ------------------------------------------------------------ as respostas

/// A resposta da função a uma intenção: o corpo (os eventos ou a recusa, que a tela lê), ou o motivo de não ter
/// resposta de verdade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Body(String),
    Fail {
        /// A frase, sem ponto final (a tela a põe depois de "Sem resposta da mesa: ").
        message: String,
        /// Vale mandar de novo, com o mesmo id (o servidor devolve o mesmo resultado).
        retry: bool,
        /// O servidor pode ter gravado o pedido: a tela confere os eventos dela com os dele.
        uncertain: bool,
    },
}

fn fail(message: &str, retry: bool, uncertain: bool) -> Answer {
    Answer::Fail {
        message: message.to_owned(),
        retry,
        uncertain,
    }
}

/// A frase de quando a sessão não vale mais.
pub const SESSION_OVER: &str = "a sessão acabou ou não vale mais, entre de novo";
/// A frase de quando o pedido nem chegou ao servidor.
pub const NO_CONNECTION: &str = "sem conexão com a mesa";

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
        (401, _) => fail(SESSION_OVER, false, false),
        (404, _) => fail("este combate não existe, ou não é seu", false, false),
        (409, _) => fail(
            "a mesa está ocupada com outro pedido, tente de novo",
            false,
            false,
        ),
        (400, "anotacao_invalida") if !text("frase").is_empty() => {
            fail(text("frase"), false, false)
        }
        (413, "anotacao_grande") => fail("a anotação é grande demais", false, false),
        (413, "anotacoes_demais") => fail(
            "o combate já tem anotações demais, apague uma antes",
            false,
            false,
        ),
        (413, _) => fail("a ação é grande demais para a mesa", false, false),
        (400 | 405, _) => fail(
            &format!("a mesa não entendeu o pedido ({code})"),
            false,
            false,
        ),
        (502..=504, _) => fail("o banco da mesa não respondeu, tente de novo", true, true),
        (status, _) => fail(
            &format!("a mesa respondeu com o erro {status}"),
            false,
            true,
        ),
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
    /// O mapa do combate (o `id` em `grid_mapa`).
    pub map: String,
    /// `pgr` ou `simplificado`.
    pub system: String,
    /// O último evento gravado.
    pub seq: u64,
    /// O hash do estado nele, 16 dígitos hexadecimais.
    pub hash: String,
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
        map: text(combat, "mapa")?,
        system: text(combat, "sistema")?,
        seq: combat
            .get("seq")
            .and_then(Value::as_u64)
            .ok_or("a resposta não traz o último evento")?,
        hash: text(&v, "hash")?,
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
    })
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
    fn the_socket_address_is_secure_for_https_and_plain_for_the_local_server() {
        assert_eq!(
            ep().socket_url(),
            "wss://abc.supabase.co/realtime/v1/websocket?apikey=chave-publica&vsn=1.0.0"
        );
        let local = Endpoint::new("http://127.0.0.1:8123", "a b/c");
        assert_eq!(
            local.socket_url(),
            "ws://127.0.0.1:8123/realtime/v1/websocket?apikey=a%20b%2Fc&vsn=1.0.0"
        );
        assert!(!format!("{:?}", ep()).contains("chave-publica"));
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
                map: ID.to_owned(),
                system: "pgr".to_owned(),
                seq: 12,
                hash: "0123456789abcdef".to_owned()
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
        for missing in ["mapa", "sistema", "seq"] {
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
}
