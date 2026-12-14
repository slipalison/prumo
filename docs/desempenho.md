# Desempenho: patrimônio no tempo e rentabilidade contra os índices

A tela Desempenho responde "estou ganhando do CDI?". Este documento diz como o
número é calculado, de onde vêm as séries e o que ele ainda não sabe.

A regra pura está em `backend/src/domain/performance.rs` (a cota, os índices,
os períodos, os meses), `backend/src/domain/retro.rs` (o dia refeito a partir
do livro), `backend/src/domain/net_worth.rs` (patrimônio × aportado),
`backend/src/domain/class_returns.rs` (por classe),
`backend/src/domain/attribution.rs` (de onde veio o retorno) e
`backend/src/domain/monthly_stats.rs` (melhor e pior mês, contagens); a tarefa
diária, a reconstrução e a leitura, em `backend/src/performance.rs`,
`backend/src/performance/classes.rs` e `backend/src/performance/attribution.rs`; as fontes, em `backend/src/history/` e
`backend/src/treasury/history.rs`.

## Método de cotas (TWR)

A carteira é tratada como um fundo de uma pessoa só:

1. No primeiro dia da série, a cota vale **1** e a carteira tem
   `patrimônio / 1` cotas.
2. A cada dia seguinte, com `P` o patrimônio no fechamento, `F` o fluxo, `R`
   os proventos e `C` o **custo da compra** (o valor no fechamento do que se
   comprou no dia menos o que se pagou, com as taxas: negativo quando pagou
   acima do fechamento, positivo abaixo; zero sem compra):
   - `cota_hoje = (P − F + R − C) / cotas_ontem × P / (P − C)`;
   - `cotas_hoje = P / cota_hoje`.
   Sem custo de compra é `(P − F + R) / cotas_ontem`.
3. A rentabilidade de um período é `cota_fim / cota_base − 1`, com a base no
   último fechamento em ou antes do começo do período.

O dia é o de um fundo que emite cotas pelo valor do fechamento:

- **o preço anda sobre as cotas que já existiam**: a primeira parte,
  `(P − F + R − C) / cotas_ontem`, é o patrimônio de antes dos negócios, com
  o que entrou valendo o fechamento;
- **o aporte compra cotas por esse valor**: por isso aportar não muda a
  rentabilidade — só o preço e os proventos mudam;
- **o custo da compra é de todo o dinheiro que ficou na carteira** depois dela
  — o de antes e o que chegou: `× P / (P − C)`. Pagar 1% acima do fechamento
  custa à cota, no máximo, 1% da parte comprada.

A venda abaixo do fechamento (e a taxa dela) fica com as cotas de antes, que
são as que venderam: está no fluxo (`F` é o que voltou de fato).

A foto de cada dia (`portfolio_snapshots`) guarda `P` (`market_value`), `F`
(`net_flow`), `R` (`income`) e, desde a migração 0045, `C` (`purchase_cost`).
Com os quatro, a cota de várias carteiras juntas ("Todas") é esta mesma conta
sobre a soma de cada um no dia — somar cotas não vale. Foto de antes da 0045
tem `C` nulo: a reconstrução em segundo plano refaz a série da carteira (a cota
sai igual; a conta não mudou) até não sobrar nenhuma
([carteiras-migracao.md](carteiras-migracao.md)).

**Transferência entre carteiras** (`transfer_out`/`transfer_in`): na série de
cada carteira, a perna é fluxo pelo valor de mercado do dia (a quantidade que
mudou × o preço do dia; renda fixa por valor, pelo próprio valor), como a
posição que vem de fora — `F` negativo na origem, positivo no destino, sem
`C`. A cota de nenhuma das duas mexe por causa dela, e em "Todas" a soma dos
`F` do dia se anula: não é aporte nem resgate. Detalhes em
[alocacao.md](alocacao.md#transferência-entre-carteiras).

**Por que o custo é de todo o dinheiro do dia.** Até 27/11/2026 a conta era
`(P − F + R) / cotas_ontem`: o custo da compra caía inteiro sobre as cotas de
ontem. Com uma base pequena e uma compra grande, isso não mede nada: uma cota
de R$ 80 e, no dia seguinte, 50 cotas compradas 1,6% acima do fechamento
(R$ 65 de custo) levavam a cota a perder 80% num dia — e uma compra paga
acima do fechamento maior que a base levava a cota ao piso para sempre. Com a
conta nova, o custo pesa 1,6% no dia (R$ 65 sobre os R$ 4.165 do dia). O caso
apareceu na classe Cripto (a classe começava com uma cota), mas a regra é a
mesma da carteira; a migração `0035` refaz as séries guardadas desde o
primeiro lançamento de cada pessoa.

Conferido com proptest:

- o aporte comprado pelo preço do dia não muda a cota do dia, seja qual for o
  ativo e a quantidade, nem a de dia nenhum da série refeita do livro;
- pagar acima do fechamento custa à cota, no máximo, a fração do custo sobre o
  que se pagou, seja qual for o tamanho da base;
- aportes na mesma proporção da carteira deixam a série inteira igual;
- o desdobramento (ou grupamento), com o preço que o Yahoo ajustou, não muda
  o patrimônio nem a cota;
- provento recebido aumenta a cota do dia e dali em diante;
- a rentabilidade de uma janela é a composição das janelas que a formam, e a
  tabela mês × ano soma o mesmo que a série inteira.

Casos de borda: carteira sem cotas (vazia, ou só com ativo ainda sem preço)
mantém a cota onde estava até chegar dinheiro; perda total leva a cota a um
piso positivo (1e-12) em vez de zero. A cota do primeiro dia é 1 por
definição: a diferença entre o que se pagou e o fechamento do primeiro dia
aparece no ganho, não na rentabilidade (a série mede a partir do primeiro
fechamento).

### Proventos: retorno, não aporte

O provento líquido recebido (dividendo, JCP já sem o IR retido, rendimento de
FII, leilão de frações) entra **na data de pagamento** como retorno: é dinheiro
que a carteira rendeu e saiu para a pessoa. Na conta da cota ele soma ao
patrimônio do dia (`+ proventos_hoje`) — sem isso, a queda do preço na data
ex viraria perda, e a rentabilidade de FII ficaria abaixo da real.

- Fica fora do **aplicado** (`net_flow`): provento não é dinheiro que a pessoa
  pôs nem tirou. Se ela reinvestir, a compra é que é aporte.
- A tela mostra o **ganho** de preço (patrimônio − aplicado) e, ao lado, os
  **proventos** recebidos desde o começo da série. O ganho total é a soma dos
  dois.
- Vem de `income_events` com `source` manual ou `b3_import` e ativo que ainda
  existe; a **estimativa** não é dinheiro recebido e não entra.
- Amortização: a do livro (`kind = amortization`) é retirada de capital
  (fluxo negativo). Se o mesmo ativo tem um provento do tipo amortização na
  mesma data, ele fica de fora, para o mesmo dinheiro não contar duas vezes.
- Provento pago depois de vender tudo (carteira sem cotas naquele dia) não
  tem cota para aumentar: não entra na rentabilidade.

## A série a partir do livro

A série é uma função do livro de lançamentos: **uma foto por dia corrido**,
desde o lançamento mais antigo até hoje. Importou o extrato da B3, o histórico
aparece desde a primeira negociação; o fim de semana e o feriado repetem o
preço do último pregão. Cada dia (`domain/retro.rs`):

1. **Quantidade** de cada ativo: a soma do livro até o dia (`trade_date`,
   ordem do livro). Desdobramento, grupamento e bonificação são lançamentos e
   mudam a quantidade no dia do evento.
2. **Preço** em reais: o último observado em ou antes do dia. A ordem das
   fontes é:
   1. o fechamento real em `price_history` (Yahoo para B3, EUA e cripto; o
      preço de resgate do CSV do Tesouro para título do Tesouro), vezes o
      câmbio do mesmo dia em outra moeda;
   2. o preço que a foto daquele dia já guardou (a cotação do momento de uma
      foto antiga, o preço manual da época);
   3. só no dia de hoje, o preço que a tela mostra (cotação de agora ou preço
      manual);
   4. ativo de preço manual sem nada antes: o preço manual de hoje.

   Ativo sem preço nenhum fica fora da carteira até ganhar um, e aí entra
   inteiro como fluxo (a falta de preço não vira perda, nem a volta dele,
   ganho). Renda fixa por valor não tem preço: a quantidade do livro já é o
   saldo em reais.
3. **Fluxo** do dia, pelos lançamentos do dia:

   | Lançamento | Fluxo |
   |---|---|
   | Compra (`buy`) | `+ (quantidade × preço + taxas) × câmbio`: o que saiu do bolso |
   | Venda e resgate (`sell`, `redemption`) | `− (quantidade × preço − taxas) × câmbio`: o que voltou |
   | Amortização | `− quantidade × preço × câmbio`; a quantidade fica |
   | Desdobramento, bonificação, grupamento | nenhum: muda a quantidade, não o dinheiro |
   | Saldo inicial (`opening`) de ativo cotado | pelo preço do dia, tenha ou não preço médio (o preço médio antigo é custo para o IR, não o valor do dia) |
   | Saldo inicial de renda fixa por valor | o valor |
   | Ajuste de ativo cotado | pelo preço do dia: é posição que entrou ou saiu por fora |
   | Ajuste de renda fixa por valor | **rendimento**: é a atualização do saldo que a pessoa informou |

   O preço pago acima do fechamento do dia (e a taxa) aparece como pequena
   perda naquele dia, e abaixo, como ganho: é o que de fato aconteceu com o
   dinheiro. Na compra, ela pesa sobre todo o dinheiro do dia (o custo da
   compra, acima); na venda, sobre as cotas que venderam. A venda que zera a
   posição fica na foto do dia com quantidade zero, para o dia medir o preço da
   venda e não o de ontem.
4. **Proventos** do dia (acima) e a **cota** pela regra do método.

O "aplicado" do gráfico de patrimônio é a soma dos fluxos desde o primeiro
dia. Ganho = patrimônio − aplicado.

A série refeita segue os ativos que existem: o lançamento de um ativo
removido não entra. Remover um ativo refaz a série desde o primeiro
lançamento dele, como se ele não tivesse existido (para registrar que vendeu,
lance a venda).

### Desdobramento e o `close` do Yahoo

O Yahoo dá dois preços por dia: `close` (ajustado por desdobramento) e
`adjclose` (que desconta também os proventos). O Prumo usa o `close`, porque o
provento entra como provento, com data de pagamento e valor líquido. Mas o
`close` também reescreve o passado: depois de um desdobramento de 1 para 2,
o Yahoo passa a mostrar a metade do preço em todos os dias de antes (e a
bonificação da B3 vem como desdobramento, `105:100`).

**A regra:** o livro tem a quantidade real de cada dia (antes do desdobro, as
cotas de antes), e o patrimônio de um dia é `quantidade real × preço real`.
Converter as quantidades de antes do evento pelo fator (`quantidade × fator`)
e multiplicar pelo `close` ajustado (`preço / fator`) dá o mesmo número — a
conversão é feita do lado do preço, uma vez, quando ele chega:

- o cliente pede o `chart` com `events=split` e o período **até hoje** (o
  evento só vem se cair dentro do período pedido, e um desdobro depois da
  janela ajustou os preços dela);
- cada `close` é multiplicado pelo produto dos fatores
  (`numerator / denominator`) dos eventos **depois** daquele dia: é o preço
  que se pagava no dia;
- `price_history` guarda só esse fechamento real, como já guardava o dia
  baixado na hora. Por isso a conversão não pode ficar para depois: o cache
  mistura dias baixados antes e depois de cada desdobro (`on conflict do
  nothing` não reescreve o passado), e só o preço real é igual nos dois.

O desdobro precisa estar no livro (a importação da B3 traz o "Desdobro"; à mão,
é o lançamento `split` com as cotas recebidas). Sem ele, a quantidade fica a de
antes com o preço novo (a metade, num desdobro de 1 para 2): aparece como
perda no dia do evento.

## Quando a série é refeita

- **A tarefa diária** (`SNAPSHOT_AT`, padrão `19:00` de Brasília, depois do
  fechamento da B3; `off` desliga tudo, inclusive a reconstrução): baixa o
  preço que falta, refaz a série de cada carteira (arquivada inclusive) do dia
  seguinte à última foto
  até hoje (a foto de hoje é sempre refeita: rodar duas vezes no mesmo dia dá
  o mesmo resultado) e baixa o que falta dos índices. Se o processo sobe
  depois do horário, roda na hora.
- **O livro mudou no passado** (importação da B3, lançamento antigo digitado,
  editado ou apagado, provento, ativo que mudou de símbolo ou de preço
  manual): gatilhos no Postgres (migração `0013`, por carteira desde a
  `0045`) marcam a série da carteira como suja desde a menor data envolvida
  (`performance_rebuilds.dirty_since`).
  Marcar no banco pega toda escrita, venha da tela, do "Já comprei" ou da
  importação, sem cada caminho precisar lembrar. Uma tarefa em segundo plano
  olha as marcas a cada 10 s e refaz cada série **só dali em diante**: continua
  da foto do dia anterior à marca (cota e posições), até a última foto ou
  ontem. A marca só é atendida com 3 s de idade, para a importação (centenas
  de lançamentos em sequência) terminar e a série ser refeita uma vez. No fim,
  a marca é apagada se ainda é a mesma que foi lida (uma marca nova no meio do
  caminho fica para a rodada seguinte).
- **Preço que chega para um dia que já passou** (o histórico de um ativo novo,
  o fechamento de ontem do câmbio) marca como suja, daquele dia em diante, a
  série de cada carteira que tem o ativo.
- A cotação ao vivo (o evento `prices`) **não** mexe na série: ela muda o
  ponto parcial de hoje, calculado na hora em cada leitura.
- Enquanto a série espera ser refeita, as rotas dizem desde quando
  (`rebuilding_since`; em "Todas", a marca mais antiga das carteiras) e a tela
  avisa e pergunta de novo a cada 5 s.

**Duas réplicas:** a tarefa diária e a reconstrução pedem a mesma vez,
`JOB_LOCK_KEY` (`Store::try_job_lock`, sem esperar): só uma réplica escreve
séries por vez, e a diária e a reconstrução nunca ao mesmo tempo. Quem não pega
a vez pula a rodada e a marca fica para a próxima. A vez é uma linha com prazo
em `job_leases` (migração `0062`), renovada a cada 30 s enquanto a rodada
roda, e não prende conexão nenhuma (antes era um advisory lock de sessão, que
segurava uma das quatro conexões da réplica durante a rodada inteira). Se o
processo cair, a vez vence em até 2 minutos e outra réplica entra. No canário,
a versão nova confere também o advisory lock da anterior e não roda junto com
ela. E se duas rodadas rodassem uma depois da outra, o mesmo livro dá a mesma
série e os caches só inserem data nova.

**Hoje parcial:** antes da foto do dia, as rotas calculam hoje na hora (da
última foto até hoje, com a cotação do momento onde ainda não há fechamento),
sem gravar, e marcam o ponto com `partial: true`.

## Várias carteiras: a série de "Todas"

Cada carteira tem a própria série, gravada (`portfolio_snapshots`, uma foto
por carteira e dia). A de "Todas" (`/portfolios/all/…`) **não é gravada**: é
calculada na leitura (`performance::series` com `Scope::All`, regra pura em
`domain::performance::aggregate`), das séries das carteiras não arquivadas.

**Somar cotas não vale.** Cada carteira começa com a cota 1 num dia diferente
e tem o próprio número de cotas; a soma (ou a média) das cotas não mede nada.
O que soma entre carteiras é o dinheiro do dia: patrimônio `P`, fluxo `F`,
proventos `R` e custo da compra `C` — os quatro são somas por ativo, e os
ativos de carteiras diferentes não se misturam. Então "Todas" é a mesma conta
da cota aplicada às somas do dia `d`:

```
ΣP_d = Σ P_d(carteira)     ΣF_d = Σ F_d(carteira)
ΣR_d = Σ R_d(carteira)     ΣC_d = Σ C_d(carteira)

cota_d = advance_day(cota_{d−1}, ΣP_d, ΣF_d − ΣR_d, ΣC_d)
       = (ΣP_d − ΣF_d + ΣR_d − ΣC_d) / cotas_{d−1} × ΣP_d / (ΣP_d − ΣC_d)
cotas_d = ΣP_d / cota_d          (primeiro dia: cota 1)
```

É exatamente a série que sairia de refazer o livro de todas as carteiras
juntas (o proptest `aggregate_is_the_book_of_all_portfolios`, em
`domain/retro.rs`, confere dia a dia: patrimônio, fluxo, provento, custo e
cota iguais; e o agregado de uma carteira só é a própria série dela). Com uma
carteira só, "Todas" responde o mesmo que ela.

- **Carteira que começa depois** entra no dia do primeiro lançamento dela,
  com o patrimônio inteiro no fluxo (como toda série começa): não é ganho.
- **Dia que falta no meio de uma série** (a tarefa não rodou) repete o
  patrimônio do último dia daquela carteira, sem fluxo, provento nem custo —
  a regra do fim de semana. A soma não cai a zero.
- **A foto de hoje** de cada carteira entra como sempre (gravada ou parcial);
  o ponto de "Todas" é parcial se alguma das carteiras estiver parcial.
- **Transferência entre carteiras** (`transfer_out` numa, `transfer_in` na
  outra, mesmo dia, mesmo ativo): em cada carteira é retirada e aporte pelo
  preço do dia; em "Todas", `ΣF` se anula e a cota é a de quem não mexeu em
  nada. Não é aporte nem resgate. (A perna da transferência entra na série
  pelo preço do dia, sem custo da compra: é o que o livro da fatia A grava.)

**Exemplo fictício.** Carteira A: R$ 1.000 no dia 1, R$ 1.100 no dia 2 (o
preço subiu 10%) e R$ 1.100 no dia 3. Carteira B: nasce no dia 2 com R$ 500 e
vale R$ 550 no dia 3 (+10%).

| Dia | ΣP | ΣF | Cota de "Todas" | Cotas |
|---|---|---|---|---|
| 1 | 1.000 | 1.000 | 1 | 1.000 |
| 2 | 1.600 | 500 | (1.600 − 500) / 1.000 = 1,1 | 1.454,545… |
| 3 | 1.650 | 0 | 1.650 / 1.454,545… = 1,134375 | 1.454,545… |

"Todas" rendeu 13,44% no período: os 10% da A no dia 2 (só ela existia) e,
no dia 3, os R$ 50 da B sobre os R$ 1.600 do conjunto (3,125%). A média das
cotas (A em 1,1 e B em 1,1) daria 10% — errado: a B já entrou no dia 2 pelo
preço do dia.

Transferência no mesmo exemplo: se no dia 2 a A tivesse mandado metade das
cotas (R$ 550 pelo preço do dia) para a B, seria `F = −550` na A e
`F = +550` na B; em "Todas", `ΣF = 0` e `ΣP = 1.100`: a cota vai a 1,1 como
se nada tivesse acontecido.

**O que mais vem da soma.** Patrimônio × aportado (`/history/net-worth`) lê
`ΣP`, `ΣF` e `ΣR` da mesma série. Risco (`/risk`) mede a cota de "Todas" (só
fotos gravadas) e os pesos e correlações da união das posições: o mesmo papel
em duas carteiras é uma posição só. Por classe, atribuição
(`/performance/classes`, `/performance/attribution`) e alocação no tempo
(`/history/allocation`) refazem os ativos de todas as carteiras juntos (cada
ativo com o próprio livro). A alocação de "Todas" com mais de uma carteira não
tem meta (`has_targets: false`).

## Fontes

| Série | Fonte | Unidade | Guardada em |
|---|---|---|---|
| CDI | BCB/SGS série 12 | % ao dia | `index_history`, `cdi` |
| Selic | BCB/SGS série 11 | % ao dia | `index_history`, `selic` |
| IPCA | BCB/SGS série 433 | % no mês, datado no dia 1º | `index_history`, `ipca` |
| Ibovespa | Yahoo `chart`, `^BVSP` | pontos | `index_history`, `ibov` |
| IFIX | estatísticas históricas da B3 (`GetPortfolioDay`) | pontos | `index_history`, `ifix` |
| S&P 500 em reais (`sp500_brl`) | Yahoo `chart`, `^SP500TR` (com dividendos) × `USDBRL=X` | reais | os dois em `price_history`; o nível é montado na leitura |
| Bitcoin em reais (`btc_brl`) | Yahoo `chart`, `BTC-USD` × `USDBRL=X` | reais | os dois em `price_history`; o nível é montado na leitura |
| Ativos e câmbio | Yahoo `chart` diário com `events=split` (`KNRI11.SA`, `AAPL`, `BTC-USD`, `USDBRL=X`) | moeda do símbolo, fechamento real | `price_history` |
| Título do Tesouro (`TD-IPCA-20350515`) | CSV do Tesouro Transparente, preço de resgate (`PU Venda Manha`) | reais | `price_history` |

Hosts: `api.bcb.gov.br`, `query1.finance.yahoo.com`,
`www.tesourotransparente.gov.br` (os dois já usados pela cotação) e
`sistemaswebb3-listados.b3.com.br` (o do IFIX, já usado pelos setores e
proventos). Nenhum pede chave nem contato; o cliente HTTP é o do app, que se
identifica de forma genérica.

**Só o que a carteira usa, só o que falta.** Para cada símbolo com livro, de
qualquer carteira, o histórico começa no lançamento mais antigo dele **ou** no
começo da janela mais longa do risco (5 anos e 10 dias atrás,
`domain::risk::history_start`), o que vier antes — a tela de risco mede a
volatilidade do ativo, não só a do período em que a pessoa o tem
([`risco.md`](risco.md)). O do câmbio começa no mais antigo dos ativos naquela
moeda. A sincronia pede à fonte:

- **para trás**, o que falta antes do que já foi pedido. `price_coverage`
  guarda até onde a fonte já foi consultada, para o símbolo que não tem dado
  tão antigo (fonte que não guarda, ticker que mudou) não ser pedido de novo
  a cada rodada;
- **para a frente**, o que vem depois do último dia guardado.

Os desdobramentos que vêm no mesmo pedido vão para `price_splits` (migração
0030, a tabela do comparador), com a conferência em `price_split_checks`: o
risco e o comparador medem retorno no pé de hoje com eles. Símbolo sem a
conferência desde o começo do histórico é pedido uma vez de ponta a ponta. Só
a data que **entrou** de fato em `price_history` suja a série de quem tem o
ativo (pedir de novo um trecho já guardado não refaz nada).

**Pregão aberto e revisão.** A barra de hoje de um ativo de bolsa só é gravada
depois das 19h de Brasília (câmbio e cripto, nunca no dia corrente; o preço do
Tesouro de hoje, sim), e a tarefa diária pede de novo os últimos 7 dias e
corrige o fechamento que a fonte mudou, refazendo a série de quem tem o ativo.
Regra em [`risco.md`](risco.md#o-pregão-aberto-e-a-revisão-da-fonte).

**Fechamento ruim da fonte** (um trecho de 1 a 5 pregões a 2× ou à metade do
preço de antes, que volta a até 20% dele, sem desdobramento): não entra em
`price_history`, e o que já estava guardado sai (na entrada, quando a volta
chega, e numa conferência do cache inteiro ao subir e na tarefa diária), com a
série de quem tinha o ativo refeita. Regra e exemplos em
[`risco.md`](risco.md#fechamento-ruim-da-fonte).

Ativo de preço manual não é pedido (o manual vence a cotação).

**S&P 500 e Bitcoin em reais.** São as referências das classes de fora (Por
classe, abaixo) e não existem prontos na fonte: o Yahoo cota o S&P 500 em
pontos de dólar e não cota bitcoin em reais (`BTC-BRL` responde 404, medido
em 25/11/2026). Cada um é o fechamento de um símbolo do Yahoo (`^SP500TR`,
o S&P 500 com os dividendos reinvestidos, e `BTC-USD`) vezes o dólar do dia (`USDBRL=X`):

- os três símbolos seguem **o caminho de gravação dos preços**, como os de um
  ativo (a sincronia de `sync_prices`, sem dono): só o que falta, a barra de
  hoje do `^SP500TR` só depois das 19h de Brasília, o dólar e o bitcoin nunca no
  dia corrente, a revisão dos últimos 7 dias e o filtro de fechamento ruim.
  Começam um pouco antes da primeira foto de qualquer carteira (antes da
  primeira foto, do lançamento mais antigo), como os outros índices. O
  `BTC-USD` e o `USDBRL=X` são os mesmos que já valoram o bitcoin e os ativos
  em dólar da carteira;
- o nível em reais é montado **na leitura** (`Store::index_series`), com a
  mesma conta que dá o valor em reais de um ativo em dólar (`retro::in_reais`:
  cada fechamento e cada câmbio valem até o próximo). Nada fica guardado em
  `index_history`, então nada fica para trás quando um dos dois muda: o
  fechamento corrigido pela fonte, o fechamento ruim que sai do cache e o
  dólar de hoje que chega amanhã já estão na leitura seguinte. Até lá, o S&P
  500 de hoje anda com o dólar de ontem, e `as_of` diz a data.

**Tesouro Direto:** o histórico do título sai do mesmo CSV da cotação do dia
(uns 15 MB, de 2004 até a última divulgação), lido em fluxo, linha a linha
(`treasury/history.rs`): só as linhas dos títulos que alguma carteira tem, a
partir do primeiro lançamento de cada um (o título sem cupom, desde o começo
da janela longa do risco, como os outros ativos), vão para `price_history` — o
resto passa e é esquecido. O arquivo é baixado **só quando falta dia de antes** do
que já está guardado (um download para todos os títulos que faltam). Para a
frente, a sincronia diária do Tesouro (a que grava a cotação em `quotes`)
grava também o preço do dia de cada título que alguma carteira tem: a série
anda sem baixar a tabela de novo. O preço de hoje, antes da divulgação, é a
cotação do dia.

**BCB/SGS** (medido com `curl` em 25/11/2026):
`/dados/serie/bcdata.sgs.N/dados?formato=json&dataInicial=dd/mm/aaaa&dataFinal=dd/mm/aaaa`
responde `[{"data":"18/11/2026","valor":"0.050788"}]`. Série diária aceita no
máximo 10 anos por pedido (`406` acima disso): o cliente pagina em janelas de
3.600 dias. Janela sem dado publicado (o IPCA do mês corrente) responde `404`,
e o cliente trata como lista vazia. Os índices se estendem para trás sozinhos
quando a série passa a começar mais cedo; o Ibovespa começa, no mínimo, no
começo da janela longa do risco.

**Histórico fundo (objetivo de índice e simulação).** Ibovespa e IFIX são
guardados desde **1º/01/2011**, com ou sem carteira (`deep_index` em
`performance.rs`): a frequência histórica do objetivo "ganhar de um índice"
compara janelas móveis de até 60 meses desde então ([`estrategias.md`](estrategias.md#ganhar-de-um-índice)).
**CDI, Selic e IPCA** vêm desde **1º/01/1995**, o começo do Plano Real, com ou
sem carteira (`IndexCode::simulates_fixed_income`): são os indexadores com que
a simulação reconstrói a renda fixa privada (CDB, LCI, debênture), que não tem
preço publicado — só o indexador, a taxa contratada e as datas. O primeiro
pedido traz os 32 anos (CDI e Selic em quatro janelas de 3.600 dias, o IPCA em
um pedido, o IFIX em um pedido por ano); depois, a tarefa diária pede só o que
vem depois do último dia. O banco que já tinha o índice desde 2011 (ou desde a
primeira foto) recebe o que falta antes na rodada seguinte, porque o começo
pedido passou a ser mais cedo. O começo de 1995 e o de 2011 caem em feriado: a
primeira data guardada até 7 dias depois do começo pedido conta como o começo,
para o buraco não ser pedido de novo a cada rodada. Bitcoin segue como estava;
o S&P 500 em reais é montado de fechamentos e segue o começo dos preços — a
tela diz desde quando há dado de cada índice (`indexes[].since` em
`GET /benchmark-objectives`). O dólar da simulação é a PTAX de venda do Banco
Central (`tax_ptax_daily`), também desde 1995 ([`ir.md`](ir.md#104-conversão-em-reais-a-ptax)).
A leitura que a simulação usa (`Store::daily_series`: a série, a unidade e o
que está guardado) está em [`mercado.md`](mercado.md#histórico-para-a-simulação).

**IFIX, estatísticas da B3** (medido com `curl` em 27/11/2026, com o cliente do
app): a página pública "Estatísticas históricas" do IFIX no site da B3 lê
`GET https://sistemaswebb3-listados.b3.com.br/indexStatisticsProxy/IndexCall/GetPortfolioDay/<base64>`,
com `{"index":"IFIX","language":"pt-br","year":"2025"}` em base64 no caminho —
sem login, chave, cookie nem CAPTCHA. A resposta (uns 9 KB) é um ano por
pedido: `results` traz uma linha por dia do mês (`day`, 1 a 31) com
`rateValue1`…`rateValue12`, o fechamento de cada mês naquele dia em texto
brasileiro (`"3.117,34"`), `null` sem pregão. Ano antes do índice responde
`{"min":null,"max":null,"results":null}`; o IFIX começa em 30/12/2010 com
1.000 pontos, e ano anterior a 2010 nem é pedido. O pregão em andamento não
aparece (às 14h de 27/11 o último dia era 26/11), e o Ibovespa da mesma
tabela bate com o fechamento do Yahoo. A sincronia pede um ano de cada vez,
com meio segundo entre eles: a primeira vez, os anos desde a primeira foto de
qualquer carteira (uns 8 pedidos para uma carteira de 2019); depois, só o ano
corrente, uma vez por dia, na tarefa das 19h com os outros índices. Falha da
B3 só deixa o IFIX de ontem: os outros índices e a série seguem. A B3 é quem
calcula o índice: é a fonte oficial dele.

**Yahoo `chart`** com `period1`/`period2`, `interval=1d` e `events=split`: a
data do pregão vem do `timestamp` no fuso da bolsa (`meta.gmtoffset`). O pregão
em andamento (antes do fim do horário regular,
`currentTradingPeriod.regular.end`) fica de fora: o "fechamento" dele ainda é
o preço do momento.

## Índices no período

- **CDI e Selic** (taxa diária): `Π (1 + taxa/100) − 1` sobre as datas `d` com
  `base <= d < fim`. A taxa da data `d` rende de `d` para o dia útil seguinte;
  o CDI de hoje só é publicado amanhã, e `as_of` diz até onde foi.
- **IPCA** (mensal): cada mês inteiro na janela entra inteiro; mês pela metade
  entra pela fração de dias corridos, de forma composta
  (`(1 + taxa)^(dias/dias_do_mês)`). Mês ainda não publicado fica de fora, e
  `as_of` diz o último dia coberto.
- **Ibovespa, IFIX, S&P 500 e Bitcoin em reais** (nível): último fechamento
  em ou antes do fim sobre o último em ou antes da base.
- Índice sem dado na janela vem `null` (a linha some do gráfico), nunca zero.

**"x% acima do CDI"** é a diferença composta, `(1 + carteira) / (1 + CDI) − 1`:
é o quanto a carteira rendeu a mais que o CDI no mesmo período. Ao lado, a
rentabilidade em porcentagem do CDI (`carteira / CDI`, "118% do CDI"), só
quando o CDI subiu.

A API manda essa diferença pronta para 12 meses e desde o início
(`summary.twelve_months`, `summary.since_start`). Para o **período escolhido**
(o primeiro número da faixa da tela, que segue o chip) e para cada **classe
contra o índice dela**, a tela faz a mesma conta com as rentabilidades que já
vêm no período (`excessOver`, em `features/performance/performanceStory.ts`):
nada novo no servidor, e a mesma fórmula nos três lugares.

## Objetivo de índice: o placar e a carteira-sombra

O objetivo "ganhar de um índice" (método inteiro em
[`estrategias.md`](estrategias.md#ganhar-de-um-índice)) lê **as mesmas peças
desta tela**: a cota da carteira (`series`, o TWR do método de cotas), os
índices de `index_history` acumulados por `accrue` e a janela de 12 meses do
cartão (`months_before(hoje, 12)`, base na última cota em ou antes do começo).
O teste `twelve_months_against_the_cdi_is_the_performance_card` (unidade) e o
de integração em `tests/benchmark_objectives.rs` conferem que, contra 100% do
CDI, o excesso de 12 meses do objetivo é o "acima do CDI" desta tela, com a
mesma base, o mesmo fim e a mesma rentabilidade.

A **carteira-sombra** é o "aplicado" do gráfico de patrimônio × aportado
rendendo o alvo: começa no patrimônio da base e, a cada dia da série,
`S_t = S_{t−1}·(1 + alvo do dia) + (fluxo − proventos)` — o mesmo fluxo da cota.
Com o alvo em zero, a sombra fecha com o aportado líquido dos proventos do
`/history/net-worth` (teste `the_shadow_at_zero_closes_with_the_invested`).
Retiradas maiores que o saldo esgotam a sombra: a resposta dá a data e não
compara depois.

## Períodos

`month` (desde o fechamento do último dia do mês passado), `ytd` (desde 31/12),
`12m` (desde a mesma data, 12 meses atrás), `2y` e `5y` (a mesma data, 24 e 60
meses atrás) e `all` (desde a primeira foto).
Quando a série é mais nova que o período, a janela começa na primeira foto, e
o cartão de 12 meses diz "a série ainda não tem 12 meses".

A tabela mês × ano mede cada mês do último fechamento do mês anterior (ou da
primeira foto, no mês em que a série começa) ao último fechamento do mês; o
ano é a composição dos meses, e ao lado vai o CDI da mesma janela.

## Patrimônio × aportado

A curva do patrimônio contra o **aportado acumulado** (a soma dos fluxos do
livro desde o primeiro dia: compras com taxas menos vendas, resgates e
amortizações), e a ponte do período (`domain/net_worth.rs`):

`patrimônio no fim = patrimônio na base + aportes líquidos + mercado`

- **Base**: o fechamento de base do período (o mesmo da rentabilidade). Quando
  a janela começa na primeira foto (o período "Tudo", ou uma série mais nova
  que o período), a base é o **zero** de antes do primeiro lançamento: o
  aportado é o aplicado inteiro e o mercado, o ganho de preço inteiro.
- **Aportes**: os fluxos depois da base até o fim (negativo = retirou mais do
  que pôs).
- **Mercado**: o resto, `fim − base − aportes`: o que o preço fez com o
  dinheiro, incluindo a diferença entre o preço pago e o fechamento do dia.
- **Proventos**: o recebido no período. O provento sai da carteira para a
  pessoa, então **não** está no patrimônio; o que ela reinvestiu entrou como
  aporte. O resultado do período é mercado + proventos.

A ponte fecha por construção, e duas janelas seguidas somam a janela inteira
(aportes, mercado e proventos) — conferido com proptest. No caso fictício
abaixo: desde o começo, aportado R$ 2.281,50, mercado R$ 123,50, proventos
R$ 10,00; da base de D2 (R$ 2.840,00), aportes −R$ 519,50 (a venda), mercado
+R$ 84,50 e o rendimento de R$ 10,00.

Os atalhos de período são os da tela (Mês, Ano atual, 12 meses, 2 anos, 5 anos,
Tudo) e valem para todos os painéis.

### Mês a mês

A segunda visão do painel ("Linhas | Mês a mês") é a mesma ponte, um mês por
vez, montada na tela a partir dos pontos de `GET /history/net-worth`
(`features/performance/bridgeMonths.ts`): para cada mês, o último dia dele
menos o último dia do mês anterior (no primeiro mês, o fechamento de base; sem
base, o zero de antes do primeiro lançamento):

- **aporte** = Δ aplicado (negativo no mês em que se resgatou mais do que se
  pôs: a barra vai para baixo do zero);
- **mercado** = Δ ganho (o que o preço fez);
- **proventos** = Δ proventos recebidos;
- a **soma do mês** = aporte + mercado + proventos (o traço que liga os meses).

Os meses somam a ponte do período (a soma telescópica dá o mesmo `summary`). O
primeiro e o último mês podem estar pela metade (a base no meio do mês, o mês
corrente): o balão e a tabela do leitor de tela dizem os dias ("nov/2026 (de
23/11 a 25/11)"). O título soma o aporte e o mercado no período e conta em
quantos meses o mercado passou do aporte; com o olho fechado, nenhum R$ nem
sentido aparece (título, eixo, balão, valor escrito e tabela).

## Por classe

O peso de cada classe e a rentabilidade dela no período, ao lado do índice da
classe (`domain/class_returns.rs`, `performance/classes.rs`).

**Método: cada classe é uma carteira só dela.** Os ativos da classe (a classe
de hoje de cada ativo), com o mesmo livro, os mesmos preços (`price_history`,
o que as fotos guardaram e, hoje, o preço do momento) e os proventos dos ativos
dela, são refeitos dia a dia pela mesma regra da carteira (`retro::rebuild`),
começando do fechamento de base do período com a cota em 1. Por isso:

- **sem viés de aporte**: o aporte na classe compra cotas pelo valor do dia e
  não mexe na cota; aportar muito num mês bom não infla o retorno;
- provento é retorno da classe, na data de pagamento, como na carteira;
- classe que **entrou** no meio do período mede do primeiro dia em que teve
  dinheiro ("desde 26/07/2025" na tela); a que **zerou** mede até o dia da
  venda ("até 10/03/2026"), e a cota para ali;
- classe que não teve dinheiro em nenhum dia do período não aparece.

**Peso**: o patrimônio da classe no fim do período sobre o da carteira (a
soma das classes). **Índice da classe**, na mesma janela da classe: IFIX para
FIIs, Ibovespa para Ações Nacionais, CDI para Renda Fixa, **S&P 500 em reais**
para Ações Internacionais e REITs e **Bitcoin em reais** para Criptomoedas
(decisão do dono; um ETF de cripto da B3 também mede contra o bitcoin). Os de
fora vão em reais pelo dólar do dia porque a classe também está em reais: o
câmbio entra dos dois lados, e a diferença é a da escolha dos ativos. Renda
Fixa Internacional não tem índice no Prumo e fica sem.

Na tela, a diferença de cada classe para o índice dela é a composta, como a do
CDI (`(1 + classe) / (1 + índice) − 1`), e o título do painel conta quantas
das classes com índice ficaram acima dele no período; a classe sem índice diz
"sem índice de referência", nunca "—".

Conferido com proptest: com uma classe só, a rentabilidade da classe medida
do zero na base é a da carteira na mesma janela (a série desde o primeiro
lançamento); sem aporte nem provento na janela, a rentabilidade da carteira é
a média das classes pesada pelo patrimônio de cada uma na base. De ponta a
ponta (`tests/performance.rs`, fictício): 10 KNRI11 a R$ 142 e um CDB de
R$ 1.000 no dia 1; no dia 2, 5 KNRI11 compradas a R$ 148 com o fechamento a
R$ 150 e o CDB a R$ 1.010. FIIs: as 5 cotas custaram 740 e valem 750 (custo
da compra +10), `(2.250 − 740 − 10) / 1.420 × 2.250 / 2.240 − 1` =
**+6,1054%**, peso 2.250 / 3.260 = 69,02%; Renda Fixa: **+1%**, peso 30,98%;
a carteira, **+4,0381%** (`2.510 / 2.420 × 3.260 / 3.250`); o IFIX falso
subiu 1% no mesmo dia. E a forma do caso que motivou o custo da compra (a
classe que começa com duas cotas e compra 40, 55, 8 e 30 um pouco acima do
fechamento, em `domain/class_returns.rs`) dá a alta do preço menos ~2 pontos
de custo.

A série das classes é refeita **na hora da leitura**, sem gravar nada (para
"Tudo", desde o primeiro lançamento): é a mesma conta da reconstrução, uma vez
por pedido.

## De onde veio o retorno

`GET /performance/attribution?period=` diz quanto cada classe e cada ativo
fizeram da rentabilidade da carteira no período, em pontos percentuais
(`domain/attribution.rs`, `performance/attribution.rs`). A pergunta é "quem fez
o resultado?" (o "Por classe" responde "cada classe bateu o índice dela?").

**Por que não peso de hoje × retorno do período.** Quem aporta todo mês muda os
pesos no meio do caminho: o ativo que recebeu o aporte grande em dezembro pesa
hoje muito mais do que pesou no ano. A conta certa pesa cada dia pelo peso
daquele dia.

**O dia.** Com `P` o patrimônio, `F` o fluxo, `R` os proventos e `C` o custo da
compra do dia (os mesmos da cota), o retorno do dia é
`1 + r = (P − F + R − C) / P_ontem × P / (P − C)`. O ganho de cada ativo `i` no
dia, em reais, é

`G_i = P_i − F_i + R_i − C_i − P_i,ontem`

e a soma dos `G_i` é `P − F + R − C − P_ontem`. Por isso o retorno do dia se
reparte sem sobra:

`c_i = G_i / P_ontem × k + C_i / (P − C)`, com `k = P / (P − C)` (`k = 1` sem
custo de compra)

`G_i / P_ontem` é o peso de ontem vezes o retorno do ativo no dia,
`w_i(t−1) × r_i(t)`; o custo da compra, que a cota divide por todo o dinheiro
do dia, volta para o ativo que foi comprado. A soma dos `c_i` é `r`. Os pesos
e os fluxos de cada ativo saem das posições de cada dia (as mesmas de
`portfolio_snapshots.positions`, refeitas do livro e dos preços guardados na
hora da leitura) e dos lançamentos do dia; o fluxo separa aporte de
rendimento exatamente como na cota (`net_flow`, `purchase_cost`).

**O retorno de cada dia é o da série gravada**: `q_t / q_{t−1} − 1` com as
cotas de `portfolio_snapshots` (e a parcial de hoje). Os centavos que o
patrimônio e os fluxos arredondam, e as 12 casas da cota, deixam uma sobra
minúscula entre `Σ c_i` e esse retorno; ela é repartida pelo peso de ontem
(`w_i(t−1)`), e cada dia fecha exatamente com a cota.

**O período: encadeamento GRAP.** Retornos diários não se somam (o período é
`Π (1 + r_t) − 1`). A contribuição de cada dia é levada para a moeda do começo
do período, multiplicada pelo quanto a carteira tinha crescido até a véspera:

`contribuição_i = Σ_t c_i(t) × Π_{s<t} (1 + r_s)`

É o encadeamento do GRAP (o mesmo do Frongello para contribuição sem
referência). A soma das contribuições é `Σ_t r_t × Π_{s<t} (1 + r_s)`, que se
desmancha em `Π (1 + r_t) − 1`: **o retorno da carteira pelo método de cotas,
sem resíduo**. Escolhido no lugar do Carino (que pede logaritmo e reparte um
fator de suavização por todo o período) e do Menchero (que espalha uma
correção pelos dias): o GRAP é exato em aritmética decimal e fácil de dizer —
cada real que o ativo ganhou num dia vale o que a carteira valia naquele dia.
O custo: o mesmo ganho em pontos pesa um pouco mais no fim de um período de
alta do que no começo, porque a carteira já estava maior.

**Arredondamento.** A API manda `contribution_pp` com 2 casas, arredondadas
pelos maiores restos de forma que as classes somem exatamente `total_pp` (a
rentabilidade com 2 casas, arredondada das 4 de `GET /performance`), e os
ativos também. Nenhuma linha se afasta do valor exato um centésimo de ponto
ou mais. Por isso a tela mostra a contribuição com 2 casas (e não 1, como
outros p.p.): ela soma uma rentabilidade, que tem 2.

**Casos de borda.**

- **Ativo vendido no meio** entra pelos dias em que esteve: peso zero depois da
  venda, e a nota "até DD/MM" na tela. Ativo que entrou no meio, "desde DD/MM".
- **Proventos contam no ativo que pagou**, na data de pagamento. O pago depois
  de vender tudo entra na contribuição (a carteira recebeu o dinheiro) mas não
  na rentabilidade própria do ativo (não há cota dele para aumentar, como no
  "Por classe"); sem nenhum dia com dinheiro, `return_percent: null` e a nota
  "só proventos".
- **Mês com resgate**: a retirada é fluxo, não perda; o ganho do dia é o do
  preço sobre o que havia.
- **Carteira com poucos dias** (série mais nova que o período): mede da
  primeira foto, como a rentabilidade; com um fechamento só, nada a repartir.
- **Classe sem índice** (Renda Fixa Internacional) não muda nada aqui: a
  atribuição não compara com índice.
- O **peso médio** é a média dos pesos de cada véspera, em todos os dias do
  período (dias corridos; o fim de semana repete a sexta); a **rentabilidade**
  de cada linha é a própria, pelo método de cotas, nos dias em que teve
  dinheiro (a da classe é a do "Por classe", com diferença só de
  arredondamento).

**Exemplo (fictício, `the_documented_example`).** Uma ação e um FII de R$ 1.000
cada na base. No dia 1 a ação sobe 10% (1.100) e o FII cai 5% (950): `r =
2.050 / 2.000 − 1 = +2,5%`, a ação +5 p.p. e o FII −2,5 p.p. No dia 2 a ação
fica parada; o FII recebe um aporte de R$ 1.045 pelo fechamento (10 cotas a
R$ 104,50), sobe 10% sobre as cotas de ontem (950 → 1.045, ganho de 95) e paga
R$ 20 de rendimento: `r = (1.100 + 2.090 − 1.045 + 20) / 2.050 − 1 = +5,6098%`,
todo do FII (115 / 2.050). Período: `1,025 × 1,056098 − 1 = +8,25%`. O dia 2
vale em reais da base `115 / 2.050 × 1,025 = 115 / 2.000 = +5,75 p.p.`; o FII
soma `−2,5 + 5,75 = +3,25 p.p.` e a ação `+5 p.p.`: `3,25 + 5 = 8,25`. Pelo
peso de hoje × retorno do período, o FII (que hoje é 2/3 da carteira) levaria
quase todo o mérito.

Conferido com proptest (`contributions_add_up_to_the_portfolio`): com três
ativos, compras e vendas no meio (até zerar), preço pago acima ou abaixo do
fechamento e proventos em datas quaisquer, a soma das contribuições — por
ativo e por classe — fica a menos de `1e-15` (na fração) da rentabilidade da
carteira pelo método de cotas na mesma janela; arredondadas a 2 casas, somam
exatamente a rentabilidade arredondada; o peso médio soma 100%; e a
rentabilidade própria de cada classe é a do "Por classe" (a menos de 0,01
ponto). De ponta a ponta (`tests/performance.rs`), no caso de KNRI11 e do CDB:
3,62 p.p. e 0,42 p.p., somando os 4,04% da carteira.

## Ano a ano

A tabela mês × ano (`monthly_cells`): cada mês mede do último fechamento do mês
anterior ao último do mês (o mês corrente, até hoje); o ano é a composição dos
meses.

- **Modo Ano**: a rentabilidade de cada mês e a do ano.
- **Modo Acumulado**: desde a primeira foto até o fim de cada mês (e do
  ano), `cota no fim do mês / primeira cota − 1`. Mostrado com uma casa (os
  números são maiores; duas casas não cabem no iPad em pé).
- **Índices nas mesmas janelas**: para cada mês da carteira, o CDI, o IPCA, o
  Ibovespa e o IFIX acumulados na janela daquele mês (e desde a primeira foto,
  no acumulado). Índice sem dado na janela (o IPCA do mês corrente) fica
  `null`, nunca zero; a tela diz até quando ele saiu.
- **Melhor e pior mês**: a maior e a menor rentabilidade mensal da série (no
  empate, o mês mais antigo), contando o mês corrente.
- **Meses positivos, negativos e no zero**: todo mês cai em uma das três.
- **Acima do índice**: em quantos meses a carteira rendeu mais que o índice na
  mesma janela, entre os meses em que o índice tinha dado (empate não conta).

É informação, não nota: nenhum mês é "bom" ou "ruim" fora do número.

### 12 meses móveis

A terceira visão do ano a ano ("Ano | Acumulado | 12 meses móveis") responde
"ganho do CDI de forma consistente, ou foi um mês bom?". Para cada fim de mês
com 12 meses fechados antes dele, a rentabilidade da carteira na janela é a
composição dos 12 meses da tabela, `Π (1 + mês) − 1`, e o CDI, a composição do
CDI nas mesmas janelas; a diferença é a composta do topo da tela,
`(1 + carteira) / (1 + CDI) − 1` (`features/performance/rollingCdi.ts`). Os
meses são contíguos (cada um começa no fechamento do anterior), então a
composição é a rentabilidade da janela pelo método de cotas.

- O primeiro mês da série começa na primeira foto (está pela metade) e não
  abre janela; a primeira janela termina no 13º mês.
- O mês corrente só fecha uma janela quando a série chega ao último dia dele.
- Janela com um mês sem CDI publicado fica de fora (nunca vira zero).
- O título conta as janelas acima do CDI ("Em 9 das últimas 12 janelas de 12
  meses, a carteira rendeu acima do CDI"; empate não conta). Com menos de 12
  janelas (24 meses de série) uma janela boa pesaria demais, e o título diz só
  o que o gráfico é.
- A diferença vai em %, não em p.p.: é a diferença composta, a mesma do
  "0,57% abaixo do CDI" da faixa do topo.

## Sinais vitais

No topo do Desempenho, uma faixa que responde "como a carteira está e para onde
está indo?" em um olhar. É a visão 10 da proposta de visões de saúde, e junta
as outras: não calcula nada novo, repete a conta de cada visão
(`features/performance/vitalSignsStory.ts`, componente em `VitalSigns.tsx`,
que recebe as consultas por props; `VitalSignsSection.tsx` as pede).

**Janela fixa de 12 meses**, qualquer que seja o chip da tela: a faixa é um
retrato do último ano, e as visões que ela resume (Risco, Carteira, Renda) têm
a janela de 12 meses como padrão. O link da Rentabilidade põe o chip em "12
meses" antes de rolar até o painel, para o gráfico mostrar o mesmo período do
número.

| Número | Conta (a mesma da visão) | Comparação escrita | Traço | Leva a |
|---|---|---|---|---|
| Rentabilidade | `/performance?period=12m`: `% do CDI` (`percentOf`); no negativo, o próprio retorno | diferença composta contra o CDI (`excessOver`), com seta e tom | curva da carteira | painel da rentabilidade (rola e põe o foco nele) |
| Volatilidade | `/risk?window=12m`: volatilidade da carteira | p.p. contra o Ibovespa (sem tom: o tamanho da oscilação não é bom nem ruim) | `rolling_volatility` | Risco |
| Queda desde o pico | `drawdown_series` de `/risk`: último ponto da carteira (`drawdownNow`) | "abaixo do pico de dd/mm/aaaa" e a maior queda da janela | `drawdown_series`, com o zero na escala | Risco |
| Distância da meta | `/history/allocation?period=12m`: Σ \|fatia − meta\| ÷ 2 no último mês com foto (`summedDistance`) | contra o primeiro mês, em palavras (sem seta em p.p.) | soma mês a mês | Carteira |
| Concentração | `/history/allocation`: 1 ÷ Σ peso² (`concentrationOf`) | contra o primeiro mês, em palavras | número mês a mês | Carteira |
| Renda de 12 meses | `/income/summary`: `total_12m` contra `total_prev_12m` | `Delta` em % (fica com o olho fechado, como na Renda) | `rollingTwelve` do `/income/history` mensal | Renda |

Nenhuma rota nova: a faixa pede `/performance`, `/risk`, `/history/allocation`,
`/income/summary` e `/income/history` com os mesmos parâmetros das telas de
origem, então o cache do TanStack é o mesmo e o número da faixa é o da visão
(os testes conferem cada um contra a tela dele).

**A frase do título** é montada pelas mesmas regras, sem nota nem semáforo:
"Em 12 meses, a carteira rendeu 96% do CDI, oscilou menos da metade do
Ibovespa e está 2,10% abaixo do pico; a Renda Fixa está 34,8 p.p. acima da
meta." A razão da oscilação usa as faixas do Risco (`volatilityRelation`); a
classe é a mais longe da meta no último mês com foto (a de `gapPhrase`). Cada
parte só entra se o dado existe. Série mais nova que um ano troca "Em 12
meses" por "Desde dd/mm/aaaa" (`periodPhrase`).

**Carteira nova** (dado faltando): o número que existe aparece e o que falta
vem escrito no lugar do outro ("A oscilação precisa de 20 pregões de série (há
12)", "O histórico aparece quando a carteira tiver fotos de dois meses
diferentes", "Sem metas por classe"), sem traço e sem quebrar a faixa. Uma
consulta que falha só afeta os números que dependem dela e oferece "Tentar de
novo". Enquanto a consulta não chega, o número é um esqueleto.

**Olho fechado:** o valor da renda sai pela máscara (`money.compact`), no texto
e no que o leitor de tela lê; a frase e os outros cinco números são percentuais,
p.p. e contagens, e ficam. Não há seta de R$ (a única seta em % é a da renda,
como no número do topo da Renda); distância da meta e concentração dizem o
sentido em palavras.

**Limites:** o número de distância da meta e o de concentração são os do último
mês com foto do `/history/allocation`, não os ao vivo da Carteira de hoje (a
diferença é a de um dia sem foto, e a visão da Carteira que os detalha usa a
mesma série). A meta é a de cada mês quando já está registrada, a de hoje
antes disso (`targets_recorded_from`).

## Conferência passo a passo

O caso fictício abaixo foi feito à mão e é conferido duas vezes: pela regra
pura (`domain/retro.rs`, `hand_computed_case`) e de ponta a ponta, com Postgres,
o `chart` do Yahoo falso (com o preço de WEGE3 já ajustado pelo desdobro) e as
rotas (`tests/retro.rs`).

**O livro** (março de 2025):

| Dia | Lançamento |
|---|---|
| D1, seg 03/03 | compra de 10 KNRI11 a R$ 100,00, taxa R$ 1,00; CDB fictício, saldo inicial de R$ 1.000,00 |
| D2, ter 04/03 | compra de 20 WEGE3 a R$ 40,00 |
| D3, qua 05/03 | KNRI11 paga R$ 10,00 de rendimento (líquido) |
| D4, qui 06/03 | WEGE3 desdobra de 1 para 2 (`split` de 20 cotas); o CDB rende R$ 5,00 (ajuste) |
| D5, sex 07/03 | venda de 5 KNRI11 a R$ 104,00, taxa R$ 0,50 |

**Os fechamentos.** KNRI11: 101, 102, 103, 103, 104. WEGE3, como o Yahoo
mostra depois do desdobro: 20,50, 21,00, 21,50, 22,00 — o real de D2 e D3 é o
dobro, 41 e 42.

**Cada dia.** Patrimônio (P), fluxo (F), proventos (R), custo da compra (C) e
a cota (`cota = (P − F + R − C) / cotas de ontem × P / (P − C)`; com
`cotas = P / cota` e sem compra, isso é a cota de ontem vezes
`(P − F + R) / P de ontem`):

| Dia | Patrimônio | Fluxo | Prov. | Cota |
|---|---|---|---|---|
| D1 | 10 × 101 + 1.000 = **2.010** | 10 × 100 + 1 + 1.000 = **2.001** | 0 | **1** |
| D2 | 10 × 102 + 20 × 41 + 1.000 = **2.840** | 20 × 40 = **800** (C = 20 × 41 − 800 = **+20**) | 0 | (2.840 − 800 − 20) / 2.010 × 2.840 / 2.820 = **1,0121026** |
| D3 | 10 × 103 + 20 × 42 + 1.000 = **2.870** | 0 | **10** | 1,0121026 × 2.880 / 2.840 = **1,0263576** |
| D4 | 10 × 103 + 40 × 21,50 + 1.005 = **2.895** | 0 (desdobro e ajuste não são dinheiro) | 0 | 1,0263576 × 2.895 / 2.870 = **1,0352980** |
| D5 | 5 × 104 + 40 × 22 + 1.005 = **2.405** | −(5 × 104 − 0,50) = **−519,50** | 0 | 1,0352980 × 2.924,50 / 2.895 = **1,0458476** |
| sáb, dom | 2.405 (preço de sexta) | 0 | 0 | 1,0458476 |

- Em D2 as 20 WEGE3 custaram R$ 800 e valem R$ 820 no fechamento: o preço anda
  sobre as cotas de ontem (KNRI11 de 101 a 102, o CDB parado:
  2.020 / 2.010) e o ganho da compra (+20) é de todo o dinheiro do dia
  (× 2.840 / 2.820). Em D1 a compra também foi abaixo do fechamento, mas D1 é
  a base (cota 1 por definição).
- Rentabilidade desde o início: `1,0458476 / 1 − 1` = **+4,5848%**
  (`(2.020/2.010) × (2.840/2.820) × (2.880/2.840) × (2.924,50/2.870) − 1`; o
  2.895 se cancela). Março de 2025 na tabela mês × ano: o mesmo +4,5848%; os
  meses seguintes, 0.
- Aplicado: 2.001 + 800 − 519,50 = **R$ 2.281,50**. Ganho de preço:
  2.405 − 2.281,50 = **R$ 123,50**. Proventos: **R$ 10,00**.
- Prova do ganho total (R$ 133,50): KNRI11 custou 1.001 e devolveu
  520 (as 5 que ficaram) + 519,50 (a venda) + 10 (o rendimento) = +48,50;
  WEGE3 custou 800 e vale 880 = +80; o CDB rendeu +5.

**Depois de mexer no passado** (o mesmo teste de ponta a ponta):

- a compra de WEGE3 de D2 corrigida para R$ 39,00: o fluxo de D2 vira 780, o
  custo da compra +40, e a cota de D2, `(2.020/2.010) × (2.840/2.800)`
  = 1,0193319; D1 não é tocado (a mesma foto, da mesma hora);
- o rendimento de D3 apagado: D3 fica só com o preço, e a cota de D5 vira
  `1,0193319 × (2.924,50/2.840)`;
- a venda de D5 apagada: D5 fica com 10 KNRI11, patrimônio 2.925 e fluxo 0;
- uma compra de KNRI11 em 28/02 faz a série começar em 28/02 (o fechamento
  desse dia é baixado para trás); apagada, a série volta a começar em D1 e o
  dia que sobrou some.

## Limitações

- **O livro precisa estar completo.** O que não está no livro não está na
  série: compra feita fora do Prumo e não lançada, desdobro não registrado
  (vira perda no dia do evento). A importação da B3 traz negociações e eventos
  desde ~2019, sem corretagem: a taxa da compra importada é zero.
- **Renda fixa por valor** só rende quando a pessoa lança o ajuste do saldo;
  sem isso, aparece parada. Não há indexador automático.
- **Ticker que mudou** (incorporação, troca de código): o Yahoo costuma ter o
  histórico só sob o código novo. Sem preço antes, o ativo entra na série no
  primeiro dia com preço, como fluxo.
- **Câmbio e cripto** usam o fechamento do dia do Yahoo quando ele já existe;
  às 19h o pregão do câmbio (até 23:59 GMT) ainda não fechou, e hoje vale a
  cotação do momento (o fechamento chega no dia seguinte e refaz o dia).
- O Yahoo não é fonte oficial (já é a fonte da cotação); o IFIX vem da B3. O
  S&P 500 em reais é o índice com os dividendos reinvestidos (`^SP500TR`),
  não um ETF como o IVVB11: a classe conta os proventos recebidos, e o índice
  de preço (`^GSPC`) a deixaria com a vantagem do dividendo (pouco mais de 1%
  ao ano). O dividendo do índice entra bruto; o investidor daqui recebe o
  dele com 30% retidos nos EUA, então a classe ainda sai um pouco abaixo por
  esse motivo.
- **S&P 500 e Bitcoin em reais** só aparecem como referência das classes de
  fora (Por classe). A API aceita os dois em `benchmarks` de
  `GET /performance`, mas a tela não os pede no gráfico da carteira: a pergunta
  dela é o CDI, e a escala de um bitcoin (dezenas de % para cima ou para baixo
  num ano) achataria a carteira e o CDI no desenho.
- **Por classe** usa a classe de hoje de cada ativo: ativo que mudou de classe
  leva o histórico inteiro para a classe nova. A série das classes é refeita a
  cada leitura (não fica gravada); numa carteira de muitos anos, "Tudo" é a
  leitura mais pesada da tela.
- **IFIX**: se a B3 mudar o formato da página de estatísticas, o índice para de
  andar (o que já está guardado fica) e o log diz `indice nao baixado`.
