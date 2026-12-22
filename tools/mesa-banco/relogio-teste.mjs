// O `relogio.mjs` com um relógio de mentira e, no fim, com o programa parado de verdade. Sem rede; menos de 3 s.
//   node tools/mesa-banco/relogio-teste.mjs
import { criarRelogio, paradoNo, relatorio } from "./relogio.mjs";

const conferir = (nome, ok, visto) => {
  console.log(ok ? "ok    " : "FALHOU", nome, ok ? "" : JSON.stringify(visto));
  if (!ok) process.exitCode = 1;
};

{
  let t = 0;
  const r = criarRelogio({ agora: () => t, hora: () => 1_800_000_000_000 + t });
  const andar = (ms) => { t += ms; r.conferir(); };
  andar(50);
  andar(549);
  conferir("549 ms entre duas conferências não é parada", r.paradas.length === 0, r.paradas);
  andar(550);
  conferir("550 ms é, com a hora em que começou", r.paradas.length === 1 && r.paradas[0].de === 599 && r.paradas[0].ate === 1149 && r.paradas[0].hora === 1_800_000_000_599, r.paradas);

  const paradas = [{ de: 1000, ate: 6000 }, { de: 7000, ate: 8000 }];
  conferir("o pedido que atravessa as duas soma as duas", paradoNo({ de: 500, ms: 9000 }, paradas) === 6000);
  conferir("o que sai no meio de uma conta só o resto dela", paradoNo({ de: 5000, ms: 1500 }, paradas) === 1000);
  conferir("o que cabe entre as duas não conta nada", paradoNo({ de: 6000, ms: 1000 }, paradas) === 0);
}

{
  let t = 0;
  const r = criarRelogio({ agora: () => t, hora: () => t });
  await r.medir("rápido", async () => { t += 999; });
  await r.medir("lento", async () => { t += 1000; });
  const erro = await r.medir("falhou", async () => { t += 2000; throw new Error("rede"); }).catch((e) => e.message);
  const linhas = relatorio(r);
  conferir("o pedido que falha também fica, e o erro segue para quem chamou", erro === "rede" && r.pedidos[2].ms === 2000, r.pedidos);
  conferir("todos os envios saem com a hora", linhas[0].endsWith("00:00:00.000 rápido 999, 00:00:00.999 lento 1000, 00:00:01.999 falhou 2000"), linhas);
  conferir("lento é a partir de 1 s, e sem parada a culpa não é daqui", linhas.length === 4 && linhas.slice(2).every((l) => l.includes("sem parada do programa")), linhas);
}

{
  const r = criarRelogio();
  r.ligar();
  const dormir = (ms) => new Promise((ok) => setTimeout(ok, ms));
  await dormir(120);
  // Como na rajada da prova: pedidos num laço só, com o programa parado entre o primeiro e o segundo.
  const juntos = [r.medir("antes", () => dormir(20))];
  const fim = performance.now() + 1100;
  while (performance.now() < fim);
  juntos.push(r.medir("depois", () => dormir(20)));
  await Promise.all(juntos);
  r.desligar();
  const [antes, depois] = r.pedidos;
  conferir("o programa parado de verdade aparece", r.paradas.length === 1 && r.paradas[0].ate - r.paradas[0].de >= 1100, r.paradas);
  conferir("os envios mostram o buraco no laço", depois.de - antes.de >= 1100, r.pedidos);
  conferir("e o pedido lento diz que foi daqui", relatorio(r).some((l) => l.startsWith("lento:") && l.includes("antes") && l.includes("com o programa parado")), relatorio(r));
}
