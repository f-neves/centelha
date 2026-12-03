//! O índice de referências: tudo o que o cartão sabe mostrar e o que a
//! marcação procura no texto.
//!
//! Port de `src/pages/ref-index.json.ts` do site atual, na mesma ordem (a
//! ordem de desempate da marcação entre termos do mesmo tamanho):
//!
//! 1. os termos do glossário, na ordem do arquivo (auto-link sempre);
//! 2. os Atributos e as Habilidades (auto-link sempre);
//! 3. as Habilidades secundárias (id `sec-` mais o id; auto-link só no nome
//!    de mais de uma palavra: "Cura", "Jogos", "Pesca" e "Roubo" são comuns
//!    demais);
//! 4. as Virtudes (auto-link sempre);
//! 5. as Proezas (auto-link só no nome de mais de uma palavra) e as Técnicas
//!    (sem auto-link), de `paths_pages`;
//! 6. as Artes (auto-link só no nome de mais de uma palavra; hoje nenhuma
//!    tem).
//!
//! O mesmo índice vira o `ref-index.json` (o painel dos fixados o baixa) e
//! os dados do cartão de cada página (`Site::refs_json`).

use std::path::Path;

use centelha_data::LevelText;
use leptos::serde_json::{Value, json};

use super::SiteError;
use super::nav;
use super::paths_pages::{RefEntry, short};

/// Um item do índice.
#[derive(Debug, Clone, PartialEq)]
pub struct RefTarget {
    pub id: String,
    /// O tipo, como o site atual escreve (`termo`, `atributo`,
    /// `habilidade secundária`, `caminho`...): o cartão o mostra.
    pub kind: String,
    pub name: String,
    /// O endereço, com o caminho base.
    pub url: String,
    pub summary: String,
    /// A Proeza (nas Proezas e nas Técnicas).
    pub path: Option<String>,
    /// Os nomes que a marcação procura (o nome e os sinônimos).
    pub terms: Vec<String>,
    pub autolink: bool,
    /// O detalhe do diálogo: a descrição e os níveis.
    pub detail: Option<Detail>,
}

/// O que o diálogo mostra além do resumo.
#[derive(Debug, Clone, PartialEq)]
pub struct Detail {
    pub description: String,
    /// A escala (`nivel`, `rotulo`, `texto`, `conduta`), quando há.
    pub levels: Option<Value>,
}

impl RefTarget {
    /// O item no formato do `ref-index.json` do site atual.
    pub fn to_json(&self) -> Value {
        let mut item = json!({
            "id": self.id,
            "tipo": self.kind,
            "nome": self.name,
            "url": self.url,
            "resumo": self.summary,
            "termos": self.terms,
            "autolink": self.autolink,
        });
        if let Some(path) = &self.path {
            item["caminho"] = json!(path);
        }
        if let Some(detail) = &self.detail {
            let mut d = json!({ "descricao": detail.description });
            if let Some(levels) = &detail.levels {
                d["niveis"] = levels.clone();
            }
            item["detalhe"] = d;
        }
        item
    }
}

/// Os dados que o índice lê além do glossário e das Proezas.
pub struct Sources<'a> {
    pub base: &'a str,
    pub glossary: &'a [centelha_data::GlossaryEntry],
    /// As escalas do glossário (Centelha e Força de Vontade), por id.
    pub glossary_scales: &'a std::collections::HashMap<String, Value>,
    /// `escalaHabilidade` de `regras.json`: a escala das Habilidades que não
    /// trazem a própria.
    pub skill_scale: Option<&'a Value>,
    pub paths: &'a [RefEntry],
}

/// O índice inteiro, na ordem do site atual.
pub fn build(content_dir: &Path, src: &Sources) -> Result<Vec<RefTarget>, SiteError> {
    let attributes = centelha_data::load_attributes(content_dir)?;
    let skills = centelha_data::load_skills(content_dir)?;
    let secondary = centelha_data::load_secondary_skills(content_dir)?;
    let virtues = centelha_data::load_virtues(content_dir)?;
    let arts = centelha_data::load_arts(content_dir)?;
    let url = |path: &str| nav::url(src.base, path);
    let multi_word = |n: &str| n.contains(char::is_whitespace) || n.contains('-');
    let skill_levels = |levels: &[LevelText]| {
        if levels.is_empty() {
            src.skill_scale.cloned()
        } else {
            Some(levels_json(levels))
        }
    };
    let mut out = Vec::new();
    for g in src.glossary {
        let mut terms = vec![g.term.clone()];
        terms.extend(g.aliases.iter().cloned());
        out.push(RefTarget {
            id: g.id.clone(),
            kind: "termo".to_string(),
            name: g.term.clone(),
            url: url(&format!("glossario#{}", g.id)),
            summary: g.definition.clone(),
            path: None,
            terms,
            autolink: true,
            detail: Some(Detail {
                description: g.definition.clone(),
                levels: src.glossary_scales.get(&g.id).cloned(),
            }),
        });
    }
    for a in &attributes {
        out.push(RefTarget {
            id: a.id.clone(),
            kind: "atributo".to_string(),
            name: a.name.clone(),
            url: url("regras/atributos"),
            summary: a.description.clone(),
            path: None,
            terms: vec![a.name.clone()],
            autolink: true,
            detail: Some(Detail {
                description: a.description.clone(),
                levels: Some(levels_json(&a.levels)),
            }),
        });
    }
    for h in &skills {
        out.push(RefTarget {
            id: h.id.clone(),
            kind: "habilidade".to_string(),
            name: h.name.clone(),
            url: url("regras/habilidades"),
            summary: h.description.clone(),
            path: None,
            terms: vec![h.name.clone()],
            autolink: true,
            detail: Some(Detail {
                description: h.description.clone(),
                levels: skill_levels(&h.levels),
            }),
        });
    }
    for s in &secondary {
        let id = format!("sec-{}", s.id);
        out.push(RefTarget {
            url: url(&format!("regras/habilidades-secundarias#{id}")),
            id,
            kind: "habilidade secundária".to_string(),
            name: s.name.clone(),
            summary: s.description.clone(),
            path: None,
            terms: vec![s.name.clone()],
            autolink: multi_word(&s.name),
            detail: Some(Detail {
                description: s.description.clone(),
                levels: skill_levels(&s.levels),
            }),
        });
    }
    for v in &virtues {
        let text = format!("{} Resiste {}.", v.description, v.resists);
        out.push(RefTarget {
            id: v.id.clone(),
            kind: "virtude".to_string(),
            name: v.name.clone(),
            url: url("regras/aparencia-virtudes-vontade"),
            summary: text.clone(),
            path: None,
            terms: vec![v.name.clone()],
            autolink: true,
            detail: Some(Detail {
                description: text,
                levels: Some(levels_json(&v.levels)),
            }),
        });
    }
    for r in src.paths {
        out.push(RefTarget {
            id: r.id.clone(),
            kind: r.kind.to_string(),
            name: r.name.clone(),
            url: url(&r.page),
            summary: r.summary.clone(),
            path: Some(r.path.clone()),
            terms: vec![r.name.clone()],
            autolink: r.autolink,
            detail: None,
        });
    }
    let attr_name = |id: &str| {
        attributes
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| id.to_string())
    };
    for a in &arts {
        let levels: Vec<&str> = a.levels.iter().map(|l| l.name.as_str()).collect();
        out.push(RefTarget {
            id: a.id.clone(),
            kind: "arte".to_string(),
            name: a.name.clone(),
            url: url(&format!("artes/catalogo#{}", a.id)),
            summary: short(&format!(
                "{} \u{b7} conjura com {} \u{b7} {}",
                a.category.id(),
                attr_name(&a.casting_attribute),
                levels.join(", ")
            )),
            path: None,
            terms: vec![a.name.clone()],
            autolink: multi_word(&a.name),
            detail: None,
        });
    }
    Ok(out)
}

/// Uma escala no formato do arquivo: `nivel`, `rotulo`, `texto` e, nas
/// Virtudes, `conduta`.
fn levels_json(levels: &[LevelText]) -> Value {
    Value::Array(
        levels
            .iter()
            .map(|l| {
                let mut v = json!({ "nivel": l.level, "rotulo": l.label, "texto": l.text });
                if let Some(c) = &l.conduct {
                    v["conduta"] = json!(c);
                }
                v
            })
            .collect(),
    )
}
