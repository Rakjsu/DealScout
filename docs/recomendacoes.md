# DealScout — Recomendações

Refeita em 21/12/2026 (3ª vez): entraram os itens 86 a 96, conferidos no código atual.
Legenda: ⬜ a fazer · 🟡 feito, falta testar · ◐ parte feita · ⏸ adiado. Esforço: P pequeno · M médio · G grande. Os números são fixos e nunca são reaproveitados; use-os para pedir ("faz a 77 e a 79").

## ⭐ Minha recomendação: fazer nesta ordem

| Ordem | Nº | O quê | Por que nessa posição |
|---|---|---|---|
| 1º | **29 + 43** | Testar juntos os avisos, a bandeja e o clique na notificação | Já está pronto; é o mesmo teste (esperar uma checagem com algo em promoção e clicar no aviso). Falta só você confirmar. |
| 2º | **76 + 75** | Testar no app: calendário de promoções e limpeza do cache | Já está pronto; falta você conferir. |
| 3º | **77 + 78** | Ver no app: aviso de menor preço de jogo recém-adicionado e a linha "N promoções sem checar o menor preço" | Já está pronto; aparece sozinho com o uso (melhor numa promoção grande). |
| 4º | **85** | Ver o aviso "A Steam limitou as consultas; retomo às HH:MM" num caso real | Já está pronto; só aparece se a Steam limitar as consultas. |
| 5º | **73** | Ver "Grátis agora" num caso real | Já está pronto; aparece sozinho quando algum item ficar grátis por tempo limitado. |
| 6º | **88** | Menor preço da história dentro do aviso de promoção | Esforço pequeno; o aviso passa a dizer se a promoção é boa, sem abrir o app. |
| 7º | **89** | Avisar quando a checagem está parada | Esforço pequeno; evita o pior caso silencioso, ficar dias sem avisos por uma falha. |
| 8º | **90** | Lista de desejos com preço máximo e esconder "em breve" | Esforço pequeno, sem chamada nova à Steam; mesma ergonomia que DLCs já têm. |
| 9º | **91** | Busca e filtro por tipo em Ofertas encontradas | Esforço pequeno; a tela é o destino do clique no aviso e chega a 500 linhas. |
| 10º | **92** | Regras de aviso separadas para DLCs e lista de desejos | As 2.443 DLCs dominam as notificações numa promoção grande; piso próprio resolve. |
| 11º | **93** | Backup antes de instalar atualização e versão do esquema do banco | Releases em ritmo alto; um ponto de volta exato custa segundos. |
| 12º | **94** | Aviso na virada da promoção sazonal: checagem imediata e "última chamada" | Esforço médio; é quando o dono mais ganha (início e fim das grandes promoções). Depende do calendário do 76 conferido. |
| 13º | **95** | Pacotes oficiais da Steam para itens da lista de desejos | Esforço médio e chamadas extras; maior economia real em franquias, mas só depois dos itens baratos acima. |
| 14º | **96** | Cópia do backup em outra pasta e restauração pela interface | Esforço médio; protege contra perda de disco ou reinstalação do Windows. |
| 15º | **36, 31, 40** | Conferir no app os itens parciais | Esperam um caso real: DLC "em breve" (36), 2+ dias de histórico para o gráfico (31) e preço de DLC no GG.deals (40). |
| Espera | **39** | Chave do IsThereAnyDeal | Depende do cadastro reabrir (1º trimestre de 2027). |
| Futuro | **33** | Listas de desejos do GOG e da Epic | Adiado pelo dono. |

---

## A. Para testar e conferir no app

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 29 | 🟡 | Checagem a cada 6 h, avisos de promoção e de menor preço da história, bandeja. Falta o seu teste. | Não perder oferta com o app escondido. |
| 43 | 🟡 | Clicar na notificação traz o app para a frente, no item certo de "Ofertas encontradas", na própria lista (vários itens) ou na aba DLCs (fim do scan). Falta conferir no app instalado. | Vai direto para a oferta. |
| 73 | 🟡 | Item com 100% de desconto (e preço base acima de zero) ganha o selo "Grátis agora" nas listas e um aviso próprio "Grátis agora: {nome}" no lugar do aviso de promoção (sem aviso duplicado). Antes já disparava, mas como promoção comum. Falta um caso real. | O jogo grátis por tempo limitado não passa batido. |
| 76 | 🟡 | Faixa em Melhores ofertas com a promoção da Steam em andamento ou a próxima ("em N dias") e "Ver calendário" com os 15 eventos oficiais até a Promoção de Verão de 2027 (página da Valve, conferida em 20/12/2026). Lista mantida à mão em `src/lib/steamSales.ts`. Falta conferir no app. | Ajuda a decidir entre comprar agora ou esperar. |
| 75 | 🟡 | Uma vez por dia apaga do cache entradas com mais de 120 dias (acima do maior prazo de validade, 90 dias), sem tocar no que o app usa sem internet, e libera o espaço. Card "Cache" em Configurações com o tamanho do banco, a última limpeza e "Limpar cache antigo agora". Falta conferir no app. | O banco não cresce sem fim. |
| 77 | 🟡 | Depois da primeira checagem, jogo ou DLC que aparece pela primeira vez já em promoção e no menor preço da história gera o aviso (ou "Grátis agora"), no máximo 10 por checagem, os melhores primeiro. A primeira checagem e a troca de moeda continuam sem aviso. Falta um caso real. | O aviso mais valioso deixa de ser engolido quando você acabou de adicionar o jogo. |
| 78 | 🟡 | Com mais de 500 itens em promoção, metade das consultas de menor preço vai para os maiores descontos e a outra metade roda entre os que estão há mais tempo sem consulta, até cobrir todos. Configurações mostra "N promoções sem checar o menor preço" quando sobra algum. Falta ver numa promoção grande. | Nas liquidações grandes nenhuma promoção fica sem checar o menor preço. |
| 85 | 🟡 | Quando a Steam responde "muitas consultas" (429), o app lê o tempo pedido (Retry-After; 60 s se não vier, no máximo 15 min), pausa todas as chamadas à Steam e guarda essa pausa (vale mesmo reiniciando). A checagem e o scan param na hora, guardam o que já conseguiram e mostram "A Steam limitou as consultas; retomo às HH:MM"; a checagem automática volta logo depois da pausa (e espaça se o limite se repetir). Durante a pausa usa o cache, inclusive a lista de desejos antiga. O intervalo de 1,5 s entre chamadas continua. Só aparece se a Steam limitar. | Um limite da Steam no meio da checagem não vira uma enxurrada de falhas nem trava o app. |
| 36 | ◐ | DLCs e itens da lista de desejos "em breve", com data de lançamento, e aviso "Lançou: {nome}". Falta ver o selo num caso real. | Você sabe de DLCs que vão sair. |
| 31 | ◐ | Gráfico de histórico de preço no Comparar. Só aparece com 2+ dias de preço guardado. | Mostra se a promoção é boa de verdade. |
| 40 | ◐ | Conferir se o GG.deals traz preço de DLCs (a região BR já foi confirmada). | Confirma o formato real. |

## B. Comparar preços

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 39 | ⬜ | Quando o IsThereAnyDeal reabrir o cadastro (previsto para o 1º trimestre de 2027), criar a chave e testar com dados reais. O código está pronto. **Ao ligar, remover o Augmented Steam provisório (item 66: procurar "item 66" no código; apagar `sources/augmented.rs` e as fixtures `augmented_*.json`).** | Liga o preço em cada loja e os cupons automáticos das lojas. | P |
| 33 | ⏸ | Listas de desejos do GOG e da Epic. | Adiado pelo dono em 21/12/2026: fica para o futuro. | G |
| 95 | ⬜ | Pacotes oficiais da Steam para itens da lista de desejos (franquia, jogo + DLCs): achar bundles que contenham o jogo desejado ou outros itens da lista e mostrar "Pacote X: R$ Y, economia de Z% contra os N itens avulsos", e avisar (reaproveitando `judge_bundle`) quando a economia passar do limite. Hoje o scan só olha pacotes das DLCs faltando de jogos que você tem: `src-tauri/src/scan.rs` (`GameBundle`, `build_game_bundles`), `src-tauri/src/watch.rs:621` (`judge_bundle`), `756-818`, `src-tauri/src/sources/steam.rs:655,682,1386` (`parse_app_bundles`, `parse_bundles`, `fetch_app_bundles`), `src/lib/bundleValue.ts`; `src/pages/Wishlist.tsx` não tem nada de pacote. Limites: só Steam oficial (GetItems, sem chave nem raspagem), lotes de 50 com 1,5 s e cache semanal (`BUNDLES_TTL`); 689 itens são ~14 lotes na primeira vez; manter o aviso "incompleto" (`other_unowned`), comparar só com itens da lista; nunca usar preço de pacote como preço do item (vem sem `best_purchase_option`); respeitar silenciados e o piso de desconto (81). | Pacotes de franquia e "jogo + DLCs" dão a maior economia real, e a lista de desejos é onde você ainda vai gastar. | M |

## C. Avisos e checagem

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 88 | ⬜ | Contexto do menor preço dentro do aviso de promoção comum: campo opcional `low_price` no `Alert` preenchido com `historical_retail` do GG.deals quando a moeda bate, mostrado como "a R$ X do menor preço" na notificação e em Ofertas encontradas. Hoje `Alert` não tem esse campo (`src-tauri/src/watch.rs:91-113`) e `historical_retail` é lido só para julgar e descartado (`1573-1577`, `1599-1610`); `src/lib/alerts.ts:55` mostra só desconto e preço. Limites: só com chave do GG.deals e para itens consultados (orçamento de 500, item 78); sem o dado, mostra o texto atual; campo novo com `#[serde(default)]` e coluna nova em `alert_log` (migração em `migrate.rs`); não depende da chave ITAD. | Um "-35%" sem contexto não diz se vale a pena; você vê na própria notificação se está perto do mínimo histórico. | P |
| 89 | ⬜ | Avisar quando a checagem está parada: após 3+ checagens seguidas com erro, ou sem nenhum preço novo há mais de ~24 h (chave do GG.deals inválida ou sem cota, sessão da Steam bloqueada, rede), uma notificação única "DealScout não consegue checar preços desde {quando}" que abre Configurações; só reavisa depois de uma checagem boa. Hoje `run_and_emit` só emite `price-alerts` quando há alertas (`src-tauri/src/watch.rs:1684-1730`) e a falha vira só dica passiva da bandeja (`src/lib/trayTooltip.ts:26-32`); `price_at` já existe (`watch.rs:137-148`, `1399-1405`). Limites: não confundir com a pausa de 429 (item 85, já tem mensagem própria); um aviso por episódio; estado em `setting`, sem dados pessoais; texto en + pt-BR. | Com o app escondido na bandeja você pode ficar dias sem aviso achando que não há promoção, quando a checagem quebrou. | P |
| 92 | ⬜ | Regras de aviso separadas para DLCs e lista de desejos: piso próprio de desconto para DLCs (ex.: só promoção comum a partir de 50%; menor preço da história, grátis e lançamento continuam passando sempre), com "Igual à lista" como padrão para não mudar o comportamento. Hoje o piso e o "sempre avisar os N primeiros" valem igual para tudo: `src-tauri/src/watch.rs:1225-1237` (`alert_passes`), `1240` (`min_alert_discount`), `1599` (`alert.filter`), ~`1604` (`wishlist.contains`). Limites: mais um controle em Configurações (atrás de "Avançado"); testes de `alert_passes`; strings en + pt-BR. | São ~2.443 DLCs contra 689 itens da lista; numa promoção grande as DLCs dominam as notificações e escondem os jogos que você quer. | P-M |
| 94 | ⬜ | Aviso na virada da promoção sazonal ligado à agenda da checagem: (a) disparar uma checagem ~10-15 min depois do início de cada promoção, em vez de esperar até 6 h; (b) 24 h antes do fim (`saleEnd`) um aviso único "última chamada" com a contagem de itens da lista em promoção e no menor preço (último resumo, `onSale`/`atLow`). Hoje `ReminderKind` só tem `tomorrow`, `started` e `ongoing` (`src/lib/saleReminder.ts:13`), `src/lib/useSaleReminders.ts:31-45` só avisa o início, `api.checkNow` existe (`src/lib/api.ts:84`) e `next_due` só olha a última checagem + horas (`src-tauri/src/watch.rs` ~1341, `CheckSummary.on_sale/at_low`). Limites: a checagem extra respeita o 1,5 s e a pausa de 429 (85); calendário é manual, usar só eventos confirmados; não duplicar o aviso de início do 80; durante a promoção a Steam responde mais devagar; texto en + pt-BR. | O início e o fim das grandes promoções são quando você mais ganha (Inverno 2026 acaba em 04/01/2027): hoje o preço só é conferido até 6 h depois do começo e ninguém avisa que está acabando. | M |

## D. Lista de desejos e telas

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 90 | ⬜ | Lista de desejos com "Preço máximo" (`AmountInput`) e "Esconder 'em breve'", guardados com os filtros dela. Hoje filtra só desconto mínimo e menor preço: `src/pages/Wishlist.tsx:90-100`; a lógica pronta está em `src/lib/dlcView.ts:56-58` e `src/pages/MissingDlcs.tsx:167,230`, com as chaves i18n `filter.maxPrice` e `filter.hideComingSoon`. Limites: moeda da região da conta (BRL); definir a regra para itens sem preço (esconder ou manter); estado salvo antigo precisa de padrão ao carregar (`loadPref`); sem chamada nova à Steam. | A pergunta mais comum sobre 689 desejos é "o que posso comprar agora por até R$ 30"; itens "em breve" sem preço ficam misturados no meio. | P |
| 91 | ⬜ | Busca por nome e filtro por tipo de aviso (promoção, menor preço, grátis, mais barato fora, pacote, lançou) com contagem em Ofertas encontradas, e opcionalmente "Esconder silenciados". Hoje a tela mostra até 500 linhas só para rolar: `src/pages/Offers.tsx:22` (`rowKey`), `31-47` (rolagem), `62-109` (tabela sem busca), `84-87` (tipos); `src-tauri/src/watch.rs:981` (`LOG_KEEP`); `SearchBox` em `src/lib/ViewControls.tsx:279` e `HideMutedToggle` já existem. Limites: só mexe na exibição; a rolagem até a linha destacada pelo clique na notificação (`Offers.tsx:31-47`) deve limpar o filtro se ele esconder a linha; estado local, sem guardar; strings en + pt-BR. | Depois de uma promoção grande a lista tem centenas de avisos; você quer rever "o menor preço da história" ou "o jogo X" sem rolar 500 linhas. | P |

## E. Robustez e manutenção

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 93 | ⬜ | (1) No clique de "Atualizar e reiniciar", fazer um backup obrigatório antes do `downloadAndInstall` (pula se já houver um com menos de 1 h) e, se falhar, oferecer "atualizar mesmo assim". (2) Trocar a migração ad hoc por `PRAGMA user_version`, para o app recusar ou avisar sobre banco de versão maior que a conhecida e fazer backup antes de migração que altera dados. Hoje: `src/lib/useUpdater.ts:104-109` instala sem backup; `src-tauri/src/db.rs:25` (`DROP TABLE coupons`), `50-68` (`ADDED_COLUMNS`/`migrate`, sem `user_version`); `src-tauri/src/backup.rs:43` (intervalo diário), `439` (`run(force)`). Limites: soma alguns segundos ao clique; versão do esquema fixada na atual (0) sem quebrar bancos existentes; não protege contra bug que corrompe sem erro SQL, só dá um ponto de volta. | A atualização reinicia já na versão nova com o banco mexido; hoje a única proteção é o backup de até 1 dia atrás. | P-M |
| 96 | ⬜ | Segunda pasta para onde cada backup diário também é copiado (OneDrive, outro disco; campo de texto com o caminho) e botão "Restaurar de um backup" em Configurações, com confirmação e guardando o banco atual de lado como o `recover` já faz. Hoje o backup fica ao lado do banco (`src-tauri/src/backup.rs:6-17`, `225-227`) e a restauração só é automática em corrupção (`342`, `439`); `src/pages/Settings.tsx` só tem "Fazer backup agora" e "Abrir pasta"; não há `tauri-plugin-dialog` em `src-tauri/Cargo.toml` nem em `package.json`. Limites: o caminho da pasta é dado pessoal e não pode ir para o log nem para o diagnóstico (`diag.rs` precisa mascarar); restaurar com o app aberto exige fechar a conexão ou reiniciar; pasta de rede ou nuvem pode estar offline (falha só logada, nunca bloquear o backup local); não confundir com o 72, que fez o backup local. | Disco que falha ou Windows reinstalado leva o banco e os backups juntos, com silenciados e histórico que não dá para baixar de novo. | M |

---

## 🟡 Itens 76 e 75 — falta conferir no app
- **76:** a faixa mostra só as promoções sazonais (Inverno 2026 até 04/01, Primavera 18 a 25/03, Verão 24/06 a 08/07 de 2027); o calendário expandido inclui o Next Fest de junho e os 11 festivais temáticos. Datas da página oficial da Valve (Upcoming Steam Events); o Next Fest de fevereiro foi cancelado e a Promoção de Outono ainda não tem data, então ficaram de fora. Para atualizar, edite `src/lib/steamSales.ts` (instruções no topo do arquivo). Quando todas as datas passarem, a faixa pede atualização.
- **75:** só a tabela de cache é tocada; silenciados, histórico de avisos e de preço, linha de base dos avisos e configurações nunca. Também não apaga o que o app lê sem internet (`last:`, `watch:`, `owned:`, `wishlist:`, `price:`, `aug:`, `itad:id:`). Não roda junto com um backup.
- **Como testar:** em Melhores ofertas, veja a faixa (a Promoção de Inverno está em andamento) e clique em "Ver calendário". Em Configurações, card "Cache": tamanho do banco e "Limpar cache antigo agora" (deve remover 0 ou poucas entradas, porque o cache ainda é novo).

## 🟡 Item 73 — falta um caso real
- **O que está feito:** a checagem já avisava 100% de desconto como promoção comum (teste prova isso); agora vira um aviso único "Grátis agora: {nome}", primeiro na lista de avisos, gravado no histórico como "grátis". Jogos gratuitos de sempre não contam; silenciados não avisam; clicar no aviso abre "Ofertas encontradas" como os outros. O selo "Grátis agora" aparece na coluna de preço das três listas.
- **Como testar:** só aparece quando algum jogo da lista de desejos ou DLC ficar grátis por tempo limitado; aí confira o selo e o aviso.

## 🟡 Item 43 — falta conferir no app
- **O que faz:** clicar numa notificação do DealScout mostra a janela (mesmo escondida na bandeja) e leva ao lugar certo. Aviso de preço de um item só: aba "Ofertas encontradas", rolando até a linha mais nova daquele jogo e destacando por 3 s. Aviso de vários itens ou "Checar agora" da bandeja com achados: a aba "Ofertas encontradas". Fim do scan de DLCs: aba DLCs. O aviso de teste das Configurações só mostra a janela.
- **Limite do Windows:** o clique só é informado enquanto o aviso está visível. Depois que ele vai para a Central de Ações, clicar abre o app pelo Windows, mas o DealScout não é avisado e fica na aba em que estava. Aceito.
- **Como testar (versão instalada):** em Configurações, ligue os avisos e use "Checar agora" com algo em promoção (ou espere uma checagem), com a janela fechada na bandeja. Clique no aviso enquanto ele aparece: a janela abre em "Ofertas encontradas" com a linha destacada. Em desenvolvimento (`tauri dev`) o aviso aparece como PowerShell; teste o instalado.

## ◐ Item 36 — falta um caso real de "em breve"
- **O que está feito:** a consulta de detalhes da Steam traz a data de lançamento; DLCs e itens da lista de desejos não lançados mostram "Em breve" com a data (ou o texto da Steam), e pré-venda mostra o preço e "Pré-venda · Lança em …". Não entram em totais, pacotes, passes nem "Comparar todos". Há o filtro "Esconder 'em breve'". A checagem automática avisa "Lançou: {nome}" quando o item sai (primeira vez só anota; silenciado não avisa).
- **O que falta:** hoje nenhum item seu está "em breve" (0 de 4.392), então o selo e o aviso ainda não foram vistos num caso real.

## Já feito
Itens 1 a 28, 32, 37, 38, 41, 44 a 72, 74 e 79 a 84, 86 e 87 (o 29 segue em teste, acima; o 2 entrou no 45 e o 42 saiu junto com os cupons manuais). Os detalhes estão no histórico do git (`git log -- docs/recomendacoes.md`). O 74 (atualização automática) entrou na v0.2.0 e foi confirmado de ponta a ponta em 20/12/2026: o app 0.2.0 achou a v0.2.1, baixou, instalou e reabriu sozinho (como lançar: `docs/release.md`). O 79 (custo extra fora da Steam) e o 80 (aviso de promoção sazonal) vieram na v0.2.2, conferidos no app em 20/12/2026. O 81 (piso de desconto e modo por item) e o 82 (ordem e data da lista da Steam) vieram na v0.2.3, conferidos no app em 20/12/2026. O 83 (dica e "Ver ofertas" na bandeja) e o 84 (idade dos preços e "Atualizar preços") vieram na v0.2.4, conferidos no app em 21/12/2026. Descartados: 30, 34 e 35 (e preço-alvo e cupons manuais). O 86 (total e economia da lista de desejos e da seleção) e o 87 (seletor de avisos em cada DLC) entraram na v0.2.5 e foram conferidos no app em 21/12/2026.

## Números de referência (sua conta, 19/12/2026)
611 jogos · 363 com DLC · 4.462 DLCs · 2.021 possuídas · 2.443 faltando · lista de desejos com 689 itens · primeiro scan de uns 76 min.
