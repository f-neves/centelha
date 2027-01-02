//! Os transportes de verdade: o `fetch` do navegador (pelo `gloo-net`) no
//! WebAssembly, e o `reqwest` no nativo.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;

use crate::Error;
#[cfg(target_arch = "wasm32")]
use crate::http::Lock;
use crate::http::{Method, Request, Response, Transport};

/// O texto de um erro de rede do navegador como o site atual o mostra: o
/// `String(err)` do JavaScript, que é o `Error.prototype.toString`: o nome, dois
/// pontos e a mensagem (`TypeError: Failed to fetch` no Chrome quando o servidor
/// não responde); só a mensagem se o nome é vazio, só o nome se a mensagem é vazia.
/// É o mesmo texto que o `postgrest-js` põe em `error.message` numa falha de rede
/// (`${name}: ${message}`). O auth-js escreve só a mensagem (`Failed to fetch`):
/// quem mostra o erro do login decide qual dos dois quer.
pub fn js_error_text(name: &str, message: &str) -> String {
    match (name.is_empty(), message.is_empty()) {
        (true, _) => message.to_owned(),
        (false, true) => name.to_owned(),
        (false, false) => format!("{name}: {message}"),
    }
}

/// O erro do `gloo-net` como `Error::Transport`: o erro do JavaScript com o nome e a
/// mensagem separados (cada biblioteca do site escreve de um jeito), e os outros
/// pelo texto do próprio erro, com o nome vazio.
#[cfg(target_arch = "wasm32")]
fn network_error(e: &gloo_net::Error) -> Error {
    // (o `gloo_net::Error` ganha uma variante a mais quando outro crate liga a feature `json`)
    if let gloo_net::Error::JsError(js) = e {
        Error::Transport {
            name: js.name.clone(),
            message: js.message.clone(),
        }
    } else {
        Error::transport(e.to_string())
    }
}

/// O `fetch` do navegador.
#[cfg(target_arch = "wasm32")]
#[derive(Debug, Clone, Copy, Default)]
pub struct FetchTransport;

/// Manda o pedido, e devolve a resposta ainda sem o corpo.
#[cfg(target_arch = "wasm32")]
async fn fetched(request: Request) -> Result<gloo_net::http::Response, Error> {
    use gloo_net::http::{Method as M, RequestBuilder};
    let method = match request.method {
        Method::Get => M::GET,
        Method::Head => M::HEAD,
        Method::Post => M::POST,
        Method::Patch => M::PATCH,
        Method::Put => M::PUT,
        Method::Delete => M::DELETE,
    };
    let mut b = RequestBuilder::new(&request.url).method(method);
    for (k, v) in &request.headers {
        b = b.header(k, v);
    }
    let req = match (request.bytes, request.body) {
        (Some(bytes), _) => b.body(js_sys::Uint8Array::from(bytes.as_slice())),
        (None, Some(body)) => b.body(body),
        (None, None) => b.build(),
    }
    .map_err(|e| network_error(&e))?;
    req.send().await.map_err(|e| network_error(&e))
}

#[cfg(target_arch = "wasm32")]
impl Transport for FetchTransport {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        let r = fetched(request).await?;
        let headers = r
            .headers()
            .entries()
            .map(|(k, v)| (k.to_ascii_lowercase(), v))
            .collect();
        let status = r.status();
        let body = r.text().await.map_err(|e| network_error(&e))?;
        Ok(Response {
            status,
            headers,
            body,
        })
    }

    async fn send_for_bytes(&self, request: Request) -> Result<(u16, Vec<u8>), Error> {
        let r = fetched(request).await?;
        let bytes = r.binary().await.map_err(|e| network_error(&e))?;
        Ok((r.status(), bytes))
    }

    async fn sleep(&self, ms: f64) {
        // `setTimeout(resolve, ms)` do navegador (`window` ou o escopo do trabalhador). Sem o
        // `setTimeout`, ou se a chamada falhar, a promessa resolve na hora (a tentativa segue sem
        // espera): uma leitura nunca fica pendurada por causa do relógio.
        let promise = js_sys::Promise::new(&mut |resolve, _reject| {
            let scheduled = js_sys::Reflect::get(&js_sys::global(), &"setTimeout".into())
                .ok()
                .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
                .is_some_and(|f| {
                    f.call2(&wasm_bindgen::JsValue::NULL, &resolve, &ms.into())
                        .is_ok()
                });
            if !scheduled {
                let _ = resolve.call0(&wasm_bindgen::JsValue::NULL);
            }
        });
        let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
    }

    async fn lock(&self, name: &str) -> Lock {
        use js_sys::{Array, Function, Promise, Reflect};
        use wasm_bindgen::JsValue;
        use wasm_bindgen::closure::Closure;

        let field = |of: &JsValue, name: &str| Reflect::get(of, &name.into()).ok();
        let locks = field(&js_sys::global(), "navigator").and_then(|n| field(&n, "locks"));
        let Some((locks, request)) = locks.and_then(|l| {
            let request = field(&l, "request")?.dyn_into::<Function>().ok()?;
            Some((l, request))
        }) else {
            return Lock::default();
        };
        // a vez dura enquanto `held` não se resolve. Quem desiste antes de ela chegar já a resolveu: ela passa direto
        let mut release = None;
        let held = Promise::new(&mut |resolve, _| release = Some(resolve));
        let lock = Lock::new(move || {
            if let Some(release) = release {
                let _ = release.call0(&JsValue::NULL);
            }
        });
        let mut asked = JsValue::UNDEFINED;
        let granted = Promise::new(&mut |resolve, _| {
            let held = held.clone();
            let turn = Closure::once_into_js(move |_: JsValue| -> JsValue {
                let _ = resolve.call0(&JsValue::NULL);
                held.into()
            });
            // sem o pedido, `asked` fica sem valor, e a corrida abaixo acaba na hora
            asked = request
                .call2(&locks, &name.into(), &turn)
                .unwrap_or(JsValue::UNDEFINED);
        });
        // o pedido que o navegador recusa também acaba a corrida: segue sem a vez
        let first = Promise::race(&Array::of2(&granted, &asked));
        let _ = wasm_bindgen_futures::JsFuture::from(first).await;
        lock
    }
}

/// O `reqwest` (nativo, com `rustls`).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Default)]
pub struct ReqwestTransport {
    client: reqwest::Client,
}

#[cfg(not(target_arch = "wasm32"))]
impl ReqwestTransport {
    pub fn new() -> Self {
        Self::default()
    }

    /// Manda o pedido, e devolve a resposta ainda sem o corpo.
    async fn sent(&self, request: Request) -> Result<reqwest::Response, Error> {
        let method = match request.method {
            Method::Get => reqwest::Method::GET,
            Method::Head => reqwest::Method::HEAD,
            Method::Post => reqwest::Method::POST,
            Method::Patch => reqwest::Method::PATCH,
            Method::Put => reqwest::Method::PUT,
            Method::Delete => reqwest::Method::DELETE,
        };
        let mut b = self.client.request(method, &request.url);
        for (k, v) in &request.headers {
            b = b.header(k, v);
        }
        if let Some(bytes) = request.bytes {
            b = b.body(bytes);
        } else if let Some(body) = request.body {
            b = b.body(body);
        }
        b.send()
            .await
            .map_err(|e| Error::transport(e.without_url().to_string()))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Transport for ReqwestTransport {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        let r = self.sent(request).await?;
        let status = r.status().as_u16();
        let headers = r
            .headers()
            .iter()
            .filter_map(|(k, v)| Some((k.as_str().to_owned(), v.to_str().ok()?.to_owned())))
            .collect();
        let body = r
            .text()
            .await
            .map_err(|e| Error::transport(e.without_url().to_string()))?;
        Ok(Response {
            status,
            headers,
            body,
        })
    }

    async fn send_for_bytes(&self, request: Request) -> Result<(u16, Vec<u8>), Error> {
        let r = self.sent(request).await?;
        let status = r.status().as_u16();
        let bytes = r
            .bytes()
            .await
            .map_err(|e| Error::transport(e.without_url().to_string()))?;
        Ok((status, bytes.to_vec()))
    }

    async fn sleep(&self, ms: f64) {
        // a conta é de f64 positivo e finito; um valor absurdo (um `Retry-After` de anos) satura
        tokio::time::sleep(std::time::Duration::from_secs_f64(
            (ms / 1000.0).clamp(0.0, 1.0e9),
        ))
        .await;
    }
}
