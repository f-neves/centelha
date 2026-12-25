//! Abrir o combate do jogador: a chamada `grid_abrir_do_jogador` e a leitura do que volta (CONTRACTS, "O jogador na
//! mesa" e "O mapa dos jogadores"). Tudo vem de uma foto só do banco. O campo que a tela não conhece não é lido nem
//! aparece em lugar nenhum.

use centelha_grid_view::player::{Ask, Broken, Keeper, Seat};
use centelha_grid_view::unread::Unread;
use centelha_mesa_rede::endpoint::{Endpoint, rpc};
use centelha_mesa_rede::session::{SESSION_OVER, Session};
use centelha_supabase::{Request, Response, SessionStorage, Transport};
use serde_json::{Value, json};

/// A frase de quem não pode ver o combate, e a do combate que não existe: a mesma.
pub const NO_COMBAT: &str = "Este combate não existe, ou você não está na mesa dele.";
/// A frase do combate que o servidor ainda não projetou.
pub const NOT_STARTED: &str = "O combate ainda não começou.";

/// O combate do lado do jogador (`grid_abrir_do_jogador`).
#[must_use]
pub fn open_request(ep: &Endpoint, token: &str, combat: &str) -> Request {
    rpc(
        ep,
        token,
        "grid_abrir_do_jogador",
        &json!({ "p_combate": combat }),
    )
}

/// Por que o combate não abriu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Closed {
    /// Ainda não há o que mostrar: vale perguntar de novo.
    NotStarted,
    /// O que chegou não casa (o hash, as portas): vale abrir de novo uma vez.
    Mismatch,
    /// A mesa mandou o que esta página não conhece: ela é mais antiga.
    Old,
    /// Não abre: a frase inteira.
    Why(String),
}

/// Lê a resposta e monta o combate.
///
/// # Errors
///
/// Por que não há combate para mostrar.
pub fn read_open(r: &Response) -> Result<Keeper, Closed> {
    let v = serde_json::from_str::<Value>(&r.body).unwrap_or(Value::Null);
    let why = |t: &str| Closed::Why(t.to_owned());
    match r.status {
        200 => {}
        401 => return Err(Closed::Why(format!("O combate não abriu: {SESSION_OVER}."))),
        _ if v["code"] == "P0002" => return Err(why(NO_COMBAT)),
        s => {
            return Err(Closed::Why(format!(
                "O combate não abriu: o servidor respondeu com o erro {s}."
            )));
        }
    }
    let (view, map) = (&v["vista"], &v["mapa"]);
    let map_version = map["m"].clone();
    if view.is_null() || map.is_null() {
        return Err(Closed::NotStarted);
    }
    let torn = || why("O combate não abriu: a resposta do servidor não é a esperada.");
    let text = |v: &Value| v.as_str().map(str::to_owned).ok_or_else(torn);
    let (view, hash, map) = (text(view)?, text(&v["hash_visao"])?, text(&map["t"])?);
    let number = |v: &Value| v.as_u64().ok_or_else(torn);
    let at = Ask {
        batch: number(&v["aseq"])?,
        names: number(&v["nseq"])?,
        map: number(&map_version)?,
    };
    let me = v["eu"].as_u64().and_then(|n| u32::try_from(n).ok());
    Seat::open(&view, &hash, &map, me, read_names(&v["aparencias"]))
        .map(|seat| Keeper::new(seat, at).closed_as(v["encerrado"].as_bool()))
        .map_err(|e| match e {
            Broken::Hash | Broken::Doors => Closed::Mismatch,
            Broken::Unread(Unread::Old) => Closed::Old,
            Broken::Unread(Unread::Why(t)) => Closed::Why(format!("O combate não abriu: {t}.")),
        })
}

/// Os nomes que o Mestre deu, pelo número da vista. A peça sem nome fica de fora.
pub(crate) fn read_names(list: &Value) -> Vec<(u32, String)> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let number = u32::try_from(a["numero"].as_u64()?).ok()?;
            let name = a["nome"].as_str().filter(|n| !n.trim().is_empty())?;
            Some((number, name.to_owned()))
        })
        .collect()
}

/// Abre o combate. O que não casa se pede de novo uma vez: a segunda resposta já é de outra foto.
///
/// # Errors
///
/// Por que não há combate para mostrar.
pub async fn open<T: Transport, S: SessionStorage>(s: &Session<T, S>) -> Result<Keeper, Closed> {
    match once(s).await {
        Err(Closed::Mismatch) => once(s).await,
        other => other,
    }
}

async fn once<T: Transport, S: SessionStorage>(s: &Session<T, S>) -> Result<Keeper, Closed> {
    let fail = |why: String| Closed::Why(format!("O combate não abriu: {why}."));
    let token = s.token().await.map_err(fail)?;
    let r = s
        .send(open_request(s.endpoint(), &token, s.combat()))
        .await
        .map_err(fail)?;
    read_open(&r)
}
