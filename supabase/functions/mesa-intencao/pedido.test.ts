// O pedido de "Outra coisa…" de ponta a ponta: a função (`pedir` e `confirmar`), as leituras e as respostas direto no
// banco, contra o Postgres de teste com todas as migrações do Grid, com o WebAssembly da mesa.
//
//  * o caminho inteiro: pedir, o preço, confirmar; a ação declarada é a do motor, e o jogador só gasta o que leu;
//  * quem entra e o que se recusa antes do banco;
//  * as recusas do motor: só passam as três que falam da peça dele;
//  * a peça que troca de dono entre a proposta e o confirmar, e o número reaproveitado, com o motor de verdade;
//  * o confirmar no meio do fechamento do Tick, com a repetição do mesmo pedido, e o que grava entre as leituras do outro;
//  * toda falha do servidor sai igual;
//  * o sigilo: o que o grupo lê antes, durante e depois, e o que se lê quando o Mestre recusa por causa do que está
//    escondido.

import { ErroBanco } from "./banco.ts";
import { AGORA_NAO, declaracao, lerPedido, PEDIDO_ABERTO, SEM_A_PECA } from "./pedido.ts";
import type { Banco, Motor } from "./tipos.ts";
import { cena, CHAVE, desfazer, PECA_1 } from "./teste_cena.ts";
import { assert, assertEquals, chamar, criarDeps, estado, jwtUsuario, lerFixture, MESA_URL, motor, novaMesa, rpcComo, servir, sql, U } from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL };
const PECA_2 = lerFixture("cenario/03-por-a-peca-2.json").intencao; // do jogador 8, em (300, 550)
const PECA_3 = lerFixture("cenario/04-por-a-peca-3.json").intencao; // do Mestre, atrás do muro
const PECA_4 = lerFixture("cenario/30-por-escondida.json").intencao; // do Mestre, escondida em (300, 380)
const FECHAR = { v: 1, tipo: "fechar_tick" };
const au = (peca: number): number => JSON.parse(motor.numero(CHAVE, "jogadores", peca)).numero;
const pedido = (peca = 1, texto = "Subir na mesa", ponto = [300, 380]) => ({ peca: au(peca), ponto, texto });

/** A cena com as peças 1 (do 7) e 2 (do 8), na luta ou fora dela, e os gestos do pedido. */
async function comPecas(luta = true) {
  const c = await cena();
  const jwt = { j7: await jwtUsuario(U.jogador), j8: await jwtUsuario(U.jogador2) };
  const { combate, mesa } = c;
  await c.faz(PECA_1);
  await c.faz(PECA_2);
  if (luta) await c.faz({ v: 1, tipo: "iniciativa", rolagens: [1, 2].map((peca) => ({ peca, iniciativa: 12, d6: 3 })) });
  const encher = () => sql(`update public.grid_jogador set fichas = 10, fichas_em = clock_timestamp() where mesa_id = '${mesa}'`);
  const manda = async (quem: keyof typeof jwt, params: Record<string, string>, corpo?: unknown) => {
    await encher();
    return await chamar(c.url, jwt[quem], { combate, ...params }, corpo === undefined ? undefined : JSON.stringify(corpo));
  };
  const rpc = async (sub: string, nome: string, args = {}) => {
    const r = await rpcComo(sub, nome, { p_combate: combate, ...args });
    assertEquals(r.status, 200, JSON.stringify(r.corpo));
    return r.corpo;
  };
  return {
    ...c,
    j: jwt,
    encher,
    pedir: (quem: keyof typeof jwt, corpo: unknown, id = crypto.randomUUID() as string) => manda(quem, { acao: "pedir", id }, corpo),
    confirmar: (quem: keyof typeof jwt, id: string, proposta: number | string) => manda(quem, { acao: "confirmar", id, proposta: String(proposta) }),
    /** O gesto do Mestre no pedido como ele o lê agora. */
    responder: async (id: string, gesto: string, regua: number[] | null = null, resposta: string | null = null) => {
      const { proposta } = (await rpc(U.mestre, "grid_pedidos")).find((x: any) => x.id === id);
      return await rpc(U.mestre, "grid_responder_pedido", { p_id: id, p_gesto: gesto, p_proposta: proposta, p_regua: regua, p_resposta: resposta });
    },
    le: (sub: string): Promise<any[]> => rpc(sub, "grid_pedidos"),
    /** Um pedido do jogador já com preço: o `id` dele. */
    proposto: async (quem: keyof typeof jwt = "j7", peca = 1, regua = [2, 1, 1]) => {
      const id = crypto.randomUUID() as string;
      const r = await manda(quem, { acao: "pedir", id }, pedido(peca));
      assertEquals(r.corpo.ok, true, r.texto);
      await rpc(U.mestre, "grid_responder_pedido", { p_id: id, p_gesto: "preco", p_proposta: 0, p_regua: regua, p_resposta: null });
      return id;
    },
    /** O último evento gravado, sem `v` e `seq`, e quem jogou. */
    ultimo: async () => {
      const [l] = await sql(`select e.evento - 'v' - 'seq' as evento, j.n from public.grid_evento e left join public.grid_jogada j
        on j.combate_id = e.combate_id and e.seq between j.seq_de and j.seq_ate
        where e.combate_id = '${combate}' order by e.seq desc limit 1`) as any[];
      return l;
    },
  };
}

const acao = (regua: number[]) => JSON.parse(declaracao(1, regua)).acao;
const declarou = (peca: number, regua: number[]) => ({ tipo: "relogio", peca, evento: "declarar", acao: acao(regua) });

/** O console.error da função, recolhido enquanto `f` roda. */
async function comErros(f: (linhas: string[]) => Promise<void>): Promise<void> {
  const original = console.error;
  const linhas: string[] = [];
  console.error = (...a: unknown[]) => void linhas.push(a.map(String).join(" "));
  try {
    await f(linhas);
  } finally {
    console.error = original;
  }
}

Deno.test("a declaração é a do motor, byte a byte", () => {
  const f = lerFixture("outra/vale.json");
  assertEquals(declaracao(f.intencao.peca, f.intencao.acao.regua), JSON.stringify(f.intencao));
});

Deno.test("o texto que a função aceita é o que a tabela aceita, letra por letra", async () => {
  // Cada caractere sozinho: é onde a conta do espaço decide. O que não é do primeiro plano não é espaço nem controle.
  const recusados = (await sql(`select array_agg(i order by i) as r from generate_series(1, 65535) i
    where i not between 55296 and 57343 and not public.grid_texto_do_pedido(chr(i))`) as any[])[0].r;
  const daqui = [];
  for (let i = 1; i < 65536; i++) {
    if (i >= 0xd800 && i <= 0xdfff) continue;
    if (typeof lerPedido(JSON.stringify({ peca: 1, ponto: [0, 0], texto: String.fromCharCode(i) })) === "string") daqui.push(i);
  }
  assertEquals(daqui, recusados);
  assert(daqui.includes(0xfeff) && !daqui.includes(0x180e), "os dois em que as contas divergiam");
  // E um deles pelo caminho inteiro.
  const c = await comPecas();
  try {
    const r = await c.pedir("j7", pedido(1, "\u180e"));
    assertEquals([r.status, r.corpo.pedido?.texto], [200, "\u180e"], r.texto);
    const so = await c.pedir("j7", pedido(1, "\ufeff\u00a0"));
    assertEquals([so.status, so.corpo.erro], [400, "pedido_invalido"]);
  } finally {
    await c.parar();
  }
});

Deno.test("do pedido à ação: o Mestre põe o preço, o jogador confirma o que leu, e a ação entra como qualquer outra", async () => {
  const c = await comPecas();
  try {
    const antes = await estado(c.combate);
    const id = crypto.randomUUID();
    const p = await c.pedir("j7", pedido(), id);
    assertEquals([p.status, p.corpo.ok], [200, true], p.texto);
    const { criado_em, mudou_em, ...resto } = p.corpo.pedido;
    assert(criado_em && mudou_em);
    assertEquals(resto, { id, peca: au(1), ponto: [300, 380], texto: "Subir na mesa", estado: "esperando", resposta: null, regua: null,
      proposta: 0, peca_fora: false });
    assertEquals((await c.pedir("j7", pedido(1, "outro"), id)).texto, p.texto, "repetir devolve o mesmo pedido");
    assertEquals((await c.pedir("j7", pedido())).corpo, PEDIDO_ABERTO);
    // Sem preço, e com o preço que o Mestre já trocou: nada se gasta, e vem o pedido de agora.
    assertEquals((await c.confirmar("j7", id, 1)).corpo, { ok: false, pedido: p.corpo.pedido });
    await c.responder(id, "preco", [2, 1, 1]);
    const doMestre = await c.responder(id, "preco", [3, 1, 2], "Destreza, dificuldade 7");
    assertEquals([doMestre.peca, doMestre.n, doMestre.proposta], [1, 7, 2]);
    const velho = await c.confirmar("j7", id, 1);
    assertEquals([velho.corpo.ok, velho.corpo.pedido.regua, velho.corpo.pedido.proposta, velho.corpo.pedido.resposta],
      [false, [3, 1, 2], 2, "Destreza, dificuldade 7"]);
    // O Mestre retira o preço, e a rede entrega de novo o primeiro: ele não volta, e o jogador não o confirma.
    assertEquals([(await c.responder(id, "retirar")).estado, (await c.le(U.jogador))[0].proposta], ["esperando", 3]);
    const atrasado = await rpcComo(U.mestre, "grid_responder_pedido", { p_combate: c.combate, p_id: id, p_gesto: "preco", p_proposta: 0, p_regua: [2, 1, 1] });
    assertEquals([atrasado.status, atrasado.corpo.estado, atrasado.corpo.regua], [200, "esperando", null]);
    for (const n of [1, 2, 3]) assertEquals((await c.confirmar("j7", id, n)).corpo.ok, false);
    await c.responder(id, "preco", [3, 1, 2], "Destreza, dificuldade 7");
    assertEquals(await estado(c.combate), antes, "até aqui, nem um evento");

    const feito = await c.confirmar("j7", id, 4);
    assertEquals([feito.status, feito.corpo.ok, feito.corpo.pedido.estado, "seq" in feito.corpo.pedido], [200, true, "aceito", false]);
    assertEquals(await c.ultimo(), { evento: declarou(1, [3, 1, 2]), n: 7 });
    const depois = await estado(c.combate);
    assertEquals(depois.seq, antes.seq + 1);
    assertEquals((await c.confirmar("j7", id, 4)).corpo, feito.corpo, "repetir devolve o mesmo");
    assertEquals(await estado(c.combate), depois, "sem declarar de novo");

    // Com a peça ocupada, o preço seguinte espera; livre, confirma. O Tick fecha com o pedido aberto.
    const outro = await c.proposto("j7", 1, [1, 1, 0]);
    const ocupada = await c.confirmar("j7", outro, 1);
    assertEquals([ocupada.status, ocupada.corpo.recusa], [200, "relogio_ocupada"]);
    let fechados = 0;
    while (!(await c.confirmar("j7", outro, 1)).corpo.ok) {
      assert(++fechados <= 7, "a peça não ficou livre");
      await c.faz(FECHAR);
    }
    assertEquals([fechados > 0, await c.ultimo()], [true, { evento: declarou(1, [1, 1, 0]), n: 7 }]);
    // O Mestre desfaz a ação: o pedido segue aceito, e o jogador pede de novo.
    await c.faz(desfazer((await estado(c.combate)).seq));
    assertEquals((await c.le(U.jogador)).map((x) => x.estado), ["aceito"]);
    assertEquals((await c.pedir("j7", pedido())).corpo.ok, true);
  } finally {
    await c.parar();
  }
});

Deno.test("quem entra, e o que se recusa antes do banco", async () => {
  const c = await comPecas();
  try {
    const { combate } = c;
    const id = crypto.randomUUID() as string;
    const corpo = JSON.stringify(pedido());
    const P = { acao: "pedir", combate, id };
    const C = { acao: "confirmar", combate, id, proposta: "1" };
    for (const jwt of [null, "torto", c.j.j7]) {
      const r = await chamar(c.url, jwt, P, "x".repeat(8 * 1024 + 1));
      assertEquals([r.status, r.corpo], [413, { erro: "pedido_grande" }]);
    }
    for (const p of [P, C]) {
      assertEquals((await chamar(c.url, null, p, corpo)).corpo, { erro: "sem_jwt" });
      assertEquals((await chamar(c.url, "torto", p, corpo)).corpo, { erro: "jwt_invalido" });
      for (const ruim of [{ ...p, combate: "x" }, { ...p, id: "x" }]) assertEquals((await chamar(c.url, c.j.j7, ruim, corpo)).status, 400);
      // Os dois Mestres, quem é de fora e o combate que não existe.
      const rs = [await chamar(c.url, c.j.j7, { ...p, combate: crypto.randomUUID() }, corpo)];
      for (const sub of [U.mestre, U.mestre2, U.fora]) rs.push(await chamar(c.url, await jwtUsuario(sub), p, corpo));
      for (const r of rs) assertEquals([r.status, r.corpo], [404, { erro: "combate_inexistente" }]);
    }
    for (const proposta of ["", "0", "-1", "1.5", "x", "9999999999"]) {
      const r = await c.confirmar("j7", id, proposta);
      assertEquals([r.status, r.corpo], [400, { erro: "pedido_invalido" }], proposta);
    }
    const r = await c.confirmar("j7", id, 1);
    assertEquals([r.status, r.corpo], [404, { erro: "pedido_inexistente" }]);
    const bom = pedido();
    for (const ruim of [[], null, 1, {}, { ...bom, n: 7 }, { ...bom, peca: -1 }, { ...bom, peca: "1" }, { ...bom, peca: 2 ** 32 }, { ...bom, ponto: [1] },
      { ...bom, ponto: [1, 2, 3] }, { ...bom, ponto: [1.5, 2] }, { ...bom, ponto: [2 ** 31, 0] }, { ...bom, texto: "" }, { ...bom, texto: " \n" }, { ...bom, texto: 3 },
      { ...bom, texto: "x".repeat(301) }, { ...bom, texto: "a\u0000" }, { ...bom, texto: "a\u0085" }, { ...bom, texto: "a\ud800" }]) {
      const r = await c.pedir("j7", ruim);
      assert(r.status === 400 && r.corpo.erro === "pedido_invalido" && r.corpo.frase, `${JSON.stringify(ruim)}: ${r.texto}`);
    }
    for (const torto of ["{", new Uint8Array([0xff, 0xfe])]) assertEquals((await chamar(c.url, c.j.j7, P, torto)).status, 400);
    assertEquals(await c.le(U.mestre), [], "nada gravou");
    // O maior texto cabe, com as letras de quatro bytes e no JSON que escreve tudo em escape.
    const cheio = JSON.stringify(pedido(1, "\u{1f600}".repeat(300))).replace(/[\ud800-\udfff]/g, (x) => `\\u${x.charCodeAt(0).toString(16)}`);
    await c.encher();
    const maior = await chamar(c.url, c.j.j7, P, cheio);
    assertEquals([maior.status, maior.corpo.pedido?.texto], [200, "\u{1f600}".repeat(300)], maior.texto);
    // O limite é o da jogada.
    await sql(`update public.grid_jogador set fichas = 0, fichas_em = clock_timestamp() + interval '1 hour' where mesa_id = '${c.mesa}'`);
    for (const p of [P, C]) {
      const r = await chamar(c.url, c.j.j7, p, corpo);
      assertEquals([r.status, r.corpo], [429, { erro: "muitos_pedidos" }]);
    }
  } finally {
    await c.parar();
  }
});

Deno.test("sem a mesa aberta aos jogadores, as duas ações não existem", dentro, async () => {
  const s = servir({ ...criarDeps(), jogador: false });
  try {
    const jwt = await jwtUsuario(U.jogador);
    for (const acao of ["pedir", "confirmar"]) {
      const r = await chamar(s.url, jwt, { acao, combate: crypto.randomUUID(), id: crypto.randomUUID(), proposta: "1" }, "{}");
      assertEquals([r.status, r.corpo], [400, { erro: "acao_desconhecida" }]);
    }
  } finally {
    await s.parar();
  }
});

Deno.test("as recusas do motor: passam as três da peça dele, e o resto é uma frase só", async () => {
  const c = await comPecas(false);
  try {
    const id = await c.proposto();
    const antes = await estado(c.combate);
    const foraDaLuta = await c.confirmar("j7", id, 1);
    assertEquals(foraDaLuta.corpo, { recusa: "relogio_fora_do_relogio", frase: "a peça não está na luta" });
    assertEquals(await estado(c.combate), antes);
    await c.faz({ v: 1, tipo: "iniciativa", rolagens: [{ peca: 1, iniciativa: 1, d6: 1 }, { peca: 2, iniciativa: 40, d6: 6 }] });
    const cedo = await c.confirmar("j7", id, 1);
    assertEquals([cedo.status, cedo.corpo.recusa], [200, "relogio_nao_entrou"], cedo.texto);
    assertEquals((await c.le(U.jogador))[0].estado, "proposto", "a recusa não gasta o pedido");
    if (MESA_URL) return;
    const { nucleo } = c.deps;
    await comErros(async (linhas) => {
      for (const recusa of ["relogio_longa_demais", "peca_desconhecida", "so_mestre", "json_invalido"]) {
        c.deps.nucleo = { ...nucleo, motor: { ...nucleo.motor, intencao_vista: () => JSON.stringify({ recusa, frase: "segredo da peça 4" }) } };
        const r = await c.confirmar("j7", id, 1);
        assertEquals([r.status, r.corpo], [200, AGORA_NAO], recusa);
      }
      assert(linhas.length === 4 && linhas.every((l) => !l.includes("segredo")), linhas.join("\n"));
    });
  } finally {
    await c.parar();
  }
});

Deno.test("a peça troca de dono entre a proposta e o confirmar: o antigo não confirma, e o novo não paga", async () => {
  const c = await comPecas();
  try {
    const id = await c.proposto();
    // O dono só muda tirando a peça e pondo outra no número dela: o gatilho cancela o pedido.
    const [{ seq }] = await c.faz({ v: 1, tipo: "tirar", peca: 1 });
    assertEquals((await c.confirmar("j7", id, 1)).corpo, SEM_A_PECA, "fora do mapa");
    assertEquals((await c.le(U.jogador)).map((x) => [x.estado, x.peca_fora]), [["proposto", true]]);
    assertEquals((await c.le(U.mestre)).map((x) => [x.estado, x.peca_fora]), [["proposto", true]]);
    await c.faz(desfazer(seq));
    assertEquals((await c.le(U.jogador)).map((x) => [x.estado, x.peca_fora]), [["proposto", false]], "desfeita a retirada, ele volta");
    await c.faz({ v: 1, tipo: "tirar", peca: 1 });
    await c.faz({ ...PECA_1, corpo: { ...PECA_1.corpo, dono: 8 } });
    const antes = await estado(c.combate);
    const antigo = await c.confirmar("j7", id, 1);
    assertEquals([antigo.corpo.ok, antigo.corpo.pedido.estado], [false, "cancelado"]);
    assertEquals((await c.confirmar("j8", id, 1)).corpo, { erro: "pedido_inexistente" });
    assertEquals(await estado(c.combate), antes, "nada se declarou");

    // Pela defesa do banco, sem o gatilho: a vista já diz outro dono, e o pedido segue proposto.
    await sql(`update public.grid_pedido set estado = 'proposto' where id = '${id}'`);
    assertEquals((await c.confirmar("j7", id, 1)).corpo, SEM_A_PECA);
    assertEquals((await c.confirmar("j8", id, 1)).status, 404);
    assertEquals(await estado(c.combate), antes);
    // O aberto do antigo não trava o novo.
    assertEquals((await c.pedir("j8", pedido())).corpo.ok, true);
    assertEquals((await c.le(U.jogador)).map((x) => x.estado), ["cancelado"]);
  } finally {
    await c.parar();
  }
});

Deno.test("o número reaproveitado: o pedido aberto não passa à peça nova, nem com o mesmo dono", async () => {
  const c = await comPecas();
  try {
    const id = await c.proposto();
    await c.faz({ v: 1, tipo: "tirar", peca: 1 });
    await c.faz(PECA_1);
    await c.faz({ v: 1, tipo: "iniciativa", rolagens: [{ peca: 1, iniciativa: 12, d6: 3 }] });
    const antes = await estado(c.combate);
    const r = await c.confirmar("j7", id, 1);
    assertEquals([r.corpo.ok, r.corpo.pedido.estado], [false, "cancelado"]);
    assertEquals(await estado(c.combate), antes);
  } finally {
    await c.parar();
  }
});

Deno.test("o confirmar no meio do fechamento do Tick: recarrega e declara no estado novo, uma vez só", dentro, async () => {
  const c = await comPecas();
  try {
    const id = await c.proposto();
    const real = c.deps.nucleo.banco;
    const contas: boolean[] = [];
    // Os dois leem o mesmo estado, o Mestre fecha o Tick, e só então os dois seguem.
    let leram = 0;
    let soltar = () => {};
    const fechado = new Promise<void>((r) => soltar = r);
    const no = (troca: Partial<Banco>) => c.deps.nucleo = { ...c.deps.nucleo, banco: { ...real, ...troca } };
    no({
      carregarConfirmar: async (a, b, i, n, conta) => {
        contas.push(conta);
        const carga = await real.carregarConfirmar(a, b, i, n, conta);
        if (++leram === 2) {
          await c.faz(FECHAR);
          soltar();
        }
        await fechado;
        return carga;
      },
    });
    // O prazo do conflito conta o fechamento do Tick: numa máquina lenta, os 300 ms não bastam.
    const config = c.deps.nucleo.config;
    c.deps.nucleo.config = { ...config, prazoConflitoMs: 20_000 };
    const { seq } = await estado(c.combate);
    // O mesmo pedido duas vezes ao mesmo tempo, como na repetição da rede.
    const rs = await Promise.all([c.confirmar("j7", id, 1), c.confirmar("j7", id, 1)]);
    for (const r of rs) assertEquals([r.status, r.corpo.ok, r.corpo.pedido?.estado], [200, true, "aceito"], r.texto);
    assert(contas.length >= 3 && contas.filter((x) => x).length === 2, `a volta do conflito não conta: ${contas}`);
    const tipos = await sql(`select evento->>'tipo' as t, evento->>'evento' as e from public.grid_evento
      where combate_id = '${c.combate}' and seq > ${seq} and evento->>'tipo' in ('tick', 'relogio') order by seq`) as any[];
    assertEquals(tipos.map((x) => x.e ?? x.t).sort(), ["declarar", "tick"], "um Tick, uma declaração");
    const depois = await estado(c.combate);
    assertEquals((await c.confirmar("j7", id, 1)).corpo, rs[0].corpo);
    assertEquals(await estado(c.combate), depois);
    // O motor lê o estado que ficou.
    await c.faz(FECHAR);

    // O conflito que não passa: 409, e o pedido segue proposto.
    const outro = await c.proposto("j8", 2);
    c.deps.nucleo.config = config;
    no({ anexarDoPedido: (a) => real.anexarDoPedido({ ...a, esperado: a.esperado - 1 }) });
    const r = await c.confirmar("j8", outro, 1);
    assertEquals([r.status, r.corpo], [409, { erro: "fila_ocupada" }]);
    assertEquals((await c.le(U.jogador2)).map((x) => x.estado), ["proposto"]);
  } finally {
    await c.parar();
  }
});

Deno.test("o outro toque grava entre a leitura do pedido e a do estado: o jogador ouve que foi aceito, e não que a peça está ocupada", dentro, async () => {
  const c = await comPecas();
  try {
    const real = c.deps.nucleo.banco;
    const no = (troca: Partial<Banco>) => c.deps.nucleo = { ...c.deps.nucleo, banco: { ...real, ...troca } };
    /** A primeira carga traz o pedido de antes de `noMeio` e o estado de depois, como o banco a devolve nessa ordem. */
    const forcar = (noMeio: () => Promise<unknown>) => {
      const contas: boolean[] = [];
      no({
        carregarConfirmar: async (a, b, i, n, conta) => {
          contas.push(conta);
          const carga = await real.carregarConfirmar(a, b, i, n, conta);
          if (contas.length > 1) return carga;
          assert(carga !== null && "pedido_peca" in carga, "o pedido ainda estava proposto");
          no({});
          await noMeio();
          const depois = await real.carregar(a, U.mestre, null);
          assert(depois !== null && depois.seq > carga.seq, "o estado é o de depois");
          return { ...depois, pedido_peca: carga.pedido_peca, pedido_regua: carga.pedido_regua };
        },
      });
      return contas;
    };

    const id = await c.proposto();
    let primeiro: any;
    const contas = forcar(async () => primeiro = await c.confirmar("j7", id, 1));
    const atrasado = await c.confirmar("j7", id, 1);
    assertEquals([primeiro.status, primeiro.corpo.ok, primeiro.corpo.pedido.estado], [200, true, "aceito"], primeiro.texto);
    assertEquals([atrasado.status, atrasado.corpo], [200, primeiro.corpo], "os dois toques leem o mesmo");
    assertEquals(contas, [true, false], "a segunda leitura não conta no limite");
    const [{ n }] = await sql(`select count(*)::int as n from public.grid_evento
      where combate_id = '${c.combate}' and evento->>'evento' = 'declarar'`) as any[];
    assertEquals(n, 1, "uma declaração só");

    // Quem ocupou a peça foi outra ação: a recusa segue, e o pedido também.
    const outro = await c.proposto("j8", 2);
    forcar(() => c.faz(JSON.parse(declaracao(2, [1, 1, 1]))));
    const r = await c.confirmar("j8", outro, 1);
    assertEquals([r.status, r.corpo.recusa], [200, "relogio_ocupada"], r.texto);
    assertEquals((await c.le(U.jogador2)).map((x) => x.estado), ["proposto"]);
  } finally {
    await c.parar();
  }
});

Deno.test("o combate encerrado: não se pede, e o que estava aberto se cancela", async () => {
  const c = await comPecas();
  try {
    const id = await c.proposto();
    const encerrar = (p_encerrar: boolean) => rpcComo(U.mestre, "grid_encerrar_combate", { p_combate: c.combate, p_encerrar });
    assertEquals((await encerrar(true)).status, 200);
    const r = await c.confirmar("j7", id, 1);
    assertEquals([r.status, r.corpo.ok, r.corpo.pedido.estado], [200, false, "cancelado"]);
    const p = await c.pedir("j7", pedido());
    assertEquals([p.status, p.corpo], [409, { erro: "combate_encerrado" }]);
    await encerrar(false);
    assertEquals([(await c.le(U.jogador)).map((x) => x.estado), (await c.pedir("j7", pedido())).corpo.ok], [["cancelado"], true]);
  } finally {
    await c.parar();
  }
});

Deno.test("toda falha do servidor é a mesma para o jogador, e o log só leva o código", dentro, async () => {
  const c = await comPecas();
  try {
    const id = await c.proposto();
    const antes = await estado(c.combate);
    const { nucleo } = c.deps;
    const real = nucleo.banco;
    const com = (troca: object): Partial<Banco> => ({
      carregarConfirmar: async (...a) => ({ ...(await real.carregarConfirmar(...a))!, ...troca }) as any,
    });
    const erra = (codigo: string) => () => Promise.reject(new ErroBanco(500, codigo, "x"));
    const aceita = { eventos: [{ v: 1, seq: 9, tipo: "relogio" }], hash: antes.hash, instantaneo: antes.instantaneo };
    const casos: [string, "pedir" | "confirmar", Partial<Banco>, Partial<Motor>, string][] = [
      ["o estado acima do teto", "confirmar", com({ instantaneo: "AAAA".repeat(1_500_000) }), {}, "pedido estado_grande"],
      ["o mapa acima do teto", "confirmar", com({ mapa: "x".repeat(4 * 1024 * 1024 + 1) }), {}, "pedido mapa_grande"],
      ["o motor que erra", "confirmar", {}, { intencao_vista: () => '{"erro":"interno","frase":"segredo"}' }, "pedido interno"],
      ["o motor sem eventos", "confirmar", {}, { intencao_vista: () => JSON.stringify({ ...aceita, eventos: [] }) }, "pedido motor_sem_eventos"],
      ["a projeção", "confirmar", {}, { intencao_vista: () => JSON.stringify(aceita), filtrar: () => '{"erro":"estado_torto","frase":"segredo"}' }, "pedido projecao"],
      ["a gravação", "confirmar", { anexarDoPedido: erra("23514") }, {}, "banco 23514"],
      ["a leitura", "confirmar", { carregarConfirmar: erra("rede") }, {}, "banco rede"],
      ["o pedido na rede", "pedir", { carregarPedir: erra("rede") }, {}, "banco rede"],
      ["o id de outro", "pedir", { gravarPedido: erra("23505") }, {}, "banco 23505"],
      ["a chave torta", "pedir", { carregarPedir: () => Promise.resolve({ chave: "xx" }) }, {}, "pedido chave_invalida"],
    ];
    for (const [nome, qual, banco, trocaMotor, log] of casos) {
      c.deps.nucleo = { ...nucleo, banco: { ...real, ...banco }, motor: { ...nucleo.motor, ...trocaMotor } };
      await comErros(async (linhas) => {
        const r = qual === "pedir" ? await c.pedir("j8", pedido(2)) : await c.confirmar("j7", id, 1);
        assertEquals([r.status, r.texto], [500, '{"erro":"erro_do_servidor"}'], nome);
        const tudo = linhas.join("\n");
        assert(tudo.includes(log) && !tudo.includes(CHAVE) && !tudo.includes("segredo"), `${nome}: ${tudo}`);
      });
    }
    c.deps.nucleo = nucleo;
    assertEquals([await estado(c.combate), (await c.le(U.mestre)).map((x) => x.estado)], [antes, ["proposto"]], "nenhuma falha gravou");
    // O instantâneo que o motor recusa se refaz pelos eventos, como nos outros caminhos.
    await sql(`update public.grid_combate set instantaneo = '\\x00' where id = '${c.combate}'`);
    assertEquals((await c.confirmar("j7", id, 1)).corpo.ok, true);
  } finally {
    await c.parar();
  }
});

Deno.test("o sigilo: o grupo lê o mesmo antes, durante e depois do pedido, e só a ação confirmada aparece, como as outras", async () => {
  const c = await comPecas();
  try {
    /** Tudo o que o outro jogador lê: a abertura, os lotes, o canal, os pedidos dele e a página de lotes de sempre. */
    const grupo = async () =>
      JSON.stringify([
        (await rpcComo(U.jogador2, "grid_abrir_do_jogador", { p_combate: c.combate })).corpo,
        (await rpcComo(U.jogador2, "grid_lotes_do_jogador", { p_combate: c.combate, p_aseq: 0 })).corpo,
        await sql(`select public.teste_canal('${c.combate}') as m`),
        await c.le(U.jogador2),
      ]);
    const antes = await grupo();
    const mesmo = async (passo: string) => assertEquals(await grupo(), antes, passo);
    const id = crypto.randomUUID();
    await c.pedir("j7", pedido(1, "CANARIO-TEXTO"), id);
    await mesmo("esperando");
    await c.responder(id, "preco", [2, 1, 1], "CANARIO-RESPOSTA");
    await mesmo("proposto");
    await c.responder(id, "retirar");
    await mesmo("retirado");
    await c.responder(id, "recusar", null, "CANARIO-RESPOSTA");
    await mesmo("recusado");
    for (const fim of ["de_graca", "cancelar"]) {
      const x = crypto.randomUUID();
      await c.pedir("j7", pedido(1, "CANARIO-TEXTO"), x);
      if (fim === "cancelar") await rpcComo(U.jogador, "grid_cancelar_pedido", { p_combate: c.combate, p_id: x });
      else await c.responder(x, fim, null, "CANARIO-RESPOSTA");
      await mesmo(fim);
    }
    // Confirmado, o grupo lê a ação e a régua, o mesmo que leria se o Mestre a declarasse. O texto, nunca.
    const pago = crypto.randomUUID();
    await c.pedir("j7", pedido(1, "CANARIO-TEXTO"), pago);
    await c.responder(pago, "preco", [2, 1, 1], "CANARIO-RESPOSTA");
    await mesmo("proposto de novo");
    assertEquals((await c.confirmar("j7", pago, 1)).corpo.ok, true);
    const depois = await grupo();
    assert(depois !== antes && !depois.includes("CANARIO") && !depois.includes(pago), "a ação aparece, o pedido não");
    const vista = async () => JSON.parse((await rpcComo(U.jogador2, "grid_abrir_do_jogador", { p_combate: c.combate })).corpo.vista);
    const pelaConfirmacao = await vista();
    assertEquals(pelaConfirmacao.pecas.find((p: any) => p.peca === au(1)).tempo.acao.acao, acao([2, 1, 1]));
    await c.faz(desfazer((await estado(c.combate)).seq));
    await c.faz(JSON.parse(declaracao(1, [2, 1, 1])));
    assertEquals(await vista(), pelaConfirmacao, "declarada pelo Mestre, a vista é a mesma");
    // Nem o evento guarda o pedido.
    const eventos = JSON.stringify(await sql(`select evento from public.grid_evento where combate_id = '${c.combate}'`));
    assert(!eventos.includes("CANARIO") && !eventos.includes(pago));
  } finally {
    await c.parar();
  }
});

Deno.test("a recusa por causa do que está escondido: o jogador lê a recusa e o que o Mestre escreveu, e mais nada", async () => {
  // Dois mundos: no B há uma peça do Mestre escondida bem no ponto pedido, e outra atrás do muro.
  const a = await comPecas();
  const b = await comPecas();
  const [i1, i2, i3, i4] = [1, 2, 3, 4].map(() => crypto.randomUUID() as string);
  try {
    await b.faz(PECA_3);
    await b.faz(PECA_4);
    const recebido: string[] = [];
    /** O mesmo gesto nos dois mundos: o que volta ao jogador tem de ser igual, fora as horas. */
    const nosDois = async (nome: string, gesto: (c: typeof a) => Promise<unknown>) => {
      const semHoras = (x: unknown) => JSON.stringify(x, (k, v) => k === "criado_em" || k === "mudou_em" ? "hora" : v);
      const [ra, rb] = [semHoras(await gesto(a)), semHoras(await gesto(b))];
      assertEquals(rb, ra, nome);
      recebido.push(rb);
      return JSON.parse(rb);
    };
    const resposta = (r: Awaited<ReturnType<typeof chamar>>) => [r.status, r.texto.replace(/"\d{4}-\d\d-\d\dT[^"]*"/g, '"hora"')];
    const leituras = (nome: string) =>
      nosDois(nome, async (c) => [
        await c.le(U.jogador),
        await c.le(U.jogador2),
        (await rpcComo(U.jogador, "grid_abrir_do_jogador", { p_combate: c.combate })).corpo.vista,
      ]);

    await nosDois("pedir", async (c) => resposta(await c.pedir("j7", pedido(1, "Pular até ali", [300, 380]), i1)));
    for (const c of [a, b]) await c.responder(i1, "recusar");
    const [[lido]] = await leituras("recusado sem resposta");
    assertEquals([lido.estado, lido.resposta, lido.regua, Object.keys(lido).sort()], ["recusado", null, null,
      ["criado_em", "estado", "id", "mudou_em", "peca", "peca_fora", "ponto", "proposta", "regua", "resposta", "texto"]]);
    await nosDois("pedir de novo", async (c) => resposta(await c.pedir("j7", pedido(), i2)));
    for (const c of [a, b]) await c.responder(i2, "recusar", null, "Não dá para passar.");
    assertEquals((await leituras("recusado com resposta"))[0][0].resposta, "Não dá para passar.");
    // Pedir pela peça escondida, pela do muro, pela de outro e pela que não existe: a mesma recusa.
    const recusas = new Set<string>();
    for (const peca of [2, 3, 4, 99]) recusas.add(JSON.stringify(await nosDois(`pela ${peca}`, async (c) => resposta(await c.pedir("j7", pedido(peca))))));
    assertEquals([...recusas], [JSON.stringify([200, JSON.stringify(SEM_A_PECA)])]);
    // E o confirmar, aceito e recusado.
    await nosDois("pedir com preço", async (c) => resposta(await c.pedir("j7", pedido(), i3)));
    for (const c of [a, b]) await c.responder(i3, "preco", [2, 1, 1]);
    await nosDois("confirmar", async (c) => resposta(await c.confirmar("j7", i3, 1)));
    await nosDois("outro", async (c) => resposta(await c.pedir("j7", pedido(), i4)));
    for (const c of [a, b]) await c.responder(i4, "preco", [2, 1, 1]);
    await nosDois("confirmar ocupada", async (c) => resposta(await c.confirmar("j7", i4, 1)));
    await leituras("no fim");
    const tudo = recebido.join("\n");
    for (const peca of [3, 4]) assert(!tudo.includes(String(au(peca))), `o número da peça ${peca} chegou ao jogador`);
    for (const x of ['"seq"', '"n"', "intencao", "usuario", "hash"]) assert(!tudo.includes(x), `${x} chegou ao jogador`);
  } finally {
    await a.parar();
    await b.parar();
  }
});
