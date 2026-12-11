# Termos proibidos (R9, R11), lidos pelos ganchos commit-msg e pre-commit.
# Montados por partes para que este arquivo não seja ele mesmo um achado.
# A mesma lista mora em xtask/src/scan.rs (varredura do CI): mude as duas.

# Trecho em qualquer posição, sem diferença de caixa.
TERMOS_TRECHO="cla""ude|anthro""pic|co""dex|open""ai|cha""tgpt|copi""lot|gem""ini|co-authored""-by|generated ""with|c2""pa|trained""algorithmic""media"
# Palavra curta: sem letra colada antes ou depois.
# Inclui os nomes internos de papel trocados nas notas (ADR 0005).
TERMOS_PALAVRA="(^|[^a-z])(g""pt|l""lm|arqui""tetos?|arqui""tetas?|bestia""ristas?)([^a-z]|$)"
# Marcadores dentro de imagem e de arquivo binário.
TERMOS_BINARIO="cla""ude|anthro""pic|open""ai|cha""tgpt|g""pt-image|c2""pa|trained""algorithmic""media"

# Os nomes do Códice do Mestre (R27, ADR 0011): só exatos e só nestes lugares. A mesma regra mora em
# xtask/src/scan.rs (COMPENDIUM_NAMES e COMPENDIUM_PLACES): mude as duas.
LUGARES_CODICE='^(crates/centelha-supabase/(src|tests)/|tests/parity/shield-page[.]json$)'
# Troca por espaço cada nome exato (sem letra, número ou _ colado antes, nem depois, a não ser a barra do caminho).
# Duas passadas, para dois nomes colados por um só separador.
mascara_codice() {
	sed -E \
		-e 's/(^|[^a-z0-9_])(mesa_co''dex|co''dex_id)([^a-z0-9_]|$)/\1 \3/Ig' \
		-e 's/(^|[^a-z0-9_])(mesa_co''dex|co''dex_id)([^a-z0-9_]|$)/\1 \3/Ig' \
		-e 's/(^|[^a-z0-9_])co''dex\//\1 /Ig' \
		-e 's/(^|[^a-z0-9_])co''dex\//\1 /Ig'
}

# Imprime os termos achados na entrada padrão (texto).
achados_texto() {
	grep -o -i -E "$TERMOS_TRECHO" | sort -u
	true
}
achados_texto_e_palavra() {
	entrada=$(cat)
	printf '%s' "$entrada" | grep -o -i -E "$TERMOS_TRECHO" | sort -u
	printf '%s' "$entrada" | grep -o -i -E "$TERMOS_PALAVRA" | sort -u
	true
}
