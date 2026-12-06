//! O bloco `ficha-traco` da página da ficha: o que o modal do traço precisa e
//! que os catálogos da página (`ficha-*`) não trazem.
//!
//! No site atual, clicar no nome de uma linha de traço chama o
//! `openTraitModal` de `src/lib/ficha-engine.ts`, que monta tipo, nome,
//! descrição, régua de níveis e endereço e abre o diálogo das marcas. Aqui a
//! ilha (`sheet_editor`, `browser/trait_modal.rs`) faz o mesmo, guiada por uma
//! tabela por tipo de linha (o `data-kind` da régua) que este módulo escreve:
//! - `fonte`: o bloco do catálogo onde o traço é achado pelo id;
//! - `tipo`, e o `nome`, a `descricao` e os `niveis` quando não vêm do catálogo
//!   (ou quando o catálogo não os tem: a escala das Habilidades);
//! - `url`, já com a base, e `ancora`: o id do traço vai no fim do endereço.
//!
//! As descrições e as réguas do catálogo não se repetem aqui: a ilha lê dos
//! blocos que já estão na página.

use std::path::Path;

use leptos::serde_json::{Map, Value as Json, json};

use super::SiteError;
use super::nav;

/// Os textos que o site atual escreve no próprio código da ficha (o
/// `TRACO_DESC` de `ficha-engine.ts`), e não no `content/`.
const SPARK_TEXT: &str = "O nível de poder pessoal. A régua vai de 0 a 12, mas o personagem para em 6 (Semideus): acima disso não se destrava Proeza nenhuma, e os degraus divinos são do bestiário. Destrava os níveis das Proezas e dimensiona Energia e Mana.";
const WILLPOWER_TEXT: &str = "Reserva de determinação (0 a 12, piso 0, custo ×2 por nível). Gasta-se para potencializar ações, resistir a medo e manipulação, e conjurar.";
const APPEARANCE_TEXT: &str = "Traço próprio (0 a 12, piso 0, custo ×2 por nível). Modificador direcional na jogada social: ajuda alinhado (seduzir, impressionar) e atrapalha invertido (intimidar). A Compostura mascara parte dele.";
/// A Secundária livre e a Secundária sem descrição (o `openTraitModal`).
const FREE_SECONDARY_TEXT: &str = "Uma Secundária criada nesta mesa, fora do catálogo sugerido. Vale exatamente como qualquer outra: custa metade de uma primária, aceita Especialidade e segue a mesma escala de competência.";
const SECONDARY_FALLBACK_TEXT: &str = "Conhecimento ou ofício específico, de custo reduzido. Segue a mesma escala de competência das primárias.";

/// O JSON do bloco `ficha-traco`, pronto para ir dentro de um `<script>`.
pub fn trait_data(content_dir: &Path, base: &str) -> Result<String, SiteError> {
    let path = content_dir.join("data").join("regras.json");
    let text = std::fs::read_to_string(&path).map_err(super::io_error(&path))?;
    let rules: Json = leptos::serde_json::from_str(&text).map_err(|e| {
        SiteError::Data(centelha_data::DataError::Json {
            file: Some("regras.json".to_owned()),
            path: String::new(),
            reason: e.to_string(),
        })
    })?;
    let scale = |key: &str| rules.get(key).cloned().unwrap_or(Json::Null);
    let url = |path: &str| nav::url(base, path);
    let from = |kind: &str, source: &str, path: &str| json!({ "tipo": kind, "fonte": source, "url": url(path) });
    let fixed = |name: &str, text: &str, levels: &str, path: &str| json!({ "tipo": "traço", "nome": name, "descricao": text, "niveis": scale(levels), "url": url(path) });
    let mut kinds = Map::new();
    kinds.insert(
        "attr".into(),
        from("atributo", "ficha-atributos", "regras/atributos"),
    );
    let mut skill = from("habilidade", "ficha-habilidades", "regras/habilidades");
    skill["niveis"] = scale("escalaHabilidade");
    kinds.insert("skill".into(), skill);
    let mut secondary = from(
        "habilidade secundária",
        "ficha-secundarias",
        "regras/habilidades-secundarias#sec-",
    );
    secondary["descricao"] = SECONDARY_FALLBACK_TEXT.into();
    secondary["niveis"] = scale("escalaHabilidade");
    secondary["ancora"] = true.into();
    kinds.insert("skill2".into(), secondary);
    kinds.insert(
        "virtue".into(),
        from(
            "virtude",
            "ficha-virtudes",
            "regras/aparencia-virtudes-vontade",
        ),
    );
    for kind in ["ante", "anten"] {
        kinds.insert(
            kind.into(),
            from("antecedente", "ficha-antecedentes", "regras/antecedentes"),
        );
    }
    kinds.insert(
        "centelha".into(),
        fixed("Centelha", SPARK_TEXT, "escalaCentelha", "regras/centelha"),
    );
    kinds.insert(
        "willpower".into(),
        fixed(
            "Força de Vontade",
            WILLPOWER_TEXT,
            "escalaVontade",
            "regras/aparencia-virtudes-vontade",
        ),
    );
    kinds.insert(
        "aparencia".into(),
        fixed(
            "Aparência",
            APPEARANCE_TEXT,
            "escalaAparencia",
            "regras/aparencia-virtudes-vontade",
        ),
    );
    // A Secundária livre (`livre-1` a `livre-3`): o nome é o que se digitou.
    kinds.insert(
        "livre".into(),
        json!({
            "tipo": "habilidade secundária",
            "nome": "Secundária livre",
            "descricao": FREE_SECONDARY_TEXT,
            "niveis": scale("escalaHabilidade"),
            "url": url("regras/habilidades-secundarias"),
        }),
    );
    Ok(Json::Object(kinds).to_string().replace("</", "<\\/"))
}
