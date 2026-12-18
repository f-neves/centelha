//! O "Adicionar à Mesa" do bestiário (tarefa 108, o `abrirMesas` do `bestiario.astro` do site atual): a criatura
//! entra no bestiário de uma campanha (a aba Criaturas da mesa) ou sai dele. A janela lista as mesas em que a
//! pessoa é Mestre, com a caixa marcada quando a criatura já está lá; desmarcar tira.
//!
//! A página do bestiário não carrega este código: o clique no botão baixa o pacote das Criaturas (ADR 0010), que
//! já fala com `mesa_criaturas`, e chama a entrada dele. A janela (`#mesa-dlg`) já vem no HTML da página.
//!
//! Aqui está o que a janela decide sozinha (o título, a lista, o que entra e o que sai, o aviso de feito), puro e
//! testado; os pedidos, a ordem e os textos do banco são do `centelha-supabase` (`table_creatures`).
//!
//! Diferenças de propósito (regra 9): um segundo clique enquanto a janela carrega ou grava não abre outra; a
//! sessão que não renovou por falta de rede diz isso, em vez de pedir a entrada; e a falha ao ler quais mesas já
//! têm a criatura é erro, em vez de abrir a janela com tudo desmarcado.

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(any(test, target_arch = "wasm32"))]
mod busy;
#[cfg(target_arch = "wasm32")]
pub use browser::abrir;

use centelha_supabase::TableRef;

use crate::escape;

/// Os `id` da janela, que o gerador escreve na página do bestiário.
pub mod ids {
    pub const DIALOG: &str = "mesa-dlg";
    pub const TITLE: &str = "md-t";
    pub const SUBTITLE: &str = "md-sub";
    pub const LIST: &str = "md-lista";
    pub const NOTE: &str = "md-nota";
    pub const ALL: &str = "md-todas";
    pub const CANCEL: &str = "md-cancelar";
    pub const SAVE: &str = "md-salvar";
}

/// O título do aviso de feito.
pub const DONE_TITLE: &str = "Pronto";

/// O título da janela: `${nomeCriatura} nas suas mesas`.
#[must_use]
pub fn title(name: &str) -> String {
    format!("{name} nas suas mesas")
}

/// A linha de baixo do título, por quantas mesas há.
#[must_use]
pub fn subtitle(count: usize) -> &'static str {
    if count == 1 {
        "Marque para separar esta criatura para a campanha."
    } else {
        "Marque as campanhas que recebem esta criatura."
    }
}

/// As caixas da janela: "Todas as mesas" quando há mais de uma, e uma por mesa, marcada se a criatura já está
/// lá. O nome vai escapado; o `id` também (no site atual ia cru, regra 9).
#[must_use]
pub fn list_html(tables: &[TableRef], inside: &[String]) -> String {
    let all = if tables.len() > 1 {
        format!(
            "<label class=\"md-item md-todas\"><input type=\"checkbox\" id=\"{}\" /> <span class=\"mi-n\">Todas as mesas</span></label>",
            ids::ALL
        )
    } else {
        String::new()
    };
    let items: String = tables
        .iter()
        .map(|t| {
            let there = inside.contains(&t.id);
            format!(
                "<label class=\"md-item\">\n<input type=\"checkbox\" data-mesa=\"{}\"{} />\n<span class=\"mi-n\">{}</span>\n<span class=\"mi-e\">{}</span>\n</label>",
                escape(&t.id),
                if there { " checked" } else { "" },
                escape(&t.name),
                if there { "já está lá" } else { "" }
            )
        })
        .collect();
    all + &items
}

/// O que o "Salvar" grava, das caixas `(id da mesa, marcada)`: as marcadas que ainda não tinham a criatura
/// entram; as desmarcadas que tinham saem.
#[must_use]
pub fn changes(boxes: &[(String, bool)], inside: &[String]) -> (Vec<String>, Vec<String>) {
    let pick = |want: bool| {
        boxes
            .iter()
            .filter(|(id, on)| *on == want && inside.contains(id) != want)
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>()
    };
    (pick(true), pick(false))
}

/// O aviso de feito: `${nome} entrou em A, B e saiu de C.`, e a frase de onde ela fica só quando algo entrou
/// (depois de só tirar, o conselho seria sobre uma criatura que não está mais lá).
#[must_use]
pub fn done_text(name: &str, tables: &[TableRef], add: &[String], remove: &[String]) -> String {
    let name_of = |id: &String| {
        tables
            .iter()
            .find(|t| &t.id == id)
            .map(|t| t.name.as_str())
            .filter(|n| !n.is_empty())
            .unwrap_or("mesa")
    };
    let join = |ids: &[String]| ids.iter().map(name_of).collect::<Vec<_>>().join(", ");
    let parts: Vec<String> = [
        (!add.is_empty()).then(|| format!("entrou em {}", join(add))),
        (!remove.is_empty()).then(|| format!("saiu de {}", join(remove))),
    ]
    .into_iter()
    .flatten()
    .collect();
    let place = if add.is_empty() {
        ""
    } else {
        " Ela fica na aba Criaturas da mesa, e só chega aos jogadores quando você liberar."
    };
    format!("{name} {}.{place}", parts.join(" e "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(id: &str, name: &str) -> TableRef {
        TableRef {
            id: id.into(),
            name: name.into(),
        }
    }

    #[test]
    fn the_title_and_the_line_below_follow_the_page() {
        assert_eq!(title("Goblin"), "Goblin nas suas mesas");
        assert_eq!(
            subtitle(1),
            "Marque para separar esta criatura para a campanha."
        );
        assert_eq!(
            subtitle(2),
            "Marque as campanhas que recebem esta criatura."
        );
    }

    #[test]
    fn one_table_has_no_all_box_and_marks_what_is_there() {
        let h = list_html(&[table("m1", "Mesa <A>")], &["m1".into()]);
        assert!(!h.contains("md-todas"));
        assert!(h.contains("data-mesa=\"m1\" checked />"), "{h}");
        assert!(
            h.contains("<span class=\"mi-n\">Mesa &lt;A&gt;</span>"),
            "{h}"
        );
        assert!(h.contains("<span class=\"mi-e\">já está lá</span>"), "{h}");
    }

    #[test]
    fn two_tables_have_the_all_box_first() {
        let h = list_html(&[table("m1", "A"), table("m\"2", "B")], &[]);
        assert!(h.starts_with(
            "<label class=\"md-item md-todas\"><input type=\"checkbox\" id=\"md-todas\" />"
        ));
        assert!(h.contains("data-mesa=\"m&quot;2\" />"), "{h}");
        assert!(!h.contains("checked"));
        assert_eq!(h.matches("<span class=\"mi-e\"></span>").count(), 2);
    }

    #[test]
    fn only_what_changed_is_written() {
        let boxes = [
            ("a".to_string(), true),
            ("b".to_string(), true),
            ("c".to_string(), false),
            ("d".to_string(), false),
        ];
        let inside = ["b".to_string(), "c".to_string()];
        assert_eq!(
            changes(&boxes, &inside),
            (vec!["a".to_string()], vec!["c".to_string()])
        );
        assert_eq!(changes(&boxes[1..2], &inside), (Vec::new(), Vec::new()));
    }

    #[test]
    fn the_done_text_names_the_tables() {
        let t = [table("a", "Norte"), table("b", "Sul"), table("c", "")];
        let s = |v: &[&str]| v.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();
        assert_eq!(
            done_text("Goblin", &t, &s(&["a", "b"]), &s(&["c"])),
            "Goblin entrou em Norte, Sul e saiu de mesa. Ela fica na aba Criaturas da mesa, e só chega aos jogadores quando você liberar."
        );
        assert_eq!(
            done_text("Goblin", &t, &[], &s(&["a"])),
            "Goblin saiu de Norte."
        );
    }
}
