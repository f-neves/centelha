//! O mapa (ADR 0015, item 8): a leitura do `mapa.json`, versões 1 a 7.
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
//! A **versão 5** (28/12/2026) acrescenta o feitio da abertura, todo opcional: `"material"` (`leve`, `tabuas`,
//! `reforcada`, `carvalho`, `metal` ou `vidro`), `"absorcao"` e `"vida"` próprias, as duas juntas, `"trancada": bool`,
//! só na fechada, e `"chave": bool`. Sem eles, a porta é de tábuas e a janela de vidro, destrancadas e sem chave. É do
//! Mestre: a versão dos jogadores não traz nenhum e não passa da 4.
//!
//! A **versão 6** (29/12/2026) acrescenta a lista opcional `objetos` ([`Object`]): `"tipo"` (`cadeira`, `mesa`,
//! `mesa-de-carvalho`, `caixote`, `bau-com-ferragens`, `barril`, `estante` ou `estatua`), `"pontos"` (o contorno convexo,
//! de 3 a 8 vértices) e `"altura"`, e, para sair do que é do tipo, `"peso"`, e `"absorcao"` e `"vida"`, as duas juntas. A
//! versão dos jogadores não traz objeto nenhum e não passa da 4.
//!
//! A **versão 7** (ADR 0024) acrescenta o teto da região de piso: `"teto": z`, em cm absolutos, acima do piso dela em todo
//! ponto (sem `altura` nem `rampa`, o piso dela conta como 0). Onde duas regiões com teto se sobrepõem, vale a última. Ele é só
//! apoio de quem anda no teto: não tapa a visão nem barra ninguém. É público, e o mapa dos jogadores que o traz é da 7.
//!
//! A leitura é estrita: campo desconhecido, campo faltando, campo repetido, tipo errado, número com fração ou
//! expoente, número fora da faixa, versão fora de 1 a 7, texto vazio, muro ou beira de comprimento zero e
//! polígono degenerado dão `GridError::Map`, sem arredondar nem saturar. Os tetos, para nenhum mapa aceito
//! custar memória ou tempo demais: 4 MiB de texto, 16 níveis de aninhamento, 16 chaves por objeto, 1.024
//! vértices por região, 100 mil muros mais beiras, e os muros que tapam cobrindo até `sight::MAX_CELL_IDS`
//! células da grade da visão. Um BOM no começo do texto é pulado. O leitor de JSON é próprio, sem dependência:
//! só aceita inteiros, que é tudo o que o mapa usa.

mod object;
mod opening;
mod parts;
mod players;
mod pose;
mod write;

use std::borrow::Cow;
use std::fmt;

pub use object::{
    MAX_OBJECTS, MAX_OUTLINE, OBJECT_HEIGHT_MAX, OBJECT_SPAN_MAX, OBJECT_WEIGHT_MAX, Object,
    ObjectKind, POSE_SPAN_MAX,
};
pub(crate) use object::{center, covers, is_shape, sides, stand};
pub use opening::{
    DOOR_NUMBER_MAX, DoorMake, DoorState, Material, Opener, Opening, OpeningKind, Toughness,
};
pub use parts::{OpeningPart, Parts, RegionPart, WallPart};
pub use pose::Pose;

use crate::GridError;
use crate::geometry::{COORD_MAX, Point, segments_cross};
use crate::ground::{Ground, GroundLevel, Slope};
use crate::json::{Json, JsonError};
use crate::known::KnownFloor;
use crate::path::Wall;
use crate::sight::Sight;

/// O maior `mapa.json` aceito, em bytes.
pub const MAX_BYTES: usize = 4 * 1024 * 1024;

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
pub const VERSION: i64 = 7;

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
    /// Uma chave que o formato não tem, no objeto dado (`mapa`, `regiao`, `muro`, `beira` ou `objeto`).
    UnknownField(&'static str),
    /// Falta a chave obrigatória dada.
    MissingField(&'static str),
    /// O valor não é do tipo que o campo pede.
    WrongType,
    /// `version` fora de 1 a 7.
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
    /// Região com o `teto` no piso dela, ou abaixo (versão 7).
    LowCeiling,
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
    /// O contorno de um objeto tem menos de 3 vértices ou não é convexo (versão 6).
    ObjectOutline,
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
            Self::LowCeiling => f.write_str("região com o teto no piso dela, ou abaixo"),
            Self::BadValue(key) => write!(f, "valor desconhecido no campo {key}"),
            Self::OpeningField(key) => write!(f, "o campo {key} não cabe nesse muro"),
            Self::SecretOpening => f.write_str("só a porta fechada pode ser secreta"),
            Self::TooManyOpenings => f.write_str("aberturas demais (o teto é 200 muros com tipo)"),
            Self::SecretInSeeThroughWall { wall } => write!(
                f,
                "a porta secreta do muro {wall} continua um muro com tapa: false, e se veria na versão dos jogadores"
            ),
            Self::ObjectOutline => f.write_str("contorno de objeto que não é convexo"),
            Self::EdgeField(key) => write!(f, "a beira não tem o campo {key}"),
        }
    }
}

impl From<JsonError> for MapError {
    fn from(e: JsonError) -> Self {
        match e {
            JsonError::Syntax { at } => Self::Syntax { at },
            JsonError::TooLarge => Self::TooLarge,
            JsonError::TooDeep => Self::TooDeep,
            JsonError::NotInteger => Self::NotInteger,
            JsonError::DuplicateField => Self::DuplicateField,
            JsonError::TooManyFields => Self::TooManyFields,
            JsonError::OutOfRange => Self::OutOfRange,
        }
    }
}

/// Lê o texto inteiro como um valor só de JSON, com o teto do mapa.
fn parse(text: &str) -> Result<Json, MapError> {
    Ok(crate::json::parse(text, MAX_BYTES)?)
}

impl From<MapError> for GridError {
    fn from(e: MapError) -> Self {
        Self::Map(e)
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
    ceiling: Option<i32>,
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

    /// A altura do teto (versão 7), em cm absolutos. `None` na região sem teto.
    pub fn ceiling(&self) -> Option<i32> {
        self.ceiling
    }

    /// O teto como um nível liso.
    fn ceiling_level(&self) -> Option<GroundLevel> {
        let z = self.ceiling?;
        Some(GroundLevel::new(self.points.clone(), Slope::Flat(z)))
    }
}

/// O chão e os tetos de um mapa.
pub(crate) struct Room {
    /// O chão.
    pub(crate) ground: Ground,
    /// Os tetos, do último ao primeiro.
    over: Vec<(GroundLevel, i32)>,
}

impl Room {
    /// O mesmo que [`Map::ceiling_at`].
    pub(crate) fn ceiling_at(&self, p: Point) -> Option<i32> {
        let over = self.over.iter().find(|(level, _)| level.contains(p));
        over.map(|o| o.1)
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
    objects: Vec<Object>,
    /// Os objetos em jogo, quando já viraram muros e escombros ([`Map::with_furniture`]).
    furnished: Option<Furniture>,
    /// As células que o grupo já viu, no mapa que só tem o chão delas ([`Map::with_floor`]).
    seen: Option<KnownFloor>,
}

/// O que os objetos em jogo acrescentaram ao mapa ([`Map::with_furniture`]).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Furniture {
    /// Quantos muros eram do arquivo.
    walls: usize,
    /// Quantas regiões eram do arquivo.
    regions: usize,
    /// O contorno de cada objeto inteiro: por dentro ele é cheio, e ninguém cabe ali.
    solid: Vec<Vec<Point>>,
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

/// O teto da região (versão 7), acima do piso dela em todo ponto. O piso dela é mais alto num dos vértices: a rampa só cresce ao
/// longo do eixo.
fn ceiling(
    g: &Fields<'_>,
    points: &[Point],
    slope: Option<Slope>,
) -> Result<Option<i32>, MapError> {
    if !g.0.iter().any(|(key, _)| key == "teto") {
        return Ok(None);
    }
    let z = g.int("teto", Z_RANGE.0, Z_RANGE.1)?;
    let floor = GroundLevel::new(points.to_vec(), slope.unwrap_or(Slope::Flat(0)));
    if points.iter().any(|&p| floor.floor_at(p) >= z) {
        return Err(MapError::LowCeiling);
    }
    Ok(Some(z))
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
        // sem `tipo`, nenhum campo de abertura (só da versão 4 em diante eles
        // passam da lista de chaves)
        return match [
            "estado",
            "secreta",
            "quem_abre",
            "material",
            "absorcao",
            "vida",
            "trancada",
            "chave",
        ]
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
        make: make(g, kind, initial)?,
    }))
}

/// O feitio da abertura (versão 5): o que falta é o de costume.
fn make(g: &Fields<'_>, kind: OpeningKind, initial: DoorState) -> Result<DoorMake, MapError> {
    let has = |k: &str| g.0.iter().any(|(key, _)| key == k);
    let mut make = DoorMake::usual(kind);
    if has("material") {
        let i = g.word("material", &Material::WORDS)?;
        make.material = Material::from_index(i).ok_or(MapError::BadValue("material"))?;
    }
    if has("absorcao") || has("vida") {
        let max = i32::try_from(DOOR_NUMBER_MAX).unwrap_or(i32::MAX);
        let number = |key, lo| {
            let n = g.int(key, lo, max)?;
            u32::try_from(n).map_err(|_| MapError::OutOfRange)
        };
        make.own = Some(Toughness {
            absorption: number("absorcao", 0)?,
            life: number("vida", 1)?,
        });
    }
    if has("trancada") {
        make.locked = g.flag("trancada")?;
    }
    if has("chave") {
        make.key = g.flag("chave")?;
    }
    if make.locked && initial == DoorState::Open {
        return Err(MapError::OpeningField("trancada"));
    }
    Ok(make)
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
        // os objetos só existem da versão 6 em diante
        let keys = [
            "version", "nome", "fonte", "licenca", "largura", "altura", "regioes", "muros",
            "beiras", "objetos",
        ];
        let known = if version >= 6 { 10 } else { 9 };
        let f = Fields::of(v, "mapa", keys.get(..known).unwrap_or(&keys))?;
        let name = f.text("nome")?;
        let source = f.text("fonte")?;
        let license = f.text("licenca")?;
        let width = f.int("largura", 1, COORD_MAX)?;
        let height = f.int("altura", 1, COORD_MAX)?;
        let mut regions = Vec::new();
        for r in f.list("regioes", MAX_SEGMENTS)? {
            // a altura do piso só existe na versão 2, o teto na 7, e os dois só no piso
            let floor = matches!(r, Json::Object(o)
                if o.iter().any(|(k, v)| k == "tipo" && *v == Json::Str("piso".to_owned())));
            let keys: &[&str] = match version {
                7.. if floor => &["tipo", "pontos", "altura", "rampa", "teto"],
                2.. if floor => &["tipo", "pontos", "altura", "rampa"],
                _ => &["tipo", "pontos"],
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
            let ceiling = ceiling(&g, &points, slope)?;
            regions.push(Region {
                kind,
                points,
                slope,
                ceiling,
            });
        }
        // os tetos têm os mesmos limites dos pisos com altura, contados à parte
        let fits = |has: fn(&Region) -> bool| {
            let levels = regions.iter().filter(|r| has(r));
            levels.clone().count() <= MAX_LEVELS
                && levels.map(|r| r.points.len()).sum::<usize>() <= MAX_LEVEL_VERTICES
        };
        if !fits(|r| r.slope.is_some()) || !fits(|r| r.ceiling.is_some()) {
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
        // a base e o topo do muro só existem na versão 3, as aberturas na 4, e o feitio delas na 5
        let wall_keys: &[&str] = match version {
            5.. => &[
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
                "material",
                "absorcao",
                "vida",
                "trancada",
                "chave",
            ],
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
        let mut objects = Vec::new();
        if f.0.iter().any(|(k, _)| k == "objetos") {
            for o in f.list("objetos", MAX_OBJECTS)? {
                objects.push(Object::read(o, width, height)?);
            }
        }
        // a grade da visão tem teto de memória: os muros que tapam não podem pedir mais que ele, e a porta
        // conta como se estivesse fechada (o pior caso, que a mesa pode pedir)
        let mut worst = hides.clone();
        for o in &openings {
            if let Some(h) = worst.get_mut(o.wall()) {
                *h |= o.kind() == OpeningKind::Door;
            }
        }
        // e os objetos também tapam; a altura não muda a conta
        let mut hidden = hiding(&walls, &worst);
        hidden.extend(
            objects
                .iter()
                .flat_map(|o| o.sides(&Ground::new(Vec::new()))),
        );
        if crate::sight::cell_ids(&hidden) > crate::sight::MAX_CELL_IDS {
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
            objects,
            furnished: None,
            seen: None,
        })
    }

    /// A versão do arquivo lido (de 1 a 7).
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
        .with_seen(self.seen.clone())
    }

    /// A altura do teto sobre o ponto, borda incluída (versão 7): a da última região com teto que o contém.
    pub fn ceiling_at(&self, p: Point) -> Option<i32> {
        let over = |r: &Region| r.ceiling_level().is_some_and(|l| l.contains(p));
        let over = self.regions.iter().rev().find(|r| over(r));
        over.and_then(Region::ceiling)
    }

    /// O chão e os tetos prontos, para quem pergunta muitas vezes.
    pub(crate) fn room(&self) -> Room {
        let over = |r: &Region| Some((r.ceiling_level()?, r.ceiling?));
        Room {
            ground: self.ground(),
            over: self.regions.iter().rev().filter_map(over).collect(),
        }
    }

    /// Se alguma região tem teto.
    pub(crate) fn has_ceiling(&self) -> bool {
        self.regions.iter().any(|r| r.ceiling.is_some())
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

    /// Os objetos como o arquivo os põe (versão 6), na ordem dele.
    pub fn objects(&self) -> &[Object] {
        &self.objects
    }

    /// Se os objetos já estão no lugar: quem os põe não os põe de novo.
    pub(crate) fn is_furnished(&self) -> bool {
        self.furnished.is_some()
    }

    /// Este mapa sem os objetos postos por [`Map::with_furniture`].
    pub(crate) fn bare(&self) -> Cow<'_, Self> {
        let Some(&Furniture { walls, regions, .. }) = self.furnished.as_ref() else {
            return Cow::Borrowed(self);
        };
        let mut m = self.clone();
        m.furnished = None;
        m.walls.truncate(walls);
        m.hides.truncate(walls);
        m.regions.truncate(regions);
        Cow::Owned(m)
    }

    /// Se o ponto está dentro de um dos objetos postos por [`Map::with_furniture`]. Os lados só barram quem os toca, e no
    /// meio de um objeto grande não se toca nenhum.
    pub(crate) fn is_solid(&self, at: Point) -> bool {
        self.solids().any(|outline| covers(outline, at))
    }

    /// Os contornos dos objetos inteiros postos por [`Map::with_furniture`].
    pub(crate) fn solids(&self) -> impl Iterator<Item = &[Point]> {
        let solid = self.furnished.iter().flat_map(|f| &f.solid);
        solid.map(Vec::as_slice)
    }

    /// Este mapa com os lados dos objetos em jogo, cada um com se tapa, os escombros deles e o contorno dos inteiros.
    pub(crate) fn with_furniture(
        &self,
        sides: Vec<(Wall, bool)>,
        rubble: Vec<Vec<Point>>,
        solid: Vec<Vec<Point>>,
    ) -> Self {
        let mut m = self.clone();
        m.furnished = Some(Furniture {
            walls: m.walls.len(),
            regions: m.regions.len(),
            solid,
        });
        for (wall, hides) in sides {
            m.walls.push(wall);
            m.hides.push(hides);
        }
        m.regions.extend(rubble.into_iter().map(|points| Region {
            kind: RegionKind::Difficult,
            points,
            slope: None,
            ceiling: None,
        }));
        m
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
        self.path_walls_as(states, &|_| false)
    }

    /// Como `path_walls_with`, com o muro de índice aceito por `whole` de altura cheia: a abertura que barra o enxame de
    /// qualquer altura.
    fn path_walls_as(
        &self,
        states: &[(usize, DoorState)],
        whole: &dyn Fn(usize) -> bool,
    ) -> Vec<Wall> {
        let mut out: Vec<Wall> = self
            .walls
            .iter()
            .zip(self.effects(states))
            .enumerate()
            .filter(|&(_, (_, (blocks, _)))| blocks)
            .map(|(i, (w, _))| {
                let (base, top) = if whole(i) {
                    (i32::MIN, i32::MAX)
                } else {
                    (w.base, w.top)
                };
                Wall { base, top, ..*w }
            })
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

    /// Os de [`Map::path_walls_as`], com as portas que barram marcadas: a peça que está sobre a linha de uma sai dela.
    pub(crate) fn walls_with_doors(
        &self,
        states: &[(usize, DoorState)],
        whole: &dyn Fn(usize) -> bool,
    ) -> Vec<Wall> {
        let mut doors = vec![false; self.walls.len()];
        for o in self.openings.iter().filter(|o| o.kind == OpeningKind::Door) {
            if let Some(d) = doors.get_mut(o.wall) {
                *d = true;
            }
        }
        let mut out = self.path_walls_as(states, whole);
        let blocks = self.effects(states).into_iter().zip(doors);
        let doors = blocks.filter(|((blocks, _), _)| *blocks).map(|(_, d)| d);
        for (w, door) in out.iter_mut().zip(doors) {
            w.door = door;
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
