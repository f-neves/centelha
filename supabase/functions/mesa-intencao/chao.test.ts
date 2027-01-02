// O chão que o grupo ainda não viu (`MESA_CHAO`), na função `mesa-intencao`, contra o Postgres de teste, com o
// WebAssembly de `cargo xtask mesa`.
//
//  * a chave decide só como o combate novo nasce: ligar ou desligar não muda nenhum que já existe;
//  * em todo caminho que grava o mapa dos jogadores (criar, revelar, desfazer, refazer, encerrar e reabrir), com a chave
//    ligada e desligada, o mapa é o do motor, com ou sem chão, e a vista segue a mesma escolha;
//  * nada do que sai para o jogador leva o chão não visto: nem as alturas dele, nem um byte que dependa delas;
//  * a jogada leva ao motor a vista guardada: o desnível que o grupo não viu corta a rota, no mesmo ponto com qualquer altura;
//  * a vista guardada que se perde recomeça escondendo o chão, e o mapa troca na mesma gravação.

import { jogada } from "./jogada.ts";
import { intencao } from "./nucleo.ts";
import { chaoDaVista } from "./projecao.ts";
import { cena, CHAVE, desfazer, PECA_1, porta, restaurar } from "./teste_cena.ts";
import type { Banco } from "./tipos.ts";
import { assert, assertEquals, chamar, criarDeps, estado, jwtUsuario, lerFixture, MAPA_TEXTO, MESA_URL, motor, rpcComo, sql, U } from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL };
const bytes = (b64: string) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));

/** O mapa das fixtures com chão, terreno, beira e mureta do lado direito, atrás do muro em x = 500, que o grupo não vê. */
function mapaCom(fundo: number, topo: number, dificil: boolean): string {
  const m = JSON.parse(MAPA_TEXTO);
  m.version = 4;
  m.regioes.push({ tipo: "piso", pontos: [[700, 0], [1000, 0], [1000, 1000], [700, 1000]], altura: fundo });
  if (dificil) m.regioes.push({ tipo: "terreno-dificil", pontos: [[550, 100], [650, 100], [650, 300], [550, 300]] });
  m.muros.push({ de: [600, 650], ate: [650, 650], espessura: 10, tapa: true, base: 0, topo });
  m.beiras = [...(m.beiras ?? []), { de: [700, 0], ate: [700, 1000] }];
  return JSON.stringify(m);
}
const FUNDO = -237;
const TOPO = 143;
const MAPA = mapaCom(FUNDO, TOPO, true);
/** As alturas do lado que o grupo não vê, como número inteiro de um JSON (e não um pedaço de identificador). */
const NAO_VISTAS = [new RegExp(`[:,\\[]${FUNDO}[,\\]}]`), new RegExp(`[:,\\[]${TOPO}[,\\]}]`)];

type Cena = Awaited<ReturnType<typeof cena>>;

/** Tudo o que o jogador lê: a abertura, os lotes, o canal e o mapa pedido à parte. */
async function tudo(c: Cena): Promise<{ abriu: any; texto: string }> {
  const { abriu, lotes, canal } = await c.jogador();
  const doJogador = (await rpcComo(U.jogador, "grid_lotes_do_jogador", { p_combate: c.combate, p_aseq: 0, p_nseq: 0, p_mseq: 0 })).corpo;
  assert(doJogador.mapa?.t, "o mapa pedido à parte vem");
  return { abriu, texto: JSON.stringify([abriu, lotes, canal, doJogador]).replaceAll("\\", "") };
}

/** O mapa e a vista guardados são os do motor, os dois com o chão visto ou os dois sem ele. */
async function conferir(c: Cena, chao: boolean, quando: string, mapa = MAPA): Promise<any> {
  const { abriu, texto } = await tudo(c);
  const inst = bytes((await estado(c.combate)).instantaneo);
  const doMotor = JSON.parse(chao ? motor.mapa_jogadores_sem_chao(inst, mapa) : motor.mapa_jogadores(inst, mapa)).mapa;
  assertEquals(abriu.mapa.t, JSON.stringify(doMotor), `${quando}: o mapa`);
  assertEquals(chaoDaVista(abriu.vista), chao ? "com" : "sem", `${quando}: a vista`);
  for (const x of NAO_VISTAS) assertEquals(x.test(texto), !chao, `${quando}: ${x} no que o jogador lê`);
  return abriu;
}

const pontas = (abriu: any) => JSON.parse(abriu.mapa.t).muros[2].tipo;

Deno.test("o combate nasce como a chave manda, com a vista e o mapa das fixtures", async () => {
  // Na função montada, a chave é a do ambiente com que ela subiu.
  const montada = Deno.env.get("MESA_CHAO") === "1";
  for (const chao of MESA_URL ? [montada] : [false, true]) {
    const mapa = JSON.stringify(lerFixture("mapa-chao.json"));
    const c = await cena({ chao }, mapa);
    try {
      const a = (await c.jogador()).abriu;
      if (chao) {
        const f = lerFixture("chao/00.json").resposta;
        assertEquals([a.vista, a.hash_visao], [JSON.stringify(f.vista), f.hash_visao]);
        assertEquals(a.mapa.t, JSON.stringify(lerFixture("chao/mapa.json").resposta.mapa));
      } else {
        assertEquals(chaoDaVista(a.vista), "sem");
        assert(a.mapa.t.includes('"altura":-250') && a.mapa.t.includes('"topo":90'), "o mapa de sempre, com o chão");
      }
    } finally {
      await c.parar();
    }
  }
});

Deno.test("criar, revelar, desfazer, refazer, encerrar e reabrir: o mapa e a vista seguem o que o combate é", dentro, async () => {
  for (const chao of [false, true]) {
    const c = await cena({ chao }, MAPA);
    const encerrar = async (p_encerrar: boolean) =>
      assertEquals((await rpcComo(U.mestre, "grid_encerrar_combate", { p_combate: c.combate, p_encerrar })).status, 200);
    const quando = (x: string) => `chave ${chao ? "ligada" : "desligada"}, ${x}`;
    try {
      const nasceu = await conferir(c, chao, quando("ao criar"));
      await c.faz(PECA_1);
      await conferir(c, chao, quando("com a peça"));
      const [{ seq }] = await c.faz(porta("revelar"));
      const revelada = await conferir(c, chao, quando("ao revelar"));
      assertEquals([pontas(nasceu), pontas(revelada)], [undefined, "porta"]);
      await c.faz(desfazer(seq));
      const desfeita = await conferir(c, chao, quando("ao desfazer"));
      assertEquals([desfeita.mapa.t, desfeita.mapa.m], [nasceu.mapa.t, revelada.mapa.m + 1]);
      await c.faz(restaurar(seq));
      assertEquals((await conferir(c, chao, quando("ao refazer"))).mapa.t, revelada.mapa.t);
      await encerrar(true);
      await conferir(c, chao, quando("encerrado"));
      await encerrar(false);
      await conferir(c, chao, quando("reaberto"));
      await c.faz({ v: 1, tipo: "virar", peca: 1, direcao: [0, 1] });
      const fim = await conferir(c, chao, quando("depois de reabrir"));

      // Quem só aplica os lotes, desde o começo, chega à mesma vista.
      const { corpo } = await rpcComo(U.jogador, "grid_lotes_desde", { p_combate: c.combate, p_aseq: 0 });
      let vista = nasceu.vista;
      for (const l of corpo.lotes) {
        const r = JSON.parse(motor.aplicar_lote(vista, l.lote));
        assertEquals(r.hash_visao, l.hash_visao, JSON.stringify(r).slice(0, 200));
        vista = JSON.stringify(r.vista);
      }
      assertEquals(vista, fim.vista, quando("os lotes"));
    } finally {
      await c.parar();
    }
  }
});

Deno.test("a chave não mexe no combate que já existe: ligada depois, o de antes tem os mesmos bytes; desligada, o novo segue escondendo", dentro, async () => {
  const roteiro = [PECA_1, porta("revelar"), desfazer(2), restaurar(2), { v: 1, tipo: "virar", peca: 1, direcao: [0, 1] }];
  const jogar = async (nasce: boolean, depois: boolean) => {
    const c = await cena({ chao: nasce }, MAPA);
    try {
      c.deps.nucleo.config = { ...c.deps.nucleo.config, chao: depois };
      for (const i of roteiro) await c.faz(i);
      const a = await conferir(c, nasce, `nasceu ${nasce}, virou ${depois}`);
      const { corpo } = await rpcComo(U.jogador, "grid_lotes_desde", { p_combate: c.combate, p_aseq: 0 });
      return JSON.stringify([a.vista, a.hash_visao, a.mapa, corpo.lotes]);
    } finally {
      await c.parar();
    }
  };
  for (const nasce of [false, true]) assertEquals(await jogar(nasce, !nasce), await jogar(nasce, nasce));
});

Deno.test("dois mapas que só diferem no que o grupo não viu: com a chave ligada, o jogador recebe os mesmos bytes", dentro, async () => {
  /** O que o jogador recebe, sem o que é sorteado: os identificadores do canal e a hora. */
  const lido = async (c: Cena) => {
    const { abriu, lotes, canal } = await c.jogador();
    return JSON.stringify([abriu, lotes, canal.map((m: any) => [m.evento, { ...m.payload, id: null }])]).replaceAll(c.combate, "este");
  };
  const jogar = async (mapa: string) => {
    const c = await cena({ chao: true }, mapa);
    const j7 = await jwtUsuario(U.jogador);
    const p = JSON.parse(motor.numero(CHAVE, "jogadores", 1)).numero;
    const joga = async (i: unknown) => {
      await sql(`update public.grid_jogador set fichas = 10, fichas_em = clock_timestamp() where mesa_id = '${c.mesa}'`);
      const r = await chamar(c.url, j7, { acao: "jogada", combate: c.combate, id: crypto.randomUUID() }, JSON.stringify(i));
      return [r.status, r.texto];
    };
    try {
      const respostas = [await lido(c)];
      const passo = async (f: () => Promise<unknown>) => respostas.push(JSON.stringify(await f()), await lido(c));
      await c.faz(PECA_1);
      await passo(() => joga({ v: 1, tipo: "virar", peca: p, direcao: [1, 0] }));
      // O jogador tenta ir para o lado que não vê, na linha da porta fechada e por dentro do muro.
      await passo(() => joga({ v: 1, tipo: "mover", peca: p, rota: [[300, 200], [300, 450], [800, 450]], visto: [300, 200] }));
      await passo(() => joga({ v: 1, tipo: "ordem", peca: p, ordem: { tipo: "caminho", pontos: [[300, 200], [300, 450], [800, 450]], passo: 250, salto: false } }));
      await passo(() => c.faz(porta("revelar")));
      const [{ seq }] = await c.faz({ v: 1, tipo: "virar", peca: 1, direcao: [0, 1] });
      await passo(() => c.faz(desfazer(seq)).then(() => null));
      // E a prova de que a diferença existe: passada a porta comum, o chão de lá se vê da beira dele.
      await c.faz({ v: 1, tipo: "porta", peca: null, muro: 1, acao: "abrir" });
      await c.faz({ v: 1, tipo: "reposicionar", peca: 1, destino: [670, 450] });
      return { respostas, aberta: await lido(c) };
    } finally {
      await c.parar();
    }
  };
  const [a, b] = [await jogar(MAPA), await jogar(mapaCom(-90, 61, false))];
  assertEquals(a.respostas, b.respostas);
  assert(a.aberta !== b.aberta, "da beira, o grupo vê o chão de lá");
  assert(!NAO_VISTAS[0].test(b.aberta.replaceAll("\\", "")) && NAO_VISTAS[0].test(a.aberta.replaceAll("\\", "")), "e a altura dele chega");
});

Deno.test("a jogada que passa por um desnível que o grupo não viu: a peça para antes dele, no mesmo ponto com qualquer altura", dentro, async () => {
  const jogar = async (altura: number, chao = true) => {
    const m = JSON.parse(MAPA_TEXTO);
    // Um canto que não se vê de (300, 200), nem com a porta aberta.
    m.regioes.push({ tipo: "piso", pontos: [[700, 0], [1000, 0], [1000, 150], [700, 150]], altura });
    m.beiras = [{ de: [700, 0], ate: [700, 150] }, { de: [700, 150], ate: [1000, 150] }];
    const c = await cena({ chao }, JSON.stringify(m));
    try {
      await c.faz(PECA_1);
      await c.faz({ v: 1, tipo: "porta", peca: null, muro: 1, acao: "abrir" });
      const p = JSON.parse(motor.numero(CHAVE, "jogadores", 1)).numero;
      const rota = [[300, 200], [450, 450], [600, 450], [600, 100], [800, 100]];
      const r = await chamar(c.url, await jwtUsuario(U.jogador), { acao: "jogada", combate: c.combate, id: crypto.randomUUID() },
        JSON.stringify({ v: 1, tipo: "mover", peca: p, rota, visto: [300, 200] }));
      const [{ caminho } = { caminho: null }] = (await sql(`select e.evento->'caminho' as caminho from public.grid_evento e
        where e.combate_id = '${c.combate}' and e.evento->>'tipo' = 'movida'`)) as { caminho: number[][] | null }[];
      return [r.status, r.texto, caminho];
    } finally {
      await c.parar();
    }
  };
  const um = await jogar(FUNDO);
  // Da beira o grupo passa a ver o chão de lá, então a vista de depois é outra; a resposta e a parada, não.
  assertEquals([um[0], um[1]], [200, '{"ok":true}']);
  const [x, y] = (um[2] as number[][]).at(-1)!;
  assert(x > 600 && x < 700 && y === 100, `a parada em ${x}, ${y}`);
  for (const altura of [-90, 50]) assertEquals(await jogar(altura), um, `${altura}`);
  // No combate que mostra o chão, o desnível recusa, como sempre.
  const semChao = await jogar(FUNDO, false);
  assertEquals([semChao[0], JSON.parse(semChao[1] as string).recusa, semChao[2]], [200, "bloqueado", null]);
});

Deno.test("a jogada leva ao motor a vista guardada: as fixtures do pedido com o chão na vista", dentro, async () => {
  const mapa = JSON.stringify(lerFixture("mapa-chao.json"));
  const deps = criarDeps().nucleo;
  for (const nome of ["a-beira-corta", "encostada-na-beira", "o-muro-recusa", "sem-o-chao-na-vista", "vista-invalida"]) {
    const f = lerFixture(`chao-ordem/${nome}.json`);
    const texto = JSON.stringify(f.intencao);
    // A vista que ainda não houve vai como `""`; a que o motor não lê, e que nem se reconhece, como `chao`.
    for (const vista of f.vista_texto === "" ? ["", null] : [f.vista_texto]) {
      const gravou: any[] = [];
      const carga = { seq: 40, base: 1, aseq: 3, tem_mapa: true, papel: f.papel, chave: f.chave, mapa, instantaneo: f.instantaneo_base64, vista };
      const banco = {
        carregarJogador: () => Promise.resolve(carga),
        anexarDoJogador: (g: unknown) => (gravou.push(g), Promise.resolve({ ok: true })),
      };
      const esperada = nome === "vista-invalida"
        ? JSON.parse(motor.intencao_jogador_vista(bytes(f.instantaneo_base64), mapa, f.papel, texto, f.chave, "chao"))
        : f.resposta;
      const original = console.error;
      const log: string[] = [];
      console.error = (...a: unknown[]) => void log.push(a.join(" "));
      let r;
      try {
        r = await jogada({ ...deps, banco: { ...deps.banco, ...banco } as unknown as Banco }, U.jogador, { combate: U.jogador, id: U.jogador, texto });
      } finally {
        console.error = original;
      }
      assertEquals([r.status, r.corpo], [200, esperada.jogador], nome);
      assertEquals(gravou.map((g) => [g.eventos, g.instantaneo, g.hash]), esperada.eventos ? [[esperada.eventos, esperada.instantaneo, esperada.hash]] : [], nome);
      assertEquals([...new Set(log)], nome === "vista-invalida" ? ["mesa-intencao: vista_guardada_refeita"] : [], nome);
    }
  }
});

Deno.test("o fechamento do Tick leva ao motor a vista guardada: a peça do grupo persegue pelo chão que ele viu", dentro, async () => {
  const mapa = JSON.stringify(lerFixture("mapa-fosso.json"));
  const deps = criarDeps().nucleo;
  for (const nome of ["com-o-chao", "sem-o-chao-na-vista", "vista-invalida", "ninguem-persegue"]) {
    const f = lerFixture(`chao-perseguicao/${nome}.json`);
    const texto = JSON.stringify(f.intencao);
    const gravou: any[] = [];
    const carga = {
      mesa: "m", sistema: "pgr", papel: "mestre", seq: 40, hash: "h", base: 1, aseq: 3, tem_mapa: true, repetida: null,
      chave: f.chave, mapa, instantaneo: f.instantaneo_base64, vista: f.vista_texto === "" ? null : f.vista_texto,
    };
    const banco = {
      carregar: () => Promise.resolve(carga),
      anexar: (a: any) => (gravou.push(a), Promise.resolve({ ok: true, repetida: false, seq: 41, seq_de: 41, seq_ate: 41, hash: a.hash, base: a.base })),
    };
    // a que o motor não lê, e que nem se reconhece, vai de novo como `chao`
    const esperada = nome === "vista-invalida" ? lerFixture("chao-perseguicao/com-o-chao.json").resposta : f.resposta;
    const original = console.error;
    console.error = () => {};
    let r;
    try {
      r = await intencao({ ...deps, banco: { ...deps.banco, ...banco } as unknown as Banco }, U.mestre, { combate: U.mestre, id: U.mestre, texto });
    } finally {
      console.error = original;
    }
    assertEquals([r.status, gravou.map((g) => [g.eventos, g.hash])], [200, [[esperada.eventos, esperada.hash]]], nome);
  }
});

Deno.test("a vista guardada que se perde: na dúvida, o chão se esconde, e o mapa troca na mesma gravação", dentro, async () => {
  const original = console.error;
  const log: string[] = [];
  console.error = (...a: unknown[]) => void log.push(a.join(" "));
  // O texto que fica no lugar da vista, e se o combate dali em diante esconde o chão.
  const casos: [string, boolean][] = [
    ["nem JSON é", true],
    ["[]", true],
    ['{"lixo":true}', true],
    ['{"v":99,"pecas":[],"portas":[],"marcas":[]}', false],
    ['{"v":99,"pecas":[],"portas":[],"marcas":[],"chao":{}}', true],
  ];
  try {
    for (const nasceu of [false, true]) {
      for (const [estragada, esconde] of casos) {
        // A que ainda se reconhece diz como o combate nasceu: estes dois casos só existem de um lado.
        if (nasceu ? esconde === false : estragada.includes('"chao"')) continue;
        const c = await cena({ chao: nasceu }, MAPA);
        const quando = `nasceu ${nasceu}, ${estragada}`;
        try {
          await c.faz(PECA_1);
          const antes = (await c.jogador()).abriu;
          await sql(`update public.grid_vista set vista = '${estragada}' where combate_id = '${c.combate}'`);
          await c.faz({ v: 1, tipo: "virar", peca: 1, direcao: [0, 1] });
          assertEquals(log.splice(0), ["mesa-intencao: vista_guardada_refeita"], quando);
          const depois = (await c.jogador()).abriu;
          assertEquals([chaoDaVista(depois.vista), depois.aseq], [esconde ? "com" : "sem", antes.aseq + 1], quando);
          const semChao = JSON.stringify(JSON.parse(motor.mapa_jogadores_sem_chao(bytes((await estado(c.combate)).instantaneo), MAPA)).mapa);
          const trocou = esconde && !nasceu;
          assertEquals(depois.mapa, trocou ? { m: antes.mapa.m + 1, a: depois.aseq, t: semChao } : antes.mapa, `${quando}: o mapa`);
          // E segue assim quando o mapa muda.
          await c.faz(porta("revelar"));
          const { abriu } = await c.jogador();
          assertEquals([chaoDaVista(abriu.vista), NAO_VISTAS[0].test(abriu.mapa.t)], [esconde ? "com" : "sem", !esconde], `${quando}: ao revelar`);
        } finally {
          await c.parar();
        }
      }
    }
  } finally {
    console.error = original;
  }
});
