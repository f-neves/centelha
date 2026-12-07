//! A conta: a sessão do `localStorage`, as mesas do Mestre e a gravação em `mesa_criaturas`.

use centelha_supabase::{
    Auth, Client, Config, FetchTransport, Mutation, Select, SessionStorage, TableCreature,
    TableMember, storage_key,
};
use serde_json::json;
use wasm_bindgen::prelude::wasm_bindgen;

#[derive(Debug, Clone, Copy)]
struct BrowserStorage;

impl BrowserStorage {
    fn local() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }
}

impl SessionStorage for BrowserStorage {
    fn get(&self, key: &str) -> Option<String> {
        Self::local()?.get_item(key).ok().flatten()
    }
    fn set(&self, key: &str, value: &str) {
        if let Some(s) = Self::local() {
            let _ = s.set_item(key, value);
        }
    }
    fn remove(&self, key: &str) {
        if let Some(s) = Self::local() {
            let _ = s.remove_item(key);
        }
    }
}

fn meta(name: &str) -> Option<String> {
    web_sys::window()?
        .document()?
        .query_selector(&format!("meta[name=\"{name}\"]"))
        .ok()
        .flatten()
        .and_then(|e| e.get_attribute("content"))
}

fn config() -> Option<Config> {
    Config::from_optional(
        meta("centelha-supabase-url").as_deref(),
        meta("centelha-supabase-anon").as_deref(),
    )
}

#[expect(clippy::cast_possible_truncation, reason = "Date.now() cabe em i64")]
fn now_ms() -> i64 {
    js_sys::Date::now() as i64
}

/// Quem está logado e as mesas em que é Mestre, com a marca de quais já têm a criatura. O texto é
/// JSON: `{"estado": "sem-conta" | "sem-sessao" | "sem-mesas" | "ok", "mesas": [{id, nome, dentro}]}`.
#[wasm_bindgen]
pub async fn conta_mesas(creature_id: String) -> Result<String, String> {
    let Some(config) = config() else {
        return Ok(json!({"estado": "sem-conta"}).to_string());
    };
    let client = Client::new(config, FetchTransport);
    let auth = Auth::new(BrowserStorage);
    let Ok(stored) = auth.session(&client, now_ms()).await else {
        return Ok(json!({"estado": "sem-sessao"}).to_string());
    };
    let (Some(session), Some(user)) = (stored.session(), stored.user_id().map(str::to_owned)) else {
        return Ok(json!({"estado": "sem-sessao"}).to_string());
    };
    let members = client
        .select(
            &session,
            &Select::<TableMember>::new()
                .columns("papel, mesa:mesas(id, nome)")
                .eq("user_id", &user)
                .eq("papel", "mestre"),
        )
        .await
        .map_err(|e| format!("Erro ao buscar suas mesas: {e}"))?;
    let mut tables: Vec<(String, String)> = members
        .into_iter()
        .filter_map(|m| m.table)
        .map(|t| (t.id, t.name))
        .collect();
    tables.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    if tables.is_empty() {
        return Ok(json!({"estado": "sem-mesas"}).to_string());
    }
    let has = client
        .select(
            &session,
            &Select::<TableCreature>::new()
                .columns("mesa_id")
                .eq("monstro_id", &creature_id)
                .is_in("mesa_id", tables.iter().map(|(id, _)| id.as_str())),
        )
        .await
        .map_err(|e| format!("Erro ao buscar suas mesas: {e}"))?;
    let inside: Vec<&str> = has.iter().map(|c| c.table_id.as_str()).collect();
    let list: Vec<_> = tables
        .iter()
        .map(|(id, name)| json!({"id": id, "nome": name, "dentro": inside.contains(&id.as_str())}))
        .collect();
    Ok(json!({"estado": "ok", "mesas": list}).to_string())
}

/// Marca e desmarca: `enter` e `leave` são listas JSON de ids de mesa.
#[wasm_bindgen]
pub async fn conta_salvar(creature_id: String, enter: String, leave: String) -> Result<String, String> {
    let (Some(config), enter, leave) = (
        config(),
        serde_json::from_str::<Vec<String>>(&enter).map_err(|e| e.to_string())?,
        serde_json::from_str::<Vec<String>>(&leave).map_err(|e| e.to_string())?,
    ) else {
        return Err("A área de contas ainda não está ligada neste site.".into());
    };
    let client = Client::new(config.clone(), FetchTransport);
    let stored = Auth::new(BrowserStorage)
        .session(&client, now_ms())
        .await
        .map_err(|_| "Entre na sua conta.".to_string())?;
    let session = stored.session().ok_or("Entre na sua conta.")?;
    let _ = storage_key(&config);
    if !enter.is_empty() {
        let rows: Vec<_> = enter
            .iter()
            .map(|id| json!({"mesa_id": id, "monstro_id": creature_id}))
            .collect();
        match client.write(&session, &Mutation::insert("mesa_criaturas", json!(rows))).await {
            Ok(_) => {}
            Err(e) if {
                let t = e.to_string().to_lowercase();
                t.contains("duplicate") || t.contains("unique")
            } => {}
            Err(e) => return Err(format!("Erro: {e}")),
        }
    }
    if !leave.is_empty() {
        client
            .write(
                &session,
                &Mutation::delete("mesa_criaturas")
                    .eq("monstro_id", &creature_id)
                    .is_in("mesa_id", leave.iter().map(String::as_str)),
            )
            .await
            .map_err(|e| format!("Erro: {e}"))?;
    }
    Ok(json!({"entrou": enter.len(), "saiu": leave.len()}).to_string())
}
