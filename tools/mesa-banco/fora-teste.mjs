// O veredito do `fora.mjs` com as medidas que a prova real da tela pode dar (inclusive as da rodada de 21/12, em que a tela
// pulou do evento 13 para o 16 pelo pulso).
//   node tools/mesa-banco/fora-teste.mjs
import { julgar } from "./fora.mjs";
const caso = (nome, entrada, esperado) => {
  const r = julgar({ seq: 14, t0: 1000, ...entrada });
  const ok = Object.entries(esperado).every(([k, v]) => (k === "falhas" ? r.falhas.length === v : r[k] === v));
  console.log(ok ? "ok    " : "FALHOU", nome, JSON.stringify(r));
  if (!ok) process.exitCode = 1;
};
caso("andou, lote em 150 ms, tela em 198 ms: pelo lote", { aseqAntes: 5, aseqDepois: 6, lotes: [{ a: 6, w: 1150 }], chegou: true, marca: 1198 }, { falhas: 0, via: "lote", andou: true, loteMs: 150, telaMs: 198 });
caso("andou e o lote não veio: perda no Realtime", { aseqAntes: 5, aseqDepois: 6, lotes: [], chegou: true, marca: 25000 }, { falhas: 1, via: "pulso", andou: true });
caso("andou e o lote veio com 4 s: tarde", { aseqAntes: 5, aseqDepois: 6, lotes: [{ a: 6, w: 5000 }], chegou: true, marca: 5100 }, { falhas: 1, via: "lote" });
caso("andou, o lote veio e a tela só mudou 20 s depois", { aseqAntes: 5, aseqDepois: 6, lotes: [{ a: 6, w: 1100 }], chegou: true, marca: 21100 }, { falhas: 1, via: "lote" });
caso("não andou, tela pelo pulso: sem lote pelo desenho", { aseqAntes: 6, aseqDepois: 6, lotes: [], chegou: true, marca: 25000 }, { falhas: 0, via: "pulso", andou: false });
caso("não andou e a tela nunca chegou", { aseqAntes: 6, aseqDepois: 6, lotes: [], chegou: false, marca: null }, { falhas: 1, via: null, andou: false });
caso("o lote é de outro evento (a fora do intervalo): conta como ausente", { aseqAntes: 5, aseqDepois: 6, lotes: [{ a: 5, w: 1100 }], chegou: true, marca: 25000 }, { falhas: 1, via: "pulso" });
caso("não andou, mas chegou lote de outro: nota, sem falha", { aseqAntes: 6, aseqDepois: 6, lotes: [{ a: 6, w: 1100 }], chegou: true, marca: 25000 }, { falhas: 0, via: "pulso", andou: false });
caso("o aseq não leu: falha", { aseqAntes: null, aseqDepois: null, lotes: [], chegou: true, marca: 1100 }, { falhas: 1, andou: null });
caso("lote sem o campo a: não casa com evento nenhum", { aseqAntes: 5, aseqDepois: 6, lotes: [{ w: 1200 }], chegou: true, marca: 1300 }, { falhas: 1, via: "pulso", loteMs: null });
caso("a tela chegou e a marca de tempo não veio: falha de medida", { aseqAntes: 6, aseqDepois: 6, lotes: [], chegou: true, marca: null }, { falhas: 1, telaMs: null });
caso("o aseq andou 2 (dois lotes): o lote do evento é o que cai no intervalo", { aseqAntes: 6, aseqDepois: 8, lotes: [{ a: 7, w: 1100 }, { a: 8, w: 1150 }], chegou: true, marca: 1300 }, { falhas: 0, via: "lote", loteMs: 100, telaMs: 300 });
caso("o lote chega antes de a função responder (relógio igual ao do pedido): vale", { aseqAntes: 6, aseqDepois: 7, lotes: [{ a: 7, w: 1000 }], chegou: true, marca: 1100 }, { falhas: 0, via: "lote", loteMs: 0 });
caso("o lote no limite de 3 s: vale", { aseqAntes: 6, aseqDepois: 7, lotes: [{ a: 7, w: 4000 }], chegou: true, marca: 4100 }, { falhas: 0, via: "lote", loteMs: 3000 });
caso("o lote com 3001 ms: tarde", { aseqAntes: 6, aseqDepois: 7, lotes: [{ a: 7, w: 4001 }], chegou: true, marca: 4100 }, { falhas: 1, via: "lote" });
caso("o lote veio e a tela mudou no limite de 3 s dele: vale", { aseqAntes: 6, aseqDepois: 7, lotes: [{ a: 7, w: 1100 }], chegou: true, marca: 4100 }, { falhas: 0, via: "lote" });
