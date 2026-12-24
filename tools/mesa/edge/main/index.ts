// O serviço principal da medida: cria um trabalhador novo a cada pedido, a partir do pacote pronto (eszip), com o
// limite de memória do Supabase (256 MB), e devolve o tempo em cabeçalhos. Roda só dentro do edge-runtime.
declare const EdgeRuntime: {
  userWorkers: { create(o: Record<string, unknown>): Promise<{ fetch(r: Request): Promise<Response> }> };
};

console.log("versão do Deno", Deno.version.deno);

Deno.serve(async (pedido: Request) => {
  const nome = new URL(pedido.url).pathname.slice(1);
  if (nome === "") return new Response(Deno.version.deno);
  if (nome !== "so-mesa" && nome !== "com-fichas") return new Response("não existe", { status: 404 });
  try {
    const maybeEszip = await Deno.readFile(`/medida/${nome}.eszip`);
    const inicio = performance.now();
    const trabalhador = await EdgeRuntime.userWorkers.create({
      servicePath: `/medida/${nome}`,
      maybeEszip,
      memoryLimitMb: 256,
      workerTimeoutMs: 60_000,
      cpuTimeSoftLimitMs: 10_000,
      cpuTimeHardLimitMs: 20_000,
      noModuleCache: false,
      forceCreate: true,
      envVars: [],
    });
    const criado = performance.now();
    const resposta = await trabalhador.fetch(pedido);
    const corpo = await resposta.text();
    const fim = performance.now();
    return new Response(corpo, {
      status: resposta.status,
      headers: { "x-criar-ms": String(criado - inicio), "x-total-ms": String(fim - inicio) },
    });
  } catch (e) {
    return new Response(String(e), { status: 500 });
  }
});
