//! As contas do seletor de cor de `configuracoes/`.
#![allow(
    clippy::unwrap_used,
    clippy::float_cmp,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use centelha_telas::preferencias::color::{Format, Hsv, parse, typed};

const NONE: Hsv = Hsv {
    h: 0.0,
    s: 0.0,
    v: 0.0,
};

fn read(s: &str) -> Option<String> {
    parse(s, NONE).map(Hsv::hex)
}

#[test]
fn every_color_comes_back() {
    let steps: Vec<u8> = (0..=255).step_by(5).collect();
    for &r in &steps {
        for &g in &steps {
            for &b in &steps {
                let c = Hsv::from_rgb([r, g, b], NONE);
                assert_eq!(c.rgb(), [r, g, b], "pela área e a faixa");
                let [h, s, l] = c.hsl();
                assert_eq!(Hsv::from_hsl(h, s, l, NONE).rgb(), [r, g, b], "pelo HSL");
                assert_eq!(read(&c.hex()), Some(c.hex()));
                assert_eq!(read(&c.text(Format::Rgb)), Some(c.hex()));
            }
        }
    }
}

#[test]
fn known_colors_in_the_three_formats() {
    for (hex, rgb, hsl) in [
        ("#000000", "rgb(0, 0, 0)", "hsl(0, 0%, 0%)"),
        ("#ffffff", "rgb(255, 255, 255)", "hsl(0, 0%, 100%)"),
        ("#808080", "rgb(128, 128, 128)", "hsl(0, 0%, 50%)"),
        ("#ff0000", "rgb(255, 0, 0)", "hsl(0, 100%, 50%)"),
        ("#00ff00", "rgb(0, 255, 0)", "hsl(120, 100%, 50%)"),
        ("#0000ff", "rgb(0, 0, 255)", "hsl(240, 100%, 50%)"),
        ("#336699", "rgb(51, 102, 153)", "hsl(210, 50%, 40%)"),
    ] {
        let c = parse(hex, NONE).unwrap();
        assert_eq!(c.text(Format::Hex), hex);
        assert_eq!(c.text(Format::Rgb), rgb);
        assert_eq!(c.text(Format::Hsl), hsl);
        assert_eq!(read(rgb).as_deref(), Some(hex));
        assert_eq!(read(hsl).as_deref(), Some(hex));
    }
}

/// O inteiro digitado em HSL é o que o campo segue mostrando, mesmo quando o `#rrggbb` mais próximo daria outro.
#[test]
fn typed_hsl_stays_as_typed() {
    for h in (0..360).step_by(7) {
        for s in (1..=100).step_by(9) {
            for l in (1..100).step_by(7) {
                let want = [h.to_string(), s.to_string(), l.to_string()];
                let c = typed(Format::Hsl, 0, &want, NONE).unwrap();
                assert_eq!(c.fields(Format::Hsl), want);
            }
        }
    }
}

#[test]
fn gray_and_black_keep_the_hue() {
    let teal = parse("#1a8f8a", NONE).unwrap();
    assert!(teal.h > 170.0);
    for gray in ["#808080", "#ffffff", "#000000"] {
        let c = parse(gray, teal).unwrap();
        assert_eq!((c.hex().as_str(), c.h), (gray, teal.h));
    }
    assert_eq!(parse("#000", teal).unwrap().s, teal.s, "o ponto não pula");
    assert_eq!(parse("hsl(200, 0%, 50%)", teal).unwrap().h, 200.0);
}

#[test]
fn accepts_the_usual_ways_of_writing() {
    for (raw, hex) in [
        ("#abc", "#aabbcc"),
        ("  #AABBCC ", "#aabbcc"),
        ("aabbcc", "#aabbcc"),
        ("#aabbcc;", "#aabbcc"),
        ("rgb(1 2 3)", "#010203"),
        ("RGB(1,2,3)", "#010203"),
        ("rgba(1, 2, 3, 1)", "#010203"),
        ("rgb(1 2 3 / 100%)", "#010203"),
        ("hsl(210deg 50% 40%)", "#336699"),
        ("hsl(-150, 50%, 40%)", "#336699"),
        ("hsl(570, 50, 40)", "#336699"),
    ] {
        assert_eq!(read(raw).as_deref(), Some(hex), "{raw}");
    }
}

#[test]
fn refuses_what_is_not_a_solid_color() {
    for raw in [
        "",
        "#",
        "#ab",
        "#abcd",
        "#aabbccdd",
        "#ggg",
        "azul",
        "é",
        "rgb(1,2)",
        "rgb(1,2,3",
        "rgb(256,0,0)",
        "rgb(-1,0,0)",
        "rgb(1,2,3,0.5)",
        "rgb(1e2,0,0)",
        "rgb(inf,0,0)",
        "hsl(0,101%,50%)",
        "hsl(nan,1%,1%)",
        "hwb(0 0% 0%)",
    ] {
        assert_eq!(read(raw), None, "{raw}");
    }
}

#[test]
fn a_whole_color_works_in_any_field() {
    let v = |a: &str, b: &str, c: &str| [a.to_owned(), b.to_owned(), c.to_owned()];
    for f in [Format::Rgb, Format::Hsl] {
        for whole in ["#336699", "rgb(51, 102, 153)", "hsl(210, 50%, 40%)"] {
            let got = typed(f, 1, &v("9", whole, "9"), NONE).unwrap();
            assert_eq!(got.hex(), "#336699", "{whole} em {}", f.name());
        }
    }
    let hex = typed(Format::Hex, 0, &["hsl(210, 50%, 40%)".to_owned()], NONE);
    assert_eq!(hex.unwrap().hex(), "#336699");
    assert_eq!(typed(Format::Rgb, 0, &v("300", "0", "0"), NONE), None);
    assert_eq!(typed(Format::Rgb, 0, &v("", "0", "0"), NONE), None);
    let rgb = typed(Format::Rgb, 2, &v("51", "102", "153"), NONE).unwrap();
    assert_eq!(rgb.fields(Format::Rgb), ["51", "102", "153"]);
}
