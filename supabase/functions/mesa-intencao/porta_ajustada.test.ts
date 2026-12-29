// O ajuste da porta pelo Mestre (`ajustar_porta`, ADR 0017), na função `mesa-intencao`, contra o Postgres de teste, com o
// WebAssembly de `cargo xtask mesa`.
//
//  * o `cenario-porta-ajustada` inteiro, com o jogador pela porta dele: o banco guarda o evento e o instantâneo da versão 4
//    como as fixtures os dão, o desfazer e o refazer partem de um base da versão 4, e o conserto volta à 3;
//  * o mapa dos jogadores troca só quando a secreta se quebra à vista do grupo, no desfazer e no refazer;
//  * o ajuste que o grupo não percebe (trancar) não manda nada ao jogador, que só lê `trancada` depois que a peça dele tenta
//    abrir, e só daquela porta;
//  * do estrago, o jogador só lê `danificada` ou `quebrada`: com outro material, outros números e a tranca, postos pelo Mestre
//    ou pelo mapa da versão 5, o que ele recebe é igual, byte a byte;
//  * a chave na fechadura só muda o que ele recebe com a peça dele ao alcance da mão, e muda só isso, venha ela do
//    ajuste do Mestre ou do mapa da versão 5;
//  * o golpe do jogador fica no evento como ele o disse, e nada disso volta a ele.

import { cena, CHAVE } from "./teste_cena.ts";
import { assert, assertEquals, chamar, estado, FIXTURES, jwtUsuario, lerFixture, MAPA_TEXTO, MESA_URL, motor, rpcComo, sql, U } from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL };
const PASTA = "cenario-porta-ajustada";
const PASSOS = [...Deno.readDirSync(new URL(`${PASTA}/`, FIXTURES))].map((e) => e.name).filter((n) => n.endsWith(".json")).sort();
const PECA = lerFixture(`${PASTA}/01-por-a-peca-1.json`).intencao; // do jogador 7, junto das portas 1 e 2
const NUMERO: number = JSON.parse(motor.numero(CHAVE, "jogadores", 1)).numero;
/** A versão do instantâneo: o byte depois de `CGB`. */
const versao = (b64: string) => atob(b64).charCodeAt(3);
/** O que só o Mestre sabe de uma porta, e os nomes do evento e da intenção. */
const DO_MESTRE = ["feitio", "material", "propria", "absorcao", "vida", "trancada", "chave", "ferida", "resta", "inteira", "tabuas", "revelou",
  "porta_ajustada", "ajustar_porta"];
/** As portas que o texto dá por trancadas, pelo número do muro; `null` se a palavra aparece fora de uma porta da vista. */
function trancadas(texto: string): number[] | null {
  const portas = [...texto.matchAll(/\{"muro":(\d+),"pontas":[^{}]*"trancada":true[^{}]*\}/g)].map((m) => Number(m[1]));
  return portas.length === texto.split('"trancada"').length - 1 ? [...new Set(portas)] : null;
}

type Cena = Awaited<ReturnType<typeof cena>>;

/** Tudo o que o jogador lê: a abertura, os lotes, o canal e o mapa pedido à parte. */
async function lido(c: Cena): Promise<{ abriu: any; canal: any[]; texto: string }> {
  const { abriu, lotes, canal } = await c.jogador();
  const doJogador = (await rpcComo(U.jogador, "grid_lotes_do_jogador", { p_combate: c.combate, p_aseq: 0, p_nseq: 0, p_mseq: 0 })).corpo;
  assert(doJogador.mapa?.t, "o mapa pedido à parte vem");
  // Sem o que é sorteado: o id da mensagem do canal e o do combate.
  const mensagens = canal.map((m: any) => [m.evento, { ...m.payload, id: null }]);
  return { abriu, canal, texto: JSON.stringify([abriu, lotes, doJogador, mensagens]).replaceAll(c.combate, "este").replaceAll("\\", "") };
}

Deno.test("o cenário da porta ajustada inteiro, no banco: os eventos, a versão 4 do instantâneo, a vista e o mapa", dentro, async () => {
  const c = await cena();
  try {
    const j7 = await jwtUsuario(U.jogador);
    const versoes = new Set<number>(), trocas: string[] = [], vistas: string[] = [];
    let antes = await lido(c);
    assertEquals((await estado(c.combate)).instantaneo, lerFixture(`${PASTA}/${PASSOS[0]}`).resposta.instantaneo);
    for (const nome of PASSOS.slice(1)) {
      const d = lerFixture(`${PASTA}/${nome}`);
      if (d.chamada === "vista") {
        assertEquals(d.chave, CHAVE);
        assertEquals([antes.abriu.vista, antes.abriu.hash_visao], [JSON.stringify(d.resposta.vista), d.resposta.hash_visao], nome);
        vistas.push(...d.resposta.vista.portas.map((p: any) => p.dano).filter(Boolean));
        continue;
      }
      const tinha = await estado(c.combate);
      if (d.papel === "mestre") {
        const r = await c.tenta(d.intencao);
        if (d.resposta.recusa) assertEquals([r.recusa, r.frase], [d.resposta.recusa, d.resposta.frase], nome);
        else assertEquals([r.eventos, r.hash], [d.resposta.eventos, d.resposta.hash], nome);
      } else {
        // O jogador fala da peça pelo número dele; a porta 1 tem o mesmo número nos dois mapas. A resposta não diz da tranca.
        const r = await c.pede({ ...d.intencao, peca: NUMERO }, undefined, j7, "jogada");
        assertEquals([r.status, r.texto], [200, '{"ok":true}'], nome);
      }
      const e = await estado(c.combate), agora = await lido(c);
      // ele só sabe da tranca depois que a peça dele tenta abrir, no fechar do passo 08, e só da porta em que tentou
      assertEquals(trancadas(agora.texto), nome < "08" ? [] : [1], `${nome}: a tranca que o jogador leu`);
      if (d.resposta.recusa) {
        assertEquals([e, agora.texto], [tinha, antes.texto], `${nome}: a recusa não grava nem manda nada`);
        continue;
      }
      assertEquals([e.hash, e.instantaneo], [d.resposta.hash, d.resposta.instantaneo], nome);
      const seq = d.resposta.eventos.at(-1).seq;
      assertEquals(await sql(`select evento from public.grid_evento where combate_id = '${c.combate}' and seq = ${seq}`),
        [{ evento: d.resposta.eventos.at(-1) }], `${nome}: o evento gravado`);
      versoes.add(versao(e.instantaneo));
      if (nome.startsWith("04-")) assertEquals(agora.texto, antes.texto, "trancar não manda nada ao jogador");
      const novas = agora.canal.slice(antes.canal.length).map((m) => m.evento);
      if (agora.abriu.mapa.t !== antes.abriu.mapa.t) {
        trocas.push(d.resposta.eventos[0].tipo);
        assertEquals([agora.abriu.mapa.m, novas], [antes.abriu.mapa.m + 1, ["mapa", "lote"]], nome);
      } else assertEquals([agora.abriu.mapa, novas.includes("mapa")], [antes.abriu.mapa, false], nome);
      antes = agora;
    }
    assertEquals([...versoes].sort(), [3, 4]);
    assertEquals(versao((await estado(c.combate)).instantaneo), 3, "as duas consertadas voltam à versão 3");
    assertEquals(trocas, ["porta_ajustada", "desfeito", "restaurado"]);
    assertEquals(vistas, ["danificada", "danificada", "quebrada"]);
    const bases = await sql(`select encode(instantaneo, 'base64') as i from public.grid_base where combate_id = '${c.combate}' and seq > 0`) as { i: string }[];
    assert(bases.some((b) => versao(b.i) === 4), "o desfazer partiu de um base da versão 4");
    // Tudo o que ficou para o jogador ler, do começo ao fim.
    assert(antes.texto.includes('"dano":"danificada"') && antes.texto.includes('"dano":"quebrada"'), "o estrago chega a ele");
    for (const x of DO_MESTRE.filter((x) => x !== "trancada")) assert(!antes.texto.includes(`"${x}"`), `o jogador leu ${x}`);
  } finally {
    await c.parar();
  }
});

Deno.test("com outro material, outros números e a tranca, no ajuste ou no mapa da versão 5, o jogador recebe os mesmos bytes", dentro, async () => {
  const simples = { material: "tabuas", propria: null, trancada: false, chave: false };
  const cheio = { material: "metal", propria: { absorcao: 777, vida: 4321 }, trancada: true, chave: false };
  const v5 = JSON.parse(MAPA_TEXTO);
  v5.version = 5;
  for (const muro of [1, 2]) Object.assign(v5.muros[muro], { material: "carvalho", absorcao: 888, vida: 5432, trancada: true, chave: false });
  const jogar = async (mapa: string, feitio: typeof simples | typeof cheio, resta: number) => {
    const c = await cena({}, mapa);
    try {
      const leituras = [(await lido(c)).texto];
      const passos = [PECA, { v: 1, tipo: "iniciativa", rolagens: [{ peca: 1, iniciativa: 12, d6: 6 }] },
        { v: 2, tipo: "ajustar_porta", muro: 1, feitio, resta }, { v: 1, tipo: "fechar_tick" },
        { v: 2, tipo: "ajustar_porta", muro: 2, feitio: { ...feitio, trancada: false }, resta: 0 },
        { v: 1, tipo: "desfazer", evento: 5 }, { v: 1, tipo: "restaurar", evento: 5 }];
      for (const i of passos) {
        await c.faz(i);
        leituras.push((await lido(c)).texto);
      }
      return leituras;
    } finally {
      await c.parar();
    }
  };
  const base = await jogar(MAPA_TEXTO, simples, 3);
  assert(base.at(-1)!.includes('"dano":"quebrada"') && base[3].includes('"dano":"danificada"'), "a prova mexe no que ele vê");
  assertEquals(await jogar(MAPA_TEXTO, cheio, 1234), base, "o feitio dado pelo Mestre");
  assertEquals(await jogar(JSON.stringify(v5), cheio, 1234), base, "e o que vem do mapa");
});

Deno.test("a chave na fechadura: de longe, os mesmos bytes; ao alcance da mão, só ela muda", dentro, async () => {
  const jogar = async (pos: [number, number], chave: boolean) => {
    const c = await cena();
    try {
      const passos = [{ ...PECA, corpo: { ...PECA.corpo, pos } }, { v: 1, tipo: "iniciativa", rolagens: [{ peca: 1, iniciativa: 12, d6: 6 }] },
        // a ferida manda um lote nos dois mundos, com chave ou sem
        { v: 2, tipo: "ajustar_porta", muro: 1, feitio: { material: "tabuas", propria: null, trancada: false, chave }, resta: 3 },
        { v: 1, tipo: "fechar_tick" }];
      const leituras: string[] = [];
      for (const i of passos) {
        await c.faz(i);
        leituras.push((await lido(c)).texto);
      }
      const { abriu, lotes, canal } = await c.jogador();
      const sequencia = [abriu.aseq, lotes.lotes.map((l: any) => l.aseq), canal.map((m: any) => [m.evento, m.payload.a])];
      return { leituras, sequencia };
    } finally {
      await c.parar();
    }
  };
  const longe: [number, number] = [240, 450], perto: [number, number] = PECA.corpo.pos;
  const sem = await jogar(longe, false);
  assert(sem.leituras[2].includes('"dano":"danificada"'), "de longe, a peça vê a porta");
  assertEquals(await jogar(longe, true), sem, "de longe, a chave não muda nada");

  const semChave = await jogar(perto, false), comChave = await jogar(perto, true);
  assertEquals(comChave.sequencia, semChave.sequencia, "o canal e a sequência não mudam");
  assertEquals(comChave.leituras.slice(0, 2), semChave.leituras.slice(0, 2), "antes do ajuste, nada muda");
  // o hash da vista é o do texto dela, e muda junto: `hash_visao` na abertura e nos lotes, `h` no canal
  const semHash = (t: string) => t.replace(/"(hash_visao|h)":"[0-9a-f]{16}"/g, '"$1":""');
  for (const [n, t] of comChave.leituras.entries()) {
    assert(!semChave.leituras[n].includes('"chave"'), "sem chave, nem a palavra");
    if (n >= 2) assert(/\{"muro":1,"pontas":[^{}]*"dano":"danificada","chave":true\}/.test(t), "ao alcance da mão, ela aparece na porta 1");
    assertEquals(semHash(t.replaceAll(',"chave":true', "")), semHash(semChave.leituras[n]), "a única diferença é a chave");
  }
});

Deno.test("a chave que vem do mapa da versão 5: de longe, os mesmos bytes; ao alcance da mão, ela aparece", dentro, async () => {
  const comMapa = (chave: boolean) => {
    const m = JSON.parse(MAPA_TEXTO);
    m.version = 5;
    for (const muro of [1, 2]) Object.assign(m.muros[muro], { chave });
    return JSON.stringify(m);
  };
  const jogar = async (mapa: string, pos: [number, number]) => {
    const c = await cena({}, mapa);
    try {
      const leituras = [(await lido(c)).texto];
      // o Mestre só mexe na porta 2: a chave da 1 é a do mapa, do começo ao fim
      const passos = [{ ...PECA, corpo: { ...PECA.corpo, pos } }, { v: 1, tipo: "iniciativa", rolagens: [{ peca: 1, iniciativa: 12, d6: 6 }] },
        { v: 2, tipo: "ajustar_porta", muro: 2, feitio: { material: "tabuas", propria: null, trancada: false, chave: false }, resta: 0 },
        { v: 1, tipo: "fechar_tick" }];
      for (const i of passos) {
        await c.faz(i);
        leituras.push((await lido(c)).texto);
      }
      return leituras;
    } finally {
      await c.parar();
    }
  };
  const longe: [number, number] = [240, 450], perto: [number, number] = PECA.corpo.pos;
  const sem = await jogar(comMapa(false), longe);
  assert(sem.at(-1)!.includes('"dano":"quebrada"'), "a prova mexe no que ele vê");
  assertEquals(await jogar(comMapa(true), longe), sem, "de longe, a chave do mapa não muda nada");
  assert(!sem.join().includes('"chave"'), "nem a palavra");

  // e a chave do mapa vale mesmo: ao alcance da mão, ela aparece na porta 1, e só nela
  const comChave = await jogar(comMapa(true), perto);
  assert(!comChave[0].includes('"chave"'), "sem peça na mesa, nada");
  for (const t of comChave.slice(1)) {
    const portas = [...t.matchAll(/\{"muro":(\d+),"pontas":[^{}]*"chave":true\}/g)].map((m) => m[1]);
    assertEquals([[...new Set(portas)], portas.length], [["1"], t.split('"chave"').length - 1]);
  }
});

Deno.test("o golpe do jogador na porta: o evento guarda o que ele disse, e ele recebe os mesmos bytes com qualquer golpe", dentro, async () => {
  const golpear = async (golpe: { dano: number; bonus: number; arma: string }) => {
    const c = await cena();
    try {
      await c.faz(PECA);
      const j7 = await jwtUsuario(U.jogador);
      const r = await c.pede({ v: 2, tipo: "golpear_porta", peca: NUMERO, muro: 1, ...golpe, preco: null }, undefined, j7, "jogada");
      const [{ evento }] = await sql(`select evento from public.grid_evento where combate_id = '${c.combate}' order by seq desc limit 1`) as any[];
      assertEquals([evento.tipo, evento.dano, evento.bonus, evento.arma], ["porta_golpeada", golpe.dano, golpe.bonus, golpe.arma], "o gravado");
      return [r.status, r.texto, (await lido(c)).texto];
    } finally {
      await c.parar();
    }
  };
  const um = await golpear({ dano: 14, bonus: 3, arma: "machado" });
  assertEquals(um.slice(0, 2), [200, '{"ok":true}']);
  assert(String(um[2]).includes('"dano":"danificada"'), "o golpe fere a porta à vista dele");
  assertEquals(await golpear({ dano: 19, bonus: 7, arma: "outra" }), um, "com outros números e outra arma");
  for (const x of ["porta_golpeada", '"bonus"', '"arma"', "machado", '"ferida"']) assert(!String(um[2]).includes(x), `o jogador leu ${x}`);
});

Deno.test("só o Mestre ajusta a porta: o jogador é recusado, e nada se grava", dentro, async () => {
  const c = await cena();
  try {
    await c.faz(PECA);
    const antes = [await estado(c.combate), (await lido(c)).texto];
    const i = lerFixture(`${PASTA}/11-quebrar-a-secreta.json`).intencao;
    const j7 = await jwtUsuario(U.jogador);
    const r = await chamar(c.url, j7, { acao: "jogada", combate: c.combate, id: crypto.randomUUID() }, JSON.stringify(i));
    assertEquals([r.status, r.corpo.ok, typeof r.corpo.recusa], [200, undefined, "string"], r.texto);
    // Pela porta do Mestre, ele recebe o mesmo do combate que não existe.
    assertEquals((await c.pede(i, undefined, j7)).status, 404);
    assertEquals([await estado(c.combate), (await lido(c)).texto], antes);
  } finally {
    await c.parar();
  }
});
