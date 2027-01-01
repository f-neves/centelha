//! O Escudo do mestre (F8, a aba `escudo` da mesa, `mesa.astro` do site atual): o grupo com os números do lado do
//! mestre, o resumo do que os jogadores veem e o painel que o ajusta (`mesa-revelacao.ts`), os ganchos com a
//! próxima cena e as notas rápidas. O rolador e a Referência relâmpago são HTML fixo do gerador.
//!
//! Os pedidos, os textos e o que cada resposta vira são do `centelha-supabase` (`shield_page`, com paridade contra
//! o script do `mesa.astro`); aqui está o HTML de cada caixa (os moldes do site atual, com tudo escapado), o painel
//! e a ordem das coisas. Quem abre a mesa (o cabeçalho, o papel, mandar o jogador para o Grupo) é a casca da mesa.
//!
//! Diferenças de propósito:
//! - o "Em cena" (o encontro aberto) fica para a fase 5: sem ele, a Vida e a Energia do grupo são as da ficha e
//!   não há condições;
//! - a borda do card do grupo usa as classes da própria faixa de ferimento (`machucado`, `incapacitado`); o CSS do
//!   site atual pintava `ferido` e `caido`, que nenhuma faixa produz;
//! - o painel liga os seus eventos uma vez; no site atual cada abertura somava mais um ouvinte às caixas.

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::montar;

use std::collections::HashMap;

use centelha_supabase::{
    GroupSummary, HOOKS_OLD_DATABASE_TEXT, HooksRead, NO_CHARACTERS_TEXT, NO_HOOKS_TEXT,
    NO_NOTES_TEXT, QuickNotesRead, Released, ReleasedRead, Remote, Reveal, RevealForm,
    SHIELD_CHARACTER_DEFAULT_NAME, ShieldApi, ShieldContext, ShieldGroupRead, js_number_text,
};
use serde_json::Value;

use crate::mesa::group::{avatar_wound_html, parse_summaries};
use crate::{UNREACHABLE_TEXT, escape, login_url};

/// Os `id` dos elementos da página, os do `mesa.astro` e do `MesaCab.astro` do site atual.
pub mod ids {
    pub const GROUP: &str = "grupo-faixa";
    pub const SUMMARY: &str = "rev-resumo";
    pub const HOOKS: &str = "ganchos";
    pub const NOTES: &str = "notas-rapidas";
    /// Os atalhos para as outras abas (o `href` ganha o `?id=`).
    pub const TO_GROUP: &str = "ir-grupo";
    pub const TO_COMPENDIUM: &str = "ir-compendio";
    pub const TO_DIARY: &str = "ir-diario";
    pub const TO_REFERENCE: &str = "ir-referencia";
    /// O painel do que os jogadores veem.
    pub const OPEN_PANEL: &str = "rev-abrir";
    pub const PANEL: &str = "rev-dlg";
    pub const ENEMIES: &str = "rev-inimigos";
    pub const SHEETS: &str = "rev-fichas";
    pub const RELEASED: &str = "rev-liberado";
    pub const NOTICE: &str = "rv-aviso";
    pub const STATS: &str = "rv-stats";
    pub const CONDITIONS: &str = "rv-cond";
    pub const STATUS: &str = "rv-status";
    pub const LIFE: &str = "rv-vida";
    pub const ENERGY: &str = "rv-energia";
    pub const CANCEL: &str = "rv-cancelar";
    pub const SAVE: &str = "rv-salvar";
    /// Os nomes dos dois grupos de opções.
    pub const ENEMY_RADIO: &str = "rv-vida-op";
    pub const SHEET_RADIO: &str = "rv-ficha";
}

/// Os atalhos do topo de cada seção: `(id, página)`.
pub const LINKS: [(&str, &str); 4] = [
    (ids::TO_GROUP, "mesa/grupo"),
    (ids::TO_COMPENDIUM, "mesa/compendio"),
    (ids::TO_DIARY, "mesa/diario"),
    (ids::TO_REFERENCE, "mesa/referencia"),
];

/// O que a tela faz na página. A de verdade é o DOM; o teste usa uma de mentira.
pub trait Page {
    /// O HTML de um elemento (só com texto escapado).
    fn html(&self, id: &str, html: &str);
    /// O `href` de um atalho.
    fn href(&self, id: &str, url: &str);
    /// `ficha_card_resumos` (`{id: {"grupo", "banco"}}`), ou `None` quando o pacote não carrega.
    fn sheet_summaries(&self, sheets: &str) -> impl Future<Output = Option<String>>;
    /// As caixas do painel (marcada, travada) e o aviso, como o [`Panel`] as tem.
    fn panel(&self, panel: &Panel);
    /// Abre ou fecha o painel.
    fn panel_open(&self, open: bool);
    /// `uiErro`.
    fn error(&self, text: &str);
    /// `location.replace`.
    fn replace(&self, url: &str);
    /// O endereço da página com a busca (o `proximo=` da entrada).
    fn here(&self) -> String;
}

// ------------------------------------------------------------ ferimentos e barras

/// Uma faixa de `regras.ferimentos` (`[minPct, maxPct]`, o estado e as penalidades; `None` é o `null`, fora de
/// combate). A tabela é a do conteúdo (o teste confere com o `regras.json`); as telas não dependem do
/// `centelha-data`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wound {
    pub min_pct: i32,
    pub max_pct: i32,
    pub state: &'static str,
    /// A classe: o `norm` do estado na tabela.
    pub class: &'static str,
    pub action: Option<i32>,
    pub action_dice: Option<i32>,
    pub defense: Option<i32>,
}

pub const WOUNDS: [Wound; 5] = [
    Wound {
        min_pct: 61,
        max_pct: 100,
        state: "Saudável",
        class: "saudavel",
        action: Some(0),
        action_dice: Some(0),
        defense: Some(0),
    },
    Wound {
        min_pct: 31,
        max_pct: 60,
        state: "Machucado",
        class: "machucado",
        action: Some(-2),
        action_dice: Some(0),
        defense: Some(-2),
    },
    Wound {
        min_pct: 11,
        max_pct: 30,
        state: "Grave",
        class: "grave",
        action: Some(0),
        action_dice: Some(-1),
        defense: Some(-4),
    },
    Wound {
        min_pct: 1,
        max_pct: 10,
        state: "Crítico",
        class: "critico",
        action: Some(0),
        action_dice: Some(-2),
        defense: Some(-8),
    },
    Wound {
        min_pct: 0,
        max_pct: 0,
        // as barras só sabem a Vida que resta, e não as marcas do dano: dizem os dois nomes, como o livro
        state: "Desacordado ou Incapacitado",
        class: "incapacitado",
        action: None,
        action_dice: None,
        defense: None,
    },
];

/// O verdadeiro do JavaScript para um número que pode faltar.
fn truthy(x: Option<f64>) -> bool {
    x.is_some_and(|v| v != 0.0 && !v.is_nan())
}

/// `tierDe(cur, max)`: sem máximo, "Saudável"; sem Vida, a última faixa.
#[must_use]
pub fn tier_of(cur: Option<f64>, max: Option<f64>) -> &'static Wound {
    let last = &WOUNDS[WOUNDS.len() - 1];
    let Some(max) = max.filter(|m| truthy(Some(*m)) && *m > 0.0) else {
        return &WOUNDS[0];
    };
    let cur = cur.unwrap_or(0.0);
    if cur <= 0.0 {
        return last;
    }
    let pct = ((cur / max) * 100.0).floor().max(1.0);
    WOUNDS
        .iter()
        .find(|w| pct >= f64::from(w.min_pct) && pct <= f64::from(w.max_pct))
        .unwrap_or(last)
}

/// `sinal(n)`: `+n` ou `−n` (o sinal de menos tipográfico).
fn sign(n: i32) -> String {
    if n >= 0 {
        format!("+{n}")
    } else {
        format!("\u{2212}{}", n.unsigned_abs())
    }
}

/// `penTexto(t)`.
fn penalty_text(t: &Wound) -> String {
    let Some(action) = t.action else {
        return "fora de combate".to_owned();
    };
    let dice = t.action_dice.unwrap_or(0);
    let defense = t.defense.unwrap_or(0);
    if action == 0 && dice == 0 && defense == 0 {
        return "sem penalidade".to_owned();
    }
    let dice_text = if dice == 0 {
        String::new()
    } else {
        format!(" {}d6", sign(dice))
    };
    format!("ação {action}{dice_text} · defesa {defense}")
}

/// `pctDe(cur, max)`.
fn pct_of(cur: Option<f64>, max: Option<f64>) -> f64 {
    match max {
        Some(m) if truthy(Some(m)) && m > 0.0 => {
            ((cur.unwrap_or(0.0) / m) * 100.0).clamp(0.0, 100.0)
        }
        _ => 0.0,
    }
}

/// O número como o modelo do JavaScript o escreve, ou o travessão (U+2014) do `??` do site.
fn number_or_dash(x: Option<f64>) -> String {
    x.map_or_else(|| "\u{2014}".to_owned(), js_number_text)
}

/// `hpBarHTML(cur, max, chave, classe)`.
#[must_use]
pub fn hp_bar_html(cur: Option<f64>, max: Option<f64>, key: &str, class: &str) -> String {
    let t = tier_of(cur, max);
    format!(
        "<div class=\"hpbar t-{} {class}\" data-c=\"{}\" title=\"{}\">\n    <div class=\"hpbar-fill\" style=\"width:{}%\"></div>\n    <span class=\"hpbar-txt\"><span class=\"hp-cur\">{}</span><span class=\"hp-sep\">/</span><span class=\"hp-max\">{}</span> <span class=\"hp-est\">· {}</span></span>\n  </div>",
        t.class,
        escape(key),
        escape(&penalty_text(t)),
        js_number_text(pct_of(cur, max)),
        number_or_dash(cur),
        number_or_dash(max),
        escape(t.state),
    )
}

/// `estadoChipHTML(pct)`: só a palavra do estado.
#[must_use]
pub fn state_chip_html(pct: f64) -> String {
    let t = tier_of(Some(pct.clamp(0.0, 100.0)), Some(100.0));
    format!(
        "<span class=\"est-chip t-{} \" title=\"a olho\">{}</span>",
        t.class,
        escape(t.state)
    )
}

// ------------------------------------------------------------ o grupo

/// O link da ficha (`u('personagem') + '?id=' + id`).
fn sheet_href(base: &str, id: &str) -> String {
    format!(
        "{}/personagem?id={}",
        base.trim_end_matches('/'),
        escape(id)
    )
}

/// `u(aba) + '?id=' + id`.
#[must_use]
pub fn tab_href(base: &str, tab: &str, table_id: &str) -> String {
    format!(
        "{}/{tab}?id={}",
        base.trim_end_matches('/'),
        escape(table_id)
    )
}

fn pill(label: &str, value: &str) -> String {
    format!(
        "\n        <span class=\"pl\"><span class=\"pl-l\">{label}</span><span class=\"pl-v\">{value}</span></span>"
    )
}

/// Os números do lado do mestre: Def, Soc, Men, Abs, Ini, Percep, Furt e Cent.
fn numbers_html(r: Option<&GroupSummary>) -> String {
    let Some(r) = r else {
        return "<span class=\"muted\">ficha em branco</span>".to_owned();
    };
    let n = |x: f64| js_number_text(x);
    // um passivo que falta fica vazio (no site atual a falta derrubava o grupo inteiro)
    let passive = |i: usize| r.passives.get(i).map(|p| n(p.value)).unwrap_or_default();
    [
        pill("Def", &n(r.dodge)),
        pill("Soc", &n(r.social)),
        pill("Men", &n(r.mental)),
        pill(
            "Abs",
            &format!("{}/{}/{}", n(r.soak.0), n(r.soak.1), n(r.soak.2)),
        ),
        pill("Ini", &escape(&r.initiative)),
        pill("Percep", &passive(0)),
        pill("Furt", &passive(3)),
        pill("Cent", &n(r.spark)),
    ]
    .concat()
}

/// O card de uma ficha da faixa do grupo.
fn character_html(
    c: &centelha_supabase::ShieldCharacter,
    r: Option<&GroupSummary>,
    names: &HashMap<String, String>,
    images: &HashMap<String, String>,
    base: &str,
) -> String {
    // sem o encontro aberto, a Vida e a Energia são as da ficha
    let hp = r.map(|r| r.hp);
    let energy = r.map(|r| r.energy);
    let t = tier_of(hp, hp);
    let pct = hp
        .filter(|m| truthy(Some(*m)))
        // `Math.round((pvAt / pvMax) * 100)` com as duas iguais: 100, ou NaN no infinito
        .map(|m| if m.is_finite() { 100.0 } else { f64::NAN });
    let name = c.name.as_deref().unwrap_or_default();
    let image = c
        .image_path
        .as_ref()
        .and_then(|p| images.get(p))
        .map(String::as_str);
    let concept = c.concept.as_deref().unwrap_or_default();
    let owner = c
        .owner_id
        .as_ref()
        .and_then(|o| names.get(o))
        .map(String::as_str)
        .unwrap_or_default();
    let dot = if !concept.is_empty() && !owner.is_empty() {
        " · "
    } else {
        ""
    };
    let energy_bar = if truthy(energy) {
        let (en, max) = (energy.unwrap_or(0.0), energy.unwrap_or(0.0));
        format!(
            "<div class=\"pj-linha\"><div class=\"hpbar mini enbar\" title=\"Energia\"><div class=\"hpbar-fill\" style=\"width:{}%\"></div><span class=\"hpbar-txt\">En {}<span class=\"hp-sep\">/</span>{}</span></div></div>",
            js_number_text(((en / max) * 100.0).clamp(0.0, 100.0)),
            js_number_text(en),
            js_number_text(max)
        )
    } else {
        String::new()
    };
    format!(
        "<div class=\"pj {}\">\n        <span class=\"pj-av\">{}</span>\n        <div class=\"pj-topo\">\n          <a class=\"pj-nome\" href=\"{}\">{}</a>\n          <span class=\"pj-sub\">{}{dot}{}</span>\n        </div>\n        <div class=\"pj-barras\">\n          <div class=\"pj-linha\">{}</div>\n          {energy_bar}\n        </div>\n        <div class=\"pj-nums pilha\">{}</div>\n        \n      </div>",
        t.class,
        avatar_wound_html(name, image, "av-g", pct),
        sheet_href(base, &c.id),
        escape(if name.is_empty() {
            SHIELD_CHARACTER_DEFAULT_NAME
        } else {
            name
        }),
        escape(concept),
        escape(owner),
        hp_bar_html(hp, hp, &format!("pj-{}", c.id), "mini"),
        numbers_html(r),
    )
}

fn empty_html(text: &str) -> String {
    format!("<p class=\"vazio\">{}</p>", escape(text))
}

fn error_html(text: &str) -> String {
    format!("<p class=\"erro\">{}</p>", escape(text))
}

/// A faixa do grupo. `summaries`: o resumo de cada ficha pelo `id` (o que o pacote da ficha resumida não deu fica
/// "em branco").
#[must_use]
pub fn group_html(
    read: &ShieldGroupRead,
    summaries: &HashMap<String, GroupSummary>,
    base: &str,
) -> String {
    match read {
        ShieldGroupRead::Failed(m) => error_html(m),
        ShieldGroupRead::Empty => empty_html(NO_CHARACTERS_TEXT),
        ShieldGroupRead::Characters {
            characters,
            names,
            images,
        } => characters
            .iter()
            .map(|c| character_html(c, summaries.get(&c.id), names, images, base))
            .collect(),
    }
}

// ------------------------------------------------------------ o que os jogadores veem

/// As três linhas do resumo (`pintarRevelacao`).
#[must_use]
pub fn reveal_summary_html(r: &Reveal) -> String {
    let life = if r.is("vidaInimigo", "numero") {
        "a Vida em número"
    } else if r.is("vidaInimigo", "estado") {
        "só o estado da Vida"
    } else {
        "nada da Vida, só a cor do retrato"
    };
    let all = r.is("fichaColegas", "tudo");
    let sheet = if all {
        "a ficha inteira um do outro"
    } else if r.is("fichaColegas", "nada") {
        "nada da ficha um do outro"
    } else {
        "só o físico um do outro"
    };
    let together: Vec<&str> = if all {
        Vec::new()
    } else {
        [
            (r.not_false("vidaColegas"), "Vida"),
            (r.on("statusColegas"), "Status"),
            (r.on("energiaColegas"), "Energia"),
        ]
        .into_iter()
        .filter_map(|(on, w)| on.then_some(w))
        .collect()
    };
    let stats = if r.on("statsInimigo") {
        " e <strong>os números de ataque e defesa</strong>"
    } else {
        ", <strong>sem os números</strong>"
    };
    let conditions = if r.on("condInimigo") {
        ""
    } else {
        ", <strong>sem as condições</strong>"
    };
    let more = if !together.is_empty() {
        format!(
            ", mais <strong>{}</strong>",
            together.join("</strong>, <strong>")
        )
    } else if all {
        String::new()
    } else {
        ", e mais nada".to_owned()
    };
    format!(
        "<ul class=\"rev-lista\">\n        <li title=\"Vale para criaturas e NPCs no rastreador. Um inimigo pode fugir da regra pelo selo 👁 no card dele.\">\n          <span class=\"rl-i\">☠</span> Dos inimigos: <strong>{life}</strong>{stats}{conditions}.</li>\n        <li title=\"A ficha de cada jogador é dele; isto decide quanto dela os companheiros alcançam na aba Grupo.\">\n          <span class=\"rl-i\">☗</span> Entre os personagens: <strong>{sheet}</strong>{more}.</li>\n        <li class=\"muted\" title=\"Criaturas, mapas, handouts, compêndio e notas têm interruptor próprio na aba de cada um. O painel mostra o placar.\">\n          <span class=\"rl-i\">◈</span> Criaturas, mapas e handouts: cada um se libera na aba dele.</li>\n      </ul>"
    )
}

/// Uma opção do painel: o valor, o título, a dica e a amostra.
struct Option_ {
    value: &'static str,
    title: &'static str,
    tip: &'static str,
}

const ENEMY_OPTIONS: [Option_; 3] = [
    Option_ {
        value: "numero",
        title: "Barra e número",
        tip: "O grupo acompanha a Vida como acompanha a própria.",
    },
    Option_ {
        value: "estado",
        title: "Só a palavra",
        tip: "Eles sabem que está mal, não quanto falta. Sem barra: barra é régua.",
    },
    Option_ {
        value: "nada",
        title: "Só a cor do retrato",
        tip: "Nada escrito. O rosto escurece de âmbar a vermelho abaixo da metade.",
    },
];

const SHEET_OPTIONS: [Option_; 3] = [
    Option_ {
        value: "nada",
        title: "Só quem é",
        tip: "Retrato, nome, conceito e o jogador por trás. Nenhum número.",
    },
    Option_ {
        value: "fisico",
        title: "Mais o que se vê na pessoa",
        tip: "Força, Destreza, Vigor, Aparência e raça: o que dois dias de estrada ensinam.",
    },
    Option_ {
        value: "tudo",
        title: "A ficha inteira",
        tip: "Habilidades, Centelha, Virtudes, Artes, defesas. Mesa de peito aberto.",
    },
];

/// A amostra de cada opção da Vida do inimigo: a barra, a palavra e o retrato tingido.
fn enemy_sample(value: &str) -> String {
    match value {
        "numero" => hp_bar_html(Some(17.0), Some(26.0), "amostra-n", "mini"),
        "estado" => state_chip_html(65.0),
        _ => avatar_wound_html("Grald", None, "av-p", Some(22.0)),
    }
}

/// `opcoesHTML(nome, ops, atual)`.
fn options_html(name: &str, options: &[Option_], current: Option<&str>, samples: bool) -> String {
    let items: String = options
        .iter()
        .map(|o| {
            let checked = if current == Some(o.value) {
                " checked"
            } else {
                ""
            };
            let sample = if samples {
                format!(
                    "<span class=\"rev-op-am\" aria-hidden=\"true\">{}</span>",
                    enemy_sample(o.value)
                )
            } else {
                String::new()
            };
            format!(
                "<label class=\"rev-op\" title=\"{tip}\">\n    <input type=\"radio\" name=\"{name}\" value=\"{value}\"{checked} />\n    <span class=\"rev-op-corpo\">\n      <span class=\"rev-op-t\">{}</span>\n      <span class=\"rev-op-d\">{tip}</span>\n    </span>\n    {sample}\n  </label>",
                o.title,
                tip = escape(o.tip),
                name = escape(name),
                value = escape(o.value),
            )
        })
        .collect();
    format!("<div class=\"rev-ops\">{items}</div>")
}

/// O painel aberto: o que cada opção e cada caixa mostra, e o que a mesa tinha nas três caixas que "a ficha
/// inteira" trava (a intenção guardada, que volta quando o nível desce e é o que se grava com ela).
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "as caixas do painel e a intenção guardada das três que travam"
)]
pub struct Panel {
    /// A opção marcada da Vida do inimigo (nenhuma, se a mesa tem um valor fora das três).
    pub enemy_life: Option<String>,
    /// A opção marcada da ficha.
    pub sheet_level: Option<String>,
    pub stats: bool,
    pub conditions: bool,
    pub status: bool,
    pub life: bool,
    pub energy: bool,
    kept_status: bool,
    kept_life: bool,
    kept_energy: bool,
}

impl Panel {
    /// O painel como a mesa está (`abrirRevelacao`), já com a trava aplicada.
    #[must_use]
    pub fn open(r: &Reveal) -> Self {
        let pick = |options: &[Option_], v: &str| {
            options.iter().any(|o| o.value == v).then(|| v.to_owned())
        };
        let mut p = Panel {
            enemy_life: r.level("vidaInimigo").and_then(|v| pick(&ENEMY_OPTIONS, v)),
            sheet_level: pick(&SHEET_OPTIONS, &r.level_or("fichaColegas", "fisico")),
            stats: r.on("statsInimigo"),
            conditions: r.on("condInimigo"),
            status: r.on("statusColegas"),
            life: r.not_false("vidaColegas"),
            energy: r.on("energiaColegas"),
            kept_status: r.on("statusColegas"),
            kept_life: r.not_false("vidaColegas"),
            kept_energy: r.on("energiaColegas"),
        };
        p.lock();
        p
    }

    /// O HTML das opções da Vida do inimigo, com as amostras.
    #[must_use]
    pub fn enemies_html(&self) -> String {
        options_html(
            ids::ENEMY_RADIO,
            &ENEMY_OPTIONS,
            self.enemy_life.as_deref(),
            true,
        )
    }

    /// O HTML das opções da ficha.
    #[must_use]
    pub fn sheets_html(&self) -> String {
        options_html(
            ids::SHEET_RADIO,
            &SHEET_OPTIONS,
            self.sheet_level.as_deref(),
            false,
        )
    }

    /// "A ficha inteira" está marcada: as três caixas ficam travadas e marcadas.
    #[must_use]
    pub fn locked(&self) -> bool {
        self.sheet_level.as_deref() == Some("tudo")
    }

    /// `travar()`.
    fn lock(&mut self) {
        let all = self.locked();
        self.status = all || self.kept_status;
        self.life = all || self.kept_life;
        self.energy = all || self.kept_energy;
    }

    /// Uma opção escolhida (`name` é o do grupo de opções).
    pub fn choose(&mut self, name: &str, value: &str) {
        match name {
            ids::ENEMY_RADIO => self.enemy_life = Some(value.to_owned()),
            ids::SHEET_RADIO => {
                self.sheet_level = Some(value.to_owned());
                self.lock();
            }
            _ => {}
        }
    }

    /// Uma caixa marcada ou desmarcada (pelo `id`). As três da ficha guardam a intenção.
    pub fn mark(&mut self, id: &str, on: bool) {
        match id {
            ids::STATS => self.stats = on,
            ids::CONDITIONS => self.conditions = on,
            ids::STATUS => {
                self.status = on;
                self.kept_status = on;
            }
            ids::LIFE => {
                self.life = on;
                self.kept_life = on;
            }
            ids::ENERGY => {
                self.energy = on;
                self.kept_energy = on;
            }
            _ => {}
        }
    }

    /// As caixas: `(id, marcada, travada)`.
    #[must_use]
    pub fn boxes(&self) -> [(&'static str, bool, bool); 5] {
        let locked = self.locked();
        [
            (ids::STATS, self.stats, false),
            (ids::CONDITIONS, self.conditions, false),
            (ids::STATUS, self.status, locked),
            (ids::LIFE, self.life, locked),
            (ids::ENERGY, self.energy, locked),
        ]
    }

    /// O que "Salvar" grava: com a ficha inteira, a intenção guardada das três caixas.
    #[must_use]
    pub fn form(&self) -> RevealForm {
        let level = self
            .sheet_level
            .clone()
            .unwrap_or_else(|| "fisico".to_owned());
        let all = level == "tudo";
        RevealForm {
            enemy_life: self
                .enemy_life
                .clone()
                .unwrap_or_else(|| "estado".to_owned()),
            enemy_stats: self.stats,
            enemy_conditions: self.conditions,
            status: if all { self.kept_status } else { self.status },
            life: if all { self.kept_life } else { self.life },
            energy: if all { self.kept_energy } else { self.energy },
            sheet_level: level,
        }
    }
}

/// `linhaConta`: uma linha do placar.
fn count_html(
    label: &str,
    count: Option<Released>,
    tab: &str,
    base: &str,
    table_id: &str,
    tip: &str,
) -> String {
    let Some(Released { total, open }) = count else {
        return String::new();
    };
    let class = if total == 0 {
        "z"
    } else if open == total {
        "tudo"
    } else if open > 0 {
        "parte"
    } else {
        "nada"
    };
    format!(
        "<a class=\"rev-conta {class}\" href=\"{}\" title=\"{}\">\n    <span class=\"rc-n\">{open}<span class=\"rc-de\">/{total}</span></span>\n    <span class=\"rc-r\">{}</span>\n  </a>",
        tab_href(base, tab, table_id),
        escape(tip),
        escape(label)
    )
}

/// O texto do placar enquanto as contagens não chegam.
pub const COUNTING_HTML: &str = "<span class=\"muted\">contando…</span>";

/// O placar: o que está aberto em cada aba; as leituras que falharam somem.
#[must_use]
pub fn released_html(c: &ReleasedRead, base: &str, table_id: &str) -> String {
    let lines = [
        count_html(
            "criaturas",
            c.creatures,
            "mesa/criaturas",
            base,
            table_id,
            "Criaturas liberadas para o grupo. As outras nem aparecem na aba deles.",
        ),
        count_html(
            "mapas",
            c.maps,
            "mesa/mapas",
            base,
            table_id,
            "Mapas liberados. Os pinos têm liberação própria, dentro do mapa.",
        ),
        count_html(
            "handouts",
            c.files,
            "mesa/arquivos",
            base,
            table_id,
            "Arquivos liberados para todos. Um handout também pode ir para um jogador só.",
        ),
        count_html(
            "compêndio",
            c.gm_compendium,
            "mesa/compendio",
            base,
            table_id,
            "Entradas do compêndio (NPCs, lugares, facções) visíveis para o grupo.",
        ),
        count_html(
            "notas",
            c.notes,
            "mesa/diario",
            base,
            table_id,
            "Notas do Diário compartilhadas.",
        ),
        count_html(
            "sessões",
            c.sessions,
            "mesa/diario",
            base,
            table_id,
            "Resumos de sessão publicados.",
        ),
    ]
    .concat();
    if lines.is_empty() {
        "<span class=\"muted\">nada para contar ainda</span>".to_owned()
    } else {
        lines
    }
}

// ------------------------------------------------------------ ganchos e notas

/// Os ganchos e a próxima cena.
#[must_use]
pub fn hooks_html(read: &HooksRead) -> String {
    match read {
        HooksRead::OldDatabase => empty_html(HOOKS_OLD_DATABASE_TEXT),
        HooksRead::Failed(m) => error_html(m),
        HooksRead::Hooks { next, hooks } => {
            if next.is_none() && hooks.is_empty() {
                return empty_html(NO_HOOKS_TEXT);
            }
            let next = next.as_ref().map_or_else(String::new, |s| {
                let title = s
                    .title
                    .as_ref()
                    .map_or_else(String::new, |t| format!(" · {}", escape(t)));
                format!(
                    "<div class=\"gancho\"><span>▸</span><div><div class=\"g-t\">Da sessão {}{title}</div>\n        <div class=\"g-r\">{}</div></div></div>",
                    escape(&s.number),
                    escape(&s.hooks)
                )
            });
            let items: String = hooks
                .iter()
                .map(|g| {
                    let hidden = if g.hidden {
                        " <span class=\"muted\" title=\"Só o mestre vê\">·oculto</span>"
                    } else {
                        ""
                    };
                    let summary = g.summary.as_ref().map_or_else(String::new, |r| {
                        format!("<div class=\"g-r\">{}</div>", escape(r))
                    });
                    format!(
                        "<div class=\"gancho\"><span>▸</span><div>\n      <div class=\"g-t\">{}{hidden}</div>\n      {summary}</div></div>",
                        escape(&g.name)
                    )
                })
                .collect();
            format!("<div class=\"gancho-lista\">{next}{items}</div>")
        }
    }
}

/// As notas rápidas.
#[must_use]
pub fn notes_html(read: &QuickNotesRead) -> String {
    match read {
        QuickNotesRead::Failed(m) => error_html(m),
        QuickNotesRead::Notes(list) if list.is_empty() => empty_html(NO_NOTES_TEXT),
        QuickNotesRead::Notes(list) => {
            let cards: String = list
                .iter()
                .map(|n| {
                    let hidden = if n.hidden {
                        " <span class=\"muted\">·oculta</span>"
                    } else {
                        ""
                    };
                    format!(
                        "<div class=\"nota-mini-card\">\n      <h4>{}{hidden}</h4>\n      <p>{}</p>\n    </div>",
                        escape(&n.title),
                        escape(&n.body)
                    )
                })
                .collect();
            format!("<div class=\"nota-lista\">{cards}</div>")
        }
    }
}

// ------------------------------------------------------------ a ordem das coisas

/// O resumo de cada ficha pelo pacote da ficha resumida (vazio se ele não carregar).
pub async fn summaries(page: &impl Page, read: &ShieldGroupRead) -> HashMap<String, GroupSummary> {
    if !matches!(read, ShieldGroupRead::Characters { .. }) {
        return HashMap::new();
    }
    match page.sheet_summaries(&read.sheets_json()).await {
        Some(json) => parse_summaries(&json)
            .into_iter()
            .map(|(id, r)| (id, r.group))
            .collect(),
        None => HashMap::new(),
    }
}

fn to_login(page: &impl Page, base: &str) {
    page.replace(&login_url(base, &page.here()));
}

/// O que uma leitura vira na caixa dela: sem sessão, a página vai para a entrada (e a caixa fica como está).
fn remote_html<T>(
    page: &impl Page,
    base: &str,
    r: Remote<T>,
    html: impl FnOnce(T) -> String,
) -> Option<String> {
    match r {
        Remote::Ready(v) => Some(html(v)),
        Remote::NoSession => {
            to_login(page, base);
            None
        }
        Remote::Unreachable => Some(error_html(UNREACHABLE_TEXT)),
    }
}

/// Abre o Escudo depois do cabeçalho: os atalhos, o resumo do que os jogadores veem (de `reveal`, o
/// `mesas.revelar` da mesa aberta), o grupo, os ganchos e as notas (uma leitura depois da outra; o site atual as
/// pedia juntas).
pub async fn open(
    page: &impl Page,
    api: &impl ShieldApi,
    base: &str,
    ctx: &ShieldContext,
    reveal: &Value,
) {
    for (id, tab) in LINKS {
        page.href(id, &tab_href(base, tab, &ctx.table_id));
    }
    page.html(
        ids::SUMMARY,
        &reveal_summary_html(&Reveal::of_table(reveal)),
    );
    let group = api.group(ctx).await;
    let group = match group {
        Remote::Ready(read) => {
            let s = summaries(page, &read).await;
            Some(group_html(&read, &s, base))
        }
        other => remote_html(page, base, other, |_: ShieldGroupRead| String::new()),
    };
    if let Some(h) = group {
        page.html(ids::GROUP, &h);
    }
    if let Some(h) = remote_html(page, base, api.hooks(ctx).await, |r| hooks_html(&r)) {
        page.html(ids::HOOKS, &h);
    }
    if let Some(h) = remote_html(page, base, api.quick_notes(ctx).await, |r| notes_html(&r)) {
        page.html(ids::NOTES, &h);
    }
}

/// "Ajustar": o painel com o que a mesa tem, aberto; o placar chega depois. Devolve o painel, que a página guarda
/// para os cliques.
pub async fn open_panel(
    page: &impl Page,
    api: &impl ShieldApi,
    base: &str,
    ctx: &ShieldContext,
    reveal: &Value,
    on_open: impl FnOnce(Panel),
) {
    let panel = Panel::open(&Reveal::of_table(reveal));
    page.html(ids::ENEMIES, &panel.enemies_html());
    page.html(ids::SHEETS, &panel.sheets_html());
    page.panel(&panel);
    page.html(ids::RELEASED, COUNTING_HTML);
    page.panel_open(true);
    on_open(panel);
    let counts = match api.released(ctx).await {
        Remote::Ready(c) => c,
        Remote::NoSession => {
            to_login(page, base);
            return;
        }
        Remote::Unreachable => ReleasedRead {
            creatures: None,
            maps: None,
            files: None,
            gm_compendium: None,
            notes: None,
            sessions: None,
        },
    };
    page.html(ids::RELEASED, &released_html(&counts, base, &ctx.table_id));
}

/// "Salvar": fecha o painel e grava. Deu certo: o resumo se redesenha e volta o `revelar` novo, que a página
/// guarda para a próxima abertura. Não deu: o erro, e a mesa fica como estava.
pub async fn save(
    page: &impl Page,
    api: &impl ShieldApi,
    base: &str,
    ctx: &ShieldContext,
    panel: &Panel,
) -> Option<Value> {
    let new = panel.form().value();
    page.panel_open(false);
    match api.save_reveal(ctx, &new).await {
        Remote::Ready(Ok(())) => {
            page.html(ids::SUMMARY, &reveal_summary_html(&Reveal::of_table(&new)));
            Some(new)
        }
        Remote::Ready(Err(text)) => {
            page.error(&text);
            None
        }
        Remote::NoSession => {
            to_login(page, base);
            None
        }
        Remote::Unreachable => {
            page.error(UNREACHABLE_TEXT);
            None
        }
    }
}
