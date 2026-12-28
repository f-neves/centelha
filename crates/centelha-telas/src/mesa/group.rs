//! O corpo da aba Grupo (`mesa/grupo`, F6): as fichas da mesa, os colegas vistos por fora, os passivos e
//! a visão geral do mestre, e os membros (corte (a), a leitura); as ações dos cartões e dos membros, a vaga nova e
//! o código ([`act`], corte (b)); o XP inicial e a gravação dos vereditos (corte (c)).
//!
//! O `centelha-supabase` lê e decide ([`GroupApi`], [`group_cards`], [`outside_cards`], [`passives_table`],
//! [`overview_rows`]); aqui está o HTML, que é o que o `grupo.astro` escreve (`tests/parity/group-page.json`). O
//! resumo de cada ficha (`resumoFicha`) vem do pacote da ficha resumida, que leva o motor e é carregado só nesta
//! aba ([`GroupPage::sheet_summaries`], lido por [`parse_summaries`]): a conta não leva o motor.

use std::cell::RefCell;
use std::collections::HashMap;

use centelha_supabase::{
    ChangeError, GroupAction, GroupApi, GroupBody, GroupCard, GroupChange, GroupContext,
    GroupPassive, GroupRead, GroupSummary, MemberItem, MembersRead, OpenedTable, OutsideCard,
    OverviewRow, PassivesTable, Remote, Who, group_cards, js_json, outside_cards, overview_rows,
    passives_table,
};
use serde_json::{Map, Value};

use super::Page;
use crate::{UNREACHABLE_TEXT, escape, login_url};

/// Os ids da página.
pub mod ids {
    pub const GRID: &str = "pers-grade";
    pub const NOTICE: &str = "aviso-fichas";
    pub const PASSIVES_SECTION: &str = "sec-passivos";
    pub const PASSIVES: &str = "passivos";
    pub const OVERVIEW_SECTION: &str = "sec-visao";
    pub const OVERVIEW: &str = "visao";
    pub const MEMBERS: &str = "membros";
    pub const NEW_CHARACTER: &str = "novo-pers";
    pub const NEW_SLOT: &str = "nova-vaga";
    pub const CLAIM_CODE: &str = "assumir-cod";
    // "Nova ficha de vaga"
    pub const SLOT_DIALOG: &str = "vaga-dlg";
    pub const SLOT_LABEL: &str = "vg-rotulo";
    pub const SLOT_NAME: &str = "vg-nome";
    pub const SLOT_CONCEPT: &str = "vg-conceito";
    pub const SLOT_CANCEL: &str = "vg-cancelar";
    pub const SLOT_CREATE: &str = "vg-criar";
    // atribuir
    pub const ASSIGN_DIALOG: &str = "atrib-dlg";
    pub const ASSIGN_TITLE: &str = "at-titulo";
    pub const ASSIGN_HINT: &str = "at-dica";
    pub const ASSIGN_LIST: &str = "at-lista";
    pub const ASSIGN_CANCEL: &str = "at-cancelar";
    pub const ASSIGN_OK: &str = "at-ok";
    // o código
    pub const CODE_DIALOG: &str = "cod-dlg";
    pub const CODE_INPUT: &str = "cd-codigo";
    pub const CODE_ERROR: &str = "cd-erro";
    pub const CODE_CANCEL: &str = "cd-cancelar";
    pub const CODE_OK: &str = "cd-ok";
    // o XP inicial e a gravação dos vereditos (corte c)
    pub const XP_SECTION: &str = "sec-xp";
    pub const XP_INPUT: &str = "xp-inicial";
    pub const XP_SAVE: &str = "xp-salvar";
    pub const XP_SAVED: &str = "xp-salvo";
    /// Os limites da criação: a caixa, os três campos (na ordem de [`super::LIMITS`]), o botão e o "Salvo".
    pub const LIMITS_BOX: &str = "limites-caixa";
    pub const LIMIT_INPUTS: [&str; 3] = ["limite-atributo", "limite-habilidade", "limite-centelha"];
    pub const LIMITS_SAVE: &str = "limites-salvar";
    pub const LIMITS_SAVED: &str = "limites-salvo";
    pub const STRIKES_SECTION: &str = "sec-gravar";
    pub const STRIKES_BOX: &str = "gravar-lances";
    pub const STRIKES_SAVED: &str = "gravar-salvo";
}

/// As chaves de `mesas.limites_criacao`, na ordem dos campos.
pub const LIMITS: [&str; 3] = ["atributo", "habilidade", "centelha"];
/// O maior limite que o banco aceita.
const MAX_LIMIT: u32 = 12;

/// "Ficha ainda em branco." (o resumo do motor falhou).
pub const BLANK_SHEET_TEXT: &str = "Ficha ainda em branco.";

/// O que a tela pede à página para o Grupo.
pub trait GroupPage {
    /// Os resumos das fichas pelo pacote da ficha resumida: `sheets` é `{id: ficha}` em JSON; volta o JSON de
    /// `ficha_card_resumos` (`{id: {"grupo", "banco"}}`), ou `None` quando o pacote não carrega (as fichas ficam
    /// sem números, como no site quando o `resumoFicha` falha).
    fn sheet_summaries(&self, sheets: &str) -> impl Future<Output = Option<String>>;
    /// Escreve o corpo: o aviso das fichas enviadas, a grade e as duas tabelas do mestre (`None` esconde a seção).
    fn show_group(&self, view: &GroupView);
    /// Escreve a lista dos membros.
    fn show_members(&self, html: &str);
    /// Mostra o "+ ficha de vaga" (o mestre).
    fn show_new_slot(&self);
    /// Esconde os dois botões de vaga (banco sem a migração 12).
    fn hide_slot_buttons(&self);
    /// Pergunta sim ou não (`uiConfirmar`).
    fn confirm_group(&self, q: &GroupConfirm) -> impl Future<Output = bool>;
    /// Um campo de texto (`uiPerguntar(rótulo, '', {titulo, ok})`); `None` se a pessoa cancelou.
    fn ask(&self, title: &str, label: &str, ok: &str) -> impl Future<Output = Option<String>>;
    /// Um recado (`uiAviso`).
    fn notice(&self, title: &str, text: &str) -> impl Future<Output = ()>;
    /// O diálogo "Nova ficha de vaga" (`vaga-dlg`), com os campos limpos; `None` se a pessoa cancelou.
    fn slot_form(&self) -> impl Future<Output = Option<SlotForm>>;
    /// O diálogo de atribuir (`atrib-dlg`) com o título, a dica e a lista (`list_html`, de [`assign_list_html`]);
    /// devolve o id escolhido, `None` se a pessoa cancelou.
    fn choose_member(
        &self,
        title: &str,
        hint: &str,
        list_html: &str,
    ) -> impl Future<Output = Option<String>>;
    /// Abre o diálogo do código (`cod-dlg`) com o campo limpo e sem erro.
    fn open_code(&self);
    /// Mostra `error` (se veio) e espera o próximo "Assumir" (o botão ou o Enter): devolve o que está no campo, ou
    /// `None` se a pessoa fechou o diálogo.
    fn next_code(&self, error: Option<&str>) -> impl Future<Output = Option<String>>;
    /// Fecha o diálogo do código.
    fn close_code(&self);
    /// Mostra ao mestre o XP inicial (o texto do campo) e a caixa de gravar os vereditos (marcada ou não).
    fn show_master_settings(&self, xp: &str, record_strikes: bool);
    /// Mostra ao mestre os três limites da criação (vazio: sem limite).
    fn show_limits(&self, values: &[String; 3]);
    /// Marca ou desmarca a caixa de gravar (a volta depois de um erro).
    fn set_record_strikes(&self, on: bool);
    /// Escreve `text` no elemento `id` e o apaga depois de `ms` (o "Salvo", o "Gravando").
    fn flash(&self, id: &str, text: &str, ms: u32);
}

/// O corpo da aba, pronto para a página.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupView {
    pub notice: String,
    pub grid: String,
    /// A tabela de passivos (só o mestre, com alguma ficha resumida).
    pub passives: Option<String>,
    /// A visão geral (só o mestre, com fichas).
    pub overview: Option<String>,
}

/// "Novo personagem": `u('personagem') + '?novo=1&mesa=' + ID` (o id cru, como o site atual).
pub fn new_character_href(base: &str, table_id: &str) -> String {
    format!(
        "{}/personagem?novo=1&mesa={table_id}",
        base.trim_end_matches('/')
    )
}

/// O contexto da leitura, da mesa aberta.
pub fn group_context(table: &OpenedTable, base: &str) -> GroupContext {
    GroupContext {
        table_id: table.id.clone(),
        is_master: table.is_master,
        user_id: table.user_id.clone(),
        owner_id: table.owner_id.clone(),
        record_strikes: table.record_strikes,
        starting_xp: table.starting_xp.clone(),
        creation_limits: table.creation_limits.clone(),
        base: base.to_owned(),
    }
}

/// Um número do JSON do pacote: o texto (`NaN`, `Infinity`) volta a número.
fn number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(t) => match t.as_str() {
            "Infinity" => f64::INFINITY,
            "-Infinity" => f64::NEG_INFINITY,
            _ => f64::NAN,
        },
        _ => f64::NAN,
    }
}

/// O que o Grupo imprime, lido do `"grupo"` de uma ficha.
fn group_summary(g: &Value) -> GroupSummary {
    let text = |k: &str| {
        g.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let soak = &g["soak"];
    GroupSummary {
        hp: number(&g["pv"]),
        energy: number(&g["energia"]),
        mana: number(&g["mana"]),
        dodge: number(&g["defEsquiva"]),
        block: number(&g["defBloqueio"]),
        social: number(&g["defSocial"]),
        mental: number(&g["defMental"]),
        soak: (
            number(&soak["impacto"]),
            number(&soak["corte"]),
            number(&soak["perfuracao"]),
        ),
        initiative: text("iniciativa"),
        spark: number(&g["centelha"]),
        ancestry: text("raca"),
        passives: g["passivos"]
            .as_array()
            .map(|ps| {
                ps.iter()
                    .map(|p| GroupPassive {
                        name: p["nome"].as_str().unwrap_or_default().to_owned(),
                        value: number(&p["valor"]),
                        text: p["str"].as_str().unwrap_or_default().to_owned(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// O resumo de uma ficha: o que o Grupo imprime e o que vai para `personagens.resumo` (`resumoParaBanco`).
#[derive(Debug, Clone, PartialEq)]
pub struct SheetResume {
    pub group: GroupSummary,
    pub db: Value,
}

/// Lê o JSON de `ficha_card_resumos`; o que não for objeto dá a lista vazia.
pub fn parse_summaries(json: &str) -> HashMap<String, SheetResume> {
    let Ok(Value::Object(m)) = serde_json::from_str::<Value>(json) else {
        return HashMap::new();
    };
    m.into_iter()
        .map(|(id, v)| {
            let r = SheetResume {
                group: group_summary(&v["grupo"]),
                db: v.get("banco").cloned().unwrap_or(Value::Null),
            };
            (id, r)
        })
        .collect()
}

/// As fichas da leitura no formato que o pacote recebe: `{id: ficha}`.
pub fn sheets_json(read: &GroupRead) -> String {
    let m: Map<String, Value> = read
        .sheets()
        .into_iter()
        .map(|(id, sheet)| (id.to_owned(), sheet.clone()))
        .collect();
    Value::Object(m).to_string()
}

/// `p.resumo || {}`.
fn stored_summary(v: &Value) -> Value {
    let falsy = match v {
        Value::Null | Value::Bool(false) => true,
        Value::String(t) => t.is_empty(),
        Value::Number(n) => n.as_f64().is_none_or(|x| x == 0.0 || x.is_nan()),
        _ => false,
    };
    if falsy {
        Value::Object(Map::new())
    } else {
        v.clone()
    }
}

// ------------------------------------------------------------ o HTML

/// `u('personagem') + '?id=' + id`.
fn sheet_href(base: &str, id: &str) -> String {
    format!(
        "{}/personagem?id={}",
        base.trim_end_matches('/'),
        escape(id)
    )
}

/// O `trim` do JavaScript (sem o U+0085, que não é espaço para ele; com o U+FEFF).
fn js_trim(s: &str) -> &str {
    let space = |c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}';
    s.trim_matches(space)
}

/// `avatarHTML(nome, src)` do site atual: o retrato, ou a inicial sobre a cor tirada do nome.
pub fn avatar_html(name: &str, src: Option<&str>) -> String {
    avatar_class_html(name, src, "")
}

/// `avatarHTML(nome, src, cls)`: o mesmo, com a classe de tamanho (`av-p`...).
pub fn avatar_class_html(name: &str, src: Option<&str>, class: &str) -> String {
    avatar_wound_html(name, src, class, None)
}

/// `tintaFerimento(pct)` do site atual: abaixo de 50% de Vida, o tom (de 48, âmbar, a 0, vermelho) e a opacidade
/// (de 0,2 a 0,65, com duas casas) da tinta do retrato.
fn wound_tint(pct: Option<f64>) -> Option<(f64, String)> {
    let p = pct?.clamp(0.0, 100.0);
    if p > 50.0 {
        return None;
    }
    let t = (50.0 - p) / 50.0;
    let hue = (48.0 * (1.0 - t) + 0.5).floor();
    // `+(0.2 + t * 0.45).toFixed(2)`: duas casas, sem os zeros do fim
    let op: f64 = format!("{:.2}", 0.2 + t * 0.45).parse().unwrap_or(0.2);
    Some((hue, centelha_supabase::js_number_text(op)))
}

/// `avatarHTML(nome, src, cls, pct)`: com a Vida em porcentagem, o retrato abaixo da metade ganha a tinta.
pub fn avatar_wound_html(name: &str, src: Option<&str>, class: &str, pct: Option<f64>) -> String {
    let tint = wound_tint(pct);
    let (wound, wounded) = match &tint {
        Some((h, op)) => (
            format!(
                "<span class=\"av-fer\" style=\"--fer-h:{};--fer-op:{op}\"></span>",
                centelha_supabase::js_number_text(*h)
            ),
            " av-ferido",
        ),
        None => (String::new(), ""),
    };
    if let Some(src) = src.filter(|s| !s.is_empty()) {
        return format!(
            "<span class=\"av {class}{wounded}\"><img src=\"{}\" alt=\"\" loading=\"lazy\" />{wound}</span>",
            escape(src)
        );
    }
    let shown = if name.is_empty() { "?" } else { name };
    let initial: String = js_trim(shown)
        .chars()
        .next()
        .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect());
    // `[...nome].reduce((h, ch) => (h * 31 + ch.charCodeAt(0)) % 360, 7)`
    let hue = name.chars().fold(7_u32, |h, c| {
        let mut unit = [0_u16; 2];
        let first = u32::from(c.encode_utf16(&mut unit)[0]);
        (h * 31 + first) % 360
    });
    format!(
        "<span class=\"av av-vazio {class}{wounded}\" style=\"--av-h:{hue}\"><span class=\"av-i cinzel\">{}</span>{wound}</span>",
        escape(&initial)
    )
}

fn pills(items: &[(&str, String)]) -> String {
    let mut out = String::from("<div class=\"pilha pc-nums\">");
    for (label, value) in items {
        out.push_str(&format!(
            "<span class=\"pl\"><span class=\"pl-l\">{label}</span><span class=\"pl-v\">{}</span></span>",
            escape(value)
        ));
    }
    out.push_str("</div>");
    out
}

fn action_html(a: &GroupAction, c: &GroupCard, base: &str) -> String {
    let id = escape(&c.id);
    let raw = escape(&c.avatar_name);
    match a {
        GroupAction::OpenSheet => format!(
            "<a class=\"btn mini\" href=\"{}\">Abrir ficha ›</a>",
            sheet_href(base, &c.id)
        ),
        GroupAction::Assign => format!(
            "<button class=\"btn mini primary\" data-atrib=\"{id}\" data-nome=\"{raw}\">Atribuir a um jogador…</button>"
        ),
        GroupAction::Approve => {
            format!("<button class=\"btn mini ok\" data-ap=\"{id}\">Aprovar</button>")
        }
        GroupAction::Return => {
            format!("<button class=\"btn mini\" data-dev=\"{id}\">Devolver</button>")
        }
        GroupAction::Reopen => {
            format!("<button class=\"btn mini\" data-reab=\"{id}\">Reabrir para edição</button>")
        }
        GroupAction::Transfer => format!(
            "<button class=\"btn-fant\" data-atrib=\"{id}\" data-nome=\"{raw}\" title=\"Passar esta ficha para outro jogador da mesa\">⇄ transferir</button>"
        ),
        GroupAction::BecomeSlot => format!(
            "<button class=\"btn-fant\" data-liberar=\"{id}\" data-nome=\"{raw}\" title=\"Tirar o dono e devolver a ficha para a lista de vagas\">↩ virar vaga</button>"
        ),
        GroupAction::Delete => format!(
            "<button class=\"btn-fant perigo\" data-rm=\"{id}\" data-nome=\"{}\">Excluir</button>",
            escape(&c.name)
        ),
        GroupAction::Claim { code } => format!(
            "<button class=\"btn mini primary\" data-assumir=\"{id}\" data-cod=\"{}\">Assumir esta ficha</button>",
            escape(code)
        ),
    }
}

/// O cartão de uma ficha (as minhas, as vagas e as do nível `tudo`).
pub fn card_html(c: &GroupCard, base: &str) -> String {
    let id = escape(&c.id);
    let slot = matches!(c.who, Who::Slot(_));
    let name = if c.name_is_link {
        format!(
            "<a class=\"pc-nome\" href=\"{}\">{}</a>",
            sheet_href(base, &c.id),
            escape(&c.name)
        )
    } else {
        format!("<span class=\"pc-nome\">{}</span>", escape(&c.name))
    };
    let title = c
        .badge
        .title
        .map(|t| format!(" title=\"{t}\""))
        .unwrap_or_default();
    let who = match &c.who {
        Who::Slot(label) => format!("<em>{}</em> · sem dono", escape(label)),
        Who::Mine => "seu personagem".to_owned(),
        Who::Player(n) => escape(n),
    };
    let mut sub = escape(&c.concept);
    if !c.concept.is_empty() {
        sub.push_str(" · ");
    }
    sub.push_str(&who);
    if let Some(race) = &c.race {
        sub.push_str(" · ");
        sub.push_str(&escape(race));
    }
    let numbers = c.numbers.as_ref().map_or_else(
        || format!("<p class=\"vazio\">{BLANK_SHEET_TEXT}</p>"),
        |n| pills(n),
    );
    let code = c.slot_code.as_ref().map_or_else(String::new, |code| {
        let code = escape(code);
        format!(
            "<div class=\"vg-cod\"><span class=\"rot\">Código de acesso</span><code>{code}</code><button class=\"btn-fant\" data-copcod=\"{code}\" title=\"Copiar o código\">⧉</button><button class=\"btn-fant\" data-novocod=\"{id}\" title=\"Gerar outro código\">↻</button><button class=\"btn-fant\" data-coplink=\"{id}\" title=\"Copiar o link direto da ficha\">🔗 link</button><span class=\"salvo\" data-fb=\"{id}\"></span></div>"
        )
    });
    let note = c.revision_note.as_ref().map_or_else(String::new, |n| {
        format!(
            "<p class=\"pc-sub\" style=\"grid-column:2\">Devolvida: {}</p>",
            escape(n)
        )
    });
    let actions: String = c.actions.iter().map(|a| action_html(a, c, base)).collect();
    // Diferença temporária: o "Ver a ficha por dentro" (o `pc-detalhe`, que abre o card de leitura do `ficha-card`) não
    // aparece até o card de leitura ser ligado nesta aba; um botão que não faz nada não entra.
    format!(
        "<article class=\"pc-card{}{}\"><div class=\"pc-topo\"><span class=\"pc-av\">{}</span><div class=\"pc-nome-linha\">{name}<span class=\"selo {}\"{title}>{}</span></div><span class=\"pc-sub\">{sub}</span>{numbers}{code}{note}</div><div class=\"pc-acoes\">{actions}</div></article>",
        if slot { " vaga" } else { "" },
        if c.from_party { " de-fora" } else { "" },
        avatar_html(&c.avatar_name, c.image.as_deref()),
        c.badge.class,
        c.badge.label,
    )
}

/// O cartão de um colega visto por fora (`cardDeFora`).
pub fn outside_html(o: &OutsideCard) -> String {
    let mut sub = escape(&o.concept);
    if !o.concept.is_empty() {
        sub.push_str(" · ");
    }
    sub.push_str(&escape(&o.player));
    if let Some(race) = &o.race {
        sub.push_str(" · ");
        sub.push_str(&escape(race));
    }
    let physical = if o.physical.is_empty() {
        String::new()
    } else {
        let cells: String = o
            .physical
            .iter()
            .map(|(r, v)| {
                format!(
                    "<span class=\"atr-cel\"><span>{}</span><b>{v}</b></span>",
                    escape(r)
                )
            })
            .collect();
        format!("<div class=\"atr-linha atr-fora\">{cells}</div>")
    };
    let notice = o.physical_notice.map_or_else(String::new, |n| {
        format!("<p class=\"muted\" role=\"status\">{}</p>", escape(n))
    });
    let pill_html = if o.pills.is_empty() {
        String::new()
    } else {
        pills(&o.pills)
    };
    format!(
        "<article class=\"pc-card de-fora\"><div class=\"pc-topo\"><span class=\"pc-av\">{}</span><div class=\"pc-nome-linha\"><span class=\"pc-nome\">{}</span><span class=\"selo s-fora\" title=\"{}\">De fora</span></div><span class=\"pc-sub\">{sub}</span>{physical}{notice}{pill_html}</div></article>",
        avatar_html(&o.avatar_name, o.image.as_deref()),
        escape(&o.name),
        escape(o.hint),
    )
}

/// A tabela de passivos (`pintarPassivos`).
pub fn passives_html(t: &PassivesTable, base: &str) -> String {
    let head: String = t
        .columns
        .iter()
        .map(|c| format!("<th class=\"num\">{}</th>", escape(c)))
        .collect();
    let rows: String = t
        .rows
        .iter()
        .map(|r| {
            let cells: String = r
                .cells
                .iter()
                .map(|(value, text)| {
                    let text = escape(text);
                    format!(
                        "<td class=\"num\" title=\"{text}\">{value}<br><small class=\"muted\">{text}</small></td>"
                    )
                })
                .collect();
            format!(
                "<tr><td><a href=\"{}\">{}</a></td>{cells}</tr>",
                sheet_href(base, &r.id),
                escape(&r.name)
            )
        })
        .collect();
    format!(
        "<table class=\"tab-mesa\"><thead><tr><th>Personagem</th>{head}</tr></thead><tbody>{rows}</tbody></table>"
    )
}

/// A visão geral do mestre (`pintarVisao`).
pub fn overview_html(rows: &[OverviewRow], base: &str) -> String {
    let body: String = rows
        .iter()
        .map(|r| {
            let who = match &r.who {
                Who::Slot(_) => "<em>vaga</em>".to_owned(),
                Who::Mine => String::new(),
                Who::Player(n) => escape(n),
            };
            let href = sheet_href(base, &r.id);
            match &r.numbers {
                None => format!(
                    "<tr><td><a href=\"{href}\">{}</a></td><td class=\"muted\">{who}</td><td colspan=\"8\" class=\"muted\">ficha em branco</td><td>{}</td></tr>",
                    escape(&r.name_raw),
                    r.status_label
                ),
                Some([spark, hp, energy, dodge, social, mental, soak, initiative]) => format!(
                    "<tr><td><a href=\"{href}\">{}</a></td><td class=\"muted\">{who}</td><td class=\"num\">{spark}</td><td class=\"num\">{hp}</td><td class=\"num\">{energy}</td><td class=\"num\">{dodge}</td><td class=\"num\">{social}</td><td class=\"num\">{mental}</td><td class=\"num\">{soak}</td><td>{}</td><td>{}</td></tr>",
                    escape(&r.name),
                    escape(initiative),
                    r.status_label
                ),
            }
        })
        .collect();
    format!(
        "<table class=\"tab-mesa\"><thead><tr><th>Personagem</th><th>Jogador</th><th class=\"num\">Cent</th><th class=\"num\">Vida</th><th class=\"num\">Energia</th><th class=\"num\">Def</th><th class=\"num\">Soc</th><th class=\"num\">Men</th><th class=\"num\">Abs I/C/P</th><th>Iniciativa</th><th>Status</th></tr></thead><tbody>{body}</tbody></table>"
    )
}

/// A lista dos membros (`pintarMembros`).
pub fn members_html(m: &MembersRead) -> String {
    match m {
        MembersRead::Failed(msg) => format!("<li class=\"erro\">{}</li>", escape(msg)),
        MembersRead::List(items) => items
            .iter()
            .map(|it| {
                let (class, label) = if it.is_master_label {
                    ("p-mestre", "Mestre")
                } else {
                    ("p-jogador", "Jogador")
                };
                let me = if it.is_me { " (você)" } else { "" };
                let sheets = it.sheets.map_or_else(String::new, |n| {
                    format!(
                        "<span class=\"muted\" style=\"font-size:var(--fs-micro)\">{n} ficha(s)</span>"
                    )
                });
                let actions = if it.can_act {
                    let role = it.role.as_deref().unwrap_or("null");
                    let id = escape(&it.id);
                    format!(
                        "<span class=\"membro-acoes\"><button class=\"btn mini\" data-act=\"papel\" data-u=\"{id}\" data-p=\"{}\">{}</button><button class=\"btn mini perigo\" data-act=\"remover\" data-u=\"{id}\">Remover</button></span>",
                        escape(role),
                        if role == "mestre" { "Rebaixar" } else { "Promover a mestre" }
                    )
                } else {
                    String::new()
                };
                format!(
                    "<li><span class=\"papel {class}\">{label}</span><span class=\"membro-nome\">{}{me}</span>{sheets}{actions}</li>",
                    escape(&it.name)
                )
            })
            .collect(),
    }
}

/// O corpo inteiro a partir da leitura e dos resumos.
pub fn group_view<S: std::hash::BuildHasher>(
    read: &GroupRead,
    summaries: &HashMap<String, GroupSummary, S>,
    ctx: &GroupContext,
) -> GroupView {
    let notice = read
        .waiting
        .as_ref()
        .map(|w| format!("<p class=\"enviadas-aviso\">{}</p>", escape(w)))
        .unwrap_or_default();
    match &read.body {
        GroupBody::Failed(msg) => GroupView {
            notice: String::new(),
            grid: format!("<p class=\"erro\">{}</p>", escape(msg)),
            passives: None,
            overview: None,
        },
        GroupBody::Empty(text) => GroupView {
            notice: String::new(),
            grid: format!("<p class=\"vazio\">{text}</p>"),
            passives: None,
            overview: None,
        },
        GroupBody::Cards => {
            let mut grid: String = group_cards(read, summaries, ctx)
                .iter()
                .map(|c| card_html(c, &ctx.base))
                .collect();
            for o in outside_cards(read) {
                grid.push_str(&outside_html(&o));
            }
            let (passives, overview) = if ctx.is_master {
                (
                    passives_table(read, summaries).map(|t| passives_html(&t, &ctx.base)),
                    Some(overview_html(&overview_rows(read, summaries), &ctx.base)),
                )
            } else {
                (None, None)
            };
            GroupView {
                notice,
                grid,
                passives,
                overview,
            }
        }
    }
}

// ------------------------------------------------------------ o fluxo

/// O que a tela guarda entre os cliques: o contexto e a última lista de membros (o `MEMBROS`
/// do site, que o diálogo de atribuir mostra).
#[derive(Debug)]
pub struct GroupState {
    pub ctx: GroupContext,
    members: RefCell<Vec<MemberItem>>,
}

impl GroupState {
    pub fn new(ctx: GroupContext) -> Self {
        Self {
            ctx,
            members: RefCell::new(Vec::new()),
        }
    }
}

fn unreachable_view() -> GroupView {
    GroupView {
        notice: String::new(),
        grid: format!("<p class=\"erro\">{}</p>", escape(UNREACHABLE_TEXT)),
        passives: None,
        overview: None,
    }
}

/// `pintarPersonagens`: lê e desenha as fichas. Sem sessão vai para o login.
async fn paint_characters<P: Page + GroupPage, A: GroupApi>(page: &P, api: &A, state: &GroupState) {
    let ctx = &state.ctx;
    let read = match api.read(ctx).await {
        Remote::Ready(r) => r,
        Remote::NoSession => {
            page.replace(&login_url(&ctx.base, &page.here()));
            return;
        }
        Remote::Unreachable => {
            page.show_group(&unreachable_view());
            return;
        }
    };
    // sem as colunas da migração 12, os dois botões de vaga somem (e não voltam, como no site)
    if read.hide_slot_buttons {
        page.hide_slot_buttons();
    }
    let resumes = match page.sheet_summaries(&sheets_json(&read)).await {
        Some(json) => parse_summaries(&json),
        None => HashMap::new(),
    };
    let summaries: HashMap<String, GroupSummary> = resumes
        .iter()
        .map(|(id, r)| (id.clone(), r.group.clone()))
        .collect();
    page.show_group(&group_view(&read, &summaries, ctx));
    update_cache(api, ctx, &read, &resumes).await;
}

/// `atualizarCache`: grava em `personagens.resumo` o resumo que mudou (o texto do JSON comparado), menos o das
/// fichas de fora; a recusa da RLS é engolida (a próxima visita do mestre corrige).
async fn update_cache<A: GroupApi>(
    api: &A,
    ctx: &GroupContext,
    read: &GroupRead,
    resumes: &HashMap<String, SheetResume>,
) {
    for c in &read.characters {
        if c.from_party {
            continue;
        }
        let Some(r) = resumes.get(&c.id) else {
            continue;
        };
        if js_json(&r.db) == js_json(&stored_summary(&c.summary)) {
            continue;
        }
        let _ = api.save_summary(ctx, &c.id, &r.db).await;
    }
}

/// `pintarMembros`: lê e desenha os membros; a lista fica guardada para o diálogo de atribuir.
async fn paint_members<P: Page + GroupPage, A: GroupApi>(page: &P, api: &A, state: &GroupState) {
    let ctx = &state.ctx;
    match api.members(ctx).await {
        Remote::Ready(m) => {
            page.show_members(&members_html(&m));
            if let MembersRead::List(items) = m {
                *state.members.borrow_mut() = items;
            }
        }
        Remote::NoSession => page.replace(&login_url(&ctx.base, &page.here())),
        Remote::Unreachable => page.show_members(&format!(
            "<li class=\"erro\">{}</li>",
            escape(UNREACHABLE_TEXT)
        )),
    }
}

/// Lê e desenha o Grupo e os membros (a abertura da aba). O mestre ganha o botão "+ ficha de vaga".
pub async fn load_group<P: Page + GroupPage, A: GroupApi>(page: &P, api: &A, state: &GroupState) {
    if state.ctx.is_master {
        page.show_new_slot();
        // coluna ausente (banco anterior à migração 30) fica desligada: ausência de coluna não é autorização
        page.show_master_settings(
            &starting_xp_text(&state.ctx.starting_xp),
            state.ctx.record_strikes,
        );
        // sem a coluna no banco, os campos não aparecem
        if let Some(limits) = &state.ctx.creation_limits {
            page.show_limits(&limit_texts(limits));
        }
    }
    paint_characters(page, api, state).await;
    paint_members(page, api, state).await;
}

/// O que um clique no Grupo pede (lido dos `data-*` do botão por [`click_of`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupClick {
    Approve {
        id: String,
    },
    Return {
        id: String,
    },
    Reopen {
        id: String,
    },
    Delete {
        id: String,
        name: String,
    },
    NewCode {
        id: String,
    },
    Assign {
        id: String,
        name: String,
    },
    Release {
        id: String,
        name: String,
    },
    /// "Assumir esta ficha" no cartão da vaga.
    Claim {
        code: String,
    },
    /// "Promover a mestre" ou "Rebaixar": `role` é o papel de agora (`data-p`).
    Role {
        user: String,
        role: String,
    },
    Remove {
        user: String,
    },
    /// "+ ficha de vaga".
    NewSlot,
    /// "Assumir ficha por código".
    ClaimByCode,
    /// "Salvar" do XP inicial, com o que está no campo.
    SaveXp {
        raw: String,
    },
    /// "Salvar" dos limites da criação, com o que está nos três campos.
    SaveLimits {
        raw: [String; 3],
    },
    /// A caixa de gravar os vereditos mudou (`on`: como ficou).
    RecordStrikes {
        on: bool,
    },
}

/// O clique de um botão do Grupo pelos atributos dele (`attr("data-ap")`...), como os ouvintes do `grupo.astro`.
/// `None`: o botão não é uma ação daqui (abrir a ficha, copiar o código ou o link ficam com a página).
pub fn click_of(attr: impl Fn(&str) -> Option<String>) -> Option<GroupClick> {
    // `b.dataset.nome`: ausente vira "undefined" no texto do site (e "a ficha" no título do atribuir)
    let name = || attr("data-nome").unwrap_or_else(|| "undefined".to_owned());
    if let Some(id) = attr("data-ap") {
        return Some(GroupClick::Approve { id });
    }
    if let Some(id) = attr("data-dev") {
        return Some(GroupClick::Return { id });
    }
    if let Some(id) = attr("data-reab") {
        return Some(GroupClick::Reopen { id });
    }
    if let Some(id) = attr("data-rm") {
        return Some(GroupClick::Delete { id, name: name() });
    }
    if let Some(id) = attr("data-novocod") {
        return Some(GroupClick::NewCode { id });
    }
    if let Some(id) = attr("data-atrib") {
        let name = attr("data-nome")
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "a ficha".to_owned());
        return Some(GroupClick::Assign { id, name });
    }
    if let Some(id) = attr("data-liberar") {
        return Some(GroupClick::Release { id, name: name() });
    }
    if attr("data-assumir").is_some() {
        let code = attr("data-cod").unwrap_or_else(|| "undefined".to_owned());
        return Some(GroupClick::Claim { code });
    }
    let user = || attr("data-u").unwrap_or_else(|| "undefined".to_owned());
    match attr("data-act").as_deref() {
        Some("papel") => Some(GroupClick::Role {
            user: user(),
            role: attr("data-p").unwrap_or_else(|| "undefined".to_owned()),
        }),
        Some("remover") => Some(GroupClick::Remove { user: user() }),
        _ => None,
    }
}

/// Uma pergunta de sim ou não do Grupo (o `uiConfirmar`, com texto que pode levar o nome da ficha).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupConfirm {
    pub title: &'static str,
    pub text: String,
    pub ok: &'static str,
    pub danger: bool,
}

fn yes_no(
    title: &'static str,
    text: impl Into<String>,
    ok: &'static str,
    danger: bool,
) -> GroupConfirm {
    GroupConfirm {
        title,
        text: text.into(),
        ok,
        danger,
    }
}

/// Os textos do Grupo (os do `grupo.astro`).
pub mod texts {
    pub const RETURN_TITLE: &str = "Devolver ficha";
    pub const RETURN_LABEL: &str = "O que precisa mudar?";
    pub const RETURN_OK: &str = "Devolver";
    pub const REOPEN: &str = "Reabrir esta ficha para o jogador editar?";
    pub const NEW_CODE: &str = "Gerar outro código? O atual deixa de funcionar.";
    pub const CLAIM: &str = "Assumir esta ficha? Ela passa a ser sua e some da lista de vagas.";
    pub const REMOVE: &str = "Remover este membro da mesa?";
    pub const DELETE_REFUSED: &str = "O banco recusou a exclusão. Excluir a ficha de outra pessoa é permissão de mestre a partir da migração 13: rode supabase/migracao-13.sql no SQL Editor do Supabase.";
    pub const SLOT_MIGRATION: &str =
        "As fichas de vaga chegam com a migração 12. Rode supabase/migracao-12.sql no SQL Editor.";
    pub const SLOT_CREATED_TITLE: &str = "Vaga criada";
    pub const ASSIGN_HINT: &str = "Só quem já está na mesa aparece aqui. Se o jogador ainda não entrou, mande o convite da mesa e o código da vaga.";
    pub const ASSIGN_NOBODY: &str =
        "Ninguém entrou na mesa ainda. Mande o código de convite primeiro.";
    pub const CODE_MIGRATION: &str = "As fichas de vaga chegam com a migração 12.";
    pub const CODE_NOT_FOUND: &str =
        "Código não encontrado. Confira os seis caracteres, ou peça outro ao mestre.";
    pub const CODE_JOIN_FIRST: &str =
        "Entre na mesa primeiro, com o código de convite que o mestre passou.";
    pub const XP_MIGRATION: &str =
        "A coluna xp_inicial ainda não existe. Rode supabase/migracao-8.sql.";
    pub const LIMITS_NUMBER: &str =
        "Cada limite é um número inteiro de 0 a 12. Deixe vazio o que não tem limite.";
    pub const LIMITS_MIGRATION: &str = "O banco ainda não guarda os limites da criação.";
    pub const LIMITS_REFUSED: &str =
        "Os limites não foram gravados: só o Mestre desta mesa pode mudá-los.";
    pub const STRIKES_MIGRATION: &str =
        "A coluna gravar_lances ainda não existe. Rode supabase/migracao-30.sql.";
}

/// "Excluir personagem".
pub fn delete_confirm(name: &str) -> GroupConfirm {
    yes_no(
        "Excluir personagem",
        format!("Excluir {name}? A ficha do jogador some junto, e isto não pode ser desfeito."),
        "Excluir",
        true,
    )
}

/// "Virar vaga".
pub fn release_confirm(name: &str) -> GroupConfirm {
    yes_no(
        "Virar vaga",
        format!(
            "Tirar o dono de {name} e devolver a ficha para a lista de vagas? A ficha em si não muda."
        ),
        "Virar vaga",
        false,
    )
}

/// "Vaga criada. O código ...".
pub fn slot_created_text(code: &str) -> String {
    format!(
        "Vaga criada. O código para o jogador assumir é {code}. Ele também aparece no card, com botão de copiar."
    )
}

/// Os campos do diálogo "Nova ficha de vaga", como a pessoa digitou.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SlotForm {
    pub label: String,
    pub name: String,
    pub concept: String,
}

/// O `/padrão/i` do JavaScript para um padrão só de ASCII: a caixa só muda nas letras ASCII (o `ı` e o `ſ` viram
/// `I` e `S` no `toUpperCase`, mas a regra do `/i` sem `u` não deixa um caractere de fora do ASCII casar com um de
/// dentro).
fn has_ci(text: &str, needle: &str) -> bool {
    text.to_ascii_lowercase().contains(needle)
}

/// A frase do diálogo do código para o erro do banco (`abrirCodigo`): as mensagens do Postgres viram frase de gente;
/// a que não se conhece perde o começo até o primeiro `:` (`m.replace(/^.*?:\s*/, '')`).
pub fn claim_error_text(message: &str) -> String {
    if has_ci(message, "function") || has_ci(message, "reivindicar_ficha") {
        return texts::CODE_MIGRATION.to_owned();
    }
    if has_ci(message, "codigo invalido") || has_ci(message, "ja assumida") {
        return texts::CODE_NOT_FOUND.to_owned();
    }
    if has_ci(message, "entre na mesa") {
        return texts::CODE_JOIN_FIRST.to_owned();
    }
    // o `.` do JavaScript não passa de linha
    let line_end = message
        .find(['\n', '\r', '\u{2028}', '\u{2029}'])
        .unwrap_or(message.len());
    match message[..line_end].find(':') {
        Some(at) => {
            let space = |c: char| c.is_whitespace() || c == '\u{feff}';
            message[at + 1..].trim_start_matches(space).to_owned()
        }
        None => message.to_owned(),
    }
}

/// A lista do diálogo de atribuir (`at-lista`).
pub fn assign_list_html(members: &[MemberItem]) -> String {
    if members.is_empty() {
        return "<p class=\"vazio\" style=\"padding:.4rem\">sem membros</p>".to_owned();
    }
    members
        .iter()
        .map(|m| {
            format!(
                "<div class=\"at-item\" data-u=\"{}\">{}<span class=\"ai-n\">{}{}</span><span class=\"ai-m\">{} · {} ficha(s)</span></div>",
                escape(&m.id),
                avatar_class_html(&m.name, None, "av-p"),
                escape(&m.name),
                if m.is_me { " (você)" } else { "" },
                if m.role.as_deref() == Some("mestre") { "mestre" } else { "jogador" },
                m.sheets.unwrap_or(0),
            )
        })
        .collect()
}

/// `u('personagem') + '?id=' + id`, para ir (o id cru, como o site).
pub fn sheet_url(base: &str, id: &str) -> String {
    format!("{}/personagem?id={id}", base.trim_end_matches('/'))
}

/// O que repintar depois de uma mudança que deu certo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Repaint {
    Characters,
    Members,
    Both,
}

/// Faz a mudança e repinta; o erro vira o diálogo de erro (`uiErro('Erro: ' + error.message)`).
async fn change<P: Page + GroupPage, A: GroupApi>(
    page: &P,
    api: &A,
    state: &GroupState,
    c: GroupChange,
    after: Repaint,
) {
    let ctx = &state.ctx;
    match api.change(ctx, c).await {
        Remote::Ready(Ok(())) => {}
        Remote::Ready(Err(ChangeError::Db(m))) => return page.alert(&format!("Erro: {m}")).await,
        Remote::Ready(Err(ChangeError::DeleteRefused)) => {
            return page.alert(texts::DELETE_REFUSED).await;
        }
        Remote::Ready(Err(ChangeError::LimitsRefused)) => {
            return page.alert(texts::LIMITS_REFUSED).await;
        }
        Remote::NoSession => return page.replace(&login_url(&ctx.base, &page.here())),
        Remote::Unreachable => return page.alert(UNREACHABLE_TEXT).await,
    }
    if after != Repaint::Members {
        paint_characters(page, api, state).await;
    }
    if after != Repaint::Characters {
        paint_members(page, api, state).await;
    }
}

/// Um clique no Grupo, do começo ao fim (as perguntas, a mudança e a repintura).
pub async fn act<P: Page + GroupPage, A: GroupApi>(
    page: &P,
    api: &A,
    state: &GroupState,
    click: GroupClick,
) {
    use GroupClick as C;
    match click {
        C::Approve { id } => {
            change(
                page,
                api,
                state,
                GroupChange::Approve { id },
                Repaint::Characters,
            )
            .await
        }
        C::Return { id } => {
            let Some(note) = page
                .ask(texts::RETURN_TITLE, texts::RETURN_LABEL, texts::RETURN_OK)
                .await
            else {
                return;
            };
            change(
                page,
                api,
                state,
                GroupChange::Return { id, note },
                Repaint::Characters,
            )
            .await;
        }
        C::Reopen { id } => {
            if page
                .confirm_group(&yes_no("Reabrir ficha", texts::REOPEN, "Reabrir", false))
                .await
            {
                change(
                    page,
                    api,
                    state,
                    GroupChange::Reopen { id },
                    Repaint::Characters,
                )
                .await;
            }
        }
        C::Delete { id, name } => {
            if page.confirm_group(&delete_confirm(&name)).await {
                change(
                    page,
                    api,
                    state,
                    GroupChange::Delete { id },
                    Repaint::Characters,
                )
                .await;
            }
        }
        C::NewCode { id } => {
            if page
                .confirm_group(&yes_no("Novo código", texts::NEW_CODE, "Gerar", false))
                .await
            {
                change(
                    page,
                    api,
                    state,
                    GroupChange::NewCode { id },
                    Repaint::Characters,
                )
                .await;
            }
        }
        C::Release { id, name } => {
            if page.confirm_group(&release_confirm(&name)).await {
                change(
                    page,
                    api,
                    state,
                    GroupChange::Release { id },
                    Repaint::Characters,
                )
                .await;
            }
        }
        C::Assign { id, name } => {
            let (hint, list) = {
                let members = state.members.borrow();
                let hint = if members.is_empty() {
                    texts::ASSIGN_NOBODY
                } else {
                    texts::ASSIGN_HINT
                };
                (hint, assign_list_html(&members))
            };
            let title = format!("Entregar “{name}”");
            let Some(user) = page.choose_member(&title, hint, &list).await else {
                return;
            };
            change(
                page,
                api,
                state,
                GroupChange::Assign { id, user },
                Repaint::Both,
            )
            .await;
        }
        C::Claim { code } => {
            if !page
                .confirm_group(&yes_no("Assumir ficha", texts::CLAIM, "Assumir", false))
                .await
            {
                return;
            }
            let ctx = &state.ctx;
            match api.claim(ctx, &code).await {
                Remote::Ready(Ok(id)) => page.go(&sheet_url(&ctx.base, &id)),
                Remote::Ready(Err(m)) => page.alert(&format!("Erro: {m}")).await,
                Remote::NoSession => page.replace(&login_url(&ctx.base, &page.here())),
                Remote::Unreachable => page.alert(UNREACHABLE_TEXT).await,
            }
        }
        C::Role { user, role } => {
            let role = if role == "mestre" {
                "jogador"
            } else {
                "mestre"
            }
            .to_owned();
            change(
                page,
                api,
                state,
                GroupChange::SetRole { user, role },
                Repaint::Members,
            )
            .await;
        }
        C::Remove { user } => {
            if page
                .confirm_group(&yes_no("Remover membro", texts::REMOVE, "Remover", true))
                .await
            {
                change(
                    page,
                    api,
                    state,
                    GroupChange::RemoveMember { user },
                    Repaint::Members,
                )
                .await;
            }
        }
        C::NewSlot => new_slot(page, api, state).await,
        C::ClaimByCode => claim_by_code(page, api, state).await,
        C::SaveXp { raw } => save_xp(page, api, state, &raw).await,
        C::SaveLimits { raw } => save_limits(page, api, state, &raw).await,
        C::RecordStrikes { on } => record_strikes(page, api, state, on).await,
    }
}

/// O texto do campo do XP inicial: `String(ctx.mesa.xp_inicial ?? 0)` (o campo numérico do navegador apaga o que não
/// for número).
pub fn starting_xp_text(v: &Value) -> String {
    match v {
        Value::Null => "0".to_owned(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), js_number),
        Value::Array(a) => a
            .iter()
            .map(|x| {
                if x.is_null() {
                    String::new()
                } else {
                    starting_xp_text(x)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// O número como o `String()` do JavaScript o escreve (sem o `.0` dos inteiros; expoente fora de 1e-6 a 1e21).
fn js_number(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_owned();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    if x == 0.0 {
        return "0".to_owned();
    }
    let a = x.abs();
    if (1e-6..1e21).contains(&a) {
        let s = format!("{x}");
        return s
            .strip_suffix(".0")
            .map_or_else(|| s.clone(), str::to_owned);
    }
    // a forma com expoente: `1e+21`, `1.5e-7`
    let s = format!("{x:e}");
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let e = if e.starts_with('-') {
        e.to_owned()
    } else {
        format!("+{e}")
    };
    format!("{m}e{e}")
}

/// O XP que vai ao banco: `Math.max(0, +inp.value || 0)` (o campo numérico só entrega número ou vazio).
pub fn xp_to_save(raw: &str) -> f64 {
    let t = js_trim(raw);
    let n = match t {
        "" => 0.0,
        "Infinity" | "+Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        // o `Number()` não lê "inf", "nan" nem "infinity" que o Rust leria
        t if t
            .chars()
            .any(|c| c.is_ascii_alphabetic() && c != 'e' && c != 'E') =>
        {
            f64::NAN
        }
        t => t.parse::<f64>().unwrap_or(f64::NAN),
    };
    // `NaN || 0` e `-0 || 0` dão 0
    let n = if n.is_nan() || n == 0.0 { 0.0 } else { n };
    n.max(0.0)
}

/// "Salvar" do XP inicial.
async fn save_xp<P: Page + GroupPage, A: GroupApi>(
    page: &P,
    api: &A,
    state: &GroupState,
    raw: &str,
) {
    let ctx = &state.ctx;
    match api
        .change(
            ctx,
            GroupChange::SetStartingXp {
                xp: xp_to_save(raw),
            },
        )
        .await
    {
        Remote::Ready(Ok(())) => page.flash(ids::XP_SAVED, "Salvo", 1400),
        Remote::Ready(Err(ChangeError::Db(m))) => {
            let text = if has_ci(&m, "xp_inicial") {
                texts::XP_MIGRATION.to_owned()
            } else {
                format!("Erro: {m}")
            };
            page.alert(&text).await;
        }
        Remote::Ready(Err(ChangeError::DeleteRefused)) => page.alert(texts::DELETE_REFUSED).await,
        Remote::Ready(Err(ChangeError::LimitsRefused)) => page.alert(texts::LIMITS_REFUSED).await,
        Remote::NoSession => page.replace(&login_url(&ctx.base, &page.here())),
        Remote::Unreachable => page.alert(UNREACHABLE_TEXT).await,
    }
}

/// O texto de cada campo dos limites, do que está no banco.
pub fn limit_texts(limits: &Value) -> [String; 3] {
    LIMITS.map(|k| {
        limits
            .get(k)
            .and_then(Value::as_u64)
            .map_or_else(String::new, |n| n.to_string())
    })
}

/// O que vai ao banco: só as chaves preenchidas, em inteiros de 0 a 12; os três campos vazios dão nulo. `None` quando
/// algum campo não é um limite.
pub fn limits_to_save(raw: &[String; 3]) -> Option<Value> {
    let mut m = Map::new();
    for (key, text) in LIMITS.iter().zip(raw) {
        let text = js_trim(text);
        if text.is_empty() {
            continue;
        }
        let n = text.parse::<u32>().ok().filter(|n| *n <= MAX_LIMIT)?;
        m.insert((*key).to_owned(), Value::from(n));
    }
    Some(if m.is_empty() {
        Value::Null
    } else {
        Value::Object(m)
    })
}

/// "Salvar" dos limites da criação.
async fn save_limits<P: Page + GroupPage, A: GroupApi>(
    page: &P,
    api: &A,
    state: &GroupState,
    raw: &[String; 3],
) {
    let ctx = &state.ctx;
    let Some(limits) = limits_to_save(raw) else {
        return page.alert(texts::LIMITS_NUMBER).await;
    };
    match api
        .change(ctx, GroupChange::SetCreationLimits { limits })
        .await
    {
        Remote::Ready(Ok(())) => page.flash(ids::LIMITS_SAVED, "Salvo", 1400),
        Remote::Ready(Err(ChangeError::Db(m))) => {
            // a recusa do valor cita `mesas_limites_criacao_check`: a coluna existe
            let text = if has_ci(&m, "limites_criacao") && !has_ci(&m, "_check") {
                texts::LIMITS_MIGRATION.to_owned()
            } else {
                format!("Erro: {m}")
            };
            page.alert(&text).await;
        }
        Remote::Ready(Err(ChangeError::LimitsRefused | ChangeError::DeleteRefused)) => {
            page.alert(texts::LIMITS_REFUSED).await;
        }
        Remote::NoSession => page.replace(&login_url(&ctx.base, &page.here())),
        Remote::Unreachable => page.alert(UNREACHABLE_TEXT).await,
    }
}

/// A caixa de gravar os vereditos: grava; no erro, a caixa volta ao que era.
async fn record_strikes<P: Page + GroupPage, A: GroupApi>(
    page: &P,
    api: &A,
    state: &GroupState,
    on: bool,
) {
    let ctx = &state.ctx;
    let failed = match api.change(ctx, GroupChange::SetRecordStrikes { on }).await {
        Remote::Ready(Ok(())) => {
            page.flash(
                ids::STRIKES_SAVED,
                if on { "Gravando" } else { "Desligado" },
                1800,
            );
            return;
        }
        Remote::Ready(Err(ChangeError::Db(m))) => {
            if has_ci(&m, "gravar_lances") {
                texts::STRIKES_MIGRATION.to_owned()
            } else {
                format!("Erro: {m}")
            }
        }
        Remote::Ready(Err(ChangeError::DeleteRefused)) => texts::DELETE_REFUSED.to_owned(),
        Remote::Ready(Err(ChangeError::LimitsRefused)) => texts::LIMITS_REFUSED.to_owned(),
        Remote::NoSession => {
            page.set_record_strikes(!on);
            return page.replace(&login_url(&ctx.base, &page.here()));
        }
        Remote::Unreachable => UNREACHABLE_TEXT.to_owned(),
    };
    page.set_record_strikes(!on);
    page.alert(&failed).await;
}

/// "+ ficha de vaga" (`abrirNovaVaga`).
async fn new_slot<P: Page + GroupPage, A: GroupApi>(page: &P, api: &A, state: &GroupState) {
    let Some(form) = page.slot_form().await else {
        return;
    };
    let ctx = &state.ctx;
    let label = js_trim(&form.label);
    let label = if label.is_empty() { "Vaga" } else { label };
    let code = match api
        .create_slot(ctx, js_trim(&form.name), js_trim(&form.concept), label)
        .await
    {
        Remote::Ready(Ok(code)) => code,
        Remote::Ready(Err(m)) => {
            let text = if has_ci(&m, "criar_vaga") || has_ci(&m, "function") {
                texts::SLOT_MIGRATION.to_owned()
            } else {
                format!("Erro: {m}")
            };
            return page.alert(&text).await;
        }
        Remote::NoSession => return page.replace(&login_url(&ctx.base, &page.here())),
        Remote::Unreachable => return page.alert(UNREACHABLE_TEXT).await,
    };
    paint_characters(page, api, state).await;
    if let Some(code) = code.filter(|c| !c.is_empty()) {
        page.notice(texts::SLOT_CREATED_TITLE, &slot_created_text(&code))
            .await;
    }
}

/// "Assumir ficha por código" (`abrirCodigo`): o diálogo fica aberto até dar certo ou a pessoa fechar.
async fn claim_by_code<P: Page + GroupPage, A: GroupApi>(page: &P, api: &A, state: &GroupState) {
    let ctx = &state.ctx;
    page.open_code();
    let mut error: Option<String> = None;
    loop {
        let Some(raw) = page.next_code(error.take().as_deref()).await else {
            return;
        };
        let code = js_trim(&raw).to_uppercase();
        if code.is_empty() {
            continue;
        }
        match api.claim(ctx, &code).await {
            Remote::Ready(Ok(id)) => {
                page.close_code();
                return page.go(&sheet_url(&ctx.base, &id));
            }
            Remote::Ready(Err(m)) => error = Some(claim_error_text(&m)),
            Remote::NoSession => {
                page.close_code();
                return page.replace(&login_url(&ctx.base, &page.here()));
            }
            Remote::Unreachable => error = Some(UNREACHABLE_TEXT.to_owned()),
        }
    }
}
