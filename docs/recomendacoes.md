# DealScout — Recomendações

Refeita em 21/12/2026: saiu tudo o que já foi feito (os detalhes estão no histórico do git) e entrou uma lista nova, do 67 ao 76, escolhida para o que você mais quer: não perder oferta boa e saber onde está mais barato. Cada ideia nova foi conferida no código atual.
Legenda: ⬜ a fazer · 🟡 feito, falta testar · ◐ parte feita · ⏸ adiado. Esforço: P pequeno · M médio · G grande. Os números são fixos e nunca são reaproveitados; use-os para pedir ("faz a 74 e a 76").

## ⭐ Minha recomendação: fazer nesta ordem

| Ordem | Nº | O quê | Por que nessa posição |
|---|---|---|---|
| 1º | **74** | Instalar a v0.2.0 à mão (última vez) e ver o card "Atualizações" | A v0.2.0 já está publicada; a partir dela o app se atualiza sozinho. |
| 2º | **29 + 43** | Testar juntos os avisos, a bandeja e o clique na notificação | Já está pronto; é o mesmo teste (esperar uma checagem com algo em promoção e clicar no aviso). Falta só você confirmar. |
| 3º | **73** | Ver "Grátis agora" num caso real | Já está pronto; aparece sozinho quando algum item ficar grátis por tempo limitado. |
| 4º | **76 + 75** | Testar no app: calendário de promoções e limpeza do cache | Já está pronto; falta você conferir. |
| 5º | **36, 31, 40** | Conferir no app os itens parciais | Esperam um caso real: DLC "em breve" (36), 2+ dias de histórico para o gráfico (31) e preço de DLC no GG.deals (40). |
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
| 74 | 🟡 | O app procura versão nova 20 s depois de abrir e a cada 24 h, avisa (notificação e faixa no topo) e só atualiza quando você clica em "Atualizar e reiniciar"; card "Atualizações" em Configurações. As versões vêm do GitHub Releases, assinadas. Desligado até a chave pública entrar no `tauri.conf.json`. | Cada versão nova chega sozinha, sem instalar à mão. |
| 36 | ◐ | DLCs e itens da lista de desejos "em breve", com data de lançamento, e aviso "Lançou: {nome}". Falta ver o selo num caso real. | Você sabe de DLCs que vão sair. |
| 31 | ◐ | Gráfico de histórico de preço no Comparar. Só aparece com 2+ dias de preço guardado. | Mostra se a promoção é boa de verdade. |
| 40 | ◐ | Conferir se o GG.deals traz preço de DLCs (a região BR já foi confirmada). | Confirma o formato real. |

## B. Comparar preços

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 39 | ⬜ | Quando o IsThereAnyDeal reabrir o cadastro (previsto para o 1º trimestre de 2027), criar a chave e testar com dados reais. O código está pronto. **Ao ligar, remover o Augmented Steam provisório (item 66: procurar "item 66" no código; apagar `sources/augmented.rs` e as fixtures `augmented_*.json`).** | Liga o preço em cada loja e os cupons automáticos das lojas. | P |
| 33 | ⏸ | Listas de desejos do GOG e da Epic. | Adiado pelo dono em 21/12/2026: fica para o futuro. | G |

---

## 🟡 Item 74 — falta ligar (passos seus)
- **O que está pronto:** plugins de atualização, card "Atualizações" (versão atual, "Procurar atualizações", notas da versão, "Atualizar e reiniciar" com progresso), faixa no topo e notificação uma vez por versão (clique abre as Configurações). Nunca atualiza sem o seu clique. O `release.yml` assina com a chave, gera o `latest.json` e as notas a partir dos commits, e falha se a versão da tag não bater com os 3 arquivos ou se a chave pública ainda for o marcador. O build local continua sem chave (a geração dos arquivos de atualização fica em `tauri.conf.release.json`, usado só no GitHub).
- **Varredura antes de abrir o repositório (20/12/2026):** 86 commits de todos os branches, sem chave de API, chave privada, token, `.env`/`.key`/`.db`, SteamID real, e-mail (só o `noreply` do GitHub) nem caminho da sua máquina. Único ponto de atenção: a captura de tela `docs/images/best-deals.png` mostra 8 ofertas da lista de desejos (sem nome, SteamID nem caminho).
- **Feito em 20/12/2026:** chave gerada pelo dono (fica só na máquina dele) e chave pública no `tauri.conf.json`; versão subiu para 0.2.0 nos 3 arquivos.
- **Feito em 20/12/2026:** secrets criados, repositório público e v0.2.0 lançada (tag, build assinado no GitHub e release publicado). O `latest.json` público responde com a versão 0.2.0.
- **O que falta:** instalar a v0.2.0 à mão uma última vez (https://github.com/Rakjsu/DealScout/releases/tag/v0.2.0) e conferir o card "Atualizações" ("Você está na versão mais recente"). A atualização de verdade só dá para ver na próxima versão (v0.2.1 ou v0.3.0).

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
Itens 1 a 28, 32, 37, 38, 41, 44 a 72 (o 29 segue em teste, acima; o 2 entrou no 45 e o 42 saiu junto com os cupons manuais). Os detalhes estão no histórico do git (`git log -- docs/recomendacoes.md`). Descartados: 30, 34 e 35 (e preço-alvo e cupons manuais).

## Números de referência (sua conta, 19/12/2026)
611 jogos · 363 com DLC · 4.462 DLCs · 2.021 possuídas · 2.443 faltando · lista de desejos com 689 itens · primeiro scan de uns 76 min.
