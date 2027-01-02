//! As tabelas embutidas no módulo, sem o que as contas não leem: os catálogos perdem os textos de explicação, e das
//! criaturas fica a tabela enxuta: de cada arquivo de `content/data/bestiario/`, só o que a peça do Grid pede. Nasce a
//! cada compilação, então não fica velha quando o conteúdo muda. As contas ficam no `src/creature.rs`.

use std::error::Error;
use std::path::Path;
use std::{env, fs};

use centelha_engine::bestiary_card::{CardTables, bestiary_card, pool_with_penalty};
use centelha_engine::card_text::format_damage;
use centelha_engine::creature::Tables;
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
    let content = Path::new(&env::var("CARGO_MANIFEST_DIR")?).join("../../content");
    let data = content.join("data");
    let out = env::var("OUT_DIR")?;
    let bestiary = data.join("bestiario");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={}", data.display());
    for name in CATALOGS {
        let mut catalog = read(&data.join(name))?;
        without_prose(&mut catalog);
        fs::write(Path::new(&out).join(name), catalog.to_string())?;
    }
    let mut files = fs::read_dir(bestiary)?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<Vec<_>, _>>()?;
    files.retain(|p| p.extension().is_some_and(|e| e == "json"));
    files.sort();
    let cards = card_tables(&content)?;
    let mut table = Map::new();
    for file in files {
        let creature = read(&file)?;
        let card =
            bestiary_card(&cards, &creature).map_err(|e| format!("{}: {e:?}", file.display()))?;
        let (id, row) =
            row(&creature, &card).ok_or_else(|| format!("{}: falta um campo", file.display()))?;
        table.insert(id, row);
    }
    let table = Value::Object(table).to_string();
    fs::write(Path::new(&out).join("criaturas.json"), table)?;
    Ok(())
}

fn read(file: &Path) -> Result<Value, Box<dyn Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(file)?)?)
}

/// As tabelas do cartão do bestiário, que escreve a jogada e o dano de cada ataque.
fn card_tables(content: &Path) -> Result<CardTables, Box<dyn Error>> {
    let data = content.join("data");
    let creature = Tables::new(
        centelha_data::load_rules(content)?,
        centelha_data::load_weapons(content)?,
        centelha_data::load_armors(content)?,
        centelha_data::load_shields(content)?,
    );
    CardTables::new(
        creature,
        read(&data.join("armas.json"))?,
        read(&data.join("regras.json"))?,
        &read(&data.join("habilidades.json"))?,
        &centelha_data::load_techniques(content)?,
        &centelha_data::load_arts(content)?,
    )
    .map_err(|e| format!("as tabelas do cartão: {e:?}").into())
}

/// A jogada e o dano de um ataque, como o cartão os mostra: `null` no que se faz sem jogada (a área) e no que não dá
/// dano. A criatura que veste armadura tem no cartão duas jogadas, sem ela e com ela.
fn rolls(attack: &Value, worn: Option<f64>) -> Option<Map<String, Value>> {
    let text = |k: &str| attack.get(k).and_then(Value::as_str);
    let pool = match attack.get("semJogada") {
        Some(Value::Bool(true)) => None,
        _ => Some(text("pool")?),
    };
    let damage = Some(text("dano")?).filter(|d| *d != "nenhum");
    let mut out = Map::new();
    out.insert("jogada".into(), json!(pool));
    if let Some(penalty) = worn {
        let dressed = pool.map(|p| pool_with_penalty(p, penalty));
        out.insert("jogada_vestida".into(), json!(dressed));
    }
    out.insert("dano".into(), json!(damage.map(format_damage)));
    Some(out)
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
fn row(c: &Value, card: &Value) -> Option<(String, Value)> {
    let body = c.get("corpo")?;
    let modes = c.get("deslocamento")?.as_object()?;
    let (mode, paces) = modes
        .iter()
        .find(|(mode, v)| *mode == "terra" && !v.is_null())
        .or_else(|| modes.iter().find(|(_, v)| !v.is_null()))?;
    let battle = paces.get("batalha")?;
    let pace = |k: &str| paces.get(k).unwrap_or(battle);
    // os três passos na parede, e se ela vai ao teto: só a marca `"teto": false` o tira
    let climbing = match modes.get("escalada") {
        None | Some(Value::Null) => Value::Null,
        Some(e) => {
            let battle = e.get("batalha")?;
            let pace = |k: &str| e.get(k).unwrap_or(battle);
            let ceiling = e.get("teto").is_none_or(|t| *t != json!(false));
            json!([battle, pace("arranque"), pace("corrida"), ceiling])
        }
    };
    let attribute = |k: &str| c.pointer(&format!("/atributos/{k}"));
    let skill = |group: &str, k: &str| {
        c.pointer(&format!("/{group}/{k}"))
            .cloned()
            .unwrap_or(json!(0))
    };
    let of_mass: Map<String, Value> = ["massa", "semMassa", "volume", "naoErgue", "linhaPV"]
        .into_iter()
        .filter_map(|k| Some((k.to_owned(), body.get(k)?.clone())))
        .collect();
    let shown = card.pointer("/combate/ataques")?.as_array()?;
    let source = c.get("ataques")?.as_array()?;
    if shown.len() != source.len() {
        return None;
    }
    let worn = match card.pointer("/combate/vestida") {
        None | Some(Value::Null) => None,
        Some(w) => Some(w.get("penalidade")?.as_f64()?),
    };
    let attacks = source
        .iter()
        .zip(shown)
        .map(|(a, shown)| {
            if a.get("nome") != shown.get("nome") {
                return None;
            }
            let mut out = rolls(shown, worn)?;
            for k in ["nome", "arma", "classe", "pgr", "alcance"] {
                if let Some(v) = a.get(k).filter(|v| !v.is_null()) {
                    out.insert(k.into(), v.clone());
                }
            }
            Some(Value::Object(out))
        })
        .collect::<Option<Vec<_>>>()?;
    Some((
        c.get("id")?.as_str()?.to_owned(),
        json!({
            "nome": c.get("nome")?,
            "raciocinio": attribute("raciocinio")?,
            "destreza": attribute("destreza")?,
            "forca": attribute("forca")?,
            "vigor": attribute("vigor")?,
            "centelha": c.get("centelha")?,
            "bonusPV": c.get("bonusPV"),
            "prontidao": skill("habilidades", "prontidao"),
            "halterofilismo": skill("habilidadesSec", "halterofilismo"),
            "musculatura": skill("habilidadesSec", "musculatura"),
            "modo": mode,
            "passos": [battle, pace("arranque"), pace("corrida")],
            "escalada": climbing,
            "apoio": body.get("apoio")?,
            "altura": body.get("altura")?,
            "largura": body.get("largura")?,
            "comprimento": body.get("comprimento"),
            "corpo": of_mass,
            "enxame": c.pointer("/enxame/tamanhoEquivalente"),
            "ataques": attacks,
        }),
    ))
}
