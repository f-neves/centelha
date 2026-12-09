//! A tela de `mesas/` (Mesas / Fichas, tarefa 068): as fichas da pessoa, as mesas em que ela está, as duas
//! abas do telefone e as três ações (novo personagem, criar mesa, entrar por código).
//!
//! Port do `<script>` de `src/pages/mesas.astro` do site atual. Os elementos são os do HTML fixo que o
//! gerador escreve (`centelha-web`, `site/mesas_page.rs`); os `id` estão em [`ids`].
//!
//! Defeitos do site atual que não vêm junto (regra 9):
//! - o duplo clique numa ação criava duas fichas ou duas mesas: o botão fica desligado enquanto o pedido
//!   corre;
//! - as abas tinham o papel `tab` sem as setas do teclado: aqui as setas, `Home` e `End` trocam a aba;
//! - a sessão que não dá para renovar por falta de rede deixava "Carregando…" para sempre: aqui a página
//!   diz que não deu para falar com o servidor.
//!
//! Diferença temporária: o botão "Ver ficha resumida" não aparece até existir o card de leitura (depois da
//! F4a); o retrato, o nome e "Ver ficha completa" levam à ficha.

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::montar;

use centelha_supabase::{
    ActionResult, CREATING_CHARACTER_TEXT, CREATING_TABLE_TEXT, CharacterCard, EMPTY_CHARACTERS,
    EMPTY_TABLES, JOINING_TABLE_TEXT, Link, Loaded, MesasApi, TableCard, TableRole, tab_count,
};

pub use centelha_supabase::TAB_KEY;

/// Os `id` dos elementos da página.
pub mod ids {
    pub const LOADING: &str = "carregando";
    pub const CONTENT: &str = "mesas-conteudo";
    pub const CHARACTERS_TAB: &str = "mf-t-pers";
    pub const TABLES_TAB: &str = "mf-t-mesas";
    pub const CHARACTERS_COUNT: &str = "mf-n-pers";
    pub const TABLES_COUNT: &str = "mf-n-mesas";
    pub const NEW_CHARACTER: &str = "novo-pers";
    pub const CHARACTERS: &str = "lista-pers";
    pub const TABLES: &str = "lista";
    pub const CREATE_FORM: &str = "form-criar";
    pub const JOIN_FORM: &str = "form-entrar";
    pub const MESSAGE: &str = "msg";
}

/// A sessão guardada venceu e a rede não deixou renová-la.
pub const UNREACHABLE_TEXT: &str =
    "Não deu para falar com o servidor. Confira a conexão e tente de novo.";

/// Uma das duas abas do telefone (no notebook as duas colunas aparecem lado a lado).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Characters,
    Tables,
}

impl Tab {
    /// O valor guardado em [`TAB_KEY`] e no `data-p` do botão, o mesmo do site atual (R26).
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Tab::Characters => "pers",
            Tab::Tables => "mesas",
        }
    }

    /// A aba de um valor guardado: só `mesas` escolhe as mesas; qualquer outro, as fichas.
    #[must_use]
    pub fn from_key(key: Option<&str>) -> Tab {
        if key == Some("mesas") {
            Tab::Tables
        } else {
            Tab::Characters
        }
    }

    /// A classe da caixa do conteúdo quando esta aba está escolhida.
    #[must_use]
    pub fn class(self) -> &'static str {
        match self {
            Tab::Characters => "aba-pers",
            Tab::Tables => "aba-mesas",
        }
    }

    /// A aba depois de uma tecla na lista das abas (`KeyboardEvent.key`), ou nada se a tecla não troca.
    #[must_use]
    pub fn after_key(self, key: &str) -> Option<Tab> {
        match key {
            "ArrowLeft" | "ArrowRight" => Some(match self {
                Tab::Characters => Tab::Tables,
                Tab::Tables => Tab::Characters,
            }),
            "Home" => Some(Tab::Characters),
            "End" => Some(Tab::Tables),
            _ => None,
        }
    }
}

/// Uma das três ações; o botão dela fica desligado enquanto o pedido corre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    NewCharacter,
    CreateTable,
    JoinTable,
}

/// O que a tela pede à página. O navegador implementa com os elementos de [`ids`]; o teste, com uma lista
/// do que foi pedido.
pub trait Page {
    /// Esconde o "Carregando…" e mostra as colunas.
    fn show_content(&self);
    /// Troca o "Carregando…" por um aviso de erro (a página não abriu).
    fn loading_failed(&self, text: &str);
    /// O HTML da lista de fichas.
    fn set_characters(&self, html: &str);
    /// O HTML da lista de mesas; `any`: há pelo menos uma mesa (a classe `tem-mesas`).
    fn set_tables(&self, html: &str, any: bool);
    /// O número na aba (vazio quando é zero).
    fn set_count(&self, tab: Tab, text: &str);
    /// A linha de mensagem; `error` pinta de erro.
    fn say(&self, text: &str, error: bool);
    /// Liga ou desliga o botão da ação.
    fn set_busy(&self, action: Action, busy: bool);
    /// Mostra a aba (a classe da caixa, `aria-selected` e o `tabindex` dos botões).
    fn show_tab(&self, tab: Tab);
    /// Põe o foco no botão da aba.
    fn focus_tab(&self, tab: Tab);
    /// A aba guardada no aparelho (o valor de [`TAB_KEY`]).
    fn stored_tab(&self) -> Option<String>;
    /// Guarda a aba no aparelho.
    fn store_tab(&self, key: &str);
    /// Vai para outra página (`location.href`).
    fn go(&self, url: &str);
    /// Vai para a entrada sem deixar esta página no histórico (`location.replace`).
    fn replace(&self, url: &str);
    /// O caminho desta página com a consulta (`location.pathname + location.search`).
    fn here(&self) -> String;
}

// ------------------------------------------------------------ o desenho

/// O texto escapado para o HTML, como o `esc` do site atual (`&`, `<`, `>` e `"`).
#[must_use]
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

fn link(page: &'static str, id: &str, base: &str) -> String {
    Link {
        page,
        id: Some(id.to_owned()),
    }
    .href(base)
}

/// Um cartão de ficha: o retrato (ou `◈`), o nome, o conceito e onde a ficha está, tudo levando à ficha.
#[must_use]
pub fn character_card(card: &CharacterCard, base: &str) -> String {
    let href = escape(&link(centelha_supabase::CHARACTER_PAGE, &card.id, base));
    let art = match &card.portrait {
        Some(src) => format!(
            "<img src=\"{}\" alt=\"\" style=\"{}\" loading=\"lazy\" />",
            escape(src),
            escape(&card.portrait_style)
        ),
        None => "<span class=\"pc-vazio\" aria-hidden=\"true\">◈</span>".to_owned(),
    };
    let concept = card
        .concept
        .as_deref()
        .filter(|c| !c.is_empty())
        .map(|c| format!("<span class=\"pc-conceito\">{}</span>", escape(c)))
        .unwrap_or_default();
    format!(
        "<article class=\"pers-card\"><a class=\"pc-alvo\" href=\"{href}\"><span class=\"retrato-frame pc-frame\">{art}</span><span class=\"pc-nome cinzel\">{name}</span>{concept}<span class=\"pc-onde\">{place}</span></a><span class=\"pc-acoes\"><a class=\"pc-b\" href=\"{href}\">Ver ficha completa</a></span></article>",
        name = escape(&card.name),
        place = escape(&card.place),
    )
}

/// A lista de fichas: os cartões, o texto de vazio ou o erro da leitura.
#[must_use]
pub fn characters_html(list: &Result<Vec<CharacterCard>, String>, base: &str) -> String {
    match list {
        Err(e) => format!("<p class=\"erro\">{}</p>", escape(e)),
        Ok(cards) if cards.is_empty() => {
            let mut out = String::from("<p class=\"muted\">");
            for (text, bold) in EMPTY_CHARACTERS {
                if bold {
                    out.push_str(&format!("<strong>{}</strong>", escape(text)));
                } else {
                    out.push_str(&escape(text));
                }
            }
            out.push_str("</p>");
            out
        }
        Ok(cards) => {
            let inner: String = cards.iter().map(|c| character_card(c, base)).collect();
            format!("<div class=\"pers-grid\">{inner}</div>")
        }
    }
}

/// Um cartão de mesa: o papel, o nome, a descrição e, para o mestre, o código de convite. O mestre vai ao
/// Escudo (`mesa`), o jogador ao Grupo (`mesa/grupo`).
#[must_use]
pub fn table_card(card: &TableCard, base: &str) -> String {
    let href = escape(&link(card.destination(), &card.id, base));
    let role = match card.role {
        TableRole::GameMaster => "p-mestre",
        TableRole::Player => "p-jogador",
    };
    let description = card
        .description
        .as_deref()
        .map(|d| format!("<span class=\"mesa-desc\">{}</span>", escape(d)))
        .unwrap_or_default();
    let code = card
        .invite_code
        .as_deref()
        .map(|c| {
            format!(
                "<span class=\"mesa-cod\">Convite: <code>{}</code></span>",
                escape(c)
            )
        })
        .unwrap_or_default();
    format!(
        "<a class=\"mesa-card\" href=\"{href}\"><span class=\"papel {role}\">{label}</span><span class=\"mesa-nome cinzel\">{name}</span>{description}{code}</a>",
        label = card.role.label(),
        name = escape(&card.name),
    )
}

/// A lista de mesas: os cartões, o texto de vazio ou o erro da leitura.
#[must_use]
pub fn tables_html(list: &Result<Vec<TableCard>, String>, base: &str) -> String {
    match list {
        Err(e) => format!("<p class=\"erro\">{}</p>", escape(e)),
        Ok(cards) if cards.is_empty() => format!("<p class=\"muted\">{}</p>", escape(EMPTY_TABLES)),
        Ok(cards) => {
            let inner: String = cards.iter().map(|c| table_card(c, base)).collect();
            format!("<div class=\"mesa-grid\">{inner}</div>")
        }
    }
}

/// O texto com os caracteres fora de `A-Z a-z 0-9 - _ . ! ~ * ' ( )` em `%XX` (UTF-8), como o
/// `encodeURIComponent` do navegador.
#[must_use]
pub fn encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A entrada com a volta para esta página: `entrar/?proximo=<caminho com a consulta>`, como o
/// `exigirLogin` do site atual e o `account.js`.
#[must_use]
pub fn login_url(base: &str, here: &str) -> String {
    format!("{base}entrar/?proximo={}", encode_component(here))
}

// ------------------------------------------------------------ o fluxo

/// Escolhe a aba: mostra e guarda no aparelho.
pub fn choose_tab<P: Page>(page: &P, tab: Tab) {
    page.show_tab(tab);
    page.store_tab(tab.key());
}

/// Uma tecla na lista das abas: troca e leva o foco para a aba nova. Devolve se a tecla foi usada.
pub fn tab_key<P: Page>(page: &P, current: Tab, key: &str) -> bool {
    let Some(next) = current.after_key(key) else {
        return false;
    };
    choose_tab(page, next);
    page.focus_tab(next);
    true
}

/// Abre a página: lê as duas listas e as desenha. Devolve `true` quando a página ficou pronta para as ações;
/// `false` quando foi para a entrada ou não deu para abrir.
pub async fn load<P: Page, A: MesasApi>(page: &P, api: &A, base: &str) -> bool {
    match api.load().await {
        Loaded::NoSession => {
            page.replace(&login_url(base, &page.here()));
            false
        }
        Loaded::Unreachable => {
            page.loading_failed(UNREACHABLE_TEXT);
            false
        }
        Loaded::Ready(lists) => {
            page.show_content();
            choose_tab(page, Tab::from_key(page.stored_tab().as_deref()));
            if let Ok(cards) = &lists.characters {
                page.set_count(Tab::Characters, &tab_count(cards.len()));
            }
            page.set_characters(&characters_html(&lists.characters, base));
            if let Ok(cards) = &lists.tables {
                page.set_count(Tab::Tables, &tab_count(cards.len()));
            }
            let any = lists.tables.as_ref().is_ok_and(|t| !t.is_empty());
            page.set_tables(&tables_html(&lists.tables, base), any);
            true
        }
    }
}

async fn act<P: Page>(
    page: &P,
    base: &str,
    action: Action,
    waiting: &str,
    run: impl Future<Output = ActionResult>,
) {
    page.set_busy(action, true);
    page.say(waiting, false);
    match run.await {
        ActionResult::Done { page: to, id } => {
            // o botão fica desligado: a página já está saindo
            page.go(&link(to, &id, base));
        }
        ActionResult::Failed(text) => {
            page.say(&text, true);
            page.set_busy(action, false);
        }
        ActionResult::NoSession => page.replace(&login_url(base, &page.here())),
        ActionResult::Unreachable => {
            page.say(UNREACHABLE_TEXT, true);
            page.set_busy(action, false);
        }
    }
}

/// "+ Novo Personagem": a ficha em branco e, dando certo, a página dela.
pub async fn new_character<P: Page, A: MesasApi>(page: &P, api: &A, base: &str) {
    act(
        page,
        base,
        Action::NewCharacter,
        CREATING_CHARACTER_TEXT,
        api.create_character(),
    )
    .await;
}

/// "Criar": a mesa nova e, dando certo, o Escudo dela.
pub async fn create_table<P: Page, A: MesasApi>(
    page: &P,
    api: &A,
    base: &str,
    name: &str,
    description: &str,
) {
    act(
        page,
        base,
        Action::CreateTable,
        CREATING_TABLE_TEXT,
        api.create_table(name, description),
    )
    .await;
}

/// "Entrar": entra pelo código e, dando certo, vai à mesa.
pub async fn join_table<P: Page, A: MesasApi>(page: &P, api: &A, base: &str, code: &str) {
    act(
        page,
        base,
        Action::JoinTable,
        JOINING_TABLE_TEXT,
        api.join_table(code),
    )
    .await;
}
