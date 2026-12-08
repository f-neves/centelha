//! As referências no corpo do texto, marcadas no gerador.
//!
//! Port do auto-link de `src/components/Referencias.astro` do site atual, que
//! faz isto no navegador depois de baixar o índice de referências. Aqui o
//! gerador marca o HTML pronto da página com a mesma regra, e o texto da
//! página não muda (o nome só ganha um `<a class="ref">` em volta, ou um
//! `<span class="ref">` quando já está dentro de um link):
//!
//! - procura os itens do índice com auto-link (`super::ref_index`: os termos
//!   do glossário, os Atributos, as Habilidades, as Virtudes, e as
//!   Habilidades secundárias e as Proezas de nome com mais de uma palavra);
//! - os nomes mais longos primeiro (o nome e os sinônimos; no empate, a ordem
//!   do índice), sem acento e sem caixa, só em palavra inteira (antes e
//!   depois, nada de `a` a `z` nem algarismo), sem sobrepor;
//! - cada id uma vez por bloco (`p`, `li`, `td`, `th`, `blockquote`,
//!   `figcaption`, `dd`, `dt`, `caption`, `summary`, `h5`, `h6`; fora deles, o
//!   bloco é a página). Vale por id: dois itens de id igual (a Integridade é
//!   termo do glossário e Habilidade) contam como um;
//! - pula o texto cujo pai direto é `a`, `code`, `pre`, botão, campo de
//!   formulário, `h1` a `h4`, `script`, `style`, `option` ou `label`, o que
//!   estiver dentro de `.ref`, `.no-gloss`, `.arv-node` ou `.badge`, e o texto
//!   de até dois caracteres (sem os espaços das pontas);
//! - o texto dentro de um link, mesmo quando o pai direto não é o `a` (um
//!   `strong` ou `div` dentro dele, como no cartão que é link inteiro), fica
//!   sem marca. Diferença de propósito (tarefa 061): o site atual marca ali, e
//!   a marca é um botão; botão dentro de link é defeito de acessibilidade (o
//!   Enter, o leitor de tela e o toque não sabem qual dos dois acionar). O id
//!   se gasta no bloco como se a marca existisse, e a marca de fora do link
//!   fica onde estava.
//!
//! O texto que uma ilha escreve depois (os nomes dos traços na ficha) também
//! entra na regra: o gerador recebe esse texto (`IslandText`) e, ao passar pela
//! raiz que a ilha preenche, gasta os ids ali, na mesma posição em que o site
//! atual os encontraria, e escreve na raiz a lista do que a ilha deve marcar
//! (`data-refs`, veja `crate::sheet_editor`).
//!
//! Duas diferenças de propósito:
//! - o texto do desenho num `<svg>` (`text`, `tspan`) e o do `<style>` dele
//!   não são marcados. No site atual o link entra dentro do `<tspan>`, onde o
//!   navegador não o desenha, e o rótulo some; e o `<style>` do svg também é
//!   marcado, porque ali o `tagName` vem em minúscula e escapa do `SKIP`, mas
//!   é CSS e não aparece (o gerador pula todo `<style>`). Os rótulos em HTML
//!   do `<foreignObject>` (os dos fluxogramas) aparecem na tela e são
//!   marcados, como no site atual;
//! - os cabeçalhos que ordenam a tabela não são marcados. Ali o cabeçalho vira
//!   um botão (`crate::tables`: em tabela com corpo e duas colunas ou mais,
//!   toda coluna menos a última), e um link dentro dele seria um controle
//!   dentro de outro: o clique ordenava e abria o diálogo do termo ao mesmo
//!   tempo, e o teclado ficava preso no diálogo. A última coluna e as tabelas
//!   que não ordenam são marcadas, como no site atual.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use super::escape_html;
use super::ref_index::RefTarget;
use super::text::decode_entities;

/// Pai direto que faz o texto ser pulado.
const SKIP: &[&str] = &[
    "a", "code", "pre", "button", "input", "select", "textarea", "h1", "h2", "h3", "h4", "script",
    "style", "option", "label",
];
/// Elementos que formam um bloco (o escopo de "uma vez por termo").
const BLOCK: &[&str] = &[
    "p",
    "li",
    "td",
    "th",
    "blockquote",
    "figcaption",
    "dd",
    "dt",
    "caption",
    "summary",
    "h5",
    "h6",
];
/// Classes que fazem pular tudo o que estiver dentro.
const SKIP_CLASSES: &[&str] = &["ref", "no-gloss", "arv-node", "badge"];
/// Elementos sem fechamento.
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

/// Um termo marcado: em que bloco e com que texto (para a comparação com o
/// site atual).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub id: String,
    pub text: String,
}

/// Um trecho de texto que uma ilha escreve dentro de uma raiz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IslandPiece {
    pub text: String,
    /// Num bloco só dele (um `th`, por exemplo); senão, no bloco da raiz.
    pub own_block: bool,
}

/// O texto que uma ilha escreve na raiz de `id` igual a `root`, na ordem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IslandText {
    pub root: String,
    pub pieces: Vec<IslandPiece>,
}

/// A marcação de um trecho de HTML.
#[derive(Debug, Clone, Default)]
pub struct Marked {
    pub html: String,
    pub marks: Vec<Mark>,
}

impl Marked {
    /// Os ids marcados, sem repetir.
    pub fn ids(&self) -> BTreeSet<String> {
        self.marks.iter().map(|m| m.id.clone()).collect()
    }
}

struct Needle {
    folded: Vec<char>,
    /// O item do índice.
    entry: usize,
    /// O primeiro item com o mesmo id (a chave do "uma vez por bloco").
    key: usize,
}

/// O índice pronto para marcar.
pub struct Refs<'a> {
    targets: &'a [RefTarget],
    needles: Vec<Needle>,
}

// À mão: as tabelas de dentro não têm Debug (nem precisam); o nome basta.
impl std::fmt::Debug for Refs<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Refs").finish_non_exhaustive()
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "o estado de uma etiqueta aberta, um sinal por caso; um enum não cobre combinações como link dentro de svg"
)]
struct Element {
    name: String,
    skip_inside: bool,
    /// Um `<a>`: a marca de dentro sai como `<span class="ref">`.
    link: bool,
    /// `<svg>` e `<foreignObject>`: no desenho só o HTML do `foreignObject`
    /// é marcado.
    svg: bool,
    foreign: bool,
    uid: usize,
}

impl<'a> Refs<'a> {
    /// `targets` na ordem do índice (a ordem de desempate entre nomes do
    /// mesmo tamanho, como no site atual). Só os de auto-link marcam.
    pub fn new(targets: &'a [RefTarget]) -> Refs<'a> {
        let mut needles = Vec::new();
        for (i, t) in targets.iter().enumerate() {
            if !t.autolink {
                continue;
            }
            let key = targets.iter().position(|o| o.id == t.id).unwrap_or(i);
            for needle in &t.terms {
                let folded = fold(needle);
                if !folded.is_empty() {
                    needles.push(Needle {
                        folded,
                        entry: i,
                        key,
                    });
                }
            }
        }
        // Ordenação estável, do mais longo para o mais curto (o tamanho do
        // termo original, que no português é o mesmo do termo sem acento).
        needles.sort_by_key(|n| std::cmp::Reverse(n.folded.len()));
        Refs { targets, needles }
    }

    /// Marca o HTML de um capítulo.
    /// `sortable_tables` diz se a página tem a ilha que ordena as tabelas (os
    /// capítulos); sem ela (Equipamentos), os cabeçalhos são marcados.
    pub fn mark(&self, html: &str, sortable_tables: bool) -> Marked {
        self.mark_with_islands(html, sortable_tables, &[])
    }

    /// Como `mark`, com o texto que as ilhas escrevem depois: na etiqueta de
    /// abertura de cada raiz, os ids do texto dela são gastos ali e a lista
    /// `[[texto, id, endereço], ...]` vai para o atributo `data-refs`.
    pub fn mark_with_islands(
        &self,
        html: &str,
        sortable_tables: bool,
        islands: &[IslandText],
    ) -> Marked {
        let mut out = Marked {
            html: String::with_capacity(html.len() + html.len() / 8),
            marks: Vec::new(),
        };
        let mut stack: Vec<Element> = Vec::new();
        let sortable = if sortable_tables {
            sortable_headers(html)
        } else {
            HashSet::new()
        };
        let mut used: HashMap<usize, HashSet<usize>> = HashMap::new();
        let mut next_uid = 1usize;
        let mut rest = html;
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix("<!--") {
                let end = after.find("-->").map_or(after.len(), |i| i + 3);
                let len = 4 + end;
                out.html.push_str(&rest[..len]);
                rest = &rest[len..];
                continue;
            }
            // `<!>` (a marca vazia que o Leptos põe entre trechos) e `<!doctype>`
            // passam inteiros.
            if rest.starts_with("<!") {
                let len = rest.find('>').map_or(rest.len(), |i| i + 1);
                out.html.push_str(&rest[..len]);
                rest = &rest[len..];
                continue;
            }
            if rest.starts_with('<')
                && rest[1..].starts_with(|c: char| c == '/' || c.is_ascii_alphabetic())
            {
                let len = tag_len(rest);
                let tag = &rest[..len];
                rest = &rest[len..];
                let (closing, name) = tag_name(tag);
                let island = (!closing)
                    .then(|| attr(tag, "id"))
                    .flatten()
                    .and_then(|id| islands.iter().find(|i| i.root == id));
                match island {
                    Some(island) => {
                        let block = stack
                            .iter()
                            .rev()
                            .find(|e| BLOCK.contains(&e.name.as_str()))
                            .map_or(0, |e| e.uid);
                        let list =
                            self.spend_island(island, block, &mut used, &mut next_uid, &mut out);
                        push_with_refs(&mut out.html, tag, &list);
                    }
                    None => out.html.push_str(tag),
                }
                if closing {
                    if let Some(pos) = stack.iter().rposition(|e| e.name == name) {
                        stack.truncate(pos);
                    }
                    continue;
                }
                // `<script>` e `<style>` passam inteiros, sem marcar.
                if matches!(name.as_str(), "script" | "style") {
                    let close = format!("</{name}");
                    let end = find_ci(rest, &close).map_or(rest.len(), |i| i + tag_len(&rest[i..]));
                    out.html.push_str(&rest[..end]);
                    rest = &rest[end..];
                    continue;
                }
                if VOID.contains(&name.as_str()) || tag.ends_with("/>") {
                    continue;
                }
                let start = html.len() - rest.len() - tag.len();
                // Dentro de um link a marca não pode ser outro `<a>`: em HTML
                // estático o leitor fecharia o de fora (o site atual marca pelo
                // DOM, onde o aninhado passa). Ela sai como `<span>`. A linha
                // inteira das Técnicas é um link, por exemplo.
                let skip_inside = classes(tag)
                    .iter()
                    .any(|c| SKIP_CLASSES.contains(&c.as_str()))
                    || sortable.contains(&start);
                let link = name == "a";
                let svg = name == "svg";
                let foreign = name == "foreignobject";
                stack.push(Element {
                    name,
                    skip_inside,
                    link,
                    svg,
                    foreign,
                    uid: next_uid,
                });
                next_uid += 1;
                continue;
            }
            // Texto até a próxima etiqueta ou comentário.
            let end = rest
                .char_indices()
                .skip(1)
                .find(|&(_, c)| c == '<')
                .map_or(rest.len(), |(i, _)| i);
            let raw = &rest[..end];
            rest = &rest[end..];
            self.mark_text(raw, &stack, &mut used, &mut out);
        }
        out
    }

    /// Gasta os ids do texto de uma ilha e devolve a lista (em JSON) do que
    /// ela marca. `block` é o bloco onde a raiz está.
    fn spend_island(
        &self,
        island: &IslandText,
        block: usize,
        used: &mut HashMap<usize, HashSet<usize>>,
        next_uid: &mut usize,
        out: &mut Marked,
    ) -> String {
        let mut list = Vec::new();
        for piece in &island.pieces {
            if piece.text.trim().chars().count() <= 2 {
                continue;
            }
            let scope = if piece.own_block {
                *next_uid += 1;
                *next_uid
            } else {
                block
            };
            let chars: Vec<char> = piece.text.chars().collect();
            for (start, len, entry) in self.hits(&chars, used.entry(scope).or_default()) {
                let e = &self.targets[entry];
                let matched: String = chars[start..start + len].iter().collect();
                list.push(leptos::serde_json::json!([matched, e.id, e.url]));
                out.marks.push(Mark {
                    id: e.id.clone(),
                    text: matched,
                });
            }
        }
        leptos::serde_json::Value::Array(list).to_string()
    }

    /// As ocorrências a marcar num texto (uma por id ainda livre no bloco,
    /// sem sobrepor), em ordem: `(início, tamanho, item)`, em caracteres.
    fn hits(&self, chars: &[char], used: &mut HashSet<usize>) -> Vec<(usize, usize, usize)> {
        let folded: Vec<char> = chars.iter().map(|&c| fold_char(c)).collect();
        let mut taken = vec![false; folded.len()];
        let mut hits: Vec<(usize, usize, usize)> = Vec::new();
        for needle in &self.needles {
            if used.contains(&needle.key) {
                continue;
            }
            let n = &needle.folded;
            let mut from = 0;
            while let Some(i) = find(&folded, n, from) {
                let end = i + n.len();
                let before = if i == 0 { ' ' } else { folded[i - 1] };
                let after = folded.get(end).copied().unwrap_or(' ');
                let overlap = taken[i..end].iter().any(|&t| t);
                if !overlap && !is_word(before) && !is_word(after) {
                    taken[i..end].iter_mut().for_each(|t| *t = true);
                    hits.push((i, n.len(), needle.entry));
                    used.insert(needle.key);
                    break;
                }
                from = i + 1;
            }
        }
        hits.sort_unstable();
        hits
    }

    fn mark_text(
        &self,
        raw: &str,
        stack: &[Element],
        used: &mut HashMap<usize, HashSet<usize>>,
        out: &mut Marked,
    ) {
        let parent_skips = stack
            .last()
            .is_some_and(|p| SKIP.contains(&p.name.as_str()));
        let inside_skip = stack.iter().any(|e| e.skip_inside);
        // No desenho, só o rótulo em HTML (`foreignObject`) aparece com a marca.
        let svg_text = stack
            .iter()
            .rposition(|e| e.svg)
            .is_some_and(|s| stack.iter().rposition(|e| e.foreign).is_none_or(|f| f < s));
        let text = decode_entities(raw);
        if parent_skips || inside_skip || svg_text || text.trim().chars().count() <= 2 {
            out.html.push_str(raw);
            return;
        }
        let in_link = stack.iter().any(|e| e.link);
        let block = stack
            .iter()
            .rev()
            .find(|e| BLOCK.contains(&e.name.as_str()))
            .map_or(0, |e| e.uid);
        let chars: Vec<char> = text.chars().collect();
        let hits = self.hits(&chars, used.entry(block).or_default());
        // Dentro de um link, o termo fica como texto (tarefa 061): a marca é
        // um botão, e botão dentro de link é defeito de acessibilidade. O id
        // se gasta no bloco do mesmo jeito, para a marca de fora do link não
        // mudar de lugar.
        if hits.is_empty() || in_link {
            out.html.push_str(raw);
            return;
        }
        let mut pos = 0;
        for (start, len, entry) in hits {
            let e = &self.targets[entry];
            let piece: String = chars[pos..start].iter().collect();
            out.html.push_str(&escape_html(&piece));
            let matched: String = chars[start..start + len].iter().collect();
            let _ = write!(
                out.html,
                "<a class=\"ref\" href=\"{}\" data-ref=\"{}\">{}</a>",
                escape_html(&e.url),
                escape_html(&e.id),
                escape_html(&matched),
            );
            out.marks.push(Mark {
                id: e.id.clone(),
                text: matched,
            });
            pos = start + len;
        }
        let tail: String = chars[pos..].iter().collect();
        out.html.push_str(&escape_html(&tail));
    }
}

/// Onde começam (posição no HTML) os `<th>` que a ilha de ordenação torna
/// botão: os da primeira linha do `<thead>`, menos o último, em tabela com
/// `<tbody>` e duas colunas ou mais (a mesma regra de `crate::tables`).
fn sortable_headers(html: &str) -> HashSet<usize> {
    let lower = html.to_ascii_lowercase();
    let mut out = HashSet::new();
    let mut from = 0;
    while let Some(t) = lower[from..].find("<table") {
        let table = from + t;
        let end = lower[table..]
            .find("</table")
            .map_or(lower.len(), |e| table + e);
        from = end.max(table + 1);
        let inner = &lower[table..end];
        let (Some(head), Some(_)) = (inner.find("<thead"), inner.find("<tbody")) else {
            continue;
        };
        let Some(tr) = inner[head..].find("<tr") else {
            continue;
        };
        let row_start = head + tr;
        let row_end = inner[row_start..]
            .find("</tr")
            .map_or(inner.len(), |e| row_start + e);
        let row = &inner[row_start..row_end];
        let mut cells = Vec::new();
        let mut k = 0;
        while let Some(i) = row[k..].find("<th") {
            let at = k + i;
            // `<th` e não `<thead`.
            if row[at + 3..].starts_with(|c: char| c == '>' || c.is_whitespace()) {
                cells.push(table + row_start + at);
            }
            k = at + 3;
        }
        if cells.len() >= 2 {
            cells.pop();
            out.extend(cells);
        }
    }
    out
}

/// Sem acento e em minúscula, caractere a caractere (o tamanho não muda, como
/// no `normalize('NFD')` do site atual sobre texto já composto).
pub fn fold(s: &str) -> Vec<char> {
    s.chars().map(fold_char).collect()
}

fn fold_char(c: char) -> char {
    let lower = c.to_lowercase().next().unwrap_or(c);
    match lower {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}

/// O que conta como letra de palavra na fronteira (como `[a-z0-9]` no site
/// atual, depois de tirar o acento).
fn is_word(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit()
}

fn find(hay: &[char], needle: &[char], from: usize) -> Option<usize> {
    if needle.len() > hay.len() {
        return None;
    }
    (from..=hay.len() - needle.len()).find(|&i| hay[i..i + needle.len()] == *needle)
}

/// O tamanho de uma etiqueta que começa em `s` (até o `>` fora de aspas).
#[expect(
    clippy::match_same_arms,
    reason = "o braço de dentro das aspas fica explícito; juntar com o último só mudaria a leitura"
)]
fn tag_len(s: &str) -> usize {
    let mut quote: Option<char> = None;
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return i + 1,
            _ => {}
        }
    }
    s.len()
}

/// Se é fechamento, e o nome em minúsculas.
fn tag_name(tag: &str) -> (bool, String) {
    let inner = tag.trim_start_matches('<');
    let (closing, inner) = match inner.strip_prefix('/') {
        Some(rest) => (true, rest),
        None => (false, inner),
    };
    let name: String = inner
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    (closing, name.to_ascii_lowercase())
}

/// A etiqueta de abertura com o atributo `data-refs` (a lista, escapada).
fn push_with_refs(out: &mut String, tag: &str, list: &str) {
    let end = tag.len() - if tag.ends_with("/>") { 2 } else { 1 };
    let _ = write!(
        out,
        "{} data-refs=\"{}\"{}",
        &tag[..end],
        escape_html(list),
        &tag[end..]
    );
}

/// O valor do atributo `name` (entre aspas) de uma etiqueta de abertura.
fn attr<'t>(tag: &'t str, name: &str) -> Option<&'t str> {
    let mut from = 0;
    while let Some(i) = tag[from..].find(name) {
        let at = from + i;
        from = at + name.len();
        let before = tag[..at].chars().next_back();
        if !before.is_some_and(char::is_whitespace) {
            continue;
        }
        let rest = tag[from..].strip_prefix('=')?;
        let q = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        return rest[1..].split(q).next();
    }
    None
}

/// As classes de uma etiqueta de abertura.
fn classes(tag: &str) -> Vec<String> {
    let lower = tag.to_ascii_lowercase();
    let Some(i) = lower.find("class=") else {
        return Vec::new();
    };
    let rest = &tag[i + 6..];
    let value = match rest.chars().next() {
        Some(q @ ('"' | '\'')) => rest[1..].split(q).next().unwrap_or(""),
        _ => rest.split([' ', '>']).next().unwrap_or(""),
    };
    value.split_whitespace().map(str::to_string).collect()
}

fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    hay.to_ascii_lowercase().find(&needle.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(id: &str, kind: &str, term: &str, aliases: &[&str], autolink: bool) -> RefTarget {
        let mut terms = vec![term.to_string()];
        terms.extend(aliases.iter().map(ToString::to_string));
        RefTarget {
            id: id.into(),
            kind: kind.into(),
            name: term.into(),
            url: format!("/b/{kind}/#{id}"),
            summary: format!("def {id}"),
            path: None,
            terms,
            autolink,
            detail: None,
        }
    }

    fn entry(id: &str, term: &str, aliases: &[&str]) -> RefTarget {
        target(id, "glossario", term, aliases, true)
    }

    fn glossary() -> Vec<RefTarget> {
        vec![
            entry("ticks", "Ticks", &["velocidade", "linha do tempo"]),
            entry("defesa", "Defesa", &["esquiva"]),
            entry("defesa-mental", "Defesa Mental", &[]),
            entry("pool", "Pool", &["dados"]),
        ]
    }

    fn marked(html: &str) -> Marked {
        let g = glossary();
        Refs::new(&g).mark(html, true)
    }

    #[test]
    fn other_kinds_mark_with_their_own_address() {
        let mut t = glossary();
        t.push(target("forca", "atributo", "Força", &[], true));
        t.push(target(
            "danca-da-lamina",
            "caminho",
            "Dança da Lâmina",
            &[],
            true,
        ));
        t.push(target("vento", "caminho", "Vento", &[], false));
        let m = Refs::new(&t).mark("<p>A Força, o Vento e a dança da lâmina.</p>", true);
        assert_eq!(
            m.ids().into_iter().collect::<Vec<_>>(),
            ["danca-da-lamina", "forca"]
        );
        assert!(
            m.html.contains(
                "<a class=\"ref\" href=\"/b/atributo/#forca\" data-ref=\"forca\">Força</a>"
            )
        );
        assert!(m.html.contains(
            "href=\"/b/caminho/#danca-da-lamina\" data-ref=\"danca-da-lamina\">dança da lâmina</a>"
        ));
    }

    #[test]
    fn the_same_id_counts_once_per_block_and_the_first_wins_a_tie() {
        // A Integridade é termo e Habilidade: o mesmo tamanho desempata pela
        // ordem do índice (o termo), e o id não volta no mesmo bloco.
        let t = vec![
            target("integridade", "termo", "Integridade", &["honra"], true),
            target("integridade", "habilidade", "Integridade", &[], true),
        ];
        let m = Refs::new(&t).mark("<p>Integridade e honra.</p><p>A honra.</p>", true);
        assert_eq!(m.marks.len(), 2);
        assert!(m.html.contains(
            "href=\"/b/termo/#integridade\" data-ref=\"integridade\">Integridade</a> e honra."
        ));
    }

    #[test]
    fn island_text_spends_its_ids_at_the_root_and_lists_them() {
        // O texto da ilha na raiz `#r` gasta `defesa` no bloco da página: o
        // texto de fora de bloco que vem depois não marca de novo, o de um
        // `th` (bloco próprio) marca, e a lista vai escapada no `data-refs`.
        let g = glossary();
        let islands = [IslandText {
            root: "r".into(),
            pieces: vec![
                IslandPiece {
                    text: "Defesa".into(),
                    own_block: false,
                },
                IslandPiece {
                    text: "Velocidade".into(),
                    own_block: true,
                },
                IslandPiece {
                    text: "PV".into(),
                    own_block: false,
                },
            ],
        }];
        let m = Refs::new(&g).mark_with_islands(
            "<div id=\"r\"></div><div>Defesa e velocidade.</div>",
            true,
            &islands,
        );
        assert!(m.html.starts_with(
            "<div id=\"r\" data-refs=\"[[&quot;Defesa&quot;,&quot;defesa&quot;,&quot;/b/glossario/#defesa&quot;],[&quot;Velocidade&quot;,&quot;ticks&quot;,&quot;/b/glossario/#ticks&quot;]]\"></div>"
        ));
        assert!(m.html.ends_with(
            "<div>Defesa e <a class=\"ref\" href=\"/b/glossario/#ticks\" data-ref=\"ticks\">velocidade</a>.</div>"
        ));
        assert_eq!(m.ids().into_iter().collect::<Vec<_>>(), ["defesa", "ticks"]);
    }

    #[test]
    fn longest_first_once_per_block_whole_words() {
        let m = marked("<p>A Defesa Mental e a Defesa; Defesas não.</p><p>Defesa outra vez.</p>");
        assert_eq!(
            m.marks,
            [
                Mark {
                    id: "defesa-mental".into(),
                    text: "Defesa Mental".into()
                },
                Mark {
                    id: "defesa".into(),
                    text: "Defesa".into()
                },
                Mark {
                    id: "defesa".into(),
                    text: "Defesa".into()
                },
            ]
        );
        assert!(m.html.contains(
            "<a class=\"ref\" href=\"/b/glossario/#defesa-mental\" data-ref=\"defesa-mental\">Defesa Mental</a>"
        ));
    }

    #[test]
    fn accents_and_case_do_not_matter() {
        let m = marked("<p>A VELOCIDADE e a linha do tempo.</p>");
        // Uma vez por bloco: o segundo sinônimo do mesmo termo não marca.
        assert_eq!(
            m.marks,
            [Mark {
                id: "ticks".into(),
                text: "linha do tempo".into()
            }]
        );
    }

    #[test]
    fn skips_links_code_headings_and_classes() {
        let m = marked(
            "<h2>Defesa</h2><p><a href=\"#\">Defesa</a> <code>pool</code></p><div class=\"no-gloss\"><p>Pool</p></div><p><span class=\"badge\">Pool</span></p>",
        );
        assert!(m.marks.is_empty(), "{:?}", m.marks);
    }

    #[test]
    fn inside_a_link_there_is_no_mark() {
        // O site atual olha só o pai direto e marca; aqui, nada dentro de link.
        let m = marked("<p><a href=\"#\"><strong>Pool</strong></a></p>");
        assert_eq!(m.html, "<p><a href=\"#\"><strong>Pool</strong></a></p>");
        assert_eq!(m.marks, []);
        let card =
            "<a class=\"panel\" href=\"/x\"><div class=\"cinzel\">Defesa</div><div>Pool</div></a>";
        assert_eq!(marked(card).html, card);
        // Com o `a` como pai direto, nada.
        assert_eq!(marked("<p><a href=\"#\">Pool</a></p>").marks, []);
    }

    #[test]
    fn a_term_inside_a_link_spends_the_id_in_the_block() {
        // O termo dentro do link fica sem marca, mas gasta o id: a Defesa de
        // depois, no mesmo bloco, fica sem marca (como quando o termo era
        // marcado); no bloco seguinte, marca.
        let m =
            marked("<p><a href=\"/x\"><span>a Defesa</span></a> e a Defesa</p><p>Outra Defesa</p>");
        assert!(m.html.contains("<span>a Defesa</span></a> e a Defesa</p>"));
        assert_eq!(m.marks.len(), 1);
        assert!(m.html.contains("<p>Outra <a class=\"ref\""));
    }

    #[test]
    fn empty_markers_pass_through() {
        let m = marked("<p><strong>X</strong>: <!>uma Defesa</p>");
        assert!(m.html.contains(": <!>uma "));
        assert_eq!(m.marks.len(), 1);
    }

    #[test]
    fn sortable_headers_are_left_alone() {
        // Duas colunas e corpo: a primeira ordena (sem marca), a última não.
        let m = marked(
            "<table><thead><tr><th>Defesa</th><th>Pool</th></tr></thead><tbody><tr><td>Defesa</td><td>x</td></tr></tbody></table>",
        );
        assert!(m.html.contains("<th>Defesa</th>"));
        assert!(m.html.contains("data-ref=\"pool\">Pool</a></th>"));
        assert_eq!(m.marks.len(), 2);
        // Uma coluna só: não ordena, e o cabeçalho é marcado.
        let m = marked(
            "<table><thead><tr><th>Defesa</th></tr></thead><tbody><tr><td>x</td></tr></tbody></table>",
        );
        assert_eq!(m.marks.len(), 1);
    }

    #[test]
    fn svg_text_and_short_text_are_left_alone() {
        let m = marked("<figure><svg><style>.x{}</style><text>Pool</text></svg></figure><p>Po</p>");
        assert_eq!(m.marks, []);
    }

    #[test]
    fn the_html_label_of_a_diagram_is_marked() {
        // O rótulo do fluxograma (`foreignObject`) aparece na tela; o
        // `<text>` do mesmo desenho, não.
        let m = marked(
            "<svg><g><text>Pool</text><foreignObject width=\"9\"><div><span class=\"nodeLabel\"><p>a Defesa</p></span></div></foreignObject><path d=\"M0\"/><text>Pool</text></g></svg>",
        );
        assert_eq!(m.marks.len(), 1);
        assert!(m.html.contains("<p>a <a class=\"ref\""));
        assert!(
            m.html
                .contains("</foreignObject><path d=\"M0\"/><text>Pool</text>")
        );
    }

    #[test]
    fn text_is_unchanged() {
        let html = "<p>Os dados &amp; a Defesa &lt;sempre&gt;.</p>";
        let m = marked(html);
        assert_eq!(
            super::super::text::html_to_text(&m.html),
            super::super::text::html_to_text(html)
        );
        assert_eq!(m.marks.len(), 2);
    }
}
