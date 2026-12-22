// O cliente do banco (`banco.ts`) sozinho, com um `fetch` de mentira: os
// cabeçalhos da chave e o que ele faz com a resposta do PostgREST.

import { cabecalhosDaChave, criarBanco, ErroBanco } from "./banco.ts";
import { assert, assertEquals } from "./teste_apoio.ts";

Deno.test("a chave nova (sb_secret_) vai só em apikey, e o JWT de service_role vai nos dois cabeçalhos", () => {
  assertEquals(cabecalhosDaChave("sb_secret_abc"), { apikey: "sb_secret_abc" });
  assertEquals(cabecalhosDaChave("eyJhbGciOi.x.y"), {
    apikey: "eyJhbGciOi.x.y",
    authorization: "Bearer eyJhbGciOi.x.y",
  });
});

Deno.test("uma função do banco é um POST em /rpc com os argumentos em JSON", async () => {
  let visto: { url: string; metodo: string; corpo: unknown; chave: string | null } | null = null;
  const banco = criarBanco({
    urlRest: "http://rest.exemplo/rest/v1",
    chave: "sb_secret_abc",
    fetch: (url, init) => {
      visto = {
        url: String(url),
        metodo: (init as RequestInit).method!,
        corpo: JSON.parse((init as RequestInit).body as string),
        chave: new Headers((init as RequestInit).headers).get("apikey"),
      };
      return Promise.resolve(new Response("null", { status: 200 }));
    },
  });
  assertEquals(await banco.carregar("c", "u", null), null);
  assertEquals(visto, {
    url: "http://rest.exemplo/rest/v1/rpc/grid_carregar_com_mapa",
    metodo: "POST",
    corpo: { p_combate: "c", p_usuario: "u", p_intencao: null },
    chave: "sb_secret_abc",
  });
});

Deno.test("a gravação leva os eventos, o lote, a vista, o hash dela e o mapa dos jogadores", async () => {
  let corpo: Record<string, unknown> = {};
  let url = "";
  const banco = criarBanco({
    urlRest: "http://rest.exemplo/rest/v1",
    chave: "k",
    fetch: (u, init) => {
      url = String(u);
      corpo = JSON.parse((init as RequestInit).body as string);
      return Promise.resolve(new Response('{"ok":true}', { status: 200 }));
    },
  });
  await banco.anexar({
    combate: "c",
    esperado: 3,
    autor: "u",
    intencao: "i",
    eventos: [],
    instantaneo: "AQID",
    hash: "0123456789abcdef",
    base: false,
    lote: '{"x":1}',
    vista: '{"v":1}',
    hashVisao: "fedcba9876543210",
    mapaJogadores: '{"version":3}',
  });
  assertEquals(url, "http://rest.exemplo/rest/v1/rpc/grid_anexar_com_mapa");
  assertEquals(corpo, {
    p_combate: "c",
    p_esperado: 3,
    p_autor: "u",
    p_intencao: "i",
    p_eventos: [],
    p_instantaneo: "AQID",
    p_hash: "0123456789abcdef",
    p_base: false,
    p_lote: '{"x":1}',
    p_vista: '{"v":1}',
    p_hash_visao: "fedcba9876543210",
    p_mapa: '{"version":3}',
  });
});

Deno.test("o jogador tem as funções dele: o carregar diz se o pedido conta, e a gravação leva quem jogou", async () => {
  const chamadas: [string, Record<string, unknown>][] = [];
  const banco = criarBanco({
    urlRest: "http://rest.exemplo/rest/v1",
    chave: "k",
    fetch: (u, init) => {
      chamadas.push([String(u).split("/rpc/")[1], JSON.parse((init as RequestInit).body as string)]);
      return Promise.resolve(new Response('{"ok":true}', { status: 200 }));
    },
  });
  await banco.carregarJogador("c", "u", "i", false);
  await banco.anexarDoJogador({
    combate: "c",
    esperado: 3,
    usuario: "u",
    intencao: "i",
    eventos: [],
    instantaneo: "AQID",
    hash: "0123456789abcdef",
    base: false,
    lote: null,
    vista: null,
    hashVisao: null,
    mapaJogadores: null,
  });
  assertEquals(chamadas, [
    ["grid_carregar_jogador", { p_combate: "c", p_usuario: "u", p_intencao: "i", p_conta: false }],
    ["grid_anexar_do_jogador", {
      p_combate: "c",
      p_usuario: "u",
      p_intencao: "i",
      p_esperado: 3,
      p_eventos: [],
      p_instantaneo: "AQID",
      p_hash: "0123456789abcdef",
      p_base: false,
      p_lote: null,
      p_vista: null,
      p_hash_visao: null,
      p_mapa: null,
    }],
  ]);
});

Deno.test("o erro do PostgREST vira ErroBanco com o código do Postgres, e a rede que cai vira 'rede'", async () => {
  const com = (r: () => Promise<Response>) =>
    criarBanco({ urlRest: "http://x", chave: "k", fetch: () => r() });
  const erro = await com(() =>
    Promise.resolve(Response.json({ code: "42501", message: "sem permissão" }, { status: 403 }))
  ).historico("c", null).catch((e) => e);
  assert(erro instanceof ErroBanco);
  assertEquals([erro.status, erro.codigo], [403, "42501"]);
  const rede = await com(() => Promise.reject(new Error("caiu"))).historico("c", null).catch((e) => e);
  assert(rede instanceof ErroBanco);
  assertEquals([rede.status, rede.codigo], [503, "rede"]);
  const torto = await com(() => Promise.resolve(new Response("<html>", { status: 502 }))).historico("c", null)
    .catch((e) => e);
  assertEquals([torto.status, torto.codigo], [502, "502"]);
});
