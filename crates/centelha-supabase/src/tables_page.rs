//! A página "Mesas / Fichas" (`mesas.astro` do site atual): as duas leituras, as três ações e o que a tela
//! diz, como funções puras. A tela é de quem desenha a página (a ilha); aqui estão os pedidos, a ordem, os
//! cartões que saem das linhas e os textos.
//!
//! O que a página lê e escreve (`src/pages/mesas.astro`, fonte fixada em `5ab1339a`):
//!
//! | o quê | chamada do site atual | aqui |
//! |---|---|---|
//! | as minhas fichas | `from('personagens').select('id, nome, conceito, imagem_path, imagem_pos, mesa_id, mesa:mesas(nome)').eq('dono_id', eu).order('atualizado_em', { ascending: false })` | [`my_characters_query`] |
//! | os retratos | `storage.from('personagens').createSignedUrls(caminhos, 3600)` | [`portrait_paths`], [`PORTRAIT_SECONDS`] |
//! | as minhas mesas | `from('mesa_membros').select('papel, mesa:mesas(id, nome, descricao, codigo_convite, mestre_id)').eq('user_id', eu).order('entrou_em', { ascending: true })` | [`my_memberships_query`] |
//! | novo personagem | `from('personagens').insert({ dono_id, mesa_id: null, nome: 'Novo personagem' }).select('id').single()` | [`blank_character_mutation`] |
//! | criar mesa | `rpc('criar_mesa', { p_nome, p_descricao })` | [`crate::create_table_mutation`] |
//! | a ficha do "Ver ficha resumida" | `from('personagens').select('ficha').eq('id', id).maybeSingle()` | [`character_sheet_query`], [`Client::character_sheet`] |
//! | entrar por código | `rpc('entrar_na_mesa', { p_codigo })` | [`crate::join_table_mutation`] |
//!
//! O filtro por `dono_id` e por `user_id` é indispensável (a RLS deixa o mestre ler as fichas dos jogadores e
//! as linhas de todos os membros das suas mesas): sem ele a lista traria o que não é da pessoa.
//!
//! As linhas desta página são tipos próprios ([`MyCharacter`], [`MyMembership`]): só as colunas que a
//! consulta pede, todas tolerantes (um campo nulo ou ausente não derruba a lista, como no JavaScript).
//!
//! Paridade: `tests/parity/tables-page.json`, de `tools/parity/tables-page.mjs`, que roda o código da página
//! de verdade (a parte `<script>` do `mesas.astro`, cortada e executada) contra o `postgrest-js` e o
//! `storage-js` reais com o `fetch` trocado: os pedidos que saem e o que a página escreve a cada resposta.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

use crate::Error;
use crate::client::Client;
use crate::config::Session;
use crate::group_text::message;
use crate::http::Transport;
use crate::mutation::Mutation;
use crate::query::{Direction, Relation, Select};
use crate::storage::{Bucket, SignedUrl};

/// O nome do personagem novo (`nome: 'Novo personagem'`).
pub const BLANK_CHARACTER_NAME: &str = "Novo personagem";
/// Por quantos segundos o retrato assinado vale (`createSignedUrls(..., 3600)`).
pub const PORTRAIT_SECONDS: u64 = 3600;
/// Quando o nome está vazio (`|| 'Sem nome'`).
pub const NO_NAME_TEXT: &str = "Sem nome";
/// Onde está a ficha que não é de mesa nenhuma (`'Ficha avulsa'`).
pub const STANDALONE_TEXT: &str = "Ficha avulsa";
/// A página da ficha (`personagem?id=`), a do Escudo (`mesa?id=`) e a do Grupo (`mesa/grupo?id=`).
pub const CHARACTER_PAGE: &str = "personagem";
pub const TABLE_PAGE: &str = "mesa";
pub const GROUP_PAGE: &str = "mesa/grupo";
/// A chave da aba escolhida no telefone (`localStorage`, R26: a mesma do site atual).
pub const TAB_KEY: &str = "centelha:mesas:aba";

/// A linha de `personagens` com as colunas que a página pede.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MyCharacter {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "nome", default)]
    pub name: Option<String>,
    #[serde(rename = "conceito", default)]
    pub concept: Option<String>,
    #[serde(rename = "imagem_path", default)]
    pub image_path: Option<String>,
    /// O enquadramento do retrato (`{ x, y, z }`), do jeito que a ficha o gravou.
    #[serde(rename = "imagem_pos", default)]
    pub image_position: Option<Value>,
    #[serde(rename = "mesa_id", default)]
    pub table_id: Option<String>,
    /// A mesa embutida (`mesa:mesas(nome)`).
    #[serde(rename = "mesa", default)]
    pub table: Option<NamedTable>,
}

/// `mesa:mesas(nome)`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NamedTable {
    #[serde(rename = "nome", default)]
    pub name: Option<String>,
}

/// A linha de `mesa_membros` com as colunas que a página pede.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MyMembership {
    #[serde(rename = "papel", default)]
    pub role: Option<String>,
    /// `mesa:mesas(id, nome, descricao, codigo_convite, mestre_id)`.
    #[serde(rename = "mesa", default)]
    pub table: Option<MyTable>,
}

/// A mesa embutida na linha de membro.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MyTable {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "nome", default)]
    pub name: Option<String>,
    #[serde(rename = "descricao", default)]
    pub description: Option<String>,
    #[serde(rename = "codigo_convite", default)]
    pub invite_code: Option<String>,
    #[serde(rename = "mestre_id", default)]
    pub game_master_id: Option<String>,
}

impl Relation for MyCharacter {
    const NAME: &'static str = "personagens";
}
impl Relation for MyMembership {
    const NAME: &'static str = "mesa_membros";
}

// ------------------------------------------------------------ os pedidos

/// As fichas da pessoa: só as dela (`dono_id`), da mais recente à mais antiga (`atualizado_em`).
pub fn my_characters_query(user_id: &str) -> Select<MyCharacter> {
    Select::new()
        .columns("id, nome, conceito, imagem_path, imagem_pos, mesa_id, mesa:mesas(nome)")
        .eq("dono_id", user_id)
        .order("atualizado_em", Direction::Descending)
}

/// As filiações da pessoa: só as dela (`user_id`), da mais antiga à mais nova (`entrou_em`).
pub fn my_memberships_query(user_id: &str) -> Select<MyMembership> {
    Select::new()
        .columns("papel, mesa:mesas(id, nome, descricao, codigo_convite, mestre_id)")
        .eq("user_id", user_id)
        .order("entrou_em", Direction::Ascending)
}

/// O personagem em branco: `insert({ dono_id, mesa_id: null, nome: 'Novo personagem' }).select('id').single()`.
pub fn blank_character_mutation(user_id: &str) -> Mutation {
    crate::character_page::new_character_mutation(user_id, None)
}

/// Os `id` e os caminhos do retrato das fichas que têm retrato (`imagem_path` verdadeiro), na ordem da lista:
/// é a lista que se pede ao Storage, e a resposta volta na mesma ordem.
pub fn portrait_paths(rows: &[MyCharacter]) -> Vec<(&str, &str)> {
    rows.iter()
        .filter_map(|p| match p.image_path.as_deref() {
            Some(path) if !path.is_empty() => Some((p.id.as_str(), path)),
            _ => None,
        })
        .collect()
}

// ------------------------------------------------------------ os cartões

/// Um cartão de personagem, como a página o escreve (sem escapar: quem escreve escapa).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterCard {
    pub id: String,
    /// O nome sem as bordas em branco, ou [`NO_NAME_TEXT`].
    pub name: String,
    /// O conceito, quando há.
    pub concept: Option<String>,
    /// O nome da mesa onde a ficha está, ou [`STANDALONE_TEXT`].
    pub place: String,
    /// O retrato assinado, quando a ficha tem retrato e o Storage o assinou.
    pub portrait: Option<String>,
    /// O enquadramento do retrato (`object-position`, `transform-origin` e `scale`), no mesmo texto do site atual.
    pub portrait_style: String,
    /// O enquadramento cru (`imagem_pos`), só quando é objeto (`q` do `mesas.astro`): o que o botão "Ver ficha
    /// resumida" leva em `data-pos`. O card usa `x`, `y` e `z` com os padrões dele.
    pub portrait_pos: Option<Value>,
    /// O nome cru da mesa (`p.mesa?.nome`), quando há; `place` já troca a falta dele por [`STANDALONE_TEXT`].
    pub table_name: Option<String>,
}

/// Os cartões das fichas. `signed` é a resposta do Storage para [`portrait_paths`], na mesma ordem (um
/// elemento sem URL assinada deixa o retrato de fora, sem aviso: o cartão cai no `◈`); `None` quando o
/// pedido falhou.
pub fn character_cards(rows: &[MyCharacter], signed: Option<&[SignedUrl]>) -> Vec<CharacterCard> {
    let mut urls: HashMap<&str, &str> = HashMap::new();
    if let Some(signed) = signed {
        for ((id, _), s) in portrait_paths(rows).into_iter().zip(signed) {
            if let Some(url) = s.signed_url.as_deref().filter(|u| !u.is_empty()) {
                urls.insert(id, url);
            }
        }
    }
    rows.iter()
        .map(|p| CharacterCard {
            id: p.id.clone(),
            name: {
                let name = js_trim(p.name.as_deref().unwrap_or(""));
                if name.is_empty() {
                    NO_NAME_TEXT.to_owned()
                } else {
                    name.to_owned()
                }
            },
            concept: p.concept.clone().filter(|c| !c.is_empty()),
            place: p
                .table
                .as_ref()
                .and_then(|t| t.name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| STANDALONE_TEXT.to_owned()),
            portrait: urls.get(p.id.as_str()).map(|u| (*u).to_owned()),
            portrait_style: portrait_style(p.image_position.as_ref()),
            portrait_pos: p
                .image_position
                .clone()
                .filter(|v| v.is_object() || v.is_array()),
            table_name: p
                .table
                .as_ref()
                .and_then(|t| t.name.clone())
                .filter(|n| !n.is_empty()),
        })
        .collect()
}

/// O enquadramento: x e y vão em `object-position` e `transform-origin`, z em `scale()`. Sem enquadramento
/// (ou com um que não é objeto), 50% 50% e escala 1; cada campo que falta (ou é nulo) cai no padrão.
fn portrait_style(position: Option<&Value>) -> String {
    let object = position.filter(|v| v.is_object() || v.is_array());
    let field = |key: &str, default: &str| -> String {
        match object.and_then(|o| o.get(key)) {
            None | Some(Value::Null) => default.to_owned(),
            Some(v) => js_text(v),
        }
    };
    let (x, y, z) = (field("x", "50"), field("y", "50"), field("z", "1"));
    format!("object-position:{x}% {y}%;transform-origin:{x}% {y}%;transform:scale({z})")
}

/// O papel de quem está na mesa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableRole {
    GameMaster,
    Player,
}

impl TableRole {
    /// A etiqueta do cartão.
    pub fn label(self) -> &'static str {
        match self {
            TableRole::GameMaster => "Mestre",
            TableRole::Player => "Jogador",
        }
    }
}

/// Um cartão de mesa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableCard {
    pub id: String,
    pub name: String,
    /// A descrição, quando há.
    pub description: Option<String>,
    pub role: TableRole,
    /// O código de convite, **só para o mestre** (o jogador não o vê, mesmo que a linha o traga).
    pub invite_code: Option<String>,
}

impl TableCard {
    /// A página do cartão: o mestre vai ao Escudo (`mesa`), o jogador ao Grupo (`mesa/grupo`), que é a casa dele.
    pub fn destination(&self) -> &'static str {
        match self.role {
            TableRole::GameMaster => TABLE_PAGE,
            TableRole::Player => GROUP_PAGE,
        }
    }
}

/// Os cartões das mesas: as linhas sem mesa saem, e é mestre quem tem `papel` `mestre` ou é o `mestre_id`
/// da mesa. A ordem é a da leitura.
pub fn table_cards(rows: &[MyMembership], user_id: &str) -> Vec<TableCard> {
    rows.iter()
        .filter_map(|r| {
            let m = r.table.as_ref()?;
            let master =
                r.role.as_deref() == Some("mestre") || m.game_master_id.as_deref() == Some(user_id);
            Some(TableCard {
                id: m.id.clone(),
                name: m.name.clone().unwrap_or_default(),
                description: m.description.clone().filter(|d| !d.is_empty()),
                role: if master {
                    TableRole::GameMaster
                } else {
                    TableRole::Player
                },
                invite_code: master.then(|| m.invite_code.clone().unwrap_or_default()),
            })
        })
        .collect()
}

/// O número na aba: vazio quando é zero (`"Mesas 0"` é ruído).
pub fn tab_count(n: usize) -> String {
    if n == 0 { String::new() } else { n.to_string() }
}

// ------------------------------------------------------------ o que o cliente faz com eles

impl<T: Transport> Client<T> {
    /// As fichas da pessoa, prontas para a lista: a leitura ([`my_characters_query`]) e, para as que têm
    /// retrato, as URLs assinadas em um lote só (`createSignedUrls`, [`PORTRAIT_SECONDS`]). Se o Storage
    /// falha, as fichas saem sem retrato (o cartão cai no `◈`, sem aviso, como no site atual); se a
    /// leitura falha, é o erro da leitura.
    pub async fn my_characters(
        &self,
        session: &Session,
        user_id: &str,
    ) -> Result<Vec<CharacterCard>, Error> {
        let rows = self.select(session, &my_characters_query(user_id)).await?;
        let paths: Vec<&str> = portrait_paths(&rows).into_iter().map(|(_, p)| p).collect();
        let signed = if paths.is_empty() {
            None
        } else {
            self.create_signed_urls(session, Bucket::Characters, &paths, PORTRAIT_SECONDS)
                .await
                .ok()
        };
        Ok(character_cards(&rows, signed.as_deref()))
    }

    /// As mesas da pessoa, prontas para a lista ([`my_memberships_query`] e [`table_cards`]).
    pub async fn my_tables(
        &self,
        session: &Session,
        user_id: &str,
    ) -> Result<Vec<TableCard>, Error> {
        let rows = self.select(session, &my_memberships_query(user_id)).await?;
        Ok(table_cards(&rows, user_id))
    }

    /// A ficha do personagem para o card resumido: a linha ([`character_sheet_query`], `maybeSingle`) e o
    /// `|| {}` ([`sheet_or_empty`]). Erro da leitura é o erro; mais de uma linha é erro, como no `maybeSingle`.
    pub async fn character_sheet(
        &self,
        session: &Session,
        character_id: &str,
    ) -> Result<Value, Error> {
        let row = self
            .maybe_single(session, &character_sheet_query(character_id))
            .await?;
        Ok(sheet_or_empty(row.map(|r| r.ficha)))
    }

    /// Cria o personagem em branco e devolve o `id` que o banco deu. Não se repete.
    pub async fn create_blank_character(
        &self,
        session: &Session,
        user_id: &str,
    ) -> Result<String, Error> {
        let w = self
            .write(session, &blank_character_mutation(user_id))
            .await?;
        w.data
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| Error::Decode("a resposta não traz o id".into()))
    }
}

/// A linha de `personagens` com só a ficha (`select('ficha')`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SheetRow {
    /// A ficha (JSON). Coluna nula ou ausente vira `null`.
    #[serde(default)]
    pub ficha: Value,
}

impl Relation for SheetRow {
    const NAME: &'static str = "personagens";
}

/// `from('personagens').select('ficha').eq('id', id)`, lida com `maybeSingle()`: a ficha de um personagem, para
/// o "Ver ficha resumida". Feita no clique, não ao abrir a página.
pub fn character_sheet_query(character_id: &str) -> Select<SheetRow> {
    Select::new().columns("ficha").eq("id", character_id)
}

/// `data?.ficha || {}`: a ficha, ou o objeto vazio quando ela é falsa em JavaScript (`null`, `0`, `""`,
/// `false`) ou quando não veio linha nenhuma.
pub fn sheet_or_empty(sheet: Option<Value>) -> Value {
    let falsy = match &sheet {
        None | Some(Value::Null | Value::Bool(false)) => true,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f == 0.0),
        Some(Value::String(s)) => s.is_empty(),
        Some(_) => false,
    };
    if falsy {
        Value::Object(serde_json::Map::new())
    } else {
        sheet.unwrap_or(Value::Null)
    }
}

/// A leitura da ficha falhou: `'Erro ao abrir a ficha: ' + error.message`.
pub fn sheet_error_text(e: &Error) -> String {
    format!("Erro ao abrir a ficha: {}", message(e))
}

/// O que o card resumido de `mesas/` pede: a ficha de um personagem, no clique.
#[derive(Debug, Clone, PartialEq)]
pub enum SheetRead {
    /// A ficha, já com o `|| {}` aplicado.
    Ready(Value),
    /// A leitura falhou: o texto inteiro, `Erro ao abrir a ficha: ...`.
    Failed(String),
    /// Sem sessão: a página pede a entrada.
    NoSession,
    /// A rede não deixou renovar a sessão.
    Unreachable,
}

/// A leitura da ficha do "Ver ficha resumida" (a `mesas/`, tarefa 072). Fica à parte do [`MesasApi`] para quem já
/// o implementa não ter de mudar; o pacote da conta implementa os dois.
pub trait SheetApi {
    fn character_sheet(&self, character_id: &str) -> impl Future<Output = SheetRead>;
}

// ------------------------------------------------------------ o que a tela recebe

/// As duas listas, cada uma com o seu resultado: uma falha não derruba a outra (como no site atual).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lists {
    /// As fichas, ou o texto do erro da leitura.
    pub characters: Result<Vec<CharacterCard>, String>,
    /// As mesas, ou o texto do erro da leitura.
    pub tables: Result<Vec<TableCard>, String>,
}

/// O que a abertura da página deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Loaded {
    Ready(Lists),
    /// Não há sessão (ou o servidor recusou renová-la): a página pede a entrada.
    NoSession,
    /// A sessão guardada venceu e a rede não deixou renová-la: a página diz que não deu para falar com o
    /// servidor, e a sessão fica guardada para tentar de novo.
    Unreachable,
}

/// O que uma ação deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionResult {
    /// Deu certo: a página vai para `page` com `?id=` (`personagem` ou `mesa`).
    Done { page: &'static str, id: String },
    /// Não deu: o texto que a linha de mensagem mostra.
    Failed(String),
    /// Sem sessão: a página pede a entrada.
    NoSession,
    /// A rede não deixou renovar a sessão.
    Unreachable,
}

/// O que a tela de `mesas/` pede ao pacote da conta: as duas listas e as três ações. Quem monta a tela (a
/// ilha, sem Leptos) escreve contra este trait; o pacote da conta o implementa com a sessão e o cliente
/// (`centelha_conta::tables::SessionApi`), e o teste com respostas de mentira. As chamadas não se repetem
/// por conta própria e nenhuma delas lança: tudo vira um dos casos acima.
pub trait MesasApi {
    /// As duas listas, lidas ao mesmo tempo, com os retratos assinados.
    fn load(&self) -> impl Future<Output = Loaded>;
    /// "+ Novo Personagem": a ficha em branco, sem mesa.
    fn create_character(&self) -> impl Future<Output = ActionResult>;
    /// "Criar": a mesa nova, com o nome e a descrição como a pessoa os escreveu.
    fn create_table(&self, name: &str, description: &str) -> impl Future<Output = ActionResult>;
    /// "Entrar": entra pelo código de convite.
    fn join_table(&self, code: &str) -> impl Future<Output = ActionResult>;
}

// ------------------------------------------------------------ os textos

/// A lista de fichas vazia, em pedaços `(texto, em negrito)`: "Nenhum personagem ainda. Crie um em
/// **Novo Personagem**, ou monte a ficha em Ferramentas › Ficha de Personagem e use **Salvar ficha**."
pub const EMPTY_CHARACTERS: [(&str, bool); 5] = [
    ("Nenhum personagem ainda. Crie um em ", false),
    ("Novo Personagem", true),
    (
        ", ou monte a ficha em Ferramentas › Ficha de Personagem e use ",
        false,
    ),
    ("Salvar ficha", true),
    (".", false),
];

/// A lista de mesas vazia.
pub const EMPTY_TABLES: &str =
    "Você ainda não está em nenhuma mesa. Crie uma ou entre com um código abaixo.";

/// A leitura das fichas falhou: `'Erro ao carregar personagens: ' + error.message`.
pub fn characters_error_text(e: &Error) -> String {
    format!("Erro ao carregar personagens: {}", message(e))
}

/// A leitura das mesas falhou. O site atual escreve `'Erro ao carregar: '`, sem dizer o quê; aqui diz
/// (diferença de propósito, regra 9).
pub fn tables_error_text(e: &Error) -> String {
    format!("Erro ao carregar mesas: {}", message(e))
}

/// O que a linha de mensagem diz enquanto cada ação corre.
pub const CREATING_CHARACTER_TEXT: &str = "Criando personagem…";
pub const CREATING_TABLE_TEXT: &str = "Criando…";
pub const JOINING_TABLE_TEXT: &str = "Entrando…";

/// O personagem não foi criado: `'Não deu para criar o personagem: ' + error.message`.
pub fn create_character_error_text(e: &Error) -> String {
    format!("Não deu para criar o personagem: {}", message(e))
}

/// A mesa não foi criada: `'Não deu para criar: ' + error.message`.
pub fn create_table_error_text(e: &Error) -> String {
    format!("Não deu para criar: {}", message(e))
}

/// Não entrou na mesa: `'Código inválido ou erro: ' + error.message`.
pub fn join_table_error_text(e: &Error) -> String {
    format!("Código inválido ou erro: {}", message(e))
}

// ------------------------------------------------------------ o JavaScript, onde a página o usa

/// `String.prototype.trim` do JavaScript: tira o branco das bordas (menos o `U+0085`, que o JavaScript
/// não tem por espaço, e com o `U+FEFF`, que ele tem).
pub fn js_trim(s: &str) -> &str {
    s.trim_matches(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}')
}

/// O texto que o JavaScript escreve para um valor num modelo (`${v}`).
pub(crate) fn js_text(v: &Value) -> String {
    match v {
        Value::Null => "null".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js_number_text(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|e| {
                if e.is_null() {
                    String::new()
                } else {
                    js_text(e)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// `String(numero)` do JavaScript: sem expoente de `1e-6` a `1e21` (exclusive), com expoente fora disso.
pub(crate) fn js_number_text(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    if (1e-6..1e21).contains(&value.abs()) {
        return format!("{value}");
    }
    // `{:e}` dá "1.5e21" e "1e-7"; o JavaScript escreve o sinal do expoente: "1.5e+21"
    let text = format!("{value:e}");
    match text.split_once('e') {
        Some((mantissa, exponent)) if !exponent.starts_with('-') => {
            format!("{mantissa}e+{exponent}")
        }
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn javascript_number_text() {
        for (x, want) in [
            (50.0, "50"),
            (12.5, "12.5"),
            (-3.0, "-3"),
            (0.0, "0"),
            (-0.0, "0"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1e21, "1e+21"),
            (1.5e21, "1.5e+21"),
            (1e-7, "1e-7"),
            (1e-6, "0.000001"),
            (123_456_789_012_345_680_000.0, "123456789012345680000"),
        ] {
            assert_eq!(js_number_text(x), want, "{x}");
        }
    }

    #[test]
    fn javascript_trim_keeps_the_next_line_and_drops_the_byte_order_mark() {
        assert_eq!(js_trim("  a b \t\n"), "a b");
        assert_eq!(js_trim("\u{feff}a\u{feff}"), "a");
        assert_eq!(js_trim("\u{85}a\u{85}"), "\u{85}a\u{85}");
        assert_eq!(js_trim("\u{a0}\u{2003}a\u{2028}"), "a");
    }

    #[test]
    fn the_tab_count_is_empty_for_zero() {
        assert_eq!(tab_count(0), "");
        assert_eq!(tab_count(3), "3");
    }
}
