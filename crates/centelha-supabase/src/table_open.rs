//! Abrir a mesa (fatia F5 da fase 3): o cabeçalho que toda página da mesa mostra e os botões
//! dele, como funções puras e três chamadas do [`Client`]. A tela (o cabeçalho, a barra de abas, os diálogos)
//! é de quem a monta e não fala com o Supabase: ela escreve contra o trait [`TableApi`].
//!
//! O que o site atual faz (`src/lib/mesa-core.ts` e `src/lib/mesa-abas.ts`, fonte fixada em `05ec83bc`):
//!
//! | o quê | chamada do site atual | aqui |
//! |---|---|---|
//! | a mesa | `from('mesas').select('*').eq('id', id).maybeSingle()` | [`open_table_query`] |
//! | o papel de quem abriu (só quando não é o `mestre_id`) | `from('mesa_membros').select('papel').eq('mesa_id', id).eq('user_id', user.id).maybeSingle()` | [`my_role_query`] |
//! | novo código de convite (mestre) | `rpc('regenerar_codigo', { p_mesa: id })` | [`crate::regenerate_invite_code_mutation`] |
//! | editar a mesa (mestre) | `from('mesas').update({ nome, descricao }).eq('id', id)` | [`edit_table_mutation`] |
//! | sair da mesa (jogador) | `from('mesa_membros').delete().eq('mesa_id', id).eq('user_id', user.id)` | [`crate::remove_member_mutation`] |
//! | os nomes das contas (`nomesDe`) | `from('profiles').select('id, nome').in('id', ids)` | [`names_query`], [`NameCache`] |
//!
//! Mestre é quem criou a mesa **ou** quem tem `papel = 'mestre'` em `mesa_membros`: o mesmo critério da função
//! `eh_mestre()` do banco. A tela só esconde botão; a trava é a RLS (R22). O erro da leitura do papel nunca é
//! lido (sem a linha, é jogador), nem o do "sair", nem o dos nomes (sem resposta, o nome fica vazio e fica
//! guardado assim), como na página.
//!
//! Os dois recuos de banco antigo do site (`bancoAntigo`, `semMigracao14`) não se portam: o Rust nasce no banco
//! atual. Nada de tempo real (R38), nada de migração.

use std::collections::HashMap;
use std::future::Future;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::character_files::Remote;
use crate::character_page::{CRUMBS_ROOT_TEXT, Crumb, LIST_PAGE, Link};
use crate::client::Client;
use crate::config::Session;
use crate::error::Error;
use crate::group::remove_member_mutation;
use crate::group_text::message;
use crate::http::Transport;
use crate::mutation::Mutation;
use crate::query::{Relation, Select};
use crate::table_rpc::regenerate_invite_code_mutation;
use crate::tables_page::{GROUP_PAGE, TABLE_PAGE, js_text, js_trim};

// ------------------------------------------------------------ as abas (mesa-abas.ts)

/// Uma aba da área da mesa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableTab {
    /// O nome interno (`escudo`, `grupo`...), que cada página passa ao abrir.
    pub id: &'static str,
    /// O endereço da aba, sem a base (`mesa`, `mesa/grupo`...).
    pub slug: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    /// O `title` do botão.
    pub hint: &'static str,
    /// Só o mestre abre: o jogador não vê o botão e cai na aba dele ([`PLAYER_TAB`]).
    pub master_only: bool,
}

const fn tab(
    id: &'static str,
    slug: &'static str,
    name: &'static str,
    icon: &'static str,
    hint: &'static str,
    master_only: bool,
) -> TableTab {
    TableTab {
        id,
        slug,
        name,
        icon,
        hint,
        master_only,
    }
}

/// As dez abas, na ordem do site atual (a do uso: o painel do mestre, o grupo, o combate...).
pub const TABLE_TABS: [TableTab; 10] = [
    tab(
        "escudo",
        TABLE_PAGE,
        "Escudo",
        "◈",
        "Painel rápido da campanha",
        true,
    ),
    tab(
        "grupo",
        GROUP_PAGE,
        "Grupo",
        "☗",
        "Personagens, membros e aprovação de fichas",
        false,
    ),
    tab(
        "combate",
        "mesa/combate",
        "Combate",
        "⚔",
        "Rastreador de Ticks, dano e condições",
        false,
    ),
    tab(
        "grid",
        "mesa/grid",
        "Grid",
        "⬡",
        "O tabuleiro de hexágonos: onde cada um está",
        false,
    ),
    tab(
        "criaturas",
        "mesa/criaturas",
        "Criaturas",
        "☠",
        "O bestiário desta campanha",
        false,
    ),
    tab(
        "compendio",
        "mesa/compendio",
        "Compêndio",
        "❦",
        "NPCs, lugares, facções, itens e ganchos",
        false,
    ),
    tab(
        "mapas",
        "mesa/mapas",
        "Mapas",
        "⛰",
        "Mapas e cenas, com pinos",
        false,
    ),
    tab(
        "diario",
        "mesa/diario",
        "Diário",
        "✎",
        "Sessões e anotações",
        false,
    ),
    tab(
        "arquivos",
        "mesa/arquivos",
        "Arquivos",
        "⛁",
        "Handouts e documentos",
        false,
    ),
    tab(
        "referencia",
        "mesa/referencia",
        "Referência",
        "§",
        "As tabelas do escudo",
        false,
    ),
];

/// Onde o jogador entra, já que o Escudo é do mestre (`ABA_JOGADOR`).
pub const PLAYER_TAB: &str = GROUP_PAGE;

/// A aba pelo nome interno.
pub fn table_tab(id: &str) -> Option<&'static TableTab> {
    TABLE_TABS.iter().find(|t| t.id == id)
}

// ------------------------------------------------------------ as linhas

/// A linha de `mesas` que a página lê (`select('*')`). Os campos ficam como vieram: a página escreve cada um
/// com o `textContent` (o nulo vira vazio, o número vira o texto do JavaScript).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct OpenTableRow {
    #[serde(rename = "nome", default)]
    pub name: Value,
    #[serde(rename = "descricao", default)]
    pub description: Value,
    #[serde(rename = "mestre_id", default)]
    pub game_master_id: Value,
    #[serde(rename = "codigo_convite", default)]
    pub invite_code: Value,
    /// O XP inicial das fichas (migração 8; o Grupo o mostra ao mestre).
    #[serde(rename = "xp_inicial", default)]
    pub starting_xp: Value,
    /// Os limites da criação, postos pelo Mestre. Sem a coluna, `None`; nula, `Some(Null)`.
    #[serde(rename = "limites_criacao", default, deserialize_with = "present")]
    pub creation_limits: Option<Value>,
    /// Gravar os vereditos (migração 30; sem a coluna fica desligado).
    #[serde(rename = "gravar_lances", default)]
    pub record_strikes: Value,
    /// O que os jogadores veem (migração 14; o Escudo o resume e o painel o grava). Sem a coluna, fica nulo.
    #[serde(rename = "revelar", default)]
    pub reveal: Value,
}

/// A coluna veio, ainda que nula.
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

/// A linha de `mesa_membros` do papel (`select('papel')`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RoleRow {
    #[serde(rename = "papel", default)]
    pub role: Value,
}

/// Uma linha de `profiles` (`select('id, nome')`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NameRow {
    #[serde(default)]
    pub id: Value,
    #[serde(rename = "nome", default)]
    pub name: Value,
}

impl Relation for OpenTableRow {
    const NAME: &'static str = "mesas";
}
impl Relation for RoleRow {
    const NAME: &'static str = "mesa_membros";
}
impl Relation for NameRow {
    const NAME: &'static str = "profiles";
}

// ------------------------------------------------------------ os pedidos

/// A mesa: `from('mesas').select('*').eq('id', id).maybeSingle()`.
pub fn open_table_query(table_id: &str) -> Select<OpenTableRow> {
    Select::new().eq("id", table_id)
}

/// O papel de quem abriu: `from('mesa_membros').select('papel').eq('mesa_id', id).eq('user_id', u).maybeSingle()`.
pub fn my_role_query(table_id: &str, user_id: &str) -> Select<RoleRow> {
    Select::new()
        .columns("papel")
        .eq("mesa_id", table_id)
        .eq("user_id", user_id)
}

/// "Editar mesa": `from('mesas').update({ nome, descricao }).eq('id', id)`. `name` é o valor que a página
/// manda: o nome digitado sem as bordas ou, se ficou vazio, o nome que a mesa tinha, como veio do banco
/// ([`edited_name`]).
pub fn edit_table_mutation(table_id: &str, name: &Value, description: &str) -> Mutation {
    Mutation::update("mesas", json!({ "nome": name, "descricao": description })).eq("id", table_id)
}

/// Os nomes das contas: `from('profiles').select('id, nome').in('id', ids)`.
pub fn names_query<S: AsRef<str>>(ids: &[S]) -> Select<NameRow> {
    Select::new()
        .columns("id, nome")
        .is_in("id", ids.iter().map(|s| s.as_ref().to_owned()))
}

/// `v.nome.trim() || mesa.nome`: o nome digitado sem as bordas, ou o que a mesa tinha se ficou vazio.
pub fn edited_name(typed: &str, current: &Value) -> Value {
    let t = js_trim(typed);
    if t.is_empty() {
        current.clone()
    } else {
        Value::String(t.to_owned())
    }
}

// ------------------------------------------------------------ o JavaScript da página

/// `el.textContent = v`: o nulo vira vazio; o resto, o texto do JavaScript.
pub fn text_content(v: &Value) -> String {
    if v.is_null() {
        String::new()
    } else {
        js_text(v)
    }
}

/// O verdadeiro do JavaScript: falsos são o nulo, o vazio, `0` e `false`; lista e objeto são verdadeiros.
fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `v || ''` seguido do `textContent`: o falso do JavaScript vira vazio.
fn or_empty(v: &Value) -> String {
    if js_truthy(v) {
        js_text(v)
    } else {
        String::new()
    }
}

// ------------------------------------------------------------ o que a tela recebe

/// Um botão da barra de abas, já com o endereço.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabLink {
    pub tab: &'static TableTab,
    /// `u(slug) + '?id=' + id`.
    pub link: Link,
    /// O botão aparece (as de mestre nascem escondidas e só o mestre as vê).
    pub visible: bool,
}
// a aba da página aberta vem marcada no HTML (`class="atual"`), como no site atual

/// A mesa aberta, pronta para o cabeçalho.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenedTable {
    /// O `?id=` do endereço, como veio.
    pub id: String,
    /// O nome (`textContent` do `mesa.nome`).
    pub name: String,
    /// O nome como veio do banco: é ele que o "Editar mesa" manda de volta quando a pessoa apaga o campo.
    pub name_value: Value,
    /// A descrição (`mesa.descricao || ''`).
    pub description: String,
    /// O código de convite (`textContent`); só o mestre o vê.
    pub invite_code: String,
    pub is_master: bool,
    /// As dez abas, com o endereço e quem vê.
    pub tabs: Vec<TabLink>,
    /// O "voltar" (`mesas`).
    pub back: Link,
    /// A trilha (`definirCrumbs`).
    pub crumbs: Vec<Crumb>,
    /// O título da janela.
    pub title: String,
    /// Quem abriu (o `user.id` da sessão): os corpos das abas gravam com ele (o `dono_id` dos arquivos, por
    /// exemplo). Vazio no que [`opened_table`] monta; o [`Client::open_table`] o preenche.
    pub user_id: String,
    /// O dono da mesa (`mesa.mestre_id`, cru).
    pub owner_id: Value,
    /// `mesa.xp_inicial`, cru (o Grupo escreve `String(xp_inicial ?? 0)`).
    pub starting_xp: Value,
    /// `mesa.limites_criacao`; `None` no banco sem a coluna.
    pub creation_limits: Option<Value>,
    /// `mesa.gravar_lances === true`.
    pub record_strikes: bool,
    /// `mesa.revelar`, cru (o Escudo lê com o `revelarDaMesa`).
    pub reveal: Value,
}

impl OpenedTable {
    /// "Mestre" ou "Jogador".
    pub fn role_text(&self) -> &'static str {
        if self.is_master {
            MASTER_TEXT
        } else {
            PLAYER_TEXT
        }
    }

    /// A classe do papel no cabeçalho (`p-mestre` ou `p-jogador`).
    pub fn role_class(&self) -> &'static str {
        if self.is_master {
            "p-mestre"
        } else {
            "p-jogador"
        }
    }

    /// A classe do `<body>` (`sou-mestre` ou `sou-jogador`), ao lado de `area-mesa`.
    pub fn body_class(&self) -> &'static str {
        if self.is_master {
            "sou-mestre"
        } else {
            "sou-jogador"
        }
    }

    /// "Editar mesa" deu certo: o cabeçalho troca o nome e a descrição (`renomear`). A descrição entra como a
    /// pessoa a escreveu (sem o `|| ''`); o nome, como foi mandado.
    pub fn rename(&mut self, name: &Value, description: &str) {
        self.name_value = name.clone();
        self.name = text_content(name);
        description.clone_into(&mut self.description);
    }
}

/// O que abrir a mesa deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableOpened {
    Ready(Box<OpenedTable>),
    /// Aba de mestre aberta por um jogador: a página vai para a aba dele (`location.replace`) sem desenhar nada.
    PlayerTab(Link),
    /// Não abriu: o texto que a página mostra no lugar da mesa.
    Failed(String),
    /// Não há sessão (ou o servidor recusou renová-la): a página pede a entrada.
    NoSession,
    /// A sessão guardada venceu e a rede não deixou renová-la.
    Unreachable,
}

/// Monta o cabeçalho da mesa lida, para a aba `tab` (o nome interno, `escudo`, `grupo`...).
pub fn opened_table(id: &str, row: &OpenTableRow, is_master: bool, tab: &str) -> OpenedTable {
    let current = table_tab(tab);
    let tabs = TABLE_TABS
        .iter()
        .map(|t| TabLink {
            tab: t,
            link: Link {
                page: t.slug,
                id: Some(id.to_owned()),
            },
            visible: !t.master_only || is_master,
        })
        .collect();
    // sem Escudo, a "casa" da mesa para o jogador é o Grupo
    let home = if is_master { TABLE_PAGE } else { PLAYER_TAB };
    let at_home = tab == "escudo" || (!is_master && tab == "grupo");
    let mut steps = vec![
        (
            Value::String(CRUMBS_ROOT_TEXT.to_owned()),
            Some(Link {
                page: LIST_PAGE,
                id: None,
            }),
        ),
        (
            row.name.clone(),
            (!at_home).then(|| Link {
                page: home,
                id: Some(id.to_owned()),
            }),
        ),
    ];
    if !at_home {
        steps.push((
            Value::String(current.map_or("", |t| t.name).to_owned()),
            None,
        ));
    }
    // `definirCrumbs`: o degrau de rótulo falso some, e o último não leva a lugar nenhum
    let mut crumbs: Vec<Crumb> = steps
        .into_iter()
        .filter(|(label, _)| js_truthy(label))
        .map(|(label, link)| Crumb {
            label: js_text(&label),
            link,
        })
        .collect();
    if let Some(last) = crumbs.last_mut() {
        last.link = None;
    }
    // o título usa o nome como o modelo do JavaScript o escreve (`${mesa.nome}`: o nulo vira "null")
    let title = match current {
        Some(t) if tab != "escudo" => format!("{} · {} · Centelha", t.name, js_text(&row.name)),
        _ => format!("{} · Centelha", js_text(&row.name)),
    };
    OpenedTable {
        id: id.to_owned(),
        name: text_content(&row.name),
        name_value: row.name.clone(),
        description: or_empty(&row.description),
        invite_code: text_content(&row.invite_code),
        is_master,
        tabs,
        back: Link {
            page: LIST_PAGE,
            id: None,
        },
        crumbs,
        title,
        user_id: String::new(),
        owner_id: row.game_master_id.clone(),
        starting_xp: row.starting_xp.clone(),
        creation_limits: row.creation_limits.clone(),
        record_strikes: row.record_strikes == Value::Bool(true),
        reveal: row.reveal.clone(),
    }
}

/// O endereço do `?id=` já visto como o JavaScript o vê (`!id`: o vazio é falta).
pub fn table_id_from_query(id: Option<&str>) -> Option<&str> {
    id.filter(|s| !s.is_empty())
}

// ------------------------------------------------------------ os nomes (nomesDe)

/// O `CACHE_NOMES` da página: os nomes já lidos ficam guardados enquanto a página vive, e quem não voltou na
/// leitura fica com o nome vazio (e não é pedido de novo).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NameCache {
    names: HashMap<String, String>,
}

impl NameCache {
    pub fn new() -> Self {
        NameCache::default()
    }

    /// Os `ids` que ainda faltam, sem repetir e sem vazios, na ordem em que vieram.
    pub fn missing<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for id in ids {
            if !id.is_empty() && !self.names.contains_key(id) && !out.iter().any(|o| o == id) {
                out.push(id.to_owned());
            }
        }
        out
    }

    /// Guarda o que a leitura deu (`rows`, vazio se ela falhou) e o nome vazio de quem faltou.
    pub fn store(&mut self, asked: &[String], rows: &[NameRow]) {
        for r in rows {
            // `CACHE_NOMES[p.id] = p.nome`: a chave é o texto do JavaScript; o nome nulo vira vazio logo abaixo
            let key = js_text(&r.id);
            let name = if r.name.is_null() {
                None
            } else {
                Some(js_text(&r.name))
            };
            match name {
                Some(n) => {
                    self.names.insert(key, n);
                }
                None => {
                    self.names.remove(&key);
                }
            }
        }
        for id in asked {
            self.names.entry(id.clone()).or_default();
        }
    }

    /// Uma cópia de tudo o que está guardado (`{ ...CACHE_NOMES }`).
    pub fn snapshot(&self) -> HashMap<String, String> {
        self.names.clone()
    }
}

// ------------------------------------------------------------ o que o cliente faz

impl<T: Transport> Client<T> {
    /// Abre a mesa `table_id` (o `?id=`, já sem o vazio: [`table_id_from_query`]) para a aba `tab`.
    pub async fn open_table(
        &self,
        session: &Session,
        user_id: &str,
        table_id: Option<&str>,
        tab: &str,
    ) -> TableOpened {
        let Some(id) = table_id.filter(|s| !s.is_empty()) else {
            return TableOpened::Failed(NO_TABLE_TEXT.to_owned());
        };
        let row = match self.maybe_single(session, &open_table_query(id)).await {
            Ok(Some(r)) => r,
            Ok(None) => return TableOpened::Failed(NOT_FOUND_TEXT.to_owned()),
            Err(e) => return TableOpened::Failed(error_text(&e)),
        };
        let mut is_master = row.game_master_id.as_str() == Some(user_id);
        if !is_master {
            // o erro desta leitura nunca é lido: sem a linha, é jogador
            is_master = matches!(
                self.maybe_single(session, &my_role_query(id, user_id)).await,
                Ok(Some(RoleRow { role: Value::String(ref r) })) if r == "mestre"
            );
        }
        if table_tab(tab).is_some_and(|t| t.master_only) && !is_master {
            return TableOpened::PlayerTab(Link {
                page: PLAYER_TAB,
                id: Some(id.to_owned()),
            });
        }
        let mut opened = opened_table(id, &row, is_master, tab);
        user_id.clone_into(&mut opened.user_id);
        TableOpened::Ready(Box::new(opened))
    }

    /// "Gerar novo": o código novo (`textContent` da resposta), ou o texto do erro.
    pub async fn regenerate_table_code(
        &self,
        session: &Session,
        table_id: &str,
    ) -> Result<String, String> {
        match self
            .write(session, &regenerate_invite_code_mutation(table_id))
            .await
        {
            Ok(w) => Ok(text_content(&w.data)),
            Err(e) => Err(error_text(&e)),
        }
    }

    /// "Editar mesa": grava o nome (veja [`edited_name`]) e a descrição; o texto do erro se não deu.
    pub async fn edit_table(
        &self,
        session: &Session,
        table_id: &str,
        name: &Value,
        description: &str,
    ) -> Result<(), String> {
        self.write(session, &edit_table_mutation(table_id, name, description))
            .await
            .map(|_| ())
            .map_err(|e| error_text(&e))
    }

    /// "Sair da mesa": apaga a própria linha de `mesa_membros`. O erro nunca é lido: a página vai para `mesas`
    /// de todo jeito.
    pub async fn leave_table(&self, session: &Session, table_id: &str, user_id: &str) {
        let _ignored = self
            .write(session, &remove_member_mutation(table_id, user_id))
            .await;
    }

    /// `nomesDe`: lê os nomes que faltam no `cache` (um pedido só, e nenhum se não falta nada) e devolve a cópia
    /// de tudo o que está guardado.
    pub async fn table_names<'a>(
        &self,
        session: &Session,
        cache: &mut NameCache,
        ids: impl IntoIterator<Item = &'a str>,
    ) -> HashMap<String, String> {
        let missing = cache.missing(ids);
        if !missing.is_empty() {
            let rows = self
                .select(session, &names_query(&missing))
                .await
                .unwrap_or_default();
            cache.store(&missing, &rows);
        }
        cache.snapshot()
    }
}

/// O que a tela da mesa pede ao pacote da conta. O pacote da conta o implementa com a sessão e o cliente; o
/// teste, com respostas de mentira. Nenhuma chamada se repete por conta própria, e nenhuma lança.
pub trait TableApi {
    /// Abre a mesa do `?id=` (`None` se não veio ou veio vazio) para a aba `tab`.
    fn open_table(&self, table_id: Option<&str>, tab: &str) -> impl Future<Output = TableOpened>;
    /// "Gerar novo" (mestre): o código novo, ou o texto do erro.
    fn regenerate_code(
        &self,
        table_id: &str,
    ) -> impl Future<Output = Remote<Result<String, String>>>;
    /// "Editar mesa" (mestre): `name` como [`edited_name`] o deu.
    fn edit_table(
        &self,
        table_id: &str,
        name: &Value,
        description: &str,
    ) -> impl Future<Output = Remote<Result<(), String>>>;
    /// "Sair da mesa" (jogador). Depois, a página vai para `mesas`.
    fn leave_table(&self, table_id: &str) -> impl Future<Output = Remote<()>>;
    /// `nomesDe`: os nomes das contas, com o que já foi lido guardado.
    fn names(&self, ids: &[String]) -> impl Future<Output = Remote<HashMap<String, String>>>;
}

// ------------------------------------------------------------ os textos

/// Sem `?id=` no endereço.
pub const NO_TABLE_TEXT: &str = "Mesa não informada. Volte para Mesas / Fichas e escolha uma.";
/// A leitura não achou a mesa (ou a RLS a escondeu).
pub const NOT_FOUND_TEXT: &str = "Mesa não encontrada ou você não tem acesso a ela.";
pub const MASTER_TEXT: &str = "Mestre";
pub const PLAYER_TEXT: &str = "Jogador";

/// `'Erro: ' + error.message` (a leitura da mesa, o novo código, a edição).
pub fn error_text(e: &Error) -> String {
    format!("Erro: {}", message(e))
}

/// Os diálogos do cabeçalho, com os textos do site atual.
pub mod dialogs {
    /// "Novo código de convite".
    pub const REGENERATE_TITLE: &str = "Novo código de convite";
    pub const REGENERATE_TEXT: &str = "Gerar um novo código? O código atual deixa de funcionar.";
    pub const REGENERATE_OK: &str = "Gerar novo";
    /// "Editar mesa".
    pub const EDIT_TITLE: &str = "Editar mesa";
    pub const EDIT_NAME_LABEL: &str = "Nome da mesa";
    pub const EDIT_DESCRIPTION_LABEL: &str = "Descrição";
    pub const EDIT_DESCRIPTION_PLACEHOLDER: &str = "Cenário, tom, horário das sessões…";
    /// "Sair da mesa" (botão de perigo).
    pub const LEAVE_TITLE: &str = "Sair da mesa";
    pub const LEAVE_TEXT: &str = "Sair desta mesa? Seus personagens deixam de ficar ligados a ela.";
    pub const LEAVE_OK: &str = "Sair";
    /// O `title` do botão de copiar.
    pub const COPY_HINT: &str = "Copiar o código de convite";
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(master: &str) -> OpenTableRow {
        OpenTableRow {
            name: json!("Mesa do Norte"),
            description: Value::Null,
            game_master_id: json!(master),
            invite_code: json!("ABC123"),
            starting_xp: Value::Null,
            creation_limits: None,
            record_strikes: Value::Null,
            reveal: Value::Null,
        }
    }

    #[test]
    fn the_player_home_is_the_group() {
        let t = opened_table("m1", &row("x"), false, "grupo");
        assert_eq!(t.crumbs.len(), 2);
        assert_eq!(t.crumbs[1].link, None);
        assert_eq!(t.title, "Grupo · Mesa do Norte · Centelha");
        assert!(!t.tabs[0].visible);
        let t = opened_table("m1", &row("x"), true, "grupo");
        assert_eq!(t.crumbs.len(), 3);
        assert_eq!(
            t.crumbs[1].link.as_ref().map(|l| l.href("/c/")),
            Some("/c/mesa?id=m1".to_owned())
        );
    }

    #[test]
    fn the_cache_keeps_the_missing_as_empty() {
        let mut c = NameCache::new();
        let asked = c.missing(["a", "", "b", "a"]);
        assert_eq!(asked, ["a", "b"]);
        c.store(
            &asked,
            &[NameRow {
                id: json!("a"),
                name: json!("Ana"),
            }],
        );
        assert_eq!(c.snapshot().get("b").map(String::as_str), Some(""));
        assert_eq!(c.missing(["a", "b"]), Vec::<String>::new());
    }

    #[test]
    fn falsy_description_is_empty() {
        for v in [Value::Null, json!(""), json!(0), json!(false)] {
            assert_eq!(or_empty(&v), "");
        }
        assert_eq!(or_empty(&json!(5)), "5");
        assert_eq!(text_content(&json!(0)), "0");
    }
}
