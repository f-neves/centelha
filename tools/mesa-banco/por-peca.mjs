// A prova de pôr a peça pela ficha, pela criatura ou improvisada (`?acao=por_peca`, `grid-peca-origem.sql`) contra o
// servidor de verdade. Quem a chama é a `prova-real.mjs`, com a mesa, o combate e o jogador já no lugar.
//
// A ficha da prova é apagada por `limparFichas`, antes da mesa: no site, apagar a mesa só tira o vínculo dela.

import { appendFileSync, mkdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";

/** A ficha e os números que ela tem de dar, dos arquivos gravados com o motor e o módulo de verdade. */
export function gravadas(raiz) {
  const ler = (nome) => JSON.parse(readFileSync(join(raiz, "crates/centelha-fichas-wasm/tests/fixtures", nome), "utf8"));
  const { respostas, lista } = ler("por-peca.json");
  const id = respostas.find((r) => r.nome === "ficha").pedido.origem.id;
  const linha = (origem, qual) => lista.find((l) => l.origem === origem && l[origem] === qual)?.numeros;
  return { ficha: ler("por-peca-fichas.json").find((f) => f.id === id).ficha, daFicha: linha("ficha", id), doLobo: linha("criatura", "lobo") };
}

export const NOME_DA_FICHA = "PROVA ficha (apagar)";
/** Escreve no terminal e em `target/mesa/fichas-da-prova.txt` cada ficha criada e apagada: se a prova cai no meio, o id está lá. */
export const anotador = (raiz) => (texto) => {
  const arquivo = join(raiz, "target/mesa/fichas-da-prova.txt");
  mkdirSync(dirname(arquivo), { recursive: true });
  appendFileSync(arquivo, `${new Date().toISOString()} ${texto}\n`);
  console.log(`       (${texto})`);
};
const NOMES = { ficha: "Kael da prova", lobo: "CANARIO-LOBO", escondido: "CANARIO-LOBO-ESCONDIDO", improvisada: "CANARIO-CAPANGA", enxame: "CANARIO-ENXAME" };
const base = { direcao: [1, 0], lado: 1, dono: "mestre", escondida: false };
/** Os pedidos da prova, com lugar livre no mapa dela. */
export const pedidos = (fichaId, eu) => ({
  ficha: { ...base, peca: 81, nome: NOMES.ficha, pos: [120, 120], lado: 0, dono: eu, origem: { tipo: "ficha", id: fichaId } },
  lobo: { ...base, peca: 82, nome: NOMES.lobo, pos: [120, 300], origem: { tipo: "criatura", id: "lobo" } },
  escondido: { ...base, peca: 83, nome: NOMES.escondido, pos: [120, 420], escondida: true, origem: { tipo: "criatura", id: "lobo" } },
  improvisada: { ...base, peca: 84, nome: NOMES.improvisada, pos: [200, 700], origem: { tipo: "improvisada", raciocinio: 2, prontidao: 1, destreza: 3 } },
  enxame: { ...base, peca: 88, nome: NOMES.enxame, pos: [120, 540], escondida: true, origem: { tipo: "criatura", id: "enxame-de-aranhas" } },
});
/** O que diria ao jogador de onde a peça do Mestre veio. */
export const DA_ORIGEM = ["CANARIO-LOBO", "CANARIO-CAPANGA", "CANARIO-ENXAME", '"lobo"', '"criatura"', '"improvisada"', '"numeros"', '"origem"'];

const igual = (a, b) => JSON.stringify(ordenado(a)) === JSON.stringify(ordenado(b));
const ordenado = (v) =>
  Array.isArray(v) ? v.map(ordenado)
  : v && typeof v === "object" ? Object.fromEntries(Object.keys(v).sort().map((k) => [k, ordenado(v[k])]))
  : v;

/**
 * `receber` traz os lotes ao jogador e devolve a vista dele; `visto` é o texto de tudo o que ele recebeu, sem as barras.
 * O id da ficha nasce aqui, e é anotado e entra em `fichas` antes de ela existir, para a limpeza a achar.
 */
export async function provarPorPeca({ conferir, funcao, rest, rpc, raiz, mesa, combate, eu, idDoMestre, outros, receber, visto, fichas, anotar }) {
  const { ficha, daFicha, doLobo } = gravadas(raiz);
  const por = (quem, o, id = crypto.randomUUID()) => funcao(quem, { acao: "por_peca", combate, id }, JSON.stringify(o));
  const fichaId = crypto.randomUUID();
  fichas.push(fichaId);
  anotar(`ficha a criar: ${fichaId}, na mesa ${mesa}`);
  const criada = await rest("mestre", "/personagens", { method: "POST", body: JSON.stringify({ id: fichaId, dono_id: idDoMestre, mesa_id: mesa, nome: NOME_DA_FICHA, ficha }) });
  conferir(criada.status === 201 && criada.corpo?.[0]?.id === fichaId, `a ficha da prova é criada na mesa de teste (${criada.status})`);
  const P = pedidos(fichaId, eu);

  const idDaFicha = crypto.randomUUID();
  const f = await por("mestre", P.ficha, idDaFicha);
  conferir(f.status === 200 && f.corpo.peca?.origem === "ficha" && f.corpo.peca.ficha === fichaId && igual(f.corpo.peca.numeros, daFicha),
    `a peça entra pela ficha, com os números gravados (${f.status} ${f.corpo?.recusa ?? f.corpo?.erro ?? ""})`);
  const deNovo = await por("mestre", P.ficha, idDaFicha);
  conferir(deNovo.status === 200 && igual(deNovo.corpo, f.corpo), `a repetição da rede responde o mesmo (${deNovo.status})`);
  const l = await por("mestre", P.lobo);
  conferir(l.status === 200 && l.corpo.peca?.criatura === "lobo" && igual(l.corpo.peca.numeros, doLobo), `a peça entra pela criatura, com os números gravados (${l.status} ${l.corpo?.recusa ?? l.corpo?.erro ?? ""})`);
  const vista = JSON.parse(await receber()).pecas.filter((q) => q.raio === doLobo.raio);
  conferir(vista.length === 1 && vista[0].altura === 170 && vista[0].apoio === "bipede" && !("alcance" in vista[0]) && doLobo.altura !== 170,
    `o jogador vê o lobo com o raio certo, 1,70 m e bípede (${vista.length}, ${vista[0]?.altura}, ${vista[0]?.apoio})`);
  const i = await por("mestre", P.improvisada);
  conferir(i.status === 200 && i.corpo.peca?.origem === "improvisada", `a peça entra improvisada (${i.status} ${i.corpo?.recusa ?? i.corpo?.erro ?? ""})`);
  const antes = await receber();
  const e = await por("mestre", P.escondido);
  conferir(e.status === 200 && (await receber()) === antes, `a que entra escondida não muda a vista do jogador (${e.status} ${e.corpo?.recusa ?? e.corpo?.erro ?? ""})`);

  const x = await por("mestre", P.enxame);
  conferir(x.status === 200 && x.corpo.peca?.numeros.alcance === 0 && x.corpo.peca.numeros.ataques.every((a) => a.no_espaco),
    `o enxame entra sem alcance, e o ataque dele se dá no espaço do alvo (${x.status} ${x.corpo?.recusa ?? x.corpo?.erro ?? ""})`);
  const semFicha = await por("mestre", { ...P.escondido, peca: 85, pos: [900, 100], origem: { tipo: "ficha", id: crypto.randomUUID() } });
  conferir(semFicha.corpo?.recusa === "ficha_desconhecida", `a ficha que a mesa não tem é recusada (${semFicha.status} ${semFicha.corpo?.recusa})`);
  const lista = await rpc("mestre", "grid_pecas_do_mestre", { p_combate: combate });
  conferir(lista.status === 200 && igual(lista.corpo.map((x) => x.peca), [81, 82, 83, 84, 88]) && igual(lista.corpo[0], f.corpo.peca), `o Mestre lê as cinco peças, com a origem e os números (${lista.status})`);
  const direto = await rest("mestre", "/grid_peca", { method: "POST", body: JSON.stringify({ combate_id: combate, peca: 86, nome: "x", criatura: "lobo" }) });
  conferir(direto.status >= 400 && direto.status < 500, `o Mestre não grava a criatura direto na tabela (${direto.status})`);

  for (const quem of outros) {
    const x = await por(quem, { ...P.lobo, peca: 87, pos: [900, 100] });
    conferir(x.status === 404 && x.corpo.erro === "combate_inexistente", `${quem}: não põe peça por aqui (${x.status})`);
    const lido = await rpc(quem, "grid_pecas_do_mestre", { p_combate: combate });
    const nenhum = await rpc(quem, "grid_pecas_do_mestre", { p_combate: crypto.randomUUID() });
    conferir(lido.status !== 200 && igual(lido.corpo, nenhum.corpo), `${quem}: não lê a origem das peças, e o erro é o do combate que não existe (${lido.status})`);
  }
  const tudo = visto();
  const vazou = [...DA_ORIGEM, fichaId].filter((c) => tudo.includes(c));
  conferir(vazou.length === 0, `a origem das peças do Mestre não está em nada do que os outros receberam${vazou.length ? `: ${vazou.join(", ")}` : ""}`);
}

/**
 * Apaga as fichas que a prova criou, uma a uma, pelo id com que as criou. Antes de cada uma, lê a linha:
 * se o dono não é a conta de teste, ou o nome ou a mesa não são os da prova, não apaga e diz. O pedido de apagar leva as
 * quatro condições juntas, para a que mudar depois da leitura não sair, e tem de devolver exatamente essa linha.
 */
export async function limparFichas({ conferir, rest, anotar, fichas, idDoMestre, mesa }) {
  for (const id of fichas) {
    const ler = () => rest("mestre", `/personagens?id=eq.${id}&select=id,dono_id,mesa_id,nome`);
    const [l, ...mais] = (await ler()).corpo ?? [];
    const daProva = l?.id === id && l.dono_id === idDoMestre && l.mesa_id === mesa && l.nome === NOME_DA_FICHA && mais.length === 0;
    conferir(daProva, `a ficha a apagar é a que a prova criou, da conta de teste${daProva ? "" : `: NÃO foi apagada, confira ${id}`}`);
    if (!daProva) continue;
    const so = new URLSearchParams({ id: `eq.${id}`, dono_id: `eq.${idDoMestre}`, mesa_id: `eq.${mesa}`, nome: `eq.${NOME_DA_FICHA}` });
    const d = await rest("mestre", `/personagens?${so}`, { method: "DELETE" });
    const resto = await ler();
    const saiu = d.status === 200 && d.corpo?.length === 1 && d.corpo[0].id === id && resto.status === 200 && resto.corpo.length === 0;
    if (saiu) anotar(`ficha apagada: ${id}`);
    conferir(saiu, `a ficha da prova é apagada (${d.status}${resto.corpo?.length ? `; RESTOU ${id}` : ""})`);
  }
}
