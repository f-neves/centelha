//! Para onde a pessoa vai depois de entrar (`?proximo=`).
//!
//! O site atual aceita o `proximo` que começa com `/` e o cola atrás da origem
//! (`entrar.astro:71 a 72`). O link da página pode vir de fora (do e-mail, de
//! um endereço compartilhado), então aqui a regra é mais estreita: **só caminho
//! interno do site**. Endereço de outro site, caminho de outro projeto no mesmo
//! domínio, `//host`, barra invertida e caracteres de controle são recusados, e
//! a pessoa cai na página padrão.

/// A página de destino quando não há `proximo` ou ele é recusado: o início do
/// site. (O site atual manda para "Mesas"; a página `mesas/` ainda não existe
/// no Rust, e a troca é esta constante, quando a tela das mesas entrar.)
pub const DEFAULT_AFTER_LOGIN: &str = "";

/// O caminho base com uma barra no começo e uma no fim (`/centelha/`; `/` na raiz).
#[must_use]
pub fn normalize_base(base: &str) -> String {
    let inner = base.trim_matches('/');
    if inner.is_empty() {
        "/".to_owned()
    } else {
        format!("/{inner}/")
    }
}

/// O `proximo` que vale: o caminho (com a consulta e o fragmento) de uma página
/// **deste** site, ou nada. `raw` é o valor já decodificado, como a página o lê.
#[must_use]
pub fn safe_next(raw: Option<&str>, base: &str) -> Option<String> {
    let raw = raw?;
    if raw.is_empty() || raw.chars().any(|c| c.is_control() || c == '\\') {
        return None;
    }
    // `//host` e `/\host` são endereços de outro site; o resto precisa ser caminho
    if !raw.starts_with('/') || raw.starts_with("//") {
        return None;
    }
    let base = normalize_base(base);
    let path = raw.split(['?', '#']).next().unwrap_or("");
    // dentro do site: é o caminho base (com ou sem a barra do fim) ou algo sob ele
    let inside = path == base.trim_end_matches('/') || path.starts_with(&base);
    if !inside && base != "/" {
        return None;
    }
    // sair do site por `..` (ou pela forma codificada dele)
    let lower = path.to_ascii_lowercase();
    if lower.contains("%2e") || lower.contains("%2f") || path.split('/').any(|s| s == "..") {
        return None;
    }
    Some(raw.to_owned())
}

/// O endereço da página que o link do e-mail abre: `entrar/`, sem consulta (o
/// servidor só aceita o retorno em endereços de uma lista, e o destino fica
/// guardado no navegador, não no endereço).
#[must_use]
pub fn return_url(origin: &str, base: &str) -> String {
    format!(
        "{}{}entrar/",
        origin.trim_end_matches('/'),
        normalize_base(base)
    )
}

/// Para onde ir depois de entrar: o `proximo` que vale, ou a página padrão.
#[must_use]
pub fn destination(raw: Option<&str>, base: &str) -> String {
    safe_next(raw, base).unwrap_or_else(|| format!("{}{DEFAULT_AFTER_LOGIN}", normalize_base(base)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "/centelha/";

    #[test]
    fn the_base_is_normalized() {
        assert_eq!(normalize_base("/centelha/"), "/centelha/");
        assert_eq!(normalize_base("centelha"), "/centelha/");
        assert_eq!(normalize_base("/"), "/");
        assert_eq!(normalize_base(""), "/");
    }

    #[test]
    fn a_page_of_the_site_is_accepted_as_it_came() {
        for ok in [
            "/centelha/",
            "/centelha",
            "/centelha/mesas/",
            "/centelha/ficha/?id=7",
            "/centelha/mesas/?aba=pers#topo",
            "/centelha/regras/combate/#golpe",
        ] {
            assert_eq!(safe_next(Some(ok), BASE).as_deref(), Some(ok), "{ok}");
        }
    }

    #[test]
    fn an_address_from_outside_is_refused() {
        for bad in [
            "https://exemplo.invalid/",
            "http://exemplo.invalid/centelha/",
            "//exemplo.invalid/centelha/",
            "///exemplo.invalid",
            " //exemplo.invalid",
            "/ //exemplo.invalid",
            "/\\exemplo.invalid",
            "\\\\exemplo.invalid",
            "javascript:alert(1)",
            "data:text/html,x",
            "mesas/",
            "centelha/mesas/",
            "",
        ] {
            assert_eq!(safe_next(Some(bad), BASE), None, "{bad}");
        }
        assert_eq!(safe_next(None, BASE), None);
    }

    #[test]
    fn another_project_on_the_same_domain_is_refused() {
        for bad in ["/outro/", "/centelhax/", "/centelha-velho/mesas/", "/"] {
            assert_eq!(safe_next(Some(bad), BASE), None, "{bad}");
        }
    }

    #[test]
    fn climbing_out_of_the_base_is_refused() {
        for bad in [
            "/centelha/../outro/",
            "/centelha/mesas/../../outro/",
            "/centelha/%2e%2e/outro/",
            "/centelha/%2E%2E/outro/",
            "/centelha/a%2fb",
        ] {
            assert_eq!(safe_next(Some(bad), BASE), None, "{bad}");
        }
        // `..` na consulta não é caminho
        assert!(safe_next(Some("/centelha/ficha/?de=../x"), BASE).is_some());
    }

    #[test]
    fn control_characters_are_refused() {
        for bad in [
            "/centelha/\n",
            "/centelha/\r\nLocation: x",
            "/centelha/\t",
            "/centelha/\u{0}",
            "/centelha/\u{7f}",
        ] {
            assert_eq!(safe_next(Some(bad), BASE), None, "{bad:?}");
        }
    }

    #[test]
    fn on_the_root_any_path_of_the_site_goes() {
        assert_eq!(safe_next(Some("/mesas/"), "/").as_deref(), Some("/mesas/"));
        assert_eq!(safe_next(Some("//x"), "/"), None);
        // na raiz, a barra invertida é o que impede `/\host` (o navegador a lê como `/`)
        assert_eq!(safe_next(Some("/\\exemplo.invalid"), "/"), None);
        assert_eq!(safe_next(Some("/a/../b"), "/"), None);
    }

    #[test]
    fn the_destination_falls_back_to_the_start_of_the_site() {
        assert_eq!(
            destination(Some("/centelha/mesas/"), BASE),
            "/centelha/mesas/"
        );
        assert_eq!(
            destination(Some("https://exemplo.invalid/"), BASE),
            "/centelha/"
        );
        assert_eq!(destination(None, BASE), "/centelha/");
        assert_eq!(destination(None, "/"), "/");
    }

    #[test]
    fn the_return_page_has_no_query() {
        assert_eq!(
            return_url("https://exemplo.invalid", "/centelha/"),
            "https://exemplo.invalid/centelha/entrar/"
        );
        assert_eq!(
            return_url("https://exemplo.invalid/", "centelha"),
            "https://exemplo.invalid/centelha/entrar/"
        );
        assert_eq!(
            return_url("http://localhost:4321", "/"),
            "http://localhost:4321/entrar/"
        );
    }
}
