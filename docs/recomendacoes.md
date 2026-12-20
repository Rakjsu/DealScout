# DealScout — Recomendações

Atualizado em 19/12/2026, depois do primeiro teste real e da auditoria automática da lista de DLCs (branch `feat/fase-1-steam`).
Legenda: ⬜ a fazer · ✅ feito. Os números são fixos; use-os para pedir ("faz a 1, 2 e 5").

## ⭐ Minha recomendação: fazer nesta ordem

| Ordem | Nº | O quê | Por que primeiro |
|---|---|---|---|
| ✅ | **1** | Busca de nome e preço em lote | É o maior problema que você sentiu: a lista de desejos demora uns 17 min e o scan uns 76 min. Resolve também o 2 e o 3. |
| ✅ | **13** | Esconder a saída da DLL (SteamID no terminal) | Correção de uma linha, e é privacidade. Tem que estar feita antes de o repositório virar público. |
| ✅ | **10** | Progresso que não some ao trocar de aba | Correção pequena para um defeito que você viu no primeiro uso. |
| ✅ | **15, 16, 17** | Agrupar por jogo, filtros e ordenar por desconto | Hoje a lista tem 2.443 itens, 61% deles de 4 jogos. Sem isso ela não serve para caçar promoção. |
| ✅ | **6, 7, 8** | Tirar duplicatas e o que não é DLC, marcar passes já cobertos | Tira itens errados da lista. São mudanças pequenas. |
| ✅ | **4, 5** | Cache enxuto e cache longo para o que não muda | Scans seguintes ficam rápidos e o banco cai de 23 MB para uns 2 MB. |
| ✅ | **9, 11** | Jogos/DLCs que falham passam a ser avisados e tentados de novo | Para de perder DLCs sem avisar, como as 90 do Naruto. |
| Depois | **27** | Visual de verdade | Com a lista útil, vale caprichar na cara do app. |
| Depois | **28** | Fase 2: comparar preços em outras lojas (IsThereAnyDeal e GG.deals) | É o objetivo principal do app, mas rende mais com a base acima pronta. |

---

## A. Velocidade e desempenho

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 1 | ✅ | Busca nome e preço de vários jogos por chamada (`IStoreBrowseService/GetItems`, ou `appdetails` com `filters=price_overview` e vários appids), em vez de um jogo a cada 1,5 s. A lista aparece na hora e os preços vão sendo preenchidos. | Lista de desejos de uns 17 min para segundos, e a fase de preços do scan bem mais rápida. |
| 2 | ⬜ | Barra de progresso no carregamento da lista de desejos. | Você vê que está carregando, em vez de achar que "não pegou nada". |
| 3 | ✅ | Se a lista de desejos e o scan rodarem juntos, mostrar "na fila atrás do scan" (com o 1 feito, a disputa quase some). | Explica a espera em vez de parecer travado. |
| 4 | ✅ | Guarda no cache só os campos que o app usa (nome, tipo, preço, DLCs, jogo-base) e roda `VACUUM`. | Banco de uns 20 MB para uns 1,7 MB. Leitura do cache mais rápida. |
| 5 | ✅ | Nome, tipo e jogo-base ficam em cache por 30 dias ou mais. Só o preço é atualizado todo dia, em lote. | Os scans depois do primeiro deixam de refazer as 2.443 DLCs (uns 61 min) só para atualizar preço. |

## B. Precisão da lista de DLCs

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 6 | ✅ | Remove DLCs repetidas: a mesma DLC duas vezes no mesmo jogo (7 Days to Die) ou em dois jogos (Life is Strange Remastered). | Lista e soma de preços sem itens contados duas vezes. |
| 7 | ✅ | Tira da lista os itens `type=game`, que não são DLC (uma segunda listagem do Dying Light, o pacote 4K do FFXV), ou leva para um grupo "apps extras". | Menos itens falsos. |
| 8 | ✅ | Marca como "provavelmente coberto" os Season Pass, Upgrade, Deluxe e "Digital Content" de jogos em que você já tem outras DLCs. Não esconde automaticamente, e tem botão "marcar como meu". | Some o falso "faltando", como o Season Pass do Far Cry 4 quando você já tem as 4 DLCs dele. |
| 9 | ✅ | Quando a loja BR falha para um jogo (`success:false`), tenta de novo com `cc=us` só para pegar a lista de DLCs, e não guarda a falha por 7 dias. | Recupera DLCs perdidas: 90 do Naruto to Boruto e 1 do FM26. |
| 10 | ✅ | O app guarda o último progresso do scan, e a tela pede esse valor ao voltar para a aba. | O progresso não some ao trocar de aba. |
| 11 | ✅ | Conta os itens que deram erro (429, timeout), mostra "N itens não puderam ser checados" com botão de tentar de novo, e repete com espera. | Para de perder itens sem avisar. |
| 12 | ⬜ | Junta à lista de DLCs da API a página `store.steampowered.com/dlc/<appid>/`, validando cada item pelo jogo-base. | Acha as DLCs que a API omite em jogos grandes (21 só no Monster Hunter: World). |

## C. Privacidade e segurança

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 13 | ✅ | Descarta o stderr do processo de conferência de DLCs (`.stderr(Stdio::null())`). | O SteamID que a DLL da Steam escreve não aparece no terminal nem em logs. |
| 14 | ⬜ | Define a CSP (política de segurança de conteúdo; hoje `csp: null`) antes de mostrar imagens da loja. | Fecha brecha para conteúdo externo malicioso na janela do app. |

## D. Usabilidade (tela)

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 15 | ✅ | Agrupa por jogo, mostrando "N faltando / total em R$ / maior desconto". Jogos com mais de 20 itens começam recolhidos, e há a opção "ocultar jogo". | Rocksmith (749 itens) e Monster Hunter (595) deixam de afogar o resto. |
| 16 | ✅ | Filtros: trilhas sonoras (`type=music`, 163), "sem preço na loja" (62) em seção própria, gratuitas (20) com badge, "em promoção", "≥ 50%" e faixa de preço. | Você vê só o que dá para comprar e vale a pena. |
| 17 | ✅ | Ordenar por desconto (%) e por economia em R$. | As melhores promoções vêm primeiro. |
| 18 | ⬜ | Botão "atualizar" para forçar busca nova (biblioteca, desejos, preços). | Não depende do tempo do cache para ver uma promoção nova. |
| 19 | ⬜ | Mensagens de erro 100% traduzidas (hoje alguns erros técnicos vêm em inglês). | App todo no idioma escolhido. |

## E. Antes de o repositório virar público

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 20 | ⬜ | README com o que precisa para compilar: cmake/NASM no Windows, `libdbus-1-dev` e `pkg-config` no Linux. | Outras pessoas conseguem compilar. |
| 21 | ⬜ | Troca o SteamID de teste por um claramente falso e limpa as entradas duplicadas do `.gitignore`. | Nada que pareça dado real no repositório. |
| 22 | ⬜ | Mac e Linux: empacotar a lib da Steam de cada plataforma, ou limitar o build ao Windows por enquanto. | Hoje os pacotes de Mac e Linux não abrem. |
| 23 | ⬜ | Cache de cargo e npm na CI. | CI mais rápida. |
| 24 | ⬜ | `npm run tauri build`, instalar e conferir que a DLL fica ao lado do .exe e que a conferência de DLCs roda sem piscar console. Clicar uma vez em "Abrir na Steam". | Garante que o instalador funciona, não só o modo de desenvolvimento. |

## F. Qualidade de código e testes

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 25 | ⬜ | Monta as URLs com `.query()` em vez de `format!`, avisa quando um preço vem malformado (hoje vira R$ 0 em silêncio) e evita truncar números com `as u32`. | Menos bugs escondidos. |
| 26 | ⬜ | Mais testes: busca e cache, limite de tempo da conferência de DLCs, limitador com tempo simulado, paridade en ↔ pt-BR. Ajustes no i18n: `localStorage` pode falhar e `<html lang>` não acompanha o idioma. | Pega regressões antes de você ver. |
| 27 | ⬜ | Visual de verdade (skill `frontend-design`); hoje o layout é cru. | O app fica agradável de usar. |

## G. Funcionalidades novas

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 28 | ✅ | **Fase 2:** preços em outras lojas pelo IsThereAnyDeal (preço por loja, menor preço da história, voucher) e keyshops pelo GG.deals (separadas e marcadas). | O objetivo principal: saber onde está mais barato. |
| 29 | 🟡 | **Fase 3:** cupons manuais, ~~preço-alvo~~ (descartado), checagem a cada 6 h e aviso na bandeja. | O app te avisa quando chega no seu preço. |
| 30 | ⬜ | Adicionar item à mão na lista de desejos. | Acompanha algo sem precisar pôr na lista de desejos da Steam. |
| 31 | ⬜ | Gráfico de histórico de preço por item. | Mostra se a promoção é boa de verdade. |
| 32 | ⬜ | Avisar quando o item está num bundle mais barato. | Economia extra. |
| 33 | ⬜ | Listas de desejos do GOG e da Epic. | Uma lista só para todas as lojas. |
| 34 | ⬜ | DLCs de jogos que saíram da loja, via Steamworks (`dlc_count` / `dlc_data_by_index`). | Cobre jogos removidos da Steam. |
| 35 | ⬜ | Jogos de Compartilhamento Familiar como lista opcional, marcada como "compartilhado". | Mostra DLCs de jogos que você usa emprestado. |
| 36 | ⬜ | Mostrar "em breve" (precisa buscar o `release_date`, que hoje não vem). | Você sabe de DLCs que vão sair. |
| 37 | ⬜ | Quando um Season Pass ou pacote cobre DLCs que você ainda não tem, mostrar o preço dele ao lado da soma dessas DLCs avulsas, com "economia de R$ X". | Fica claro quando o passe sai mais barato do que comprar uma a uma. |
| 39 | ⬜ | Quando o IsThereAnyDeal reabrir o cadastro de apps (previsto para o 1º trimestre de 2027), criar a chave e testar a tabela "preço em cada loja" com dados reais. Hoje o código está pronto e testado só com o exemplo oficial da documentação. | Liga a comparação loja a loja (GOG, Nuuvem, Epic…) e os cupons por loja. |
| 40 | ⬜ | ~~Região `br` aceita~~ ✅ (preços em R$). Falta conferir se DLCs aparecem e como vêm os ids sem página (a documentação oficial está atrás do Cloudflare e não pôde ser lida). | Confirma que o formato que o app espera é o de verdade. |
| 41 | ⬜ | "Comparar todos" nas DLCs que faltam, consultando aos poucos em segundo plano (o limite do GG.deals é de ~1.000 itens/hora, não confirmado). | Coluna "mais barato fora da Steam" também nas DLCs. |
| 42 | ⬜ | Cupons só se aplicam a lojas com preço próprio (Steam e as lojas do IsThereAnyDeal). O "menor preço oficial" do GG.deals não diz a loja, então não dá para aplicar cupom nele. | Fica claro onde o cupom vale. |
| 43 | ⬜ | Clicar na notificação abrir o item no app (hoje ela só avisa). | Vai direto para a oferta. |
| 38 | ⬜ | Avisar quando a Steam devolve uma DLC no índice de busca (`GetDLCForAppsSolr`) que a página do jogo não lista — hoje elas já entram na lista (170 a mais em 56 jogos na sua conta); conferir algumas à mão para ver se são DLCs de verdade ou itens antigos. | Confirma que as DLCs extras são úteis e não ruído. |

---

## 🟡 Feito em 19/12/2026, falta testar no app (item 29)
- **Checagem de preços** a cada 3, 6, 12 ou 24 h (padrão 6 h), enquanto o app ou o ícone da bandeja estão abertos. A primeira roda cerca de 1,5 min depois de abrir o app. Cobre a lista de desejos e as DLCs que faltam do último scan (sem season passes já cobertos e sem as que não estão à venda na sua região).
- **Avisos** (sem preço-alvo, como você pediu): "entrou em promoção ou o desconto aumentou" e "menor preço da história" (Steam igual ou abaixo do menor registrado pelo GG.deals). É um aviso só por promoção, e vários itens viram uma notificação só. A primeira checagem só registra os preços, sem avisar.
- **Bandeja:** fechar a janela esconde o app na bandeja (dá para desligar em Configurações). O menu tem Abrir, Checar agora e Sair. Abrir o app de novo traz de volta a janela escondida, sem abrir uma segunda cópia.
- **Cupons:** nova aba para cadastrar loja, % ou valor fixo, compra mínima, validade, código e observação. O Comparar mostra "Steam com o seu cupom" e a coluna "Com cupom" nas lojas do IsThereAnyDeal.
- A revisão encontrou 6 problemas, todos corrigidos: segunda cópia do app, itens com falha avaliados por preço antigo, nova tentativa em 30 min quando algo falha, escolha estável de quais itens consultam o histórico, falso "menor preço" em promoções que já existiam na primeira checagem, e moeda escondida ao editar cupom.

## ✅ Feito em 19/12/2026 (item 28) — confirmado no app com a chave do GG.deals, preços em R$
- **GG.deals:** chave em Configurações (fica no cofre de senhas do sistema). Botão **Comparar** em cada item da lista de desejos e das DLCs que faltam: mostra a loja oficial mais barata e a keyshop mais barata (marcada como "revenda de chaves"), cada uma com o menor preço da história, e o link "Dados: GG.deals". **Comparar todos** na lista de desejos adiciona as colunas "Oficial mais barata" e "Keyshop". Preços guardados por 6 h; consultas espaçadas (600 ms por item).
- **IsThereAnyDeal:** código pronto (preço em cada loja, desconto, cupom, menor preço da loja e da história), mas desligado até existir uma chave: o cadastro de apps novos está suspenso até o início de 2027 (ver 39).
- Segurança: só links `https://` vindos das APIs são abertos; preço sem moeda válida é descartado; chave nunca aparece em mensagens de erro.

## ✅ Feito em 19/12/2026 (itens 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 16, 17)
- **1:** lista de desejos e preços das DLCs em lotes de 100 (`IStoreBrowseService/GetItems` + `appdetails` com `filters=price_overview`). Teste ao vivo: 5 itens em 1,8 s. Confirmado no app: a lista de desejos de 689 itens carregou rápido. O preço vem **só** do preço avulso da loja; o "melhor preço" do GetItems pode ser um bundle (ex.: R$ 65,30 da Deluxe Edition no lugar da DLC) e não é usado. Itens fora da loja ficam marcados no cache.
- **3:** com o lote, a disputa entre lista e scan virou poucos segundos.
- **10:** o progresso fica guardado no app e volta na hora ao trocar de aba; não vaza de um scan para o outro.
- **13:** a saída de erro do processo de conferência é descartada, e o SteamID não aparece mais no terminal.
- Parte do **11**: um lote que falha é tentado de novo depois de 5 s e, se falhar outra vez, o app mostra erro em vez de uma lista incompleta. Falta a mensagem "N itens não puderam ser checados".
- Novo detalhe: o tipo dos itens agora vem do GetItems (game, dlc, music, demo; o resto vira "other") e a imagem de capa não vem mais. Nenhuma tela usa esses campos hoje. Se precisar de imagem: `https://cdn.cloudflare.steamstatic.com/steam/apps/<appid>/header.jpg`.
- **15, 16, 17:** DLCs agrupadas por jogo ("N faltando · total · até -X%"); jogos com mais de 20 itens começam recolhidos; "Ocultar jogo" lembrado entre aberturas. Filtros: trilhas e sem preço ocultos por padrão, desconto (qualquer / em promoção / ≥ 50% / ≥ 75%) e preço máximo (aceita "0,50"). Ordenar por maior desconto, maior economia, menor preço ou nome — também na lista de desejos. Revisado por 3 revisores + céticos; 16 testes. Confirmado no app pelo dono.
- **6:** DLC repetida aparece uma vez por jogo; DLC listada por dois jogos fica só no jogo-pai (`parent_appid` da loja).
- **7:** jogos, demos e edições listados como DLC (tipos 0, 1 e 14 da loja) ficam ocultos por um filtro com caixa "mostrar"; tipo desconhecido continua visível.
- **8 + pedido do dono (tirar passes já cobertos):** a Steam não diz o que vem num passe, então a regra é por evidência e conservadora — todas as outras DLCs do jogo são suas, a descrição (em inglês) cita ≥ 2 DLCs comuns pelo nome e o passe custa ≥ o preço cheio de cada uma. Passes "provavelmente cobertos" ficam ocultos com caixa "mostrar" e selo explicando. Nos seus dados: só o Far Cry 4 Season Pass sai. Limitação conhecida: upgrades mais baratos que o que citam (ex.: Dying Light Standard → Enhanced, R$ 23,99) continuam na lista; conteúdo exclusivo do passe que não é vendido à parte não é detectável. Revisado por 3 revisores + céticos e re-revisão; simulado nos dados reais (pegou 5 falsos positivos dos cupons do RE4, corrigidos). Confirmado no app pelo dono.

- **4:** o jogo fica no cache só com os campos usados (nome, tipo, DLCs, jogo-base), não a resposta inteira da loja. Conversão automática na primeira abertura, guardando a idade de cada linha, seguida de `VACUUM`. Banco real: 24,6 MB → 2,8 MB.
- **5:** lista de DLCs de cada jogo fica 30–59 dias (espalhado por appid, para não vencer tudo no mesmo dia); a cada scan, 1 chamada para cada 500 jogos (`GetDLCForAppsSolr`) mostra quais ganharam DLC nova e só esses são reconsultados. Nome/tipo de DLC ficam 30 dias e o preço é guardado à parte, por 1 dia: o scan diário refaz só os preços (1 chamada a cada 100 em vez de 2). Antes: a fase de jogos refazia os ~3.300 jogos toda semana (~82 min).
- **9:** jogo que a loja BR não mostra é lido da loja dos EUA (Naruto to Boruto, FM26). DLCs que a loja BR não vende aparecem com nome dos EUA, sem preço e o selo "não está à venda na loja da sua região" — ficam ocultas por padrão junto dos itens sem preço.
- **11:** uma chamada que falha não derruba mais o scan: os itens que não deu para checar são contados e a tela mostra "N itens não puderam ser checados" com "Tentar de novo" (o que já deu certo vem do cache). Cada chamada tenta de novo uma vez após 5 s; depois de 5 falhas seguidas (queda ou limite da Steam) para de esperar, para o scan não travar por horas. Lista de desejos ganhou o mesmo aviso. Itens 4, 5, 9 e 11 confirmados no app pelo dono.

## ✅ Já conferido
- Scan de DLCs com o Steam aberto: terminou sem erro. A posse está certa: das DLCs instaladas, as que também estão na lista aparecem como suas, e nenhuma está como faltando.
- O marcador `DEALSCOUT_OWNED:` se mostrou necessário: a DLL da Steam realmente escreve linhas extras na saída.

## Números de referência (sua conta, 19/12/2026)
611 jogos · 363 com DLC · 4.462 DLCs · 2.021 possuídas · 2.443 faltando · lista de desejos com 689 itens · primeiro scan de uns 76 min.
