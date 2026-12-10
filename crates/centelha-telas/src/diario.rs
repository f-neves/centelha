//! O Diário da mesa (F10, `mesa/diario.astro` do site atual): as sessões e as anotações avulsas. O mestre escreve
//! (sessão nova, nota nova, cada campo com o salvar automático, publicar o resumo, compartilhar a nota, excluir);
//! o jogador lê o que foi publicado e compartilhado.
//!
//! Os pedidos, os textos e o que cada resposta vira são do `centelha-supabase` (`diary_page`, com paridade contra o
//! script do `diario.astro`); aqui está o HTML de cada lista (os moldes do site atual, com tudo escapado) e a ordem
//! das coisas. Quem abre a mesa (o cabeçalho, o papel) é a casca da mesa; esta tela recebe o [`DiaryContext`].
//!
//! Como no site atual, o que falha ao editar (um campo, publicar, excluir) não avisa: o pedido não lê o erro. Só a
//! sessão nova e a nota nova abrem o erro. As duas listas são lidas uma depois da outra (o site atual as pedia
//! juntas, com `Promise.all`); o que cada uma mostra não muda.

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::montar;

use centelha_supabase::{
    Created, DELETE_NOTE_TEXT, DELETE_NOTE_TITLE, DELETE_OK, DELETE_SESSION_TEXT,
    DELETE_SESSION_TITLE, DiaryApi, DiaryContext, DiaryEdit, MasterNote, MasterSession, NotesRead,
    PlayerNote, PlayerSession, Remote, SessionsRead,
};

use crate::{UNREACHABLE_TEXT, escape, login_url};

/// Os `id` dos elementos da página.
pub mod ids {
    /// A dica do mestre sobre o resumo e as notas.
    pub const SESSIONS_TIP: &str = "ss-dica";
    pub const SESSIONS_ACTIONS: &str = "ss-acoes";
    pub const SESSIONS: &str = "ss-lista";
    pub const NOTES_ACTIONS: &str = "nt-acoes";
    pub const NOTES: &str = "nt-lista";
    /// Os botões que o mestre ganha.
    pub const NEW_SESSION: &str = "ss-nova";
    pub const NEW_NOTE: &str = "nt-nova";
}

/// Qual das duas listas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    Sessions,
    Notes,
}

/// O que a tela faz na página. A de verdade é o DOM; o teste usa uma de mentira.
pub trait Page {
    /// O HTML de um elemento (só com texto escapado). Depois de trocar uma lista, a página liga os campos e os
    /// botões dos cartões.
    fn html(&self, id: &str, html: &str);
    /// Esconde ou mostra um elemento.
    fn hidden(&self, id: &str, hidden: bool);
    /// `uiConfirmar` com `perigo`: verdadeiro só se a pessoa confirmar.
    fn confirm(&self, text: &str, title: &str, ok: &str) -> impl Future<Output = bool>;
    /// `uiErro`.
    fn error(&self, text: &str);
    /// `location.replace`.
    fn replace(&self, url: &str);
    /// O endereço da página com a busca (o `proximo=` da entrada).
    fn here(&self) -> String;
}

/// O aviso de `avisoMigracao` (`mesa-core.ts`).
#[must_use]
pub fn migration_html(what: &str) -> String {
    format!(
        "<div class=\"aviso\"><strong>{} ainda não existe no banco.</strong>\n    <p class=\"muted\">Rode <code>supabase/migracao-11.sql</code> no SQL Editor do Supabase para ligar esta aba.</p></div>",
        escape(what)
    )
}

fn empty_html(text: &str) -> String {
    format!("<p class=\"vazio\">{}</p>", escape(text))
}

fn error_html(text: &str) -> String {
    format!("<p class=\"erro\">{}</p>", escape(text))
}

fn master_session_html(s: &MasterSession) -> String {
    let private = if s.published { "" } else { "privada" };
    let checked = if s.published { "checked" } else { "" };
    format!(
        "<article class=\"ss-card {private}\" data-ss=\"{id}\">\
<div class=\"ss-cab\">\
<span class=\"ss-n\">Sessão {number}</span>\
<input class=\"ss-tit\" data-k=\"titulo\" value=\"{title}\" placeholder=\"Título da sessão\" />\
<input type=\"date\" class=\"ss-data\" data-k=\"data\" value=\"{date}\" />\
<input type=\"number\" class=\"ss-xp\" data-k=\"xp\" value=\"{xp}\" min=\"0\" step=\"5\" title=\"XP concedido\" />\
</div>\
<div class=\"ss-corpo\">\
<div class=\"ss-campo\"><h4>Resumo <span class=\"muted\">(o grupo lê)</span></h4>\
<textarea data-k=\"resumo\" rows=\"5\" placeholder=\"O que aconteceu, do ponto de vista da mesa.\">{summary}</textarea></div>\
<div class=\"ss-campo\"><h4>Notas <span class=\"muted\">(só você)</span></h4>\
<textarea data-k=\"notas\" rows=\"5\" placeholder=\"O que você viu por trás: o que funcionou, o que reaproveitar.\">{notes}</textarea></div>\
<div class=\"ss-campo ss-ganchos\"><h4>Para a próxima</h4>\
<textarea data-k=\"ganchos\" rows=\"2\" placeholder=\"Ganchos, promessas feitas, o que está a caminho.\">{hooks}</textarea></div>\
</div>\
<div class=\"ss-pe\">\
<label class=\"chk-in\"><input type=\"checkbox\" class=\"ss-vis\" {checked} /> publicar o resumo</label>\
<span class=\"salvo ss-salvo\"></span>\
<span class=\"espaco\"></span>\
<button class=\"btn-fant perigo ss-rm\">Excluir sessão</button>\
</div>\
</article>",
        id = escape(&s.id),
        number = escape(&s.number),
        title = escape(&s.title),
        date = escape(&s.date),
        xp = s.xp,
        summary = escape(&s.summary),
        notes = escape(&s.notes),
        hooks = escape(&s.hooks),
    )
}

fn player_session_html(s: &PlayerSession) -> String {
    let date = s.date.as_deref().map_or_else(String::new, |d| {
        format!(" <small class=\"muted\">{}</small>", escape(d))
    });
    let xp = s.xp_line.as_deref().map_or_else(String::new, |x| {
        format!("<p class=\"muted ss-xp-ro\">{}</p>", escape(x))
    });
    format!(
        "<article class=\"ss-card\"><div class=\"ss-ro\"><h3>{}{date}</h3><p>{}</p>{xp}</div></article>",
        escape(&s.heading),
        escape(&s.summary)
    )
}

fn master_note_html(n: &MasterNote) -> String {
    let private = if n.shared { "" } else { "privada" };
    let checked = if n.shared { "checked" } else { "" };
    format!(
        "<div class=\"nt-card {private}\" data-nt=\"{id}\">\
<input class=\"nt-tit\" data-k=\"titulo\" value=\"{title}\" placeholder=\"Título\" />\
<textarea class=\"nt-txt\" data-k=\"corpo\" rows=\"4\" placeholder=\"Anotações…\">{body}</textarea>\
<div class=\"nt-pe\">\
<label class=\"chk-in\"><input type=\"checkbox\" class=\"nt-vis\" {checked} /> compartilhar com os jogadores</label>\
<span class=\"salvo nt-salvo\"></span>\
<span class=\"espaco\"></span>\
<button class=\"btn-fant perigo nt-rm\">Excluir</button>\
</div>\
</div>",
        id = escape(&n.id),
        title = escape(&n.title),
        body = escape(&n.body),
    )
}

fn player_note_html(n: &PlayerNote) -> String {
    // o site atual escrevia estes dois com `style=`; aqui são classes com o mesmo CSS
    format!(
        "<div class=\"nt-card nt-ro\"><h3>{}</h3><p>{}</p></div>",
        escape(&n.title),
        escape(&n.body)
    )
}

/// O HTML da lista das sessões.
#[must_use]
pub fn sessions_html(read: &SessionsRead) -> String {
    match read {
        SessionsRead::NoMigration => migration_html(centelha_supabase::SESSIONS_WHAT),
        SessionsRead::Failed(m) => error_html(m),
        SessionsRead::Empty(t) => empty_html(t),
        SessionsRead::Master(list) => list.iter().map(master_session_html).collect(),
        SessionsRead::Player(list) => list.iter().map(player_session_html).collect(),
    }
}

/// O HTML da lista das anotações.
#[must_use]
pub fn notes_html(read: &NotesRead) -> String {
    match read {
        NotesRead::Failed(m) => error_html(m),
        NotesRead::Empty(t) => empty_html(t),
        NotesRead::Master(list) => list.iter().map(master_note_html).collect(),
        NotesRead::Player(list) => list.iter().map(player_note_html).collect(),
    }
}

/// Os botões do mestre no cabeçalho de cada lista.
pub const NEW_SESSION_HTML: &str =
    "<button class=\"btn primary mini\" id=\"ss-nova\">+ nova sessão</button>";
pub const NEW_NOTE_HTML: &str =
    "<button class=\"btn primary mini\" id=\"nt-nova\">+ nova nota</button>";

fn to_login(page: &impl Page, base: &str) {
    page.replace(&login_url(base, &page.here()));
}

/// Lê e escreve uma lista. Devolve falso quando a sessão acabou (a página já foi para a entrada).
pub async fn reload(
    page: &impl Page,
    api: &impl DiaryApi,
    base: &str,
    ctx: &DiaryContext,
    list: List,
) -> bool {
    let (id, html) = match list {
        List::Sessions => match api.sessions(ctx).await {
            Remote::Ready(r) => (ids::SESSIONS, sessions_html(&r)),
            Remote::NoSession => {
                to_login(page, base);
                return false;
            }
            Remote::Unreachable => (ids::SESSIONS, error_html(UNREACHABLE_TEXT)),
        },
        List::Notes => match api.notes(ctx).await {
            Remote::Ready(r) => (ids::NOTES, notes_html(&r)),
            Remote::NoSession => {
                to_login(page, base);
                return false;
            }
            Remote::Unreachable => (ids::NOTES, error_html(UNREACHABLE_TEXT)),
        },
    };
    page.html(id, &html);
    true
}

/// Abre o Diário: o mestre ganha a dica e os dois botões; as duas listas são lidas.
pub async fn open(page: &impl Page, api: &impl DiaryApi, base: &str, ctx: &DiaryContext) {
    if ctx.is_master {
        page.hidden(ids::SESSIONS_TIP, false);
        page.html(ids::SESSIONS_ACTIONS, NEW_SESSION_HTML);
        page.html(ids::NOTES_ACTIONS, NEW_NOTE_HTML);
    }
    if reload(page, api, base, ctx, List::Sessions).await {
        reload(page, api, base, ctx, List::Notes).await;
    }
}

/// "+ nova sessão" (`today` é `AAAA-MM-DD`, em UTC) ou "+ nova nota": criou, a lista é lida de novo; não criou,
/// abre o erro.
pub async fn create(
    page: &impl Page,
    api: &impl DiaryApi,
    base: &str,
    ctx: &DiaryContext,
    list: List,
    today: &str,
) {
    let created = match list {
        List::Sessions => api.new_session(ctx, today).await,
        List::Notes => api.new_note(ctx).await,
    };
    match created {
        Remote::Ready(Created::Done) => {
            reload(page, api, base, ctx, list).await;
        }
        Remote::Ready(Created::Failed(text)) => page.error(&text),
        Remote::NoSession => to_login(page, base),
        Remote::Unreachable => page.error(UNREACHABLE_TEXT),
    }
}

/// Uma edição (um campo, publicar, compartilhar): grava sem avisar o que o banco respondeu. Devolve verdadeiro
/// quando o pedido saiu (o salvar automático então mostra "Salvo", como no site atual); sem sessão, a página vai
/// para a entrada.
pub async fn edit(page: &impl Page, api: &impl DiaryApi, base: &str, change: &DiaryEdit) -> bool {
    match api.edit(change).await {
        Remote::Ready(()) => true,
        Remote::NoSession => {
            to_login(page, base);
            false
        }
        Remote::Unreachable => false,
    }
}

/// "Excluir sessão" ou "Excluir" da nota: pergunta; confirmado, apaga e lê a lista de novo.
pub async fn delete(
    page: &impl Page,
    api: &impl DiaryApi,
    base: &str,
    ctx: &DiaryContext,
    list: List,
    id: &str,
) {
    let (text, title, change) = match list {
        List::Sessions => (
            DELETE_SESSION_TEXT,
            DELETE_SESSION_TITLE,
            DiaryEdit::DeleteSession { id: id.to_owned() },
        ),
        List::Notes => (
            DELETE_NOTE_TEXT,
            DELETE_NOTE_TITLE,
            DiaryEdit::DeleteNote { id: id.to_owned() },
        ),
    };
    if !page.confirm(text, title, DELETE_OK).await {
        return;
    }
    if edit(page, api, base, &change).await {
        reload(page, api, base, ctx, list).await;
    }
}
