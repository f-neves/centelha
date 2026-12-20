// O verificador de JWT (`jwt.ts`) sozinho: a forma local pelo JWKS e a que
// pergunta ao serviço de contas.

import { generateKeyPair, SignJWT } from "jose";
import { criarVerificador } from "./jwt.ts";
import { assertEquals, assinarComChaveDeTeste, JWKS, jwtUsuario, U, URL_PROJETO } from "./teste_apoio.ts";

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

Deno.test("o que não vale dá null, e sem ir à rede: sem exp, sem sub, kid desconhecido, alg none, HS512, role service_role", async () => {
  let rede = 0;
  const v = criarVerificador({
    jwks: JWKS,
    urlProjeto: URL_PROJETO,
    fetch: () => {
      rede++;
      return Promise.resolve(Response.json({ id: U.mestre }));
    },
  });
  const base = () =>
    new SignJWT({ role: "authenticated" })
      .setProtectedHeader({ alg: "ES256", kid: "teste" })
      .setSubject(U.mestre)
      .setAudience("authenticated")
      .setIssuer(`${URL_PROJETO}/auth/v1`)
      .setIssuedAt();
  // O de referência vale (para os casos abaixo serem só a falta de uma coisa).
  assertEquals(await v(await assinarComChaveDeTeste(base().setExpirationTime("10m"))), U.mestre);

  // Sem `exp`: valeria para sempre.
  assertEquals(await v(await assinarComChaveDeTeste(base())), null);
  // Sem `sub`.
  const semSub = new SignJWT({ role: "authenticated" })
    .setProtectedHeader({ alg: "ES256", kid: "teste" })
    .setAudience("authenticated")
    .setIssuer(`${URL_PROJETO}/auth/v1`)
    .setExpirationTime("10m");
  assertEquals(await v(await assinarComChaveDeTeste(semSub)), null);
  // Assinado por outra chave, com um `kid` que o JWKS não tem.
  const { privateKey } = await generateKeyPair("ES256");
  const outro = await new SignJWT({ role: "authenticated" })
    .setProtectedHeader({ alg: "ES256", kid: "desconhecido" })
    .setSubject(U.mestre)
    .setAudience("authenticated")
    .setIssuer(`${URL_PROJETO}/auth/v1`)
    .setExpirationTime("10m")
    .sign(privateKey);
  assertEquals(await v(outro), null);
  // O mesmo `kid`, mas assinado por outra chave.
  const falso = await base().setExpirationTime("10m").sign(privateKey);
  assertEquals(await v(falso), null);
  // `alg: none`, com tudo no lugar.
  const b64 = (o: unknown) => btoa(JSON.stringify(o)).replace(/=/g, "").replace(/\+/g, "-").replace(/\//g, "_");
  const agora = Math.floor(Date.now() / 1000);
  const none = `${b64({ alg: "none", kid: "teste" })}.${
    b64({
      sub: U.mestre,
      role: "authenticated",
      aud: "authenticated",
      iss: `${URL_PROJETO}/auth/v1`,
      exp: agora + 600,
    })
  }.`;
  assertEquals(await v(none), null);
  // HS512 (só o HS256 vai ao serviço de contas).
  const hs512 = await new SignJWT({ role: "authenticated" })
    .setProtectedHeader({ alg: "HS512" })
    .setSubject(U.mestre)
    .setExpirationTime("10m")
    .sign(new TextEncoder().encode("um-segredo-qualquer-de-teste-com-mais-de-64-bytes-para-o-hs512-nao-reclamar!!"));
  assertEquals(await v(hs512), null);
  // O papel da chave de serviço nunca entra como usuário.
  const servico = new SignJWT({ role: "service_role" })
    .setProtectedHeader({ alg: "ES256", kid: "teste" })
    .setSubject(U.mestre)
    .setAudience("authenticated")
    .setIssuer(`${URL_PROJETO}/auth/v1`)
    .setExpirationTime("10m");
  assertEquals(await v(await assinarComChaveDeTeste(servico)), null);
  assertEquals(rede, 0);
});

Deno.test("sem JWKS, o ES256 não tem como valer", async () => {
  const v = criarVerificador({ urlProjeto: URL_PROJETO });
  assertEquals(await v(await jwtUsuario(U.mestre)), null);
});
