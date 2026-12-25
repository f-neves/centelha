// A varredura das imagens órfãs do balde `grid-pecas` (`supabase/migracoes/grid-orfas.sql`): as do combate apagado e
// as que ninguém alcança desde que o Mestre saiu. Roda depois de um combate novo, com a resposta já entregue, e só com o
// segredo `MESA_VARREDURA`: apaga arquivo, e não tem volta.
//
// O banco decide o que é órfão, e o serviço de arquivos apaga. A falha só vai para o log, e a próxima refaz.

import { cabecalhosDaChave } from "./banco.ts";
import type { Banco } from "./tipos.ts";

/** Quantas imagens saem por vez. O banco também corta em 100. */
export const POR_VEZ = 100;

const DA_PECA = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}\/[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}\.webp$/;

export interface OpcoesVarredura {
  banco: Pick<Banco, "imagensOrfas">;
  /** A base do serviço de arquivos: `https://<ref>.supabase.co/storage/v1`. */
  urlArquivos: string;
  /** A chave do servidor, a mesma do banco. */
  chave: string;
  fetch?: typeof fetch;
  prazoMs?: number;
}

/** Apaga até [`POR_VEZ`] órfãs e devolve quantas o serviço diz que saíram. */
export async function varrer(o: OpcoesVarredura): Promise<number> {
  // O serviço apaga pelo nome exato. O nome fora da forma não sai nem se o banco o devolver.
  const nomes = (await o.banco.imagensOrfas(POR_VEZ)).filter((n) => DA_PECA.test(n)).slice(0, POR_VEZ);
  if (nomes.length === 0) return 0;
  const r = await (o.fetch ?? fetch)(`${o.urlArquivos}/object/grid-pecas`, {
    method: "DELETE",
    headers: { ...cabecalhosDaChave(o.chave), "content-type": "application/json" },
    body: JSON.stringify({ prefixes: nomes }),
    signal: AbortSignal.timeout(o.prazoMs ?? 15_000),
  });
  const texto = await r.text();
  if (!r.ok) throw new Error(`arquivos ${r.status}`);
  const saiu: unknown = JSON.parse(texto);
  return Array.isArray(saiu) ? saiu.length : 0;
}

/** A varredura de um combate novo, que nunca falha: o log leva só a contagem ou o tipo do erro. */
export async function varrerSemFalhar(o: OpcoesVarredura): Promise<void> {
  try {
    const saiu = await varrer(o);
    if (saiu > 0) console.log(`mesa-intencao: varredura ${saiu}`);
  } catch (e) {
    console.error(`mesa-intencao: varredura falhou (${(e as { codigo?: string }).codigo ?? (e as Error).message})`);
  }
}
