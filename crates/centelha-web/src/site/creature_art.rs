//! As imagens de uma criatura, pela regra da página do bestiário: a galeria do índice
//! (`content/data/bestiario-imagens.json`), na ordem dele, com os arquivos que existem; sem galeria, as `imagens` da
//! própria criatura. O bestiário e a mesa (`dados/mesa-bestiario.json`) escolhem por aqui.
//!
//! A peça do Grid tem outra regra ([`CreatureArt::piece`]): a imagem antiga da criatura, por escolha do
//! autor.
//!
//! O JSON da criatura não muda: ele segue o site atual, e a galeria entra só no que as telas mostram.

use std::path::{Path, PathBuf};

use centelha_data::bestiary_images::{BestiaryImages, CreatureImages, DEFAULT_STYLE, MAX_CAROUSEL};
use leptos::serde_json::{Value, json};

use super::bestiary::GALLERY_DIR;
use super::table_bestiary::monsters;
use super::{SiteError, io_error};

/// A lista com a imagem da peça de cada criatura, dentro do site: as duas páginas do combate da mesa a leem.
pub const PIECE_ART_FILE: &str = "dados/mesa-ilustracoes.json";

/// O índice e a pasta em que os arquivos têm de estar.
#[derive(Debug, Clone)]
pub struct CreatureArt {
    index: BestiaryImages,
    public: PathBuf,
}

impl CreatureArt {
    /// Lê o índice de `<content_dir>/data/`.
    pub fn load(content_dir: &Path) -> Self {
        Self {
            index: centelha_data::load_bestiary_images(content_dir),
            public: content_dir.join("public"),
        }
    }

    /// A pasta das imagens (`content/public/`).
    pub fn public(&self) -> &Path {
        &self.public
    }

    /// A galeria da criatura; vazia quando ela não tem.
    pub fn gallery(&self, id: &str) -> CreatureImages {
        let dir = self.public.join(GALLERY_DIR);
        let exists = |f: &str| dir.join(f).is_file();
        self.index
            .images_of(id, DEFAULT_STYLE, MAX_CAROUSEL, Some(&exists))
    }

    /// O caminho da imagem da peça da criatura, sem a base do site: a antiga (a primeira das `imagens`); sem ela, a miniatura
    /// da primeira da galeria.
    pub fn piece(&self, creature: &Value) -> Option<String> {
        if let Some(old) = creature.pointer("/imagens/0").and_then(Value::as_str) {
            return Some(old.to_owned());
        }
        let id = creature.get("id").and_then(Value::as_str)?;
        let main = self.gallery(id).all.into_iter().next()?;
        Some(format!("{GALLERY_DIR}/{}", main.thumbnail))
    }

    /// Os caminhos das imagens da criatura, sem a base do site: a galeria inteira, ou as `imagens` dela.
    pub fn paths(&self, creature: &Value) -> Vec<Value> {
        let id = creature
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let found = self.gallery(id).all;
        if found.is_empty() {
            return creature
                .get("imagens")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
        }
        found
            .iter()
            .map(|i| Value::String(format!("{GALLERY_DIR}/{}", i.file)))
            .collect()
    }
}

/// O texto de [`PIECE_ART_FILE`]: de cada criatura do bestiário, `[id, nome, endereço]`, com o endereço vazio na que não tem
/// imagem (o nome dela ainda conta: dois nomes iguais não dizem qual é).
///
/// # Errors
///
/// O bestiário que não se lê.
pub fn piece_art_json(content_dir: &Path, base: &str) -> Result<String, SiteError> {
    let art = CreatureArt::load(content_dir);
    let rows: Value = monsters(content_dir)?
        .iter()
        .map(|m| {
            let src = art
                .piece(m)
                .map_or_else(String::new, |p| format!("{base}{p}"));
            json!([m["id"], m["nome"], src])
        })
        .collect();
    Ok(rows.to_string())
}

/// Grava `<out_dir>/dados/mesa-ilustracoes.json`.
///
/// # Errors
///
/// O bestiário que não se lê, ou o arquivo que não se grava.
pub fn write_piece_art(content_dir: &Path, base: &str, out_dir: &Path) -> Result<(), SiteError> {
    let path = out_dir.join(PIECE_ART_FILE);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    std::fs::write(&path, piece_art_json(content_dir, base)?).map_err(io_error(&path))
}
