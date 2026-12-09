//! O corpo da aba Grupo (`mesa/grupo`, tarefa G-F6, corte (a): a leitura): as fichas da mesa, os colegas vistos
//! por fora, os passivos e a visão geral do mestre, e os membros. Só mostra: os botões dos cartões saem no HTML
//! como no site atual (é a paridade), e cada um ganha o seu ouvinte no corte (b).
//!
//! O `centelha-supabase` lê e decide ([`GroupApi`], [`group_cards`], [`outside_cards`], [`passives_table`],
//! [`overview_rows`]); aqui está o resumo de cada ficha (o motor, [`summary_of`]) e o HTML, que é o que o
//! `grupo.astro` escreve (`tests/parity/group-page.json`).

use std::collections::HashMap;

use centelha_engine::sheet::{SheetSummary, SheetTables, sheet_summary};
use centelha_supabase::{
    GroupAction, GroupApi, GroupBody, GroupCard, GroupContext, GroupPassive, GroupRead,
    GroupSummary, MembersRead, OpenedTable, OutsideCard, OverviewRow, PassivesTable, Remote, Who,
    group_cards, outside_cards, overview_rows, passives_table,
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
}

/// "Ficha ainda em branco." (o resumo do motor falhou).
pub const BLANK_SHEET_TEXT: &str = "Ficha ainda em branco.";

/// O que a tela pede à página para o Grupo.
pub trait GroupPage {
    /// Escreve o corpo: o aviso das fichas enviadas, a grade e as duas tabelas do mestre (`None` esconde a seção).
    fn show_group(&self, view: &GroupView);
    /// Escreve a lista dos membros.
    fn show_members(&self, html: &str);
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
        base: base.to_owned(),
    }
}

/// O que o Grupo imprime do resumo do motor.
pub fn group_summary(s: &SheetSummary) -> GroupSummary {
    GroupSummary {
        hp: s.hp,
        energy: s.energy,
        mana: s.mana,
        dodge: s.dodge,
        block: s.block,
        social: s.social_defense,
        mental: s.mental_defense,
        soak: (s.soak.impact, s.soak.cut, s.soak.pierce),
        initiative: s.initiative.clone(),
        spark: s.spark,
        ancestry: s.ancestry.clone(),
        passives: s
            .passives
            .iter()
            .map(|p| GroupPassive {
                name: p.name.to_owned(),
                value: p.value,
                text: p.text.clone(),
            })
            .collect(),
    }
}

/// `resumoFicha(p.ficha || {})`.
pub fn summary_of(tables: &SheetTables, sheet: &Value) -> GroupSummary {
    let truthy = !matches!(sheet, Value::Null | Value::Bool(false))
        && !matches!(sheet, Value::String(s) if s.is_empty())
        && !matches!(sheet, Value::Number(n) if n.as_f64() == Some(0.0));
    let empty = Value::Object(Map::new());
    group_summary(&sheet_summary(tables, if truthy { sheet } else { &empty }))
}

/// O resumo de cada ficha da leitura.
pub fn summaries(tables: &SheetTables, read: &GroupRead) -> HashMap<String, GroupSummary> {
    read.sheets()
        .into_iter()
        .map(|(id, sheet)| (id.to_owned(), summary_of(tables, sheet)))
        .collect()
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
    if let Some(src) = src.filter(|s| !s.is_empty()) {
        return format!(
            "<span class=\"av \"><img src=\"{}\" alt=\"\" loading=\"lazy\" /></span>",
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
        "<span class=\"av av-vazio \" style=\"--av-h:{hue}\"><span class=\"av-i cinzel\">{}</span></span>",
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
    let detail = if c.numbers.is_some() {
        format!(
            "<button class=\"pc-detalhe\" type=\"button\" data-resumo=\"{id}\">Ver a ficha por dentro</button>"
        )
    } else {
        String::new()
    };
    format!(
        "<article class=\"pc-card{}{}\"><div class=\"pc-topo\"><span class=\"pc-av\">{}</span><div class=\"pc-nome-linha\">{name}<span class=\"selo {}\"{title}>{}</span></div><span class=\"pc-sub\">{sub}</span>{numbers}{code}{note}</div><div class=\"pc-acoes\">{actions}</div>{detail}</article>",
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

/// Lê e desenha o Grupo e os membros. `tables`: as tabelas da ficha (sem elas, toda ficha fica em branco).
pub async fn load_group<P: Page + GroupPage, A: GroupApi>(
    page: &P,
    api: &A,
    tables: Option<&SheetTables>,
    ctx: &GroupContext,
) {
    let read = match api.read(ctx).await {
        Remote::Ready(r) => r,
        Remote::NoSession => {
            page.replace(&login_url(&ctx.base, &page.here()));
            return;
        }
        Remote::Unreachable => {
            page.show_group(&GroupView {
                notice: String::new(),
                grid: format!("<p class=\"erro\">{}</p>", escape(UNREACHABLE_TEXT)),
                passives: None,
                overview: None,
            });
            return;
        }
    };
    let summaries = tables.map(|t| summaries(t, &read)).unwrap_or_default();
    page.show_group(&group_view(&read, &summaries, ctx));
    match api.members(ctx).await {
        Remote::Ready(m) => page.show_members(&members_html(&m)),
        Remote::NoSession => page.replace(&login_url(&ctx.base, &page.here())),
        Remote::Unreachable => page.show_members(&format!(
            "<li class=\"erro\">{}</li>",
            escape(UNREACHABLE_TEXT)
        )),
    }
}
