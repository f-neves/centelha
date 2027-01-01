# 0014 · Imagens do Armorium

Data: 15/12/2026. Estado: aceita (decisão do autor).

## Contexto

As armas, armaduras e escudos ganharam imagens novas em seis estilos: o comum e um por povo (gótico para humanos, Art Déco para anões, Art Nouveau para elfos, cottage para halflings, nórdico para orcs). Cada estilo tem a versão comum e a Relíquia de cada peça. A arte antiga da ficha (cinco folhas recortadas por CSS) cobre só parte do catálogo.

## Decisão

As imagens entram no repositório em `content/public/armorium/<estilo>/`: `<item>.webp` e `<item>-reliquia.webp`, cada uma com a miniatura `.mini.webp` (maior lado de 768 e de 256 pixels). Cada peça vem inteira, sem corte; só a margem transparente em volta sai, o que o autor aprovou como ajuste. O índice `content/data/armorium-imagens.json` lista os estilos e, por item, os estilos com imagem.

A versão comum do estilo comum é a padrão. A Relíquia e cada estilo de povo são alternativas iguais, e a raça não escolhe nada: meio-elfo e meio-orc usam o que quiserem, como todos. O livro mostra a galeria em `armorium/`, com um seletor de versão feito só com CSS. Na ficha, cada peça guarda a versão escolhida em `versao` (a comum não se guarda), escolhida por miniaturas no painel de ajuste; a foto do jogador continua na frente (R32). Item sem imagem no Armorium segue com a arte antiga.

## Consequências

O teste do índice confere que todo arquivo listado existe, que nenhuma imagem da pasta fica fora do índice e que todo item está num catálogo. O tamanho entra no repositório como a galeria do bestiário (ADR 0012): o conjunto completo (59 itens, 1.316 arquivos, com miniaturas) tem 69 MB. O arco longo em art nouveau e o aríete em cottage ficaram de fora: cada um só tem imagem nesse estilo, sem a do estilo comum, que o índice exige como padrão. Entram quando a ilustração comum chegar.

**30/12/2026.** O estilo comum ganhou imagens novas, em pé e na diagonal, com a comum e a Relíquia da mesma peça. Entram em lotes: o primeiro tem 26 armas, quatro delas sem imagem até aqui (arco longo, lança, lança longa e shuriken). As que faltam seguem com a imagem de antes até o lote delas.

**31/12/2026.** O segundo lote traz mais 18 armas. O aríete ganha a imagem comum que faltava e entra no índice.

**01/01/2027.** O terceiro lote refaz sete armas: adaga, bastão, bordão, espada curta, espada-gancho, espada longa e espada serrilhada. O índice não muda.

**01/01/2027.** O quarto lote refaz a kusarigama, com a corrente longa, em voltas. O índice não muda.
