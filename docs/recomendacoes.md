# DealScout — Recomendações

Refeita em 21/12/2026: saiu tudo o que já foi feito (os detalhes estão no histórico do git) e entrou uma lista nova, do 67 ao 76, escolhida para o que você mais quer: não perder oferta boa e saber onde está mais barato. Cada ideia nova foi conferida no código atual.
Legenda: ⬜ a fazer · 🟡 feito, falta testar · ◐ parte feita · ⏸ adiado. Esforço: P pequeno · M médio · G grande. Os números são fixos e nunca são reaproveitados; use-os para pedir ("faz a 68 e a 69").

## ⭐ Minha recomendação: fazer nesta ordem

| Ordem | Nº | O quê | Por que nessa posição |
|---|---|---|---|
| 1º | **29 + 43** | Testar juntos os avisos, a bandeja e o clique na notificação | Já está pronto; é o mesmo teste (esperar uma checagem com algo em promoção e clicar no aviso). Falta só você confirmar. |
| 2º | **68** | Checagem das 6 h que não morre sozinha | É o coração de "não perder oferta": um erro inesperado hoje pode parar os avisos até reiniciar o app. Esforço pequeno. Feito; falta conferir no app. |
| 3º | **67** | Diário do app e botão "Copiar diagnóstico" | O app roda escondido; se parar de achar ofertas, hoje não há nada para olhar. Ajuda a achar o que o 68 protege. Feito; falta conferir no app. |
| 4º | **69** | Esconder itens silenciados das listas | Limpa a lista de 689 desejos e ~2.400 DLCs de uma vez; esforço pequeno. |
| 5º | **70** | Caixa de busca por nome | Achar um jogo hoje é rolar ou ordenar; esforço pequeno. |
| 6º | **71** | Comparação "mais barato fora da Steam" em Melhores ofertas | Responde "onde é mais barato" justamente na lista do que está em promoção hoje. |
| 7º | **73** | Destaque de "grátis agora" (100% de desconto) | Conferir primeiro se o aviso já dispara; o ganho é o destaque. Esforço pequeno. |
| 8º | **72** | Backup do banco e checagem de integridade | Silenciados, histórico de avisos e histórico de preço não dá para baixar de novo. |
| 9º | **36, 31, 40** | Conferir no app os itens parciais | Esperam um caso real: DLC "em breve" (36), 2+ dias de histórico para o gráfico (31) e preço de DLC no GG.deals (40). |
| 10º | **74** | Atualização automática do app | Só compensa quando houver versões públicas com frequência; exige guardar uma chave de assinatura. |
| 11º | **76** | Calendário de promoções da Steam | Ajuda na decisão "compro agora ou espero"; lista mantida à mão. |
| 12º | **75** | Limpeza automática do cache | Ganho lento e baixo; fica por último. |
| Espera | **39** | Chave do IsThereAnyDeal | Depende do cadastro reabrir (1º trimestre de 2027). |
| Futuro | **33** | Listas de desejos do GOG e da Epic | Adiado pelo dono. |

---

## A. Para testar e conferir no app

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 29 | 🟡 | Checagem a cada 6 h, avisos de promoção e de menor preço da história, bandeja. Falta o seu teste. | Não perder oferta com o app escondido. |
| 43 | 🟡 | Clicar na notificação traz o app para a frente, no item certo de "Ofertas encontradas", na própria lista (vários itens) ou na aba DLCs (fim do scan). Falta conferir no app instalado. | Vai direto para a oferta. |
| 36 | ◐ | DLCs e itens da lista de desejos "em breve", com data de lançamento, e aviso "Lançou: {nome}". Falta ver o selo num caso real. | Você sabe de DLCs que vão sair. |
| 31 | ◐ | Gráfico de histórico de preço no Comparar. Só aparece com 2+ dias de preço guardado. | Mostra se a promoção é boa de verdade. |
| 40 | ◐ | Conferir se o GG.deals traz preço de DLCs (a região BR já foi confirmada). | Confirma o formato real. |

## B. Uso no dia a dia

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 69 | ⬜ | Interruptor "ocultar silenciados" (ligado por padrão) na Lista de desejos, Melhores ofertas e DLCs, com a linha "N ocultos". Mais um atalho para silenciar todas as DLCs de um jogo. Hoje silenciar só tira o aviso: o item continua na tela com um selo (`Deals.tsx:124`, `Wishlist.tsx:143`, `MissingDlcs.tsx:233`; nenhum filtro das listas usa `isMuted`). | A lista de 689 desejos e ~2.400 DLCs deixa de ficar poluída (Rocksmith, por exemplo). | P |
| 70 | ⬜ | Campo "buscar jogo" que filtra a tabela por nome, sem diferenciar acento ou maiúscula. É filtro no próprio app, sem chamada à Steam. Hoje não há filtro de texto em `Wishlist.tsx`, `Deals.tsx` nem `MissingDlcs.tsx`, e `dlcView.ts` ordena só por nome, desconto, economia ou preço. | Achar um jogo em milhares de linhas sem rolar. | P |
| 73 | ⬜ | Item com 100% de desconto (e preço base maior que zero) ganha destaque na lista e aviso próprio. `watch.rs:121` e `watch.rs:142` só avaliam promoção e menor preço; já deve disparar como promoção comum, então **conferir antes** se isso já funciona e fazer só o destaque. | A melhor oferta possível não passa batida. | P |
| 76 | ⬜ | Calendário de promoções da Steam embutido no app, editável à mão (ex.: "Promoção de Primavera, 18-25 mar"), mostrado em Melhores ofertas. As datas de 2027 ainda precisam ser conferidas nas fontes oficiais antes de entrar (outono e inverno ainda indefinidos). Sem raspagem: a lista é mantida à mão. | Ajuda na decisão "compro agora ou espero a promoção". | P |

## C. Avisos e checagem de preços

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 68 | 🟡 | Se uma checagem falhar de forma inesperada, o app registra o erro e segue para as próximas 6 h. Hoje o `db.rs` tem 10 `lock().unwrap()` e o laço em `watch.rs` (~1148-1170) é um `spawn` simples, sem proteção; o padrão tolerante já existe em `lib.rs:41`. É suspeita de risco, não bug reproduzido. | Um erro não para os avisos até reiniciar o app. | P |
| 67 | 🟡 | Diário do app: arquivo pequeno com rotação (~1-2 MB) com o resumo de cada checagem, erros por fonte, pausas por limite e falhas inesperadas. Em Configurações: "Abrir pasta do log" e "Copiar diagnóstico" (versão, última checagem, último erro; sem chaves). Hoje `main.rs:2` usa `windows_subsystem = "windows"`, então os `eprintln!` somem, e o `Cargo.toml` não tem plugin de log. | Quando o app parar de achar ofertas, há o que olhar. | P-M |
| 72 | ⬜ | Cópia diária do banco (últimas 3-5) e checagem de integridade ao abrir; se estiver corrompido, avisa e restaura a mais recente. Botão "Fazer backup agora". Não há `integrity_check`, `user_version` nem backup em `src-tauri/src`. | Protege silenciados, histórico de avisos e histórico de preço, que o app constrói e não dá para baixar de novo. | M |
| 75 | ⬜ | Uma vez por dia apaga do cache as entradas antigas e as de jogos que saíram da lista, e mostra o tamanho do banco em Configurações. Não há `DELETE` de expiração do cache em `db.rs`, só apagar por chave. | O banco não cresce sem fim nem deixa a abertura lenta com o tempo. | P-M |

## D. Comparar preços

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 71 | ⬜ | Levar para Melhores ofertas o "Comparar todos", as colunas de economia e o filtro "mais barato fora da Steam". Hoje `Deals.tsx` só tem o Comparar por linha; Wishlist e DLCs já têm `CompareAll`, `outsideSavings` e `bestOfficial`, reaproveitáveis. A lista de promoções é pequena e não estoura o limite do GG.deals. | Responde "onde é mais barato" na lista do que está em promoção hoje. | P-M |
| 39 | ⬜ | Quando o IsThereAnyDeal reabrir o cadastro (previsto para o 1º trimestre de 2027), criar a chave e testar com dados reais. O código está pronto. **Ao ligar, remover o Augmented Steam provisório (item 66: procurar "item 66" no código; apagar `sources/augmented.rs` e as fixtures `augmented_*.json`).** | Liga o preço em cada loja e os cupons automáticos das lojas. | P |
| 33 | ⏸ | Listas de desejos do GOG e da Epic. | Adiado pelo dono em 21/12/2026: fica para o futuro. | G |

## E. Distribuição

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 74 | ⬜ | O app avisa que há versão nova e se atualiza a partir do GitHub Releases. Não há plugin de updater no `Cargo.toml` nem no `tauri.conf.json`, e o README manda baixar dos Releases. Exige guardar uma chave de assinatura com cuidado; só compensa se for publicar versões com frequência. | O app fica meses na bandeja; cada correção deixa de pedir o instalador à mão. | M |

---

## 🟡 Itens 68 e 67 — falta conferir no app
- **68, o que foi feito:** o banco e o estado compartilhado passaram a ignorar o "envenenamento" de um lock (um erro com o lock aberto não derruba mais as chamadas seguintes). Cada checagem roda como tarefa própria: se der erro inesperado, ele é registrado no diário, a tela mostra "Erro inesperado" na última checagem e o laço segue; nova tentativa em 30 min. Vale também para "Checar agora" (botão e bandeja). A checagem que quebrou não conta nada como verificado e não mexe no que o app já sabe dos preços. Para isso o build final passou de `panic = "abort"` para `"unwind"` (o app fica um pouco maior).
- **67, o que foi feito:** o app grava um diário pequeno (até ~1 MB por arquivo, guarda mais 3 antigos) com o início e o fim de cada checagem (só contagens), erros por fonte (Steam, GG.deals, IsThereAnyDeal, Augmented Steam), pausas por limite (429), início/fim/cancelamento do scan e qualquer erro inesperado (com o lugar no código). Chaves, SteamID, endereços com chave e a pasta do seu usuário são escondidos antes de gravar. Em Configurações, "Diagnóstico": **Abrir pasta do log** e **Copiar diagnóstico** (versão, sistema, se as chaves existem sim/não, Augmented Steam ligado ou não, intervalo, última checagem e último erro, último scan, tamanho do banco e as últimas 50 linhas do diário).
- **Como testar:** em Configurações, clique **Copiar diagnóstico**, cole num bloco de notas e confira que não aparece nenhuma chave, nenhum número de 17 dígitos (SteamID) nem o nome da sua pasta de usuário. Clique **Abrir pasta do log**: abre `%LOCALAPPDATA%\com.dealscout.desktop\logs` com o arquivo `dealscout.log`. Use "Checar agora" e veja as linhas "price check started/finished" no diário. A checagem continua rodando de 6 em 6 horas (ou no intervalo escolhido).

## 🟡 Item 43 — falta conferir no app
- **O que faz:** clicar numa notificação do DealScout mostra a janela (mesmo escondida na bandeja) e leva ao lugar certo. Aviso de preço de um item só: aba "Ofertas encontradas", rolando até a linha mais nova daquele jogo e destacando por 3 s. Aviso de vários itens ou "Checar agora" da bandeja com achados: a aba "Ofertas encontradas". Fim do scan de DLCs: aba DLCs. O aviso de teste das Configurações só mostra a janela.
- **Limite do Windows:** o clique só é informado enquanto o aviso está visível. Depois que ele vai para a Central de Ações, clicar abre o app pelo Windows, mas o DealScout não é avisado e fica na aba em que estava. Aceito.
- **Como testar (versão instalada):** em Configurações, ligue os avisos e use "Checar agora" com algo em promoção (ou espere uma checagem), com a janela fechada na bandeja. Clique no aviso enquanto ele aparece: a janela abre em "Ofertas encontradas" com a linha destacada. Em desenvolvimento (`tauri dev`) o aviso aparece como PowerShell; teste o instalado.

## ◐ Item 36 — falta um caso real de "em breve"
- **O que está feito:** a consulta de detalhes da Steam traz a data de lançamento; DLCs e itens da lista de desejos não lançados mostram "Em breve" com a data (ou o texto da Steam), e pré-venda mostra o preço e "Pré-venda · Lança em …". Não entram em totais, pacotes, passes nem "Comparar todos". Há o filtro "Esconder 'em breve'". A checagem automática avisa "Lançou: {nome}" quando o item sai (primeira vez só anota; silenciado não avisa).
- **O que falta:** hoje nenhum item seu está "em breve" (0 de 4.392), então o selo e o aviso ainda não foram vistos num caso real.

## Já feito
Itens 1 a 28, 32, 37, 38, 41, 44 a 66 (o 29 segue em teste, acima; o 2 entrou no 45 e o 42 saiu junto com os cupons manuais). Os detalhes estão no histórico do git (`git log -- docs/recomendacoes.md`). Descartados: 30, 34 e 35 (e preço-alvo e cupons manuais).

## Números de referência (sua conta, 19/12/2026)
611 jogos · 363 com DLC · 4.462 DLCs · 2.021 possuídas · 2.443 faltando · lista de desejos com 689 itens · primeiro scan de uns 76 min.
