//! Os combates da mesa: no Escudo do mestre (tarefa 145, F6a), achar, abrir, encerrar, reabrir e mostrar aos jogadores; na
//! aba Grupo (F6b), a lista do que o Mestre mostrou ([`show_shared`]). Só há no site em Rust.
//!
//! A lista é do banco (`centelha-supabase`, `table_combats`), de qualquer Mestre da mesa. Só quem abriu um combate o conduz:
//! é dele o link da tela do Mestre e os botões de encerrar e reabrir; o segundo Mestre vê o combate e o link dos jogadores.
//! O lugar do bloco (o Escudo, sem aba nova) é hipótese até o autor responder: ele mora só no HTML da página e em quem
//! chama o `montar`.

#[cfg(target_arch = "wasm32")]
mod browser;
pub mod mine;
#[cfg(target_arch = "wasm32")]
pub use browser::{montar, montar_grupo};

use std::cell::Cell;

use centelha_supabase::{
    CombatMap, CombatsApi, NotOpened, Remote, SharedCombat, SharedCombatsApi, TableCombat,
};

use crate::{UNREACHABLE_TEXT, escape, login_url};

/// Os `id` dos elementos da página.
pub mod ids {
    pub const LIST: &str = "combates";
    /// A fala do bloco (`role="status"`): o que o último botão fez.
    pub const SAID: &str = "combates-fala";
    /// O formulário de abrir um combate, a lista dos mapas prontos dele e o botão, que nasce desligado.
    pub const NEW: &str = "combate-novo";
    pub const MAP: &str = "combate-mapa";
    pub const OPEN: &str = "combate-abrir";
    /// O link para "Meus mapas", escondido até o banco dizer que há onde guardá-los, e a frase dos que não estão na lista.
    pub const MINE: &str = "ir-mapas";
    pub const NOTE: &str = "combate-nota";
}

/// O que um botão da lista faz (o `data-ato` dele).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Copy,
    End,
    Reopen,
    /// Mostrar aos jogadores, ou trocar o nome com que eles o veem.
    Show,
    /// Tirar da lista dos jogadores.
    Unshow,
}

impl Act {
    pub fn read(value: &str) -> Option<Self> {
        [
            Self::Copy,
            Self::End,
            Self::Reopen,
            Self::Show,
            Self::Unshow,
        ]
        .into_iter()
        .find(|a| a.name() == value)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Copy => "link",
            Self::End => "encerrar",
            Self::Reopen => "reabrir",
            Self::Show => "mostrar",
            Self::Unshow => "tirar",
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
    /// `uiPerguntar`, com um campo de texto; nada, se a pessoa desiste.
    fn ask(
        &self,
        title: &str,
        message: &str,
        label: &str,
        value: &str,
        ok: &str,
    ) -> impl Future<Output = Option<String>>;
    /// Põe o texto na área de transferência; diz se deu.
    fn copy(&self, text: &str) -> impl Future<Output = bool>;
    /// A parte dos encerrados está aberta agora.
    fn ended_open(&self) -> bool;
    /// Leva o foco ao botão que ficou no lugar do que se clicou.
    fn focus(&self, combat: &str, act: Act);
    /// Leva o foco ao link que abre o combate.
    fn focus_link(&self, combat: &str);
    /// O texto do arquivo de um mapa pronto, byte a byte; nada, se ele não chegou.
    fn map_text(&self, url: &str) -> impl Future<Output = Option<String>>;
    /// A origem do site (`https://...`), para o link que se copia.
    fn origin(&self) -> String;
    /// `location.replace`.
    fn replace(&self, url: &str);
    /// O endereço da página com a busca (o `proximo=` da entrada).
    fn here(&self) -> String;
}

/// O arquivo de um mapa pronto. O `id` vem da lista da página.
pub fn map_url(base: &str, map: &str) -> String {
    format!("{base}assets/grid/mapas/{map}.json")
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
        if c.ended.is_none() {
            acts.push_str(&button(
                Act::Show,
                if c.shown.is_some() {
                    "Trocar o nome"
                } else {
                    "Mostrar aos jogadores"
                },
            ));
        }
        if c.shown.is_some() {
            acts.push_str(&button(Act::Unshow, "Tirar da lista dos jogadores"));
        }
    }
    if c.mine {
        acts.push_str(&if c.ended.is_none() {
            button(Act::End, "Encerrar")
        } else {
            button(Act::Reopen, "Reabrir")
        });
    } else {
        acts.push_str("<span class=\"cb-outro\">conduzido por outro Mestre</span>");
    }
    let seen = c.shown.as_ref().map_or_else(String::new, |s| {
        format!(
            " <span class=\"cb-quando cb-visto\">os jogadores veem como <b>{}</b></span>",
            escape(&s.name)
        )
    });
    format!(
        "<li class=\"cb-combate\" data-combate=\"{id}\"><span class=\"cb-quem\"><b>{map}</b> <span class=\"cb-quando\">{when}</span>{seen}</span><span class=\"bloco-acoes\">{acts}</span></li>"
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

/// O teto do nome no banco.
const NAME_MAX: usize = 80;

/// O nome que serve: sem as bordas, de 1 a [`NAME_MAX`] letras e sem caractere de controle.
fn good_name(text: &str) -> Option<&str> {
    let t = text.trim();
    let n = t.chars().count();
    ((1..=NAME_MAX).contains(&n) && !t.chars().any(char::is_control)).then_some(t)
}

/// A lista da aba Grupo: só o que o Mestre mostrou, com o link da página do jogador.
pub fn shared_html(rows: &[SharedCombat], date: &dyn Fn(&str) -> String, base: &str) -> String {
    if rows.is_empty() {
        return "<p class=\"vazio\">O Mestre ainda não mostrou nenhum combate.</p>".to_owned();
    }
    let of: Vec<String> = rows
        .iter()
        .map(|c| {
            let name = escape(&c.name);
            let since = escape(&date(&c.since));
            let state = if c.ended { ", encerrado" } else { "" };
            format!(
                "<li class=\"cb-combate\" data-combate=\"{}\"><span class=\"cb-quem\"><b>{name}</b> <span class=\"cb-quando\">desde {since}{state}</span></span><span class=\"bloco-acoes\"><a class=\"btn mini\" href=\"{}\" aria-label=\"Abrir: {name}, desde {since}{state}\">Abrir</a></span></li>",
                escape(&c.id),
                escape(&player_href(base, &c.id)),
            )
        })
        .collect();
    format!("<ul class=\"cb-lista\">{}</ul>", of.concat())
}

/// De quem é a vez de ler a lista do grupo. Cada volta à página avisa duas vezes (a página à vista e a janela com o foco) e
/// dá uma leitura; a que chega no meio de outra fica para o fim dela, que pode ser de antes do combate novo.
#[derive(Debug)]
pub struct Turn {
    away: Cell<bool>,
    busy: Cell<bool>,
    missed: Cell<bool>,
}

impl Default for Turn {
    /// A página que abre: à vista, com a primeira leitura em andamento.
    fn default() -> Self {
        Self {
            away: Cell::new(false),
            busy: Cell::new(true),
            missed: Cell::new(false),
        }
    }
}

impl Turn {
    /// A pessoa saiu da página.
    pub fn left(&self) {
        self.away.set(true);
    }

    /// Um aviso de volta. Diz se é hora de ler.
    pub fn back(&self) -> bool {
        if !self.away.replace(false) {
            return false;
        }
        let busy = self.busy.replace(true);
        if busy {
            self.missed.set(true);
        }
        !busy
    }

    /// A leitura acabou. Diz se é para ler mais uma vez.
    pub fn again(&self) -> bool {
        let missed = self.missed.replace(false);
        self.busy.set(missed);
        missed
    }
}

/// Lê a lista do grupo e a mostra. Devolve o que a tela tem agora.
///
/// Com `shown` (a lista que já está na tela), é a leitura de quem voltou à página, que ninguém pediu: a que falha, ou sem
/// sessão, deixa a lista como está, e a que não traz novidade não mexe na página.
pub async fn show_shared(
    page: &impl Page,
    api: &impl SharedCombatsApi,
    base: &str,
    table_id: &str,
    shown: Option<Vec<SharedCombat>>,
) -> Option<Vec<SharedCombat>> {
    let answer = api.shared_combats(table_id).await;
    let rows = match (answer, &shown) {
        (Remote::Ready(Ok(rows)), _) => rows,
        (_, Some(_)) => return shown,
        (other, None) => ready(page, base, other, |why| {
            page.html(&format!("<p class=\"erro\">{}</p>", escape(why)));
        })?,
    };
    if shown.as_ref() != Some(&rows) {
        page.html(&shared_html(&rows, &|iso| page.date(iso), base));
    }
    Some(rows)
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
        Act::Show | Act::Unshow => {
            return share(page, api, base, table_id, combat, act).await;
        }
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

/// Abre um combate no mapa pronto `map`. Devolve a lista nova. O combate nasce fora da lista dos jogadores.
///
/// Abrir não se repete sozinho: o servidor não reconhece o pedido repetido, e a segunda vez abriria outro combate. Sem a
/// confirmação dele, a lista se lê de novo e é ela quem diz.
pub async fn create(
    page: &impl Page,
    api: &impl CombatsApi,
    base: &str,
    table_id: &str,
    map: &str,
) -> Option<Vec<TableCombat>> {
    page.say("Abrindo o combate…");
    let text = page.map_text(&map_url(base, map)).await;
    let name = text
        .as_deref()
        .and_then(|t| serde_json::from_str::<CombatMap>(t).ok());
    let (Some(text), Some(CombatMap { name })) = (text, name) else {
        page.say("O mapa não chegou, e nada foi aberto. Confira a rede e tente de novo.");
        return None;
    };
    let answer = api.new_combat(table_id, &name, &text).await;
    opened(page, api, base, table_id, &name, answer).await
}

/// O fim de abrir um combate no mapa `name`, pronto ou do Mestre: a fala, a lista lida de novo e o foco no link dele.
async fn opened(
    page: &impl Page,
    api: &impl CombatsApi,
    base: &str,
    table_id: &str,
    name: &str,
    answer: Remote<Result<String, NotOpened>>,
) -> Option<Vec<TableCombat>> {
    let answer = match answer {
        Remote::Ready(r) => Remote::Ready(Ok(r)),
        Remote::Unreachable => Remote::Unreachable,
        Remote::NoSession => Remote::NoSession,
    };
    let (id, done) = match ready(page, base, answer, |why| page.say(why))? {
        Ok(id) => (
            Some(id),
            format!("Combate aberto: {name}. Os jogadores ainda não o veem na lista deles."),
        ),
        Err(no) if no.maybe => (None, no.text),
        Err(no) => {
            page.say(&no.text);
            return reread(page, api, base, table_id, "").await;
        }
    };
    page.say(&done);
    let rows = show(page, api, base, table_id, false, Some(&done)).await?;
    if let Some(id) = id {
        page.focus_link(&id);
    }
    Some(rows)
}

/// Mostrar aos jogadores, trocar o nome, ou tirar da lista. Dar o nome já mostra o combate ao grupo: a pergunta diz isso antes do
/// botão, para ninguém o revelar achando que só o batiza.
async fn share(
    page: &impl Page,
    api: &impl CombatsApi,
    base: &str,
    table_id: &str,
    combat: &TableCombat,
    act: Act,
) -> Option<Vec<TableCombat>> {
    let map = &combat.map.name;
    let typed;
    let (name, done) = if act == Act::Show {
        let was = combat.shown.as_ref().map(|s| s.name.as_str());
        typed = page
            .ask(
                if was.is_some() {
                    "Trocar o nome do combate"
                } else {
                    "Mostrar o combate aos jogadores"
                },
                if was.is_some() {
                    "O grupo inteiro já vê este combate na aba Grupo. O nome novo aparece no lugar do antigo."
                } else {
                    "O grupo inteiro passa a ver este combate na aba Grupo, com este nome, e a poder abri-lo."
                },
                "Nome que os jogadores veem",
                was.unwrap_or_default(),
                if was.is_some() {
                    "Trocar o nome"
                } else {
                    "Mostrar aos jogadores"
                },
            )
            .await?;
        let Some(name) = good_name(&typed) else {
            page.say("O nome tem de ter de 1 a 80 letras. O combate ficou como estava.");
            return None;
        };
        (
            Some(name),
            format!("Os jogadores veem o combate como {name}."),
        )
    } else {
        (
            None,
            format!("{map} saiu da lista dos jogadores. Quem tem o link ainda o abre."),
        )
    };
    page.say("Gravando…");
    let answer = api.show_combat(&combat.id, name).await;
    let refused = matches!(answer, Remote::Ready(Err(_)));
    if ready(page, base, answer, |why| page.say(why)).is_none() {
        if refused {
            return reread(page, api, base, table_id, &combat.id).await;
        }
        return None;
    }
    page.say(&done);
    let rows = show(
        page,
        api,
        base,
        table_id,
        combat.ended.is_some(),
        Some(&done),
    )
    .await?;
    // o encerrado que saiu da lista não tem como voltar a ela: o foco vai ao botão que ficou
    let left = if combat.ended.is_some() {
        Act::Reopen
    } else {
        Act::Show
    };
    page.focus(&combat.id, left);
    Some(rows)
}
