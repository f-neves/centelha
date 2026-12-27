//! A página da ficha salva, só a leitura (`personagem.astro` do site atual, tarefa 085): abrir `personagem/?id=`
//! (ou criar o personagem novo de `?novo=1`) e dizer o que a tela mostra, como funções puras. A tela (o painel
//! da ficha, os quatro textos) é de quem desenha a página; aqui estão os pedidos, a ordem, quem é quem e os
//! textos.
//!
//! O que a página lê e escreve na abertura (`src/pages/personagem.astro`, fonte fixada em `5ab1339a`):
//!
//! | o quê | chamada do site atual | aqui |
//! |---|---|---|
//! | o personagem | `from('personagens').select('*').eq('id', id).maybeSingle()` | [`character_query`] |
//! | a mesa dele | `from('mesas').select('*').eq('id', pers.mesa_id).maybeSingle()` | [`table_query`] |
//! | o XP dado pelo mestre | `from('personagem_xp').select('xp').eq('personagem_id', id).maybeSingle()` | [`xp_query`] |
//! | personagem novo (`?novo=1[&mesa=]`) | `from('personagens').insert({ dono_id, mesa_id: mesa \|\| null, nome: 'Novo personagem' }).select('id').single()` | [`new_character_mutation`] |
//!
//! As três leituras andam **em fila** (a mesa e o XP só se pedem com `mesa_id`), como na página. A leitura da
//! mesa e a do XP **não** derrubam a página quando falham: o `{ data }` fica vazio e ela segue sem o nome da
//! mesa e sem o XP (o `error` delas nunca é lido). Só a leitura do personagem tem erro na tela.
//!
//! Fora desta fatia (F4a, "abrir uma ficha salva para ler"): retrato, arquivos, salvar (autosalvamento da
//! ficha e dos textos) e o fluxo de aprovação. [`CharacterView::can_edit`] já diz o que a página decide sobre
//! editar, para a fatia de salvar usar.
//!
//! Paridade: `tests/parity/character-page.json`, de `tools/parity/character-page.mjs`, que roda o `main()` do
//! `<script>` da página de verdade (cortado e executado, num documento de mentira) contra o `postgrest-js` real
//! com o `fetch` trocado.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::Error;
use crate::character_files::PortraitPosition;
use crate::client::Client;
use crate::config::Session;
use crate::group_text::message;
use crate::mutation::Mutation;
use crate::query::{Relation, Select};
use crate::tables_page::{CHARACTER_PAGE, GROUP_PAGE, TABLE_PAGE};

/// `?id=` sem valor, nem `?novo=`: `'Personagem não informado.'`.
pub const NO_CHARACTER_TEXT: &str = "Personagem não informado.";
/// A leitura não achou o personagem (não existe, ou a RLS o esconde).
pub const NOT_FOUND_TEXT: &str = "Personagem não encontrado ou você não tem acesso a ele.";
/// O nome quando o personagem não tem (`pers.nome || 'Personagem'`).
pub const DEFAULT_NAME: &str = "Personagem";
/// O que a linha da mesa diz para o personagem sem mesa.
pub const STANDALONE_TABLE_TEXT: &str = "Sem mesa (personagem avulso)";
/// O primeiro degrau da trilha, e o destino do "voltar" sem mesa.
pub const CRUMBS_ROOT_TEXT: &str = "Mesas / Fichas";
/// A página da lista (o "voltar" do personagem avulso e o primeiro degrau da trilha).
pub const LIST_PAGE: &str = "mesas";
/// O texto do "voltar" com mesa.
pub const BACK_TO_TABLE_TEXT: &str = "‹ voltar à mesa";
/// O texto do "voltar" sem mesa.
pub const BACK_TO_LIST_TEXT: &str = "‹ mesas / fichas";
/// Quando a mesa está num personagem e o mestre ainda não deu XP, nem a mesa tem XP inicial.
pub const WAITING_XP_TEXT: &str = "Aguardando o mestre definir seu XP.";
/// O estado inicial de toda ficha (`pers.status || 'rascunho'`).
pub const DRAFT: &str = "rascunho";

/// A linha de `personagens` que a página lê (`select('*')`): só o que ela usa, tudo tolerante (um campo nulo ou
/// ausente não derruba a abertura, como no JavaScript).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PageCharacter {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "dono_id", default)]
    pub owner_id: Option<String>,
    #[serde(rename = "mesa_id", default)]
    pub table_id: Option<String>,
    #[serde(rename = "nome", default)]
    pub name: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    /// A ficha como o site atual a grava (`jsonb`: qualquer valor).
    #[serde(rename = "ficha", default)]
    pub sheet: Value,
    #[serde(rename = "descricao", default)]
    pub description: Option<String>,
    #[serde(rename = "historia", default)]
    pub history: Option<String>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(rename = "anotacoes", default)]
    pub notes: Option<String>,
    /// O recado do mestre ao devolver a ficha.
    #[serde(rename = "revisao_nota", default)]
    pub review_note: Option<String>,
    /// O retrato no Storage (`imagem_path`).
    #[serde(rename = "imagem_path", default)]
    pub image_path: Option<String>,
    /// O enquadramento do retrato (`imagem_pos`, `jsonb`).
    #[serde(rename = "imagem_pos", default)]
    pub image_position: Option<Value>,
}

/// A linha de `mesas` que a página lê (`select('*')`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PageTable {
    #[serde(rename = "nome", default)]
    pub name: Option<String>,
    #[serde(rename = "mestre_id", default)]
    pub game_master_id: Option<String>,
    /// O XP que o mestre deu a quem entra (`xp_inicial integer not null`).
    #[serde(rename = "xp_inicial", default)]
    pub starting_xp: Option<i64>,
    /// Os limites que o Mestre pôs na criação. Nulo na mesa sem limite e no banco sem a coluna.
    #[serde(rename = "limites_criacao", default)]
    pub creation_limits: Value,
}

/// A linha de `personagem_xp` (`select('xp')`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PageXp {
    #[serde(default)]
    pub xp: Option<i64>,
}

impl Relation for PageCharacter {
    const NAME: &'static str = "personagens";
}
impl Relation for PageTable {
    const NAME: &'static str = "mesas";
}
impl Relation for PageXp {
    const NAME: &'static str = "personagem_xp";
}

// ------------------------------------------------------------ os pedidos

/// O personagem pelo `id` da página: `select('*').eq('id', id)`.
pub fn character_query(id: &str) -> Select<PageCharacter> {
    Select::new().eq("id", id)
}

/// A mesa do personagem: `select('*').eq('id', mesa_id)`.
pub fn table_query(table_id: &str) -> Select<PageTable> {
    Select::new().eq("id", table_id)
}

/// O XP que o mestre deu: `select('xp').eq('personagem_id', id)`.
pub fn xp_query(character_id: &str) -> Select<PageXp> {
    Select::new()
        .columns("xp")
        .eq("personagem_id", character_id)
}

/// O personagem novo: `insert({ dono_id, mesa_id: mesa || null, nome: 'Novo personagem' }).select('id').single()`.
/// `table_id` é o `?mesa=` já visto como o JavaScript o vê (vazio é `null`, veja [`Target::from_query`]).
pub fn new_character_mutation(user_id: &str, table_id: Option<&str>) -> Mutation {
    Mutation::insert(
        "personagens",
        json!({
            "dono_id": user_id,
            "mesa_id": table_id,
            "nome": crate::tables_page::BLANK_CHARACTER_NAME,
        }),
    )
    .select("id")
    .single()
}

// ------------------------------------------------------------ o que a página pediu

/// O que o endereço da página pede.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// `?id=`: abrir a ficha.
    Existing(String),
    /// `?novo=1[&mesa=]`: criar o personagem em branco (na mesa, se vier) e ir para ele.
    New { table_id: Option<String> },
    /// Nem um nem outro.
    Missing,
}

impl Target {
    /// Os três parâmetros do endereço (`q.get('id')`, `q.get('novo')`, `q.get('mesa')`) já sem a codificação do
    /// endereço. O JavaScript trata o vazio como falso (`!id`, `mesa || null`), e qualquer `novo` não vazio
    /// (até `0`) como verdadeiro.
    pub fn from_query(id: Option<&str>, new: Option<&str>, table: Option<&str>) -> Target {
        fn filled(v: Option<&str>) -> Option<&str> {
            v.filter(|s| !s.is_empty())
        }
        match (filled(id), filled(new)) {
            (Some(id), _) => Target::Existing(id.to_owned()),
            (None, Some(_)) => Target::New {
                table_id: filled(table).map(str::to_owned),
            },
            (None, None) => Target::Missing,
        }
    }
}

/// Uma página do site com o `?id=` (o "voltar" e a trilha).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// `mesas`, `mesa` ou `mesa/grupo`.
    pub page: &'static str,
    /// O `?id=`, quando a página tem.
    pub id: Option<String>,
}

impl Link {
    /// O endereço, com a base do site (`u(p)` da página: tira a barra do fim da base).
    pub fn href(&self, base: &str) -> String {
        let page = format!("{}/{}", base.strip_suffix('/').unwrap_or(base), self.page);
        match &self.id {
            Some(id) => format!("{page}?id={id}"),
            None => page,
        }
    }
}

/// Um degrau da trilha de navegação (`definirCrumbs`); o último não leva a lugar nenhum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crumb {
    pub label: String,
    pub link: Option<Link>,
}

/// Os quatro textos que a página mostra ao lado da ficha.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Texts {
    pub description: String,
    pub history: String,
    pub background: String,
    pub notes: String,
}

/// A ficha aberta: tudo o que a tela mostra e decide.
#[derive(Debug, Clone, PartialEq)]
pub struct CharacterView {
    pub id: String,
    /// O nome do cabeçalho (`pers.nome || 'Personagem'`).
    pub name: String,
    /// A linha da mesa (`Mesa: nome`, o aviso do personagem avulso, ou vazia quando a mesa não veio).
    pub table_text: String,
    /// O "voltar" e o texto dele.
    pub back: Link,
    pub back_text: &'static str,
    /// A trilha, ou nada quando a mesa não veio (a trilha fica como a página a deixou).
    pub crumbs: Option<Vec<Crumb>>,
    /// Quem abriu é o dono da ficha.
    pub is_owner: bool,
    /// Quem abriu é o mestre da mesa da ficha.
    pub is_game_master: bool,
    /// `rascunho`, `enviado` ou `aprovado` (o texto da coluna; vazio vira `rascunho`).
    pub status: String,
    /// Pode editar a ficha: o dono enquanto é rascunho, ou o mestre (a regra da página; a F4a só lê).
    pub can_edit: bool,
    /// A linha do XP (vazia fora de mesa).
    pub xp_note: String,
    /// O XP que a ficha usa (`budgetValor`), ou nada fora de mesa. Com ele o XP vem do mestre e não se escolhe
    /// (`budgetLocked`, veja [`CharacterView::budget_locked`]).
    pub budget_value: Option<i64>,
    /// Os limites que o Mestre pôs na criação, só quando há algum.
    pub creation_limits: Option<Value>,
    pub texts: Texts,
    /// A ficha a carregar no painel (`null` quando está vazia).
    pub sheet: Option<Value>,
    /// O recado do mestre, só para o dono de uma ficha em rascunho e quando não é só branco.
    pub review_note: Option<String>,
    /// O `mesa_id` da ficha, do jeito que veio (os anexos e links levam o mesmo).
    pub table_id: Option<String>,
    /// O retrato (`pers.imagem_path || null`): o caminho no Storage.
    pub portrait_path: Option<String>,
    /// O enquadramento do retrato, com o padrão onde falta.
    pub portrait_position: PortraitPosition,
}

impl CharacterView {
    /// O XP vem do mestre, não se escolhe: toda ficha de mesa (`budgetLocked`).
    pub fn budget_locked(&self) -> bool {
        self.budget_value.is_some()
    }

    /// Pode trocar, enquadrar e excluir o retrato (`podeRetrato`: o dono em rascunho).
    pub fn can_edit_portrait(&self) -> bool {
        self.is_owner && self.status == DRAFT
    }
}

/// O que abrir a página deu.
#[derive(Debug, Clone, PartialEq)]
pub enum Opened {
    /// A ficha, pronta para a tela.
    Ready(Box<CharacterView>),
    /// O personagem novo foi criado: a página vai para `personagem?id=` com este `id` (`location.replace`).
    Created { id: String },
    /// Não abriu: o texto que a página mostra no lugar da ficha.
    Failed(String),
    /// Não há sessão (ou o servidor recusou renová-la): a página pede a entrada.
    NoSession,
    /// A sessão guardada venceu e a rede não deixou renová-la.
    Unreachable,
}

/// A leitura do personagem falhou: `'Erro: ' + error.message`.
pub fn load_error_text(e: &Error) -> String {
    format!("Erro: {}", message(e))
}

/// O personagem não foi criado: `'Não deu para criar o personagem: ' + error.message`.
pub fn create_error_text(e: &Error) -> String {
    format!("Não deu para criar o personagem: {}", message(e))
}

/// `XP definido pelo mestre: N`.
fn set_by_master_text(xp: i64) -> String {
    format!("XP definido pelo mestre: {xp}")
}

/// `XP inicial da mesa: N`.
fn starting_xp_text(xp: i64) -> String {
    format!("XP inicial da mesa: {xp}")
}

// ------------------------------------------------------------ o que a ficha vira na tela

/// A ficha que o painel carrega: `pers.ficha && Object.keys(pers.ficha).length ? pers.ficha : null`. Só conta o
/// que tem chave: objeto e lista não vazios, e texto não vazio (que tem as posições por chave).
fn sheet_to_load(sheet: &Value) -> Option<Value> {
    let has_keys = match sheet {
        Value::Object(m) => !m.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::String(s) => !s.is_empty(),
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    };
    has_keys.then(|| sheet.clone())
}

/// O que `x || ''` dá para um texto da coluna.
fn text_or_empty(v: Option<&String>) -> String {
    v.cloned().unwrap_or_default()
}

/// `pers.nome || 'Personagem'`.
fn display_name(character: &PageCharacter) -> String {
    match character.name.as_deref() {
        Some(n) if !n.is_empty() => n.to_owned(),
        _ => DEFAULT_NAME.to_owned(),
    }
}

/// Onde a ficha está: o "voltar", a linha da mesa, a trilha e quem é o mestre.
struct Place {
    back: Link,
    back_text: &'static str,
    table_text: String,
    crumbs: Option<Vec<Crumb>>,
    is_game_master: bool,
}

/// O lugar da ficha. O "voltar" começa como se a mesa fosse de jogador, e a mesa achada acerta o destino.
fn place(user_id: &str, name: &str, table_id: Option<&str>, table: Option<&PageTable>) -> Place {
    let root = || Crumb {
        label: CRUMBS_ROOT_TEXT.to_owned(),
        link: Some(list_link()),
    };
    let last = || Crumb {
        label: name.to_owned(),
        link: None,
    };
    match (table_id, table) {
        (Some(t), Some(row)) => {
            let table_name = row.name.clone().unwrap_or_default();
            let is_game_master = row.game_master_id.as_deref() == Some(user_id);
            let home = Link {
                page: if is_game_master {
                    TABLE_PAGE
                } else {
                    GROUP_PAGE
                },
                id: Some(t.to_owned()),
            };
            Place {
                back: home.clone(),
                back_text: BACK_TO_TABLE_TEXT,
                table_text: format!("Mesa: {table_name}"),
                crumbs: Some(vec![
                    root(),
                    Crumb {
                        label: table_name,
                        link: Some(home),
                    },
                    last(),
                ]),
                is_game_master,
            }
        }
        // a mesa não veio: o "voltar" fica o do jogador, sem texto da mesa e sem trilha
        (Some(t), None) => Place {
            back: Link {
                page: GROUP_PAGE,
                id: Some(t.to_owned()),
            },
            back_text: BACK_TO_TABLE_TEXT,
            table_text: String::new(),
            crumbs: None,
            is_game_master: false,
        },
        (None, _) => Place {
            back: list_link(),
            back_text: BACK_TO_LIST_TEXT,
            table_text: STANDALONE_TABLE_TEXT.to_owned(),
            crumbs: Some(vec![root(), last()]),
            is_game_master: false,
        },
    }
}

/// O XP de uma ficha de mesa (o mestre define, o input fica travado): o valor e a linha que o explica.
fn budget(table: Option<&PageTable>, xp: Option<&PageXp>) -> (i64, String) {
    let starting = table.and_then(|t| t.starting_xp).unwrap_or(0);
    let value = xp.and_then(|x| x.xp).unwrap_or(starting);
    let note = if xp.is_some() {
        set_by_master_text(value)
    } else if starting != 0 {
        starting_xp_text(starting)
    } else {
        WAITING_XP_TEXT.to_owned()
    };
    (value, note)
}

/// O que a página monta de uma ficha lida. `table` é a mesa **quando a leitura a achou** (ficha sem `mesa_id`,
/// leitura que falhou ou mesa que a RLS esconde dão `None`); `xp` é a linha de XP quando veio.
pub fn character_view(
    user_id: &str,
    character: &PageCharacter,
    table: Option<&PageTable>,
    xp: Option<&PageXp>,
) -> CharacterView {
    let table_id = character.table_id.as_deref().filter(|t| !t.is_empty());
    let name = display_name(character);
    let is_owner = character.owner_id.as_deref() == Some(user_id);
    let status = character
        .status
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(DRAFT)
        .to_owned();
    let place = place(user_id, &name, table_id, table);
    let can_edit = (is_owner && status == DRAFT) || place.is_game_master;
    let (budget_value, xp_note) = if table_id.is_some() {
        let (value, note) = budget(table, xp);
        (Some(value), note)
    } else {
        (None, String::new())
    };
    let review_note = character
        .review_note
        .as_deref()
        .filter(|n| is_owner && status == DRAFT && !crate::js_trim(n).is_empty())
        .map(str::to_owned);

    CharacterView {
        id: character.id.clone(),
        name,
        table_text: place.table_text,
        back: place.back,
        back_text: place.back_text,
        crumbs: place.crumbs,
        is_owner,
        is_game_master: place.is_game_master,
        status,
        can_edit,
        xp_note,
        budget_value,
        creation_limits: table
            .map(|t| &t.creation_limits)
            .filter(|v| v.as_object().is_some_and(|m| !m.is_empty()))
            .cloned(),
        texts: Texts {
            description: text_or_empty(character.description.as_ref()),
            history: text_or_empty(character.history.as_ref()),
            background: text_or_empty(character.background.as_ref()),
            notes: text_or_empty(character.notes.as_ref()),
        },
        sheet: sheet_to_load(&character.sheet),
        review_note,
        table_id: character.table_id.clone(),
        portrait_path: character.image_path.clone().filter(|p| !p.is_empty()),
        portrait_position: PortraitPosition::from_row(character.image_position.as_ref()),
    }
}

fn list_link() -> Link {
    Link {
        page: LIST_PAGE,
        id: None,
    }
}

// ------------------------------------------------------------ as chamadas

impl<T: crate::http::Transport> Client<T> {
    /// Abre a página da ficha com a sessão do usuário: lê o personagem, a mesa e o XP (em fila, como a página)
    /// ou cria o personagem novo. Não se repete: a criação falha no meio vira o texto do erro.
    pub async fn open_character(
        &self,
        session: &Session,
        user_id: &str,
        target: &Target,
    ) -> Opened {
        let id = match target {
            Target::Missing => return Opened::Failed(NO_CHARACTER_TEXT.to_owned()),
            Target::New { table_id } => {
                return match self
                    .write(
                        session,
                        &new_character_mutation(user_id, table_id.as_deref()),
                    )
                    .await
                {
                    Ok(w) => match w.data.get("id").and_then(Value::as_str) {
                        Some(id) => Opened::Created { id: id.to_owned() },
                        None => Opened::Failed(create_error_text(&Error::Decode(
                            "a resposta não traz o id".into(),
                        ))),
                    },
                    Err(e) => Opened::Failed(create_error_text(&e)),
                };
            }
            Target::Existing(id) => id,
        };
        let character = match self.maybe_single(session, &character_query(id)).await {
            Ok(Some(c)) => c,
            Ok(None) => return Opened::Failed(NOT_FOUND_TEXT.to_owned()),
            Err(e) => return Opened::Failed(load_error_text(&e)),
        };
        let table_id = character.table_id.as_deref().filter(|t| !t.is_empty());
        let (table, xp) = match table_id {
            Some(t) => {
                // o erro de cada uma das duas leituras nunca é lido: sem dado, a página segue sem ele
                let table = self
                    .maybe_single(session, &table_query(t))
                    .await
                    .ok()
                    .flatten();
                let xp = self
                    .maybe_single(session, &xp_query(id))
                    .await
                    .ok()
                    .flatten();
                (table, xp)
            }
            None => (None, None),
        };
        Opened::Ready(Box::new(character_view(
            user_id,
            &character,
            table.as_ref(),
            xp.as_ref(),
        )))
    }
}

/// O que a tela de `personagem/` pede ao pacote da conta: abrir a ficha (ou criar a nova). Quem monta a tela
/// escreve contra este trait; o pacote da conta o implementa com a sessão e o cliente, e o teste com
/// respostas de mentira. A chamada não se repete por conta própria e não lança: tudo vira um dos casos de
/// [`Opened`].
pub trait FichaApi {
    /// Abre `personagem/?id=` (ou `?novo=1`).
    fn open(&self, target: &Target) -> impl Future<Output = Opened>;
}

/// O endereço da página da ficha com o `id` dado (depois de criar o personagem novo).
pub fn character_link(id: &str) -> Link {
    Link {
        page: CHARACTER_PAGE,
        id: Some(id.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_decides_what_to_open() {
        let t = Target::from_query;
        assert_eq!(t(Some("a"), None, None), Target::Existing("a".into()));
        assert_eq!(
            t(Some("a"), Some("1"), Some("m")),
            Target::Existing("a".into())
        );
        assert_eq!(t(Some(""), None, None), Target::Missing);
        assert_eq!(t(None, None, Some("m")), Target::Missing);
        assert_eq!(
            t(None, Some("1"), Some("m")),
            Target::New {
                table_id: Some("m".into())
            }
        );
        assert_eq!(
            t(Some(""), Some("0"), Some("")),
            Target::New { table_id: None }
        );
        assert_eq!(t(None, Some(""), None), Target::Missing);
    }

    #[test]
    fn the_link_drops_one_slash_of_the_base() {
        let l = Link {
            page: "mesa/grupo",
            id: Some("x".into()),
        };
        assert_eq!(l.href("/centelha/"), "/centelha/mesa/grupo?id=x");
        assert_eq!(l.href("/"), "/mesa/grupo?id=x");
        assert_eq!(list_link().href("/centelha"), "/centelha/mesas");
    }

    #[test]
    fn only_a_sheet_with_keys_loads() {
        assert_eq!(sheet_to_load(&json!({})), None);
        assert_eq!(sheet_to_load(&json!([])), None);
        assert_eq!(sheet_to_load(&json!("")), None);
        assert_eq!(sheet_to_load(&json!(5)), None);
        assert_eq!(sheet_to_load(&Value::Null), None);
        assert_eq!(sheet_to_load(&json!({"a": 1})), Some(json!({"a": 1})));
        assert_eq!(sheet_to_load(&json!("abc")), Some(json!("abc")));
    }
}
