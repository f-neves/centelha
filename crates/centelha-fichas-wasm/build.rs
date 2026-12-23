//! As tabelas embutidas no módulo, sem o que as contas não leem: os catálogos perdem os textos de explicação, e das
//! criaturas fica a tabela enxuta: de cada arquivo de `content/data/bestiario/`, só o que a peça do Grid pede. Nasce a
//! cada compilação, então não fica velha quando o conteúdo muda. As contas ficam no `src/creature.rs`.

use std::error::Error;
use std::path::Path;
use std::{env, fs};

use serde_json::{Map, Value, json};

/// Os arquivos que o módulo embute, e os textos de explicação que saem deles.
const CATALOGS: [&str; 5] = [
    "regras.json",
    "racas.json",
    "armas.json",
    "armaduras.json",
    "escudos.json",
];
const PROSE: [&str; 5] = ["nota", "notaEstado", "porque", "exemplo", "descricao"];

fn main() -> Result<(), Box<dyn Error>> {
    let data = Path::new(&env::var("CARGO_MANIFEST_DIR")?).join("../../content/data");
    let out = env::var("OUT_DIR")?;
    let bestiary = data.join("bestiario");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={}", bestiary.display());
    let mut rules = Value::Null;
    for name in CATALOGS {
        let file = data.join(name);
        println!("cargo::rerun-if-changed={}", file.display());
        let mut catalog: Value = serde_json::from_str(&fs::read_to_string(file)?)?;
        without_prose(&mut catalog);
        fs::write(Path::new(&out).join(name), catalog.to_string())?;
        if name == "regras.json" {
            rules = catalog;
        }
    }
    let density = rules
        .pointer("/criatura/faixaMassa/densidadeIncorporeoKgM3")
        .and_then(Value::as_f64)
        .ok_or("regras.json: falta a densidade do incorpóreo")?;
    let mut files = fs::read_dir(bestiary)?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<Vec<_>, _>>()?;
    files.retain(|p| p.extension().is_some_and(|e| e == "json"));
    files.sort();
    let mut table = Map::new();
    for file in files {
        let creature: Value = serde_json::from_str(&fs::read_to_string(&file)?)?;
        let (id, row) =
            row(&creature, density).ok_or_else(|| format!("{}: falta um campo", file.display()))?;
        table.insert(id, row);
    }
    let table = Value::Object(table).to_string();
    fs::write(Path::new(&out).join("criaturas.json"), table)?;
    Ok(())
}

fn without_prose(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.retain(|k, v| !(v.is_string() && PROSE.contains(&k.as_str())));
            o.values_mut().for_each(without_prose);
        }
        Value::Array(a) => a.iter_mut().for_each(without_prose),
        _ => {}
    }
}

/// A linha de uma criatura: os Atributos e as Habilidades que entram, o deslocamento principal (o de terra, ou o
/// primeiro que ela tem), o corpo e os ataques da forma principal.
fn row(c: &Value, density: f64) -> Option<(String, Value)> {
    let body = c.get("corpo")?;
    let modes = c.get("deslocamento")?.as_object()?;
    let (mode, paces) = modes
        .iter()
        .find(|(mode, v)| *mode == "terra" && !v.is_null())
        .or_else(|| modes.iter().find(|(_, v)| !v.is_null()))?;
    let battle = paces.get("batalha")?;
    let pace = |k: &str| paces.get(k).unwrap_or(battle);
    let attribute = |k: &str| c.pointer(&format!("/atributos/{k}"));
    let skill = |group: &str, k: &str| {
        c.pointer(&format!("/{group}/{k}"))
            .cloned()
            .unwrap_or(json!(0))
    };
    let flag = |k: &str| body.get(k) == Some(&Value::Bool(true));
    let kg = if flag("naoErgue") {
        None
    } else if flag("semMassa") {
        body.get("volume")
            .and_then(Value::as_f64)
            .map(|v| v * density)
    } else {
        body.get("massa").and_then(Value::as_f64)
    };
    let attacks = c
        .get("ataques")?
        .as_array()?
        .iter()
        .map(|a| {
            let mut out = Map::new();
            for k in ["nome", "arma", "classe", "pgr", "alcance"] {
                if let Some(v) = a.get(k).filter(|v| !v.is_null()) {
                    out.insert(k.into(), v.clone());
                }
            }
            Value::Object(out)
        })
        .collect::<Vec<_>>();
    Some((
        c.get("id")?.as_str()?.to_owned(),
        json!({
            "nome": c.get("nome")?,
            "raciocinio": attribute("raciocinio")?,
            "destreza": attribute("destreza")?,
            "forca": attribute("forca")?,
            "prontidao": skill("habilidades", "prontidao"),
            "halterofilismo": skill("habilidadesSec", "halterofilismo"),
            "musculatura": skill("habilidadesSec", "musculatura"),
            "modo": mode,
            "passos": [battle, pace("arranque"), pace("corrida")],
            "apoio": body.get("apoio")?,
            "altura": body.get("altura")?,
            "largura": body.get("largura")?,
            "comprimento": body.get("comprimento"),
            "kg": kg,
            "enxame": c.get("enxame").is_some_and(|v| !v.is_null()),
            "ataques": attacks,
        }),
    ))
}
