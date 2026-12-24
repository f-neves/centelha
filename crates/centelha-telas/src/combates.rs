//! Os combates da mesa no Escudo do mestre (tarefa 145, F6a): achar, abrir, encerrar e reabrir. Só há no site em Rust.
//!
//! A lista é do banco (`centelha-supabase`, `table_combats`), de qualquer Mestre da mesa. Só quem abriu um combate o conduz:
//! é dele o link da tela do Mestre e os botões de encerrar e reabrir; o segundo Mestre vê o combate e o link dos jogadores.
//! O lugar do bloco (o Escudo, sem aba nova) é hipótese até o autor responder: ele mora só no HTML da página e em quem
//! chama o `montar`.

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::montar;

use centelha_supabase::{CombatsApi, Remote, TableCombat};

use crate::{UNREACHABLE_TEXT, escape, login_url};

/// Os `id` dos elementos da página.
pub mod ids {
    pub const LIST: &str = "combates";
    /// A fala do bloco (`role="status"`): o que o último botão fez.
    pub const SAID: &str = "combates-fala";
}

/// O que um botão da lista faz (o `data-ato` dele).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Copy,
    End,
    Reopen,
}

impl Act {
    pub fn read(value: &str) -> Option<Self> {
        [Self::Copy, Self::End, Self::Reopen]
            .into_iter()
            .find(|a| a.name() == value)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Copy => "link",
            Self::End => "encerrar",
            Self::Reopen => "reabrir",
        }
    }
}

/// O que a tela faz na página. A de verdade é o DOM; o teste usa uma de mentira.
pub trait Page {
    /// O HTML da lista (só com texto escapado).
    fn html(&self, html: &str);
    /// A fala do bloco.
    fn say(&self, text: &str);
    /// O dia e a hora do banco, no fuso e na escrita de quem lê.
    fn date(&self, iso: &str) -> String;
    /// `uiConfirmar`.
    fn confirm(&self, title: &str, message: &str, ok: &str) -> impl Future<Output = bool>;
    /// Põe o texto na área de transferência; diz se deu.
    fn copy(&self, text: &str) -> impl Future<Output = bool>;
    /// A parte dos encerrados está aberta agora.
    fn ended_open(&self) -> bool;
    /// Leva o foco ao botão que ficou no lugar do que se clicou.
    fn focus(&self, combat: &str, act: Act);
    /// A origem do site (`https://...`), para o link que se copia.
    fn origin(&self) -> String;
    /// `location.replace`.
    fn replace(&self, url: &str);
    /// O endereço da página com a busca (o `proximo=` da entrada).
    fn here(&self) -> String;
}

/// O link da tela do Mestre.
pub fn master_href(base: &str, combat: &str) -> String {
    format!("{base}mesa/combate/?id={combat}")
}

/// O link da página do jogador: o mesmo para todos.
pub fn player_href(base: &str, combat: &str) -> String {
    format!("{base}mesa/jogador/?id={combat}")
}

fn row_html(c: &TableCombat, date: &dyn Fn(&str) -> String, base: &str) -> String {
    let (id, map) = (escape(&c.id), escape(&c.map.name));
    let opened = escape(&date(&c.created));
    let when = c.ended.as_ref().map_or_else(
        || format!("aberto em {opened}"),
        |e| format!("aberto em {opened}, encerrado em {}", escape(&date(e))),
    );
    // o nome acessível diz de que combate é o botão: na lista há vários iguais
    let button = |act: Act, text: &str| {
        format!(
            "<button type=\"button\" class=\"btn mini\" data-ato=\"{}\" aria-label=\"{text}: {map}, {when}\">{text}</button>",
            act.name()
        )
    };
    let mut acts = String::new();
    if c.mine {
        acts.push_str(&format!(
            "<a class=\"btn mini\" href=\"{}\" aria-label=\"Abrir: {map}, {when}\">Abrir</a>",
            escape(&master_href(base, &c.id))
        ));
    }
    acts.push_str(&button(Act::Copy, "Copiar o link dos jogadores"));
    if c.mine {
        acts.push_str(&if c.ended.is_none() {
            button(Act::End, "Encerrar")
        } else {
            button(Act::Reopen, "Reabrir")
        });
    } else {
        acts.push_str("<span class=\"cb-outro\">conduzido por outro Mestre</span>");
    }
    format!(
        "<li class=\"cb-combate\" data-combate=\"{id}\"><span class=\"cb-quem\"><b>{map}</b> <span class=\"cb-quando\">{when}</span></span><span class=\"bloco-acoes\">{acts}</span></li>"
    )
}

/// A lista: os abertos à vista e os encerrados recolhidos (`show_ended`: à vista também, porque se acabou de mexer num).
pub fn list_html(
    rows: &[TableCombat],
    date: &dyn Fn(&str) -> String,
    base: &str,
    show_ended: bool,
) -> String {
    if rows.is_empty() {
        return "<p class=\"vazio\">Esta mesa ainda não tem combates.</p>".to_owned();
    }
    let list = |ended: bool| -> (usize, String) {
        let of: Vec<String> = rows
            .iter()
            .filter(|c| c.ended.is_some() == ended)
            .map(|c| row_html(c, date, base))
            .collect();
        (
            of.len(),
            format!("<ul class=\"cb-lista\">{}</ul>", of.concat()),
        )
    };
    let (open, mut html) = list(false);
    if open == 0 {
        "<p class=\"vazio\">Nenhum combate aberto.</p>".clone_into(&mut html);
    }
    let (ended, done) = list(true);
    if ended > 0 {
        html.push_str(&format!(
            "<details class=\"cb-fim\"{}><summary>Encerrados ({ended})</summary>{done}</details>",
            if show_ended { " open" } else { "" }
        ));
    }
    html
}

/// O que a leitura ou o botão deu: o valor, ou nada (a página foi para a entrada, ou a fala disse por quê).
fn ready<T>(
    page: &impl Page,
    base: &str,
    r: Remote<Result<T, String>>,
    why: impl FnOnce(&str),
) -> Option<T> {
    match r {
        Remote::Ready(Ok(v)) => return Some(v),
        Remote::Ready(Err(text)) => why(&text),
        Remote::Unreachable => why(UNREACHABLE_TEXT),
        Remote::NoSession => page.replace(&login_url(base, &page.here())),
    }
    None
}

/// Lê a lista e a mostra. Devolve o que leu. `done` é o que o botão acabou de fazer: a lista já está na tela, e a leitura que
/// falha a deixa como está e diz as duas coisas.
pub async fn show(
    page: &impl Page,
    api: &impl CombatsApi,
    base: &str,
    table_id: &str,
    show_ended: bool,
    done: Option<&str>,
) -> Option<Vec<TableCombat>> {
    let rows = ready(page, base, api.combats(table_id).await, |why| {
        if let Some(done) = done {
            page.say(&format!("{done} A lista não se atualizou. {why}"));
        } else {
            page.html(&format!("<p class=\"erro\">{}</p>", escape(why)));
        }
    })?;
    draw(page, base, &rows, show_ended);
    Some(rows)
}

/// Escreve a lista. A parte dos encerrados que estava aberta continua aberta.
fn draw(page: &impl Page, base: &str, rows: &[TableCombat], show_ended: bool) {
    let open = show_ended || page.ended_open();
    page.html(&list_html(rows, &|iso| page.date(iso), base, open));
}

/// O servidor recusou, ou não disse se gravou: a lista da tela pode estar velha (o combate sumiu, outro Mestre o abriu, ele já
/// foi encerrado), e com ela os botões. Lê de novo, sem apagar a fala da recusa. Se a leitura também falha, a lista fica.
async fn reread(
    page: &impl Page,
    api: &impl CombatsApi,
    base: &str,
    table_id: &str,
    combat: &str,
) -> Option<Vec<TableCombat>> {
    let Remote::Ready(Ok(rows)) = api.combats(table_id).await else {
        return None;
    };
    draw(page, base, &rows, false);
    if let Some(c) = rows.iter().find(|c| c.id == combat) {
        page.focus(
            &c.id,
            match (c.mine, &c.ended) {
                (false, _) => Act::Copy,
                (true, None) => Act::End,
                (true, Some(_)) => Act::Reopen,
            },
        );
    }
    Some(rows)
}

/// O clique num botão da lista. Devolve a lista nova, se mudou.
pub async fn act(
    page: &impl Page,
    api: &impl CombatsApi,
    base: &str,
    table_id: &str,
    combat: &TableCombat,
    act: Act,
) -> Option<Vec<TableCombat>> {
    let map = &combat.map.name;
    let end = match act {
        Act::Copy => {
            let link = format!("{}{}", page.origin(), player_href(base, &combat.id));
            page.say(&if page.copy(&link).await {
                format!("Link dos jogadores copiado: {map}.")
            } else {
                format!("O navegador não deixou copiar. O link dos jogadores é: {link}")
            });
            return None;
        }
        Act::End => {
            let sure = page
                .confirm(
                    "Encerrar o combate",
                    &format!(
                        "Encerrar o combate em {map}? Ninguém mais age nele até você reabrir. Nada se apaga."
                    ),
                    "Encerrar",
                )
                .await;
            if !sure {
                return None;
            }
            true
        }
        Act::Reopen => false,
    };
    page.say(if end { "Encerrando…" } else { "Reabrindo…" });
    let answer = api.end_combat(&combat.id, end).await;
    let refused = matches!(answer, Remote::Ready(Err(_)));
    if ready(page, base, answer, |why| page.say(why)).is_none() {
        if refused {
            return reread(page, api, base, table_id, &combat.id).await;
        }
        return None;
    }
    let done = format!(
        "Combate {}: {map}.",
        if end { "encerrado" } else { "reaberto" }
    );
    page.say(&done);
    let rows = show(page, api, base, table_id, end, Some(&done)).await?;
    page.focus(&combat.id, if end { Act::Reopen } else { Act::End });
    Some(rows)
}
