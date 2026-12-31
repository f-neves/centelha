//! A página da ficha interativa (`ficha/`), fatia 1: a casca, as duas folhas,
//! a barra de XP, o Perfil e guardar.
//!
//! Port de `src/pages/ficha.astro`, `src/components/FichaSkeleton.astro` e
//! `src/components/MolduraFicha.astro` do site atual. O gerador escreve o
//! esqueleto inteiro (os títulos e os lugares vazios de cada seção, como o
//! site atual sem script) e os catálogos que a ficha usa, cada um num
//! `<script type="application/json">`; a ilha (`crate::sheet_editor`) monta as
//! tabelas do motor a partir deles e cuida da barra de XP, do Perfil, de
//! Exportar, Importar, Resetar e de guardar. As bolinhas e o resto das seções
//! entram nas próximas fatias.

use std::fmt::Write as _;
use std::path::Path;

use leptos::prelude::*;

use centelha_data::StrainRules;
use centelha_data::craft::{CraftCircumstance, CraftData};

use super::SiteError;
use super::nav;
use super::refs::{IslandPiece, IslandText};
use super::roller::RollerPanel;
use crate::roller::DiceRoller;
use crate::shapes::Shapes;
use crate::sheet_editor::SheetEditor;
use leptos::serde_json::Value as Json;

/// Os catálogos que a ilha lê: o `id` do `<script>` e o arquivo de
/// `content/data/`.
pub const DATA_FILES: [(&str, &str); 15] = [
    ("ficha-regras", "regras.json"),
    ("ficha-racas", "racas.json"),
    ("ficha-armas", "armas.json"),
    ("ficha-armaduras", "armaduras.json"),
    ("ficha-escudos", "escudos.json"),
    // os itens extras que mudam a arma (o atlatl), para o "No tempo" do Combate
    ("ficha-armas-extras", "armas-extras.json"),
    ("ficha-atributos", "atributos.json"),
    ("ficha-habilidades", "habilidades.json"),
    ("ficha-secundarias", "habilidades-secundarias.json"),
    ("ficha-virtudes", "virtudes.json"),
    ("ficha-antecedentes", "antecedentes.json"),
    ("ficha-tecnicas", "tecnicas.json"),
    ("ficha-artes", "artes.json"),
    ("ficha-efeitos", "efeitos.json"),
    ("ficha-oficio", "oficio.json"),
];

/// O texto de cada catálogo, pronto para ir dentro de um `<script>` (`</`
/// vira `<\/`, que o JSON lê igual). As regras vão **enxutas**: só o que a ilha
/// da ficha lê, que é o `SheetRules` lido do `regras.json` e serializado (a ilha
/// o lê de volta com `parse_sheet_rules`). Não há uma segunda lista de campos:
/// o próprio tipo diz o que entra.
pub fn load_data(content_dir: &Path) -> Result<Vec<(&'static str, String)>, SiteError> {
    DATA_FILES
        .iter()
        .map(|(id, file)| {
            let path = content_dir.join("data").join(file);
            let text = std::fs::read_to_string(&path).map_err(super::io_error(&path))?;
            let text = if *id == RULES_ID {
                centelha_data::sheet_rules_json(&centelha_data::parse_sheet_rules(&text)?).map_err(
                    |e| {
                        SiteError::Data(centelha_data::DataError::Json {
                            file: Some("regras.json".to_owned()),
                            path: String::new(),
                            reason: format!("o JSON enxuto das regras não se escreveu: {e}"),
                        })
                    },
                )?
            } else {
                text
            };
            Ok((*id, text.replace("</", "<\\/")))
        })
        .collect()
}

/// O `id` do bloco das regras.
const RULES_ID: &str = "ficha-regras";

/// O texto que a ilha da ficha escreve nas raízes de fora de bloco do
/// `<main>`, para a marcação de referências gastar os ids na posição certa e
/// dizer à ilha o que marcar (`refs::IslandText`; a ilha lê o `data-refs` em
/// `sheet_editor::browser::marks`). É o texto da ficha vazia, como o site
/// atual o encontra no ocioso:
/// - os vitais (`update_vitals`): os quatro rótulos;
/// - o detalhe de XP (`render_xp`): as cinco parcelas fixas (as outras só
///   aparecem com XP gasto nelas);
/// - os nomes dos Atributos, de Centelha, das Virtudes, da Vontade e da
///   Aparência, das Habilidades primárias e das Secundárias do catálogo (as
///   livres são campo de texto);
/// - a "Absorção" da nota da Absorção combinada (só aparece com armadura
///   vestida: a ficha vazia não tem a marca, a cheia tem, como no site atual);
/// - os cabeçalhos das tabelas de força, cada um no seu `th`.
///
/// O que a ilha escreve e o que está aqui têm de bater: a P2 confere as
/// marcas da ficha vazia com as do site atual, uma a uma.
pub fn island_texts(data: &[(&str, String)]) -> Vec<IslandText> {
    let names = |id, groups, sorted, keep: &dyn Fn(&Json) -> bool| {
        catalog_names(data, id, groups, sorted, keep)
    };
    let all = |_: &Json| true;
    // As primárias: o catálogo sem as marcadas `secundaria` (como a ilha).
    let primary = |h: &Json| {
        h.get("secundaria")
            .is_none_or(|v| v.is_null() || *v == Json::Bool(false))
    };
    let page = |texts: Vec<String>| -> Vec<IslandPiece> {
        texts
            .into_iter()
            .map(|text| IslandPiece {
                text,
                own_block: false,
            })
            .collect()
    };
    let words = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let mut power = vec!["Centelha".to_owned()];
    power.extend(names("ficha-virtudes", &[], false, &all));
    power.extend(words(&["Vontade", "Aparência"]));
    let root = |root: &str, pieces: Vec<IslandPiece>| IslandText {
        root: root.to_owned(),
        pieces,
    };
    vec![
        root("fvitais", page(words(&["PV", "Def", "En", "Mana"]))),
        root(
            "xpBreak",
            page(vec![
                "Atrib 0 \u{b7} Habilidades 0 \u{b7} Virtudes 0 \u{b7} Vontade 0 \u{b7} Aparência 0"
                    .to_owned(),
            ]),
        ),
        root(
            "attrs",
            page(names(
                "ficha-atributos",
                &["fisico", "social", "mental"],
                false,
                &all,
            )),
        ),
        root("power", page(power)),
        root(
            "skills",
            page(names(
                "ficha-habilidades",
                &["combate", "fisica", "social", "saber", "tecnica"],
                true,
                &primary,
            )),
        ),
        root(
            "secondary",
            page(names(
                "ficha-secundarias",
                &[
                    "corpo",
                    "sociais",
                    "conhecimento",
                    "oficio",
                    "expressao",
                    "subterfugio",
                    "interior",
                ],
                true,
                &all,
            )),
        ),
        // A nota da Absorção combinada (`render_absorption`): na ficha vazia é
        // "Nada vestido.", e com armadura vestida leva "Absorção". A nota é um
        // `<p>`, bloco próprio (o `soak` já foi gasto na grade de Técnicas).
        root(
            "eq-absorcao",
            vec![IslandPiece {
                text: "Absorção".to_owned(),
                own_block: true,
            }],
        ),
        root(
            "forca-arremesso",
            ["Peso", "Alcance", "Peso", "Velocidade"]
                .iter()
                .map(|t| IslandPiece {
                    text: (*t).to_owned(),
                    own_block: true,
                })
                .collect(),
        ),
    ]
}

/// Os nomes de um catálogo de `data`, na ordem em que a ilha os desenha:
/// grupo a grupo, na ordem de `groups` (sem grupos, a ordem do arquivo), e
/// dentro do grupo na ordem do arquivo ou, com `sorted`, na ordem da ilha
/// (`crate::sort::sort_names`, a mesma função). A ordem importa: um nome
/// pode gastar o id que o seguinte usaria (Bloqueio gasta `defesa` antes de
/// Esquiva).
fn catalog_names(
    data: &[(&str, String)],
    id: &str,
    groups: &[&str],
    sorted: bool,
    keep: &dyn Fn(&Json) -> bool,
) -> Vec<String> {
    let list: Vec<Json> = data
        .iter()
        .find(|(k, _)| *k == id)
        .and_then(|(_, text)| leptos::serde_json::from_str::<Json>(text).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let items: Vec<(String, String)> = list
        .iter()
        .filter(|x| keep(x))
        .filter_map(|x| {
            let key = x.get("id")?.as_str()?;
            let name = x.get("nome").and_then(Json::as_str).unwrap_or(key);
            let group = x.get("grupo").and_then(Json::as_str).unwrap_or("");
            Some((group.to_owned(), name.to_owned()))
        })
        .collect();
    if groups.is_empty() {
        return items.into_iter().map(|(_, n)| n).collect();
    }
    groups
        .iter()
        .flat_map(|g| {
            let mut list: Vec<String> = items
                .iter()
                .filter(|(group, _)| group == g)
                .map(|(_, n)| n.clone())
                .collect();
            if sorted {
                crate::sort::sort_names(&mut list, String::as_str);
            }
            list
        })
        .collect()
}

/// As Proezas e as Técnicas da ficha (`renderCaminhos`), na ficha nova:
/// um grupo por Atributo (a ordem do arquivo), as Proezas em três colunas
/// (a ordem do `caminhos.json`, só as que têm Técnica), cada uma recolhida,
/// com as Técnicas por nível em pílulas e o texto embaixo.
///
/// O site atual escreve isto no navegador; aqui o gerador escreve, para o
/// texto passar pela marcação de referências da página (o cartão dos termos,
/// como o auto-link do site atual), e a ilha só troca o estado das pílulas.
/// O estado escrito é o da ficha nova (`technique_status` sem nada
/// comprado e Centelha 0), o mesmo que a ilha mostra ao abrir sem ficha.
///
/// Os nomes dos traços, que vêm antes no `<main>`, gastam no "uma vez por
/// bloco" os termos que aparecem neles (Vigor, Defesa...): a marcação recebe
/// esse texto em `island_texts`, e aqui ficam as 44 marcas do site atual.
pub fn techniques_html(
    content_dir: &Path,
    rules: &centelha_data::Rules,
) -> Result<String, SiteError> {
    let techniques = centelha_data::load_techniques(content_dir)?;
    let paths = centelha_data::load_paths(content_dir)?;
    let attributes = centelha_data::load_attributes(content_dir)?;
    let fresh = leptos::serde_json::json!({});
    let name_of = |id: &str| -> String {
        techniques
            .iter()
            .find(|t| t.id == id)
            .map_or(id, |t| t.name.as_str())
            .to_owned()
    };
    let card = |path: &centelha_data::paths::Path| {
        let mut list: Vec<&centelha_data::Technique> =
            techniques.iter().filter(|t| t.path == path.id).collect();
        list.sort_by(|a, b| a.level.total_cmp(&b.level));
        let rows: String = list
            .iter()
            .map(|t| {
                let st = centelha_engine::sheet::technique_status(&fresh, t);
                pill_row(t, &st, rules, &name_of)
            })
            .collect();
        format!(
            "<div class=\"cam\"><div class=\"cam-head\" data-camtog=\"{id}\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\"><span class=\"chev\">\u{25b8}</span><span class=\"cam-nm\">{name}</span></div><div class=\"cam-body\" style=\"display:none\">{rows}</div></div>",
            id = path.id,
            name = path.name
        )
    };
    let with_techniques: Vec<&centelha_data::paths::Path> = paths
        .iter()
        .filter(|p| techniques.iter().any(|t| t.path == p.id))
        .collect();
    let mut groups: Vec<(String, Vec<&centelha_data::paths::Path>)> = attributes
        .iter()
        .map(|a| {
            (
                a.name.clone(),
                with_techniques
                    .iter()
                    .copied()
                    .filter(|p| p.attribute == a.id)
                    .collect(),
            )
        })
        .collect();
    let loose: Vec<&centelha_data::paths::Path> = with_techniques
        .iter()
        .copied()
        .filter(|p| !attributes.iter().any(|a| a.id == p.attribute))
        .collect();
    if !loose.is_empty() {
        groups.push(("Outras".to_string(), loose));
    }
    Ok(groups
        .iter()
        .filter(|(_, ids)| !ids.is_empty())
        .fold(String::new(), |mut out, (name, ids)| {
            // `col3`: três fatias seguidas de ceil(n/3).
            let n = ids.len().div_ceil(3);
            let cols = ids
                .chunks(n.max(1))
                .chain(std::iter::repeat_n(&[][..], 3))
                .take(3)
                .fold(String::new(), |mut cols, c| {
                    let _ = write!(cols, "<div>{}</div>", c.iter().map(|p| card(p)).collect::<String>());
                    cols
                });
            let _ = write!(out, "<section class=\"camgrupo\"><h3>{name}</h3><div class=\"cols3\">{cols}</div></section>");
            out
        }))
}

/// A pílula de uma Técnica no estado dado (`renderCaminhos`): a classe, o
/// motivo do bloqueio no `title`, o cadeado e o custo. A ilha usa a mesma
/// função de texto (`pill_inner`) ao trocar o estado.
fn pill_row(
    t: &centelha_data::Technique,
    st: &centelha_engine::sheet::TechniqueStatus,
    rules: &centelha_data::Rules,
    name_of: &dyn Fn(&str) -> String,
) -> String {
    let (class, title) = crate::technique_pill::pill_state(st, t.level, name_of);
    let title = title.map_or_default(|t| format!(" title=\"{t}\""));
    let desc = if t.text.is_empty() {
        String::new()
    } else {
        format!(
            "<div class=\"tdesc\">{}</div>",
            super::techniques::bold(&t.text)
        )
    };
    format!(
        "<div class=\"techrow\"><span class=\"{class}\" data-tech=\"{id}\"{title} role=\"button\" tabindex=\"0\" aria-pressed=\"{pressed}\" aria-disabled=\"{disabled}\">{inner}</span>{desc}</div>",
        id = t.id,
        pressed = st.owned,
        disabled = !st.owned && !st.ok,
        inner = crate::technique_pill::pill_inner(
            &t.name,
            t.level,
            centelha_engine::character::feat_cost(rules, t.level),
            st
        )
    )
}

/// A moldura de uma folha (`MolduraFicha.astro`): a borda e a filigrana dos
/// quatro cantos.
fn frame(children: impl IntoView) -> impl IntoView {
    let corners = ["tl", "tr", "bl", "br"]
        .into_iter()
        .map(|c| {
            view! {
                <svg class=format!("corner {c}") viewBox="0 0 58 58" fill="none" stroke="currentColor" aria-hidden="true">
                    <path d="M2 22 C2 10 10 2 22 2" stroke-width="1.4" stroke-linecap="round"></path>
                    <path d="M7 26 C7 16 16 7 26 7" stroke-width=".8" stroke-linecap="round" opacity=".75"></path>
                    <path d="M22 2 c7 0 11 3 13 7 M2 22 c0 7 3 11 7 13" stroke-width=".8" stroke-linecap="round" opacity=".6"></path>
                    <circle cx="12" cy="12" r="2.6" stroke-width="1"></circle>
                    <circle cx="12" cy="12" r=".9" fill="currentColor" stroke="none"></circle>
                    <path d="M20 12 h6 M12 20 v6" stroke-width=".8" stroke-linecap="round" opacity=".7"></path>
                </svg>
            }
        })
        .collect_view();
    view! { <div class="sheet-frame">{corners}{children}</div> }
}

/// As seções da ficha no "Nesta página" (`crate::toc`), na ordem da página:
/// a âncora do `h2` e o título. O título é só o nome da seção, sem o `<small>`
/// nem o rótulo dos botões (no site atual a lista copia o `textContent` do
/// `h2` e leva "Expandir" e o "▾" grudados: diferença de propósito). As
/// âncoras levam `secao-` para não bater com os ids da ilha.
pub const SECTIONS: [(&str, &str); 12] = [
    ("secao-atributos", "Atributos"),
    ("secao-centelha", "Centelha, Virtudes & Vontade"),
    ("secao-derivados", "Derivados"),
    ("secao-habilidades", "Habilidades"),
    ("secao-secundarias", "Habilidades Secundárias"),
    ("secao-proezas", "Proezas & Técnicas"),
    ("secao-artes", "Arcano · Artes"),
    ("secao-antecedentes", "Antecedentes"),
    ("secao-equipamento", "Equipamento"),
    ("secao-mochila", "Mochila & Bagagem"),
    ("secao-peso", "Peso, Arremesso e Corrida"),
    ("secao-rolar", "Rolar"),
];

/// Um título de seção recolhível (`h2.barh-tog`).
fn section_title(sec: &'static str, id: &'static str, children: impl IntoView) -> impl IntoView {
    view! {
        <h2 class="barh barh-tog" id=id data-sec=sec><span class="sec-caret">"▾"</span> " " {children}</h2>
    }
}

/// O marcador do Desgaste (G024), com o teto e os dados de `acoes.desgaste`. Em `personagem/` (`hidden`) nasce
/// escondido, até o pacote da conta ler o degrau. Só marca: nenhuma jogada da ficha muda.
fn strain_box(rules: StrainRules, hidden: bool) -> impl IntoView {
    let degrees = (0..=rules.cap)
        .map(|n| {
            view! { <label><input type="radio" name="desgaste" value=n.to_string() checked={n == 0} autocomplete="off"/>{n.to_string()}</label> }
        })
        .collect_view();
    let text = format!(
        "−{}d6 por degrau em todas as jogadas, menos a Iniciativa.",
        rules.dice_per_step
    );
    view! {
        <fieldset class="panel desgaste no-gloss" id="desgaste" data-pagefind-ignore="" hidden=hidden>
            <legend>"Desgaste"</legend>
            {degrees}
            <p class="muted">{text}</p>
        </fieldset>
    }
}

/// A Vida que resta e as três marcas de dano, só em `personagem/` (ADR 0021, item 8). Nasce escondida: o pacote da conta a
/// mostra ao dono e ao Mestre da mesa, com o que o banco guarda. A máxima quem escreve é a ilha.
fn harm_box() -> AnyView {
    let button = |gesture: &'static str, name: &'static str, tip: &'static str| {
        view! { <button type="button" class="btn" data-gesto=gesture title=tip>{name}</button> }
            .into_any()
    };
    view! {
        <fieldset class="panel desgaste dano no-gloss" id="dano-ficha" data-pagefind-ignore="" hidden>
            <legend>"Vida"</legend>
            <p class="dano-agora" role="status">
                <strong data-dano="vida"></strong> " · " <span data-dano="estado"></span>
            </p>
            <p data-dano="marcas"></p>
            <label>"Pontos " <input type="number" min="1" max="100000" step="1" value="1" required autocomplete="off"/></label>
            <div class="dano-gestos">
                <span>"Dano"</span>
                {button("nao_letal", "Não letal", "Soma os pontos ao dano não letal")}
                {button("letal", "Letal", "Soma os pontos ao dano letal")}
                {button("agravado", "Agravado", "Soma os pontos ao dano agravado, que a cura comum não fecha")}
            </div>
            <div class="dano-gestos">
                <span>"Cura"</span>
                {button("curar", "Curar", "Fecha primeiro o não letal, depois o letal")}
                {button("curar_agravado", "Curar agravado", "Fecha só o agravado")}
            </div>
            <p class="muted" data-dano="limite"></p>
        </fieldset>
    }
    .into_any()
}

/// O bloco "Peças do ofício": as escolhas, com os nomes do `oficio.json`. Nasce escondido; a ilha o mostra a quem tem
/// algum ofício e escreve as peças. Nenhuma escolha vai para a ficha.
fn craft_box(d: &CraftData) -> AnyView {
    let option = |value: String, on: bool, text: String| {
        view! { <option value=value selected=on>{text}</option> }
    };
    let grades = d
        .grades
        .iter()
        .map(|g| option(g.step.to_string(), g.step == 0, g.name.clone()))
        .collect_view();
    let circumstances = |list: &[CraftCircumstance]| {
        list.iter()
            .map(|c| {
                let sign = if c.difficulty < 0.0 { '−' } else { '+' };
                option(
                    c.difficulty.to_string(),
                    c.difficulty == 0.0,
                    format!("{} ({sign}{})", c.name, c.difficulty.abs()),
                )
            })
            .collect_view()
    };
    view! {
        <details class="queda" id="oficio" data-pagefind-ignore="" hidden="">
            <summary>"Peças do ofício"</summary>
            <div class="oficio-escolhas" id="oficio-escolhas">
                <label>"Atributo " <select id="oficio-atributo" autocomplete="off"><option value="destreza" selected="">"Destreza (trabalho de mão)"</option><option value="inteligencia">"Inteligência (projeto e cálculo)"</option></select></label>
                <label>"Qualidade " <select id="oficio-grau" autocomplete="off">{grades}</select></label>
                <label>"Unidades " <input type="number" id="oficio-unidades" min="1" max="99" value="1" autocomplete="off"/></label>
                <label>"Oficina " <select id="oficio-oficina" autocomplete="off">{circumstances(&d.workshop)}</select></label>
                <label>"Material " <select id="oficio-material" autocomplete="off">{circumstances(&d.material)}</select></label>
            </div>
            <div id="oficio-corpo"></div>
            <details id="oficio-fora" hidden="">
                <summary>"Fora do alcance"</summary>
                <ul></ul>
            </details>
            <p class="muted">"Tempo de quem trabalha sozinho. O material precisa alcançar a qualidade pretendida."</p>
        </details>
    }
    .into_any()
}

/// `ficha/`.
#[component]
pub fn SheetPage(
    base: String,
    data: Vec<(&'static str, String)>,
    techniques: String,
    strain: StrainRules,
    craft: CraftData,
) -> impl IntoView {
    view! {
        <h1>"Ficha de Personagem"</h1>
        <SheetSkeleton base data techniques strain craft/>
    }
}

/// O esqueleto da ficha (`FichaSkeleton.astro`), de `ficha/` e de `personagem/`. `saved`: a ficha salva
/// (`personagem/`), com a aba História, os campos de identidade fora do Perfil (a página os escreve no
/// cabeçalho) e a descrição da raça escondida; `children` entra no fim da segunda folha, como o `<slot />`.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "desenho de página: o view! segue a ordem do HTML do site atual"
)]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
pub fn SheetSkeleton(
    base: String,
    data: Vec<(&'static str, String)>,
    techniques: String,
    strain: StrainRules,
    craft: CraftData,
    #[prop(optional)] saved: bool,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    // A História só tem painel na ficha salva: em `ficha/` o botão não teria
    // para onde levar (o site atual o desenha e o script das abas o tira).
    let history = saved.then_some(("historia", "História"));
    let tabs = [
        Some(("atrib", "Atrib")),
        Some(("perfil", "Perfil")),
        Some(("hab", "Hab")),
        Some(("proezas", "Proezas")),
        Some(("artes", "Artes")),
        Some(("antec", "Antec")),
        Some(("equip", "Equip")),
        Some(("mochila", "Mochila")),
        history,
        Some(("rolar", "Rolar")),
    ]
    .into_iter()
    .flatten()
    .enumerate()
    .map(|(i, (id, label))| {
        let selected = if i == 0 { "true" } else { "false" };
        view! { <button type="button" role="tab" data-ftab=id aria-selected=selected>{label}</button> }
    })
    .collect_view();
    let data = data
        .into_iter()
        .map(|(id, text)| view! { <script type="application/json" id=id inner_html=text></script> })
        .collect_view();
    let antecedentes = nav::url(&base, "regras/antecedentes");
    let first = view! {
        <div class="xpbar" id="painel">
            <div class="xp-nums">
                <label>"Orçamento " <input type="number" id="xpBudget" value="1500"/></label>
                <span class="big">"Gasto: " <b id="xpSpent">"0"</b></span>
                <span class="big">"Restam: " <b id="xpRem" class="rem ok">"1500"</b></span>
            </div>
            <span class="xp-btns">
                <button class="btn" id="f-export">"Exportar"</button>
                <button class="btn" id="f-import">"Importar"</button>
                <button class="btn" id="f-print" hidden=true>"Imprimir"</button>
                <button class="btn" id="f-link" hidden=true>"Link"</button>
                <button class="btn" id="f-reset">"Resetar"</button>
                <input type="file" id="f-file" accept="application/json,.json" hidden=true/>
            </span>
            <span class="breakdown" id="xpBreak"></span>
        </div>
        <div class="ftab" data-ftab="perfil">
            {(!saved).then(|| view! {
                <div class="idrow">
                    <label>"Nome" <input class="txt" data-id="nome" placeholder="Seu herói"/></label>
                    <label>"Conceito" <input class="txt" data-id="conceito"/></label>
                    <label>"Jogador" <input class="txt" data-id="jogador"/></label>
                    <label>"Raça" <select class="racasel" id="raca-sel"></select></label>
                </div>
            })}
            // na ficha salva a descrição da raça não entra (o site atual a esconde depois de montar)
            <div class="raca-info" id="raca-info" style=saved.then_some("display: none")></div>
        </div>
        // `on` já no gerador: é a aba em uso quando a ficha abre no celular
        // (a primeira da barra), e o modo de abas nasce antes da ilha.
        <div class="ftab on" data-ftab="atrib">
            <h2 class="barh" id="secao-atributos">"Atributos " <small>"(piso 1 · 5 + nível×5: 15/20/25/30/35)"</small></h2>
            <div class="cols3" id="attrs"></div>
        </div>
        <div class="ftab" data-ftab="perfil">
            <div class="cols2">
                <div>
                    <h2 class="barh" id="secao-centelha">"Centelha, Virtudes & Vontade"</h2>
                    <div id="power"></div>
                </div>
                <div>
                    <h2 class="barh" id="secao-derivados">
                        "Derivados " <small>"(calculados)"</small>
                        <button class="deriv-toggle" id="deriv-toggle" type="button">"Expandir"</button>
                    </h2>
                    {saved.then(harm_box)}
                    {strain_box(strain, saved)}
                    <div class="panel no-gloss" id="derived"></div>
                    <div class="panel no-gloss">
                        <div class="derv" id="cortejo"></div>
                        <details class="queda">
                            <summary>"Queda"</summary>
                            <div id="queda-corpo"></div>
                        </details>
                        {craft_box(&craft)}
                    </div>
                </div>
            </div>
        </div>
        <div class="ftab" data-ftab="hab">
            {section_title("skills", "secao-habilidades", view! {
                "Habilidades " <small>"(piso 0 · 4 + nível×2: 6/8/10/12/14/16 · especialidade 8 + nível×4: 12/16/20 · até [nível÷2] por Habilidade)"</small>
            })}
            <div class="sec-body" id="sec-skills"><div class="hgrupos" id="skills"></div></div>
            {section_title("secondary", "secao-secundarias", view! {
                <span class="so-desktop">"Habilidades "</span> "Secundárias " <small>"(metade da primária: 3/4/5/6/7/8 · esp. 6/8/10 · até [nível÷2])"</small>
            })}
            <div class="sec-body" id="sec-secondary"><div class="hgrupos" id="secondary"></div></div>
        </div>
        <div class="ftab" data-ftab="proezas">
            {section_title("tecnicas", "secao-proezas", view! { "Proezas & Técnicas " <small>"(custo em XP)"</small> })}
            <div class="sec-body" id="sec-tecnicas">
                <div class="cam-tools"><button class="btn" id="cam-all">"Expandir todos"</button></div>
                <div id="tecnicas" inner_html=techniques></div>
            </div>
        </div>
        <div class="ftab" data-ftab="artes">
            {section_title("artes", "secao-artes", view! {
                "Arcano · Artes " <small>"(10 + nível×5 · nível máximo: Centelha + 2, até 6)"</small>
            })}
            <div class="sec-body" id="sec-artes">
                <div class="cols3" id="artes"></div>
                <div class="ef-esp" id="efeitos-esp"></div>
            </div>
        </div>
        <div class="ftab" data-ftab="antec">
            {section_title("antecedentes", "secao-antecedentes", view! {
                "Antecedentes " <small>"(o que você tem no mundo · não custa XP)"</small>
            })}
            <div class="sec-body" id="sec-antecedentes">
                <p class="muted">
                    "O capital externo do personagem, do " <a href=antecedentes>"capítulo VII"</a>
                    ": dinheiro, gente, fama, um teto, um segredo. Os " <strong>"Únicos"</strong>
                    " têm um valor só; os " <strong>"Nomeados"</strong>
                    " você cria quantos quiser, e cada um leva o nome de quem ou do quê (três Reputações diferentes são três traços diferentes). Eles "
                    <strong>"sobem e caem na ficção"</strong> ", e o Mestre ajusta o nível; "
                    <strong>"não custam XP"</strong> "."
                </p>
                <div id="antecedentes"></div>
            </div>
        </div>
    };
    let second = view! {
        <div class="ftab" data-ftab="equip">
            <h2 class="barh" id="secao-equipamento">"Equipamento " <small>"(não custa XP · ajusta ataque, Defesa e Absorção)"</small></h2>
            <p class="equip-nota muted">
                "Cada arma traz " <strong>"guardada · mão hábil · mão inábil"</strong>
                ", e é isso que o Acerto e o Dano leem. Empunhar na hábil desequipa a arma que estava lá; uma arma de "
                <strong>"duas mãos"</strong> " desequipa as duas. Uma arma " <strong>"versátil"</strong>
                " sozinha é segura com as duas mãos e soma a " <strong>"Força em dobro"</strong>
                "; com escudo ou outra arma na outra mão, soma simples. Nas armaduras, o botão "
                <strong>"Vestir"</strong>
                " é o que faz a peça contar, e várias podem estar vestidas ao mesmo tempo. O "
                <strong>"✎ ajustar"</strong>
                " abre os números para quando o item for melhor ou pior que o do catálogo, e o quadro de imagem aceita uma foto sua (é preciso estar logado)."
            </p>
            <div class="eq-bloco-tit">"Armas do personagem " <small>"marque como cada uma está sendo empunhada"</small></div>
            <div id="eq-arsenal-add"></div>
            <div id="eq-arsenal" class="eq-pecas"></div>
            <div id="eq-conj-bloco" hidden=true>
                <div class="eq-bloco-tit">"Conjuntos de armas " <small>"só um fica em uso por vez"</small></div>
                <div id="eq-conjuntos"></div>
                <button class="btn" id="add-conjunto" type="button">"+ conjunto de armas"</button>
            </div>
            <div class="eq-bloco-tit">"Armaduras " <small>"vestidas destacadas · empilháveis"</small></div>
            <div class="eq-arm-grid">
                <div class="eq-arm-lado">
                    <div class="eq-abs" id="eq-absorcao"></div>
                    <div id="eq-armaduras-add"></div>
                </div>
                <div class="eq-arm-col">
                    <div id="eq-armaduras" class="eq-pecas"></div>
                </div>
            </div>
            <div class="panel" id="combate"></div>
        </div>
        <div class="ftab" data-ftab="mochila">
            <h2 class="barh" id="secao-mochila">"Mochila & Bagagem " <small>"(o que o personagem carrega · não custa XP)"</small></h2>
            <div class="equip-bolsas" id="eq-bolsas"></div>
        </div>
        <div class="ftab" data-ftab="rolar">
            <h2 class="barh" id="secao-peso">
                "Peso, Arremesso e Corrida "
                <small>"(o que se ergue, o quanto longe se joga e o quanto se anda com peso · não custa XP)"</small>
            </h2>
            <label>
                "Massa do corpo (kg) "
                <input id="corpo-massa" type="number" min="0.01" step="0.01" inputmode="decimal" aria-describedby="corpo-massa-nota"/>
            </label>
            <p class="muted" id="corpo-massa-nota"></p>
            <div class="panel" id="forca-arremesso"></div>
            <h2 class="barh" id="secao-rolar">"Rolar"</h2>
            <RollerPanel compact=true/>
        </div>
        {children.map(|c| c())}
    };
    view! {
        <div class="fdeck">
            <div id="fvitais" aria-label="Derivados vitais"></div>
            <nav class="ftab-bar" role="tablist" aria-label="Seções da ficha">{tabs}</nav>
        </div>
        {frame(first)}
        {frame(second)}
        <div class="fx-bar" data-pagefind-ignore="">
            <span id="fx-xp"></span>
            <button class="btn primary" id="fx-salvar" type="button" hidden=true>"Salvar"</button>
            <button class="btn" id="fx-mais" type="button" aria-expanded="false" aria-label="Mais ações">"⋯"</button>
        </div>
        <div class="eq-lb" id="eq-lightbox" hidden=true>
            <button class="eq-lb-fechar" type="button" aria-label="Fechar">"✕"</button>
            <figure>
                <img id="eq-lb-img" src="" alt=""/>
                <span id="eq-lb-arte" class="eq-arte" role="img" hidden=true></span>
                <figcaption id="eq-lb-cap" class="cinzel"></figcaption>
            </figure>
        </div>
        <Shapes/>
        {data}
        <SheetEditor/>
        <DiceRoller/>
    }
}
