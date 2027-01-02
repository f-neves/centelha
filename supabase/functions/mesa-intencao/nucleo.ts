// A lógica da função `mesa-intencao`, sem HTTP: o banco e o motor entram por
// parâmetro (assim os testes passam as fixtures da mesa por ela, e a mesma
// lógica roda no Edge do Supabase).
//
// O que ela faz com uma intenção do Mestre (ADR 0017, "O que o servidor recebe"):
//   1. carrega o combate (o banco responde nulo a quem não é o Mestre dele);
//   2. a repetição da rede (o mesmo identificador) volta com os eventos já
//      gravados, sem passar pelo motor;
//   3. corta os tamanhos antes de tocar no motor;
//   4. chama o motor (`intencao`; a `desfazer`, para as quatro intenções que se
//      respondem pelo histórico ([`VOLTAS`]), pelo base mais novo, descendo até o mais
//      antigo enquanto o motor responde `base_antiga`; `refazer` quando o instantâneo
//      gravado não serve);
//   5. projeta para os jogadores (`filtrar`, ADR 0018) sobre o estado novo, com a
//      vista que o banco guardou, e refaz o mapa deles se uma secreta pode ter sido
//      revelada; falha da projeção recusa tudo, sem gravar;
//   6. grava pelo `grid_anexar_com_mapa` (os eventos e a projeção, numa
//      transação); se outro passou na frente (`conflito`), recarrega (inclusive a
//      vista) e tenta de novo até o prazo;
//   7. junta à resposta os avisos: o `esbarrou` numa peça que o Mestre anotou.
//
// A intenção de um jogador tem caminho próprio, em `jogada.ts`, que usa daqui o
// que é igual para os dois: a insistência no conflito, os tetos do estado, o
// refazer e o que se grava.

import { deBase64 } from "./motor.ts";
import { chaoDaVista, ErroProjecao, mapaDosJogadores, mexeNoMapa, primeiraVista, projetar, vistaRefeita } from "./projecao.ts";
import { ErroBanco } from "./banco.ts";
import type { Aviso, Banco, Carga, Evento, Fichas, Gravacao, Motor, Resposta, RespostaMotor, ResultadoAnexo } from "./tipos.ts";

export interface Config {
  /** Fora da luta, grava um base quando o `seq` passa tantos do base mais novo. */
  baseACada: number;
  /** O prazo, em ms, para tentar de novo quando outro passou na frente. */
  prazoConflitoMs: number;
  /** Os tetos do LEIA-ME do `centelha-mesa-wasm`, em bytes. */
  tetoIntencao: number;
  /** A intenção de um jogador (`MAX_PLAYER_INTENT_BYTES` do motor). */
  tetoJogada: number;
  tetoInstantaneo: number;
  tetoMapa: number;
  tetoHistorico: number;
  maxEventosHistorico: number;
  /** O corpo da escolha de nome e arte. */
  tetoAparencia: number;
  /** O corpo da anotação (2.000 letras de até 4 bytes cabem). */
  tetoAnotacao: number;
  /** O pedido de pôr uma peça pela ficha ou pela criatura. */
  tetoPorPeca: number;
  /** O corpo de um pedido (300 letras de até 12 bytes, no JSON que escreve tudo em `\u`, cabem). */
  tetoPedido: number;
  /** O combate novo nasce escondendo dos jogadores o chão que o grupo não viu? Não muda nenhum que já existe. */
  chao: boolean;
  /** Combate novo pode nascer em mapa com objetos, e o Mestre pode pô-los em combate que não os tem? Não muda o que já os tem. */
  objetos: boolean;
  /** O Mestre derruba peças e elas se levantam? Sem ela, a que ficou caída ainda se levanta. */
  caido: boolean;
  /** O Mestre anota a Vida e as condições das peças, e elas entram com a Vida? Só vale com a `caido`. O combate que já as tem segue. */
  vida: boolean;
  /** Combate novo pode nascer em mapa com teto, e a peça pode entrar com a escalada? Só vale com a `vida`. O combate que já tem quem escale segue. */
  parede: boolean;
}

export const PADRAO: Config = {
  baseACada: 10_000,
  prazoConflitoMs: 300,
  tetoIntencao: 256 * 1024,
  tetoJogada: 8 * 1024,
  tetoInstantaneo: 4 * 1024 * 1024,
  tetoMapa: 4 * 1024 * 1024,
  tetoHistorico: 16 * 1024 * 1024,
  maxEventosHistorico: 100_000,
  tetoAparencia: 8 * 1024,
  tetoAnotacao: 8 * 1024,
  tetoPorPeca: 8 * 1024,
  tetoPedido: 8 * 1024,
  chao: false,
  objetos: false,
  caido: false,
  vida: false,
  parede: false,
};

/**
 * As chaves dos combates, do ambiente: só o valor `1` liga. A `MESA_VIDA` sem a `MESA_CAIDO` fica desligada, com um aviso no log, e a
 * `MESA_PAREDE` sem as duas também: quem está na parede cai derrubado ou desmaiado.
 */
export function lerChaves(ler: (nome: string) => string | undefined): Pick<Config, "chao" | "objetos" | "caido" | "vida" | "parede"> {
  const ligada = (nome: string) => ler(nome) === "1";
  const caido = ligada("MESA_CAIDO"), vida = ligada("MESA_VIDA");
  if (vida && !caido) console.warn("mesa-intencao: MESA_VIDA sem MESA_CAIDO: a Vida fica desligada");
  const parede = ligada("MESA_PAREDE");
  if (parede && !(vida && caido)) console.warn("mesa-intencao: MESA_PAREDE sem MESA_VIDA e MESA_CAIDO: a parede fica desligada");
  return { chao: ligada("MESA_CHAO"), objetos: ligada("MESA_OBJETOS"), caido, vida: vida && caido, parede: parede && vida && caido };
}

export interface Deps {
  motor: Motor;
  /** O módulo das fichas, que abre na primeira vez que alguém o pede. */
  fichas: () => Promise<Fichas>;
  banco: Banco;
  config: Config;
  agora: () => number;
  dormir: (ms: number) => Promise<void>;
  /** Um número em [0, 1). */
  acaso: () => number;
}

const codificar = new TextEncoder();

/** Quem é da mesa só o banco sabe: a peça de um jogador que não é dela volta como as recusas do motor. */
export const DONO_INVALIDO = { recusa: "dono_invalido", frase: "O dono da peça não é um jogador desta mesa." };
/** O banco grava até 1.100 eventos por intenção (`grid-eventos-teto.sql`). Repetir dá o mesmo: a frase diz ao Mestre o que mudar. */
export const EVENTOS_DEMAIS = {
  recusa: "eventos_demais",
  frase: "São acontecimentos demais para gravar de uma vez. Tire ou mova algumas das peças que estão juntas e tente de novo.",
};
/** Os objetos no mapa com a chave `MESA_OBJETOS` desligada. */
export const OBJETOS_DESLIGADOS = { recusa: "objetos_desligados", frase: "Os objetos no mapa ainda não estão ligados nesta mesa." };
/** A versão do mapa que traz os objetos, e a do instantâneo que guarda algum fora do lugar. */
const MAPA_COM_OBJETOS = 6;
const INSTANTANEO_COM_OBJETOS = 5;
/** O motor pula um BOM no começo do mapa, e o `JSON.parse` não. */
const lerMapa = (mapa: string): { version: number; objetos?: unknown[] } => JSON.parse(mapa.replace(/^\uFEFF/, ""));
/** O mapa da 7 pode não ter objeto nenhum: ela é a de quem tem teto. */
const comObjetos = (mapa: string) => {
  const { version, objetos } = lerMapa(mapa);
  return version === MAPA_COM_OBJETOS || (objetos?.length ?? 0) > 0;
};
/** A versão do instantâneo em base64: o byte depois de `CGB`. */
const versaoDe = (base64: string) => atob(base64.slice(0, 8)).charCodeAt(3);
const temObjeto = (eventos: Evento[] | undefined) => (eventos ?? []).some((e) => e.tipo === "objeto");
/**
 * A resposta põe o primeiro objeto do combate? A versão 6 é a de quem se levanta, a 7, a da Vida, e a 8, a de quem escala, com ou sem objeto: nelas, quem diz é o
 * evento, e se já havia algum, o histórico inteiro, que só se lê quando ia recusar. O Tick que volta da 6 para a 5 não põe nada.
 */
async function poeObjeto(
  deps: Deps,
  combate: string,
  antes: string,
  r: { eventos?: Evento[]; instantaneo: string },
): Promise<boolean> {
  const tinha = versaoDe(antes), tem = versaoDe(r.instantaneo);
  if (tem <= INSTANTANEO_COM_OBJETOS) return tem === INSTANTANEO_COM_OBJETOS && tinha < INSTANTANEO_COM_OBJETOS;
  if (tinha === INSTANTANEO_COM_OBJETOS || !temObjeto(r.eventos)) return false;
  return !temObjeto((await deps.banco.historico(combate, 0))?.eventos);
}

/** A parede e o teto (ADR 0024) com a chave `MESA_PAREDE` desligada. */
export const PAREDE_DESLIGADA = { recusa: "parede_desligada", frase: "Andar na parede e no teto ainda não está ligado nesta mesa." };
/** A versão do mapa que traz o teto, e a do instantâneo que guarda quem escala. */
const MAPA_COM_TETO = 7;
const INSTANTANEO_COM_ESCALADA = 8;

/** O combate aceita a peça com a escalada? Com a chave, sempre; sem ela, só o que já tem quem escale. */
export const aceitaEscalada = (config: Config, carga: Carga) => config.parede || versaoDe(carga.instantaneo) >= INSTANTANEO_COM_ESCALADA;

/** O pedido põe uma peça com a escalada? Olha-se só o pedido. O texto que não é JSON quem recusa é o motor. */
function pedeEscalada(texto: string): boolean {
  try {
    const i = JSON.parse(texto);
    return ["por", "por_escondida"].includes(i?.tipo) && i.corpo?.escalada !== undefined;
  } catch {
    return false;
  }
}

/** Cair e levantar-se com a chave `MESA_CAIDO` desligada. */
export const CAIDO_DESLIGADO = { recusa: "caido_desligado", frase: "Cair e se levantar ainda não estão ligados nesta mesa." };
/** Como a peça entra no `colocada` (`corpo`) e volta no `peca_devolvida` (`estado`, nulo se ela estava fora do mapa), só a Vida. */
interface ComVida {
  vida?: { maxima: number; nao_letal: number; letal: number; agravado: number };
  nao_desmaia?: boolean;
}
const comoFicou = (e: Evento) => (e.tipo === "colocada" ? e.corpo : e.tipo === "peca_devolvida" ? e.estado : null) as ComVida | null;
const desmaiada = (p: ComVida | null) =>
  !!p?.vida && !p.nao_desmaia && p.vida.maxima <= p.vida.nao_letal + p.vida.letal + p.vida.agravado;
/**
 * O evento derruba, levanta ou começa a levantar alguém? A `levantar` é o tipo da ação, na declaração. A Vida também derruba: o
 * `caiu`, o `de_pe` de quem deixou de desmaiar, e a peça que entra ou volta desmaiada.
 */
const mexeEmCaido = (e: Evento) =>
  /"tipo":"(caida|de_pe|levantar)"/.test(JSON.stringify(e)) ||
  (["vida", "nao_desmaia"].includes(e.tipo) && (e.caiu === true || Array.isArray(e.de_pe))) || desmaiada(comoFicou(e));
export const temCaido = (eventos: Evento[]) => eventos.some(mexeEmCaido);
/**
 * O evento deixa alguém (ou a `peca`) Caído por cair do alto sem achar lugar? Fica fora do `temCaido`: quem perde o apoio com a chave
 * desligada cai do mesmo jeito, e recusar o evento prenderia o Tick. Só conta para quem caiu poder se levantar.
 */
const caiuSemLugar = (e: Evento, peca?: unknown) =>
  e.tipo === "despencou" && Array.isArray(e.quedas) &&
  e.quedas.some((q: { peca?: unknown; caida?: unknown }) => q.caida === true && (peca === undefined || q.peca === peca));
/** O evento dá, muda ou tira a Vida de uma peça? */
const mexeNaVida = (e: Evento) => e.tipo === "vida" || comoFicou(e)?.vida !== undefined;

/** O pedido, se é de cair ou de se levantar. O texto que não é JSON quem recusa é o motor. */
function pedidoDeCaido(texto: string): { tipo: "cair" | "levantar"; peca: unknown } | null {
  try {
    const i = JSON.parse(texto);
    return ["cair", "levantar"].includes(i?.tipo) ? i : null;
  } catch {
    return null;
  }
}

/** Alguém já caiu, se levantou ou teve Vida neste combate? Lê o histórico inteiro. */
const jaTeveCaido = async (deps: Deps, combate: string) =>
  ((await deps.banco.historico(combate, 0))?.eventos ?? []).some((e) => mexeEmCaido(e) || mexeNaVida(e) || caiuSemLugar(e));

/**
 * O mesmo, só da peça do jogador (o papel e a chave da carga; `numero` é o da vista dele). Da peça de outro, a resposta contaria que
 * há no combate uma Vida ou uma queda que o grupo não vê. A da dele ele vê: a condição oculta fica fora da conta.
 */
async function jaTeveCaidoDoJogador(deps: Deps, combate: string, carga: Carga, numero: unknown): Promise<boolean> {
  const eventos = (await deps.banco.historico(combate, 0))?.eventos ?? [];
  if (typeof numero !== "number") return false;
  const { peca } = JSON.parse(deps.motor.peca_do_numero(carga.chave ?? "", "jogadores", numero));
  const dela = eventos.filter((e) => peca !== undefined && e.peca === peca);
  const posta = dela.findLast((e) => e.tipo === "colocada")?.corpo as { dono?: unknown } | undefined;
  const caiu = dela.some((e) => mexeEmCaido(e) || mexeNaVida(e)) || (peca !== undefined && eventos.some((e) => caiuSemLugar(e, peca)));
  return `jogador:${posta?.dono}` === carga.papel && caiu;
}

/**
 * Com a `MESA_CAIDO` desligada, `cair` se recusa sempre, e `levantar` só vale para a peça caída do combate em que alguém já caiu,
 * se levantou ou teve Vida, para não travar no meio; para o jogador (`jogador`, a carga dele), se foi a peça dele. Só com a peça
 * caída se lê o histórico.
 *
 * Olha-se antes do motor: a resposta dele, que depende do que está em volta da peça, contaria ao jogador o que o grupo não vê. O
 * `caida` também não pode depender disso, nem no tempo que leva; na dúvida, ele diz que sim.
 */
export async function caidoDesligado(
  deps: Deps,
  combate: string,
  texto: string,
  caida: (peca: unknown) => boolean,
  jogador?: Carga,
): Promise<boolean> {
  const pedido = deps.config.caido ? null : pedidoDeCaido(texto);
  if (pedido === null) return false;
  if (pedido.tipo === "cair" || !caida(pedido.peca)) return true;
  return !(await (jogador ? jaTeveCaidoDoJogador(deps, combate, jogador, pedido.peca) : jaTeveCaido(deps, combate)));
}

/** A Vida e as condições das peças (ADR 0021) com a chave `MESA_VIDA` desligada. */
export const VIDA_DESLIGADA = { recusa: "vida_desligada", frase: "A Vida e as condições das peças ainda não estão ligadas nesta mesa." };
/**
 * A versão do instantâneo que guarda alguma Vida, uma condição ou a Vida dos inimigos à vista. A 8, de quem escala, também as guarda, e só
 * começa com a `MESA_VIDA` ligada.
 */
const INSTANTANEO_COM_VIDA = 7;
const GESTOS_DA_VIDA = ["ferir", "curar", "ajustar_vida", "marcar", "desmarcar", "nao_desmaia", "mostrar_vida"];

/**
 * O combate aceita a Vida e as condições? Com a `MESA_VIDA` (e a `MESA_CAIDO`, sem a qual quem acorda não se levanta), sempre. Sem ela,
 * só o que já as tem, para a peça desmaiada não ficar presa: quem diz é a versão do instantâneo, sem ler o histórico.
 */
export const aceitaVida = (config: Config, carga: Carga) =>
  (config.vida && config.caido) || versaoDe(carga.instantaneo) >= INSTANTANEO_COM_VIDA;

/** O pedido fere, cura, marca, ou põe uma peça já com Vida? Olha-se só o pedido. O texto que não é JSON quem recusa é o motor. */
export function pedeVida(texto: string): boolean {
  try {
    const i = JSON.parse(texto);
    return GESTOS_DA_VIDA.includes(i?.tipo) || (["por", "por_escondida"].includes(i?.tipo) && i.corpo?.vida !== undefined);
  } catch {
    return false;
  }
}

/** A peça está caída? Quem diz ao Mestre é o motor, pela recusa de derrubá-la de novo. O instantâneo que ele não lê fica na dúvida. */
function caidaNoEstado(deps: Deps, carga: Carga, papel: string, peca: unknown): boolean {
  const r = lerMotor(
    deps.motor.intencao(deBase64(carga.instantaneo), carga.mapa, papel, JSON.stringify({ v: 2, tipo: "cair", peca })),
  );
  return "recusa" in r && ["ja_caida", "instantaneo_invalido"].includes(r.recusa);
}

/** Os eventos do refazer trazem de volta uma queda no combate que, com a chave desligada, não tem nenhuma? */
async function refazCaido(deps: Deps, combate: string, texto: string, eventos: Evento[] | undefined): Promise<boolean> {
  // o `levantar` que chegou até aqui já passou pelo `caidoDesligado`, e o gesto da Vida, pela `aceitaVida`
  if (deps.config.caido || pedidoDeCaido(texto) !== null || pedeVida(texto) || !temCaido(eventos ?? [])) return false;
  return !(await jaTeveCaido(deps, combate));
}

/** O banco recusou a gravação por ter eventos demais. */
export function passouDoTeto(e: unknown): boolean {
  return e instanceof ErroBanco && e.codigo === "22023" && e.message.endsWith("eventos_fora_da_faixa");
}

export function erro(status: number, codigo: string, frase?: string): Resposta {
  return { status, corpo: frase ? { erro: codigo, frase } : { erro: codigo } };
}

/** O tamanho em bytes que o base64 `texto` tem depois de decodificado, sem decodificar. */
function bytesDoBase64(texto: string): number {
  const preenchimento = texto.endsWith("==") ? 2 : texto.endsWith("=") ? 1 : 0;
  return Math.floor(texto.length / 4) * 3 - preenchimento;
}

function lerMotor(texto: string): RespostaMotor {
  return JSON.parse(texto);
}

/** Abre o combate no mapa, com o sistema `pgr` ou `simplificado`, já com a vista e o mapa dos jogadores. */
export async function novoCombate(
  deps: Deps,
  usuario: string,
  p: { mesa: string; mapa: string; sistema: string },
): Promise<Resposta> {
  if (p.sistema !== "pgr" && p.sistema !== "simplificado") {
    return erro(400, "sistema_invalido");
  }
  const texto = await deps.banco.mapaDoMestre(usuario, p.mesa, p.mapa);
  // Quem não é o Mestre da mesa e o mapa que não existe recebem o mesmo.
  if (texto === null) return erro(404, "mapa_inexistente");
  if (codificar.encode(texto).length > deps.config.tetoMapa) return erro(413, "mapa_grande");

  const resposta = lerMotor(deps.motor.novo_combate(texto, p.sistema));
  if ("recusa" in resposta) return { status: 200, corpo: resposta };
  if ("erro" in resposta) return erro(500, "motor");
  if (!deps.config.parede && lerMapa(texto).version >= MAPA_COM_TETO) return { status: 200, corpo: PAREDE_DESLIGADA };
  if (!deps.config.objetos && comObjetos(texto)) return { status: 200, corpo: OBJETOS_DESLIGADOS };
  let paraJogadores;
  try {
    paraJogadores = {
      ...primeiraVista(deps.motor, texto, resposta.instantaneo, deps.config.chao),
      mapaJogadores: mapaDosJogadores(deps.motor, texto, resposta.instantaneo, deps.config.chao),
    };
  } catch (e) {
    if (!(e instanceof ErroProjecao)) throw e;
    console.error(`mesa-intencao: projecao ${e.codigo}`);
    return erro(500, "projecao");
  }
  // O texto do motor pode ser um pouco maior que o do editor.
  if (codificar.encode(paraJogadores.mapaJogadores).length > deps.config.tetoMapa) return erro(413, "mapa_grande");
  const criado = await deps.banco.abrirCombate({
    usuario,
    mesa: p.mesa,
    mapa: p.mapa,
    sistema: p.sistema,
    instantaneo: resposta.instantaneo,
    hash: resposta.hash,
    ...paraJogadores,
  });
  return { status: 201, corpo: { combate: criado.id, seq: criado.seq, hash: criado.hash } };
}

const MODOS_NOME = ["oculto", "bestiario", "proprio"] as const;
const MODOS_ARTE = ["oculta", "bestiario", "outra"] as const;
// A arte do bestiário: a imagem antiga (`bestiario/<nome>.webp`), que as linhas já gravadas seguem usando, e a da
// galeria (`bestiario-galeria/<id>_<NN>.webp`, e a miniatura, com `_mini`). O `id` é o da criatura.
const REF_BESTIARIO =
  /^(?:bestiario\/[a-z0-9][a-z0-9_-]{0,100}|bestiario-galeria\/[a-z0-9][a-z0-9-]{0,79}_[0-9]{2}(?:_mini)?)\.webp$/;
const UUID_MIN = "[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}";

interface Escolha {
  nomeModo: string;
  nomeTexto: string | null;
  arteModo: string;
  arteRef: string | null;
}

/**
 * Lê a escolha do Mestre `{"nome":{"modo","texto"},"arte":{"modo","ref"}}`. Devolve a escolha, ou a frase do que
 * está errado. O servidor não conhece o bestiário: o texto e a referência vêm resolvidos pela tela do Mestre.
 */
export function lerEscolha(corpo: string, combate: string): Escolha | string {
  let j: any;
  try {
    j = JSON.parse(corpo);
  } catch {
    return "o corpo não é JSON";
  }
  const objeto = (v: unknown) => typeof v === "object" && v !== null && !Array.isArray(v);
  const so = (o: Record<string, unknown>, ...chaves: string[]) => Object.keys(o).every((k) => chaves.includes(k));
  if (!objeto(j) || !so(j, "nome", "arte") || !objeto(j.nome) || !objeto(j.arte)) {
    return "esperava {nome:{modo,texto}, arte:{modo,ref}}";
  }
  if (!so(j.nome, "modo", "texto") || !so(j.arte, "modo", "ref")) return "campo desconhecido";
  const nomeModo = j.nome.modo;
  const arteModo = j.arte.modo;
  if (!MODOS_NOME.includes(nomeModo)) return "modo do nome desconhecido";
  if (!MODOS_ARTE.includes(arteModo)) return "modo da arte desconhecido";

  let nomeTexto: string | null = null;
  if (nomeModo === "oculto") {
    if (j.nome.texto !== undefined && j.nome.texto !== null) return "nome oculto não leva texto";
  } else {
    const t = j.nome.texto;
    if (typeof t !== "string") return "falta o texto do nome";
    const letras = Array.from(t).length;
    if (letras < 1 || letras > 80) return "o nome tem de ter de 1 a 80 letras";
    // deno-lint-ignore no-control-regex
    if (/[\u0000-\u001f\u007f-\u009f]/.test(t)) return "o nome não leva caractere de controle";
    nomeTexto = t;
  }

  let arteRef: string | null = null;
  if (arteModo === "oculta") {
    if (j.arte.ref !== undefined && j.arte.ref !== null) return "arte oculta não leva referência";
  } else {
    const r = j.arte.ref;
    if (typeof r !== "string") return "falta a referência da arte";
    if (arteModo === "bestiario") {
      // O endereço do bestiário traz o nome da criatura, nas duas pastas: só vale junto com o nome do bestiário.
      if (nomeModo !== "bestiario") return "a arte do bestiário entrega o nome: use o nome do bestiário, ou copie a imagem (arte outra)";
      if (!REF_BESTIARIO.test(r)) return "referência do bestiário torta";
    } else if (!new RegExp(`^${combate}/${UUID_MIN}\\.webp$`).test(r)) {
      // Só webp: a tela converte a imagem do Mestre antes de enviar, e um formato só deixa o teste e o balde simples.
      return "a outra imagem fica em <combate>/<uuid>.webp";
    }
    arteRef = r;
  }
  return { nomeModo, nomeTexto, arteModo, arteRef };
}

/** O Mestre escolhe o nome e a arte que os jogadores veem de uma peça (ADR 0018, item 10). */
export async function aparencia(
  deps: Deps,
  usuario: string,
  p: { combate: string; peca: number; corpo: string },
): Promise<Resposta> {
  const escolha = lerEscolha(p.corpo, p.combate);
  if (typeof escolha === "string") return erro(400, "aparencia_invalida", escolha);
  // O Mestre do combate: quem não é, e o combate que não existe, recebem o mesmo.
  const chave = await deps.banco.chaveDoMestre(p.combate, usuario);
  if (chave === null) return erro(404, "combate_inexistente");
  const numero = JSON.parse(deps.motor.numero(chave, "jogadores", p.peca));
  if (typeof numero.numero !== "number") {
    console.error(`mesa-intencao: numero ${String(numero.erro)}`);
    return erro(500, "motor");
  }
  const r = await deps.banco.definirAparencia({
    combate: p.combate,
    usuario,
    peca: p.peca,
    numero: numero.numero,
    nomeModo: escolha.nomeModo,
    nomeTexto: escolha.nomeTexto,
    arteModo: escolha.arteModo,
    arteRef: escolha.arteRef,
  });
  return { status: 200, corpo: { ok: true, mudou: r.mudou } };
}

/** Lê a anotação: o texto, `null` se é para apagar (vazia ou só espaço), ou a frase do que está errado. */
export function lerAnotacao(corpo: string): { texto: string | null } | string {
  if (corpo.trim() === "") return { texto: null };
  if (Array.from(corpo).length > 2000) return "a anotação tem de ter até 2.000 letras";
  // Quebra de linha e tabulação valem.
  // deno-lint-ignore no-control-regex
  if (/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/.test(corpo)) return "a anotação não leva caractere de controle";
  return { texto: corpo };
}

/**
 * O Mestre anota uma peça (o que ele quer lembrar se um jogador esbarrar nela). Não passa pelo motor, não gera
 * evento e não manda mensagem: nunca chega a um jogador.
 */
export async function anotacao(
  deps: Deps,
  usuario: string,
  p: { combate: string; peca: number; corpo: string },
): Promise<Resposta> {
  const lida = lerAnotacao(p.corpo);
  if (typeof lida === "string") return erro(400, "anotacao_invalida", lida);
  // Quem não é o Mestre e o combate que não existe viram o mesmo 404 (o banco confere, sob a trava).
  await deps.banco.definirAnotacao({ combate: p.combate, usuario, peca: p.peca, texto: lida.texto });
  return { status: 200, corpo: { ok: true } };
}

/**
 * A resposta de uma intenção gravada, com os `avisos` quando algum `esbarrou` foi numa peça que o Mestre anotou.
 * Só ao Mestre, pelo papel que o BANCO deu (a função do banco confere de novo). A intenção já está gravada: se a
 * leitura dos avisos falha, a resposta sai com `avisos: null`, e nunca como erro (a tela acharia que não entrou).
 */
async function responderEventos(
  deps: Deps,
  combate: string,
  usuario: string,
  papel: string,
  corpo: { eventos: Evento[]; hash: string; seq: number },
): Promise<Resposta> {
  const batidas = corpo.eventos.filter((e) =>
    e.tipo === "esbarrou" && typeof (e.em as { peca?: unknown } | undefined)?.peca === "number"
  ).map((e) => e.seq);
  if (papel !== "mestre" || batidas.length === 0) return { status: 200, corpo };
  let avisos: Aviso[] | null;
  try {
    avisos = await deps.banco.avisos(combate, usuario, Math.min(...batidas), Math.max(...batidas));
  } catch (e) {
    console.error(`mesa-intencao: avisos ${e instanceof ErroBanco ? e.codigo : "resposta_torta"}`);
    avisos = null;
  }
  return { status: 200, corpo: avisos === null || avisos.length > 0 ? { ...corpo, avisos } : corpo };
}

/** O pedido de fechar o Tick que a tela mostrava, com a mesa já noutro. Nada se grava. */
export const TICK_JA_FECHADO = { recusa: "tick_ja_fechado", frase: "Outra tela já fechou este Tick." };
/** O mesmo, com a mesa num Tick anterior ao da tela. */
export const TICK_DESFEITO = { recusa: "tick_ja_fechado", frase: "Outra tela voltou a um Tick anterior." };
/** O que recusa o fechamento de um Tick que não é o `tick` da tela. Sem ele (a página antiga), nada. */
function outroTick(tick: number | undefined, eventos: Evento[] | undefined): typeof TICK_JA_FECHADO | null {
  const fecha = (eventos ?? []).find((e) => e.tipo === "tick")?.tick;
  if (tick === undefined || typeof fecha !== "number" || fecha === tick) return null;
  return fecha > tick ? TICK_JA_FECHADO : TICK_DESFEITO;
}

/**
 * A intenção (o texto JSON, byte a byte como chegou) de quem pede no combate. `tick`: o que a tela mostrava, no pedido de
 * fechá-lo.
 */
export async function intencao(
  deps: Deps,
  usuario: string,
  p: { combate: string; id: string; texto: string; tick?: number },
  /** Só os testes passam outro papel; a função usa o que o banco devolve (`mestre`). */
  papelForcado?: string,
): Promise<Resposta> {
  return await insistir(deps, () => tentar(deps, usuario, p, papelForcado));
}

/** Repete a tentativa enquanto outro passa na frente (`conflito`), até o prazo. */
export async function insistir(
  deps: Deps,
  tentativa: (vez: number) => Promise<Resposta | "conflito">,
): Promise<Resposta> {
  const inicio = deps.agora();
  for (let vez = 0;; vez++) {
    const r = await tentativa(vez);
    if (r !== "conflito") return r;
    if (deps.agora() - inicio >= deps.config.prazoConflitoMs) return erro(409, "fila_ocupada");
    await deps.dormir(5 + Math.floor(deps.acaso() * 35));
  }
}

/** O estado que passa dos tetos do motor: o código, ou nulo se cabe. */
export function estadoDemais(carga: Carga, config: Config): "estado_grande" | "mapa_grande" | null {
  if (bytesDoBase64(carga.instantaneo) > config.tetoInstantaneo) return "estado_grande";
  if (codificar.encode(carga.mapa).length > config.tetoMapa) return "mapa_grande";
  return null;
}

/**
 * O que uma resposta aceita do motor grava: os eventos, o estado novo e o que os jogadores veem depois disto. Uma
 * falha aqui (o código, em texto) recusa a intenção inteira, sem gravar: a vista guardada é sempre a do `seq` do
 * combate, e a vista anterior da próxima intenção está certa.
 */
export function prepararGravacao(
  deps: Deps,
  carga: Carga,
  resposta: { eventos?: Evento[]; hash: string; instantaneo: string },
): Gravacao | "motor_sem_eventos" | "projecao" {
  const eventos = resposta.eventos ?? [];
  if (eventos.length === 0) return "motor_sem_eventos";
  let projecao;
  let mapaJogadores: string | null = null;
  try {
    projecao = projetar(deps.motor, carga, carga.mapa, resposta.instantaneo, eventos);
    // Quem manda é a vista guardada, e não a chave do ambiente. A que se perdeu recomeça escondendo o chão, e o mapa
    // que já foi com ele troca na mesma gravação.
    const chao = chaoDaVista(carga.vista);
    if (!carga.tem_mapa || chao === "perdida" || mexeNoMapa(eventos)) {
      mapaJogadores = mapaDosJogadores(deps.motor, carga.mapa, resposta.instantaneo, chao !== "sem");
    }
  } catch (e) {
    if (!(e instanceof ErroProjecao)) throw e;
    console.error(`mesa-intencao: projecao ${e.codigo}`);
    return "projecao";
  }
  const seqNovo = carga.seq + eventos.length;
  return {
    esperado: carga.seq,
    eventos,
    instantaneo: resposta.instantaneo,
    hash: resposta.hash,
    base: eventos.some((e) => e.tipo === "tick") || seqNovo - (carga.base ?? 0) >= deps.config.baseACada,
    lote: projecao.lote,
    vista: projecao.vista,
    hashVisao: projecao.hashVisao,
    mapaJogadores,
  };
}

async function tentar(
  deps: Deps,
  usuario: string,
  p: { combate: string; id: string; texto: string; tick?: number },
  papelForcado?: string,
): Promise<Resposta | "conflito"> {
  const { banco } = deps;
  const carga = await banco.carregar(p.combate, usuario, p.id);
  if (carga === null) return erro(404, "combate_inexistente");
  if (carga.repetida) {
    const { eventos, hash, seq_ate } = carga.repetida;
    return await responderEventos(deps, p.combate, usuario, carga.papel, { eventos, hash, seq: seq_ate });
  }
  const papel = papelForcado ?? carga.papel;

  const demais = estadoDemais(carga, deps.config);
  if (demais !== null) return erro(413, demais);
  if (await caidoDesligado(deps, p.combate, p.texto, (peca) => caidaNoEstado(deps, carga, papel, peca))) {
    return { status: 200, corpo: CAIDO_DESLIGADO };
  }
  if (pedeVida(p.texto) && !aceitaVida(deps.config, carga)) return { status: 200, corpo: VIDA_DESLIGADA };
  if (pedeEscalada(p.texto) && !aceitaEscalada(deps.config, carga)) return { status: 200, corpo: PAREDE_DESLIGADA };

  let resposta: RespostaMotor;
  const volta = tipoDaVolta(p.texto);
  if (volta !== null) {
    const r = await peloHistorico(deps, p.combate, carga, papel, p.texto, volta);
    if (r === "conflito") return r;
    if ("status" in r) return r;
    resposta = r.resposta;
  } else {
    const r = await pedirAoMotor(deps, p.combate, carga, papel, p.texto);
    if ("status" in r) return r;
    resposta = r;
  }

  if ("erro" in resposta) return erro(500, "motor");
  if ("recusa" in resposta) return { status: 200, corpo: resposta };
  // A cada volta do conflito, pelo combate de agora: é aí que dois pedidos juntos fechariam dois Ticks.
  const outro = outroTick(p.tick, resposta.eventos);
  if (outro !== null) return { status: 200, corpo: outro };
  // Olha o que ia ser gravado, e não a intenção: vale para o pôr e para o refazer. O combate que já tem objeto segue.
  if (!deps.config.objetos && !comObjetos(carga.mapa) && await poeObjeto(deps, p.combate, carga.instantaneo, resposta)) {
    return { status: 200, corpo: OBJETOS_DESLIGADOS };
  }
  if (await refazCaido(deps, p.combate, p.texto, resposta.eventos)) return { status: 200, corpo: CAIDO_DESLIGADO };
  const gravacao = prepararGravacao(deps, carga, resposta);
  if (typeof gravacao === "string") return erro(500, gravacao);
  const { eventos } = gravacao;
  let anexo: ResultadoAnexo;
  try {
    anexo = await banco.anexar({ ...gravacao, combate: p.combate, autor: usuario, intencao: p.id });
  } catch (e) {
    if (e instanceof ErroBanco && e.codigo === "23503" && e.message.endsWith("dono_invalido")) {
      return { status: 200, corpo: DONO_INVALIDO };
    }
    if (passouDoTeto(e)) return { status: 200, corpo: EVENTOS_DEMAIS };
    throw e;
  }
  if (!anexo.ok) return "conflito";
  if (anexo.repetida) {
    return await responderEventos(deps, p.combate, usuario, carga.papel, {
      eventos: anexo.eventos ?? [],
      hash: anexo.hash,
      seq: anexo.seq_ate,
    });
  }
  return await responderEventos(deps, p.combate, usuario, carga.papel, { eventos, hash: resposta.hash, seq: anexo.seq });
}

/**
 * A intenção do Mestre pelo motor. Se o instantâneo gravado não serve (versão que a leitura recusa, ou torto), o
 * estado se refaz pelos eventos desde o base (ADR 0017, item 1).
 */
export async function pedirAoMotor(
  deps: Deps,
  combate: string,
  carga: Carga,
  papel: string,
  texto: string,
): Promise<RespostaMotor | Resposta> {
  const pedir = (instantaneo: string) => {
    const { chave, mapa, vista } = carga;
    const estado = deBase64(instantaneo);
    // sem a chave, a projeção recusa depois
    if (chave === null) return lerMotor(deps.motor.intencao(estado, mapa, papel, texto));
    // o chão que o grupo já viu diz por onde a peça dele persegue (ADR 0025)
    const com = (v: string) => lerMotor(deps.motor.intencao_vista(estado, mapa, papel, texto, chave, v));
    const r = com(vista ?? "");
    return "recusa" in r && r.recusa === "vista_invalida" ? com(vistaRefeita(vista)) : r;
  };
  const resposta = pedir(carga.instantaneo);
  if (!("recusa" in resposta) || resposta.recusa !== "instantaneo_invalido") return resposta;
  const refeito = await refazer(deps, combate, carga);
  return "status" in refeito ? refeito : pedir(refeito.instantaneo);
}

/**
 * As intenções que o motor responde pelo histórico, e o que cada uma faz: o `desfazer` de todos e o `restaurar`, que
 * refaz o último desfeito, e os dois de uma peça só.
 */
export const VOLTAS = {
  desfazer: "desfazer",
  restaurar: "refazer",
  desfazer_peca: "desfazer",
  refazer_peca: "refazer",
} as const;
type Volta = keyof typeof VOLTAS;

/** Qual delas o texto é, ou nulo. (A leitura de verdade, estrita, é do motor.) */
function tipoDaVolta(texto: string): Volta | null {
  try {
    const j = JSON.parse(texto);
    const tipo = typeof j === "object" && j !== null ? j.tipo : null;
    return typeof tipo === "string" && Object.hasOwn(VOLTAS, tipo) ? tipo as Volta : null;
  } catch {
    return null;
  }
}

/**
 * O desfazer e o refazer, de todos ou de uma peça só, partem do base mais novo e descem até o mais antigo: o motor
 * responde `base_antiga` quando o evento que ele procura está no base ou antes.
 *
 * O histórico se lê depois da carga. Se ele já passa do `seq` dela, outro gravou no meio, e pode ter sido este mesmo
 * pedido, mandado duas vezes: é `conflito`, e a carga seguinte acha a repetida em vez de recusar o que já entrou.
 */
async function peloHistorico(
  deps: Deps,
  combate: string,
  carga: Carga,
  papel: string,
  texto: string,
  volta: Volta,
): Promise<{ resposta: RespostaMotor } | Resposta | "conflito"> {
  const { banco, motor, config } = deps;
  let base: number | null = null; // o mais novo
  let ultima: RespostaMotor | null = null;
  for (;;) {
    const h = await banco.historico(combate, base);
    if (h === null) {
      // Sem base nenhum (não deveria: o base 0 nunca se apaga).
      return ultima && "recusa" in ultima ? { status: 200, corpo: ultima } : erro(500, "sem_base");
    }
    if (Math.max(h.base.seq, h.eventos.at(-1)?.seq ?? 0) > carga.seq) return "conflito";
    const lista = listaDeEventos(h.eventos);
    if (h.eventos.length > config.maxEventosHistorico || codificar.encode(lista).length > config.tetoHistorico) {
      return {
        status: 200,
        corpo: {
          recusa: "historico_longo",
          frase: `A lista dos eventos desde o último ponto de volta ficou grande demais para ${VOLTAS[volta]}.`,
        },
      };
    }
    const resposta = lerMotor(
      motor.desfazer(deBase64(h.base.instantaneo), carga.mapa, papel, lista, texto),
    );
    if (!("recusa" in resposta) || resposta.recusa !== "base_antiga") return { resposta };
    ultima = resposta;
    // O próximo base, mais velho que este.
    const proximo = h.bases.find((s) => s < h.base.seq);
    if (proximo === undefined) return { status: 200, corpo: resposta };
    base = proximo;
  }
}

/** O estado refeito pelos eventos desde o base mais novo. */
export async function refazer(
  deps: Deps,
  combate: string,
  carga: Carga,
): Promise<{ instantaneo: string; hash: string } | Resposta> {
  const { banco, motor, config } = deps;
  const h = await banco.historico(combate, null);
  if (h === null) return erro(500, "sem_base");
  const lista = listaDeEventos(h.eventos);
  if (h.eventos.length > config.maxEventosHistorico || codificar.encode(lista).length > config.tetoHistorico) {
    return erro(500, "historico_grande");
  }
  const r = lerMotor(motor.refazer(deBase64(h.base.instantaneo), carga.mapa, lista));
  if (!("instantaneo" in r)) return erro(500, "estado_irrecuperavel");
  return r;
}

/** `[e1,e2,...]` em JSON compacto, para o `refazer` e o `desfazer` do motor. */
function listaDeEventos(eventos: Evento[]): string {
  return "[" + eventos.map((e) => JSON.stringify(e)).join(",") + "]";
}
