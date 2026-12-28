// A projeção para os jogadores (ADR 0018) na função `mesa-intencao`, contra o
// Postgres de teste com as tabelas de `grid-mesa.sql` e `grid-vista.sql`, atrás
// de um PostgREST de verdade, com o WebAssembly de `cargo xtask mesa`.
//
// O que se prova aqui:
//  * a vista e os lotes gravados são os das fixtures do motor, byte a byte
//    (com a chave das fixtures no lugar da sorteada), numa partida inteira;
//  * um jogador simulado, que só aplica os lotes que o canal recebeu, chega a
//    cada passo à mesma vista e ao mesmo hash que o banco guardou e que a
//    chamada `vista` do motor dá (com a chave de verdade do combate);
//  * lote nulo não grava, não anda o `aseq` e não manda mensagem;
//  * a falha do `filtrar` recusa tudo, sem gravar; a vista guardada estragada
//    se refaz; a vista anterior nunca vem do pedido;
//  * a chave não sai: nem em resposta, nem em log, nem em tabela do jogador.

import { intencao, PADRAO } from "./nucleo.ts";
import { separarFiltro } from "./projecao.ts";
import type { Banco, Carga, Motor } from "./tipos.ts";
import {
  assert,
  assertEquals,
  chamar,
  criarDeps,
  jwtUsuario,
  lerFixture,
  MESA_URL,
  motor,
  novaMesa,
  rest,
  restComo,
  restOk,
  rpcComo,
  servir,
  U,
} from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL }; // os testes que trocam o banco ou o motor da função não rodam com a função montada fora
const FIXTURES = new URL("../../../crates/centelha-grid/tests/fixtures/mesa/", import.meta.url);
const PASSOS = [...Deno.readDirSync(new URL("cenario/", FIXTURES))].map((e) => e.name)
  .filter((n) => n.endsWith(".json")).sort();
const CHAVE_DAS_FIXTURES: string = lerFixture("lotes/00.json").chave;

// ------------------------------------------------------------------ apoio

/** O banco real, vendo (e, se pedido, trocando a chave de) cada carga que a função faz. */
function observar(base: Banco, chaveFixa?: string): { banco: Banco; cargas: Carga[] } {
  const cargas: Carga[] = [];
  const banco: Banco = {
    ...base,
    carregar: async (c, u, i) => {
      const r = await base.carregar(c, u, i);
      if (r === null) return r;
      const x = chaveFixa && r.chave ? { ...r, chave: chaveFixa } : r;
      cargas.push(structuredClone(x));
      return x;
    },
  };
  return { banco, cargas };
}

/** O console.error da função, recolhido: a chave não pode estar nele. */
function recolherErros(): { linhas: string[]; soltar: () => void } {
  const original = console.error;
  const linhas: string[] = [];
  console.error = (...a: unknown[]) => {
    linhas.push(a.map(String).join(" "));
  };
  return { linhas, soltar: () => (console.error = original) };
}

interface Cena {
  url: string;
  jwt: string;
  deps: ReturnType<typeof criarDeps>;
  parar: () => Promise<void>;
  combate: string;
  mesa: string;
}

async function nova(
  config: Partial<typeof PADRAO> = {},
  banco?: Banco,
  trocaMotor?: Partial<Motor>,
): Promise<Cena> {
  const deps = criarDeps(config, banco);
  if (trocaMotor) deps.nucleo.motor = { ...deps.nucleo.motor, ...trocaMotor };
  const s = servir(deps);
  const jwt = await jwtUsuario(U.mestre);
  const { mesa, mapa } = await novaMesa();
  const r = await chamar(s.url, jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
  assertEquals(r.status, 201, JSON.stringify(r.corpo));
  return { url: s.url, jwt, deps, parar: s.parar, combate: r.corpo.combate, mesa };
}

async function vistaGuardada(combate: string) {
  const l = await restOk(`/grid_vista?combate_id=eq.${combate}&audiencia=eq.jogadores`) as any[];
  assertEquals(l.length, 1);
  return l[0] as { aseq: number; nseq: number; vista: string | null; hash_visao: string | null };
}

async function lotesGuardados(combate: string) {
  return await restOk(`/grid_lote?combate_id=eq.${combate}&audiencia=eq.jogadores&order=aseq`) as
    { aseq: number; lote: string; hash_visao: string }[];
}

async function canal(combate: string) {
  return await restOk("/rpc/teste_canal", { method: "POST", body: JSON.stringify({ p_combate: combate }) }) as
    { topico: string; evento: string; privado: boolean; payload: { a: number; h: string; n: number; l?: string } }[];
}

/** A chave do combate, como só o servidor a lê. */
async function chaveDe(combate: string): Promise<string> {
  const c = await restOk("/rpc/grid_carregar_vista", {
    method: "POST",
    body: JSON.stringify({ p_combate: combate, p_usuario: U.mestre, p_intencao: null }),
  }) as Carga;
  assert(c.chave !== null && /^[0-9a-f]{32}$/.test(c.chave));
  return c.chave;
}

/** Os passos do cenário das fixtures que a função recebe (os do Mestre pelo HTTP, os de `jogador:N` pelo núcleo). */
function passosDeIntencao(): { nome: string; n: number; d: any }[] {
  const lista = [];
  for (const nome of PASSOS) {
    const d = lerFixture(`cenario/${nome}`);
    if (d.chamada === "intencao" || d.chamada === "desfazer") lista.push({ nome, n: Number(nome.slice(0, 2)), d });
  }
  return lista;
}

async function passar(c: Cena, p: { nome: string; d: any }): Promise<{ status: number; corpo: any }> {
  const texto = JSON.stringify(p.d.intencao);
  const id = crypto.randomUUID();
  if (p.d.papel === "mestre") return await chamar(c.url, c.jwt, { acao: "intencao", combate: c.combate, id }, texto);
  const r = await intencao(c.deps.nucleo, U.mestre, { combate: c.combate, id, texto }, p.d.papel);
  return { status: r.status, corpo: r.corpo };
}

/** O jogador simulado: só aplica os lotes que o canal recebeu (e busca o que a mensagem trouxe sem o lote). */
class JogadorSimulado {
  vista = "";
  hash = "";
  aseq = 0;
  aplicados: string[] = [];
  constructor(private combate: string) {}

  /** O que ele lê ao entrar: a vista de agora, que o combate já traz desde que nasce. */
  static async entrar(combate: string): Promise<JogadorSimulado> {
    const j = new JogadorSimulado(combate);
    const r = await rpcComo(U.jogador, "grid_abrir_do_jogador", { p_combate: combate });
    assertEquals(r.status, 200);
    [j.vista, j.hash, j.aseq] = [r.corpo.vista, r.corpo.hash_visao, r.corpo.aseq];
    return j;
  }

  async sincronizar(): Promise<void> {
    const msgs = await canal(this.combate);
    for (const m of msgs) {
      if (m.evento === "mapa") continue; // o mapa.test.ts prova
      assertEquals(m.topico, `combate:${this.combate}:jogadores`);
      assertEquals(m.evento, "lote");
      assertEquals(m.privado, true);
      if (m.payload.a <= this.aseq) continue;
      assertEquals(m.payload.a, this.aseq + 1, "o aseq não pode ter buraco");
      let lote = m.payload.l;
      if (lote === undefined) {
        const r = await rpcComo(U.jogador, "grid_lotes_desde", { p_combate: this.combate, p_aseq: m.payload.a - 1, p_nseq: null, p_limite: 1 });
        assertEquals(r.status, 200);
        lote = r.corpo.lotes[0].lote as string;
      }
      const r = JSON.parse(motor.aplicar_lote(this.vista, lote));
      assert(r.vista !== undefined, `aplicar_lote: ${JSON.stringify(r)}`);
      this.vista = JSON.stringify(r.vista);
      this.hash = r.hash_visao;
      assertEquals(this.hash, m.payload.h, "o hash da mensagem é o da vista que o jogador montou");
      this.aseq = m.payload.a;
      this.aplicados.push(lote);
    }
  }
}

// ------------------------------------------------------------------ testes

Deno.test("a partida das fixtures: a vista e os lotes gravados são os das fixtures, byte a byte", dentro, async () => {
  const { banco } = observar(criarDeps().nucleo.banco, CHAVE_DAS_FIXTURES);
  const c = await nova({}, banco);
  try {
    let comparados = 0;
    let anterior = ""; // a vista guardada antes do passo
    for (const p of passosDeIntencao()) {
      const antes = await vistaGuardada(c.combate);
      anterior = antes.vista ?? "";
      const r = await passar(c, p);
      assertEquals(r.status, 200, `${p.nome}: ${JSON.stringify(r.corpo)}`);
      const f = lerFixture(`lotes/${String(p.n).padStart(2, "0")}.json`);
      const depois = await vistaGuardada(c.combate);
      const lotes = await lotesGuardados(c.combate);
      if (r.corpo.recusa !== undefined) {
        assertEquals(depois, antes, `${p.nome}: a recusa não toca na vista`);
        continue;
      }
      const esperadaVista = JSON.stringify(f.resposta.vista);
      if (f.resposta.lote === null) {
        // Nada para os jogadores: a vista guardada fica a mesma, byte a byte, e o aseq não anda.
        assertEquals(depois, antes, `${p.nome}: lote nulo não toca na vista`);
        assertEquals(depois.vista, esperadaVista, `${p.nome}: a vista`);
        continue;
      }
      assertEquals(depois.aseq, antes.aseq + 1, `${p.nome}: o aseq anda de 1 em 1`);
      assertEquals(lotes.length, depois.aseq);
      // A vista de agora é a da fixture. O lote só é igual quando o servidor partiu da mesma vista anterior.
      assertEquals(depois.vista, esperadaVista, `${p.nome}: a vista guardada`);
      assertEquals(depois.hash_visao, f.resposta.hash_visao, `${p.nome}: o hash da vista`);
      const lote = lotes.at(-1)!;
      assertEquals(lote.hash_visao, f.resposta.hash_visao);
      if (anterior === JSON.stringify(f.vista_anterior)) {
        assertEquals(lote.lote, JSON.stringify(f.resposta.lote), `${p.nome}: o lote`);
        comparados++;
      } else {
        assertEquals(JSON.parse(lote.lote).tipo, "vista", `${p.nome}: sem a mesma vista anterior vai a inteira`);
      }
    }
    assert(comparados >= 10, `só ${comparados} lotes comparados byte a byte`);
  } finally {
    await c.parar();
  }
});

Deno.test("o jogador simulado, que só aplica os lotes do canal, chega à vista e ao hash que o banco guardou", async () => {
  const c = await nova();
  try {
    const chave = await chaveDe(c.combate);
    const jogador = await JogadorSimulado.entrar(c.combate);
    const erros = recolherErros();
    const corpos: string[] = [];
    let semLote = 0;
    try {
      for (const p of passosDeIntencao()) {
        const antes = await vistaGuardada(c.combate);
        const r = await passar(c, p);
        corpos.push(JSON.stringify(r.corpo));
        assertEquals(r.status, 200, `${p.nome}: ${JSON.stringify(r.corpo)}`);
        const depois = await vistaGuardada(c.combate);
        await jogador.sincronizar();
        if (depois.aseq === antes.aseq) semLote++;
        // O jogador chegou onde o banco está.
        assertEquals(jogador.aseq, depois.aseq, p.nome);
        if (depois.vista !== null) {
          assertEquals(jogador.vista, depois.vista, `${p.nome}: a vista montada pelos lotes é a guardada`);
          assertEquals(jogador.hash, depois.hash_visao, p.nome);
        }
        // Quem lê pela função vê o mesmo (o jogador e a TV, que é conta de jogador).
        const v = await rpcComo(U.jogador, "grid_visao_jogador", { p_combate: c.combate });
        assertEquals(v.status, 200);
        assertEquals(v.corpo.aseq, depois.aseq);
        assertEquals(v.corpo.vista, depois.vista);
      }
    } finally {
      erros.soltar();
    }
    assert(semLote >= 5, `esperava vários passos sem lote, e foram ${semLote}`);
    const lotes = await lotesGuardados(c.combate);
    // A secreta revelada no passo 48 manda também o mapa novo, uma vez só.
    const todas = await canal(c.combate);
    const msgs = todas.filter((m) => m.evento !== "mapa");
    assertEquals(todas.length - msgs.length, 1, "um mapa novo, o da secreta revelada");
    assertEquals(msgs.length, lotes.length, "uma mensagem por lote, e nenhuma para o lote nulo");
    assertEquals(lotes.map((l) => l.aseq), lotes.map((_, i) => i + 1), "o aseq vai de 1 em 1");
    for (const m of msgs) if (m.payload.l !== undefined) assertEquals(m.payload.l, lotes[m.payload.a - 1].lote);

    // A prova de que a projeção usa a vista do BANCO: recalcular de fora o que o motor dá, com a vista anterior
    // guardada, o estado de agora e os eventos, e o resultado é o gravado.
    // (O último passo gravado é o que a função projetou; refaz o `filtrar` do penúltimo estado.)
    // As peças que o jogador vê estão nos números da audiência, não nos do motor.
    const final = JSON.parse(jogador.vista) as { pecas: { peca: number }[] };
    const vistos = final.pecas.map((q) => q.peca);
    const doMotor = new Map<number, number>();
    for (let k = 0; k < 40; k++) doMotor.set(k, JSON.parse(motor.numero(chave, "jogadores", k)).numero);
    const numerosDaAudiencia = new Set(doMotor.values());
    for (const n of vistos) assert(numerosDaAudiencia.has(n), `o número ${n} da vista não é de nenhuma peça (permutado)`);
    const mudaram = [...doMotor].filter(([k, n]) => k !== n).length;
    assert(mudaram >= 38, "a permutação muda os números (só um ponto fixo, no máximo, por acaso)");

    // A chave não sai: nem na resposta, nem no log, nem nas leituras do jogador, nem no canal.
    const tudo = [
      ...corpos,
      ...erros.linhas,
      JSON.stringify(await rpcComo(U.jogador, "grid_visao_jogador", { p_combate: c.combate })),
      JSON.stringify(await rpcComo(U.jogador, "grid_lotes_desde", { p_combate: c.combate, p_aseq: 0 })),
      JSON.stringify(todas),
      JSON.stringify(lotes),
      JSON.stringify(await vistaGuardada(c.combate)),
    ].join("\n");
    assert(!tudo.includes(chave), "a chave do combate vazou");
  } finally {
    await c.parar();
  }
});

Deno.test("a vista anterior vem do banco: parâmetros extras na chamada não mudam o que se grava", dentro, async () => {
  const { banco, cargas } = observar(criarDeps().nucleo.banco);
  const c = await nova({}, banco);
  try {
    const passos = passosDeIntencao().filter((p) => p.d.papel === "mestre").slice(0, 6);
    let ultimaEntrada: Record<string, unknown> | null = null;
    for (const p of passos) {
      const id = crypto.randomUUID();
      // Parâmetros de que a função não sabe: a vista, a chave e a audiência de mentira.
      const r = await chamar(c.url, c.jwt, {
        acao: "intencao", combate: c.combate, id,
        vista: '{"v":1,"audiencia":"jogadores","tick":99,"pecas":[],"portas":[],"marcas":[]}',
        chave: "00".repeat(16), audiencia: "mestre", vista_anterior: "x",
      }, JSON.stringify(p.d.intencao));
      assertEquals(r.status, 200, `${p.nome}: ${JSON.stringify(r.corpo)}`);
      if (r.corpo.eventos === undefined) continue;
      const g = await vistaGuardada(c.combate);
      const carga = cargas.at(-1)!; // a carga desta intenção: a vista anterior que o banco deu
      const chave = carga.chave!;
      const estado = await rpcComo(U.mestre, "grid_visao_atual", { p_combate: c.combate });
      assertEquals(estado.status, 200);
      // Recalcula de fora, com o que o banco tinha: o resultado é o gravado.
      const texto = motor.filtrar(carga.vista ?? "", Uint8Array.from(atob(estado.corpo.instantaneo), (ch) => ch.charCodeAt(0)),
        carga.mapa, "jogadores", JSON.stringify(r.corpo.eventos), chave);
      const f = separarFiltro(texto);
      if (f.lote === null) assertEquals(g.vista, carga.vista, p.nome);
      else {
        assertEquals(g.vista, f.vista, `${p.nome}: a vista gravada é a do filtrar sobre a vista do banco`);
        assertEquals((await lotesGuardados(c.combate)).at(-1)!.lote, f.lote);
      }
      ultimaEntrada = r.corpo;
    }
    assert(ultimaEntrada !== null);
  } finally {
    await c.parar();
  }
});

Deno.test("a repetição pela rede não projeta de novo: sem lote, sem mensagem e sem a chave na carga", dentro, async () => {
  const { banco, cargas } = observar(criarDeps().nucleo.banco);
  const c = await nova({}, banco);
  try {
    const passos = passosDeIntencao().filter((p) => p.d.papel === "mestre");
    const p = passos.find((q) => q.n >= 2)!;
    for (const q of passos.filter((x) => x.n < p.n)) await passar(c, q);
    const id = crypto.randomUUID();
    const texto = JSON.stringify(p.d.intencao);
    const r1 = await chamar(c.url, c.jwt, { acao: "intencao", combate: c.combate, id }, texto);
    assertEquals(r1.status, 200);
    const g1 = await vistaGuardada(c.combate);
    const n1 = (await canal(c.combate)).length;
    const r2 = await chamar(c.url, c.jwt, { acao: "intencao", combate: c.combate, id }, texto);
    assertEquals(r2.status, 200);
    assertEquals(r2.corpo.eventos, r1.corpo.eventos);
    assertEquals(await vistaGuardada(c.combate), g1);
    assertEquals((await canal(c.combate)).length, n1);
    const repetida = cargas.at(-1)!;
    assert(repetida.repetida !== null);
    assertEquals([repetida.chave, repetida.vista, repetida.aseq], [null, null, null], "a repetição não leva a chave");
  } finally {
    await c.parar();
  }
});

Deno.test("a falha do filtrar recusa a intenção inteira, sem gravar nada, e sem a chave no log", dentro, async () => {
  const falhas: Record<string, (anterior: string) => string> = {
    "erro do motor": () => '{"erro":"chave_invalida","frase":"a chave não é hexadecimal"}',
    "vista_invalida sempre (até com a vista vazia)": () => '{"erro":"vista_invalida","frase":"x"}',
    "resposta cortada": () => '{"lote":{"v":1,"tipo":"vista"',
    "resposta sem a vista": () => '{"lote":{"v":1},"hash_visao":"0123456789abcdef"}',
    "hash torto": () => '{"lote":{"v":1},"vista":{"v":1},"hash_visao":"XYZ"}',
    "texto qualquer": () => "lixo",
  };
  for (const [nome, resposta] of Object.entries(falhas)) {
    const { banco, cargas } = observar(criarDeps().nucleo.banco);
    const c = await nova({}, banco, { filtrar: (anterior) => resposta(anterior) });
    const erros = recolherErros();
    try {
      const p = passosDeIntencao().find((q) => q.d.papel === "mestre" && q.n >= 1)!;
      const antes = await rpcComo(U.mestre, "grid_visao_atual", { p_combate: c.combate });
      const r = await passar(c, p);
      assertEquals([r.status, r.corpo], [500, { erro: "projecao" }], nome);
      const depois = await rpcComo(U.mestre, "grid_visao_atual", { p_combate: c.combate });
      assertEquals(depois.corpo, antes.corpo, `${nome}: nada gravado (estado e seq)`);
      assertEquals((await vistaGuardada(c.combate)).aseq, 0);
      assertEquals((await lotesGuardados(c.combate)).length, 0);
      assertEquals((await canal(c.combate)).length, 0, `${nome}: nenhuma mensagem`);
      assert(erros.linhas.some((l) => l.includes("projecao")), `${nome}: o log diz o que houve`);
      const chave = cargas.at(-1)!.chave!;
      assert(!erros.linhas.join("\n").includes(chave), `${nome}: a chave está no log`);
      assert(!JSON.stringify(r.corpo).includes(chave));
    } finally {
      erros.soltar();
      await c.parar();
    }
  }
});

Deno.test("a chave nula ou torta na carga recusa tudo (500 projecao), sem chamar o motor e sem gravar", dentro, async () => {
  // Permutar com uma chave de mentira (zero, por exemplo) seria a pior consequência: nenhuma delas pode passar.
  for (const chave of [null, "", "xyz", "0".repeat(31), "0".repeat(33), "A".repeat(32), "g".repeat(32), "0".repeat(32).toUpperCase() + " "]) {
    const real = criarDeps().nucleo.banco;
    const banco: Banco = { ...real, carregar: async (c, u, i) => {
      const r = await real.carregar(c, u, i);
      return r === null || r.repetida ? r : { ...r, chave };
    } };
    let chamadas = 0;
    const filtrar = () => {
      chamadas++;
      return "{}";
    };
    const c = await nova({}, banco, { filtrar });
    const erros = recolherErros();
    try {
      const p = passosDeIntencao().find((q) => q.d.papel === "mestre" && q.n >= 1)!;
      const antes = await rpcComo(U.mestre, "grid_visao_atual", { p_combate: c.combate });
      const r = await passar(c, p);
      assertEquals([r.status, r.corpo], [500, { erro: "projecao" }], `chave ${JSON.stringify(chave)}`);
      assertEquals(chamadas, 0, "o motor nem foi chamado");
      assertEquals((await rpcComo(U.mestre, "grid_visao_atual", { p_combate: c.combate })).corpo, antes.corpo);
      assertEquals((await lotesGuardados(c.combate)).length, 0);
      assertEquals((await canal(c.combate)).length, 0);
      assert(erros.linhas.some((l) => l.includes("projecao sem_chave")), "o log diz o código");
    } finally {
      erros.soltar();
      await c.parar();
    }
  }
});

Deno.test("a vista guardada que o motor não lê se refaz sem memória, e o lote vai como vista inteira", dentro, async () => {
  const c = await nova();
  const erros = recolherErros();
  try {
    const passos = passosDeIntencao().filter((p) => p.d.papel === "mestre");
    const [a, b] = [passos.find((p) => p.n === 2)!, passos.find((p) => p.n > 2)!];
    for (const p of passos.filter((q) => q.n < b.n)) {
      const r = await passar(c, p);
      assertEquals(r.status, 200);
    }
    const antes = await vistaGuardada(c.combate);
    assert(antes.vista !== null && a !== undefined);
    // Estraga a vista guardada (o hash segue no formato; o texto é o de uma versão que o motor não lê, sem o chão).
    await restOk(`/grid_vista?combate_id=eq.${c.combate}&audiencia=eq.jogadores`, {
      method: "PATCH",
      body: JSON.stringify({ vista: '{"v":99,"pecas":[],"portas":[],"marcas":[]}' }),
    });
    const r = await passar(c, b);
    assertEquals(r.status, 200, JSON.stringify(r.corpo));
    assert(erros.linhas.some((l) => l.includes("vista_guardada_refeita")), "o log diz que a vista guardada foi refeita");
    const depois = await vistaGuardada(c.combate);
    assertEquals(depois.aseq, antes.aseq + 1);
    const lote = (await lotesGuardados(c.combate)).at(-1)!;
    assertEquals(JSON.parse(lote.lote).tipo, "vista", "sem a vista anterior, vai a inteira");
    // E a vista inteira é a que o motor dá sem memória sobre o estado de agora.
    const chave = await chaveDe(c.combate);
    const e = await rpcComo(U.mestre, "grid_visao_atual", { p_combate: c.combate });
    const v = JSON.parse(motor.vista(Uint8Array.from(atob(e.corpo.instantaneo), (ch) => ch.charCodeAt(0)),
      (await restOk(`/grid_mapa?mesa_id=eq.${c.mesa}&select=texto`) as any[])[0].texto, "jogadores", "", chave));
    assertEquals(depois.vista, JSON.stringify(v.vista));
    assertEquals(depois.hash_visao, v.hash_visao);
  } finally {
    erros.soltar();
    await c.parar();
  }
});

Deno.test("seis intenções ao mesmo tempo: o aseq sai de 1 em 1 e o jogador simulado acompanha", dentro, async () => {
  const c = await nova({ prazoConflitoMs: 5000 });
  try {
    // Prepara: as peças do cenário, até o passo 04.
    for (const p of passosDeIntencao().filter((q) => q.n <= 4 && q.d.papel === "mestre")) {
      const r = await passar(c, p);
      assertEquals(r.status, 200, p.nome);
    }
    const virar = (i: number) => {
      const dir = [[-1, 1], [0, 1], [-1, 0], [0, -1]][i % 4];
      return JSON.stringify({ v: 1, tipo: "virar", peca: 1, direcao: dir });
    };
    const antes = await vistaGuardada(c.combate);
    const respostas = await Promise.all(
      Array.from({ length: 6 }, (_, i) =>
        chamar(c.url, c.jwt, { acao: "intencao", combate: c.combate, id: crypto.randomUUID() }, virar(i))),
    );
    const bons = respostas.filter((r) => r.status === 200 && r.corpo.eventos !== undefined);
    assert(bons.length >= 1);
    for (const r of respostas) assert(r.status === 200 || r.status === 409, JSON.stringify(r.corpo));
    const depois = await vistaGuardada(c.combate);
    const lotes = await lotesGuardados(c.combate);
    assertEquals(lotes.map((l) => l.aseq), lotes.map((_, i) => i + 1), "sem buraco e sem repetição");
    assert(depois.aseq >= antes.aseq);
    const jogador = await JogadorSimulado.entrar(c.combate);
    await jogador.sincronizar();
    assertEquals(jogador.aseq, depois.aseq);
    assertEquals(jogador.vista, depois.vista);
    assertEquals(jogador.hash, depois.hash_visao);
  } finally {
    await c.parar();
  }
});

Deno.test("o desfazer do que mudou a vista manda a vista inteira", dentro, async () => {
  const c = await nova();
  try {
    const jogador = await JogadorSimulado.entrar(c.combate);
    let desfeitos = 0;
    for (const p of passosDeIntencao().filter((q) => q.n <= 21)) {
      const antes = await vistaGuardada(c.combate);
      const r = await passar(c, p);
      assertEquals(r.status, 200, p.nome);
      await jogador.sincronizar();
      if (p.d.chamada === "desfazer" && r.corpo.eventos !== undefined) {
        const depois = await vistaGuardada(c.combate);
        if (depois.aseq > antes.aseq) {
          assertEquals(JSON.parse((await lotesGuardados(c.combate)).at(-1)!.lote).tipo, "vista", p.nome);
          desfeitos++;
        }
      }
    }
    assert(desfeitos >= 1, "o cenário desfaz o fechamento do Tick: a vista inteira");
    const g = await vistaGuardada(c.combate);
    assertEquals(jogador.vista, g.vista);
  } finally {
    await c.parar();
  }
});

Deno.test("o jogador lê só pelas funções: a chave, a vista e os lotes não são tabelas dele (nem do servidor, a chave)", async () => {
  const c = await nova();
  try {
    const p = passosDeIntencao().find((q) => q.n === 2)!;
    for (const q of passosDeIntencao().filter((x) => x.n <= 2 && x.d.papel === "mestre")) await passar(c, q);
    assert(p !== undefined);
    for (const tabela of ["grid_chave", "grid_vista", "grid_lote"]) {
      for (const sub of [U.jogador, U.mestre, U.fora, null]) {
        const r = await restComo(sub, `/${tabela}?select=*`);
        assert(r.status === 401 || r.status === 403, `${tabela} lida por ${sub}: ${r.status}`);
      }
    }
    // O servidor lê a vista e o lote, mas nem ele lê a chave direto da tabela.
    const dirChave = await rest("/grid_chave?select=*");
    await dirChave.text();
    assertEquals(dirChave.status, 403);
    const dirVista = await rest("/grid_vista?select=*");
    await dirVista.text();
    assertEquals(dirVista.status, 200);
    // Quem não é membro recebe o erro do combate que não existe.
    for (const sub of [U.fora, null]) {
      const r = await rpcComo(sub, "grid_visao_jogador", { p_combate: c.combate });
      const f = await rpcComo(sub, "grid_visao_jogador", { p_combate: crypto.randomUUID() });
      assertEquals([r.status, r.corpo], [f.status, f.corpo]);
    }
    // O jogador da mesa lê.
    const r = await rpcComo(U.jogador, "grid_visao_jogador", { p_combate: c.combate });
    assertEquals(r.status, 200);
    assert(!("chave" in r.corpo));
  } finally {
    await c.parar();
  }
});

Deno.test("o jogador não entra pela função: o 404 do combate que não existe, e nada gravado na vista", async () => {
  const c = await nova();
  try {
    const jwtJogador = await jwtUsuario(U.jogador);
    const antes = await vistaGuardada(c.combate);
    const r = await chamar(c.url, jwtJogador, { acao: "intencao", combate: c.combate, id: crypto.randomUUID() },
      JSON.stringify({ v: 1, tipo: "virar", peca: 1, direcao: [0, 1] }));
    assertEquals([r.status, r.corpo], [404, { erro: "combate_inexistente" }]);
    assertEquals(await vistaGuardada(c.combate), antes);
    assertEquals((await canal(c.combate)).length, 0);
  } finally {
    await c.parar();
  }
});

Deno.test("a separação do texto do motor não reescreve o lote nem a vista", () => {
  const lote = '{"v":1,"tipo":"diferenca","audiencia":"jogadores","diferenca":[{"op":"tick","tick":3}],"narracao":[]}';
  const vista = '{"v":1,"audiencia":"jogadores","tick":3,"pecas":[],"portas":[],"marcas":[],"x":"a\\"}{,\\\\"}';
  const texto = `{"lote":${lote},"vista":${vista},"hash_visao":"0123456789abcdef"}`;
  assertEquals(separarFiltro(texto), { lote, vista, hashVisao: "0123456789abcdef" });
  assertEquals(separarFiltro('{"lote":null,"vista":{"v":1},"hash_visao":"0123456789abcdef"}'),
    { lote: null, vista: null, hashVisao: null });
  for (const ruim of [
    "", "{}", '{"vista":{}}', '{"lote":{"a":1},"hash_visao":"0123456789abcdef"}',
    '{"lote":{"a":1},"vista":{},"hash_visao":"0123456789ABCDEF"}',
    '{"lote":{"a":1},"vista":{},"hash_visao":"0123456789abcdef"} ',
    '{"lote":{"a":1},"vista":{},"hash_visao":"0123456789abcdef","x":1}',
    '{"lote":{"a":"x},"vista":{},"hash_visao":"0123456789abcdef"}',
  ]) {
    let erro = false;
    try {
      separarFiltro(ruim);
    } catch {
      erro = true;
    }
    assert(erro, `devia recusar: ${ruim}`);
  }
});

Deno.test("uma recusa da mesa não toca na vista, no aseq nem no canal", dentro, async () => {
  const c = await nova();
  try {
    for (const q of passosDeIntencao().filter((x) => x.n <= 4 && x.d.papel === "mestre")) await passar(c, q);
    const antes = await vistaGuardada(c.combate);
    const n = (await canal(c.combate)).length;
    const r = await chamar(c.url, c.jwt, { acao: "intencao", combate: c.combate, id: crypto.randomUUID() },
      JSON.stringify({ v: 1, tipo: "virar", peca: 999, direcao: [0, 1] }));
    assertEquals(r.status, 200);
    assert(r.corpo.recusa !== undefined);
    assertEquals(await vistaGuardada(c.combate), antes);
    assertEquals((await canal(c.combate)).length, n);
  } finally {
    await c.parar();
  }
});
