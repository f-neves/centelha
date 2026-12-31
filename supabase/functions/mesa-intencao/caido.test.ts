// Cair e levantar-se (`MESA_CAIDO`), na função `mesa-intencao`, contra o Postgres de teste, com o WebAssembly de
// `cargo xtask mesa`.
//
//  * com a chave desligada, ninguém cai nem se levanta, e nada se grava; o combate em que isso já aconteceu segue;
//  * o `cenario-caido` inteiro no banco: os eventos, o instantâneo e a vista das fixtures;
//  * a peça que o grupo não vê cai e se levanta sem mudar nada do que o jogador recebe;
//  * a conta de `combates_com_caidos.sql` acha o combate que a função de antes não lê.

import { CAIDO_DESLIGADO } from "./nucleo.ts";
import { cena, PECA_1, virar } from "./teste_cena.ts";
import { assert, assertEquals, estado, FIXTURES, jwtUsuario, lerFixture, MAPA_TEXTO, MESA_URL, motor, sql, U } from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL };
/** A função montada tem a chave do ambiente com que subiu. */
const MONTADA = Deno.env.get("MESA_CAIDO") === "1";
const LIGADA = { caido: true };
const PASTA = "cenario-caido";
const versao = (b64: string) => atob(b64).charCodeAt(3);
const cair = (peca: number) => ({ v: 2, tipo: "cair", peca });
const levantar = (peca: number, como: string) => ({ v: 2, tipo: "levantar", peca, como });
const CAIDA = { ...PECA_1, corpo: { ...PECA_1.corpo, de_pe: false } };
const FECHAR = { v: 1, tipo: "fechar_tick" };
const NA_LUTA = { v: 1, tipo: "iniciativa", rolagens: [{ peca: 1, iniciativa: 12, d6: 6 }] };

type Cena = Awaited<ReturnType<typeof cena>>;

/** Tudo o que o jogador lê, sem o que é sorteado. */
async function lido(c: Cena): Promise<string> {
  const { abriu, lotes, canal } = await c.jogador();
  const mensagens = canal.map((m: any) => [m.evento, { ...m.payload, id: null }]);
  return JSON.stringify([abriu, lotes, mensagens]).replaceAll(c.combate, "este");
}

async function doJogador(c: Cena, i: Record<string, unknown>) {
  const numero = JSON.parse(motor.numero(lerFixture("lotes/00.json").chave, "jogadores", 1)).numero;
  return await c.pede({ ...i, peca: numero }, undefined, await jwtUsuario(U.jogador), "jogada");
}

Deno.test("com a chave desligada, ninguém cai nem se levanta, e nada se grava", { ignore: MONTADA }, async () => {
  const c = await cena();
  try {
    await c.faz(CAIDA);
    const antes = [await estado(c.combate), await lido(c)];
    for (const como of ["acao", "agora"]) assertEquals(await c.tenta(levantar(1, como)), CAIDO_DESLIGADO);
    const r = await doJogador(c, levantar(1, "acao"));
    assertEquals([r.status, r.corpo], [200, CAIDO_DESLIGADO]);
    assertEquals([await estado(c.combate), await lido(c)], antes);
    // a peça caída segue como sempre
    await c.faz(virar(1, [0, 1]));
    await c.faz(NA_LUTA);
    const outro = [await estado(c.combate), await lido(c)];
    assertEquals(await c.tenta(levantar(1, "agora")), CAIDO_DESLIGADO);
    assertEquals([await estado(c.combate), await lido(c)], outro);
  } finally {
    await c.parar();
  }
  const d = await cena();
  try {
    await d.faz(PECA_1);
    assertEquals(await d.tenta(cair(1)), CAIDO_DESLIGADO);
  } finally {
    await d.parar();
  }
});

/**
 * O mapa das fixtures com a peça 1 numa cela sem outro lugar livre. Aí a escondida, por cima dela, a seguraria no chão, e o motor
 * daria um `esbarrou` no lugar do `de_pe`: a chave que só olhasse os eventos responderia `{"ok":true}` ao jogador.
 */
const CELA = (() => {
  const mapa = JSON.parse(MAPA_TEXTO);
  const cantos = [[260, 160], [340, 160], [340, 240], [260, 240], [260, 160]];
  for (let i = 0; i < 4; i++) mapa.muros.push({ de: cantos[i], ate: cantos[i + 1], espessura: 10, tapa: true });
  return JSON.stringify(mapa);
})();

Deno.test("com a chave desligada, o jogador barrado por uma peça que o grupo não vê recebe o mesmo que sem ela", { ignore: MONTADA }, async () => {
  const recebe = async (escondida: boolean) => {
    const c = await cena({}, CELA);
    try {
      await c.faz(CAIDA);
      if (escondida) await c.por({ peca: 5, pos: PECA_1.corpo.pos, escondida: true });
      const antes = await estado(c.combate);
      const r = await doJogador(c, levantar(1, "acao"));
      assertEquals(await estado(c.combate), antes, "nada se grava");
      return [r.status, r.texto];
    } finally {
      await c.parar();
    }
  };
  const sem = await recebe(false);
  assertEquals(sem, [200, JSON.stringify(CAIDO_DESLIGADO)]);
  assertEquals(await recebe(true), sem);
});

Deno.test("com a chave ligada, a peça cai, e o jogador a levanta", { ignore: !!MESA_URL && !MONTADA }, async () => {
  const c = await cena(LIGADA);
  try {
    await c.faz(PECA_1);
    assertEquals((await c.faz(cair(1))).map((e) => e.tipo), ["caida"]);
    const r = await doJogador(c, levantar(1, "acao"));
    assertEquals([r.status, r.texto], [200, '{"ok":true}']);
    assertEquals(versao((await estado(c.combate)).instantaneo), 3);
  } finally {
    await c.parar();
  }
});

Deno.test("a chave desligada depois não para o combate em que alguém já caiu, nem com os objetos desligados", dentro, async () => {
  const c = await cena(LIGADA);
  try {
    await c.faz(PECA_1);
    await c.faz(cair(1));
    await c.faz(NA_LUTA);
    for (let n = 0; n < 30; n++) {
      const r = await c.tenta(levantar(1, "acao"));
      if (r.eventos) break;
      await c.faz(FECHAR);
    }
    const seis = versao((await estado(c.combate)).instantaneo);
    assertEquals(seis, 6, "alguém se levantando");
    c.deps.nucleo.config = { ...c.deps.nucleo.config, caido: false, objetos: false };
    // com a 6, pôr objeto segue recusado pela chave dele
    assertEquals((await c.tenta(lerFixture("intencoes/por-objeto.json"))).recusa, "objetos_desligados");
    await c.faz(FECHAR);
    const [tick] = await c.faz(FECHAR);
    assertEquals(tick.levantaram, [1]);
    // a ação ainda tem a Recuperação: a 6 fica até ela acabar
    assertEquals(versao((await estado(c.combate)).instantaneo), 6);
    await c.faz(FECHAR);
    assertEquals(versao((await estado(c.combate)).instantaneo), 3);
    // de pé, sem mais ninguém para levantar, a chave volta a valer
    assertEquals(await c.tenta(cair(1)), CAIDO_DESLIGADO);
    assertEquals(await c.tenta(levantar(1, "agora")), CAIDO_DESLIGADO);
  } finally {
    await c.parar();
  }
});

/** Desliga a chave e conta as leituras do histórico daí em diante. */
function desligar(c: Cena): { leituras: number } {
  const conta = { leituras: 0 };
  const { nucleo } = c.deps, { banco } = nucleo;
  nucleo.config = { ...nucleo.config, caido: false };
  nucleo.banco = { ...banco, historico: (...a) => (conta.leituras++, banco.historico(...a)) };
  return conta;
}

Deno.test("a peça que ficou caída se levanta com a chave desligada, pelo Mestre e pelo jogador", dentro, async () => {
  for (const quem of ["mestre", "jogador", "jogador sem a vista"]) {
    const c = await cena(LIGADA);
    try {
      await c.faz(PECA_1);
      await c.faz(cair(1));
      if (quem === "jogador sem a vista") await sql(`update public.grid_vista set vista = '{}' where combate_id = '${c.combate}'`);
      const conta = desligar(c);
      const i = levantar(1, "acao");
      const r = quem === "mestre" ? await c.pede(i) : await doJogador(c, i);
      assertEquals([r.status, r.corpo.recusa], [200, undefined], quem);
      assertEquals(versao((await estado(c.combate)).instantaneo), 3);
      assertEquals(conta.leituras, 1, quem);
      assertEquals((await c.tenta(cair(1))).recusa, "caido_desligado");
      assertEquals(conta.leituras, 1, "derrubar não lê");
    } finally {
      await c.parar();
    }
  }
});

Deno.test("com a chave desligada, só a peça caída de quem pede lê o histórico, e a recusa é a mesma", dentro, async () => {
  const c = await cena(LIGADA);
  try {
    await c.faz(PECA_1);
    await c.por({ peca: 5, escondida: true });
    await c.por({ peca: 6, pos: [420, 200] });
    // as do Mestre caídas, a escondida e a que o grupo vê; a do jogador, de pé
    await c.faz(cair(5));
    await c.faz(cair(6));
    const conta = desligar(c);
    const { chave } = lerFixture("lotes/00.json");
    const jwt = await jwtUsuario(U.jogador);
    const numero = (peca: number) => JSON.parse(motor.numero(chave, "jogadores", peca)).numero;
    const igual = JSON.stringify(CAIDO_DESLIGADO);
    // poucas do jogador: o limite de pedidos é de dez seguidos
    const doJog = [...[1, 5, 6, 99].map((p) => levantar(p, "acao")), levantar(5, "fora_de_hora"), levantar(5, "agora"), cair(1), cair(5)];
    for (const i of doJog) {
      const r = await c.pede({ ...i, peca: numero(i.peca) }, undefined, jwt, "jogada");
      assertEquals([r.status, r.texto], [200, igual], `jogador ${JSON.stringify(i)}`);
    }
    for (const peca of [1, 5, 6, 99]) assertEquals((await c.pede(cair(peca))).texto, igual, `cair ${peca}`);
    for (const peca of [1, 99, "1", null]) {
      assertEquals((await c.pede({ ...levantar(1, "agora"), peca })).texto, igual, `levantar ${peca}`);
    }
    assertEquals(conta.leituras, 0);
    await c.faz(levantar(5, "agora"));
    assertEquals(conta.leituras, 1);
  } finally {
    await c.parar();
  }
});

Deno.test("o combate que já tem objeto segue mexendo nele com alguém se levantando e as chaves desligadas", dentro, async () => {
  const c = await cena({ ...LIGADA, objetos: true });
  try {
    await c.faz(CAIDA);
    const [posto] = await c.faz(lerFixture("intencoes/por-objeto.json"));
    await c.faz(NA_LUTA);
    for (let n = 0; n < 30 && !(await c.tenta(levantar(1, "acao"))).eventos; n++) await c.faz(FECHAR);
    assertEquals(versao((await estado(c.combate)).instantaneo), 6);
    c.deps.nucleo.config = { ...c.deps.nucleo.config, caido: false, objetos: false };
    await c.faz({ v: 2, tipo: "tirar_objeto", objeto: posto.objeto });
    assertEquals(versao((await estado(c.combate)).instantaneo), 6);
    await c.faz(lerFixture("intencoes/por-objeto.json"));
  } finally {
    await c.parar();
  }
});

Deno.test("o cenário inteiro, no banco: os eventos, o instantâneo e a vista das fixtures", dentro, async () => {
  const passos = [...Deno.readDirSync(new URL(`${PASTA}/`, FIXTURES))].map((e) => e.name).filter((n) => n.endsWith(".json")).sort();
  const c = await cena(LIGADA);
  try {
    const versoes = new Set<number>();
    for (const nome of passos.slice(1)) {
      const d = lerFixture(`${PASTA}/${nome}`);
      if (d.chamada === "vista") {
        assertEquals((await c.jogador()).abriu.vista, JSON.stringify(d.resposta.vista), nome);
        continue;
      }
      const antes = await estado(c.combate);
      const r = d.papel === "mestre" ? await c.pede(d.intencao) : await doJogador(c, d.intencao);
      const e = await estado(c.combate);
      if (d.resposta.recusa) {
        assertEquals([r.corpo.recusa, e], [d.resposta.recusa, antes], nome);
        continue;
      }
      assertEquals([e.hash, e.instantaneo], [d.resposta.hash, d.resposta.instantaneo], nome);
      versoes.add(versao(e.instantaneo));
    }
    assertEquals([...versoes].sort(), [3, 6]);
    const { abriu, lotes, canal } = await c.jogador();
    const fim = JSON.stringify([abriu, lotes, canal]);
    for (const x of ["levantaram", "sem_lugar", "caida", "esbarrou"]) assert(!fim.includes(x), `o jogador leu ${x}`);
  } finally {
    await c.parar();
  }
});

Deno.test("a peça que o grupo não vê cai e se levanta, e nada chega ao jogador", dentro, async () => {
  const c = await cena(LIGADA);
  try {
    await c.faz(PECA_1);
    await c.por({ peca: 5, escondida: true });
    await c.faz(NA_LUTA);
    const antes = await lido(c);
    for (const i of [cair(5), levantar(5, "agora"), cair(5), levantar(5, "acao")]) {
      await c.faz(i);
      assertEquals(await lido(c), antes, JSON.stringify(i));
    }
  } finally {
    await c.parar();
  }
});

Deno.test("a conta para voltar à função anterior acha o combate em que alguém caiu ou se levantou, e não acha os outros", dentro, async () => {
  const conta = Deno.readTextFileSync(new URL("../../../../../supabase/tests/combates_com_caidos.sql", FIXTURES)).replace(/^--.*$/gm, "");
  const acha = async (c: Cena) => ((await sql(conta)) as { id: string }[] | null ?? []).some((l) => l.id === c.combate);
  const c = await cena(LIGADA);
  try {
    await c.faz(CAIDA);
    assert(!await acha(c), "só com peça que entrou caída, fora da lista");
    const [e] = await c.faz(levantar(1, "acao"));
    assertEquals(e.tipo, "de_pe");
    assert(await acha(c), "de pé, na lista");
  } finally {
    await c.parar();
  }
  const d = await cena(LIGADA);
  try {
    await d.faz(CAIDA);
    await d.faz(NA_LUTA);
    for (let n = 0; n < 30 && !(await d.tenta(levantar(1, "acao"))).eventos; n++) await d.faz(FECHAR);
    assert(await acha(d), "só com a declaração, na lista");
  } finally {
    await d.parar();
  }
});
