//! O que o editor do bestiário calcula enquanto o autor escreve a fonte da
//! criatura (port de `src/lib/bestia-editor.ts`): o rascunho incompleto, os
//! valores calculados da prévia e a rolagem de um ataque.
//!
//! A fonte entra como `serde_json::Value`, a forma que a criatura tem em
//! `content/data/bestiario/<id>.json`. O editor recalcula a cada tecla, então
//! o rascunho pode estar sem os três textos que só o autor pode dar
//! (fisiologia, comportamento e descrição): o cálculo continua, e salvar ou
//! exportar é que exigem a fonte inteira.
//!
//! **Fora daqui:** a validação da fonte (`validarFonte`, o contrato Zod de
//! `scripts/criatura-schema.mjs`) e, por isso, o `paraJson` (que escreve o
//! objeto como o Zod o devolve, na ordem das chaves do contrato). O que o
//! Rust valida é a forma tipada de `centelha_data::Creature`, que é menos que
//! o contrato. Ver o relatório da tarefa 026.
//!
//! Quem confere é `tests/parity/bestiary-editor.json`.

use serde_json::{Map, Value, json};

use crate::bestiary_card::{CardError, CardTables, bestiary_card};
use crate::creature::{CreatureDerived, Defense, Soak, derive};
use crate::sheet::value::num;

/// Os textos que só quem escreve a criatura pode dar: o rascunho novo nasce sem
/// eles (`TEXTOS_DO_RASCUNHO`).
pub const DRAFT_TEXTS: [&str; 3] = ["fisiologia", "comportamento", "descricao"];

/// O marcador que ocupa o lugar de um texto que falta, na cópia que se confere.
const MISSING_MARK: &str = "(falta)";

/// O que o editor não consegue calcular.
#[derive(Debug, Clone, PartialEq)]
pub enum EditorError {
    /// A fonte não tem a forma de uma criatura (o erro de leitura dos dados).
    Invalid(centelha_data::DataError),
    /// O card da criatura não se monta.
    Card(CardError),
    /// O ataque pedido não está na fonte.
    UnknownAttack(String),
    /// Os valores calculados não vieram como um objeto (não acontece com as tabelas do site).
    Derived,
}

/// A frase que a tela mostra. `UnknownAttack` é a do site atual (`src/lib/bestia-editor.ts:35`,
/// "Ataque não encontrado na fonte"); as outras são novas: o site atual deixa o erro estourar no
/// console, e o `JSON.parse` e o `zod` dele falam em inglês e em JSON cru.
impl std::fmt::Display for EditorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EditorError::Invalid(e) => match e.path() {
                "" | "." => write!(f, "a fonte não tem a forma de uma criatura: {}", e.reason()),
                path => write!(
                    f,
                    "a fonte não tem a forma de uma criatura, em {path}: {}",
                    e.reason()
                ),
            },
            EditorError::Card(e) => e.fmt(f),
            EditorError::UnknownAttack(_) => f.write_str("Ataque não encontrado na fonte"),
            EditorError::Derived => f.write_str("os valores calculados não vieram como um objeto"),
        }
    }
}

impl std::error::Error for EditorError {}

/// `faltasDoRascunho`: quais dos três textos faltam (a chave ausente; `null`
/// conta como escrito).
pub fn draft_gaps(c: &Value) -> Vec<&'static str> {
    DRAFT_TEXTS
        .iter()
        .copied()
        .filter(|k| c.get(*k).is_none())
        .collect()
}

/// A cópia do rascunho com um marcador no lugar de cada texto que falta, para
/// conferir o resto do contrato (`validarRascunho`). Sem faltas, o próprio
/// rascunho.
pub fn draft_with_placeholders(c: &Value) -> Value {
    let gaps = draft_gaps(c);
    let mut copy = c.clone();
    if let Some(o) = copy.as_object_mut() {
        if gaps.contains(&"fisiologia") {
            o.insert(
                "fisiologia".into(),
                json!({"respiracao": MISSING_MARK, "mente": MISSING_MARK, "tracos": MISSING_MARK}),
            );
        }
        if gaps.contains(&"comportamento") {
            o.insert("comportamento".into(), json!({}));
        }
        if gaps.contains(&"descricao") {
            o.insert("descricao".into(), json!(MISSING_MARK));
        }
    }
    copy
}

fn defense_json(d: Defense) -> Value {
    match d {
        Defense::Value(x) => num(x),
        Defense::Immune => json!("imune"),
    }
}

fn soak_json(s: &Soak) -> Value {
    json!({"impacto": num(s.impact), "corte": num(s.cut), "perfuracao": num(s.pierce)})
}

fn opt(x: Option<f64>) -> Value {
    x.map_or(Value::Null, num)
}

/// O objeto que o `criatura()` do TypeScript devolve, com as mesmas chaves, na
/// mesma ordem, `null` onde ele escreve `null` e a chave ausente onde ele a
/// omite (`enxame`, `comEquipamento`).
pub fn derived_to_source_json(d: &CreatureDerived) -> Value {
    let mut o = Map::new();
    if let Some(s) = &d.swarm {
        o.insert(
            "enxame".into(),
            json!({
                "pvCheio": num(s.full_hp), "pv": num(s.hp), "individuos": num(s.individuals),
                "minimo": num(s.minimum), "aindaEnxame": s.still_swarm,
            }),
        );
    }
    o.insert("pv".into(), opt(d.hp));
    o.insert("pesoErguido".into(), opt(d.lifted_weight));
    o.insert("faixa".into(), opt(d.mass_band));
    o.insert(
        "tamanho".into(),
        d.size.map_or(Value::Null, |s| json!(s.id())),
    );
    o.insert(
        "segundoTamanho".into(),
        d.second_size.map_or(Value::Null, |s| json!(s.id())),
    );
    o.insert("esquiva".into(), num(d.dodge));
    o.insert("bloqueio".into(), num(d.block));
    o.insert("defesaMental".into(), defense_json(d.mental_defense));
    o.insert("defesaSocial".into(), defense_json(d.social_defense));
    o.insert("iniciativa".into(), num(d.initiative));
    o.insert("energia".into(), num(d.energy));
    o.insert("mana".into(), opt(d.mana));
    o.insert("absorcao".into(), soak_json(&d.soak));
    let attacks = d
        .attacks
        .iter()
        .map(|a| {
            json!({
                "nome": a.name, "acerto": num(a.accuracy),
                "habilidade": a.skill.as_ref().map_or(Value::Null, |s| json!(s)),
                "velocidade": opt(a.speed), "danoMedio": opt(a.average_damage), "jogada": opt(a.roll),
            })
        })
        .collect();
    o.insert("ataques".into(), Value::Array(attacks));
    if let Some(e) = &d.with_equipment {
        let mut ce = Map::new();
        ce.insert("esquiva".into(), num(e.dodge));
        ce.insert("bloqueio".into(), num(e.block));
        ce.insert("impacto".into(), num(e.soak.impact));
        ce.insert("corte".into(), num(e.soak.cut));
        ce.insert("perfuracao".into(), num(e.soak.pierce));
        ce.insert("penalidade".into(), num(e.penalty));
        if let Some(n) = e.pierce_level {
            ce.insert("nivelPerfuracao".into(), num(n));
        }
        if let Some(n) = e.against_shots {
            ce.insert("contraTiro".into(), num(n));
        }
        o.insert("comEquipamento".into(), Value::Object(ce));
    }
    Value::Object(o)
}

/// `derivados`: os valores que a prévia do editor mostra: os derivados da
/// criatura (`criatura()`) mais a `defesa` do card e a `vontade` da fonte. O
/// rascunho sem os três textos é calculado com marcadores no lugar.
pub fn derived_preview(tables: &CardTables, source: &Value) -> Result<Value, EditorError> {
    let copy = draft_with_placeholders(source);
    let creature =
        centelha_data::parse_creature(&copy.to_string()).map_err(EditorError::Invalid)?;
    let derived = derive(tables.creature_tables(), &creature);
    let card = bestiary_card(tables, &copy).map_err(EditorError::Card)?;
    let mut out = derived_to_source_json(&derived);
    let o = out.as_object_mut().ok_or(EditorError::Derived)?;
    o.insert("defesa".into(), card["combate"]["defesa"].clone());
    o.insert(
        "vontade".into(),
        source.get("vontade").cloned().unwrap_or(Value::Null),
    );
    Ok(out)
}

/// O ataque de uma criatura como o card o mostra (`rolagemAtaque`): o pool e o
/// dano, prontos para rolar.
#[derive(Debug, Clone, PartialEq)]
pub struct AttackRoll {
    pub pool: String,
    pub damage: String,
}

/// `rolagemAtaque`: o pool e o dano do ataque de nome `name`, como o card
/// escreve.
pub fn attack_roll(
    tables: &CardTables,
    source: &Value,
    name: &str,
) -> Result<AttackRoll, EditorError> {
    let card = bestiary_card(tables, source).map_err(EditorError::Card)?;
    let attack = card["combate"]["ataques"]
        .as_array()
        .and_then(|l| l.iter().find(|a| a["nome"].as_str() == Some(name)))
        .ok_or_else(|| EditorError::UnknownAttack(name.to_owned()))?;
    let text = |k: &str| attack[k].as_str().unwrap_or_default().to_owned();
    Ok(AttackRoll {
        pool: text("pool"),
        damage: text("dano"),
    })
}

/// `novaCriatura`: o rascunho que "Nova criatura" abre. Não leva fisiologia,
/// comportamento nem descrição inventados: salvar e exportar exigem o
/// contrato inteiro.
pub fn new_creature() -> Value {
    json!({
        "id": "criatura-nova", "nome": "Nova criatura", "nomeIngles": null,
        "categoria": "humanoide", "papel": "soldado", "ameaca": 1, "centelha": 0,
        "corpo": {
            "postura": "de pé", "apoio": "bipede", "altura": 1.8, "largura": 0.45,
            "profundidade": 0.23, "comprimento": null, "massa": 80, "area": 0.72,
            "posturaDoTamanho": "de pé",
        },
        "couraca": 0,
        "atributos": {
            "forca": 2, "destreza": 2, "vigor": 2, "percepcao": 2, "inteligencia": 2,
            "raciocinio": 2, "influencia": 2, "perspicacia": 2, "compostura": 2,
        },
        "habilidades": {"prontidao": 1, "integridade": 1},
        "habilidadesSec": {}, "especialidades": {}, "especialidadesSec": {},
        "virtudes": {"bravura": 1, "compaixao": 1, "conviccao": 1, "temperanca": 1},
        "vontade": 3, "aparencia": 5,
        "deslocamento": {"terra": {"batalha": 3, "arranque": 5, "corrida": 7}},
        "equipamento": {"arsenal": [], "armaduras": []},
        "artes": {}, "ataques": [], "habilidadesEspeciais": [], "comoLuta": [],
        "sentidos": [],
        "elementos": {"fraquezas": [], "resistencias": [], "imunidades": []},
        "aptidoes": {"montaria": false, "carga": false, "tracao": false},
        "ecologia": {"terreno": [], "clima": []}, "lore": [], "imagens": [], "revisao": [],
    })
}

/// O JSON para copiar e exportar, com dois espaços de recuo (o
/// `JSON.stringify(c, null, 2)` da tela). A ordem das chaves é a do valor que
/// se passa, e não a do contrato (ver o doc do módulo).
pub fn to_json(c: &Value) -> String {
    serde_json::to_string_pretty(c).unwrap_or_default()
}

/// A chave do navegador em que o editor guarda os rascunhos
/// (`lerEdicoes`, `salvarEdicao`, `apagarEdicao`): um objeto com a fonte de
/// cada criatura editada, pelo `id`. O site atual usa a mesma chave (R26).
pub const DRAFTS_STORAGE_KEY: &str = "centelha:bestiario:edicoes-v3";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_draft_misses_the_three_texts() {
        let c = new_creature();
        assert_eq!(draft_gaps(&c), DRAFT_TEXTS);
        let mut with = c.clone();
        for k in DRAFT_TEXTS {
            with[k] = Value::Null;
        }
        // `null` conta como escrito
        assert_eq!(draft_gaps(&with), Vec::<&str>::new());
    }

    #[test]
    fn the_placeholders_fill_only_what_is_missing() {
        let mut c = new_creature();
        c["descricao"] = json!("um texto");
        let p = draft_with_placeholders(&c);
        assert_eq!(p["descricao"], json!("um texto"));
        assert_eq!(p["comportamento"], json!({}));
        assert_eq!(p["fisiologia"]["mente"], json!("(falta)"));
        // o original não muda
        assert!(c.get("fisiologia").is_none());
        // sem faltas, a mesma fonte
        let full = p.clone();
        assert_eq!(draft_with_placeholders(&full), full);
    }

    #[test]
    fn the_export_uses_two_spaces() {
        assert_eq!(to_json(&json!({"a": [1]})), "{\n  \"a\": [\n    1\n  ]\n}");
    }

    #[test]
    fn each_error_reads_as_a_sentence() {
        let shape = centelha_data::parse_creature("{}").unwrap_err();
        let at = centelha_data::parse_creature(r#"{"id": 3}"#).unwrap_err();
        let cases: [(EditorError, &str); 6] = [
            (
                EditorError::UnknownAttack("Garra".into()),
                "Ataque não encontrado na fonte",
            ),
            (
                EditorError::Derived,
                "os valores calculados não vieram como um objeto",
            ),
            (
                EditorError::Card(CardError::NoMovement("lobo".into())),
                "lobo: deslocamento ausente",
            ),
            (
                EditorError::Card(CardError::MissingReference(
                    "Mordida: Técnica x não está no catálogo".into(),
                )),
                "Mordida: Técnica x não está no catálogo",
            ),
            (
                EditorError::Card(CardError::Tables("armas.json não é uma lista".into())),
                "os catálogos do editor estão errados (armas.json não é uma lista)",
            ),
            (
                EditorError::Card(CardError::Creature("lobo: faltou x".into())),
                "a fonte não tem a forma de uma criatura (lobo: faltou x)",
            ),
        ];
        for (e, want) in cases {
            assert_eq!(e.to_string(), want);
            assert!(!e.to_string().contains("Card("), "{e:?}");
        }
        assert!(
            EditorError::Invalid(shape)
                .to_string()
                .starts_with("a fonte não tem a forma de uma criatura: ")
        );
        let text = EditorError::Invalid(at).to_string();
        assert!(
            text.starts_with("a fonte não tem a forma de uma criatura, em "),
            "{text}"
        );
    }
}
