# DealScout — Recomendações

Refeita em 22/12/2026 (4ª vez), depois da v0.4.0: entraram os itens 108 a 116, conferidos no código atual e com os números reais de uso.
Legenda: ⬜ a fazer · 🟡 feito, falta testar · ◐ parte feita · ⏸ adiado. Esforço: P pequeno · M médio · G grande. Os números são fixos e nunca são reaproveitados; use-os para pedir ("faz a 77 e a 79").

## ⭐ Minha recomendação: fazer nesta ordem

| Ordem | Nº | O quê | Por que nessa posição |
|---|---|---|---|
| 1º | **29 + 43** | Testar juntos os avisos, a bandeja e o clique na notificação | Já está pronto; é o mesmo teste (esperar uma checagem com algo em promoção e clicar no aviso). Falta só você confirmar. |
| 2º | **76 + 75** | Testar no app: calendário de promoções e limpeza do cache | Já está pronto; falta você conferir. |
| 3º | **77 + 78** | Ver no app: aviso de menor preço de jogo recém-adicionado e a linha "N promoções sem checar o menor preço" | Já está pronto; aparece sozinho com o uso (melhor numa promoção grande). |
| 4º | **85** | Ver o aviso "A Steam limitou as consultas; retomo às HH:MM" num caso real | Já está pronto; só aparece se a Steam limitar as consultas. |
| 5º | **88 + 89** | Ver no app: "a R$ X do menor preço" num aviso de promoção, e o aviso de checagem parada (só num caso real: sem rede ou chave inválida por um tempo) | Já instalado: a v0.2.6 atualizou e abriu bem em 21/12/2026. Falta ver o 88 no próximo aviso de promoção de item com dado do GG.deals; o 89 só quando a checagem quebrar. |
| 6º | **94 + 97 + 98** | Ver o aviso "Última chamada" da Promoção de Inverno em 03/01/2027 (agora também diz quantos dos itens marcados em "Vou comprar" ainda estão em promoção); a checagem na virada, na Promoção de Primavera (18/03/2027); e as linhas `update:` no log na próxima atualização | Já está pronto; cada parte aparece sozinha na sua data. O 97 é um caso raro, sem o que testar. |
| 7º | **110 + 111** | Ver no app: comparar, deixar o app aberto mais de 6 h e ver "há N h" embaixo do preço de fora (e "Comparar todos" renovando); a faixa da verificação velha, 14 dias depois da última verificação | Já instalado: a v0.5.1 atualizou e funcionou em 22/12/2026. Falta ver as duas partes que dependem do tempo; aparecem sozinhas. |
| 8º | **73** | Ver "Grátis agora" num caso real | Já está pronto; aparece sozinho quando algum item ficar grátis por tempo limitado. |
| 9º | **119 + 120** | Ver no app: "Comparar todos" e conferir que DLC de loja que não ativa na Steam mostra o aviso, sem economia; clicar em "Já tenho" numa DLC que você tem, usar "Desfazer" e, depois, "Ver" no resumo e "Não tenho" | Publicado na v0.7.0 (26/12/2026); falta ver no app. |
| 10º | **121** | Conferir só o que você já tem, em segundos | Hoje uma DLC comprada só sai da lista na próxima verificação completa. |
| 11º | **36, 31, 40** | Conferir no app os itens parciais | Esperam um caso real: DLC "em breve" (36), 2+ dias de histórico para o gráfico (31) e preço de DLC no GG.deals (40). |
| Espera | **39** | Chave do IsThereAnyDeal | Depende do cadastro reabrir (1º trimestre de 2027). |
| Espera | **118** | Preço direto da Nuuvem | Só se a Nuuvem aprovar o acesso à API (pedido ao suporte dela). |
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
| 88 | 🟡 | O aviso de promoção comum (e a linha em Ofertas encontradas) mostra quanto o preço está acima do menor preço da história: "a R$ 5,00 do menor preço". Vem do GG.deals, só quando a moeda bate e o item foi consultado; sem o dado, o texto é o de antes. Campo `low_price` no aviso e coluna nova em `alert_log` (bancos antigos ganham a coluna sozinhos). | Um "-35%" sem contexto não diz se vale a pena; agora você vê na notificação se está perto do mínimo. |
| 89 | 🟡 | Se a checagem para de funcionar (3 falhas seguidas espalhadas por pelo menos 30 min, ou 2 falhas com o último preço novo há mais de 24 h), sai uma notificação única "DealScout não consegue checar preços desde {quando}" que abre Configurações. Só avisa de novo depois de uma checagem boa. A pausa da Steam (85), lista vazia e cliques seguidos em "Verificar agora" não disparam. Estado na setting `stall_state`. | Com o app na bandeja você não fica dias achando que não há promoção quando a checagem quebrou. |
| 94 | 🟡 | (a) Quando uma promoção sazonal começa, a checagem automática roda uns 12 min depois do início, com preços novos, em vez de esperar o intervalo normal; respeita a pausa da Steam (85) e aparece em "próxima checagem". (b) Nas últimas 24 h sai um aviso único: "Última chamada: {promoção} acaba em {data e hora}", com quantos itens da lista de desejos estão em promoção (só se a última checagem foi completa e tem menos de 24 h). Segue o mesmo interruptor do aviso de início. | O início e o fim das grandes promoções são quando você mais ganha. |
| 97 | 🟡 | O clique numa notificação vale por 1 minuto. Se o jogo não aparecer em Ofertas encontradas nesse prazo, o pedido é descartado, em vez de limpar os filtros e rolar a tela muito depois. | A tela não muda sem você ter clicado. |
| 98 | 🟡 | O log do app registra a atualização: versão encontrada, clique, backup, início da instalação e o motivo de cada falha, sem pastas, SteamID nem chaves. Uma falha repetida (sem internet) aparece uma vez só. | Quando uma atualização não acontece, dá para saber o motivo pelo log. |
| 119 | 🟡 | Para DLC, a oferta de loja que não ativa na Steam (Epic, Microsoft, EA, Ubisoft, GOG) não conta mais como economia: nem nos preços e totais, nem no filtro, na ordenação ou no aviso "mais barato fora da Steam". O GG.deals não diz a loja, então, quando o preço dele é igual ao de uma dessas ofertas, também fica de fora. A linha continua dizendo a loja, o preço e "não serve no jogo da Steam", e os detalhes do total dizem quantos itens são assim. Jogos não mudam. | A economia mostrada passa a ser só a que serve no jogo que você tem: na medição de 26/12/2026, 140 das 188 DLCs mais baratas fora da Steam eram de lojas que não ativam nela. |
| 120 | 🟡 | Botão "Já tenho" nas DLCs das três listas: um clique tira a DLC das listas, dos totais, do "Comparar todos" e dos avisos, com "Desfazer" na hora. O resumo das listas mostra "N marcadas como “Já tenho”", com "Ver" e "Não tenho" para voltar atrás. Na Steam nada muda. Marcar as DLCs não marca o passe que as contém. Também corrigida uma rolagem lateral de 9 px em Melhores ofertas na janela mais estreita. | A Steam não registra como sua toda DLC que você tem (a que veio numa edição, ou foi ativada em outro lugar); antes ela ficava na lista para sempre. |
| 110 | 🟡 | Passados 14 dias da última verificação de DLCs, Melhores ofertas e a aba DLCs que faltam mostram uma faixa: há quantos dias foi, que DLC nova não aparece, que DLC comprada pode continuar na lista e que os avisos de pacotes de DLC estão parados. Em Melhores ofertas há o atalho para a aba e "Lembrar em 7 dias". A verificação continua manual; o prazo vem de um lugar só (`BUNDLE_SCAN_MAX_AGE`). | Antes o app parava de avisar sobre pacotes depois de 14 dias sem dizer nada. |
| 111 | 🟡 | O preço de outra loja com mais de 6 h mostra a idade embaixo ("há 2 d"), uma linha diz quantos estão assim, e "Comparar todos" volta a buscar só esses. O aviso "mais barato fora da Steam" diz de quando é o preço ("preço de 22/12 14:30"). | "Comparar todos" pulava tudo o que já tinha sido comparado: com o app dias na bandeja, os preços de fora ficavam velhos sem aviso e sem jeito de renovar todos. |
| 36 | ◐ | DLCs e itens da lista de desejos "em breve", com data de lançamento, e aviso "Lançou: {nome}". Falta ver o selo num caso real. | Você sabe de DLCs que vão sair. |
| 31 | ◐ | Gráfico de histórico de preço no Comparar. Só aparece com 2+ dias de preço guardado. | Mostra se a promoção é boa de verdade. |
| 40 | ◐ | Conferir se o GG.deals traz preço de DLCs (a região BR já foi confirmada). | Confirma o formato real. |

## B. Comparar preços

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 39 | ⬜ | Quando o IsThereAnyDeal reabrir o cadastro (previsto para o 1º trimestre de 2027), criar a chave e testar com dados reais. O código está pronto. **Ao ligar, remover o Augmented Steam provisório (item 66: procurar "item 66" no código; apagar `sources/augmented.rs` e as fixtures `augmented_*.json`).** | Liga o preço em cada loja e os cupons automáticos das lojas. | P |
| 118 | ⏸ | Preço direto da Nuuvem pela API oficial (`https://api.nuuvem.com/v3/br/products`): preço em reais, preço cheio, validade da promoção e o número do jogo na Steam (`steam_app_id`). Está em beta e só para parceiros aprovados; o acesso é pedido ao suporte da Nuuvem e a chave é criada na conta. Não busca por jogo: seria preciso baixar o catálogo em páginas de 50 e atualizar só o que mudou. | Mostrar o preço da Nuuvem mesmo quando ela não é a mais barata. Depende de a Nuuvem aprovar o dono. O item 39 (IsThereAnyDeal) deve cobrir a Nuuvem e as outras lojas de uma vez, a partir de 2027. | M-G |
| 121 | ⬜ | Botão para perguntar de novo à Steam só quais DLCs da lista já são suas, sem refazer a verificação completa. A pergunta sobre 2.579 DLCs levou 4 segundos (26/12/2026). Precisa da Steam aberta neste PC. | DLC comprada sai da lista na hora. | P |
| 33 | ⏸ | Listas de desejos do GOG e da Epic. | Adiado pelo dono em 21/12/2026: fica para o futuro. | G |

## C. Avisos e checagem

Nada pendente aqui agora.

## D. Lista de desejos e telas

Avaliação de layout e velocidade de 21/12/2026, na versão de produção com backend simulado (689 desejos, 2.443 DLCs, janela de 1100x720). Os itens 100 a 104 e 106 saíram na v0.3.0.

Nada pendente aqui agora.

## E. Robustez e manutenção

Nada pendente aqui agora.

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

## Avaliadas e deixadas de fora (22/12/2026)

- **"Compre agora" ou "espere"** e frequência de promoção: o app tem 3 dias de histórico próprio; seria palpite. Reabrir com 60 dias ou mais.
- **Descobrir DLCs novas sem a busca manual:** sem verificar a posse, avisaria de DLC que você já tem.
- **Avisar só em um PC:** já dá, desligando "Mostrar notificações" no outro.
- **Aviso no celular:** exigiria mandar seus dados a um serviço de fora e não funciona com o PC desligado.
- **Juntar os dois PCs em vez de restaurar:** ainda não há silenciados nem ajustes diferentes para juntar.
- **Diário de compras:** o app não sabe quanto você pagou nem se comprou.

## Já feito
Itens 1 a 28, 32, 37, 38, 41, 44 a 72, 74 e 79 a 84, 86, 87, 90 a 93, 95, 96, 99 a 109 e 112 a 117 (o 29 segue em teste, acima; o 2 entrou no 45 e o 42 saiu junto com os cupons manuais). Os detalhes estão no histórico do git (`git log -- docs/recomendacoes.md`). O 74 (atualização automática) entrou na v0.2.0 e foi confirmado de ponta a ponta em 20/12/2026: o app 0.2.0 achou a v0.2.1, baixou, instalou e reabriu sozinho (como lançar: `docs/release.md`). O 79 (custo extra fora da Steam) e o 80 (aviso de promoção sazonal) vieram na v0.2.2, conferidos no app em 20/12/2026. O 81 (piso de desconto e modo por item) e o 82 (ordem e data da lista da Steam) vieram na v0.2.3, conferidos no app em 20/12/2026. O 83 (dica e "Ver ofertas" na bandeja) e o 84 (idade dos preços e "Atualizar preços") vieram na v0.2.4, conferidos no app em 21/12/2026. Descartados: 30, 34 e 35 (e preço-alvo e cupons manuais). O 86 (total e economia da lista de desejos e da seleção) e o 87 (seletor de avisos em cada DLC) entraram na v0.2.5 e foram conferidos no app em 21/12/2026. O 90 (preço máximo e esconder "em breve" na Lista de desejos) e o 91 (busca, tipo de aviso e silenciados em Ofertas encontradas) entraram na v0.2.7 e foram conferidos no app em 21/12/2026. O 92 (desconto mínimo próprio para DLCs) entrou na v0.2.8 e foi conferido no app em 21/12/2026. O 93 (backup antes de atualizar e versão do banco) entrou na v0.2.8, e o layout novo (100 a 104 e 106: listas rápidas e compactas, topo, comparação, Configurações e acessibilidade) na v0.3.0; conferidos no app em 21/12/2026. O 99 (contagem certa de "no menor preço") e o 105 (DLCs com um jogo por linha) entraram na v0.3.1 e foram conferidos no app em 22/12/2026. O 95 (pacotes da Steam para a lista de desejos) e o 96 (segunda pasta de backup e restaurar pela tela) entraram na v0.4.0 e foram conferidos no app em 22/12/2026. Manutenção em 22/12/2026: TypeScript 7, jsdom 31 e as ações do GitHub (checkout 7, setup-node 7, gitleaks 3, tauri-action 1) atualizadas depois de um lançamento de ensaio. O 108 (todos os desejos comparados com outras lojas, em rodízio) e o 109 (lista de desejos em dia pela checagem) entraram na v0.4.1, a primeira montada com essas ferramentas, e foram conferidos no app em 22/12/2026. O 112 ("Vou comprar" guardado) e o 113 (orçamento que escolhe o que cabe no valor) entraram na v0.5.0 e foram conferidos no app em 22/12/2026. O 114 (lembrete 90 dias antes de o calendário de promoções acabar, `.github/workflows/sales-calendar.yml`) e o 115 (bloqueio de chaves e senhas, alertas de segurança do Dependabot, descrição, assuntos e `SECURITY.md`) são do repositório, sem versão nova do app, feitos em 22/12/2026. O 116 (testes da checagem em `src-tauri/src/watch/tests.rs`, sem mudar o app) foi feito em 23/12/2026. O 107 (janela estreita sem rolagem lateral nem controle cortado, e índice de Configurações marcando todas as seções) e o 117 (nome da loja, onde a chave ativa e cupom na linha comparada) entraram na v0.6.0 e foram confirmados no app pelo dono em 26/12/2026.

## Números de referência (sua conta, 19/12/2026)
611 jogos · 363 com DLC · 4.462 DLCs · 2.021 possuídas · 2.443 faltando · lista de desejos com 689 itens · primeiro scan de uns 76 min.
