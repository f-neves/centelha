//! Os textos de erro do Grupo da mesa, como o site atual os escreve.
//!
//! O banco levanta exceções de texto sem acento e em tom de log (`nao permitido`,
//! `codigo invalido ou ficha ja assumida`), e o PostgREST responde com mensagens
//! suas (`column ... does not exist`, `Could not find ... in the schema cache`).
//! A tela de hoje troca algumas por frase de gente; o resto vai como
//! `'Erro: ' + error.message`, que é o [`crate::flow_error_text`]. Aqui estão as
//! trocas, como funções puras sobre o [`Error`] (a mensagem do banco; num erro de
//! transporte ou de leitura, a mensagem que o transporte deu).
//!
//! Paridade: `tests/parity/group-text.json`, gerado por `tools/parity/group-text.mjs`,
//! que **corta cada trecho do arquivo da fonte** (e para se ele mudou) e o executa
//! com 64 mensagens. Nenhum texto foi inventado: os que a fonte não troca ficam
//! como a mensagem do banco, igual ao site.
//!
//! | função | quando (a mensagem casa, sem distinguir maiúscula de minúscula ASCII) | texto | fonte |
//! |---|---|---|---|
//! | [`record_strikes_error_text`] | `gravar_lances` (coluna da migração 30 ausente) | `A coluna gravar_lances ainda não existe. Rode supabase/migracao-30.sql.` | `mesa/grupo.astro:227` |
//! | [`starting_xp_error_text`] | `xp_inicial` (coluna da migração 8 ausente) | `A coluna xp_inicial ainda não existe. Rode supabase/migracao-8.sql.` | `mesa/grupo.astro:239` |
//! | [`create_slot_error_text`] | `criar_vaga` ou `function` (migração 12 ausente) | `As fichas de vaga chegam com a migração 12. Rode supabase/migracao-12.sql no SQL Editor.` | `mesa/grupo.astro:576` |
//! | [`claim_sheet_error_text`] | `function` ou `reivindicar_ficha` | `As fichas de vaga chegam com a migração 12.` | `mesa/grupo.astro:632` |
//! | | `codigo invalido` ou `ja assumida` | `Código não encontrado. Confira os seis caracteres, ou peça outro ao mestre.` | |
//! | | `entre na mesa` | `Entre na mesa primeiro, com o código de convite que o mestre passou.` | |
//! | | qualquer outra | a mensagem sem o prefixo até o primeiro `:` (e os espaços depois dele), **sem** `Erro:` | |
//! | [`set_reveal_error_text`] | `combate_visao`, `criatura_visao`, `mapa_visao`, `grupo_fisico`, `revelar`, `visivel_jogadores`, `does not exist` ou `schema cache` | `O painel de revelação chega com a migração 14. Rode supabase/migracao-14.sql no SQL Editor do Supabase.` | `mesa-revelacao.ts:164` com `semMigracao14` (`mesa-core.ts:691`) |
//! | [`delete_character_refused_text`] | a exclusão voltou sem linha (a policy escondeu a ficha) | `O banco recusou a exclusão. Excluir a ficha de outra pessoa é permissão de mestre a partir da migração 13: rode supabase/migracao-13.sql no SQL Editor do Supabase.` | `mesa/grupo.astro:425` |
//!
//! Fora das trocas, todas as outras chamadas do Grupo (`atribuir_ficha`, `liberar_ficha`,
//! `regerar_codigo_vaga`, o papel e a remoção de membro, o aviso do resumo) mostram
//! `'Erro: ' + error.message`: use o [`crate::flow_error_text`]. A consulta das fichas
//! (`grupo.astro:257`) volta a uma consulta sem as colunas da vaga quando a mensagem
//! casa `vaga`; isso é um caminho da tela, não um texto, e fica com ela.
//!
//! Os textos falam de rodar arquivos `.sql` no editor do Supabase porque é o que o
//! site de hoje diz; a tela do Rust pode escolher outra redação, mas então a
//! paridade deixa de valer para ela.

use std::borrow::Cow;

use crate::error::Error;
use crate::write::is_js_space;

/// A mensagem do erro, como o site a lê em `error.message` (o erro de rede do
/// `postgrest-js` é `nome: mensagem`).
pub(crate) fn message(e: &Error) -> Cow<'_, str> {
    match e {
        Error::Http { message, .. } => Cow::Borrowed(message),
        Error::Transport { name, message } => Cow::Owned(crate::js_error_text(name, message)),
        Error::Decode(m) => Cow::Borrowed(m),
    }
}

/// `/texto/i.test(mensagem)` do JavaScript para um texto só de ASCII: a caixa só
/// muda nas letras ASCII (as outras letras não casam com as ASCII, nem a `K` do
/// Kelvin nem o `ſ`).
pub(crate) fn has(message: &str, needle: &str) -> bool {
    message
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

fn prefixed(message: &str) -> String {
    format!("Erro: {message}")
}

/// Ligar ou desligar a gravação dos lances falhou (`grupo.astro:227`).
pub fn record_strikes_error_text(e: &Error) -> String {
    let message = message(e);
    let m = message.as_ref();
    if has(m, "gravar_lances") {
        "A coluna gravar_lances ainda não existe. Rode supabase/migracao-30.sql.".to_owned()
    } else {
        prefixed(m)
    }
}

/// Gravar o XP inicial falhou (`grupo.astro:239`).
pub fn starting_xp_error_text(e: &Error) -> String {
    let message = message(e);
    let m = message.as_ref();
    if has(m, "xp_inicial") {
        "A coluna xp_inicial ainda não existe. Rode supabase/migracao-8.sql.".to_owned()
    } else {
        prefixed(m)
    }
}

/// Criar a vaga falhou (`grupo.astro:576`).
pub fn create_slot_error_text(e: &Error) -> String {
    let message = message(e);
    let m = message.as_ref();
    if has(m, "criar_vaga") || has(m, "function") {
        "As fichas de vaga chegam com a migração 12. Rode supabase/migracao-12.sql no SQL Editor."
            .to_owned()
    } else {
        prefixed(m)
    }
}

/// Assumir a vaga pelo código falhou (`grupo.astro:632`). Sem `Erro:` na frente:
/// o texto vai para a linha de erro do diálogo do código.
pub fn claim_sheet_error_text(e: &Error) -> String {
    let message = message(e);
    let m = message.as_ref();
    if has(m, "function") || has(m, "reivindicar_ficha") {
        "As fichas de vaga chegam com a migração 12.".to_owned()
    } else if has(m, "codigo invalido") || has(m, "ja assumida") {
        "Código não encontrado. Confira os seis caracteres, ou peça outro ao mestre.".to_owned()
    } else if has(m, "entre na mesa") {
        "Entre na mesa primeiro, com o código de convite que o mestre passou.".to_owned()
    } else {
        strip_prefix(m)
    }
}

/// `m.replace(/^.*?:\s*/, '')`: tira o começo até o primeiro `:` e os espaços que
/// vêm depois. O `.` do JavaScript não passa por quebra de linha (`\n`, `\r`,
/// `U+2028`, `U+2029`): se ela vier antes do primeiro `:`, nada é tirado.
fn strip_prefix(m: &str) -> String {
    for (i, c) in m.char_indices() {
        if matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
            return m.to_owned();
        }
        if c == ':' {
            return m[i + 1..].trim_start_matches(is_js_space).to_owned();
        }
    }
    m.to_owned()
}

/// Gravar o que a mesa revela falhou (`mesa-revelacao.ts:164`).
pub fn set_reveal_error_text(e: &Error) -> String {
    let message = message(e);
    let m = message.as_ref();
    if without_migration_14(m) {
        "O painel de revelação chega com a migração 14. Rode supabase/migracao-14.sql no SQL Editor do Supabase."
            .to_owned()
    } else {
        prefixed(m)
    }
}

/// `semMigracao14` (`mesa-core.ts:691`): a mensagem fala de coluna ou relação que falta.
fn without_migration_14(m: &str) -> bool {
    [
        "combate_visao",
        "criatura_visao",
        "mapa_visao",
        "grupo_fisico",
        "revelar",
        "visivel_jogadores",
        "does not exist",
        "schema cache",
    ]
    .iter()
    .any(|needle| has(m, needle))
}

/// O que se mostra quando a exclusão da ficha não apagou linha nenhuma, ou seja,
/// [`crate::Client::delete_character`] voltou `false` (`grupo.astro:425`).
pub fn delete_character_refused_text() -> &'static str {
    "O banco recusou a exclusão. Excluir a ficha de outra pessoa é permissão de mestre a partir da migração 13: rode supabase/migracao-13.sql no SQL Editor do Supabase."
}
