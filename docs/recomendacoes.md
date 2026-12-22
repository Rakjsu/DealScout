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
| 5º | **88 + 89** | Ver no app: "a R$ X do menor preço" num aviso de promoção, e o aviso de checagem parada (só num caso real: sem rede ou chave inválida por um tempo) | Já instalado: a v0.2.6 atualizou e abriu bem em 21/12/2026. Falta ver o 88 no próximo aviso de promoção de item com dado do GG.deals; o 89 só quando a checagem quebrar. |
| 6º | **93** | Ver o backup que roda ao clicar em "Atualizar e reiniciar" | Já está pronto e instalado (v0.2.8). Só aparece na próxima atualização, porque quem faz o backup é a versão que já está no PC. |
| 7º | **94 + 97 + 98** | Ver o aviso "Última chamada" da Promoção de Inverno em 03/01/2027; a checagem na virada, na Promoção de Primavera (18/03/2027); e as linhas `update:` no log na próxima atualização | Já está pronto; cada parte aparece sozinha na sua data. O 97 é um caso raro, sem o que testar. |
| 8º | **73** | Ver "Grátis agora" num caso real | Já está pronto; aparece sozinho quando algum item ficar grátis por tempo limitado. |
| 9º | **100 a 103** | Listas rápidas e compactas: velocidade, linha, topo e comparação | Maior ganho de uso diário; o protótipo já existe e as quatro partes mexem nos mesmos arquivos. |
| 10º | **104 + 106** | Configurações reorganizada e acessibilidade | Também já tem protótipo; separado porque mexe em outra tela. |
| 11º | **99** | Contagem certa de "no menor preço" na bandeja | Número errado na tela; esforço pequeno e sem consulta extra. |
| 12º | **105** | DLCs com os jogos recolhidos | Muda o padrão da tela: decidir depois de usar o 100 a 103. |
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
| 88 | 🟡 | O aviso de promoção comum (e a linha em Ofertas encontradas) mostra quanto o preço está acima do menor preço da história: "a R$ 5,00 do menor preço". Vem do GG.deals, só quando a moeda bate e o item foi consultado; sem o dado, o texto é o de antes. Campo `low_price` no aviso e coluna nova em `alert_log` (bancos antigos ganham a coluna sozinhos). | Um "-35%" sem contexto não diz se vale a pena; agora você vê na notificação se está perto do mínimo. |
| 89 | 🟡 | Se a checagem para de funcionar (3 falhas seguidas espalhadas por pelo menos 30 min, ou 2 falhas com o último preço novo há mais de 24 h), sai uma notificação única "DealScout não consegue checar preços desde {quando}" que abre Configurações. Só avisa de novo depois de uma checagem boa. A pausa da Steam (85), lista vazia e cliques seguidos em "Verificar agora" não disparam. Estado na setting `stall_state`. | Com o app na bandeja você não fica dias achando que não há promoção quando a checagem quebrou. |
| 93 | 🟡 | "Atualizar e reiniciar" faz um backup antes de instalar (pula se houver um bom com menos de 1 h). Se falhar, não instala, avisa e oferece "Atualizar mesmo assim". Essas cópias ficam num grupo próprio (`-update`, as 3 últimas), sem empurrar as diárias nem as do botão. O banco agora tem número de versão (`user_version` = 1): antes de mudar a estrutura o app guarda uma cópia, e um banco usado por versão mais nova não é aberto nem alterado, com uma mensagem explicando. | Um ponto de volta exato a cada atualização, em vez de um backup de até 1 dia atrás. |
| 94 | 🟡 | (a) Quando uma promoção sazonal começa, a checagem automática roda uns 12 min depois do início, com preços novos, em vez de esperar o intervalo normal; respeita a pausa da Steam (85) e aparece em "próxima checagem". (b) Nas últimas 24 h sai um aviso único: "Última chamada: {promoção} acaba em {data e hora}", com quantos itens da lista de desejos estão em promoção (só se a última checagem foi completa e tem menos de 24 h). Segue o mesmo interruptor do aviso de início. | O início e o fim das grandes promoções são quando você mais ganha. |
| 97 | 🟡 | O clique numa notificação vale por 1 minuto. Se o jogo não aparecer em Ofertas encontradas nesse prazo, o pedido é descartado, em vez de limpar os filtros e rolar a tela muito depois. | A tela não muda sem você ter clicado. |
| 98 | 🟡 | O log do app registra a atualização: versão encontrada, clique, backup, início da instalação e o motivo de cada falha, sem pastas, SteamID nem chaves. Uma falha repetida (sem internet) aparece uma vez só. | Quando uma atualização não acontece, dá para saber o motivo pelo log. |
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
| 99 | ⬜ | Contar certo os itens "no menor preço" na dica da bandeja (83). Hoje o número sai baixo: `at_low` só conta item cujo histórico foi consultado naquela checagem, e quem já avisou "menor preço" não é consultado de novo (`src-tauri/src/watch.rs`, `cands` e `sale_flags`). `low_notified` não serve para corrigir, porque também fica ligado sem histórico e não desliga se o preço subir no meio da promoção. Caminho: guardar o menor preço conhecido de cada item (o do GG.deals já vem na consulta) e comparar com ele, sem gastar mais consultas. Com o número certo, ele pode entrar na "Última chamada" (94). | A dica diz "3 no menor preço" quando podem ser mais. | P-M |

## D. Lista de desejos e telas

Avaliação de layout e velocidade de 21/12/2026, na versão de produção com backend simulado (689 desejos, 2.443 DLCs, janela de 1100x720). Há um protótipo dos itens 100 a 104 no ramo local `prototipo-layout` (não revisado, não lançar).

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 100 | ⬜ | Velocidade: Lista de desejos e Ofertas desenham 100 linhas por vez e DLCs 25 jogos, com "Mostrar mais" (como Melhores ofertas já faz); `memo` nas duas telas que ficam montadas escondidas (`src/App.tsx`); `useDeferredValue` na busca; `content-visibility` nos grupos. Totais, "Comparar todos" e filtros continuam sobre a lista inteira. Cuidados: "Mostrar mais" não pode voltar ao início ao ocultar um jogo; o clique na notificação precisa desenhar até a linha; conferir no WebView2. | Medido: abrir Lista 400 → 50 ms, DLCs 813 → 28 ms, Ofertas 495 → 25 ms; digitar na busca das DLCs de até 566 → 35 ms por tecla; elementos na tela 34.828 → 5.111. | M |
| 101 | ⬜ | Linha compacta: Steam, Avisos e Comparar lado a lado, em vez de empilhados, nas quatro listas. Cuidados: o texto do seletor não pode ficar cortado nem vago ("todas"), e falta respiro entre o desconto e o botão nas DLCs. | Linha de 107 → 58 px: quase o dobro de itens na tela. | M |
| 102 | ⬜ | Topo compacto: estado, promoção e resumo em menos linhas; filtros raros dentro de "Mais filtros (n)"; barra de filtros fixa ao rolar; rótulos claros para os botões de atualizar. Cuidados: manter à vista o aviso de que o total cobre só os primeiros 1.000; ordem do Tab igual à da tela; barra fixa com até 120 px. | 1ª oferta sobe de 549 → 274 px em Melhores ofertas, 379 → 247 na Lista, 355 → 218 nas DLCs. | M |
| 103 | ⬜ | A tabela depois de "Comparar todos" cabe na janela, em qualquer largura, e o resumo ocupa menos linhas. | Hoje as últimas colunas e os botões ficam cortados em 1100 px. | P-M |
| 104 | ⬜ | Configurações com índice lateral, campos em duas colunas e textos longos em "Saiba mais". Cuidados: deixar claro que "Salvar" vale só para Conta e chaves; menos "Saiba mais" repetidos. | 3.531 → 1.914 px: de quase 5 telas para menos de 3. | M |
| 105 | ⬜ | DLCs que faltam com os jogos recolhidos em uma linha cada (nome, quantas faltam, maior desconto, total), "Expandir todos" e preferência guardada; ações do grupo num menu. Muda o padrão da tela, por isso depende do dono. | De cerca de 1 para 10 jogos por tela. | M |
| 106 | ⬜ | Acessibilidade e janela estreita: nome do jogo no rótulo dos botões, títulos para leitor de tela, borda dos campos mais visível (hoje 1,8:1), tamanho mínimo da janela (`tauri.conf.json`) e as cinco abas inteiras em 760 px. | Hoje a aba Configurações aparece cortada em janela estreita. | P |

## E. Robustez e manutenção

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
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
Itens 1 a 28, 32, 37, 38, 41, 44 a 72, 74 e 79 a 84, 86, 87 e 90 a 92 (o 29 segue em teste, acima; o 2 entrou no 45 e o 42 saiu junto com os cupons manuais). Os detalhes estão no histórico do git (`git log -- docs/recomendacoes.md`). O 74 (atualização automática) entrou na v0.2.0 e foi confirmado de ponta a ponta em 20/12/2026: o app 0.2.0 achou a v0.2.1, baixou, instalou e reabriu sozinho (como lançar: `docs/release.md`). O 79 (custo extra fora da Steam) e o 80 (aviso de promoção sazonal) vieram na v0.2.2, conferidos no app em 20/12/2026. O 81 (piso de desconto e modo por item) e o 82 (ordem e data da lista da Steam) vieram na v0.2.3, conferidos no app em 20/12/2026. O 83 (dica e "Ver ofertas" na bandeja) e o 84 (idade dos preços e "Atualizar preços") vieram na v0.2.4, conferidos no app em 21/12/2026. Descartados: 30, 34 e 35 (e preço-alvo e cupons manuais). O 86 (total e economia da lista de desejos e da seleção) e o 87 (seletor de avisos em cada DLC) entraram na v0.2.5 e foram conferidos no app em 21/12/2026. O 90 (preço máximo e esconder "em breve" na Lista de desejos) e o 91 (busca, tipo de aviso e silenciados em Ofertas encontradas) entraram na v0.2.7 e foram conferidos no app em 21/12/2026. O 92 (desconto mínimo próprio para DLCs) entrou na v0.2.8 e foi conferido no app em 21/12/2026.

## Números de referência (sua conta, 19/12/2026)
611 jogos · 363 com DLC · 4.462 DLCs · 2.021 possuídas · 2.443 faltando · lista de desejos com 689 itens · primeiro scan de uns 76 min.
