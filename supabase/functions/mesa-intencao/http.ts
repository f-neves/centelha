// A casca HTTP da função `mesa-intencao`: método, CORS, tamanho do corpo, o
// JWT e a escolha da chamada. Quem fala com o banco e com o motor é o núcleo.
//
// A chamada vai na URL e o corpo é o texto da intenção, byte a byte:
//   POST ?acao=intencao&combate=<uuid>&id=<uuid>      corpo: a intenção JSON
//   POST ?acao=jogada&combate=<uuid>&id=<uuid>        corpo: a intenção de um jogador (só com a mesa aberta a eles)
//   POST ?acao=pedir&combate=<uuid>&id=<uuid>         corpo: {"peca","ponto":[x,y],"texto"} (`pedido.ts`; idem)
//   POST ?acao=confirmar&combate=<uuid>&id=<uuid>&proposta=<número>   (idem)
//   POST ?acao=novo_combate&mesa=<uuid>&mapa=<uuid>&sistema=pgr|simplificado
//   POST ?acao=por_peca&combate=<uuid>&id=<uuid>      corpo: {"peca","nome","pos",...,"origem":{...}} (`por_peca.ts`)
//   POST ?acao=aparencia&combate=<uuid>&peca=<número>  corpo: {"nome":{...},"arte":{...}}
//   POST ?acao=anotacao&combate=<uuid>&peca=<número>   corpo: o texto (vazio apaga)
// (o corpo fica fora do JSON da chamada para o motor ler o texto exato: a
// leitura estrita recusa o que o `JSON.parse` do JavaScript aceitaria.)

import { ErroBanco } from "./banco.ts";
import { jogada } from "./jogada.ts";
import { anotacao, aparencia, type Deps, intencao, novoCombate } from "./nucleo.ts";
import { confirmar, pedir } from "./pedido.ts";
import { porPeca } from "./por_peca.ts";
import type { Resposta } from "./tipos.ts";
import type { Verificador } from "./jwt.ts";

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

export interface DepsHttp {
  nucleo: Deps;
  verificar: Verificador;
  /** As origens do navegador que podem chamar (o site e o instalável). Vazio: nenhuma. */
  origens: string[];
  /** A mesa está aberta aos jogadores? Sem isto, `jogada`, `pedir` e `confirmar` são ações desconhecidas. */
  jogador: boolean;
  /** Depois de um combate novo, com a resposta pronta: a varredura das imagens órfãs. Sem isto, nada se varre. */
  depoisDoCombateNovo?: () => void;
}

export function criarHandler(deps: DepsHttp): (req: Request) => Promise<Response> {
  return async (req) => {
    const cors = cabecalhosCors(req, deps.origens);
    const responder = (r: Resposta) =>
      new Response(JSON.stringify(r.corpo), {
        status: r.status,
        headers: { ...cors, "content-type": "application/json" },
      });

    if (req.method === "OPTIONS") return new Response(null, { status: 204, headers: cors });
    if (req.method !== "POST") return responder(erro(405, "metodo"));

    const url = new URL(req.url);
    const acao = url.searchParams.get("acao");
    if (deps.jogador && (acao === "jogada" || acao === "pedir" || acao === "confirmar")) {
      return responder(await responderJogador(deps, req, url, acao));
    }

    const usuario = await quemPede(deps, req);
    if (typeof usuario !== "string") return responder(usuario);

    try {
      if (acao === "novo_combate") {
        const mesa = url.searchParams.get("mesa") ?? "";
        const mapa = url.searchParams.get("mapa") ?? "";
        const sistema = url.searchParams.get("sistema") ?? "";
        if (!UUID.test(mesa) || !UUID.test(mapa)) return responder(erro(400, "pedido_invalido"));
        const r = await novoCombate(deps.nucleo, usuario, { mesa, mapa, sistema });
        if (r.status === 201) deps.depoisDoCombateNovo?.();
        return responder(r);
      }
      if (acao === "intencao") {
        const combate = url.searchParams.get("combate") ?? "";
        const id = url.searchParams.get("id") ?? "";
        if (!UUID.test(combate) || !UUID.test(id)) return responder(erro(400, "pedido_invalido"));
        const tick = url.searchParams.get("tick");
        if (tick !== null && !/^(0|[1-9][0-9]{0,9})$/.test(tick)) return responder(erro(400, "pedido_invalido"));
        const texto = await lerCorpo(req, deps.nucleo.config.tetoIntencao);
        if (texto === "demais") return responder(erro(413, "intencao_grande"));
        if (texto === "utf8") return responder(erro(400, "utf8_invalido"));
        return responder(await intencao(deps.nucleo, usuario, { combate, id, texto, tick: tick === null ? undefined : Number(tick) }));
      }
      if (acao === "por_peca") {
        const combate = url.searchParams.get("combate") ?? "";
        const id = url.searchParams.get("id") ?? "";
        if (!UUID.test(combate) || !UUID.test(id)) return responder(erro(400, "pedido_invalido"));
        const corpo = await lerCorpo(req, deps.nucleo.config.tetoPorPeca);
        if (corpo === "demais") return responder(erro(413, "por_peca_grande"));
        if (corpo === "utf8") return responder(erro(400, "utf8_invalido"));
        return responder(await porPeca(deps.nucleo, usuario, { combate, id, corpo }));
      }
      if (acao === "aparencia" || acao === "anotacao") {
        const combate = url.searchParams.get("combate") ?? "";
        const pecaTexto = url.searchParams.get("peca") ?? "";
        const peca = Number(pecaTexto);
        if (!UUID.test(combate) || !/^(0|[1-9][0-9]{0,9})$/.test(pecaTexto) || peca > 4294967295) {
          return responder(erro(400, "pedido_invalido"));
        }
        const daAnotacao = acao === "anotacao";
        const { tetoAnotacao, tetoAparencia } = deps.nucleo.config;
        const texto = await lerCorpo(req, daAnotacao ? tetoAnotacao : tetoAparencia);
        if (texto === "demais") return responder(erro(413, `${acao}_grande`));
        if (texto === "utf8") return responder(erro(400, "utf8_invalido"));
        if (daAnotacao) return responder(await anotacao(deps.nucleo, usuario, { combate, peca, corpo: texto }));
        return responder(await aparencia(deps.nucleo, usuario, { combate, peca, corpo: texto }));
      }
      return responder(erro(400, "acao_desconhecida"));
    } catch (e) {
      return responder(erroDeFalha(e));
    }
  };
}

/** A conta do JWT, ou o 401. */
async function quemPede(deps: DepsHttp, req: Request): Promise<string | Resposta> {
  const autorizacao = req.headers.get("authorization") ?? "";
  const token = autorizacao.toLowerCase().startsWith("bearer ") ? autorizacao.slice(7).trim() : "";
  if (token === "") return erro(401, "sem_jwt");
  return await deps.verificar(token) ?? erro(401, "jwt_invalido");
}

/**
 * O que é só de um jogador: a intenção, o pedido e a confirmação dele. O tamanho se corta antes do token e do
 * banco. A chamada só diz o combate, o identificador e o que ele quer: o papel e o N são do banco. Toda falha do
 * servidor sai como `erro_do_servidor`, com o motivo só no log: o tamanho do estado ou do mapa já diria algo do
 * que está escondido.
 */
async function responderJogador(
  deps: DepsHttp,
  req: Request,
  url: URL,
  acao: "jogada" | "pedir" | "confirmar",
): Promise<Resposta> {
  try {
    const { tetoJogada, tetoPedido } = deps.nucleo.config;
    const texto = acao === "confirmar" ? "" : await lerCorpo(req, acao === "pedir" ? tetoPedido : tetoJogada);
    if (texto === "demais") return erro(413, acao === "pedir" ? "pedido_grande" : "intencao_grande");
    const usuario = await quemPede(deps, req);
    if (typeof usuario !== "string") return usuario;
    const combate = url.searchParams.get("combate") ?? "";
    const id = url.searchParams.get("id") ?? "";
    if (!UUID.test(combate) || !UUID.test(id)) return erro(400, "pedido_invalido");
    if (texto === "utf8") return erro(400, "utf8_invalido");
    if (acao === "pedir") return await pedir(deps.nucleo, usuario, { combate, id, corpo: texto });
    if (acao === "confirmar") {
      const proposta = url.searchParams.get("proposta") ?? "";
      if (!/^[1-9][0-9]{0,8}$/.test(proposta)) return erro(400, "pedido_invalido");
      return await confirmar(deps.nucleo, usuario, { combate, id, proposta: Number(proposta) });
    }
    return await jogada(deps.nucleo, usuario, { combate, id, texto });
  } catch (e) {
    const r = erroDeFalha(e);
    return r.status === 404 || r.status === 409 ? r : erro(500, "erro_do_servidor");
  }
}

function erro(status: number, codigo: string): Resposta {
  return { status, corpo: { erro: codigo } };
}

/** Falha do banco ou do motor: o que o chamador pode saber, sem vazar o resto. */
function erroDeFalha(e: unknown): Resposta {
  if (e instanceof ErroBanco) {
    console.error(`mesa-intencao: banco ${e.codigo}: ${e.message}`);
    if (e.codigo === "P0002") return erro(404, "combate_inexistente");
    if (e.codigo === "42501") return erro(404, "combate_inexistente");
    if (e.codigo === "PT409") return erro(409, "combate_encerrado");
    if (e.codigo === "54000") {
      return erro(413, ["anotacoes_demais", "combates_demais"].find((c) => e.message.includes(c)) ?? "aparencias_demais");
    }
    if (e.codigo === "rede") return erro(503, "banco_indisponivel");
    return erro(500, "erro_interno");
  }
  console.error(`mesa-intencao: ${(e as Error)?.stack ?? e}`);
  return erro(500, "erro_interno");
}

/**
 * O corpo como texto UTF-8, sem tirar o BOM (a leitura estrita do motor o
 * recusa), lido até `teto` bytes: passou disso, `demais`; bytes que não são
 * UTF-8, `utf8`. O que passa do teto é lido e jogado fora até quatro vezes o
 * teto, para o cliente receber a resposta (e não uma conexão cortada no meio
 * do envio); acima disso a conexão é cortada.
 */
async function lerCorpo(req: Request, teto: number): Promise<string | "demais" | "utf8"> {
  const folga = teto * 4;
  const declarado = Number(req.headers.get("content-length") ?? "0");
  if (Number.isFinite(declarado) && declarado > folga) {
    await req.body?.cancel();
    return "demais";
  }
  const partes: Uint8Array[] = [];
  let total = 0;
  let demais = false;
  if (req.body) {
    const leitor = req.body.getReader();
    for (;;) {
      const { done, value } = await leitor.read();
      if (done) break;
      total += value.length;
      if (total > folga) {
        await leitor.cancel();
        return "demais";
      }
      if (total > teto) demais = true;
      if (!demais) partes.push(value);
    }
  }
  if (demais) return "demais";
  const tudo = new Uint8Array(total);
  let posicao = 0;
  for (const p of partes) {
    tudo.set(p, posicao);
    posicao += p.length;
  }
  try {
    return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(tudo);
  } catch {
    return "utf8";
  }
}

function cabecalhosCors(req: Request, origens: string[]): Record<string, string> {
  const origem = req.headers.get("origin");
  const cabecalhos: Record<string, string> = { vary: "origin" };
  if (origem && origens.includes(origem)) {
    cabecalhos["access-control-allow-origin"] = origem;
    cabecalhos["access-control-allow-methods"] = "POST, OPTIONS";
    cabecalhos["access-control-allow-headers"] =
      "authorization, apikey, content-type, x-client-info";
    cabecalhos["access-control-max-age"] = "86400";
  }
  return cabecalhos;
}
