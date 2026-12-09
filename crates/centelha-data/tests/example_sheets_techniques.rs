//! A linha de Técnicas das quatro fichas de exemplo (Kael, Sora, Veil e Bram) do capítulo "Criação de
//! personagem" sai do catálogo: não é paridade com o TypeScript, é a consistência do conteúdo copiado.
//!
//! A linha deixou de ser uma contagem solta ("29, de Olho de Águia, Sombra e Vento") e virou uma regra que se
//! lê: "N, todas as de A, B e C até o nível K, menos a Tal (pede a Outra, de Outra Proeza)". O teste recalcula,
//! por `tecnicas.json`, `caminhos.json` e `regras.json` (`xp.tecnica`), quantas Técnicas são e quanto custam
//! (base + multiplicador × nível), e confere a contagem, o preço da coluna de XP, que a Técnica que sai de fato
//! pede uma de fora da ficha e que nenhuma das que ficam pede. Se o catálogo ganhar ou perder uma Técnica dessas
//! Proezas (ou o capítulo mudar sem a conta), uma cópia futura do conteúdo deixa este teste vermelho aqui também,
//! e a ficha tem de ser refeita. É a mesma regra do `test-fichas-exemplo-tecnicas` da fonte.
//!
//! O que não cobre: as outras linhas das fichas (o `cost-examples` da fonte, que usa o motor) nem se o Total soma
//! a coluna.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::Path;

use serde_json::Value;

fn content() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(content().join(rel)).unwrap()
}

fn json(rel: &str) -> Value {
    serde_json::from_str(&read(rel)).unwrap()
}

/// O artigo (o, a) que abre um nome na linha: "menos o Encontrão Relâmpago", "pede a Presença Imponente".
fn without_article(text: &str) -> &str {
    text.strip_prefix("o ")
        .or_else(|| text.strip_prefix("a "))
        .unwrap_or(text)
}

/// A regra de uma linha de Técnicas, já lida.
struct Rule {
    count: usize,
    paths: Vec<String>,
    level: u64,
    /// `(a Técnica que sai, o pré-requisito de fora que ela pede, a Proeza dele)`.
    left_out: Option<(String, String, String)>,
    xp: u64,
}

/// Lê `| Técnicas | N, todas as de A, B e C até o nível K[, menos o X (pede o Y, de Z)] | XP |`; `None` se a
/// linha não é dessa forma.
fn parse_rule(line: &str) -> Option<Rule> {
    let cells: Vec<&str> = line
        .trim()
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect();
    if cells.len() != 3 || cells[0] != "Técnicas" {
        return None;
    }
    let (count, rest) = cells[1].split_once(", todas as de ")?;
    let (paths, tail) = rest.split_once(" até o nível ")?;
    let level: u64 = tail.get(..1)?.parse().ok()?;
    let after = &tail[1..];
    let left_out = if after.is_empty() {
        None
    } else {
        let spec = after.strip_prefix(", menos ")?;
        let (name, req) = spec.split_once(" (pede ")?;
        let req = req.strip_suffix(')')?;
        let (needs, from) = req.split_once(", de ")?;
        Some((
            without_article(name).to_owned(),
            without_article(needs).to_owned(),
            from.to_owned(),
        ))
    };
    Some(Rule {
        count: count.parse().ok()?,
        paths: paths
            .replace(" e ", ", ")
            .split(", ")
            .map(|p| p.trim().to_owned())
            .collect(),
        level,
        left_out,
        xp: cells[2].parse().ok()?,
    })
}

/// Confere as quatro fichas do capítulo contra o catálogo; devolve as falhas, uma por linha.
fn check(chapter: &str, techniques: &Value, paths: &Value, rules: &Value) -> Vec<String> {
    let techniques = techniques.as_array().unwrap();
    let find = |id: &str| techniques.iter().find(|t| t["id"] == id).unwrap();
    let path_id = |name: &str| {
        paths
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["nome"] == name)
            .map(|c| c["id"].as_str().unwrap().to_owned())
    };
    let path_name = |id: &str| {
        paths
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .map(|c| c["nome"].as_str().unwrap().to_owned())
            .unwrap_or_default()
    };
    let base = rules["xp"]["tecnica"]["base"].as_u64().unwrap();
    let mult = rules["xp"]["tecnica"]["mult"].as_u64().unwrap();

    let mut failures = Vec::new();
    let mut sheet = String::new();
    let mut found = 0;
    for line in chapter.lines() {
        if let Some(h) = line.strip_prefix("### ") {
            h.split(',')
                .next()
                .unwrap_or("")
                .trim()
                .clone_into(&mut sheet);
        }
        let Some(rule) = parse_rule(line) else {
            continue;
        };
        found += 1;
        let ids: Vec<Option<String>> = rule.paths.iter().map(|n| path_id(n)).collect();
        let unknown: Vec<&str> = rule
            .paths
            .iter()
            .zip(&ids)
            .filter(|(_, i)| i.is_none())
            .map(|(n, _)| n.as_str())
            .collect();
        if !unknown.is_empty() {
            failures.push(format!(
                "{sheet}: Proeza que não existe em caminhos.json: {}",
                unknown.join(", ")
            ));
            continue;
        }
        let ids: Vec<String> = ids.into_iter().flatten().collect();
        let in_sheet = |t: &Value| ids.iter().any(|i| t["caminho"] == i.as_str());
        let listed: Vec<&Value> = techniques
            .iter()
            .filter(|t| in_sheet(t) && t["nivel"].as_u64().unwrap() <= rule.level)
            .collect();
        let outside = |t: &Value| -> Option<&Value> {
            t["prereq"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| find(p.as_str().unwrap()))
                .find(|p| !in_sheet(p))
        };
        let leaves: Vec<&Value> = listed
            .iter()
            .copied()
            .filter(|t| outside(t).is_some())
            .collect();
        match &rule.left_out {
            Some((name, needs, from)) => {
                if leaves.len() == 1 {
                    let t = leaves[0];
                    let req = outside(t).unwrap();
                    if t["nome"] != name.as_str() {
                        failures.push(format!(
                            "{sheet}: a Técnica que sai é {}, a linha diz {name}",
                            t["nome"]
                        ));
                    }
                    if req["nome"] != needs.as_str() {
                        failures.push(format!(
                            "{sheet}: o pré-requisito de fora é {}, a linha diz {needs}",
                            req["nome"]
                        ));
                    }
                    let from_real = path_name(req["caminho"].as_str().unwrap());
                    if &from_real != from {
                        failures.push(format!(
                            "{sheet}: a Proeza do pré-requisito é {from_real}, a linha diz {from}"
                        ));
                    }
                } else {
                    failures.push(format!(
                        "{sheet}: {} Técnicas pedem pré-requisito de fora (a linha diz que só \"{name}\")",
                        leaves.len()
                    ));
                }
            }
            None => {
                if !leaves.is_empty() {
                    failures.push(format!(
                        "{sheet}: Técnica pede pré-requisito de fora e a linha não diz qual sai: {}",
                        leaves.iter().map(|t| t["nome"].as_str().unwrap()).collect::<Vec<_>>().join(", ")
                    ));
                }
            }
        }
        let stay: Vec<&Value> = listed
            .iter()
            .copied()
            .filter(|t| !leaves.iter().any(|l| l["id"] == t["id"]))
            .collect();
        if stay.len() != rule.count {
            failures.push(format!(
                "{sheet}: a ficha tem {} Técnicas (a linha diz {})",
                stay.len(),
                rule.count
            ));
        }
        let xp: u64 = stay
            .iter()
            .map(|t| base + mult * t["nivel"].as_u64().unwrap())
            .sum();
        if xp != rule.xp {
            failures.push(format!(
                "{sheet}: o XP das Técnicas é {xp} (a coluna diz {})",
                rule.xp
            ));
        }
    }
    if found != 4 {
        failures.push(format!(
            "o capítulo tem de trazer a linha de Técnicas das QUATRO fichas, no formato \"N, todas as de ... até o nível K\" (achei {found})"
        ));
    }
    failures
}

fn inputs() -> (String, Value, Value, Value) {
    (
        read("chapters/criacao-de-personagem.md"),
        json("data/tecnicas.json"),
        json("data/caminhos.json"),
        json("data/regras.json"),
    )
}

#[test]
fn the_technique_line_of_the_four_example_sheets_comes_from_the_catalog() {
    let (chapter, techniques, paths, rules) = inputs();
    let failures = check(&chapter, &techniques, &paths, &rules);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// O teste cai quando o conteúdo se afasta da linha: cada troca abaixo é uma mutação do `content/` de teste.
#[test]
fn it_fails_when_the_content_drifts_from_the_line() {
    let (chapter, techniques, paths, rules) = inputs();

    // 1. o catálogo perde uma Técnica de uma das Proezas do Kael
    let mut dropped = techniques.clone();
    let list = dropped.as_array_mut().unwrap();
    // (uma que nenhuma outra pede como pré-requisito, para o catálogo seguir fechado)
    let needed: Vec<String> = list
        .iter()
        .flat_map(|t| t["prereq"].as_array().unwrap().iter())
        .map(|p| p.as_str().unwrap().to_owned())
        .collect();
    let at = list
        .iter()
        .position(|t| {
            t["caminho"] == "sombra" && !needed.contains(&t["id"].as_str().unwrap().to_owned())
        })
        .unwrap();
    list.remove(at);
    assert!(
        !check(&chapter, &dropped, &paths, &rules).is_empty(),
        "Técnica a menos no catálogo"
    );

    // 2. uma Técnica muda de nível (o preço e a lista mudam)
    let mut moved = techniques.clone();
    let t = moved
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|t| t["caminho"] == "vento" && t["nivel"] == 3)
        .unwrap();
    t["nivel"] = Value::from(4);
    assert!(
        !check(&chapter, &moved, &paths, &rules).is_empty(),
        "Técnica de outro nível"
    );

    // 3. o capítulo erra a contagem de uma ficha
    let wrong_count = chapter.replacen("| Técnicas | 19, todas", "| Técnicas | 20, todas", 1);
    assert_ne!(wrong_count, chapter);
    assert!(
        !check(&wrong_count, &techniques, &paths, &rules).is_empty(),
        "contagem trocada"
    );

    // 4. o capítulo erra o XP da coluna
    let wrong_xp = chapter.replacen(
        "(pede o Golpe Pesado, de Punho de Ferro) | 280 |",
        "(pede o Golpe Pesado, de Punho de Ferro) | 285 |",
        1,
    );
    assert_ne!(wrong_xp, chapter);
    assert!(
        !check(&wrong_xp, &techniques, &paths, &rules).is_empty(),
        "XP trocado"
    );

    // 5. o capítulo cita a Técnica errada como a que sai
    let wrong_name = chapter.replacen("menos o Encontrão Relâmpago", "menos o Golpe Pesado", 1);
    assert_ne!(wrong_name, chapter);
    assert!(
        !check(&wrong_name, &techniques, &paths, &rules).is_empty(),
        "Técnica que sai trocada"
    );

    // 6. uma Proeza que não existe
    let no_path = chapter.replacen(
        "Olho de Águia, Sombra e Vento",
        "Olho de Gavião, Sombra e Vento",
        1,
    );
    assert_ne!(no_path, chapter);
    assert!(
        !check(&no_path, &techniques, &paths, &rules).is_empty(),
        "Proeza inexistente"
    );

    // 7. o capítulo perde a linha de uma ficha
    let lost = chapter.replacen("| Técnicas | 6, todas", "| Perícias | 6, todas", 1);
    assert_ne!(lost, chapter);
    assert!(
        !check(&lost, &techniques, &paths, &rules).is_empty(),
        "linha de uma ficha perdida"
    );
}

#[test]
fn the_rule_line_is_read_the_way_the_source_reads_it() {
    let r = parse_rule(
        "| Técnicas | 19, todas as de Olho de Águia, Sombra e Vento até o nível 3, menos o Encontrão Relâmpago (pede o Golpe Pesado, de Punho de Ferro) | 280 |",
    )
    .unwrap();
    assert_eq!(r.count, 19);
    assert_eq!(r.paths, ["Olho de Águia", "Sombra", "Vento"]);
    assert_eq!(r.level, 3);
    assert_eq!(
        r.left_out,
        Some((
            "Encontrão Relâmpago".into(),
            "Golpe Pesado".into(),
            "Punho de Ferro".into()
        ))
    );
    assert_eq!(r.xp, 280);
    let bram =
        parse_rule("| Técnicas | 6, todas as de Mente Afiada e Erudito até o nível 1 | 60 |")
            .unwrap();
    assert_eq!((bram.count, bram.level, bram.xp), (6, 1, 60));
    assert!(bram.left_out.is_none());
    assert_eq!(bram.paths, ["Mente Afiada", "Erudito"]);
    assert!(parse_rule("| Atributos | Inteligência 6 | 415 |").is_none());
}
