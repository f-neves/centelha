//! A escrita do `mapa.json` e a versão do mapa para os jogadores (CB12, R63, pergunta 116).
//!
//! O mapa sai em duas versões: a do Mestre, completa, e a dos jogadores, que é a que vai ao navegador deles. Na
//! dos jogadores a porta secreta chega como um muro comum: sem `tipo`, `estado`, `secreta` nem `quem_abre`, com
//! `tapa: true`, no mesmo lugar da lista, com a mesma espessura e as mesmas alturas. As outras aberturas
//! (a porta que todos veem e a janela) seguem como estão, com o `quem_abre` que diz a quem a tela deixa tentar
//! abrir. Revelar a porta secreta é um evento da mesa, que manda o trecho novo; o estado das portas na partida
//! é da mesa, não do mapa.

use super::{DoorState, Map, Opener, OpeningKind, RegionKind};
use crate::ground::Slope;
use crate::path::Wall;

/// Escreve um texto de JSON: aspas, barra invertida e controles escapados, o resto como está.
fn text(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Escreve `[x, y]`.
fn xy(out: &mut String, p: crate::Point) {
    out.push_str(&format!("[{},{}]", p.x(), p.y()));
}

/// Escreve a lista de pontos.
fn points(out: &mut String, list: &[crate::Point]) {
    out.push('[');
    for (i, p) in list.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        xy(out, *p);
    }
    out.push(']');
}

/// Escreve a rampa, o `de` e o `ate` com a altura de cada ponta.
fn ramp_end(out: &mut String, p: crate::Point, z: i32) {
    out.push_str(&format!("[{},{},{}]", p.x(), p.y(), z));
}

/// As duas pontas de um muro ou beira, e o resto de cada campo vai depois.
fn ends(out: &mut String, w: &Wall) {
    out.push_str("{\"de\":");
    xy(out, w.a());
    out.push_str(",\"ate\":");
    xy(out, w.b());
}

impl Map {
    /// A versão do mapa para os jogadores (CB12): cada porta secreta vira um muro comum, que tapa, e sai da lista
    /// das aberturas. O resto fica igual, e os índices dos muros não mudam (a mesa guarda os estados por eles).
    /// Num mapa sem porta secreta, o resultado é igual ao mapa.
    pub fn for_players(&self) -> Self {
        let mut players = self.clone();
        players.openings.retain(|o| !o.secret());
        players
    }

    /// O `mapa.json` da versão dos jogadores, o que vai ao navegador deles: o texto de `for_players` escrito.
    /// Sem nenhuma abertura sobrando, o arquivo sai na versão 3 (a 4 só existe por causa delas), para a versão
    /// não dizer que o mapa tinha porta secreta.
    pub fn players_json(&self) -> String {
        let players = self.for_players();
        let version = if players.openings.is_empty() {
            players.version.min(3)
        } else {
            players.version
        };
        players.write(version)
    }

    /// O `mapa.json` deste mapa, completo, na versão em que foi lido (o Mestre). Lê de volta o mesmo mapa.
    pub fn to_json(&self) -> String {
        self.write(self.version)
    }

    fn write(&self, version: i64) -> String {
        let mut out = format!("{{\"version\":{version},\"nome\":");
        text(&mut out, &self.name);
        out.push_str(",\"fonte\":");
        text(&mut out, &self.source);
        out.push_str(",\"licenca\":");
        text(&mut out, &self.license);
        out.push_str(&format!(
            ",\"largura\":{},\"altura\":{},\"regioes\":[",
            self.width, self.height
        ));
        for (i, r) in self.regions.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let kind = match r.kind {
                RegionKind::Floor => "piso",
                RegionKind::Difficult => "terreno-dificil",
            };
            out.push_str(&format!("{{\"tipo\":\"{kind}\",\"pontos\":"));
            points(&mut out, &r.points);
            match r.slope {
                None => {}
                Some(Slope::Flat(z)) => out.push_str(&format!(",\"altura\":{z}")),
                Some(Slope::Ramp {
                    from,
                    z_from,
                    to,
                    z_to,
                }) => {
                    out.push_str(",\"rampa\":{\"de\":");
                    ramp_end(&mut out, from, z_from);
                    out.push_str(",\"ate\":");
                    ramp_end(&mut out, to, z_to);
                    out.push('}');
                }
            }
            out.push('}');
        }
        out.push_str("],\"muros\":[");
        for (i, w) in self.walls.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            ends(&mut out, w);
            out.push_str(&format!(",\"espessura\":{}", w.thickness()));
            match self.openings.binary_search_by_key(&i, |o| o.wall) {
                Ok(k) => {
                    if let Some(o) = self.openings.get(k) {
                        let kind = match o.kind {
                            OpeningKind::Door => "porta",
                            OpeningKind::Window => "janela",
                        };
                        let state = match o.initial {
                            DoorState::Open => "aberta",
                            DoorState::Closed => "fechada",
                        };
                        let who = match o.opener {
                            Opener::Master => "mestre",
                            Opener::Everyone => "todos",
                        };
                        out.push_str(&format!(
                            ",\"tipo\":\"{kind}\",\"estado\":\"{state}\",\"secreta\":{},\"quem_abre\":\"{who}\"",
                            o.secret
                        ));
                    }
                }
                Err(_) => {
                    let hides = self.hides.get(i).copied().unwrap_or(true);
                    out.push_str(&format!(",\"tapa\":{hides}"));
                }
            }
            if w.base != i32::MIN {
                out.push_str(&format!(",\"base\":{}", w.base));
            }
            if w.top != i32::MAX {
                out.push_str(&format!(",\"topo\":{}", w.top));
            }
            out.push('}');
        }
        out.push_str("],\"beiras\":[");
        for (i, w) in self.edges.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            ends(&mut out, w);
            out.push('}');
        }
        out.push_str("]}");
        out
    }
}
