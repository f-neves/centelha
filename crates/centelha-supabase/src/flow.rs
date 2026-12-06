//! O fluxo da ficha na mesa e o XP, como o site atual os chama.
//!
//! A ficha de um personagem de mesa anda por três estados (`status`, migração 2):
//! `rascunho` (o dono edita), `enviado` (esperando o mestre) e `aprovado`
//! (travada). As passagens são funções do banco (`security definer`), chamadas
//! pelo `supabase-js` com `rpc(nome, { p_id, ... })` em `personagem.astro:404`
//! e `mesa/grupo.astro:399-412`. O XP mora em `personagem_xp` (`upsert`,
//! `personagem.astro:381`).
//!
//! A segurança é do banco (ADR 0007, R22): nada aqui decide quem pode. Cada
//! função confere sozinha e, se a passagem não vale, levanta
//! `nao permitido` (HTTP 400, código `P0001`); o site mostra
//! `'Erro: ' + error.message` ([`flow_error_text`]).
//!
//! | ação | função | quem pode (conferido no banco) | de, para |
//! |---|---|---|---|
//! | enviar | `enviar_ficha(p_id)` | o dono (`dono_id = auth.uid()`) | `rascunho` para `enviado` |
//! | cancelar o envio | `cancelar_envio(p_id)` | o dono | `enviado` para `rascunho` |
//! | aprovar | `aprovar_ficha(p_id)` | o mestre da mesa (`eh_mestre(mesa_id)`; a ficha tem de ter mesa) | qualquer estado para `aprovado` (grava `aprovado_em`, `aprovado_por`, limpa `revisao_nota`); o banco não exige `enviado` antes |
//! | devolver | `devolver_ficha(p_id, p_nota)` | o mestre da mesa | qualquer estado para `rascunho` (grava `revisao_nota`) |
//! | reabrir | `reabrir_ficha(p_id)` | o mestre da mesa | qualquer estado para `rascunho` (limpa `revisao_nota`) |
//!
//! O que o site atual mostra ao mestre: em `personagem.astro` o Aprovar aparece
//! em `rascunho` e `enviado` e some em `aprovado`, o Devolver só em `enviado` e
//! o Reabrir só em `aprovado` (`personagem.astro:419-433`); no Grupo, Aprovar e
//! Devolver só em `enviado` e Reabrir só em `aprovado` (`mesa/grupo.astro:333-337`).
//! A tela do Rust não deve supor que o banco trava o resto.
//!
//! O `personagem_xp` só o mestre da mesa escreve (`xp_insert` e `xp_update`,
//! migração 1; `xp_select`, migração 26: o dono e o mestre leem).

use serde_json::{Value, json};

use crate::client::Client;
use crate::config::Session;
use crate::error::Error;
use crate::http::Transport;
use crate::mutation::{Mutation, UpsertOptions};

/// A passagem de estado da ficha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetAction<'a> {
    /// O dono manda a ficha para o mestre (`enviar_ficha`).
    Submit,
    /// O dono tira a ficha da fila do mestre (`cancelar_envio`).
    CancelSubmission,
    /// O mestre aprova (`aprovar_ficha`).
    Approve,
    /// O mestre devolve ao dono com um recado, que pode ser vazio (`devolver_ficha`).
    ReturnToDraft { note: &'a str },
    /// O mestre reabre uma ficha aprovada para o dono editar (`reabrir_ficha`).
    Reopen,
}

impl SheetAction<'_> {
    /// O nome da função do banco.
    pub fn function(self) -> &'static str {
        match self {
            SheetAction::Submit => "enviar_ficha",
            SheetAction::CancelSubmission => "cancelar_envio",
            SheetAction::Approve => "aprovar_ficha",
            SheetAction::ReturnToDraft { .. } => "devolver_ficha",
            SheetAction::Reopen => "reabrir_ficha",
        }
    }
}

/// A chamada da passagem: `rpc(nome, { p_id, p_nota? })`, o `p_id` primeiro como no site.
pub fn sheet_action_mutation(character_id: &str, action: SheetAction<'_>) -> Mutation {
    let args = match action {
        SheetAction::ReturnToDraft { note } => json!({ "p_id": character_id, "p_nota": note }),
        _ => json!({ "p_id": character_id }),
    };
    Mutation::rpc(action.function(), Some(args))
}

/// O texto que o site mostra quando a chamada falha: `'Erro: ' + error.message`.
pub fn flow_error_text(e: &Error) -> String {
    let message = match e {
        Error::Http { message, .. } => message.clone(),
        Error::Transport { name, message } => crate::js_error_text(name, message),
        Error::Decode(m) => m.clone(),
    };
    format!("Erro: {message}")
}

/// O XP que o mestre escreve na caixa: `Math.max(0, +texto || 0)`. Texto vazio,
/// que não é número ou negativo vira 0; um número com fração segue com fração
/// (a coluna é inteira, e o banco recusa).
pub fn xp_from_input(text: &str) -> f64 {
    let n = js_number_of_text(text);
    if n.is_nan() || n == 0.0 {
        0.0
    } else {
        n.max(0.0)
    }
}

/// `+texto` do JavaScript (o `Number(texto)`): as bordas em branco caem (menos o
/// `U+0085`, que o JavaScript não tem por espaço), vazio é 0, as formas com
/// prefixo (`0x`, `0b`, `0o`) não aceitam sinal, e o resto é decimal.
fn js_number_of_text(text: &str) -> f64 {
    let t = text.trim_matches(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}');
    if t.is_empty() {
        return 0.0;
    }
    for (prefixes, radix) in [(["0x", "0X"], 16), (["0b", "0B"], 2), (["0o", "0O"], 8)] {
        if let Some(rest) = prefixes.iter().find_map(|p| t.strip_prefix(p)) {
            return radix_value(rest, radix).unwrap_or(f64::NAN);
        }
    }
    let (sign, body) = match t.as_bytes()[0] {
        b'-' => (-1.0, &t[1..]),
        b'+' => (1.0, &t[1..]),
        _ => (1.0, t),
    };
    if body == "Infinity" {
        return sign * f64::INFINITY;
    }
    let ok = body
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'))
        && body
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_digit() || b == b'.');
    if ok {
        body.parse::<f64>().map_or(f64::NAN, |x| sign * x)
    } else {
        f64::NAN
    }
}

fn radix_value(digits: &str, radix: u32) -> Option<f64> {
    if digits.is_empty() {
        return None;
    }
    let mut v = 0.0_f64;
    for c in digits.chars() {
        v = v * f64::from(radix) + f64::from(c.to_digit(radix)?);
    }
    Some(v)
}

/// O número como o `JSON.stringify` o escreve: o inteiro sem fração (`10`, e não
/// `10.0`) e, fora disso, o decimal; o que não é finito vira `null`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "só chega ao `as i64` o inteiro com módulo abaixo de 2^53: a conversão é exata"
)]
pub(crate) fn js_number_value(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
        Value::from(n as i64)
    } else {
        serde_json::Number::from_f64(n).map_or(Value::Null, Value::Number)
    }
}

/// A gravação do XP: `from('personagem_xp').upsert({ personagem_id, xp,
/// definido_por, atualizado_em }, { onConflict: 'personagem_id' })`. `xp` é o
/// número como o JavaScript o manda (em geral um inteiro); `set_by` é o `id` do
/// mestre (`user.id`) e `at` o instante em ISO 8601 (`new Date().toISOString()`).
pub fn set_xp_mutation(character_id: &str, xp: f64, set_by: &str, at: &str) -> Mutation {
    let row = json!({
        "personagem_id": character_id,
        "xp": js_number_value(xp),
        "definido_por": set_by,
        "atualizado_em": at,
    });
    Mutation::upsert(
        "personagem_xp",
        row,
        UpsertOptions {
            on_conflict: Some("personagem_id"),
            ignore_duplicates: false,
        },
    )
}

impl<T: Transport> Client<T> {
    /// Passa a ficha de estado (enviar, cancelar, aprovar, devolver, reabrir). A
    /// chamada não se repete; o banco confere quem pode e responde
    /// `nao permitido` quando a passagem não vale.
    pub async fn change_sheet_status(
        &self,
        session: &Session,
        character_id: &str,
        action: SheetAction<'_>,
    ) -> Result<(), Error> {
        self.write(session, &sheet_action_mutation(character_id, action))
            .await
            .map(|_| ())
    }

    /// Grava o XP do personagem (só o mestre da mesa; o banco confere).
    pub async fn set_character_xp(
        &self,
        session: &Session,
        character_id: &str,
        xp: f64,
        set_by: &str,
        at: &str,
    ) -> Result<(), Error> {
        self.write(session, &set_xp_mutation(character_id, xp, set_by, at))
            .await
            .map(|_| ())
    }
}
