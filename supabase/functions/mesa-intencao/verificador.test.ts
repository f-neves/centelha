// O verificador de JWT (`jwt.ts`) sozinho: a forma local pelo JWKS e a que
// pergunta ao serviço de contas.

import { SignJWT } from "jose";
import { criarVerificador } from "./jwt.ts";
import { assertEquals, JWKS, jwtUsuario, U, URL_PROJETO } from "./teste_apoio.ts";

Deno.test("o JWT de chave assimétrica se confere localmente, sem rede", async () => {
  let rede = 0;
  const v = criarVerificador({
    jwks: JWKS,
    urlProjeto: URL_PROJETO,
    fetch: () => {
      rede++;
      return Promise.reject(new Error("sem rede"));
    },
  });
  assertEquals(await v(await jwtUsuario(U.mestre)), U.mestre);
  assertEquals(await v("lixo"), null);
  assertEquals(rede, 0);
});

Deno.test("o JWT do segredo antigo (HS256) vai ao serviço de contas", async () => {
  const hs256 = await new SignJWT({ role: "authenticated" })
    .setProtectedHeader({ alg: "HS256" })
    .setSubject(U.mestre)
    .setExpirationTime("10m")
    .sign(new TextEncoder().encode("um-segredo-qualquer-de-teste-com-32-bytes!"));
  const chamadas: { url: string; auth: string; apikey: string }[] = [];
  const v = criarVerificador({
    jwks: JWKS,
    urlProjeto: URL_PROJETO,
    chavePublica: "publicavel",
    fetch: (url, init) => {
      const h = new Headers((init as RequestInit).headers);
      chamadas.push({ url: String(url), auth: h.get("authorization")!, apikey: h.get("apikey")! });
      return Promise.resolve(Response.json({ id: U.mestre }));
    },
  });
  assertEquals(await v(hs256), U.mestre);
  assertEquals(chamadas, [{ url: `${URL_PROJETO}/auth/v1/user`, auth: `Bearer ${hs256}`, apikey: "publicavel" }]);
  // O serviço recusa: o usuário não vale.
  const recusa = criarVerificador({
    jwks: JWKS,
    urlProjeto: URL_PROJETO,
    fetch: () => Promise.resolve(new Response("{}", { status: 401 })),
  });
  assertEquals(await recusa(hs256), null);
  // O `alg: none` e os que não são de chave pública nem o HS256 nunca valem.
  const semAssinatura = btoa(JSON.stringify({ alg: "none" })).replace(/=/g, "") + "." +
    btoa(JSON.stringify({ sub: U.mestre, role: "authenticated" })).replace(/=/g, "") + ".";
  assertEquals(await v(semAssinatura), null);
});

Deno.test("sem JWKS, o ES256 não tem como valer", async () => {
  const v = criarVerificador({ urlProjeto: URL_PROJETO });
  assertEquals(await v(await jwtUsuario(U.mestre)), null);
});
