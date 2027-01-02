//! O compilado do mapa em binário (ADR 0016): o que o editor calcula com ponto flutuante e o motor só lê (as
//! regiões limpas de cada camada, a área andável de cada classe de raio e os triângulos dela).
//!
//! Dois arquivos no mesmo formato, um por público ([`Audience`]): o do Mestre, feito do [`Map`], e o dos
//! jogadores, feito só do [`Map::for_players`]. Nenhum diz se o outro é diferente dele.
//!
//! O formato (versões 2 e 3):
//! - `CGM` em ASCII e a versão num byte;
//! - o XXH64 do texto de origem em `u64` little-endian (o `to_json` no do Mestre, o `players_json` no dos
//!   jogadores), o único campo de largura fixa;
//! - a largura e a altura do mapa, e um byte de sinais, reservado em 0;
//! - os pisos, o terreno difícil e, só na 3, os tetos (a altura de cada um é a da região de origem); e as classes de raio.
//!
//! A 3 só se grava com teto (ADR 0024): o mapa sem teto dá os bytes da 2, e a leitura recusa a 3 sem nenhum.
//!
//! Todo número depois do cabeçalho é LEB128 (7 bits por byte, o menos significativo primeiro), na escrita mais
//! curta; os com sinal vão em zigue-zague. Cada lista leva a contagem na frente. Cada contorno grava cada ponto
//! como diferença do anterior (o primeiro, de `(0, 0)`), e os índices dos triângulos, a diferença para o índice
//! anterior. A leitura é estrita: qualquer desvio recusa o arquivo inteiro ([`CompiledError`]).
//!
//! A leitura não reserva memória pela contagem lida: as listas crescem com o que de fato se lê, cada contagem
//! cabe no menor tamanho que os itens dela ocupam no que resta do arquivo, e as ordens (regiões e raios), o raio
//! de pelo menos 1, o polígono com contorno, o contorno de 3 pontos e os índices de três em três são conferidos
//! enquanto se lê. O arquivo hostil de 4 MiB é recusado cedo, sem ocupar centenas de MiB.

use std::fmt;

use crate::codec::{CodecError, Reader, Writer};
use crate::hash::hash_bytes;
use crate::map::{MAX_BYTES, Map};

/// A marca do começo do arquivo.
const MAGIC: &[u8; 3] = b"CGM";

/// A última versão do formato, a de quem tem teto.
pub const VERSION: u8 = 3;

/// A versão de quem não tem teto. A 1 foi a da sonda S4 e é recusada.
const PLAIN_VERSION: u8 = 2;

/// Um ponto do compilado, em cm.
pub type Vertex = [i32; 2];

/// Um polígono: o primeiro contorno é a borda de fora, os outros são os buracos.
pub type Polygon = Vec<Vec<Vertex>>;

/// Para quem é o compilado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    /// O do Mestre (e da função que decide): feito do mapa inteiro.
    Master,
    /// O dos jogadores: feito só do [`Map::for_players`].
    Players,
}

/// Uma região de uma camada (piso ou terreno difícil), já limpa e unida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    /// O índice da região de origem no mapa.
    pub region: u32,
    /// Os polígonos dela.
    pub polygons: Vec<Polygon>,
}

/// A área andável de uma classe de raio e os triângulos dela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadiusClass {
    /// O raio, em cm.
    pub radius: i32,
    /// A área andável por uma peça desse raio.
    pub walkable: Vec<Polygon>,
    /// Os pontos dos triângulos.
    pub points: Vec<Vertex>,
    /// Os triângulos, três índices em `points` cada.
    pub triangles: Vec<u32>,
}

/// O compilado de um mapa para um público.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compiled {
    /// O XXH64 do texto de origem ([`Compiled::origin_of`]).
    pub origin: u64,
    /// A largura do mapa, em cm.
    pub width: i32,
    /// A altura do mapa, em cm.
    pub height: i32,
    /// Os pisos, pela região de origem, crescente.
    pub floors: Vec<Layer>,
    /// O terreno difícil, pela região de origem, crescente.
    pub difficult: Vec<Layer>,
    /// Os tetos, pela região de origem, crescente.
    pub ceilings: Vec<Layer>,
    /// As classes de raio, pelo raio, crescente.
    pub classes: Vec<RadiusClass>,
}

/// Por que o compilado foi recusado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompiledError {
    /// Maior que 4 MiB.
    TooBig,
    /// Não começa com `CGM`.
    Magic,
    /// Outra versão do formato.
    Version(u8),
    /// Byte de sinais diferente de 0.
    Flags(u8),
    /// Acabou no meio.
    Truncated,
    /// Número que não cabe no campo.
    Overflow,
    /// LEB128 com byte sobrando.
    NotMinimal,
    /// Contagem maior que os bytes que restam.
    Count,
    /// Sobrou algo no fim.
    Trailing,
    /// Largura ou altura menor que 1.
    Size,
    /// Contorno com menos de 3 pontos.
    ShortContour,
    /// Polígono sem nenhum contorno (a forma tem ao menos a borda de fora).
    EmptyPolygon,
    /// Ponto fora do retângulo do mapa.
    OutOfBounds,
    /// Região de origem repetida ou fora de ordem.
    RegionOrder,
    /// Região de origem além das regiões do mapa, ou o teto de uma região sem teto.
    UnknownRegion,
    /// A versão 3 sem nenhum teto.
    NoCeiling,
    /// Raio menor que 1, repetido ou fora de ordem.
    RadiusOrder,
    /// Número de índices que não é múltiplo de 3.
    TriangleCount,
    /// Índice além dos pontos da classe.
    TriangleIndex,
    /// O texto de origem não é o do mapa com que se lê.
    Origin,
}

impl fmt::Display for CompiledError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooBig => write!(f, "o compilado passa de {MAX_BYTES} bytes"),
            Self::Magic => f.write_str("o arquivo não começa com CGM"),
            Self::Version(v) => write!(
                f,
                "o compilado é da versão {v}, e este lê a {PLAIN_VERSION} e a {VERSION}"
            ),
            Self::Flags(v) => write!(f, "o byte de sinais vale {v}, e devia ser 0"),
            Self::Truncated => f.write_str("o compilado acaba no meio"),
            Self::Overflow => f.write_str("um número do compilado não cabe no campo"),
            Self::NotMinimal => f.write_str("um número do compilado tem byte sobrando"),
            Self::Count => f.write_str("uma contagem do compilado passa dos bytes que restam"),
            Self::Trailing => f.write_str("sobram bytes no fim do compilado"),
            Self::Size => f.write_str("a largura e a altura do compilado têm de ser ao menos 1"),
            Self::ShortContour => f.write_str("um contorno do compilado tem menos de 3 pontos"),
            Self::EmptyPolygon => f.write_str("um polígono do compilado não tem contorno"),
            Self::OutOfBounds => f.write_str("um ponto do compilado cai fora do mapa"),
            Self::RegionOrder => {
                f.write_str("as regiões do compilado estão repetidas ou fora de ordem")
            }
            Self::UnknownRegion => f.write_str("o compilado cita uma região que o mapa não tem"),
            Self::NoCeiling => f.write_str("o compilado da versão 3 não tem teto nenhum"),
            Self::RadiusOrder => {
                f.write_str("os raios do compilado estão repetidos, fora de ordem ou abaixo de 1")
            }
            Self::TriangleCount => f.write_str("os índices dos triângulos não vêm de três em três"),
            Self::TriangleIndex => {
                f.write_str("um triângulo do compilado aponta para um ponto que não existe")
            }
            Self::Origin => f.write_str("o compilado é de outro mapa (ou de outro público)"),
        }
    }
}

impl std::error::Error for CompiledError {}

impl From<CodecError> for CompiledError {
    fn from(e: CodecError) -> Self {
        match e {
            CodecError::Truncated => Self::Truncated,
            CodecError::Overflow => Self::Overflow,
            CodecError::NotMinimal => Self::NotMinimal,
            CodecError::Count => Self::Count,
        }
    }
}

fn write_points(w: &mut Writer, c: &[Vertex]) {
    w.len(c.len());
    let mut prev = [0_i64; 2];
    for &[x, y] in c {
        let (x, y) = (i64::from(x), i64::from(y));
        w.i(x - prev[0]);
        w.i(y - prev[1]);
        prev = [x, y];
    }
}

fn write_polygons(w: &mut Writer, polygons: &[Polygon]) {
    w.len(polygons.len());
    for p in polygons {
        w.len(p.len());
        for c in p {
            write_points(w, c);
        }
    }
}

fn write_layers(w: &mut Writer, layers: &[Layer]) {
    w.len(layers.len());
    for l in layers {
        w.u(u64::from(l.region));
        write_polygons(w, &l.polygons);
    }
}

/// O menor tamanho no arquivo de um ponto (x e y, um byte cada), de um contorno (a contagem e 3 pontos), de um
/// polígono (a contagem e um contorno), de uma camada (a região e a contagem) e de uma classe (o raio e três
/// contagens). A contagem lida tem de caber no que resta por esses mínimos.
const POINT_MIN: usize = 2;
const CONTOUR_MIN: usize = 1 + 3 * POINT_MIN;
const POLYGON_MIN: usize = 1 + CONTOUR_MIN;
const LAYER_MIN: usize = 2;
const CLASS_MIN: usize = 4;

fn read_size(r: &mut Reader<'_>) -> Result<i32, CompiledError> {
    i32::try_from(r.u()?).map_err(|_| CompiledError::Overflow)
}

/// `n` pontos, em diferenças do anterior. A lista cresce com o que se lê (nada reservado pela contagem).
fn read_vertices(r: &mut Reader<'_>, n: usize) -> Result<Vec<Vertex>, CompiledError> {
    let mut out = Vec::new();
    let mut prev = [0_i64; 2];
    for _ in 0..n {
        let x = prev[0].checked_add(r.i()?).ok_or(CompiledError::Overflow)?;
        let y = prev[1].checked_add(r.i()?).ok_or(CompiledError::Overflow)?;
        prev = [x, y];
        out.push([
            i32::try_from(x).map_err(|_| CompiledError::Overflow)?,
            i32::try_from(y).map_err(|_| CompiledError::Overflow)?,
        ]);
    }
    Ok(out)
}

/// Os polígonos: cada um com ao menos um contorno, e cada contorno com ao menos 3 pontos.
fn read_polygons(r: &mut Reader<'_>) -> Result<Vec<Polygon>, CompiledError> {
    let n = r.len(POLYGON_MIN)?;
    let mut out = Vec::new();
    for _ in 0..n {
        let m = r.len(CONTOUR_MIN)?;
        if m == 0 {
            return Err(CompiledError::EmptyPolygon);
        }
        let mut p = Vec::new();
        for _ in 0..m {
            let k = r.len(POINT_MIN)?;
            if k < 3 {
                return Err(CompiledError::ShortContour);
            }
            p.push(read_vertices(r, k)?);
        }
        out.push(p);
    }
    Ok(out)
}

/// As camadas, com as regiões em ordem estrita conferida enquanto se lê.
fn read_layers(r: &mut Reader<'_>) -> Result<Vec<Layer>, CompiledError> {
    let n = r.len(LAYER_MIN)?;
    let mut out: Vec<Layer> = Vec::new();
    for _ in 0..n {
        let region = r.u32()?;
        if out.last().is_some_and(|l| l.region >= region) {
            return Err(CompiledError::RegionOrder);
        }
        let polygons = read_polygons(r)?;
        out.push(Layer { region, polygons });
    }
    Ok(out)
}

impl Compiled {
    /// O XXH64 do texto de origem do compilado de `map` para o público: o `to_json` do mapa para o Mestre, o
    /// `players_json` para os jogadores.
    pub fn origin_of(map: &Map, audience: Audience) -> u64 {
        match audience {
            Audience::Master => hash_bytes(map.to_json().as_bytes()),
            Audience::Players => hash_bytes(map.players_json().as_bytes()),
        }
    }

    /// O que a leitura confere fora dos bytes: contornos, limites do mapa, ordens e triângulos.
    fn check(&self) -> Result<(), CompiledError> {
        if self.width < 1 || self.height < 1 {
            return Err(CompiledError::Size);
        }
        let inside =
            |&[x, y]: &Vertex| (0..=self.width).contains(&x) && (0..=self.height).contains(&y);
        let polygons_ok = |polygons: &[Polygon]| -> Result<(), CompiledError> {
            if polygons.iter().any(Vec::is_empty) {
                return Err(CompiledError::EmptyPolygon);
            }
            for c in polygons.iter().flatten() {
                if c.len() < 3 {
                    return Err(CompiledError::ShortContour);
                }
                if !c.iter().all(inside) {
                    return Err(CompiledError::OutOfBounds);
                }
            }
            Ok(())
        };
        for layers in [&self.floors, &self.difficult, &self.ceilings] {
            if layers
                .windows(2)
                .any(|w| matches!(w, [a, b] if a.region >= b.region))
            {
                return Err(CompiledError::RegionOrder);
            }
            for l in layers {
                polygons_ok(&l.polygons)?;
            }
        }
        if self.classes.first().is_some_and(|c| c.radius < 1)
            || self
                .classes
                .windows(2)
                .any(|w| matches!(w, [a, b] if a.radius >= b.radius))
        {
            return Err(CompiledError::RadiusOrder);
        }
        for c in &self.classes {
            polygons_ok(&c.walkable)?;
            if !c.points.iter().all(inside) {
                return Err(CompiledError::OutOfBounds);
            }
            if c.triangles.len() % 3 != 0 {
                return Err(CompiledError::TriangleCount);
            }
            if c.triangles
                .iter()
                .any(|&t| usize::try_from(t).map_or(true, |t| t >= c.points.len()))
            {
                return Err(CompiledError::TriangleIndex);
            }
        }
        Ok(())
    }

    /// O arquivo. Recusa o valor que a leitura recusaria (fora de ordem, fora do mapa, triângulo quebrado, ou
    /// maior que 4 MiB): o escritor nunca grava o que não se lê de volta.
    pub fn encode(&self) -> Result<Vec<u8>, CompiledError> {
        self.check()?;
        let mut w = Writer(Vec::new());
        w.0.extend_from_slice(MAGIC);
        let plain = self.ceilings.is_empty();
        w.0.push(if plain { PLAIN_VERSION } else { VERSION });
        w.0.extend_from_slice(&self.origin.to_le_bytes());
        w.u(u64::try_from(self.width).unwrap_or(0));
        w.u(u64::try_from(self.height).unwrap_or(0));
        w.0.push(0);
        write_layers(&mut w, &self.floors);
        write_layers(&mut w, &self.difficult);
        if !plain {
            write_layers(&mut w, &self.ceilings);
        }
        w.len(self.classes.len());
        for c in &self.classes {
            w.i(i64::from(c.radius));
            write_polygons(&mut w, &c.walkable);
            write_points(&mut w, &c.points);
            w.len(c.triangles.len());
            let mut prev = 0_i64;
            for &t in &c.triangles {
                w.i(i64::from(t) - prev);
                prev = i64::from(t);
            }
        }
        if w.0.len() > MAX_BYTES {
            return Err(CompiledError::TooBig);
        }
        Ok(w.0)
    }

    /// Lê o arquivo, sem conferir de que mapa ele é (para isso, [`Compiled::read`]).
    pub fn decode(bytes: &[u8]) -> Result<Self, CompiledError> {
        if bytes.len() > MAX_BYTES {
            return Err(CompiledError::TooBig);
        }
        let mut r = Reader { bytes, at: 0 };
        let mut magic = [0_u8; 3];
        for m in &mut magic {
            *m = r.byte().map_err(|_| CompiledError::Magic)?;
        }
        if &magic != MAGIC {
            return Err(CompiledError::Magic);
        }
        let version = r.byte()?;
        if !(PLAIN_VERSION..=VERSION).contains(&version) {
            return Err(CompiledError::Version(version));
        }
        let mut origin = [0_u8; 8];
        for b in &mut origin {
            *b = r.byte()?;
        }
        let width = read_size(&mut r)?;
        let height = read_size(&mut r)?;
        let flags = r.byte()?;
        if flags != 0 {
            return Err(CompiledError::Flags(flags));
        }
        let floors = read_layers(&mut r)?;
        let difficult = read_layers(&mut r)?;
        let ceilings = if version == VERSION {
            read_layers(&mut r)?
        } else {
            Vec::new()
        };
        if version == VERSION && ceilings.is_empty() {
            return Err(CompiledError::NoCeiling);
        }
        let n = r.len(CLASS_MIN)?;
        let mut classes: Vec<RadiusClass> = Vec::new();
        for _ in 0..n {
            let radius = i32::try_from(r.i()?).map_err(|_| CompiledError::Overflow)?;
            if radius < 1 || classes.last().is_some_and(|c| c.radius >= radius) {
                return Err(CompiledError::RadiusOrder);
            }
            let walkable = read_polygons(&mut r)?;
            let k = r.len(POINT_MIN)?;
            let points = read_vertices(&mut r, k)?;
            let m = r.len(1)?;
            if m % 3 != 0 {
                return Err(CompiledError::TriangleCount);
            }
            let mut triangles = Vec::new();
            let mut prev = 0_i64;
            for _ in 0..m {
                prev = prev.checked_add(r.i()?).ok_or(CompiledError::Overflow)?;
                triangles.push(u32::try_from(prev).map_err(|_| CompiledError::Overflow)?);
            }
            classes.push(RadiusClass {
                radius,
                walkable,
                points,
                triangles,
            });
        }
        if r.at != bytes.len() {
            return Err(CompiledError::Trailing);
        }
        let c = Self {
            origin: u64::from_le_bytes(origin),
            width,
            height,
            floors,
            difficult,
            ceilings,
            classes,
        };
        c.check()?;
        Ok(c)
    }

    /// Lê o compilado de `map` para o público: o arquivo ([`Compiled::decode`]), o texto de origem
    /// ([`Compiled::origin_of`]) e as regiões citadas, que têm de existir no mapa.
    pub fn read(bytes: &[u8], map: &Map, audience: Audience) -> Result<Self, CompiledError> {
        let c = Self::decode(bytes)?;
        if c.origin != Self::origin_of(map, audience) {
            return Err(CompiledError::Origin);
        }
        let regions = map.regions().len();
        let known = |l: &Layer| usize::try_from(l.region).is_ok_and(|r| r < regions);
        let high = |l: &Layer| {
            let region = usize::try_from(l.region).ok();
            region.is_some_and(|r| map.regions().get(r).is_some_and(|r| r.ceiling().is_some()))
        };
        if !c.floors.iter().chain(&c.difficult).all(known) || !c.ceilings.iter().all(high) {
            return Err(CompiledError::UnknownRegion);
        }
        Ok(c)
    }
}
