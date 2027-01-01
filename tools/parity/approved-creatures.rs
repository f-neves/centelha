//! Trechos aprovados nas fontes e nos arquivos publicados das criaturas.

use super::Value;

pub(crate) const CHANGES: &str = include_str!("approved-changes.json");

/// Repõe o trecho da referência em memória para que o comparador confira
/// também o restante do campo e do arquivo. Um trecho aprovado ausente falha.
/// Quando `before` e `after` não são texto, o campo inteiro é o valor aprovado.
pub(crate) fn restore(id: &str, changes: &Value, surface: &str, creature: &mut Value) {
    for change in changes.as_array().unwrap() {
        let question = &change["question"];
        let (before, after) = (&change["before"], &change["after"]);
        for path in change[surface].as_array().unwrap() {
            let path = path.as_str().unwrap();
            let field = creature
                .pointer_mut(path)
                .unwrap_or_else(|| panic!("decisão {question}: falta {id}{path}"));
            let (Some(before), Some(after)) = (before.as_str(), after.as_str()) else {
                assert_eq!(
                    field, after,
                    "decisão {question}: esperava o valor aprovado em {id}{path}"
                );
                *field = before.clone();
                continue;
            };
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
