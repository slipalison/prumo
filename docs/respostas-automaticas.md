# Respostas automáticas do checklist

O Prumo responde sozinho as perguntas do checklist que dá para saber por **dado
público que ele já guarda** (balanços e cadastro da CVM, proventos, informes de
FII, pregões da B3). O resto fica **sem resposta**, com o motivo à vista: o
Prumo nunca chuta. É o dado aplicado à pergunta da pessoa, não uma opinião.

Código: a regra pura em `backend/src/domain/auto_answers.rs`, o cache em
`backend/src/store/auto_answers.rs`, a tarefa e a leitura em
`backend/src/auto_answers.rs`, as rotas em `backend/src/http/auto_answers.rs`
(contrato em [api.md](api.md#respostas-automáticas)); a tela em
`frontend/src/features/autoAnswers/`.

## A ligação pergunta → regra

As perguntas são texto livre da pessoa. Cada uma pode estar ligada a **uma
regra** (`checklist_questions.auto_rule`), e a ligação é explícita: em Ajustes ›
Critérios cada pergunta diz "Responde sozinha: <regra>" ou "Só você responde",
e "Trocar" escolhe outra regra do mesmo checklist ou tira a regra. Editar o
texto **não** tira a regra.

**Como o Prumo liga sozinho** (`domain::auto_answers::rule_for_prompt`, uma
função só, testada com frases fictícias): por **padrão** sobre o texto
normalizado (sem acento, em minúsculas, só letras e dígitos). O padrão pede o
tema, a comparação e o limiar da regra, e nenhum outro número fora de
parênteses (o que está entre parênteses é comentário da pessoa e não conta).
Os limiares em percentual precisam do "%". As perguntas padrão do próprio
Prumo também ligam pelo texto exato. O repositório não guarda o texto das
perguntas de checklists de terceiros.

| Regra | O padrão (texto normalizado) |
|---|---|
| ROE histórico | "roe" + palavra começando por "histor" + maior/acima/superior/mais + só o número 5, com "%" |
| crescimento | "cresc…" + receita ou lucro + maior/acima/superior/mais + só o número 5 (com "%") + "5 anos"; nada de inflação/IPCA |
| dívida/EBITDA 5 anos | "div…" + "liq…" + "ebitda" + menor/abaixo/inferior + primeiro número 2 + "5 anos" (só 2 e 5) |
| dívida/EBITDA (mais novo) | o mesmo, só o número 2 e sem "anos" |
| 30 anos | "30 anos" + mercado/fundação/existência + mais/acima + só o número 30 |
| dividendos | "histor…" + dividendos/proventos, sem número |
| controle estatal | "estatal" + "livre" ou "sem" (a pergunta pede a ausência: o Não do dado tem o sentido certo) |
| vacância | "vacancia" (não a financeira) + menor/abaixo/inferior + só o número 10, com "%" |
| P/VP | "pvp" ou "p vp" + menor/abaixo/inferior + **o primeiro número** é 1 |
| liquidez | "liquidez" + acima/maior/superior/mais + "1 milhão" (ou 1 mi, 1 mm, 1.000.000) |
| mais de 5 imóveis | "imove…" + "mais de 5"/"acima de 5"/"superior a 5" + só o número 5 |
| proventos 4 anos | distribui/paga + dividendos/rendimentos/proventos + "4 anos" + só o número 4; sem "corte" (cortes bruscos é julgamento) |
| DY × tipo | "yield" ou "dy" + média/mediana + "tipo" |
| imóvel único | único/um só + imóvel/inquilino + não/livre/sem |

Quem é ligado:

- **Pergunta nova** (cadastro) e as **padrão** de quem chega (e "Restaurar
  padrão").
- **As que já existiam**: a migração 0047 não liga nada (não carrega texto
  nenhum); ela cria `auto_rule_reviewed`, falso nas perguntas que já existiam.
  A tarefa das respostas automáticas revê cada pergunta não revista **uma vez**
  com a mesma função do cadastro e marca como revista. Pergunta criada pelo
  código novo, ou com a regra escolhida pela pessoa, já nasce revista: a
  escolha dela (inclusive "só você responde") nunca é desfeita.

## As regras

Os limiares são os da pergunta. "Últimos 5 exercícios" é a janela que termina no
exercício mais novo que a CVM tem; se ele tem mais de 2 anos (a companhia parou
de entregar), fica sem resposta (`stale_data`).

### Ações

| O que a pergunta pede | Regra (`auto_rule`) | Sim | Não | Sem resposta |
|---|---|---|---|---|
| ROE historicamente acima de 5% | `roe_above_5_history` | média do ROE dos últimos 5 exercícios **> 5%** e **nenhum ano negativo** | média ≤ 5% ou algum ano negativo | menos de 5 exercícios; ano sem ROE (patrimônio negativo) |
| receita ou lucro crescendo mais de 5% em 5 anos | `growth_5y_above_5` | CAGR da receita **ou** do lucro entre o 1º e o 5º exercício (4 períodos, a conta da tela de fundamentos) **> 5%** | as duas taxas existem e as duas ≤ 5% | falta uma das pontas; uma taxa não existe (prejuízo numa ponta; banco, seguradora e holding não têm a receita na conta) e a outra ≤ 5% |
| dívida líquida/EBITDA abaixo de 2 nos 5 anos | `net_debt_ebitda_below_2_5y` | **< 2** em cada um dos 5 exercícios (caixa líquido conta como abaixo) | algum exercício **≥ 2** | banco, seguradora, holding; EBITDA ≤ 0 num ano; ano faltando |
| mais de 30 anos de mercado | `founded_30_years` | constituição no cadastro da CVM (`DT_CONST`) há **30 anos ou mais** | nunca | menos de 30 anos: a data da CVM é a da pessoa jurídica de hoje e pode ser mais nova que a fundação real (reorganização) |
| histórico de dividendos | `dividend_history_5y` | provento (dividendo ou JCP) com data ex em **cada um** dos últimos 5 anos fechados | nenhum provento nos 5 anos **e** a DVA da CVM sem nada distribuído nos 5 exercícios | pagou em alguns anos e não em outros; o provedor nunca foi lido; nada no provedor mas a DVA mostra distribuição (buraco de dado) |
| livre de controle estatal (ou de cliente único) | `state_control` | nunca | controle **estatal** no cadastro da CVM (`CONTROLE_ACIONARIO`: ESTATAL, ESTATAL HOLDING) | controle privado ou estrangeiro (a parte do cliente único não tem dado); sem a espécie de controle |
| lucro em 4 de 5 anos (padrão do Prumo) | `profit_4_of_5_years` | lucro dos controladores > 0 em **4 ou 5** dos 5 exercícios | em 3 ou menos | menos de 5 exercícios; ano sem lucro informado |
| ROE médio acima de 10% (padrão do Prumo) | `roe_average_5y_above_10` | média **> 10%** | média ≤ 10% | como a de ROE acima |
| dívida líquida abaixo de 2× o EBITDA (padrão do Prumo) | `net_debt_ebitda_below_2` | **< 2** no exercício mais novo | ≥ 2 | banco, seguradora, holding; EBITDA ≤ 0 |
| liderança, inovação, porte, gestão, setor centenário, governança, setor que vai continuar existindo, P/L histórico, crescer acima da inflação, dividendos sem interromper | — | — | — | sempre: só a pessoa responde |

### FIIs

| O que a pergunta pede | Regra | Sim | Não | Sem resposta |
|---|---|---|---|---|
| vacância abaixo de 10% | `vacancy_below_10` | vacância física do informe trimestral mais novo **< 10%** (a mesma da seção Imóveis) | ≥ 10% | fundo sem imóvel para renda (papel, fundo de fundos); sem informe; informe com mais de 270 dias |
| P/VP abaixo de 1 | `price_to_book_below_1` | último fechamento ÷ valor patrimonial por cota do informe mensal mais novo **< 1** | ≥ 1 | sem fechamento nos últimos 10 dias; informe mensal com mais de 120 dias |
| liquidez acima de R$ 1 milhão | `liquidity_above_1m` | volume médio negociado nos últimos 30 pregões lidos do mercado **> R$ 1 milhão**, com zero no pregão em que o FII não negociou (a conta do rastreador, `domain::market::liquidity_over_sessions`; conferência C-5) | ≤ R$ 1 milhão | sem volume guardado |
| mais de 5 imóveis | `more_than_5_properties` | **mais de 5** imóveis (sem terreno) no informe trimestral mais novo | 5 ou menos | sem informe; informe com mais de 270 dias |
| proventos de forma consistente há mais de 4 anos | `consistent_income_4y` | os 48 meses fechados antes do mês de hoje: fundo que paga todo mês (algum bloco de 12 meses com 6 ou mais meses pagos) com provento em **44 ou mais** dos 48 meses; fundo que não paga todo mês (semestral, anual) com provento em **cada um** dos 4 blocos de 12 meses | histórico de proventos com menos de 4 anos (o primeiro provento mais de 2 meses depois do começo da janela); fundo mensal com **36 ou menos** meses pagos; fundo não mensal com 2 ou menos anos pagos | fundo mensal com 37 a 43 meses; fundo não mensal com 3 anos; provedor nunca lido |
| DY dentro ou acima da média dos FIIs do mesmo tipo | `yield_vs_type_median` | DY de 12 meses do fundo **≥ a mediana** do DY dos FIIs do mesmo tipo pelo balanço (tijolo, papel, híbrido, fundo de fundos), no universo do rastreador (`market_screen`), com o próprio fundo | abaixo da mediana | fundo fora do rastreador ou sem tipo; sem DY; menos de **10** fundos do tipo com DY |
| não depender de um único imóvel ou inquilino | `single_property_dependence` | nunca | o informe trimestral mais novo declara **um imóvel só** (sem terreno), ou um imóvel para renda com **90% ou mais** da receita | mais de um imóvel e nenhum com 90% da receita (inquilino não tem dado); fundo sem imóvel; informe velho |
| regiões nobres, imóveis novos e sem manutenção, inquilino acima de 25%, gestora e taxa | — | — | — | só a pessoa responde |

A comparação do DY usa a **mediana**, não a média: um fundo com DY fora do
comum (amortização, provento extraordinário) puxa a média e não move a
mediana. O DY e o tipo vêm do mesmo lugar para o fundo e para o grupo (o
rastreador: proventos de 12 meses da página do emissor na B3 e o tipo pelo
balanço do informe mensal da CVM).

O P/VP usa o **último fechamento** guardado, não a cotação ao vivo: a resposta
não troca a cada negócio do dia.

### EUA (a SEC)

Ações Internacionais e REITs negociados nos EUA respondem pelas **mesmas regras
e limiares**, com o balanço da SEC ([fundamentos.md](fundamentos.md#eua-ações-e-reits-pela-sec);
código em `backend/src/sec/answers.rs`). A fonte da evidência diz SEC
("balanços anuais da SEC (10-K)"), os valores vêm em dólar (`unit: "usd"`; o
emissor estrangeiro, na moeda do balanço, com o código no rótulo) e "exercícios
na SEC (de 5)" no lugar de "na CVM".

| Regra | EUA |
|---|---|
| ROE histórico, ROE médio, lucro em 4 de 5 anos, crescimento de 5 anos, dívida líquida/EBITDA (5 anos e o mais novo) | as mesmas contas, com o histórico ano a ano da SEC (o 10-K de cada exercício; banco e seguradora pelo SIC: "não se aplica" como na CVM) |
| histórico de dividendos | os proventos com data ex do Yahoo em cada um dos 5 anos fechados; o Não pede também nenhum dividendo pago no fluxo de caixa da SEC (`PaymentsOfDividends`) nos 5 exercícios |
| 30 anos de mercado | **sem resposta** (`no_founding_data_us`): a SEC não publica a data de fundação, e o EDGAR só vai até os anos 1990 |
| livre de controle estatal / cliente único | **sem resposta** (`no_control_data_us`): controle e concentração de cliente só aparecem no texto do 10-K, não no dado estruturado |
| REIT: vacância abaixo de 10% | **sem resposta** (`no_occupancy_data`): a ocupação está no texto do 10-K |
| REIT: P/VP abaixo de 1 | **sem resposta** (`gaap_book_value`): o patrimônio em US GAAP é custo menos depreciação, não o valor a mercado dos imóveis do FII; P/VP abaixo de 1 não quer dizer o mesmo |
| REIT: liquidez acima de R$ 1 milhão | o volume médio dos últimos 30 pregões (Yahoo, em dólar) × o câmbio do dia (`us_trading`) |
| REIT: mais de 5 imóveis | o número de imóveis que o REIT declara no 10-K (`NumberOfRealEstateProperties`); vale até 450 dias (o 10-K é anual) |
| REIT: proventos consistentes há 4 anos | a mesma regra, com os proventos do Yahoo |
| REIT: DY × mediana do tipo | **sem resposta** (`no_us_universe`): não há universo de REITs no Prumo |
| REIT: imóvel único | Não com um imóvel só declarado; senão sem resposta (`no_tenant_data`) |

Sem a SEC lida ainda: `pending`; leitura desligada (sem `SEC_USER_AGENT`):
`sec_disabled`; papel que a SEC não tem: `no_sec_data`. A tarefa das respostas
automáticas lê também os papéis dos EUA de alguma carteira, e a impressão do
dado inclui a última leitura da SEC (`Store::sec_fingerprint`): balanço novo
recalcula.

### ETF

As regras do questionário de ETF ([questionario-etf.md](questionario-etf.md))
são de outros checklists (`etf_core`, `etf_broad`…), com códigos próprios
(`etf_*`); o cache continua por símbolo e regra. A idade e o volume ficam em
`domain::auto_answers::etf`; as outras oito saem dos dados de ETF em
`domain::etf_metrics` (uma função por regra, `answer(AutoRule, &EtfData,
hoje)`), com os dados de `Store::etf_data_for(símbolo, Venue)`; as fontes, as
fórmulas e a validação da taxa estão em [dados-etf.md](dados-etf.md). O BDR de
ETF não tem esses dados abertos: as oito e a idade ficam sem resposta,
`no_open_data`.

| Regra | Sim | Não | Sem resposta |
|---|---|---|---|
| `etf_fee_max` | B3: taxa **estimada pela despesa contábil** (balancete da CVM, COFI 8.1.7.81, sobre o patrimônio médio) **≤ 0,30%** ao ano; EUA: `NetExpensesOverAssets` do prospecto (Risk/Return) ≤ 0,30%; no alimentador, um fato avisa que a taxa do fundo de fora não está somada e aponta a pergunta X1 (custo em cascata) | acima | B3: estimativa a até 0,05 p.p. do limite (`estimate_near_threshold`), sem 12 meses de balancete (`no_ledger_data`), exercício com mais de 700 dias; EUA: sem prospecto (`no_sec_data`), prospecto com mais de 550 dias |
| `etf_tracking_12m` | B3: retorno do ETF **pelo preço de fechamento** (ajustado por proventos) menos o do índice em 12 meses **≥ −1 p.p.**; EUA: diferença anual depois das taxas que o fundo informa no N-CEN ≥ −1 p.p. | mais de 1 p.p. atrás | índice sem série aberta (IMA-B, IRF-M, TEVA) ou nome sem índice conhecido (`index_not_open`); menos de um ano de preço (`insufficient_history`); salto de mais de 25% num pregão no preço do ETF, desdobramento sem ajuste na fonte (`unadjusted_price`); conta com mais de 10 dias; EUA: fundo que não segue índice (`not_an_index_fund`) |
| `etf_net_assets_min` | patrimônio **> 100 milhões** (B3: registro da CVM, em reais; EUA: N-PORT, em dólares) | ≤ 100 milhões | sem dado; B3 com mais de 120 dias, EUA com mais de 200 |
| `etf_age_min` | ETF dos EUA: primeiro pregão (`firstTradeDate` do `chart` do Yahoo, `source: "yahoo_chart"`) há **3 anos** ou mais; ETF da B3: constituição do fundo no registro da CVM (`cvm_fund_registry`) há 3 anos ou mais | menos | sem a data (`pending`); na lista da B3 sem o CNPJ do detalhe ainda (`etf_data_pending`); sigla fora da lista de ETFs da B3 (`not_an_etf`); BDR (`no_open_data`) |
| `etf_volume_30d_min` | ETF da B3: média do volume financeiro dos últimos 30 pregões da COTAHIST (BDI 14) acima de R$ 1 milhão; BDR: a série de preço em reais; ETF dos EUA: volume × preço × câmbio do dia, como nos REITs | até R$ 1 milhão | menos de 30 pregões, ou o mais novo com mais de 10 dias: `insufficient_history`; sigla que nunca apareceu na COTAHIST: `no_quote`; sem volume: `no_traded_value` |
| `etf_holdings_min` | **50 ou mais** ativos na carteira (CDA da CVM ou N-PORT, somados por ativo) | menos de 50 | carteira com mais de 150 dias (B3) ou 200 (EUA); posição confidencial no mês (`confidential_portfolio`); mais de 50% em cotas de outro fundo (`feeder_fund`: a cesta é a do fundo de fora) |
| `etf_top_weight_max` | maior ativo **≤ 20%** do patrimônio | acima | como a de cima |
| `etf_top10_max` | 10 maiores **≤ 50%** | acima | como a de cima |
| `etf_turnover_max` | EUA: giro da carteira no prospecto (`PortfolioTurnoverRate`) **≤ 50%** | acima | B3: sempre (`no_open_data`: não há dado aberto do giro) |
| `etf_government_only` | B3: título público e compromissada somam a carteira, crédito privado e ações **≤ 0,5%** | acima de 0,5% | EUA: sempre (`no_open_data`); alimentador (`feeder_fund`) |

Toda regra da B3 traz junto, como fato, a **mediana dos ETFs da B3** da mesma
medida (com o tamanho da amostra), recalculada quando a fonte muda. Papel fora
da lista de ETFs da B3 e da lista de fundos da SEC: `not_an_etf`; SEC
desligada: `sec_disabled`. `etf_data_pending`: o ativo no questionário de
ETF sem símbolo e o ETF da lista da B3 ainda sem o CNPJ do detalhe (as regras
da CVM e a idade). Os ETFs da lista que nenhuma carteira tem também ganham
respostas (`universe_answers.rs`, [dados-etf.md](dados-etf.md#na-régua-de-quem-está-fora-metas-fase-2)).

A COTAHIST dos ETFs sai do mesmo arquivo do pregão que o rastreador já baixa;
os ETFs vão para `etf_sessions`, fora do universo do rastreador. A impressão do
dado inclui a lista de ETFs da B3, o tipo do Yahoo e o pregão de ETF mais novo
(`Store::etf_fingerprint`) e a leitura mais nova dos dados de ETF (fontes,
detalhe da B3, preço × índice, medianas e N-PORT:
`Store::etf_data_fingerprint`).

### Fora da B3 e dos EUA

Cripto, renda fixa, ETF ou BDR no questionário de empresas ou de imóveis: toda
pergunta ligada fica sem resposta (`not_listed_on_b3`). Ação ou FII da B3 sem dado da CVM: `no_cvm_data`; antes
do primeiro cálculo: `pending`.

## De onde veio cada resposta

Toda resposta automática guarda a evidência: os números (cada ano, a média, o
limiar que decidiu), o período e a fonte ("2021: 12,4% · … · ROE médio de 11,2%
· 2021–2025 · balanços anuais da CVM"). Os valores em R$ passam pela máscara do
olho fechado.

## A precedência: a pessoa vence

- A resposta dada à mão **vence sempre**. A automática vale só na pergunta que
  a pessoa deixou em branco, e conta na nota como uma resposta
  (`domain::auto_answers::effective_answers`). Automática sem resposta não pesa.
- Quem já respondeu tudo à mão tem **a mesma nota** depois da funcionalidade
  (teste `whoever_answered_everything_keeps_the_same_score`).
- Quando a resposta da pessoa diverge do dado, a aba Nota mostra ao lado
  ("Pelo dado: Não — ROE médio de 3,2% em 2021–2025") e "Usar o dado", que
  apaga a resposta à mão (ao salvar) para a automática valer.
- Responder por cima de uma automática faz dela a resposta da pessoa.

## Acompanhar o dado

A pessoa entrega ao dado as perguntas que ele responde:

- **Uma pergunta**: "Usar o dado".
- **Em lote**: na aba Nota ("Usar o dado em todas as perguntas que ele
  responde", aquele ativo) e em Ajustes › Critérios (a carteira inteira; em
  "Todas" pede escolher uma carteira). Antes de aplicar, a prévia diz quais
  respostas passam ao dado, quais mudam de valor, como fica a nota de cada
  ativo e que o aporte muda com a nota; nada é gravado sem "Confirmar".

Depois disso essas respostas são automáticas e **mudam sozinhas** quando o dado
mudar. Nada muda a resposta dada à mão sem a pessoa pedir: o lote é o pedido,
com confirmação.

## Quando recalcula

O cache `auto_answers(rule, symbol, answer, evidence, computed_at,
answer_since)` é **dado de mercado**, igual para todo mundo, não dado da pessoa.
A tarefa (`crate::auto_answers::AutoAnswerService`) roda a cada 10 minutos e
tira uma impressão do dado que as regras leem: balanço novo ou reapresentado
(`cvm_filings`), cadastro da CVM, proventos (Yahoo), informe mensal, vacância e
imóveis de FII, pregão novo, ativo novo em alguma carteira e o dia. **Mudou,
recalcula**; não mudou, recalcula mesmo assim a cada 6 horas (a conferência
periódica). Só uma réplica por vez (advisory lock `0x5052554d4f47`), e nada vai
à rede: a tarefa só lê o que as outras guardaram. A nota lê só o cache.

Hoje o cache cobre as ações e os FIIs da B3 e as ações e os REITs dos EUA que
estão em alguma carteira; ele é por símbolo, então o rastreador pode pô-lo no
universo inteiro depois sem mudar o desenho. A migração 0048 alargou a checagem
do símbolo do cache (`O`, `BRK-B`).

O cadastro da CVM ganhou a data de constituição e a espécie de controle
(`cvm_companies.constituted_on` e `share_control`); o leitor do cadastro passou
para a versão 1 e lê o arquivo de novo, inteiro, uma vez.

### O universo (fora da carteira)

Desde a fase 2 das Metas o cache também tem as ações, units e FIIs do
rastreador que nenhuma carteira tem, para a régua "Seus critérios" e a cesta.
É **outra tarefa** (`crate::universe_answers::UniverseAnswerService`), à parte
da de 10 minutos: os sujeitos da tarefa da carteira não mudam e ela não fica
mais lenta (teste
`the_universe_answers_run_apart_and_answer_like_the_portfolio`). A do universo:

- pula os símbolos que a da carteira calcula e usa as mesmas peças
  (`subject_for`, `domain::auto_answers::answers`, `save_auto_answers`): o
  mesmo papel responde igual dentro e fora;
- confere a cada 30 minutos uma impressão do dado (o pregão da tabela do
  rastreador, o que chega da CVM: balanços, cadastro, informes de FII, e o
  conteúdo do dado de ETF: CNPJ, registro, carteira, balancete, distância,
  medianas, `Store::etf_universe_fingerprint`); mudou, recalcula todos; não mudou, recalcula mesmo assim a cada 24 horas.
  Proventos novos do Yahoo não entram na impressão (chegam a toda hora na
  rodada semanal): entram no recálculo seguinte;
- recalcula em lotes de 25 símbolos, uma conexão por vez, com 200 ms de pausa
  entre os lotes;
- é reservada por linha (`universe_answer_runs.claimed_until`, 30 minutos),
  não por advisory lock de sessão, para não prender uma das 4 conexões do pool
  durante a rodada; a linha guarda a impressão, quantos símbolos, quantas
  mudanças e quanto levou;
- liga com os fundamentos (`FUNDAMENTALS_ENABLED`).

O **fechamento e a liquidez dos FIIs** passaram a sair primeiro da COTAHIST
(`market_quotes`, a série do rastreador), que tem o universo todo: o último
fechamento dos últimos 30 dias e o volume médio dos últimos 30 pregões
(`domain::fund_market::average_traded`). Sem pregão guardado, vale o de antes
(o preço e o volume do Yahoo dos ativos de alguém). Vale para a tarefa da
carteira também: dentro e fora, o mesmo número.

## O histórico das mudanças

Cada vez que a resposta de uma regra para um ativo muda (Sim → Não, branco →
Sim…), `auto_answer_changes` guarda a data, o antes, o depois e a evidência de
cada lado (dois anos de histórico). A tela mostra só as mudanças que **contam
na nota** da pessoa (pergunta ligada e sem resposta dela):

- na aba Nota, embaixo da pergunta: "Mudou em 28/11/2026: de Sim para Não — ROE
  médio de 10,8% em 2021–2025 → ROE médio de 9,6% em 2021–2025.";
- na Carteira, um aviso quando a nota de algum ativo mudou por isso nos últimos
  30 dias (ou desde o último "Entendi"): "A nota de XPTO3 foi de 5 para 3 com o
  dado novo, em 28/11/2026." A nota de antes é a de hoje desfeitas as mudanças
  do dado, com as respostas da pessoa como estão hoje.

Sem Telegram.

## Migração e compatibilidade

A 0047 só expande (colunas novas em `checklist_questions` e em
`cvm_companies`, tabelas novas) e não carrega texto de pergunta: a versão
anterior sobe sobre o banco novo (o arranque ignora a migração desconhecida) e
não lê nem mexe no que é novo; a pergunta que ela criar no meio do canário nasce
sem revisão e é ligada depois (teste
`the_questions_that_existed_are_linked_once_by_their_text`).

**Questionário desconhecido.** A pergunta de um checklist que o binário não
conhece (gravada por uma versão mais nova, como os questionários de ETF) é
ignorada na leitura, com um aviso no log: some da carteira, de Ajustes ›
Critérios e da nota, e não é editada, apagada nem ligada a uma regra por essa
versão (fica no banco, intocada, com as respostas). A escolha de questionário
de um ativo, numa coluna que a versão não conhece, também não é lida. Teste
`tests/unknown_checklist.rs`: o banco com um questionário novo sobe o binário,
e a carteira, o aporte e as telas atuais respondem.
