# Mercado: qualquer ativo, seguidos e rastreador

Três telas da Análise que olham além da carteira:

- **Página de qualquer ativo** (`#/mercado/ativo/<SÍMBOLO>`): ação, unit ou FII
  da B3, aberta pela busca de ticker, pelo rastreador e pelos seguidos.
- **Seguidos** (`#/mercado/seguidos`): ativos que a pessoa acompanha sem ter na
  carteira.
- **Rastreador** (`#/mercado/rastreador`): o universo inteiro de ações e FIIs,
  filtrado pelos critérios da pessoa.

**Nada daqui entra no aporte nem no patrimônio.** O Prumo informa, não
recomenda: o rastreador não tem lista pronta ("as mais baratas", "as melhores")
nem ranking; a ordem é a que a pessoa escolhe, e o padrão é o ticker. O
[Selo Prumo](selo.md) é um filtro, com os limites e as notas da pessoa, e não
ordena nada. A página do ativo não tem teto, referências de preço nem
"comprar": tem "Seguir" e "Adicionar à carteira" (o cadastro de sempre, com o
ticker já escrito).

O código: regra pura em `backend/src/domain/market.rs`, a tarefa em
`backend/src/market/` (`b3.rs` são as fontes), o banco em
`backend/src/store/market.rs` (migração 0041), as rotas em
`backend/src/http/market.rs` (contrato em [api.md](api.md#mercado)) e as telas em
`frontend/src/features/market/`. O histórico diário desde 1995 (para a
simulação) tem regra pura em `backend/src/domain/b3_history.rs`, a tarefa e a
leitura em `backend/src/b3_history/` e o banco em
`backend/src/store/b3_history.rs` (migração 0083; a conferência dos
desdobramentos do Yahoo, em `backend/src/store/b3_history_yahoo.rs`, na 0085):
[Histórico desde 1995](#histórico-desde-1995).

## Fontes

| Fonte | Endereço | Tamanho | Quando | O que dá |
|---|---|---|---|---|
| Série diária de cotações da B3 (COTAHIST) | `https://bvmf.bmfbovespa.com.br/InstDados/SerHist/COTAHIST_D<DDMMAAAA>.ZIP` | ~600 KB compactado, ~4 MB aberto (pregão de 27/11/2026) | um arquivo por pregão, publicado no começo da noite (o de 27/11 saiu às 20h31 de Brasília) | fechamento, volume e ISIN de todo papel negociado |
| Página do emissor na B3 | `sistemaswebb3-listados.b3.com.br/.../GetListedSupplementCompany` e `.../GetListedSupplementFunds` (as mesmas dos proventos automáticos e dos fundamentos) | ~10 KB | cada emissor do universo a cada 3 dias | total de ações (ou de cotas), código CVM, nome de pregão e os proventos em dinheiro de ~12 meses, por ISIN |
| Dados abertos da CVM | os mesmos arquivos de [fundamentos.md](fundamentos.md) | — | os mesmos | balanços das companhias e informes dos FIIs |
| Classificação setorial da B3 e tipo de FII pelo balanço | os mesmos de [saude.md](saude.md) (`sector_reference`) | — | os mesmos | setor, subsetor e segmento; tipo e segmento declarado |
| Estatísticas históricas dos índices da B3 | `sistemaswebb3-listados.b3.com.br/indexStatisticsProxy/IndexCall/GetPortfolioDay/<base64>` (o mesmo do IFIX do Desempenho, [desempenho.md](desempenho.md)), códigos `IFIX`, `SMLL`, `IDIV` e `IBXX` | ~9 KB por índice e ano | no refazer da tabela, só o que falta até o pregão dela (perto de um pedido por índice por dia) | o fechamento de cada pregão: IFIX, Small Cap, Dividendos e IBrX 100 |
| Ibovespa (`^BVSP` no Yahoo) | o mesmo do Desempenho | — | junto com os da B3 | o fechamento de cada pregão |
| SGS do Banco Central (série 12) | o mesmo do Desempenho | — | junto com os índices | o CDI de cada dia útil |
| Histórico de proventos do Yahoo (`dividend_cache`) | o mesmo da Renda ([renda.md](renda.md)) | — | não é pedido pelo mercado: usa o que a Renda guardou | proventos antes do que a B3 cobre, no retorno total |
| Série anual de cotações da B3 (COTAHIST) | `https://bvmf.bmfbovespa.com.br/InstDados/SerHist/COTAHIST_A<AAAA>.ZIP` (o mesmo host do diário) | de 5 MB (1995) a 108 MiB compactado (2026 até 11/12; 889 MiB aberto); os 32 anos somam 725 MiB compactados, 5,5 GiB abertos | uma vez por ano de 1995 até hoje, lido em fluxo ([Histórico desde 1995](#histórico-desde-1995)) | todo pregão do ano de todo papel |
| Histórico de proventos do emissor na B3 | `sistemaswebb3-listados.b3.com.br/listedCompaniesProxy/CompanyCall/GetListedCashDividends/<base64>` (o mesmo host da página do emissor), pelo nome de pregão, 120 linhas por página | ~38 KB por página | cada companhia do histórico a cada 7 dias (a que saiu da bolsa, a cada 180) | os proventos em dinheiro de toda a história que a B3 tem (desde 1995–1998, conforme o emissor), por espécie |
| Carteira do dia do ITAG na B3 | `sistemaswebb3-listados.b3.com.br/indexProxy/indexCall/GetPortfolioDay/<base64>` (o mesmo host), `{"language":"pt-br","pageNumber":1,"pageSize":400,"index":"ITAG","segment":"1"}` | dezenas de KB | uma vez por dia; até 90 s por leitura e nova tentativa 1 hora depois de uma falha | as ações na lista da B3 com tag along melhor que o da lei, com a data da carteira: confirma o tag along do [Selo Prumo](selo.md#a-tarefa) |

O retorno no período não traz host novo: a B3 dos índices, o SGS e o Yahoo já
eram usados pelo Desempenho e pela Renda. A metodologia de cada índice, na B3
(conferida em 11/12/2026; os cinco são índices de **retorno total**, que
reinvestem os proventos):
[Ibovespa](https://www.b3.com.br/data/files/9C/15/76/F6/3F6947102255C247AC094EA8/IBOV-Metodologia-pt-br__Novo_.pdf),
[IFIX](https://www.b3.com.br/data/files/70/36/38/B2/F9E615107623A41592D828A8/IFIX-Metodologia-pt-br.pdf),
[SMLL](https://www.b3.com.br/data/files/4C/70/8E/79/75B217102C51CE07DC0D8AA8/MetodologiaSMLL_PT.pdf),
[IDIV](https://www.b3.com.br/data/files/15/D0/4D/4A/4E5D061099BE5706790D8AA8/MetodologiaIDIV_PT1.pdf) e
[IBrX 100](https://www.b3.com.br/data/files/CA/41/5A/43/96D947102255C247AC094EA8/IBXX-Metodologia-pt-br__Modelo_Novo_.pdf).
A primeira data de cada série na B3: SMLL 31/08/2005, IDIV 29/12/2005 (1.000
pontos), IBrX 100 desde 1995; o Prumo guarda só os últimos 420 dias dos três.

**Host novo: só `bvmf.bmfbovespa.com.br`** (para o `egress` do deploy). Pública,
sem login, chave nem cadastro; responde 200 direto (está atrás da Cloudflare,
mas sem desafio). Pedido pelo `http_client()` do app, que se identifica de forma
genérica. Antes da publicação do dia, e em dia sem pregão, responde 404.

### Lendo a COTAHIST

Texto de largura fixa, uma linha de 245 caracteres por papel e mercado
(cabeçalho `00`, papéis `01`, rodapé `99`). Campos usados: data (3–10), código
BDI (11–12), código de negociação (13–24), tipo de mercado (25–27), nome curto
(28–39), último preço (109–121), negócios (148–152), volume (171–188), fator de
cotação (211–217) e ISIN (231–242). Preço e volume têm duas casas implícitas.

- **Universo.** Mercado à vista (`010`), código BDI de lote padrão ou de regime
  especial (`02`, `05`–`09`, `11`) com ISIN de ação (`ACN`) ou de unit (`CDA`
  ou `UNT`), e FII (BDI `12`, ISIN `CTF`). Ficam fora opção, termo, BDR
  (`BDR`), ETF (BDI `14`, também `CTF`), FIAGRO (BDI `13`), direito e recibo, e
  o ticker que não é 4 caracteres + 1 ou 2 dígitos. Medido no pregão de
  27/11/2026: 650 papéis (361 ações, 30 delas só no fracionário naquele dia; 11
  units; 278 FIIs).
- **A classe do ISIN** (posições 7 a 9) diz ação ou unit, uma regra só
  (`domain::market::share_kind`) para o lote padrão e para o papel que só
  negociou no fracionário. Quase toda unit tem `CDA`; a BPAC11
  (`BRBPACUNT006`) tem `UNT` e ficava fora do universo até 11/12/2026. Na
  varredura do arquivo anual de 2026 da B3, a única outra `UNT` do mercado à
  vista é a PPLA11, com o BDI `35` do segmento de BDR: fica fora pelo BDI,
  como todo BDR. A RAIZ55 e a GOLL54 (classe `A01`) não são units e também
  ficam fora.
- **Versão do universo.** `market_quotes` só guarda os papéis do universo,
  então a regra que passa a aceitar um papel novo sobe a versão
  (`domain::market::UNIVERSE_VERSION`; 2 desde a `UNT`), e cada pregão guarda
  a versão com que foi lido (`market_sessions.universe_version`, migração
  `0079`; nulo, lido antes dela, é a 1). O pregão lido com uma versão anterior
  é lido de novo pela tarefa ([A tarefa](#a-tarefa), passo 1).
- **Preço por unidade.** O preço é o do **lote padrão** dividido pelo **fator de
  cotação** (papel cotado por lote de mil tem fator 1000: R$ 1.250,00 vira
  R$ 1,25). O fracionário (`PETR4F`, mercado `020`, BDI `96`) nunca dá preço:
  só soma volume e negócios ao papel do mesmo ISIN. Papel que só negociou no
  fracionário naquele pregão entra sem preço; o preço dele é o último pregão
  com lote padrão.
- **Data do pregão.** É a dos registros (data, 3–10, em toda linha `01`). A do
  cabeçalho é a da **geração** do arquivo, e a B3 às vezes gera depois da
  meia-noite: o pregão de 28/11/2025 vem num arquivo de 29/11. A do cabeçalho
  só vale no arquivo sem nenhum registro.
- Arquivo de outro dia (registro de outro pregão, ou dois pregões no mesmo
  arquivo), sem cabeçalho ou com linha curta é **falha**, não "pregão vazio".

## A tarefa

Uma rodada por hora (`market::MarketService`), na chave dos fundamentos
(`FUNDAMENTALS_ENABLED`). Cada passo falha sozinho; o que estava gravado
continua valendo.

1. **Pregões.** Os dias de pregão (calendário do Prumo, `domain::tax::calendar`)
   dos últimos 45 dias que ainda não foram lidos: na primeira vez, ~30 arquivos;
   depois, um por dia. O do dia só depois das 20h de Brasília. Arquivo ausente
   (404) tenta de novo em 3 horas nos últimos 5 dias; o mais velho (o do
   preenchimento), em 12 horas, até a B3 responder 3 vezes que não há arquivo
   (`market_sessions.absent_tries`, migração `0078`): um 404 de uma hora não
   vira feriado para sempre. Enquanto a resposta não vale, o dia conta como
   ainda não lido (`history_pending`). Depois, o dia em que o Ibovespa fechou
   (`index_history`) é pregão cujo arquivo a B3 não tem mais
   (`session_unavailable`); sem fechamento do Ibovespa, um feriado que o
   calendário não conhece (não é pregão). Falha, em 1 hora.
   Depois, o **preenchimento** dos pregões de 46 a 420 dias atrás (o retorno de
   12 meses precisa deles): até 40 arquivos por rodada, do mais velho para o
   mais novo (as datas-base primeiro), um por vez, com a mesma reserva e o mesmo
   registro; o primeiro preenchimento (~250 pregões) leva umas 7 rodadas. Fica
   guardada a janela de 420 dias (`market_quotes`, `market::KEEP_DAYS`), ~800
   linhas por pregão, e a dos ETFs do mesmo arquivo (`etf_sessions`: o
   fechamento e o volume, ~150 linhas por pregão) pelo mesmo tempo: o
   questionário de ETF lê 30 pregões, o ETF como benchmark do retorno no
   período, 13 meses. Pregão lido sem os ETFs guardados (por uma versão que os
   deixava de fora, ou que guardava só 120 dias e apagou o resto) é lido de
   novo só para eles, do mais novo ao mais velho, até 40 por rodada
   (`market::ETF_REREAD_PER_ROUND`; ~200 na primeira vez). O pregão guarda
   quantos ETFs gravou (`market_sessions.etf_rows`, migração `0076`): o que
   gravou algum e não tem mais as linhas volta para a releitura.
   O pregão lido com uma versão do universo anterior à de agora é lido de
   novo inteiro (o universo e os ETFs do mesmo arquivo, um download só), do
   mais novo ao mais velho, até 40 por rodada
   (`market::UNIVERSE_REREAD_PER_ROUND`; os ~290 da janela em umas 8
   rodadas), antes da releitura só dos ETFs. A série dos papéis que já
   estavam sai igual; o papel novo ganha o histórico. Falha fica no log e o
   pregão volta em 6 horas (a reserva). Enquanto o pregão não foi relido, ele
   conta como ainda não lido **para o papel novo** (`history_pending` no
   retorno no período, nunca `listed_after_base_date`); para os outros, vale
   como lido. Toda releitura (do universo ou dos ETFs) refaz a tabela e o
   retorno no período na mesma rodada, como o pregão novo. Todo pregão lido
   (o do dia, o do preenchimento, o relido) vai também para o histórico desde
   1995, do mesmo arquivo ([abaixo](#histórico-desde-1995)); falha ali só vai
   ao log, e a tarefa do histórico relê o pregão que faltar.
2. **Emissores.** A página de cada emissor do universo, nunca lido primeiro e
   depois o mais velho, a cada 3 dias; até 400 por rodada, com 0,8 s entre
   pedidos (como as outras buscas na B3). O código CVM e o total de ações vão
   para `b3_issuer_cvm`, o mesmo lugar dos fundamentos; os proventos, para
   `market_dividends`, e os eventos em ações (bonificação, desdobramento,
   grupamento), para `market_stock_events` (migração `0055`). Os dois
   **acumulam**, como os proventos da carteira: sai só o que a B3 deixou de
   listar dentro do período que a resposta cobre (data com a partir da mais
   velha dela), e resposta sem nenhum não apaga nada. Emissor com código CVM
   novo acorda a tarefa dos fundamentos.
3. **A tabela do rastreador** (`market_screen`), refeita quando chega pregão
   (também o do preenchimento e o relido), quando um emissor foi lido, quando um índice
   guardado ficou mais novo que o do retorno no período, ou a cada 6 horas (os
   balanços mudam sem aviso). Antes, os índices de referência (Ibovespa, IFIX,
   SMLL, IDIV, IBrX 100) são completados até o pregão da tabela e o CDI até o
   anterior, desde 420 dias atrás (`index_sync`, com as fontes de cotação
   ligadas, `QUOTES_ENABLED`; não depende de `SNAPSHOT_AT`). Os fundamentos são
   lidos em lotes de 50 papéis pelo mesmo caminho da carteira
   (`Store::fundamentals_for_assets`) e soltos; o retorno no período
   ([abaixo](#retorno-no-período)), em lotes de 100 ISINs. A troca da tabela e
   dos retornos é uma transação (quem lê no meio vê a velha). Quem lê também
   lê de uma vez: o Rastreador (`POST /market/screen`, `screen_assets`) e o
   retorno do perfil do MCP leem a rodada, os retornos dos benchmarks, a
   página e as contagens numa transação `repeatable read` só de leitura
   (`Store::market_snapshot`), então uma troca no meio nunca faz a rodada de
   um pregão encontrar os benchmarks de outro (o falso
   `benchmark_unavailable`). E a linha só leva o retorno da janela da rodada
   (o `join` com `market_returns` confere `base_date` e `end_date`): uma
   réplica da versão anterior, que refaz a tabela sem refazer os retornos,
   não mistura janelas; o retorno de outra janela conta como ainda não
   calculado (`history_pending`).

Duas réplicas: cada pregão, cada emissor e a tabela são reservados no banco
(`claimed_until`, 30 minutos) e cada gravação é uma transação curta com
`pg_advisory_xact_lock`. A reserva devolve o estado lido na mesma consulta
(o pregão, o emissor, a última vez que a tabela foi feita), e a réplica decide
de novo com ele: a lista lida no começo da rodada pode estar velha, porque a
outra réplica pode ter acabado de conferir o pregão (ausente, com falha), ler
o emissor ou refazer a tabela e soltado a reserva. Se não precisa mais, solta a
reserva e segue.

### Os balanços do universo

Os fundamentos liam só as companhias das carteiras. Agora a rodada deles soma os
códigos CVM das companhias do universo (`Store::market_company_codes`). Para a
memória do pod (192 MiB), cada arquivo de DFP e ITR é lido em **passadas de até
150 companhias** (`fundamentals::CODES_PER_PASS`): cada passada baixa o arquivo
de novo, guarda só as contas que o Prumo usa e grava. Medido no ITR de 2026: 651
companhias, 194 mil linhas guardáveis nas duas visões (consolidada e
individual); 150 companhias deixam a passada abaixo de ~12 MB. O universo tem
~400 companhias, então um arquivo que mudou é lido em 3 passadas (o ITR tem
~30 MB compactado). Se o arquivo muda entre duas passadas, o que já foi gravado
fica para a versão anterior e a rodada seguinte lê o resto. Arquivo que não
mudou continua respondendo 304, sem download.

### A renda por cota do universo

Uma tarefa própria refaz `market_income` (migração `0058`,
`market::income::IncomeTask`, regra de 2026-12-06): para cada ação,
unit e FII do rastreador, as cinco janelas de 365 dias, a média `ā`, os 12
meses `a_0`, o fator líquido `f`, `u`, `u12`, o calendário por mês e as marcas
(corte, parou, histórico curto...). A conta é **a mesma da carteira**
(`domain::strategy::yields::scenario_of`, ver `estrategias.md`): os proventos da
página do emissor (`market_dividends` e `market_stock_events`, com o rótulo, que
separa JCP de dividendo) para os 12 meses quando o emissor foi lido há até 3
dias, e o histórico de 10 anos do Yahoo para a média. O mesmo papel dá o mesmo
número dentro e fora da carteira (teste
`the_income_per_share_is_the_same_inside_and_outside_the_portfolio`).

A troca é por mercado e por tipo (`kind`): a rodada da B3 troca só ações,
units e FIIs, e as linhas de outro tipo (ETFs, EUA) ficam. Papéis em lotes de
100, uma transação curta para gravar.

**Quando refaz.** A cada 15 minutos a tarefa confere a impressão **do
conteúdo** do que a conta lê (`Store::market_income_fingerprint`, mais o dia
de hoje, porque as janelas andam com ele). Entram na impressão:

- os papéis da tabela do rastreador;
- os anúncios da B3, em dinheiro e em ações;
- quantos emissores a B3 já leu;
- o histórico do Yahoo: soma, contagem e data mais nova dos proventos, os
  papéis lidos e os que o provedor não tem;
- a lista e o dado dos ETFs da B3 (`etf_universe_fingerprint`).

Ela refaz quando a impressão mudou, quando a última rodada passou de 24 horas,
quando nunca rodou (`market_income_runs`, migração `0064`) ou quando a tabela
ficou sem linhas da B3 depois de uma rodada que gravou. Uma releitura que não
trouxe nada novo não refaz. A primeira volta é na subida do processo, então o
deploy enche a tabela sem esperar a rodada do mercado.

Antes, a renda por cota só era refeita junto com a tabela do rastreador. Num
deploy sem pregão novo a tabela não mudava, e `market_income` ficava vazia
(visto em produção em 06/12/2026; teste
`the_income_task_fills_right_after_a_deploy_and_redoes_only_on_new_data`).
Duas réplicas: a vez é de quem pega `job_leases`. Fora as consultas, a tarefa
não segura conexão nenhuma.

O histórico do Yahoo dos papéis que nenhuma carteira tem vem da **rodada
semanal do universo** (`IncomeService::refresh_universe`, na tarefa de hora em
hora dos proventos, depois da das carteiras): vale 7 dias, até 120 papéis por
rodada, 4 pedidos ao mesmo tempo, nunca lidos primeiro e depois o mais velho;
quem falhou descansa 10 minutos, como os das carteiras. Os pedidos seguem em
paralelo sem conexão nenhuma na mão; as gravações vêm depois, uma por vez,
então a rodada usa no máximo uma conexão (medido no `pg_stat_activity` em
`tests/pool_budget.rs`). As tarefas em segundo plano têm um pool de uma
conexão só delas, separado das três das telas (README, `DATABASE_MAX_CONNECTIONS`). Os papéis de carteira
continuam lidos todo dia. Os candidatos se juntam numa função só
(`income::universe_candidates`): os ETFs da B3 entram ali, e o limite e o
descanso valem para o total. Um histórico novo entra em `market_income` na
volta seguinte da tarefa da renda por cota (até 15 minutos).

**Medido** (teste `universe_measure`, ignorado no `cargo test` de sempre; banco
com 661 papéis inventados, 370 ações, 11 units e 280 FIIs, 10 anos de
histórico; pool de 4 conexões; perfil de teste, sem otimização): a renda por
cota leva ~2,8 s, +1,7 MiB de memória residente e 1 conexão; as respostas do
universo (659 papéis) ~20 s com as pausas, +0,3 MiB e 1 conexão; uma rodada do
Yahoo com 120 papéis (80 ms por pedido) ~2,8 s, 659 pedidos em 6 rodadas para
o universo todo. Essa medida tinha 4 conexões no pico (as gravações dos 4 ao
mesmo tempo); desde a integração da fase 2 as gravações são uma por vez e a
rodada fica em 1 conexão.

## As contas

Toda medida é número ou motivo (`gaps`), nunca zero no lugar. As contas de
balanço são as de [fundamentos.md](fundamentos.md) (`company_metrics`,
`fund_metrics`): ROE, margens, dívida, CAGR, LPA e VPA saem dali, com os mesmos
"não se aplica" de banco, seguradora e holding.

| Indicador | Conta | Sem número quando |
|---|---|---|
| Preço | último fechamento do lote padrão ÷ fator de cotação | — |
| Liquidez média diária | soma do volume (lote padrão + fracionário) dos últimos 30 pregões lidos ÷ o número desses pregões (30, depois da primeira montagem); dia sem negócio do papel conta como zero | — |
| P/L | preço ÷ LPA (lucro dos controladores de 12 meses ÷ total de ações da B3) | LPA ≤ 0 (`non_positive_base`); unit (`unit`); sem balanço (motivo dos fundamentos) |
| P/VP (ação) | preço ÷ VPA | VPA ≤ 0; unit |
| P/VP (FII) | preço ÷ valor patrimonial por cota (informe mensal da CVM) | sem informe |
| DY 12 meses | soma dos proventos em dinheiro que a B3 lista para o **ISIN do papel**, com data com nos 365 dias até hoje, cada um **na cota de hoje** (abaixo), ÷ preço | página do emissor ainda não lida (`no_dividend_data`) |
| Valor de mercado | total de ações da B3 × preço do papel (a mesma aproximação do comparador; com ON e PN, usa o preço do papel da linha) | unit; sem o total de ações |
| Vacância, patrimônio (FII) | os dos fundamentos | os dos fundamentos |

- **Unit**: o preço é de uma cesta de ações (a TAEE11 é uma ON e duas PN, por
  exemplo) e o lucro e o patrimônio são por ação. P/L, P/VP e valor de mercado
  pelo preço da unit enganariam: vêm como `unit`. O DY vale, porque a B3 lista o
  provento por ISIN, inclusive o da unit.
- **DY**: o que a B3 lista na página do emissor (cerca de 12 meses; conferido em
  30/11/2026: os 12 rendimentos mensais de um FII, de novembro a outubro, e os
  anúncios de uma companhia de dezembro a agosto). Bruto (JCP com o IR na
  fonte). Sem provento nos 12 meses é 0%, um número de verdade. O DY da carteira
  (a Renda) e o do comparador continuam com as fontes deles.
- **DY com desdobramento**: a B3 publica o provento por cota **da época**. Cada
  provento é dividido pelos eventos em ações do mesmo ISIN com data com no mesmo
  dia ou depois e data ex até hoje (bonificação e desdobramento: `1 + fator ÷
  100`; grupamento: o fator), a mesma regra da estimativa da carteira
  (`domain::income::estimate::shares_after`, em `domain::market::dividends_12m`).
  Sem isso, um fundo a R$ 100 que paga R$ 1,00 por mês e desdobra 1:10 depois
  do sexto mês (cota a R$ 10, R$ 0,10 por mês) somaria `6 × 1,00 + 6 × 0,10 =
  6,60`, **DY de 66%**; na cota de hoje é `12 × 0,10 = 1,20`, **12%** (teste
  `universe_yield_survives_a_split`; exemplo fictício). O conserto vale para a
  coluna do rastreador e para a mediana do tipo de FII que a resposta
  automática `yield_vs_type_median` lê dela. Até o emissor ser lido de novo
  depois da migração, `market_stock_events` está vazia e o DY é o de antes.
- **Setor**: da classificação setorial da B3; **tipo de FII**: o do balanço
  (tijolo, papel, híbrido, fundo de fundos, `sectors::cvm`), e o segmento é o
  que o administrador declara.
- **Preço ao vivo** na página do ativo e nos seguidos: a cotação do Prumo (a
  mesma da carteira), quando é do dia do fechamento ou mais nova. Então P/L, P/VP,
  DY e valor de mercado são refeitos com ela (`domain::market::reprice`), e a
  variação do dia é contra o último fechamento da série antes do dia da
  cotação. O rastreador usa sempre o fechamento (uma régua só para a tabela).

## Retorno no período

Quanto o papel rendeu **no ano** (`ytd`) e **em 12 meses** (`12m`), só pelo
preço e com os proventos, e quanto renderam os índices de referência na mesma
janela. Calculado no refazer da tabela do rastreador e trocado **na mesma
transação** que ela (`Store::replace_market_screen_and_returns`): quem lê nunca
vê a tabela de um pregão com o retorno de outro. Regra pura em
`backend/src/domain/returns.rs`, leitura do banco em
`backend/src/market/returns.rs`, gravação em
`backend/src/store/market_returns.rs` (migração `0075`). Nenhuma chamada
externa na requisição: tudo vem do que a tarefa guardou.

### A janela

- **Nominal e comum**: termina no pregão da tabela (`end_date`) e começa na
  data-base do período (`base_date`), a mesma do comparador
  (`compare::Period::start`): 31/12 do ano anterior no "no ano", o mesmo dia
  de 12 meses antes no "12 meses" (de 29/02, 28/02). Sem período escolhido, 12
  meses.
- **Fechamento-base**: o último fechamento do lote padrão em ou antes da
  data-base, até **10 pregões** antes dela; a data efetiva fica guardada
  (`base_price_date`). Dia em que a B3 não teve pregão (arquivo 404) não conta
  nos 10; dia ainda não lido interrompe a busca (`history_pending`).
- **Fechamento do fim**: o último até `end_date`; papel sem negócio no dia usa
  o anterior, com a data (`price_date`).
- **Pelo ISIN**: a série é a do ISIN do papel (o ticker pode mudar).
- **A base efetiva comum** (`base_session` na resposta do Rastreador): o
  último pregão em ou antes da data-base (dia de pregão no calendário que a B3
  não disse que ficou sem pregão). É a base de todo papel que negociou nesse
  pregão; o papel que não negociou tem a dele em `base_price_date`.

### ETF como benchmark

Os ETFs da B3 (BOVA11, IVVB11, SMAL11...) ficam fora da tabela do Rastreador,
mas o retorno de cada um é calculado na mesma troca e gravado em
`market_returns` (sem ISIN: a série é a do ticker, de `etf_sessions`), só para
o benchmark por ticker. A conta é a do papel, com duas diferenças
(`domain::returns::etf_return`):

- **Proventos só do Yahoo** (`dividend_cache` de `XXXX11.SA`, baixado na
  rodada semanal do universo, `crate::income`): a página de emissor da B3,
  de onde vêm os proventos do universo, não é lida para ETF. O que acumula (a
  maioria) volta sem nada pago, e o retorno total é o da cota. Sem o histórico baixado, `no_dividend_data` no retorno total.
- **Sem fonte de eventos em ações**: um salto maior que 25% entre dois
  fechamentos seguidos na janela (`etf_metrics::MAX_DAILY_MOVE`, a mesma regra
  da diferença para o índice) é tomado por desdobramento ou grupamento não
  ajustado, e a janela fica sem número (`unadjusted_corporate_event`), nunca
  um número errado. ETF de cripto que se mova mais que isso num dia também
  fica sem número na janela.
- **Pregão sem os ETFs guardados** (a releitura ainda não chegou) conta como
  ainda não lido (`history_pending`), não como dia sem negócio.
- **Um ticker, uma linha**: o ticker que negociou como ETF (BDI 14) e como
  ação, unit ou FII dentro da janela fica com a linha da tabela (a classe de
  agora vence). Duas linhas do mesmo ticker violariam a chave de
  `market_returns` e derrubariam a troca inteira (teste
  `a_ticker_that_was_an_etf_and_is_now_in_the_table_keeps_one_return`).
- **Medida** (`tests/universe_measure.rs`, 661 papéis e 150 ETFs com 290
  pregões, pool de 4): a conta dos retornos passa de 1,65 s e +2,7 MiB de pico
  (sem ETF) para 2,00 s e +4,1 MiB, com 300 linhas de ETF a mais; a troca da
  tabela fica em 0,70 s.

### As contas

| Medida | Conta |
|---|---|
| `price_return` | `close × split_factor ÷ base_close − 1` |
| `total_return` | o índice de retorno total do papel: os fechamentos de `[base, fim]` ajustados pelos eventos em ações, com cada provento entrando **na data ex**, bruto, e reinvestido no fechamento dela (`compare::total_return_levels`, a mesma conta do comparador e dos índices de retorno total da B3); `nível do fim ÷ nível da base − 1` |
| Índice de nível (Ibovespa, IFIX, SMLL, IDIV, IBrX 100) | `fechamento do fim ÷ fechamento da base − 1`, base pela mesma regra dos 10 pregões. Os cinco são de **retorno total** pela metodologia da B3 (reinvestem os proventos), comparáveis ao `total_return` |
| CDI | a taxa diária acumulada de `[base, fim)` (a taxa de um dia rende até o pregão seguinte, `performance::daily_rate_accrued`), com a base no último pregão em ou antes da data-base |

- **Eventos em ações** com data ex dentro da janela: bonificação e
  desdobramento `1 + fator ÷ 100`, grupamento o fator; `split_factor` é o
  produto (quantas cotas do fim uma cota da base virou). Os fechamentos antes
  de cada evento são divididos por ele (`compare::adjust_for_splits`).
- **Proventos**: os que a B3 lista para o ISIN, com data ex (o pregão seguinte
  à data com) em `(base_price_date, price_date]`; cada um dividido pelos
  eventos em ações com data com no mesmo dia ou depois (a regra do DY,
  `shares_after`), então vem por cota do fim. JCP bruto, como no DY: o
  retorno total fica um pouco acima do que o investidor pessoa física recebe
  (viés documentado). `dividends` é a soma, por cota do fim.
  - **A janela é a da data ex**, nunca a do pagamento: a data com no pregão do
    fechamento-base conta (a data ex é a seguinte); a data com antes dele não
    (o provento já saiu do preço da base); a data com no pregão do fim não
    (a data ex passa do fim). O provento declarado num ano e pago no outro
    conta onde cai a data ex dele: a data com de 15/12/2025 paga em março de
    2026 entra nos 12 meses até 10/12/2026 e fica fora do "no ano" (base
    30/12/2025).
  - **Parcelas**: a B3 publica o provento pago em parcelas em **uma linha por
    parcela**, com a mesma data com e o mesmo valor e datas de pagamento
    diferentes (conferido em 11/12/2026 na página de uma companhia elétrica:
    cada provento em 2 linhas, pagas em 30/06 e 30/12). Cada parcela é um
    pagamento e conta. A linha **idêntica** (mesma data com, tipo, valor e data
    de pagamento, no mesmo ISIN) conta uma vez só
    (`domain::market::distinct_dividends`; nenhuma no banco em 11/12/2026,
    mas a regra não depende disso). O DY lê as linhas pela mesma regra.
  - **A lista**: a conta guarda, com a soma, os proventos que ela usou
    (`market_returns.dividend_items`, migração `0080`; nula sem a soma ou no
    retorno gravado por uma versão anterior), na ordem da data ex, da data
    com, do pagamento e do tipo: a fonte (`b3` ou `yahoo`), o tipo como a B3
    escreve, a data com, a data ex, o valor publicado, o valor por cota do fim
    e o pagamento (o Yahoo não diz tipo, data com nem pagamento). O
    `get_asset_profile` do MCP mostra a lista e a soma em cada período
    (`dividends_used`, [mcp.md](mcp.md)); a tela ainda não.
- **A borda dos 12 meses**: a página do emissor lista ~12 meses (365 dias
  antes da leitura, ou a data com mais antiga dela, a mesma premissa do DY), e
  os proventos (e os eventos em ações) **acumulam** entre leituras. A
  cobertura também: `market_issuers.dividends_since` guarda desde que data com
  a B3 cobre tudo, somando as leituras seguidas (a página nova alcança o dia
  da anterior; com um buraco maior que a página, recomeça na leitura nova;
  `domain::returns::extend_b3_coverage`, migração `0077`). Assim o emissor
  relido depois do fim da janela (ou a janela de 366 dias) continua com a
  borda coberta. O emissor gravado por uma versão anterior, sem a coluna,
  volta à conta de uma leitura só (`b3_coverage`: a data com mais antiga
  guardada ou 365 dias antes da última leitura). Janela que começa antes da
  cobertura usa o histórico do Yahoo (`dividend_cache`, o dos ativos da
  carteira) **só** para as datas ex anteriores à cobertura, com o
  valor levado da cota do dia em que foi baixado (o Yahoo ajusta pelos eventos
  até ali) para a do fim: dividido pelos eventos em ações com data ex entre o
  dia baixado e o fim; baixado depois do fim, multiplicado pelos eventos entre
  o fim e o dia baixado. Sem ele, `no_dividend_data` no retorno total. Na
  borda, o provento que o Yahoo data pela data com (o pregão antes da data ex)
  cai antes da cobertura: o do Yahoo num dia entre a data com e a data ex de
  um registro da B3 é o mesmo provento e não conta de novo (a não ser que o
  Yahoo traga também a data ex do registro: aí são dois). Sem a cobertura
  conhecida, tudo vem do Yahoo e nada da B3 soma por cima.
- **Arredondamento**: retornos com 8 casas (fração: 0,12 = 12%); fator e soma
  de proventos com 12.

### Sem número: os motivos

`gaps` é um objeto da medida para o motivo, só com as medidas sem número:
`{"total_return": "no_dividend_data"}`. Nos índices, uma coluna `gap`.

| Código | Quando |
|---|---|
| `listed_after_base_date` | o papel não tem pregão guardado até a data-base: estreou depois dela (ou trocou de ISIN) |
| `no_trade_near_base_date` | o papel já negociava, mas sem fechamento do lote padrão nos 10 pregões até a data-base |
| `history_pending` | a série guardada ainda não chega à data-base (o preenchimento dos pregões antigos, ou o índice, ainda não terminou); no retorno total, também um pregão ainda não lido no meio da janela (o provento seria reinvestido no fechamento errado; o retorno pelo preço sai, porque só precisa da base e do fim) |
| `no_dividend_data` | só no retorno total: o emissor ainda não foi lido na B3, ou a janela começa antes do que a B3 cobre e o Yahoo não tem o papel |
| `unadjusted_corporate_event` | evento em ações que o Prumo não ajusta (cisão, resgate, qualquer rótulo além de bonificação, desdobramento e grupamento) com data ex na janela: as duas medidas ficam sem número |
| `session_unavailable` | um pregão que houve (o Ibovespa fechou no dia) e cujo arquivo a B3 não tem mais, depois de 3 tentativas: na busca do fechamento-base, as duas medidas; no meio da janela, só o retorno total (o provento seria reinvestido no fechamento errado). Não passa sozinho, ao contrário do `history_pending` |

### As tabelas

- `market_returns`: uma linha por papel e período (`symbol`, `period`), com a
  janela nominal (`base_date`, `end_date`), as datas e os fechamentos efetivos,
  `split_factor`, `dividends`, `price_return`, `total_return` e `gaps`. Os
  ETFs da B3 também, com `isin` nulo (migração `0076`).
- `market_benchmark_returns`: uma linha por índice (`ibov`, `ifix`, `smll`,
  `idiv`, `ibxx`, `cdi`) e período, com `value_as_of` (até quando o dado do
  índice vai dentro da janela: o fechamento do fim, ou no CDI o pregão até onde
  as taxas rendem; antes de `end_date` quando a fonte ainda não publicou),
  `total_return` e `gap`.
- `period` aceita `ytd`, `12m` ou um ano fechado (`2025`): o ano fechado cabe
  sem migração, mas ainda não é calculado (precisaria da COTAHIST do ano
  inteiro anterior). A troca diária apaga só `ytd` e `12m`.
- **Índice mais novo refaz**: a tabela é refeita também quando um índice
  guardado tem dado mais novo que o usado no retorno, dentro da janela
  (`Store::market_returns_behind`), por exemplo o Ibovespa do dia gravado pela
  tarefa do Desempenho depois da tabela.

### A conferência

Feita em 11/12/2026 com os números do banco de produção (fim 10/12/2026; 12m
com base em 10/12/2025, ytd com o pregão-base 30/12/2025, já que 31/12/2025 não
teve pregão). A conta pública foi refeita fora do Prumo, com a mesma regra
(proventos brutos reinvestidos no fechamento da data ex): fechamentos da
COTAHIST e do Yahoo, proventos da B3 conferidos no Status Invest, no
Fundamentus e no Yahoo, índices na tabela diária da B3, CDI na Calculadora do
Cidadão do BCB. Tolerância: ±0,5 p.p.

| | 12m Prumo | 12m público | ytd Prumo | ytd público |
|---|---|---|---|---|
| PETR4 (total) | 46,51% | 46,62% | 47,26% | 47,26% |
| VALE3 (total) | −12,75% | −12,75% | −18,12% | −18,12% |
| ITUB4 (total; bonificação 3%, ex 26/12/2025) | 3,05% | 3,06% | 0,59% | 0,59% |
| ITSA4 (total; bonificação 2%, ex 19/12/2025) | 14,87% | 14,87% | 11,94% | 11,94% |
| KNRI11 (total) | 6,75% | 6,75% | 3,75% | 3,75% |
| Ibovespa | 4,08% | 4,08% | 2,76% | 2,76% |
| IFIX | −4,40% | −4,40% | −6,90% | −6,90% |
| CDI | 14,11% | 14,11% | 13,30% | 13,30% |

- A valorização (só preço) bate na quarta casa nos cinco papéis, com o fator
  da bonificação no 12m de ITUB4 e ITSA4.
- **PETR4 em 12m, 0,11 p.p.:** a Petrobras atualizou pela Selic (comunicados
  de fevereiro e março de 2026) os proventos com data ex em 23/12/2025,
  R$ 0,0232 por ação, e a B3 não registra essas atualizações. O Prumo soma só
  o que a B3 registra; sem elas, a conta pública dá os mesmos 46,51%.
- **CDI:** o acumulado de `[base, fim)` é o que a Calculadora do Cidadão dá
  com a data inicial no pregão-base e a final no fim (30/12/2025 → 10/12/2026:
  13,300178%; 10/12/2025 → 10/12/2026: 14,114896%), igual ao Prumo na sexta
  casa.
- Rentabilidades prontas de sites (Fundamentus, Investidor10, Status Invest)
  não servem de gabarito: cada uma usa outra janela (o "12 meses" deles começa
  em 11/12/2025) ou outra regra para os proventos, e não dizem qual.

## Rastreador

- **Critérios da pessoa**: faixa (mínimo e máximo) de cada indicador da tabela,
  na unidade da tela (% nas razões, × nos múltiplos, R$ no preço, na liquidez e
  no valor de mercado); setor e segmento; tirar as empresas em recuperação
  judicial. Sem critério, a tabela traz o universo inteiro do tipo.
- **Liquidez mínima é um filtro à vista**, o primeiro da lista, e começa vazio:
  não há corte escondido.
- **Sem o dado, só se a pessoa quiser**: papel sem número num indicador com
  faixa sai do resultado, a menos que ela marque "incluir quem não tem o dado".
- **Tabela inteira**: todas as linhas que passam (a consulta é paginada no
  servidor, de 500 em 500, e a tela busca todas as páginas). Toda coluna ordena
  (`aria-sort`); sem número vai para o fim. O título diz quantos passam ("32 de
  361 ações passam nos seus critérios"), nunca quais são "os melhores".
- **Selo Prumo** ([selo.md](selo.md)): cada linha traz o nível e o estado de
  cada critério, e o filtro `seals` deixa passar os níveis que a pessoa escolher.
  Os limites e as notas são dela: o servidor calcula o selo da tabela inteira na
  leitura, filtra e só então pagina. A contagem de cada nível é a do universo,
  sem os outros filtros. O selo não olha o preço e não é uma ordem: `sort: "seal"`
  não existe.
- **Filtros guardados**: os critérios com um nome (até 50 por pessoa),
  aplicados num toque.
- **Retorno no período**: no ano ou em 12 meses (o padrão), três números por
  papel ([Retorno no período](#retorno-no-período)): pelo preço, total e a
  diferença para um **benchmark** (`excess_return`, em pontos percentuais). O
  benchmark é um índice (Ibovespa, IFIX, SMLL, IDIV, IBrX 100), o CDI ou
  qualquer ação, unit, FII ou ETF da B3, sempre na mesma janela; vários ao
  mesmo tempo (até 6) medem contra o maior, então "acima de 0" é acima de
  todos. Sem escolha, o da classe: Ibovespa nas ações, IFIX nos FIIs. O papel
  escolhido como benchmark fica na lista, marcado; com faixa na diferença
  (mínimo ou máximo), ele sai do resultado e da contagem, porque a diferença
  dele para si mesmo é zero e não responde "quem ficou acima (ou abaixo)".
  Texto neutro: acima ou abaixo do benchmark, nunca "melhor".
- **Sem número no benchmark**: o escolhido recusa o pedido com o motivo (a
  tabela de antes fica); o da classe não derruba a tabela: ela vem, e a
  diferença fica sem número, com o motivo.
- **Preço antigo**: o preço da linha é o último fechamento do lote padrão.
  Quando ele ficou mais de 5 pregões atrás do
  pregão da tabela, contados pelo calendário de pregões da B3
  (`domain::market::stale_price`; feriado e fim de semana não contam), a linha
  vem com `stale_price` e a tela escreve a data sob o preço ("preço de
  19/11"), com o porquê no toque.

## Seguidos

Lista própria (`market_follows`), por pessoa, de papéis do universo (até 200).
A tela mostra o preço de agora, a variação do dia, o DY de 12 meses e o P/L
(ação) ou o P/VP (FII), com o link para a página do ativo. Os seguidos entram na
cotação de 15 minutos e na assinatura do streamer de preço ao vivo (só somam
símbolos; a carteira não perde nenhum), e o título conta quantos subiram e
caíram no último pregão.

## Página de qualquer ativo

O movimento do preço (de quantos negócios e de quanto volume saiu o preço de cada um
dos últimos 60 pregões) está em [movimento.md](movimento.md).

O que saiu perto de um pregão, do papel e do setor (`GET
/market/assets/{symbol}/movement/news`), está em
[agenda.md](agenda.md#9-o-que-saiu-perto-de-um-pregão).

O preço de agora com a variação, os indicadores da tabela do mercado (todos, com
o motivo de cada "—"), a seção **Fundamentos** da folha do ativo (agora montada
pelo símbolo e pela classe, `FundamentalsSection`) e a rentabilidade comparada
do comparador com o CDI e o Ibovespa. Seções novas de outras áreas recebem
`symbol` e a classe e entram aqui com uma linha.

**Referências de preço de qualquer papel** (`GET /market/assets/{symbol}/references`):
Bazin e Graham na ação, o Bazin na unit (o Graham dela fica sem valor, `unit`,
como em todo o app), VP e Rendimento no FII, com a conta aberta
(as cinco janelas do Bazin, LPA e VPA, patrimônio e cotas), o preço de agora
(o mesmo de `GET /market/assets/{symbol}`) e o teto quando o papel está na
carteira. Só lê o banco: o histórico de dividendos de um papel que a rodada do
universo ainda não leu vem como `dividends_pending` e abrir a página pede a
leitura ao Yahoo (a mesma busca de quando um ativo é criado). Regras em
[analise.md](analise.md#qualquer-papel-na-página-do-ativo).

### O papel da página aberta

O preço de um papel que não está em nenhuma carteira nem é seguido também chega ao vivo
enquanto a página dele está aberta. Quem monta a página chama
`QuoteService::watch(símbolo)` a cada pedido dela; a marca fica em `live_watches`
(migração 0094) e **vence sozinha em 3 minutos** (a tela pede a cada 60 s: dois pedidos
perdidos não tiram o papel). As duas réplicas leem a mesma tabela quando refazem a
assinatura, junto com as carteiras e os seguidos: a que recebeu o pedido, na hora; a
outra, em até um minuto.

- **Só soma símbolos.** Carteira e seguidos entram sempre; o papel que já está num dos
  dois não ocupa lugar.
- **No máximo 40 papéis por vez**, somando as réplicas. Passou disso, o papel novo fica
  sem acompanhamento até um lugar vagar.
- **Papel sem cotação no banco** entra como o de quem passa a seguir: a cotação do
  `chart` é pedida na hora, em segundo plano, e o papel entra na assinatura quando ela
  chega (sem ela não haveria a moeda do preço). O mesmo papel não é pedido de novo antes
  de 3 minutos, por nenhuma réplica.
- A tabela diz qual papel, nunca quem olha.

**Dá para confiar no preço?** `QuoteService::live_reading(símbolo)` devolve o preço, a
hora do negócio, o volume do dia e um estado (`live::reading`):

| Estado | Quando |
|---|---|
| `live` | negociou hoje, e o preço chega |
| `no_trade` | o preço chega, e hoje ainda não houve negócio: o preço e a hora são do último |
| `not_tracked` | não é acompanhado, ou acabou de ser e a fonte ainda não respondeu: sem preço, porque o do banco pode ser de outro dia |
| `offline` | ninguém ouve a fonte: esta réplica está sem conexão com o streamer **e** nenhum papel da B3 trouxe volume há mais de 25 minutos (os 15 de atraso da fonte e uma folga; depois do pregão a régua para às 16h55) |

### O volume do dia ao vivo

A mensagem do streamer que traz o preço traz também, no campo 9 (`sint64` em
zigue-zague), **quantos títulos o papel negociou no dia até ali**. Conferido em
23/12/2026: PETR4 com 659.900 às 10h05, crescendo a cada mensagem, com os mesmos ~15
minutos de atraso do preço da B3. O número de negócios e o preço médio não vêm: só saem
no arquivo do fim do dia.

- **Fica na linha da cotação** (`quotes.volume_day`, `day_volume`, `volume_at`,
  migração 0094): o dia, em Brasília, o número e a hora do negócio que o trouxe. Lê-se
  com `Store::day_volumes(símbolos, dia)`.
- **Só cresce dentro do dia.** Mensagem sem o campo, ou com número menor no mesmo dia,
  não apaga o maior; dia novo recomeça. O volume pode ser de um negócio um pouco mais
  velho que o do preço, e por isso tem a própria hora.
- **Não custa escrita nem aviso a mais.** Vai no mesmo lote e na mesma linha do preço;
  volume sem negócio novo não grava e nunca acorda a carteira. A exceção é o papel que o
  `chart` já tinha no mesmo negócio e ainda não tem o volume daquele dia: uma escrita por
  papel e por dia, sem aviso.
- **Só tem quem é assinado**: carteiras, seguidos e a página aberta. Ausência não é zero:
  o papel sem negócio não manda mensagem nenhuma.
- **Onde há prova.** Ação e FII da B3 trazem o campo nas gravações; o dólar não traz. No
  cripto o mesmo campo é outra coisa (o volume em dólar das últimas 24 horas) e é
  descartado. De **ETF e de papel dos EUA não há gravação** que mostre o campo: se vier, é
  guardado do mesmo jeito; nada conta com ele.

### Cadastro: a empresa e o fundo

`GET /market/assets/{symbol}/profile` ("A empresa", "O fundo"; contrato em
[api.md](api.md#get-apiv1marketassetssymbolprofile)). Só lê o banco; a tarefa
`crate::profiles` (uma réplica por vez, `job_leases`) olha a cada minuto os
pedidos que as páginas abertas deixaram (`profile_requests`) e grava cada
leitura com a data (`profile_fetches`, migração 0067).

| Fonte | Endereço | Quando | O que dá |
|---|---|---|---|
| Cadastro da companhia na B3 | `sistemaswebb3-listados.b3.com.br/listedCompaniesProxy/CompanyCall/GetDetail/<base64>` (código CVM do emissor; host que os proventos já usam) | quando a página pede, depois renovado a cada 30 dias, 10 por volta; até 90 s por leitura (em dia lento a B3 leva de 23 a 46 s) e nova tentativa 1 hora depois de uma falha | razão social, nome de pregão, CNPJ, atividade, classificação, segmento de listagem, escriturador, início de negociação, site, outros códigos |
| Cadastro de companhias abertas da CVM | o `cad_cia_aberta` de [fundamentos.md](fundamentos.md) | o mesmo | constituição, controle acionário, situação |
| Informe mensal de FII da CVM | o `inf_mensal_fii_AAAA.zip` de [saude.md](saude.md), a parte cadastral (`_geral_`) | uma vez por mês, o arquivo inteiro | administrador, público-alvo, gestão, prazo, início de funcionamento, segmento declarado, cotas, site |

O texto da B3 é limpo no servidor (`domain::profile`): o acento quebrado
(UTF-8 lido como Latin-1) é desfeito, o ponto no lugar da vírgula ("motores.
compressores") volta a vírgula, o texto em maiúsculas vira frase, o site só
passa com `https://` e domínio válido. Segmento de listagem, situação, controle
acionário, gestão e público-alvo saem também em código (o texto da fonte vem
junto). O gestor do FII fica `null`: o informe mensal não traz.

Falha nunca apaga a leitura boa: grava o erro, espera uma hora e tenta de novo.
Com `FUNDAMENTALS_ENABLED=false`, B3 e CVM ficam `disabled`.

## Página de um papel dos EUA

`#/mercado/ativo/AAPL` (o endereço que não é ticker da B3 abre a página dos
EUA; a busca de ticker também abre ações e REITs dos EUA): o preço do Yahoo em
dólar e em reais (câmbio do dia), a variação sobre o último fechamento, a seção
Fundamentos com os números da SEC (o FFO primeiro no REIT), o histórico ano a
ano, os meses em que costuma pagar e a rentabilidade comparada. Abrir a página
pede a leitura da SEC do papel (em até um minuto); sem `SEC_USER_AGENT`, a
seção diz que a leitura está desligada. Sem "Seguir" (a lista dos seguidos é a
da tabela da B3). As referências de preço (`GET /market/us/{symbol}/references`)
são o Bazin em dólar com a taxa própria dos EUA (`bazin_yield_us`) e o Graham
pelo LPA diluído da SEC (o REIT fica sem Graham, com o porquê); o teto, só de
valor próprio e só para o papel da carteira. Contas e limites em
[fundamentos.md](fundamentos.md#eua-ações-e-reits-pela-sec); rota em
[api.md](api.md#get-apiv1marketussymbol).

**Cadastro** (`GET /market/us/{symbol}/profile`): a parte cadastral da mesma
`submissions` que a leitura dos fundamentos já baixa (nome, SIC, bolsas, estado
de incorporação, sede, fim do exercício, categoria, nomes anteriores, último
relatório anual), gravada junto, sem pedido a mais à SEC. A SEC não traz o
número de funcionários e quase nunca a descrição; para isso, e para o site
quando ela não tem, o servidor lê o `assetProfile` do Yahoo
(`query2.finance.yahoo.com/v10/finance/quoteSummary/<S>?modules=assetProfile`):
o Yahoo exige um cookie de `fc.yahoo.com` e um crumb (`/v1/test/getcrumb`), que
o servidor guarda por 6 horas e refaz uma vez quando recusado. Lido quando a
página pede e renovado a cada 30 dias; o navegador nunca fala com o Yahoo, e
falha dele só deixa os campos dele `null`. Descrição em inglês, inteira. Liga
com `QUOTES_ENABLED`. **Host novo: `fc.yahoo.com`** (só o cookie).

**Rastreador dos EUA: não entregue**, e por quê (a fonte de preço em lote que
falta) em [fundamentos.md](fundamentos.md#limites-1).

## Histórico desde 1995

O preço diário de **todo papel à vista do lote padrão da B3 desde
02/01/1995** — ações, units, FIIs, Fiagro, fundos de índice, FI-Infra e BDRs,
inclusive os que saíram da bolsa (sem viés de sobrevivência) — e os eventos que
ajustam a série (desdobramento, grupamento, bonificação e proventos em
dinheiro), para a simulação. Nenhuma tela lê ainda: a porta é
`b3_history::read::price_history` ([A leitura](#a-leitura)). Fontes: a B3 (as
mesmas do mercado); para os fundos, os proventos do Yahoo que a Renda já
guarda; e, onde a lista da B3 não tem o evento e o preço confirma, os
desdobramentos do Yahoo que o comparador já guarda (`price_splits`).

### O que entra

A linha de 245 posições da COTAHIST (os mesmos campos de [Lendo a
COTAHIST](#lendo-a-cotahist), mais abertura 57–69, máxima 70–82, mínima 83–95,
média 96–108, quantidade 153–170 e a especificação 40–49), pela regra pura
`domain::b3_history::history_kind`:

- **Mercado à vista** (`010`), lote padrão. O fracionário (`020`) fica fora:
  o preço do histórico é o do lote padrão, igual ao arquivo da B3, e o volume é
  só o do lote padrão (diferente do `traded_value` do rastreador, que soma os
  dois). Guardar o fracionário dobraria as linhas sem mudar preço nenhum.
- **O tipo, pelo BDI e pela classe do ISIN** (a tabela saiu da varredura dos
  32 arquivos anuais, conferida em 14/12/2026):

  | BDI | Classe do ISIN | Tipo |
  |---|---|---|
  | `02`, `05`–`09`, `11`, `58`, `61` | `ACN`, `ARN` (preferencial resgatável dos anos 90), `A01`... (emissão nova que negocia à parte) | ação (`stock`) |
  | os mesmos | `CDA`, `UNT` | unit |
  | os mesmos | `BDR` (até 2022 os BDRs ficavam no `02`: 317 mil linhas de 2007 a 2022) | BDR |
  | os mesmos | `CTF` (FII fora do `12`: no `02` até 2019, no `05`, `58` e `61`) | FII |
  | `12` | `CTF` | FII |
  | `13` | `CTF` | Fiagro |
  | `14` | `CTF` | fundo de índice (`etf`) |
  | `14` | `BDR` (2000 a 2007) | BDR |
  | `14` | `CDA` (até 2007: as units do Unibanco, o certificado da YPF) | unit |
  | `34`, `36`; `35` | `BDR`; `BDR` e `UNT` (a PPLA11) | BDR |

  O `61` é um segmento de 1996 a 2001 em que alguns papéis negociavam só ali
  (nunca no mesmo dia que no `02`). O BDI `14` com `CTF` também traz os
  **FI-Infra** (JURO11, KDIF11...), um Fiagro ou outro em alguns pregões e, nos
  anos 90, os certificados de investimento (FINOR, FINAM): todos ficam como
  `etf` (o arquivo não separa). Fora: opção, termo, direito e recibo (BDI `10`
  e as classes `Dnn`/`Rnn`), bônus (`22`), CEPAC (`CPA`), debênture (`DBP`,
  `DBS`, `CPB`), recibo de subscrição (`CSA`), título (`TRV`), índice (`IND`)
  e o papel sem fechamento.
- **Preço por ação**: o preço do arquivo dividido pelo **fator de cotação**
  (`FATCOT`): nos anos 90 quase tudo era cotado por lote de mil (1995: 50 mil
  linhas com fator 1000, 7 mil com fator 1). A PETR4 fechou 30/06/1995 a
  R$ 78,00 o lote de mil, R$ 0,078 por ação; o grupamento de 100 para 1 de
  2000 mudou o fator de 1000 para 1. O fator fica na linha (`quote_factor`).
  Nos 32 anos o fator muda 511 vezes num papel: em 121 o preço por ação segue
  sem salto (só a base de cotação mudou, e a divisão basta); nas outras 390 a
  troca veio com um grupamento, que o ajuste desfaz quando a lista da B3 tem
  o evento e marca como salto quando não tem.
- **1995 tem dois códigos.** De janeiro a maio de 1995 o arquivo traz um
  código antigo no lugar do ISIN (`PETRACPN`, `BRGEACPNF`: emissor, `AC` de
  ação, ou `S1` e `B1` de emissão nova, e a espécie); de junho em diante, o
  ISIN. A carga liga o código antigo ao ISIN
  que o **mesmo ticker** passou a usar até 31 dias depois do último pregão com
  o código antigo (`b3_history_links`), e grava as linhas com o ISIN. O código
  sem sucessor fica como está (papel que sumiu antes de junho de 1995). O
  ticker também muda de formato: `PET 4` até março de 1998, `PETR4` depois.
- **A chave é o ISIN e o dia**; o ticker do dia fica na linha. O ticker é
  reutilizado e muda: a leitura por ticker vale o ISIN que negociava com ele na
  data pedida (`b3_history_symbols`).

### A carga

A tarefa `b3_history::HistoryService`, na chave dos fundamentos
(`FUNDAMENTALS_ENABLED`, como o mercado), uma rodada a cada 10 minutos com a
vez em `job_leases` (`b3_history::LOCK_KEY`; duas réplicas, uma roda). Quatro
passos, cada um falhando sozinho:

1. **Anos.** O arquivo anual de cada ano que falta, do mais novo ao mais
   velho, **dois por rodada** com 30 s entre eles: a carga inteira leva umas 16
   rodadas (perto de 3 horas). O andamento fica por ano em `b3_history_years`
   (baixado, linhas, pregões, versão do arquivo, quando, erro): ano com falha
   volta em 1 hora, ano ausente (404) em 12 horas. O ano em curso é lido uma
   vez; depois, **cada pregão novo vem do arquivo do dia** que o mercado já
   baixa ([A tarefa](#a-tarefa), passo 1), gravado no histórico logo depois do
   universo. O ano lido antes de a B3 fechar o arquivo (antes de 8 de janeiro
   do ano seguinte) é conferido uma vez por dia com GET condicional; 304 depois
   disso, completo (`complete`).
2. **Pregões que faltam.** O pregão que o mercado leu (`market_sessions`) num
   ano já carregado e que o histórico não tem (a gravação do dia falhou) é lido
   de novo pelo arquivo do dia, até 40 por rodada.
3. **Eventos das companhias.** A página do emissor (o nome de pregão e os
   eventos em ações, numa lista longa mas incompleta: a PETR traz a
   bonificação de 1994, o grupamento de 2000 e o desdobramento de 2008; a
   MGLU não traz os desdobramentos de 2017 e 2019) e todas as páginas do
   histórico de proventos dele (`GetListedCashDividends`). O nunca lido
   primeiro; o que negociou nos últimos 45 dias, a cada 7 dias; o que saiu da
   bolsa, a cada 180; com falha, de novo em 6 horas, o dobro a cada falha
   seguida, até 30 dias (`b3_history_issuers.failures`, migração `0086`). Até
   40 emissores por rodada, 1 s entre pedidos. Grava tudo ou nada: falha numa
   página deixa o que estava (`b3_history_issuers` anota o erro). **Página sem
   corpo é falha**, nunca "a B3 não conhece o emissor" (`absent`): desde
   14/12/2026 a página do emissor passa horas travando ou voltando vazia,
   também para PETR e VALE, de qualquer rede. Só o JSON sem o código do
   emissor é `absent`. Antes do conserto, CMIG, CSNA, BRAP, BPAC e outras 31
   companhias que negociam todo dia ficaram `absent` (sem os proventos, o
   retorno total delas saía incerto); a `0086` as devolveu à fila. A mesma
   regra vale para a página do emissor no mercado (`market::b3`): o corpo
   vazio não troca mais o nome de pregão e o total de ações guardados por
   nada, e a falha volta em 6 horas. **O histórico de proventos sem linha
   nenhuma também pode ser falha**: em 14 e 15/12/2026 a B3 o devolveu assim
   para quem paga (a página do emissor da CEMIG listava 22 proventos
   recentes; depois, corpo vazio até para a PETROBRAS). Ele vale só quando
   nada o desmente: com proventos recentes na página do emissor
   (`cashDividends`) ou com proventos já guardados, é falha, e o guardado
   fica (`b3_history::empty_history`). A `0087` devolveu à fila os emissores
   lidos sem proventos até ali. **O nome de pregão tem duas grafias**: o
   histórico é pedido como a página do emissor escreve e, se vier vazio, só
   com letras e dígitos, a forma que o site da B3 pede (`history_names`).
   A B3 guarda cada companhia numa delas: `KLABIN S/A` só acha os 219
   proventos como `KLABINSA`, e `WEG (ANTIGA)` os 52 só como está. Antes, os
   45 emissores com sinal no nome (`()-./`) dependiam da sorte: 25 saíam sem
   proventos. A `0088` os devolveu à fila. O valor é bruto e por ação da
   época (o publicado dividido pelo lote de cotação, `quotedPerShares`: 1000
   nos anos 90).
4. **Desdobramentos do Yahoo** (`b3_history::splits`). A lista de
   desdobramentos, grupamentos e bonificações de cada papel **listado** (que
   negociou nos últimos 45 dias antes do último pregão do histórico) pelo
   `chart` do Yahoo (`TICKER.SA`), o cliente que o comparador já usa, num
   pedido leve: barras mensais (`interval=1mo&events=split`, umas 380 barras
   desde 1995), que trazem os eventos com a data do dia. Até 40 papéis por
   rodada, 1 s entre pedidos (os 2.024 listados em 11/12/2026, 988 BDRs, 380
   ações, 366 FIIs, 275 fundos de índice, 12 units e 3 Fiagro, em umas 51
   rodadas, perto de 9 horas, na primeira vez); depois, de novo a cada 30
   dias; o ticker que o Yahoo não conhece (404), a cada 30 dias; com falha,
   em 6 horas. Os eventos vão para o
   cache do comparador (`price_splits`, com o `.SA`; a lista desde 1995
   substitui a anterior) e a conferência de cada papel para
   `b3_history_yahoo` (ISIN, ticker, `read`/`absent`/`failed`, quantos
   eventos, quando foi lida, erro). A releitura que falha não apaga a lista
   lida; o ticker trocado (o papel mudou de código) a invalida até a próxima
   leitura. O papel que saiu da bolsa não é consultado: fica só com a B3.

**Memória** (o pod tem 192 MiB e atende as telas ao mesmo tempo): o anual
nunca fica inteiro na memória nem em disco. O corpo HTTP passa por um canal de
8 pedaços a uma thread de bloqueio que abre o zip em fluxo (sem o diretório
central, que fica no fim do arquivo), descompacta, lê linha a linha e devolve
lotes de 5 mil linhas, gravados na área de passagem (`b3_history_staging`,
sem WAL) enquanto o resto chega; com a gravação atrás, a leitura espera, e com
a leitura cheia, a rede espera. O zip até 2024 traz o tamanho no cabeçalho e o
CRC é conferido; o de 2025 em diante é gravado em fluxo (tamanho e CRC só
depois dos dados) e é lido até o fim do deflate, sem o CRC. Nos dois, o rodapé
da COTAHIST (o total de registros) tem de bater com o lido: arquivo cortado é
falha, nunca ano pela metade. Da área de passagem para o histórico vai **um mês
por transação** (curta: o pool das tarefas tem uma conexão por réplica, e a vez
renova pela mesma), com a linha igual à gravada intocada; depois do ano, a
área de passagem vazia é truncada (o `delete` deixaria ~300 MB marcados).
Medido em 14/12/2026 com os 32 anuais de verdade (725 MiB compactados, 5,5 GiB
abertos) servidos de uma pasta local, a tarefa de verdade num Postgres 17
(`tests/b3_history_measure.rs`, build de debug, Windows): **pico do processo de
43,7 MiB** (14,0 MiB antes da carga; o pico do processo inteiro, não uma
amostra), 301 s para os 32 anos (16 rodadas sem as pausas); o ano de 2026
(108 MiB compactado, 889 MiB aberto, 333.756 linhas) em ~25 s. No pod, a rede
da B3 e as pausas deixam a carga em umas 16 rodadas de 10 minutos.

**Tamanho** (medido na carga dos 32 anos, até 11/12/2026): **4.078.006
linhas** em `b3_history_quotes`, **710 MB** (464 MB de dados, 246 MB da chave
primária; ~180 bytes por linha), 7.914 pregões e 4.270 papéis (1.929 ações,
1.553 delas com o último pregão antes de novembro de 2026, quase todas fora
da bolsa; 1.306 BDRs; 647 FIIs; 332 fundos do BDI 14; 47 units; 9 Fiagro);
261 códigos antigos de 1995 ligados ao ISIN e 93 sem sucessor. Cada ano novo soma ~330 mil linhas (~60 MB). Preço em
`numeric` por ação: a divisão pelo fator é exata, e o `numeric` desses
valores ocupa 5 a 7 bytes (menos que um `bigint` em centavos, que nem
serviria: R$ 0,078 por ação); volume em centavos (`bigint`). Só a chave
primária como índice.

### O ajuste

Pela regra pura `domain::b3_history::adjust_series`, na leitura (os eventos
ficam guardados; nenhum fator por dia):

- **Cada evento pela data com.** Quem tinha a ação nesse dia leva; o efeito
  entra no primeiro pregão do papel depois dela. Do Yahoo vem a data ex: a
  data com é o dia anterior, que basta para a conta.
- **O passo de um pregão ao seguinte** junta os eventos com data com no
  intervalo: `M`, quantas ações uma ação virou (desdobramento de 1 para 2: 2;
  grupamento de 100 para 1: 0,01; bonificação de 10%: 1,1), e `D`, o dinheiro
  por ação de antes (o provento com data com depois de um desdobramento no
  mesmo passo é por ação nova, e vale `M` vezes). O nível só por desdobramento
  anda `M × fechamento ÷ fechamento anterior`; o de **retorno total**,
  `(M × fechamento + D) ÷ fechamento anterior`: o provento bruto é reinvestido
  no fechamento do pregão em que sai do preço, a mesma regra do [retorno no
  período](#retorno-no-período).
- **A série ajustada é ancorada no último pregão pedido** (o ajustado dele é o
  cru), como o `adjclose` do Yahoo; o retorno entre duas datas é o mesmo em
  qualquer âncora. Abertura, máxima, mínima e média levam o mesmo fator do dia
  (`factor`); o fechamento cru fica ao lado (`raw_close`).
- **Fechamento suspeito** (um a cinco pregões que saltam e voltam,
  `price_check::bad_closes`, na série já sem os desdobramentos conhecidos)
  fica fora da série ajustada e aparece na cobertura.
- **Salto sem explicação**: o passo que, já com os eventos conhecidos, dobra
  ou mais (`JUMP_UP`) ou cai 44% ou mais (`JUMP_DOWN`: o desdobramento de 1
  para 2 mesmo num pregão de alta de até 12%) marca a data
  (`unexplained_jump`, com a razão): evento que a B3 não lista, ou movimento
  de verdade. O Prumo não sabe qual, e **a janela que passa por ali é
  incerta**; nunca some. O evento em ações que o Prumo não ajusta (cisão,
  incorporação, resgate) marca a data do mesmo jeito (`unadjusted_event`, com
  o rótulo da B3).
- **Os desdobramentos do Yahoo completam a lista da B3**
  (`domain::b3_history::confirm_yahoo_splits`), que é incompleta nos anos
  velhos (a conferência achou a MGLU3 sem os desdobramentos de 2017 e 2019 e
  a WEGE3 sem a bonificação de 100% de 2015). Só do papel listado com a lista
  do Yahoo lida ([A carga](#a-carga), passo 4). Regras, nesta ordem:
  1. **A B3 vence.** O evento do Yahoo com data ex a até 10 dias corridos
     (`SAME_EVENT_DAYS`) da data com de um evento em ações da B3 fica de fora
     sem marca: é o mesmo evento, com a data e o fator da B3 (a data ex é o
     pregão seguinte à data com; a folga cobre uma semana de pregões e um
     feriado). Pelo calendário, não pelos pregões do papel, para a decisão
     não mudar com a janela pedida. Dois do Yahoo no mesmo pregão contam como
     um (o produto dos fatores).
  2. **O preço tem de confirmar.** O evento cai no primeiro pregão do papel na
     data ex ou depois, e o passo cru desse pregão (`s`, fechamento sobre o
     anterior) tem de bater com o fator (`f`): `f × s` estritamente entre 0,8
     e 1,25 (`CONFIRM_LIMIT`; `|ln(f × s)| < ln 1,25 = 0,223`) **e** mais
     perto de 1 que `s` (`|ln(f × s)| < |ln s|`), em conta exata. A primeira
     diz que, tirado o evento, o pregão andou menos de 25% para cima ou 20%
     para baixo: um pregão comum, mesmo com um provento grande saindo no mesmo
     dia, e menos que a distância entre dois fatores vizinhos (`ln 4/3 =
     0,29`: o 1 para 3 não passa por 1 para 4). O limite é aberto: o passo
     redondo que dá 0,8 ou 1,25 exatos com o fator do Yahoo (o 1 para 4 num
     pregão de 0,2, que o 1 para 5 explica sem movimento; o papel de centavos
     que foi de R$ 0,01 a R$ 0,80) não confirma. A segunda diz que o pregão
     andou no sentido do evento pelo menos metade dele (em log): é a que segura
     a bonificação pequena (de 10%, o preço tem de cair pelo menos 4,7%), que
     a primeira sozinha aceitaria num dia parado. Confirmado, entra no ajuste
     como desdobramento, com data com no pregão anterior e fonte `yahoo`.
  3. **Sem confirmação, fica de fora** e marca a data
     (`unconfirmed_event`, com o passo cru e o rótulo `YAHOO <fator>`): a
     janela que passa por ali é incerta, como no salto sem explicação. O
     salto que o evento confirmado explica deixa de ser salto.

  Isso cobre também a bonificação pequena (de 10% a 70%) que falta na lista
  da B3, que fica abaixo do limite do salto e passaria sem ajuste nem marca.
  A bonificação pequena que nem a B3 nem o Yahoo listam continua assim.

**De onde vêm os eventos** (`b3_history::read::known_events`):

- **Companhia** (ação e unit): os eventos em ações da página do emissor, pelo
  ISIN, e os proventos do histórico da B3, pela espécie do ISIN (`ACNOR` é ON,
  `ACNPR` PN, `ACNPA` PNA; `CDA` e `UNT`, UNT); depois do dia da leitura, os
  que o mercado acumula da página (`market_dividends`, `market_stock_events`).
  Os proventos valem desde o mais velho que a B3 lista para o emissor
  (`cash_since`): dezembro de 1995 no Bradesco, 1996 na Petrobras, agosto de
  1998 na Vale, dezembro de 2004 na WEG. Os desdobramentos do Yahoo
  confirmados pelo preço completam os eventos em ações.
- **Fundo e BDR** (FII, Fiagro, fundo de índice, BDR): a B3 não publica o
  histórico. Valem os ~12 meses por leitura que o mercado acumula desde a
  primeira leitura do emissor e, antes disso, o histórico do Yahoo guardado
  pela Renda (`dividend_cache`, 10 anos), levado da base de cotas do dia em que
  foi baixado para a da época pelos desdobramentos entre as duas datas: os da
  lista do próprio Yahoo, quando lida (é por eles que o Yahoo divide os
  proventos, confirmados pelo preço ou não), e, sem ela, os da B3. Sem a
  leitura da B3, a lista do Yahoo para no dia em que foi baixada
  (`dividends_until`). Desdobramento de fundo: os da B3 acumulados e os do
  Yahoo confirmados pelo preço (e a detecção de saltos para os outros).

**A cobertura** (`domain::b3_history::Coverage`): o primeiro e o último pregão,
desde quando os eventos em ações vêm de uma lista da B3 (`splits_from`), desde
e até quando os proventos são conhecidos (`dividends_from`,
`dividends_until`), os eventos em ações que entraram no ajuste
(`stock_events`: o pregão em que entram, a data com, o fator, a fonte, `b3`
ou `yahoo`, e o rótulo), o dia em que a lista do Yahoo do papel foi lida
(`yahoo_checked_on`; vazio é papel que não teve a lista consultada: fora da
bolsa, não conhecido pelo Yahoo ou ainda na fila, e o ajuste dele é só o da
B3), e os pontos de atenção (`issues`: data, tipo, pregão anterior, razão,
rótulo; o tipo é `suspect_close`, `unexplained_jump`, `unadjusted_event` ou
`unconfirmed_event`). `Coverage::reliable(ajuste, de, até)` diz se a janela
vale: sem ajuste, sempre; por desdobramento, sem salto, evento não ajustado
nem evento do Yahoo sem confirmação dentro dela; retorno total, isso e os
proventos conhecidos desde o começo e até o fim dela. `reliable_from` diz a
partir de quando vale até o fim.

### A leitura

Para a simulação e o MCP (parte D):

```rust
b3_history::read::price_history(&store, &HistoryQuery {
    key: HistoryKey::Symbol("PETR4".into()), // ou HistoryKey::Isin("BRPETRACNPR6".into())
    from: Some(date!(2016 - 01 - 04)),       // None: desde o primeiro pregão
    to: Some(date!(2025 - 12 - 30)),         // None: até o último
    adjust: Adjust::TotalReturn,             // None | Splits | TotalReturn ("none" | "splits" | "total_return")
}).await? // -> Option<PriceHistory>
```

`PriceHistory` traz o ISIN, o emissor, o tipo (`stock`, `unit`, `fii`,
`fiagro`, `etf`, `bdr`), o último ticker, o nome, os pregões (`Bar`: data,
ticker do dia, abertura, máxima, mínima, média, fechamento ajustado,
fechamento cru, fator, negócios, quantidade, volume em reais, fator de
cotação), a cobertura, `reliable` (o ajuste vale na janela inteira devolvida)
e `reliable_from`. O ticker com `.SA` ou em minúsculas também serve
(`read::normalize_symbol`); o ticker reutilizado vale o ISIN que negociava com
ele em `to` (ou em `from`; sem datas, o uso mais novo, `read::resolve`). O
andamento da carga (anos, pregões, papéis, emissores lidos, papéis com a lista
do Yahoo lida) é `Store::b3_history_status`.

### A conferência

Feita em 14/12/2026 no banco carregado com os 32 anuais
(`tests/b3_history_measure.rs`, `confer_with_the_b3_and_the_yahoo`; os
números saem do `price_history`, a mesma leitura da simulação).

**Fechamento cru contra o arquivo.** O fechamento de 30/06 (ou o pregão
anterior) de PETR4, VALE3, ITUB4 (ITAU4 até 2009) e BBDC4 em 1995, 2000,
2008, 2020 e 2025 bate **na casa do centavo, 20 de 20**, com a leitura do
arquivo anual por um script à parte (`PREULT ÷ FATCOT`). Exemplos: PETR4
0,078 (1995, cotação por lote de mil: 78,00), 54,50 (2000), 46,21 (2008),
21,55 (2020), 31,38 (2025); BBDC4 0,0078 (1995) e 0,0157 (2000), também por
lote de mil; VALE3 de 1995 é o de 29/06 (não negociou em 30/06). A ligação do
código antigo (`PETRACPN` até março de 1995) ao ISIN deixa a PETR4 com uma
série só desde 02/01/1995.

**Desdobramento, grupamento e bonificação.** O passo do pregão do evento, cru
→ ajustado (`splits`):

| Papel | Evento (lista da B3) | Cru | Ajustado |
|---|---|---|---|
| PETR4 | grupamento de 100 para 1, 06/2000 | 100,02 | 1,0002 |
| PETR4 | desdobramento de 1 para 2, 04/2008 | 0,5052 | 1,0104 |
| MGLU3 | desdobramento de 1 para 4, 10/2020 | 0,2461 | 0,9842 |
| MGLU3 | grupamento de 10 para 1, 05/2024 | 9,9621 | 0,9962 |
| MGLU3 | bonificação de 5%, 12/2025 | 0,9561 | 1,0040 |
| WEGE3 | bonificação de 30%, 04/2018 | 0,7530 | 0,9789 |
| WEGE3 | desdobramento de 1 para 2, 04/2021 | 0,4931 | 0,9862 |
| ITUB4 | desdobramento de 50% (cada ação virou 1,5), 11/2018 | 0,6580 | 0,9870 |
| ITUB4 | bonificação de 3%, 12/2025 | 0,9712 | 1,0003 |

**O que a lista da B3 não tem.** Só com a B3, ficavam marcados como salto
sem explicação, e a janela que passa por ali saía incerta: os desdobramentos
de 1 para 8 da MGLU3 em 05/09/2017 e 06/08/2019 e a bonificação de 100% da
WEGE3 em 01/04/2015 (foi ela que levou o limite de queda de 0,5 para 0,56).
Com os desdobramentos do Yahoo (conferência abaixo), os três entram no ajuste,
com fonte `yahoo`:

| Papel | Evento (Yahoo) | Cru | Só a B3 | Com o Yahoo |
|---|---|---|---|---|
| MGLU3 | desdobramento de 1 para 8, 05/09/2017 | 0,1319 | 0,1319, salto marcado | 1,0550 |
| MGLU3 | desdobramento de 1 para 8, 06/08/2019 | 0,1326 | 0,1326, salto marcado | 1,0609 |
| WEGE3 | bonificação de 100%, 01/04/2015 | 0,5079 | 0,5079, salto marcado | 1,0157 |
| HGLG11 | desdobramento de 1 para 10, 18/04/2018 | 0,0998 | 0,0998, salto marcado | 0,9982 |

A cisão do Itaú com a XP (`CIS RED CAP`, 01/10/2021, passo 0,8204) é evento
que o Prumo não ajusta e continua marcada (o Yahoo não a lista como
desdobramento).

**Desdobramentos do Yahoo** (`confer_the_yahoo_splits`, 14/12/2026, no
mesmo banco). A lista do Yahoo de 395 papéis (as ações e units que
negociaram nos 45 dias antes do último pregão, e HGLG11, KNRI11 e BOVA11),
pelo pedido leve da tarefa, um por segundo: 395 lidas, nenhum ticker
desconhecido, nenhuma falha; 734 eventos (128 kB em `price_splits`). Antes,
a página do emissor na B3 de cada companhia, para a regra 1: o
`GetListedSupplementCompany` da B3 parou de responder perto das 13h UTC
(tempo esgotado e respostas vazias, também com `curl`), e só 51 companhias
(de A a B, na ordem alfabética) ficaram com a página lida; MGLU, WEGE, ITUB,
PETR e VALE não. Nesses papéis, todos os eventos vieram do Yahoo, e os que a
B3 tem deram o mesmo passo ajustado da tabela de cima (MGLU3 em 10/2020: 0,9842;
WEGE3 em 04/2021: 0,9862; ITUB4 em 11/2018: 0,9870). O resultado:

- 91 fora do período do papel no histórico (antes do primeiro pregão ou
  depois do último);
- **49 que a B3 já tem** (nas 51 companhias lidas), fora sem marca;
- **504 confirmados pelo preço**: 134 grupamentos, 211 de fator até 1,75
  (bonificações e desdobramentos de até 75%) e 159 maiores. Nas 51
  companhias lidas, 42, todos fora da página da B3: os do Bradesco de 2004 a
  2021 (o grupamento de 2004, os desdobramentos de 2005 e 2007 e as
  bonificações anuais de 10% e 20%; a página só traz os de 2000, 2009 e
  2022), o desdobramento de 1 para 3 do Banco do Brasil em 2007, os
  grupamentos da Azevedo em 2005 e 2019. Ajustado pelo fator, o passo do
  pregão andou `|ln|` 0,022 na mediana, 0,102 no p90, 0,174 no p99 e 0,213 no
  máximo (MAPT4, grupamento de 10 para 1 num passo de 8,08);
- **90 sem confirmação**, fora do ajuste e marcados: 21 pela direção (a
  bonificação pequena num pregão parado ou de alta: a de 1% da Klabin em
  18/12/2025, com o preço subindo 1,3% a 2,2%; as bonificações fracionárias
  da Panatlântica); 39 entre 0,223 e 0,7 (os mais perto do limite caíram
  nele: o 1 para 4 da CGRA3 num passo de 0,2 exato, os grupamentos de 100
  para 1 da PDGR3 e da VIVR3 num papel de centavos que foi a 80 vezes); 30
  além de 0,7, fator errado ou em outra base: na BRAP3 em 05/07/2004 o Yahoo
  diz grupamento de 50 para 1 e o passo por ação é 49.057 (o Yahoo conta pelo
  lote de mil que a B3 cotava até ali).

**O que o Yahoo diz e o preço não confirma**, nas companhias com a página da
B3 lida, fica de fora e marca a data (`unconfirmed_event`): a ABEV3 em
12/11/2013 (o Yahoo diz desdobramento de 1 para 5; o passo é 0,9805: é a
troca das ações da Ambev antiga, e o ISIN da ABEV3 já negocia depois dela),
a ALPA3 em 02/05/2012 e 24/04/2014 (bonificação de 10%, passos de 0,966 e
0,980; a da ALPA4 de 2012 confirma em 26/04), a BALM3 em 09/03/2009 (1 para
2, passo 0,278) e a BBDC3 em 14/12/2004 (1 para 2, passo 0,3285: nem o fator
do Yahoo nem a lista da B3 explicam; fica salto e evento sem confirmação).

**Retorno total contra o `adjclose` do Yahoo.** A conta do Yahoo é outra: ele
multiplica o passado por `1 − provento ÷ fechamento anterior` na data ex, o
que dá `fechamento ÷ (anterior − provento)` no passo; o Prumo reinveste no
fechamento ex, `(fechamento + provento) ÷ anterior`. A diferença por evento é
`d × (r − 1 + d) ÷ (1 − d)` (`d` o provento sobre o preço, `r` o passo do
preço): zero quando o preço cai exatamente o provento, e de segunda ordem
fora disso, pequena com proventos pequenos e visível nos grandes.

| Papel | Janela | Prumo | Yahoo | Diferença | De onde vem |
|---|---|---|---|---|---|
| PETR4 | 2025 | −6,80% | −6,66% | −0,14 p.p. | a conta (a do Yahoo com os proventos da B3 dá −6,68%) |
| PETR4 | 2021–2025 | 288,47% | 271,23% | +17,25 p.p. | dado: o Yahoo tem R$ 1,75 no provento de 21/11/2022 e a B3, R$ 3,35 (+24,6 p.p.); a conta, −7,3 p.p. |
| PETR4 | 2016–2025 | 1.658% | 1.584% | +74 p.p. (0,43 p.p./ano) | o mesmo provento de 2022 e a conta |
| HGLG11 | 2025 | 10,11% | 10,08% | +0,03 p.p. | a conta |
| HGLG11 | 2021–2025 | 21,86% | 24,18% | −2,32 p.p. | o preço do Yahoo: o fechamento dele antes de 19/05/2023 é 1,8% menor que o da B3 (o Yahoo ajusta o passado por um evento de 2023 que não é provento nem está na lista da B3, provavelmente a emissão de cotas); com os fechamentos da B3 as duas contas dão 21,86% e 21,77% |
| KNRI11 | 2025; 2021–2025; 2016–2025 | 21,32%; 29,11%; 97,85% | 21,31%; 29,04%; 97,73% | até 0,12 p.p. | a conta |
| BOVA11 | as três | 34,93%; 38,49%; 284,43% | iguais | 0,00 | sem distribuição |

As contas separadas são de um script à parte sobre os mesmos fechamentos e
proventos (a conta do Prumo nele dá os mesmos 288,47%; a do Yahoo com os
proventos do Yahoo reproduz o `adjclose` dele a 0,06 p.p.). A janela de 2016
dos fundos sai **incerta**, e certo: os proventos do Yahoo guardados começam
em 16/12/2016 (dez anos antes da leitura).

**Sem o histórico de proventos da B3 não há retorno total.** No dia da
conferência o `GetListedCashDividends` da B3 não respondeu (tempo esgotado em
todas as tentativas depois das 8h; a página do emissor respondia). A PETR4
saiu das páginas salvas às 7h37 do mesmo dia (343 proventos desde 1996), por
um servidor local que as repete; VALE3, ITUB4, BBDC4, WEGE3 e ABEV3 ficaram
sem proventos, e o `price_history` devolveu o retorno total delas igual ao
preço **com `reliable: false` e `dividends_from` vazio**, como tem de ser. A
tarefa relê o emissor com falha em 6 horas.

**Tolerância**: com os mesmos proventos, a diferença é só a da conta, e fica
até 0,15 p.p. em um ano (PETR4 em 2025, provento de ~11% no ano) e até 0,12
p.p. em dez anos nos FIIs; em cinco anos de PETR4, com proventos de até 15%
por evento, a conta do Prumo dá 7,3 p.p. a menos que a do Yahoo sobre ~290%.
Diferença maior que isso é dado, e a conferência mostra de onde vem cada uma.

### Limites

- **Troca de código do emissor é outra série.** Quando a companhia troca o
  código e o ISIN (o Banco Itaú, `ITAU4`/`BRITAUACNPR3`, virou `ITUB4`/
  `BRITUBACNPR1` em 2009), o histórico tem duas séries, sem costura: a leitura
  por `ITUB4` começa em 2009, e a de `ITAU4` termina ali. O arquivo não diz que
  uma é a continuação da outra.
- **Proventos antes da lista da B3**: os de 1995 (e até 1998, conforme o
  emissor) não estão no histórico da B3; o retorno total dessas janelas sai
  como incerto (`reliable: false`). O histórico de proventos é lido pelo nome
  de pregão: o emissor cujo nome a B3 não acha no histórico (resposta vazia)
  fica sem proventos conhecidos, e o retorno total dele também.
- **Fundos e BDRs**: os proventos antes da primeira leitura do mercado vêm do
  Yahoo só para o papel que a Renda já buscou (o da carteira, o seguido, o ETF
  do benchmark); os outros ficam com o retorno total incerto antes da
  cobertura da B3. Desdobramento de fundo antes disso vem do Yahoo quando o
  preço confirma; o resto só aparece como salto.
- **A lista de eventos em ações da B3 é incompleta** nos anos velhos, e o
  Yahoo completa só uma parte. O Yahoo é consultado só para o papel listado:
  **o que saiu da bolsa fica só com a B3** (`yahoo_checked_on` vazio), e o
  evento que falta nele e mexe muito no preço continua salto marcado. O evento
  do Yahoo que o preço não confirma fica de fora e marcado
  (`unconfirmed_event`). A bonificação pequena que nem a B3 nem o Yahoo
  listam passa sem marca e deixa o ajuste dessa data errado na proporção
  dela. `splits_from` diz só que a lista da B3 existe, não que está inteira.
- **O Yahoo só conhece o ticker de hoje.** A lista é pedida pelo último
  ticker do ISIN; o papel que trocou de código no mesmo ISIN tem os eventos
  de antes da troca só se o Yahoo os guardou no ticker novo.
- **O código antigo de 1995 sem sucessor** (papel que sumiu antes de junho de
  1995) fica com o código antigo no lugar do ISIN.
- **JCP bruto**, como no retorno no período; atualização monetária que a B3
  registra como `RENDIMENTO` de companhia entra como provento.
- **BDI 14** junta fundo de índice, FI-Infra e os certificados dos anos 90
  (`etf`).

## Histórico para a simulação

A simulação ("quanto teria rendido") precisa da série diária de qualquer coisa
que o Prumo suporta, não só do que está na carteira. Quem lê são as
ferramentas `get_price_history` e `simulate` do MCP, por uma leitura só para
todas as fontes (`price_history::load`, [mcp.md](mcp.md#histórico-e-simulação)).
Fora das ações e fundos da B3 (que vêm da COTAHIST), cada fonte guarda o seu:

| O quê | Desde | Fonte | Onde mora |
|---|---|---|---|
| Título do Tesouro Direto, inclusive vencido | 31/12/2004 (a primeira data do CSV) | Tesouro Transparente ([tesouro.md](tesouro.md#histórico-de-todos-os-títulos-simulação)) | `treasury_history` |
| CDI, Selic, IPCA (renda fixa privada pelo indexador) | 1º/01/1995 | SGS do Banco Central, séries 12, 11 e 433 ([desempenho.md](desempenho.md#fontes)) | `index_history` |
| Dólar (PTAX de venda) | 02/01/1995 | SGS, séries 1 e 10813 ([ir.md](ir.md#104-conversão-em-reais-a-ptax)) | `tax_ptax_daily` |
| Ação ou ETF dos EUA, cripto | o primeiro pregão que o Yahoo tem | Yahoo `chart`, sob demanda (abaixo) | `price_history`, `price_splits`, `dividend_archive` |

O IGP-M não entra: o Prumo não usa o IGP-M como índice (só o título IGP-M+ do
Tesouro, que já vem com preço pelo CSV). O Treasury americano (`UST-…`) é
avaliado pela curva do Tesouro americano ([treasuries.md](treasuries.md)) e não
tem série de preço para buscar. A renda fixa privada não tem preço publicado: a
simulação a reconstrói pelo indexador, a taxa e as datas.

### Busca sob demanda (EUA e cripto)

`OnDemandHistory::ensure_history(mercado, símbolo, desde)`
(`src/history/on_demand.rs`) garante guardado o histórico de um símbolo dos EUA
(`Market::Us`, o símbolo como está) ou de cripto (`Market::Crypto`, `BTC` vira
`BTC-USD`), mesmo que ninguém o tenha:

- **Primeira vez: tudo, num pedido só.** `chart` do Yahoo com `interval=1d`,
  `period1` em 1900 e `events=split,div`. O `range=max` não serve: devolve
  barras trimestrais (medido em 14/12/2026). O fechamento real (o ajuste de
  desdobramento desfeito) vai para `price_history` pelo caminho de sempre (o
  filtro de fechamento ruim, o pregão aberto de fora), os desdobramentos para
  `price_splits`, os proventos (também no valor do dia, com o ajuste desfeito)
  para `dividend_archive` — à parte de `dividend_history`, que é a janela de
  10 anos da estimativa de renda e apaga o que sai dela — e a busca para
  `price_demands` (a moeda, o primeiro pregão, quando terminou).
- **Depois: nada vai à rede** se o pedido está guardado. A ponta (do dia
  seguinte ao último guardado, ou da revisão dos últimos 7 dias, o que vier
  antes) é pedida no máximo a cada 6 horas; se falhar, vale o guardado.
  Símbolo que a fonte não conhece fica lembrado por 24 horas.
- **Limite.** Uma busca por vez em cada réplica, um pedido por segundo, 20 por
  minuto, e no máximo 20 segundos de espera, com a fila. Passou disso, o erro
  diz (`RateLimited`, `Timeout`).
- **Erros claros.** `EnsureError` e o texto para a pessoa
  (`user_message()`): "Símbolo desconhecido: …", "O Yahoo não respondeu
  agora…", "O Yahoo demorou mais de 20 s…", "Muitas buscas seguidas…"; B3,
  valor informado e Treasury americano respondem `Unsupported` com o porquê. O
  título do Tesouro (`Market::Treasury`) responde pelo que a carga do CSV
  guardou, sem rede (`TreasuryNotLoaded` antes da primeira carga).
- Se alguém tem o ativo e entrou passado novo, a série da carteira é marcada
  para refazer desde ele (como na sincronia do Desempenho).

**Conferido em 14/12/2026** contra o Yahoo de verdade, com o binário de
release: `MSFT`, que ninguém tinha, veio inteiro em 1,5 s (10.267 pregões de
13/03/1986 a 11/12/2026, 9 desdobramentos, 92 proventos; US$ 28,00 no
primeiro pregão e US$ 48,30 na véspera do desdobro de 2003, os preços do
dia); `BTC` (`BTC-USD`) em 0,5 s (4.471 dias de 17/09/2014 a 13/12/2026; o
de hoje ainda não fechou). A segunda chamada de cada um respondeu do
guardado, sem rede, em 6 ms; um símbolo inexistente respondeu "Símbolo
desconhecido" em 0,7 s.

Mora em `AppState::on_demand`, sobre o mesmo provedor de séries do comparador
(`QUOTES_ENABLED=false` não busca nada).

### A leitura

`Store::daily_series(&DailySource, de, até)` (`src/store/history_archive.rs`)
dá a série diária de um intervalo, a unidade e o que está guardado no total
(`Coverage`: primeiro dia, último dia, quantos dias). Não vai à rede.

| `DailySource` | Pontos | Unidade |
|---|---|---|
| `Treasury(título)` | preço de resgate (`PU Venda Manha`) | `Price { currency: "BRL" }` |
| `Index(IndexCode::Cdi \| Selic)` | taxa do dia | `PercentPerDay` |
| `Index(IndexCode::Ipca)` | taxa do mês, datada no dia 1º | `PercentPerMonth` |
| `Index(Ibov \| Ifix \| …)` | pontos | `Points` |
| `UsdBrl` | PTAX de venda | `Price { currency: "BRL" }` |
| `Symbol("MSFT")` | fechamento real (sem ajuste) | `Price { currency }` (a do Yahoo ou a da cotação) |

Os eventos do símbolo saem de `Store::price_splits` e os proventos de
`Store::simulation_dividends(símbolo, de, até)` (todo o histórico, se a busca
sob demanda completa já rodou; senão, a janela da renda). O dia inteiro do
título do Tesouro (os dois preços e as taxas) sai de `Store::treasury_days`.

## Limites

- **Atraso**: o fechamento é do último pregão publicado (a B3 publica à noite);
  o preço ao vivo tem o atraso do dado gratuito. Os balanços atrasam como em
  [fundamentos.md](fundamentos.md).
- **Primeira montagem**: depois do deploy, a série leva uma rodada (~30
  arquivos pequenos) e as páginas dos ~800 emissores, duas rodadas; até lá o
  DY vem como `no_dividend_data`, e os balanços das companhias novas para os
  fundamentos chegam na rodada seguinte deles (`pending`). O retorno no
  período espera o preenchimento dos pregões antigos (umas 7 rodadas de hora
  em hora): o retorno pelo preço sai assim que chegam os pregões perto da
  data-base (o preenchimento vai do mais velho, então as datas-base vêm nas
  primeiras rodadas); o retorno total, quando a janela inteira está lida. Até
  lá, `history_pending`.
- **Retorno no período**: os eventos em ações que não são bonificação,
  desdobramento ou grupamento (cisão, resgate) deixam o papel sem número
  (`unadjusted_corporate_event`); o JCP entra bruto; BDR fica fora do universo.
- **ON e PN**: o LPA e o VPA são da companhia (total de ações); o P/L de cada
  classe usa o preço dela, como nos sites de cotação.
- **Ações em tesouraria** contam no total (a B3 não as separa).
- **ETF, BDR e FIAGRO** ficam fora do universo (não entregam balanço à CVM, ou
  não são FII).
- O universo é o que negociou nos últimos 30 pregões: papel sem negócio nesse
  tempo some da tabela (e o seguido mostra "fora da tabela do mercado agora").
