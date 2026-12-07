//! Os textos e a ordem do card do bestiário (port de `src/lib/besta-card.ts`).
//!
//! O card em `BestaCard.astro` e o das outras formas em `FormaCriatura.astro`
//! dividem estes rótulos e formatos: o elemento por extenso, a locomoção, o
//! pool e o dano do ataque, as Habilidades de treino, o "base" do poder
//! natural, a Justificativa e a nota da linha de PV. Aqui eles são funções
//! puras sobre a criatura em dados, para quem desenha o card não fazer conta.
//!
//! A criatura entra como `serde_json::Value` (a fonte, ou a visão pública do
//! [`crate::bestiary_card`]): o que o TypeScript lê como `x.locomocao` e
//! `x.habilidades` é lido com a mesma regra (chave ausente e `null` valem o
//! mesmo, como o `??` e o `||` fazem).

use std::collections::HashMap;

use serde_json::Value;

use crate::bestiary_card::HpLineInZone;
use crate::collate;
use crate::js;
use crate::sheet::value::{to_js_string, to_number};
use centelha_data::bestiary::HpLine;
use centelha_data::rules::SheetRules;

// ------------------------------------------------------------ as tabelas

/// `ELEM`: a palavra-chave crua vira rótulo de leitura (elemento das Artes,
/// tipo de dano, natureza).
pub const ELEMENT_LABELS: [(&str, &str); 16] = [
    ("fogo", "Fogo"),
    ("agua", "Água"),
    ("gelo", "Gelo"),
    ("raio", "Raio"),
    ("vento", "Vento"),
    ("terra", "Terra"),
    ("luz", "Luz"),
    ("sombra", "Sombra"),
    ("acido", "Ácido"),
    ("corte", "Corte"),
    ("perfuracao", "Perfuração"),
    ("impacto", "Impacto"),
    ("sagrado", "Sagrado"),
    ("profano", "Profano"),
    ("prata", "Prata"),
    ("sol", "Sol"),
];

/// `ELEM[k] ?? k`: o rótulo, ou a própria chave quando não há.
pub fn element_label(key: &str) -> String {
    ELEMENT_LABELS
        .iter()
        .find(|(k, _)| *k == key)
        .map_or_else(|| key.to_owned(), |(_, label)| (*label).to_owned())
}

/// `ATR`: os Atributos na ordem canônica (físico, social, mental), com a
/// chave, o rótulo curto e o nome cheio.
pub const ATTRIBUTE_LABELS: [(&str, &str, &str); 9] = [
    ("forca", "For", "Força"),
    ("destreza", "Des", "Destreza"),
    ("vigor", "Vig", "Vigor"),
    ("influencia", "Inf", "Influência"),
    ("perspicacia", "Psp", "Perspicácia"),
    ("compostura", "Cmp", "Compostura"),
    ("percepcao", "Per", "Percepção"),
    ("inteligencia", "Int", "Inteligência"),
    ("raciocinio", "Rac", "Raciocínio"),
];

/// `LOCO`: os modos de locomoção na ordem do card, com o nome.
pub const LOCOMOTION_MODES: [(&str, &str); 6] = [
    ("terra", "Terra"),
    ("voo", "Voo"),
    ("natacao", "Natação"),
    ("escalada", "Escalada"),
    ("escavacao", "Escavação"),
    ("jato", "Jato"),
];

/// `SEM_LOCOMOCAO`: o que o card diz de um modo que a criatura não tem.
pub const NO_LOCOMOTION: [(&str, &str); 6] = [
    ("terra", "não anda"),
    ("voo", "não voa"),
    ("natacao", "não nada"),
    ("escalada", "não escala"),
    ("escavacao", "não escava"),
    ("jato", "não usa jato"),
];

/// `HABILIDADES_SO_DE_CRIATURA`: as quatro Habilidades que só a criatura tem e
/// que não estão no catálogo.
pub const CREATURE_ONLY_SKILLS: [(&str, &str); 4] = [
    ("musculatura", "Musculatura"),
    ("corrida", "Corrida"),
    ("voo", "Voo"),
    ("disparo", "Disparo"),
];

/// `BASE_NOTA`: a nota que acompanha o "base" do poder natural.
pub const NATURAL_BASE_NOTE: &str = "Base: a Arte e o nível que medem um poder natural. Ele não é Arte conjurada: não gasta Mana nem pede Centelha mínima, e os usos e a resistência são os escritos no poder.";

// ------------------------------------------------------------ locomoção

/// Um modo de locomoção que a criatura mostra (`locoDe`).
#[derive(Debug, Clone, PartialEq)]
pub struct Locomotion {
    /// O nome (`Natação`).
    pub name: &'static str,
    /// A chave (`natacao`).
    pub key: &'static str,
    /// Os metros por Tick; `None` quando a ficha escreveu `null` (a criatura
    /// tem a chave e não tem o modo).
    pub value: Option<Value>,
    /// O que o card diz do modo sem valor (`não voa`).
    none: &'static str,
}

impl Locomotion {
    /// `locoTxt`: `Voo 12 m/Tick`, ou `Voo: não voa` sem valor.
    pub fn text(&self) -> String {
        match &self.value {
            None => format!("{}: {}", self.name, self.none),
            Some(v) => format!("{} {} m/Tick", self.name, to_js_string(Some(v))),
        }
    }
}

/// `locoDe`: a terra sempre, e os outros modos só os que a criatura tem como
/// chave de `locomocao`, na ordem do card.
pub fn locomotion_of(creature: &Value) -> Vec<Locomotion> {
    let map = creature
        .get("locomocao")
        .filter(|v| truthy(v))
        .and_then(Value::as_object);
    LOCOMOTION_MODES
        .iter()
        .zip(&NO_LOCOMOTION)
        .filter(|((k, _), _)| *k == "terra" || map.is_some_and(|m| m.contains_key(*k)))
        .map(|((k, name), (_, none))| Locomotion {
            name,
            key: k,
            value: map
                .and_then(|m| m.get(*k))
                .filter(|v| !v.is_null())
                .cloned(),
            none,
        })
        .collect()
}

/// A verdade do JavaScript de um valor da fonte (`x || {}`).
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

// ------------------------------------------------------------ ataque e dano

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `fmtPool`: `7d6+2 +8` vira `7d6 +2 +8`. Só o primeiro `Nd6+` (a expressão
/// regular não é global), e vazio quando o texto é vazio.
pub fn format_pool(pool: &str) -> String {
    let c: Vec<char> = pool.chars().collect();
    let mut i = 0;
    while i < c.len() {
        let mut j = i;
        while j < c.len() && c[j].is_ascii_digit() {
            j += 1;
        }
        if j > i && j + 2 < c.len() && c[j] == 'd' && c[j + 1] == '6' && c[j + 2] == '+' {
            let mut out: String = c[..j + 2].iter().collect();
            out.push_str(" +");
            out.extend(&c[j + 3..]);
            return out;
        }
        i = j.max(i + 1);
    }
    pool.to_owned()
}

/// `fmtDano`: o tipo por extenso vira a sigla (`impacto` `(I)`, `corte` `(C)`,
/// `perfurante` `(P)`, só como palavra inteira), e a última palavra em letras
/// minúsculas vira o rótulo (`fenomeno` vira `fenômeno`, o resto pelo
/// [`element_label`]).
pub fn format_damage(damage: &str) -> String {
    let c: Vec<char> = damage.chars().collect();
    let mut out = String::with_capacity(damage.len());
    let mut i = 0;
    'scan: while i < c.len() {
        if i == 0 || !is_word(c[i - 1]) {
            for (word, sigla) in [("impacto", "(I)"), ("corte", "(C)"), ("perfurante", "(P)")] {
                let w: Vec<char> = word.chars().collect();
                if c[i..].starts_with(&w) && c.get(i + w.len()).is_none_or(|x| !is_word(*x)) {
                    out.push_str(sigla);
                    i += w.len();
                    continue 'scan;
                }
            }
        }
        out.push(c[i]);
        i += 1;
    }
    // `/\b(fenomeno|[a-z]+)$/`: a corrida final de letras minúsculas, se começa
    // numa fronteira de palavra
    let t: Vec<char> = out.chars().collect();
    let mut start = t.len();
    while start > 0 && t[start - 1].is_ascii_lowercase() {
        start -= 1;
    }
    if start < t.len() && (start == 0 || !is_word(t[start - 1])) {
        let tail: String = t[start..].iter().collect();
        let label = if tail == "fenomeno" {
            "fenômeno".to_owned()
        } else {
            element_label(&tail)
        };
        let head: String = t[..start].iter().collect();
        return head + &label;
    }
    out
}

/// `justTxt`: a Justificativa do ataque sem a crase de código da ficha.
pub fn justification_text(text: &str) -> String {
    text.replace('`', "")
}

// ------------------------------------------------------------ treino

/// Uma Habilidade de treino da criatura, com o nome do livro.
#[derive(Debug, Clone, PartialEq)]
pub struct TrainedSkill {
    pub id: String,
    pub name: String,
    pub value: f64,
}

/// As Habilidades de treino (`Treino`): as primárias e as secundárias.
#[derive(Debug, Clone, PartialEq)]
pub struct Training {
    pub primary: Vec<TrainedSkill>,
    pub secondary: Vec<TrainedSkill>,
}

/// `habilidadesDeTreino`: as chaves de `habilidades` e de `habilidadesSec` com o
/// valor que a ficha escreveu (zero também), o nome do catálogo (`names`, por
/// id), ou o das quatro só de criatura, ou o próprio id, e em ordem alfabética
/// do nome (a colação do português; no empate, a ordem da ficha).
#[expect(
    clippy::implicit_hasher,
    reason = "função pública do CONTRACTS.md: a assinatura com o `HashMap` padrão não muda"
)]
pub fn training_of(creature: &Value, names: &HashMap<String, String>) -> Training {
    let list = |key: &str| {
        let mut skills: Vec<TrainedSkill> = creature
            .get(key)
            .filter(|v| truthy(v))
            .and_then(Value::as_object)
            .map_or_default(|m| {
                m.iter()
                    .map(|(id, v)| TrainedSkill {
                        id: id.clone(),
                        name: names
                            .get(id)
                            .cloned()
                            .or_else(|| {
                                CREATURE_ONLY_SKILLS
                                    .iter()
                                    .find(|(k, _)| k == id)
                                    .map(|(_, n)| (*n).to_owned())
                            })
                            .unwrap_or_else(|| id.clone()),
                        value: to_number(Some(v)),
                    })
                    .collect()
            });
        skills.sort_by(|a, b| collate::compare(&a.name, &b.name));
        skills
    };
    Training {
        primary: list("habilidades"),
        secondary: list("habilidadesSec"),
    }
}

/// `treinoTxt`: `Armas 3 · Esquiva 2`.
pub fn training_text(skills: &[TrainedSkill]) -> String {
    skills
        .iter()
        .map(|s| format!("{} {}", s.name, js::number_to_string(s.value)))
        .collect::<Vec<_>>()
        .join(" · ")
}

// ------------------------------------------------------------ poder natural

/// O `base` de um poder natural: a Arte (id) e o nível.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NaturalBase<'a> {
    pub art: &'a str,
    pub level: f64,
}

/// `baseTxt`: ` · base: Fogo 2`, com o nome da Arte (`art_names`, por id) ou o
/// próprio id; vazio sem `base`.
#[expect(
    clippy::implicit_hasher,
    reason = "função pública do CONTRACTS.md: a assinatura com o `HashMap` padrão não muda"
)]
pub fn base_text(base: Option<NaturalBase<'_>>, art_names: &HashMap<String, String>) -> String {
    base.map_or_else(String::new, |b| {
        let name = art_names.get(b.art).map_or(b.art, String::as_str);
        format!(" · base: {name} {}", js::number_to_string(b.level))
    })
}

// ------------------------------------------------------------ a linha de PV

/// `toFixed(2)` do JavaScript: no meio exato (`0.125`) o número maior, não o
/// par. Só para x >= 0 e abaixo de 1e21.
///
/// Limites conhecidos (nenhuma conta de regra chega neles): o meio exato usa
/// `x * 100`, que só é exato até uns 9e13; acima disso, e até 2^53, o último
/// dígito pode sair diferente do `toFixed` (`1125899906842623.875` dá `.85`, o
/// JavaScript dá `.88`). Para `x` negativo o empate não sobe (`(-0.125).toFixed(2)`
/// é `-0.13`; aqui cai no `format!`, que arredonda para o par), o que o "só para
/// x >= 0" já cobre. A partir de 2^53 não há meio exato e o `format!` escreve o
/// valor.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "x é finito e não negativo aqui (confere acima) e vem de contas de regra muito abaixo de 2^63: o `as u64` é exato"
)]
fn to_fixed_2(x: f64) -> String {
    if !x.is_finite() || x >= 1e21 {
        return js::number_to_string(x);
    }
    let eighths = x * 8.0;
    // Só abaixo de 2^53 um f64 tem oitavos ímpares; de lá para cima todo f64 é par, o
    // meio exato não existe e o `as u64` saturaria em `u64::MAX` (ímpar), caindo
    // no ramo errado (e o `+ 1` abaixo estouraria).
    if eighths.fract() == 0.0 && eighths < 9_007_199_254_740_992.0 && (eighths as u64) % 2 == 1 {
        // 0.125 e companhia: o meio exato sobe
        let n = (x * 100.0).floor() as u64 + 1;
        return format!("{}.{:02}", n / 100, n % 100);
    }
    format!("{x:.2}")
}

/// `+x.toFixed(2)` como texto, com a vírgula decimal.
fn comma_fixed(x: f64) -> String {
    let v: f64 = to_fixed_2(x).parse().unwrap_or(f64::NAN);
    js::number_to_string(v).replacen('.', ",", 1)
}

/// `massaTxt`: a massa por extenso, como a tabela do Cap. IV: g abaixo de 1 kg,
/// t de 1.000 kg para cima, vírgula decimal.
fn mass_text(kg: f64) -> String {
    if kg < 1.0 {
        format!("{} g", js::number_to_string(js::round(kg * 1000.0)))
    } else if kg >= 1000.0 {
        format!("{} t", comma_fixed(kg / 1000.0))
    } else {
        format!("{} kg", comma_fixed(kg))
    }
}

/// `linhaPVTxt`: por que a ficha escolheu a linha de PV na zona de transição.
/// `hp` é o PV do card (já com o `bonusPV`); `reason` é o `linhaPVMotivo` do
/// corpo, em palavras da ficha (vazio vale sem). Vazio fora da zona.
pub fn hp_line_text(zone: Option<&HpLineInZone>, hp: f64, reason: Option<&str>) -> String {
    let Some(z) = zone else {
        return String::new();
    };
    let above = z.line == HpLine::Above;
    let (this_line, other_line) = if above {
        (z.hp_above, z.hp_below)
    } else {
        (z.hp_below, z.hp_above)
    };
    let other = hp - this_line + other_line;
    let why = match reason.filter(|r| !r.is_empty()) {
        Some(r) => format!(
            "{r} ({})",
            if above {
                "o robusto sobe"
            } else {
                "o frágil desce"
            }
        ),
        None if above => "robusto, que sobe".to_owned(),
        None => "frágil, que desce".to_owned(),
    };
    format!(
        "PV pela linha de {} da zona de transição ({} a {}): a ficha escolheu pelo corpo, {why}; a linha de {} daria {}.",
        if above { "cima" } else { "baixo" },
        mass_text(z.zone_kg[0]),
        mass_text(z.zone_kg[1]),
        if above { "baixo" } else { "cima" },
        js::number_to_string(other),
    )
}

// ------------------------------------------------ o que o `BestaCard.astro` escreve

/// `PERIODO`: o período de uso de um poder natural, por extenso.
pub const USE_PERIODS: [(&str, &str); 7] = [
    ("ticks", "Ticks"),
    ("cena", "cena"),
    ("hora", "hora"),
    ("dia", "dia"),
    ("avontade", "à vontade"),
    ("passivo", "passivo"),
    ("golpe", "por golpe"),
];

/// `RESISTE`: contra o que o poder natural permite resistir.
pub const RESISTS_LABELS: [(&str, &str); 4] = [
    ("esquiva", "Esquiva"),
    ("corpo", "corpo"),
    ("mente", "mente"),
    ("nenhum", "nenhuma"),
];

/// `RESISTE[k] ?? k`: o rótulo, ou a própria chave quando não há.
pub fn resists_label(key: &str) -> String {
    RESISTS_LABELS
        .iter()
        .find(|(k, _)| *k == key)
        .map_or_else(|| key.to_owned(), |(_, label)| (*label).to_owned())
}

/// O perfil da cobertura da Couraça, por extenso (o objeto que o card escreve em linha
/// ao lado da Couraça).
pub const CARAPACE_PROFILE_LABELS: [(&str, &str); 3] =
    [("rigida", "rígida"), ("couro", "couro"), ("mole", "mole")];

/// O rótulo do perfil da Couraça, ou `None` para uma chave que não está na tabela (o card
/// escreveria `undefined`: o dado de hoje só traz as três).
pub fn carapace_profile_label(key: &str) -> Option<&'static str> {
    CARAPACE_PROFILE_LABELS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, label)| *label)
}

/// `usosTxt`: o uso de um poder natural por extenso: `1×/dia`, `à vontade`, `passivo`,
/// `por golpe`, `por cena` (sem quantidade) e a recarga entre parênteses. Sem uso (`null`,
/// ausente, falso, `0`, texto vazio) é vazio.
///
/// Só as chaves de `USE_PERIODS` têm rótulo; outra palavra sai como veio, como na fonte.
/// Fora do domínio (o dado não traz): um período que seja nome de propriedade de
/// `Object.prototype` (`constructor`, `toString`...), que o JavaScript acharia na tabela.
pub fn uses_text(uses: &Value) -> String {
    if !truthy(uses) {
        return String::new();
    }
    let field = |k: &str| uses.get(k);
    let period = field("periodo");
    // `PERIODO[u.periodo]`: a chave é o texto do valor
    let period_key = to_js_string(period);
    let label = |key: &str| {
        USE_PERIODS
            .iter()
            .find(|(k, _)| *k == key)
            .map_or_else(|| to_js_string(period), |(_, label)| (*label).to_owned())
    };
    if matches!(
        period.and_then(Value::as_str),
        Some("avontade" | "passivo" | "golpe")
    ) {
        return label(&period_key);
    }
    let quantity = field("quantidade").filter(|v| truthy(v));
    let base = match quantity {
        Some(q) => format!("{}×/{}", to_js_string(Some(q)), label(&period_key)),
        None => format!("por {}", label(&period_key)),
    };
    match field("recarga").filter(|v| truthy(v)) {
        Some(r) => format!("{base} ({})", to_js_string(Some(r))),
        None => base,
    }
}

/// O `title` da linha da Couraça: com perfil da cobertura (o nível e o perfil já estão somados
/// na Absorção) ou sem ele (o perfil entra na conta quando a ficha o disser).
pub fn carapace_title(has_profile: bool) -> &'static str {
    if has_profile {
        "O nível de Couraça da pele (0 a 12) e o perfil da cobertura (R49): já somados na Absorção."
    } else {
        "O nível de Couraça da pele (0 a 12). A ficha ainda não diz o perfil da cobertura (R49), e por isso ele não entra na conta."
    }
}

/// O texto da Couraça no card: o nível e, com perfil, `, <perfil por extenso>` (`3, couro`).
/// Perfil vazio vale sem perfil. **Perfil fora da tabela escreve `, undefined`, como o card
/// da fonte** (paridade: a fonte indexa a tabela e escreve o resultado ausente); o dado de
/// hoje só traz `rigida`, `couro` e `mole`, e a decisão do texto para outro perfil é da tela.
pub fn carapace_text(level: f64, profile: Option<&str>) -> String {
    let mut out = js::number_to_string(level);
    if let Some(key) = profile.filter(|k| !k.is_empty()) {
        out.push_str(", ");
        out.push_str(carapace_profile_label(key).unwrap_or("undefined"));
    }
    out
}

/// O `pn-meta` da linha do poder natural: o uso por extenso e, quando o poder tem
/// `resiste` e não é `nenhum`, ` · resiste <contra o quê>`. Recebe o poder inteiro (o
/// `{ tipo: "natural", usos, resiste, ... }` da criatura).
pub fn natural_meta_text(power: &Value) -> String {
    let mut out = uses_text(power.get("usos").unwrap_or(&Value::Null));
    if let Some(r) = power.get("resiste").filter(|v| truthy(v))
        && r.as_str() != Some("nenhum")
    {
        out.push_str(" · resiste ");
        out.push_str(&resists_label(&to_js_string(Some(r))));
    }
    out
}

/// As três linhas de elemento do card fechado, na ordem em que o card as escreve: a chave
/// do `combate` (`fraquezas`, `resistencias`, `imunidades`), o rótulo e o `title` (a frase
/// de regra, que a tela mostra ao passar o mouse).
pub const ELEMENT_LINES: [(&str, &str, &str); 3] = [
    (
        "fraquezas",
        "Fraqueza",
        "Dano deste tipo não é absorvido por nada (nem armadura, nem Absorção natural, nem Centelha) e é agravado: não fecha com descanso nem com a Habilidade Cura (salvo quando o tipo é a fraqueza da Regeneração da criatura: aí vale a regeneração).",
    ),
    (
        "resistencias",
        "Resiste",
        "Dano deste tipo cai pela metade, arredondando para cima, depois da armadura e antes da Absorção.",
    ),
    ("imunidades", "Imune", "Dano deste tipo é zero."),
];

/// As quatro Virtudes da linha dos traços: a chave **do card** (a Bravura é `valor`, como a
/// fonte a lê), a sigla e o nome.
pub const VIRTUE_LABELS: [(&str, &str, &str); 4] = [
    ("compaixao", "Comp", "Compaixão"),
    ("conviccao", "Conv", "Convicção"),
    ("temperanca", "Temp", "Temperança"),
    ("valor", "Brav", "Bravura"),
];

/// O `title` da linha das Virtudes.
pub const VIRTUES_TITLE: &str = "Virtudes: Compaixão · Convicção · Temperança · Bravura";

/// O valor de um `{expr}` do JSX da fonte como texto: ausente, nulo e booleano não escrevem
/// nada, número e texto saem como o JavaScript os escreve.
fn jsx_text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null | Value::Bool(_)) => String::new(),
        other => to_js_string(other),
    }
}

/// A linha das Virtudes: `Comp 3 · Conv 2 · Temp 4 · Brav 5`, pelas chaves do card
/// (`VIRTUE_LABELS`). Virtude ausente ou nula fica em branco (`Comp  · Conv 2 ...`), como o
/// JSX da fonte; chave que não é das quatro (a `bravura` do card, por exemplo) é ignorada. O
/// card só escreve a linha quando a criatura tem o objeto `virtudes`: sem ele, a tela não
/// chama isto.
pub fn virtues_text(virtues: &Value) -> String {
    VIRTUE_LABELS
        .iter()
        .map(|(key, short, _)| format!("{short} {}", jsx_text(virtues.get(key))))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// A Aparência no card: `N (+M)`, com o modificador da curva do livro (`appearance_mod`) e o
/// sinal de mais quando ele é 0 ou maior; o menos vem no próprio número, como o JavaScript o
/// escreve. Nível fora da curva vale modificador 0.
pub fn appearance_text(rules: &SheetRules, level: f64) -> String {
    let modifier = crate::character::appearance_mod(rules, level, None);
    format!(
        "{} ({}{})",
        js::number_to_string(level),
        if modifier >= 0.0 { "+" } else { "" },
        js::number_to_string(modifier)
    )
}

/// A palavra-marca da classe de um poder sem regra escrita (`sem regra ainda`).
pub const NO_RULE_LABEL: &str = "sem regra ainda";

/// O `title` do selo `.sem-regra` (o que o `BestaCard.astro` e o `FormaCriatura.astro`
/// escrevem quando a classe é [`NO_RULE_LABEL`]).
pub const NO_RULE_TITLE: &str =
    "Este poder ainda não tem regra escrita: o Mestre decide como ele funciona.";

/// O que a linha de um Sentido ou de um Poder escreve depois da descrição, por causa da classe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClassMark {
    /// Nada.
    None,
    /// O texto da classe, com o espaço e os parênteses (` (passiva)`): só os Sentidos o têm.
    Text(String),
    /// O selo (`span.sem-regra` com o `title` de [`NO_RULE_TITLE`] e o texto [`NO_RULE_LABEL`]),
    /// depois de um espaço, quando a classe é exatamente [`NO_RULE_LABEL`].
    Seal,
}

/// A classe de um Sentido: o selo quando é "sem regra ainda", ` (classe)` quando a criatura tem
/// outra classe (verdadeira no JavaScript), nada quando não tem.
pub fn sense_class(class: Option<&Value>) -> ClassMark {
    if class.and_then(Value::as_str) == Some(NO_RULE_LABEL) {
        return ClassMark::Seal;
    }
    match class.filter(|v| truthy(v)) {
        Some(v) => ClassMark::Text(format!(" ({})", to_js_string(Some(v)))),
        None => ClassMark::None,
    }
}

/// A classe de um Poder (`habilidadesEspeciais`): o selo quando é exatamente [`NO_RULE_LABEL`],
/// nada nos outros casos.
pub fn power_class(class: Option<&Value>) -> ClassMark {
    if class.and_then(Value::as_str) == Some(NO_RULE_LABEL) {
        ClassMark::Seal
    } else {
        ClassMark::None
    }
}

/// `stars`: a Ameaça em losangos, `n` cheios e o resto vazios, em seis posições. Acima de
/// 6 a fonte lança erro (`repeat` com número negativo); aqui vale 6 (a Ameaça do dado vai
/// de 1 a 6).
pub fn threat_stars(level: u32) -> String {
    let full = level.min(6);
    let mut out = String::new();
    for _ in 0..full {
        out.push('◆');
    }
    for _ in full..6 {
        out.push('◇');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_locomotion_tables_run_in_parallel() {
        for ((a, _), (b, _)) in LOCOMOTION_MODES.iter().zip(&NO_LOCOMOTION) {
            assert_eq!(a, b);
        }
    }

    #[test]
    fn to_fixed_ties_go_up_like_javascript() {
        assert_eq!(to_fixed_2(0.125), "0.13");
        assert_eq!(to_fixed_2(2.5), "2.50");
        assert_eq!(to_fixed_2(1.005), "1.00"); // o 1.005 é 1.00499...
        assert_eq!(to_fixed_2(3.0), "3.00");
        assert_eq!(comma_fixed(1.5), "1,5");
        assert_eq!(comma_fixed(2.0), "2");
    }

    /// Os valores enormes: os textos são os do `Number.prototype.toFixed(2)` do
    /// Node (conferidos com ele). Abaixo de 1e21 o `toFixed` escreve todos os
    /// dígitos; a partir de 1e21 ele passa a notação científica, como a função.
    #[test]
    fn huge_values_never_take_the_exact_middle_branch() {
        for (x, want) in [
            (2.5e18, "2500000000000000000.00"),
            (2.3e18, "2300000000000000000.00"),
            (1e19, "10000000000000000000.00"),
            (1e20, "100000000000000000000.00"),
            // 9007199254740993 não existe em f64: é 2^53
            (9_007_199_254_740_993.0, "9007199254740992.00"),
            (9_223_372_036_854_775_808.0, "9223372036854775808.00"),
            (18_446_744_073_709_551_616.0, "18446744073709551616.00"),
            (1e21, "1e+21"),
            // negativos: o `toFixed` põe o sinal, e o ramo do meio exato não vale
            (-2.5e18, "-2500000000000000000.00"),
            // a fronteira dos oitavos (2^50): de 2^50 para cima não há meio exato
            (1_125_899_906_842_624.0, "1125899906842624.00"),
        ] {
            assert_eq!(to_fixed_2(x), want, "{x}");
        }
    }
}
