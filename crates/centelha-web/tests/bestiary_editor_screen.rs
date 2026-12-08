//! A tela do editor do bestiário (tarefa 059) sem navegador: o recálculo, o lugar do erro de JSON,
//! o id do endereço, a fonte publicada, e a página que o gerador escreve (fora da busca, com
//! `noindex`, o pacote do editor e os nove blocos) sem nenhum link do site levando a ela.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::{Path, PathBuf};

use centelha_web::bestiary_editor::{Editor, EditorData};
use centelha_web::bestiary_editor_screen::{
    DATA_IDS, ErrorAt, Fill, NOT_EDITABLE_TEXT, OPEN_FAILED_TEXT, VALID_TEXT, incomplete_text,
    json_error_at, leave_warns, published_source, recalc, saved_after, title_text, valid_id,
};
use centelha_web::site::Site;
use centelha_web::site::editor_data::{EDITOR_DATA_IDS, load_data};
use leptos::serde_json::{self, Value, json};

fn content() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

fn editor() -> Editor {
    let blocks = load_data(&content()).unwrap();
    let t = |i: usize| blocks[i].1.as_str();
    Editor::load(&EditorData {
        rules: t(0),
        weapons: t(1),
        armors: t(2),
        shields: t(3),
        skills: t(4),
        techniques: t(5),
        arts: t(6),
        effects: t(7),
        element_vocab: t(8),
    })
    .unwrap()
}

fn source(id: &str) -> String {
    std::fs::read_to_string(content().join(format!("data/bestiario/{id}.json"))).unwrap()
}

#[test]
fn the_screen_reads_the_blocks_the_generator_writes() {
    assert_eq!(DATA_IDS, EDITOR_DATA_IDS);
}

#[test]
fn a_full_source_is_valid_with_the_preview_and_the_export() {
    let e = editor();
    for id in ["aasimar", "aboleth", "arqueiro"] {
        let src = source(id);
        let o = recalc(&e, &src);
        assert!(o.problems.is_empty(), "{id}: {:?}", o.problems);
        assert_eq!(o.line, VALID_TEXT, "{id}");
        let valid = e.validate(&src, true).unwrap();
        assert_eq!(o.preview, e.preview(&valid).unwrap(), "{id}: a prévia");
        assert_eq!(
            o.export,
            e.export(&src).unwrap(),
            "{id}: o JSON para exportar"
        );
        assert_eq!(o.error_at, None);
    }
}

#[test]
fn a_new_creature_is_an_incomplete_draft() {
    let e = editor();
    let o = recalc(&e, &Editor::new_creature());
    assert!(o.problems.is_empty(), "{:?}", o.problems);
    let gaps = Editor::gaps(&Editor::new_creature()).unwrap();
    assert!(!gaps.is_empty());
    assert_eq!(o.line, incomplete_text(&gaps));
    assert!(o.line.starts_with("Rascunho incompleto: faltam "));
    assert!(o.line.ends_with(". Preencha para salvar ou exportar."));
    assert!(o.export.is_empty());
    assert!(!o.preview.is_empty());
}

#[test]
fn a_broken_json_says_where() {
    let e = editor();
    let src = "{\n  \"nome\": \"Ágata\",\n  \"x\": ,\n}";
    let o = recalc(&e, src);
    assert!(o.preview.is_empty() && o.export.is_empty() && o.line.is_empty());
    assert_eq!(o.problems.len(), 1);
    assert!(
        o.problems[0].contains("linha 3, coluna 8"),
        "{:?}",
        o.problems
    );
    let at = o.error_at.unwrap();
    assert_eq!((at.line, at.column), (3, 8));
    // a posição no campo, em UTF-16 (o "Á" conta um, e não os dois bytes)
    let want = src[..src.find("\"x\": ,").unwrap() + 5]
        .encode_utf16()
        .count();
    assert_eq!(at.offset as usize, want);
}

#[test]
fn the_error_offset_counts_utf16_and_the_end() {
    // um caractere fora do plano básico conta dois no campo
    let at = json_error_at("[\"😀\" x]").unwrap();
    assert_eq!((at.line, at.column), (1, 6));
    assert_eq!(at.offset, 6);
    // o JSON que termina antes de fechar aponta o fim
    let at = json_error_at("{\n  \"a\": 1").unwrap();
    assert_eq!(at.line, 2);
    assert!(at.offset as usize <= "{\n  \"a\": 1".len());
    assert_eq!(json_error_at("{\"a\": 1}"), None::<ErrorAt>);
}

#[test]
fn the_address_id_is_checked() {
    for ok in ["aasimar", "arconte-cao", "zumbi-humano", "a1"] {
        assert!(valid_id(ok), "{ok}");
    }
    for bad in [
        "",
        "../x",
        "a/b",
        "Aasimar",
        "a b",
        "ágata",
        "a.json",
        "a%2F",
        &"a".repeat(81),
    ] {
        assert!(!valid_id(bad), "{bad}");
    }
}

#[test]
fn the_title_has_the_name() {
    assert_eq!(title_text(Some("Aboleth")), "Editar Aboleth");
    assert_eq!(title_text(Some("  ")), "Editar criatura");
    assert_eq!(title_text(None), "Editar criatura");
}

#[test]
fn the_published_source_is_the_edition_with_an_empty_review() {
    let file = json!({ "id": "x", "edicao": { "id": "x", "revisao": [{ "a": 1 }], "nome": "X" } })
        .to_string();
    let v: Value = serde_json::from_str(&published_source(&file).unwrap()).unwrap();
    // a chave que existe fica no lugar dela, como no `{...m.edicao, revisao: []}`
    assert_eq!(
        serde_json::to_string(&v).unwrap(),
        r#"{"id":"x","revisao":[],"nome":"X"}"#
    );
    let file = json!({ "id": "x", "edicao": { "id": "x" } }).to_string();
    assert_eq!(
        published_source(&file).unwrap(),
        r#"{"id":"x","revisao":[]}"#
    );
    assert_eq!(published_source(r#"{"id":"x"}"#), Err(NOT_EDITABLE_TEXT));
    assert_eq!(
        published_source(r#"{"id":"x","edicao":null}"#),
        Err(NOT_EDITABLE_TEXT)
    );
    assert_eq!(published_source("<html>"), Err(OPEN_FAILED_TEXT));
}

#[test]
fn the_written_creature_files_open_in_the_editor() {
    let e = editor();
    let site = Site::load(&content(), "/centelha/").unwrap();
    let out = std::env::temp_dir().join(format!("centelha-editor-screen-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let pages = site.write(&out).unwrap();
    for id in ["aasimar", "aboleth", "arqueiro"] {
        let file = std::fs::read_to_string(out.join(format!("dados/criatura/{id}.json"))).unwrap();
        let src = published_source(&file).unwrap();
        assert!(
            e.validate(&src, false).is_ok(),
            "{id}: a fonte publicada não passa no contrato"
        );
    }

    let page = pages
        .iter()
        .find(|p| p.path == "bestiario/editor/index.html")
        .expect("a página do editor");
    let html = &page.html;
    assert!(html.contains("<meta name=\"robots\" content=\"noindex\">"));
    let main = &html[html.find("<main").unwrap()..];
    let main_tag = &main[..main.find('>').unwrap()];
    assert!(
        main_tag.contains("data-pagefind-ignore=\"all\""),
        "{main_tag}"
    );
    assert!(!main_tag.contains("data-pagefind-body"), "{main_tag}");
    assert!(
        html.contains("centelha_bestiario_editor"),
        "o pacote do editor"
    );
    for id in DATA_IDS {
        assert!(
            html.contains(&format!("<script type=\"application/json\" id=\"{id}\">")),
            "{id}"
        );
    }
    for id in [
        "ed-fonte",
        "ed-der",
        "ed-status",
        "ed-formatar",
        "ed-salvar",
        "ed-apagar",
        "ed-copiar",
        "ed-arquivo",
        "ed-json",
        "ed-voltar",
    ] {
        assert!(html.contains(&format!("id=\"{id}\"")), "{id}");
    }
    assert!(html.contains("role=\"status\""));
    assert!(html.contains("BestiaryEditorScreen"), "a ilha da tela");

    // nenhuma página leva ao editor (nem a dele mesma)
    for p in &pages {
        for link in [
            "href=\"/centelha/bestiario/editor",
            "href=\"bestiario/editor",
            "href=\"editor/",
            "href=\"../editor",
        ] {
            assert!(!p.html.contains(link), "{} leva ao editor ({link})", p.path);
        }
    }
    // e, se um dia houver sitemap, ele fica de fora
    let sitemap = out.join("sitemap.xml");
    if sitemap.exists() {
        assert!(
            !std::fs::read_to_string(sitemap)
                .unwrap()
                .contains("bestiario/editor")
        );
    }
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn an_imported_source_still_warns_on_leaving() {
    let stored = "{\"id\": \"aasimar\"}";
    let imported = "{\"id\": \"aboleth\"}";
    // aberto do que está guardado: é o guardado, e sair sem mexer não avisa
    let saved = saved_after(Fill::Stored, stored, "");
    assert_eq!(saved, stored);
    assert!(!leave_warns(stored, &saved));
    // importado: o guardado continua o de antes, e sair avisa até salvar
    let after = saved_after(Fill::Imported, imported, &saved);
    assert_eq!(after, stored);
    assert!(leave_warns(imported, &after));
    // importar o mesmo texto do guardado não muda nada a guardar
    assert!(!leave_warns(
        stored,
        &saved_after(Fill::Imported, stored, &saved)
    ));
}
