//! O corpo da aba Grupo (`mesa/grupo.astro` do site atual, tarefa 092, corte (a): a leitura). A tela é de quem a
//! desenha; aqui está o que ela lê do Supabase, o que decide com isso e os textos, em dados (o HTML é da tela).
//!
//! O que a página lê (fonte `5ab1339a`; as linhas são do `grupo.astro`):
//!
//! | o quê | chamada do site atual | aqui |
//! |---|---|---|
//! | as fichas da mesa (`:254`) | `from('personagens').select('id, nome, conceito, dono_id, status, imagem_path, imagem_pos, ficha, revisao_nota, vaga, codigo_vaga, resumo').eq('mesa_id', id).order('nome')` | [`group_characters_query`] |
//! | a volta sem a migração 12 (`:259`) | a mesma sem `imagem_pos`, `vaga`, `codigo_vaga` e `resumo`, quando o erro casa `/vaga/i` | [`group_characters_fallback_query`] |
//! | os colegas, só o jogador (`:504`) | `rpc('grupo_visivel', { p_mesa })`; o erro vira lista vazia | [`Client::visible_party`] |
//! | os nomes (`:288`, `:690`) | `nomesDe` | [`Client::table_names`] |
//! | os retratos (`:289`) | `urlsImagens(caminhos, 'personagens')` | [`Client::group_images`], [`ImageCache`] |
//! | os membros (`:687`) | `from('mesa_membros').select('papel, user_id').eq('mesa_id', id).order('entrou_em')` | [`members_query`] |
//! | as fichas por dono, só o mestre (`:695`) | `from('personagens').select('dono_id, vaga').eq('mesa_id', id)` | [`member_sheets_query`] |
//!
//! O resumo da ficha (`resumoFicha`, do engine) **não** é calculado aqui: o `centelha-supabase` não leva o engine.
//! A leitura devolve as fichas ([`GroupRead::sheets`]) e a tela devolve o que o engine calculou
//! ([`GroupSummary`]); [`group_cards`], [`passives_table`] e [`overview_rows`] são funções puras sobre os dois.
//!
//! A ordem das fichas usa `localeCompare` do navegador; o chamador passa o comparador (o do engine, `pt`).

use std::cmp::Ordering;
use std::collections::HashMap;
use std::hash::BuildHasher;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::Client;
use crate::config::Session;
use crate::flow::SheetAction;
use crate::group::{
    claim_sheet_mutation, create_slot_mutation, regenerate_slot_code_mutation,
    release_sheet_mutation, set_creation_limits_mutation, set_record_strikes_mutation,
    set_starting_xp_mutation,
};
use crate::group_text::message;
use crate::http::Transport;
use crate::js_number::js_number_text;
use crate::mutation::Mutation;
use crate::query::{Direction, Relation, Select};
use crate::rows::PartyMember;
use crate::storage::Bucket;
use crate::table_open::NameCache;
use crate::tables_page::js_text;

/// Quem abriu a aba e para qual mesa (a conta do que o `abrirMesa` deu à página).
#[derive(Debug, Clone, PartialEq)]
pub struct GroupContext {
    pub table_id: String,
    pub is_master: bool,
    /// O `id` de quem abriu (`EU`).
    pub user_id: String,
    /// O `mestre_id` da mesa, do jeito que veio (`pintarMembros(ctx.mesa.mestre_id)`).
    pub owner_id: Value,
    /// `ctx.mesa.gravar_lances === true` (o corte (c)).
    pub record_strikes: bool,
    /// `ctx.mesa.xp_inicial`, do jeito que veio (o corte (c)).
    pub starting_xp: Value,
    /// Os limites da criação; `None` no banco sem a coluna.
    pub creation_limits: Option<Value>,
    /// O caminho base do site (`BASE_URL`), para o `u()` dos retratos que são do próprio site.
    pub base: String,
}

/// A linha de `personagens` que o Grupo lê.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct GroupCharacter {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "nome", default)]
    pub name: Option<String>,
    #[serde(rename = "conceito", default)]
    pub concept: Option<String>,
    #[serde(rename = "dono_id", default)]
    pub owner_id: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(rename = "imagem_path", default)]
    pub image_path: Option<String>,
    #[serde(rename = "imagem_pos", default)]
    pub image_position: Option<Value>,
    #[serde(rename = "ficha", default)]
    pub sheet: Value,
    #[serde(rename = "revisao_nota", default)]
    pub review_note: Option<String>,
    #[serde(rename = "vaga", default)]
    pub slot: Option<String>,
    #[serde(rename = "codigo_vaga", default)]
    pub slot_code: Option<String>,
    #[serde(rename = "resumo", default)]
    pub summary: Value,
    /// A ficha é de fora (`nivel === 'tudo'`: a ficha inteira, mostrada como `Do grupo`).
    #[serde(skip)]
    pub from_party: bool,
}

/// `{ papel, user_id }` de `mesa_membros`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MemberRow {
    #[serde(rename = "papel", default)]
    pub role: Option<String>,
    #[serde(default)]
    pub user_id: String,
}

/// `{ dono_id, vaga }` de `personagens`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MemberSheetRow {
    #[serde(rename = "dono_id", default)]
    pub owner_id: Option<String>,
    #[serde(rename = "vaga", default)]
    pub slot: Option<String>,
}

impl Relation for GroupCharacter {
    const NAME: &'static str = "personagens";
}
impl Relation for MemberRow {
    const NAME: &'static str = "mesa_membros";
}
impl Relation for MemberSheetRow {
    const NAME: &'static str = "personagens";
}

// ------------------------------------------------------------ os pedidos

/// As fichas da mesa, por nome.
pub fn group_characters_query(table_id: &str) -> Select<GroupCharacter> {
    Select::new()
        .columns("id, nome, conceito, dono_id, status, imagem_path, imagem_pos, ficha, revisao_nota, vaga, codigo_vaga, resumo")
        .eq("mesa_id", table_id)
        .order("nome", Direction::Ascending)
}

/// A consulta de antes da migração 12 (sem `vaga`, `codigo_vaga`, `imagem_pos` e `resumo`).
pub fn group_characters_fallback_query(table_id: &str) -> Select<GroupCharacter> {
    Select::new()
        .columns("id, nome, conceito, dono_id, status, imagem_path, ficha, revisao_nota")
        .eq("mesa_id", table_id)
        .order("nome", Direction::Ascending)
}

/// Os membros da mesa, do mais antigo ao mais novo.
pub fn members_query(table_id: &str) -> Select<MemberRow> {
    Select::new()
        .columns("papel, user_id")
        .eq("mesa_id", table_id)
        .order("entrou_em", Direction::Ascending)
}

/// As fichas da mesa só com o dono e a vaga (a contagem por dono do mestre).
pub fn member_sheets_query(table_id: &str) -> Select<MemberSheetRow> {
    Select::new()
        .columns("dono_id, vaga")
        .eq("mesa_id", table_id)
}

// ------------------------------------------------------------ os textos

pub const EMPTY_MASTER_TEXT: &str = "Nenhum personagem nesta mesa. Os jogadores criam os seus, você cria o seu, ou monta uma ficha de vaga para entregar depois.";
pub const EMPTY_PLAYER_TEXT: &str = "Você ainda não tem personagem nesta mesa. Clique em \"Novo personagem\", ou use um código que o mestre tenha passado.";
/// O nome quando falta (`p.nome || 'Personagem'`).
pub const GROUP_DEFAULT_NAME: &str = "Personagem";
/// O nome do dono quando não veio (`nomes[id] || 'jogador'`).
pub const DEFAULT_PLAYER: &str = "jogador";
/// O nome do membro quando não veio.
pub const NO_NAME_MEMBER: &str = "(sem nome)";
pub const OUTSIDE_TITLE: &str = "Esta mesa compartilha as fichas entre os jogadores";
pub const OUTSIDE_HINT_NONE: &str = "A mesa não compartilha as fichas entre os jogadores.";
pub const OUTSIDE_HINT_SOME: &str = "A ficha é do jogador. Daqui você vê o que se vê na pessoa.";

/// "N ficha(s) aguardando sua aprovação."
pub fn waiting_text(count: usize) -> String {
    format!("{count} ficha(s) aguardando sua aprovação.")
}

// ------------------------------------------------------------ o que a tela recebe

/// O que o `resumoFicha` do engine deu, como a página o imprime.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupSummary {
    pub hp: f64,
    pub energy: f64,
    pub mana: f64,
    pub dodge: f64,
    pub block: f64,
    pub social: f64,
    pub mental: f64,
    /// Impacto, corte e perfuração.
    pub soak: (f64, f64, f64),
    pub initiative: String,
    pub spark: f64,
    pub ancestry: String,
    pub passives: Vec<GroupPassive>,
}

/// Um passivo (`{ nome, valor, str }`).
#[derive(Debug, Clone, PartialEq)]
pub struct GroupPassive {
    pub name: String,
    pub value: f64,
    pub text: String,
}

/// O que a leitura do Grupo deu.
#[derive(Debug, Clone, PartialEq)]
pub enum GroupBody {
    /// A leitura falhou: a mensagem do erro.
    Failed(String),
    /// Nenhuma ficha: o texto do vazio (e as seções de passivos e visão geral ficam escondidas).
    Empty(String),
    /// As fichas.
    Cards,
}

/// A leitura completa: as fichas na ordem do site, os de fora, os nomes e os retratos.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupRead {
    pub body: GroupBody,
    /// `vaga` e `codigo_vaga` não existem no banco (antes da migração 12): "Nova vaga" e "Assumir" somem.
    pub hide_slot_buttons: bool,
    /// As fichas (as minhas e as do `tudo`), na ordem da página.
    pub characters: Vec<GroupCharacter>,
    /// Os colegas que o mestre deixa ver só por fora (`nivel` diferente de `tudo`).
    pub outside: Vec<PartyMember>,
    pub names: HashMap<String, String>,
    pub images: HashMap<String, String>,
    /// "N ficha(s) aguardando sua aprovação." (só o mestre, e só com alguma).
    pub waiting: Option<String>,
}

impl GroupRead {
    fn without_cards(body: GroupBody, hide_slot_buttons: bool) -> Self {
        GroupRead {
            body,
            hide_slot_buttons,
            characters: Vec::new(),
            outside: Vec::new(),
            names: HashMap::new(),
            images: HashMap::new(),
            waiting: None,
        }
    }

    /// As fichas que a tela entrega ao engine para o resumo: `(id, ficha)`.
    pub fn sheets(&self) -> Vec<(&str, &Value)> {
        self.characters
            .iter()
            .map(|c| (c.id.as_str(), &c.sheet))
            .collect()
    }
}

/// O cache das URLs assinadas (`CACHE_URL`), vivo enquanto a página.
#[derive(Debug, Clone, Default)]
pub struct ImageCache(HashMap<String, String>);

impl ImageCache {
    pub fn new() -> Self {
        ImageCache::default()
    }
}

// ------------------------------------------------------------ o JavaScript, onde a página o usa

/// `x || ''` de um texto.
fn or_empty(v: Option<&String>) -> &str {
    v.map_or("", String::as_str)
}

/// `!!valor` de um texto.
fn truthy(v: Option<&String>) -> bool {
    v.is_some_and(|s| !s.is_empty())
}

/// `parseInt(texto, 10) || 0` de um valor da ficha.
fn int_or_zero(v: Option<&Value>) -> i64 {
    let Some(v) = v else { return 0 };
    if v.is_null() {
        return 0;
    }
    let text = js_text(v);
    let t =
        text.trim_start_matches(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}');
    let (negative, digits) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let end = digits.bytes().take_while(u8::is_ascii_digit).count();
    let n: i64 = digits[..end].parse().unwrap_or(0);
    if negative { -n } else { n }
}

/// `Number(v)` de um valor da ficha.
fn number_of(v: Option<&Value>) -> f64 {
    match v {
        None | Some(Value::Null) => f64::NAN,
        Some(x) => crate::session::js_number(x),
    }
}

/// `avisoDosFisicosCompartilhados(nivel, dados)`.
pub fn physical_notice(level: &str, data: &Value) -> Option<&'static str> {
    if level != "fisico" {
        return None;
    }
    let physical: Vec<f64> = ["forca", "destreza", "vigor"]
        .iter()
        .map(|k| number_of(data.get(*k)))
        .collect();
    if physical.iter().any(|n| !n.is_finite()) || physical.iter().all(|n| *n == 0.0) {
        Some(
            "Atributos físicos indisponíveis ou todos zero. O mestre deve conferir supabase/migracao-41.sql.",
        )
    } else {
        None
    }
}

// ------------------------------------------------------------ os cartões

/// O selo do cartão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Badge {
    pub label: &'static str,
    pub class: &'static str,
    pub title: Option<&'static str>,
}

/// Quem é o personagem, na linha de baixo do nome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    /// A vaga (`<em>rótulo</em> · sem dono`).
    Slot(String),
    /// "seu personagem".
    Mine,
    /// O nome do dono (`jogador` se não veio).
    Player(String),
}

/// O que um botão do cartão faz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupAction {
    OpenSheet,
    Assign,
    Approve,
    Return,
    Reopen,
    Transfer,
    BecomeSlot,
    Delete,
    Claim { code: String },
}

/// O cartão de um personagem que não é visto por fora.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupCard {
    pub id: String,
    /// `p.nome || 'Personagem'`.
    pub name: String,
    /// `p.nome` como veio, para o avatar.
    pub avatar_name: String,
    pub concept: String,
    pub image: Option<String>,
    pub badge: Badge,
    pub who: Who,
    /// A raça do resumo (vazia some).
    pub race: Option<String>,
    /// `(rótulo, valor)` na ordem da página, ou nada quando a ficha está em branco ("Ficha ainda em branco.").
    pub numbers: Option<Vec<(&'static str, String)>>,
    /// O código da vaga, só para o mestre.
    pub slot_code: Option<String>,
    /// O recado do mestre ("Devolvida: ...").
    pub revision_note: Option<String>,
    pub actions: Vec<GroupAction>,
    /// O nome é um link para a ficha.
    pub name_is_link: bool,
    /// A ficha é de fora (`Do grupo`): o cartão leva a classe `de-fora`.
    pub from_party: bool,
}

/// O cartão de um colega visto por fora.
#[derive(Debug, Clone, PartialEq)]
pub struct OutsideCard {
    pub name: String,
    pub avatar_name: String,
    pub concept: String,
    pub image: Option<String>,
    pub player: String,
    pub race: Option<String>,
    /// Força, Destreza, Vigor e Aparência (só no nível `fisico`).
    pub physical: Vec<(&'static str, i64)>,
    pub physical_notice: Option<&'static str>,
    /// As pílulas do resumo liberado (`extra`).
    pub pills: Vec<(&'static str, String)>,
    pub hint: &'static str,
}

fn status_badge(status: Option<&str>) -> (&'static str, &'static str) {
    match status {
        Some("enviado") => ("Aguardando aprovação", "s-enviado"),
        Some("aprovado") => ("Aprovada", "s-aprovado"),
        _ => ("Rascunho", "s-rascunho"),
    }
}

fn numbers_of(r: &GroupSummary) -> Vec<(&'static str, String)> {
    let n = js_number_text;
    vec![
        ("Vida", n(r.hp)),
        ("Energia", n(r.energy)),
        ("Mana", n(r.mana)),
        ("Def", n(r.dodge)),
        ("Bloq", n(r.block)),
        ("Soc", n(r.social)),
        ("Men", n(r.mental)),
        (
            "Abs",
            format!("{}/{}/{}", n(r.soak.0), n(r.soak.1), n(r.soak.2)),
        ),
        ("Ini", r.initiative.clone()),
        ("Centelha", n(r.spark)),
    ]
}

/// O nome do dono (`nomes[id] || 'jogador'`).
fn player_name(names: &HashMap<String, String>, id: Option<&str>) -> String {
    id.and_then(|i| names.get(i))
        .filter(|n| !n.is_empty())
        .cloned()
        .unwrap_or_else(|| DEFAULT_PLAYER.to_owned())
}

/// Os cartões das fichas (as minhas e as do `tudo`), na ordem da leitura. `summaries` traz o resumo de cada ficha
/// que o engine conseguiu calcular (a que falhou fica de fora e vira "Ficha ainda em branco.").
pub fn group_cards<S: BuildHasher>(
    read: &GroupRead,
    summaries: &HashMap<String, GroupSummary, S>,
    ctx: &GroupContext,
) -> Vec<GroupCard> {
    read.characters
        .iter()
        .map(|p| {
            let r = summaries.get(&p.id);
            let is_slot = truthy(p.slot.as_ref());
            let badge = if p.from_party {
                Badge {
                    label: "Do grupo",
                    class: "s-fora",
                    title: Some(OUTSIDE_TITLE),
                }
            } else if is_slot {
                Badge {
                    label: "Vaga livre",
                    class: "s-vaga",
                    title: None,
                }
            } else {
                let (label, class) = status_badge(p.status.as_deref());
                Badge {
                    label,
                    class,
                    title: None,
                }
            };
            let mine = !is_slot && p.owner_id.as_deref() == Some(ctx.user_id.as_str());
            let who = if is_slot {
                Who::Slot(or_empty(p.slot.as_ref()).to_owned())
            } else if mine {
                Who::Mine
            } else {
                Who::Player(player_name(&read.names, p.owner_id.as_deref()))
            };
            let name_is_link = !p.from_party && (ctx.is_master || !is_slot);
            let mut actions = Vec::new();
            if name_is_link {
                actions.push(GroupAction::OpenSheet);
            }
            if ctx.is_master {
                if is_slot {
                    actions.push(GroupAction::Assign);
                } else {
                    match p.status.as_deref() {
                        Some("enviado") => {
                            actions.push(GroupAction::Approve);
                            actions.push(GroupAction::Return);
                        }
                        Some("aprovado") => actions.push(GroupAction::Reopen),
                        _ => {}
                    }
                    actions.push(GroupAction::Transfer);
                    actions.push(GroupAction::BecomeSlot);
                }
                actions.push(GroupAction::Delete);
            } else if is_slot {
                actions.push(GroupAction::Claim {
                    code: or_empty(p.slot_code.as_ref()).to_owned(),
                });
            }
            GroupCard {
                id: p.id.clone(),
                name: if truthy(p.name.as_ref()) {
                    or_empty(p.name.as_ref()).to_owned()
                } else {
                    GROUP_DEFAULT_NAME.to_owned()
                },
                avatar_name: or_empty(p.name.as_ref()).to_owned(),
                concept: or_empty(p.concept.as_ref()).to_owned(),
                image: p
                    .image_path
                    .as_deref()
                    .and_then(|i| read.images.get(i))
                    .cloned(),
                badge,
                who,
                race: r.map(|x| x.ancestry.clone()).filter(|a| !a.is_empty()),
                numbers: r.map(numbers_of),
                slot_code: (ctx.is_master && is_slot && truthy(p.slot_code.as_ref()))
                    .then(|| or_empty(p.slot_code.as_ref()).to_owned()),
                revision_note: truthy(p.review_note.as_ref())
                    .then(|| or_empty(p.review_note.as_ref()).to_owned()),
                actions,
                name_is_link,
                from_party: p.from_party,
            }
        })
        .collect()
}

/// As pílulas do resumo liberado (`extra`), na ordem da página.
fn pills_of(x: &Value) -> Vec<(&'static str, String)> {
    let mut pills: Vec<(&'static str, String)> = Vec::new();
    let present = |k: &str| x.get(k).is_some_and(|v| !v.is_null());
    let truthy_v = |k: &str| x.get(k).is_some_and(crate::session::js_truthy);
    let text = |k: &str| js_text(x.get(k).unwrap_or(&Value::Null));
    if present("pv") {
        pills.push(("Vida", text("pv")));
    }
    if present("energia") {
        pills.push(("Energia", text("energia")));
        pills.push((
            "Mana",
            if present("mana") {
                text("mana")
            } else {
                "0".to_owned()
            },
        ));
    }
    if present("ataque") || present("defesa") {
        if truthy_v("arma") {
            pills.push(("Arma", text("arma")));
        }
        if truthy_v("ataque") {
            pills.push(("Acerto", text("ataque")));
        }
        if truthy_v("dano") {
            pills.push(("Dano", text("dano")));
        }
        if present("defesa") {
            pills.push(("Def", text("defesa")));
        }
        if present("defBloqueio") {
            pills.push(("Bloq", text("defBloqueio")));
        }
        if present("defesaSocial") {
            pills.push(("Soc", text("defesaSocial")));
        }
        if present("defesaMental") {
            pills.push(("Men", text("defesaMental")));
        }
        if truthy_v("soak") {
            let s = x.get("soak").cloned().unwrap_or(Value::Null);
            let part = |k: &str| s.get(k).map_or_else(|| "undefined".to_owned(), js_text);
            pills.push((
                "Abs",
                format!(
                    "{}/{}/{}",
                    part("impacto"),
                    part("corte"),
                    part("perfuracao")
                ),
            ));
        }
        if truthy_v("resistPerf") {
            pills.push(("Resist. Perf", format!("N{}", text("resistPerf"))));
        }
        if truthy_v("iniciativa") {
            pills.push(("Ini", text("iniciativa")));
        }
    }
    pills
}

/// Os cartões dos colegas vistos por fora.
pub fn outside_cards(read: &GroupRead) -> Vec<OutsideCard> {
    read.outside
        .iter()
        .map(|p| {
            let d = &p.data;
            let level = p.level.as_str();
            let physical = if level == "fisico" {
                vec![
                    ("Força", int_or_zero(d.get("forca"))),
                    ("Destreza", int_or_zero(d.get("destreza"))),
                    ("Vigor", int_or_zero(d.get("vigor"))),
                    ("Aparência", int_or_zero(d.get("aparencia"))),
                ]
            } else {
                Vec::new()
            };
            let pills = pills_of(&p.extra);
            OutsideCard {
                name: if p.name.is_empty() {
                    GROUP_DEFAULT_NAME.to_owned()
                } else {
                    p.name.clone()
                },
                avatar_name: p.name.clone(),
                concept: p.concept.clone(),
                image: p
                    .image_path
                    .as_deref()
                    .and_then(|i| read.images.get(i))
                    .cloned(),
                player: player_name(&read.names, Some(p.owner_id.as_str())),
                race: d
                    .get("raca")
                    .filter(|v| crate::session::js_truthy(v))
                    .map(js_text),
                physical,
                physical_notice: physical_notice(level, d),
                pills,
                hint: if level == "nada" {
                    OUTSIDE_HINT_NONE
                } else {
                    OUTSIDE_HINT_SOME
                },
            }
        })
        .collect()
}

/// A tabela de passivos (só o mestre): as colunas são os passivos da primeira ficha com resumo.
#[derive(Debug, Clone, PartialEq)]
pub struct PassivesTable {
    pub columns: Vec<String>,
    pub rows: Vec<PassivesRow>,
}

/// Uma linha da tabela de passivos.
#[derive(Debug, Clone, PartialEq)]
pub struct PassivesRow {
    pub id: String,
    pub name: String,
    /// `(valor, texto)` por coluna.
    pub cells: Vec<(String, String)>,
}

/// `pintarPassivos`: nada quando nenhuma ficha tem resumo.
pub fn passives_table<S: BuildHasher>(
    read: &GroupRead,
    summaries: &HashMap<String, GroupSummary, S>,
) -> Option<PassivesTable> {
    let with_sheet: Vec<(&GroupCharacter, &GroupSummary)> = read
        .characters
        .iter()
        .filter_map(|p| summaries.get(&p.id).map(|r| (p, r)))
        .collect();
    let first = with_sheet.first()?;
    Some(PassivesTable {
        columns: first.1.passives.iter().map(|c| c.name.clone()).collect(),
        rows: with_sheet
            .iter()
            .map(|(p, r)| PassivesRow {
                id: p.id.clone(),
                name: if truthy(p.name.as_ref()) {
                    or_empty(p.name.as_ref()).to_owned()
                } else {
                    GROUP_DEFAULT_NAME.to_owned()
                },
                cells: r
                    .passives
                    .iter()
                    .map(|x| (js_number_text(x.value), x.text.clone()))
                    .collect(),
            })
            .collect(),
    })
}

/// Uma linha da visão geral do mestre.
#[derive(Debug, Clone, PartialEq)]
pub struct OverviewRow {
    pub id: String,
    /// `p.nome` como veio (a linha em branco não troca o nome vazio).
    pub name_raw: String,
    /// `p.nome || 'Personagem'`.
    pub name: String,
    /// `<em>vaga</em>` ou o nome do dono (vazio se não veio).
    pub who: Who,
    pub status_label: &'static str,
    /// Centelha, Vida, Energia, Def, Soc, Men, Abs e Iniciativa, ou nada ("ficha em branco").
    pub numbers: Option<[String; 8]>,
}

/// `pintarVisao` (só o mestre).
pub fn overview_rows<S: BuildHasher>(
    read: &GroupRead,
    summaries: &HashMap<String, GroupSummary, S>,
) -> Vec<OverviewRow> {
    read.characters
        .iter()
        .map(|p| {
            let r = summaries.get(&p.id);
            let is_slot = truthy(p.slot.as_ref());
            let n = js_number_text;
            OverviewRow {
                id: p.id.clone(),
                name_raw: or_empty(p.name.as_ref()).to_owned(),
                name: if truthy(p.name.as_ref()) {
                    or_empty(p.name.as_ref()).to_owned()
                } else {
                    GROUP_DEFAULT_NAME.to_owned()
                },
                who: if is_slot {
                    Who::Slot(String::new())
                } else {
                    Who::Player(
                        p.owner_id
                            .as_deref()
                            .and_then(|i| read.names.get(i))
                            .cloned()
                            .unwrap_or_default(),
                    )
                },
                status_label: if is_slot {
                    "Vaga livre"
                } else {
                    status_badge(p.status.as_deref()).0
                },
                numbers: r.map(|r| {
                    [
                        n(r.spark),
                        n(r.hp),
                        n(r.energy),
                        n(r.dodge),
                        n(r.social),
                        n(r.mental),
                        format!("{}/{}/{}", n(r.soak.0), n(r.soak.1), n(r.soak.2)),
                        r.initiative.clone(),
                    ]
                }),
            }
        })
        .collect()
}

// ------------------------------------------------------------ os membros

/// Um membro da mesa.
#[derive(Debug, Clone, PartialEq)]
pub struct MemberItem {
    pub id: String,
    /// O nome (`(sem nome)` se não veio).
    pub name: String,
    /// `papel` como veio.
    pub role: Option<String>,
    /// O rótulo: `Mestre` quando o papel é `mestre` ou é o dono da mesa.
    pub is_master_label: bool,
    pub is_me: bool,
    /// Quantas fichas (sem vaga) a pessoa tem; só o mestre vê.
    pub sheets: Option<usize>,
    /// Os botões de papel e de remover (o mestre, sobre quem não é o dono da mesa).
    pub can_act: bool,
}

/// A leitura dos membros.
#[derive(Debug, Clone, PartialEq)]
pub enum MembersRead {
    Failed(String),
    List(Vec<MemberItem>),
}

/// `String(p.nome)` do `localeCompare`: o nome ausente vira o texto `null`.
fn sort_name(p: &GroupCharacter) -> &str {
    p.name.as_deref().unwrap_or("null")
}

/// O rótulo `Mestre`: o papel `mestre` ou o dono da mesa.
fn master_label(role: Option<&str>, is_owner: bool) -> bool {
    role == Some("mestre") || is_owner
}

/// Quantas fichas (sem vaga) cada dono tem.
fn count_sheets(rows: &[MemberSheetRow]) -> HashMap<String, usize> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for f in rows.iter().filter(|f| !truthy(f.slot.as_ref())) {
        *counts
            .entry(f.owner_id.clone().unwrap_or_default())
            .or_insert(0) += 1;
    }
    counts
}

/// O colega do nível `tudo`: a ficha inteira vira ficha do mesmo cartão (`status` aprovado, `Do grupo`).
fn open_party_sheet(p: PartyMember) -> GroupCharacter {
    GroupCharacter {
        id: p.id,
        name: Some(p.name),
        concept: Some(p.concept),
        owner_id: Some(p.owner_id),
        status: Some("aprovado".to_owned()),
        image_path: p.image_path,
        image_position: None,
        sheet: p.data,
        review_note: None,
        slot: None,
        slot_code: None,
        summary: Value::Null,
        from_party: true,
    }
}

impl<T: Transport> Client<T> {
    /// Lê o Grupo: as fichas (com a volta da migração 12), os colegas, os nomes e os retratos. `compare` é o
    /// `localeCompare` do nome.
    pub async fn read_group(
        &self,
        session: &Session,
        ctx: &GroupContext,
        names: &mut NameCache,
        images: &mut ImageCache,
        compare: fn(&str, &str) -> Ordering,
    ) -> GroupRead {
        let mut hide_slot_buttons = false;
        let first = self
            .select(session, &group_characters_query(&ctx.table_id))
            .await;
        let rows = match first {
            Err(e) if message(&e).to_lowercase().contains("vaga") => {
                hide_slot_buttons = true;
                self.select(session, &group_characters_fallback_query(&ctx.table_id))
                    .await
            }
            other => other,
        };
        let mut data = match rows {
            Ok(rows) => rows,
            Err(e) => {
                return GroupRead::without_cards(
                    GroupBody::Failed(message(&e).into_owned()),
                    hide_slot_buttons,
                );
            }
        };
        // os colegas, só para quem não é o mestre; o erro vira lista vazia
        let party: Vec<PartyMember> = if ctx.is_master {
            Vec::new()
        } else {
            let seen: Vec<&str> = data.iter().map(|p| p.id.as_str()).collect();
            self.visible_party(session, &ctx.table_id)
                .await
                .unwrap_or_default()
                .into_iter()
                .filter(|p| !seen.contains(&p.id.as_str()))
                .collect()
        };
        let (opened, outside): (Vec<PartyMember>, Vec<PartyMember>) =
            party.into_iter().partition(|p| p.level == "tudo");
        data.extend(opened.into_iter().map(open_party_sheet));
        if data.is_empty() && outside.is_empty() {
            return GroupRead {
                body: GroupBody::Empty(
                    if ctx.is_master {
                        EMPTY_MASTER_TEXT
                    } else {
                        EMPTY_PLAYER_TEXT
                    }
                    .to_owned(),
                ),
                hide_slot_buttons,
                characters: Vec::new(),
                outside: Vec::new(),
                names: HashMap::new(),
                images: HashMap::new(),
                waiting: None,
            };
        }
        // as vagas sobem; depois o nome pela colação (a ordem do `sort` do JavaScript é estável)
        data.sort_by(|a, b| {
            truthy(b.slot.as_ref())
                .cmp(&truthy(a.slot.as_ref()))
                .then_with(|| compare(sort_name(a), sort_name(b)))
        });
        let owners: Vec<&str> = data
            .iter()
            .filter_map(|p| p.owner_id.as_deref())
            .chain(outside.iter().map(|p| p.owner_id.as_str()))
            .collect();
        let names_map = self.table_names(session, names, owners).await;
        let paths: Vec<&str> = data
            .iter()
            .filter_map(|p| p.image_path.as_deref())
            .chain(outside.iter().filter_map(|p| p.image_path.as_deref()))
            .collect();
        let images_map = self.group_images(session, images, &ctx.base, &paths).await;
        let waiting = (ctx.is_master)
            .then(|| {
                data.iter()
                    .filter(|p| p.status.as_deref() == Some("enviado"))
                    .count()
            })
            .filter(|n| *n > 0)
            .map(waiting_text);
        GroupRead {
            body: GroupBody::Cards,
            hide_slot_buttons,
            characters: data,
            outside,
            names: names_map,
            images: images_map,
            waiting,
        }
    }

    /// `urlsImagens(caminhos, 'personagens')`: o endereço direto fica, o do próprio site ganha a base, e o resto
    /// vai a um lote só no Storage (com o cache). A falha do lote não aparece.
    pub async fn group_images(
        &self,
        session: &Session,
        cache: &mut ImageCache,
        base: &str,
        paths: &[&str],
    ) -> HashMap<String, String> {
        let mut map: HashMap<String, String> = HashMap::new();
        let mut missing: Vec<&str> = Vec::new();
        for c in paths.iter().copied().filter(|c| !c.is_empty()) {
            let lower = c.to_ascii_lowercase();
            if lower.starts_with("http://") || lower.starts_with("https://") {
                map.insert(c.to_owned(), c.to_owned());
            } else if ["bestiario/", "imagens/", "assets/"]
                .iter()
                .any(|p| c.starts_with(p))
            {
                map.insert(
                    c.to_owned(),
                    format!(
                        "{}/{}",
                        base.strip_suffix('/').unwrap_or(base),
                        c.trim_start_matches('/')
                    ),
                );
            } else if let Some(url) = cache.0.get(c) {
                map.insert(c.to_owned(), url.clone());
            } else if !missing.contains(&c) {
                missing.push(c);
            }
        }
        if !missing.is_empty()
            && let Ok(list) = self
                .create_signed_urls(session, Bucket::Characters, &missing, 3600)
                .await
        {
            for r in list {
                if let (Some(path), Some(url)) = (r.path, r.signed_url) {
                    cache.0.insert(path.clone(), url.clone());
                    map.insert(path, url);
                }
            }
        }
        map
    }

    /// Lê os membros: as linhas, os nomes e, só para o mestre, a contagem de fichas por dono (sem vaga).
    pub async fn read_members(
        &self,
        session: &Session,
        ctx: &GroupContext,
        names: &mut NameCache,
    ) -> MembersRead {
        let rows = match self.select(session, &members_query(&ctx.table_id)).await {
            Ok(rows) => rows,
            Err(e) => return MembersRead::Failed(message(&e).into_owned()),
        };
        let ids: Vec<&str> = rows.iter().map(|m| m.user_id.as_str()).collect();
        let names_map = self.table_names(session, names, ids).await;
        let mut counts: HashMap<String, usize> = HashMap::new();
        if ctx.is_master
            && let Ok(sheets) = self
                .select(session, &member_sheets_query(&ctx.table_id))
                .await
        {
            counts = count_sheets(&sheets);
        }
        let owner = match &ctx.owner_id {
            Value::String(s) => Some(s.as_str()),
            _ => None,
        };
        MembersRead::List(
            rows.iter()
                .map(|m| {
                    let is_owner = owner == Some(m.user_id.as_str());
                    MemberItem {
                        id: m.user_id.clone(),
                        name: names_map
                            .get(&m.user_id)
                            .filter(|n| !n.is_empty())
                            .cloned()
                            .unwrap_or_else(|| NO_NAME_MEMBER.to_owned()),
                        role: m.role.clone(),
                        is_master_label: master_label(m.role.as_deref(), is_owner),
                        is_me: m.user_id == ctx.user_id,
                        sheets: ctx
                            .is_master
                            .then(|| counts.get(&m.user_id).copied().unwrap_or(0)),
                        can_act: ctx.is_master && !is_owner,
                    }
                })
                .collect(),
        )
    }
}

// ------------------------------------------------------------ as mudanças (corte (b))

/// O rótulo da vaga que `liberar_ficha` recebe (`p_vaga: 'Vaga'`).
pub const RELEASE_SLOT_LABEL: &str = "Vaga";

/// Uma mudança do Grupo: as funções do banco e as tabelas que o `grupo.astro` mexe nos cartões e nos membros.
#[derive(Debug, Clone, PartialEq)]
pub enum GroupChange {
    /// `rpc('aprovar_ficha', { p_id })`.
    Approve { id: String },
    /// `rpc('devolver_ficha', { p_id, p_nota })`: o recado como a pessoa o escreveu (pode ser vazio).
    Return { id: String, note: String },
    /// `rpc('reabrir_ficha', { p_id })`.
    Reopen { id: String },
    /// `delete personagens where id` com `select('id')`.
    Delete { id: String },
    /// `rpc('regerar_codigo_vaga', { p_id })`.
    NewCode { id: String },
    /// `rpc('liberar_ficha', { p_id, p_vaga: 'Vaga' })`.
    Release { id: String },
    /// `rpc('atribuir_ficha', { p_id, p_user })`.
    Assign { id: String, user: String },
    /// `update mesa_membros set papel where mesa_id and user_id`: o papel novo já invertido.
    SetRole { user: String, role: String },
    /// `delete mesa_membros where mesa_id and user_id`.
    RemoveMember { user: String },
    /// `update mesas set xp_inicial where id` (o corte (c)): o valor já como a tela o calculou
    /// (`Math.max(0, +texto || 0)`).
    SetStartingXp { xp: f64 },
    /// `update mesas set limites_criacao where id`: o objeto do banco, ou nulo.
    SetCreationLimits { limits: Value },
    /// `update mesas set gravar_lances where id` (o corte (c)).
    SetRecordStrikes { on: bool },
}

/// Por que a mudança não valeu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeError {
    /// O `error.message` do banco, cru (a tela escreve `Erro: ` e as frases de migração).
    Db(String),
    /// O `delete` da ficha voltou zero linhas: a RLS não alcançou (antes da migração 13).
    DeleteRefused,
    /// Os limites da criação voltaram zero linhas: quem pediu não é o Mestre.
    LimitsRefused,
}

impl<T: Transport> Client<T> {
    /// Faz uma mudança do Grupo. A chamada não se repete.
    pub async fn change_group(
        &self,
        session: &Session,
        ctx: &GroupContext,
        change: &GroupChange,
    ) -> Result<(), ChangeError> {
        let db = |e: crate::Error| ChangeError::Db(message(&e).into_owned());
        match change {
            GroupChange::Approve { id } => self
                .change_sheet_status(session, id, SheetAction::Approve)
                .await
                .map_err(db),
            GroupChange::Return { id, note } => self
                .change_sheet_status(session, id, SheetAction::ReturnToDraft { note })
                .await
                .map_err(db),
            GroupChange::Reopen { id } => self
                .change_sheet_status(session, id, SheetAction::Reopen)
                .await
                .map_err(db),
            GroupChange::Delete { id } => match self.delete_character(session, id).await {
                Ok(true) => Ok(()),
                Ok(false) => Err(ChangeError::DeleteRefused),
                Err(e) => Err(db(e)),
            },
            GroupChange::NewCode { id } => self
                .write(session, &regenerate_slot_code_mutation(id))
                .await
                .map(|_| ())
                .map_err(db),
            GroupChange::Release { id } => self
                .write(session, &release_sheet_mutation(id, RELEASE_SLOT_LABEL))
                .await
                .map(|_| ())
                .map_err(db),
            GroupChange::Assign { id, user } => {
                self.assign_sheet(session, id, user).await.map_err(db)
            }
            GroupChange::SetRole { user, role } => self
                .write(
                    session,
                    &Mutation::update("mesa_membros", json!({ "papel": role }))
                        .eq("mesa_id", &ctx.table_id)
                        .eq("user_id", user),
                )
                .await
                .map(|_| ())
                .map_err(db),
            GroupChange::RemoveMember { user } => self
                .remove_member(session, &ctx.table_id, user)
                .await
                .map_err(db),
            GroupChange::SetStartingXp { xp } => self
                .write(session, &set_starting_xp_mutation(&ctx.table_id, *xp))
                .await
                .map(|_| ())
                .map_err(db),
            GroupChange::SetCreationLimits { limits } => {
                let w = self
                    .write(
                        session,
                        &set_creation_limits_mutation(&ctx.table_id, limits),
                    )
                    .await
                    .map_err(db)?;
                if w.data.as_array().is_some_and(|rows| !rows.is_empty()) {
                    Ok(())
                } else {
                    Err(ChangeError::LimitsRefused)
                }
            }
            GroupChange::SetRecordStrikes { on } => self
                .write(session, &set_record_strikes_mutation(&ctx.table_id, *on))
                .await
                .map(|_| ())
                .map_err(db),
        }
    }

    /// "Criar vaga": `rpc('criar_vaga', ...)`. Devolve o `codigo_vaga` da ficha criada, se veio (a tela o mostra num
    /// aviso), ou a mensagem crua do banco.
    pub async fn create_group_slot(
        &self,
        session: &Session,
        ctx: &GroupContext,
        name: &str,
        concept: &str,
        label: &str,
    ) -> Result<Option<String>, String> {
        let w = self
            .write(
                session,
                &create_slot_mutation(&ctx.table_id, name, concept, label),
            )
            .await
            .map_err(|e| message(&e).into_owned())?;
        Ok(w.data
            .get("codigo_vaga")
            .filter(|c| crate::session::js_truthy(c))
            .map(js_text))
    }

    /// O cache do resumo (`atualizarCache`): `update({ resumo }).eq('id', id)`; o erro é engolido, como na página.
    pub async fn save_group_summary(&self, session: &Session, character_id: &str, summary: &Value) {
        let _ = self
            .write(
                session,
                &Mutation::update("personagens", json!({ "resumo": summary }))
                    .eq("id", character_id),
            )
            .await;
    }

    /// "Assumir esta ficha" e "Assumir por código": `rpc('reivindicar_ficha', { p_codigo })`. Devolve o `id` como o
    /// JavaScript o põe no endereço (`String(data)`), ou a mensagem crua.
    pub async fn claim_group_slot(&self, session: &Session, code: &str) -> Result<String, String> {
        let w = self
            .write(session, &claim_sheet_mutation(code))
            .await
            .map_err(|e| message(&e).into_owned())?;
        Ok(js_text(&w.data))
    }
}

/// O que a tela do Grupo pede ao pacote da conta (o corte (a): só a leitura).
pub trait GroupApi {
    /// As fichas, os colegas, os nomes e os retratos.
    fn read(&self, ctx: &GroupContext) -> impl Future<Output = crate::Remote<GroupRead>>;
    /// Os membros.
    fn members(&self, ctx: &GroupContext) -> impl Future<Output = crate::Remote<MembersRead>>;
    /// Uma mudança (aprovar, devolver, reabrir, excluir, vagas, papel, remover membro). Depois dela a tela relê
    /// por `read` e `members`, como o site repinta.
    fn change(
        &self,
        ctx: &GroupContext,
        change: GroupChange,
    ) -> impl Future<Output = crate::Remote<Result<(), ChangeError>>>;
    /// "Criar vaga": o código da vaga criada, se veio, ou a mensagem crua.
    fn create_slot(
        &self,
        ctx: &GroupContext,
        name: &str,
        concept: &str,
        label: &str,
    ) -> impl Future<Output = crate::Remote<Result<Option<String>, String>>>;
    /// O cache do resumo de uma ficha (`update({ resumo })`); a falha não aparece.
    fn save_summary(
        &self,
        ctx: &GroupContext,
        character_id: &str,
        summary: &Value,
    ) -> impl Future<Output = crate::Remote<()>>;
    /// "Assumir": o `id` da ficha como vai no endereço, ou a mensagem crua.
    fn claim(
        &self,
        ctx: &GroupContext,
        code: &str,
    ) -> impl Future<Output = crate::Remote<Result<String, String>>>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_physical_notice_is_only_for_the_physical_level() {
        let zero = json!({"forca": 0, "destreza": "0", "vigor": 0});
        assert!(physical_notice("fisico", &zero).is_some());
        assert!(physical_notice("tudo", &zero).is_none());
        assert!(physical_notice("nada", &zero).is_none());
        assert!(
            physical_notice("fisico", &json!({"forca": 2, "destreza": 0, "vigor": 0})).is_none()
        );
        assert!(physical_notice("fisico", &json!({"forca": 2, "destreza": 1})).is_some());
        assert!(
            physical_notice("fisico", &json!({"forca": 2, "destreza": "x", "vigor": 1})).is_some()
        );
        assert!(physical_notice("fisico", &json!({})).is_some());
    }

    #[test]
    fn parse_int_or_zero_reads_the_start_of_the_value() {
        assert_eq!(int_or_zero(Some(&json!(3))), 3);
        assert_eq!(int_or_zero(Some(&json!("4 pontos"))), 4);
        assert_eq!(int_or_zero(Some(&json!(2.9))), 2);
        assert_eq!(int_or_zero(Some(&json!("-5"))), -5);
        assert_eq!(int_or_zero(Some(&json!("x"))), 0);
        assert_eq!(int_or_zero(Some(&Value::Null)), 0);
        assert_eq!(int_or_zero(None), 0);
    }

    #[test]
    fn the_owner_of_the_table_is_labelled_master_even_as_a_player() {
        assert!(master_label(Some("mestre"), false));
        assert!(master_label(Some("jogador"), true));
        assert!(master_label(None, true));
        assert!(!master_label(Some("jogador"), false));
        assert!(!master_label(None, false));
    }

    #[test]
    fn the_sheets_are_counted_per_owner_without_the_slots() {
        let rows = vec![
            MemberSheetRow {
                owner_id: Some("a".into()),
                slot: None,
            },
            MemberSheetRow {
                owner_id: Some("a".into()),
                slot: Some("Vaga".into()),
            },
            MemberSheetRow {
                owner_id: Some("a".into()),
                slot: Some(String::new()),
            },
            MemberSheetRow {
                owner_id: Some("b".into()),
                slot: None,
            },
        ];
        let counts = count_sheets(&rows);
        assert_eq!(counts.get("a"), Some(&2));
        assert_eq!(counts.get("b"), Some(&1));
    }

    #[test]
    fn a_slot_owned_by_the_viewer_is_still_a_slot() {
        let character = GroupCharacter {
            id: "v".into(),
            name: Some("Vaga".into()),
            concept: None,
            owner_id: Some("eu".into()),
            status: None,
            image_path: None,
            image_position: None,
            sheet: Value::Null,
            review_note: None,
            slot: Some("Arqueiro".into()),
            slot_code: Some("ABC123".into()),
            summary: Value::Null,
            from_party: false,
        };
        let read = GroupRead {
            body: GroupBody::Cards,
            hide_slot_buttons: false,
            characters: vec![character],
            outside: Vec::new(),
            names: HashMap::new(),
            images: HashMap::new(),
            waiting: None,
        };
        let ctx = GroupContext {
            table_id: "m".into(),
            is_master: true,
            user_id: "eu".into(),
            owner_id: json!("eu"),
            record_strikes: false,
            starting_xp: Value::Null,
            creation_limits: None,
            base: "/".into(),
        };
        let cards = group_cards(&read, &HashMap::new(), &ctx);
        assert_eq!(cards[0].who, Who::Slot("Arqueiro".into()));
    }

    #[test]
    fn the_waiting_notice_has_the_count() {
        assert_eq!(waiting_text(2), "2 ficha(s) aguardando sua aprovação.");
    }
}
