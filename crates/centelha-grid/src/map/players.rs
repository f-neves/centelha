//! A versão do mapa para os jogadores (CB12, R63, pergunta 116).
//!
//! O mapa sai em duas versões: a do Mestre, completa, e a dos jogadores, que é a que vai ao navegador deles. Na
//! dos jogadores a porta secreta chega como um muro comum: sem `tipo`, `estado`, `secreta` nem `quem_abre`, com
//! `tapa: true`. As outras aberturas (a porta que todos veem e a janela) seguem como estão, com o `quem_abre`
//! que diz a quem a tela deixa tentar abrir. Revelar a porta secreta é um evento da mesa, que manda o trecho
//! novo; o estado das portas na partida é da mesa, não do mapa.
//!
//! **A parede não chega partida.** A porta secreta é um trecho próprio da lista de muros, e só a chave não
//! esconderia onde ela está: a parede chegaria em três pedaços retos, e o do meio com a largura de uma porta.
//! Por isso a versão dos jogadores junta o trecho da porta secreta com o vizinho que continua a mesma reta,
//! encosta na ponta dele e tem a mesma espessura, a mesma base e o mesmo topo e o mesmo `tapa`, de cada lado.
//! O trecho que sai vale a união dos pedaços (o muro é medido por distância ao eixo, e a união de eixos
//! contíguos na mesma reta dá o mesmo muro), tem a direção do primeiro pedaço que não é porta secreta, e fica
//! na posição do primeiro pedaço. Os índices dos muros mudam por isso: `for_players_with_origin` devolve, para
//! cada muro da versão dos jogadores, os índices dos muros do Mestre que ele cobre, e é por essa lista que a
//! mesa traduz os estados das portas à vista e o evento de revelar.
//!
//! **O limite:** o que a junção não alcança continua dizendo onde a porta está. A porta sem vizinho que sirva
//! (na ponta da parede, ou entre dois pedaços de espessura, altura ou `tapa` diferentes) fica como um trecho
//! sozinho, do tamanho da porta; o editor deve cortar a parede em trechos regulares, ou deixar a porta secreta
//! entre pedaços iguais. Um lado sem vizinho compatível não impede a junção do outro lado.

use super::{DoorMake, Map, MapError, Opening, Region, RegionKind};
use crate::board::floor::SeenFloor;
use crate::geometry::Point;
use crate::ground::Slope;
use crate::path::Wall;

/// Se `w` continua `s` a partir da ponta `end` de `s`: encosta nela, na mesma reta, e segue para o lado oposto.
fn continues(s: &Wall, end: Point, w: &Wall) -> bool {
    let far_s = if s.a() == end { s.b() } else { s.a() };
    let far_w = if w.a() == end {
        w.b()
    } else if w.b() == end {
        w.a()
    } else {
        return false;
    };
    let d = |p: Point, q: Point| {
        (
            i64::from(p.x()) - i64::from(q.x()),
            i64::from(p.y()) - i64::from(q.y()),
        )
    };
    let ((ux, uy), (vx, vy)) = (d(far_s, end), d(far_w, end));
    ux * vy - uy * vx == 0 && ux * vx + uy * vy < 0
}

/// Se `w` pode se juntar a `s` na versão dos jogadores pela forma: a mesma espessura, a mesma base e o mesmo topo.
fn same_shape(s: &Wall, w: &Wall) -> bool {
    (w.thickness, w.base, w.top) == (s.thickness, s.base, s.top)
}

/// Recusa a porta secreta que continua, numa ponta, um muro comum da mesma forma que não tapa (`tapa: false`): a
/// versão dos jogadores só junta pedaços com o mesmo `tapa`, e a porta fechada tapa, então ela ficaria à vista
/// como o único pedaço que tapa na parede. Vale para o `from_json` e, por ele, para o `from_parts`.
pub(super) fn check_secrets(
    walls: &[Wall],
    hides: &[bool],
    openings: &[Opening],
) -> Result<(), MapError> {
    if !openings.iter().any(Opening::secret) {
        return Ok(());
    }
    // quem é abertura, calculado uma vez
    let mut is_opening = vec![false; walls.len()];
    for o in openings {
        if let Some(slot) = is_opening.get_mut(o.wall) {
            *slot = true;
        }
    }
    // as pontas dos muros comuns que não tapam, em ordem, para achar quem encosta numa ponta por busca binária
    // (o mapa grande tem 50.000 muros e 200 portas secretas)
    let mut ends: Vec<((i32, i32), usize)> = walls
        .iter()
        .enumerate()
        .filter(|&(j, _)| hides.get(j) == Some(&false) && is_opening.get(j) == Some(&false))
        .flat_map(|(j, w)| [((w.a().x(), w.a().y()), j), ((w.b().x(), w.b().y()), j)])
        .collect();
    ends.sort_unstable();
    for o in openings.iter().filter(|o| o.secret()) {
        let Some(sw) = walls.get(o.wall) else {
            continue;
        };
        for end in [sw.a(), sw.b()] {
            let key = (end.x(), end.y());
            let from = ends.partition_point(|(k, _)| *k < key);
            let open_neighbour = ends
                .get(from..)
                .unwrap_or_default()
                .iter()
                .take_while(|(k, _)| *k == key)
                .filter_map(|&(_, j)| walls.get(j))
                .any(|w| same_shape(sw, w) && continues(sw, end, w));
            if open_neighbour {
                return Err(MapError::SecretInSeeThroughWall {
                    wall: u32::try_from(o.wall).unwrap_or(u32::MAX),
                });
            }
        }
    }
    Ok(())
}

/// A raiz do conjunto de `i` (a menor das raízes que o conjunto já teve).
fn root(parent: &mut [usize], mut i: usize) -> usize {
    while let Some(&p) = parent.get(i) {
        if p == i {
            break;
        }
        i = p;
    }
    i
}

impl Map {
    /// A versão do mapa para os jogadores (CB12): cada porta secreta vira um muro comum, que tapa, junto com
    /// os vizinhos que continuam a parede (veja o módulo). O resto fica como está. Num mapa sem porta secreta nem
    /// feitio próprio, o resultado é igual ao mapa. Os índices dos muros só mudam onde houve junção:
    /// `for_players_with_origin` diz como.
    pub fn for_players(&self) -> Self {
        self.for_players_with_origin().0
    }

    /// A versão dos jogadores e, para cada muro dela, os índices dos muros do Mestre que ele cobre, em ordem
    /// (um só, fora onde a porta secreta juntou pedaços). Quem guarda os estados das portas pelo índice do
    /// Mestre traduz por aqui: uma porta à vista cobre sempre um muro só.
    pub fn for_players_with_origin(&self) -> (Self, Vec<Vec<usize>>) {
        let mut players = self.clone();
        // o feitio é do Mestre: nem ele nem a versão que o traz chegam aos jogadores. O teto é de todos
        if !self.has_ceiling() {
            players.version = players.version.min(4);
        }
        // o objeto que o grupo vê chega pela vista: aqui, diria o que há onde ninguém foi
        players.objects = Vec::new();
        for o in &mut players.openings {
            o.make = DoorMake::usual(o.kind);
        }
        let secret: Vec<usize> = self
            .openings
            .iter()
            .filter(|o| o.secret())
            .map(Opening::wall)
            .collect();
        players.openings.retain(|o| !o.secret());
        let n = self.walls.len();
        if secret.is_empty() {
            return (players, (0..n).map(|i| vec![i]).collect());
        }
        let plain = |i: usize| {
            players
                .openings
                .binary_search_by_key(&i, |o| o.wall)
                .is_err()
        };
        // quem se junta a quem: cada ponta de cada porta secreta pega o primeiro vizinho que serve
        let mut parent: Vec<usize> = (0..n).collect();
        for &s in &secret {
            let Some(sw) = self.walls.get(s) else {
                continue;
            };
            for end in [sw.a(), sw.b()] {
                let next = self.walls.iter().enumerate().find(|&(j, w)| {
                    j != s
                        && plain(j)
                        && self.hides.get(j) == self.hides.get(s)
                        && same_shape(sw, w)
                        && continues(sw, end, w)
                });
                if let Some((j, _)) = next {
                    let (rs, rj) = (root(&mut parent, s), root(&mut parent, j));
                    if let Some(p) = parent.get_mut(rs.max(rj)) {
                        *p = rs.min(rj);
                    }
                }
            }
        }
        // os grupos, na ordem do primeiro pedaço de cada um
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut group_of_root: Vec<Option<usize>> = vec![None; n];
        for i in 0..n {
            let r = root(&mut parent, i);
            match group_of_root.get(r).copied().flatten() {
                Some(g) => {
                    if let Some(group) = groups.get_mut(g) {
                        group.push(i);
                    }
                }
                None => {
                    if let Some(slot) = group_of_root.get_mut(r) {
                        *slot = Some(groups.len());
                    }
                    groups.push(vec![i]);
                }
            }
        }
        let (mut walls, mut hides, mut openings) = (Vec::new(), Vec::new(), Vec::new());
        for group in &groups {
            let first = group.first().copied().unwrap_or(0);
            // a direção é a do primeiro pedaço que não é porta secreta
            let lead = group
                .iter()
                .copied()
                .find(|i| !secret.contains(i))
                .unwrap_or(first);
            if let (Some(&w), Some(&h)) = (self.walls.get(lead), self.hides.get(lead)) {
                let wall = if group.len() > 1 {
                    merged(&self.walls, group, w)
                } else {
                    w
                };
                if let Some(o) = self
                    .openings
                    .iter()
                    .find(|o| o.wall == first && !o.secret())
                {
                    openings.push(Opening {
                        wall: walls.len(),
                        make: DoorMake::usual(o.kind),
                        ..*o
                    });
                }
                walls.push(wall);
                hides.push(h);
            }
        }
        players.walls = walls;
        players.hides = hides;
        players.openings = openings;
        (players, groups)
    }

    /// O `mapa.json` da versão dos jogadores, o que vai ao navegador deles: o texto de `for_players` escrito.
    /// Sem nenhuma abertura sobrando, o arquivo sai na versão 3 (a 4 só existe por causa delas), para a versão
    /// não dizer que o mapa tinha porta secreta. Com teto, sai sempre na 7.
    pub fn players_json(&self) -> String {
        self.for_players().players_text()
    }

    /// O texto de um mapa que já é o dos jogadores (o de `for_players`, ou o de `Doors::players_map`, com as
    /// secretas reveladas até aqui): sem nenhuma abertura, a versão cai para 3, pela mesma regra do
    /// [`Map::players_json`], senão um mapa com só secretas não reveladas sairia na 4 e o de sem porta nenhuma na 3.
    pub fn players_text(&self) -> String {
        let version = if self.openings.is_empty() && !self.has_ceiling() {
            self.version.min(3)
        } else {
            self.version
        };
        self.write(version)
    }
}

impl Map {
    /// O mapa dos jogadores sem o chão, para o combate em que ele chega pela vista ([`crate::board::floor`]): sem as
    /// regiões, sem as beiras, que desenham os desníveis, e com todo muro de altura cheia, porque a base e o topo são
    /// alturas absolutas. Os muros, as aberturas e os números deles são os mesmos.
    pub fn without_floor(&self) -> Self {
        let full = |w: &Wall| Wall {
            base: i32::MIN,
            top: i32::MAX,
            ..*w
        };
        Self {
            // a versão do arquivo diria se ele tem altura: fica só a que as aberturas pedem
            version: if self.openings.is_empty() { 3 } else { 4 },
            regions: Vec::new(),
            edges: Vec::new(),
            objects: Vec::new(),
            seen: None,
            walls: self.walls.iter().map(full).collect(),
            ..self.clone()
        }
    }
}

impl Map {
    /// Este mapa sem o chão, com as alturas dos muros que o grupo já viu. `origin` dá, de cada muro do mapa dos jogadores, os
    /// deste.
    pub(crate) fn with_wall_heights(mut self, floor: &SeenFloor, origin: &[Vec<usize>]) -> Self {
        for h in floor.walls() {
            for &wall in origin.get(h.wall).into_iter().flatten() {
                if let Some(w) = self.walls.get_mut(wall) {
                    w.base = h.base.unwrap_or(i32::MIN);
                    w.top = h.top.unwrap_or(i32::MAX);
                }
            }
        }
        self
    }

    /// Este mapa dos jogadores, que veio sem o chão, com o chão que o grupo viu: as células vistas de volta em regiões, com o teto
    /// delas, os pedaços das beiras e as alturas dos muros. O que não se viu fica no 0, sem região: quem mostra ou prevê algo ali
    /// pergunta antes ao [`SeenFloor`]. O objeto em cima do que não se viu se apoia no que se viu mais perto.
    ///
    /// Na divisa de dois níveis, ela corre pela borda das células, até meia célula longe da do servidor.
    pub fn with_floor(&self, floor: &SeenFloor) -> Self {
        let mut regions = Vec::new();
        for (sides, plane, hard, ceiling) in floor.rooms() {
            let [x0, y0, x1, y1] = sides;
            let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
            let points: Vec<Point> = corners
                .iter()
                .filter_map(|&(x, y)| Point::new(x, y).ok())
                .collect();
            let slope = match i32::try_from(plane.c) {
                Ok(z) if (plane.a, plane.b, plane.d) == (0, 0, 1) => Slope::Flat(z),
                _ => Slope::Plane(plane),
            };
            regions.push(Region {
                kind: RegionKind::Floor,
                points: points.clone(),
                slope: Some(slope),
                ceiling,
            });
            if hard {
                regions.push(Region {
                    kind: RegionKind::Difficult,
                    points,
                    slope: None,
                    ceiling: None,
                });
            }
        }
        let mut walls = self.walls.clone();
        for h in floor.walls() {
            if let Some(w) = walls.get_mut(h.wall) {
                w.base = h.base.unwrap_or(i32::MIN);
                w.top = h.top.unwrap_or(i32::MAX);
            }
        }
        let edge = |&[x0, y0, x1, y1]: &[i32; 4]| {
            Wall::new(Point::new(x0, y0).ok()?, Point::new(x1, y1).ok()?, 0).ok()
        };
        Self {
            regions,
            walls,
            edges: floor.edges().iter().filter_map(edge).collect(),
            seen: Some(floor.known().clone()),
            ..self.clone()
        }
    }
}

/// O muro que cobre os pedaços do grupo, que estão todos na mesma reta: vai da ponta mais para trás à mais para
/// a frente na direção de `lead`, com a espessura e as alturas dele.
fn merged(walls: &[Wall], group: &[usize], lead: Wall) -> Wall {
    let (o, dx, dy) = (
        lead.a(),
        i64::from(lead.b().x()) - i64::from(lead.a().x()),
        i64::from(lead.b().y()) - i64::from(lead.a().y()),
    );
    let along = |p: Point| {
        (i64::from(p.x()) - i64::from(o.x())) * dx + (i64::from(p.y()) - i64::from(o.y())) * dy
    };
    let ends: Vec<Point> = group
        .iter()
        .filter_map(|&i| walls.get(i))
        .flat_map(|w| [w.a(), w.b()])
        .collect();
    let back = ends
        .iter()
        .copied()
        .min_by_key(|&p| along(p))
        .unwrap_or(lead.a());
    let front = ends
        .iter()
        .copied()
        .max_by_key(|&p| along(p))
        .unwrap_or(lead.b());
    Wall {
        a: back,
        b: front,
        ..lead
    }
}
