// A prova real da função da mesa no projeto do Supabase, com contas de teste
// (R28 e R34): cria uma mesa de teste, abre um combate, passa a partida do
// Mestre pela função, confere o que cada conta enxerga e APAGA a mesa no fim
// (o `on delete cascade` leva mapa, combate, eventos, bases e peças).
//
// A vista dos jogadores (ADR 0018): o jogador entra no tópico privado
// `combate:<id>:jogadores` do Realtime, aplica cada lote com o mesmo motor que o
// navegador vai usar (o WebAssembly de `cargo xtask mesa`) e confere o hash a cada
// passo e o resultado com `grid_visao_jogador`; fecha o socket, perde lotes e se
// recupera por `grid_lotes_desde`; quem não é membro não entra no tópico (nem com
// presença, nem no tópico reservado, nem no do Mestre) e ninguém além do banco
// envia nele; o nome e a arte que o Mestre escolhe chegam só para a peça à vista, e o
// nome verdadeiro (um canário em `grid_peca`) não aparece em nada que o jogador recebe.
//
//   node tools/mesa-banco/prova-real.mjs --url https://<ref>.supabase.co --chave <chave publicável> \
//        --mestre <arquivo do token> --jogador <arquivo do token> [--admin <arquivo do token>] \
//        [--regiao <região da função>] [--pkg <pasta do cargo xtask mesa>]
//
// Os arquivos de token vêm do `token.mjs`, rodado pelo dono de cada conta. Este
// script não pede nem guarda senha, e não imprime token. Sai com 1 se alguma
// conferência falhar (depois de apagar a mesa).

import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { criarBalde, limparBalde, provarBalde } from "./balde.mjs";
import { abrirCanal, esperar } from "./canal.mjs";
import { provarPedido } from "./pedido.mjs";
import { anotador, limparFichas, provarPorPeca } from "./por-peca.mjs";
import { comDono, CORPO_DO_MESTRE, CORPO_ESCONDIDO, declaracoes, INICIATIVA_DO_JOGADOR, lerPasso, mapaComQuarto, mexerNaSecreta, NA_PORTA_DO_CANTO, PASSOS_DO_MESTRE, PONTAS_DA_LONGE, PONTAS_DA_SECRETA, porPecaDoJogador, REVELAR, textoDesfazer, textoOrdemAPorta, textoVirar } from "./passos.mjs";
import { criarRelogio, relatorio } from "./relogio.mjs";

const aqui = dirname(fileURLToPath(import.meta.url));
const args = Object.fromEntries(
  process.argv.slice(2).reduce((acc, v, i, a) => (v.startsWith("--") ? [...acc, [v.slice(2), a[i + 1]]] : acc), []),
);
for (const k of ["url", "chave", "mestre", "jogador"]) {
  if (!args[k]) {
    console.error("uso: --url <url> --chave <chave publicável> --mestre <token> --jogador <token> [--admin <token>] [--regiao <região da função>] [--pkg <pasta do cargo xtask mesa>]");
    process.exit(2);
  }
}
const url = args.url.replace(/\/$/, "");
const pastaFixtures = resolve(aqui, "../../crates/centelha-grid/tests/fixtures/mesa");
const lerToken = (arquivo) => JSON.parse(readFileSync(arquivo, "utf8"));
const contas = { mestre: lerToken(args.mestre), jogador: lerToken(args.jogador), admin: args.admin ? lerToken(args.admin) : null };
const T = { mestre: contas.mestre.access_token, jogador: contas.jogador.access_token, admin: contas.admin?.access_token ?? null };
// O usuário do Mestre vem do arquivo do `token.mjs` (o payload do JWT é base64url, que `atob` não lê).
const idDoMestre = contas.mestre.user_id;
if (!T.mestre || !T.jogador || !idDoMestre) {
  console.error("o arquivo do token do Mestre ou do jogador está sem access_token ou user_id: rode o token.mjs de novo");
  process.exit(2);
}

// O motor do navegador do jogador: o WebAssembly de `cargo xtask mesa`.
const pkg = resolve(args.pkg ?? join(aqui, "../../target/mesa/pkg"));
if (!existsSync(join(pkg, "centelha_mesa_bg.wasm"))) {
  console.error("falta o WebAssembly da mesa: rode `cargo xtask mesa` (ou passe --pkg <pasta>)");
  process.exit(2);
}
const mesaWasm = await import(pathToFileURL(join(pkg, "centelha_mesa.js")).href);
mesaWasm.initSync({ module: readFileSync(join(pkg, "centelha_mesa_bg.wasm")) });
const idDoJogador = contas.jogador.user_id;

const falhas = [];
const tempos = [];
/** A hora de envio de cada pedido e as paradas deste programa: separam a demora daqui da demora da rede ou do servidor. */
const relogio = criarRelogio();
relogio.ligar();
/** Tudo o que as contas que não são do Mestre receberam (respostas e mensagens do canal): o canário não pode estar aqui. */
const recebido = [];
/** Do começo da chamada do Mestre até o lote chegar ao socket do jogador, em ms. */
const entregas = [];
/** Avisos que não reprovam, mas ficam marcados no fim e no relatório. */
const avisos = [];
function conferir(ok, texto) {
  console.log(`${ok ? "ok    " : "FALHOU"} ${texto}`);
  if (!ok) falhas.push(texto);
}

async function rest(quem, caminho, init = {}) {
  const r = await relogio.medir(caminho.replace(/^\/(rpc\/)?/, "").split("?")[0], () => fetch(`${url}/rest/v1${caminho}`, {
    ...init,
    headers: {
      apikey: args.chave,
      authorization: `Bearer ${T[quem]}`,
      "content-type": "application/json",
      prefer: "return=representation",
      ...(init.headers ?? {}),
    },
  }));
  const t = await r.text();
  let corpo = null;
  try {
    corpo = t === "" ? null : JSON.parse(t);
  } catch {
    corpo = t.slice(0, 200);
  }
  if (quem === "jogador" || quem === "admin") recebido.push(t);
  return { status: r.status, corpo };
}
const rpc = (quem, nome, corpo) => rest(quem, `/rpc/${nome}`, { method: "POST", body: JSON.stringify(corpo) });

async function funcao(quem, params, corpo) {
  const inicio = performance.now();
  const r = await relogio.medir(`função:${params.acao}`, () => fetch(`${url}/functions/v1/mesa-intencao?${new URLSearchParams(params)}`, {
    method: "POST",
    headers: {
      apikey: args.chave,
      ...(quem ? { authorization: `Bearer ${T[quem]}` } : {}),
      ...(args.regiao ? { "x-region": args.regiao } : {}),
    },
    body: corpo,
  }));
  const ms = performance.now() - inicio;
  tempos.push({ acao: params.acao, ms, regiao: r.headers.get("x-sb-edge-region") });
  const t = await r.text();
  if (quem === "jogador" || quem === "admin") recebido.push(t);
  let json = null;
  try {
    json = JSON.parse(t);
  } catch { /* corpo que não é JSON */ }
  return { status: r.status, corpo: json ?? t.slice(0, 200) };
}

/** O serviço de arquivos, e tudo o que a prova tentou pôr nele. */
const balde = criarBalde({ url, chave: args.chave, tokens: T, medir: (nome, f) => relogio.medir(nome, f), receber: (t) => recebido.push(t) });

/** O valor com as chaves em ordem, para comparar JSON sem depender da ordem. */
function canonico(v) {
  if (Array.isArray(v)) return v.map(canonico);
  if (v && typeof v === "object") return Object.fromEntries(Object.keys(v).sort().map((k) => [k, canonico(v[k])]));
  return v;
}

/** O navegador do jogador: parte do que leu ao abrir, e daí só aplica lotes (com o motor) e confere o hash de cada um. */
function criarJogador(aberto) {
  const j = { vista: aberto.vista, hash: aberto.hash_visao, aseq: aberto.aseq, mapa: aberto.mapa, chegadas: new Map(), nseqs: [], encerrares: [], buscas: 0 };
  j.aplicar = (lote, hashEsperado) => {
    const r = JSON.parse(mesaWasm.aplicar_lote(j.vista, lote));
    if (r.erro) return `aplicar_lote: ${r.erro}`;
    if (typeof hashEsperado !== "string" || !/^[0-9a-f]{16}$/.test(hashEsperado)) return "o lote chegou sem o hash da vista";
    if (r.hash_visao !== hashEsperado) return `o hash ${r.hash_visao} não é o ${hashEsperado}`;
    j.vista = JSON.stringify(r.vista);
    j.hash = r.hash_visao;
    return null;
  };
  return j;
}

/** O que falta, pelo servidor (a reconexão e o pulso de 30 s): aplica `grid_lotes_desde` em ordem, ou recomeça pela vista inteira. */
async function buscar(j, combate) {
  j.buscas++;
  const r = await rpc("jogador", "grid_lotes_desde", { p_combate: combate, p_aseq: j.aseq, p_nseq: null, p_limite: 200 });
  if (r.status !== 200) return [`grid_lotes_desde: ${r.status}`];
  // Nos passos normais `recomecar` não pode acontecer (o aseq do jogador é o que o servidor tem ou menos de 256 atrás);
  // o teste do aseq à frente chama `grid_lotes_desde` direto, e não por aqui. Aceitar a vista do servidor como a do
  // jogador só compararia o servidor consigo mesmo.
  if (r.corpo.recomecar) return [`grid_lotes_desde mandou recomeçar sem motivo (aseq ${j.aseq})`];
  for (const x of r.corpo.lotes) {
    const e = j.aplicar(x.lote, x.hash_visao);
    if (e) return [`lote ${x.aseq}: ${e}`];
    j.aseq = x.aseq;
  }
  return r.corpo.mais ? await buscar(j, combate) : [];
}

/** Aplica as mensagens que o canal recebeu, na ordem do aseq; buraco ou mensagem sem o lote: busca. Devolve os problemas. */
async function aplicarDoCanal(j, canal, combate) {
  const problemas = [];
  for (const m of canal.mensagens.splice(0)) {
    recebido.push(JSON.stringify(m.payload ?? null));
    if (m.evento === "aparencia") {
      j.nseqs.push(m.payload?.n);
      continue;
    }
    if (m.evento === "combate") {
      j.encerrares.push(m.payload);
      continue;
    }
    if (m.evento === "mapa") {
      const { m: versao, a, t } = m.payload ?? {};
      if (typeof t !== "string") problemas.push("o mapa chegou sem o texto");
      else j.mapa = { m: versao, a, t };
      continue;
    }
    if (m.evento !== "lote") {
      problemas.push(`evento inesperado: ${m.evento}`);
      continue;
    }
    const { a, h, l } = m.payload ?? {};
    if (!Number.isInteger(a) || a <= j.aseq) continue;
    if (a !== j.aseq + 1 || typeof l !== "string") {
      problemas.push(...(await buscar(j, combate)));
      continue;
    }
    const e = j.aplicar(l, h);
    if (e) {
      problemas.push(`lote ${a}: ${e}`);
      continue;
    }
    j.aseq = a;
    j.chegadas.set(a, m.em);
  }
  return problemas;
}

/** Entra no tópico e diz como foi. O canal fica na lista para fechar no fim. */
async function entrar(quem, topico, opcoes = {}) {
  const canal = abrirCanal({ url, chaveApi: args.chave, token: T[quem], topico, ...opcoes });
  canais.push(canal);
  const r = await canal.pronto;
  return { canal, ...r };
}

/** Espera o jogador chegar ao aseq do servidor (pelo canal; passados 5 s, pelo pulso de busca). */
async function alcancar(j, canal, combate, alvo) {
  const problemas = [];
  const fim = performance.now() + 5000;
  while (j.aseq < alvo && performance.now() < fim) {
    problemas.push(...(await aplicarDoCanal(j, canal, combate)));
    if (j.aseq < alvo) await new Promise((r) => setTimeout(r, 50));
  }
  let atrasou = false;
  if (j.aseq < alvo) {
    atrasou = true;
    problemas.push(...(await buscar(j, combate)));
  }
  return { problemas, atrasou };
}

let mesa = null;
let combate = null;
let mesa2 = null;
let combate2 = null;
/** A imagem que fica no balde até depois de a mesa ser apagada. */
let sobra = null;
/** A função aceita a jogada (`MESA_JOGADOR=1` no projeto)? */
let abertaAosJogadores = false;
/** As fichas que a prova cria: saem antes da mesa, que ao ser apagada só lhes tira o vínculo. */
const fichas = [];
const anotar = anotador(resolve(aqui, "../.."));
let ultimo = 0;
const canais = [];
try {
  // ---- a mesa de teste, com o Mestre e o jogador
  const criada = await rpc("mestre", "criar_mesa", { p_nome: "PROVA jogador (apagar)", p_descricao: "mesa de teste da prova real; apagada no fim" });
  conferir(criada.status === 200 && criada.corpo?.id, `o Mestre cria a mesa de teste (${criada.status})`);
  mesa = criada.corpo.id;
  const entrou = await rpc("jogador", "entrar_na_mesa", { p_codigo: criada.corpo.codigo_convite });
  conferir(entrou.status === 200, `o jogador de teste entra na mesa pelo código (${entrou.status})`);

  // ---- o mapa e o combate
  const { texto: mapaTexto, secretaLonge, portaDoCanto } = mapaComQuarto(readFileSync(`${pastaFixtures}/mapa.json`, "utf8"));
  const mapa = await rest("mestre", "/grid_mapa", {
    method: "POST",
    body: JSON.stringify({ mesa_id: mesa, nome: "sala da prova", texto: mapaTexto, criado_por: idDoMestre }),
  });
  conferir(mapa.status === 201, `o Mestre põe o mapa (${mapa.status})`);
  const jMapa = await rest("jogador", "/grid_mapa?select=id");
  conferir(jMapa.status === 200 && jMapa.corpo.length === 0, "o jogador não lê o mapa (a RLS esconde)");

  const aberto = await funcao("mestre", { acao: "novo_combate", mesa, mapa: mapa.corpo[0].id, sistema: "pgr" });
  conferir(aberto.status === 201 && aberto.corpo.combate, `a função abre o combate (${aberto.status})`);
  combate = aberto.corpo.combate;

  // O nome verdadeiro das peças, que o Mestre guarda em `grid_peca`: canários que não podem chegar ao jogador nem ao
  // administrador. Entram antes de qualquer lote, vista ou mensagem, e a busca no fim olha tudo o que eles receberam.
  // A peça que entra apaga a linha que tinha o número dela (`grid-peca-origem.sql`): o nome se grava de novo logo depois.
  const guardarNome = async (peca) => {
    const c = await rest("mestre", "/grid_peca", { method: "POST", body: JSON.stringify({ combate_id: combate, peca, nome: `CANARIO-NOME-VERDADEIRO-${peca}`, ilustracao: `bestiario/CANARIO_${peca}_criatura.webp` }) });
    conferir(c.status === 201, `o Mestre guarda o nome verdadeiro da peça ${peca} em grid_peca (${c.status})`);
  };
  for (const peca of [1, 50]) await guardarNome(peca);

  // ---- o canal dos jogadores: quem entra e quem não entra
  const topico = `combate:${combate}:jogadores`;
  let canalJ = await entrar("jogador", topico);
  conferir(canalJ.ok, `o jogador (membro da mesa) entra no tópico privado dos jogadores${canalJ.ok ? "" : `: ${canalJ.motivo}`}`);
  if (!canalJ.ok) throw new Error("o jogador não entrou no tópico: sem o canal a prova da vista não tem o que provar");
  const canalM = await entrar("mestre", topico);
  conferir(canalM.ok, `o Mestre (membro da mesa) também ouve o tópico${canalM.ok ? "" : `: ${canalM.motivo}`}`);
  // A tabela `realtime.messages` é particionada por dia, e `realtime.send` não cria partição: quem cria é a entrada de
  // um cliente num canal. No projeto real a última partição pode ser de dias atrás, então uma pausa depois das entradas
  // deixa a de hoje existir antes do primeiro lote (sem ela a primeira mensagem do banco se perde, e o pulso cobre).
  await new Promise((r) => setTimeout(r, 3000));
  // Quem não é membro: o combate de uma segunda mesa, onde o jogador não entrou.
  const criada2 = await rpc("mestre", "criar_mesa", { p_nome: "PROVA jogador 2 (apagar)", p_descricao: "segunda mesa da prova real, sem o jogador; apagada no fim" });
  conferir(criada2.status === 200 && criada2.corpo?.id, `o Mestre cria a segunda mesa de teste, sem o jogador (${criada2.status})`);
  mesa2 = criada2.corpo.id;
  const mapa2 = await rest("mestre", "/grid_mapa", { method: "POST", body: JSON.stringify({ mesa_id: mesa2, nome: "sala 2", texto: mapaTexto, criado_por: idDoMestre }) });
  const aberto2 = await funcao("mestre", { acao: "novo_combate", mesa: mesa2, mapa: mapa2.corpo[0].id, sistema: "pgr" });
  conferir(aberto2.status === 201, `a função abre o combate da segunda mesa (${aberto2.status})`);
  combate2 = aberto2.corpo.combate;
  // "Não entra" só vale quando o SERVIDOR recusou (phx_reply de erro ou evento de sistema de erro). Socket que não
  // abre, erro de transporte, tempo esgotado e canal que cai sem recusa reprovam: não provam nada sobre a política.
  const recusas = [
    ["o tópico dos jogadores de um combate de outra mesa", `combate:${combate2}:jogadores`, {}],
    ["o mesmo, pedindo a extensão de presença", `combate:${combate2}:jogadores`, { presenca: true }],
    ["o tópico do Mestre (não existe para o jogador)", `combate:${combate}:mestre`, {}],
    ["o tópico reservado de um jogador só", `combate:${combate}:j:${idDoJogador}`, {}],
    ["o tópico dos jogadores em maiúsculas", topico.toUpperCase(), {}],
  ];
  const recusou = (x, rotulo) => {
    conferir(x.recusado === true && x.ok === false, `o servidor recusa ${rotulo}${x.recusado ? ` (${x.motivo})` : x.ok ? ": ENTROU" : `: sem recusa do servidor, ${x.motivo}`}`);
    x.canal.fechar();
  };
  for (const [rotulo, t, op] of recusas) recusou(await entrar("jogador", t, op), `ao jogador ${rotulo}`);
  if (T.admin) recusou(await entrar("admin", topico), "à conta de administrador o tópico dos jogadores");
  // O membro com a extensão de presença ligada: a política é só de Broadcast. Recusa por falta de política própria
  // é o esperado, e entrar também não abre nada a quem não é membro (o caso acima, do combate de outra mesa, já
  // provou isso). O que houver vai para o relatório; falha de transporte reprova.
  {
    const x = await entrar("jogador", topico, { presenca: true });
    conferir(x.ok || x.recusado === true, `o membro com a presença ligada: ${x.ok ? "ENTROU (a presença não pediu política própria)" : `recusado pelo servidor (${x.motivo})`}`);
    avisos.push(`presença ligada no próprio tópico (membro): ${x.ok ? "entrou" : `recusado, ${x.motivo}`}`);
    x.canal.fechar();
  }
  // Um canal público com o mesmo nome entra (o projeto deixa canal público) e não pode receber nada do banco, que
  // manda com private = true. Se ele nem entrar, a conferência de "não recebeu nada" não prova nada: reprova.
  const canalPub = await entrar("jogador", topico, { privado: false });
  conferir(canalPub.ok, `o canal público de mesmo nome entra, para provar que o Broadcast privado não chega a ele${canalPub.ok ? "" : `: ${canalPub.motivo}`}`);
  // Quem ouve não envia: o jogador tenta mandar um lote forjado, e o Mestre (que ouve) não o recebe.
  if (canalJ.ok) canalJ.canal.mandar("lote", { a: 9999, h: "0000000000000000", n: 0 });

  // ---- a partida do Mestre pela função, com o jogador ouvindo
  const aoAbrir = await rpc("jogador", "grid_abrir_do_jogador", { p_combate: combate });
  conferir(aoAbrir.status === 200 && aoAbrir.corpo.aseq === 0 && typeof aoAbrir.corpo.vista === "string" && aoAbrir.corpo.mapa?.m === 1 && aoAbrir.corpo.eu === 1,
    `o jogador abre o combate antes da primeira intenção e já tem o N, a vista e o mapa (${aoAbrir.status})`);
  const jog = criarJogador(aoAbrir.corpo);
  /**
   * O Mestre mexe na secreta sem a revelar: nenhuma mensagem, e nada do que o jogador lê muda. Conta as mensagens desde
   * `desde` e devolve onde parou, para o momento seguinte começar dali: a que chega atrasada entre os dois também conta.
   */
  async function secretaSemRastro(acoes, quando, muro = 2, desde = canalJ.canal.mensagens.length) {
    const lido = async () => (await rpc("jogador", "grid_abrir_do_jogador", { p_combate: combate })).corpo;
    const antes = await lido();
    for (const acao of acoes) {
      const p = await funcao("mestre", { acao: "intencao", combate, id: crypto.randomUUID() }, mexerNaSecreta(acao, muro));
      const porta = p.corpo.eventos?.find((e) => e.tipo === "porta");
      conferir(p.status === 200 && porta?.revelou === false, `o Mestre manda ${acao} a secreta sem a revelar, ${quando} (${p.status})`);
    }
    await new Promise((r) => setTimeout(r, 5000));
    const depois = await lido();
    const ate = canalJ.canal.mensagens.length;
    const chegaram = ate - desde;
    conferir(chegaram === 0, `mexer na secreta ${quando} não manda mensagem ao jogador (${chegaram} em 5 s)`);
    conferir(antes.mapa?.m === 1 && JSON.stringify(canonico(depois)) === JSON.stringify(canonico(antes)),
      `nem muda o que ele lê: mseq ${depois.mapa?.m}, aseq ${depois.aseq}, nseq ${depois.nseq}, a vista e o mapa iguais`);
    return ate;
  }
  await secretaSemRastro(["abrir", "fechar"], "sem peça na mesa");
  let primeiro = null;
  let desligado = false;
  let i = 0;
  let lotesNovos = 0; // lotes que o servidor gravou com o jogador ouvindo
  let atrasados = 0; // os que não vieram pelo canal em 5 s
  for (const passo of PASSOS_DO_MESTRE) {
    // No meio da partida o jogador "perde a rede": fecha o socket e só volta no fim (a reconexão).
    if (i === 5 && canalJ.ok && !desligado) {
      canalJ.canal.fechar();
      desligado = true;
      console.log("       (o jogador perde a rede: o socket fecha, os lotes seguintes ele busca ao reconectar)");
    }
    i++;
    const texto = passo.desfazer_ultimo ? textoDesfazer(ultimo) : comDono(lerPasso(pastaFixtures, passo.arquivo).texto, aoAbrir.corpo.eu);
    const id = crypto.randomUUID();
    const t0 = performance.now();
    const r = await funcao("mestre", { acao: "intencao", combate, id }, texto);
    const ok = r.status === 200 && Array.isArray(r.corpo.eventos);
    conferir(ok, `passo "${passo.nome}": ${r.status} ${ok ? `seq ${r.corpo.seq}` : JSON.stringify(r.corpo)}`);
    if (ok) ultimo = r.corpo.seq;
    if (!primeiro && ok) primeiro = { id, texto, resposta: r.corpo };
    if (ok && r.corpo.eventos.some((e) => e.tipo === "colocada" && e.peca === 1)) await guardarNome(1);
    // O jogador acompanha, só com os lotes do canal.
    const visao = await rpc("jogador", "grid_visao_jogador", { p_combate: combate });
    const alvo = visao.corpo?.aseq ?? 0;
    if (desligado) {
      console.log(`       (offline) o servidor está no aseq ${alvo}, o jogador no ${jog.aseq}`);
      continue;
    }
    const aseqAntes = jog.aseq;
    const { problemas, atrasou } = await alcancar(jog, canalJ.canal, combate, alvo);
    const igual = alvo === 0 || (jog.vista === visao.corpo.vista && jog.hash === visao.corpo.hash_visao);
    const novo = alvo > aseqAntes;
    if (novo) {
      lotesNovos++;
      if (atrasou) atrasados++;
    }
    // A única exceção é o primeiro lote da partida (a partição do dia pode não existir até alguém entrar no canal).
    const excecao = atrasou && atrasados === 1 && lotesNovos === 1;
    conferir(visao.status === 200 && problemas.length === 0 && jog.aseq === alvo && igual && (!atrasou || excecao),
      `o jogador, só com os lotes, chega à vista do servidor: aseq ${alvo}${atrasou ? (excecao ? " (o primeiro lote veio pelo pulso, a partição pode não existir: tolerado)" : " (a mensagem NÃO chegou pelo canal em 5 s)") : ""}${problemas.length ? ` ${problemas.join("; ")}` : ""}`);
    if (novo && !atrasou && jog.chegadas.has(alvo)) entregas.push(jog.chegadas.get(alvo) - t0);
  }
  // ---- a reconexão
  canalJ.canal.fechar();
  canalJ = await entrar("jogador", topico);
  conferir(canalJ.ok, `o jogador reconecta ao tópico${canalJ.ok ? "" : `: ${canalJ.motivo}`}`);
  {
    const antes = jog.aseq;
    const problemas = await buscar(jog, combate);
    const v = await rpc("jogador", "grid_visao_jogador", { p_combate: combate });
    conferir(problemas.length === 0 && jog.aseq === v.corpo.aseq && jog.vista === v.corpo.vista && jog.hash === v.corpo.hash_visao,
      `a reconexão: grid_lotes_desde(${antes}) leva o jogador ao aseq ${v.corpo?.aseq}, com o hash do servidor`);
    const pulso = await rpc("jogador", "grid_lotes_desde", { p_combate: combate, p_aseq: jog.aseq, p_nseq: null, p_limite: 200 });
    conferir(pulso.status === 200 && pulso.corpo.lotes.length === 0 && !pulso.corpo.mais && !pulso.corpo.recomecar,
      "o pulso de 30 s com o aseq em dia não traz nada");
    const velho = await rpc("jogador", "grid_lotes_desde", { p_combate: combate, p_aseq: jog.aseq + 50, p_nseq: null, p_limite: 200 });
    conferir(velho.status === 200 && velho.corpo.recomecar === true, "um aseq à frente do servidor manda recomeçar pela vista inteira");
  }
  // A repetição da rede devolve os mesmos eventos e não grava.
  const rep = await funcao("mestre", { acao: "intencao", combate, id: primeiro.id }, primeiro.texto);
  // Os eventos voltam do banco em jsonb, que não guarda a ordem das chaves: compara o valor, não o texto.
  const mesmoValor = (a, b) => JSON.stringify(canonico(a)) === JSON.stringify(canonico(b));
  const repetiu = rep.status === 200 && mesmoValor(rep.corpo.eventos, primeiro.resposta.eventos);
  conferir(repetiu, "a repetição do primeiro passo devolve os mesmos eventos");
  if (repetiu) console.log(`       (texto idêntico ao original: ${JSON.stringify(rep.corpo.eventos) === JSON.stringify(primeiro.resposta.eventos)})`);
  if (!repetiu) console.log(`       repetição: ${rep.status} ${JSON.stringify(rep.corpo).slice(0, 400)}\n       original:  ${JSON.stringify(primeiro.resposta.eventos).slice(0, 400)}`);

  // ---- o que o Mestre lê
  const v = await rpc("mestre", "grid_visao_atual", { p_combate: combate });
  conferir(v.status === 200 && v.corpo.combate.seq === ultimo && /^[0-9a-f]{16}$/.test(v.corpo.hash), `grid_visao_atual: seq ${v.corpo?.combate?.seq}, hash ${v.corpo?.hash}`);
  const e = await rpc("mestre", "grid_eventos_desde", { p_combate: combate, p_seq: 0 });
  conferir(e.status === 200 && e.corpo.eventos.length === ultimo && !e.corpo.mais, `grid_eventos_desde: ${e.corpo?.eventos?.length} eventos`);

  // ---- o que as outras contas NÃO enxergam
  const inexistente = await rpc("mestre", "grid_visao_atual", { p_combate: crypto.randomUUID() });
  for (const quem of ["jogador", ...(T.admin ? ["admin"] : [])]) {
    const rotulo = quem === "admin" ? "a conta de administrador" : "o jogador";
    const visao = await rpc(quem, "grid_visao_atual", { p_combate: combate });
    conferir(visao.status !== 200 && JSON.stringify(visao.corpo) === JSON.stringify(inexistente.corpo), `${rotulo}: grid_visao_atual dá o mesmo erro do combate que não existe (${visao.status})`);
    const ev = await rpc(quem, "grid_eventos_desde", { p_combate: combate, p_seq: 0 });
    conferir(ev.status !== 200, `${rotulo}: grid_eventos_desde recusa (${ev.status})`);
    for (const tabela of ["grid_evento", "grid_base", "grid_combate", "grid_intencao", "grid_chave", "grid_vista", "grid_lote", "grid_aparencia", "grid_vista_peca", "grid_anotacao", "grid_mapa_jogadores", "grid_jogador", "grid_jogada", "grid_combate_mostrado", "grid_peca_guardada", "grid_pedido"]) {
      const d = await rest(quem, `/${tabela}?select=*`);
      conferir(d.status !== 200, `${rotulo}: a tabela ${tabela} não se lê direto (${d.status})`);
    }
    const pecas = await rest(quem, "/grid_peca?select=nome");
    conferir(pecas.status === 200 && pecas.corpo.length === 0, `${rotulo}: não lê o nome das peças`);
    const anexo = await rpc(quem, "grid_anexar_eventos", { p_combate: combate, p_esperado: ultimo, p_autor: "00000000-0000-0000-0000-000000000000", p_intencao: crypto.randomUUID(), p_eventos: [], p_instantaneo: "AQID", p_hash: "0123456789abcdef", p_base: false });
    conferir(anexo.status !== 200, `${rotulo}: grid_anexar_eventos não executa (${anexo.status})`);
    const i = await funcao(quem, { acao: "intencao", combate, id: crypto.randomUUID() }, textoDesfazer(1));
    conferir(i.status === 404 && i.corpo.erro === "combate_inexistente", `${rotulo}: a função responde 404 combate_inexistente (${i.status})`);
    const n = await funcao(quem, { acao: "novo_combate", mesa, mapa: mapa.corpo[0].id, sistema: "pgr" });
    conferir(n.status === 404 && n.corpo.erro === "mapa_inexistente", `${rotulo}: não abre combate nesta mesa (${n.status})`);
  }
  const sem = await funcao(null, { acao: "intencao", combate, id: crypto.randomUUID() }, "{}");
  conferir(sem.status === 401, `sem JWT a função recusa (${sem.status})`);
  // Nem o Mestre lê a chave, a vista, os lotes e as escolhas direto das tabelas: só pelas funções.
  for (const tabela of ["grid_chave", "grid_vista", "grid_lote", "grid_aparencia", "grid_vista_peca", "grid_anotacao", "grid_mapa_jogadores", "grid_jogador", "grid_jogada", "grid_combate_mostrado", "grid_peca_guardada", "grid_pedido"]) {
    const d = await rest("mestre", `/${tabela}?select=*`);
    conferir(d.status !== 200, `o Mestre também não lê a tabela ${tabela} direto (${d.status})`);
  }

  // ---- o nome e a arte que os jogadores veem
  {
    const antes = JSON.parse(jog.vista).pecas.map((q) => q.peca);
    // Uma peça nova do Mestre, ao lado da peça 1 do grupo: o grupo a vê.
    const nova = JSON.parse(lerPasso(pastaFixtures, "04-por-a-peca-3.json").texto);
    nova.peca = 50;
    nova.corpo.pos = [350, 250];
    const por = await funcao("mestre", { acao: "intencao", combate, id: crypto.randomUUID() }, JSON.stringify(nova));
    conferir(por.status === 200 && Array.isArray(por.corpo.eventos), `o Mestre põe a peça 50 junto da peça 1 do grupo (${por.status})`);
    await guardarNome(50);
    const visao = await rpc("jogador", "grid_visao_jogador", { p_combate: combate });
    const ate = await alcancar(jog, canalJ.canal, combate, visao.corpo.aseq);
    conferir(!ate.atrasou && ate.problemas.length === 0, `o lote da peça 50 chega pelo canal${ate.atrasou ? " (NÃO chegou em 5 s)" : ""}${ate.problemas.length ? ` ${ate.problemas.join("; ")}` : ""}`);
    const depois = JSON.parse(jog.vista).pecas;
    const nova50 = depois.filter((q) => !antes.includes(q.peca) && typeof q.dono !== "number");
    conferir(nova50.length === 1, `o jogador vê uma peça nova do Mestre (sem o campo dono de peça do grupo): ${nova50.length}`);
    const numero = nova50[0]?.peca;
    conferir(numero !== 50, "e o número que ele vê não é o número 50 do motor");
    const base = { acao: "aparencia", combate, peca: "50" };
    const arteDe = (u) => `${combate}/${u}.webp`;
    const ref1 = arteDe(crypto.randomUUID());
    const escolha = (texto, ref) => JSON.stringify({ nome: { modo: "proprio", texto }, arte: ref ? { modo: "outra", ref } : { modo: "oculta" } });
    const e1 = await funcao("mestre", base, escolha("Sombra da prova", ref1));
    conferir(e1.status === 200 && e1.corpo.mudou === true, `o Mestre escolhe nome e arte da peça 50 à vista: muda o que o grupo vê (${e1.status} ${JSON.stringify(e1.corpo)})`);
    const v1 = await rpc("jogador", "grid_visao_jogador", { p_combate: combate });
    conferir(JSON.stringify(canonico(v1.corpo?.aparencias)) === JSON.stringify([{ arte: ref1, nome: "Sombra da prova", numero }]),
      "o jogador lê o nome e a arte só da peça que vê, no número da audiência");
    const chegou = await esperar(() => canalJ.canal.mensagens.some((m) => m.evento === "aparencia"), 5000);
    await aplicarDoCanal(jog, canalJ.canal, combate);
    conferir(chegou && jog.nseqs.includes(v1.corpo.nseq), `o canal manda {n} da aparência (nseq ${v1.corpo?.nseq})`);
    const ld = await rpc("jogador", "grid_lotes_desde", { p_combate: combate, p_aseq: jog.aseq, p_nseq: 0, p_limite: 200 });
    conferir(ld.status === 200 && JSON.stringify(canonico(ld.corpo.aparencias)) === JSON.stringify(canonico(v1.corpo.aparencias)),
      "quem reconecta com um nseq velho recebe as aparências junto com os lotes");
    // A mesma escolha de novo: nada muda e nada sai.
    const e2 = await funcao("mestre", base, escolha("Sombra da prova", ref1));
    await new Promise((r) => setTimeout(r, 1500));
    conferir(e2.status === 200 && e2.corpo.mudou === false && canalJ.canal.mensagens.length === 0, "a mesma escolha de novo não muda nada e não manda mensagem");
    // A arte do bestiário entrega o nome pelo endereço: com nome próprio, a função recusa.
    for (const ref of ["bestiario/aboleth_criatura.webp", "bestiario-galeria/aboleth_01.webp"]) {
      const e3 = await funcao("mestre", base, JSON.stringify({ nome: { modo: "proprio", texto: "X" }, arte: { modo: "bestiario", ref } }));
      conferir(e3.status === 400 && e3.corpo.erro === "aparencia_invalida" && e3.corpo.frase?.includes("entrega o nome"), `a arte do bestiário com nome próprio é recusada: ${ref} (${e3.status})`);
    }
    // Só o Mestre do combate escolhe e lê as escolhas.
    for (const quem of ["jogador", ...(T.admin ? ["admin"] : [])]) {
      const x = await funcao(quem, base, escolha("Invasor", null));
      conferir(x.status === 404 && x.corpo.erro === "combate_inexistente", `${quem}: não escolhe nome e arte (${x.status})`);
      const lido = await rpc(quem, "grid_aparencias_do_mestre", { p_combate: combate });
      conferir(lido.status !== 200 && JSON.stringify(lido.corpo) === JSON.stringify(inexistente.corpo), `${quem}: não lê as escolhas do Mestre (${lido.status})`);
    }
    const doMestre = await rpc("mestre", "grid_aparencias_do_mestre", { p_combate: combate });
    conferir(doMestre.status === 200 && doMestre.corpo.length === 1 && doMestre.corpo[0].peca === 50 && doMestre.corpo[0].nome.modo === "proprio",
      "o Mestre lê a escolha dele, com o modo e o número do motor");
    // Voltar a oculto: a linha some.
    const e4 = await funcao("mestre", base, JSON.stringify({ nome: { modo: "oculto" }, arte: { modo: "oculta" } }));
    const v2 = await rpc("jogador", "grid_visao_jogador", { p_combate: combate });
    conferir(e4.status === 200 && e4.corpo.mudou === true && v2.corpo.aparencias.length === 0, "voltar a oculto nos dois tira a linha do jogador");
    await aplicarDoCanal(jog, canalJ.canal, combate);
  }

  // ---- o corpo da peça do Mestre: o jogador só recebe o raio
  {
    const mandar = (o) => funcao("mestre", { acao: "intencao", combate, id: crypto.randomUUID() }, JSON.stringify({ v: 1, ...o }));
    const receber = async () => alcancar(jog, canalJ.canal, combate, (await rpc("jogador", "grid_visao_jogador", { p_combate: combate })).corpo.aseq);
    const posta = await mandar({ tipo: "por", peca: 80, corpo: CORPO_DO_MESTRE });
    const gravado = posta.corpo.eventos?.[0]?.corpo;
    conferir(posta.status === 200 && gravado?.altura === CORPO_DO_MESTRE.altura && gravado?.apoio === CORPO_DO_MESTRE.apoio,
      `o Mestre põe à vista uma peça de altura e apoio diferentes, e o evento dele os traz (${posta.status} ${posta.corpo.recusa ?? ""})`);
    const veio = await receber();
    const vista = JSON.parse(jog.vista).pecas.filter((q) => q.raio === CORPO_DO_MESTRE.raio);
    conferir(veio.problemas.length === 0 && vista.length === 1, `o jogador a vê, com o raio certo (${vista.length}${veio.problemas.length ? ` ${veio.problemas.join("; ")}` : ""})`);
    conferir(vista[0]?.altura === 170 && vista[0]?.apoio === "bipede", `com a altura e o apoio de sempre (${vista[0]?.altura} cm, ${vista[0]?.apoio})`);
    const tirada = await mandar({ tipo: "tirar", peca: 80 });
    await receber();
    conferir(Array.isArray(tirada.corpo.eventos) && !JSON.parse(jog.vista).pecas.some((q) => q.raio === CORPO_DO_MESTRE.raio), `o Mestre a tira, e ela some da vista (${tirada.status})`);
    const tudo = [...recebido, jog.vista].join("\n").replaceAll("\\", "");
    const vazou = CORPO_ESCONDIDO.filter((c) => tudo.includes(c));
    conferir(vazou.length === 0, `nada do corpo dela, fora o raio, está no que o jogador recebeu${vazou.length ? `: ${vazou.join(", ")}` : ""}`);
  }

  // ---- a anotação do Mestre na peça: nunca chega ao jogador, e o canal não se mexe
  {
    const base = { acao: "anotacao", combate, peca: "50" };
    const lidas = async () => JSON.stringify(canonico((await rpc("mestre", "grid_anotacoes_do_mestre", { p_combate: combate })).corpo));
    const vistaAntes = await rpc("jogador", "grid_visao_jogador", { p_combate: combate });
    const a1 = await funcao("mestre", base, "CANARIO-ANOTACAO: ataca quem encostar");
    const a2 = await funcao("mestre", base, "CANARIO-ANOTACAO: foge");
    conferir(a1.status === 200 && a2.status === 200 && (await lidas()) === JSON.stringify([{ peca: 50, texto: "CANARIO-ANOTACAO: foge" }]),
      `o Mestre anota a peça 50, troca o texto e o lê (${a1.status}, ${a2.status})`);
    for (const quem of ["jogador", ...(T.admin ? ["admin"] : [])]) {
      const x = await funcao(quem, base, "invasor");
      conferir(x.status === 404 && x.corpo.erro === "combate_inexistente", `${quem}: não anota (${x.status})`);
      for (const [nome, corpo] of [["grid_anotacoes_do_mestre", { p_combate: combate }], ["grid_eventos_com_avisos", { p_combate: combate, p_seq: 0 }]]) {
        const lido = await rpc(quem, nome, corpo);
        conferir(lido.status !== 200 && JSON.stringify(lido.corpo) === JSON.stringify(inexistente.corpo), `${quem}: ${nome} dá o erro do combate que não existe (${lido.status})`);
      }
    }
    const pagina = await rpc("mestre", "grid_eventos_com_avisos", { p_combate: combate, p_seq: 0 });
    conferir(pagina.status === 200 && pagina.corpo.eventos.length > 0 && Array.isArray(pagina.corpo.avisos) && pagina.corpo.avisos.length === 0,
      "grid_eventos_com_avisos traz os eventos, e nenhum aviso (a anotação nasceu depois de todos eles)");
    await new Promise((r) => setTimeout(r, 1500));
    const vistaDepois = await rpc("jogador", "grid_visao_jogador", { p_combate: combate });
    conferir(JSON.stringify(vistaAntes.corpo) === JSON.stringify(vistaDepois.corpo) && canalJ.canal.mensagens.length === 0,
      "anotar não muda a vista do jogador, não anda aseq nem nseq e não manda mensagem");
    const a3 = await funcao("mestre", base, "");
    conferir(a3.status === 200 && (await lidas()) === "[]", `o corpo vazio apaga a anotação (${a3.status})`);
  }

  // ---- a lista de combates da mesa: o jogador só vê o que o Mestre mostrou
  {
    const lista = async (quem = "jogador") => await rpc(quem, "grid_combates_da_mesa", { p_mesa: mesa });
    const antes = await lista();
    conferir(antes.status === 200 && JSON.stringify(antes.corpo) === "[]", `o combate que o Mestre não mostrou não aparece ao jogador (${antes.status})`);
    const m = await rpc("mestre", "grid_mostrar_combate", { p_combate: combate, p_nome: "A sala da prova" });
    const depois = await lista();
    conferir(m.status === 200 && JSON.stringify(canonico(depois.corpo)) === JSON.stringify(canonico([{ id: combate, nome: "A sala da prova", desde: m.corpo?.desde, encerrado: false }])),
      `o mostrado aparece com o id, o nome, a hora e a marca de encerrado, e só (${m.status}, ${depois.status})`);
    const todos = await rpc("mestre", "grid_combates_do_mestre", { p_mesa: mesa });
    conferir(todos.status === 200 && todos.corpo.length === 1 && todos.corpo[0].id === combate && todos.corpo[0].meu === true, `o Mestre lista os combates da mesa (${todos.status})`);
    for (const [nome, args] of [["grid_combates_do_mestre", { p_mesa: mesa }], ["grid_mostrar_combate", { p_combate: combate, p_nome: null }], ["grid_encerrar_combate", { p_combate: combate, p_encerrar: true }]]) {
      const x = await rpc("jogador", nome, args);
      conferir(x.status !== 200 && x.corpo?.code === "P0002", `o jogador não chama ${nome} (${x.status})`);
    }
    const fora = await rpc("jogador", "grid_combates_da_mesa", { p_mesa: crypto.randomUUID() });
    conferir(fora.corpo?.code === "P0002", `a mesa que não existe é recusada (${fora.status})`);
    // Encerrado, nada se grava, e o jogador segue lendo. Reaberto, tudo segue: o resto da prova joga nele.
    // De uma troca para outra, a leitura só muda na marca e no contador do canal.
    const abrir = async () => (await rpc("jogador", "grid_abrir_do_jogador", { p_combate: combate })).corpo;
    const leitura = async () => {
      const { encerrado, nseq, ...resto } = await abrir();
      return JSON.stringify(canonico(resto));
    };
    const [lida, { encerrado: aberto, aseq, nseq }] = [await leitura(), await abrir()];
    conferir(aberto === false, "o combate aberto se lê aberto");
    jog.encerrares.length = 0;
    const avisado = async (e, n) => {
      await esperar(() => canalJ.canal.mensagens.some((m) => m.evento === "combate"), 5000);
      await aplicarDoCanal(jog, canalJ.canal, combate);
      const { id, ...x } = jog.encerrares.at(-1) ?? {};
      return JSON.stringify(canonico(x)) === JSON.stringify(canonico({ e, a: aseq, n }));
    };
    const fim = await rpc("mestre", "grid_encerrar_combate", { p_combate: combate, p_encerrar: true });
    conferir(fim.status === 200 && !!fim.corpo?.encerrado_em && (await lista()).corpo?.[0]?.encerrado === true, `o Mestre encerra o combate, e a lista do jogador o marca (${fim.status})`);
    const recusado = await funcao("mestre", { acao: "intencao", combate, id: crypto.randomUUID() }, porPecaDoJogador(pastaFixtures, 1));
    conferir(recusado.status === 409 && recusado.corpo?.erro === "combate_encerrado", `o lance no combate encerrado é recusado (${recusado.status})`);
    const renomeia = await rest("mestre", `/grid_peca?combate_id=eq.${combate}&peca=eq.1`, { method: "PATCH", body: JSON.stringify({ nome: "CANARIO-NOME-TROCADO" }) });
    conferir(renomeia.status === 409 && renomeia.corpo?.code === "PT409", `trocar o nome da peça também (${renomeia.status})`);
    conferir((await leitura()) === lida && (await abrir()).encerrado === true, "o jogador lê o combate encerrado como antes, com a marca");
    conferir((await rpc("mestre", "grid_visao_atual", { p_combate: combate })).corpo?.encerrado === true, "o Mestre também lê a marca");
    conferir(await avisado(true, nseq + 1), "o canal avisa que encerrou, com o último lote e o contador, e mais nada");
    const volta = await rpc("mestre", "grid_encerrar_combate", { p_combate: combate, p_encerrar: false });
    conferir(volta.status === 200 && volta.corpo?.encerrado_em === null && (await lista()).corpo?.[0]?.encerrado === false, `o Mestre o reabre (${volta.status})`);
    conferir((await abrir()).encerrado === false && (await avisado(false, nseq + 2)), "o canal avisa que reabriu, e a leitura também");
    await rpc("mestre", "grid_mostrar_combate", { p_combate: combate, p_nome: null });
    conferir(JSON.stringify((await lista()).corpo) === "[]", "e o Mestre o tira da lista");
  }

  // ---- o jogador joga: o N do banco, a peça dele e a ação própria
  {
    const lista = await rpc("mestre", "grid_jogadores_da_mesa", { p_mesa: mesa });
    const eu = lista.corpo?.find?.((x) => x.usuario === idDoJogador)?.n;
    conferir(lista.status === 200 && lista.corpo.length === 1 && eu === 1 && lista.corpo[0].na_mesa === true, `o Mestre lista os jogadores, e o N é o que o jogador ganhou ao abrir (${lista.status})`);
    for (const quem of ["jogador", ...(T.admin ? ["admin"] : [])]) {
      const x = await rpc(quem, "grid_jogadores_da_mesa", { p_mesa: mesa });
      conferir(x.status !== 200, `${quem}: não lista os jogadores (${x.status})`);
    }
    const deNinguem = await funcao("mestre", { acao: "intencao", combate, id: crypto.randomUUID() }, porPecaDoJogador(pastaFixtures, eu + 1));
    conferir(deNinguem.status === 200 && deNinguem.corpo.recusa === "dono_invalido" && !!deNinguem.corpo.frase, `a peça de um jogador que a mesa não tem é recusada (${deNinguem.status} ${JSON.stringify(deNinguem.corpo)})`);
    const posta = await funcao("mestre", { acao: "intencao", combate, id: crypto.randomUUID() }, porPecaDoJogador(pastaFixtures, eu));
    conferir(posta.status === 200 && Array.isArray(posta.corpo.eventos), `o Mestre põe a peça do jogador (${posta.status})`);
    await buscar(jog, combate);
    const abriu = await rpc("jogador", "grid_abrir_do_jogador", { p_combate: combate });
    const pecas = JSON.parse(abriu.corpo?.vista ?? '{"pecas":[]}').pecas;
    // As peças de jogador da partida também são dele: a da prova é a que está em (100, 900), e a alheia, a do Mestre.
    const minha = pecas.find((p) => p.dono === eu && p.pos[1] === 900);
    const alheia = pecas.find((p) => typeof p.dono !== "number");
    conferir(abriu.status === 200 && abriu.corpo.eu === eu && !!minha && !!alheia, `o jogador abre o combate, lê o N dele e acha a peça (${abriu.status})`);
    // O nome que o Mestre dá à peça do jogador chega a ele, e o que volta a oculto some.
    const nomear = (nome) => funcao("mestre", { acao: "aparencia", combate, peca: "60" }, JSON.stringify({ nome, arte: { modo: "oculta" } }));
    const nomeLido = async () => (await rpc("jogador", "grid_abrir_do_jogador", { p_combate: combate })).corpo?.aparencias?.find((x) => x.numero === minha.peca)?.nome;
    const deu = await nomear({ modo: "proprio", texto: "Kael da prova" });
    conferir(deu.corpo?.mudou === true && (await nomeLido()) === "Kael da prova", `o Mestre dá nome à peça do jogador, e ele o lê (${deu.status} ${JSON.stringify(deu.corpo)})`);
    const tirou = await nomear({ modo: "oculto" });
    conferir(tirou.corpo?.mudou === true && (await nomeLido()) === undefined, `oculto de novo, o nome some (${tirou.status})`);
    const jogar = (quem, texto, id = crypto.randomUUID()) => funcao(quem, { acao: "jogada", combate, id }, texto);
    const id = crypto.randomUUID();
    const j1 = await jogar("jogador", textoVirar(minha.peca, [0, 1]), id);
    if (j1.status === 400 && j1.corpo.erro === "acao_desconhecida") {
      avisos.push("a mesa está fechada aos jogadores (sem MESA_JOGADOR=1 no projeto): a jogada não foi provada");
    } else {
      abertaAosJogadores = true;
      conferir(j1.status === 200 && JSON.stringify(j1.corpo) === '{"ok":true}', `a jogada entra, e a resposta é só o ok (${j1.status})`);
      const chegou = await esperar(() => canalJ.canal.mensagens.some((m) => m.payload?.a > abriu.corpo.aseq), 5000);
      await aplicarDoCanal(jog, canalJ.canal, combate);
      if (!chegou) {
        await buscar(jog, combate);
        avisos.push("o lote da jogada não chegou pelo canal em 5 s: veio pelo pulso");
      }
      const depois = await rpc("jogador", "grid_visao_jogador", { p_combate: combate });
      conferir(jog.hash === depois.corpo.hash_visao && depois.corpo.aseq === abriu.corpo.aseq + 1, "o lote da jogada chega, e a vista do jogador é a do servidor");
      const j2 = await jogar("jogador", textoVirar(minha.peca, [0, 1]), id);
      conferir(j2.status === 200 && JSON.stringify(j2.corpo) === '{"ok":true}', `a repetição da rede responde o mesmo (${j2.status})`);
      const j3 = await jogar("jogador", textoVirar(alheia.peca, [0, 1]));
      conferir(j3.status === 200 && j3.corpo.recusa === "nao_e_sua", `a peça de outro é recusada (${j3.status})`);
      // O Mestre declara por todos: a declaração do jogador é recusada sem olhar o estado, e nada se grava.
      for (const texto of declaracoes(pastaFixtures, minha.peca)) {
        const x = await jogar("jogador", texto);
        conferir(x.status === 200 && x.corpo.recusa === "mestre_declara" && !!x.corpo.frase, `o jogador não declara: ${JSON.parse(texto).tipo} (${x.status} ${x.corpo?.recusa ?? JSON.stringify(x.corpo)})`);
      }
      for (const quem of ["mestre", ...(T.admin ? ["admin"] : [])]) {
        const x = await jogar(quem, textoVirar(minha.peca, [1, 0]));
        conferir(x.status === 404 && x.corpo.erro === "combate_inexistente", `${quem}: não joga por aqui (${x.status})`);
      }
      const x4 = await jogar("jogador", "x".repeat(8 * 1024 + 1));
      conferir(x4.status === 413 && x4.corpo.erro === "intencao_grande", `a jogada acima de 8 KiB é cortada (${x4.status})`);
      // O limite: muitos pedidos juntos, na peça de outro (nada grava). Tem de passar algum e barrar algum.
      const juntos = await Promise.all(Array.from({ length: 30 }, () => jogar("jogador", textoVirar(alheia.peca, [0, 1]))));
      const passaram = juntos.filter((r) => r.status === 200).length;
      const barrados = juntos.filter((r) => r.status === 429 && r.corpo.erro === "muitos_pedidos").length;
      conferir(passaram > 0 && barrados > 0 && passaram + barrados === 30, `o limite de pedidos: de 30 juntos, passaram ${passaram} e ${barrados} deram 429`);
    }
  }

  // ---- o mapa dos jogadores: a secreta só aparece quando o Mestre a revela
  {
    await aplicarDoCanal(jog, canalJ.canal, combate);
    await buscar(jog, combate);
    // `recebido` guarda respostas e mensagens como texto: sem as barras, o JSON dentro do JSON se lê igual.
    const leu = () => [...recebido, jog.vista].join("\n").replaceAll("\\", "");
    conferir(jog.mapa.m === 1 && !PONTAS_DA_SECRETA.some((p) => leu().includes(p)), "até aqui a porta secreta não aparece em nada do que o jogador recebeu, nem com ela aberta");
    // Com o grupo em jogo, só fechar: abrir à vista de um aliado a revela (ADR 0018, item 15).
    const ate = await secretaSemRastro(["fechar"], "à vista do grupo");
    // O caso mais forte: o grupo em jogo, e uma secreta que abre e fecha onde nenhuma peça dele vê.
    const donos = JSON.parse(jog.vista).pecas.filter((p) => typeof p.dono === "number").length;
    conferir(donos >= 2, `há ${donos} peças de jogador na mesa`);
    await secretaSemRastro(["abrir", "fechar", "abrir"], "longe do grupo", secretaLonge, ate);
    const r = await funcao("mestre", { acao: "intencao", combate, id: crypto.randomUUID() }, REVELAR);
    conferir(r.status === 200 && Array.isArray(r.corpo.eventos), `o Mestre revela a porta secreta (${r.status})`);
    const agora = await rpc("jogador", "grid_abrir_do_jogador", { p_combate: combate });
    const { problemas, atrasou } = await alcancar(jog, canalJ.canal, combate, agora.corpo.aseq);
    if (atrasou) {
      avisos.push("o lote da porta revelada não chegou pelo canal em 5 s: veio pelo pulso");
      const p = await rpc("jogador", "grid_lotes_do_jogador", { p_combate: combate, p_aseq: jog.aseq, p_nseq: null, p_mseq: jog.mapa.m });
      if (p.corpo?.mapa) jog.mapa = p.corpo.mapa;
    } else await aplicarDoCanal(jog, canalJ.canal, combate);
    conferir(problemas.length === 0 && jog.mapa.m === 2 && jog.mapa.a === agora.corpo.aseq && jog.mapa.t === agora.corpo.mapa.t && jog.vista === agora.corpo.vista,
      `o jogador recebe o mapa novo com a vista dele: mseq ${jog.mapa.m}, aseq ${jog.mapa.a}${problemas.length ? ` ${problemas.join("; ")}` : ""}`);
    const aberturas = JSON.parse(jog.mapa.t).muros.flatMap((m, muro) => m.tipo === undefined ? [] : [[muro, m.de, m.ate]]);
    const portas = JSON.parse(jog.vista).portas.map((p) => [p.muro, ...p.pontas]);
    conferir(JSON.stringify(aberturas) === JSON.stringify(portas) && PONTAS_DA_SECRETA.every((p) => leu().includes(p)),
      `as portas da vista são as aberturas do mapa, a revelada também (${portas.length})`);
    const emDia = await rpc("jogador", "grid_lotes_do_jogador", { p_combate: combate, p_aseq: jog.aseq, p_nseq: null, p_mseq: jog.mapa.m });
    conferir(emDia.status === 200 && emDia.corpo.mseq === 2 && emDia.corpo.mapa === null, "o pulso com o mapa em dia não o manda de novo");
    conferir(!PONTAS_DA_LONGE.some((p) => leu().includes(p)), "a secreta longe do grupo, aberta, não aparece em nada do que o jogador recebeu");
  }

  // ---- a porta fechada que o grupo não via: a peça do jogador para nela no fechar do Tick, e só o Mestre sabe
  {
    const eu = (await rpc("jogador", "grid_abrir_do_jogador", { p_combate: combate })).corpo.eu;
    const minha = JSON.parse(jog.vista).pecas.find((p) => p.dono === eu && p.pos[1] === 900);
    const luta = await funcao("mestre", { acao: "intencao", combate, id: crypto.randomUUID() }, INICIATIVA_DO_JOGADOR);
    conferir(luta.status === 200 && Array.isArray(luta.corpo.eventos), `a peça do jogador entra na luta (${luta.status})`);
    const ordem = await funcao("jogador", { acao: "jogada", combate, id: crypto.randomUUID() }, textoOrdemAPorta(minha?.peca));
    if (ordem.status === 400 && ordem.corpo.erro === "acao_desconhecida") {
      avisos.push("a mesa está fechada aos jogadores: o esbarrou na porta não foi provado");
    } else {
      conferir(ordem.status === 200 && ordem.corpo.ok === true, `o jogador manda a peça dele para a porta que não vê (${ordem.status} ${JSON.stringify(ordem.corpo)})`);
      const r = await funcao("mestre", { acao: "intencao", combate, id: crypto.randomUUID() }, JSON.stringify({ v: 1, tipo: "fechar_tick" }));
      const bateu = r.corpo.eventos?.filter((e) => e.tipo === "esbarrou" && e.peca === 60) ?? [];
      conferir(r.status === 200 && bateu.length === 1 && bateu[0].em?.muro === portaDoCanto && JSON.stringify(bateu[0].pos) === JSON.stringify(NA_PORTA_DO_CANTO),
        `o Mestre fecha o Tick e recebe o esbarrou na porta (${r.status} ${JSON.stringify(bateu)})`);
      const agora = await rpc("jogador", "grid_visao_jogador", { p_combate: combate });
      const { problemas, atrasou } = await alcancar(jog, canalJ.canal, combate, agora.corpo.aseq);
      if (atrasou) avisos.push("o lote do Tick da porta não chegou pelo canal em 5 s: veio pelo pulso");
      const la = JSON.parse(jog.vista).pecas.find((p) => p.peca === minha?.peca);
      conferir(problemas.length === 0 && jog.hash === agora.corpo.hash_visao && JSON.stringify(la?.pos) === JSON.stringify(NA_PORTA_DO_CANTO),
        `o jogador vê a peça dele parada ali, com a vista do servidor${problemas.length ? `: ${problemas.join("; ")}` : ""}`);
      conferir(!recebido.join("\n").includes("esbarrou"), "e nada do que ele recebeu fala do esbarrou");
    }
  }

  // ---- o nome e a arte juntos: na peça de jogador à vista o grupo os lê; na que ninguém vê, nada chega
  {
    const abrir = () => rpc("jogador", "grid_abrir_do_jogador", { p_combate: combate });
    const escolher = (peca, texto, ref) =>
      funcao("mestre", { acao: "aparencia", combate, peca }, JSON.stringify({ nome: { modo: "proprio", texto }, arte: { modo: "outra", ref } }));
    const novaArte = () => `${combate}/${crypto.randomUUID()}.webp`;
    // O que sai da fila do canal vai antes para o `recebido`: a busca do canário no fim olha tudo.
    const esvaziar = () => {
      for (const m of canalJ.canal.mensagens.splice(0)) recebido.push(JSON.stringify(m.payload ?? null));
    };
    const antes = await abrir();
    // A peça 60: na porta do canto, ou onde nasceu, se a mesa está fechada aos jogadores.
    const minha = JSON.parse(antes.corpo.vista).pecas.find((p) => p.dono === antes.corpo.eu && [[100, 900], NA_PORTA_DO_CANTO].some((l) => JSON.stringify(l) === JSON.stringify(p.pos)));
    esvaziar();
    const arte = novaArte();
    const deu = await escolher("60", "Kael com arte", arte);
    const lido = await abrir();
    const linhas = lido.corpo.aparencias.filter((x) => x.numero === minha?.peca);
    conferir(deu.corpo?.mudou === true && linhas.length === 1 && linhas[0].nome === "Kael com arte" && linhas[0].arte === arte,
      `o jogador lê o nome e a arte da peça de jogador à vista (${deu.status}, ${linhas.length} linha)`);
    const chegou = await esperar(() => canalJ.canal.mensagens.some((m) => m.evento === "aparencia" && m.payload?.n === lido.corpo.nseq), 5000);
    conferir(chegou && lido.corpo.nseq === antes.corpo.nseq + 1, `e o canal avisa, com o nseq seguinte (${antes.corpo.nseq} para ${lido.corpo.nseq})`);
    esvaziar();
    // A peça 70, do Mestre, posta já escondida: a escolha se grava, e nada do que o jogador recebe muda.
    const { corpo } = JSON.parse(lerPasso(pastaFixtures, "30-por-escondida.json").texto);
    const posta = await funcao("mestre", { acao: "intencao", combate, id: crypto.randomUUID() }, JSON.stringify({ v: 2, tipo: "por_escondida", peca: 70, corpo }));
    conferir(Array.isArray(posta.corpo.eventos), `o Mestre põe uma peça já escondida (${posta.status} ${posta.corpo.recusa ?? ""})`);
    await new Promise((r) => setTimeout(r, 1500));
    const semNome = await abrir();
    conferir(JSON.stringify(semNome.corpo) === JSON.stringify(lido.corpo) && canalJ.canal.mensagens.length === 0,
      `e o jogador não lê nada de novo nem recebe mensagem (${canalJ.canal.mensagens.length})`);
    esvaziar();
    const oculta = await escolher("70", "SEGREDO da escondida", novaArte());
    await new Promise((r) => setTimeout(r, 1500));
    const comNome = await abrir();
    conferir(oculta.status === 200 && oculta.corpo.mudou === false && JSON.stringify(comNome.corpo) === JSON.stringify(semNome.corpo) && canalJ.canal.mensagens.length === 0,
      `o nome e a arte da peça fora da vista não mudam o que o jogador lê nem mandam mensagem (${oculta.status} ${JSON.stringify(oculta.corpo)})`);
    const doMestre = await rpc("mestre", "grid_aparencias_do_mestre", { p_combate: combate });
    conferir(doMestre.corpo.some((x) => x.peca === 70) && !recebido.join("\n").includes("SEGREDO"), "o Mestre lê essa escolha, e o texto não está em nada do que o jogador recebeu");
  }

  // ---- pôr a peça pela ficha, pela criatura ou improvisada (grid-peca-origem.sql)
  await provarPorPeca({
    conferir, funcao, rest, rpc, raiz: resolve(aqui, "../.."), mesa, combate, idDoMestre, fichas, anotar,
    eu: (await rpc("jogador", "grid_abrir_do_jogador", { p_combate: combate })).corpo.eu,
    outros: ["jogador", ...(T.admin ? ["admin"] : [])],
    receber: async () => {
      const { problemas } = await alcancar(jog, canalJ.canal, combate, (await rpc("jogador", "grid_visao_jogador", { p_combate: combate })).corpo.aseq);
      if (problemas.length) conferir(false, `o jogador acompanha a peça nova: ${problemas.join("; ")}`);
      return jog.vista;
    },
    visto: () => [...recebido, jog.vista].join("\n").replaceAll("\\", ""),
  });

  // ---- o balde das ilustrações (grid-balde.sql)
  {
    const escolher = (arte) => funcao("mestre", { acao: "aparencia", combate, peca: "70" }, JSON.stringify({ nome: { modo: "proprio", texto: "SEGREDO da escondida" }, arte }));
    sobra = await provarBalde(balde, { conferir, escolher, mesa, combate, combate2, idDoJogador, contas: ["jogador", ...(T.admin ? ["admin"] : [])] });
  }

  // ---- o pedido de "Outra coisa…" (grid-pedido.sql)
  if (!abertaAosJogadores) avisos.push("a mesa está fechada aos jogadores: o pedido de outra coisa não foi provado");
  else {
    const { eu } = (await rpc("jogador", "grid_abrir_do_jogador", { p_combate: combate })).corpo;
    const pecas = JSON.parse(jog.vista).pecas;
    await provarPedido({
      conferir, funcao, rpc, combate, eu, peca: 60,
      numero: pecas.find((p) => p.dono === eu && JSON.stringify(p.pos) === JSON.stringify(NA_PORTA_DO_CANTO))?.peca,
      alheio: pecas.find((p) => typeof p.dono !== "number")?.peca,
      outros: T.admin ? ["admin"] : [],
      canal: async () => {
        const chegaram = canalJ.canal.mensagens.map((m) => JSON.stringify(m.payload ?? null));
        const problemas = await aplicarDoCanal(jog, canalJ.canal, combate);
        if (problemas.length) conferir(false, `o jogador acompanha o pedido: ${problemas.join("; ")}`);
        return chegaram;
      },
    });
    const agora = (await rpc("jogador", "grid_visao_jogador", { p_combate: combate })).corpo;
    const { problemas } = await alcancar(jog, canalJ.canal, combate, agora.aseq);
    conferir(problemas.length === 0 && jog.hash === agora.hash_visao, `a ação confirmada chega ao grupo pelo lote, como as outras${problemas.length ? `: ${problemas.join("; ")}` : ""}`);
  }

  // ---- o fim do canal
  {
    const lotesDoMestre = canalM.canal.mensagens.filter((m) => m.evento === "lote");
    conferir(lotesDoMestre.every((m) => m.payload?.a !== 9999), "o lote forjado pelo jogador não chegou a quem ouve (ninguém envia no tópico, só o banco)");
    const distintos = new Set(lotesDoMestre.map((m) => m.payload?.a));
    conferir(distintos.size >= 5, `o Mestre, membro da mesa, também ouviu os lotes (${distintos.size} distintos)`);
    conferir(canalPub.canal.mensagens.length === 0, `o canal público de mesmo nome não recebeu nada (${canalPub.canal.mensagens.length} mensagens)`);
    // A maioria dos lotes tem de chegar pelo canal: só o primeiro pode vir pelo pulso.
    const pelaMensagem = lotesNovos - atrasados;
    conferir(lotesNovos >= 2 && atrasados <= 1 && pelaMensagem >= lotesNovos - 1,
      `os lotes chegaram pelo canal: ${pelaMensagem} de ${lotesNovos} (no máximo o primeiro pelo pulso)`);
    // A entrega: precisa ter medida, e a mediana fica na meta do plano (400 ms). O p95 acima da meta não reprova, mas fica marcado.
    conferir(entregas.length > 0, `a entrega do lote ao socket foi medida (${entregas.length} lotes)`);
    if (entregas.length) {
      const ord = [...entregas].sort((a, b) => a - b);
      const q = (p) => ord[Math.min(ord.length - 1, Math.floor(p * ord.length))];
      const mediana = q(0.5);
      const p95 = q(0.95);
      console.log(`entrega do lote ao socket do jogador, da chamada do Mestre ao socket (inclui a função): ${ord.length} lotes, mediana ${mediana.toFixed(0)} ms, p95 ${p95.toFixed(0)} ms, o maior ${ord.at(-1).toFixed(0)} ms (a meta do plano é 400 ms, para a mediana)`);
      conferir(mediana <= 400, `a mediana da entrega, ${mediana.toFixed(0)} ms, está na meta de 400 ms`);
      if (p95 > 400) avisos.push(`p95 da entrega acima da meta: ${p95.toFixed(0)} ms (a mediana é ${mediana.toFixed(0)} ms)`);
    }
    // O canário: nada do que o jogador e o administrador receberam (respostas, mensagens do canal, a vista que o jogador montou) tem o nome verdadeiro nem a anotação.
    recebido.push(jog.vista);
    for (const c of [canalM.canal, canalPub.canal]) for (const m of c.mensagens) recebido.push(JSON.stringify(m.payload ?? null));
    for (const c of canais) recebido.push(JSON.stringify(c.sistema));
    conferir(!recebido.join("\n").includes("CANARIO"), `o nome verdadeiro das peças 1 e 50 e a anotação não estão em nada do que o jogador e o administrador receberam (${recebido.length} respostas, mensagens e vistas conferidas)`);
  }
} catch (erro) {
  conferir(false, `a prova parou: ${erro?.stack ?? erro}`);
} finally {
  for (const c of canais) c.fechar();
  // ---- apaga as mesas de teste (o cascade leva o resto)
  /** Apaga a mesa e só diz "apagada" com o status 200 e exatamente uma linha devolvida; senão, o bloco ATENÇÃO. */
  async function apagarMesa(id, rotulo, combateDela) {
    let apagada = false;
    let detalhe = "";
    try {
      const d = await rest("mestre", `/mesas?id=eq.${id}`, { method: "DELETE" });
      apagada = d.status === 200 && Array.isArray(d.corpo) && d.corpo.length === 1;
      detalhe = `${d.status}${Array.isArray(d.corpo) ? `, ${d.corpo.length} linha(s)` : ""}`;
    } catch (e) {
      detalhe = String(e?.message ?? e);
    }
    conferir(apagada, `${rotulo} é apagada (${detalhe})`);
    if (apagada) {
      try {
        const resto = await rest("mestre", `/mesas?id=eq.${id}&select=id`);
        conferir(resto.status === 200 && resto.corpo.length === 0, `${rotulo} não existe mais`);
        const mapas = await rest("mestre", `/grid_mapa?mesa_id=eq.${id}&select=id`);
        conferir(mapas.status === 200 && mapas.corpo.length === 0, `o mapa de ${rotulo} foi junto`);
        if (combateDela) {
          const visao = await rpc("mestre", "grid_visao_atual", { p_combate: combateDela });
          const inexistente = await rpc("mestre", "grid_visao_atual", { p_combate: crypto.randomUUID() });
          conferir(
            visao.status !== 200 && JSON.stringify(visao.corpo) === JSON.stringify(inexistente.corpo),
            `o combate de ${rotulo} não existe mais: grid_visao_atual dá o mesmo erro do combate que nunca existiu (${visao.status})`,
          );
          const pecas = await rest("mestre", `/grid_peca?combate_id=eq.${combateDela}&select=peca`);
          conferir(pecas.status === 200 && pecas.corpo.length === 0, `as peças do combate de ${rotulo} foram junto`);
        }
      } catch (e) {
        conferir(false, `a conferência da exclusão de ${rotulo} parou: ${e?.message ?? e}`);
      }
      console.log(`${rotulo} apagada: ${id} (combate ${combateDela ?? "nenhum"}). Confira com a consulta de leitura do LEIA-ME que as tabelas grid_ não têm mais linha dela.`);
    } else {
      console.error(`\n!!! ATENÇÃO: ${rotulo} NÃO foi apagada (${detalhe}). Apague à mão (o cascade leva o resto):`);
      console.error(`!!!   mesa ${id}${combateDela ? `, combate ${combateDela}` : ""}`);
      console.error(`!!!   (o Mestre de teste a apaga em Minhas mesas, ou: DELETE /rest/v1/mesas?id=eq.${id} com o token do Mestre)`);
    }
  }
  // Os arquivos saem antes da mesa; um fica, para provar que o cascade não o leva e que quem enviou ainda o apaga.
  let restam = await limparBalde(balde, balde.tentados, sobra);
  await limparFichas({ conferir, rest, anotar, fichas, idDoMestre, mesa }).catch((e) => conferir(false, `a limpeza das fichas parou (${fichas.join(", ")}): ${e?.message ?? e}`));
  if (mesa2) await apagarMesa(mesa2, "a segunda mesa de teste", combate2);
  if (mesa) await apagarMesa(mesa, "a mesa de teste", combate);
  if (sobra) {
    try {
      const antes = await balde.listar("mestre", combate);
      conferir(antes.nomes?.length === 1 && sobra.endsWith(antes.nomes[0]), `a mesa apagada deixa a imagem, e quem enviou ainda a lista (${antes.status}, ${antes.nomes?.length})`);
    } catch (e) {
      conferir(false, `a lista das imagens que a mesa deixou parou: ${e?.message ?? e}`);
    }
  }
  restam = await limparBalde(balde, restam);
  conferir(restam.length === 0, `não sobra arquivo da prova no serviço (${balde.tentados.length} tentados, ${restam.length} restam)`);
  if (restam.length) {
    console.error("\n!!! ATENÇÃO: estes arquivos da prova podem estar no serviço. Apague à mão, no painel do Supabase (Storage):");
    for (const t of restam) console.error(`!!!   ${t.balde}/${t.nome}`);
  }
}

// ---- os tempos
relogio.desligar();
const por = (acao) => tempos.filter((t) => t.acao === acao).map((t) => t.ms).sort((a, b) => a - b);
const pct = (v, p) => (v.length ? v[Math.min(v.length - 1, Math.floor(p * v.length))] : NaN).toFixed(0);
const intencoes = por("intencao");
console.log(`tempos (ms, do navegador deste computador até a função e de volta): ${tempos.map((t) => `${t.acao} ${t.ms.toFixed(0)}`).join(", ")}`);
console.log(`intencao: ${intencoes.length} chamadas, mediana ${pct(intencoes, 0.5)}, p95 ${pct(intencoes, 0.95)}, primeira chamada (a frio) ${tempos[0] ? tempos[0].ms.toFixed(0) : "?"}; região da função: ${[...new Set(tempos.map((t) => t.regiao))].join(", ")}`);
const jogadas = por("jogada");
if (jogadas.length) console.log(`jogada: ${jogadas.length} chamadas, mediana ${pct(jogadas, 0.5)}, p95 ${pct(jogadas, 0.95)}`);
for (const linha of relatorio(relogio)) console.log(linha);
for (const a of avisos) console.log(`AVISO (não reprova; vai para o relatório): ${a}`);
console.log(falhas.length ? `\n${falhas.length} conferência(s) falharam` : "\ntodas as conferências passaram");
process.exit(falhas.length ? 1 : 0);
