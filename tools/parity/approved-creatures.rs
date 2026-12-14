//! Trechos aprovados nas fontes e nos arquivos publicados das criaturas.

use super::Value;

pub(crate) const CHANGES: &str = include_str!("approved-changes.json");

/// Repõe o trecho da referência em memória para que o comparador confira
/// também o restante do campo e do arquivo. Um trecho aprovado ausente falha.
pub(crate) fn restore(id: &str, changes: &Value, surface: &str, creature: &mut Value) {
    for change in changes.as_array().unwrap() {
        let question = &change["question"];
        let before = change["before"].as_str().unwrap();
        let after = change["after"].as_str().unwrap();
        for path in change[surface].as_array().unwrap() {
            let path = path.as_str().unwrap();
            let field = creature
                .pointer_mut(path)
                .unwrap_or_else(|| panic!("decisão {question}: falta {id}{path}"));
            let text = field.as_str().unwrap();
            assert_eq!(
                text.matches(after).count(),
                1,
                "decisão {question}: esperava o trecho aprovado em {id}{path}"
            );
            *field = Value::String(text.replacen(after, before, 1));
        }
    }
}
