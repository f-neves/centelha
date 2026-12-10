//! Salvar e agir na ficha salva (`personagem.astro` do site atual, tarefa 087, a parte de dados da F4b e da F4c):
//! o autosalvamento dos quatro textos e da ficha, o XP do mestre e os botões do fluxo, com os textos e a ordem
//! do que a página faz. As escritas em si (`update`, `upsert`, `rpc`) já existiam e têm paridade própria
//! (`postgrest-write.json`, `flow.rs`); aqui está o que a **página** monta e decide.
//!
//! | o quê | chamada do site atual | aqui |
//! |---|---|---|
//! | salvar um texto (debounce de 700 ms) | `update({ [campo]: valor }).eq('id', id)` | [`Client::save_text`], [`TextField`] |
//! | salvar a ficha (debounce de 900 ms) | `update({ ficha, resumo?, nome, conceito, atualizado_em }).eq('id', id)` | [`Client::save_sheet`] |
//! | o XP do mestre | `upsert({ personagem_id, xp, definido_por, atualizado_em }, { onConflict })` | [`Client::save_xp`] |
//! | as cinco ações | `rpc(fn, { p_id, ...args })`, `'Erro: ' + message` ou recarregar | [`Client::run_flow`], [`flow_buttons`] |
//!
//! O que é da tela e fica de fora: o debounce, o "Salvo" que some em 1,2 s, o `setTimeout` de 700 ms antes de
//! recarregar, o `confirm` do XP estourado e o recado da devolução (a tela pergunta, com os textos daqui, e passa
//! a resposta). Como na página, quem falha ao **salvar** (texto, ficha) não avisa ninguém: o `error` nunca é lido.
//!
//! Paridade: `tests/parity/character-save.json`, de `tools/parity/character-save.mjs`, que roda o `main()` do
//! `personagem.astro` de verdade e dispara os ouvintes (os textos, o salvar da ficha, o XP e os botões) contra o
//! `postgrest-js` real com o `fetch` trocado.

use serde_json::{Value, json};

use crate::character_page::{CharacterView, DEFAULT_NAME, DRAFT};
use crate::client::Client;
use crate::config::Session;
use crate::flow::{SheetAction, flow_error_text, xp_from_input};
use crate::http::Transport;
use crate::mutation::Mutation;
use crate::session::js_truthy;
use crate::tables_page::js_text;

/// Os quatro textos ao lado da ficha (`data-campo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextField {
    Description,
    History,
    Background,
    Notes,
}

impl TextField {
    /// O nome da coluna em `personagens`.
    pub fn column(self) -> &'static str {
        match self {
            TextField::Description => "descricao",
            TextField::History => "historia",
            TextField::Background => "background",
            TextField::Notes => "anotacoes",
        }
    }
}

/// O aviso que a página escreve depois de salvar um texto (`personagem.astro:310`) e por quanto tempo ele fica, em
/// milissegundos (`setTimeout(..., 1200)`). A tela usa as duas constantes.
pub const SAVED_LABEL: &str = "Salvo";
pub const SAVED_LABEL_MS: u32 = 1200;
/// O texto da linha do XP depois de salvar (a tela recarrega 700 ms depois).
pub const XP_SAVED_TEXT: &str = "XP salvo (recarregando…)";
/// O recarregamento depois do XP salvo e da ação do fluxo, em milissegundos (`setTimeout(..., 700)` do XP).
pub const XP_RELOAD_MS: u32 = 700;
/// O diálogo do XP estourado (`uiConfirmar`): o título e o botão (o texto vem de [`over_budget_text`]).
pub const OVER_BUDGET_TITLE: &str = "Aprovar ficha";
pub const OVER_BUDGET_OK: &str = "Aprovar assim mesmo";
/// O diálogo do recado da devolução (`uiPerguntar`).
pub const RETURN_PROMPT_LABEL: &str = "Recado para o jogador";
pub const RETURN_PROMPT_TITLE: &str = "Devolver ficha";
pub const RETURN_PROMPT_MESSAGE: &str =
    "A ficha volta a rascunho e o jogador vê o recado no topo da página.";
pub const RETURN_PROMPT_PLACEHOLDER: &str = "O que precisa ser ajustado…";
pub const RETURN_PROMPT_OK: &str = "Devolver";

// ------------------------------------------------------------ o instante

/// `new Date(ms).toISOString()` do JavaScript (UTC, com milissegundos), para os anos de 0000 a 9999.
pub fn iso_from_ms(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let rest = ms.rem_euclid(86_400_000);
    // dias desde 1970-01-01 para ano, mês e dia (o algoritmo civil de Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rest / 3_600_000,
        rest / 60_000 % 60,
        rest / 1000 % 60,
        rest % 1000
    )
}

// ------------------------------------------------------------ a ficha

/// `S[chave] ?? S.id?.[chave]`.
fn pick(sheet: &Value, key: &str) -> Value {
    match sheet.get(key) {
        Some(v) if !v.is_null() => v.clone(),
        _ => sheet
            .get("id")
            .and_then(|i| i.get(key))
            .cloned()
            .unwrap_or(Value::Null),
    }
}

/// O que `salvarFicha` grava: `{ ficha, resumo?, nome, conceito, atualizado_em }`, nessa ordem. `fallback_name` é
/// o nome que o personagem tinha ao abrir (`pers.nome`).
pub fn sheet_update_mutation(
    character_id: &str,
    sheet: &Value,
    summary: Option<&Value>,
    fallback_name: Option<&str>,
    at: &str,
) -> (Mutation, Value) {
    let name = {
        let picked = pick(sheet, "nome");
        if js_truthy(&picked) {
            picked
        } else {
            match fallback_name {
                Some(n) if !n.is_empty() => json!(n),
                _ => json!(DEFAULT_NAME),
            }
        }
    };
    let concept = {
        let picked = pick(sheet, "conceito");
        if js_truthy(&picked) {
            picked
        } else {
            json!("")
        }
    };
    let mut body = serde_json::Map::new();
    body.insert("ficha".into(), sheet.clone());
    if let Some(s) = summary.filter(|s| js_truthy(s)) {
        body.insert("resumo".into(), s.clone());
    }
    body.insert("nome".into(), name.clone());
    body.insert("conceito".into(), concept);
    body.insert("atualizado_em".into(), json!(at));
    (
        Mutation::update("personagens", Value::Object(body)).eq("id", character_id),
        name,
    )
}

// ------------------------------------------------------------ os botões

/// O que um botão do fluxo faz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowKind {
    Submit,
    CancelSubmission,
    Approve,
    ReturnToDraft,
    Reopen,
}

/// Um botão da linha do XP (`status-acoes`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowButton {
    pub label: &'static str,
    /// O botão principal (`btn primary`).
    pub primary: bool,
    pub kind: FlowKind,
}

/// Os botões que a página põe, na ordem: o jogador (quando não é também o mestre) vê enviar ou cancelar o
/// envio; o mestre vê aprovar (fora de `aprovado`), devolver (só `enviado`) e reabrir (só `aprovado`).
pub fn flow_buttons(view: &CharacterView) -> Vec<FlowButton> {
    let button = |label, primary, kind| FlowButton {
        label,
        primary,
        kind,
    };
    let mut out = Vec::new();
    let status = view.status.as_str();
    if view.is_owner && !view.is_game_master {
        if status == DRAFT {
            out.push(button("Enviar para aprovação", true, FlowKind::Submit));
        } else if status == "enviado" {
            out.push(button("Cancelar envio", false, FlowKind::CancelSubmission));
        }
    }
    if view.is_game_master {
        if status != "aprovado" {
            out.push(button("Aprovar", true, FlowKind::Approve));
        }
        if status == "enviado" {
            out.push(button(
                "Devolver com recado",
                false,
                FlowKind::ReturnToDraft,
            ));
        }
        if status == "aprovado" {
            out.push(button("Reabrir para edição", false, FlowKind::Reopen));
        }
    }
    out
}

/// `parseInt(texto, 10)` do JavaScript: o inteiro do começo do texto (com sinal), ou nada.
pub fn js_parse_int(text: &str) -> Option<i64> {
    let t =
        text.trim_start_matches(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}');
    let (negative, digits) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let end = digits.bytes().take_while(u8::is_ascii_digit).count();
    let n: i64 = digits[..end].parse().ok()?;
    Some(if negative { -n } else { n })
}

/// O aviso do XP estourado, se vale: `parseInt(xpRem || '0', 10) < 0`. Devolve o `rem` quando é negativo; a
/// tela pergunta com [`over_budget_text`] e só chama o aprovar se a pessoa confirmar.
pub fn over_budget(remaining_text: &str) -> Option<i64> {
    js_parse_int(remaining_text).filter(|r| *r < 0)
}

/// O texto do `confirm` do XP estourado.
pub fn over_budget_text(remaining: i64) -> String {
    format!("Atenção: XP estourado (restam {remaining}). Aprovar mesmo assim?")
}

// ------------------------------------------------------------ as chamadas

/// O XP que o mestre salvou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XpSave {
    /// Gravou: a linha diz [`XP_SAVED_TEXT`] e a tela recarrega depois de [`XP_RELOAD_MS`].
    Saved,
    /// Não gravou: o texto da linha (`Erro: ...`, em vermelho).
    Failed(String),
}

/// A ação do fluxo que correu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlowOutcome {
    /// Deu certo: a tela recarrega.
    Reload,
    /// Não deu: o texto do aviso (`Erro: ...`).
    Failed(String),
}

impl<T: Transport> Client<T> {
    /// Salva um dos quatro textos. A falha não aparece (o `error` nunca é lido).
    pub async fn save_text(
        &self,
        session: &Session,
        character_id: &str,
        field: TextField,
        value: &str,
    ) {
        let m = Mutation::update("personagens", json!({ field.column(): value }))
            .eq("id", character_id);
        let _ = self.write(session, &m).await;
    }

    /// Salva a ficha, com o resumo (`None` quando o cálculo do resumo falhou). Devolve o nome que ficou, que a
    /// página escreve no cabeçalho e na trilha. A falha do banco não aparece.
    pub async fn save_sheet(
        &self,
        session: &Session,
        character_id: &str,
        sheet: &Value,
        summary: Option<&Value>,
        fallback_name: Option<&str>,
        now_ms: i64,
    ) -> String {
        let (m, name) = sheet_update_mutation(
            character_id,
            sheet,
            summary,
            fallback_name,
            &iso_from_ms(now_ms),
        );
        let _ = self.write(session, &m).await;
        js_text(&name)
    }

    /// Salva o XP que o mestre escreveu na caixa (`Math.max(0, +texto || 0)`).
    pub async fn save_xp(
        &self,
        session: &Session,
        user_id: &str,
        character_id: &str,
        input: &str,
        now_ms: i64,
    ) -> XpSave {
        match self
            .set_character_xp(
                session,
                character_id,
                xp_from_input(input),
                user_id,
                &iso_from_ms(now_ms),
            )
            .await
        {
            Ok(()) => XpSave::Saved,
            Err(e) => XpSave::Failed(flow_error_text(&e)),
        }
    }

    /// Roda uma ação do fluxo.
    pub async fn run_flow(
        &self,
        session: &Session,
        character_id: &str,
        action: SheetAction<'_>,
    ) -> FlowOutcome {
        match self
            .change_sheet_status(session, character_id, action)
            .await
        {
            Ok(()) => FlowOutcome::Reload,
            Err(e) => FlowOutcome::Failed(flow_error_text(&e)),
        }
    }
}

/// O que a tela da ficha pede ao pacote da conta para salvar e agir. Cada chamada devolve o que deu ou
/// [`crate::Remote::NoSession`] e [`crate::Remote::Unreachable`].
pub trait SaveApi {
    /// Salva um texto.
    fn save_text(
        &self,
        character_id: &str,
        field: TextField,
        value: &str,
    ) -> impl Future<Output = crate::Remote<()>>;
    /// Salva a ficha; devolve o nome que ficou.
    fn save_sheet(
        &self,
        character_id: &str,
        sheet: &Value,
        summary: Option<&Value>,
        fallback_name: Option<&str>,
    ) -> impl Future<Output = crate::Remote<String>>;
    /// Salva o XP do mestre.
    fn save_xp(
        &self,
        character_id: &str,
        input: &str,
    ) -> impl Future<Output = crate::Remote<XpSave>>;
    /// Roda uma ação do fluxo.
    fn run_flow(
        &self,
        character_id: &str,
        action: SheetAction<'_>,
    ) -> impl Future<Output = crate::Remote<FlowOutcome>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_iso_time_is_the_one_of_javascript() {
        assert_eq!(iso_from_ms(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_from_ms(1_800_000_000_000), "2027-01-15T08:00:00.000Z");
        assert_eq!(iso_from_ms(951_782_400_123), "2000-02-29T00:00:00.123Z");
        assert_eq!(iso_from_ms(-1), "1969-12-31T23:59:59.999Z");
        assert_eq!(iso_from_ms(4_102_444_799_999), "2099-12-31T23:59:59.999Z");
    }

    #[test]
    fn the_name_falls_back_to_the_one_the_character_had_and_then_to_the_default() {
        let body = |sheet: Value, fallback: Option<&str>| {
            let (_, name) = sheet_update_mutation("id", &sheet, None, fallback, "t");
            name
        };
        assert_eq!(body(json!({"nome": "Kael"}), Some("Antes")), json!("Kael"));
        assert_eq!(body(json!({"nome": ""}), Some("Antes")), json!("Antes"));
        assert_eq!(body(json!({}), Some("")), json!("Personagem"));
        assert_eq!(body(json!({}), None), json!("Personagem"));
        assert_eq!(body(json!({"id": {"nome": "Ana"}}), None), json!("Ana"));
    }

    #[test]
    fn the_summary_goes_only_when_it_is_truthy_like_the_page() {
        let sheet = json!({"nome": "X"});
        let has = |summary: Option<&Value>| {
            let (m, _) = sheet_update_mutation("id", &sheet, summary, None, "t");
            let cfg = crate::Config::new("https://a.invalid", "k");
            let req = m.request(&cfg, &Session::new("t"));
            req.body.unwrap().contains("\"resumo\"")
        };
        assert!(has(Some(&json!({"a": 1}))));
        assert!(has(Some(&json!({}))));
        assert!(!has(None));
        assert!(!has(Some(&Value::Null)));
        assert!(!has(Some(&json!(0))));
        assert!(!has(Some(&json!(""))));
    }

    #[test]
    fn parse_int_reads_the_start_of_the_text() {
        assert_eq!(js_parse_int("-3"), Some(-3));
        assert_eq!(js_parse_int(" 12 pontos"), Some(12));
        assert_eq!(js_parse_int("+7"), Some(7));
        assert_eq!(js_parse_int("abc"), None);
        assert_eq!(js_parse_int(""), None);
        assert_eq!(js_parse_int("-"), None);
        assert_eq!(over_budget("-5"), Some(-5));
        assert_eq!(over_budget("0"), None);
        assert_eq!(over_budget("3"), None);
        assert_eq!(over_budget("-0"), None);
        assert_eq!(over_budget("xyz"), None);
    }
}
