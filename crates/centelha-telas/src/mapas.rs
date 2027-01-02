//! "Meus mapas" (ADR 0023): a lista dos mapas que o Mestre desenhou nesta mesa, em `mesa/mapas/`. Novo, partir de um mapa
//! pronto, abrir um arquivo, baixar, duplicar, renomear, apagar e abrir um combate. Com `&desenho=` no endereço, a mesma página
//! abre o mapa no editor ([`editor`]).
//!
//! Aqui estão o desenho e a ordem dos passos; o que se pede ao banco é do `centelha-supabase` ([`DrawingsApi`]), e o que se faz
//! com o texto do mapa, do `centelha-mapas`.
//!
//! - **Só o Mestre.** Quem não é vê uma frase, e a página não pede nada ao banco ([`refuse`]). A trava de verdade é a do banco.
//! - **O que o editor não conhece não se perde.** O mapa trancado se baixa e se duplica com o texto como está; não vira combate,
//!   e o arquivo assim não entra.
//! - **Sigilo.** O texto do combate chega ao navegador do jogador e sai sem o nome do mapa. O nome vai à parte, para a lista
//!   dos combates do Mestre.

#[cfg(target_arch = "wasm32")]
mod browser;
pub mod editor;
pub mod guide;
#[cfg(target_arch = "wasm32")]
mod paint;
#[cfg(target_arch = "wasm32")]
mod picture;
pub mod spare;
#[cfg(target_arch = "wasm32")]
mod studio;
#[cfg(target_arch = "wasm32")]
pub use browser::montar;

use std::future::Future;

use centelha_mapas::file::{MAX_BYTES, read, without_guide, write};
use centelha_mapas::make::{combat_text, download_text, from_map_text};
use centelha_mapas::{Drawing, Opened, Problem};
use centelha_supabase::{
    DRAWING_NAME_MAX, DrawingError, DrawingFault, DrawingsApi, Remote, TableDrawing, WholeDrawing,
    drawing_name,
};

use crate::combates::{map_url, master_href};
use crate::{UNREACHABLE_TEXT, encode_component, escape, login_url};

/// Os `id` da página.
pub mod ids {
    /// O formulário do mapa novo e o botão do arquivo: escondidos até a lista chegar.
    pub const TOOLS: &str = "mapas-novo";
    /// O nome do mapa novo.
    pub const NAME: &str = "mapas-nome";
    /// De onde ele parte: vazio (em branco) ou o nome do arquivo de um mapa pronto.
    pub const FROM: &str = "mapas-origem";
    /// O botão que escolhe um arquivo, e o campo dele.
    pub const OPEN: &str = "mapas-abrir";
    pub const FILE: &str = "mapas-arquivo";
    /// A lista.
    pub const LIST: &str = "mapas-lista";
    /// A fala dos botões, e o link que às vezes vem com ela.
    pub const SAID: &str = "mapas-fala";
    pub const LINK: &str = "mapas-link";
    /// As imagens de fundo sem uso: a parte inteira, escondida até a lista chegar, o botão que as confere, a lista delas e a fala.
    pub const SPARE: &str = "mapas-sobras";
    pub const SPARE_FIND: &str = "mapas-sobras-ver";
    pub const SPARE_LIST: &str = "mapas-sobras-lista";
    pub const SPARE_SAID: &str = "mapas-sobras-fala";
    /// A parte da lista e a do editor: uma por vez.
    pub const LISTING: &str = "mapas-bloco";
    pub const EDITOR: &str = "mapa-editor";
    /// O nome do mapa aberto, a volta à lista, a fala e o link dela.
    pub const TITLE: &str = "mapa-nome";
    pub const BACK: &str = "mapa-voltar";
    pub const EDITOR_SAID: &str = "mapa-fala";
    pub const EDITOR_LINK: &str = "mapa-link";
    /// O que aparece quando outra aba salvou antes, e o botão que abre o que está lá.
    pub const CLASH: &str = "mapa-conflito";
    pub const REOPEN: &str = "mapa-reabrir";
    /// As ferramentas, o desenho, o quadro ao lado e a lista de erros.
    pub const WORK: &str = "mapa-trabalho";
    pub const CANVAS: &str = "mapa-tela";
    pub const PANEL: &str = "mapa-quadro";
    pub const NOTES: &str = "mapa-erros";
    /// O campo que escolhe a imagem de fundo.
    pub const IMAGE: &str = "mapa-imagem";
}

/// O maior arquivo que a página lê, em bytes. O `mapa.json` é mais comprido que o desenho dele, que tem o teto do banco.
pub const FILE_MAX: usize = 4 * 1024 * 1024;

/// O mapa em branco, em centímetros: 20 × 15 m.
const BLANK: (i32, i32) = (2000, 1500);

const TOO_BIG: &str = "O mapa ficou grande demais: o máximo é 1 MB.";
const BAD_NAME: &str = "Dê um nome ao mapa, de 1 a 120 letras.";

/// O que o botão de um mapa faz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Fight,
    Download,
    Copy,
    Rename,
    Delete,
}

impl Act {
    const ALL: [(Self, &'static str, &'static str); 5] = [
        (Self::Fight, "combate", "Abrir combate"),
        (Self::Download, "baixar", "Baixar"),
        (Self::Copy, "duplicar", "Duplicar"),
        (Self::Rename, "renomear", "Renomear"),
        (Self::Delete, "apagar", "Apagar"),
    ];

    /// O ato pelo `data-ato`.
    pub fn read(value: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, name, _)| *name == value)
            .map(|(act, ..)| *act)
    }
}

/// O que a tela pede à página.
pub trait Page {
    /// Escreve a lista.
    fn html(&self, html: &str);
    /// Mostra ou esconde o que cria mapas.
    fn tools(&self, on: bool);
    /// A fala dos botões, com o link que vem depois dela (o endereço e o texto), se há um.
    fn say(&self, text: &str, link: Option<(&str, &str)>);
    /// A data, na hora de quem lê.
    fn date(&self, iso: &str) -> String;
    fn confirm(&self, title: &str, message: &str, ok: &str) -> impl Future<Output = bool>;
    /// A pergunta com um campo. Devolve o que a pessoa escreveu, ou nada, se desistiu.
    fn ask(
        &self,
        title: &str,
        label: &str,
        value: &str,
        ok: &str,
    ) -> impl Future<Output = Option<String>>;
    /// O foco no Editar do mapa, que não muda nada; sem o mapa na lista, no nome do mapa novo.
    fn focus(&self, drawing: &str);
    /// O texto de um arquivo do site.
    fn file_text(&self, url: &str) -> impl Future<Output = Option<String>>;
    /// Entrega um arquivo à pessoa. Diz se o navegador deixou.
    fn download(&self, name: &str, text: &str) -> bool;
    /// Um `id` novo (UUID).
    fn new_id(&self) -> String;
    /// A fala das imagens sem uso, ao lado delas: a da lista fica longe, no alto.
    fn spare_said(&self, text: &str);
    /// Escreve a lista das imagens sem uso.
    fn spares(&self, html: &str);
    /// Mostra a imagem na linha dela.
    fn picture(&self, file: &str, bytes: &[u8]);
    /// Se a hora do banco, em ISO, passou há mais de um dia. A que não se lê, não.
    fn day_old(&self, iso: &str) -> bool;
    fn replace(&self, url: &str);
    fn here(&self) -> String;
}

/// A mesa aberta: o caminho base do site e o `id` dela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub base: String,
    pub id: String,
}

/// A lista da mesa.
pub fn list_href(table: &Table) -> String {
    format!(
        "{}mesa/mapas?id={}",
        table.base,
        encode_component(&table.id)
    )
}

/// O editor, com o mapa aberto.
pub fn edit_href(table: &Table, drawing: &str) -> String {
    format!("{}&desenho={}", list_href(table), encode_component(drawing))
}

/// O que os botões usam.
#[derive(Debug)]
pub struct Desk<'a, P, A> {
    pub page: &'a P,
    pub api: &'a A,
    pub table: &'a Table,
}

/// O tamanho em KB, para cima.
fn size_text(bytes: u64) -> String {
    format!("{} KB", bytes.div_ceil(1024).max(1))
}

fn row_html(d: &TableDrawing, date: &dyn Fn(&str) -> String, table: &Table) -> String {
    let (id, name) = (escape(&d.id), escape(&d.name));
    let when = format!(
        "mudado em {}, {}",
        escape(&date(&d.changed)),
        size_text(d.size)
    );
    // o nome acessível diz de que mapa é o botão: na lista há vários iguais
    let acts: String = Act::ALL
        .iter()
        .map(|(_, act, text)| {
            format!(
                "<button type=\"button\" class=\"btn mini\" data-ato=\"{act}\" aria-label=\"{text}: {name}\">{text}</button>"
            )
        })
        .collect();
    let edit = escape(&edit_href(table, &d.id));
    format!(
        "<li class=\"cb-combate\" data-mapa=\"{id}\"><span class=\"cb-quem\"><b>{name}</b> <span class=\"cb-quando\">{when}</span></span><span class=\"bloco-acoes\"><a class=\"btn mini\" href=\"{edit}\" aria-label=\"Editar: {name}\">Editar</a>{acts}</span></li>"
    )
}

/// A lista, na ordem do banco: o último salvo primeiro.
pub fn list_html(rows: &[TableDrawing], date: &dyn Fn(&str) -> String, table: &Table) -> String {
    if rows.is_empty() {
        return "<p class=\"vazio\">Você ainda não tem mapas nesta mesa. Crie um acima, a partir de um mapa pronto ou em branco.</p>"
            .to_owned();
    }
    let all: String = rows.iter().map(|d| row_html(d, date, table)).collect();
    format!("<ul class=\"cb-lista\">{all}</ul>")
}

/// A página de quem não é o Mestre: a frase, e nenhum pedido ao banco.
pub fn refuse(page: &impl Page) {
    page.tools(false);
    page.html("<p class=\"vazio\">Só o Mestre da mesa vê os mapas dela.</p>");
}

/// O nome para um mapa que veio sem nome que sirva: o primeiro dos dados que serve, cortado no teto.
fn some_name<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    names
        .into_iter()
        .map(|n| n.trim().chars().take(DRAWING_NAME_MAX).collect::<String>())
        .find_map(|n| drawing_name(&n).map(str::to_owned))
        .unwrap_or_else(|| "Mapa".to_owned())
}

/// O nome da cópia.
fn copy_name(name: &str) -> String {
    const TAIL: &str = " (cópia)";
    let room = DRAWING_NAME_MAX.saturating_sub(TAIL.chars().count());
    let head: String = name.chars().take(room).collect();
    format!("{}{TAIL}", head.trim_end())
}

/// O nome do arquivo que se baixa, sem o que os sistemas de arquivos recusam.
fn file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    format!("{}.json", clean.trim_matches(['.', ' ']))
}

/// O que impede o mapa: o primeiro erro, e quantos mais há.
fn problems_text(problems: &[Problem]) -> String {
    let first = problems.first().map(Problem::text).unwrap_or_default();
    match problems.len() {
        0 | 1 => first,
        2 => format!("{first} Há mais um erro."),
        n => format!("{first} Há mais {} erros.", n - 1),
    }
}

/// O mapa do combate que sai do desenho guardado, sem o nome dele.
///
/// # Errors
///
/// A frase, se o desenho ainda não serve ou tem algo que este editor não conhece.
pub fn combat_map(text: &str) -> Result<String, String> {
    match read(text) {
        Ok(o) if !o.locked => combat_text(&o.drawing).map_err(|p| {
            format!("Este mapa ainda não serve para um combate. {}", problems_text(&p))
        }),
        _ => Err("Este mapa tem algo que esta versão do editor não conhece, e não vira combate por aqui.".to_owned()),
    }
}

/// O que um arquivo traz: o nome e o desenho, ou a frase da recusa. Serve o desenho baixado e o `mapa.json`.
///
/// # Errors
///
/// A frase, se o arquivo não é um mapa, ou se tem algo que se perderia ao guardar.
pub fn file_drawing(file: &str, text: &str) -> Result<(String, Drawing), String> {
    let stem = file.strip_suffix(".json").unwrap_or(file);
    match read(text) {
        Ok(Opened { locked: true, .. }) => Err(
            "Este arquivo tem algo que esta versão do editor não conhece. Ele não entrou, para nada se perder."
                .to_owned(),
        ),
        Ok(o) => Ok((some_name([o.name.as_deref().unwrap_or(""), stem]), o.drawing)),
        Err(_) => from_map_text(text)
            .map(|(name, d)| (some_name([name.as_str(), stem]), d))
            .map_err(|e| e.text()),
    }
}

impl<P: Page, A: DrawingsApi> Desk<'_, P, A> {
    fn login(&self) {
        self.page
            .replace(&login_url(&self.table.base, &self.page.here()));
    }

    fn draw(&self, rows: &[TableDrawing]) {
        self.page
            .html(&list_html(rows, &|iso| self.page.date(iso), self.table));
    }

    /// Lê a lista na abertura da página. Sem ela (outra pessoa, o banco ainda sem os mapas, a rede), fica a frase, e nada que
    /// crie mapas aparece.
    pub async fn open(&self) -> Option<Vec<TableDrawing>> {
        let text = match self.api.drawings(&self.table.id).await {
            Remote::Ready(Ok(rows)) => {
                self.draw(&rows);
                self.page.tools(true);
                return Some(rows);
            }
            Remote::Ready(Err(e)) => match e.fault {
                DrawingFault::NotMaster | DrawingFault::NotYet => {
                    self.page
                        .html(&format!("<p class=\"vazio\">{}</p>", escape(&e.text)));
                    return None;
                }
                _ => e.text,
            },
            Remote::Unreachable => UNREACHABLE_TEXT.to_owned(),
            Remote::NoSession => {
                self.login();
                return None;
            }
        };
        self.page
            .html(&format!("<p class=\"erro\">{}</p>", escape(&text)));
        None
    }

    /// O fim de um pedido que grava: a fala, e a lista lida de novo, que é quem diz o que aconteceu quando a resposta se perde
    /// (`landed`: nesta lista, o pedido valeu). Devolve a lista nova.
    async fn finish<T>(
        &self,
        answer: Remote<Result<T, DrawingError>>,
        done: &str,
        focus: &str,
        landed: impl Fn(&[TableDrawing]) -> bool,
    ) -> Option<Vec<TableDrawing>> {
        let failed = match answer {
            Remote::Ready(r) => r.err(),
            Remote::Unreachable => {
                self.page.say(UNREACHABLE_TEXT, None);
                return None;
            }
            Remote::NoSession => {
                self.login();
                return None;
            }
        };
        let text = failed.as_ref().map_or(done, |e| e.text.as_str());
        self.page.say(text, None);
        let rows = match self.api.drawings(&self.table.id).await {
            Remote::Ready(Ok(rows)) => rows,
            Remote::NoSession => {
                self.login();
                return None;
            }
            Remote::Ready(Err(_)) | Remote::Unreachable => {
                let stale =
                    "A lista não se atualizou: recarregue a página para ver como ela ficou.";
                self.page.say(&format!("{text} {stale}"), None);
                return None;
            }
        };
        self.draw(&rows);
        let lost = |f| matches!(f, DrawingFault::Unsure | DrawingFault::Gone);
        if failed.is_some_and(|e| lost(e.fault)) && landed(&rows) {
            self.page.say(done, None);
        }
        self.page.focus(focus);
        Some(rows)
    }

    /// Guarda um mapa novo.
    async fn store(&self, name: &str, text: &str, done: &str) -> Option<Vec<TableDrawing>> {
        if text.len() > MAX_BYTES {
            self.page.say(TOO_BIG, None);
            return None;
        }
        let id = self.page.new_id();
        let answer = self
            .api
            .create_drawing(&self.table.id, &id, name, text)
            .await;
        self.finish(answer, done, &id, |rows| rows.iter().any(|d| d.id == id))
            .await
    }

    /// O formulário do mapa novo: em branco, ou a partir do mapa pronto `from`.
    pub async fn create(&self, name: &str, from: &str) -> Option<Vec<TableDrawing>> {
        let Some(name) = drawing_name(name) else {
            self.page.say(BAD_NAME, None);
            return None;
        };
        self.page.say("Criando o mapa…", None);
        let drawing = if from.is_empty() {
            Drawing::blank(BLANK.0, BLANK.1)
        } else {
            let Some(text) = self.page.file_text(&map_url(&self.table.base, from)).await else {
                let text =
                    "O mapa pronto não chegou, e nada foi criado. Confira a rede e tente de novo.";
                self.page.say(text, None);
                return None;
            };
            match from_map_text(&text) {
                Ok((_, d)) => d,
                Err(e) => {
                    self.page.say(&e.text(), None);
                    return None;
                }
            }
        };
        self.store(
            name,
            &write(&drawing, None),
            &format!("Mapa criado: {name}."),
        )
        .await
    }

    /// Guarda o mapa que veio num arquivo, com o nome que ele traz ou o do arquivo. Sem o texto, ele era grande demais.
    pub async fn open_file(&self, file: &str, text: Option<&str>) -> Option<Vec<TableDrawing>> {
        let Some(text) = text.filter(|t| t.len() <= FILE_MAX) else {
            self.page
                .say("O arquivo é grande demais para um mapa.", None);
            return None;
        };
        match file_drawing(file, text) {
            Ok((name, mut d)) => {
                let mut done = format!("Mapa guardado: {name}.");
                // a imagem é de outra mesa, ou de ninguém: o arquivo não a traz
                if d.guide.take().is_some() {
                    done.push_str(" A imagem de fundo não vem no arquivo.");
                }
                self.store(&name, &write(&d, None), &done).await
            }
            Err(why) => {
                self.page.say(&why, None);
                None
            }
        }
    }

    /// O mapa inteiro, ou nada, com a fala. O que não existe mais some da lista: é o segundo valor.
    async fn whole(&self, row: &TableDrawing) -> Result<WholeDrawing, Option<Vec<TableDrawing>>> {
        let answer = self.api.drawing(&row.id).await;
        if let Remote::Ready(Ok(whole)) = answer {
            return Ok(whole);
        }
        if let Remote::Ready(Err(e)) = &answer
            && e.fault != DrawingFault::Gone
        {
            self.page.say(&e.text, None);
            return Err(None);
        }
        Err(self.finish(answer, "", &row.id, |_| false).await)
    }

    /// O clique num botão da lista. Devolve a lista nova, se mudou.
    pub async fn act(&self, row: &TableDrawing, act: Act) -> Option<Vec<TableDrawing>> {
        match act {
            Act::Rename => self.rename(row).await,
            Act::Delete => self.delete(row).await,
            Act::Fight | Act::Download | Act::Copy => {
                self.page.say("Buscando o mapa…", None);
                let whole = match self.whole(row).await {
                    Ok(w) => w,
                    Err(rows) => return rows,
                };
                let name = &whole.row.name;
                match act {
                    Act::Copy => {
                        // o texto vai como está: a cópia do mapa trancado não perde nada
                        let copy = copy_name(name);
                        let done = format!("Mapa duplicado: {copy}.");
                        self.store(&copy, &whole.text, &done).await
                    }
                    Act::Download => {
                        self.hand(name, &whole.text);
                        None
                    }
                    _ => {
                        self.fight(name, &whole.text).await;
                        None
                    }
                }
            }
        }
    }

    async fn rename(&self, row: &TableDrawing) -> Option<Vec<TableDrawing>> {
        let typed = self
            .page
            .ask("Renomear o mapa", "Nome", &row.name, "Renomear")
            .await?;
        let Some(name) = drawing_name(&typed) else {
            self.page.say(BAD_NAME, None);
            return None;
        };
        if name == row.name {
            return None;
        }
        self.page.say("Renomeando…", None);
        let answer = self.api.rename_drawing(&row.id, name).await;
        self.finish(
            answer,
            &format!("Mapa renomeado: {name}."),
            &row.id,
            |rows| rows.iter().any(|d| d.id == row.id && d.name == name),
        )
        .await
    }

    async fn delete(&self, row: &TableDrawing) -> Option<Vec<TableDrawing>> {
        let name = &row.name;
        let message = format!(
            "Apagar o mapa {name}? Não dá para desfazer. Os combates já abertos nele continuam, com a cópia deles."
        );
        if !self.page.confirm("Apagar o mapa", &message, "Apagar").await {
            return None;
        }
        self.page.say("Apagando…", None);
        let answer = self.api.delete_drawing(&row.id).await;
        self.finish(answer, &format!("Mapa apagado: {name}."), &row.id, |rows| {
            rows.iter().all(|d| d.id != row.id)
        })
        .await
    }

    /// Entrega o arquivo: o `mapa.json`, se o mapa serve; senão, o desenho. O trancado vai como está guardado. A imagem do Mestre
    /// não vai em nenhum.
    fn hand(&self, name: &str, text: &str) {
        let bare = without_guide(text);
        let image = if bare.is_some() {
            " A imagem de fundo não vai no arquivo."
        } else {
            ""
        };
        let (out, said) = match read(text) {
            Ok(o) if !o.locked => match download_text(&o.drawing, name) {
                Ok(map) => (map, format!("Mapa baixado: {name}.")),
                Err(problems) => (
                    write(&o.drawing, Some(name)),
                    format!(
                        "Mapa baixado como desenho, porque ainda não serve para um combate: {name}. {}",
                        problems_text(&problems)
                    ),
                ),
            },
            _ => (
                bare.unwrap_or_else(|| text.to_owned()),
                format!(
                    "Mapa baixado como está guardado: {name}. Ele tem algo que esta versão do editor não conhece."
                ),
            ),
        };
        let said = if self.page.download(&file_name(name), &out) {
            said + image
        } else {
            "O navegador não deixou baixar o arquivo.".to_owned()
        };
        self.page.say(&said, None);
    }

    /// Abre um combate no mapa. Ele nasce fora da lista dos jogadores.
    ///
    /// Abrir não se repete sozinho: a segunda vez abriria outro combate. Sem a confirmação, quem diz é a lista do Escudo.
    async fn fight(&self, name: &str, text: &str) {
        let map = match combat_map(text) {
            Ok(map) => map,
            Err(why) => return self.page.say(&why, None),
        };
        self.page.say("Abrindo o combate…", None);
        let base = &self.table.base;
        match self
            .api
            .new_drawn_combat(&self.table.id, name, &map)
            .await
        {
            Remote::Ready(Ok(id)) => self.page.say(
                &format!("Combate aberto: {name}. Os jogadores ainda não o veem na lista deles."),
                Some((&master_href(base, &id), "Ir para o combate")),
            ),
            Remote::Ready(Err(no)) if no.maybe => self.page.say(
                "O servidor não confirmou o combate. Veja no Escudo se ele abriu antes de tentar de novo.",
                Some((
                    &format!("{base}mesa?id={}", encode_component(&self.table.id)),
                    "Ir para o Escudo",
                )),
            ),
            Remote::Ready(Err(no)) => self.page.say(&no.text, None),
            Remote::Unreachable => self.page.say(UNREACHABLE_TEXT, None),
            Remote::NoSession => self.login(),
        }
    }
}
