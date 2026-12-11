//! O espaço entre as células de tabela e os grupos de campos do HTML gerado (tarefa 109).
//!
//! O `view!` do Leptos não deixa espaço entre elementos, e o site atual (Astro) deixa uma quebra de linha entre
//! cada um. Na tela não muda nada entre células e linhas de tabela e entre grupos de campos (o espaço ali não
//! aparece), mas o índice da busca e o `innerText` leem o texto colado: `SomaDados≈80%`, `ArmaClasseDano`. Aqui
//! entra uma quebra de linha depois do fechamento desses elementos quando outro elemento vem colado.
//!
//! O que está dentro de uma ilha (`<leptos-island>`) fica como está: a hidratação anda pelos nós que o servidor
//! escreveu, e um nó de texto a mais a desencontraria.
//!
//! Ficam de fora as opções de `select` (a Recompensa reescreve as do "Variação" ao carregar, e o texto mudaria na
//! hidratação) e os termos de lista de definição (no bestiário o site atual os escreve colados, e a ficha da
//! criatura tem de ler igual); o glossário separa os seus na própria página.

/// Os fechamentos depois dos quais o espaço não aparece na tela: entre células, linhas e grupos de tabela, entre
/// grupos de campos.
const CLOSINGS: [&str; 7] = [
    "</th>",
    "</td>",
    "</tr>",
    "</thead>",
    "</tbody>",
    "</caption>",
    "</fieldset>",
];

const ISLAND_OPEN: &str = "<leptos-island";
const ISLAND_CLOSE: &str = "</leptos-island>";

/// `html` com uma quebra de linha depois de cada fechamento de [`CLOSINGS`] seguido de `<`, fora das ilhas.
#[must_use]
pub(super) fn space_cells(html: &str) -> String {
    let mut out = String::with_capacity(html.len() + html.len() / 64);
    let mut depth = 0usize;
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if rest.starts_with(ISLAND_OPEN) {
            depth += 1;
        } else if rest.starts_with(ISLAND_CLOSE) {
            depth = depth.saturating_sub(1);
        } else if depth == 0
            && let Some(closing) = CLOSINGS.iter().find(|c| rest.starts_with(**c))
        {
            out.push_str(closing);
            rest = &rest[closing.len()..];
            if rest.starts_with('<') {
                out.push('\n');
            }
            continue;
        }
        out.push('<');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::space_cells;

    #[test]
    fn cells_rows_and_fieldsets_get_a_line_break_between_them() {
        assert_eq!(
            space_cells("<tr><th>Soma</th><th>Dados</th></tr><tr><td>2</td><td>1d6</td></tr>"),
            "<tr><th>Soma</th>\n<th>Dados</th>\n</tr>\n<tr><td>2</td>\n<td>1d6</td>\n</tr>"
        );
        assert_eq!(
            space_cells(
                "<fieldset><legend>Nível</legend></fieldset><fieldset><legend>Tipo</legend></fieldset>"
            ),
            "<fieldset><legend>Nível</legend></fieldset>\n<fieldset><legend>Tipo</legend></fieldset>"
        );
    }

    #[test]
    fn text_after_a_closing_and_other_elements_stay_as_they_are() {
        let html = "<p><b>Fácil</b><span>75%</span></p><td>a</td> b<li>x</li><li>y</li>\
                    <dl><dt>PV</dt><dd>40</dd></dl><select><option>Nome</option><option>PV</option></select>";
        assert_eq!(space_cells(html), html);
    }

    #[test]
    fn islands_are_left_untouched_even_when_nested() {
        let html = "<leptos-island data-component=\"A\"><td>a</td><td>b</td><leptos-island data-component=\"B\">\
                    <td>c</td><td>d</td></leptos-island><td>e</td><td>f</td></leptos-island><td>g</td><td>h</td>";
        let want = "<leptos-island data-component=\"A\"><td>a</td><td>b</td><leptos-island data-component=\"B\">\
                    <td>c</td><td>d</td></leptos-island><td>e</td><td>f</td></leptos-island><td>g</td>\n<td>h</td>";
        assert_eq!(space_cells(html), want);
    }
}
