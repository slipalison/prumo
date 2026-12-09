# Estratégias de aporte

"Se o dinheiro novo for por este caminho, o que acontece com o objetivo e com a
meta da carteira?" Cada estratégia é um caminho de aporte. O Prumo põe os
caminhos lado a lado com os números de cada um: capital, prazo, aporte para um
prazo, renda depois e distância da meta. **Quem escolhe é a pessoa.** O Prumo
informa e não recomenda: nenhum caminho é marcado como o certo, e passar da meta
de uma classe é uma escolha que a pessoa pode fazer.

Regra pura em `backend/src/domain/strategy/`, carteira de verdade em
`backend/src/strategy.rs`, API em `backend/src/http/strategy.rs`
([`api.md`](api.md), "Estratégias de aporte"). O motor de alocação continua o
mesmo ([`alocacao.md`](alocacao.md), "Estratégias: o motor com outra meta").

## As estratégias da fase 1

| `kind` | O caminho | Como o motor é chamado |
|---|---|---|
| `balanced` | pela meta da carteira, o aporte de sempre | `plan(valor, metas de verdade)` |
| `directed` | a uma classe ou a algumas, com a parte de cada uma (somando 100) | para cada classe `c` com parte `p`: `plan(valor × p, só c = 100%)`, e as compras se somam |

A cesta pelos seus critérios (`basket`, fase 2) tem a seção dela, logo abaixo
desta.

No direcionado, o motor de sempre trabalha dentro de cada classe: a nota vira
peso, há teto de preço, limite de concentração e cotas inteiras. A meta da
classe deixa de ser o limite, e por isso o direcionado pode passar dela. O
limite de concentração é medido contra o patrimônio de hoje mais a parte da
classe, uma leitura conservadora. Os avisos de ativo (sem teto, acima do teto,
no limite) só aparecem para as classes escolhidas. A fatia de cada classe
(`classes[]` do plano) é sempre medida contra a **meta de verdade**.

`shares_by_target` dá as partes de um direcionado a várias classes na proporção
das metas delas. É o padrão do quadro, e a pessoa pode trocar as partes no "sob
medida".

## A cesta pelos seus critérios (`basket`)

A cesta junta, em cada classe escolhida, os ativos com a **maior parte
calculável da nota pela régua da pessoa**, dentro ou fora da carteira. Regra
pura em `backend/src/domain/strategy/basket.rs` (com proptests), dado de
verdade em `backend/src/basket.rs` e `backend/src/criteria.rs`, API em
`backend/src/http/criteria.rs` e `backend/src/http/strategy/basket.rs`.

**Os candidatos** de cada classe vêm de quatro origens: os ativos da carteira
na classe; o universo da B3 (ações e units, FIIs: a tabela do rastreador); os
ETFs da lista da B3 cuja classe sugerida é aquela (seção "O ETF da B3 na
régua", abaixo); e os papéis da lista de estudo dos EUA da pessoa na classe
(Ações Internacionais ou REITs, frente G). Tudo sai do banco (`basket.rs`):
nenhum candidato espera pela rede no caminho da requisição. O papel dos EUA
cuja leitura da SEC ainda não deu a régua entra com `reading` (`pending`,
`sec_disabled` ou `no_sec_data`) e, sem respostas, fica fora com
`no_calculable_score`.

**A régua.** São as perguntas da pessoa ligadas a uma regra automática
(`checklist_questions.auto_rule`), respondidas pelo cache `auto_answers`, que
é por símbolo e igual para todo mundo. Uma função só mede quem está dentro e
quem está fora (`criteria::measure_answers`), e por isso **o mesmo símbolo tem
a mesma aderência dentro e fora da carteira**. Para cada regra:

- Sim ou Não conta;
- sem dado (`no_data`) fica na escala e baixa a cobertura;
- os 17 motivos estruturais (a regra não vale para aquele ativo, como dívida
  de banco ou inquilino sem dado) saem da escala (`out_of_scale`).

Três regras só respondem um lado: `founded_30_years` só Sim, `state_control` e
`single_property_dependence` só Não.

**As contas**, com `P⁺` e `P⁻` as regras na escala que podem dar Sim e Não:

- parte calculável: `S = sins − nãos`;
- aderência: `(S + P⁻) ÷ (P⁺ + P⁻)`, de 0 a 1 (sem regra na escala, sem
  número);
- cobertura: respondidas ÷ regras na escala. Há dado bastante com cobertura de
  pelo menos 50% e pelo menos 3 respostas;
- intervalo da nota completa possível: `[S − r, S + r]`, com `r` as perguntas
  ainda sem resposta. Na carteira, a nota completa vai ao lado e só veta.

**Quem fica de fora** (`excluded_reason`):

- `no_calculable_score` e `insufficient_data`;
- `negative_calculable_score` e `negative_full_score`;
- `above_ceiling` e `ceiling_unavailable`, só na carteira (o teto é escolha da
  pessoa);
- `no_price`, `low_liquidity` (a liquidez mínima da pessoa) e
  `judicial_recovery`;
- `stopped`, `insufficient_history` e `no_income_data`, só em objetivo de
  renda, pela regra única de quem paga provento (§ "Quem paga provento",
  abaixo): `stopped` e `never_paid` saem como `stopped`, `young` sai como
  `insufficient_history` (a cesta segue pedindo um ano de histórico) e
  `unknown` sai como `no_income_data`.

Papel sem dado de liquidez (fora do universo, EUA) não sai por isso.

**A régua com filtros** (`GET /strategies/candidates`, decisão do dono,
2026-12-09). Os filtros rodam em memória sobre a cesta montada e não mudam a
regra da cesta. "Sem nenhum Não" (`answers=without_no`) mantém quem tem régua e
nenhum Não, e mantém sempre à vista os membros e os ativos da carteira, mesmo
com um Não (a tela marca "tem ao menos um Não", nunca "nota negativa": um Não
vale −1 e sozinho não deixa a nota negativa). "Pagam proventos"
(`payer=paying`) segue a regra de quem paga, sem exceção. As contagens
(`facets`) são sempre da classe inteira: nada some sem contagem; o que "Sem
nenhum Não" tira vem separado entre quem tem algum Não e quem não tem régua
(`answers_out`, e `answers_out_paying` só entre os que pagam). A ordem padrão é
a da regra: os membros pela posição na caminhada, depois os elegíveis que
sobraram, os pulados e os de fora, cada grupo pela ordem fixa abaixo.

**A ordem**, fixa e visível: aderência ↓, cobertura ↓, na carteira antes,
liquidez ↓ (sem dado no fim), ticker ↑. A caminhada desce essa ordem e pega
**um por emissor** (as 4 letras da B3: ITUB3 e ITUB4 são o mesmo; o pulado
leva `same_issuer`; nos EUA, o CIK da SEC; no ETF sem índice reconhecido, a
gestora), **um ETF por índice** (`same_index`: dois ETFs de Ibovespa de
gestoras diferentes não entram juntos). Pega também **no máximo `max_per_segment` por segmento**
(`segment_full`: no ETF o segmento é o tipo, na empresa dos EUA o SIC de dois
dígitos) e para em `basket_size` membros. Com menos de 3 membros a
cesta é `incomplete`. Os números são da pessoa (`strategy_settings`, migração
`0060`, `/settings/strategy`): tamanho 5 (3 a 10), liquidez mínima de
R$ 1.000.000,00 por dia e 2 por segmento (1 a 10). A tela pode ver a cesta
com outros números antes de guardar: a consulta leva os três e a resposta diz
`preview: true`.

**No cenário**, as partes das classes vêm como no direcionado (pela meta, ou
as da pessoa). Dentro de cada classe os membros dividem em partes iguais,
dentro e fora da carteira: quem está fora entra no `Book` com valor zero e o
rendimento por cota de `market_income`. **No plano**, quem está fora **nunca
recebe dinheiro**: ele fica fora do motor (`excluded`), e só os membros que já
estão na carteira e têm nota recebem pelo motor de sempre (direcionado às
classes da cesta). Os de fora vão para `study` ("Para estudar"), sem valor em
reais e sempre com `needs_study: true`: precisa ser estudado e ter todas as
perguntas respondidas antes de qualquer aporte. O aporte registrado guarda os
símbolos da cesta do dia. A escolha guarda só as classes, e os membros são
sempre os de agora.

**A parte que não compra** (regra de 2026-12-06, `domain/strategy/basket_plan.rs`).
A parte de uma classe da cesta que não compra nenhum membro da carteira passa
para as outras classes escolhidas da cesta, na proporção delas, e cada uma
compra pela mesma regra (o motor só naquela classe). A parte não compra
quando:

- nenhum membro da cesta naquela classe está na carteira (`no_member_in_portfolio`);
- uma unidade do membro mais barato da carteira custa mais que a parte
  (`price_above_part`);
- os membros da carteira não recebem neste aporte, sem nota, acima do teto,
  sem cotação ou no limite (`members_cannot_receive`, com os avisos de ativo
  de sempre ao lado).

A conta se repete até toda classe que sobrou comprar. Uma classe que só
compra depois que outra saiu fica. Se nenhuma classe compra, o valor fica de
fora, como no direcionado. Cada classe que passou a parte ganha o aviso
`basket_part_moved` com a classe, a parte em reais, o motivo e para onde o
valor foi (`to`, vazio quando ficou de fora). Esse aviso substitui o
`class_blocked` daquela classe. Quem não é membro e quem está fora da carteira
continuam sem receber.

O balanceado já passava o troco entre as classes (um plano só, com a rodada
do troco). O direcionado soma um plano por classe e não tem esse caminho: lá
a classe escolhida que não compra fica com `class_blocked` e o valor fora,
porque a pessoa pediu aquela divisão.

Exemplo fictício (o caso visto em produção em 06/12/2026, nos testes
`basket_plan/tests.rs` e `tests/basket.rs`): R$ 1.000 em Ações Nacionais
46,48%, FIIs 7,04% e Ações Internacionais 46,48%. O único membro da carteira
em Internacionais custa R$ 761,74, e os outros dois estão fora. Os R$ 464,80
de Internacionais não compram nada e vão para Ações Nacionais e FIIs na
proporção 46,48 : 7,04 (R$ 868,46 e R$ 131,54). O troco é só o do
arredondamento das cotas, e não mais os R$ 491,12 de antes sem explicação.

**Na tela.** As respostas trazem as linhas **pelo ticker**. `rank` é só a
posição de quem entrou na caminhada. Nada é "recomendado" nem "melhor", não
há "top N" e a posição não vira medalha nem cor. O Rastreador ganha a coluna
"Seus critérios" (`criteria` em cada linha), os mínimos `adherence_min` e
`coverage_min` e a ordem por aderência só quando a pessoa pede. O título é a
contagem ("32 de 361"). A Página do ativo ganha a ficha
`/market/assets/{symbol}/criteria` (ação, unit, FII e ETF da B3) e
`/market/us/{symbol}/criteria` (com `reading`). No quadro de Estratégias, a
entrada da cesta vem depois dos direcionados e antes do sob medida.

Com os filtros de "Seus critérios" o Rastreador mede a tabela inteira do tipo
antes de paginar (a régua é da pessoa). Medido em `tests/screen_speed.rs`
(700 papéis, 26 respostas automáticas por papel, carteira com 20 papéis do
universo, build de depuração): a régua de FIIs abre em 0,22 a 0,31 s e a de
ações em até 0,43 s. O teste falha acima de 2 s.

**Exemplo fictício** (o do teste `basket/tests.rs`): uma ação com 9 regras na
escala tem 6 Sim, 1 Não e 2 sem dado. Então `S = 5`, a aderência é
`(5 + 8) ÷ 16 = 81,25%`, a cobertura é 7 de 9 e, com 13 perguntas ainda sem
resposta, a nota completa possível vai de −8 a 18.

## O rendimento do cenário: a média de até 5 anos

O rendimento de um ativo é a média do que uma cota pagou em até 5 janelas de
365 dias, com o líquido de hoje. Os 12 meses aparecem sempre ao lado
(`domain/strategy/yields.rs`):

```text
janela k (k = 0 … 4) = (hoje − 365·(k+1), hoje − 365·k]      pela data ex
a_k = o recorrente BRUTO por cota de hoje na janela k
ā   = (a_0 + … + a_{n−1}) ÷ n        n janelas inteiras seguidas
f   = o fator líquido de hoje        (JCP 17,5% retido; EUA 30%; FII isento; ETF da B3 15%)
u   = ā × f                          o rendimento por cota do cenário
u12 = a_0 × f                        os 12 meses
v[k] = v12[k] × u ÷ u12              o calendário: a média diz quanto, os 12 meses dizem em que mês
```

- **Janela inteira.** A janela k só conta se o primeiro provento conhecido tem
  data ex até o começo dela. Uma janela inteira sem pagamento conta zero.
- **Fontes.** Para ações e FIIs da B3, a janela 0 vem dos anúncios da B3 com
  rótulo: o JCP se separa e a amortização sai. As outras janelas, e tudo de EUA,
  ETF e BDR, vêm do histórico do Yahoo guardado no banco (por cota de hoje, sem
  rótulo). Nenhuma requisição espera pela rede. O Treasury americano paga por
  contrato: entram os cupons dos próximos 12 meses.
- **Líquido.** Sem rótulo, a ação brasileira leva 17,5% de JCP sobre tudo e a
  marca `tax_composition_unknown`. O IR de 10% sobre dividendo acima de
  R$ 50.000 por mês da mesma empresa (Lei 15.270/2025) **não é descontado e
  não tem marca**: o gatilho é por pessoa, por empresa e por mês, e o cenário
  conta por cota. Quem recebe mais de R$ 50 mil por mês de uma mesma empresa
  vê o rendimento dessa ação até 11% acima do líquido (1 ÷ 0,9).
- **ETF da B3.** O ETF que distribui tem o IR retido na distribuição, e o
  fator é o mesmo dentro e fora da carteira (`TaxOrigin::b3_etf`, pela lista da
  B3: dentro da carteira pela identificação do questionário, em qualquer
  classe em que foi cadastrado; fora, pela lista):
  - renda variável (ações e cripto): **15%**, fator 0,85 ([Lei 14.754/2023,
    art. 24](https://www.planalto.gov.br/ccivil_03/_ato2023-2026/2023/lei/l14754.htm):
    IRRF de 15% na distribuição de rendimentos dos fundos do art. 18, que
    inclui o ETF, com exceção do de renda fixa);
  - renda fixa: **15% a 25% pelo prazo médio da carteira** ([Lei 13.043/2014,
    art. 2º](https://www.planalto.gov.br/ccivil_03/_ato2011-2014/2014/lei/l13043.htm):
    25% até 180 dias, 20% até 720, 15% acima, retido na fonte também na
    distribuição). O Prumo não lê o prazo médio: a conta usa 25% (fator 0,75)
    e a marca `etf_tax_by_duration` diz isso.
  - BDR continua como recebido, com a marca `tax_not_deducted` (o IR da
    declaração, menos o crédito de fora, não é descontado).

  Antes desta regra, o ETF de ações cadastrado em Ações Nacionais contava como
  ação (0,825 sem rótulo) e o de fora contava 1: o mesmo papel rendia 21% a
  mais fora da carteira (conferência C-2).

As marcas (os guarda-corpos) chegam à tela com os números delas:

| Marca | Quando |
|---|---|
| `cut` / `grew` | os 12 meses ficam em até 75% / a partir de 125% da média das janelas anteriores (`percent`) |
| `falling` / `rising` | as janelas caem / sobem seguidas, da mais velha para a mais nova |
| `outlier_year` | uma janela passa de duas vezes a mediana das outras (`window`) |
| `stopped` | nada pago em 12 meses: o ativo conta zero no cenário |
| `sources_disagree` | Yahoo e B3 diferem mais de 25% na janela 0: fica só a janela 0 (`yahoo`, `b3`) |
| `amortization_excluded` | a B3 separou amortização na janela 0 (`amount`) |
| `short_history` | menos de 5 janelas inteiras (`years`) |
| `history_pending` | o histórico longo ainda não foi lido: valem os 12 meses |
| `insufficient_history` | paga há menos de um ano: sem média, conta os 12 meses (`u = u12`) |
| `never_paid` | nenhum provento conhecido no histórico: conta zero, com marca própria |
| `tax_composition_unknown` | ação da B3 sem rótulo na janela 0: 17,5% de JCP sobre tudo |
| `etf_tax_by_duration` | ETF de renda fixa da B3: a alíquota de 15% a 25% depende do prazo médio; a conta usa 25% |
| `tax_not_deducted` | BDR: o IR da declaração não está descontado |
| `no_source_history` | o Yahoo não tem o papel (404, guardado em `dividend_misses`): com a B3, a conta fica nos 12 meses; sem ela, sem rendimento. Não é "nunca pagou" nem "em leitura" (conferência T-3) |

**A guarda das fontes** (`sources_disagree`) compara o Yahoo e a B3 **no
período que as duas cobrem**: o provento que ficou ex depois do dia em que o
Yahoo foi lido só a B3 tem, e não conta contra ele (conferência C-1). Fecha
quando o Yahoo bate com o recorrente da B3 ou com o recorrente mais a
amortização, porque o Yahoo pode trazer a amortização ou não (C-7). Antes da
guarda vêm "nunca pagou" e "menos de um ano": o FII de 8 meses com o Yahoo
vazio é `insufficient_history`, não fontes que não fecham (C-8). A B3 sem
nenhum anúncio do papel com o Yahoo pagando é `sources_disagree` e não
`stopped` (ISIN que mudou, lista vazia), e a conta fica nos 12 meses (C-6).

**A B3 que falha na releitura não troca a fonte.** A carteira lê o emissor
todo dia e a B3 vale por 3 dias. O rastreador relê o emissor a cada 3 dias,
então no universo a leitura vale por 7 (`UNIVERSE_B3_FRESH_FOR`: o prazo de
releitura mais 4 dias de folga); uma releitura que falha mantém a última
leitura boa em vez de trocar a janela 0 para o Yahoo (C-4: um FII que amortizou
passaria de 1,20 para 2,20).

**Nunca pagou ≠ paga há menos de um ano** (2026-12-04). Os dois casos tinham a
mesma marca, "Menos de 1 ano: fora da conta", e a frase era falsa nos dois: o
que nunca pagou não fica fora (conta zero, como decide a regra do `stopped`),
e o que paga há menos de um ano entra pelo que pagou. Agora:

- `never_paid` (o histórico não tem provento nenhum): conta zero, com o motivo
  "Não pagou proventos: conta zero". Sem a média, a coluna da média fica vazia
  (`average_gross` `null`).
- `insufficient_history` (o primeiro provento é de menos de um ano): não há
  janela inteira para a média, então o cenário usa os 12 meses (o que ele
  pagou, por cota de hoje); a tela diz "Paga há menos de 1 ano: conta os 12
  meses". É a mesma escolha de `history_pending`: sem média, vale o que se
  sabe.

Os dois aparecem também em `income_capacity` (`never_paid`,
`insufficient_history`), nos avisos de Estratégias e de Objetivos e em "De onde
vem o rendimento".

As marcas `price_drop`, `payout_above_earnings` e `yield_above_peers` da
proposta (§ 3.1) **não são calculadas**: nenhuma rodada as produz, e a tela
não tem frase para elas. As guardas que existem contra a armadilha de
rendimento são `cut`, `outlier_year` e `sources_disagree`.

### O mesmo número fora da carteira

A escolha da fonte e a conta saíram de `strategy.rs` para o domínio
(`yields::labeled_payouts`, `yields::history_payouts` e `yields::scenario_of`:
B3 fresca vence, velha cede ao Yahoo, sem Yahoo vale a B3 velha). A carteira
usa essas funções, e a tarefa da renda por cota do universo também
(`market::income::IncomeTask`, que refaz quando o dado que ela lê muda), para
gravar a renda por cota de cada papel do universo em `market_income` (ver
`mercado.md`): a régua e a
cesta leem de lá o mesmo `u`, `u12`, janelas e marcas que a carteira mostraria
para o papel. Os papéis dos EUA ficam lá **em dólar** (`IncomeMarket::currency`)
e viram reais na leitura, pelo câmbio do preço do mesmo pedido: com o dólar da
rodada de um lado e o do pedido do outro, US$ 1,00 por ano a US$ 25 com
f = 0,70 sairia 2,745% em vez de 2,80% (conferência C-9). Os cinco anos de
proventos em dólar passam por um câmbio só (o de agora): a média fica em
dólares de fato, e o câmbio não mexe nas marcas de corte e crescimento
(divergência aceita na conferência).

## O ETF da B3 na régua

Na fase 2 a cesta pelos seus critérios mede também ETFs da B3 de fora da
carteira (proposta de Metas § 4.3.6). Os ~244 da lista da B3 têm respostas
automáticas e renda por cota calculadas do dado que o Prumo já guarda
([dados-etf.md](dados-etf.md#na-régua-de-quem-está-fora-metas-fase-2));
`universe_answers::b3_etfs` diz, de cada um:

- **A classe que o cadastro sugeriria**: ETF de renda fixa (ETF-RF) → Renda
  Fixa; de cripto (ETF-CRIPTO) → Criptomoedas; renda variável com índice de
  fora (o nome diz S&P, Nasdaq, MSCI, FTSE, EUA, China…, ou o ETF compra o de
  lá: mais de 50% da carteira em cotas de fundo) → Ações Internacionais; o
  resto → Ações Nacionais. Nome que diz Brasil, B3 ou Ibovespa vence o
  provedor de fora: "S&P/B3 Brazil ESG", "S&P Dividendos Brasil" e "MSCI
  Brazil 25/50" são Ações Nacionais (conferência C-3, teste com os nomes da
  lista pública da B3). O mesmo vale para o índice: "MSCI US Small Cap" não é
  o SMLL da B3 (C-10). Cripto no nome (bitcoin, cripto, ethereum, solana,
  blockchain) é Criptomoedas também no ETF da lista de renda variável, como
  no cadastro (`quotes::classify_b3`). HASH11 e QBTC11 (ETF-CRIPTO) são
  Criptomoedas mesmo com "Nasdaq" ou "exterior" no nome.
- **Os que não cabem em classe nenhuma** (`OffClass`, regra de 2026-12-06): ETF
  de ouro ou prata (físico, à vista ou futuro, LBMA), de futuro de commodity
  (boi gordo, milho, soja, café, petróleo) ou de moeda (dólar, cambial). Não
  é ação, FII, renda fixa nem cripto, e o Prumo não tem classe de metal,
  commodity nem moeda. Por isso fica fora da cesta e da régua de todas as
  classes, mesmo com "B3" ou "exterior" no nome. Antes, GOLB11 e GOLX11
  apareciam em Ações Nacionais e GOLD11 em Ações Internacionais. O motivo
  aparece onde o papel aparece: a ficha "Seus critérios" da Página do ativo
  (`off_class`). A ficha mede pela régua de ETF da classe que o nome daria.
  "Commodities" sozinho não tira: o índice de ações de empresas de
  commodities do Brasil é ação. Renda fixa e cripto vêm antes: o ETF-CRIPTO
  de ouro e bitcoin é Criptomoedas. Teste com os nomes da lista pública da B3
  (`domain/questionnaire.rs`, `gold_commodity_and_currency_etfs_fit_no_class`).
  A pessoa que tem um desses na carteira escolheu a classe dele, e ali ele
  continua.
- **O questionário**: o do mesmo ETF cadastrado nessa classe sem escolha de
  tipo (o de ETF com o tipo sugerido: amplo, setorial, renda fixa ou cripto,
  mais o complemento internacional na classe de fora). É por ele que as
  perguntas da pessoa entram na régua, e por isso o ETF de fora tem os mesmos
  Sim e Não automáticos que teria na carteira.
- **Com quem ele não entra junto**: o mesmo índice (os da B3 e o S&P 500,
  reconhecidos pelo nome); sem índice reconhecido, a mesma gestora do registro
  da CVM. IMA-B e IRF-M não contam como índice reconhecido: o nome não separa
  IMA-B, IMA-B 5 e IMA-B 5+. O tipo sugerido é o teto por tipo.
- **O rendimento**: as cinco janelas do Yahoo com o IR do ETF da B3 (15% no
  de renda variável, 25% com `etf_tax_by_duration` no de renda fixa), o mesmo
  fator que o ETF tem na carteira. O ETF que acumula conta zero (`never_paid`) e, num
  objetivo de renda, sai da cesta como `stopped` e dos caminhos.
- **ETF ainda sem CNPJ** (o detalhe da B3 não foi lido): as regras da CVM ficam
  com `etf_data_pending`, ele não tem respostas suficientes e fica fora da
  cesta, com o motivo em cada regra.

## Quem paga provento

Uma regra só, pura, em `domain/strategy/payer.rs` (`payer`), lida do cenário do
rendimento (`ScenarioIncome`) do ativo. Ela decide a cesta do objetivo de
renda, os caminhos do objetivo de renda e o selo `payer` da régua e das fontes
de renda. Em ordem:

| `payer` | Quando | Paga? |
|---|---|---|
| `unknown` | sem cenário: renda ainda não lida, renda fixa sem renda por cota (Tesouro, CDB, LCI), cripto | não |
| `never_paid` | marca `never_paid`: nenhum provento conhecido no histórico | não |
| `stopped` | marca `stopped`; ou nada nos 12 meses (`u12 = 0`) sem dúvida de fonte (o Treasury sem cupom pela frente) | não |
| `unknown` | nada nos 12 meses com a fonte em dúvida (`no_source_history`, ou `sources_disagree` com a B3 em zero) | não |
| `young` | pagou nos 12 meses, há menos de um ano (`insufficient_history`) | sim |
| `pays` | pagou nos 12 meses | sim |

`Pays` e `Young` pagam: quem paga tem `u12 > 0` (proptest
`who_pays_paid_in_the_twelve_months`). O FII novo que já paga (`young`) fica
nos caminhos do objetivo de renda; da cesta ele sai pela regra de sempre, de
histórico insuficiente.

**Objetivo de renda: quem não paga fica fora dos caminhos** (decisão do dono,
2026-12-09). No `GET /objectives/{id}/strategies`, no `POST /plans` e no
`POST /plans/paths` de um objetivo de renda, o `Book` marca quem não paga como
fora do motor (`Holding.excluded`, `Book::paying_only`, montado por
`Loaded::for_income`): ele nunca recebe, no balanceado, no direcionado, no sob
medida ou na cesta, e guarda o espaço dele na classe, então a renda de hoje e o
valor das classes não mudam. A premissa do objetivo de renda (o rendimento do
dinheiro novo no balanceado) usa o mesmo `Book`. Consequências:

- Renda Fixa sem renda por cota não paga. O direcionado a ela não compra nada,
  vem com o motivo `no_yield` no capital e o aviso `class_blocked` com
  `excluded` no plano (`BlockReason::Excluded`): a classe não paga provento.
  Vale também com a meta já coberta pela previsão: o caminho só com quem não
  paga sai `no_yield` antes de olhar a meta (`Book::buys_no_income`), nunca
  `already_there`, nos dois modos e nas duas bases, sem prazo, curva nem
  aporte para o prazo.
- O balanceado não completa a Renda Fixa: o caminho inteiro pode afastar da
  meta da carteira, e o efeito na meta diz isso.
- As fontes de renda listam todos os ativos da carteira com `payer`; os que não
  pagam vêm sem caminho nenhum, num grupo com nome na tela.
- Sem objetivo de renda (patrimônio, classe, ou sem objetivo), nada muda.

Tesouro com cupom (NTN-B, NTN-F) ainda não tem cenário e fica `unknown` na v1;
o recebido do objetivo conta o cupom lançado. A previsão do cupom é trabalho
separado.

**Amortização não é renda** (decisão do dono, 2026-12-09). Ela devolve
capital. Continua no livro de proventos e na lista da Renda, rotulada como
"devolução de capital", e fica fora de toda soma de renda recebida: o recebido
do objetivo de renda (o "faltam", a conquista, o "quando o recebido chega"), o
resumo e o histórico da Renda, o mapa de calor, o yield on cost e as regras de
renda da Saúde e da Análise (`IncomeKind::is_income`, usado em
`IncomeEvent::entry`). No cenário ela já ficava fora (`amortization_excluded`).

## A capacidade de renda e o dinheiro novo

**O objetivo de renda conta pelo recebido (decisão do dono, 2026-12-04).** O
"faltam" e o título do objetivo de renda saem do **recebido** nos 12 meses
fechados (na média; no modo todo mês, o menor mês recebido), o mesmo número
que marca a conquista. A capacidade abaixo é **previsão**: o que os ativos de
hoje pagariam pelo que pagaram por cota, pela média de até 5 anos e pelos 12
meses. O capital e o aporte (Estratégias e `/need`) continuam saindo da
previsão, porque é ela que dinheiro novo muda; a tela diz as duas leituras sem
contradição: "Pelo recebido faltam R$ 52,30 por mês; os ativos que você já tem
pagariam R$ 1.120,00 pela média, então nenhum capital a mais é preciso; o
recebido passa da meta em mai/2027". Nenhuma tela diz "já atingiu", "já paga a
meta" ou "meta alcançada" antes do recebido chegar; o verbo da previsão fica
no condicional ("pagariam", "faltariam"). A data em que o recebido chega está
em `docs/projecao.md`, "Quando o recebido chega".

- `I0 = Σ cotas × u ÷ 12` é a renda média por mês da carteira de hoje pelo
  cenário. `I0_12` é a mesma conta com `u12`.
- `F0 = min_k Σ cotas × v[k]` é o piso: o mês mais fraco.
- O rendimento do dinheiro novo num caminho é `y = 12 × renda que entra ÷
  valor`. A renda que entra vem do que o motor quer pôr em cada ativo
  (`desired_allocation`) vezes o rendimento de cada um.

**Capital** (`Book::capital_for_*`, sobre as contas de
`domain/projection/need.rs`, que `domain/strategy/need.rs` só reexporta: a
conta mora uma vez só, a mesma dos objetivos):

- Média: o menor `x` com `I0 + renda que entra(x) ≥ meta` (`solve_capital`).
  A busca dobra até R$ 1 bilhão e depois faz bisseção no centavo. Ela vale
  para todo caminho, inclusive o balanceado, cuja mistura muda com o valor. No
  direcionado a um ativo, dá o `12 × falta ÷ y` de `capital_for_average`,
  arredondado para cima no centavo.
- Piso: a busca vale para todo mês. A fórmula fechada do piso
  (`capital_for_floor`, `x* = max_k (M − I[k]) ÷ q[k]`) é a mesma que o
  `capital_for_income` dos objetivos usa com o calendário da carteira. Os meses em que a estratégia não paga nada
  e a carteira não chega à meta são `uncovered_months`, e aí não há capital.
  Os meses que decidem o capital são `binding_months`.
- Patrimônio: o que falta. É o mesmo capital em todos os caminhos, porque o
  dinheiro entra inteiro.
- Valor numa classe: o menor aporte cuja divisão leva a classe à meta. Um
  direcionado que não passa por essa classe não serve ao objetivo
  (`not_this_objective`).

**Prazo e aporte para um prazo.** A simulação de sempre (`goal.rs`) roda com o
rendimento do caminho (`y` no capital, ou num aporte de prova). No piso, a
renda tem dois calendários: o da carteira de hoje e o do dinheiro novo pela
estratégia (`domain/strategy/timeline.rs`). O aporte para um prazo é a busca
de `projection/need.rs` (`least_contribution`, o menor centavo que chega até o
prazo), a mesma de `GET /objectives/{id}/need`; no piso,
`required_floor_contribution` a roda sobre os dois calendários. O prazo é o da
consulta ("só para ver") ou, sem ele, o guardado no objetivo (`target_date`).

**Valor e Tempo** (`headline`, decisão do dono, 2026-12-09). Cada caminho traz
o par já escolhido pela base do objetivo: o capital à vista que falta neste
caminho (no patrimônio, o mesmo em todos), o prazo do cenário base com o aporte
da premissa (nas duas leituras, com a faixa do otimista ao pessimista), o
aporte somado até lá (`aporte × meses`), o aporte por mês até o prazo, quando
há prazo, e, na renda, **quando o recebido chega neste caminho**. Essa última
data sai de `received_reaches_along` (`domain/projection/progress.rs`): a
janela parte dos 12 meses fechados recebidos de verdade e cada mês novo entra
com o que a simulação do caminho paga nele (a renda média do mês; no piso, com
os dois calendários), em reais de hoje. Ela generaliza o `received_reaches` do
objetivo, que é o caso dos ativos de hoje, sem aporte. O recebido chega depois
da previsão, porque a janela precisa se encher da renda nova; a tela diz as
duas datas com nome. `headline_of` fica separado de `Context::entry`
(`http/strategy/board.rs`).

**No tempo e "e se".** Cada caminho que rende traz a curva do cenário base
(`curve`), mês a mês, na mesma grade em todos: a medida do objetivo com o
aporte das premissas e o rendimento do caminho, em reais de hoje e da época.
O "e se" (`sensitivity`) é a tabela do `/need` no cenário base: na renda, o
capital, o aporte para o prazo e o prazo com o dinheiro novo rendendo 4, 6, 8,
10 e 12% ao ano, mais uma linha por caminho com os números dele; no valor e na
classe, a rentabilidade real de 0 a 8% e a premissa.

**Meta já coberta pela previsão.** Com a capacidade na meta, todo caminho de
renda tem capital 0 com o motivo `already_there`, o prazo `reached` nas duas
leituras e a curva desde o mês de hoje, mesmo rendendo pouco: quem já está na
meta não precisa render para estar lá. O caminho só com quem não paga provento
(renda fixa sem cupom, cripto) não é caminho de renda e continua `no_yield`,
como com a meta descoberta (§ "Objetivo de renda: quem não paga fica fora dos
caminhos"). Não há faixa no mês a mês nem `goal_effect_path` (x = 0); o quadro
mostra o efeito de um aporte (`goal_effect_once`). O "e se" fica sem capital em
toda taxa.

**O mesmo valor em cada caminho.** `POST /plans/paths` devolve, numa chamada,
o plano de cada caminho para o mesmo valor, com o efeito na meta da carteira e
na renda: o balanceado, um direcionado por classe, a cesta pelos seus
critérios e o sob medida. É o painel do Aportar que compara os caminhos sem
trocar o seletor. A cesta vem com as classes do seletor ou, sem elas, com as
que servem à cesta e têm meta ou valor, pela meta, e entra antes do sob medida,
como no quadro de Estratégias. Nela só os membros da carteira recebem.
Tocar na linha escolhe a cesta no seletor.

## A distância da meta da carteira

`D = ½ Σ |fatia − meta|` em pontos percentuais (`distance.rs`). O veredito é
`closer`, `farther` ou `unchanged`. `unchanged` vale para variações abaixo de
0,05 p.p.

O "não muda" diz o lado e o tamanho (2026-12-04): "não muda: 5,00 → 4,98 p.p.
(aproxima 0,02 p.p.)". Um aporte pequeno numa carteira grande mexe pouco, mas
mexe; sem o lado, o cartão dizia "cada real afasta" e o veredito "não muda". Os
títulos contam esses caminhos à parte ("2 afastam menos de 0,05 p.p."), e a
virada no "não muda" diz "cada real aqui afasta, mas R$ 1.000,00 move a
distância menos de 0,05 p.p.". Vale no quadro, no efeito na meta, no "O mesmo
valor em cada caminho" do Aportar e no histórico.

- **Virada** (`turning_point`): no direcionado a uma classe abaixo da meta, até
  quanto o aporte ainda aproxima. Se a classe já está na meta ou acima,
  `moves_away_from_start`: o aporte afasta desde o primeiro real.
- **Aporte de volta à meta** (`back_to_target`): o menor aporte que, só
  comprando, leva todas as classes de volta à meta. Uma classe acima da meta
  com meta zero não volta sem vender (`needs_selling`).

## Exemplo fictício (o do teste `domain/strategy/tests.rs`)

Carteira de R$ 100.000, um ativo por classe:

- ações: R$ 40.000, meta 35%, rendimento de 5,5% (6,0% pelos 12 meses);
- FIIs: R$ 22.000, meta 25%, 9,6% (10,4%);
- internacionais: R$ 18.000, meta 20%, 2,1% (2,2%);
- renda fixa: R$ 20.000, meta 20%, sem renda.

A meta é de R$ 500 por mês, pela média. `I0 = 390,83` e `I0_12 = 423,67`.

| Caminho | Capital (cenário) | Capital (12 meses) | `D` no fim do caminho |
|---|---|---|---|
| Balanceado | 26.448,90 | 16.731,52 | 5,00 → 0,00 |
| Direcionado a FIIs | 13.645,84 | 8.807,70 | 5,00 → 6,56 |

No balanceado, o dinheiro novo rende 4,95% ao ano. No direcionado a FIIs, a
virada fica em R$ 4.000,00: até aí o aporte aproxima, e depois passa da meta.
No fim desse caminho, o aporte de volta à meta é R$ 28.937,50. Um aporte único
de R$ 1.500 leva `D` a 4,41 nos dois caminhos. A renda que ele soma é de
R$ 7,79 por mês no balanceado e de R$ 12,00 no direcionado. As duas bases
diferem mais de 10% (o capital pelos 12 meses fica uns 36% abaixo), e por isso
o título diz as duas (`bases_diverge`).

## A escolha

- `PUT /objectives/{id}/strategy` guarda a estratégia escolhida do objetivo
  (`objective_strategies`). O quadro marca `chosen`.
- O Aportar manda `strategy` em `POST /plans` (sem o campo, o plano de sempre,
  campo a campo) e em `POST /contributions`. No registro, o servidor lê a
  carteira de antes, soma o que foi de fato comprado e grava a distância e a
  medida do objetivo antes e depois. Nenhum número vem do cliente.
- Os aportes de antes desta versão ficam com `strategy: null` ("sem estratégia
  registrada").

## Demonstração: a meta prevista e ainda não recebida

`npm run dev:demo` com `?cenario=meta-atingida` (ex.:
`http://localhost:5180/?cenario=meta-atingida#/planejar/estrategias`) troca a
meta de renda pela carteira grande e FICTÍCIA de `reachedModel`
(`test/strategyFake.ts`): meta de R$ 7.000,00, previsão de R$ 7.600,00 pela
média de até 5 anos e R$ 6.750,00 pelos 12 meses, R$ 6.500,00 recebidos, um ETF
que nunca pagou (ACUM11), um que paga há menos de um ano (NOVO11), cripto e
renda fixa sem provento e um aporte de R$ 1.000,00 que mexe a distância menos
de 0,05 p.p. Objetivos e Renda mostram um degrau de renda já conquistado
(R$ 5.000,00) antes dele. Sem o parâmetro, a demonstração de sempre.


## Ganhar de um índice

"Minha carteira está ficando acima do CDI (ou do IPCA + 6%, do Ibovespa)?" É
um objetivo de **estado**, não de chegada: guarda o índice, a regra do alvo e
a janela principal, e o placar muda todo dia. O Prumo mede e mostra a conta;
não diz o que comprar para ganhar do índice, e o passado não garante o futuro
— todo número traz a base e a janela.

Regra pura em `backend/src/domain/benchmark.rs`, a carteira de verdade em
`backend/src/benchmark.rs`, API em `backend/src/http/benchmark_objectives.rs`
([`api.md`](api.md), "Ganhar de um índice"), tabela `benchmark_objectives`
(migração `0061`). As peças são as da tela Desempenho
([`desempenho.md`](desempenho.md#objetivo-de-índice-o-placar-e-a-carteira-sombra)).

### O objetivo

| Campo | Valores |
|---|---|
| `index_code` | `cdi`, `ipca`, `ibov`, `ifix`, `sp500_brl` |
| `rule` | `percent_of` (`value` % do CDI, só no CDI, de 0 a 500) ou `spread` (o índice mais `value` pontos ao ano, de −50 a 50; "ganhar do Ibovespa" é `spread` 0) |
| `main_window` | `12m`, `24m`, `36m`, `60m`, `since_start` (desde a primeira cota), `since_created` (desde a criação do objetivo) |

Como os outros objetivos, é de uma carteira ou de "Todas" (a soma das
carteiras, com a série de "Todas" da tela Desempenho).

### As contas

```text
alvo no período [base, fim]
  "% do CDI" (k = 1,10):   Π_d (1 + k·cdi_d) − 1     dia útil a dia útil, base <= d < fim
  "índice + s ao ano":     (1 + R_índice)·(1 + s)^(dias/365) − 1
placar
  excesso         e = (1 + R_carteira) ÷ (1 + R_alvo) − 1
  ao ano          (1 + e)^(365/dias) − 1            só em janela de mais de 365 dias
  "% do CDI"      R_carteira ÷ R_CDI                só no CDI, com os dois positivos
  veredito        acima, empate (|e| < 0,005 p.p.) ou abaixo
carteira-sombra   S_0 = patrimônio na base; S_t = S_{t−1}·(1 + alvo do dia) + (fluxo − proventos)
  diferença       patrimônio no fim − S_fim
retorno para empatar nos próximos 12 meses (só CDI e IPCA + s)
  x = (1 + R_alvo até hoje)·(1 + alvo_12m) ÷ (1 + R_carteira até hoje) − 1
conta de empate por composição (renda fixa × o resto)
  r_resto = (alvo_12m − w_f·r_f) ÷ (1 − w_f)
  w_f = fatia da classe Renda Fixa hoje; r_f = premissa (padrão 100% do CDI do Focus; a pessoa troca)
  o resto = tudo que não é a classe Renda Fixa, Treasuries (Renda Fixa Internacional) incluídos
```

- **A base da carteira** é a cota do Desempenho (TWR): bruta de IR sobre
  ganho não realizado e líquida do IR retido nos proventos. O CDI é bruto. A
  tela diz isso e mostra ao lado o "CDI líquido de 15%" como leitura, sem
  trocar o alvo.
- **A janela** de `12m`…`60m` começa `n` meses antes de hoje, com a base na
  última cota em ou antes desse dia (a regra do cartão do Desempenho). Carteira
  mais nova que a janela não tem placar nela (`state: "short"`): a resposta não
  estica a janela nem inventa um começo.
- **Índice sem dado** no começo da janela (a primeira data guardada mais de 7
  dias depois da base) ou sem dado nenhum: `state: "no_index"`, sem placar.
- **O IPCA sai um mês depois** (o de novembro, por volta de 10 de dezembro).
  Com ele, as janelas terminam no último dia do último mês publicado, **dos dois
  lados**: a carteira, o índice, o alvo, a sombra e o retorno para empatar param
  na mesma data (`cut_to_index: true`), e a janela de 12 meses são os 12 meses
  até lá. Comparar a carteira até hoje com o IPCA até o mês passado deixaria o
  alvo menor do que é, sempre a favor da carteira. O Prumo não completa o mês
  que falta com o Focus.
- **O alvo dos próximos 12 meses** vem do caminho do Focus (`Outlook::path`,
  [`projecao.md`](projecao.md#o-caminho-de-juro-e-inflação-ratesrs)): no
  `percent_of`, `Π_m (1 + k·((1 + cdi_m)^(1/252) − 1))^21 − 1`; no IPCA + s,
  `ipca_factor(12)·(1 + s) − 1`. Ibovespa, IFIX e S&P 500 não têm caminho: sem
  retorno para empatar nem conta de empate (`reason: "no_forward_path"`).
- **A conta de empate** separa só a classe Renda Fixa (`w_f`), que rende a
  premissa `r_f` (o CDI, ou a taxa que a pessoa informa). Treasuries e
  qualquer outra classe ficam no "resto que precisa render x%", porque `r_f`
  em CDI não serve para um título em dólar; a tela escreve isso.
- **Um aporte não muda o placar** (a cota não mexe com aporte). Muda a fatia
  em renda fixa e, com ela, a conta de empate: é o que o Aportar mostra
  (`benchmark_effects` do `POST /plans`).

### Frequência histórica

Um fato sobre índices, não sobre ativos: em janelas móveis de 12, 36 e 60
meses, mês a mês desde 2011 (o histórico fundo, [`desempenho.md`](desempenho.md#fontes)),
em quantas cada um dos outros quatro índices ficou acima do alvo, e o mínimo,
a mediana e o máximo do excesso ao ano. As marcas são o acumulado no último dia
de cada mês (`month_marks`); a linha diz desde quando há dado dos dois lados.
Só na folha (`GET /benchmark-objectives/{id}`), não na lista.

### A conquista

O objetivo de índice não tem "atingido para sempre", mas vira **Conquista**
como os outros: no **primeiro fim de mês fechado** em que a janela principal,
terminando nesse dia, tem placar, tem pelo menos 365 dias e fica **acima** do
alvo (empate não conta), com a foto da carteira daquele dia fechada e o índice
já publicado até lá (o IPCA do mês, um dado do CDI, do Ibovespa, do IFIX ou do
S&P 500 nesse dia ou depois).

**Decisão de 2026-12-06 (regra dos meses fechados).** É a mesma regra que o
dono deu para a renda em 2026-12-04 (conta pelos 12 meses fechados), aplicada
ao índice: o placar do dia continua na tela como leitura, com a data, mas só o
fechamento do mês grava. Assim a conquista nunca nasce da foto parcial do
pregão (a carteira já com o movimento de hoje, o Ibovespa só com o fechamento
de ontem), nem de um IPCA que ainda não saiu, nem de um dia isolado acima.

- **Quem grava**: só a tarefa diária (`benchmark::record_achieved`, depois dos
  índices), olhando o último fim de mês fechado. A leitura da tela (lista,
  folha, criar, trocar) não grava nada. O `update` tem `where achieved_at is
  null` e o alvo apurado igual ao do objetivo: duas réplicas nunca gravam duas
  datas, e uma troca no meio da apuração não herda a conquista do alvo antigo.
- **O que guarda**: o alvo daquele dia (índice, regra, valor e janela), a
  janela (base e fim) e os dois números (`achieved_*`). O cartão escreve o alvo
  guardado e mostra o placar de hoje ao lado, que continua mudando.
- **Trocar o alvo apaga a conquista** (índice, regra, valor ou janela): o que o
  objetivo mede mudou, a mesma regra da fase 1 para o valor e o modo da renda
  ([`projecao.md`](projecao.md)). O objetivo volta a "em andamento" e a tarefa
  diária apura o alvo novo. Salvar o mesmo alvo não mexe na conquista. Quem
  quer guardar a conquista e buscar outro alvo cria outro objetivo (o degrau
  seguinte).

### Exemplo fictício (os testes `domain/benchmark/tests.rs`)

- Carteira 11,20% e CDI 13,65% em 12 meses: excesso `1,1120 ÷ 1,1365 − 1 =
  −2,16%`, 82,05% do CDI, abaixo (`excess_is_geometric`).
- R$ 100.000 mais R$ 2.000 por mês: a 13,65% ao ano a sombra chega a
  R$ 139.116,82; a 11,20%, a carteira chega a R$ 136.408,39 — R$ 2.708,43 a
  menos do que se cada aporte tivesse rendido o CDI (`shadow_portfolio`).
- Para empatar em 12 meses com o CDI do Focus de 12,6%:
  `1,1365 × 1,126 ÷ 1,1120 − 1 = 15,08%` (`catch_up_return`).
- CDI + 2 com o Focus em 12,6%: alvo de 14,852%. Com 40% em renda fixa a
  12,6%, o resto precisa de 16,35% (`break_even_by_composition`).
- 110% do CDI com o CDI a 12,6%: 13,94% nos 12 meses, pelo caminho mensal e
  pelos 252 dias úteis (`percent_of_cdi_compounds_daily`).

As propriedades (proptest): uma carteira que rende exatamente o alvo empata e
a sombra é o patrimônio dela; a sombra é linear nos fluxos; trocar carteira e
alvo troca o sinal do excesso; com a renda fixa rendendo o alvo, o resto
precisa do alvo; mais renda fixa abaixo do alvo pede mais do resto.
