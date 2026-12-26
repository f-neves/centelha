//! A linha Preparo, Golpe e Recuperação que a ficha mostra para uma arma
//! (port de `src/lib/ficha-pgr.ts`): a da tabela do livro
//! (`combate.pgr.reforma`) quando a arma tem linha nela, a da régua do motor
//! quando não tem; e as linhas a mais do item extra (o atlatl da azagaia).
//!
//! A Arte (classe `arte`) é a única parte que segue o livro e não o
//! TypeScript: a ficha de lá cai na régua do motor (Velocidade 5 dá 4/1/0),
//! e aqui a linha de `reforma.arte` vale (3/1/1). Decisão de 18/12/2026.

use centelha_data::rules::{PgrOtherUse, PgrRow};
use centelha_data::{SheetRules, Weapon};
use serde_json::Value;

use super::equip::Catalog;
use super::value as jv;
use crate::timeline::{self, Anatomy, AnatomyInput, TimeClass, TimeSystem};

/// O tiro que é arremesso na tabela do livro (`^(arremesso|funda)`): a Funda
/// é `arremesso` no catálogo e tem linha própria.
fn is_throw_row(id: &str) -> bool {
    id.starts_with("arremesso") || id.starts_with("funda")
}

/// A linha de uma arma só, que não vale para o resto da classe: quem não é ela não a herda pela Velocidade.
fn is_own_row(id: &str) -> bool {
    matches!(id, "punhos" | "ariete")
}

fn text<'a>(w: &'a Value, k: &str) -> Option<&'a str> {
    w.get(k).and_then(Value::as_str)
}

/// `anatomiaDaFicha`: a anatomia de uma arma da ficha (o item, com `id` ou
/// `nome`, `ticks` e `classe`), pela régua do P/G/R, com a linha do livro por
/// cima quando houver. A linha do livro vale pela arma citada com a mesma
/// Velocidade; senão, pela única Velocidade do grupo da classe.
pub fn sheet_anatomy(rules: &SheetRules, weapons: &[Weapon], w: &Value) -> Anatomy {
    anatomy_with(rules, w, |name, ticks, explicit| {
        timeline::time_class(weapons, name, ticks, explicit)
    })
}

/// [`sheet_anatomy`] com a classe de tempo lida do `Catalog` achatado da ficha,
/// sem as armas tipadas (o mesmo resultado, a mesma regra de casar por id ou
/// por nome).
pub fn sheet_anatomy_from_catalog(rules: &SheetRules, catalog: &Catalog, w: &Value) -> Anatomy {
    anatomy_with(rules, w, |name, ticks, explicit| {
        timeline::time_class_with(explicit, catalog_class(catalog, name), ticks)
    })
}

/// A classe da arma do catálogo achatado, pelo id ou pelo nome: `leve` quando a
/// arma não diz a classe, e `None` quando ela não está no catálogo.
pub(super) fn catalog_class(catalog: &Catalog, id_or_name: Option<&str>) -> Option<TimeClass> {
    let weapon = catalog.weapon_by_id_or_name(id_or_name?)?;
    Some(
        text(weapon, "classe")
            .and_then(TimeClass::from_id)
            .unwrap_or(TimeClass::Light),
    )
}

pub(super) fn anatomy_with(
    rules: &SheetRules,
    w: &Value,
    class_of: impl Fn(Option<&str>, Option<f64>, Option<&str>) -> TimeClass,
) -> Anatomy {
    let (class, speed, id) = weapon_keys(w, class_of);
    let mut a = timeline::anatomy(
        rules,
        &AnatomyInput {
            class,
            speed: Some(speed),
            system: TimeSystem::Pgr,
            maneuver: None,
            blows: None,
        },
    );
    if let Some(c) = book_row(rules, class, speed, id) {
        a.windup = c.windup;
        a.blows = c.blow;
        a.recovery = c.recovery;
        a.cycle = c.speed;
    }
    a
}

/// A linha da tabela do livro (`combate.pgr.reforma`) de uma arma da ficha, se houver: a que cita a arma pelo
/// id com a mesma Velocidade; senão, a única Velocidade do grupo da classe. É a linha que a
/// [`sheet_anatomy`] põe por cima da régua do motor.
pub fn sheet_book_row<'r>(
    rules: &'r SheetRules,
    weapons: &[Weapon],
    w: &Value,
) -> Option<&'r PgrRow> {
    let (class, speed, id) = weapon_keys(w, |name, ticks, explicit| {
        timeline::time_class(weapons, name, ticks, explicit)
    });
    book_row(rules, class, speed, id)
}

/// A classe de tempo de uma arma da ficha, a mesma que escolhe a linha do livro da [`sheet_book_row`]: a classe
/// explícita, senão a do catálogo, senão pela Velocidade.
pub fn sheet_time_class(weapons: &[Weapon], w: &Value) -> TimeClass {
    weapon_keys(w, |name, ticks, explicit| {
        timeline::time_class(weapons, name, ticks, explicit)
    })
    .0
}

/// A classe de tempo, a Velocidade (`ticks`, 5 sem ela) e o id de uma arma da ficha.
fn weapon_keys(
    w: &Value,
    class_of: impl Fn(Option<&str>, Option<f64>, Option<&str>) -> TimeClass,
) -> (TimeClass, f64, Option<&str>) {
    let ticks = w
        .get("ticks")
        .filter(|x| !x.is_null())
        .map(|x| jv::to_number(Some(x)));
    let id = text(w, "id").filter(|s| !s.is_empty());
    let name_or_id = id.or_else(|| text(w, "nome"));
    let class = class_of(name_or_id, ticks, text(w, "classe"));
    (class, ticks.unwrap_or(5.0), id)
}

#[expect(
    clippy::float_cmp,
    reason = "repete o `===` do TypeScript sobre números do JavaScript"
)]
fn book_row<'r>(
    rules: &'r SheetRules,
    class: TimeClass,
    speed: f64,
    id: Option<&str>,
) -> Option<&'r PgrRow> {
    let reform = rules.combat.pgr.as_ref().and_then(|p| p.reform.as_ref())?;
    let group: Vec<&PgrRow> = match class {
        TimeClass::Light | TimeClass::Medium | TimeClass::Polearm | TimeClass::Heavy => {
            reform.melee.iter().collect()
        }
        TimeClass::Thrown => reform.shot.iter().filter(|c| is_throw_row(&c.id)).collect(),
        TimeClass::Ranged => reform
            .shot
            .iter()
            .filter(|c| !is_throw_row(&c.id))
            .collect(),
        TimeClass::Art => reform.art.iter().flat_map(|a| a.grades.iter()).collect(),
        _ => Vec::new(),
    };
    if class == TimeClass::Art {
        // as linhas da Arte não citam armas: a Velocidade do grau é a chave
        return group.iter().find(|c| c.speed == speed).copied();
    }
    group
        .iter()
        .find(|c| c.speed == speed && id.is_some_and(|i| c.weapons.iter().any(|x| x == i)))
        .or_else(|| {
            group
                .iter()
                .find(|c| !is_own_row(&c.id) && !c.weapons.is_empty() && c.speed == speed)
        })
        .copied()
}

/// O outro uso de uma arma da ficha (`combate.pgr.reforma.outroUso`, pelo id): a arma de mão que se arremessa e a
/// azagaia na mão. Devolve o item com a classe do outro uso, que as funções da régua leem como qualquer arma.
pub fn other_use<'r>(rules: &'r SheetRules, w: &Value) -> Option<(Value, &'r PgrOtherUse)> {
    let id = text(w, "id")?;
    let uses = rules
        .combat
        .pgr
        .as_ref()?
        .reform
        .as_ref()?
        .other_use
        .as_ref()?;
    let other = uses.weapons.iter().find(|o| o.id == id)?;
    if text(w, "classe") == Some(other.class.as_str()) {
        return None;
    }
    let mut item = w.clone();
    item.as_object_mut()?
        .insert("classe".to_owned(), Value::from(other.class.as_str()));
    Some((item, other))
}

/// A linha do outro uso da arma, como a ficha a mostra.
#[derive(Debug, Clone, PartialEq)]
pub struct OtherUseLine {
    /// Arremessada; senão, na mão.
    pub thrown: bool,
    /// A Efetiva em metros, no arremesso.
    pub effective: Option<f64>,
    pub windup: f64,
    pub blows: f64,
    pub recovery: f64,
    pub cycle: f64,
}

/// A linha do livro do outro uso da arma; `None` sem outro uso, ou sem linha para a Velocidade dela.
pub fn other_use_line(rules: &SheetRules, w: &Value) -> Option<OtherUseLine> {
    let (item, other) = other_use(rules, w)?;
    let class = TimeClass::from_id(&other.class)?;
    let (class, speed, id) = weapon_keys(&item, |_, _, _| class);
    let row = book_row(rules, class, speed, id)?;
    Some(OtherUseLine {
        thrown: class == TimeClass::Thrown,
        effective: other.effective,
        windup: row.windup,
        blows: row.blow,
        recovery: row.recovery,
        cycle: row.speed,
    })
}

/// Uma linha a mais de uma arma: a do item extra que a muda.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtraLine {
    pub id: String,
    pub name: String,
    pub windup: f64,
    pub blows: f64,
    pub recovery: f64,
    pub cycle: f64,
}

/// `linhasComExtra`: as linhas dos itens extras (`armas-extras.json`, cru)
/// que aceitam esta arma (`so`) e têm linha em `combate.pgr.reforma.tiro`.
pub fn extra_lines(rules: &SheetRules, extras: &Value, w: &Value) -> Vec<ExtraLine> {
    let shot: &[PgrRow] = rules
        .combat
        .pgr
        .as_ref()
        .and_then(|p| p.reform.as_ref())
        .map_or(&[], |r| r.shot.as_slice());
    let id = w.get("id");
    let mut out = Vec::new();
    for ex in extras.as_array().map_or(&[][..], Vec::as_slice) {
        let accepts = ex
            .get("so")
            .and_then(Value::as_array)
            .is_some_and(|so| so.iter().any(|x| jv::strict_eq(Some(x), id)));
        if !accepts {
            continue;
        }
        let ex_id = text(ex, "id");
        if let Some(c) = shot
            .iter()
            .find(|x| x.extra.as_deref() == ex_id && ex_id.is_some())
        {
            out.push(ExtraLine {
                id: ex_id.unwrap_or_default().to_owned(),
                name: jv::to_js_string(ex.get("nome")),
                windup: c.windup,
                blows: c.blow,
                recovery: c.recovery,
                cycle: c.speed,
            });
        }
    }
    out
}

/// `tetoDaRajada` pela classe de tempo da arma da ficha: quantos golpes a
/// rajada dá.
pub fn sheet_flurry_cap(rules: &SheetRules, weapons: &[Weapon], w: &Value) -> f64 {
    flurry_cap_with(rules, w, |name, ticks, explicit| {
        timeline::time_class(weapons, name, ticks, explicit)
    })
}

/// [`sheet_flurry_cap`] com a classe de tempo lida do `Catalog` achatado.
pub fn sheet_flurry_cap_from_catalog(rules: &SheetRules, catalog: &Catalog, w: &Value) -> f64 {
    flurry_cap_with(rules, w, |name, ticks, explicit| {
        timeline::time_class_with(explicit, catalog_class(catalog, name), ticks)
    })
}

pub(super) fn flurry_cap_with(
    rules: &SheetRules,
    w: &Value,
    class_of: impl Fn(Option<&str>, Option<f64>, Option<&str>) -> TimeClass,
) -> f64 {
    let ticks = w
        .get("ticks")
        .filter(|x| !x.is_null())
        .map(|x| jv::to_number(Some(x)));
    let id = text(w, "id").filter(|s| !s.is_empty());
    let class = class_of(id.or_else(|| text(w, "nome")), ticks, text(w, "classe"));
    timeline::flurry_cap(rules, class)
}
