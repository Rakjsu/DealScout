# DealScout — Recomendações

Atualizado em 19/12/2026, ao fim da fase 1 (branch `feat/fase-1-steam`).

## 🔴 Antes de chamar de protótipo

### Achados no primeiro teste
- [ ] **R1 — Lista de desejos lenta.** A Steam devolve a lista certa (689 itens no teste), mas o app busca o preço de **um item por vez**, com 1,5 s entre chamadas (~17 min), e **sem nenhum indicador na tela**. Correção: buscar nome + preço **em lote** (`IStoreBrowseService/GetItems`, ou `appdetails?appids=a,b,c&filters=price_overview`), mostrar a lista assim que os IDs chegam e ir preenchendo os preços, com barra de progresso.
- [ ] **R2 — Progresso some ao trocar de aba.** Saindo de "DLCs que faltam" e voltando, o progresso só reaparece no próximo evento. Correção: o backend guarda o último progresso e a página pede ao montar (ou o listener sobe para o `App`).
- [ ] **R3 — Lista de desejos e scan disputam o mesmo limitador** da Store API. Com a busca em lote quase some; se não, mostrar "na fila atrás do scan".

- [ ] **R4 — SteamID aparece no terminal.** A `steam_api64.dll` do processo `--owncheck` escreve no stderr (`Caching Steam ID: <id>`), e o filho herda o stderr do app, então a linha aparece no terminal do `tauri dev` (e iria para qualquer log que capture a saída). Correção: `.stderr(Stdio::null())` no `Command` do filho. O teste também confirmou que o marcador `DEALSCOUT_OWNED:` era necessário: a DLL realmente escreve essas linhas extras.

### Auditoria automática da lista de DLCs (19/12/2026)
Lista reconstruída com a mesma lógica do app: 611 jogos, 4.462 DLCs, 2.021 possuídas, 2.443 faltando. Quatro verificadores, cada achado conferido por um verificador cético.

**Correto:** nenhum falso positivo de posse. As 18 DLCs instaladas que também estão na lista aparecem como possuídas, e nenhuma das 43 DLCs instaladas está como faltando (conferido nos `appmanifest_*.acf` da Steam). Lacunas reais confirmadas, por exemplo: Expansion Pass do KCD2, Lost Colony do ARK, Expansion Pass 3 do HOI4.

- [ ] **A1 — "Passes" e upgrades de edição aparecem como faltando** quando o conteúdo já é seu. Exemplos: Season Pass do Far Cry 4 (você tem as 4 DLCs que ele vende); upgrades "Deluxe"/"Digital Content" sem preço (God of War Ragnarök, LEGO Horizon, Back 4 Blood). Correção: marcar como "provavelmente coberto" (nome com Pass/Upgrade/Deluxe/Digital Content e jogo com outras DLCs possuídas), sem esconder automaticamente; botão "marcar como meu".
- [ ] **A2 — 2 itens que não são DLC** (`type: game`: uma segunda listagem do Dying Light e o pacote 4K do FFXV). Correção: excluir `type=game` ou levar para um grupo "apps extras".
- [ ] **A3 — Duplicatas:** a mesma DLC listada duas vezes no mesmo jogo (7 Days to Die) ou em dois jogos (Life is Strange Remastered). Correção: deduplicar por jogo antes da checagem e por DLC na lista e em qualquer soma de preço.
- [ ] **A4 — Ruído domina a lista:** 4 catálogos somam 61% dos itens (Rocksmith 749, Monster Hunter 595 em 3 jogos, Train Sim World 6 155), 163 trilhas sonoras (`type=music`), 62 itens sem preço e não gratuitos. Correção: agrupar por jogo (recolhido se tiver mais de 20 itens, com "N faltando / total em R$ / maior desconto"); trilhas sonoras com toggle; seção "sem preço na loja"; gratuitos (20) com badge próprio; ordenar por desconto e economia; filtros "em promoção", "≥ 50%" e faixa de preço; "ocultar jogo".
- [ ] **A5 — O scan perde DLCs (falsos negativos):**
  - 6 jogos têm `success:false` na loja BR e ficam fora sem aviso. Dois têm DLC: Naruto to Boruto (90) e FM26 (1). Correção: tentar de novo com `cc=us` só para a lista de DLCs e não guardar falha por 7 dias.
  - O array `dlc` do appdetails é incompleto em jogos grandes: no Monster Hunter: World faltam 21 ids, e da Witcher 3 só vieram 4 de pelo menos 18. Correção: unir com a página `store.steampowered.com/dlc/<appid>/` e validar por `fullgame.appid`.
  - Jogos de Compartilhamento Familiar não são varridos (documentar a limitação).
- [ ] **A6 — Falhas silenciosas:** `if let Ok(Some(d))` descarta erros (429, timeout) sem contar. Correção: devolver "N itens não puderam ser checados" com botão de tentar de novo e retry com espera.
- [ ] **A7 — Cache inchado:** os appdetails ocupam cerca de 20 MB, e 92% são texto que o app não usa (descrições, requisitos). Correção: guardar só os campos usados, no mesmo formato (cerca de 1,7 MB), e rodar VACUUM.
- [ ] **A8 — Scan frio de 76 min, e preços refeitos a cada 24 h:** cerca de 3.052 chamadas a 1,5 s. Correção: nome, tipo e jogo-base em cache por 30 dias ou mais; só o preço é atualizado diariamente, em lote (`filters=price_overview` com vários appids; conferir antes).
- [ ] **A9 — `release_date` não vem com `filters=basic`**, então "em breve" não é detectável. Correção: incluir o campo, se for mostrar lançamentos.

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
