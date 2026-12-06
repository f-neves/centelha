//! Um motor pequeno de expressões regulares com a semântica do JavaScript, o
//! bastante para as frases que `scripts/regras-poder-criatura.mjs` confere
//! nos poderes das criaturas (o texto de cada expressão é copiado de lá, igual).
//!
//! Aceita: caracteres, `.`, as classes `[...]` e `[^...]` (com intervalos e os
//! escapes `\d \s \w \p{L}`), os escapes `\d \D \s \S \w \W \b \B \p{L}`, os
//! grupos `(...)` e `(?:...)`, a alternância `|`, a antecipação negativa
//! `(?!...)`, as âncoras `^` e `$` (sem a opção de várias linhas) e os
//! quantificadores gulosos `? * + {n} {n,} {n,m}`. As opções: `i` (maiúscula
//! e minúscula), `u` (só muda a fronteira de palavra sob `i`) e `g` (todas as
//! ocorrências, em [`Regex::replace_all`]). O que sair disso é erro de
//! construção (`panic` com a expressão): as expressões são fixas, do código.
//!
//! **A pilha.** O motor casa por retrocesso, e o texto que ele lê é de usuário:
//! no navegador a pilha do WebAssembly tem 1 MiB, e um estouro derruba tudo.
//! Por isso a repetição de um nó de largura 1 (`a*`, `[a-z]+`, `\s+`, `.{0,9}`)
//! é um laço (conta quantos casam e tenta do maior para o menor), e o resto
//! tem limite: a profundidade da recursão (`MAX_DEPTH`, que só passa de poucas
//! dezenas quando um **grupo** se repete muitas vezes, como o `(-[a-z0-9]+)*`
//! de um id com centenas de trechos) e o total de passos (`MAX_STEPS`, contra o
//! tempo que o retrocesso polinomial leva). Passado um limite, a busca inteira
//! **para e dá "não casa"** (nunca um resultado pela metade). O V8 não tem esse
//! limite (ele casa um id de 40 mil caracteres, devagar); aqui esse id é
//! recusado, o que para um id está certo. Nenhuma das expressões do contrato da
//! criatura, sobre as fontes reais e sobre os textos da referência, chega perto
//! do limite.
//!
//! Diferenças do JavaScript que não importam para estas expressões: o texto é
//! lido por pontos de código (não por unidades UTF-16), e `\p{L}` é "letra do
//! Unicode" pela tabela da biblioteca padrão (que também conta algumas marcas
//! combinantes). A caixa sob `i` segue as duas regras do JavaScript: sem `u`, o
//! `toUpperCase` de um caractere só (e o sinal Kelvin, U+212A, **não** casa com
//! `k`); com `u`, a dobra simples de caixa (e o Kelvin e o `s` longo casam com
//! `k` e `s`).

use std::cell::Cell;

use crate::sheet::value::is_js_space;

/// A recursão mais funda que uma busca aceita (cada nó casado em sequência e cada
/// volta de um grupo somam um nível). As expressões do contrato da criatura
/// ficam em poucas dezenas; o limite cabe folgado na pilha de 1 MiB do
/// WebAssembly (os testes o provam numa thread de 1 MiB, sem otimização).
const MAX_DEPTH: usize = 200;
/// O total de passos de uma busca (contra o retrocesso polinomial).
const MAX_STEPS: u64 = 50_000_000;

/// O estado de uma busca: a profundidade, os passos, e se algum limite foi passado.
#[derive(Default)]
struct Search {
    depth: Cell<usize>,
    steps: Cell<u64>,
    aborted: Cell<bool>,
}

#[derive(Debug, Clone)]
enum ClassItem {
    Ch(char),
    Range(char, char),
    Digit,
    NotDigit,
    Space,
    NotSpace,
    Word,
    NotWord,
    Letter,
}

#[derive(Debug, Clone)]
enum Node {
    Char(char),
    Any,
    Class {
        items: Vec<ClassItem>,
        negated: bool,
    },
    Seq(Vec<Node>),
    Alt(Vec<Node>),
    Repeat {
        node: Box<Node>,
        min: usize,
        max: usize,
    },
    WordBoundary(bool),
    Start,
    End,
    NotAhead(Box<Node>),
}

/// Uma expressão regular compilada.
#[derive(Debug, Clone)]
pub struct Regex {
    root: Node,
    icase: bool,
    unicode: bool,
}

struct Parser<'a> {
    src: &'a [char],
    pos: usize,
    text: &'a str,
}

impl Parser<'_> {
    #[expect(
        clippy::panic,
        reason = "as expressões vêm do código do motor, não de quem usa o site: uma que o leitor não aceita é erro de programação, pego nos testes"
    )]
    fn fail(&self, why: &str) -> ! {
        panic!("expressão regular não aceita ({why}): /{}/", self.text)
    }

    fn peek(&self) -> Option<char> {
        self.src.get(self.pos).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn alt(&mut self) -> Node {
        let mut branches = vec![self.seq()];
        while self.eat('|') {
            branches.push(self.seq());
        }
        match <[Node; 1]>::try_from(branches) {
            Ok([only]) => only,
            Err(branches) => Node::Alt(branches),
        }
    }

    fn seq(&mut self) -> Node {
        let mut items = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            let atom = self.atom();
            items.push(self.quantified(atom));
        }
        Node::Seq(items)
    }

    fn number(&mut self) -> Option<usize> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        (self.pos > start).then(|| {
            self.src[start..self.pos]
                .iter()
                .collect::<String>()
                .parse()
                .unwrap_or_else(|_| self.fail("número grande"))
        })
    }

    fn quantified(&mut self, atom: Node) -> Node {
        let (min, max) = match self.peek() {
            Some('?') => (0, 1),
            Some('*') => (0, usize::MAX),
            Some('+') => (1, usize::MAX),
            Some('{') => {
                let save = self.pos;
                self.pos += 1;
                let Some(min) = self.number() else {
                    self.fail("chave sem número")
                };
                let max = if self.eat(',') {
                    self.number().unwrap_or(usize::MAX)
                } else {
                    min
                };
                if !self.eat('}') {
                    self.pos = save;
                    self.fail("chave aberta");
                }
                self.pos -= 1; // o `+= 1` abaixo come a chave
                (min, max)
            }
            _ => return atom,
        };
        self.pos += 1;
        if self.peek() == Some('?') {
            self.fail("quantificador preguiçoso");
        }
        Node::Repeat {
            node: Box::new(atom),
            min,
            max,
        }
    }

    fn atom(&mut self) -> Node {
        let c = self.peek().unwrap_or_else(|| self.fail("fim inesperado"));
        self.pos += 1;
        match c {
            '(' => {
                let node = if self.eat('?') {
                    if self.eat(':') {
                        self.alt()
                    } else if self.eat('!') {
                        Node::NotAhead(Box::new(self.alt()))
                    } else {
                        self.fail("grupo desconhecido")
                    }
                } else {
                    self.alt()
                };
                if !self.eat(')') {
                    self.fail("grupo aberto");
                }
                node
            }
            '[' => self.class(),
            '.' => Node::Any,
            '^' => Node::Start,
            '$' => Node::End,
            '\\' => match self.escape() {
                Escaped::Item(item) => Node::Class {
                    items: vec![item],
                    negated: false,
                },
                Escaped::Boundary(b) => Node::WordBoundary(b),
                Escaped::Ch(c) => Node::Char(c),
            },
            '?' | '*' | '+' => self.fail("quantificador solto"),
            c => Node::Char(c),
        }
    }

    fn escape(&mut self) -> Escaped {
        let c = self.peek().unwrap_or_else(|| self.fail("barra no fim"));
        self.pos += 1;
        match c {
            'd' => Escaped::Item(ClassItem::Digit),
            'D' => Escaped::Item(ClassItem::NotDigit),
            's' => Escaped::Item(ClassItem::Space),
            'S' => Escaped::Item(ClassItem::NotSpace),
            'w' => Escaped::Item(ClassItem::Word),
            'W' => Escaped::Item(ClassItem::NotWord),
            'b' => Escaped::Boundary(true),
            'B' => Escaped::Boundary(false),
            'p' => {
                for expected in ['{', 'L', '}'] {
                    if !self.eat(expected) {
                        self.fail("só \\p{L} é aceito");
                    }
                }
                Escaped::Item(ClassItem::Letter)
            }
            'n' => Escaped::Ch('\n'),
            't' => Escaped::Ch('\t'),
            'r' => Escaped::Ch('\r'),
            c if c.is_ascii_alphanumeric() => self.fail("escape desconhecido"),
            c => Escaped::Ch(c),
        }
    }

    fn class(&mut self) -> Node {
        let negated = self.eat('^');
        let mut items = Vec::new();
        loop {
            let c = self.peek().unwrap_or_else(|| self.fail("classe aberta"));
            self.pos += 1;
            let first = match c {
                ']' => break,
                '\\' => match self.escape() {
                    Escaped::Item(item) => {
                        items.push(item);
                        continue;
                    }
                    Escaped::Boundary(_) => self.fail("\\b dentro de classe"),
                    Escaped::Ch(c) => c,
                },
                c => c,
            };
            // um intervalo `a-z` (o hífen no fim ou no começo é ele mesmo)
            if self.peek() == Some('-') && self.src.get(self.pos + 1).is_some_and(|n| *n != ']') {
                self.pos += 1;
                let hi = self.peek().unwrap_or_else(|| self.fail("intervalo aberto"));
                self.pos += 1;
                let hi = if hi == '\\' {
                    match self.escape() {
                        Escaped::Ch(c) => c,
                        _ => self.fail("intervalo com classe"),
                    }
                } else {
                    hi
                };
                items.push(ClassItem::Range(first, hi));
            } else {
                items.push(ClassItem::Ch(first));
            }
        }
        Node::Class { items, negated }
    }
}

enum Escaped {
    Item(ClassItem),
    Boundary(bool),
    Ch(char),
}

fn single_lower(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

fn single_upper(c: char) -> char {
    let mut up = c.to_uppercase();
    match (up.next(), up.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

/// `Canonicalize` sem `u`: o `toUpperCase` de um caractere só, a não ser que ele
/// desça para o ASCII vindo de fora dele (o Kelvin não vira `K`).
fn canon_plain(c: char) -> char {
    let up = single_upper(c);
    if (c as u32) >= 128 && (up as u32) < 128 {
        c
    } else {
        up
    }
}

/// `Canonicalize` com `u`: a dobra simples de caixa.
fn canon_unicode(c: char) -> char {
    match c {
        '\u{17f}' => 's',
        '\u{212a}' => 'k',
        '\u{3c2}' => '\u{3c3}',
        '\u{1e9e}' => '\u{df}',
        c => single_lower(c),
    }
}

fn is_letter(c: char) -> bool {
    c.is_alphabetic() && !c.is_numeric()
}

impl Regex {
    /// Compila a expressão (`source` é o texto entre as barras) com as opções
    /// (`flags`: `i`, `u`, `g`, em qualquer ordem).
    ///
    /// # Panics
    ///
    /// Com uma expressão ou uma opção que o JavaScript recusaria (o `new RegExp` lança).
    pub fn new(source: &str, flags: &str) -> Regex {
        let chars: Vec<char> = source.chars().collect();
        let mut p = Parser {
            src: &chars,
            pos: 0,
            text: source,
        };
        let root = p.alt();
        if p.pos != chars.len() {
            p.fail("parêntese solto");
        }
        for f in flags.chars() {
            assert!("iug".contains(f), "opção desconhecida: {f}");
        }
        Regex {
            root,
            icase: flags.contains('i'),
            unicode: flags.contains('u'),
        }
    }

    fn is_word(&self, c: char) -> bool {
        c.is_ascii_alphanumeric()
            || c == '_'
            // sob `iu`, as duas letras que a caixa dobra para ASCII (o `s` longo e o Kelvin)
            || (self.icase && self.unicode && matches!(c, '\u{17f}' | '\u{212a}'))
    }

    fn item_has(&self, item: &ClassItem, c: char) -> bool {
        match item {
            ClassItem::Ch(x) => *x == c,
            ClassItem::Range(a, b) => *a <= c && c <= *b,
            ClassItem::Digit => c.is_ascii_digit(),
            ClassItem::NotDigit => !c.is_ascii_digit(),
            ClassItem::Space => is_js_space(c),
            ClassItem::NotSpace => !is_js_space(c),
            ClassItem::Word => self.is_word(c),
            ClassItem::NotWord => !self.is_word(c),
            ClassItem::Letter => is_letter(c),
        }
    }

    fn canon(&self, c: char) -> char {
        if self.unicode {
            canon_unicode(c)
        } else {
            canon_plain(c)
        }
    }

    fn class_has(&self, items: &[ClassItem], negated: bool, c: char) -> bool {
        let direct = |x: char| items.iter().any(|it| self.item_has(it, x));
        let found = direct(c)
            || (self.icase
                && [single_lower(c), single_upper(c)]
                    .into_iter()
                    .any(|x| self.canon(x) == self.canon(c) && direct(x)));
        found != negated
    }

    fn same(&self, a: char, b: char) -> bool {
        a == b || (self.icase && self.canon(a) == self.canon(b))
    }

    fn at_boundary(&self, t: &[char], i: usize) -> bool {
        let before = i > 0 && self.is_word(t[i - 1]);
        let after = i < t.len() && self.is_word(t[i]);
        before != after
    }

    /// Um nó de largura 1 casa este caractere?
    fn one(&self, n: &Node, c: char) -> Option<bool> {
        match n {
            Node::Char(x) => Some(self.same(*x, c)),
            Node::Any => Some(!matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')),
            Node::Class { items, negated } => Some(self.class_has(items, *negated, c)),
            _ => None,
        }
    }

    #[expect(
        clippy::many_single_char_names,
        reason = "os nomes de uma letra (a, b, c...) são os da fonte TypeScript, para a paridade ler lado a lado"
    )]
    fn step(
        &self,
        q: &Search,
        n: &Node,
        t: &[char],
        i: usize,
        k: &mut dyn FnMut(usize) -> bool,
    ) -> bool {
        if q.aborted.get() {
            return false;
        }
        if q.depth.get() >= MAX_DEPTH || q.steps.get() >= MAX_STEPS {
            q.aborted.set(true);
            return false;
        }
        q.steps.set(q.steps.get() + 1);
        q.depth.set(q.depth.get() + 1);
        let r = self.step_inner(q, n, t, i, k);
        q.depth.set(q.depth.get() - 1);
        r
    }

    #[expect(
        clippy::many_single_char_names,
        reason = "os nomes de uma letra (a, b, c...) são os da fonte TypeScript, para a paridade ler lado a lado"
    )]
    fn step_inner(
        &self,
        q: &Search,
        n: &Node,
        t: &[char],
        i: usize,
        k: &mut dyn FnMut(usize) -> bool,
    ) -> bool {
        match n {
            Node::Char(_) | Node::Any | Node::Class { .. } => {
                i < t.len() && self.one(n, t[i]) == Some(true) && k(i + 1)
            }
            Node::Seq(items) => self.seq(q, items, t, i, k),
            Node::Alt(branches) => branches.iter().any(|b| self.step(q, b, t, i, k)),
            Node::Repeat { node, min, max } => {
                if self.one(node, ' ').is_some() {
                    // largura 1: conta o que casa e tenta do maior para o menor, sem recursão
                    let mut run = 0;
                    while run < *max
                        && i + run < t.len()
                        && self.one(node, t[i + run]) == Some(true)
                    {
                        run += 1;
                    }
                    q.steps.set(q.steps.get() + run as u64);
                    if run < *min {
                        return false;
                    }
                    let mut count = run;
                    loop {
                        if k(i + count) {
                            return true;
                        }
                        if count == *min || q.aborted.get() {
                            return false;
                        }
                        q.steps.set(q.steps.get() + 1);
                        if q.steps.get() >= MAX_STEPS {
                            q.aborted.set(true);
                            return false;
                        }
                        count -= 1;
                    }
                }
                self.repeat(q, node, *min, *max, 0, t, i, k)
            }
            Node::WordBoundary(want) => self.at_boundary(t, i) == *want && k(i),
            Node::Start => i == 0 && k(i),
            Node::End => i == t.len() && k(i),
            Node::NotAhead(inner) => !self.step(q, inner, t, i, &mut |_| true) && k(i),
        }
    }

    fn seq(
        &self,
        q: &Search,
        items: &[Node],
        t: &[char],
        i: usize,
        k: &mut dyn FnMut(usize) -> bool,
    ) -> bool {
        match items.split_first() {
            None => k(i),
            Some((first, rest)) => self.step(q, first, t, i, &mut |j| self.seq(q, rest, t, j, k)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn repeat(
        &self,
        q: &Search,
        node: &Node,
        min: usize,
        max: usize,
        count: usize,
        t: &[char],
        i: usize,
        k: &mut dyn FnMut(usize) -> bool,
    ) -> bool {
        if count < max
            && self.step(q, node, t, i, &mut |j| {
                // uma volta vazia depois do mínimo não adianta
                if j == i && count >= min {
                    false
                } else {
                    self.repeat(q, node, min, max, count + 1, t, j, k)
                }
            })
        {
            return true;
        }
        count >= min && k(i)
    }

    /// O fim da primeira ocorrência que começa em `start` ou depois, com o início.
    /// Passado um limite (ver o comentário do módulo), não acha nada.
    fn find_from(&self, t: &[char], start: usize) -> Option<(usize, usize)> {
        let q = Search::default();
        for s in start..=t.len() {
            let mut end = None;
            let found = self.step(&q, &self.root, t, s, &mut |j| {
                end = Some(j);
                true
            });
            if q.aborted.get() {
                return None;
            }
            if found {
                return end.map(|e| (s, e));
            }
        }
        None
    }

    /// `regex.test(texto)`: há uma ocorrência em algum ponto do texto?
    pub fn is_match(&self, text: &str) -> bool {
        let t: Vec<char> = text.chars().collect();
        self.find_from(&t, 0).is_some()
    }

    /// `texto.replace(regex_global, troca)`: todas as ocorrências (da esquerda
    /// para a direita, sem se sobrepor) trocadas por `with`, que é literal.
    pub fn replace_all(&self, text: &str, with: &str) -> String {
        let t: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut pos = 0;
        while pos <= t.len() {
            match self.find_from(&t, pos) {
                None => break,
                Some((s, e)) => {
                    out.extend(&t[pos..s]);
                    out.push_str(with);
                    if e == s {
                        // ocorrência vazia: o texto segue um caractere
                        if s < t.len() {
                            out.push(t[s]);
                        }
                        pos = s + 1;
                    } else {
                        pos = e;
                    }
                }
            }
        }
        if pos <= t.len() {
            out.extend(&t[pos..]);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::Regex;

    fn yes(src: &str, flags: &str, text: &str) -> bool {
        Regex::new(src, flags).is_match(text)
    }

    #[test]
    fn literals_classes_and_anchors() {
        assert!(yes("^[a-z0-9]+(-[a-z0-9]+)*$", "", "ab-c1-d"));
        assert!(!yes("^[a-z0-9]+(-[a-z0-9]+)*$", "", "ab--c"));
        assert!(!yes("^[a-z0-9]+(-[a-z0-9]+)*$", "", "ab-"));
        assert!(!yes("^[a-z0-9]+(-[a-z0-9]+)*$", "", "ab\n"));
        assert!(yes(r"^\d+d6([+-]\d+)?$", "", "7d6+2"));
        assert!(!yes(r"^\d+d6([+-]\d+)?$", "", "7d6+"));
        assert!(yes("^[ae]:[a-z0-9-]+$", "", "a:espada-longa"));
    }

    #[test]
    fn word_boundaries_are_ascii_only() {
        // `ã` não é letra de palavra para o `\b` do JavaScript
        assert!(yes(r"\bampli(?:ar|ação)\b", "i", "a ampliação serve"));
        assert!(yes(r"\bação\b", "i", "x ação"));
        assert!(!yes(r"\bação\b", "i", "xação"));
        assert!(yes(r"\ba", "", "ação"));
        assert!(
            yes(r"a\b", "", "ação"),
            "depois do `a` vem o `ç`, que não é palavra"
        );
    }

    #[test]
    fn case_folding_and_lookahead() {
        assert!(yes("^sopro de gás venenoso$", "i", "Sopro De GÁS Venenoso"));
        assert!(yes(
            r"\b(?:recupera)(?!\p{L})\s+usos?",
            "iu",
            "Recupera uso"
        ));
        assert!(!yes(
            r"\b(?:recupera)(?!\p{L})\s+usos?",
            "iu",
            "Recuperação uso"
        ));
        assert!(yes(r"x(?!\p{L})", "iu", "x!"));
        assert!(!yes(r"x(?!\p{L})", "iu", "xé"));
    }

    #[test]
    fn repetition_alternation_and_replacement() {
        assert!(yes("a{2,3}b", "", "xaab"));
        assert!(!yes("^a{2,3}b", "", "ab"));
        assert!(yes("[^.;]{0,5}z", "", "abcz"));
        assert!(!yes("^[^.;]{0,2}z", "", "ab.z"));
        let r = Regex::new(r"\bsem (?:uso extra|usos? extras?)\b", "gi");
        assert_eq!(
            r.replace_all("Sem uso extra e sem usos extras.", "-"),
            "- e -."
        );
        assert_eq!(Regex::new("a*", "g").replace_all("baac", "-"), "-b--c-");
        assert_eq!(Regex::new("x", "g").replace_all("abc", "-"), "abc");
    }

    /// Roda na pilha de 1 MiB do WebAssembly (e sem otimização, que gasta mais
    /// pilha que a versão final): um estouro derruba o teste inteiro.
    fn on_small_stack<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
        std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn(f)
            .unwrap()
            .join()
            .expect("a thread caiu (estouro de pilha ou pânico)")
    }

    #[test]
    fn long_text_does_not_overflow_the_stack() {
        on_small_stack(|| {
            let id = Regex::new("^[a-z0-9]+(-[a-z0-9]+)*$", "");
            // a repetição de largura 1 é um laço: o resultado certo, de qualquer tamanho
            assert!(id.is_match(&"a".repeat(50_000)));
            assert!(!id.is_match(&format!("{}!", "a".repeat(50_000))));
            assert!(id.is_match(&format!("{}-b", "a".repeat(50_000))));
            // o grupo que se repete: sem queda, e a recusa certa quando termina em erro
            assert!(!id.is_match(&format!("{}!", "a-".repeat(1_000))));
            assert!(!id.is_match(&format!("{}!", "a-".repeat(20_000))));
            // um id com algumas dezenas de trechos casa
            assert!(id.is_match(&format!("{}a", "a-".repeat(40))));
            // o limite: o que passa dele não casa (o V8 casaria), sem queda
            assert!(!id.is_match(&format!("{}a", "a-".repeat(20_000))));
            // o `\s+` de um texto de usuário
            let r = Regex::new(
                r"\b(?:recupera|repõe)(?!\p{L})\s+(?:(?:o|os|a|as|um|uma)\s+)?(?:usos?|doses?)(?!\p{L})[^.;]{0,30}\b(?:por|a cada|em) horas?\b",
                "iu",
            );
            assert!(!r.is_match(&format!("recupera{}", " ".repeat(20_000))));
            assert!(r.is_match(&format!("recupera{}uso por hora", " ".repeat(20_000))));
            // texto comprido sem ocorrência nenhuma, e a troca de todas
            let g = Regex::new(r"\bsem (?:uso extra|usos? extras?)\b", "gi");
            let long = format!(
                "{} sem uso extra {}",
                "palavra ".repeat(20_000),
                "outra ".repeat(20_000)
            );
            assert_eq!(
                g.replace_all(&long, "").len(),
                long.len() - "sem uso extra".len()
            );
        });
    }

    #[test]
    fn polynomial_and_exponential_backtracking_stop_at_the_limit() {
        on_small_stack(|| {
            // cúbico: passa dos 50 milhões de passos e para, sem queda
            assert!(!Regex::new("a*a*a*b", "").is_match(&"a".repeat(2_000)));
            // exponencial: a profundidade ou os passos cortam
            assert!(!Regex::new("^(?:a|aa)*b", "").is_match(&"a".repeat(4_000)));
            // o que casa logo casa
            assert!(Regex::new("a*a*a*b", "").is_match(&format!("{}b", "a".repeat(30))));
        });
    }

    #[test]
    fn case_folding_follows_the_javascript_rules_for_kelvin() {
        // sem `u` (a regra de `Canonicalize`): o sinal Kelvin não casa com `k`
        assert!(!yes(r"\d+\s*ticks?\b", "i", "3 tic\u{212a}s"));
        assert!(yes(r"\d+\s*ticks?\b", "i", "3 TICKS"));
        assert!(!yes("[k]", "i", "\u{212a}"));
        assert!(!yes("[a-z]", "i", "\u{212a}"));
        assert!(yes("\u{e7}", "i", "\u{c7}"));
        assert!(!yes("s", "i", "\u{17f}"));
        // com `u` (a dobra simples de caixa): casa
        assert!(yes(r"\d+\s*ticks?\b", "iu", "3 tic\u{212a}s"));
        assert!(yes("[k]", "iu", "\u{212a}"));
        assert!(yes("[a-z]", "iu", "\u{212a}"));
        assert!(yes("s", "iu", "\u{17f}"));
        assert!(yes("\u{e7}", "iu", "\u{c7}"));
    }
}
