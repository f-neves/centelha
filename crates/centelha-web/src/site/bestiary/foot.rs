//! O fim do card (fatia 3): o seletor de Forma, as outras formas, o rodapé e
//! os três cartões em `<template>` (Poderes, Habilidades, Informações).
//!
//! Port do fim do `BestaCard.astro` e do `FormaCriatura.astro` do site atual.
//! Sem a ilha, os botões ficam no HTML sem fazer nada (quem os liga é o
//! cartão flutuante, numa fatia seguinte), as outras formas saem com
//! `hidden` e o seletor mostra a forma padrão, como o site atual antes de o
//! script da página rodar. Os textos de regra vêm do `card_text` do motor; os
//! rótulos de tela, como na fonte.

use std::collections::HashMap;
use std::fmt::Write as _;

use centelha_data::{Art, Technique};
use centelha_engine::bestiary_card::CardTables;
use centelha_engine::card_text::{self, ClassMark, NaturalBase};
use leptos::prelude::*;
use leptos::serde_json::Value;

use super::{
    Attack, CardRest, ElementLine, Stat, attack_view, attributes_view, hp_note, objects, rest,
    stats, stats_view, text, truthy,
};

/// Os nomes que os cartões e as formas escrevem no lugar dos ids, e a base dos
/// links.
#[derive(Debug)]
pub struct Names {
    /// O nome de cada Arte.
    arts: HashMap<String, String>,
    /// O nome de cada Habilidade e Habilidade secundária.
    skills: HashMap<String, String>,
    /// O nome e o Caminho de cada Técnica.
    techniques: HashMap<String, (String, String)>,
    base: String,
}

impl Names {
    /// `skill_files`: o `habilidades.json` e o `habilidades-secundarias.json`.
    pub fn new(techniques: &[Technique], arts: &[Art], skill_files: &[Value], base: &str) -> Self {
        let skills = skill_files
            .iter()
            .filter_map(Value::as_array)
            .flatten()
            .map(|h| (text(h.get("id")), text(h.get("nome"))))
            .collect();
        Self {
            arts: arts
                .iter()
                .map(|a| (a.id.clone(), a.name.clone()))
                .collect(),
            skills,
            techniques: techniques
                .iter()
                .map(|t| (t.id.clone(), (t.name.clone(), t.path.clone())))
                .collect(),
            base: base.to_string(),
        }
    }
}

/// O corpo de um poder (`habilidadesEspeciais`): o texto com os campos, ou a
/// descrição.
#[derive(Debug, Clone)]
pub enum PowerBody {
    Fields(String, Vec<(String, String)>),
    Description(String),
}

/// Um poder (`habilidadesEspeciais`), com o `base` e a classe por extenso.
#[derive(Debug, Clone)]
pub struct Power {
    pub name: String,
    pub body: PowerBody,
    pub base: String,
    pub class: ClassMark,
}

/// Os poderes e se algum deles tem `base` (a nota do `base` vem antes da
/// lista).
#[derive(Debug, Clone, Default)]
pub struct Powers {
    pub list: Vec<Power>,
    pub any_base: bool,
}

/// O cartão dos Poderes (`mech-tpl`).
#[derive(Debug, Clone)]
pub struct Mech {
    pub powers: Powers,
    /// Os poderes do sistema: a classe (`pw-<tipo>`), o efeito e o alvo.
    pub system: Vec<(String, String, String)>,
    /// O bloco das Técnicas e Artes sai quando há uma ou outra.
    pub tech_block: bool,
    /// O endereço e o nome de cada Técnica.
    pub techniques: Vec<(String, String)>,
    pub mana: Option<String>,
    /// O endereço, o nome e o nível de cada Arte.
    pub arts: Vec<(String, String, String)>,
}

/// Uma das outras formas da criatura.
#[derive(Debug, Clone)]
pub struct FormPanel {
    pub id: String,
    pub name: String,
    /// O Tamanho, a medida e o peso.
    pub size: (String, String, String),
    pub second_size: Option<String>,
    pub other_form: Option<String>,
    pub locomotion: Vec<String>,
    pub stats: Vec<Stat>,
    pub hp_note: String,
    pub rest: CardRest,
    pub will: String,
    pub appearance: String,
    pub mana: Option<String>,
    /// As Artes de nível acima de zero, por extenso.
    pub arts: Option<String>,
    /// As Habilidades de treino: as primárias e as secundárias, por extenso.
    pub training: (String, String),
    pub powers: Powers,
}

/// O fim do card.
#[derive(Debug, Clone, Default)]
pub struct CardFoot {
    /// A forma padrão e as outras: o id e o nome de cada uma.
    pub select: Option<Vec<(String, String)>>,
    pub forms: Vec<FormPanel>,
    pub mech: Option<Mech>,
    /// As Habilidades de treino do cartão, por extenso, quando há alguma.
    pub training: Option<(String, String)>,
    /// O título e o texto de cada parte das Informações.
    pub lore: Vec<(String, String)>,
}

fn some_text(v: Option<&Value>) -> Option<String> {
    v.filter(|x| truthy(Some(x))).map(|x| text(Some(x)))
}

/// `${x}` do JavaScript: o ausente vira `undefined`.
fn js_text(v: Option<&Value>) -> String {
    v.map_or_else(|| "undefined".to_string(), |x| text(Some(x)))
}

fn powers(creature: &Value, names: &Names) -> Powers {
    let list: Vec<Power> = objects(creature, "habilidadesEspeciais")
        .iter()
        .map(|h| {
            let body = match h.get("campos").filter(|v| truthy(Some(v))) {
                Some(fields) => PowerBody::Fields(
                    text(h.get("texto")),
                    fields.as_array().map_or_default(|a| {
                        a.iter()
                            .map(|x| (text(x.get("rotulo")), text(x.get("valor"))))
                            .collect()
                    }),
                ),
                None => PowerBody::Description(text(h.get("descricao"))),
            };
            let base = h.get("base").filter(|v| truthy(Some(v)));
            let art = base.map(|b| text(b.get("arte")));
            Power {
                name: text(h.get("nome")),
                body,
                base: card_text::base_text(
                    art.as_deref().map(|art| NaturalBase {
                        art,
                        level: base
                            .and_then(|b| b.get("nivel"))
                            .and_then(Value::as_f64)
                            .unwrap_or(f64::NAN),
                    }),
                    &names.arts,
                ),
                class: card_text::power_class(h.get("classe")),
            }
        })
        .collect();
    Powers {
        any_base: objects(creature, "habilidadesEspeciais")
            .iter()
            .any(|h| truthy(h.get("base"))),
        list,
    }
}

fn training(creature: &Value, names: &Names) -> (String, String) {
    let t = card_text::training_of(creature, &names.skills);
    (
        card_text::training_text(&t.primary),
        card_text::training_text(&t.secondary),
    )
}

fn mech(card: &Value, names: &Names) -> Option<Mech> {
    let has = |k: &str| !objects(card, k).is_empty();
    if !(has("habilidadesEspeciais") || has("poderes") || has("tecnicas") || has("artes")) {
        return None;
    }
    let system = objects(card, "poderes")
        .iter()
        .map(|p| {
            let class = format!("pw-{}", js_text(p.get("tipo")));
            if truthy(p.get("id")) {
                let mut target = text(p.get("efeito"));
                if p.get("resiste").and_then(Value::as_str) != Some("nenhum") {
                    let _ = write!(target, " (resiste {})", js_text(p.get("resiste")));
                }
                (class, text(p.get("nome")), target)
            } else {
                (class, text(p.get("efeito")), text(p.get("alvo")))
            }
        })
        .collect();
    let techniques = objects(card, "tecnicas")
        .iter()
        .map(|t| {
            let id = text(Some(t));
            let (name, path) = names
                .techniques
                .get(&id)
                .map_or((id.clone(), String::new()), |(n, p)| (n.clone(), p.clone()));
            (format!("{}caminhos/{path}#{id}", names.base), name)
        })
        .collect();
    let arts = objects(card, "artes")
        .iter()
        .map(|a| {
            let id = text(a.get("id"));
            (
                format!("{}artes/catalogo#{id}", names.base),
                names.arts.get(&id).cloned().unwrap_or_else(|| id.clone()),
                text(a.get("nivel")),
            )
        })
        .collect();
    Some(Mech {
        powers: powers(card, names),
        system,
        tech_block: has("tecnicas") || has("artes"),
        techniques,
        mana: card
            .get("mana")
            .filter(|v| !v.is_null())
            .map(|v| text(Some(v))),
        arts,
    })
}

fn form_panel(form: &Value, tables: &CardTables, names: &Names) -> FormPanel {
    let c = form.get("criatura").unwrap_or(&Value::Null);
    let body = c.get("corpo");
    let mut rest = rest(c, tables);
    rest.traits = None;
    let arts: Vec<String> = objects(c, "artes")
        .iter()
        .filter(|a| {
            a.get("nivel")
                .and_then(Value::as_f64)
                .is_some_and(|n| n > 0.0)
        })
        .map(|a| {
            let id = text(a.get("id"));
            let name = names.arts.get(&id).cloned().unwrap_or(id);
            format!("{name} {}", text(a.get("nivel")))
        })
        .collect();
    FormPanel {
        id: text(form.get("id")),
        name: text(form.get("nome")),
        size: (
            text(c.get("tamanho")),
            text(body.and_then(|b| b.get("medida"))),
            text(body.and_then(|b| b.get("peso"))),
        ),
        second_size: some_text(c.get("segundoTamanho")),
        other_form: some_text(form.get("outraForma")),
        locomotion: card_text::locomotion_of(c)
            .iter()
            .map(card_text::Locomotion::text)
            .collect(),
        stats: stats(c, true),
        hp_note: hp_note(c, tables),
        rest,
        will: text(c.get("vontade")),
        appearance: text(c.get("aparencia")),
        mana: c
            .get("mana")
            .filter(|v| !v.is_null())
            .map(|v| text(Some(v))),
        arts: (!arts.is_empty()).then(|| arts.join(" · ")),
        training: training(c, names),
        powers: powers(c, names),
    }
}

/// O fim do card de uma criatura.
pub fn card_foot(card: &Value, tables: &CardTables, names: &Names) -> CardFoot {
    let forms = objects(card, "formas");
    let select = (!forms.is_empty()).then(|| {
        let main = card.get("formaPrincipal");
        std::iter::once((
            text(main.and_then(|m| m.get("id"))),
            text(main.and_then(|m| m.get("nome"))),
        ))
        .chain(
            forms
                .iter()
                .map(|f| (text(f.get("id")), text(f.get("nome")))),
        )
        .collect()
    });
    let (primary, secondary) = training(card, names);
    CardFoot {
        select,
        forms: forms.iter().map(|f| form_panel(f, tables, names)).collect(),
        mech: mech(card, names),
        training: (!primary.is_empty() || !secondary.is_empty()).then_some((primary, secondary)),
        lore: objects(card, "lore")
            .iter()
            .map(|s| (text(s.get("titulo")), text(s.get("texto"))))
            .collect(),
    }
}

// ------------------------------------------------------------ desenho

/// O texto, ou nada quando é vazio (o Leptos escreve um espaço no lugar de um
/// texto vazio, para a hidratação achar o nó).
fn non_empty(s: String) -> Option<String> {
    (!s.is_empty()).then_some(s)
}

/// O que a linha escreve depois do texto por causa da classe: o texto da classe, ou o selo
/// `.sem-regra` (um espaço e o `<span>` com o `title`), ou nada.
pub fn class_view(mark: ClassMark) -> Option<AnyView> {
    match mark {
        ClassMark::None => None,
        ClassMark::Text(t) => Some(t.into_any()),
        ClassMark::Seal => Some(
            view! {
                " "
                <span class="sem-regra" title=card_text::NO_RULE_TITLE>{card_text::NO_RULE_LABEL}</span>
            }
            .into_any(),
        ),
    }
}

/// A lista dos poderes; `colon` é o desenho das outras formas (`<b>nome:</b>`).
fn powers_view(p: Powers, colon: bool, class: Option<&'static str>) -> impl IntoView {
    let note = p
        .any_base
        .then(|| view! { <p class="ib-ref muted">{card_text::NATURAL_BASE_NOTE}</p> });
    let items = p
        .list
        .into_iter()
        .map(|x| {
            let body = match x.body {
                PowerBody::Fields(lead, fields) => {
                    let fields = fields
                        .into_iter()
                        .map(|(label, value)| {
                            view! { <li><span class="hc-rot">{label} ":"</span> " " {value}</li> }
                        })
                        .collect_view();
                    view! { {lead} <ul class="hab-campos">{fields}</ul> }.into_any()
                }
                PowerBody::Description(d) => d.into_any(),
            };
            let name = if colon {
                format!("{}:", x.name)
            } else {
                x.name
            };
            view! { <li><b>{name}</b> " " {body} {non_empty(x.base)} {class_view(x.class)}</li> }
        })
        .collect_view();
    view! { {note} <ul class=class>{items}</ul> }
}

fn training_lines(primary: String, secondary: String) -> impl IntoView {
    view! {
        {(!primary.is_empty()).then(|| view! { <p class="ib-ref"><b>"Habilidades:"</b> " " {primary}</p> })}
        {(!secondary.is_empty()).then(|| view! { <p class="ib-ref"><b>"Secundárias:"</b> " " {secondary}</p> })}
    }
}

fn mech_view(m: Mech) -> impl IntoView {
    let powers = (!m.powers.list.is_empty()).then(|| {
        view! { <h4>"Poderes"</h4> {powers_view(m.powers, false, Some("ib-hab"))} }
    });
    let system = (!m.system.is_empty()).then(|| {
        let items = m
            .system
            .into_iter()
            .map(|(class, effect, target)| {
                view! {
                    <li class=class>
                        <span class="pw-ef">{effect}</span> " " <span class="pw-arw">"→"</span> " "
                        <span class="pw-alvo">{target}</span>
                    </li>
                }
            })
            .collect_view();
        view! {
            <h4>"Poderes " <span class="ib-sub-lbl">"(sistema)"</span></h4>
            <ul class="ib-pod">{items}</ul>
        }
    });
    let tech = m.tech_block.then(|| {
        let techniques = (!m.techniques.is_empty()).then(|| {
            let links = m
                .techniques
                .into_iter()
                .enumerate()
                .map(|(n, (href, name))| view! { {(n > 0).then_some(" · ")} <a href=href>{name}</a> })
                .collect_view();
            view! { <p class="ib-ref"><b>"Técnicas:"</b> " " {links}</p> }
        });
        let mana = m
            .mana
            .map(|x| view! { <p class="ib-ref"><b>"Mana:"</b> " " {x}</p> });
        let arts = (!m.arts.is_empty()).then(|| {
            let links = m
                .arts
                .into_iter()
                .enumerate()
                .map(|(n, (href, name, level))| {
                    view! { {(n > 0).then_some(" · ")} <a href=href>{name}</a> " " {level} }
                })
                .collect_view();
            view! { <p class="ib-ref"><b>"Artes:"</b> " " {links}</p> }
        });
        view! { <h4>"Técnicas & Artes"</h4> {techniques} {mana} {arts} }
    });
    view! { <template class="mech-tpl">{powers} {system} {tech}</template> }
}

fn list_view(title: &'static str, items: Vec<(String, String, ClassMark)>) -> impl IntoView {
    (!items.is_empty()).then(|| {
        let items = items
            .into_iter()
            .map(|(name, body, mark)| {
                view! { <li><b>{name} ":"</b> " " {body} {class_view(mark)}</li> }
            })
            .collect_view();
        view! { <h4>{title}</h4><ul>{items}</ul> }
    })
}

/// Uma das outras formas, como o `FormaCriatura.astro`.
fn form_view(f: FormPanel) -> AnyView {
    let (size, measure, weight) = f.size;
    let locomotion = (!f.locomotion.is_empty()).then(|| {
        let modes = f
            .locomotion
            .into_iter()
            .enumerate()
            .map(|(n, m)| {
                view! { {(n > 0).then(|| view! { <span class="pt-sep">"·"</span> })} <span>{m}</span> }
            })
            .collect_view();
        view! { <p class="besta-porte besta-loco"><span class="pt-lbl">"Desloc."</span>{modes}</p> }
    });
    let mut rest = f.rest;
    let elements = std::mem::take(&mut rest.elements);
    let elements = (!elements.is_empty()).then(|| {
        let lines = elements
            .into_iter()
            .map(|l: ElementLine| {
                let class = format!("el {}", l.class);
                let els = l
                    .elements
                    .into_iter()
                    .map(|e| view! { <span class=class.clone()>{e}</span> })
                    .collect_view();
                view! { <span class="el-linha"><span class="el-lbl">{l.label}</span>{els}</span> }
            })
            .collect_view();
        view! { <div class="besta-elem">" " {lines} " "</div> }
    });
    let attributes = attributes_view(&mut rest);
    let mana = f.mana.map(|m| {
        view! { <span class="tr"><span class="tr-nm">"Mana"</span><span class="tr-v">{m}</span></span> }
    });
    let attacks = std::mem::take(&mut rest.attacks)
        .into_iter()
        .map(|a: Attack| {
            attack_view(Attack {
                worn_pool: None,
                ..a
            })
        })
        .collect_view();
    let (primary, secondary) = f.training;
    let training = (!primary.is_empty() || !secondary.is_empty())
        .then(|| view! { <h4>"Habilidades"</h4> {training_lines(primary, secondary)} });
    let powers = (!f.powers.list.is_empty())
        .then(|| view! { <h4>"Poderes"</h4> {powers_view(f.powers, true, None)} });
    view! {
        <section data-forma-painel=f.id hidden>
            <p class="besta-porte">
                <span class="pt-lbl">{f.name}</span><span class="pt-cat">{size}</span>
                <span class="pt-sep">"·"</span>{measure}<span class="pt-sep">"·"</span>{weight}
            </p>
            {f.second_size.map(|s| view! { <p class="besta-porte">"Segundo Tamanho: " {s}</p> })}
            {f.other_form.map(|o| view! {
                <p class="ib-ref">"O Mestre pode escolher outra forma (" {o} "); então valem a medida e o Tamanho dela."</p>
            })}
            {locomotion}
            <dl class="besta-stats">{stats_view(f.stats)} " "</dl>
            {(!f.hp_note.is_empty()).then(|| view! { <p class="ib-ref muted besta-linhapv">{f.hp_note}</p> })}
            {elements}
            {attributes}
            <div class="besta-tracos">
                " "
                <div class="tr-linha">
                    " " <span class="tr"><span class="tr-nm">"Vontade"</span><span class="tr-v">{f.will}</span></span> " "
                    <span class="tr"><span class="tr-nm">"Aparência"</span><span class="tr-v">{f.appearance}</span></span> " "
                    {mana} " "
                </div> " "
            </div>
            {f.arts.map(|a| view! { <p class="ib-ref"><b>"Artes:"</b> " " {a}</p> })}
            <ul class="besta-atk">{attacks}</ul>
            {list_view("Como luta", std::mem::take(&mut rest.how_it_fights))}
            {list_view("Sentidos", std::mem::take(&mut rest.senses))}
            {training}
            {powers}
        </section>
    }
    .into_any()
}

fn button(class: &'static str, icon: &'static str, label: &'static str) -> impl IntoView {
    view! {
        <button class=class type="button" aria-haspopup="dialog">
            <span class="i-ic" aria-hidden="true">{icon}</span> {label}
        </button>
    }
}

/// O seletor de Forma (antes do painel principal) e o que vem depois dele: as
/// outras formas e o rodapé com os cartões.
pub fn foot_views(foot: CardFoot, name: &str) -> (AnyView, AnyView) {
    let select = foot.select.map(|options| {
        let label = format!("Forma de {name}");
        let options = options
            .into_iter()
            .map(|(id, name)| view! { <option value=id>{name}</option> })
            .collect_view();
        view! { <label>"Forma " <select class="besta-forma-escolha" aria-label=label>{options}</select></label> }
    });
    let forms = foot.forms.into_iter().map(form_view).collect_view();
    let has_mech = foot.mech.is_some();
    let training = foot.training.map(|(primary, secondary)| {
        view! {
            <template class="treino-tpl">
                <h4>"Habilidades"</h4>
                <p class="ib-ref muted">"O treino da criatura, que se soma ao Atributo na jogada, como no livro (Cap. II)."</p>
                {training_lines(primary, secondary)}
            </template>
        }
    });
    let has_training = training.is_some();
    let lore = (!foot.lore.is_empty()).then(|| {
        let parts = foot
            .lore
            .into_iter()
            .map(|(title, body)| view! { <h4>{title}</h4><p>{body}</p> })
            .collect_view();
        view! { <template class="lore-tpl">{parts}</template> }
    });
    let has_lore = lore.is_some();
    let after = view! {
        {forms}
        <div class="besta-foot">
            {button("besta-info besta-editar", "✎", " Editar")}
            {has_mech.then(|| button("besta-info besta-mech", "✦", " Poderes"))}
            {has_training.then(|| button("besta-info besta-treino", "☰", " Habilidades"))}
            {has_lore.then(|| button("besta-info", "ⓘ", " Informações"))}
            <button class="besta-info besta-mesa" type="button" aria-haspopup="dialog"
                title="Separar esta criatura para o bestiário de uma campanha sua">
                <span class="i-ic" aria-hidden="true">"⌂"</span> " Adicionar à Mesa"
            </button>
            // Os cartões sem as marcas do glossário, como no site atual: lá o
            // auto-link roda sobre a página viva e não entra no `<template>`.
            <div class="no-gloss">{foot.mech.map(mech_view)} {training} {lore}</div>
        </div>
    };
    (select.into_any(), after.into_any())
}
