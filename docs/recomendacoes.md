# DealScout — Recomendações

Refeita em 20/12/2026 (2ª vez): entraram os itens 77 a 85, conferidos no código atual.
Legenda: ⬜ a fazer · 🟡 feito, falta testar · ◐ parte feita · ⏸ adiado. Esforço: P pequeno · M médio · G grande. Os números são fixos e nunca são reaproveitados; use-os para pedir ("faz a 77 e a 79").

## ⭐ Minha recomendação: fazer nesta ordem

| Ordem | Nº | O quê | Por que nessa posição |
|---|---|---|---|
| 1º | **29 + 43** | Testar juntos os avisos, a bandeja e o clique na notificação | Já está pronto; é o mesmo teste (esperar uma checagem com algo em promoção e clicar no aviso). Falta só você confirmar. |
| 2º | **76 + 75** | Testar no app: calendário de promoções e limpeza do cache | Já está pronto; falta você conferir. |
| 3º | **77** | Primeira vez no menor preço da história não fica mudo | Maior ganho direto em "não perder oferta": hoje o aviso mais valioso é engolido quando o jogo entra na lista. |
| 4º | **78** | Cobertura do menor preço quando há mais promoções que o limite | Falso negativo justamente nas liquidações grandes. |
| 5º | **79** | Custo real fora da Steam (IOF/câmbio editável) | Esforço pequeno e corrige a comparação "onde é mais barato". |
| 6º | **80** | Aviso de promoção sazonal com o app na bandeja | Fecha a lacuna do item 76: a faixa só aparece com o app aberto. |
| 7º | **81** | Piso de desconto para avisar | Mantém a confiança nos avisos com 689 desejos e 2.400 DLCs. |
| 8º | **82** | Prioridade e data de adição da lista de desejos | Aproveita o que a Steam já devolve; melhor depois do piso (81). |
| 9º | **83** | Bandeja com contagem viva e "Ver ofertas" | Muito barato; confirma que a checagem está rodando. |
| 10º | **84** | Idade dos preços e botão "Atualizar" em Melhores ofertas | Pequeno; evita decidir compra com dado velho. |
| 11º | **85** | Respeitar 429/Retry-After da Steam | Robustez; só rende quando o limite acontece. |
| 12º | **73** | Ver "Grátis agora" num caso real | Já está pronto; aparece sozinho quando algum item ficar grátis por tempo limitado. |
| 13º | **36, 31, 40** | Conferir no app os itens parciais | Esperam um caso real: DLC "em breve" (36), 2+ dias de histórico para o gráfico (31) e preço de DLC no GG.deals (40). |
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
| 36 | ◐ | DLCs e itens da lista de desejos "em breve", com data de lançamento, e aviso "Lançou: {nome}". Falta ver o selo num caso real. | Você sabe de DLCs que vão sair. |
| 31 | ◐ | Gráfico de histórico de preço no Comparar. Só aparece com 2+ dias de preço guardado. | Mostra se a promoção é boa de verdade. |
| 40 | ◐ | Conferir se o GG.deals traz preço de DLCs (a região BR já foi confirmada). | Confirma o formato real. |

## B. Comparar preços

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 79 | ⬜ | Ajuste em Configurações "custo extra ao pagar fora da Steam" (padrão sugerido ~4%, 0% desliga) aplicado ao preço das outras lojas antes de comparar; filtro, selo e aviso "mais barato fora" usam o preço efetivo e a coluna mostra "R$ X (≈ R$ Y com IOF)". Hoje `cheaper_percent` (`src-tauri/src/watch.rs:254-266`) compara o preço cru com `steam.final_`, com limiar fixo em `CHEAPER_CHOICES` (`watch.rs:248`); o mesmo cálculo existe no front (`compare.ts`, `Deals.tsx`). O percentual muda por lei/banco, então tem de ser número editável; o GG.deals não informa a moeda de cobrança, por isso é um interruptor global. Sem API/ToS. | Um "20% mais barato" em dólar pode virar quase nada depois de IOF e câmbio. | P |
| 39 | ⬜ | Quando o IsThereAnyDeal reabrir o cadastro (previsto para o 1º trimestre de 2027), criar a chave e testar com dados reais. O código está pronto. **Ao ligar, remover o Augmented Steam provisório (item 66: procurar "item 66" no código; apagar `sources/augmented.rs` e as fixtures `augmented_*.json`).** | Liga o preço em cada loja e os cupons automáticos das lojas. | P |
| 33 | ⏸ | Listas de desejos do GOG e da Epic. | Adiado pelo dono em 21/12/2026: fica para o futuro. | G |

## C. Avisos e checagem

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 77 | ⬜ | Depois que a linha de base inicial existe, item que entra na lista de desejos (ou DLC nova) já no menor preço da história dispara o aviso uma vez. Instalação nova, troca de região e desmutar continuam silenciosos, com teto de N avisos por checagem. Hoje o primeiro avistamento grava `low_notified = is_low` e devolve sem alerta (`src-tauri/src/watch.rs:135-139`); gancho em `judge()` (`watch.rs:120`) e na chamada de `check_into` perto de `watch.rs:1112`. Precisa de marcador de "linha de base concluída" (data da 1ª checagem boa) e do teto de avisos; sem chamada nova de API; depende da chave do GG.deals. | O aviso mais valioso deixa de ser engolido quando você adiciona o jogo vendo um bom preço. | M |
| 78 | ⬜ | Contar quantos itens em promoção ficaram sem consulta de menor preço, mostrar "N sem checar o menor preço" no resumo e rodar o excedente em rodízio nas checagens seguintes (cursor guardado no banco), em vez de cortar sempre os de menor desconto. Hoje `MAX_LOW_LOOKUPS = 500` (`src-tauri/src/watch.rs:42`) e a lista em promoção é ordenada por desconto e cortada com `.take(MAX_LOW_LOOKUPS)` (`watch.rs:1049-1057`); só o ramo extra loga "left out" (`watch.rs:1070-1078`). A cota real do GG.deals não é publicada: começar conservador e tratar 429 (`ggdeals.rs`). Sem chave do GG.deals não se aplica. | Nas liquidações grandes (Inverno/Verão) os 30-50% de desconto, que muitas vezes são o menor preço de DLCs, deixam de passar sem consulta. | M |
| 80 | ⬜ | Notificação do Windows quando uma promoção do calendário começa (ou 1-2 dias antes), com a contagem de itens da lista de desejos perto ou abaixo do menor preço. Opcional: encurtar o intervalo de checagem enquanto o evento dura. Hoje `steamSales.ts` só é usado em `src/lib/SalesBanner.tsx`; nenhuma referência em `src-tauri/src` (o agendador só conhece 3/6/12/24 h, `watch.rs:33` e `next_due` ~`watch.rs:943`). Entraria como novo passo em `check_into` (~`watch.rs:996`) e novo `AlertKind` (`watch.rs:61`). As datas são mantidas à mão: o Rust precisa de cópia, ou o front dispara por evento do Tauri; manter sincronizadas. Checar mais vezes exige respeitar ≥1,5 s da Store API e o cache de preços. | Com o app na bandeja a faixa do item 76 não é vista; o aviso fecha essa lacuna. | P-M |
| 81 | ⬜ | Configuração global "só avisar a partir de N% ou no menor da história" e modo por item (qualquer promoção / só menor da história / silenciado). Itens abaixo do piso continuam julgados e gravados, só não notificam. Hoje `judge` devolve `Sale` para qualquer aumento de desconto, sem piso (`src-tauri/src/watch.rs:145`), e `save_settings` (~`watch.rs:914`) só guarda horas, avisos, bandeja e `cheaper_pct`; `minDiscount` existe só como filtro de tela em `deals.ts`. Cuidar do estado `Prev` ao subir o piso para não disparar aviso atrasado. É piso global, não preço-alvo por item. Sem API/ToS. | Com 689 desejos e ~2.400 DLCs, avisos de 5% afogam o importante; menos ruído evita desligar as notificações. | P-M |
| 85 | ⬜ | Ao receber 429 (ou 403 de limite) ler `Retry-After`, pausar todas as chamadas à Steam por esse tempo (teto ~15 min) guardando no banco; checagem e scan terminam com "Steam limitou; retomo às HH:MM" e retomam do cache. Hoje `get_query` usa `error_for_status` e perde o `Retry-After` (`src-tauri/src/sources/steam.rs` ~1410-1424), com `RETRY_DELAY` fixo e `FAIL_STREAK` só em memória (~187 e 863-891); só `augmented.rs` trata `Retry-After`. Nunca menos de 1,5 s entre chamadas; teto para não travar a checagem; teste com mock de 429 como o de `augmented.rs`. | Um 429 no meio não deixa uma oferta boa sem checar naquela rodada (IP compartilhado/VPN limita mais cedo). | M |

## D. Lista de desejos e telas

| Nº | ✓ | O que faz | O que melhora | Esforço |
|---|---|---|---|---|
| 82 | ⬜ | Guardar `priority` e `date_added` que a Steam já devolve; ordenar por "minha ordem na Steam" e "esperando há mais tempo", e fazer os N primeiros sempre notificarem mesmo com piso de desconto (81). Hoje a fixture `src-tauri/tests/fixtures/steam_wishlist.json` traz os campos, mas `parse_wishlist` (`src-tauri/src/sources/steam.rs` ~103-122) devolve só `Vec<u32>` e `SortKey` (`src/lib/dlcView.ts:5`) só tem name/discount/savings/price; nenhum uso de `priority` fora de comentários em `watch.rs`. Muda o formato do cache `wishlist:{steamid}` (migrar ou invalidar); `priority` 0 = sem ordem. Mesma chamada IWishlistService, sem custo extra de rate limit. | Você já ranqueou 689 itens na Steam e o app descarta isso; o mais desejado deixa de valer igual ao 600º. | M |
| 83 | ⬜ | Tooltip do ícone da bandeja passa de "DealScout" fixo para "N em promoção · M no menor preço · checado às HH:MM", atualizado a cada checagem; o menu da bandeja ganha "Ver ofertas", que abre a aba Melhores ofertas. Hoje `.tooltip("DealScout")` é fixo (`src-tauri/src/lib.rs:73`), não há `set_tooltip` em `src-tauri/src` e o resumo da checagem está em `run_and_emit` (~`watch.rs:1172`). O tooltip do Windows corta em 128 caracteres; textos novos en + pt-BR via i18n. Só dados locais. | Passar o mouse já responde "tem algo bom hoje?" e confirma que a checagem está rodando. | P |
| 84 | ⬜ | No alto de Melhores ofertas mostrar "Preços de HH:MM (há N h)", destacar quando passa do dobro do intervalo de checagem e ter "Atualizar preços" ao lado, com a contagem de itens sem preço atualizado. Hoje o cabeçalho não tem data (`src/pages/Deals.tsx:105-110`) e a data da última checagem só aparece em `Settings.tsx` (~286); o backend já tem `last_summary` (~`watch.rs:929`) e o evento `watch-updated`. Sem API nova; só texto en + pt-BR e limiar baseado em `intervalHours`. | Você decide a compra nessa tela sabendo de quando são os preços. | P |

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
Itens 1 a 28, 32, 37, 38, 41, 44 a 72 e 74 (o 29 segue em teste, acima; o 2 entrou no 45 e o 42 saiu junto com os cupons manuais). Os detalhes estão no histórico do git (`git log -- docs/recomendacoes.md`). O 74 (atualização automática) entrou na v0.2.0, instalada e conferida em 20/12/2026; a primeira atualização de verdade vai acontecer na próxima versão (como lançar: `docs/release.md`). Descartados: 30, 34 e 35 (e preço-alvo e cupons manuais).

## Números de referência (sua conta, 19/12/2026)
611 jogos · 363 com DLC · 4.462 DLCs · 2.021 possuídas · 2.443 faltando · lista de desejos com 689 itens · primeiro scan de uns 76 min.
