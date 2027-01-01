//! O desenho: o chão, os muros com as aberturas dentro, as beiras e os objetos.

use centelha_grid::Point;
use centelha_grid::map::{Object, OpeningPart, RegionPart};

/// Uma abertura num muro do desenho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gap {
    /// Onde começa, em cm a partir da ponta `a` do muro.
    pub from: i32,
    /// A largura, em cm.
    pub width: i32,
    /// Porta ou janela, com o estado e o feitio.
    pub part: OpeningPart,
}

impl Gap {
    /// Onde termina, em cm a partir da ponta `a`.
    pub fn end(&self) -> i32 {
        self.from.saturating_add(self.width)
    }
}

/// Um muro do desenho, inteiro, com as aberturas em ordem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawnWall {
    pub a: Point,
    pub b: Point,
    pub thickness: i32,
    /// A base e o topo; sem eles, do fundo e até o céu.
    pub base: Option<i32>,
    pub top: Option<i32>,
    /// Se tapa a visão, fora das aberturas.
    pub hides: bool,
    pub gaps: Vec<Gap>,
}

impl DrawnWall {
    /// O comprimento do eixo, em cm.
    pub fn length(&self) -> f64 {
        let (dx, dy) = (
            f64::from(self.b.x() - self.a.x()),
            f64::from(self.b.y() - self.a.y()),
        );
        (dx * dx + dy * dy).sqrt()
    }

    /// O ponto do eixo a `cm` da ponta `a`, no centímetro mais perto. Antes do começo é `a`; depois do fim, `b`.
    pub fn at(&self, cm: i32) -> Point {
        let size = self.length();
        let d = f64::from(cm);
        if d <= 0.0 {
            return self.a;
        }
        if d >= size {
            return self.b;
        }
        let along = |from: i32, to: i32| {
            let v = f64::from(from) + f64::from(to - from) * d / size;
            // entre duas coordenadas do motor: cabe no i32
            #[allow(clippy::cast_possible_truncation)]
            {
                v.round() as i32
            }
        };
        let (x, y) = (along(self.a.x(), self.b.x()), along(self.a.y(), self.b.y()));
        Point::new(x, y).unwrap_or(self.a)
    }

    /// Se a abertura cabe no muro, da ponta `a` à `b`. A sobra de menos de 1 cm do muro inclinado conta como muro.
    pub fn holds(&self, gap: &Gap) -> bool {
        gap.from >= 0 && gap.width > 0 && f64::from(gap.end()) < self.length() + 1.0
    }
}

/// Uma parte do desenho, pela lista e pela posição nela.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Region(usize),
    Wall(usize),
    /// A abertura: o muro e a posição nele.
    Gap(usize, usize),
    Edge(usize),
    Object(usize),
}

/// O desenho de um mapa. O nome não está aqui: é o da linha do banco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawing {
    pub width: i32,
    pub height: i32,
    /// De onde veio o mapa aberto de um arquivo, e a licença dele: vão só no arquivo que se baixa.
    pub source: Option<String>,
    pub license: Option<String>,
    /// Os pisos e os terrenos difíceis. Onde se cobrem, vale o último.
    pub regions: Vec<RegionPart>,
    pub walls: Vec<DrawnWall>,
    pub edges: Vec<(Point, Point)>,
    pub objects: Vec<Object>,
}

impl Drawing {
    /// O desenho vazio, com as medidas dadas em cm.
    pub fn blank(width: i32, height: i32) -> Self {
        Self {
            width,
            height,
            source: None,
            license: None,
            regions: Vec::new(),
            walls: Vec::new(),
            edges: Vec::new(),
            objects: Vec::new(),
        }
    }

    /// Se a parte existe.
    pub fn has(&self, part: Part) -> bool {
        match part {
            Part::Region(i) => i < self.regions.len(),
            Part::Wall(i) => i < self.walls.len(),
            Part::Gap(w, i) => self.walls.get(w).is_some_and(|w| i < w.gaps.len()),
            Part::Edge(i) => i < self.edges.len(),
            Part::Object(i) => i < self.objects.len(),
        }
    }

    /// O que esta versão do editor guarda e mostra, mas ainda não muda: o piso com altura ou rampa, a beira, o objeto, a porta
    /// secreta e o muro que tem uma.
    pub fn reserved(&self, part: Part) -> bool {
        match part {
            Part::Region(i) => self.regions.get(i).is_some_and(|r| r.slope.is_some()),
            Part::Wall(i) | Part::Gap(i, _) => self
                .walls
                .get(i)
                .is_some_and(|w| w.gaps.iter().any(|g| g.part.secret)),
            Part::Edge(_) | Part::Object(_) => true,
        }
    }
}
