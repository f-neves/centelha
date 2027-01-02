//! O mapa montado por partes, para quem desenha (o editor): `Map::from_parts` recebe as regiões, os muros e as
//! beiras já em inteiros e devolve o mesmo `Map` que o `mapa.json` daria. O formato fica só aqui: por dentro, as
//! partes são escritas pelo mesmo writer do `to_json` e lidas de volta pelo `from_json`, com todas as
//! conferências dele. O mapa sai na versão 4, na 5 se alguma abertura tem feitio próprio, na 6 se há
//! objeto, ou na 7 se há teto.

use super::{
    DoorMake, DoorState, Map, MapError, Object, Opener, Opening, OpeningKind, Region, RegionKind,
};
use crate::GridError;
use crate::Point;
use crate::ground::Slope;
use crate::path::Wall;

/// Uma região: o tipo, os vértices em ordem (sem repetir o primeiro) e a altura do piso, se houver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionPart {
    pub kind: RegionKind,
    pub points: Vec<Point>,
    /// `altura` ou `rampa` (só no piso).
    pub slope: Option<Slope>,
    /// `teto` (só no piso, versão 7).
    pub ceiling: Option<i32>,
}

/// Uma abertura (CB12): o tipo, o estado inicial, se é secreta e quem abre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpeningPart {
    pub kind: OpeningKind,
    pub initial: DoorState,
    pub secret: bool,
    pub opener: Opener,
    /// O feitio (versão 5).
    pub make: DoorMake,
}

/// Um muro: as pontas, a espessura, a base e o topo vêm do `Wall` (`Wall::new`, `with_heights`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WallPart {
    pub wall: Wall,
    /// Se tapa a visão (`tapa`). Na abertura não conta: quem tapa é o tipo com o estado.
    pub hides: bool,
    /// A abertura que este muro é, se for uma.
    pub opening: Option<OpeningPart>,
}

/// As partes de um mapa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    pub name: String,
    pub source: String,
    pub license: String,
    pub width: i32,
    pub height: i32,
    pub regions: Vec<RegionPart>,
    pub walls: Vec<WallPart>,
    /// As beiras de plataforma (muros de espessura 0).
    pub edges: Vec<Wall>,
    /// Os objetos (versão 6).
    pub objects: Vec<Object>,
}

impl Map {
    /// O mapa montado pelas partes, na versão 4 (na 5 com feitio próprio, na 6 com objeto, na 7 com teto), com as mesmas conferências do
    /// [`Map::from_json`] (e os mesmos
    /// erros). Lê de volta pelo `to_json` o mesmo mapa. A beira com espessura, base ou topo é recusada
    /// ([`MapError::EdgeField`]), porque o `mapa.json` não tem onde guardar isso nela.
    pub fn from_parts(parts: Parts) -> Result<Map, GridError> {
        for e in &parts.edges {
            if e.thickness != 0 {
                return Err(MapError::EdgeField("espessura").into());
            }
            if e.base != i32::MIN {
                return Err(MapError::EdgeField("base").into());
            }
            if e.top != i32::MAX {
                return Err(MapError::EdgeField("topo").into());
            }
        }
        let mut hides = Vec::with_capacity(parts.walls.len());
        let mut openings = Vec::new();
        for (i, w) in parts.walls.iter().enumerate() {
            match w.opening {
                None => hides.push(w.hides),
                Some(o) => {
                    let opening = Opening {
                        wall: i,
                        kind: o.kind,
                        initial: o.initial,
                        secret: o.secret,
                        opener: o.opener,
                        make: o.make,
                    };
                    // a abertura não escreve `tapa`: a leitura tira do tipo e do estado
                    hides.push(true);
                    openings.push(opening);
                }
            }
        }
        // a 5 só quando alguma abertura precisa dela: o mapa de sempre sai com os mesmos bytes
        let made = |o: &Opening| o.make != DoorMake::usual(o.kind);
        let version = match () {
            () if parts.regions.iter().any(|r| r.ceiling.is_some()) => 7,
            () if !parts.objects.is_empty() => 6,
            () if openings.iter().any(made) => 5,
            () => 4,
        };
        let draft = Map {
            version,
            name: parts.name,
            source: parts.source,
            license: parts.license,
            width: parts.width,
            height: parts.height,
            regions: parts
                .regions
                .into_iter()
                .map(|r| Region {
                    kind: r.kind,
                    points: r.points,
                    slope: r.slope,
                    ceiling: r.ceiling,
                })
                .collect(),
            walls: parts.walls.iter().map(|w| w.wall).collect(),
            hides,
            openings,
            edges: parts.edges,
            objects: parts.objects,
            furnished: None,
            seen: None,
        };
        Map::from_json(&draft.to_json())
    }

    /// As partes deste mapa, para o editor abrir um mapa lido e mexer nele. `Map::from_parts(m.parts())` dá o
    /// mesmo mapa, na versão 4.
    pub fn parts(&self) -> Parts {
        Parts {
            name: self.name.clone(),
            source: self.source.clone(),
            license: self.license.clone(),
            width: self.width,
            height: self.height,
            regions: self
                .regions
                .iter()
                .map(|r| RegionPart {
                    kind: r.kind,
                    points: r.points.clone(),
                    slope: r.slope,
                    ceiling: r.ceiling,
                })
                .collect(),
            walls: self
                .walls
                .iter()
                .enumerate()
                .map(|(i, w)| WallPart {
                    wall: *w,
                    hides: self.hides.get(i).copied().unwrap_or(true),
                    opening: self
                        .openings
                        .binary_search_by_key(&i, |o| o.wall)
                        .ok()
                        .and_then(|k| self.openings.get(k))
                        .map(|o| OpeningPart {
                            kind: o.kind,
                            initial: o.initial,
                            secret: o.secret,
                            opener: o.opener,
                            make: o.make,
                        }),
                })
                .collect(),
            edges: self.edges.clone(),
            objects: self.objects.clone(),
        }
    }
}
