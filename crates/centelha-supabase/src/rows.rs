//! As linhas das tabelas que o cliente lê, com os nomes das colunas em
//! português traduzidos na leitura.
//!
//! O site pede quase sempre só algumas colunas (`select('id, nome')`), então
//! todo campo fora a chave tem valor padrão quando não vem. As datas ficam
//! como o texto ISO que o PostgREST devolve.

use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::query::{PublicRelation, Relation};

/// `profiles`: o perfil de cada conta.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "nome", default)]
    pub name: String,
    #[serde(rename = "criado_em", default)]
    pub created_at: String,
    /// As preferências do site guardadas na conta.
    #[serde(default)]
    pub config: Option<Value>,
}

/// `mesas`: a mesa (a sessão de jogo).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Table {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "nome", default)]
    pub name: String,
    #[serde(rename = "descricao", default)]
    pub description: String,
    #[serde(rename = "mestre_id", default)]
    pub game_master_id: String,
    #[serde(rename = "codigo_convite", default)]
    pub invite_code: String,
    #[serde(rename = "criado_em", default)]
    pub created_at: String,
    #[serde(rename = "xp_inicial", default)]
    pub starting_xp: i64,
    /// O que o mestre revela aos jogadores (`fichaColegas`, `vidaColegas`...).
    #[serde(rename = "revelar", default)]
    pub reveal: Value,
    #[serde(rename = "combate", default)]
    pub combat: Value,
    #[serde(rename = "gravar_lances", default)]
    pub record_strikes: bool,
}

/// O papel de quem está na mesa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum MemberRole {
    #[serde(rename = "mestre")]
    GameMaster,
    #[serde(rename = "jogador")]
    Player,
}

impl MemberRole {
    /// O texto da coluna `papel` (`mestre` ou `jogador`).
    pub fn as_str(self) -> &'static str {
        match self {
            MemberRole::GameMaster => "mestre",
            MemberRole::Player => "jogador",
        }
    }
}

/// `mesa_membros`: quem está em qual mesa.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TableMember {
    #[serde(rename = "mesa_id", default)]
    pub table_id: String,
    #[serde(default)]
    pub user_id: String,
    #[serde(rename = "papel", default)]
    pub role: Option<MemberRole>,
    #[serde(rename = "entrou_em", default)]
    pub joined_at: String,
    /// A mesa embutida (`mesa:mesas(id, nome)` ou `mesas(nome)`).
    #[serde(rename = "mesa", alias = "mesas", default)]
    pub table: Option<Table>,
}

/// Em que pé está a ficha na mesa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum CharacterStatus {
    #[serde(rename = "rascunho")]
    Draft,
    #[serde(rename = "enviado")]
    Submitted,
    #[serde(rename = "aprovado")]
    Approved,
}

/// `personagens`: o personagem, com a ficha como JSON (ADR 0004).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Character {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "dono_id", default)]
    pub owner_id: String,
    #[serde(rename = "mesa_id", default)]
    pub table_id: Option<String>,
    #[serde(rename = "nome", default)]
    pub name: String,
    #[serde(rename = "conceito", default)]
    pub concept: String,
    /// A ficha como o site atual a grava.
    #[serde(rename = "ficha", default)]
    pub sheet: Value,
    #[serde(rename = "descricao", default)]
    pub description: String,
    #[serde(rename = "historia", default)]
    pub history: String,
    #[serde(default)]
    pub background: String,
    #[serde(rename = "anotacoes", default)]
    pub notes: String,
    #[serde(rename = "imagem_path", default)]
    pub image_path: Option<String>,
    #[serde(rename = "imagem_pos", default)]
    pub image_position: Option<Value>,
    #[serde(rename = "atualizado_em", default)]
    pub updated_at: String,
    #[serde(default)]
    pub status: Option<CharacterStatus>,
    #[serde(rename = "revisao_nota", default)]
    pub review_note: String,
    #[serde(rename = "aprovado_em", default)]
    pub approved_at: Option<String>,
    #[serde(rename = "aprovado_por", default)]
    pub approved_by: Option<String>,
    /// A vaga (o personagem que o mestre abriu para alguém reivindicar).
    #[serde(rename = "vaga", default)]
    pub slot: Option<String>,
    #[serde(rename = "codigo_vaga", default)]
    pub slot_code: Option<String>,
    /// O resumo que a mesa mostra (Vida, Energia...).
    #[serde(rename = "resumo", default)]
    pub summary: Value,
    /// A mesa embutida (`mesa:mesas(nome)`).
    #[serde(rename = "mesa", alias = "mesas", default)]
    pub table: Option<Table>,
}

/// `personagem_xp`: o XP que o mestre da mesa deu ao personagem (`migracao.sql`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CharacterXp {
    #[serde(rename = "personagem_id", default)]
    pub character_id: String,
    #[serde(default)]
    pub xp: i64,
    /// Quem definiu (o mestre); some se a conta dele foi excluída.
    #[serde(rename = "definido_por", default)]
    pub set_by: Option<String>,
    #[serde(rename = "atualizado_em", default)]
    pub updated_at: String,
}

/// `arquivos`: os anexos do jogador e os handouts do mestre (arquivo no Storage ou link).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Attachment {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "mesa_id", default)]
    pub table_id: Option<String>,
    #[serde(rename = "personagem_id", default)]
    pub character_id: Option<String>,
    #[serde(rename = "dono_id", default)]
    pub owner_id: String,
    #[serde(rename = "nome", default)]
    pub name: String,
    /// O caminho no Storage; **nulo no anexo que é link** (`migracao-7.sql:11` tira o `not null`).
    #[serde(rename = "storage_path", default)]
    pub storage_path: Option<String>,
    /// O balde do Storage (`personagens`, `mesa`, `itens`).
    #[serde(default)]
    pub bucket: String,
    #[serde(rename = "tipo", default)]
    pub kind: String,
    /// `mapa` para os mapas da mesa; vazio nos demais.
    #[serde(rename = "categoria", default)]
    pub category: String,
    #[serde(rename = "visivel_jogadores", default)]
    pub visible_to_players: bool,
    /// Os jogadores que veem (quando não é para todos).
    #[serde(rename = "visivel_para", default)]
    pub visible_to: Vec<String>,
    /// O endereço, quando o anexo é um link e não um arquivo.
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub meta: Value,
    #[serde(rename = "ordem", default)]
    pub order: i64,
    #[serde(rename = "criado_em", default)]
    pub created_at: String,
}

/// `mesa_relogios`: os relógios da campanha (o que avança sozinho).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Clock {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "mesa_id", default)]
    pub table_id: String,
    #[serde(rename = "nome", default)]
    pub name: String,
    #[serde(rename = "segmentos", default)]
    pub segments: i64,
    #[serde(rename = "preenchidos", default)]
    pub filled: i64,
    #[serde(rename = "cor", default)]
    pub color: String,
    #[serde(rename = "nota", default)]
    pub note: String,
    #[serde(rename = "visivel_jogadores", default)]
    pub visible_to_players: bool,
    #[serde(rename = "ordem", default)]
    pub order: i64,
    #[serde(rename = "criado_em", default)]
    pub created_at: String,
}

/// `mesa_sessoes`: o diário de sessões da mesa.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PlaySession {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "mesa_id", default)]
    pub table_id: String,
    #[serde(rename = "numero", default)]
    pub number: i64,
    #[serde(rename = "titulo", default)]
    pub title: String,
    /// A data (`AAAA-MM-DD`), quando o mestre pôs.
    #[serde(rename = "data", default)]
    pub date: Option<String>,
    #[serde(rename = "resumo", default)]
    pub summary: String,
    #[serde(rename = "notas", default)]
    pub notes: String,
    #[serde(rename = "ganchos", default)]
    pub hooks: String,
    #[serde(default)]
    pub xp: i64,
    #[serde(rename = "visivel_jogadores", default)]
    pub visible_to_players: bool,
    #[serde(rename = "criado_em", default)]
    pub created_at: String,
}

/// `mesa_notas`: as notas rápidas do mestre.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TableNote {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "mesa_id", default)]
    pub table_id: String,
    #[serde(rename = "titulo", default)]
    pub title: String,
    #[serde(rename = "corpo", default)]
    pub body: String,
    #[serde(rename = "visivel_jogadores", default)]
    pub visible_to_players: bool,
    #[serde(rename = "ordem", default)]
    pub order: i64,
    #[serde(rename = "criado_em", default)]
    pub created_at: String,
}

/// `mesa_criaturas`: as criaturas do bestiário que o mestre trouxe para a mesa.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TableCreature {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "mesa_id", default)]
    pub table_id: String,
    /// O `id` da criatura no bestiário (texto do jogo).
    #[serde(rename = "monstro_id", default)]
    pub creature_id: String,
    #[serde(rename = "notas", default)]
    pub notes: String,
    #[serde(rename = "apelido", default)]
    pub nickname: String,
    /// A variante da casa: o que vale só nesta mesa.
    #[serde(rename = "dados", default)]
    pub data: Value,
    #[serde(rename = "grupo", default)]
    pub group: String,
    #[serde(rename = "visivel_jogadores", default)]
    pub visible_to_players: bool,
    #[serde(rename = "ordem", default)]
    pub order: i64,
    #[serde(rename = "criado_em", default)]
    pub created_at: String,
}

/// Uma conta, como a `admin_listar_contas` a devolve (só o admin vê; `migracao-3.sql:39-52`). O nulo vale o
/// padrão só onde a função pode mandá-lo: o `email` e o `criado_em` vêm de `auth.users`, que os aceita nulos. O
/// `id` e o `is_admin` nunca vêm nulos, e o `nome` vem com `coalesce(p.nome, '')`: nulo neles é erro, para não
/// aparecer "Excluir" para um `id` vazio (tarefa 125).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Account {
    pub id: String,
    #[serde(rename = "nome")]
    pub name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub email: String,
    pub is_admin: bool,
    #[serde(rename = "criado_em", default, deserialize_with = "null_default")]
    pub created_at: String,
}

/// `migracoes`: as migrações aplicadas no banco. A única tabela que o banco
/// abre à chave `anon`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Migration {
    #[serde(rename = "numero", default)]
    pub number: i64,
    #[serde(rename = "arquivo", default)]
    pub file: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    /// Aplicada à mão, fora do roteiro.
    #[serde(rename = "a_mao", default)]
    pub by_hand: bool,
    #[serde(rename = "aplicada_em", default)]
    pub applied_at: String,
}

/// O valor ou o padrão quando vem `null` (o JavaScript não tropeça num nulo; sem isto, um nulo derrubava a lista).
fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// Uma linha da `grupo_visivel`: um colega de mesa como o mestre deixa ver.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PartyMember {
    pub id: String,
    #[serde(rename = "nome", default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(rename = "conceito", default, deserialize_with = "null_default")]
    pub concept: String,
    #[serde(rename = "dono_id", default, deserialize_with = "null_default")]
    pub owner_id: String,
    #[serde(rename = "imagem_path", default)]
    pub image_path: Option<String>,
    /// O quanto da ficha se vê: `tudo`, `fisico` ou outro (nada).
    #[serde(rename = "nivel", default, deserialize_with = "null_default")]
    pub level: String,
    /// A ficha inteira (`tudo`), o físico (`fisico`) ou `{}`.
    #[serde(rename = "dados", default)]
    pub data: Value,
    /// O resumo liberado (Vida, Energia, situação).
    #[serde(default)]
    pub extra: Value,
}

impl Relation for Profile {
    const NAME: &'static str = "profiles";
}
impl Relation for Table {
    const NAME: &'static str = "mesas";
}
impl Relation for TableMember {
    const NAME: &'static str = "mesa_membros";
}
impl Relation for Character {
    const NAME: &'static str = "personagens";
}
impl Relation for CharacterXp {
    const NAME: &'static str = "personagem_xp";
}
impl Relation for Attachment {
    const NAME: &'static str = "arquivos";
}
impl Relation for Clock {
    const NAME: &'static str = "mesa_relogios";
}
impl Relation for PlaySession {
    const NAME: &'static str = "mesa_sessoes";
}
impl Relation for TableNote {
    const NAME: &'static str = "mesa_notas";
}
impl Relation for TableCreature {
    const NAME: &'static str = "mesa_criaturas";
}
impl Relation for Migration {
    const NAME: &'static str = "migracoes";
}
impl PublicRelation for Migration {}
