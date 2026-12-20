# DealScout — Recomendações

Refeita em 21/12/2026: saiu tudo o que já foi feito (os detalhes estão no histórico do git) e entrou uma lista nova, do 67 ao 76, escolhida para o que você mais quer: não perder oferta boa e saber onde está mais barato. Cada ideia nova foi conferida no código atual.
Legenda: ⬜ a fazer · 🟡 feito, falta testar · ◐ parte feita · ⏸ adiado. Esforço: P pequeno · M médio · G grande. Os números são fixos e nunca são reaproveitados; use-os para pedir ("faz a 71 e a 73").

## ⭐ Minha recomendação: fazer nesta ordem

| Ordem | Nº | O quê | Por que nessa posição |
|---|---|---|---|
| 1º | **29 + 43** | Testar juntos os avisos, a bandeja e o clique na notificação | Já está pronto; é o mesmo teste (esperar uma checagem com algo em promoção e clicar no aviso). Falta só você confirmar. |
| 2º | **71 + 73** | Testar no app: comparar fora da Steam em Melhores ofertas e "Grátis agora" | Já está pronto; falta você conferir. |
| 3º | **72** | Backup do banco e checagem de integridade | Silenciados, histórico de avisos e histórico de preço não dá para baixar de novo. |
| 4º | **36, 31, 40** | Conferir no app os itens parciais | Esperam um caso real: DLC "em breve" (36), 2+ dias de histórico para o gráfico (31) e preço de DLC no GG.deals (40). |
| 5º | **74** | Atualização automática do app | Só compensa quando houver versões públicas com frequência; exige guardar uma chave de assinatura. |
| 6º | **76** | Calendário de promoções da Steam | Ajuda na decisão "compro agora ou espero"; lista mantida à mão. |
| 7º | **75** | Limpeza automática do cache | Ganho lento e baixo; fica por último. |
| Espera | **39** | Chave do IsThereAnyDeal | Depende do cadastro reabrir (1º trimestre de 2027). |
| Futuro | **33** | Listas de desejos do GOG e da Epic | Adiado pelo dono. |

---

## A. Para testar e conferir no app

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 29 | 🟡 | Checagem a cada 6 h, avisos de promoção e de menor preço da história, bandeja. Falta o seu teste. | Não perder oferta com o app escondido. |
| 43 | 🟡 | Clicar na notificação traz o app para a frente, no item certo de "Ofertas encontradas", na própria lista (vários itens) ou na aba DLCs (fim do scan). Falta conferir no app instalado. | Vai direto para a oferta. |
| 71 | 🟡 | Melhores ofertas ganhou "Comparar todos", as colunas de melhor loja oficial, economia e keyshop, o filtro "Mais barato fora da Steam" e a ordenação "Maior economia fora da Steam primeiro" (aparecem depois do "Comparar todos"). Falta conferir no app. | Mostra onde está mais barato entre as promoções de hoje. |
| 73 | 🟡 | Item com 100% de desconto (e preço base acima de zero) ganha o selo "Grátis agora" nas listas e um aviso próprio "Grátis agora: {nome}" no lugar do aviso de promoção (sem aviso duplicado). Antes já disparava, mas como promoção comum. Falta um caso real. | O jogo grátis por tempo limitado não passa batido. |
| 36 | ◐ | DLCs e itens da lista de desejos "em breve", com data de lançamento, e aviso "Lançou: {nome}". Falta ver o selo num caso real. | Você sabe de DLCs que vão sair. |
| 31 | ◐ | Gráfico de histórico de preço no Comparar. Só aparece com 2+ dias de preço guardado. | Mostra se a promoção é boa de verdade. |
| 40 | ◐ | Conferir se o GG.deals traz preço de DLCs (a região BR já foi confirmada). | Confirma o formato real. |

## B. Uso no dia a dia

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 76 | ⬜ | Calendário de promoções da Steam embutido no app, editável à mão (ex.: "Promoção de Primavera, 18-25 mar"), mostrado em Melhores ofertas. As datas de 2027 ainda precisam ser conferidas nas fontes oficiais antes de entrar (outono e inverno ainda indefinidos). Sem raspagem: a lista é mantida à mão. | Ajuda na decisão "compro agora ou espero a promoção". | P |

## C. Avisos e checagem de preços

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 72 | ⬜ | Cópia diária do banco (últimas 3-5) e checagem de integridade ao abrir; se estiver corrompido, avisa e restaura a mais recente. Botão "Fazer backup agora". Não há `integrity_check`, `user_version` nem backup em `src-tauri/src`. | Protege silenciados, histórico de avisos e histórico de preço, que o app constrói e não dá para baixar de novo. | M |
| 75 | ⬜ | Uma vez por dia apaga do cache as entradas antigas e as de jogos que saíram da lista, e mostra o tamanho do banco em Configurações. Não há `DELETE` de expiração do cache em `db.rs`, só apagar por chave. | O banco não cresce sem fim nem deixa a abertura lenta com o tempo. | P-M |

## D. Comparar preços

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 39 | ⬜ | Quando o IsThereAnyDeal reabrir o cadastro (previsto para o 1º trimestre de 2027), criar a chave e testar com dados reais. O código está pronto. **Ao ligar, remover o Augmented Steam provisório (item 66: procurar "item 66" no código; apagar `sources/augmented.rs` e as fixtures `augmented_*.json`).** | Liga o preço em cada loja e os cupons automáticos das lojas. | P |
| 33 | ⏸ | Listas de desejos do GOG e da Epic. | Adiado pelo dono em 21/12/2026: fica para o futuro. | G |

## E. Distribuição

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 74 | ⬜ | O app avisa que há versão nova e se atualiza a partir do GitHub Releases. Não há plugin de updater no `Cargo.toml` nem no `tauri.conf.json`, e o README manda baixar dos Releases. Exige guardar uma chave de assinatura com cuidado; só compensa se for publicar versões com frequência. | O app fica meses na bandeja; cada correção deixa de pedir o instalador à mão. | M |

---

## 🟡 Itens 71 e 73 — falta conferir no app
- **71:** em Melhores ofertas, clique em "Comparar todos" (mesmos limites e cache da Lista de desejos). Aparecem as colunas de melhor loja oficial, economia e keyshop, e as opções "Mais barato fora da Steam" e "Maior economia fora da Steam primeiro", guardadas entre aberturas. Comparar uma linha só não liga os filtros. Combina com a busca e com "Ocultar silenciados".
- **73:** a checagem já avisava 100% de desconto como promoção comum (teste prova isso); agora vira um aviso único "Grátis agora: {nome}", primeiro na lista de avisos, gravado no histórico como "grátis". Jogos gratuitos de sempre não contam; silenciados não avisam; clicar no aviso abre "Ofertas encontradas" como os outros. O selo "Grátis agora" aparece na coluna de preço das três listas.
- **Como testar:** 71 dá para ver já, em Melhores ofertas. O 73 só aparece quando algum jogo da lista de desejos ou DLC ficar grátis por tempo limitado.

## 🟡 Item 43 — falta conferir no app
- **O que faz:** clicar numa notificação do DealScout mostra a janela (mesmo escondida na bandeja) e leva ao lugar certo. Aviso de preço de um item só: aba "Ofertas encontradas", rolando até a linha mais nova daquele jogo e destacando por 3 s. Aviso de vários itens ou "Checar agora" da bandeja com achados: a aba "Ofertas encontradas". Fim do scan de DLCs: aba DLCs. O aviso de teste das Configurações só mostra a janela.
- **Limite do Windows:** o clique só é informado enquanto o aviso está visível. Depois que ele vai para a Central de Ações, clicar abre o app pelo Windows, mas o DealScout não é avisado e fica na aba em que estava. Aceito.
- **Como testar (versão instalada):** em Configurações, ligue os avisos e use "Checar agora" com algo em promoção (ou espere uma checagem), com a janela fechada na bandeja. Clique no aviso enquanto ele aparece: a janela abre em "Ofertas encontradas" com a linha destacada. Em desenvolvimento (`tauri dev`) o aviso aparece como PowerShell; teste o instalado.

## ◐ Item 36 — falta um caso real de "em breve"
- **O que está feito:** a consulta de detalhes da Steam traz a data de lançamento; DLCs e itens da lista de desejos não lançados mostram "Em breve" com a data (ou o texto da Steam), e pré-venda mostra o preço e "Pré-venda · Lança em …". Não entram em totais, pacotes, passes nem "Comparar todos". Há o filtro "Esconder 'em breve'". A checagem automática avisa "Lançou: {nome}" quando o item sai (primeira vez só anota; silenciado não avisa).
- **O que falta:** hoje nenhum item seu está "em breve" (0 de 4.392), então o selo e o aviso ainda não foram vistos num caso real.

## Já feito
Itens 1 a 28, 32, 37, 38, 41, 44 a 70 (o 29 segue em teste, acima; o 2 entrou no 45 e o 42 saiu junto com os cupons manuais). Os detalhes estão no histórico do git (`git log -- docs/recomendacoes.md`). Descartados: 30, 34 e 35 (e preço-alvo e cupons manuais).

## Números de referência (sua conta, 19/12/2026)
611 jogos · 363 com DLC · 4.462 DLCs · 2.021 possuídas · 2.443 faltando · lista de desejos com 689 itens · primeiro scan de uns 76 min.
