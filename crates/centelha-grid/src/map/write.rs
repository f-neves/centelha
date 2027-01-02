//! A escrita do `mapa.json`, do Mestre e dos jogadores (a versão dos jogadores está em `players`).

use super::{DoorMake, DoorState, Map, Opener, OpeningKind, RegionKind};
use crate::ground::Slope;
use crate::json::text;
use crate::path::Wall;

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
    /// O `mapa.json` deste mapa, completo, na versão em que foi lido (o Mestre). Lê de volta o mesmo mapa.
    pub fn to_json(&self) -> String {
        self.write(self.version)
    }

    pub(super) fn write(&self, version: i64) -> String {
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
                // só no chão montado do que se viu: o texto serve para o hash, e a leitura o recusa
                Some(Slope::Plane(p)) => {
                    out.push_str(&format!(",\"plano\":[{},{},{},{}]", p.a, p.b, p.c, p.d));
                }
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
            if let Some(z) = r.ceiling {
                out.push_str(&format!(",\"teto\":{z}"));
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
                        let (make, usual) = (o.make, DoorMake::usual(o.kind));
                        if make.material != usual.material {
                            out.push_str(&format!(",\"material\":\"{}\"", make.material.word()));
                        }
                        if let Some(own) = make.own {
                            let (absorption, life) = (own.absorption, own.life);
                            out.push_str(&format!(",\"absorcao\":{absorption},\"vida\":{life}"));
                        }
                        if make.locked {
                            out.push_str(",\"trancada\":true");
                        }
                        if make.key {
                            out.push_str(",\"chave\":true");
                        }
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
        out.push(']');
        for (i, o) in self.objects.iter().enumerate() {
            out.push_str(if i == 0 { ",\"objetos\":[" } else { "," });
            out.push_str(&format!("{{\"tipo\":\"{}\",\"pontos\":", o.kind.word()));
            points(&mut out, &o.outline);
            out.push_str(&format!(",\"altura\":{}", o.height));
            if let Some(kg) = o.own_weight {
                out.push_str(&format!(",\"peso\":{kg}"));
            }
            if let Some(own) = o.own {
                let (absorption, life) = (own.absorption, own.life);
                out.push_str(&format!(",\"absorcao\":{absorption},\"vida\":{life}"));
            }
            out.push('}');
        }
        out.push_str(if self.objects.is_empty() { "}" } else { "]}" });
        out
    }
}
