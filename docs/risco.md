# Risco: volatilidade, queda máxima, correlação, diversificação e risco × retorno

O Risco são três páginas da área Desempenho, com a mesma janela: **Risco**
(`#/desempenho/risco`: "sua carteira oscila mais que o Ibovespa?", com a
volatilidade, a maior queda e as duas linhas no tempo), **Risco: o que anda
junto** (`#/desempenho/risco-anda-junto`: a correlação média, os pares e a
matriz) e **Risco: de onde vem** (`#/desempenho/risco-de-onde-vem`: a parte de
cada ativo no risco, o risco × retorno e a tabela por ativo). Cada painel traz
o "como ler" dele (o que mede, a escala e o que o número da pessoa quer dizer:
[`design.md`](design.md), "Como ler"). É **retrato do passado** na janela escolhida: não é
previsão, não diz o que comprar nem vender, e não classifica ativo nenhum como
melhor ou pior. O destaque dos pares que mais andam juntos é neutro: diz o
número, não o que fazer com ele.

**A volatilidade num dia, para a leitura da tela.** A volatilidade anualizada
é o desvio-padrão diário × √252; dividir por √252 devolve o desvio-padrão de um
pregão. É o que a tela escreve em "O seu número": 8,4% ao ano são cerca de
0,53% num pregão comum (R$ 0,53 de cada R$ 100). É o tamanho típico do
movimento de um dia, para cima ou para baixo, não um limite: há dias maiores.

Contrato em [`api.md`](api.md) (`GET /api/v1/risk`), desenho em
[`design.md`](design.md) (Desempenho › Risco). Código: `domain/risk.rs` (regra
pura), `risk.rs` (o que lê do banco), `http/risk.rs`, `features/risk/`.

## As séries

Tudo parte de uma série de **nível** por data; o retorno de um pregão é o nível
dele sobre o do pregão anterior, menos 1.

| Série | De onde vem | Nível |
|---|---|---|
| Carteira | `portfolio_snapshots`, a cota do método de cotas ([`desempenho.md`](desempenho.md)) | valor da cota: o aporte não mexe nela, o provento recebido entra como retorno |
| Ibovespa | `index_history` (`ibov`, Yahoo `^BVSP`) | pontos |
| Ativo | `price_history` (fechamento **real** do dia) + `price_splits` + `dividend_history` + câmbio | índice de retorno total em reais (abaixo) |

**O ativo, passo a passo** (as mesmas contas do comparador,
`domain::compare::adjust_for_splits` e `total_return_levels`):

1. **Pé de hoje.** `price_history` guarda o que se pagava no dia; num
   desdobramento de 1 para 2 o fechamento cai à metade, o que seria −50% num
   pregão. Cada fechamento é dividido pelo produto dos fatores dos
   desdobramentos e bonificações **depois** dele (`price_splits`, migração
   0030, os eventos que o Yahoo informa).
2. **Proventos dentro.** O índice começa no primeiro fechamento e anda
   `(A_t + D_t) / A_{t−1}`, com `D_t` a soma dos proventos por cota com data ex
   depois do fechamento anterior e até `t` (`dividend_history`, do Yahoo: bruto,
   no mesmo pé do preço ajustado). É o que rende quem compra a cota e guarda o
   provento: sem isso, um FII que distribui 10% ao ano e fica com a cota parada
   apareceria com retorno zero, e a data ex de cada mês, como uma queda.
3. **Em reais.** Ativo dos EUA e cripto: o nível em dólar vezes o câmbio
   `USDBRL=X` do mesmo dia. A volatilidade e a correlação são as de quem tem o
   ativo em reais (o câmbio entra).

**Títulos do Tesouro.** O preço do Tesouro (CSV do Tesouro Transparente) do
título sem cupom (Selic, Prefixado, IPCA+) entra como qualquer ativo. O que
paga no caminho — juros semestrais (Prefixado e IPCA+ com juros, IGPM+) e a
renda mensal do Renda+ e do Educa+ — fica **fora das contas por ativo**: a
tabela traz o preço que cai a cada pagamento, sem o pagamento, e a queda
pareceria perda (`domain::risk::pays_before_maturity`). Na cota da carteira o
pagamento entra como provento, se estiver lançado.

**Sem série de preço** (renda fixa por valor, preço manual): aparece na tabela
com o peso e o motivo, sem número.

## Fechamento ruim da fonte

A fonte às vezes erra um fechamento: o caso que apareceu foi um FII com o
preço dividido por 100 em dois pregões (de ~110 para ~1,07 e de volta a ~110),
sem desdobramento nenhum. Uma volatilidade de 10.000% ao ano não é retrato de
nada. A regra (`domain::price_check`), que vale para **todo** preço que entra em
`price_history` (desempenho, risco, comparador):

- um trecho de **1 a 5 pregões** cujo fechamento fica a **2× ou mais** (ou à
  **metade ou menos**) do último fechamento bom de antes dele;
- e cujo pregão seguinte **volta a até 20%** desse fechamento de antes;
- **sem** desdobramento, bonificação ou grupamento (`price_splits`) entre o
  fechamento bom de antes e o da volta

é erro da fonte e não fica. Desdobramento de verdade não volta (passa, com ou
sem evento guardado); queda forte de verdade também não volta e, além disso,
quedas de 20% a 40% num pregão nem chegam ao salto de 2×. Seis pregões ou mais
longe do nível de antes deixam de ser "trecho curto": é o preço.

Onde age:

- **Na entrada** (`Store::insert_prices`, o ponto comum de gravação): cada lote
  é conferido junto com o que já está guardado em volta (20 dias corridos de
  cada lado). O fechamento ruim que chega não entra; o guardado que a chegada
  revela ruim (a volta chegou agora) sai, e a série de quem tem o ativo é
  marcada para refazer desde ele. Trecho no fim da série, que ainda não voltou,
  entra: só a volta prova o erro, e ele sai quando ela chegar.
- **No cache inteiro** (`Store::clean_bad_closes`): ao subir o processo (com o
  advisory lock) e na tarefa diária, cada símbolo de `price_history` é
  conferido de ponta a ponta. É idempotente; o que saiu é logado
  (`fechamentos ruins guardados apagados`) e a série de quem tinha o ativo
  nesses dias é refeita. `price_history` é cache da fonte: apagar é seguro.
- Os desdobramentos do pedido são gravados **antes** dos preços (na sincronia e
  no comparador), para o filtro não confundir um evento com erro.

## O pregão aberto e a revisão da fonte

Toda gravação do que a fonte acabou de dizer passa por `Store::record_prices`
(sincronia diária, reconstrução, busca do comparador e o preço do dia do
Tesouro):

- **Só fechamento entra** (`domain::price_check::settled`): dia passado (em
  Brasília), sim; o dia de hoje, só depois das **19h** para ativo de bolsa (B3 e
  EUA fecham às 17h ou 18h de Brasília, mais o leilão de fechamento e o atraso
  da fonte); câmbio (`…=X`) e cripto (`…-USD`) nunca no dia corrente (o dia só
  fecha à meia-noite); o preço do Tesouro de hoje, sim (publicado uma vez por
  dia, definitivo). Antes disso, a sincronia que rodasse às 17h (deploy,
  reconstrução, comparador) gravava o preço do meio do pregão como fechamento,
  e o `on conflict do nothing` o deixava lá para sempre. O Ibovespa segue a
  mesma regra antes do `upsert` de `index_history`.
- **Os últimos dias são revistos**: a tarefa diária pede de novo, para cada
  símbolo, os últimos **7 dias** (uns 5 pregões; a reconstrução, que roda a
  qualquer hora, só pede o que falta). O fechamento já guardado nesses dias que
  a fonte mudou é corrigido, e a série de quem tem o ativo é marcada para
  refazer desde a data corrigida. Antes disso, o guardado não muda: o cache
  guarda o preço como era. Os índices diários também são pedidos de novo nos
  últimos dias (o `upsert` corrige).
- **O volume financeiro vai junto** (`traded_value`, migração 0037; a liquidez
  dos FIIs em [`fundamentos.md`](fundamentos.md#fii-completo-liquidez-crescimento-e-rendimento)):
  o mesmo pedido traz o volume de cada pregão, que só entra com o fechamento
  daquele pregão (nunca o do pregão aberto nem o do fechamento ruim), preenche o
  que está nulo e, nos últimos 7 dias, corrige o que a fonte mudou. Não mexe na
  série de ninguém.

As duas coisas juntas: a primeira impede o erro; a segunda conserta o que a
fonte revisar depois (e o que tenha entrado antes desta regra).

## Pregões e alinhamento

As datas de pregão são as datas do Ibovespa mais as de qualquer fechamento de
ativo da B3 guardado (as duas fontes só têm dia de pregão; juntas, a falha de
uma não abre buraco), só de segunda a sexta e **nunca depois de hoje no fuso de
Brasília** (perto da meia-noite UTC o UTC já é o dia seguinte; não é a régua).
Sem nenhuma das duas (carteira só de exterior e cripto, e o índice fora do ar),
valem os dias úteis de segunda a sexta. A janela termina no **último fechamento
guardado**: antes da tarefa do fim do dia, é o de ontem.

Cada série é posta nessas datas pelo **último valor em ou antes** de cada uma,
desde que de no máximo **10 dias corridos** antes (`MAX_STALE_DAYS`): o feriado
americano em dia de pregão aqui repete o fechamento de lá (retorno zero naquele
dia, e o movimento entra no dia seguinte); a cripto, que negocia no fim de
semana, entra na segunda com o movimento do sábado e do domingo. Depois de 10
dias sem fechamento a série para (ativo deslistado não vira uma reta de retorno
zero) e volta quando volta o preço; retorno só existe entre dois pregões
seguidos com valor.

## A janela

`6m`, `12m` (padrão), `24m`, `36m` e `60m`. O **fechamento de base** é o último
pregão em ou antes da mesma data, N meses atrás; os retornos vão dele até o
último pregão guardado. Uma série que começa depois da base (ativo lançado há
pouco, carteira mais nova que a janela) usa o que tem e vem com
`full_window: false` e a data em que começa.

## Fórmulas

Com `r_t` os retornos diários da janela, `n` quantos são:

- **Volatilidade anualizada** = desvio-padrão amostral dos `r_t` (divisor
  `n − 1`) × √252. 252 é a convenção de pregões por ano (a B3 tem de 246 a
  252). Retornos simples, não logarítmicos.
- **Retorno no período** = último nível ÷ nível de base − 1 (acumulado, sem
  anualizar: em 6 meses é o de 6 meses). Na carteira, pelo mesmo método de
  cotas da tela de Desempenho, medido do fechamento de base (um pregão).
- **Queda máxima** = o menor `nível / pico anterior − 1` na janela, com o
  **pico** (de onde a queda começou), o **fundo** (o ponto mais baixo) e a
  **recuperação** (o primeiro dia depois do fundo em que o nível voltou ao do
  pico) ou "ainda não recuperou". Série que só subiu: "sem queda".
- **Correlação** (de Pearson) de dois ativos = `cov(r_a, r_b) / (σ_a σ_b)`,
  só nos pregões em que **os dois** têm retorno, de −1 (um sobe quando o outro
  cai) a 1 (sobem e caem juntos). Cada par usa todas as datas que tem em comum
  (correlação "par a par").
- **Os pares que mais andam juntos**: os 5 maiores valores fora da diagonal,
  do maior para o menor.
- **Carteira de hoje na janela** (`model`): `R_t = Σ wᵢ rᵢ,t`, com `wᵢ` o peso
  de hoje de cada ativo na carteira inteira, em cada pregão em que **todos** os
  ativos da conta têm retorno; `σ_p` é a volatilidade anualizada de `R`. O que
  não está na conta (renda fixa por valor, ativo sem série) entra como se não
  oscilasse: o peso dele dilui `σ_p`.
- **Parte do risco** de cada ativo (decomposição de Euler):
  `wᵢ · cov(rᵢ, R) / var(R)`. As partes somam 100%; uma parte negativa quer
  dizer que o ativo andou contra o resto na janela e tirou oscilação. É ela
  que ordena a tabela por ativo da tela (a outra ordem é o peso) e escolhe os
  cinco destaques (o nome na visão "Destaques" do risco × retorno e as barras de
  "maiores partes do risco").

**Quem entra em quê:**

| | Volatilidade, retorno, queda | Correlação | Parte do risco |
|---|---|---|---|
| Ativo com ≥ 20 retornos na janela | sim | só com ≥ 60 | só com ≥ 60 **e** cobrindo a janela inteira |
| Ativo com < 20 retornos ("histórico curto") | não | não | não |
| Título que paga no caminho, ativo sem série | não | não | não (conta como risco zero) |

`MIN_RETURNS = 20`: com menos, o desvio-padrão erra demais (≈ 16% para mais ou
para menos com 20 pontos). `MIN_COMMON_RETURNS = 60` (uns 3 meses de pregões):
com 60 pontos, dois ativos sem relação nenhuma ainda mostram correlação de até
±0,13 por acaso; com menos, o número diria pouco. A matriz não mostra o par com
menos de 60 pregões em comum (`—`).

### As curvas no tempo: queda desde o pico e volatilidade móvel

As duas curvas vêm no mesmo `GET /risk` (`drawdown_series` e
`rolling_volatility`), da **mesma série alinhada** e **pelas mesmas funções**
dos números do topo da tela, para a ponta de cada linha bater sempre com eles:

- **Queda desde o pico** (`domain::risk::drawdown_series`): em cada pregão com
  nível, `nível / maior nível visto até ali − 1`, com o maior nível contado
  desde o fechamento de base. É a conta de `max_drawdown` data a data, então o
  **menor valor da série é a queda máxima** do topo (o teste de integração
  confere: `portfolio.drawdown.depth_percent` e `benchmark.drawdown.depth_percent`
  são o mínimo de cada coluna, e o Ibovespa bate com a conta feita à mão). A
  série da carteira só existe com retornos bastantes (`MIN_RETURNS`), como a
  queda máxima; o pico, o fundo e a volta que a tela marca são os do
  `drawdown` da faixa, não uma segunda conta.
- **Volatilidade móvel** (`domain::risk::rolling_volatility`): o mesmo
  `annualized_volatility` (desvio-padrão amostral × √252) dos **63 retornos** que
  terminam em cada pregão (`ROLLING_DAYS`, uns três meses). Dentro da janela, o
  primeiro ponto é o 63º pregão depois da base; a carteira mais nova que a
  janela só tem ponto a partir de 63 retornos dela. Retorno que falta dentro
  da janela móvel (uma série que parou por dias) é pulado, com o mínimo de 60 dos
  63 (`MIN_ROLLING_RETURNS`); abaixo disso o ponto é `null`, e o do Ibovespa que
  falta num pregão não quebra a conta (o último fechamento vale por até 10 dias,
  como em toda a tela). **A ponta é a volatilidade dos últimos 63 pregões; o
  número do topo é a da janela inteira.** São a mesma conta em janelas
  diferentes: coincidem só quando a janela tem 63 retornos (o teste
  `rolling_volatility_ends_where_the_top_number_does` prova isso). A tela diz
  "dos últimos 63 pregões" no subtítulo e no ⓘ para ninguém estranhar a
  diferença.
- Cada ponto da curva da carteira e do Ibovespa fica `null` onde a série não
  existe; a lista só traz as datas em que ao menos um dos lados existe (vazia
  sem série nenhuma). Janela de 5 anos: ~1.250 pontos por curva, uns 50 kB.

### Diversificação: a correlação média por janela

`GET /risk/diversification` devolve, para cada uma das cinco janelas, a
**média simples** dos pares da matriz de correlação (fora da diagonal, só os
pares com `MIN_COMMON_RETURNS` pregões em comum) e os 5 pares de **menor**
correlação (`lowest_pairs`, `domain::risk::average_correlation` e
`lowest_pairs`). A média ponderada pelo peso não existe aqui: a simples é a
medida honesta e fácil de explicar.

**Por que uma consulta no servidor e não cinco chamadas ao `/risk`.** Cada
`/risk` lê do banco o histórico de todos os ativos (a carteira, os fechamentos,
os desdobramentos e os proventos); cinco chamadas leriam cinco vezes o mesmo
dado, e a tela ficaria com cinco estados de carregamento e de erro. A consulta
lê **uma vez**, com a folga da janela mais longa, e a conta de cada janela
(`risk::report_all_windows`) recorta as séries a partir da folga da própria
janela, de modo que o resultado é o de `/risk?window=` daquela janela (o teste
de integração confere a média e o par de menor valor de cada uma contra a
matriz do `/risk`). Nada é buscado na hora.

Limite: cada janela conta os ativos que **já tinham** pregões bastantes nela;
a janela de 5 anos pode ter menos ativos que a de 6 meses. Por isso cada linha
da tela diz quantos ativos e pares entraram. Um ativo novo entra na média das
janelas curtas antes de entrar na das longas.

### Conferência à mão (dado fictício)

Dois ativos sem relação entre si (correlação 0), os dois com volatilidade de
16% ao ano, pesos de 30% e 10%; o resto da carteira (60%) é renda fixa por
valor.

- `σ_p = √(0,3² · 16%² + 0,1² · 16%²) = √0,10 · 16% ≈ 5,06%` ao ano.
- Parte do primeiro: `0,3² · 16%² / (0,10 · 16%²) = 90%`; do segundo, 10%.

O teste `risk_shares_by_hand` (`domain/risk.rs`) faz essa conta com retornos de
±1% ao dia; `risk_route_end_to_end` (`tests/risk.rs`) refaz a volatilidade, o
retorno e a queda do Ibovespa, de um ativo que desdobra, de um FII que paga
provento e de um ativo em dólar, à mão, sobre séries gravadas no banco.

## O histórico precisa existir: a sincronia

O risco não busca nada na hora da tela. Quem enche o banco é a sincronia de
preços do Desempenho (`performance.rs`), em segundo plano, com o advisory lock
de sempre:

- **5 anos de preço** para todo ativo com livro: o histórico começa no
  lançamento mais antigo **ou** em `domain::risk::history_start` (a janela de
  60 meses mais 10 dias de folga para a base), o que vier antes — antes, ele
  começava só no primeiro lançamento, e um ativo comprado há dois meses não
  tinha como ter volatilidade de 12 meses. O câmbio da moeda do ativo vem
  junto. O título do Tesouro que paga no caminho fica com o histórico desde o
  primeiro lançamento (não entra no risco).
- **O Ibovespa** também desde `history_start` (os outros índices continuam
  desde a primeira foto).
- **Os desdobramentos** vêm no mesmo pedido do Yahoo (`events=split`, até
  hoje) e vão para `price_splits`, com a conferência em `price_split_checks`
  (as tabelas do comparador, migração 0030). Símbolo guardado antes disso, sem
  conferência desde o começo do histórico, é pedido de novo uma vez, de ponta a
  ponta; o fechamento que já estava guardado não muda (`on conflict do
  nothing`) e, por isso, não suja a série de ninguém (`insert_prices` devolve só
  as datas que entraram de fato).
- **Logo depois do deploy**: a migração 0032 marca como "suja" (desde a última
  foto) a série de quem já tem uma; a reconstrução em segundo plano, que olha as
  marcas a cada 10 s, roda a sincronia na hora, sem esperar a tarefa das 19h. O
  preço antigo que chega marca, como sempre, a série de quem tem o ativo, que é
  refeita uma vez.

Custo: um pedido ao Yahoo por símbolo para trás (uns 1.250 fechamentos, ~60 kB)
uma vez só; depois, o pedido diário de sempre. A tabela do Tesouro (~15 MB, em
fluxo) é baixada uma vez para os títulos sem cupom que faltam.

## Várias carteiras

Numa carteira, o risco é o dela. Em "Todas", a curva da carteira é a cota de
"Todas" (a soma das carteiras, [desempenho.md](desempenho.md#várias-carteiras-a-série-de-todas),
só com fotos gravadas) e os pesos, a correlação e o risco por ativo saem da
união das posições: o mesmo papel em duas carteiras é uma posição só, com os
pesos somados (a correlação de um papel com ele mesmo não diz nada). A série
"refazendo" (`rebuilding_since`) é a marca mais antiga entre as carteiras.

## Limites

- **Fonte única** (Yahoo) para preço, desdobramento e provento por cota: dado
  pode faltar, atrasar ou ser corrigido depois; o cache guarda como estava no
  pedido.
- **Provento do ativo × provento da carteira.** No índice do ativo o provento é
  o bruto do Yahoo, na data ex (JCP bruto incluído); na cota da carteira, é o
  líquido recebido, na data de pagamento. A diferença é pequena na volatilidade
  e aparece um pouco no retorno.
- **Mercados que fecham em horários diferentes** (B3 e EUA, cripto 24 h): a
  correlação entre eles sai um pouco menor do que a real, porque o mesmo
  movimento cai em pregões diferentes.
- **√252 supõe retornos independentes** de um dia para o outro; é a convenção,
  não uma lei.
- **Matriz par a par × conta da carteira de hoje.** A matriz usa, para cada
  par, todas as datas que os dois têm; a conta da carteira de hoje usa só as
  datas em que todos têm. Com históricos iguais (o normal, depois da sincronia
  de 5 anos) dá no mesmo; com um ativo novo, o número da matriz pode diferir um
  pouco do implícito na parte do risco.
- **Pesos de hoje** na parte do risco: a pergunta é "de onde vem a oscilação da
  carteira como ela está agora", não a da carteira que existiu na janela (essa
  é a volatilidade pelas cotas, no topo da tela).
