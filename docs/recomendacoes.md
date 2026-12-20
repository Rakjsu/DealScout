# DealScout — Recomendações

Refeita em 19/12/2026, depois dos itens 28 (comparar preços) e 29 (avisos e bandeja). Cada item aberto foi conferido no código atual e as novas ideias foram verificadas por um segundo revisor.
Legenda: ⬜ a fazer · ✅ feito · 🟡 feito, falta testar · ◐ parte feita. Os números são fixos; use-os para pedir ("faz a 46 e a 47"). O que já foi feito saiu da lista (resumo no fim).

## ⭐ Minha recomendação: fazer nesta ordem

| Ordem | Nº | O quê | Por que nessa posição |
|---|---|---|---|
| 1º | **29** | Testar os avisos e a bandeja no app | Já está pronto; só falta você confirmar. |
| ✅ | **46** | Iniciar com o Windows, escondido na bandeja | Feito e confirmado no app. |
| ✅ | **44** | Guardar a lista de desejos e o último scan no disco | Feito e confirmado no app. |
| ✅ | **47** | Mostrar na tela as ofertas que a checagem achou | Feito e conferido (a lista enche no primeiro aviso). |
| ✅ | **49, 50** | Selo "menor preço da história" e "economia contra a Steam" nas listas | Feito e confirmado no app. |
| ✅ | **48** | Aba "Melhores ofertas agora" | Feito e confirmado no app. |
| ✅ | **45, 56, 58** | Primeiro uso guiado e Configurações mais claras | Feito e confirmado no app. |
| ✅ | **24, 22, 61, 62** | Instalador de verdade | Feito, instalado em Arquivos de Programas e confirmado. |
| ✅ | **63, 64, 20, 21, 23, 14, 25** | Antes de o repositório virar público | Feito, CI passando e app com a CSP nova confirmado. Falta só a captura de tela do README. |
| ✅ | **52, 51** | Aviso "mais barato fora da Steam" e "Quanto custa completar" | Feito e confirmado no app. |
| ✅ | **37, 54** | Passe × DLCs avulsas; cancelar o scan e aviso ao terminar | Feito e confirmado no app. |
| ✅ | **65** | Pacotes oficiais da Steam × DLCs avulsas | Feito e confirmado no app. |
| ✅ | **27** | Visual de verdade (tema escuro de loja, capas) | Feito e aprovado no app. |
| ✅ | **18, 53** | Atualizar sem cache; silenciar avisos de um jogo ou item | Feito e confirmado no app. |
| ✅ | **55, 60, 57** | Comparar todos em blocos; Tentar de novo e idade do preço; aviso de teste | Feito e confirmado no app. |
| ✅ | **31, 41** | Histórico de preço com gráfico; Comparar todos nas DLCs | Confirmado no app; o gráfico só aparece com 2+ dias de preço guardado. |
| ✅ | **32, 12** | Aviso de pacote mais barato; DLCs da página de DLCs da loja | Feito e confirmado no app. |
| ◐ | **36** | DLCs "em breve" com data e aviso de lançamento | Instalado e rodando; nenhum item seu está "em breve" hoje (0 de 4.392), então falta ver o selo num caso real. |
| ✅ | **19, 59** | Erros técnicos traduzidos; mensagens anunciadas pelo leitor de tela | Feito e confirmado no app. |
| 🟡 | **43** | Clicar na notificação abre o app na oferta | Feito; falta conferir no app. |
| ✅ | **66** | Augmented Steam provisório (opcional) até a chave do ITAD | Confirmado no app. |
| ✅ | **38, 26** | Conferir as DLCs extras do índice; mais testes e idioma da página | 38 conferido (todas válidas); 26 feito e confirmado no app. |
| Futuro | **33** | Listas de desejos do GOG e da Epic | Adiado; os abertos agora são os parciais (31, 36, 20, 40) e os que esperam terceiros (39) e os que faltam conferir no app (43). |

---

## A. Uso no dia a dia

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 44 | ✅ | Guarda no disco a lista de desejos (com o resultado do "Comparar todos") e o último scan de DLCs. Ao abrir o app ou voltar à aba, mostra na hora o que já tinha e atualiza em segundo plano. | Hoje a lista de desejos some ao trocar de aba e precisa de novo clique; o scan some ao fechar o app e a aba de DLCs volta vazia. |
| 45 | ✅ | Primeiro uso guiado: salvar o SteamID leva para a lista de desejos (a tela já tem esse gancho, mas ele não está ligado), um botão só salva tudo, e as abas vazias explicam o próximo passo ("clique em Verificar meus jogos; a primeira vez demora e precisa do Steam aberto"). Inclui o antigo item **2** (mostrar progresso ao carregar a lista de desejos). | Quem abre o app pela primeira vez sabe o que fazer e vê que ele está trabalhando. |
| 18 | ✅ | Botão "atualizar" que ignora o cache (biblioteca 24 h, lista de desejos 1 h, preços). | Ver uma promoção nova sem esperar o cache vencer. |
| 54 | ✅ | Botão "Cancelar" no scan e uma notificação quando ele termina (hoje, com a janela na bandeja, você não fica sabendo). | Dá para parar uma operação longa e saber quando ela acabou. |
| 59 | ✅ | Acessibilidade básica: abas marcadas como abas, mensagens de status anunciadas por leitor de tela e foco visível no teclado. | Usável pelo teclado e por leitor de tela. |
| 19 | ✅ | Traduzir os erros técnicos que ainda chegam em inglês (rede, resposta inesperada, conferência de posse, GG.deals). Os erros comuns já são traduzidos. | App todo no idioma escolhido. |

## B. Avisos e checagem de preços

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 29 | 🟡 | Checagem a cada 6 h, avisos de promoção e de menor preço da história, bandeja. Falta o seu teste. | — |
| 46 | ✅ | Caixa "Iniciar com o Windows" em Configurações; o app abre escondido na bandeja. | Os avisos funcionam sem você lembrar de abrir o app. |
| 47 | ✅ | Lista "Ofertas encontradas" com o histórico dos avisos (item, promoção ou menor preço, desconto, preço, data) e atalho para a loja ou o Comparar. | Nenhuma promoção encontrada se perde, e dá para conferir que a checagem funciona. |
| 43 | 🟡 | Clicar na notificação traz o app para a frente: no item certo da lista "Ofertas encontradas" (aviso de um item só), na própria lista (vários itens) ou na aba DLCs (fim do scan). Usa o plugin de notificações (2.8.1), que já avisa o clique no desktop. No Windows só vale enquanto o aviso está na tela; depois que ele vai para a Central de Ações, o clique só abre o app, sem avisar. Falta conferir no app instalado. | Vai direto para a oferta. |
| 56 | ✅ | Quando não há nada para checar (sem lista de desejos e sem scan), dizer o motivo em vez de "0 preços · 0 avisos"; o "Checar agora" da bandeja passa a dar retorno. | Você entende por que a checagem não acha nada. |
| 57 | ✅ | Conferir a permissão de notificação e ter um botão "enviar aviso de teste". | Evita ligar os avisos e nunca receber nada sem saber por quê (importante no Mac e no Linux). |
| 53 | ✅ | Silenciar um jogo ou item na checagem (hoje "Ocultar jogo" vale só para a tela). | Sem avisos de itens que você não quer, como as DLCs do Rocksmith, e menos consultas ao GG.deals. |
| 52 | ✅ | Avisar também quando uma loja oficial fora da Steam fica pelo menos X% mais barata (só lista de desejos, por causa do limite do GG.deals). | O aviso passa a cobrir o objetivo principal: onde está mais barato. |

## C. Comparar preços

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 49 | ✅ | Selo "menor preço da história" (ou "perto do menor") nas listas, lendo do cache do GG.deals, com filtro e ordenação. | Mostra quais promoções valem a pena sem clicar em Comparar item por item. |
| 50 | ✅ | No "Comparar todos", coluna com a diferença em R$ e % contra a Steam (verde quando outra loja oficial é mais barata; keyshop à parte) e ordenação por essa economia. | Diz onde compensa comprar fora da Steam e quanto. |
| 48 | ✅ | Aba "Melhores ofertas agora": lista de desejos e DLCs em promoção juntas, ordenadas por desconto ou economia, com preço máximo e atalho para loja e Comparar. | Responde "o que está barato hoje" numa tela só. |
| 55 | ✅ | "Comparar todos" em blocos, preenchendo as colunas aos poucos, com progresso e cancelar (hoje são ~7 min com "—" em tudo). | O app não parece travado e uma falha no meio não perde tudo. |
| 60 | ✅ | Botão "Tentar de novo" dentro do Comparar quando falha, e mostrar a idade do preço. | Recupera de uma falha com um clique. |
| 51 | ✅ | "Quanto custa completar este jogo": em cada jogo das DLCs, botão que compara só as DLCs dele e mostra o total na Steam e na loja mais barata. | Responde a pergunta sem esbarrar no limite do GG.deals das 2.400 DLCs. |
| 41 | ✅ | "Comparar todos" nas DLCs, consultando aos poucos em segundo plano (limite do GG.deals não confirmado, ~1.000/hora). | Coluna "mais barato fora da Steam" também nas DLCs. |
| 65 | ✅ | Pacotes oficiais da Steam ("bundles"): para cada jogo, os pacotes da Steam que têm DLCs que você não tem, com o conteúdo exato dado pela Steam, o preço avulso e o preço estimado no pacote ("complete o conjunto"). | Cobre coleções e pacotes que não são season pass, sem adivinhar pelo nome. |
| 66 | ✅ | Augmented Steam como fonte provisória e opcional (desligada por padrão) enquanto não há chave do IsThereAnyDeal: loja mais barata e menor preço da história com loja e data no Comparar, nos selos e no gráfico. **Sai quando o 39 for feito.** | Menor preço com data já, sem esperar 2027. |
| 37 | ✅ | Quando um Season Pass ou pacote cobre DLCs que você não tem, mostrar o preço dele ao lado da soma delas avulsas, com "economia de R$ X". | Fica claro quando o passe compensa. |
| 39 | ⬜ | Quando o IsThereAnyDeal reabrir o cadastro (previsto para o 1º trimestre de 2027), criar a chave e testar com dados reais. O código está pronto. Ao ligar, remover o Augmented Steam provisório (item 66: procurar "item 66" no código). | Liga o preço em cada loja e os **cupons automáticos** das lojas. |
| 40 | ◐ | Conferir se o GG.deals traz preço de DLCs (a região BR já foi confirmada). | Confirma o formato real. |
| 31 | ◐ | Gráfico de histórico de preço por item. | Mostra se a promoção é boa de verdade. |
| 32 | ✅ | Avisar quando o item está num bundle mais barato. | Economia extra. |

## D. Precisão da lista de DLCs

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 12 | ✅ | Junta a página `store.steampowered.com/dlc/<appid>/` à lista da API, validando pelo jogo-base. | Acha DLCs que a API omite em jogos grandes (21 só no Monster Hunter: World). |
| 38 | ✅ | Conferir à mão algumas das 170 DLCs extras que vêm do índice de busca da Steam e não da página do jogo. | Confirma que são DLCs de verdade e não itens antigos. |
| 34 | ❌ | ~~DLCs de jogos que saíram da loja, via Steamworks.~~ | Fechado em 21/12/2026 sem fonte: a Steam não lista DLCs de jogos removidos (busca, página de DLCs e detalhes voltam vazios; o Steamworks só lista as DLCs do jogo em execução). Só 3 de 611 jogos estavam nessa situação. |
| 35 | ❌ | ~~Jogos do Compartilhamento Familiar como lista opcional, marcada como "compartilhado".~~ | Descartado pelo dono em 21/12/2026: não vai entrar. |
| 36 | ◐ | Mostrar "em breve" (precisa buscar a data de lançamento). | Você sabe de DLCs que vão sair. |
| 30 | ❌ | ~~Adicionar item à mão na lista de desejos.~~ | Descartado pelo dono em 21/12/2026: desnecessário. |
| 33 | ⏸ | Listas de desejos do GOG e da Epic. | Adiado pelo dono em 21/12/2026: fica para o futuro. |

## E. Instalador

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 61 | ✅ | Trocar o identificador `com.dealscout.app` (o Tauri desaconselha terminar em `.app`) **antes do primeiro instalador**, copiando o banco e as configurações da pasta antiga na primeira abertura. | Identificador definitivo; trocar depois faria todo mundo perder os dados. |
| 62 | ✅ | Ícone próprio do DealScout (hoje é o logo padrão do Tauri, inclusive na bandeja e nos avisos) e limpeza dos restos do modelo (`vite.svg`). | O app parece um produto e o aviso mostra de quem é. |
| 24 | ✅ | Gerar o instalador, instalar e conferir: aviso do Windows com nome e ícone do DealScout, bandeja e menu em português, fechar e reabrir trazendo a mesma janela, conferência de DLCs sem piscar console, "Abrir na Steam". | Garante que funciona fora do modo de desenvolvimento. |
| 22 | ✅ | Gerar só o instalador do Windows (NSIS) por enquanto, já que Mac e Linux não têm a lib da Steam, e criar uma automação no GitHub que gera o instalador a cada versão marcada. | Instalador repetível e sem pacotes que não abrem. |

## F. Antes de o repositório virar público

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 63 | ✅ | Arquivo LICENSE (ex.: MIT) e licença, repositório e autores no `Cargo.toml` e no `package.json`. | Sem licença, ninguém pode usar nem contribuir legalmente. |
| 64 | ✅ | Decidir o que fazer com a `steam_api64.dll` que está no git: conferir se a Valve permite redistribuir e, na dúvida, tirá-la do repositório e copiá-la no build. | Não publicar um binário de terceiros no histórico, que é difícil de apagar depois. |
| 20 | ✅ | README completo: o que o app faz, captura de tela, como instalar, pré-requisitos de compilação (cmake/NASM no Windows; `libdbus-1-dev` e `pkg-config` no Linux), como obter cada chave, onde elas ficam e o crédito ao GG.deals. | Quem chega consegue instalar e configurar. |
| 21 | ✅ | Limpar as linhas repetidas do `.gitignore`. O SteamID de teste já é falso. | Repositório limpo. |
| 23 | ✅ | CI mais completa: cache de cargo e npm, `cargo fmt --check`, `clippy`, checagem de tipos, auditoria de dependências, Dependabot e rodar também em Linux. | Pega erros e dependências vulneráveis antes de publicar. |
| 14 | ✅ | Definir a CSP (hoje `csp: null`). | Fecha brecha para conteúdo externo malicioso. |
| 58 | ✅ | Em Configurações, testar a chave ao salvar e poder apagar uma chave. | Chave errada aparece na hora; apagar também é privacidade. |

## G. Qualidade de código

| Nº | ✓ | O que faz | O que melhora |
|---|---|---|---|
| 25 | ✅ | Montar as URLs restantes com `.query()` — principalmente a que leva a chave da Steam no texto da URL —, avisar quando um preço vem malformado (hoje vira R$ 0) e evitar `as u32`. | Menos bugs escondidos e a chave nunca aparece em log. |
| 26 | ✅ | Mais testes (tempo limite da conferência de posse, limitador com tempo simulado, paridade pt-BR → en), proteger o `localStorage` do idioma e atualizar o `<html lang>`. | Pega regressões antes de você ver. |
| 27 | ✅ | Visual de verdade; hoje o layout é cru. | O app fica agradável de usar. |

---

## 🟡 Feito em 21/12/2026, falta conferir (item 43)
- **O que faz:** clicar numa notificação do DealScout mostra a janela (mesmo escondida na bandeja) e leva ao lugar certo. Aviso de preço de um item só: aba "Ofertas encontradas", rolando até a linha mais nova daquele jogo e destacando por 3 s (sem movimento se "reduzir movimento" estiver ligado). Aviso de vários itens ou "Checar agora" da bandeja com achados: a aba "Ofertas encontradas". Fim do scan de DLCs: aba DLCs. O aviso de teste das Configurações só mostra a janela.
- **Como funciona:** o front põe `extra` (`{ tab, appid }`) em cada `sendNotification`. O Rust registra `notification().on_action` ao iniciar (o plugin só avisa cliques quando já existe um ouvinte no momento do envio), valida o `extra` com uma lista de abas permitidas (`deals`, `wishlist`, `missingDlcs`, `offers`; `settings` e qualquer outro valor são ignorados; `appid` só inteiro de 1 a 4294967295), mostra a janela e emite `notification-open`. O alvo também fica guardado (`take_pending_open`) para o caso de o clique chegar antes de a tela estar ouvindo; a tela confere de novo (`src/lib/openTarget.ts`). Sem dependência nova.
- **Limite do Windows:** o clique só é informado enquanto o aviso está visível. Depois que ele vai para a Central de Ações, clicar abre o app pelo Windows, mas o DealScout não é avisado e fica na aba em que estava. Aceito.
- **Como testar (versão instalada):** em Configurações, ligue os avisos e use "Checar agora" com algo em promoção (ou espere uma checagem), com a janela fechada na bandeja. Clique no aviso enquanto ele aparece: a janela abre em "Ofertas encontradas" com a linha destacada. Em desenvolvimento (`tauri dev`) o aviso aparece como PowerShell; funciona, mas teste o instalado.
- Testes: 6 no Rust (`notify_open`), 29 no front (`openTarget.test.ts`).

## ✅ Feito em 21/12/2026 (item 66) — confirmado no app, provisório até o 39
- **Por quê:** o dono queria o histórico de preço já. Pesquisado: nenhuma fonte permitida e sem chave dá a série completa (só o IsThereAnyDeal, com chave, em 2027; SteamDB e afins só raspando, o que os termos proíbem). O Augmented Steam (servidor da extensão, mantido pelo próprio IsThereAnyDeal) dá, sem chave e em reais, a loja mais barata agora e o menor preço da história com loja e data — não dá a curva e falha em muitas DLCs. Não é API pública oficial; por isso entra desligado e como provisório, decidido pelo dono.
- **Como funciona:** em Configurações, junto da chave do IsThereAnyDeal, "Usar o Augmented Steam… (temporário)", desligado por padrão, com o aviso de que é não oficial e pode parar. Ligado e sem chave do ITAD, o Comparar e o Comparar todos usam ele no lugar do ITAD ("via IsThereAnyDeal (Augmented Steam, não oficial)", com link para a página do jogo no ITAD e os links de loja sem alteração) e mostram "Menor preço da história: R$ 12,99 (loja: Steam) em 27/06/2024". O selo "Menor preço da história" usa o menor entre GG.deals e ele (mesma moeda, só do que já está guardado, sem chamada extra). O gráfico ganha uma linha tracejada no menor preço; com menos de 2 dias de histórico próprio, o menor preço aparece em texto.
- **Cuidado com o serviço:** identificação honesta (`DealScout/<versão>` + repositório), até 50 jogos por chamada, no máximo 60 chamadas por hora (o servidor aceita 200), cache de 6 h (2 h para "sem dado"), pausa quando o servidor pede (429), falha nunca quebra o Comparar. Alertas em segundo plano e scan de DLCs não usam. Com chave do ITAD, a fonte oficial vence e ele não é chamado.
- **Remoção:** cada ponto no código tem o comentário "item 66"; apagar `sources/augmented.rs` e as fixtures `augmented_*.json`.
- Revisão (2 revisores + verificadores): 7 ajustes — "não encontrado" não aparece junto do menor preço, escala do gráfico e linha com a mesma regra, testes do 429, do "sem dado" e da precedência da chave, chaveiro só lido com a opção ligada, data do menor preço no fuso local, "(loja: X)" no pt-BR, texto de ajuda ligado à caixa para leitor de tela; README atualizado.

## ✅ Feito em 21/12/2026 (item 20) — README completo
- **20 — captura de tela:** o README ganhou a imagem `docs/images/best-deals.png` (aba Melhores ofertas, em inglês). Feita com dados de exemplo: o app rodou no navegador com respostas falsas (`mockIPC` do Tauri), só jogos públicos e preços fictícios, SteamID de teste. Nada da biblioteca real aparece. Os arquivos da prévia não ficaram no repositório.
- **33** adiado pelo dono para o futuro.

## ❌ Fechados em 21/12/2026 (itens 35 e 34)
- **35 — Compartilhamento Familiar:** descartado pelo dono, não vai entrar.
- **34 — DLCs de jogos que saíram da loja:** pesquisado e fechado sem fonte. Numa biblioteca de 611 jogos, só 3 estão fora da loja. Para eles e para jogos públicos removidos (ex.: 9930, 12750, 321040), o índice de busca de DLCs volta vazio, a página `/dlc/<appid>/` redireciona para a home da loja e o GetItems responde "oculto" sem DLC ligada. O Steamworks só lista DLCs do jogo em execução: o app teria de se apresentar como cada jogo removido, aparecendo "jogando" para os amigos e podendo marcar tempo de jogo, sem garantia de lista. O cache interno da Steam (`appinfo.vdf`) tem formato não documentado. Comportamento mantido: jogo fora da loja não gera DLCs faltando.

## ✅ Feito em 21/12/2026 (itens 38 e 26) — confirmado no app
- **38 — DLCs extras do índice de busca:** conferidas na loja, sem mudança de código. Numa biblioteca de 611 jogos, o índice (GetDLCForAppsSolr) trouxe 2.272 DLCs, com 46 jogos no teto de 20. Amostra de 24 jogos com a página do jogo lida na hora: dos 388 ids do índice, 27 (7%) não estão na lista do jogo; os 27 são DLC de verdade, do jogo certo e à venda (0 de outro tipo, de outro jogo ou removidos). No cache, os 1.057 ids do índice com detalhe são todos DLC. Não entrou filtro novo: sem nenhum caso inválido, uma regra "jogo-base igual" só derrubaria itens válidos (cache antigo sem jogo-base, DLC listada em vários jogos).
- **26 — testes e idioma:** a conferência de posse com tempo esgotado agora é testada com tempo simulado (dá o erro certo e o processo filho é encerrado); o limitador da loja tem testes com tempo simulado (1,5 s entre chamadas, chamadas simultâneas entram na fila) e o intervalo virou a constante `STEAM_STORE_GAP`, com teste que impede baixar de 1,5 s; pt-BR e en agora também conferem os mesmos `{marcadores}` em cada texto e nenhum texto vazio. O idioma salvo é lido e gravado com proteção (armazenamento bloqueado ou valor estranho não quebra o app: usa o idioma do sistema), e o `<html lang>` acompanha o idioma escolhido (leitor de tela pronuncia certo).
- Revisão (2 revisores + verificadores): 1 ajuste confirmado (fixar o intervalo de 1,5 s numa constante testada); 3 apontamentos refutados.

## ✅ Feito em 21/12/2026 (itens 19 e 59) — confirmado no app
- **19 — erros traduzidos:** os erros deixaram de chegar à tela como texto em inglês montado no Rust. Cada um tem um código (tempo esgotado, sem conexão, status HTTP, resposta ilegível, limite de uso, chave recusada, serviço recusou, resposta inesperada, Steam bloqueou, conferência de posse demorou/falhou, cofre de senhas, interno) e a fonte (Steam, GG.deals, IsThereAnyDeal); a tela traduz pelo idioma escolhido (`src/lib/errors.ts`) e o texto técnico fica só no log. Vale também para os erros dentro das respostas (GG.deals/ITAD no Comparar, teste de chave, resumo da checagem automática, que agora mostra o primeiro erro e "+N outra(s) falha(s)"). "Chave recusada" só quando a chave foi mesmo enviada. Resumos antigos salvos continuam abrindo. Desconhecido vira "Erro inesperado (detalhe: …)". Teste garante as mesmas chaves em pt-BR e en.
- **59 — leitor de tela:** progresso (verificação das DLCs, Lista de desejos, Comparar todos) anunciado por uma região sempre presente (`LiveStatus`, classe `.sr-only`), no máximo a cada 5 s ou na troca de etapa/fim; erros com `role="alert"`; avisos de evento (cancelado, tudo comparado, chave salva/removida, permissão e teste de notificação) em regiões sempre montadas para serem lidos; botões ocupados com `aria-busy` mantendo o nome. Com o 27 (abas e foco), o 59 fica completo.
- Revisão (2 revisores + verificadores): 9 ajustes — 401/403 sem chave não culpa a chave, várias falhas contadas, leitura de corpo vira erro de rede, erro antigo salvo mostra o detalhe, código morto removido; `aria-busy` tirado de onde calava o anúncio, avisos que surgiam junto com a região agora anunciados, cópia redundante removida, lógica do anúncio testada.

## ◐ Feito em 21/12/2026 (item 36) — rodando no app; falta um caso real de "em breve" para conferir o selo e o aviso
- **36 — "em breve":** a consulta de detalhes da Steam (GetItems) passou a pedir também a data de lançamento (`include_release`; conferido ao vivo em itens públicos: data em segundos com precisão dia/mês/trimestre/ano, ou só texto como "Em breve"/"A ser anunciada"; não há campo de pré-venda — pré-venda = ainda não lançado e já com preço). DLCs e itens da lista de desejos não lançados mostram o selo "Em breve" com a data ("Lança em 12/03/2027", "1º tri de 2027" ou o texto da Steam); pré-venda mostra o preço e "Pré-venda · Lança em …". Antes eles ficavam escondidos como "sem preço". Não entram em totais, "Quanto custa completar", pacotes, passes nem "Comparar todos". Novo filtro "Esconder 'em breve'" (mostrados por padrão). Itens não lançados são reconferidos todo dia (os demais seguem com 30 dias); a primeira verificação depois da atualização reconsulta uma vez os itens antigos sem preço.
- **Aviso de lançamento:** a checagem automática guarda se cada item está "em breve" (tabela `release_state`) e avisa "Lançou: {nome}" quando ele sai (também em Ofertas encontradas, selo "Lançou"). Primeira vez só anota; silenciado não avisa.
- **30** descartado pelo dono (desnecessário).
- Revisão (2 revisores + verificadores): 6 ajustes — itens sem bloco de lançamento não são reconsultados toda vez, pré-venda fora da conta de pacotes e passes, "Comparar todos" não gasta cota com o que não lançou, data sempre em UTC, texto repetido some, testes organizados.

## ✅ Feito em 21/12/2026 (itens 32 e 12) — confirmado no app
- **32 — aviso de pacote mais barato:** a checagem automática pega os pacotes oficiais da Steam achados na última verificação das DLCs (não procura pacotes novos; só atualiza o preço deles, cache de 1 dia, lotes de 50) e compara completar o jogo pelo pacote (regra "complete o conjunto": só o que falta, com o desconto do pacote; pacote "só inteiro" custa o preço cheio) com comprar as mesmas DLCs separadas. Avisa ("Pacote mais barato", com link do pacote em Ofertas encontradas) quando a economia cruza o limite de "mais barato fora da Steam" ou sobe 10 pontos; na primeira vez só anota, para não chover aviso depois da atualização. Usa o mesmo percentual da configuração (Desligado desliga os dois). Jogo silenciado não avisa; comparação incompleta (item sem preço, pacote com outros jogos que você não tem) não avisa; verificação das DLCs com mais de 14 dias não é usada.
- **12 — página de DLCs da loja:** medido antes em 6 jogos públicos grandes: a lista do jogo para em 200 (Monster Hunter: World tem 230) e omite coleções e pacotes de unidades (Europa Universalis IV: 33 de 75), e o índice de busca da Steam traz no máximo 20 por jogo. A página `store.steampowered.com/dlc/<appid>/` (endpoint JSON dela, 500 por chamada) trouxe 74 DLCs válidas a mais em 3 dos 6 jogos e nunca menos. Agora a verificação consulta essa página só para jogos com 20+ DLCs conhecidas (fase própria no progresso, mesmo limite de 1,5 s, cache de 7 dias, Cancelar vale), confere cada DLC nova pelo jogo-base (tipo DLC e jogo certo) e descarta o resto. Página incompleta não vai para o cache; após 3 falhas seguidas a fase para e ficam as outras duas fontes.
- Revisão (2 revisores + verificadores): 7 ajustes — preços dos pacotes também para DLCs cobertas por passe ou bloqueadas na região, texto avisando que "Desligado" desliga os avisos de pacote, verificação antiga não gera aviso, estado de pacotes limpo ao trocar de conta/região ou quando o pacote some; página da loja sem cache de lista incompleta, com freio de falhas e paginação pelas linhas devolvidas.

## ✅ Feito em 21/12/2026 (itens 31 e 41) — confirmado no app (gráfico do 31 a conferir quando houver 2+ dias de histórico)
- **31 — histórico de preço:** nova tabela `price_history` guarda o preço da Steam de cada item uma vez por dia (o último do dia vale), sem consulta extra: grava quando a checagem automática, a Lista de desejos ou a verificação das DLCs já buscam preços. Itens grátis ou sem preço ficam de fora; falha ao gravar só vai para o log. Mantém 2 anos (limpeza no máximo uma vez por dia). O painel Comparar mostra um gráfico em degraus (SVG próprio, sem biblioteca) do último ano, com o menor preço registrado em linha tracejada, o preço de agora e data/preço/desconto ao passar o mouse; ao lado, o menor da história segundo GG.deals/ITAD, na moeda deles. Com menos de 2 dias guardados, explica que o gráfico aparece com o tempo.
- **41 — Comparar todos nas DLCs:** botão "Comparar todos" na aba DLCs que faltam, em blocos com progresso e Cancelar (o mesmo da Lista de desejos, agora num componente comum), até 1.000 DLCs por vez (avisa quando há mais). As linhas ganham as colunas melhor loja oficial, economia vs Steam e revendedor de chaves; novo filtro "Mais barato fora da Steam" (ordena por economia). "Quanto custa completar" e Comparar por linha usam os mesmos resultados.
- Revisão (2 revisores + verificadores): 8 ajustes — pontos do gráfico redondos em qualquer largura, gráfico limpo ao trocar de item e aviso se falhar, preço de agora com um dia só, moeda certa no empate, código morto removido; "Comparar todos" ignora o filtro "mais barato fora" para achar itens novos, não roda junto com "Quanto custa completar" e avisa quando tudo já foi comparado.

## ✅ Feito em 21/12/2026 (itens 55, 60 e 57) — confirmado no app
- **55 — "Comparar todos" em blocos:** na Lista de desejos, busca 20 itens por vez e preenche as colunas conforme chegam; o botão mostra "Comparando… X de Y" e há "Cancelar" (para depois do bloco em andamento). O que já tem resposta não é buscado de novo. Um bloco com erro de fonte marca só aqueles itens e segue; limite de taxa do GG.deals ou falha da chamada para tudo e mostra o motivo. Sair da página também para (não gasta cota à toa).
- **60 — Comparar:** o painel mostra "Preços de {data}" (quando o GG.deals/ITAD foram consultados) com "Atualizar", e "Tentar de novo" quando a comparação ou uma fonte falhou. Os dois buscam de novo só aquele item, sem cache.
- **57 — aviso de teste:** no card de avisos das Configurações, o estado da permissão de notificação (concedida, negada, ainda não pedida — relido ao voltar para a janela) e "Enviar aviso de teste", que pede a permissão se faltar e explica o que conferir no Windows (Configurações › Sistema › Notificações, Não perturbe) se o aviso não aparecer. O plugin não informa falha de envio, por isso o texto não garante que apareceu.
- **59** ficou quase todo resolvido pelo 27 (abas de verdade e foco visível); falta anunciar as mensagens de status ao leitor de tela.
- Revisão (2 revisores + verificadores): 4 ajustes — o Comparar em blocos para ao sair da página; erro ao ler a permissão não vira "negada"; permissão relida ao voltar para a janela; botão de teste sem clique duplo.

## ✅ Feito em 21/12/2026 (itens 18 e 53) — confirmado no app
- **18 — atualizar sem cache:** Lista de desejos ganha "Atualizar agora" (busca a lista e os preços de novo); DLCs que faltam ganha "Verificar sem cache" (relê a biblioteca — pega jogo comprado hoje — e os preços); Melhores ofertas ganha "Atualizar preços" (roda a checagem buscando todos os preços na hora e recarrega a lista; fica desligado enquanto qualquer checagem roda, inclusive a da bandeja). Nomes, tipos e listas de DLC de cada jogo continuam no cache (relê-los levaria horas com o limite da Steam). A checagem automática e a da bandeja não mudaram.
- **53 — silenciar avisos:** "Silenciar avisos" / "Reativar avisos" nas linhas da Lista de desejos, Melhores ofertas e Ofertas encontradas, e no cabeçalho de cada jogo da aba DLCs (silenciar um jogo silencia todas as DLCs dele, inclusive as novas). Item silenciado mostra "Avisos silenciados", não gera nenhum aviso (promoção, menor preço, mais barato fora da Steam) e não gasta consulta do GG.deals; continua sendo acompanhado, então reativar não dispara aviso velho. Card "Avisos silenciados" nas Configurações, com "Reativar". O que já está no histórico continua lá.
- Revisão (2 revisores + verificadores): 7 ajustes — botão "Atualizar preços" desligado também quando a checagem começou pela bandeja; erro e checagem parcial aparecem; reativar não traz aviso velho de "mais barato fora da Steam"; mais testes (cache com idade 0, silenciados fora das consultas); lista de silenciados corrompida vai para o log; erro ao silenciar aparece na tela.

## ✅ Feito em 21/12/2026 (item 27) — aprovado no app
- **27 — visual:** escolhas do dono: tema escuro de loja e capas nas listas. Fundo azul-escuro com cartões, cores em variáveis CSS (`src/styles.css`, por seções); desconto em selo verde, preço final em destaque, "menor preço" em dourado, revendedor de chaves em âmbar. Cabeçalho com o ícone e abas de verdade (teclado: setas, Home e End; leitor de tela: tablist/tabpanel). Capa de 92×43 ao lado do nome em Ofertas, Lista de desejos, DLCs e Ofertas encontradas (`src/lib/Cover.tsx`: tenta a imagem do item, depois a cápsula e o cabeçalho da Steam, e por fim um espaço neutro; carrega só quando aparece). Cada jogo da aba DLCs vira um cartão com as linhas de custo, passe e pacotes. Comparar, Configurações e filtros no mesmo estilo; foco visível em tudo; respeita "reduzir movimento". Sem dependência nova nem fonte externa; a CSP não mudou. Funcionamento igual: só classes, a capa e o cabeçalho mudaram.
- Conferido numa prévia com dados de exemplo (ofertas, DLCs, ofertas encontradas e Configurações).
- Revisão (2 revisores + verificadores): 10 ajustes — coluna de ações sem cortar botões, regras de largura só na tabela do jogo, abas acessíveis com teclado, indicador da aba sem cortar, capa com outras imagens antes de desistir, links com sublinhado discreto, linhas de pacotes com estilo; e selos curtos numa linha só.

## ✅ Feito em 21/12/2026 (item 65) — confirmado no app
- **65 — pacotes oficiais da Steam:** pedido depois do teste do 37 ("tem mais tipos de pacotes sem ser season pass"). O scan pergunta à Steam (API pública da loja, sem chave) quais pacotes oficiais existem para cada jogo com DLCs faltando e o conteúdo exato de cada um. Na aba DLCs, cada jogo ganha "Pacotes na Steam": nome, quantas DLCs que você não tem, preço avulso, preço estimado no pacote (regra "complete o conjunto" da Steam: só o que falta, com o desconto de pacote; "~" porque a Steam calcula o exato no carrinho) e "Ver na Steam". Pacote vendido só inteiro mostra o preço cheio. Se o pacote traz outros itens que você não tem (outros jogos, DLCs de outro jogo), a linha avisa e não promete economia. Pacote com só 1 DLC faltando não aparece. Até 5 por jogo. Melhor esforço: falha nos pacotes não derruba o scan. Cache: lista de pacotes do jogo 7 dias, detalhes do pacote 1 dia. Pacotes de músicas do Rocksmith (uma DLC só) continuam fora: a Steam não diz quais músicas eles contêm.
- Revisão (2 revisores + verificadores): 7 ajustes — DLCs de outros jogos no mesmo pacote contam como itens extras; falhas da API não ficam guardadas no cache; texto de pacote vendido só inteiro; pacotes completos antes dos incompletos; singular e plural; mais testes.

## ✅ Feito em 20/12/2026 (itens 37 e 54) — confirmado no app
- **37 — passe × DLCs avulsas:** quando a descrição de um passe, pacote ou melhoria cita pelo nome pelo menos duas DLCs do jogo que você não tem (e ele custa pelo menos o preço cheio de cada uma), a linha do passe mostra "Inclui pelo menos N DLCs que você não tem: avulsas R$ X · passe R$ Y · economia de R$ Z" — ou diz que as avulsas saem mais baratas, ou que dá o mesmo preço. Cada DLC incluída ganha "Também no <passe>". Usa as mesmas regras cautelosas da cobertura de passes (só o que a descrição nomeia; descrições com "vendido separadamente"/"não incluso" ficam de fora), por isso o "pelo menos". Se alguma DLC incluída não tem preço, a linha não afirma que as avulsas saem mais baratas. As somas usam todas as DLCs do jogo, mesmo as escondidas por filtro, e o total do jogo não muda. Precisa de um scan novo.
- **54 — cancelar e avisar:** durante o scan aparece "Cancelar"; ele para na hora (até no meio de uma consulta), não apaga a lista anterior e a tela volta a mostrá-la com "Scan cancelado". Quando um scan termina com a janela escondida ou sem foco, chega uma notificação ("Scan de DLCs terminado — Você ainda não tem N DLCs em M jogos", ou o erro), se os avisos estiverem ligados nas Configurações.
- Revisão (2 revisores + verificadores): 5 ajustes pequenos — texto de empate (mesmo preço), DLC sem preço não inverte o veredito, descrição que diz "vendido separadamente" não conta, código de cobertura compartilhado com teste, e a frase da notificação no singular.

## ✅ Feito em 20/12/2026 (itens 52 e 51) — confirmado no app
- **52 — aviso "mais barato fora da Steam":** em Configurações, "Avisar quando outra loja oficial estiver mais barata que a Steam" (Desligado, 10%, 20%, 30% ou 50%; padrão 20%). A checagem automática consulta no GG.deals os jogos da lista de desejos (só ela, por causa do limite da API) e avisa quando a loja oficial mais barata fica pelo menos esse tanto abaixo da Steam. Precisa da chave do GG.deals.
  - Não inunda: a primeira vez que vê um jogo só anota a diferença; avisa quando ela passa do limite e de novo se crescer 10 pontos; mudar o limite não dispara avisos de coisas que já estavam assim.
  - As consultas de "menor preço da história" têm prioridade e são feitas à parte, então uma falha na lista de desejos não as perde. No máximo 500 consultas por checagem.
  - O aviso entra no histórico (aba Ofertas) com "Mais barato fora da Steam", "-N% vs Steam", o preço da loja, o da Steam e "Ver no GG.deals", com crédito ao GG.deals.
  - O banco ganha colunas novas (`watch_state.cheaper_pct`, `alert_log.steam_price` e `url`), adicionadas sozinhas em bancos antigos.
- **51 — "Quanto custa completar":** em cada jogo da aba DLCs que faltam, um botão compara só as DLCs mostradas dele (respeita os filtros; até 1.000) e mostra o total na Steam, o total comprando cada uma onde está mais barata (com a economia e quantas estão mais baratas fora da Steam) e, à parte, o total com revendedores de chaves. Diz quantas ficaram de fora (sem preço, outra moeda) ou ainda não foram comparadas; se a comparação falhar, mostra o erro em vez de "economia de R$ 0". Ao mudar um filtro, as DLCs novas são comparadas sozinhas.
- Revisão (2 revisores + verificadores): 9 ajustes — não avisar em massa ao baixar o limite; consultas de menor preço separadas das da lista de desejos; DLCs não comparadas contadas à parte; erro da comparação visível; sem consultas duplicadas com clique duplo; texto do aviso em lista; mais testes.

## ✅ Feito em 20/12/2026 (itens 63, 64, 20, 21, 23, 14 e 25) — CI passando e confirmado no app
- **Conferido:** a CI no GitHub passou (testes no Windows e no Linux, gitleaks e auditoria), e o app instalado com a CSP nova funciona (abas, imagens, Comparar, Abrir na Steam, avisos e scan). O item 20 fica ◐ até entrar a captura de tela no README.
- **63 — licença:** arquivo `LICENSE` (MIT, "DealScout contributors") e licença, autor e repositório no `Cargo.toml` e no `package.json`.
- **64 — DLL da Valve fora do git:** a `steam_api64.dll` saiu do repositório (e entrou no `.gitignore`). O `build.rs` a copia do pacote `steamworks-sys`, que traz o mesmo arquivo da Valve (conferido byte a byte), antes de o Tauri montar o instalador. Ela só é exigida no Windows (`tauri.windows.conf.json`). O instalador continua levando a DLL, como o SDK da Steam permite. Ela ainda existe nos commits antigos; apagar de lá exigiria reescrever o histórico (força no push), o que não foi feito.
- **20 — README completo:** o que o app faz, como instalar (inclusive o aviso do SmartScreen), como obter cada chave e para que serve, onde ficam chaves e dados, como compilar no Windows e no Linux, fontes de dados com crédito ao GG.deals, e aviso de que não há vínculo com a Valve. Falta a captura de tela.
- **21 — `.gitignore`:** linhas repetidas removidas e organizadas por grupo.
- **23 — CI mais completa:** testes em Windows e Linux, com cache de npm e cargo, `cargo fmt --check`, `clippy` sem avisos, checagem de tipos (build da tela), `npm audit` e `cargo audit`, mais o gitleaks que já existia. Dependabot semanal para npm, cargo e GitHub Actions. O `cargo audit` achou 4 falhas em dependências indiretas (quinn-proto, quinn-udp, webpki-root-certs), já atualizadas.
- **14 — CSP:** a tela só carrega scripts e estilos do próprio app e só conversa com o backend do Tauri. Fica bloqueado conteúdo externo, formulários e molduras. No modo de desenvolvimento a CSP fica desligada, por causa do recarregamento automático do Vite.
- **25 — URLs e preços:** as chamadas à Steam passam os parâmetros com `.query()`, então a chave nunca fica no texto da URL. Um preço malformado vira "sem preço" (e vai para o log) em vez de R$ 0. Saíram os `as u32` sobre dados da API. Ganhou um teste.
- **Varredura do histórico:** 46 commits sem dados pessoais. Os únicos SteamIDs são os falsos dos testes, e os autores usam o e-mail noreply do GitHub.
- **Revisão** (2 revisores + verificadores): 1 ajuste. A DLL constava como recurso obrigatório em todas as plataformas, o que quebraria a CI no Linux; agora consta só no Windows.

## ✅ Feito em 19/12/2026 (itens 61, 62, 22 e 24) — instalado e confirmado
- **61 — identificador definitivo:** `com.dealscout.app` virou `com.dealscout.desktop`. Na primeira abertura, o app copia da pasta antiga o banco (listas salvas, histórico de ofertas, configurações) e as preferências da tela (idioma e filtros). Ele copia e não apaga: a pasta antiga fica como cópia de segurança. A cópia é feita num nome temporário e só vale quando termina, então uma falha é tentada de novo na próxima abertura. As chaves ficam no cofre de senhas do sistema e não mudam. A opção "Iniciar junto com o computador" precisa ser marcada de novo no app instalado.
- **62 — ícone próprio:** etiqueta de preço com "%" em azul, gerada de `assets/icon.svg` (`npx tauri icon assets/icon.svg`). Vale para a janela, a bandeja, o instalador e os avisos. Saíram os restos do modelo (`vite.svg`, `tauri.svg`, `react.svg`), e o título da página virou "DealScout".
- **22 — só instalador do Windows:** o build gera apenas o instalador NSIS (em português e inglês). A pedido, ele instala em **Arquivos de Programas** (`C:\Program Files\DealScout`, para todos os usuários, pede administrador) em vez de `AppData\Local\DealScout`; os dados continuam em `AppData\Roaming\com.dealscout.desktop`. Nova automação `.github/workflows/release.yml`: ao empurrar uma tag `v0.1.0`, o GitHub roda os testes, gera o instalador e cria um rascunho de release com ele, para você revisar e publicar.
- **24:** instalador gerado em `src-tauri/target/release/bundle/nsis/`, instalado em `C:\Program Files\DealScout` e conferido: banco e preferências vieram da pasta antiga, DLL da Steam no lugar, bandeja, avisos e scan funcionando.
- Revisão (2 revisores + verificadores): 1 ajuste — a cópia da pasta antiga ficou à prova de falha no meio do caminho.

## ✅ Feito em 19/12/2026 (itens 45, 56 e 58) — confirmado no app
- **45 — primeiro uso guiado:** as Configurações têm agora **um botão Salvar só** (SteamID, região e todas as chaves de uma vez). Ao salvar o SteamID pela primeira vez, o app vai direto para a Lista de desejos e já começa a carregar. As abas vazias explicam o próximo passo (lista de desejos: perfil público; DLCs que faltam: Steam aberto, chave da Steam e detalhes de jogos públicos). Ao carregar a lista de desejos aparece o progresso ("Carregando preços: X de Y itens…"). O antigo item 2 entrou aqui.
- **56 — checagem vazia explicada:** quando não há nada para checar, a checagem diz por quê (sem SteamID salvo, ou lista de desejos vazia/privada e sem scan) em vez de "0 preços · 0 avisos". O "Checar agora" da bandeja sempre responde com uma notificação (mesmo com a janela escondida), salvo quando os avisos de promoção já foram notificados.
- **58 — chaves testadas e removíveis:** ao salvar, a chave é testada com uma chamada real (Steam: a mesma consulta de jogos do scan; GG.deals: um preço). A tela mostra "funciona" ou o motivo da falha; a chave fica guardada mesmo se o teste falhar (ex.: sem rede). A chave do IsThereAnyDeal ainda não é testada (não há chave para testar até 2027). Cada chave guardada tem "Remover chave", que apaga do cofre de senhas do sistema.
- Revisão (2 revisores + verificador): 2 ajustes — se uma chave der erro ao salvar, as listas ainda são avisadas da troca de conta; e só o primeiro salvamento carrega a lista de desejos sozinho.

## ✅ Feito em 19/12/2026 (item 48) — confirmado no app
- Aba nova **Melhores ofertas**, agora a primeira e a que abre por padrão: tudo o que está em promoção na Steam da lista de desejos e das DLCs que faltam (último scan), numa lista só. Ordenar (desconto, economia, preço, nome), filtrar por origem (lista de desejos / DLCs), desconto mínimo, preço máximo, "só no menor preço ou perto" e trilhas sonoras; selo de menor preço; "Abrir na Steam" e "Comparar"; mostra 200 por vez. Passes já cobertos e DLCs fora da sua região ficam de fora; item que está nas duas listas aparece uma vez.
- Os preços vêm do mais novo que o app tem: a checagem automática (a cada 6 h) atualiza, então a aba fica em dia mesmo sem recarregar a lista de desejos ou escanear de novo.
- Revisão (2 revisores + verificadores): 1 ajuste — quando nada está em promoção, a aba agora diz isso em vez de mandar carregar as listas de novo.

## ✅ Feito em 19/12/2026 (itens 49 e 50) — confirmado no app
- **49:** selo **★ Menor preço da história** quando o item está em promoção na Steam pelo menor preço já registrado pelo GG.deals em lojas oficiais, e **Perto do menor preço** até 10% acima. Aparece na lista de desejos e nas DLCs que faltam, com a caixa "Só no menor preço ou perto" para filtrar. Usa só os preços já buscados (Comparar e checagem automática), sem consultas novas, então itens nunca comparados ficam sem selo. Item fora de promoção nunca ganha selo: um jogo que nunca teve desconto tem o preço cheio como "menor".
- **50:** depois do **Comparar todos** na lista de desejos, coluna **Economia vs Steam** (em verde: "R$ X a menos (-Y%)") quando uma loja oficial está mais barata, e a caixa "Maior economia fora da Steam primeiro". Keyshops continuam à parte.
- Revisão (2 revisores + verificadores): 1 ajuste de desempenho corrigido (a lista era recalculada a cada atualização da tela).

## ✅ Feito em 19/12/2026 (item 47) — conferido no app
- Aba nova **Ofertas encontradas**: tudo o que a checagem de preços avisou (promoção nova ou maior, ou ★ menor preço da história), do mais novo para o mais antigo, com data, desconto e o preço no momento do aviso. Cada linha tem "Abrir na Steam" e "Comparar"; há "Limpar histórico". Guarda os 500 avisos mais recentes, mesmo com as notificações desligadas. A lista se atualiza sozinha quando uma checagem termina.
- Revisão: 1 detalhe corrigido (avisos de uma mesma checagem agora aparecem na mesma ordem da notificação).
- Conferido: a aba abre e a checagem das 21:10 olhou 2.597 preços sem erro e sem avisos, então a lista ainda está vazia. Ela começa a encher no primeiro aviso de promoção.

## ✅ Feito em 19/12/2026 (itens 44 e 46) — confirmado no app
- **46:** Configurações → Avisos de preço ganhou "Iniciar junto com o computador (escondido na bandeja)", desligado por padrão. Ligado, o app abre no login só com o ícone da bandeja; a janela aparece pelo ícone ou abrindo o app de novo. A opção é lida do próprio Windows, então mostra o estado real. No modo de desenvolvimento ela registra o executável de teste: para valer de verdade, ligue de novo depois de instalar (item 24).
- **44:** a lista de desejos e o último scan de DLCs ficam guardados. Ao abrir o app a lista de desejos aparece na hora (com "Lista de DD/MM HH:MM") e é atualizada em segundo plano; a aba de DLCs mostra o último scan com a data, sem precisar escanear de novo. Trocar de aba não perde mais a lista nem o "Comparar todos" (que vale só até fechar o app). Trocar o SteamID ou a região em Configurações apaga as cópias da conta anterior.
- A revisão (2 revisores + verificadores) achou 1 problema real, corrigido: listas guardadas continuariam aparecendo depois de trocar de conta ou de região.

## ✅ Já feito (detalhes no histórico do git)
1 lotes de 100 · 3 fila atrás do scan · 4 cache enxuto (24,6 → 2,8 MB) · 5 cache longo · 6 sem repetidas · 7 sem não-DLC · 8 passes já cobertos · 9 fallback da loja dos EUA · 10 progresso guardado · 11 itens que falham avisados · 13 SteamID fora do terminal · 15 agrupar por jogo · 16 filtros · 17 ordenar · 28 comparar preços (GG.deals, confirmado em R$) · 29 checagem, avisos e bandeja (falta testar).
Descartados por você: preço-alvo e cupons manuais (os cupons das lojas virão do IsThereAnyDeal, item 39). O item 2 entrou no 45 e o 42 saiu junto com os cupons manuais.

## Números de referência (sua conta, 19/12/2026)
611 jogos · 363 com DLC · 4.462 DLCs · 2.021 possuídas · 2.443 faltando · lista de desejos com 689 itens · primeiro scan de uns 76 min.
