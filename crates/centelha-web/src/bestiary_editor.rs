//! O motor do editor do bestiário no navegador (feature `bestiary-editor`, a página `bestiario/editor/`).
//!
//! O que a tela do editor chama, sem tela: os catálogos enxutos entram uma vez ([`Editor::load`], com
//! o texto que o gerador escreveu na página, ver `centelha_data::editor_data`), e cada função
//! recebe a fonte da criatura em JSON e devolve texto. As mesmas funções saem do WebAssembly
//! como exportações `wasm-bindgen` (o módulo `exports`), para o JavaScript da página chamar; a
//! tela do Frontend pode chamar as de cima direto, em Rust.
//!
//! O editor só calcula e confere: nada aqui escreve fora da memória. O rascunho fica no navegador de
//! quem usa (`centelha:bestiario:edicoes-v3`, [`centelha_engine::bestiary_editor::DRAFTS_STORAGE_KEY`]) e é
//! da tela guardá-lo.

use centelha_engine::bestiary_card::{CardTables, bestiary_card};
use centelha_engine::bestiary_editor as editor;
use centelha_engine::bestiary_source::{SourceCatalogs, SourceContract};
use centelha_engine::creature::Tables;
use leptos::serde_json::{self, Value};

/// Os dados enxutos da página, como o gerador os escreve (um texto JSON por catálogo).
#[derive(Debug, Clone, Copy)]
pub struct EditorData<'a> {
    pub rules: &'a str,
    pub weapons: &'a str,
    pub armors: &'a str,
    pub shields: &'a str,
    pub skills: &'a str,
    pub techniques: &'a str,
    pub arts: &'a str,
    pub effects: &'a str,
    pub element_vocab: &'a str,
}

/// Um problema do contrato da fonte: onde (o caminho com pontos, vazio na raiz) e o quê.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub path: String,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.path.is_empty() {
            f.write_str(&self.message)
        } else {
            write!(f, "{}: {}", self.path, self.message)
        }
    }
}

/// O pool e o dano de um ataque, prontos para rolar.
pub use centelha_engine::bestiary_editor::AttackRoll;

/// As tabelas do card e o contrato da fonte, montados com os catálogos.
pub struct Editor {
    tables: CardTables,
    contract: SourceContract,
}

impl std::fmt::Debug for Editor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Editor").finish_non_exhaustive()
    }
}

/// A coluna do erro em caracteres: o `column()` do `serde_json` conta bytes, e com uma letra acentuada antes do
/// erro na mesma linha o número ficaria maior que o que a pessoa vê.
fn char_column(text: &str, line: usize, byte_column: usize) -> usize {
    let before = byte_column.saturating_sub(1);
    text.lines()
        .nth(line.saturating_sub(1))
        .map_or(byte_column, |l| {
            l.char_indices().take_while(|(i, _)| *i < before).count() + 1
        })
}

/// Lê o JSON de `what` (a fonte ou um catálogo). O erro diz onde: o `JSON.parse` do site atual
/// escreve em inglês e conforme o navegador, e o `serde_json`, em inglês também; a frase é nova.
fn read(text: &str, what: &str) -> Result<Value, String> {
    use serde_json::error::Category;
    serde_json::from_str(text).map_err(|e| {
        let (line, column) = (e.line(), char_column(text, e.line(), e.column()));
        match e.classify() {
            Category::Eof => {
                format!("{what}: o JSON termina antes de fechar (linha {line}, coluna {column})")
            }
            Category::Syntax => {
                format!("{what}: erro de sintaxe no JSON (linha {line}, coluna {column})")
            }
            Category::Data | Category::Io => {
                format!("{what}: o texto não é um JSON válido (linha {line}, coluna {column})")
            }
        }
    })
}

fn problems(issues: &[centelha_engine::bestiary_source::Issue]) -> Vec<Problem> {
    issues
        .iter()
        .map(|i| Problem {
            path: i.path_text(),
            message: i.message.clone(),
        })
        .collect()
}

impl Editor {
    /// Monta o editor com os catálogos enxutos.
    pub fn load(data: &EditorData<'_>) -> Result<Editor, String> {
        let data_error = |e: centelha_data::DataError| e.to_string();
        let creature = Tables::new(
            centelha_data::parse_rules(data.rules).map_err(data_error)?,
            centelha_data::parse_weapons(data.weapons).map_err(data_error)?,
            centelha_data::parse_armors(data.armors).map_err(data_error)?,
            centelha_data::parse_shields(data.shields).map_err(data_error)?,
        );
        let arts = centelha_data::editor_data::parse_pairs(data.arts).map_err(data_error)?;
        let art_ids = arts.iter().map(|(id, _)| id.clone()).collect();
        let tables = CardTables::from_lean(
            creature,
            read(data.weapons, "armas")?,
            read(data.rules, "regras")?,
            centelha_data::editor_data::parse_ids(data.skills).map_err(data_error)?,
            centelha_data::editor_data::parse_pairs(data.techniques).map_err(data_error)?,
            arts,
        )
        .map_err(|e| e.to_string())?;
        let contract = SourceContract::new(&SourceCatalogs {
            art_ids,
            effect_ids: centelha_data::editor_data::parse_ids(data.effects).map_err(data_error)?,
            element_words: centelha_data::editor_data::parse_ids(data.element_vocab)
                .map_err(data_error)?,
        });
        Ok(Editor { tables, contract })
    }

    /// "Nova criatura": o rascunho, em JSON com dois espaços de recuo.
    pub fn new_creature() -> String {
        editor::to_json(&editor::new_creature())
    }

    /// Os textos que faltam ao rascunho (`fisiologia`, `comportamento`, `descricao`).
    pub fn gaps(source: &str) -> Result<Vec<&'static str>, String> {
        Ok(editor::draft_gaps(&read(source, "fonte")?))
    }

    /// O rascunho com um marcador no lugar de cada texto que falta.
    pub fn placeholders(source: &str) -> Result<String, String> {
        Ok(editor::to_json(&editor::draft_with_placeholders(&read(
            source, "fonte",
        )?)))
    }

    /// Confere a fonte contra o contrato: a criatura completa (`draft` falso) ou o rascunho
    /// (`draft` verdadeiro, que aceita sem os três textos). Devolve a fonte lida, em JSON, ou os
    /// problemas.
    pub fn validate(&self, source: &str, draft: bool) -> Result<String, Vec<Problem>> {
        let v = read(source, "fonte").map_err(|message| {
            vec![Problem {
                path: String::new(),
                message,
            }]
        })?;
        let out = if draft {
            self.contract.validate_draft(&v)
        } else {
            self.contract.validate_source(&v)
        };
        out.map(|ok| editor::to_json(&ok))
            .map_err(|issues| problems(&issues))
    }

    /// Os valores calculados que a prévia mostra (`derivados`), em JSON.
    pub fn preview(&self, source: &str) -> Result<String, String> {
        let v = read(source, "fonte")?;
        editor::derived_preview(&self.tables, &v)
            .map(|d| editor::to_json(&d))
            .map_err(|e| e.to_string())
    }

    /// O pool e o dano do ataque de nome `name`.
    pub fn attack(&self, source: &str, name: &str) -> Result<AttackRoll, String> {
        let v = read(source, "fonte")?;
        editor::attack_roll(&self.tables, &v, name).map_err(|e| e.to_string())
    }

    /// O card da criatura, em JSON.
    pub fn card(&self, source: &str) -> Result<String, String> {
        let v = read(source, "fonte")?;
        bestiary_card(&self.tables, &v)
            .map(|c| editor::to_json(&c))
            .map_err(|e| e.to_string())
    }

    /// O JSON para copiar e exportar, depois do contrato inteiro.
    pub fn export(&self, source: &str) -> Result<String, Vec<Problem>> {
        let v = read(source, "fonte").map_err(|message| {
            vec![Problem {
                path: String::new(),
                message,
            }]
        })?;
        self.contract
            .to_json(&v)
            .map_err(|issues| problems(&issues))
    }
}

/// As exportações do WebAssembly do editor: o que o JavaScript da página chama. Guardam o
/// [`Editor`] no módulo (um por página) e devolvem texto; o erro vai como texto, uma linha por
/// problema.
#[cfg(feature = "bestiary-editor")]
pub mod exports {
    use std::cell::RefCell;

    use wasm_bindgen::prelude::wasm_bindgen;

    use super::{Editor, EditorData, Problem};

    thread_local! {
        static EDITOR: RefCell<Option<Editor>> = const { RefCell::new(None) };
    }

    fn lines(list: &[Problem]) -> String {
        list.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn with<T>(f: impl FnOnce(&Editor) -> Result<T, String>) -> Result<T, String> {
        EDITOR.with(|e| {
            f(e.borrow()
                .as_ref()
                .ok_or("os catálogos não foram carregados")?)
        })
    }

    /// Carrega os catálogos enxutos (o texto de cada bloco de dados da página).
    #[wasm_bindgen]
    #[allow(clippy::too_many_arguments, reason = "um texto por catálogo")]
    pub fn editor_load(
        rules: &str,
        weapons: &str,
        armors: &str,
        shields: &str,
        skills: &str,
        techniques: &str,
        arts: &str,
        effects: &str,
        element_vocab: &str,
    ) -> Result<(), String> {
        let editor = Editor::load(&EditorData {
            rules,
            weapons,
            armors,
            shields,
            skills,
            techniques,
            arts,
            effects,
            element_vocab,
        })?;
        EDITOR.with(|e| *e.borrow_mut() = Some(editor));
        Ok(())
    }

    /// "Nova criatura".
    #[wasm_bindgen]
    pub fn editor_new() -> String {
        Editor::new_creature()
    }

    /// Os textos que faltam ao rascunho, em JSON.
    #[wasm_bindgen]
    pub fn editor_gaps(source: &str) -> Result<String, String> {
        Editor::gaps(source).map(|g| leptos::serde_json::to_string(&g).unwrap_or_default())
    }

    /// O rascunho com marcadores no lugar dos textos que faltam.
    #[wasm_bindgen]
    pub fn editor_placeholders(source: &str) -> Result<String, String> {
        Editor::placeholders(source)
    }

    /// Confere a fonte (`draft`: o rascunho incompleto também vale).
    #[wasm_bindgen]
    pub fn editor_validate(source: &str, draft: bool) -> Result<String, String> {
        with(|e| e.validate(source, draft).map_err(|p| lines(&p)))
    }

    /// A prévia dos valores calculados, em JSON.
    #[wasm_bindgen]
    pub fn editor_preview(source: &str) -> Result<String, String> {
        with(|e| e.preview(source))
    }

    /// O pool e o dano do ataque, `pool / dano`.
    #[wasm_bindgen]
    pub fn editor_attack(source: &str, name: &str) -> Result<String, String> {
        with(|e| {
            e.attack(source, name)
                .map(|a| format!("{} / {}", a.pool, a.damage))
        })
    }

    /// O card da criatura, em JSON.
    #[wasm_bindgen]
    pub fn editor_card(source: &str) -> Result<String, String> {
        with(|e| e.card(source))
    }

    /// O JSON para copiar e exportar.
    #[wasm_bindgen]
    pub fn editor_export(source: &str) -> Result<String, String> {
        with(|e| e.export(source).map_err(|p| lines(&p)))
    }
}
