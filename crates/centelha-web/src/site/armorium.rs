//! O Armorium: as imagens das armas, armaduras e escudos (ADR 0014).
//!
//! Cada peça tem a versão comum e a Relíquia em cada estilo (o comum e os das
//! raças). As imagens moram em `content/public/armorium/<estilo>/`:
//! `<item>.webp` e `<item>-reliquia.webp`, cada uma com a miniatura
//! `.mini.webp`. O índice `content/data/armorium-imagens.json` diz os estilos
//! (na ordem do seletor) e, por item, em quais estilos ele tem imagem.
//!
//! A versão comum do estilo comum é a padrão; todas as outras são
//! alternativas de aparência, sem mudar regra nenhuma. A raça não escolhe a
//! versão: o jogador escolhe na ficha, e a peça guarda a escolha (`versao`).
//!
//! A imagem vai sempre inteira, num quadro com `object-fit: contain` (R10).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use leptos::serde_json::{self, Value};

use super::SiteError;
use super::bestiary::webp_size;

/// A pasta de `content/public/` (e de `dist/`) com as imagens.
pub const IMAGE_DIR: &str = "armorium";

/// O arquivo do índice, em `content/data/`.
pub const INDEX_FILE: &str = "armorium-imagens.json";

/// Um estilo: o id (o nome da pasta) e o nome que aparece no seletor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Style {
    pub id: String,
    pub name: String,
}

/// O índice lido.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Armorium {
    /// Os estilos, o comum primeiro.
    pub styles: Vec<Style>,
    /// Por item, os estilos em que ele tem imagem (sempre com a Relíquia).
    pub items: BTreeMap<String, Vec<String>>,
}

/// O id da versão: o estilo, com `-reliquia` na Relíquia.
pub fn version_id(style: &str, relic: bool) -> String {
    if relic {
        format!("{style}-reliquia")
    } else {
        style.to_owned()
    }
}

/// O caminho de uma imagem dentro de `armorium/` (sem a base).
pub fn file(style: &str, item: &str, relic: bool, mini: bool) -> String {
    format!(
        "{style}/{item}{}{}.webp",
        if relic { "-reliquia" } else { "" },
        if mini { ".mini" } else { "" }
    )
}

fn bad(reason: impl Into<String>) -> SiteError {
    SiteError::Page(format!("{INDEX_FILE}: {}", reason.into()))
}

impl Armorium {
    /// Lê o índice de `content/data/`.
    pub fn load(content_dir: &Path) -> Result<Self, SiteError> {
        let path = content_dir.join("data").join(INDEX_FILE);
        let text = std::fs::read_to_string(&path).map_err(super::io_error(&path))?;
        Self::parse(&text)
    }

    /// Lê o texto do índice.
    pub fn parse(text: &str) -> Result<Self, SiteError> {
        let v: Value = serde_json::from_str(text).map_err(|e| bad(e.to_string()))?;
        let styles = v
            .get("estilos")
            .and_then(Value::as_array)
            .ok_or_else(|| bad("falta a lista `estilos`"))?
            .iter()
            .map(|s| {
                let get = |k: &str| s.get(k).and_then(Value::as_str).map(str::to_owned);
                match (get("id"), get("nome")) {
                    (Some(id), Some(name)) => Ok(Style { id, name }),
                    _ => Err(bad("estilo sem `id` ou `nome`")),
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        if styles.first().map(|s| s.id.as_str()) != Some("comum") {
            return Err(bad("o primeiro estilo tem de ser o `comum`"));
        }
        let mut items = BTreeMap::new();
        if let Some(map) = v.get("itens").and_then(Value::as_object) {
            for (item, list) in map {
                let list: Vec<String> = list
                    .as_array()
                    .ok_or_else(|| bad(format!("`{item}` não é lista")))?
                    .iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect();
                if let Some(s) = list.iter().find(|s| !styles.iter().any(|x| &x.id == *s)) {
                    return Err(bad(format!("`{item}` tem o estilo desconhecido `{s}`")));
                }
                if !list.iter().any(|s| s == "comum") {
                    return Err(bad(format!("`{item}` não tem a versão comum")));
                }
                items.insert(item.clone(), list);
            }
        }
        Ok(Armorium { styles, items })
    }

    /// Todas as imagens do índice, com o caminho dentro de `armorium/`.
    pub fn files(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (item, styles) in &self.items {
            for s in styles {
                for relic in [false, true] {
                    for mini in [false, true] {
                        out.push(file(s, item, relic, mini));
                    }
                }
            }
        }
        out
    }

    /// O bloco que a ficha lê (`ficha-armorium`): a pasta com a base, os
    /// estilos e, por item, os estilos com imagem.
    pub fn sheet_json(&self, base: &str) -> String {
        let styles: Vec<Value> = self
            .styles
            .iter()
            .map(|s| serde_json::json!({"id": s.id, "nome": s.name}))
            .collect();
        let v = serde_json::json!({
            "pasta": format!("{base}{IMAGE_DIR}/"),
            "estilos": styles,
            "itens": self.items,
        });
        serde_json::to_string(&v)
            .unwrap_or_default()
            .replace("</", "<\\/")
    }
}

/// Uma peça da galeria: o id, o nome e o grupo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub name: String,
}

/// Um grupo da galeria (Armas corpo a corpo, à distância, Armaduras, Escudos,
/// Acessórios), com as peças que têm imagem, na ordem do catálogo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub title: &'static str,
    pub entries: Vec<Entry>,
}

/// Os grupos da galeria, lidos dos catálogos de `content/data/`.
pub fn groups(content_dir: &Path, armorium: &Armorium) -> Result<Vec<Group>, SiteError> {
    let read = |name: &str| -> Result<Value, SiteError> {
        let path = content_dir.join("data").join(name);
        let text = std::fs::read_to_string(&path).map_err(super::io_error(&path))?;
        serde_json::from_str(&text).map_err(|e| SiteError::Page(format!("{name}: {e}")))
    };
    let list = |v: &Value, keep: &dyn Fn(&Value) -> bool| -> Vec<Entry> {
        v.as_array().map_or_else(Vec::new, |a| {
            a.iter()
                .filter(|x| keep(x))
                .filter_map(|x| {
                    let id = x.get("id")?.as_str()?;
                    let name = x.get("nome")?.as_str()?;
                    armorium.items.contains_key(id).then(|| Entry {
                        id: id.to_owned(),
                        name: name.to_owned(),
                    })
                })
                .collect()
        })
    };
    // a classe mora no bloco `arma` (o catálogo achatado a põe na raiz)
    let ranged = |x: &Value| {
        let class = x
            .get("arma")
            .and_then(|a| a.get("classe"))
            .or_else(|| x.get("classe"));
        matches!(
            class.and_then(Value::as_str),
            Some("distancia" | "arremesso")
        )
    };
    let weapons = read("armas.json")?;
    let shop = |x: &Value| x.get("soCriatura").and_then(Value::as_bool) != Some(true);
    let groups = vec![
        Group {
            title: "Armas Corpo a Corpo",
            entries: list(&weapons, &|x| shop(x) && !ranged(x)),
        },
        Group {
            title: "Armas à Distância",
            entries: list(&weapons, &|x| shop(x) && ranged(x)),
        },
        Group {
            title: "Armaduras",
            entries: list(&read("armaduras.json")?, &|_| true),
        },
        Group {
            title: "Escudos",
            entries: list(&read("escudos.json")?, &|_| true),
        },
        Group {
            title: "Acessórios",
            entries: list(&read("armas-extras.json")?, &|_| true),
        },
    ];
    Ok(groups
        .into_iter()
        .filter(|g| !g.entries.is_empty())
        .collect())
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// O HTML da galeria (`armorium/`): o seletor de estilo e de Relíquia e os
/// cards. Sem script: cada card leva uma `<img>` por versão, e o CSS mostra
/// só a escolhida (`:has`); as escondidas, com `loading="lazy"`, não
/// carregam. O item sem imagem num estilo mostra a comum daquele lado.
pub fn gallery_html(
    base: &str,
    content_dir: &Path,
    armorium: &Armorium,
    groups: &[Group],
) -> Result<String, SiteError> {
    let mut h = String::new();
    h.push_str("<div class=\"armorium\">");
    h.push_str("<fieldset class=\"av-sel\"><legend>Versão</legend><div class=\"av-estilos\">");
    for (i, s) in armorium.styles.iter().enumerate() {
        let _ = write!(
            h,
            "<label class=\"chk\"><input type=\"radio\" name=\"av-estilo\" value=\"{}\"{} />{}</label>",
            esc(&s.id),
            if i == 0 { " checked" } else { "" },
            esc(&s.name)
        );
    }
    h.push_str("</div><label class=\"chk av-rel\"><input type=\"checkbox\" name=\"av-reliquia\" />Relíquia</label></fieldset>");
    // as regras do seletor: um estilo marcado esconde as imagens dos outros
    h.push_str("<style>");
    for s in &armorium.styles {
        let id = esc(&s.id);
        let _ = write!(
            h,
            ".armorium:has([name=av-estilo][value=\"{id}\"]:checked) .av-img:not([data-e=\"{id}\"]){{display:none}}"
        );
    }
    h.push_str(".armorium:has([name=av-reliquia]:checked) .av-img[data-r=\"0\"],.armorium:not(:has([name=av-reliquia]:checked)) .av-img[data-r=\"1\"]{display:none}");
    h.push_str("</style>");
    let folder = format!("{base}{IMAGE_DIR}/");
    let public = content_dir.join("public").join(IMAGE_DIR);
    for g in groups {
        let _ = write!(h, "<h2>{}</h2><div class=\"av-grade\">", esc(g.title));
        for e in &g.entries {
            let own = armorium.items.get(&e.id).cloned().unwrap_or_default();
            let name = esc(&e.name);
            let _ = write!(h, "<figure class=\"av-card\"><div class=\"av-quadro\">");
            for s in &armorium.styles {
                // o item sem imagem neste estilo mostra a comum
                let from = if own.contains(&s.id) {
                    s.id.as_str()
                } else {
                    "comum"
                };
                for relic in [false, true] {
                    let mini = file(from, &e.id, relic, true);
                    let full = file(from, &e.id, relic, false);
                    let path = public.join(&mini);
                    let bytes = std::fs::read(&path).map_err(super::io_error(&path))?;
                    let (w, ht) = webp_size(&bytes).ok_or_else(|| {
                        SiteError::Page(format!("{}: não é um WebP que se leia", path.display()))
                    })?;
                    let alt = if relic {
                        format!("{name} (Relíquia, {})", esc(&s.name))
                    } else {
                        format!("{name} ({})", esc(&s.name))
                    };
                    let _ = write!(
                        h,
                        "<a class=\"av-img\" data-e=\"{}\" data-r=\"{}\" href=\"{folder}{}\"><img src=\"{folder}{}\" srcset=\"{folder}{} 256w, {folder}{} 768w\" sizes=\"11rem\" width=\"{w}\" height=\"{ht}\" alt=\"{alt}\" loading=\"lazy\" decoding=\"async\" /></a>",
                        esc(&s.id),
                        u8::from(relic),
                        esc(&full),
                        esc(&mini),
                        esc(&mini),
                        esc(&full),
                    );
                }
            }
            let _ = write!(h, "</div><figcaption>{name}</figcaption></figure>");
        }
        h.push_str("</div>");
    }
    h.push_str("</div>");
    Ok(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_and_file_names() {
        assert_eq!(version_id("nordico", true), "nordico-reliquia");
        assert_eq!(version_id("comum", false), "comum");
        assert_eq!(
            file("gotico", "adaga", true, true),
            "gotico/adaga-reliquia.mini.webp"
        );
        assert_eq!(file("comum", "adaga", false, false), "comum/adaga.webp");
    }

    /// O índice de `content/` só lista arquivos que existem, e só itens do
    /// catálogo; e nenhuma imagem da pasta fica fora do índice.
    #[test]
    fn the_index_matches_the_folder_and_the_catalog() {
        let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let a = Armorium::load(&content).unwrap();
        let folder = content.join("public").join(IMAGE_DIR);
        let listed = a.files();
        for f in &listed {
            assert!(folder.join(f).is_file(), "falta {f}");
        }
        let mut on_disk = Vec::new();
        for s in &a.styles {
            if let Ok(dir) = std::fs::read_dir(folder.join(&s.id)) {
                for e in dir.flatten() {
                    on_disk.push(format!("{}/{}", s.id, e.file_name().to_string_lossy()));
                }
            }
        }
        for f in &on_disk {
            assert!(listed.contains(f), "{f} está na pasta e não no índice");
        }
        let mut ids = Vec::new();
        for name in [
            "armas.json",
            "armaduras.json",
            "escudos.json",
            "armas-extras.json",
        ] {
            let text = std::fs::read_to_string(content.join("data").join(name)).unwrap();
            let v: Value = serde_json::from_str(&text).unwrap();
            for x in v.as_array().unwrap() {
                ids.push(x["id"].as_str().unwrap().to_owned());
            }
        }
        for item in a.items.keys() {
            assert!(ids.contains(item), "{item} não está em nenhum catálogo");
        }
    }

    #[test]
    fn index_needs_the_common_version() {
        let ok = r#"{"estilos":[{"id":"comum","nome":"Comum"},{"id":"gotico","nome":"G"}],"itens":{"adaga":["comum","gotico"]}}"#;
        let a = Armorium::parse(ok).unwrap();
        assert_eq!(a.files().len(), 8);
        let sem_comum = r#"{"estilos":[{"id":"comum","nome":"Comum"},{"id":"gotico","nome":"G"}],"itens":{"adaga":["gotico"]}}"#;
        assert!(Armorium::parse(sem_comum).is_err());
        let estranho =
            r#"{"estilos":[{"id":"comum","nome":"Comum"}],"itens":{"adaga":["comum","x"]}}"#;
        assert!(Armorium::parse(estranho).is_err());
    }
}
