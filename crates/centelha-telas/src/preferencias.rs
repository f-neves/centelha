//! A tela de `configuracoes/` (tarefa 105, F12): as preferências de leitura de cada leitor (R25).
//!
//! Port do `<script>` de `src/pages/configuracoes.astro` e de `src/lib/config-site.ts` e
//! `src/lib/cores-site.ts` do site atual. Aqui fica a parte pura: o formato guardado em `centelha:config`
//! (a leitura e a limpeza do cache, com paridade), o valor em vigor de cada preferência, os botões acesos, os
//! textos das saídas, o "Copiar JSON", a paleta (os grupos, os pares de contraste, a cor em `#rrggbb`, a razão
//! de contraste) e o que acontece quando a leitura da conta volta depois de o leitor já ter mexido.
//!
//! O que pinta o documento não mora aqui: é a função do `site/account.js` (`window.centelhaAplicarConfig`, o port
//! do `aplicarConfig`), a mesma que a sincronização das outras páginas usa. A página depende da ordem dos scripts:
//! o `account.js` vem com `defer` no `<head>` e o módulo da página vem depois no documento, então roda antes. Se
//! a função faltar (o arquivo não carregou), a tela segue: os controles acendem, o cache e a conta gravam, só o
//! `<html>` não muda até a próxima página, que pinta pelo cache no script do `<head>` (`site/head.js`).
//!
//! Diferenças de propósito:
//! - a página é de todo leitor, não só do administrador (R25): sem o portão, e o texto de abertura diz que os
//!   ajustes são dele;
//! - o texto da linha da conta: sem conta, "ficam só neste aparelho" com o link para entrar; com conta e nada
//!   guardado, que vão para a conta na primeira mudança (o site atual falava da migração 9);
//! - quando a leitura da conta volta depois de o leitor mexer, só o que ele mexeu nesta visita fica por cima da
//!   conta ([`Touched`], [`merge_touched`], tarefa 121): cada chave, cada cor de cada tema, o "Restaurar" de um
//!   tema ou de tudo. O site atual punha o cache inteiro por cima (`{ ...daConta, ...cfg }`): num aparelho sem
//!   cache, a primeira cor mexida apagava a paleta da conta, e o "Restaurar padrão" feito antes da leitura voltava
//!   atrás. O cache fica com o que a página mostra;
//! - nada vai para a conta antes de a leitura dela terminar (tarefa 121): a gravação espera, e o que sobe já é a
//!   mescla. No site atual o `PATCH` podia sair antes, com o `config` só do que foi mexido;
//! - a leitura que falhou não libera a gravação na conta nessa visita: o que o leitor mexe fica neste aparelho,
//!   como a linha da conta diz (tarefa 123). No site atual o `PATCH` seguinte trocava o `config` da conta pelo
//!   cache;
//! - só a conta lida recebe a gravação: com a sessão trocada noutra aba, a config fica neste aparelho (tarefa 123);
//! - um `PATCH` de cada vez, o seguinte com a config mais nova: dois em voo podiam chegar fora de ordem (tarefa 123);
//! - o tema segue o dos botões da barra lateral (que o site atual não tem): a barra grava o tema também no
//!   `centelha:config`, a página acompanha a troca feita com ela aberta (o nome do tema e as amostras da paleta
//!   junto), e o tema trocado pela barra noutra página sobe na próxima gravação (tarefas 121 e 123);
//! - depois de "Restaurar as cores", o "Copiar JSON" traz `"cores": {}` (o padrão); o site atual omitia a chave,
//!   porque o `cores: undefined` da config sumia do `JSON.stringify`;
//! - o cache que não é um objeto JSON (um texto, um número, uma lista) vale como vazio. No site atual o
//!   `{ ...lerCache() }` espalhava os caracteres de um texto ou os itens de uma lista como chaves (regra 9).

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::montar;
pub mod color;
#[cfg(target_arch = "wasm32")]
mod picker;

use serde_json::{Map, Value};

use centelha_supabase::js_number_text;

/// A chave do `localStorage` das preferências, a mesma do site atual (R26).
pub const CONFIG_KEY: &str = "centelha:config";
/// A chave do tema escolhido no cabeçalho.
pub const THEME_KEY: &str = "tema";
/// A marca do tema trocado pelos botões da barra que ainda não subiu para a conta (tarefa 123). Quem grava é a
/// ilha do tema (`centelha-web`, `theme.rs`); a página das preferências a lê e a apaga depois de gravar na conta.
pub const THEME_TOUCHED_KEY: &str = "rs:config-tema";

/// As preferências guardadas: só o que o leitor tirou do padrão, na ordem em que entrou.
pub type Config = Map<String, Value>;

/// Os temas, na ordem do site atual.
pub const THEMES: [&str; 3] = ["classico", "escuro", "legivel"];

/// A paleta de quem não escolheu outra. O site atual não tem paletas, e por isso ela fica fora de [`defaults`].
pub const DEFAULT_PALETTE: &str = "ouro";

/// O nome de um tema na tela (`NOME_TEMA`).
#[must_use]
pub fn theme_name(theme: &str) -> &'static str {
    match theme {
        "classico" => "Clássico",
        "legivel" => "Legível",
        _ => "Escuro",
    }
}

/// O número como o JavaScript o guarda: inteiro quando não tem parte fracionária (para o JSON sair `46`, e não
/// `46.0`).
#[must_use]
pub fn number(v: f64) -> Value {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "só quando o número é inteiro e cabe em i64"
    )]
    if v.fract() == 0.0 && v.abs() < 9.0e15 {
        Value::from(v as i64)
    } else {
        serde_json::Number::from_f64(v).map_or(Value::Null, Value::Number)
    }
}

/// `CONFIG_PADRAO`: os padrões do site, na ordem do site atual.
#[must_use]
pub fn defaults() -> Config {
    let mut m = Config::new();
    m.insert("tema".into(), "escuro".into());
    m.insert("largTexto".into(), number(46.0));
    m.insert("colunas".into(), number(1.0));
    m.insert("largTabela".into(), number(0.0));
    m.insert("largFicha".into(), number(60.0));
    m.insert("fonteCorpo".into(), number(21.0));
    m.insert("entrelinha".into(), number(1.62));
    m.insert("justificar".into(), Value::Bool(true));
    m.insert("margem".into(), number(3.0));
    m.insert("alinha".into(), "esquerda".into());
    m.insert("barra".into(), "fina".into());
    m.insert("fundo".into(), "site".into());
    m.insert("decoForca".into(), number(1.0));
    m.insert("cores".into(), Value::Object(Map::new()));
    m
}

/// `lerCache`: o JSON guardado, ou vazio (sem chave, JSON quebrado, ou o que não é objeto).
#[must_use]
pub fn read_cache(raw: Option<&str>) -> Config {
    match raw.map(serde_json::from_str::<Value>) {
        Some(Ok(Value::Object(m))) => m,
        _ => Config::new(),
    }
}

/// `gravarCache`: tira os valores nulos e devolve o texto a guardar, ou `None` para apagar a chave.
#[must_use]
pub fn write_cache(cfg: &Config) -> Option<String> {
    let clean: Config = cfg
        .iter()
        .filter(|(_, v)| !v.is_null())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if clean.is_empty() {
        None
    } else {
        serde_json::to_string(&Value::Object(clean)).ok()
    }
}

/// `efetivo`: o valor guardado, ou o padrão do site (`??`: só o nulo e o ausente caem no padrão).
#[must_use]
pub fn effective(cfg: &Config, key: &str) -> Value {
    match cfg.get(key) {
        Some(v) if !v.is_null() => v.clone(),
        _ if key == "paleta" => DEFAULT_PALETTE.into(),
        _ => defaults().get(key).cloned().unwrap_or(Value::Null),
    }
}

/// `muda`: põe um valor (ou tira, com `None`, o `undefined` do site atual).
pub fn change(cfg: &mut Config, key: &str, value: Option<Value>) {
    match value {
        Some(v) => {
            cfg.insert(key.to_owned(), v);
        }
        None => {
            cfg.shift_remove(key);
        }
    }
}

/// O que o leitor mexeu nesta visita, para a leitura da conta que volta depois saber o que fica por cima.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Touched {
    /// "Restaurar padrão": tudo é do leitor.
    all: bool,
    /// Os caminhos mexidos: `["fonteCorpo"]`, `["cores", "escuro", "ink"]`, `["cores", "escuro"]`, `["cores"]`.
    paths: Vec<Vec<String>>,
}

impl Touched {
    /// Uma chave da config.
    pub fn key(&mut self, key: &str) {
        self.path(&[key]);
    }

    /// Um caminho (uma cor de um tema, as cores de um tema).
    pub fn path(&mut self, path: &[&str]) {
        let p: Vec<String> = path.iter().map(|s| (*s).to_owned()).collect();
        if !self.paths.contains(&p) {
            self.paths.push(p);
        }
    }

    /// "Restaurar padrão".
    pub fn everything(&mut self) {
        self.all = true;
    }

    /// Mexeu em alguma coisa.
    #[must_use]
    pub fn any(&self) -> bool {
        self.all || !self.paths.is_empty()
    }
}

fn get_path<'a>(cfg: &'a Config, path: &[String]) -> Option<&'a Value> {
    let (first, rest) = path.split_first()?;
    let mut v = cfg.get(first)?;
    for k in rest {
        v = v.as_object()?.get(k)?;
    }
    Some(v)
}

/// Põe (ou tira, com `None`) o valor no caminho, criando os objetos do meio e tirando os que ficam vazios.
fn set_path(cfg: &mut Config, path: &[String], value: Option<Value>) {
    let Some((first, rest)) = path.split_first() else {
        return;
    };
    if rest.is_empty() {
        match value {
            Some(v) => {
                cfg.insert(first.clone(), v);
            }
            None => {
                cfg.shift_remove(first);
            }
        }
        return;
    }
    let mut inner = match cfg.get(first) {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    set_path(&mut inner, rest, value);
    if inner.is_empty() {
        cfg.shift_remove(first);
    } else {
        cfg.insert(first.clone(), Value::Object(inner));
    }
}

/// A config depois da leitura da conta: a da conta, com o que o leitor mexeu nesta visita por cima (o valor da
/// página em cada caminho mexido, ou nada onde ele tirou). Com "Restaurar padrão", a da página inteira.
#[must_use]
pub fn merge_touched(account: Config, local: &Config, touched: &Touched) -> Config {
    if touched.all {
        return local.clone();
    }
    let mut out = account;
    for p in &touched.paths {
        set_path(&mut out, p, get_path(local, p).cloned());
    }
    out
}

/// `Number(texto)` do JavaScript, para os valores que vêm da página (os `data-v` e os `<input type=range>`).
#[must_use]
pub fn js_number(raw: &str) -> f64 {
    let t = raw.trim();
    if t.is_empty() {
        return 0.0;
    }
    if t.bytes()
        .all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b))
    {
        t.parse().unwrap_or(f64::NAN)
    } else {
        f64::NAN
    }
}

/// A coerção numérica do JavaScript num valor guardado.
fn to_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => js_number(s),
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Null => 0.0,
        _ => f64::NAN,
    }
}

/// `String(valor)` do JavaScript.
#[must_use]
pub fn js_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => js_number_text(n.as_f64().unwrap_or(f64::NAN)),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_owned(),
        Value::Array(a) => a.iter().map(js_text).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// O `===` do JavaScript entre dois valores simples.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        _ => a == b,
    }
}

/// `Math.round`.
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// `leBotao`: o valor de um botão de escolha (`data-v`). Justificar é sim/não; alinhamento, barra e fundo são
/// palavras; o resto, número.
#[must_use]
pub fn button_value(key: &str, raw: &str) -> Value {
    match key {
        "justificar" => Value::Bool(raw == "true"),
        "alinha" | "barra" | "fundo" | "paleta" => Value::String(raw.to_owned()),
        _ => number(js_number(raw)),
    }
}

/// O botão de escolha aceso: o valor dele é o valor em vigor.
#[must_use]
pub fn lit(cfg: &Config, key: &str, raw: &str) -> bool {
    same(&button_value(key, raw), &effective(cfg, key))
}

/// Caracteres por linha: a EB Garamond rende ~0,449 × corpo por caractere (a calibragem do site atual).
#[must_use]
pub fn chars_per_line(cfg: &Config) -> String {
    let width = to_number(&effective(cfg, "largTexto"));
    let size = to_number(&effective(cfg, "fonteCorpo"));
    js_number_text(js_round((width * 16.0) / (size * 0.449)))
}

/// O texto da saída (`<output data-out>`) de uma preferência.
#[must_use]
pub fn output_text(cfg: &Config, key: &str) -> String {
    let v = effective(cfg, key);
    let zero = same(&v, &Value::from(0));
    let comma = || js_text(&v).replacen('.', ",", 1);
    match key {
        "largTexto" => format!(
            "{}rem · ~{} caracteres por linha",
            js_text(&v),
            chars_per_line(cfg)
        ),
        "largTabela" if zero => "igual ao texto".to_owned(),
        "largFicha" if zero => "tela toda".to_owned(),
        "largTabela" | "largFicha" => format!("{}rem", js_text(&v)),
        "fonteCorpo" => format!("{}px", comma()),
        "entrelinha" => comma(),
        "margem" if zero => "sem margem".to_owned(),
        "margem" => format!("{}rem", comma()),
        "decoForca" if zero => "sem fundo".to_owned(),
        "decoForca" => format!("{}%", js_number_text(js_round(to_number(&v) * 100.0))),
        _ => js_text(&v),
    }
}

/// "Copiar JSON": os padrões, o tema em uso e o que o leitor mudou, com dois espaços, como
/// `JSON.stringify(completo, null, 2)`.
#[must_use]
pub fn full_json(cfg: &Config, theme: Option<&str>) -> String {
    let mut out = defaults();
    // `tema: undefined` some do JSON, mas guarda o lugar da chave para um `tema` da config
    out.insert(
        "tema".into(),
        theme.map_or(Value::Null, |t| Value::String(t.to_owned())),
    );
    for (k, v) in cfg {
        out.insert(k.clone(), v.clone());
    }
    if theme.is_none() && !cfg.contains_key("tema") {
        out.shift_remove("tema");
    }
    serde_json::to_string_pretty(&Value::Object(out)).unwrap_or_default()
}

/// "Restaurar padrão": tudo volta, o tema junto.
pub fn reset(cfg: &mut Config) {
    cfg.clear();
}

// ------------------------------------------------------------ as cores

/// Um token de cor: o nome da variável CSS (sem os dois hífens), o rótulo e onde aparece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub var: &'static str,
    pub label: &'static str,
    pub place: &'static str,
}

/// Um grupo de cores pelo papel que cumprem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Group {
    pub title: &'static str,
    pub note: &'static str,
    pub colors: &'static [Color],
}

const fn c(var: &'static str, label: &'static str, place: &'static str) -> Color {
    Color { var, label, place }
}

/// `GRUPOS`.
pub const GROUPS: [Group; 4] = [
    Group {
        title: "Página e texto",
        note: "O fundo da página e a tinta do texto corrido. É o par que decide a leitura de tudo o mais.",
        colors: &[
            c("bg", "Fundo da página", "o papel: fundo de tudo"),
            c(
                "bg-soft",
                "Fundo rebaixado",
                "caixas encaixadas, campos, o quadro vazio de imagem",
            ),
            c("ink", "Texto", "o corpo do texto e os títulos"),
            c(
                "ink-soft",
                "Texto secundário",
                "legendas, notas, rótulos de campo",
            ),
            c("link", "Hiperlink", "links no meio do texto"),
        ],
    },
    Group {
        title: "Painéis, modais e cards",
        note: "As superfícies que se apoiam sobre a página: painéis da ficha, cards do bestiário, caixas de diálogo, popovers.",
        colors: &[
            c(
                "panel",
                "Fundo do painel",
                "painéis, cards, modais, popovers",
            ),
            c(
                "panel-2",
                "Fundo alternado",
                "cabeçalho de painel, linha alternada de tabela",
            ),
            c(
                "panel-border",
                "Borda do painel",
                "a moldura de painéis, cards e campos",
            ),
            c(
                "rule",
                "Filete",
                "divisórias, linhas de tabela, o traço dos títulos",
            ),
        ],
    },
    Group {
        title: "Destaque",
        note: "A cor do site. Ela aparece preenchendo (barra de capítulo, botão aceso, item do menu) e como texto (link forte, rótulo). São papéis diferentes e por isso tokens diferentes: uma cor viva pode ser ótima como fundo e ilegível como texto.",
        colors: &[
            c(
                "accent",
                "Preenchimento",
                "barra de capítulo, cabeçalho de tabela, botão aceso, item ativo do menu",
            ),
            c(
                "on-accent",
                "Texto sobre o preenchimento",
                "a palavra escrita em cima do Preenchimento",
            ),
            c(
                "accent-strong",
                "Destaque forte",
                "títulos de seção, palavras em negrito",
            ),
            c(
                "on-accent-strong",
                "Texto sobre o forte",
                "a palavra escrita em cima do Destaque forte",
            ),
            c(
                "accent-soft",
                "Destaque médio",
                "bordas e realces discretos",
            ),
            c(
                "accent-texto",
                "Destaque como texto",
                "rótulos e números em destaque no corpo",
            ),
        ],
    },
    Group {
        title: "Sinais",
        note: "Cores que querem dizer alguma coisa: ouro para o valor do sistema, vermelho para o que apaga, verde para o que deu certo.",
        colors: &[
            c("gold", "Ouro", "etiquetas de arma, números do catálogo"),
            c(
                "perigo",
                "Perigo (texto)",
                "o \"Excluir\" dos cards, avisos destrutivos",
            ),
            c(
                "perigo-bg",
                "Perigo (preenchido)",
                "botão de confirmar exclusão",
            ),
            c(
                "on-perigo",
                "Texto sobre o perigo",
                "a palavra escrita em cima do Perigo preenchido",
            ),
            c(
                "ok",
                "Confirmação",
                "XP dentro do orçamento, mensagem de sucesso",
            ),
        ],
    },
];

/// Todos os tokens, na ordem dos grupos (`TODAS_CORES`).
pub fn all_colors() -> impl Iterator<Item = &'static Color> {
    GROUPS.iter().flat_map(|g| g.colors.iter())
}

/// Um par em que uma cor é lida sobre a outra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    pub front: &'static str,
    pub back: &'static str,
    pub label: &'static str,
}

const fn p(front: &'static str, back: &'static str, label: &'static str) -> Pair {
    Pair { front, back, label }
}

/// `PARES`: o que a página mede em contraste.
pub const PAIRS: [Pair; 13] = [
    p("ink", "bg", "Texto sobre a página"),
    p("ink-soft", "bg", "Texto secundário sobre a página"),
    p("ink", "panel", "Texto sobre o painel"),
    p("ink-soft", "panel", "Texto secundário sobre o painel"),
    p("link", "bg", "Hiperlink sobre a página"),
    p("accent-texto", "bg", "Destaque como texto sobre a página"),
    p(
        "accent-texto",
        "panel",
        "Destaque como texto sobre o painel",
    ),
    p("on-accent", "accent", "Texto sobre o Preenchimento"),
    p(
        "on-accent-strong",
        "accent-strong",
        "Texto sobre o Destaque forte",
    ),
    p("on-perigo", "perigo-bg", "Texto sobre o Perigo preenchido"),
    p("perigo", "panel", "Perigo como texto sobre o painel"),
    p("gold", "panel", "Ouro sobre o painel"),
    p("ok", "panel", "Confirmação sobre o painel"),
];

/// `paraHex`: `#rrggbb` minúsculo, de `#rgb`, `#rrggbb` ou `rgb(a)(...)`; vazio se não for cor sólida legível.
#[must_use]
pub fn to_hex(value: &str) -> String {
    let v = value.trim();
    let hex = |s: &str| s.bytes().all(|b| b.is_ascii_hexdigit());
    if let Some(h) = v.strip_prefix('#') {
        if h.len() == 3 && hex(h) {
            return h
                .chars()
                .fold(String::from("#"), |mut o, ch| {
                    o.push(ch);
                    o.push(ch);
                    o
                })
                .to_ascii_lowercase();
        }
        if h.len() == 6 && hex(h) {
            return v.to_ascii_lowercase();
        }
        return String::new();
    }
    rgb_channels(v).map_or_else(String::new, |[r, g, b]| {
        let mut out = String::from("#");
        for x in [r, g, b] {
            push_hex_byte(&mut out, x);
        }
        out
    })
}

/// Os três canais de `rgb(r, g, b)` ou `rgba(r g b / a)`, arredondados como o `Math.round` do site atual.
fn rgb_channels(v: &str) -> Option<[f64; 3]> {
    let lower = v.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("rgba")
        .or_else(|| lower.strip_prefix("rgb"))?
        .strip_prefix('(')?;
    let rest = rest.trim_start();
    let mut out = [0.0; 3];
    let mut s = rest;
    for (i, slot) in out.iter_mut().enumerate() {
        let end = s
            .find(|ch: char| !(ch.is_ascii_digit() || ch == '.'))
            .unwrap_or(s.len());
        if end == 0 {
            return None;
        }
        *slot = js_round(s[..end].parse::<f64>().ok()?);
        s = &s[end..];
        if i < 2 {
            let sep = s
                .find(|ch: char| !(ch == ',' || ch.is_whitespace()))
                .unwrap_or(s.len());
            if sep == 0 {
                return None;
            }
            s = &s[sep..];
        }
    }
    Some(out)
}

/// `n.toString(16).padStart(2, '0')` de um canal já arredondado.
fn push_hex_byte(out: &mut String, x: f64) {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "um canal de cor já arredondado"
    )]
    let n = x as u64;
    let mut digits = Vec::new();
    let mut m = n;
    loop {
        digits.push(DIGITS[usize::try_from(m % 16).unwrap_or(0)]);
        m /= 16;
        if m == 0 {
            break;
        }
    }
    if digits.len() < 2 {
        digits.push(b'0');
    }
    digits.reverse();
    out.push_str(std::str::from_utf8(&digits).unwrap_or(""));
}

/// `rgbDe`.
fn rgb_of(hex: &str) -> [f64; 3] {
    let h = to_hex(hex);
    let h = if h.is_empty() {
        "#000000".to_owned()
    } else {
        h
    };
    let byte = |i: usize| f64::from(u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0));
    [byte(1), byte(3), byte(5)]
}

fn luminance([r, g, b]: [f64; 3]) -> f64 {
    let s = |v: f64| {
        let c = v / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * s(r) + 0.7152 * s(g) + 0.0722 * s(b)
}

/// `contraste`: a razão WCAG entre duas cores sólidas.
#[must_use]
pub fn contrast(a: &str, b: &str) -> f64 {
    let (x, y) = (luminance(rgb_of(a)), luminance(rgb_of(b)));
    let (hi, lo) = if x >= y { (x, y) } else { (y, x) };
    (hi + 0.05) / (lo + 0.05)
}

/// O nível de um par: a classe da linha e o que a página diz dele.
#[must_use]
pub fn contrast_level(ratio: f64) -> (&'static str, &'static str) {
    if ratio >= 4.5 {
        ("ok", "passa em texto corrido")
    } else if ratio >= 3.0 {
        ("meio", "só para texto grande e interface")
    } else {
        ("ruim", "não é legível")
    }
}

/// A razão com duas casas e vírgula (`toFixed(2)`), sem a formatação de `f64` do Rust.
#[must_use]
pub fn ratio_text(ratio: f64) -> String {
    let hundredths = js_round(ratio * 100.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "uma razão de contraste fica entre 1 e 21"
    )]
    let n = hundredths.max(0.0) as u64;
    format!("{},{:02}", n / 100, n % 100)
}

/// `mudaCor`: grava a cor de um token no tema (ou apaga, com `None`), sem deixar objetos vazios.
pub fn set_color(cfg: &mut Config, theme: &str, var: &str, hex: Option<&str>) {
    let mut colors = match cfg.get("cores") {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    let mut of_theme = match colors.get(theme) {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    match hex.filter(|h| !h.is_empty()) {
        Some(h) => {
            of_theme.insert(var.to_owned(), Value::String(h.to_owned()));
        }
        None => {
            of_theme.shift_remove(var);
        }
    }
    if of_theme.is_empty() {
        colors.shift_remove(theme);
    } else {
        colors.insert(theme.to_owned(), Value::Object(of_theme));
    }
    change(
        cfg,
        "cores",
        (!colors.is_empty()).then_some(Value::Object(colors)),
    );
}

/// A cor guardada de um token no tema; `None` quando vale o padrão.
#[must_use]
pub fn get_color(cfg: &Config, theme: &str, var: &str) -> Option<String> {
    let hex = cfg.get("cores")?.get(theme)?.get(var)?.as_str()?;
    Some(hex.to_owned())
}

/// "Restaurar as cores deste tema".
pub fn reset_theme_colors(cfg: &mut Config, theme: &str) {
    let mut colors = match cfg.get("cores") {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    colors.shift_remove(theme);
    change(
        cfg,
        "cores",
        (!colors.is_empty()).then_some(Value::Object(colors)),
    );
}

/// "Restaurar as cores dos três temas".
pub fn reset_all_colors(cfg: &mut Config) {
    change(cfg, "cores", None);
}

/// As linhas de cor de um tema (`montaCores`): desenhadas só na abertura e quando o tema muda, porque redesenhar a
/// cada arrastar tiraria do lugar o botão para onde o foco volta. `default_of` é o padrão do tema de cada token.
#[must_use]
pub fn colors_html(default_of: impl Fn(&str) -> String) -> String {
    use crate::escape;
    let mut out = String::new();
    for g in &GROUPS {
        out.push_str(&format!(
            "<div class=\"cor-grupo\"><h3>{}</h3><p class=\"muted\">{}</p><div class=\"cor-lista\">",
            escape(g.title),
            escape(g.note)
        ));
        for c in g.colors {
            out.push_str(&format!(
                "<div class=\"cor-linha\" data-cor=\"{v}\"><button type=\"button\" class=\"cor-abre\" data-cor-abre=\"{v}\" aria-haspopup=\"dialog\" aria-label=\"Escolher a cor: {rot}\"></button>\
<span class=\"cor-txt\"><b>{rot}</b><small>{onde}</small></span><code class=\"cor-hex\"></code>\
<button type=\"button\" class=\"cor-zerar\" data-cor-zerar=\"{v}\" title=\"Voltar ao padrão do tema ({pad})\" \
aria-label=\"Voltar {rot} ao padrão\">↺</button></div>",
                v = c.var,
                rot = escape(c.label),
                onde = escape(c.place),
                pad = escape(&default_of(c.var)),
            ));
        }
        out.push_str("</div></div>");
    }
    out
}

/// A tabela de contraste (`pintaCores`): cada par com a amostra, o nível e a razão. `value_of` é a cor em vigor de
/// cada token (lida do documento).
#[must_use]
pub fn contrast_html(value_of: impl Fn(&str) -> String) -> String {
    use crate::escape;
    PAIRS
        .iter()
        .map(|p| {
            let (f, b) = (value_of(p.front), value_of(p.back));
            let r = contrast(&f, &b);
            let (level, said) = contrast_level(r);
            format!(
                "<div class=\"cor-par {level}\"><span class=\"cor-amostra\" style=\"background:{b};color:{f}\">Aa</span>\
<span class=\"cor-par-txt\"><b>{}</b><small>{}</small></span><b class=\"cor-razao\">{}:1</b></div>",
                escape(p.label),
                escape(said),
                ratio_text(r),
            )
        })
        .collect()
}

// ------------------------------------------------------------ os textos da conta

/// Com o `config` lido da conta.
pub const ACCOUNT_SYNCED_TEXT: &str = "Estas preferências estão sincronizadas com a sua conta.";
/// Com conta e nada guardado nela ainda.
pub const ACCOUNT_EMPTY_TEXT: &str =
    "Estas preferências vão para a sua conta assim que você mexer em alguma.";
/// Sem conta (o link de entrar vem depois, no HTML).
pub const NO_ACCOUNT_TEXT: &str =
    "Sem conta, as preferências ficam só neste aparelho. Entre para levá-las aos outros.";
/// A leitura da conta falhou.
pub const ACCOUNT_FAILED_TEXT: &str =
    "Não deu para ler a sua conta agora: as preferências ficam neste aparelho.";
/// Gravado na conta.
pub const SAVED_ACCOUNT_TEXT: &str = "Salvo na sua conta.";
/// Gravado só aqui.
pub const SAVED_HERE_TEXT: &str = "Salvo neste aparelho.";
/// O "Copiar JSON".
pub const COPIED_TEXT: &str = "JSON copiado.";
/// A espera antes de gravar na conta (o `debounce` do site atual).
pub const SAVE_DEBOUNCE_MS: u32 = 800;
/// Quanto o "Salvo..." fica na tela.
pub const SAVED_MS: u32 = 2500;
/// Quanto o "JSON copiado." fica na tela.
pub const COPIED_MS: u32 = 2000;

/// O texto da linha da conta depois da leitura, e a config que a página passa a usar.
#[must_use]
pub fn after_account_read(
    read: centelha_supabase::AccountConfig,
    local: &Config,
    touched: &Touched,
) -> (&'static str, Option<Config>) {
    use centelha_supabase::AccountConfig as A;
    match read {
        A::Found(account) => (
            ACCOUNT_SYNCED_TEXT,
            Some(merge_touched(account, local, touched)),
        ),
        A::Empty => (ACCOUNT_EMPTY_TEXT, None),
        A::NoAccount => (NO_ACCOUNT_TEXT, None),
        A::Failed => (ACCOUNT_FAILED_TEXT, None),
    }
}

/// [`NO_ACCOUNT_TEXT`] com o "Entre" levando a `entrar/` e de volta para cá.
#[must_use]
pub fn no_account_html(base: &str) -> String {
    format!(
        "Sem conta, as preferências ficam só neste aparelho. <a href=\"{}entrar/?proximo={}\">Entre</a> para levá-las aos outros.",
        crate::escape(base),
        crate::encode_component(&format!("{base}{PATH}/"))
    )
}

/// O caminho da página.
pub const PATH: &str = "configuracoes";
