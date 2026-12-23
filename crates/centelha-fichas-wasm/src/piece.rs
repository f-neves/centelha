//! A ficha entra, os números da peça saem.

use std::fmt;
use std::sync::OnceLock;

use centelha_data::Weapon;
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

macro_rules! content {
    ($file:literal) => {
        include_str!(concat!("../../../content/data/", $file))
    };
}

/// As tabelas do livro que as contas leem.
#[derive(Debug)]
pub struct Tables {
    sheet: SheetTables,
    weapons: Vec<Weapon>,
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

/// O ataque com o que está na mão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceAttack {
    pub name: String,
    /// A linha do livro; sem ela quando a arma editada não tem linha na tabela.
    pub line: Option<BookLine>,
    /// O alcance de borda a borda, em centímetros; sem ele no tiro, no arremesso, e na ficha sem altura.
    pub reach: Option<u32>,
}

/// O que a peça pede.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceNumbers {
    pub wits: u32,
    pub alertness: u32,
    pub dexterity: u32,
    pub paces: Paces,
    /// A altura em centímetros, se a ficha a diz.
    pub height: Option<u32>,
    /// O peso que levanta acima da cabeça, em quilos inteiros (para baixo).
    pub overhead_lift: u32,
    pub attack: PieceAttack,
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
        let height = height(self.sheet.catalog(), sheet);
        let lift = js::max(0.0, strength_numbers(&self.sheet, sheet).overhead).floor();
        Ok(PieceNumbers {
            wits,
            alertness,
            dexterity,
            paces,
            height: height.map(|h| centimeters(h, "altura")).transpose()?,
            overhead_lift: whole(lift, "levantar acima da cabeça")?,
            attack: self.attack(sheet, height)?,
        })
    }

    fn attack(&self, sheet: &Value, height: Option<f64>) -> Result<PieceAttack, PieceError> {
        let hands = sheet_numbers(&self.sheet, sheet).hands;
        let weapon = &hands.attack_weapon;
        let text = |k: &str| weapon.get(k).and_then(Value::as_str);
        let line = match weapon_line(self.sheet.rules(), &self.weapons, weapon) {
            Ok(line) => Some(line),
            Err(TickError::NoBookLine) => None,
            Err(_) => return Err(PieceError::BadNumber("Velocidade da arma")),
        };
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
        let body = ReachBody {
            support: Some("bipede"),
            height,
            length: None,
        };
        let reach = match self.reach.attack(&body, blow) {
            Ok(m) => Some(centimeters(m, "alcance")?),
            Err(NoReach::Ranged | NoReach::NoMeasure | NoReach::UnknownWeapon) => None,
        };
        Ok(PieceAttack {
            name: text("nome").unwrap_or_default().to_owned(),
            line,
            reach,
        })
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
fn centimeters(meters: f64, what: &'static str) -> Result<u32, PieceError> {
    whole(js::round(meters * 100.0), what)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "o valor já foi conferido: inteiro, de 0 a MAX_WHOLE"
)]
fn whole(v: f64, what: &'static str) -> Result<u32, PieceError> {
    if (0.0..=MAX_WHOLE).contains(&v) && v.fract() == 0.0 {
        Ok(v as u32)
    } else {
        Err(PieceError::BadNumber(what))
    }
}

/// A resposta em JSON: os números, ou `{"erro": código, "detalhe": frase}`.
pub fn from_sheet_json(text: &str) -> String {
    static TABLES: OnceLock<Result<Tables, PieceError>> = OnceLock::new();
    let numbers = || {
        if text.len() > MAX_SHEET_BYTES {
            return Err(PieceError::TooLong);
        }
        let sheet: Value = serde_json::from_str(text).map_err(|_| PieceError::NotASheet)?;
        TABLES
            .get_or_init(Tables::embedded)
            .as_ref()
            .map_err(Clone::clone)?
            .piece(&sheet)
    };
    match numbers() {
        Ok(n) => to_json(&n),
        Err(e) => json!({"v": 1, "erro": e.code(), "detalhe": e.to_string()}),
    }
    .to_string()
}

fn to_json(n: &PieceNumbers) -> Value {
    let a = &n.attack;
    json!({
        "v": 1,
        "raciocinio": n.wits,
        "prontidao": n.alertness,
        "destreza": n.dexterity,
        "passos": {"batalha": n.paces.battle, "arranque": n.paces.dash, "corrida": n.paces.run},
        "altura": n.height,
        "apoio": "bipede",
        "fah": n.overhead_lift,
        "ataques": [{
            "nome": a.name,
            "regua": a.line.map(|l| [l.windup, l.blow, l.recovery]),
            "distancia": a.line.is_some_and(|l| l.ranged),
            "recarga": a.line.is_some_and(|l| l.reload),
            "alcance": a.reach,
        }],
    })
}
