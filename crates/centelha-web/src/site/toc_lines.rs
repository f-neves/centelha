//! Os riscos da folha do "Nesta página" (tarefa 160): o tamanho e o feitio de
//! cada tópico, contados no HTML pronto da página e gravados num atributo
//! curto, para o navegador só repartir a altura.
//!
//! O [`crate::toc::OnThisPage`] deixa um [`slot`] depois de cada título, e o
//! [`fill`] o troca pelo resumo: `t5i8l3` são cinco linhas de texto, oito de
//! lista e três de tabela, na ordem da página (`q` é um quadro).

use std::fmt::Write as _;

use crate::toc::TocEntry;

/// As letras de uma linha de texto na coluna do capítulo.
const LINE: usize = 85;

/// O que não conta como texto da página.
const SKIPPED: [&str; 6] = ["script", "style", "template", "svg", "dialog", "nav"];

/// As etiquetas que ficam dentro de uma linha: as outras a quebram.
const INLINE: [&str; 14] = [
    "a", "b", "strong", "em", "i", "span", "small", "sup", "sub", "code", "abbr", "mark", "label",
    "kbd",
];

type Runs = Vec<(char, usize)>;

/// O lugar dos riscos do título `id`.
fn slot(id: &str) -> String {
    format!("<i data-de=\"{id}\"></i>")
}

fn push(runs: &mut Runs, kind: char, lines: usize) {
    match runs.last_mut() {
        Some((k, n)) if *k == kind => *n += lines,
        _ => runs.push((kind, lines)),
    }
}

/// As linhas de um trecho de HTML.
fn lines_of(html: &str) -> Runs {
    let mut runs = Runs::new();
    let mut letters = 0;
    let (mut table, mut item) = (0_usize, 0_usize);
    // a etiqueta do quadro aberto e quantas iguais a ela há dentro dele
    let mut frame: Option<(String, usize)> = None;
    let mut rest = html;
    while !rest.is_empty() {
        let (text, tag) = rest.split_once('<').unwrap_or((rest, ""));
        letters += text
            .split_whitespace()
            .map(|w| w.chars().count() + 1)
            .sum::<usize>();
        let Some((tag, after)) = tag.split_once('>') else {
            break;
        };
        rest = after;
        let closing = tag.starts_with('/');
        let name = tag.trim_start_matches('/');
        let name = name.split([' ', '/', '\n']).next().unwrap_or("");
        if !closing && SKIPPED.contains(&name) {
            let end = format!("</{name}>");
            rest = rest.find(&end).map_or("", |i| &rest[i + end.len()..]);
            continue;
        }
        if name.is_empty() || name.starts_with('!') || INLINE.contains(&name) {
            continue;
        }
        if table > 0 {
            // a tabela conta por linha dela, qualquer que seja o texto
            if closing && name == "tr" {
                push(&mut runs, 'l', 1);
            }
            letters = 0;
        } else if letters > 0 {
            let kind = match (&frame, item) {
                (Some(_), _) => 'q',
                (None, 0) => 't',
                (None, _) => 'i',
            };
            push(&mut runs, kind, ((letters + LINE / 2) / LINE).max(1));
            letters = 0;
        }
        let count = |n: usize| if closing { n.saturating_sub(1) } else { n + 1 };
        match name {
            "table" => table = count(table),
            "li" => item = count(item),
            _ => {}
        }
        frame = match frame {
            Some((of, n)) if of == name => Some((of, count(n))).filter(|(_, n)| *n > 0),
            None if !closing && ["callout", "formula"].iter().any(|c| tag.contains(c)) => {
                Some((name.to_string(), 1))
            }
            same => same,
        };
    }
    runs
}

/// Troca o lugar de cada título de `entries` pelos riscos do trecho dele, que
/// vai até o título seguinte. O tópico leva também o tamanho inteiro, com o
/// dos subtópicos. Um título que ainda não tem âncora na página fica como
/// está, para quem a põe depois chamar de novo.
pub(super) fn fill(doc: &str, entries: &[TocEntry]) -> String {
    let main = doc.find("<main").unwrap_or(0);
    let end = doc.find("</article>").unwrap_or(doc.len()).max(main);
    let starts: Option<Vec<usize>> = entries
        .iter()
        .map(|e| {
            let at = doc[main..end].find(&format!(" id=\"{}\"", e.id))?;
            Some(main + at)
        })
        .collect();
    let Some(starts) = starts else {
        return doc.to_string();
    };
    let runs: Vec<Runs> = (0..entries.len())
        .map(|i| {
            let stop = starts
                .get(i + 1)
                .map_or(end, |&next| doc[..next].rfind('<').unwrap_or(next));
            let section = doc.get(starts[i]..stop).unwrap_or("");
            let body = section.find("</h").map_or("", |i| &section[i..]);
            lines_of(body.split_once('>').map_or("", |(_, b)| b))
        })
        .collect();
    let size = |r: &Runs| r.iter().map(|(_, n)| n).sum::<usize>();
    let mut out = doc.to_string();
    for (i, entry) in entries.iter().enumerate() {
        let own = size(&runs[i]);
        let mut style = format!("--l:{own}");
        if entry.level == 2 {
            let parts = entries[i + 1..].iter().take_while(|e| e.level == 3).count();
            let whole = own + runs[i + 1..=i + parts].iter().map(size).sum::<usize>();
            let _ = write!(style, ";--t:{whole}");
        }
        let text = runs[i].iter().fold(String::new(), |mut s, (k, n)| {
            let _ = write!(s, "{k}{n}");
            s
        });
        let class = if own == 0 { "risco nada" } else { "risco" };
        let lines = format!(
            "<i class=\"{class}\" aria-hidden=\"true\" data-r=\"{text}\" style=\"{style}\"></i>"
        );
        out = out.replacen(&slot(&entry.id), &lines, 1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_text_lists_frames_and_table_rows() {
        let long = "a".repeat(200);
        let html = format!(
            "<p>{long}</p><ul><li>um</li><li>dois <b>três</b></li></ul>\
             <div class=\"callout\"><p>x</p><div>y</div></div><p>z</p>\
             <table><tr><td>1</td><td>2</td></tr><tr><td><p>3</p></td></tr></table>\
             <script>nada</script><p></p>"
        );
        assert_eq!(
            lines_of(&html),
            [('t', 2), ('i', 2), ('q', 2), ('t', 1), ('l', 2)]
        );
    }

    #[test]
    fn a_topic_carries_its_own_lines_and_the_whole_size() {
        let entry = |id: &str, level| TocEntry {
            id: id.to_string(),
            level,
            text: id.to_string(),
        };
        let entries = [entry("a", 2), entry("b", 3), entry("c", 2)];
        let slots: String = entries.iter().map(|e| slot(&e.id)).collect();
        let doc = |id: &str| {
            format!(
                "<main><article><h2 id=\"a\">A</h2><h3 {id}>B</h3><p>x</p><p>y</p>\
                 <h2 id=\"c\">C</h2><p>z</p></article></main>{slots}"
            )
        };
        let out = fill(&doc("id=\"b\""), &entries);
        assert!(out.ends_with(
            "<i class=\"risco nada\" aria-hidden=\"true\" data-r=\"\" style=\"--l:0;--t:2\"></i>\
             <i class=\"risco\" aria-hidden=\"true\" data-r=\"t2\" style=\"--l:2\"></i>\
             <i class=\"risco\" aria-hidden=\"true\" data-r=\"t1\" style=\"--l:1;--t:1\"></i>"
        ));
        // sem a âncora de um título, a página fica como está
        assert_eq!(fill(&doc(""), &entries), doc(""));
    }
}
