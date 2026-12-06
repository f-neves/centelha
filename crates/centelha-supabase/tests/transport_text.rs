//! O texto de um erro de rede do navegador: o `String(err)` do JavaScript. Os
//! valores esperados foram tirados do Node (`const e = new Error(m); e.name = n;
//! String(e)`); o do Chrome numa falha de rede é `TypeError: Failed to fetch`, que a
//! prova no navegador (`trabalho/backend/sonda061`) confere contra o `fetch` de verdade.

use centelha_supabase::js_error_text;

#[test]
fn it_writes_the_error_the_way_javascript_does() {
    for (name, message, want) in [
        ("TypeError", "Failed to fetch", "TypeError: Failed to fetch"),
        ("TypeError", "", "TypeError"),
        ("", "Failed to fetch", "Failed to fetch"),
        ("", "", ""),
        (
            "AbortError",
            "The user aborted a request.",
            "AbortError: The user aborted a request.",
        ),
        (
            "NetworkError",
            "A network error occurred.",
            "NetworkError: A network error occurred.",
        ),
        ("Ç", "é: x", "Ç: é: x"),
    ] {
        assert_eq!(js_error_text(name, message), want, "{name:?} {message:?}");
    }
}
