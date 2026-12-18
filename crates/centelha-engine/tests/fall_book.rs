//! Cair contra o livro: as constantes de `fall` são as do capítulo Ações · Corpo e Movimento, e o Amortecer dá a
//! tabela que o livro mostra. Se alguém mudar o livro, este teste acusa.

use centelha_engine::fall::{
    CUSHION_DIFFICULTY, CUSHION_MARGIN_CM, CUSHION_SUCCESS_CM, CushionRoll, FALL_DAMAGE_CEILING,
    FALL_TABLE, cushioned_damage, table_damage,
};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn chapter() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../content/chapters/acoes-corpo-e-movimento.md");
    std::fs::read_to_string(path).unwrap_or_else(|_| bad("o capítulo não abriu"))
}

/// As linhas de tabela da seção que começa em `title`, até o próximo título.
fn table_rows(text: &str, title: &str) -> Vec<Vec<String>> {
    let start = text
        .find(title)
        .unwrap_or_else(|| bad("a seção não está no capítulo"));
    let body = &text[start + title.len()..];
    let end = body.find("\n#").unwrap_or(body.len());
    body[..end]
        .lines()
        .filter(|l| l.starts_with('|') && l.contains(" m |"))
        .map(|l| {
            l.trim_matches('|')
                .split('|')
                .map(|c| c.replace('*', "").trim().to_string())
                .collect()
        })
        .collect()
}

/// O primeiro número inteiro do texto.
fn first_number(cell: &str) -> i64 {
    let digits: String = cell
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().unwrap_or_else(|_| bad("célula sem número"))
}

#[test]
fn the_fall_table_is_the_book() {
    let text = chapter();
    let mut rows: Vec<(i32, u32)> = Vec::new();
    let mut ceiling = None;
    for row in table_rows(&text, "### O dano") {
        for pair in row.chunks(2) {
            let [height, damage] = pair else { continue };
            if height.is_empty() {
                continue;
            }
            let h = i32::try_from(first_number(height) * 100).unwrap_or(0);
            let d = u32::try_from(first_number(damage)).unwrap_or(0);
            rows.push((h, d));
            if let Some(at) = damage.find("teto em") {
                ceiling = Some(u32::try_from(first_number(&damage[at..])).unwrap_or(0));
            }
        }
    }
    rows.sort_unstable();
    assert_eq!(rows, FALL_TABLE.to_vec());
    assert_eq!(ceiling, Some(FALL_DAMAGE_CEILING));
    assert!(text.contains("| 300 m ou mais | **304**, teto em **355** |"));
}

#[test]
fn the_cushion_numbers_are_the_book() {
    let text = chapter();
    let rule = format!(
        "contra **Dificuldade {CUSHION_DIFFICULTY}**. O sucesso não tira dano bruto. Ele **tira {} metros da altura efetiva**, e cada Margem tira mais {}.",
        CUSHION_SUCCESS_CM / 100,
        CUSHION_MARGIN_CM / 100
    );
    assert!(text.contains(&rule), "a regra do Amortecer mudou no livro");
    assert!(
        text.contains(
            "Entre duas linhas da tabela, lê-se por interpolação, arredondando para baixo."
        )
    );
}

#[test]
fn the_cushion_gives_the_book_table() {
    let text = chapter();
    let rows = table_rows(&text, "### Amortecer");
    assert_eq!(rows.len(), 6, "a tabela do Amortecer mudou de tamanho");
    for row in rows {
        let h = i32::try_from(first_number(&row[0]) * 100).unwrap_or(0);
        let expect: Vec<u32> = row[1..]
            .iter()
            .map(|c| u32::try_from(first_number(c)).unwrap_or(0))
            .collect();
        let got = vec![
            cushioned_damage(h, CushionRoll::NotRolled),
            cushioned_damage(h, CushionRoll::Success { margins: 0 }),
            cushioned_damage(h, CushionRoll::Success { margins: 1 }),
            cushioned_damage(h, CushionRoll::Success { margins: 2 }),
        ];
        assert_eq!(got, expect, "{h} cm");
        assert_eq!(cushioned_damage(h, CushionRoll::Failed), expect[0]);
    }
}

#[test]
fn the_table_reads_between_the_lines_rounding_down() {
    assert_eq!(table_damage(199), 0);
    assert_eq!(table_damage(0), 0);
    assert_eq!(table_damage(-500), 0);
    assert_eq!(table_damage(200), 5);
    assert_eq!(table_damage(250), 6); // 5 + 2·50/100
    assert_eq!(table_damage(299), 6); // 5 + 2·99/100 = 6,98
    assert_eq!(table_damage(600), 13); // 11 + 5·100/200 = 13,5
    assert_eq!(table_damage(29_999), 303);
    assert_eq!(table_damage(30_000), 304);
    assert_eq!(table_damage(100_000), 304);
    assert_eq!(table_damage(i32::MAX), 304);
}

#[test]
fn the_damage_never_goes_down_with_the_height_nor_up_with_the_margins() {
    let mut before = 0;
    for h in -100..=31_000 {
        let d = table_damage(h);
        assert!(d >= before, "{h} cm: {d} < {before}");
        assert!(d <= FALL_DAMAGE_CEILING);
        before = d;
    }
    for h in (0..=31_000).step_by(37) {
        let mut last = cushioned_damage(h, CushionRoll::NotRolled);
        for margins in 0..12 {
            let d = cushioned_damage(h, CushionRoll::Success { margins });
            assert!(d <= last, "{h} cm, {margins} Margens");
            last = d;
        }
    }
    assert_eq!(
        cushioned_damage(i32::MAX, CushionRoll::Success { margins: u32::MAX }),
        0
    );
    assert_eq!(cushioned_damage(i32::MIN, CushionRoll::NotRolled), 0);
}
