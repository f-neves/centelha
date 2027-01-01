//! A planta pequena de um mapa pronto (tarefa 174): o chão, os níveis, o terreno difícil, os muros, as portas, as janelas, os
//! objetos e a escala, num SVG desenhado do próprio arquivo do mapa quando o site é gerado. As cores são as do papel, nos dois temas.

use std::fmt::Write as _;

use leptos::serde_json::{self, Value};

/// A tinta de um nível: mais claro para cima, mais azul para baixo, e cheia nos 4 m de altura ou nos 2 m de fundo.
fn tint(height: i64) -> String {
    let (to, part) = if height >= 0 {
        ([186, 140, 78], height * 100 / 400)
    } else {
        ([104, 134, 158], -height * 100 / 200)
    };
    // em centésimos da tinta cheia: o degrau de 30 cm já se distingue
    let share = if height == 0 {
        0
    } else {
        25 + part.min(100) * 3 / 4
    };
    let mut out = String::from("#");
    for (ground, full) in [226_i64, 217, 194].into_iter().zip(to) {
        let _ = write!(out, "{:02x}", ground + (full - ground) * share / 100);
    }
    out
}

fn number(v: &Value) -> i64 {
    v.as_i64().unwrap_or(0)
}

/// Os pontos no formato do SVG.
fn points(list: &Value) -> String {
    list.as_array()
        .into_iter()
        .flatten()
        .map(|p| format!("{},{}", p[0], p[1]))
        .collect::<Vec<_>>()
        .join(" ")
}

/// O SVG do mapa `text`, com `title` como nome. `None` se o texto não é um mapa.
pub(super) fn svg(text: &str, title: &str) -> Option<String> {
    let map: Value = serde_json::from_str(text).ok()?;
    let (w, h) = (map["largura"].as_i64()?, map["altura"].as_i64()?);
    // a faixa de baixo é da escala
    let (unit, foot) = (w.max(h) / 100, w.max(h) / 11);
    let mut out = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {}" role="img"><title>{title}</title><defs><pattern id="d" width="{p}" height="{p}" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="{s}" height="{p}" fill="#4f3a1e" fill-opacity=".38"/></pattern>"##,
        h + foot,
        p = unit * 2,
        s = unit * 3 / 4,
    );
    let regions = map["regioes"].as_array()?;
    let mut floors = String::new();
    let mut hard = String::new();
    for (i, r) in regions.iter().enumerate() {
        let shape = points(&r["pontos"]);
        if r["tipo"] == "terreno-dificil" {
            let _ = write!(hard, r#"<polygon points="{shape}" fill="url(#d)"/>"#);
            continue;
        }
        let fill = if let Some(ramp) = r.get("rampa") {
            let (a, b) = (&ramp["de"], &ramp["ate"]);
            let _ = write!(
                out,
                r#"<linearGradient id="r{i}" gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}"><stop stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient>"#,
                a[0],
                a[1],
                b[0],
                b[1],
                tint(number(&a[2])),
                tint(number(&b[2])),
            );
            format!("url(#r{i})")
        } else {
            tint(number(&r["altura"]))
        };
        let _ = write!(floors, r#"<polygon points="{shape}" fill="{fill}"/>"#);
    }
    let _ = write!(
        out,
        r##"</defs><rect width="{w}" height="{}" fill="#f3ecda"/>{floors}{hard}"##,
        h + foot
    );
    for wall in map["muros"].as_array()? {
        let (a, b) = (&wall["de"], &wall["ate"]);
        // o que não passa do peito de quem está no térreo é cobertura, mais clara
        let low = wall["topo"].as_i64().is_some_and(|z| z <= 130);
        let color = match wall["tipo"].as_str() {
            Some("porta") => "#b5651d",
            Some("janela") => "#3f86b5",
            _ if low => "#8d8069",
            _ => "#3a3226",
        };
        let thick = wall["espessura"].as_i64()?.max(unit * 2 / 3);
        let _ = write!(
            out,
            r#"<path d="M{} {}L{} {}" stroke="{color}" stroke-width="{thick}"/>"#,
            a[0], a[1], b[0], b[1]
        );
    }
    for object in map["objetos"].as_array().into_iter().flatten() {
        let shape = points(&object["pontos"]);
        let _ = write!(
            out,
            r##"<polygon points="{shape}" fill="#a9906a" stroke="#3a3226" stroke-width="{}"/>"##,
            unit / 3
        );
    }
    let (x, y) = (unit * 3, h + foot * 2 / 3);
    let _ = write!(
        out,
        r##"<path d="M0 {h}H{w}" stroke="#3a3226" stroke-width="{line}"/><path d="M{x} {y}h500m-500 -{tick}v{tick}m500 0v-{tick}" fill="none" stroke="#3a3226" stroke-width="{line}"/><text x="{}" y="{y}" font-family="serif" font-size="{}" fill="#3a3226">5 m</text></svg>"##,
        x + 500 + unit * 2,
        foot * 3 / 5,
        line = unit / 2,
        tick = foot / 3,
    );
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALL: &str = include_str!("../../art/grid/mapas/salao-com-galeria.json");

    /// A planta tem uma forma por piso, por terreno, por objeto e por muro do arquivo, e diz a escala.
    #[test]
    fn the_plan_draws_every_part_of_the_file() {
        for m in super::super::ready_maps::all() {
            let map: Value = serde_json::from_str(m.text).unwrap();
            let s = svg(m.text, m.id).unwrap();
            let count = |k: &str| map[k].as_array().map_or(0, Vec::len);
            let shapes = count("regioes") + count("objetos");
            assert_eq!(s.matches("<polygon ").count(), shapes, "{}", m.id);
            assert_eq!(s.matches("<path ").count(), count("muros") + 2, "{}", m.id);
            assert!(s.contains(">5 m</text>") && s.contains("h500"), "{}", m.id);
            assert!(s.len() < 40_000, "{}: {} bytes", m.id, s.len());
        }
    }

    #[test]
    fn heights_doors_and_ramps_have_their_own_look() {
        let s = svg(HALL, "Salão").unwrap();
        assert_eq!(s.matches("<linearGradient ").count(), 2);
        assert!(s.contains("#b5651d") && s.contains(&tint(250)));
        assert_ne!(tint(0), tint(30));
        assert_ne!(tint(-100), tint(100));
        assert_ne!(tint(-100), tint(-300));
        assert!(svg("{}", "").is_none() && svg("", "").is_none());
    }
}
