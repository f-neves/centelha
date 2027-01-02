//! A ficha ou a criatura entra, os números da peça saem.

use std::fmt;
use std::sync::OnceLock;

use centelha_data::bestiary::Size;
use centelha_data::{Rules, Weapon};
use centelha_engine::body::{DEFAULT_HEIGHT_CM, cm_up, height_of, radius_of};
use centelha_engine::character::death_limit;
use centelha_engine::collate::fold;
use centelha_engine::js;
use centelha_engine::reach::{NoReach, ReachBlow, ReachBody, ReachRules};
use centelha_engine::sheet::{
    ABOVE_SPARK, Catalog, HandSet, MAX_SPARK_LEVEL, SheetTables, TraitKind, active_hand_set,
    attack_damage_text, attack_text, derived_terms, for_reading, for_saving, is_fast_projectile,
    lit_sheet, other_use, other_use_hands, player_mass, sheet_flurry_cap, sheet_numbers,
    sheet_time_class, strength_numbers, trait_value,
};
use centelha_engine::ticks::{BookLine, TickError, weapon_line};
use centelha_engine::timeline::TimeClass;
use serde_json::{Value, json};

/// O maior texto de ficha aceito, em bytes.
pub const MAX_SHEET_BYTES: usize = 512 * 1024;
/// O maior número que sai daqui, em centímetros ou em pontos: acima disso a ficha está estragada.
const MAX_WHOLE: f64 = 1_000_000.0;

/// A maior Vida que o combate guarda (`HP_MAX` do `centelha-grid`).
const MAX_LIFE: u32 = 10_000;
/// A altura que vale numa ficha, em metros. Fora daí é erro de quem a escreveu: entra a da Raça, com o aviso.
const HEIGHT: std::ops::RangeInclusive<f64> = 0.5..=3.0;
/// A maior massa de um personagem, em quilos.
const MAX_MASS: f64 = 300.0;
/// O teto natural de um Atributo ou de uma Habilidade. O do Atributo sobe com a Raça e com a Centelha: é o maior entre
/// 6 com o que a Raça soma ou tira e 3 + Centelha (o capítulo dos Atributos, "Acima de 6"). O da Habilidade só subiria
/// com Centelha 7, e a ficha para na 6.
const TRAIT_CAP: u32 = 6;
/// O maior nome de ataque, em letras.
const MAX_NAME: usize = 80;
/// O maior número de dados, ou de fixo, de uma rolagem: acima disso a arma da ficha está estragada.
const MAX_ROLL: f64 = 1_000.0;
/// O que o nome do ataque ganha no outro uso da arma.
const THROWN: &str = " (no arremesso)";
const IN_HAND: &str = " (na mão)";

/// Os nove Atributos e as Habilidades que entram nas contas da peça. O jogador grava a própria ficha direto no banco: sem o teto, ele poria uma
/// peça de dez metros de passo.
const TRAITS: [(TraitKind, &str, &str); 14] = [
    (TraitKind::Attribute, "raciocinio", "Raciocínio"),
    (TraitKind::Attribute, "destreza", "Destreza"),
    (TraitKind::Attribute, "forca", "Força"),
    (TraitKind::Attribute, "vigor", "Vigor"),
    (TraitKind::Attribute, "influencia", "Influência"),
    (TraitKind::Attribute, "perspicacia", "Perspicácia"),
    (TraitKind::Attribute, "compostura", "Compostura"),
    (TraitKind::Attribute, "percepcao", "Percepção"),
    (TraitKind::Attribute, "inteligencia", "Inteligência"),
    (TraitKind::Skill, "prontidao", "Prontidão"),
    (TraitKind::Skill, "atletismo", "Atletismo"),
    (TraitKind::Secondary, "atletismo", "Atletismo"),
    (TraitKind::Secondary, "halterofilismo", "Halterofilismo"),
    (TraitKind::Secondary, "musculatura", "Musculatura"),
];

macro_rules! content {
    ($file:literal) => {
        include_str!(concat!(env!("OUT_DIR"), "/", $file))
    };
}

/// As tabelas do livro que as contas leem.
#[derive(Debug)]
pub struct Tables {
    pub(crate) sheet: SheetTables,
    pub(crate) weapons: Vec<Weapon>,
    pub(crate) rules: Rules,
    reach: ReachRules,
}

/// Por que a ficha não dá uma peça.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PieceError {
    /// O texto passa de [`MAX_SHEET_BYTES`].
    TooLong,
    /// O texto não é um objeto JSON.
    NotASheet,
    /// A ficha não tem o Atributo: está vazia ou por preencher.
    Missing(&'static str),
    /// Um número quebrado, negativo ou grande demais.
    BadNumber(&'static str),
    /// O traço passa do teto da ficha.
    AboveCap(&'static str, u32),
    /// O bestiário não tem a criatura.
    UnknownCreature,
    /// O catálogo embutido não abre (não acontece com o conteúdo conferido).
    Tables(String),
}

impl PieceError {
    /// O código para o servidor.
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooLong => "ficha_longa_demais",
            Self::NotASheet => "ficha_invalida",
            Self::Missing(_) => "ficha_incompleta",
            Self::BadNumber(_) => "ficha_numero_invalido",
            Self::AboveCap(..) => "ficha_acima_do_teto",
            Self::UnknownCreature => "criatura_desconhecida",
            Self::Tables(_) => "tabelas_invalidas",
        }
    }
}

impl fmt::Display for PieceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong => f.write_str("a ficha é longa demais"),
            Self::NotASheet => f.write_str("o texto não é uma ficha"),
            Self::Missing(what) => write!(f, "a ficha não tem {what}"),
            Self::BadNumber(what) => write!(f, "o número de {what} não serve"),
            Self::AboveCap(what, cap) => {
                write!(f, "{what} passa do teto da ficha, que é {cap}")
            }
            Self::UnknownCreature => f.write_str("o bestiário não tem esta criatura"),
            Self::Tables(e) => write!(f, "as tabelas não abrem: {e}"),
        }
    }
}

impl std::error::Error for PieceError {}

/// Os passos por Tick, em centímetros.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paces {
    pub battle: u32,
    pub dash: u32,
    pub run: u32,
}

/// Como a peça anda na parede.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Climbing {
    /// Sem o de Arranque ou o de Corrida na fonte, vale o de Batalha.
    pub paces: Paces,
    /// Também anda no teto.
    pub ceiling: bool,
}

/// Por que um ataque sai sem alcance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WithoutReach {
    /// Tiro, arremesso ou sopro: não é corpo a corpo.
    Ranged,
    /// Corpo a corpo, mas falta o dado: o Mestre é que sabe.
    Unknown,
}

/// Uma rolagem por escrito, como a ficha resumida ou o cartão do bestiário a mostra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Roll {
    /// Nenhuma tela diz: o campo não sai, como na peça posta antes de ele existir.
    Unknown,
    /// O ataque não tem esta rolagem: sai `null`.
    Without,
    Text(String),
}

/// Um ataque da peça.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceAttack {
    pub name: String,
    /// A linha do livro; sem ela quando a arma editada não tem linha na tabela.
    pub line: Option<BookLine>,
    /// O alcance de borda a borda, em centímetros.
    pub reach: Result<u32, WithoutReach>,
    /// A arma da ficha tem o nome ou a origem de uma do livro, com outra classe, Velocidade, acerto ou dano.
    pub unlike_the_book: bool,
    /// Quantos golpes a Rajada com ele dá, pela classe (`combate.rajada.teto`); 1 em quem não faz Rajada.
    pub flurry_cap: u32,
    /// O tiro que só se defende com a Esquiva ou com o escudo hábil. O arremesso não é.
    pub fast_projectile: bool,
    /// A jogada de ataque. Na criatura que veste armadura, sem ela.
    pub roll: Roll,
    /// A jogada com a armadura vestida, só na criatura que veste uma.
    pub roll_in_armor: Roll,
    pub damage: Roll,
}

/// A Vida da peça.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Life {
    pub max: u32,
    /// A metade, para o limite da morte: a que não é exata sobe com Centelha e desce sem ela.
    pub half: u32,
}

/// O que a peça pede.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceNumbers {
    pub wits: u32,
    pub alertness: u32,
    pub dexterity: u32,
    pub paces: Paces,
    /// Só na criatura que a fonte diz que escala.
    pub climbing: Option<Climbing>,
    /// O deslocamento de onde os passos vêm: `terra`, `voo` ou `nado`.
    pub mode: String,
    /// `bipede`, `quadrupede` ou `outro`.
    pub support: String,
    /// O raio da base, em centímetros, no mínimo 1: a metade da largura do corpo. Sem ela, o do Tamanho
    /// ([`radius_of`]).
    pub radius: u32,
    /// Em centímetros, para cima, no mínimo 1 (o Grid não aceita a peça sem altura).
    pub height: u32,
    /// A ficha não diz a altura, e entrou a da Raça ([`height_of`]).
    pub assumed_height: bool,
    /// O enxame: a altura e o alcance da fonte são os de um indivíduo só. Ele ataca ocupando o espaço do alvo
    /// (combate.md, "Enxame"), e não precisa de alcance: o que falta sai zero.
    pub swarm: bool,
    /// O peso que levanta acima da cabeça, em quilos inteiros (para baixo).
    pub overhead_lift: u32,
    /// `None` em quem não tem Vida, ou a tem quebrada ou fora do que o combate guarda (1 a 10.000).
    pub life: Option<Life>,
    /// O alcance da peça, em centímetros: o do ataque de corpo a corpo que chega mais longe, ou o do corpo sozinho em
    /// quem não tem nenhum (só o arco na mão). `None` sem a medida do corpo, ou se a conta dá zero.
    pub reach: Option<u32>,
    pub attacks: Vec<PieceAttack>,
}

impl Tables {
    /// As tabelas do conteúdo embutido.
    pub fn embedded() -> Result<Self, PieceError> {
        let e = |e: &dyn fmt::Display| PieceError::Tables(e.to_string());
        let (rules, weapons) = (content!("regras.json"), content!("armas.json"));
        let parsed = centelha_data::parse_rules(rules).map_err(|x| e(&x))?;
        Ok(Self {
            sheet: SheetTables::new(
                parsed.sheet.clone(),
                centelha_data::parse_ancestries(content!("racas.json")).map_err(|x| e(&x))?,
                Catalog::from_json(
                    weapons,
                    content!("armaduras.json"),
                    content!("escudos.json"),
                )
                .map_err(|x| e(&x))?,
            ),
            weapons: centelha_data::parse_weapons(weapons).map_err(|x| e(&x))?,
            reach: ReachRules::from_json(rules).map_err(PieceError::Tables)?,
            rules: parsed,
        })
    }

    /// Os números da peça de uma ficha, em qualquer das duas formas dela.
    pub fn piece(&self, sheet: &Value) -> Result<PieceNumbers, PieceError> {
        if !sheet.is_object() {
            return Err(PieceError::NotASheet);
        }
        let sheet = &for_reading(self.sheet.catalog(), sheet);
        self.within_the_caps(sheet)?;
        let sheet = &lit_sheet(&self.sheet, sheet);
        let attribute = |id: &str, name: &'static str| {
            // O zero escrito vale; a ficha por preencher não tem a chave.
            match sheet.get("attrs").and_then(|a| a.get(id)) {
                None | Some(Value::Null) => Err(PieceError::Missing(name)),
                Some(_) => whole(trait_value(sheet, TraitKind::Attribute, id), name),
            }
        };
        let (wits, dexterity) = (
            attribute("raciocinio", "Raciocínio")?,
            attribute("destreza", "Destreza")?,
        );
        attribute("forca", "Força")?;
        // sem o Vigor escrito, como na improvisada, a conta daria a Vida de um Vigor zero que ninguém disse
        let has_stamina = attribute("vigor", "Vigor").is_ok();
        let terms = derived_terms(&self.sheet, sheet);
        // a armadura editada com Penalidade negativa daria passo a mais
        if terms.movement.penalty < 0.0 {
            return Err(PieceError::BadNumber("Penalidade"));
        }
        let alertness = whole(terms.initiative.alertness, "Prontidão")?;
        let paces = Paces {
            battle: centimeters(terms.movement.battle.result, "Batalha")?,
            dash: centimeters(terms.movement.dash.result, "Arranque")?,
            run: centimeters(terms.movement.run.result, "Corrida")?,
        };
        let written = height(self.sheet.catalog(), sheet)
            .map(|h| centimeters_up(h, "altura"))
            .transpose()?;
        let ancestry = self
            .sheet
            .ancestry_of(sheet.get("raca").unwrap_or(&Value::Null));
        let height = written
            .unwrap_or_else(|| ancestry.map_or(DEFAULT_HEIGHT_CM, |a| height_of(&a.id)))
            .max(1);
        let body = ReachBody {
            support: Some("bipede"),
            height: Some(f64::from(height) / 100.0),
            length: None,
        };
        let attacks = self.attacks(sheet, &body, has_stamina)?;
        Ok(PieceNumbers {
            wits,
            alertness,
            dexterity,
            paces,
            climbing: None,
            mode: "terra".into(),
            support: "bipede".into(),
            radius: radius_of(ancestry.and_then(|a| a.size).unwrap_or(Size::Medium)),
            height,
            assumed_height: written.is_none(),
            swarm: false,
            overhead_lift: kilos(strength_numbers(&self.sheet, sheet).overhead)?,
            life: self.life(
                has_stamina.then_some(terms.hit_points.total),
                trait_value(sheet, TraitKind::Spark, "centelha"),
            ),
            reach: self.piece_reach(&attacks, &body)?,
            attacks,
        })
    }

    /// A Vida com a metade dela, pela conta do limite da morte. A que não serve fica de fora, sem recusar a peça.
    pub(crate) fn life(&self, hp: Option<f64>, spark: f64) -> Option<Life> {
        let max = whole(hp?, "Vida").ok()?;
        let limit = death_limit(self.sheet.rules(), hp, Some(spark))?;
        let half = whole(-limit, "Vida").ok()?;
        (1..=MAX_LIFE).contains(&max).then_some(Life { max, half })
    }

    /// Os traços que as contas leem são inteiros e cabem no teto do livro, e a massa é a de uma pessoa.
    fn within_the_caps(&self, sheet: &Value) -> Result<(), PieceError> {
        let ancestry = self
            .sheet
            .ancestry_of(sheet.get("raca").unwrap_or(&Value::Null));
        let spark = whole(trait_value(sheet, TraitKind::Spark, "centelha"), "Centelha")?;
        if spark > MAX_SPARK_LEVEL {
            return Err(PieceError::AboveCap("Centelha", MAX_SPARK_LEVEL));
        }
        for (kind, id, name) in TRAITS {
            let value = whole(trait_value(sheet, kind, id), name)?;
            let cap = if kind == TraitKind::Attribute {
                // Acima do teto da Centelha de agora o ponto só está apagado ([`lit_sheet`]); acima do teto da
                // Centelha mais alta, nenhuma ficha chegou.
                let racial = ancestry.and_then(|a| a.attribute(id)).unwrap_or(0.0);
                whole(f64::from(TRAIT_CAP) + racial, name)?.max(ABOVE_SPARK + MAX_SPARK_LEVEL)
            } else {
                TRAIT_CAP
            };
            if value > cap {
                return Err(PieceError::AboveCap(name, cap));
            }
        }
        if player_mass(&self.sheet, sheet) > MAX_MASS {
            return Err(PieceError::BadNumber("massa"));
        }
        Ok(())
    }

    /// O alcance da peça, pelos ataques dela e pelo corpo.
    pub(crate) fn piece_reach(
        &self,
        attacks: &[PieceAttack],
        body: &ReachBody<'_>,
    ) -> Result<Option<u32>, PieceError> {
        let reach = match attacks.iter().filter_map(|a| a.reach.ok()).max() {
            Some(cm) => Some(cm),
            None => self
                .reach
                .attack(body, ReachBlow::Unarmed)
                .ok()
                .map(|m| centimeters(m, "alcance"))
                .transpose()?,
        };
        Ok(reach.filter(|cm| *cm > 0))
    }

    /// Os ataques da ficha: o da arma em uso e, logo depois, o do outro uso dela (a de mão arremessada, a azagaia na
    /// mão), quando a tabela do livro tem a linha dele, como a ficha mostra. A jogada e o dano saem nos dois, e só
    /// na ficha preenchida (`filled`): na improvisada, a Força e a Habilidade seriam um zero que ninguém disse.
    fn attacks(
        &self,
        sheet: &Value,
        body: &ReachBody<'_>,
        filled: bool,
    ) -> Result<Vec<PieceAttack>, PieceError> {
        let hands = sheet_numbers(&self.sheet, sheet).hands;
        let weapon = &hands.attack_weapon;
        let mut first = self.attack(weapon, body)?;
        first.unlike_the_book =
            self.unlike_the_book(sheet, hands.main_hand.weapon.as_ref(), &first.name);
        if filled {
            (first.roll, first.damage) = rolls(&hands);
        }
        let mut attacks = vec![first];
        if let Some((item, use_of)) = other_use(self.sheet.rules(), weapon) {
            // o aviso da arma editada fica só no primeiro: a arma é a mesma
            let mut other = self.attack(&item, body)?;
            if other.line.is_some() {
                let thrown = other.reach == Err(WithoutReach::Ranged);
                let how = if thrown { THROWN } else { IN_HAND };
                if let Some(hands) = filled
                    .then(|| other_use_hands(sheet, &hands, use_of))
                    .flatten()
                {
                    (other.roll, other.damage) = rolls(&hands);
                }
                let name: String = other
                    .name
                    .chars()
                    .take(MAX_NAME - how.chars().count())
                    .collect();
                other.name = format!("{}{how}", name.trim_end());
                attacks.push(other);
            }
        }
        Ok(attacks)
    }

    fn attack(&self, weapon: &Value, body: &ReachBody<'_>) -> Result<PieceAttack, PieceError> {
        let text = |k: &str| weapon.get(k).and_then(Value::as_str);
        let line = self.weapon_line(weapon)?;
        let blow = if text("id") == Some("desarmado") {
            ReachBlow::Unarmed
        } else {
            ReachBlow::Weapon {
                class: text("classe").unwrap_or_default(),
                speed: weapon
                    .get("ticks")
                    .and_then(Value::as_f64)
                    .unwrap_or_default(),
                size: None,
            }
        };
        // Quem diz se é tiro é a classe de tempo, a mesma da linha e do teto: a arma feita à mão pode não trazer a
        // classe escrita.
        let ranged = matches!(
            sheet_time_class(&self.weapons, weapon),
            TimeClass::Ranged | TimeClass::Thrown
        );
        let reach = match self.reach.attack(body, blow) {
            _ if ranged => Err(WithoutReach::Ranged),
            Ok(m) => Ok(centimeters(m, "alcance")?),
            Err(NoReach::Ranged) => Err(WithoutReach::Ranged),
            Err(NoReach::NoMeasure | NoReach::UnknownWeapon) => Err(WithoutReach::Unknown),
        };
        let name = attack_name(text("nome").unwrap_or_default());
        Ok(PieceAttack {
            line,
            reach,
            unlike_the_book: false,
            name,
            flurry_cap: self.flurry_cap(weapon)?,
            fast_projectile: ranged && is_fast_projectile(weapon),
            roll: Roll::Unknown,
            roll_in_armor: Roll::Unknown,
            damage: Roll::Unknown,
        })
    }

    /// A arma guardada na ficha manda mais que a do livro, e pode ter sido editada de boa-fé: a peça a aceita, e o
    /// Mestre fica sabendo. A do livro é a do `ref`, e também a que tem o nome que o Mestre vai ler (`shown`), sem
    /// diferença de maiúscula nem de acento: a `origem` de dentro do item é de quem escreveu a ficha, e não serve de
    /// prova.
    fn unlike_the_book(&self, sheet: &Value, weapon: Option<&Value>, shown: &str) -> bool {
        let Some(weapon) = weapon else {
            return false;
        };
        let catalog = self.sheet.catalog();
        let set = active_hand_set(&self.sheet, sheet);
        let by_ref = set
            .pointer("/habil/ref")
            .and_then(Value::as_str)
            .and_then(|r| catalog.weapon(r.strip_prefix("a:")?));
        let by_name = self
            .weapons
            .iter()
            .find(|w| same_name(&w.name, shown) || same_name(&w.id, shown))
            .and_then(|w| catalog.weapon(&w.id));
        let text = |w: &Value, k: &str| w.get(k).and_then(Value::as_str).map(str::to_owned);
        let number = |w: &Value, k: &str| w.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        by_ref.into_iter().chain(by_name).any(|book| {
            ["classe", "tipoDano"]
                .iter()
                .any(|k| text(weapon, k) != text(book, k))
                || ["ticks", "dado", "danoBonus", "acerto"]
                    .iter()
                    .any(|k| (number(weapon, k) - number(book, k)).abs() > 1e-9)
        })
    }

    /// O teto da Rajada de uma arma, o mesmo que a ficha mostra.
    pub(crate) fn flurry_cap(&self, weapon: &Value) -> Result<u32, PieceError> {
        let cap = sheet_flurry_cap(self.sheet.rules(), &self.weapons, weapon);
        whole(cap.max(1.0), "teto da Rajada")
    }

    /// A linha do livro de uma arma, ou `None` na arma editada que a tabela não tem.
    pub(crate) fn weapon_line(&self, weapon: &Value) -> Result<Option<BookLine>, PieceError> {
        match weapon_line(self.sheet.rules(), &self.weapons, weapon) {
            Ok(line) => Ok(Some(line)),
            Err(TickError::NoBookLine) => Ok(None),
            Err(_) => Err(PieceError::BadNumber("Velocidade da arma")),
        }
    }
}

/// A altura da ficha, em metros: a do corpo, ou a do texto da identidade ("1,74 m"), como a ficha a grava. A que não
/// cabe em [`MAX_HEIGHT`] é texto em outra unidade, e conta como altura que falta.
fn height(catalog: &Catalog, sheet: &Value) -> Option<f64> {
    for_saving(catalog, sheet)
        .get("corpo")?
        .get("altura")?
        .as_f64()
        .filter(|h| HEIGHT.contains(h))
}

/// A jogada e o dano de um uso da arma, nos textos da ficha resumida. A arma é de quem escreveu a ficha: o que não é
/// número fica de fora, e nenhum texto dela passa.
fn rolls(hands: &HandSet) -> (Roll, Roll) {
    let fits = |v: f64| v.abs() <= MAX_ROLL;
    let roll = if fits(hands.dice) && fits(hands.flat) {
        Roll::Text(attack_text(hands))
    } else {
        Roll::Unknown
    };
    let weapon = &hands.attack_weapon;
    let die_fits = match weapon.get("dado") {
        Some(Value::Number(n)) => n
            .as_f64()
            .is_some_and(|d| d.fract() == 0.0 && (0.0..=MAX_ROLL).contains(&d)),
        // a ficha antiga pode ter o número em texto
        Some(Value::String(d)) => {
            (1..=3).contains(&d.len()) && d.bytes().all(|b| b.is_ascii_digit())
        }
        _ => false,
    };
    let text = attack_damage_text(hands);
    let damage = if text.is_empty() {
        Roll::Without
    } else if die_fits && hands.versions.iter().all(|v| fits(v.bonus)) {
        Roll::Text(text)
    } else {
        Roll::Unknown
    };
    (roll, damage)
}

/// O nome da arma é de quem escreveu a ficha: sai cortado, aparado, com um espaço só entre as palavras, sem caractere de
/// controle, sem quebra de linha e sem os que não se veem ([`unseen`]). O HTML quem escapa é a tela.
fn attack_name(text: &str) -> String {
    let seen: String = text
        .chars()
        .filter(|c| !c.is_control() && !unseen(*c))
        .collect();
    let spaced = seen.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = spaced.chars().take(MAX_NAME).collect();
    cut.trim_end().to_owned()
}

/// Os caracteres que mudam o nome sem aparecer: os que o Unicode manda ignorar ao desenhar (`Default_Ignorable`: os de
/// direção, os de largura zero, as etiquetas e os seletores de variante), as quebras de linha dele e o braile vazio. Com
/// um deles no meio, o Mestre leria o nome de uma arma do livro que a comparação não acharia.
fn unseen(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fff8}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

/// Se dois nomes se leem iguais: sem diferença de maiúscula nem de acento, venha ele na letra ou solto depois dela. A
/// letra parecida de outro alfabeto fica de fora.
fn same_name(a: &str, b: &str) -> bool {
    let key = |s: &str| -> String {
        s.chars()
            .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
            .map(fold)
            .collect()
    };
    key(a) == key(b)
}

/// Metros em centímetros inteiros. O passo da ficha tem no máximo duas casas; o que sobra é o erro da conta em `f64`.
pub(crate) fn centimeters(meters: f64, what: &'static str) -> Result<u32, PieceError> {
    whole(js::round(meters * 100.0), what)
}

/// Metros em centímetros inteiros, para cima.
pub(crate) fn centimeters_up(meters: f64, what: &'static str) -> Result<u32, PieceError> {
    cm_up(meters).ok_or(PieceError::BadNumber(what))
}

/// Quilos inteiros, para baixo; o negativo é zero.
pub(crate) fn kilos(kg: f64) -> Result<u32, PieceError> {
    whole(js::max(0.0, kg).floor(), "levantar acima da cabeça")
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "o valor já foi conferido: inteiro, de 0 a MAX_WHOLE"
)]
pub(crate) fn whole(v: f64, what: &'static str) -> Result<u32, PieceError> {
    if (0.0..=MAX_WHOLE).contains(&v) && v.fract() == 0.0 {
        Ok(v as u32)
    } else {
        Err(PieceError::BadNumber(what))
    }
}

/// As tabelas embutidas, abertas uma vez.
pub(crate) fn tables() -> Result<&'static Tables, PieceError> {
    static TABLES: OnceLock<Result<Tables, PieceError>> = OnceLock::new();
    TABLES
        .get_or_init(Tables::embedded)
        .as_ref()
        .map_err(Clone::clone)
}

/// A peça de uma ficha: os números com os avisos ao Mestre, ou o erro, no JSON do `CONTRACTS.md`.
pub fn from_sheet_json(text: &str) -> String {
    let numbers = || {
        if text.len() > MAX_SHEET_BYTES {
            return Err(PieceError::TooLong);
        }
        let sheet: Value = serde_json::from_str(text).map_err(|_| PieceError::NotASheet)?;
        tables()?.piece(&sheet)
    };
    answer(&numbers())
}

/// A resposta em JSON: os números com os avisos ao Mestre, ou `{"erro": código, "detalhe": frase}`.
pub(crate) fn answer(numbers: &Result<PieceNumbers, PieceError>) -> String {
    match numbers {
        Ok(n) => to_json(n),
        Err(e) => json!({"v": 1, "erro": e.code(), "detalhe": e.to_string()}),
    }
    .to_string()
}

fn to_json(n: &PieceNumbers) -> Value {
    let attacks = n.attacks.iter().map(|a| {
        let mut out = json!({
            "nome": a.name,
            "regua": a.line.map(|l| [l.windup, l.blow, l.recovery]),
            "distancia": a.reach == Err(WithoutReach::Ranged),
            "recarga": a.line.is_some_and(|l| l.reload),
            "alcance": a.reach.ok(),
            "teto": a.flurry_cap,
            "projetil_rapido": a.fast_projectile,
            "no_espaco": n.swarm && a.reach != Err(WithoutReach::Ranged),
        });
        for (key, roll) in [
            ("jogada", &a.roll),
            ("jogada_vestida", &a.roll_in_armor),
            ("dano", &a.damage),
        ] {
            match roll {
                Roll::Unknown => {}
                Roll::Without => out[key] = Value::Null,
                Roll::Text(text) => out[key] = json!(text),
            }
        }
        out
    });
    let mut out = json!({
        "v": 1,
        "raciocinio": n.wits,
        "prontidao": n.alertness,
        "destreza": n.dexterity,
        "passos": {"batalha": n.paces.battle, "arranque": n.paces.dash, "corrida": n.paces.run},
        "raio": n.radius,
        "altura": n.height,
        "apoio": n.support,
        "fah": n.overhead_lift,
        "vida": n.life.map(|l| json!({"maxima": l.max, "metade": l.half})),
        "alcance": n.reach,
        "ataques": attacks.collect::<Vec<_>>(),
        "avisos": warnings(n),
    });
    if let Some(Climbing { paces, ceiling }) = n.climbing {
        out["escalada"] = json!({"batalha": paces.battle, "arranque": paces.dash, "corrida": paces.run, "teto": ceiling});
    }
    out
}

/// O que a peça não sabe e o Mestre precisa decidir.
fn warnings(n: &PieceNumbers) -> Vec<Value> {
    let mut out = Vec::new();
    if n.assumed_height {
        out.push(json!({"codigo": "altura_padrao"}));
    }
    if n.swarm {
        out.push(json!({"codigo": "corpo_de_um_individuo"}));
    }
    if n.mode != "terra" {
        out.push(json!({"codigo": "passos_de_outro_modo", "modo": n.mode}));
    }
    if n.attacks.is_empty() {
        out.push(json!({"codigo": "sem_ataque"}));
    }
    if n.reach.is_none() {
        out.push(json!({"codigo": "sem_alcance"}));
    }
    for a in &n.attacks {
        if a.reach == Err(WithoutReach::Unknown) {
            out.push(json!({"codigo": "ataque_sem_alcance", "ataque": a.name}));
        }
        if a.unlike_the_book {
            out.push(json!({"codigo": "arma_diferente_do_livro", "ataque": a.name}));
        }
        if a.line.is_none() {
            out.push(json!({"codigo": "ataque_sem_regua", "ataque": a.name}));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Life, PieceError, tables};

    /// A Vida que falta, a quebrada e a que o combate não guarda ficam de fora, e a peça segue.
    #[test]
    fn a_life_that_does_not_fit_is_left_out() -> Result<(), PieceError> {
        let t = tables()?;
        let bad = [
            0.0,
            -3.0,
            0.5,
            26.5,
            10_001.0,
            1e12,
            f64::NAN,
            f64::INFINITY,
        ];
        for hp in bad.map(Some).into_iter().chain([None]) {
            assert_eq!(t.life(hp, 1.0), None, "{hp:?}");
        }
        for (hp, spark, max, half) in [
            (1.0, 0.0, 1, 0),
            (1.0, 1.0, 1, 1),
            (10_000.0, 0.0, 10_000, 5_000),
        ] {
            assert_eq!(t.life(Some(hp), spark), Some(Life { max, half }));
        }
        Ok(())
    }
}
