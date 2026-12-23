//! A ficha ou a criatura entra, os números da peça saem.

use std::fmt;
use std::sync::OnceLock;

use centelha_data::Weapon;
use centelha_data::bestiary::Size;
use centelha_engine::js;
use centelha_engine::reach::{NoReach, ReachBlow, ReachBody, ReachRules};
use centelha_engine::sheet::{
    Catalog, SheetTables, TraitKind, derived_terms, for_reading, for_saving, sheet_numbers,
    strength_numbers, trait_value,
};
use centelha_engine::ticks::{BookLine, TickError, weapon_line};
use serde_json::{Value, json};

/// O maior texto de ficha aceito, em bytes.
pub const MAX_SHEET_BYTES: usize = 512 * 1024;
/// O maior número que sai daqui, em centímetros ou em pontos: acima disso a ficha está estragada.
const MAX_WHOLE: f64 = 1_000_000.0;

/// Em metros.
const MAX_HEIGHT: f64 = 10.0;

/// O raio da porção de um enxame, em centímetros: a que enche o espaço de um Médio conta como Médio.
pub const SWARM_RADIUS_CM: u32 = 23;
/// A altura de quem não a diz na ficha e cuja Raça não tem faixa no livro (o humano, o meio-orc), em centímetros.
pub const DEFAULT_HEIGHT_CM: u32 = 170;

/// O raio da base de quem não tem a largura na ficha, em centímetros, pelo Tamanho: a metade da largura mediana do
/// bestiário.
pub fn radius_of(size: Size) -> u32 {
    match size {
        Size::Minuscule => 2,
        Size::Tiny => 6,
        Size::Small => 15,
        Size::Medium => 23,
        Size::Large => 40,
        Size::Huge => 75,
        Size::Immense => 120,
        Size::Colossal => 230,
    }
}

/// A altura de quem não a diz na ficha, em centímetros: o meio da faixa da Raça no livro (`racas.md`).
pub fn height_of(ancestry: &str) -> u32 {
    match ancestry {
        "anao" => 135,
        "elfo" => 155,
        "gnomo" => 115,
        "halfling" => 100,
        "meio-elfo" => 175,
        "orc" => 205,
        _ => DEFAULT_HEIGHT_CM,
    }
}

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

/// Por que um ataque sai sem alcance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WithoutReach {
    /// Tiro, arremesso ou sopro: não é corpo a corpo.
    Ranged,
    /// Corpo a corpo, mas falta o dado: o Mestre é que sabe.
    Unknown,
}

/// Um ataque da peça.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceAttack {
    pub name: String,
    /// A linha do livro; sem ela quando a arma editada não tem linha na tabela.
    pub line: Option<BookLine>,
    /// O alcance de borda a borda, em centímetros.
    pub reach: Result<u32, WithoutReach>,
}

/// O que a peça pede.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceNumbers {
    pub wits: u32,
    pub alertness: u32,
    pub dexterity: u32,
    pub paces: Paces,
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
    /// O enxame: a altura e o alcance da fonte são os de um indivíduo só.
    pub swarm: bool,
    /// O peso que levanta acima da cabeça, em quilos inteiros (para baixo).
    pub overhead_lift: u32,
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
        Ok(Self {
            sheet: SheetTables::new(
                centelha_data::parse_rules(rules).map_err(|x| e(&x))?,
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
        })
    }

    /// Os números da peça de uma ficha, em qualquer das duas formas dela.
    pub fn piece(&self, sheet: &Value) -> Result<PieceNumbers, PieceError> {
        if !sheet.is_object() {
            return Err(PieceError::NotASheet);
        }
        let sheet = &for_reading(self.sheet.catalog(), sheet);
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
        let terms = derived_terms(&self.sheet, sheet);
        let alertness = whole(terms.initiative.alertness, "Prontidão")?;
        let paces = Paces {
            battle: centimeters(terms.movement.battle.result, "Batalha")?,
            dash: centimeters(terms.movement.dash.result, "Arranque")?,
            run: centimeters(terms.movement.run.result, "Corrida")?,
        };
        let written = height(self.sheet.catalog(), sheet)
            .map(|h| centimeters_up(h, 1, "altura"))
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
        let attacks = vec![self.attack(sheet, &body)?];
        Ok(PieceNumbers {
            wits,
            alertness,
            dexterity,
            paces,
            mode: "terra".into(),
            support: "bipede".into(),
            radius: radius_of(ancestry.and_then(|a| a.size).unwrap_or(Size::Medium)),
            height,
            assumed_height: written.is_none(),
            swarm: false,
            overhead_lift: kilos(strength_numbers(&self.sheet, sheet).overhead)?,
            reach: self.piece_reach(&attacks, &body)?,
            attacks,
        })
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

    fn attack(&self, sheet: &Value, body: &ReachBody<'_>) -> Result<PieceAttack, PieceError> {
        let hands = sheet_numbers(&self.sheet, sheet).hands;
        let weapon = &hands.attack_weapon;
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
        let reach = match self.reach.attack(body, blow) {
            Ok(m) => Ok(centimeters(m, "alcance")?),
            Err(NoReach::Ranged) => Err(WithoutReach::Ranged),
            Err(NoReach::NoMeasure | NoReach::UnknownWeapon) => Err(WithoutReach::Unknown),
        };
        Ok(PieceAttack {
            name: text("nome").unwrap_or_default().to_owned(),
            line,
            reach,
        })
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
        .filter(|h| *h > 0.0 && *h < MAX_HEIGHT)
}

/// Metros em centímetros inteiros. O passo da ficha tem no máximo duas casas; o que sobra é o erro da conta em `f64`.
pub(crate) fn centimeters(meters: f64, what: &'static str) -> Result<u32, PieceError> {
    whole(js::round(meters * 100.0), what)
}

/// Metros divididos por `parts`, em centímetros inteiros, para cima. A conta passa por décimos de milímetro inteiros: o
/// menor corpo do bestiário tem 1,5 mm, e o erro do `f64` não sobe um centímetro.
pub(crate) fn centimeters_up(
    meters: f64,
    parts: u32,
    what: &'static str,
) -> Result<u32, PieceError> {
    Ok(whole(js::round(meters * 10_000.0), what)?.div_ceil(100 * parts))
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
        json!({
            "nome": a.name,
            "regua": a.line.map(|l| [l.windup, l.blow, l.recovery]),
            "distancia": a.reach == Err(WithoutReach::Ranged),
            "recarga": a.line.is_some_and(|l| l.reload),
            "alcance": a.reach.ok(),
        })
    });
    json!({
        "v": 1,
        "raciocinio": n.wits,
        "prontidao": n.alertness,
        "destreza": n.dexterity,
        "passos": {"batalha": n.paces.battle, "arranque": n.paces.dash, "corrida": n.paces.run},
        "raio": n.radius,
        "altura": n.height,
        "apoio": n.support,
        "fah": n.overhead_lift,
        "alcance": n.reach,
        "ataques": attacks.collect::<Vec<_>>(),
        "avisos": warnings(n),
    })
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
        if a.line.is_none() {
            out.push(json!({"codigo": "ataque_sem_regua", "ataque": a.name}));
        }
    }
    out
}
