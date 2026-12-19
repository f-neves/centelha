//! O mapa (ADR 0015, item 8): a leitura do `mapa.json`, versões 1 a 4.
//!
//! O formato, tudo em centímetros inteiros, com a origem no canto do mapa:
//!
//! ```json
//! {
//!   "version": 1,
//!   "nome": "Sala de teste",
//!   "fonte": "Centelha",
//!   "licenca": "...",
//!   "largura": 2000,
//!   "altura": 1500,
//!   "regioes": [{ "tipo": "terreno-dificil", "pontos": [[100, 100], [400, 100], [400, 300]] }],
//!   "muros": [{ "de": [0, 500], "ate": [800, 500], "espessura": 20, "tapa": true }],
//!   "beiras": [{ "de": [1200, 0], "ate": [1200, 600] }]
//! }
//! ```
//!
//! - `regioes`: polígonos simples (3 vértices ou mais, sem lado de comprimento zero, sem área zero e sem lados
//!   que se cruzam), do tipo `piso` ou `terreno-dificil` (CB8).
//! - `muros`: barram o caminho; `tapa` diz se tapam a visão e a área (CB3, CB7). A espessura vai de 0 a 8.192.
//! - `beiras`: as beiras de plataforma. Barram o caminho como muro de espessura 0 e não tapam a visão enquanto o
//!   motor não tiver altura (CB10).
//! - Todo ponto fica dentro do mapa: x de 0 a `largura`, y de 0 a `altura`, as duas de 1 a 32.767.
//!
//! A **versão 2** (CB10, fatia 5a) só acrescenta a altura do piso, e a 1 continua sendo lida como era. Um
//! `piso` pode ter `"altura": z` (constante) ou `"rampa": { "de": [x, y, z], "ate": [x, y, z] }` (a altura
//! cresce em linha reta ao longo do eixo `de-ate` e fica constante além das pontas), nunca os dois. As alturas
//! vão de −32.767 a 32.767 cm (o fosso fica abaixo de 0). O piso sem altura e o terreno difícil não mudam a
//! altura do chão; fora de todo piso com altura, o chão fica em 0. Quando dois pisos com altura se sobrepõem,
//! vale o que vem depois na lista. A escada é uma rampa com um terreno difícil por cima (R73, A5).
//!
//! A **versão 3** (CB3, fatia 5b) só acrescenta a altura do muro: `"base": z` e `"topo": z`, os dois opcionais,
//! em cm absolutos de −32.767 a 32.767, com a base abaixo do topo. Sem base, o muro vai até o fundo; sem topo,
//! até o céu; sem os dois, tapa como nas versões 1 e 2. A altura só muda a visão: o muro de qualquer altura barra
//! o caminho.
//!
//! A **versão 4** (CB12) acrescenta as aberturas: um muro com `"tipo": "porta"` ou `"janela"` (veja `opening`),
//! `"estado": "aberta"` ou `"fechada"`, `"secreta": bool` e `"quem_abre": "mestre"` ou `"todos"`, os quatro
//! juntos, e sem `tapa` (quem tapa é o tipo com o estado). A porta secreta é porta e começa fechada, e a janela
//! nunca é secreta. O mapa sai em duas versões: `Map::for_players` e `Map::players_json` dão a dos jogadores,
//! em que a porta secreta é um muro comum.
//!
//! A leitura é estrita: campo desconhecido, campo faltando, campo repetido, tipo errado, número com fração ou
//! expoente, número fora da faixa, versão fora de 1 a 4, texto vazio, muro ou beira de comprimento zero e
//! polígono degenerado dão `GridError::Map`, sem arredondar nem saturar. Os tetos, para nenhum mapa aceito
//! custar memória ou tempo demais: 4 MiB de texto, 16 níveis de aninhamento, 16 chaves por objeto, 1.024
//! vértices por região, 100 mil muros mais beiras, e os muros que tapam cobrindo até `sight::MAX_CELL_IDS`
//! células da grade da visão. Um BOM no começo do texto é pulado. O leitor de JSON é próprio, sem dependência:
//! só aceita inteiros, que é tudo o que o mapa usa.

mod opening;
mod parts;
mod players;
mod write;

use std::fmt;

pub use opening::{DoorState, Opener, Opening, OpeningKind};
pub use parts::{OpeningPart, Parts, RegionPart, WallPart};

use crate::GridError;
use crate::geometry::{COORD_MAX, Point, segments_cross};
use crate::ground::{Ground, GroundLevel, Slope};
use crate::path::Wall;
use crate::sight::Sight;

/// O maior `mapa.json` aceito, em bytes.
pub const MAX_BYTES: usize = 4 * 1024 * 1024;

/// O aninhamento máximo de objetos e listas.
const MAX_DEPTH: u32 = 16;

/// O máximo de chaves num objeto: a conferência da chave repetida é quadrática, e o formato tem no máximo 10.
const MAX_FIELDS: usize = 16;

/// O máximo de vértices de uma região (a conferência dos lados que se cruzam é quadrática).
pub const MAX_VERTICES: usize = 1024;

/// O máximo de pisos com altura ou rampa (versão 2): cada um vira um nível do chão, que a conferência do
/// caminho percorre (CB10).
pub const MAX_LEVELS: usize = 1024;

/// O máximo de vértices somando todos os pisos com altura ou rampa: a conferência do caminho passa por todos os
/// lados dos níveis que o trecho pode tocar, e a busca do Tick a repete. No pior caso medido (4 pentes de 1.024
/// vértices sobrepostos, com as 40 peças barradas por eles), um Tick leva 240 ms no nativo.
pub const MAX_LEVEL_VERTICES: usize = 4096;

/// O máximo de muros mais beiras (a grade da visão indexa os muros em `u32`).
pub const MAX_SEGMENTS: usize = 100_000;

/// O máximo de aberturas (portas e janelas) de um mapa (versão 4, plano do Grid §7.3).
pub const MAX_OPENINGS: usize = 200;

/// A versão mais nova do formato. A 1 continua sendo lida.
pub const VERSION: i64 = 4;

/// O que está errado no `mapa.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapError {
    /// O texto não é JSON, ou tem algo depois do fim; `at` é o byte em que a leitura parou.
    Syntax {
        /// O byte.
        at: u32,
    },
    /// Mais de 4 MiB.
    TooLarge,
    /// Mais de 16 níveis de aninhamento.
    TooDeep,
    /// Número com fração ou expoente: o mapa só tem inteiros.
    NotInteger,
    /// A mesma chave duas vezes no mesmo objeto.
    DuplicateField,
    /// Mais de 16 chaves num objeto (o formato tem no máximo 10).
    TooManyFields,
    /// Uma chave que o formato não tem, no objeto dado (`mapa`, `regiao`, `muro` ou `beira`).
    UnknownField(&'static str),
    /// Falta a chave obrigatória dada.
    MissingField(&'static str),
    /// O valor não é do tipo que o campo pede.
    WrongType,
    /// `version` fora de 1 a 4.
    Version,
    /// Número fora da faixa do campo (ou fora do `i32`), ponto fora do mapa, lista grande demais, ou muros que
    /// tapam cobrindo células demais da grade da visão.
    OutOfRange,
    /// Texto obrigatório vazio (`nome`, `fonte`, `licenca`).
    EmptyText,
    /// `tipo` de região que o formato não tem.
    UnknownKind,
    /// Muro ou beira com as duas pontas no mesmo lugar.
    DegenerateWall,
    /// Região com menos de 3 vértices, lado de comprimento zero ou área zero.
    DegenerateRegion,
    /// Região com dois lados que se cruzam ou se encostam (fora os vizinhos, no vértice comum).
    CrossingRegion,
    /// Região com `altura` e `rampa` ao mesmo tempo (versão 2).
    HeightAndRamp,
    /// Texto que o campo dado (`tipo`, `estado` ou `quem_abre`) não tem entre os valores dele (versão 4).
    BadValue(&'static str),
    /// O campo dado não cabe nesse muro (versão 4): `tapa` numa abertura, ou `estado`, `secreta` ou `quem_abre`
    /// num muro sem `tipo`.
    OpeningField(&'static str),
    /// Porta secreta aberta, ou janela secreta (versão 4): a porta secreta começa fechada.
    SecretOpening,
    /// Mais de 200 aberturas (muros com `tipo`) no mapa (versão 4).
    TooManyOpenings,
    /// A porta secreta do muro dado (o índice em `muros`) continua um muro igual a ela com `tapa: false`: a
    /// versão dos jogadores não junta os dois (a porta fechada tapa), e a porta apareceria como o único pedaço
    /// que tapa na parede.
    SecretInSeeThroughWall {
        /// O índice do muro da porta secreta.
        wall: u32,
    },
    /// A beira não tem o campo dado (`espessura`, `base` ou `topo`): no `mapa.json` ela é só `de` e `ate`
    /// (`Map::from_parts`).
    EdgeField(&'static str),
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { at } => write!(f, "JSON malformado no byte {at}"),
            Self::TooLarge => f.write_str("mapa grande demais"),
            Self::TooDeep => f.write_str("aninhamento fundo demais"),
            Self::NotInteger => f.write_str("número que não é inteiro"),
            Self::DuplicateField => f.write_str("campo repetido"),
            Self::TooManyFields => f.write_str("campos demais num objeto"),
            Self::UnknownField(within) => write!(f, "campo desconhecido em {within}"),
            Self::MissingField(key) => write!(f, "falta o campo {key}"),
            Self::WrongType => f.write_str("tipo errado"),
            Self::Version => f.write_str("versão do mapa desconhecida"),
            Self::OutOfRange => f.write_str("valor fora da faixa"),
            Self::EmptyText => f.write_str("texto vazio"),
            Self::UnknownKind => f.write_str("tipo de região desconhecido"),
            Self::DegenerateWall => f.write_str("muro de comprimento zero"),
            Self::DegenerateRegion => f.write_str("região degenerada"),
            Self::CrossingRegion => f.write_str("região com lados que se cruzam"),
            Self::HeightAndRamp => f.write_str("região com altura e rampa ao mesmo tempo"),
            Self::BadValue(key) => write!(f, "valor desconhecido no campo {key}"),
            Self::OpeningField(key) => write!(f, "o campo {key} não cabe nesse muro"),
            Self::SecretOpening => f.write_str("só a porta fechada pode ser secreta"),
            Self::TooManyOpenings => f.write_str("aberturas demais (o teto é 200 muros com tipo)"),
            Self::SecretInSeeThroughWall { wall } => write!(
                f,
                "a porta secreta do muro {wall} continua um muro com tapa: false, e se veria na versão dos jogadores"
            ),
            Self::EdgeField(key) => write!(f, "a beira não tem o campo {key}"),
        }
    }
}

impl From<MapError> for GridError {
    fn from(e: MapError) -> Self {
        Self::Map(e)
    }
}

/// Um valor de JSON, só com o que o mapa usa: inteiros no lugar de números.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

struct Reader<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn syntax(&self) -> MapError {
        MapError::Syntax {
            at: u32::try_from(self.at).unwrap_or(u32::MAX),
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn skip_space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn expect(&mut self, b: u8) -> Result<(), MapError> {
        if self.peek() == Some(b) {
            self.at += 1;
            Ok(())
        } else {
            Err(self.syntax())
        }
    }

    fn value(&mut self, depth: u32) -> Result<Json, MapError> {
        self.skip_space();
        match self.peek() {
            Some(b'{') => self.object(depth + 1),
            Some(b'[') => self.list(depth + 1),
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b't') => self.word("true", Json::Bool(true)),
            Some(b'f') => self.word("false", Json::Bool(false)),
            Some(b'n') => self.word("null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => Err(self.syntax()),
        }
    }

    fn word(&mut self, w: &str, v: Json) -> Result<Json, MapError> {
        if self.bytes.get(self.at..self.at + w.len()) == Some(w.as_bytes()) {
            self.at += w.len();
            Ok(v)
        } else {
            Err(self.syntax())
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        self.at - start
    }

    /// Um inteiro do JSON: `-?(0|[1-9][0-9]*)`. Fração ou expoente dão `NotInteger`; fora do `i64`, `OutOfRange`.
    fn number(&mut self) -> Result<Json, MapError> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        let first = self.peek();
        let n = self.digits();
        if n == 0 || (first == Some(b'0') && n > 1) {
            return Err(self.syntax());
        }
        if matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Err(MapError::NotInteger);
        }
        let slice = self.text.get(start..self.at).ok_or_else(|| self.syntax())?;
        slice
            .parse::<i64>()
            .map(Json::Int)
            .map_err(|_| MapError::OutOfRange)
    }

    fn hex4(&mut self) -> Result<u32, MapError> {
        let slice = self
            .text
            .get(self.at..self.at + 4)
            .ok_or_else(|| self.syntax())?;
        if !slice.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(self.syntax());
        }
        let v = u32::from_str_radix(slice, 16).map_err(|_| self.syntax())?;
        self.at += 4;
        Ok(v)
    }

    fn string(&mut self) -> Result<String, MapError> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            // o trecho sem aspas, barra invertida nem controle vai inteiro (o texto já é UTF-8 válido)
            let start = self.at;
            while matches!(self.peek(), Some(b) if b != b'"' && b != b'\\' && b >= 0x20) {
                self.at += 1;
            }
            out.push_str(self.text.get(start..self.at).ok_or_else(|| self.syntax())?);
            match self.peek() {
                Some(b'"') => {
                    self.at += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.at += 1;
                    let c = match self.peek() {
                        Some(b'"') => '"',
                        Some(b'\\') => '\\',
                        Some(b'/') => '/',
                        Some(b'b') => '\u{8}',
                        Some(b'f') => '\u{c}',
                        Some(b'n') => '\n',
                        Some(b'r') => '\r',
                        Some(b't') => '\t',
                        Some(b'u') => {
                            self.at += 1;
                            let hi = self.hex4()?;
                            let code = if (0xD800..0xDC00).contains(&hi) {
                                // metade alta: a baixa vem logo depois, também escapada
                                self.expect(b'\\')?;
                                self.expect(b'u')?;
                                let lo = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&lo) {
                                    return Err(self.syntax());
                                }
                                0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                            } else {
                                hi
                            };
                            out.push(char::from_u32(code).ok_or_else(|| self.syntax())?);
                            continue;
                        }
                        _ => return Err(self.syntax()),
                    };
                    self.at += 1;
                    out.push(c);
                }
                _ => return Err(self.syntax()),
            }
        }
    }

    fn list(&mut self, depth: u32) -> Result<Json, MapError> {
        if depth > MAX_DEPTH {
            return Err(MapError::TooDeep);
        }
        self.expect(b'[')?;
        let mut items = Vec::new();
        self.skip_space();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Json::List(items));
        }
        loop {
            items.push(self.value(depth)?);
            self.skip_space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return Ok(Json::List(items));
                }
                _ => return Err(self.syntax()),
            }
        }
    }

    fn object(&mut self, depth: u32) -> Result<Json, MapError> {
        if depth > MAX_DEPTH {
            return Err(MapError::TooDeep);
        }
        self.expect(b'{')?;
        let mut fields: Vec<(String, Json)> = Vec::new();
        self.skip_space();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Json::Object(fields));
        }
        loop {
            self.skip_space();
            if fields.len() == MAX_FIELDS {
                return Err(MapError::TooManyFields);
            }
            let key = self.string()?;
            self.skip_space();
            self.expect(b':')?;
            let v = self.value(depth)?;
            if fields.iter().any(|(k, _)| *k == key) {
                return Err(MapError::DuplicateField);
            }
            fields.push((key, v));
            self.skip_space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Json::Object(fields));
                }
                _ => return Err(self.syntax()),
            }
        }
    }
}

/// Lê o texto inteiro como um valor só de JSON.
fn parse(text: &str) -> Result<Json, MapError> {
    if text.len() > MAX_BYTES {
        return Err(MapError::TooLarge);
    }
    // o BOM do começo (alguns editores gravam) é pulado; as posições dos erros contam com ele
    let at = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let mut r = Reader {
        text,
        bytes: text.as_bytes(),
        at,
    };
    let v = r.value(0)?;
    r.skip_space();
    if r.at == r.bytes.len() {
        Ok(v)
    } else {
        Err(r.syntax())
    }
}

/// Os campos de um objeto, conferidos contra a lista do formato.
struct Fields<'a>(&'a [(String, Json)]);

impl<'a> Fields<'a> {
    fn of(v: &'a Json, within: &'static str, allowed: &[&str]) -> Result<Self, MapError> {
        let Json::Object(list) = v else {
            return Err(MapError::WrongType);
        };
        if list.iter().any(|(k, _)| !allowed.contains(&k.as_str())) {
            return Err(MapError::UnknownField(within));
        }
        Ok(Self(list))
    }

    fn get(&self, key: &'static str) -> Result<&'a Json, MapError> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
            .ok_or(MapError::MissingField(key))
    }

    fn int(&self, key: &'static str, lo: i32, hi: i32) -> Result<i32, MapError> {
        let Json::Int(n) = self.get(key)? else {
            return Err(MapError::WrongType);
        };
        i32::try_from(*n)
            .ok()
            .filter(|v| (lo..=hi).contains(v))
            .ok_or(MapError::OutOfRange)
    }

    fn text(&self, key: &'static str) -> Result<String, MapError> {
        let Json::Str(s) = self.get(key)? else {
            return Err(MapError::WrongType);
        };
        if s.trim().is_empty() {
            return Err(MapError::EmptyText);
        }
        Ok(s.clone())
    }

    /// A posição, em `words`, do texto de um campo que só aceita essas palavras; `BadValue` nomeia o campo.
    fn word(&self, key: &'static str, words: &[&str]) -> Result<usize, MapError> {
        let Json::Str(s) = self.get(key)? else {
            return Err(MapError::WrongType);
        };
        words
            .iter()
            .position(|w| w == s)
            .ok_or(MapError::BadValue(key))
    }

    fn flag(&self, key: &'static str) -> Result<bool, MapError> {
        match self.get(key)? {
            Json::Bool(b) => Ok(*b),
            _ => Err(MapError::WrongType),
        }
    }

    fn list(&self, key: &'static str, max: usize) -> Result<&'a [Json], MapError> {
        let Json::List(items) = self.get(key)? else {
            return Err(MapError::WrongType);
        };
        if items.len() > max {
            return Err(MapError::OutOfRange);
        }
        Ok(items)
    }
}

/// O tipo de uma região.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionKind {
    /// Chão comum.
    Floor,
    /// Terreno difícil: o passo vale o dobro dentro dele (CB8).
    Difficult,
}

/// Uma região do mapa: o tipo e os vértices do polígono, em ordem, sem repetir o primeiro no fim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    kind: RegionKind,
    points: Vec<Point>,
    slope: Option<Slope>,
}

impl Region {
    /// O tipo.
    pub fn kind(&self) -> RegionKind {
        self.kind
    }

    /// Os vértices.
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// A altura do piso (versão 2, CB10): constante (`altura`) ou rampa. `None` no piso sem altura e no
    /// terreno difícil.
    pub fn slope(&self) -> Option<Slope> {
        self.slope
    }
}

/// Um mapa lido e conferido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Map {
    version: i64,
    name: String,
    source: String,
    license: String,
    width: i32,
    height: i32,
    regions: Vec<Region>,
    walls: Vec<Wall>,
    hides: Vec<bool>,
    openings: Vec<Opening>,
    edges: Vec<Wall>,
}

/// Um ponto `[x, y]` dentro do mapa.
fn point(v: &Json, width: i32, height: i32) -> Result<Point, MapError> {
    let Json::List(xy) = v else {
        return Err(MapError::WrongType);
    };
    let [Json::Int(x), Json::Int(y)] = xy.as_slice() else {
        return Err(MapError::WrongType);
    };
    let x = i32::try_from(*x).ok().filter(|x| (0..=width).contains(x));
    let y = i32::try_from(*y).ok().filter(|y| (0..=height).contains(y));
    match (x, y) {
        (Some(x), Some(y)) => Point::new(x, y).map_err(|_| MapError::OutOfRange),
        _ => Err(MapError::OutOfRange),
    }
}

/// A faixa de uma altura do chão, em cm: a mesma das coordenadas, com sinal (o fosso fica abaixo de 0).
const Z_RANGE: (i32, i32) = (-COORD_MAX, COORD_MAX);

/// A altura de um piso (versão 2): `altura` constante, `rampa` com `de` e `ate` (`[x, y, z]`, com x e y dentro
/// do mapa e pontas diferentes no chão), ou nenhuma.
fn slope(g: &Fields<'_>, width: i32, height: i32) -> Result<Option<Slope>, MapError> {
    let has = |k: &str| g.0.iter().any(|(key, _)| key == k);
    match (has("altura"), has("rampa")) {
        (true, true) => Err(MapError::HeightAndRamp),
        (true, false) => Ok(Some(Slope::Flat(g.int("altura", Z_RANGE.0, Z_RANGE.1)?))),
        (false, false) => Ok(None),
        (false, true) => {
            let r = Fields::of(g.get("rampa")?, "rampa", &["de", "ate"])?;
            let end = |key: &'static str| -> Result<(Point, i32), MapError> {
                let Json::List(xyz) = r.get(key)? else {
                    return Err(MapError::WrongType);
                };
                let [x, y, Json::Int(z)] = xyz.as_slice() else {
                    return Err(MapError::WrongType);
                };
                let p = point(&Json::List(vec![x.clone(), y.clone()]), width, height)?;
                let z = i32::try_from(*z)
                    .ok()
                    .filter(|z| (Z_RANGE.0..=Z_RANGE.1).contains(z))
                    .ok_or(MapError::OutOfRange)?;
                Ok((p, z))
            };
            let ((from, z_from), (to, z_to)) = (end("de")?, end("ate")?);
            if from == to {
                return Err(MapError::DegenerateRegion);
            }
            Ok(Some(Slope::Ramp {
                from,
                z_from,
                to,
                z_to,
            }))
        }
    }
}

/// Os muros que tapam.
fn hiding(walls: &[Wall], hides: &[bool]) -> Vec<Wall> {
    walls
        .iter()
        .zip(hides)
        .filter(|&(_, &h)| h)
        .map(|(w, _)| *w)
        .collect()
}

/// Os campos de abertura de um muro (versão 4), conferidos: `None` no muro comum, que não tem nenhum deles.
/// `wall` é o índice do muro em `walls`.
fn opening(g: &Fields<'_>, wall: usize) -> Result<Option<Opening>, MapError> {
    let has = |k: &str| g.0.iter().any(|(key, _)| key == k);
    if !has("tipo") {
        // sem `tipo`, nenhum campo de abertura (a versão 4 é a única que os deixa passar da lista de chaves)
        return match ["estado", "secreta", "quem_abre"]
            .into_iter()
            .find(|k| has(k))
        {
            Some(key) => Err(MapError::OpeningField(key)),
            None => Ok(None),
        };
    }
    if has("tapa") {
        return Err(MapError::OpeningField("tapa"));
    }
    let kind = match g.word("tipo", &["porta", "janela"])? {
        0 => OpeningKind::Door,
        _ => OpeningKind::Window,
    };
    let initial = match g.word("estado", &["aberta", "fechada"])? {
        0 => DoorState::Open,
        _ => DoorState::Closed,
    };
    let secret = g.flag("secreta")?;
    let opener = match g.word("quem_abre", &["mestre", "todos"])? {
        0 => Opener::Master,
        _ => Opener::Everyone,
    };
    if secret && (kind != OpeningKind::Door || initial != DoorState::Closed) {
        return Err(MapError::SecretOpening);
    }
    Ok(Some(Opening {
        wall,
        kind,
        initial,
        secret,
        opener,
    }))
}

/// Um muro ou beira: os campos conferidos e as duas pontas, que não podem coincidir.
fn segment<'a>(
    s: &'a Json,
    within: &'static str,
    keys: &[&str],
    width: i32,
    height: i32,
) -> Result<(Fields<'a>, Point, Point), MapError> {
    let g = Fields::of(s, within, keys)?;
    let a = point(g.get("de")?, width, height)?;
    let b = point(g.get("ate")?, width, height)?;
    if a == b {
        return Err(MapError::DegenerateWall);
    }
    Ok((g, a, b))
}

/// O dobro da área com sinal (fórmula do laço); zero quando os vértices estão numa reta só.
fn twice_area(points: &[Point]) -> i128 {
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            i128::from(a.x()) * i128::from(b.y()) - i128::from(b.x()) * i128::from(a.y())
        })
        .sum()
}

/// A região é um polígono simples: lados sem comprimento zero, área diferente de zero, e nenhum par de lados que
/// se toca, fora os vizinhos no vértice comum.
fn check_polygon(points: &[Point]) -> Result<(), MapError> {
    let n = points.len();
    if n < 3 {
        return Err(MapError::DegenerateRegion);
    }
    let edge = |i: usize| (points[i % n], points[(i + 1) % n]);
    if (0..n).any(|i| {
        let (a, b) = edge(i);
        a == b
    }) {
        return Err(MapError::DegenerateRegion);
    }
    if twice_area(points) == 0 {
        return Err(MapError::DegenerateRegion);
    }
    // só os lados que não são vizinhos: dois vizinhos que voltam um sobre o outro já deixam a ponta de um sobre
    // um lado não vizinho (com 4 vértices ou mais) ou zeram a área (com 3)
    for i in 0..n {
        let (a, b) = edge(i);
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (c, d) = edge(j);
            if segments_cross(a, b, c, d) {
                return Err(MapError::CrossingRegion);
            }
        }
    }
    Ok(())
}

impl Map {
    /// Lê e confere um `mapa.json` (versão 1).
    pub fn from_json(text: &str) -> Result<Self, GridError> {
        Ok(Self::read(&parse(text)?)?)
    }

    fn read(v: &Json) -> Result<Self, MapError> {
        // a versão primeiro: uma versão nova pode ter outros campos
        let Json::Object(top) = v else {
            return Err(MapError::WrongType);
        };
        let version = match top.iter().find(|(k, _)| k == "version") {
            None => return Err(MapError::MissingField("version")),
            Some((_, Json::Int(n @ 1..=VERSION))) => *n,
            Some((_, Json::Int(_))) => return Err(MapError::Version),
            Some(_) => return Err(MapError::WrongType),
        };
        let f = Fields::of(
            v,
            "mapa",
            &[
                "version", "nome", "fonte", "licenca", "largura", "altura", "regioes", "muros",
                "beiras",
            ],
        )?;
        let name = f.text("nome")?;
        let source = f.text("fonte")?;
        let license = f.text("licenca")?;
        let width = f.int("largura", 1, COORD_MAX)?;
        let height = f.int("altura", 1, COORD_MAX)?;
        let mut regions = Vec::new();
        for r in f.list("regioes", MAX_SEGMENTS)? {
            // a altura do piso só existe na versão 2, e só no piso
            let floor = matches!(r, Json::Object(o)
                if o.iter().any(|(k, v)| k == "tipo" && *v == Json::Str("piso".to_owned())));
            let keys: &[&str] = if version >= 2 && floor {
                &["tipo", "pontos", "altura", "rampa"]
            } else {
                &["tipo", "pontos"]
            };
            let g = Fields::of(r, "regiao", keys)?;
            let kind = match g.get("tipo")? {
                Json::Str(s) if s == "piso" => RegionKind::Floor,
                Json::Str(s) if s == "terreno-dificil" => RegionKind::Difficult,
                Json::Str(_) => return Err(MapError::UnknownKind),
                _ => return Err(MapError::WrongType),
            };
            let points = g
                .list("pontos", MAX_VERTICES)?
                .iter()
                .map(|p| point(p, width, height))
                .collect::<Result<Vec<_>, _>>()?;
            check_polygon(&points)?;
            let slope = slope(&g, width, height)?;
            regions.push(Region {
                kind,
                points,
                slope,
            });
        }
        let levels = regions.iter().filter(|r| r.slope.is_some());
        if levels.clone().count() > MAX_LEVELS
            || levels.map(|r| r.points.len()).sum::<usize>() > MAX_LEVEL_VERTICES
        {
            return Err(MapError::OutOfRange);
        }
        let (walls_in, edges_in) = (
            f.list("muros", MAX_SEGMENTS)?,
            f.list("beiras", MAX_SEGMENTS)?,
        );
        if walls_in.len() + edges_in.len() > MAX_SEGMENTS {
            return Err(MapError::OutOfRange);
        }
        let (mut walls, mut hides, mut openings) = (Vec::new(), Vec::new(), Vec::new());
        // a base e o topo do muro só existem na versão 3, e as aberturas na 4
        let wall_keys: &[&str] = match version {
            4 => &[
                "de",
                "ate",
                "espessura",
                "tapa",
                "base",
                "topo",
                "tipo",
                "estado",
                "secreta",
                "quem_abre",
            ],
            3 => &["de", "ate", "espessura", "tapa", "base", "topo"],
            _ => &["de", "ate", "espessura", "tapa"],
        };
        for w in walls_in {
            let (g, a, b) = segment(w, "muro", wall_keys, width, height)?;
            let t = g.int("espessura", 0, 2 * crate::geometry::RADIUS_MAX)?;
            if let Some(o) = opening(&g, walls.len())? {
                if openings.len() == MAX_OPENINGS {
                    return Err(MapError::TooManyOpenings);
                }
                hides.push(o.effect(o.initial()).1);
                openings.push(o);
            } else {
                hides.push(g.flag("tapa")?);
            }
            let mut wall = Wall::new(a, b, t).map_err(|_| MapError::OutOfRange)?;
            let has = |k: &str| g.0.iter().any(|(key, _)| key == k);
            if has("base") || has("topo") {
                let base = if has("base") {
                    g.int("base", Z_RANGE.0, Z_RANGE.1)?
                } else {
                    i32::MIN
                };
                let top = if has("topo") {
                    g.int("topo", Z_RANGE.0, Z_RANGE.1)?
                } else {
                    i32::MAX
                };
                wall = wall
                    .with_heights(base, top)
                    .map_err(|_| MapError::OutOfRange)?;
            }
            walls.push(wall);
        }
        let mut edges = Vec::new();
        for e in edges_in {
            let (_, a, b) = segment(e, "beira", &["de", "ate"], width, height)?;
            edges.push(Wall::new(a, b, 0).map_err(|_| MapError::OutOfRange)?);
        }
        // a grade da visão tem teto de memória: os muros que tapam não podem pedir mais que ele, e a porta
        // conta como se estivesse fechada (o pior caso, que a mesa pode pedir)
        let mut worst = hides.clone();
        for o in &openings {
            if let Some(h) = worst.get_mut(o.wall()) {
                *h |= o.kind() == OpeningKind::Door;
            }
        }
        if crate::sight::cell_ids(&hiding(&walls, &worst)) > crate::sight::MAX_CELL_IDS {
            return Err(MapError::OutOfRange);
        }
        players::check_secrets(&walls, &hides, &openings)?;
        Ok(Self {
            version,
            name,
            source,
            license,
            width,
            height,
            regions,
            walls,
            hides,
            openings,
            edges,
        })
    }

    /// A versão do arquivo lido (de 1 a 4).
    pub fn version(&self) -> i64 {
        self.version
    }

    /// O chão com as alturas (CB10): os pisos com `altura` ou `rampa`, na ordem do arquivo (o último que contém
    /// o ponto vale). Num mapa da versão 1, ou sem altura nenhuma, o chão é plano.
    pub fn ground(&self) -> Ground {
        Ground::new(
            self.regions
                .iter()
                .filter_map(|r| r.slope.map(|s| GroundLevel::new(r.points.clone(), s)))
                .collect(),
        )
    }

    /// O nome do mapa.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// De onde o mapa vem (`fonte`).
    pub fn source(&self) -> &str {
        &self.source
    }

    /// A licença (`licenca`).
    pub fn license(&self) -> &str {
        &self.license
    }

    /// A largura (x), em cm.
    pub fn width(&self) -> i32 {
        self.width
    }

    /// A altura no chão (y), em cm.
    pub fn height(&self) -> i32 {
        self.height
    }

    /// As regiões, na ordem do arquivo.
    pub fn regions(&self) -> &[Region] {
        &self.regions
    }

    /// Os polígonos de terreno difícil, como `check_path` e o Tick pedem (CB8).
    pub fn difficult(&self) -> Vec<Vec<Point>> {
        self.regions
            .iter()
            .filter(|r| r.kind == RegionKind::Difficult)
            .map(|r| r.points.clone())
            .collect()
    }

    /// Os muros, na ordem do arquivo, com as aberturas (a porta e a janela) onde estão. A lista não diz o que
    /// barra: o muro comum barra o caminho, e a abertura depende do estado (`path_walls_with`).
    pub fn walls(&self) -> &[Wall] {
        &self.walls
    }

    /// Se cada muro tapa a visão, na ordem de `walls`: nas aberturas, no estado inicial.
    pub fn hides(&self) -> &[bool] {
        &self.hides
    }

    /// As aberturas (versão 4), na ordem do arquivo; cada uma diz o muro de `walls` que ela é.
    pub fn openings(&self) -> &[Opening] {
        &self.openings
    }

    /// O mapa com a porta secreta do muro `wall` revelada: a mesma porta, no mesmo estado inicial, sem o
    /// `secreta`. Depois disso, a versão dos jogadores (`for_players`) mostra essa porta. O índice que não é de
    /// uma porta secreta devolve o mesmo mapa.
    #[must_use]
    pub fn reveal(&self, wall: usize) -> Map {
        let mut m = self.clone();
        if let Some(o) = m.openings.iter_mut().find(|o| o.wall == wall) {
            o.secret = false;
        }
        m
    }

    /// As beiras de plataforma, como muros de espessura 0.
    pub fn edges(&self) -> &[Wall] {
        &self.edges
    }

    /// O que barra e o que tapa em cada muro, nos estados dados (CB12). `states` traz pares (índice do muro em
    /// `walls`, estado) das aberturas que a mesa mudou; o resto vale o estado inicial. Índice que não é de uma
    /// abertura não conta, e o último par de um índice vale.
    fn effects(&self, states: &[(usize, DoorState)]) -> Vec<(bool, bool)> {
        let mut effects: Vec<(bool, bool)> = self.hides.iter().map(|&h| (true, h)).collect();
        for o in &self.openings {
            if let Some(e) = effects.get_mut(o.wall) {
                *e = o.effect(o.initial);
            }
        }
        for &(i, state) in states {
            if let Ok(k) = self.openings.binary_search_by_key(&i, |o| o.wall)
                && let (Some(o), Some(e)) = (self.openings.get(k), effects.get_mut(i))
            {
                *e = o.effect(state);
            }
        }
        effects
    }

    /// O que barra o caminho (CB8): os muros, as beiras e a borda do mapa (quatro muros de espessura 0), com as
    /// aberturas nos estados iniciais.
    pub fn path_walls(&self) -> Vec<Wall> {
        self.path_walls_with(&[])
    }

    /// Como `path_walls`, com os estados das portas dados por quem chama (CB12): `states` são pares (índice do
    /// muro em `walls`, estado). Porta fechada barra, porta aberta não barra nada, e a janela barra aberta ou
    /// fechada. Os muros que barram saem na ordem do arquivo, e o que o `Blocker::Wall` diz é o índice nesta
    /// lista, que muda com as portas abertas. Sem aberturas, dá o mesmo que `path_walls`.
    pub fn path_walls_with(&self, states: &[(usize, DoorState)]) -> Vec<Wall> {
        let mut out: Vec<Wall> = self
            .walls
            .iter()
            .zip(self.effects(states))
            .filter(|&(_, (blocks, _))| blocks)
            .map(|(w, _)| *w)
            .collect();
        out.extend_from_slice(&self.edges);
        let (w, h) = (self.width, self.height);
        let corners = [(0, 0), (w, 0), (w, h), (0, h)];
        for i in 0..4 {
            let ((ax, ay), (bx, by)) = (corners[i], corners[(i + 1) % 4]);
            if let (Ok(a), Ok(b)) = (Point::new(ax, ay), Point::new(bx, by))
                && let Ok(wall) = Wall::new(a, b, 0)
            {
                out.push(wall);
            }
        }
        out
    }

    /// A visão do mapa (CB3 e CB7): só os muros que tapam, com as aberturas nos estados iniciais. Beira e borda
    /// não tapam. A leitura já conferiu o teto da grade (`sight::MAX_CELL_IDS`).
    pub fn sight(&self) -> Sight {
        self.sight_with(&[])
    }

    /// Como `sight`, com os estados das portas dados por quem chama (CB12): a porta fechada tapa, a aberta e a
    /// janela não. O teto da grade vale para todas as portas fechadas, o pior caso, e a leitura já o conferiu.
    pub fn sight_with(&self, states: &[(usize, DoorState)]) -> Sight {
        let hides: Vec<bool> = self.effects(states).iter().map(|&(_, h)| h).collect();
        Sight::new(&hiding(&self.walls, &hides))
    }
}

#[cfg(test)]
mod tests {
    use super::{Json, MapError, parse};

    #[test]
    fn the_reader_takes_plain_json() {
        assert_eq!(
            parse(" [1, -2, 0, true, false, null] "),
            Ok(Json::List(vec![
                Json::Int(1),
                Json::Int(-2),
                Json::Int(0),
                Json::Bool(true),
                Json::Bool(false),
                Json::Null,
            ]))
        );
        assert_eq!(
            parse(r#""a\"b\\c\/d\n\u00e7\ud83d\ude00é""#),
            Ok(Json::Str("a\"b\\c/d\nç😀é".to_string()))
        );
        assert_eq!(parse("{}"), Ok(Json::Object(Vec::new())));
        assert_eq!(parse("[]"), Ok(Json::List(Vec::new())));
    }

    #[test]
    fn the_reader_refuses_what_is_not_json() {
        for bad in [
            "",
            "[",
            "[1,]",
            "{\"a\":1,}",
            "01",
            "-",
            "--1",
            "+1",
            "[1 2]",
            "{\"a\" 1}",
            "{a:1}",
            "'a'",
            "\"\\x\"",
            "\"\\ud83d\"",
            "\"\\ude00\"",
            "\"\\ud83d\\ud83d\"",
            "\"\\u12g4\"",
            "\"a\u{1}\"",
            "tru",
            "nul",
            "1 2",
            "[1] x",
            "[1]\u{feff}",
            "\u{feff}\u{feff}1",
            "\u{feff}",
        ] {
            assert!(
                matches!(parse(bad), Err(MapError::Syntax { .. })),
                "{bad:?}"
            );
        }
        assert_eq!(parse("1.5"), Err(MapError::NotInteger));
        assert_eq!(parse("1e3"), Err(MapError::NotInteger));
        assert_eq!(parse("-0.0"), Err(MapError::NotInteger));
        assert_eq!(parse("9223372036854775808"), Err(MapError::OutOfRange));
        assert_eq!(parse("-9223372036854775808"), Ok(Json::Int(i64::MIN)));
        assert_eq!(parse("{\"a\":1,\"a\":2}"), Err(MapError::DuplicateField));
        assert_eq!(parse("\u{feff}[1]"), Ok(Json::List(vec![Json::Int(1)])));
    }

    #[test]
    fn the_reader_stops_deep_nesting() {
        let ok = format!("{}{}", "[".repeat(16), "]".repeat(16));
        assert!(parse(&ok).is_ok());
        let deep = format!("{}{}", "[".repeat(17), "]".repeat(17));
        assert_eq!(parse(&deep), Err(MapError::TooDeep));
        let very = "[".repeat(100_000);
        assert_eq!(parse(&very), Err(MapError::TooDeep));
    }

    #[test]
    fn the_reader_stops_huge_input() {
        let big = format!("\"{}\"", "a".repeat(super::MAX_BYTES));
        assert_eq!(parse(&big), Err(MapError::TooLarge));
    }
}
