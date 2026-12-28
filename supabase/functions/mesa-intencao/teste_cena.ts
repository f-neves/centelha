// A cena das provas do desfazer e do refazer do Mestre (`refazer.test.ts` e `uma_peca.test.ts`): um combate aberto pela
// função, com a chave das fixtures, e o que cada um manda e lê.

import type { Config } from "./nucleo.ts";
import { assert, assertEquals, chamar, criarDeps, estado, jwtUsuario, lerFixture, motor as real, novaMesa, rpcComo, servir, sql, U } from "./teste_apoio.ts";

export const CHAVE: string = lerFixture("lotes/00.json").chave;
export const PECA_1 = lerFixture("cenario/02-por-a-peca-1.json").intencao; // do jogador 7, em (300, 200)
const SOLTA = { tipo: "improvisada", raciocinio: 2, prontidao: 1, destreza: 3 };

export async function cena(config: Partial<Config> = {}, mapaTexto?: string) {
  const deps = criarDeps(config);
  const pedidos = { n: 0 }; // as chamadas da `desfazer` do motor, uma por base
  deps.nucleo.motor = { ...real, desfazer: (...a) => (pedidos.n++, real.desfazer(...a)) };
  const s = servir(deps);
  const jwt = await jwtUsuario(U.mestre);
  const { mesa, mapa } = await novaMesa(mapaTexto);
  const aberto = await chamar(s.url, jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
  assertEquals(aberto.status, 201, aberto.texto);
  const combate = aberto.corpo.combate as string;
  await sql(`update public.grid_chave set chave = decode('${CHAVE}', 'hex') where combate_id = '${combate}'`);
  const pede = (i: unknown, id = crypto.randomUUID(), quem = jwt, acao = "intencao") =>
    chamar(s.url, quem, { acao, combate, id }, JSON.stringify(i));
  const tenta = (i: unknown) => pede(i).then((r) => (assertEquals(r.status, 200, r.texto), r.corpo));
  return {
    ...s, deps, jwt, mesa, combate, pedidos, pede, tenta,
    /** A intenção do Mestre que tem de entrar: os eventos. */
    faz: async (i: unknown): Promise<any[]> => {
      const c = await tenta(i);
      assert(c.eventos, JSON.stringify([i, c]));
      return c.eventos;
    },
    por: async (resto: Record<string, unknown>): Promise<any[]> => {
      const r = await pede({ peca: 40, nome: "Peça", pos: [300, 380], direcao: [1, 0], lado: 1, dono: "mestre",
        escondida: false, origem: SOLTA, ...resto }, undefined, undefined, "por_peca");
      assert(r.corpo.eventos, r.texto);
      return r.corpo.eventos;
    },
    seq: async () => (await estado(combate)).seq,
    linhas: async () => JSON.stringify(await sql(`select p.* from public.grid_peca p where p.combate_id = '${combate}' order by p.peca`)),
    /** Tudo o que o jogador recebeu: a abertura, os lotes e o canal. */
    jogador: async () => {
      const abriu = (await rpcComo(U.jogador, "grid_abrir_do_jogador", { p_combate: combate })).corpo;
      const lotes = (await rpcComo(U.jogador, "grid_lotes_desde", { p_combate: combate, p_aseq: 0 })).corpo;
      const canal = (await sql(`select public.teste_canal('${combate}') as m`) as any[])[0].m;
      return { abriu, lotes, canal };
    },
  };
}
export const desfazer = (evento: number, ate?: number) => ({ v: 1, tipo: "desfazer", evento, ...(ate ? { ate } : {}) });
export const restaurar = (evento: number) => ({ v: 1, tipo: "restaurar", evento });
export const porta = (acao: string) => ({ v: 1, tipo: "porta", peca: null, muro: 2, acao });
export const virar = (peca: number, direcao: number[]) => ({ v: 1, tipo: "virar", peca, direcao });
export const marcas = (eventos: any[]) => eventos.map((e) => [e.seq, e.tipo, e.evento]);
