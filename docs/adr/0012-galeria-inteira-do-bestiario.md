# 0012 · Galeria inteira do bestiário

Data: 14/12/2026. Estado: aceita (decisão do autor).

## Contexto

A cópia do conteúdo trazia o índice inteiro e os 24 arquivos de uma amostra de cinco criaturas. Criaturas com arte apenas na galeria podiam aparecer com capitular no bestiário em Rust.

## Decisão

A galeria inteira entra no repositório, substituindo a amostra. A cópia traz todos os WebP versionados na pasta da galeria da fonte e a cópia recusa se faltar uma imagem ou miniatura citada no índice. A limpeza de metadados e a varredura do conteúdo copiado seguem iguais.

## Consequências

Na fonte `6efc55c2`, os 1.164 arquivos da galeria correspondem exatamente ao índice. A galeria copiada ocupa 153,43 MB (153.425.520 bytes). São 1.140 arquivos novos, que acrescentam 150,03 MB (150.030.672 bytes) ao repositório.
