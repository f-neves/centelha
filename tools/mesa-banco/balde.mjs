// A prova do balde das ilustrações (`grid-balde.sql`) contra o serviço de arquivos de verdade.
// Quem a chama é a `prova-real.mjs`, com a mesa e os combates de teste já abertos.
//
// Todo arquivo que a prova TENTA pôr no serviço entra em `tentados`, mesmo o que deve ser
// recusado: a limpeza passa por todos, e o que sobrar sai com o caminho no aviso.

const WEBP = new Uint8Array(Buffer.from("UklGRiIAAABXRUJQVlA4IBYAAAAwAQCdASoBAAEADsD+JaQAA3AAAAAA", "base64"));
const DOIS_MB = 2 * 1024 * 1024;
const texto = (t) => new TextEncoder().encode(t);
const nomeDe = (caminho) => caminho.split("/").at(-1);
/** O Supabase deu o arquivo, ou disse que não o acha. Outra resposta (queda, limite de pedidos) não prova nada. */
const existe = (status) => (status === 200 ? true : status === 400 || status === 404 ? false : null);
const recusou = (r) => r.status >= 400 && r.status < 500 && r.status !== 429;

/**
 * Os pedidos ao serviço. `quem` é uma conta de `tokens`; `"público"`, quem não entrou, como o
 * navegador faz (a chave pública no lugar do token); ou nulo, sem cabeçalho de autorização.
 */
export function criarBalde({ url, chave, tokens, medir = (_, f) => f(), receber = () => {} }) {
  const tentados = [];
  const pedir = async (quem, metodo, caminho, corpo, mais = {}) => {
    const token = quem === "público" ? chave : quem ? tokens[quem] : null;
    const cru = corpo instanceof Uint8Array;
    const r = await medir(`arquivos:${metodo}`, () => fetch(`${url}/storage/v1${caminho}`, {
      method: metodo,
      headers: {
        apikey: chave,
        ...(token ? { authorization: `Bearer ${token}` } : {}),
        ...(corpo === undefined ? {} : { "content-type": cru ? "image/webp" : "application/json" }),
        ...mais,
      },
      body: corpo === undefined || cru ? corpo : JSON.stringify(corpo),
    }));
    const bytes = new Uint8Array(await r.arrayBuffer());
    const lido = new TextDecoder().decode(bytes);
    if (quem === "jogador" || quem === "admin") receber(lido);
    let json = null;
    try {
      json = JSON.parse(lido);
    } catch { /* a imagem não é JSON */ }
    return { status: r.status, corpo: json, texto: lido, bytes, cabecalhos: r.headers };
  };
  const tentar = (quem, nome, balde = "grid-pecas") => tentados.push({ quem, balde, nome });
  const b = {
    tentados,
    pedir,
    enviar: (quem, nome, corpo = WEBP, { tipo = "image/webp", balde, metodo = "POST", ...mais } = {}) => {
      tentar(quem, nome, balde);
      return pedir(quem, metodo, `/object/${balde ?? "grid-pecas"}/${nome}`, corpo, { "content-type": tipo, ...mais });
    },
    /** `como` é `copy` ou `move`; o destino é sempre o `grid-pecas`. */
    levar: (como, quem, origem, nome, mais = {}, balde = "grid-pecas") => {
      tentar(quem, nome);
      return pedir(quem, "POST", `/object/${como}`, { bucketId: balde, sourceKey: origem, destinationBucket: "grid-pecas", destinationKey: nome, ...mais });
    },
    apagar: (quem, nomes, balde = "grid-pecas") => pedir(quem, "DELETE", `/object/${balde}`, { prefixes: nomes }),
    // A pergunta muda a cada vez: a resposta não vem guardada do caminho.
    publico: (nome) => pedir(null, "GET", `/object/public/grid-pecas/${nome}?sonda=${crypto.randomUUID()}`),
    listar: async (quem, pasta = "") => {
      const r = await pedir(quem, "POST", "/object/list/grid-pecas", { prefix: pasta, limit: 1000 });
      return { status: r.status, nomes: Array.isArray(r.corpo) ? r.corpo.map((x) => x.name) : null };
    },
  };
  return b;
}

/** `escolher(arte)` troca a arte de uma peça do combate. Deixa um arquivo no balde, para o `limparBalde`. */
export async function provarBalde(b, { conferir, escolher, mesa, combate, combate2, idDoJogador, contas }) {
  const nova = (c = combate) => `${c}/${crypto.randomUUID()}.webp`;
  const imagem = nova();
  const posta = await b.enviar("mestre", imagem);
  const lida = await b.publico(imagem);
  conferir(posta.status === 200 && lida.status === 200 && Buffer.compare(Buffer.from(lida.bytes), Buffer.from(WEBP)) === 0,
    `o Mestre envia uma imagem, e o endereço exato abre sem entrar, com os mesmos bytes (${posta.status}, ${lida.status})`);
  conferir(existe((await b.publico(nova())).status) === false, "um endereço que não existe não abre");
  const dele = await b.listar("mestre", combate);
  conferir(JSON.stringify(dele.nomes) === JSON.stringify([nomeDe(imagem)]), `o Mestre lista a pasta do combate dele (${dele.status})`);
  /** A recusa vale se o serviço recusou E o arquivo não ficou no endereço. */
  const naoEntra = async (r, nome, oQue) => {
    const la = existe((await b.publico(nome)).status);
    conferir(recusou(r) && la === false, `${oQue} (${r.status}${la === false ? "" : ", e o arquivo está lá"})`);
  };

  // ---- quem não é o Mestre do combate
  for (const quem of [null, "público", ...contas]) {
    const quemE = { [null]: "sem autorização", "público": "quem não entrou" }[quem] ?? quem;
    const listas = [await b.listar(quem), await b.listar(quem, combate), await b.listar(quem, `${combate}/`)];
    conferir(listas.every((l) => (l.nomes ? l.nomes.length === 0 : recusou(l))),
      `${quemE}: não lista o balde nem a pasta do combate (${listas.map((l) => `${l.status}${l.nomes ? ` com ${l.nomes.length}` : ""}`).join(", ")})`);
    const v2 = await b.pedir(quem, "POST", "/object/list-v2/grid-pecas", { prefix: `${combate}/`, limit: 1000 });
    conferir((v2.status === 200 || recusou(v2)) && !v2.texto.includes(nomeDe(imagem)), `${quemE}: nem pela outra lista do serviço (${v2.status})`);
    const baldes = await b.pedir(quem, "GET", "/bucket");
    const balde = await b.pedir(quem, "GET", "/bucket/grid-pecas");
    conferir((baldes.status === 200 || recusou(baldes)) && !baldes.texto.includes("grid-pecas") && recusou(balde), `${quemE}: não vê o balde na lista de baldes nem pelo nome (${baldes.status}, ${balde.status})`);
    const assinada = await b.pedir(quem, "POST", `/object/sign/grid-pecas/${imagem}`, { expiresIn: 60 });
    conferir(recusou(assinada), `${quemE}: não assina um endereço (${assinada.status})`);
    // Num balde público, este caminho dá o mesmo que o endereço público: só abre a quem já tem o nome.
    const dentro = await b.pedir(quem, "GET", `/object/authenticated/grid-pecas/${imagem}`);
    const semNome = await b.pedir(quem, "GET", `/object/authenticated/grid-pecas/${nova()}`);
    conferir(recusou(semNome), `${quemE}: o caminho de quem entrou não abre o que não existe (${semNome.status}; com o endereço exato, ${dentro.status})`);
    const minha = nova();
    await naoEntra(await b.enviar(quem, minha), minha, `${quemE}: não envia`);
    const apagou = await b.apagar(quem, [imagem]);
    conferir((await b.publico(imagem)).status === 200, `${quemE}: não apaga (${apagou.status})`);
  }

  // ---- o Mestre fora do caminho, e por cima do que existe
  for (const [oQue, nome] of [["num combate que não existe", nova(crypto.randomUUID())], ["com outro nome", `${combate}/lobo.webp`], ["fora de pasta", `${crypto.randomUUID()}.webp`]]) {
    await naoEntra(await b.enviar("mestre", nome), nome, `o Mestre não envia ${oQue}`);
  }
  const outra = texto("outra");
  const porCima = [await b.enviar("mestre", imagem, outra), await b.enviar("mestre", imagem, outra, { "x-upsert": "true" }), await b.enviar("mestre", imagem, outra, { metodo: "PUT" })];
  const ainda = await b.publico(imagem);
  conferir(porCima.every(recusou) && Buffer.compare(Buffer.from(ainda.bytes), Buffer.from(WEBP)) === 0,
    `nem por cima de uma imagem que existe: repetindo o nome, com x-upsert e com PUT (${porCima.map((r) => r.status).join(", ")})`);
  for (const [oQue, para] of [["dentro da pasta", nova()], ["para a pasta de outro combate dele", nova(combate2)]]) {
    const r = await b.levar("move", "mestre", imagem, para);
    await naoEntra(r, para, `o Mestre não muda a imagem de lugar, ${oQue}`);
  }
  conferir((await b.publico(imagem)).status === 200, "e ela segue no lugar");

  for (const quem of ["mestre", ...contas]) {
    const r = await b.pedir(quem, "POST", `/object/upload/sign/grid-pecas/${nova()}`, undefined, { "content-type": "image/webp" });
    conferir(recusou(r), `${quem}: não assina um endereço de envio (${r.status})`);
    const campos = { bucketName: "grid-pecas", objectName: nova(), contentType: "image/webp" };
    const retomavel = await b.pedir(quem, "POST", "/upload/resumable", undefined, {
      "tus-resumable": "1.0.0",
      "upload-length": "12",
      "upload-metadata": Object.entries(campos).map(([k, v]) => `${k} ${Buffer.from(v).toString("base64")}`).join(","),
    });
    conferir(recusou(retomavel), `${quem}: não começa um envio retomável (${retomavel.status})`);
  }

  // ---- o tipo e o tamanho no envio, e a cópia, que o balde não confere
  const png = nova();
  await naoEntra(await b.enviar("mestre", png, WEBP, { tipo: "image/png" }), png, "o envio de outro tipo é recusado");
  const grande = nova();
  await naoEntra(await b.enviar("mestre", grande, new Uint8Array(DOIS_MB + 1)), grande, "o envio de mais de 2 MB é recusado");
  const pagina = `${mesa}/${crypto.randomUUID()}.html`;
  const pesado = `${mesa}/${crypto.randomUUID()}.webp`;
  const fontes = [await b.enviar("mestre", pagina, texto("<script>alert(1)</script>"), { tipo: "text/html", balde: "mesa" }), await b.enviar("mestre", pesado, new Uint8Array(DOIS_MB + 1), { balde: "mesa" })];
  conferir(fontes.every((r) => r.status === 200), `o Mestre põe uma página e um arquivo de mais de 2 MB no balde da mesa (${fontes.map((r) => r.status).join(", ")})`);
  for (const [oQue, origem, balde, mais] of [
    ["uma página do balde da mesa", pagina, "mesa", {}],
    ["uma página sem dizer o tipo", pagina, "mesa", { copyMetadata: false }],
    ["uma página, declarando webp", pagina, "mesa", { copyMetadata: false, metadata: { mimetype: "image/webp" } }],
    ["mais de 2 MB do balde da mesa", pesado, "mesa", {}],
    ["mais de 2 MB, declarando webp", pesado, "mesa", { copyMetadata: false, metadata: { mimetype: "image/webp" } }],
    ["a própria imagem", imagem, "grid-pecas", {}],
    ["a própria imagem, com o tipo trocado", imagem, "grid-pecas", { copyMetadata: false, metadata: { mimetype: "text/html" } }],
  ]) {
    const nome = nova();
    await naoEntra(await b.levar("copy", "mestre", origem, nome, mais, balde), nome, `o Mestre não copia ${oQue}`);
  }
  const doJogador = `${idDoJogador}/${crypto.randomUUID()}.webp`;
  const fonte = await b.enviar("jogador", doJogador, WEBP, { balde: "itens" });
  conferir(fonte.status === 200, `o jogador põe um arquivo no balde dos itens (${fonte.status})`);
  for (const como of ["copy", "move"]) {
    const nome = nova();
    await naoEntra(await b.levar(como, "jogador", doJogador, nome, {}, "itens"), nome, `o jogador não traz um arquivo dele para a pasta do combate (${como})`);
  }
  // O conteúdo não se confere: o que não é imagem, declarado como webp, entra, e sai como `image/webp`.
  const falsa = nova();
  const entrou = await b.enviar("mestre", falsa, texto("<script>alert(1)</script>"));
  const saiu = await b.publico(falsa);
  conferir(recusou(entrou) || saiu.cabecalhos.get("content-type") === "image/webp",
    `uma página declarada como webp nunca sai como página (${entrou.status}, ${saiu.cabecalhos.get("content-type")}, nosniff: ${saiu.cabecalhos.get("x-content-type-options") ?? "não"})`);

  // ---- em uso não sai; trocada a escolha, sai
  await escolher({ modo: "outra", ref: imagem });
  await b.apagar("mestre", [imagem]);
  const presa = (await b.publico(imagem)).status;
  await escolher({ modo: "oculta" });
  await b.apagar("mestre", [imagem]);
  const solta = (await b.publico(imagem)).status;
  conferir(presa === 200 && existe(solta) === false, `a imagem que uma peça usa não sai, e a que ninguém usa mais sai (${presa}, ${solta})`);
  const sobra = nova();
  conferir((await b.enviar("mestre", sobra)).status === 200, "uma imagem fica para depois de a mesa ser apagada");
  return sobra;
}

/**
 * Apaga tudo o que a prova tentou pôr, menos `fica`, e devolve o que ainda está lá (ou o que não deu
 * para conferir). Chame antes de apagar a mesa, porque só o Mestre dela alcança o balde da mesa, e
 * outra vez depois, com o que restou: aí é quem enviou que apaga.
 */
export async function limparBalde(b, lista = b.tentados, fica = null) {
  const resta = [];
  const vistos = new Set();
  for (const t of lista) {
    const onde = `${t.balde}/${t.nome}`;
    if (vistos.has(onde)) continue;
    vistos.add(onde);
    // O balde da mesa só se alcança com a mesa de pé: o que não saiu na primeira vez não dá mais para conferir.
    if (t.nome === fica || t.preso) {
      resta.push(t);
      continue;
    }
    const donos = [...new Set(["mestre", ...lista.filter((x) => x.balde === t.balde && x.nome === t.nome).map((x) => x.quem)])].filter((q) => q && q !== "público");
    const la = async () => {
      if (t.balde === "grid-pecas") return existe((await b.publico(t.nome)).status);
      return existe((await b.pedir(t.quem, "GET", `/object/authenticated/${t.balde}/${t.nome}?sonda=${crypto.randomUUID()}`)).status);
    };
    try {
      let ha = await la();
      for (const quem of donos) {
        if (ha === false) break;
        await b.apagar(quem, [t.nome], t.balde);
        ha = await la();
      }
      if (ha === false) continue;
    } catch { /* fica na lista */ }
    t.preso = t.balde === "mesa";
    resta.push(t);
  }
  return resta;
}
