//! A cena fixa da página `grid/` (tarefa G003, fatia 1): um mapa de 30 × 20 m (a imagem de 3000 × 2000 px, 100 px
//! por metro), três níveis de chão (o térreo, uma plataforma a 1,5 m e outra a 3 m) com duas rampas, 200 trechos
//! de muro, 30 ou 60 peças em cartões, duas áreas, um caminho fantasma e a névoa.
//!
//! Tudo sai de um gerador com semente fixa: a mesma cena em toda abertura e em toda máquina. O que o motor lê
//! (onde a peça está, para onde olha, o terreno difícil) fica em centímetros inteiros; o resto fica em metros,
//! em `f32`, porque só se desenha.

use centelha_data::bestiary::Size;
use centelha_grid::elevation::FLY_MIN_CM;
use centelha_grid::ground::{Ground, Support};
use centelha_grid::sight::lying_height;

use crate::doors::{Doors, Look};
use crate::math::{Vec3, clamp, cos, sin, sqrt};
use crate::pick::Hit;
use crate::place::Grown;

/// O tamanho do mapa, em metros.
pub const MAP_W: f32 = 30.0;
pub const MAP_H: f32 = 20.0;
/// A largura da moldura do cartão, em metros.
pub const FRAME: f32 = 0.05;
/// A caixa onde a ilustração cabe inteira, em metros (largura, altura).
pub const ART_BOX: (f32, f32) = (1.2, 1.3);
/// O raio do anel no chão, em metros (um pouco além da base da peça).
pub const RING: f32 = 0.55;
/// O raio da base de cada peça no chão, em centímetros (o motor confere o caminho com ele).
pub const TOKEN_R_CM: i32 = 50;
/// O passo de teste de cada peça, em centímetros. Provisório, até as peças terem ficha: o livro dá o passo da
/// batalha pela ficha (2 + (Destreza + Atletismo) ÷ 4 m por Tick). A régua mostra quanto sobra dele, e passar dele
/// é só aviso (não impede a ordem). Quando o passo da ficha existir, a comparação vai para o motor.
pub const STEP_CM: i32 = 900;
/// Quantos trechos de muro a cena tem.
pub const WALLS: usize = 200;
/// Onde fica a primeira peça (o começo do caminho e o vértice do leque), no meio de uma sala.
pub const FIRST: (f32, f32) = (11.7, 6.9);

/// Para onde o chão sobe numa rampa.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Slope {
    Flat,
    /// Sobe de `h0` em `x0` até `h1` em `x1`.
    AlongX,
    /// Sobe de `h0` em `z0` até `h1` em `z1`.
    AlongZ,
    /// Sobe por metro, em x e em z, a partir de `h0` no canto `x0`, `z0`: o pedaço de rampa que o grupo viu, e o do piso de outra forma.
    Tilted(f32, f32),
}

/// Um pedaço de chão: um retângulo, ou um trapézio de lados `z0` e `z1`, plano numa altura ou em rampa.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub x0: f32,
    pub z0: f32,
    pub x1: f32,
    pub z1: f32,
    pub h0: f32,
    pub h1: f32,
    pub slope: Slope,
    /// Quanto o lado de `x0` e o de `x1` andam em x, de `z0` até `z1`. No retângulo, zero.
    pub lean: [f32; 2],
}

impl Region {
    pub(crate) const fn flat(x0: f32, z0: f32, x1: f32, z1: f32, h: f32) -> Self {
        Self {
            x0,
            z0,
            x1,
            z1,
            h0: h,
            h1: h,
            slope: Slope::Flat,
            lean: [0.0; 2],
        }
    }

    pub fn contains(&self, x: f32, z: f32) -> bool {
        if z < self.z0 || z > self.z1 {
            return false;
        }
        if self.lean == [0.0; 2] {
            return x >= self.x0 && x <= self.x1;
        }
        // um décimo de milímetro de folga: entre dois trapézios não fica fresta
        let t = (z - self.z0) / (self.z1 - self.z0);
        x >= self.x0 + self.lean[0] * t - 1e-4 && x <= self.x1 + self.lean[1] * t + 1e-4
    }

    /// A inclinação: quanto a altura sobe por metro em x e em z.
    pub fn gradient(&self) -> (f32, f32) {
        match self.slope {
            Slope::Flat => (0.0, 0.0),
            Slope::AlongX => ((self.h1 - self.h0) / (self.x1 - self.x0), 0.0),
            Slope::AlongZ => (0.0, (self.h1 - self.h0) / (self.z1 - self.z0)),
            Slope::Tilted(x, z) => (x, z),
        }
    }

    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        let (sx, sz) = self.gradient();
        self.h0 + sx * (x - self.x0) + sz * (z - self.z0)
    }
}

/// Um trecho de muro: de `a` até `b` no chão (x, z), a partir da altura `base`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wall {
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub base: f32,
    pub height: f32,
    pub thickness: f32,
    /// Tapa a visão e a área (CB3, CB7). O muro da sala com `tapa: false` (uma grade, um parapeito) só barra o
    /// caminho.
    pub hides: bool,
    /// A base e o topo para a visão, em cm absolutos (`base` e `topo` do mapa v3); `None` no muro de altura cheia.
    pub heights_cm: Option<(i32, i32)>,
}

/// De que o objeto é feito no desenho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThingLook {
    Stone,
    Wood,
    Rubble,
    /// O jogador não o vê agora: é de quando o viu.
    Remembered,
}

impl ThingLook {
    /// O código do material no vértice, depois dos de [`Look::code`] e do da moldura.
    pub fn code(self) -> f32 {
        match self {
            Self::Stone => 0.0,
            Self::Wood => 6.0,
            Self::Rubble => 7.0,
            Self::Remembered => 8.0,
        }
    }
}

/// Um objeto do mapa: um contorno convexo no chão (x, z), em metros, da altura `base` à `top`.
#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    /// O número no tabuleiro desta tela. No do jogador, é o lugar dele na vista.
    pub id: u32,
    pub outline: Vec<(f32, f32)>,
    pub base: f32,
    pub top: f32,
    /// De pé sobre pernas: a mesa e a cadeira, que deixam ver por baixo.
    pub legs: bool,
    /// Em pedaços: chão que se pisa, e não uma coisa em que se clica.
    pub broken: bool,
    pub look: ThingLook,
}

impl Thing {
    /// O meio do contorno, em metros.
    pub fn middle(&self) -> (f32, f32) {
        let n = self.outline.len().max(1) as f32;
        let sum = self
            .outline
            .iter()
            .fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
        (sum.0 / n, sum.1 / n)
    }
}

/// O tamanho de uma ilustração, em pixels, e o nome da criatura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Art {
    pub name: String,
    pub width: u32,
    pub height: u32,
}

/// O tamanho da ilustração dentro do cartão, em metros: a maior que cabe em [`ART_BOX`] com a proporção da
/// imagem. Nada é cortado (regra 9): a imagem inteira, sem esticar.
pub fn art_size(width: u32, height: u32) -> (f32, f32) {
    let (bw, bh) = ART_BOX;
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    let k = (bw / w).min(bh / h);
    (w * k, h * k)
}

/// Uma peça: o pé no chão, para onde olha, a camada da ilustração e o tamanho do cartão (com a moldura).
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    /// O centro da base em centímetros inteiros, como o motor lê: `(x, y)` do motor é `(x, z)` da tela.
    pub cm: (i32, i32),
    /// Para onde a frente aponta, como o `Dir` do motor (vetor inteiro reduzido, no plano x, z).
    pub dir: (i32, i32),
    /// O pé no chão, em metros, para o desenho (sai de `cm` e da altura do chão).
    pub pos: Vec3,
    pub layer: u32,
    pub width: f32,
    pub height: f32,
    pub name: String,
    /// O nome curto, sempre à vista em cima da peça sem ilustração. Vazio nas cenas sem combate.
    pub tag: String,
    /// Escondida dos jogadores: só a tela do Mestre a tem, e a desenha esmaecida, com o anel tracejado.
    pub hidden: bool,
    /// Desmaiada: o cartão se desenha em cinza.
    pub faint: bool,
    /// O que os rótulos dizem depois do nome, o inteiro ("Vida 18 de 30 · Machucado") e o curto ("18/30"). Vazios, sem nada a dizer.
    pub note: [String; 2],
    /// O lado no Tick (CB5): 0 as peças do jogador, 1 as do mestre. Peças do mesmo lado são aliadas.
    pub side: u32,
    /// De pé; caída não barra nem é barrada (CB5).
    pub standing: bool,
    /// A FAH (levantar acima da cabeça), que decide o lugar disputado entre inimigos (CB5, caso 3).
    pub lift: u32,
    /// O alcance do ataque, em cm de borda a borda: onde para quem vai de encontro (CB5, caso 2).
    pub reach: i32,
    /// A altura do corpo de pé, em cm (CB13): o olho fica no topo, e o degrau e a descida escalam com ela (CB10).
    pub tall_cm: i32,
    /// A largura e o comprimento do corpo, em cm: com a altura, dão a altura da peça caída (`lying_height`).
    pub size_cm: (i32, i32),
    /// O raio da base, em cm.
    pub radius: i32,
    /// O raio do indivíduo, em cm, se a peça é um enxame: é com ele que o enxame passa pelos lugares.
    pub swarm: Option<i32>,
    /// O apoio (`corpo.apoio`): quanto custa subir (R75).
    pub support: Support,
    /// Quanto o pé fica acima do chão, em cm: 0 no chão; a peça que voa (G011) fica com o pé aí, parada. Privado:
    /// só o [`Piece::set_fly`] escreve, e ele garante os 50 cm (G014); a leitura é pelo [`Piece::fly_cm`].
    fly_cm: i32,
    /// Na parede ou no teto, onde ela se desenha; o `pos` é onde ela cai. Nada, no chão.
    pub perch: Option<crate::perch::Perch>,
    /// O Tamanho da postura atual: o fator do dano da queda (G012). Vem da ficha e do bestiário, nunca de
    /// `tall_cm` ou `size_cm`.
    pub size: Size,
}

/// Uma área no chão.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AreaShape {
    /// Círculo de centro (x, z) e raio.
    Circle { x: f32, z: f32, r: f32 },
    /// Leque a partir de (x, z), na direção `dir` (radianos), com meia abertura `half` e comprimento `len`.
    Fan {
        x: f32,
        z: f32,
        dir: f32,
        half: f32,
        len: f32,
    },
    /// Faixa a partir de (x, z), na direção `dir` (radianos), com comprimento `len` e largura total `width`.
    Line {
        x: f32,
        z: f32,
        dir: f32,
        len: f32,
        width: f32,
    },
}

impl Piece {
    /// Põe a peça voando a `cm` do chão sob ela (G014, R80): quem voa fica a pelo menos `FLY_MIN_CM` do motor (50
    /// cm), e o pedido abaixo disso sobe para lá; 0 ou menos é no chão. O pé conta do chão sob o centro onde a peça
    /// estiver, então a altura vale ao pôr e ao mover.
    pub fn set_fly(&mut self, cm: i32) {
        self.fly_cm = if cm > 0 { cm.max(FLY_MIN_CM) } else { 0 };
    }

    /// Quanto o pé fica acima do chão, em cm: 0 no chão, ou pelo menos `FLY_MIN_CM` para quem voa.
    pub fn fly_cm(&self) -> i32 {
        self.fly_cm
    }

    /// O pé desenhado sobre o chão `floor` (em metros): o chão mais o quanto a peça voa.
    pub fn lifted(&self, floor: Vec3) -> Vec3 {
        floor + Vec3::new(0.0, self.fly_cm as f32 / 100.0, 0.0)
    }

    /// O raio com que a peça passa por muro e vão, em cm: o do indivíduo no enxame, o da base nas outras.
    pub fn pass_radius(&self) -> i32 {
        self.swarm.unwrap_or(self.radius)
    }

    /// A peça barra as outras e é barrada por elas: de pé, e não é enxame.
    pub fn solid(&self) -> bool {
        self.standing && self.swarm.is_none()
    }

    /// A altura da peça para a visão, em cm: de pé, a do corpo; caída, a menor medida da ficha (R73, A2).
    pub fn body_height(&self) -> i32 {
        if self.standing {
            self.tall_cm.max(1)
        } else {
            lying_height(self.size_cm.0, self.size_cm.1, self.tall_cm)
        }
    }

    /// A frente como vetor de comprimento 1 no chão (x, z), para o desenho.
    pub fn facing_xz(&self) -> (f32, f32) {
        let (x, z) = (self.dir.0 as f32, self.dir.1 as f32);
        let len = sqrt(x * x + z * z);
        if len > 0.0 {
            (x / len, z / len)
        } else {
            (1.0, 0.0)
        }
    }
}

/// Uma borda que barra o caminho sem ser muro: a beira das plataformas e os lados das rampas.
pub type Ledge = ((f32, f32), (f32, f32));

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    /// O tamanho do mapa, em metros (largura em x, altura em z).
    pub width: f32,
    pub height: f32,
    pub regions: Vec<Region>,
    pub walls: Vec<Wall>,
    /// Quanto cada muro sobe além do desenho de sempre, em metros, e translúcido: o de quem está nele, e o de quem escolhe um lugar
    /// na parede. Vazia, nenhum.
    pub raised: Vec<f32>,
    /// As beiras que barram o caminho: as das plataformas (menos onde a rampa chega) e os lados das rampas.
    pub ledges: Vec<Ledge>,
    /// O terreno difícil, em polígonos de centímetros inteiros (o motor cobra o trecho dentro em dobro).
    pub difficult: Vec<Vec<(i32, i32)>>,
    /// As faces verticais das plataformas (desenhadas com os muros, sem clique).
    pub sides: Vec<Wall>,
    pub pieces: Vec<Piece>,
    /// Os objetos do mapa, só no combate.
    pub things: Vec<Thing>,
    /// O objeto sob o ponteiro, mais claro no desenho.
    pub lit_thing: Option<usize>,
    pub areas: Vec<AreaShape>,
    /// O caminho fantasma até o ponteiro, já na altura do chão (vazio sem peça escolhida).
    pub path: Vec<Vec3>,
    pub selected: Option<usize>,
    pub hovered: Option<usize>,
    /// A porta destacada: a que recebe o clique. O desenho põe uma moldura em volta dela ([`Scene::framed`]).
    pub lit: Option<usize>,
    /// As portas de que o registro acabou de falar, com a mesma moldura.
    pub told: Vec<usize>,
    /// O chão do motor (CB10), quando a cena vem de um mapa com altura. Sem ele (a cena de carga), o chão do
    /// motor é plano, e a altura das regiões é só desenho.
    pub ground: Option<Ground>,
    /// Se o grupo já viu cada célula de 25 cm ([`crate::fog::size`]); sem a lista, tudo se mostra. O chão não visto é
    /// igual em todo lugar: escuro, no nível 0.
    pub known: Option<centelha_grid::known::KnownFloor>,
    /// As portas e as janelas do mapa (G015), com o estado de agora e o modo da tela. Sem elas (a cena de
    /// carga), todo muro barra e o `hides` de cada um diz se tapa.
    pub doors: Option<Doors>,
    /// O chão do lugar, nos mapas prontos ([`crate::place`]).
    pub soil: Option<crate::place::Soil>,
}

/// A altura de que um muro curto e grosso passa a ser um tronco, em metros.
const TREE_M: f32 = 1.8;
/// Até quantas vezes a espessura vai o comprimento dele.
const TRUNK_LONG: f32 = 2.0;

/// Um muro desenhado redondo.
#[derive(Debug, Clone, PartialEq)]
pub struct Trunk {
    /// Os cantos, em volta. Nenhum, no muro que outro já desenha: o bloco grande é feito de três cruzados.
    pub outline: Vec<(f32, f32)>,
    /// Um tronco; senão, uma pedra.
    pub tree: bool,
}

/// Oito lados rentes, por fora, ao muro como o motor o barra: o eixo com a espessura em volta, de pontas redondas. Por dentro
/// dele, o jogador acharia que cabe onde não cabe.
fn round(w: &Wall) -> Vec<(f32, f32)> {
    /// A tangente de 22,5°: o meio lado do octógono de raio 1.
    const HALF: f32 = 0.414_213_57;
    let (dx, dz) = (w.b.0 - w.a.0, w.b.1 - w.a.1);
    let len = sqrt(dx * dx + dz * dz).max(1e-6);
    let (ux, uz) = (dx / len, dz / len);
    let r = w.thickness * 0.5;
    let at = |p: (f32, f32), along: f32, side: f32| {
        (
            p.0 + (ux * along - uz * side) * r,
            p.1 + (uz * along + ux * side) * r,
        )
    };
    vec![
        at(w.b, 1.0, -HALF),
        at(w.b, 1.0, HALF),
        at(w.b, HALF, 1.0),
        at(w.a, -HALF, 1.0),
        at(w.a, -1.0, HALF),
        at(w.a, -1.0, -HALF),
        at(w.a, -HALF, -1.0),
        at(w.b, HALF, -1.0),
    ]
}

/// O bloco de três muros iguais cruzados no meio, a 60° um do outro: doze lados por fora dos três, um rente a cada ponta e um
/// entre cada duas.
fn block(w: &Wall) -> Vec<(f32, f32)> {
    let (dx, dz) = (w.b.0 - w.a.0, w.b.1 - w.a.1);
    let len = sqrt(dx * dx + dz * dz).max(1e-6);
    let middle = ((w.a.0 + w.b.0) * 0.5, (w.a.1 + w.b.1) * 0.5);
    let (c30, r) = (sqrt(0.75), w.thickness * 0.5);
    // a distância do meio a cada lado
    let (tip, gap) = (len * 0.5 + r, len * 0.5 * c30 + r);
    let (mut ux, mut uz) = (dx / len, dz / len);
    let mut out = Vec::with_capacity(12);
    for i in 0..12 {
        let (here, next) = if i % 2 == 0 { (tip, gap) } else { (gap, tip) };
        // o canto entre este lado e o seguinte, 30° adiante
        let along = (next - here * c30) * 2.0;
        out.push((
            middle.0 + ux * here - uz * along,
            middle.1 + uz * here + ux * along,
        ));
        (ux, uz) = (ux * c30 - uz * 0.5, uz * c30 + ux * 0.5);
    }
    out
}

/// A que distância da porta o ponto do teclado está nela, em metros.
const NEAR_DOOR_M: f32 = 0.4;

impl Scene {
    /// A névoa do combate, um byte por célula: escuro onde o grupo nunca viu o chão, claro no resto.
    pub fn fog(&self) -> Vec<u8> {
        let (w, h) = crate::fog::size(self);
        match &self.known {
            Some(known) => {
                let cells = (0..h).flat_map(|j| (0..w).map(move |i| (i, j)));
                let byte = |(i, j)| if known.has(i, j) { 255 } else { 0 };
                cells.map(byte).collect()
            }
            None => vec![255; w * h],
        }
    }

    /// O tronco ou a pedra que o muro `i` é, nos mapas de natureza: o curto, grosso e de altura conhecida. Na tela do jogador a
    /// altura só chega com o muro visto de perto, e até lá ele se desenha como qualquer outro (ADR 0018).
    pub fn grown(&self, i: usize) -> Option<Trunk> {
        let kind = self.soil.as_ref().map_or(Grown::None, |s| s.grown);
        let w = self.short(i).filter(|_| kind != Grown::None)?;
        let tree = w.height >= TREE_M && kind != Grown::Stones;
        if !tree && kind == Grown::Trunks {
            return None;
        }
        // os outros dois do bloco: o mesmo meio, a mesma espessura e a mesma altura
        let middle = |w: &Wall| (w.a.0 + w.b.0, w.a.1 + w.b.1);
        let same = |o: &Wall| {
            let (p, q) = (middle(w), middle(o));
            (p.0 - q.0).abs() < 0.05
                && (p.1 - q.1).abs() < 0.05
                && o.thickness == w.thickness
                && o.heights_cm == w.heights_cm
        };
        let all: Vec<usize> = (0..self.walls.len())
            .filter(|&k| self.short(k).is_some_and(same))
            .collect();
        let outline = match all[..] {
            [first, _, _] if first == i => block(w),
            [_, _, _] => Vec::new(),
            _ => round(w),
        };
        Some(Trunk { outline, tree })
    }

    /// O muro `i`, se é curto, grosso, inteiro e de altura sabida.
    fn short(&self, i: usize) -> Option<&Wall> {
        let w = self.walls.get(i)?;
        let known = w.heights_cm.is_some_and(|(_, top)| top != i32::MAX);
        let (dx, dz) = (w.b.0 - w.a.0, w.b.1 - w.a.1);
        let short = sqrt(dx * dx + dz * dz) <= TRUNK_LONG * w.thickness;
        let plain = self.look(i) == Look::Stone;
        (known && short && plain && w.hides).then_some(w)
    }

    /// O muro `i` da cena como o desenho e o clique o veem: a porta aberta é a folha girada na dobradiça (a ponta
    /// `a`), do comprimento do vão, para o lado de `-normal`; o resto é o próprio muro.
    pub fn drawn_wall(&self, i: usize) -> Option<Wall> {
        let w = *self.walls.get(i)?;
        let look = self.doors.as_ref().map_or(Look::Stone, |d| d.look(i));
        Some(match look {
            Look::DoorOpen => {
                let (dx, dz) = (w.b.0 - w.a.0, w.b.1 - w.a.1);
                Wall {
                    b: (w.a.0 + dz, w.a.1 - dx),
                    thickness: DOOR_LEAF_M,
                    ..w
                }
            }
            _ => w,
        })
    }

    /// A parte que subiu do muro `i` ([`Scene::raised`]), sem a de sempre.
    pub fn risen(&self, i: usize) -> Option<Wall> {
        let up = self.raised.get(i).copied().filter(|&up| up > 0.01)?;
        let w = *self.walls.get(i)?;
        Some(Wall {
            base: w.base + w.height,
            height: up,
            ..w
        })
    }

    /// O que o desenho mostra do muro `i`.
    pub fn look(&self, i: usize) -> Look {
        self.doors.as_ref().map_or(Look::Stone, |d| d.look(i))
    }

    /// A peça ou a porta em cima do ponto `cm` do chão, para quem aponta sem ponteiro. Quem está na parede ou no teto não está
    /// ali.
    pub fn near(&self, cm: (i32, i32)) -> Option<Hit> {
        let far = |x: f32, z: f32| {
            let (dx, dz) = (cm.0 as f32 / 100.0 - x, cm.1 as f32 / 100.0 - z);
            sqrt(dx * dx + dz * dz)
        };
        let on = |p: &Piece| p.perch.is_none() && far(p.pos.x, p.pos.z) <= p.width * 0.5;
        if let Some(i) = self.pieces.iter().position(on) {
            return Some(Hit::Piece(i));
        }
        let spot = (cm.0 as f32 / 100.0, cm.1 as f32 / 100.0);
        let under = |t: &Thing| !t.broken && crate::pick::covers(&t.outline, spot);
        if let Some(i) = self.things.iter().position(under) {
            return Some(Hit::Thing(i));
        }
        (0..self.walls.len())
            .filter(|&i| self.look(i) != Look::Stone)
            .find(|&i| {
                self.drawn_wall(i).is_some_and(|w| {
                    let (dx, dz) = (w.b.0 - w.a.0, w.b.1 - w.a.1);
                    let (px, pz) = (cm.0 as f32 / 100.0 - w.a.0, cm.1 as f32 / 100.0 - w.a.1);
                    let long = (dx * dx + dz * dz).max(1e-6);
                    let t = clamp((px * dx + pz * dz) / long, 0.0, 1.0);
                    far(w.a.0 + dx * t, w.a.1 + dz * t) <= NEAR_DOOR_M
                })
            })
            .map(Hit::Wall)
    }

    /// Os muros com moldura, como desenhados. O muro comum não a leva, nem a porta secreta que quem joga não conhece:
    /// para a cena dele, ela é um muro comum.
    pub fn framed(&self) -> impl Iterator<Item = Wall> + '_ {
        let told = self.told.iter().copied();
        let told = told.filter(|&i| self.lit != Some(i));
        let doors = self.lit.into_iter().chain(told);
        doors
            .filter(|&i| self.look(i) != Look::Stone)
            .filter_map(|i| self.drawn_wall(i))
    }

    /// O pé no chão, em metros, do ponto em centímetros: a altura pelo chão do motor (`floor_at`), se houver;
    /// senão, pela região mais alta do desenho.
    pub fn foot(&self, cm: (i32, i32)) -> Vec3 {
        match (&self.ground, crate::board::point(cm)) {
            (Some(g), Some(p)) => Vec3::new(
                cm.0 as f32 / 100.0,
                g.floor_at(p) as f32 / 100.0,
                cm.1 as f32 / 100.0,
            ),
            _ => foot(&self.regions, cm),
        }
    }

    /// A volta da base de raio `radius` em torno do ponto (em cm), pelo chão, fechada.
    #[cfg(feature = "mestre")]
    pub fn ring(&self, at: (i32, i32), radius: i32) -> Vec<Vec3> {
        const SIDES: u16 = 32;
        let r = radius as f32 / 100.0;
        (0..=SIDES)
            .map(|i| {
                let a = f32::from(i % SIDES) * (std::f32::consts::TAU / f32::from(SIDES));
                let (x, z) = (libm::cosf(a) * r, libm::sinf(a) * r);
                let ground = self.foot((
                    at.0.saturating_add(libm::roundf(x * 100.0) as i32),
                    at.1.saturating_add(libm::roundf(z * 100.0) as i32),
                ));
                Vec3::new(at.0 as f32 / 100.0 + x, ground.y, at.1 as f32 / 100.0 + z)
            })
            .collect()
    }
}

/// A espessura da folha da porta aberta no desenho, em metros.
pub const DOOR_LEAF_M: f32 = 0.06;

/// Um gerador simples e fixo (LCG de 32 bits): a mesma cena em toda máquina.
#[derive(Debug)]
struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / 16_777_216.0
    }

    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
}

/// O térreo, as duas plataformas e as duas rampas.
pub fn regions() -> Vec<Region> {
    vec![
        Region::flat(0.0, 0.0, MAP_W, MAP_H, 0.0),
        Region::flat(18.0, 1.0, 29.0, 9.0, 1.5),
        Region::flat(24.0, 1.5, 28.5, 5.5, 3.0),
        Region {
            x0: 15.0,
            z0: 5.0,
            x1: 18.0,
            z1: 7.5,
            h0: 0.0,
            h1: 1.5,
            slope: Slope::AlongX,
            lean: [0.0; 2],
        },
        Region {
            x0: 20.5,
            z0: 2.5,
            x1: 24.0,
            z1: 4.5,
            h0: 1.5,
            h1: 3.0,
            slope: Slope::AlongX,
            lean: [0.0; 2],
        },
    ]
}

/// A altura do chão no ponto: a da região mais alta que o contém.
pub fn height_at(regions: &[Region], x: f32, z: f32) -> f32 {
    region_at(regions, x, z).map_or(0.0, |r| r.height_at(x, z))
}

/// A região mais alta no ponto.
pub fn region_at(regions: &[Region], x: f32, z: f32) -> Option<&Region> {
    regions
        .iter()
        .filter(|r| r.contains(x, z))
        .max_by(|a, b| a.height_at(x, z).total_cmp(&b.height_at(x, z)))
}

/// A distância do ponto (x, z) ao segmento de `a` a `b`, no chão.
pub fn dist_to_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dz * dz;
    let t = if len2 > 0.0 {
        clamp(((p.0 - a.0) * dx + (p.1 - a.1) * dz) / len2, 0.0, 1.0)
    } else {
        0.0
    };
    let (qx, qz) = (a.0 + dx * t - p.0, a.1 + dz * t - p.1);
    sqrt(qx * qx + qz * qz)
}

/// As caixas dos dois trechos ficam a mais de `gap` uma da outra (então os trechos também).
fn far(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32), gap: f32) -> bool {
    a.0.max(b.0) + gap < c.0.min(d.0)
        || c.0.max(d.0) + gap < a.0.min(b.0)
        || a.1.max(b.1) + gap < c.1.min(d.1)
        || c.1.max(d.1) + gap < a.1.min(b.1)
}

fn walls(regions: &[Region], rng: &mut Lcg) -> Vec<Wall> {
    let mut out = Vec::with_capacity(WALLS);
    let wall = |a: (f32, f32), b: (f32, f32), height: f32, out: &mut Vec<Wall>| {
        let mid = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
        out.push(Wall {
            a,
            b,
            base: height_at(regions, mid.0, mid.1),
            height,
            thickness: 0.2,
            hides: true,
            heights_cm: None,
        });
    };
    // As salas: 18 salas de 3,2 m, cada lado em dois trechos com uma porta no meio, dois deles rachados (180 trechos), com 1,6 m de
    // corredor entre elas (a peça de 1 m de base passa).
    let mut rooms = Vec::new();
    for x in [0.5, 5.3, 10.1] {
        for z in [0.5, 5.3, 10.1, 14.9] {
            rooms.push((x, z));
        }
    }
    for x in [14.8, 19.6, 24.4] {
        for z in [10.6, 15.4] {
            rooms.push((x, z));
        }
    }
    const SIDE: f32 = 3.2;
    // A porta dá passagem à base de 50 cm de raio, com o muro de 20 cm de espessura (1 m de base, 10 cm de folga
    // de cada lado).
    const DOOR: f32 = 1.4;
    let half = (SIDE - DOOR) * 0.5;
    for (x, z) in rooms {
        let corners = [(x, z), (x + SIDE, z), (x + SIDE, z + SIDE), (x, z + SIDE)];
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            let (ux, uz) = ((b.0 - a.0) / SIDE, (b.1 - a.1) / SIDE);
            if k % 2 == 0 {
                // O primeiro trecho do primeiro e do terceiro lado sai rachado, em dois: a cena fica com os 200
                // trechos sem encher de ruínas os corredores.
                let m = (a.0 + ux * half * 0.5, a.1 + uz * half * 0.5);
                wall(a, m, 2.0, &mut out);
                wall(m, (a.0 + ux * half, a.1 + uz * half), 2.0, &mut out);
                wall((b.0 - ux * half, b.1 - uz * half), b, 2.0, &mut out);
                continue;
            }
            wall(a, (a.0 + ux * half, a.1 + uz * half), 2.0, &mut out);
            wall((b.0 - ux * half, b.1 - uz * half), b, 2.0, &mut out);
        }
    }
    let rooms_walls = out.len();
    let edges = ledges(regions);
    // As ruínas: o resto em trechos curtos e baixos, espalhados fora das salas.
    // Com limite de tentativas: a cena é fixa, e o teste confere que saem os 200.
    let mut tries = 0;
    while out.len() < WALLS && tries < 1_000_000 {
        tries += 1;
        let (x, z) = (rng.range(1.0, MAP_W - 1.0), rng.range(1.0, MAP_H - 1.0));
        let (len, ang) = (rng.range(0.5, 1.2), rng.range(0.0, core::f32::consts::PI));
        let b = (x + cos(ang) * len, z + sin(ang) * len);
        if b.0 < 0.5 || b.0 > MAP_W - 0.5 || b.1 < 0.5 || b.1 > MAP_H - 0.5 {
            continue;
        }
        let clear = dist_to_segment(FIRST, (x, z), b) > 1.8
            && out.iter().enumerate().all(|(k, w)| {
                // Das salas e das beiras, longe o bastante para não fechar um corredor (a peça passa entre a
                // ruína e o resto); entre ruínas, só sem encostar.
                let gap = if k < rooms_walls { 1.27 } else { 0.6 };
                // Longe pela caixa: nem precisa da conta.
                if far((x, z), b, w.a, w.b, gap) {
                    return true;
                }
                let mid = ((x + b.0) * 0.5, (z + b.1) * 0.5);
                [(x, z), b, mid]
                    .iter()
                    .all(|&q| dist_to_segment(q, w.a, w.b) > gap)
                    && dist_to_segment(w.a, (x, z), b) > gap
                    && dist_to_segment(w.b, (x, z), b) > gap
            })
            && edges.iter().all(|&(la, lb)| {
                far((x, z), b, la, lb, 1.27)
                    || dist_to_segment(la, (x, z), b) > 1.27
                        && dist_to_segment(lb, (x, z), b) > 1.27
                        && dist_to_segment((x, z), la, lb) > 1.27
                        && dist_to_segment(b, la, lb) > 1.27
            });
        if clear {
            wall((x, z), b, 1.1, &mut out);
        }
    }
    out
}

/// As faces verticais das duas plataformas.
fn sides(regions: &[Region]) -> Vec<Wall> {
    let mut out = Vec::new();
    for r in regions
        .iter()
        .filter(|r| r.slope == Slope::Flat && r.h0 > 0.0)
    {
        let under = height_at(
            &regions
                .iter()
                .copied()
                .filter(|o| o.h0 < r.h0 && o.slope == Slope::Flat)
                .collect::<Vec<_>>(),
            (r.x0 + r.x1) * 0.5,
            (r.z0 + r.z1) * 0.5,
        );
        let c = [(r.x0, r.z0), (r.x1, r.z0), (r.x1, r.z1), (r.x0, r.z1)];
        for k in 0..4 {
            out.push(Wall {
                a: c[k],
                b: c[(k + 1) % 4],
                base: under,
                height: r.h0 - under,
                thickness: 0.02,
                hides: false,
                heights_cm: None,
            });
        }
    }
    out
}

/// Tira de `[a, b]` os intervalos dados (cada um `(início, fim)`), devolvendo o que sobra.
fn subtract(a: f32, b: f32, cuts: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut out = vec![(a, b)];
    for &(c0, c1) in cuts {
        out = out
            .into_iter()
            .flat_map(|(s, e)| {
                if c1 <= s || c0 >= e {
                    vec![(s, e)]
                } else {
                    [(s, c0), (c1, e)]
                        .into_iter()
                        .filter(|(p, q)| q - p > 1e-4)
                        .collect()
                }
            })
            .collect();
    }
    out
}

/// As beiras que barram: as quatro bordas de cada plataforma, menos o trecho onde o alto de uma rampa encosta, e
/// os dois lados compridos de cada rampa. O pé da rampa fica aberto.
///
/// Simplificação da cena de teste, enquanto o motor não tem altura: a beira entra no motor como muro de espessura
/// zero. Vale aqui porque os desníveis (1,5 m e 3 m) passam dos 50 cm do degrau (CB10). Dois limites: perto do
/// pé da rampa o lado tem menos de 50 cm, e pela CB10 ali se passaria andando, mas a cena barra o lado inteiro;
/// e descer da beira (queda) ou subir escalando não são andar, ficam fora da fatia 2 (o muro já barra os dois).
/// Com a CB10 no motor, a beira deixa de ser muro e vira desnível medido pela altura da peça.
pub fn ledges(regions: &[Region]) -> Vec<Ledge> {
    let ramps: Vec<&Region> = regions.iter().filter(|r| r.slope != Slope::Flat).collect();
    let mut out = Vec::new();
    for r in regions
        .iter()
        .filter(|r| r.slope == Slope::Flat && r.h0 > 0.0)
    {
        // Bordas em x constante (oeste e leste) cortadas em z; bordas em z constante cortadas em x.
        for x in [r.x0, r.x1] {
            let cuts: Vec<(f32, f32)> = ramps
                .iter()
                .filter(|m| m.slope == Slope::AlongX && (m.x1 - x).abs() < 1e-4)
                .map(|m| (m.z0, m.z1))
                .collect();
            for (s, e) in subtract(r.z0, r.z1, &cuts) {
                out.push(((x, s), (x, e)));
            }
        }
        for z in [r.z0, r.z1] {
            let cuts: Vec<(f32, f32)> = ramps
                .iter()
                .filter(|m| m.slope == Slope::AlongZ && (m.z1 - z).abs() < 1e-4)
                .map(|m| (m.x0, m.x1))
                .collect();
            for (s, e) in subtract(r.x0, r.x1, &cuts) {
                out.push(((s, z), (e, z)));
            }
        }
    }
    for m in ramps {
        match m.slope {
            Slope::AlongX => {
                out.push(((m.x0, m.z0), (m.x1, m.z0)));
                out.push(((m.x0, m.z1), (m.x1, m.z1)));
            }
            Slope::AlongZ => {
                out.push(((m.x0, m.z0), (m.x0, m.z1)));
                out.push(((m.x1, m.z0), (m.x1, m.z1)));
            }
            // só no chão visto, que não passa por aqui
            Slope::Flat | Slope::Tilted(..) => {}
        }
    }
    out
}

/// O terreno difícil da cena de teste, em centímetros: um lamaçal no corredor a leste da sala da primeira peça,
/// entulho ao lado da rampa e um charco irregular no térreo ao norte dela.
pub fn difficult() -> Vec<Vec<(i32, i32)>> {
    vec![
        vec![(1340, 880), (1480, 880), (1480, 1060), (1340, 1060)],
        vec![(1500, 780), (1780, 780), (1780, 900), (1500, 900)],
        vec![
            (1450, 150),
            (1700, 100),
            (1750, 350),
            (1600, 450),
            (1420, 380),
        ],
    ]
}

/// A direção inteira (como o `Dir` do motor) mais perto do ângulo dado, em passos de 1/1000, reduzida pelo mdc.
pub fn dir_from_angle(a: f32) -> (i32, i32) {
    let (x, z) = (
        libm::roundf(cos(a) * 1000.0) as i32,
        libm::roundf(sin(a) * 1000.0) as i32,
    );
    let (mut p, mut q) = (x.unsigned_abs(), z.unsigned_abs());
    while q != 0 {
        (p, q) = (q, p % q);
    }
    let g = p.max(1) as i32;
    (x / g, z / g)
}

/// O pé no chão, em metros, do ponto em centímetros.
pub fn foot(regions: &[Region], cm: (i32, i32)) -> Vec3 {
    let (x, z) = (cm.0 as f32 / 100.0, cm.1 as f32 / 100.0);
    Vec3::new(x, height_at(regions, x, z), z)
}

pub(crate) fn piece(
    regions: &[Region],
    x: f32,
    z: f32,
    facing: f32,
    layer: u32,
    art: &Art,
) -> Piece {
    let (w, h) = art_size(art.width, art.height);
    let cm = (
        libm::roundf(x * 100.0) as i32,
        libm::roundf(z * 100.0) as i32,
    );
    Piece {
        cm,
        dir: dir_from_angle(facing),
        pos: foot(regions, cm),
        layer,
        width: w + 2.0 * FRAME,
        height: h + 2.0 * FRAME,
        name: art.name.clone(),
        tag: String::new(),
        hidden: false,
        faint: false,
        note: Default::default(),
        side: 0,
        standing: true,
        lift: 0,
        reach: CLOSE_REACH_CM,
        tall_cm: 170,
        size_cm: (50, 50),
        radius: TOKEN_R_CM,
        swarm: None,
        support: Support::Biped,
        fly_cm: 0,
        perch: None,
        size: Size::Medium,
    }
}

/// O alcance de teste de quem vai de encontro: a distância de combate do livro (1 m).
pub const CLOSE_REACH_CM: i32 = 100;

/// Os corpos de teste do Tick (CB5), fixos pelo índice: lados alternados (o jogador nas pares, a primeira
/// incluída), uma peça caída, FAH de 100 a 300 com um par de inimigos empatado, e uma peça de alcance 2 m.
pub(crate) fn bodies(pieces: &mut [Piece]) {
    for (i, p) in pieces.iter_mut().enumerate() {
        p.side = (i % 2) as u32;
        p.lift = 100 + ((i as u32 * 73) % 201);
        p.reach = CLOSE_REACH_CM;
    }
    // o par de inimigos com a FAH igual (as duas recuam no lugar disputado)
    if pieces.len() > 3 {
        pieces[3].lift = pieces[2].lift;
    }
    if let Some(p) = pieces.get_mut(1) {
        p.reach = 2 * CLOSE_REACH_CM;
    }
    if let Some(p) = pieces.get_mut(5) {
        p.standing = false;
    }
}

/// A cena fixa com `count` peças. As ilustrações se repetem se houver menos que peças; a camada de cada peça é
/// o índice da ilustração.
pub fn fixed(count: usize, arts: &[Art]) -> Scene {
    let regions = regions();
    let mut rng = Lcg(0x00C3_A7E1);
    let walls = walls(&regions, &mut rng);
    let sides = sides(&regions);
    let ledges = ledges(&regions);
    let mut pieces: Vec<Piece> = Vec::with_capacity(count);
    let mut tries = 0;
    while pieces.len() < count && !arts.is_empty() && tries < 20_000 {
        tries += 1;
        let (x, z) = if pieces.is_empty() {
            FIRST
        } else {
            (rng.range(0.8, MAP_W - 0.8), rng.range(0.8, MAP_H - 0.8))
        };
        let facing = rng.range(0.0, core::f32::consts::TAU);
        // A primeira peça (a do caminho e do leque) fica sempre no meio da sala dela.
        let free = pieces.is_empty()
            || walls.iter().all(|w| {
                far((x, z), (x, z), w.a, w.b, 0.7) || dist_to_segment((x, z), w.a, w.b) > 0.7
            }) && ledges.iter().all(|&(a, b)| {
                far((x, z), (x, z), a, b, 0.7) || dist_to_segment((x, z), a, b) > 0.7
            }) && pieces.iter().all(|p| {
                let (dx, dz) = (p.pos.x - x, p.pos.z - z);
                dx * dx + dz * dz > 1.3 * 1.3
            });
        if free {
            let i = pieces.len();
            let layer = i % arts.len();
            pieces.push(piece(&regions, x, z, facing, layer as u32, &arts[layer]));
        }
    }
    bodies(&mut pieces);
    Scene {
        width: MAP_W,
        height: MAP_H,
        regions,
        walls,
        raised: Vec::new(),
        ledges,
        difficult: difficult(),
        sides,
        pieces,
        things: Vec::new(),
        lit_thing: None,
        areas: Vec::new(),
        path: Vec::new(),
        selected: (count > 0).then_some(0),
        hovered: None,
        lit: None,
        told: Vec::new(),
        ground: None,
        known: None,
        doors: None,
        soil: None,
    }
}

/// A cena do teste de imagem: um cartão só, grande, de frente para a câmera.
pub fn single_card(art: &Art) -> Scene {
    let regions = vec![Region::flat(0.0, 0.0, MAP_W, MAP_H, 0.0)];
    let card = piece(&regions, MAP_W * 0.5, MAP_H * 0.5, 0.0, 0, art);
    Scene {
        width: MAP_W,
        height: MAP_H,
        regions,
        walls: Vec::new(),
        raised: Vec::new(),
        ledges: Vec::new(),
        difficult: Vec::new(),
        sides: Vec::new(),
        pieces: vec![card],
        things: Vec::new(),
        lit_thing: None,
        areas: Vec::new(),
        path: Vec::new(),
        selected: None,
        hovered: None,
        lit: None,
        told: Vec::new(),
        ground: None,
        known: None,
        doors: None,
        soil: None,
    }
}

/// O caminho pelos pontos, cortado a cada 25 cm e posto na altura do chão.
pub fn path(regions: &[Region], points: &[(f32, f32)]) -> Vec<Vec3> {
    let mut out = Vec::new();
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let len = sqrt((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2));
        let steps = ((len / 0.25) as usize).max(1);
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let (x, z) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            out.push(Vec3::new(x, height_at(regions, x, z), z));
        }
    }
    if let Some(&(x, z)) = points.last() {
        out.push(Vec3::new(x, height_at(regions, x, z), z));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O nome do mapa, a cena e cada muro redondo dela.
    type Wild = (String, Scene, Vec<(usize, Trunk)>);

    /// Os mapas prontos em que os muros curtos e grossos são troncos e pedras, com o que cada um é.
    fn wild() -> Vec<Wild> {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../centelha-web/art/grid/mapas"
        );
        std::fs::read_dir(dir)
            .unwrap()
            .map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap())
            .map(|t| centelha_grid::map::Map::from_json(&t).unwrap())
            .filter_map(|map| {
                let scene = crate::sala::from_map(&map, &[]);
                let all: Vec<_> = (0..scene.walls.len())
                    .filter_map(|i| Some((i, scene.grown(i)?)))
                    .collect();
                let wild = scene.soil.unwrap().grown != Grown::None;
                assert!(wild || all.is_empty(), "{}", map.name());
                // a porta secreta nunca fica num mapa em que o muro pode ser outra coisa
                assert!(!wild || map.openings().iter().all(|o| !o.secret()));
                wild.then(|| (map.name().to_owned(), scene, all))
            })
            .collect()
    }

    /// O desenho redondo fica por fora do muro que barra, e rente a ele: nem parece caber onde não cabe, nem toma lugar livre.
    #[test]
    fn a_trunk_covers_the_wall_that_stops_the_piece() {
        let maps = wild();
        assert_eq!(maps.len(), 18);
        let (mut trees, mut blocks) = (0, 0);
        for (name, scene, all) in &maps {
            // os três muros cruzados no mesmo ponto são uma pedra só, e só eles
            let middle = |i: usize| {
                let w = scene.walls[i];
                (w.a.0 + w.b.0, w.a.1 + w.b.1)
            };
            let crossed = |i: usize| {
                let (x, z) = middle(i);
                let at = |k: usize| (middle(k).0 - x).hypot(middle(k).1 - z) < 0.05;
                all.iter().filter(|(k, _)| at(*k)).count() == 3
            };
            let count = |n: usize| all.iter().filter(|(_, t)| t.outline.len() == n).count();
            let three = all.iter().filter(|(i, _)| crossed(*i)).count();
            assert_eq!((count(12) * 3, count(0) * 3), (three, three * 2), "{name}");
            // com um dos três longe, para um lado ou para o outro, sobram pedras comuns
            if let Some((i, _)) = all.iter().find(|(_, t)| t.outline.len() == 12) {
                for far in [(3.0, 0.0), (0.0, 3.0)] {
                    let mut apart = scene.clone();
                    let w = &mut apart.walls[*i];
                    for end in [&mut w.a, &mut w.b] {
                        *end = (end.0 + far.0, end.1 + far.1);
                    }
                    assert_eq!(apart.grown(*i).unwrap().outline.len(), 8, "{name}");
                }
            }
            trees += all.iter().filter(|(_, t)| t.tree).count();
            for (i, t) in all {
                let w = scene.walls[*i];
                let r = w.thickness * 0.5;
                // o muro que outro desenha: o contorno é o dele
                let t = all[..=all.iter().position(|(k, _)| k == i).unwrap()]
                    .iter()
                    .rfind(|(_, t)| !t.outline.is_empty())
                    .map_or(t, |(_, t)| t);
                let n = t.outline.len();
                blocks += usize::from(n == 12);
                // o canto: de que lado de cada face está o ponto
                let inside = |p: (f32, f32)| {
                    (0..n).all(|k| {
                        let (a, b) = (t.outline[k], t.outline[(k + 1) % n]);
                        let size = (b.0 - a.0).hypot(b.1 - a.1);
                        ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)) / size >= -0.015
                    })
                };
                for turn in 0..72u8 {
                    let a = f32::from(turn) * 5.0_f32.to_radians();
                    let out = (a.cos() * r, a.sin() * r);
                    for end in [w.a, w.b] {
                        assert!(inside((end.0 + out.0, end.1 + out.1)), "{name}: {i}");
                    }
                }
                // o bloco tapa o vão entre as pontas dele, e mais nada
                let over = if n == 12 { r * 0.5 + 0.02 } else { r * 0.09 };
                let near = |c: (f32, f32), w: &Wall| {
                    let (dx, dz) = (w.b.0 - w.a.0, w.b.1 - w.a.1);
                    let along = ((c.0 - w.a.0) * dx + (c.1 - w.a.1) * dz) / (dx * dx + dz * dz);
                    let k = along.clamp(0.0, 1.0);
                    (c.0 - w.a.0 - dx * k).hypot(c.1 - w.a.1 - dz * k)
                };
                for &c in &t.outline {
                    let far = all.iter().map(|(k, _)| near(c, &scene.walls[*k]));
                    assert!(far.fold(f32::MAX, f32::min) <= r + over, "{name}: {i}");
                }
            }
        }
        assert!(trees > 150 && blocks > 30, "{trees}, {blocks}");
    }

    /// O muro de altura não sabida, o comprido e a porta continuam como sempre; o baixo é pedra, menos no cemitério, onde é túmulo.
    #[test]
    fn only_the_short_wall_of_known_height_is_round() {
        for (name, mut scene, all) in wild() {
            let stones = scene.soil.unwrap().grown == Grown::Stones;
            let rocky = [
                "Caverna",
                "Desfiladeiro",
                "Praia com rochedos",
                "Passo da montanha",
            ];
            assert_eq!(stones, rocky.contains(&name.as_str()), "{name}");
            assert!(
                all.iter()
                    .all(|(i, t)| t.tree == (!stones && scene.walls[*i].height >= TREE_M))
            );
            let rocks = all.iter().any(|(_, t)| !t.tree);
            assert!(name != "Cemitério" || !rocks);
            // o tronco caído e o muro comprido são caixas
            let long = |w: &Wall| (w.b.0 - w.a.0).hypot(w.b.1 - w.a.1) > 2.5 * w.thickness;
            assert!(all.iter().all(|(i, _)| !long(&scene.walls[*i])), "{name}");
            // a porta, por mais grossa que seja, também
            for i in 0..scene.walls.len() {
                if scene.look(i) != Look::Stone {
                    let door = &mut scene.walls[i];
                    (door.thickness, door.hides) = (9.0, true);
                    door.heights_cm = Some((0, 250));
                    assert!(scene.grown(i).is_none(), "{name}");
                }
            }
            for w in &mut scene.walls {
                w.heights_cm = None;
            }
            assert!(
                (0..scene.walls.len()).all(|i| scene.grown(i).is_none()),
                "{name}"
            );
        }
    }

    fn arts(n: usize) -> Vec<Art> {
        (0..n)
            .map(|i| Art {
                name: format!("criatura {i}"),
                width: if i % 3 == 0 { 400 } else { 600 },
                height: if i % 3 == 1 { 600 } else { 400 },
            })
            .collect()
    }

    #[test]
    fn the_scene_has_what_the_task_asks() {
        for n in [30, 60] {
            let s = fixed(n, &arts(60));
            assert_eq!(s.pieces.len(), n);
            assert_eq!(s.walls.len(), WALLS);
            let levels: std::collections::BTreeSet<i32> = s
                .regions
                .iter()
                .filter(|r| r.slope == Slope::Flat)
                .map(|r| (r.h0 * 10.0) as i32)
                .collect();
            assert_eq!(levels.len(), 3, "três níveis de chão");
            assert_eq!(
                s.regions.iter().filter(|r| r.slope != Slope::Flat).count(),
                2
            );
            assert!(s.areas.is_empty(), "a área sai da ferramenta, não da cena");
            let p = &s.pieces;
            assert!(p.iter().any(|q| q.side == 0) && p.iter().any(|q| q.side == 1));
            assert_eq!(p.iter().filter(|q| !q.standing).count(), 1);
            assert!(p.iter().all(|q| (100..=300).contains(&q.lift)));
            assert_ne!(p[2].side, p[3].side);
            assert_eq!(p[2].lift, p[3].lift, "um par de inimigos com a FAH igual");
            assert!(p.iter().any(|q| q.lift != p[0].lift));
            assert_eq!(p[1].reach, 200);
            assert_eq!(s.difficult.len(), 3);
        }
    }

    #[test]
    fn the_scene_is_the_same_every_time() {
        assert_eq!(fixed(60, &arts(60)), fixed(60, &arts(60)));
    }

    #[test]
    fn the_art_keeps_its_proportion() {
        for (w, h) in [(600, 400), (400, 600), (600, 600), (1, 1000)] {
            let (aw, ah) = art_size(w, h);
            let want = w as f32 / h as f32;
            assert!((aw / ah - want).abs() < 1e-4, "{w}x{h}: {aw}x{ah}");
            assert!(aw <= ART_BOX.0 + 1e-6 && ah <= ART_BOX.1 + 1e-6);
        }
    }

    #[test]
    fn pieces_stand_on_the_floor() {
        let s = fixed(60, &arts(60));
        for p in &s.pieces {
            assert!((p.pos.y - height_at(&s.regions, p.pos.x, p.pos.z)).abs() < 1e-5);
        }
        // O meio da rampa do térreo à plataforma fica a meia altura.
        assert!((height_at(&s.regions, 16.5, 6.0) - 0.75).abs() < 1e-5);
    }

    #[test]
    fn pieces_keep_away_from_ledges_and_their_cm_matches_the_foot() {
        let s = fixed(60, &arts(60));
        for p in &s.pieces {
            let (x, z) = (p.cm.0 as f32 / 100.0, p.cm.1 as f32 / 100.0);
            assert!((p.pos.x - x).abs() < 1e-5 && (p.pos.z - z).abs() < 1e-5);
            assert_ne!(p.dir, (0, 0));
            for &(a, b) in &s.ledges {
                assert!(
                    dist_to_segment((x, z), a, b) > 0.6,
                    "{:?} perto de {a:?}-{b:?}",
                    p.cm
                );
            }
        }
    }

    #[test]
    fn ramps_open_their_top_and_foot() {
        let l = ledges(&regions());
        // A beira oeste da plataforma de 1,5 m (x = 18) abre de z = 5 a 7,5, onde a rampa chega.
        let west: Vec<_> = l
            .iter()
            .filter(|((ax, _), (bx, _))| (*ax - 18.0).abs() < 1e-4 && (*bx - 18.0).abs() < 1e-4)
            .collect();
        assert!(
            west.iter()
                .all(|((_, s), (_, e))| *e <= 5.0 + 1e-4 || *s >= 7.5 - 1e-4),
            "{west:?}"
        );
        assert_eq!(west.len(), 2);
        // O pé da rampa (x = 14) não tem beira.
        assert!(
            !l.iter()
                .any(|((ax, _), (bx, _))| (*ax - 14.0).abs() < 1e-4 && (*bx - 14.0).abs() < 1e-4)
        );
    }

    #[test]
    fn dir_from_angle_is_reduced_and_points_the_right_way() {
        assert_eq!(dir_from_angle(0.0), (1, 0));
        assert_eq!(dir_from_angle(core::f32::consts::FRAC_PI_2), (0, 1));
        assert_eq!(dir_from_angle(core::f32::consts::FRAC_PI_4), (1, 1));
        assert_eq!(dir_from_angle(core::f32::consts::PI), (-1, 0));
    }
}
