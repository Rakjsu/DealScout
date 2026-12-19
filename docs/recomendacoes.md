# DealScout — Recomendações

Atualizado em 19/12/2026, ao fim da fase 1 (branch `feat/fase-1-steam`).

## 🔴 Antes de chamar de protótipo

### Achados no primeiro teste
- [ ] **R1 — Lista de desejos lenta.** A Steam devolve a lista certa (689 itens no teste), mas o app busca o preço de **um item por vez**, com 1,5 s entre chamadas (~17 min), e **sem nenhum indicador na tela**. Correção: buscar nome + preço **em lote** (`IStoreBrowseService/GetItems`, ou `appdetails?appids=a,b,c&filters=price_overview`), mostrar a lista assim que os IDs chegam e ir preenchendo os preços, com barra de progresso.
- [ ] **R2 — Progresso some ao trocar de aba.** Saindo de "DLCs que faltam" e voltando, o progresso só reaparece no próximo evento. Correção: o backend guarda o último progresso e a página pede ao montar (ou o listener sobe para o `App`).
- [ ] **R3 — Lista de desejos e scan disputam o mesmo limitador** da Store API. Com a busca em lote quase some; se não, mostrar "na fila atrás do scan".

- [ ] **R4 — SteamID aparece no terminal.** A `steam_api64.dll` do processo `--owncheck` escreve no stderr (`Caching Steam ID: <id>`), e o filho herda o stderr do app, então a linha aparece no terminal do `tauri dev` (e iria para qualquer log que capture a saída). Correção: `.stderr(Stdio::null())` no `Command` do filho. O teste também confirmou que o marcador `DEALSCOUT_OWNED:` era necessário: a DLL realmente escreve essas linhas extras.

### Ainda a conferir
- [x] 1. Scan de DLCs com o Steam aberto: terminou sem erro no primeiro teste (falta conferir se a lista bate com a realidade).
- [ ] 2. `npm run tauri build` + instalar: `steam_api64.dll` ao lado do exe e o processo `--owncheck` rodando no build de release sem piscar console.
- [ ] 3. Clicar "Abrir na Steam" uma vez (permissão do opener).
- [ ] 4. Medir o primeiro scan numa biblioteca grande (1,5 s por jogo).

## 🟠 Antes de o repositório virar público
- [ ] 5. README: requisitos de build (cmake/NASM do `aws-lc-sys` no Windows; `libdbus-1-dev` + `pkg-config` no Linux).
- [ ] 6. `.gitignore` com entradas duplicadas; definir a CSP (`csp: null` hoje) antes de mostrar imagens remotas.
- [ ] 7. Trocar o SteamID de teste `76561198000000000` por um claramente falso (`76561190000000001`).
- [ ] 8. Mac/Linux: `targets: "all"` gera pacotes que não abrem sem `libsteam_api` — empacotar a lib de cada plataforma ou limitar o build ao Windows por enquanto.
- [ ] 9. Teste de paridade de placeholders en ↔ pt-BR e de chaves sobrando.
- [ ] 10. Cache de cargo/npm na CI.

## 🟡 Qualidade
- [ ] 11. Botão "atualizar" (forçar refresh) para biblioteca, desejos e preços.
- [ ] 12. Preços das DLCs em lote → scan bem mais rápido.
- [ ] 13. Progresso no carregamento da lista de desejos.
- [ ] 14. Erros `http/db/parse/other` ainda trazem texto do backend em inglês dentro da frase traduzida.
- [ ] 15. URLs com `.query(&[...])` em vez de `format!`; preço malformado vira 0 em silêncio; `as u32` trunca.
- [ ] 16. i18n: `localStorage` pode lançar erro; `saved in dicts` aceita chaves do protótipo; adicionar idioma mexe em 4 lugares; `<html lang>` não acompanha o idioma.
- [ ] 17. Testes: busca e cache, timeout do `--owncheck`, limitador com `tokio::time::pause`.
- [ ] 18. Podar linhas velhas do cache SQLite.
- [ ] 19. Visual de verdade (hoje é layout cru).

## 🟢 Funcionalidades
- [ ] 20. **Fase 2:** IsThereAnyDeal (preço por loja, menor histórico, voucher) + GG.deals (keyshop mais barata, com link de atribuição).
- [ ] 21. **Fase 3:** cupons manuais, preço-alvo, checagem a cada 6 h e notificação na bandeja.
- [ ] 22. Adicionar item à mão na lista de desejos.
- [ ] 23. Gráfico de histórico de preço por item.
- [ ] 24. Avisar quando o item está num bundle mais barato.
- [ ] 25. Listas de desejos do GOG e da Epic.
- [ ] 26. DLCs de jogos que saíram da loja, via Steamworks (`dlc_count` / `dlc_data_by_index`).
- [ ] 27. Filtro para esconder trilhas sonoras e artbooks.
