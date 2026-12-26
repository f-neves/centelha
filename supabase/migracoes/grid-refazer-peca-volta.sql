-- Desfaz `grid-refazer-peca.sql`: desfazer o pôr volta a apagar a linha da peça, e a que estava
-- guardada se perde. As peças da lista e os eventos ficam. Nenhum objeto do site é tocado.
--
-- Tire antes a função `mesa-intencao` que aceita `restaurar`: sem isto, o refazer traz a peça sem o
-- nome e os números, e deixa no banco um base que não vale mais. Com um `restaurado` já gravado, não
-- há função de antes para onde voltar: o motor antigo não lê o combate que o tem. Aí a correção é
-- para a frente. Roda antes das outras voltas.
begin;

-- Tirar o gatilho espera quem lê ou grava em `grid_evento`. Em 5 s dá erro e nada muda: rode de novo.
set local lock_timeout = '5s';

drop trigger if exists grid_evento_guarda_peca on public.grid_evento;
drop trigger if exists grid_evento_descarta_peca on public.grid_evento;
drop function if exists public.grid_evento_guarda_peca();
drop function if exists public.grid_evento_descarta_peca();
drop table if exists public.grid_peca_guardada;

notify pgrst, 'reload schema';

commit;
