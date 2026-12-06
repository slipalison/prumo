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

A cesta pelos seus critérios (`basket`) chega na fase 2. O banco já aceita o
tipo, e a API responde `422 strategy_unavailable`.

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

## O rendimento do cenário: a média de até 5 anos

O rendimento de um ativo é a média do que uma cota pagou em até 5 janelas de
365 dias, com o líquido de hoje. Os 12 meses aparecem sempre ao lado
(`domain/strategy/yields.rs`):

```text
janela k (k = 0 … 4) = (hoje − 365·(k+1), hoje − 365·k]      pela data ex
a_k = o recorrente BRUTO por cota de hoje na janela k
ā   = (a_0 + … + a_{n−1}) ÷ n        n janelas inteiras seguidas
f   = o fator líquido de hoje        (JCP 17,5% retido; EUA 30%; FII isento)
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
  R$ 50.000 por mês da mesma empresa (Lei 15.270/2025) não é descontado por
  ativo: a marca `tax_not_deducted` aparece quando o mês passaria do gatilho.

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

As marcas `price_drop`, `payout_above_earnings` e `yield_above_peers` ficam para
a fase 2, porque dependem da régua do universo.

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

**No tempo e "e se".** Cada caminho que rende traz a curva do cenário base
(`curve`), mês a mês, na mesma grade em todos: a medida do objetivo com o
aporte das premissas e o rendimento do caminho, em reais de hoje e da época.
O "e se" (`sensitivity`) é a tabela do `/need` no cenário base: na renda, o
capital, o aporte para o prazo e o prazo com o dinheiro novo rendendo 4, 6, 8,
10 e 12% ao ano, mais uma linha por caminho com os números dele; no valor e na
classe, a rentabilidade real de 0 a 8% e a premissa.

**Meta já coberta pela previsão.** Com a capacidade na meta, todo caminho tem
capital 0 com o motivo `already_there`, o prazo `reached` nas duas leituras e
a curva desde o mês de hoje, inclusive no caminho que não rende (renda fixa sem
cupom, cripto): quem já está na meta não precisa render para estar lá. Não há
faixa no mês a mês nem `goal_effect_path` (x = 0); o quadro mostra o efeito de
um aporte (`goal_effect_once`). O "e se" fica sem capital em toda taxa.

**O mesmo valor em cada caminho.** `POST /plans/paths` devolve, numa chamada,
o plano de cada caminho (o balanceado, um direcionado por classe e o sob
medida) para o mesmo valor, com o efeito na meta da carteira e na renda. É o
painel do Aportar que compara os caminhos sem trocar o seletor.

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
