# 0013 · Site em Rust como fonte

Data: 14/12/2026. Estado: aceita (decisão do autor).

## Contexto

O site em Rust nasceu de uma cópia do site anterior. O conteúdo e as referências de paridade partiram do commit `6efc55c2`.

## Decisão

O site em Rust passa a ser o principal. As regras, os textos e os dados do jogo são editados em `content/` neste repositório. O site anterior fica congelado em `6efc55c2`, que continua registrado em `content/ORIGEM.txt`. O comando `cargo xtask sync-content` recusa a cópia.

## Consequências

A paridade continua contra as referências gravadas do site anterior. `tools/parity/approved-changes.json` registra a decisão, o trecho original e o aprovado, com a posição do bloco ou o campo correspondente. Os comparadores aplicam essas alterações em memória e continuam conferindo o restante. A prova de origem continua verificando o commit das referências.
