# Projeção por cenários

Duas contas, as duas **cenário com premissas à vista e editáveis, nunca
promessa** (regra do produto: o Prumo informa, não recomenda; número nunca vem
de LLM):

1. **Objetivos com projeção** (Planejar › Objetivos): quando o patrimônio, o
   valor numa classe ou a renda mensal chega à meta, em três cenários, com a
   curva projetada e a faixa num gráfico.
2. **Renda projetada** (painel na tela Renda): a renda dos próximos 12 ou 24
   meses, por ativo e por tipo, em três cenários.

Código: a regra pura em `backend/src/domain/projection/` (`rates.rs` o caminho
de juro e inflação, `income.rs` a renda projetada, `goal.rs` a simulação dos
objetivos, `progress.rs` o progresso da meta de renda); o que lê o banco em
`backend/src/projection.rs`; a busca do Focus em `backend/src/focus.rs`; as
rotas em `http/objectives.rs` e `http/projection.rs`. Contrato em
[`api.md`](api.md#objetivos) e [`api.md`](api.md#renda-projetada-get-apiv1incomeprojection).

## Fonte: o Focus do Banco Central

A pesquisa Focus (o Banco Central pergunta ao mercado o que espera de inflação,
juro, câmbio…) é publicada pela API aberta **Olinda**, sem chave nem cadastro:

- `https://olinda.bcb.gov.br/olinda/servico/Expectativas/versao/v1/odata/ExpectativasMercadoAnuais`
  — IPCA no ano e **meta Selic no fim do ano**, do ano de hoje até uns quatro
  à frente;
- `.../ExpectativaMercadoMensais` — IPCA mês a mês, uns 24 meses à frente.

A busca pede só IPCA e Selic, só a mediana, só `baseCalculo = 0` (a janela de
30 dias de respostas que o relatório Focus usa) e 15 dias de pesquisas (cobre
feriado e atraso), e guarda a pesquisa **mais recente** de cada indicador.
Medido em 27/11/2026: duas consultas, uns 18 kB no total; a pesquisa mais nova
era de 19/11/2026. **A Olinda recusa `+` como espaço** no `$filter` (responde
`The types 'Edm.Boolean' and 'Edm.String' are not compatible`), por isso a
consulta vai montada à mão com `%20` (`focus::odata_query`).

- **Frequência:** uma tarefa em segundo plano confere de hora em hora e busca
  quando a última busca tem mais de 20 horas (uma vez por dia). Só com as
  fontes externas ligadas (`QUOTES_ENABLED`, como o resto).
- **Duas réplicas:** quem reivindica a vez em `focus_sync` (um `update`
  condicional, válido por 15 minutos) busca; a outra pula. A busca não segura
  conexão durante a rede; a gravação é uma transação curta com
  `pg_advisory_xact_lock`.
- **Falha não derruba nada:** a busca que falha devolve a vez e não apaga as
  medianas de ontem; a tela mostra a data da pesquisa que está no banco ("Focus
  do Banco Central, pesquisa de 19/11/2026"). Nenhuma requisição da tela espera
  a Olinda.
- **Banco:** `focus_expectations` (indicador, período anual ou mensal, o dia 1º
  da referência, a mediana em %, a data da pesquisa) e `focus_sync` (a última
  busca e a vez), migração `0026_projection.sql`.

O CDI e o IPCA **medidos** vêm da série que o Desempenho já guarda
(`index_history`, do SGS do Banco Central): o CDI de hoje (a taxa diária mais
recente, composta por 252 dias úteis), o CDI médio dos últimos 12 meses e o
IPCA dos últimos 12 meses publicados.

## O caminho de juro e inflação (`rates.rs`)

- **IPCA, mês a mês:** a mediana mensal do Focus; mês sem ela, a anual daquele
  ano em taxa mensal equivalente (`(1 + anual)^(1/12) − 1`); ano sem nenhuma,
  a de longo prazo (abaixo). Sem Focus, o IPCA dos últimos 12 meses medido;
  sem ele, a meta de inflação de 3% ao ano.
- **CDI, mês a mês:** o Focus dá a meta Selic esperada para o **fim** de cada
  ano. O CDI esperado em dezembro do ano `A` é essa meta menos **0,10 ponto**
  (o DI de um dia anda colado na Selic efetiva, que o Banco Central mantém
  0,10 abaixo da meta). Entre um dezembro e outro, o caminho é uma **reta mês
  a mês** que parte do CDI de hoje. Depois do último ano publicado, fica no
  último valor. Sem Focus, o CDI de hoje parado; sem CDI nenhum, a renda de
  papel não se mexe (e a tela diz isso).
- **Inflação de longo prazo** (a premissa padrão dos objetivos): a média
  geométrica das medianas anuais do IPCA dos anos **depois** do de hoje (o ano
  corrente já tem meses publicados). Exemplo fictício: 4,5% em 2027 e 4,0% em
  2028 → `√(1,045 × 1,040) − 1 = 4,25%`. Sem ano à frente, o último publicado.
- **O alvo dos próximos 12 meses do objetivo de índice** sai deste mesmo
  caminho, de hoje a 12 meses (`benchmark::Forward::of`): o CDI mês a mês
  composto em 21 dias úteis por mês (no "% do CDI", `k` vezes a taxa diária) e o
  IPCA por `ipca_factor(12)`. A resposta diz a fonte de cada lado
  (`cdi_source`, `ipca_source`) e a data do Focus. Sem CDI no caminho
  (`missing`), o objetivo de CDI fica sem retorno para empatar e sem conta de
  empate (`reason: "no_forward_cdi"`). Método em
  [`estrategias.md`](estrategias.md#ganhar-de-um-índice).

## Renda projetada (`income.rs`)

**Ponto de partida:** a estimativa da tela Renda — o que cada cota pagou em 12
meses, líquido do IR retido, vezes as cotas de hoje (`crate::income`, a mesma
conta, não uma segunda). O tipo do ativo sai da classe e, no FII, do tipo pelo
balanço da CVM (`sectors/cvm.rs`: dois terços em imóveis = tijolo, em
recebíveis = papel).

| Tipo | Partida (por mês) | Como anda no mês `k` (1 = o mês que vem) |
|---|---|---|
| FII de papel | os 12 meses | × `CDI do mês k ÷ CDI médio dos 12 meses que passaram` |
| FII de tijolo | os 12 meses | × IPCA acumulado do mês 1 ao `k` (o reajuste dos aluguéis) |
| FII híbrido, de fundos ou sem tipo | os 12 meses | parado |
| Ações | a média do habitual (até 5 anos) quando há; senão os 12 meses | parado |
| Exterior (ações, REITs, ETF, BDR) | a média do habitual quando há; senão os 12 meses | parado |

- **Por que o CDI dos 12 meses que passaram:** a renda dos últimos 12 meses do
  FII de papel foi paga com o CDI deles; a de amanhã, com o CDI de amanhã.
  Exemplo fictício: R$ 100 por mês, CDI médio de 14,6% nos últimos 12 meses,
  13,9% esperado no fim do período → no último mês, `100 × 13,9 ÷ 14,6 =
  R$ 95,21`.
- **Por que a média do habitual nas ações:** a soma de 12 meses de uma ação
  carrega o provento extraordinário ("acima do habitual" na Renda); a média de
  até 5 anos é o que ela costuma pagar. Os FIIs pagam todo mês e acompanham o
  juro e o aluguel de agora, então partem dos 12 meses.
- **Partida contra a estimativa:** a soma das partidas só é a estimativa da
  Renda quando nenhum ativo parte da média do habitual. A resposta traz a conta
  (`reconciliation`: a diferença da média e o que ficou fora da projeção) e a
  tela a escreve logo abaixo das barras, antes da tabela por tipo (tudo à
  vista: o cenário base no título, os outros dois no subtítulo, as barras, a
  conta por tipo e as premissas; recolhidos só "Por ativo" e "Trocar
  premissas"). A média do habitual é **líquida** pela mesma
  regra da estimativa (`estimate::asset_estimate`): o JCP sai pela parte de JCP
  dos 12 meses, com a alíquota da data de pagamento de cada anúncio da B3 (o
  histórico longo é do Yahoo, que não separa o JCP); 30% nos EUA; nada no BDR.
- **Calendário:** cada mês recebe o peso que o mesmo mês teve nos últimos 12
  (`Shape`, média 1): pelo dia de pagamento quando a B3 o informa, senão pela
  data ex. A ação que paga em maio e novembro continua pagando em maio e
  novembro; o total do ano não muda.
- **Cenários:** o pessimista e o otimista saem do base por `(1 ∓ amplitude)^(k/12)`
  no mês `k` — a amplitude é uma taxa ao ano (padrão: 2 pontos) e a distância
  entre os cenários cresce com o tempo. Uma regra só para todos os tipos:
  "cada renda cresce a amplitude a menos (ou a mais) por ano que no base".
- **Premissas editáveis na tela:** o CDI e o IPCA do período inteiro (uma taxa
  só, no lugar do Focus) e a amplitude; o horizonte é 12 ou 24 meses. Nada é
  gravado: vai na consulta.

**Limites, escritos:** a conta trata toda a renda do FII de papel como
proporcional ao CDI (CRI atrelado ao IPCA ou com spread alto muda menos); o
reajuste do tijolo é anual por contrato e aqui se espalha mês a mês; vacância,
inadimplência, emissão e venda de imóvel não entram; os proventos já anunciados
não substituem a projeção (estão em "Próximos pagamentos").

## Objetivos com projeção (`goal.rs`)

A simulação é mês a mês, **em reais de hoje** (poder de compra de hoje), com as
taxas anuais convertidas em mensais equivalentes:

```text
valor[m] = valor[m−1] × (1 + taxa)^(1/12) + aporte
  taxa   = real                              (reinvestindo os proventos)
         = (1 + real) / (1 + rendimento) − 1 (sem reinvestir: só o preço)
renda[m] = renda[m−1] × (1 + crescimento)^(1/12)
         + (aporte + (reinveste ? renda[m−1] : 0)) × rendimento / 12
```

- `real` é a rentabilidade real **total** (com os proventos dentro, como a cota
  do Desempenho). Quem retira os proventos todo mês fica só com o preço: a
  total descontado o rendimento.
- O aporte é constante em reais de hoje (sobe com a inflação em reais
  correntes).
- A renda de partida é a estimativa da Renda (da classe, no objetivo de
  classe); cresce pelo crescimento real dos proventos e pelo que o dinheiro
  novo compra de renda ao rendimento líquido da carteira de hoje.

**O que cada objetivo mede:** patrimônio e classe, o valor; a meta de renda, a
renda média do mês (modo `average`) ou o **piso** (modo `floor`): o menor mês
dos 12 seguintes, cada mês com o peso do mesmo mês no ano da carteira (o
calendário da Renda projetada, ponderado pela renda de cada ativo). No piso, a
meta só chega quando o pior mês chega; se a carteira de hoje tem um mês sem
provento nenhum, o piso fica em zero e a resposta diz que não chega.

**Duas leituras da meta, as duas na resposta:**

- **em reais de hoje** (`today`): o número com o poder de compra de hoje. É a
  leitura **do título** na tela (decisão do dono de 2026-12-04, proposta de
  metas § 7, 5): "a meta chega em jan/2040" quer dizer R$ 1 milhão de hoje.
- **em reais da época** (`nominal`): o número digitado como número fixo. Em
  reais de hoje ele encolhe com a inflação: `meta ÷ (1 + inflação)^(m/12)`.
  Vai **ao lado** do título ("em reais da época, out/2035"). O campo
  `projection` da API continua sendo esta leitura, por compatibilidade; a tela
  lê `scenarios.base.today`.

A data é o primeiro mês em que o que o objetivo mede chega à meta (até 100
anos). `reached` quando o mês de hoje já chega (na meta de renda, pela
estimativa: a conquista só vale com o recebido); `unreachable` quando a
conta **estaciona** abaixo da meta ou quando a distância até ela não diminui
em 100 anos (nada faz a conta andar); `beyond` quando chega, mas depois de 100
anos.

**A conta que estaciona** (`goal::ceiling`). As duas medidas seguem
`x[m] = a·x[m−1] + b` com `b ≥ 0`: o valor com `a = 1 + i` (a taxa real
mensal) e `b` = aporte; a renda com `a = 1 + g_m + (reinveste ? y/12 : 0)` e
`b = aporte × y/12`. Com `a < 1` (rentabilidade real negativa, proventos
encolhendo) a sequência converge para `b ÷ (1 − a)` sem nunca passar dele, e o
maior valor que ela alcança é `max(x[0], b ÷ (1 − a))`; com `a = 1` e `b = 0`, ou
partindo de zero sem aporte, fica parada em `x[0]`; no resto, cresce sem limite.
No piso, o teto é o da renda × o peso do pior mês do calendário (o menor mês
de uma janela de 12 nunca passa dele). Se o teto fica abaixo da meta em reais de
hoje (na leitura `today`, ou na `nominal` com inflação ≤ 0, quando a meta não
encolhe), a resposta é `unreachable` com o teto em `ceiling` ("a conta estaciona
em R$ X, abaixo da meta"), em vez de `beyond` ("leva mais de 100 anos"), que
prometia uma data que não existe. Exemplo fictício, o que acontece depois de um
ano ruim (a premissa padrão é a rentabilidade de 12 meses): R$ 250.000, R$ 2.400
por mês, −8% real ao ano → o valor converge para `2.400 ÷ (1 − 0,92^(1/12)) =
R$ 346.601,30`; a meta de R$ 1 milhão nunca chega (teste
`a_stalled_path_is_unreachable`). Na leitura `nominal` com inflação positiva a
meta encolhe em reais de hoje e pode chegar ao teto: aí a data existe e vale.

**Cenários:** o pessimista e o otimista somam `∓ amplitude` à rentabilidade
real e ao crescimento dos proventos (padrão: 2 pontos ao ano). O valor só
depende da primeira e a renda só do segundo, então o otimista nunca chega
depois do base (testado por propriedade). O aporte, a inflação e o rendimento
são os mesmos nos três.

**A curva:** do mês de hoje até a data mais distante entre o base e o
pessimista (nas duas leituras) e o prazo guardado, mais um ano, de 2 a 50 anos
(20 sem data nenhuma), com até ~120 pontos; cada ponto traz os três cenários nas
duas leituras. O prazo é um traço em pé com o mês escrito. A tela troca a
leitura num botão (reais de hoje primeiro), e em cada uma a meta é uma linha
reta: o cruzamento é a data daquela leitura, marcado com um ponto e o mês (a
data vem da resposta, não de uma conta da tela sobre os pontos, que vêm de
`step` em `step` meses).

### As premissas e os padrões

Cada premissa é **editável por objetivo** (nulo = o padrão) e a resposta traz
o valor usado e de onde veio:

| Premissa | Padrão | De onde vem o padrão |
|---|---|---|
| Aporte por mês (reais de hoje) | o dinheiro novo do livro | a média do **dinheiro novo** dos últimos 12 meses (abaixo), da classe no objetivo de classe |
| Rentabilidade real ao ano | a do Desempenho, real | a rentabilidade da carteira em Desempenho (cotas, 12 meses, anualizada, com 6 meses de série pelo menos), descontado o IPCA medido no mesmo período (`(1 + n) ÷ (1 + i) − 1`); sem série, o CDI menos 15% de IR descontada a inflação padrão — o CDI que o **Focus** espera no fim do último ano publicado (meta Selic − 0,10) ou, sem Focus, o de hoje; sem nada, 4% ao ano (convenção do Prumo, não previsão) |
| Inflação ao ano | Focus | a inflação de longo prazo do Focus (acima); sem Focus, o IPCA dos últimos 12 meses; sem ele, a meta de 3% |
| Reinvestir os proventos | sim | — |
| Crescimento real dos proventos ao ano | 0% | sem crescimento real: os proventos só acompanham a inflação |
| Rendimento do dinheiro novo ao ano | o da carteira; na meta de renda, o do caminho balanceado | a renda estimada da Renda × 12 ÷ o valor de hoje (da classe no objetivo de classe; classe vazia, o da carteira). Na meta de renda, a base do cenário (abaixo, "A meta de renda pela média de até 5 anos") |
| Amplitude dos cenários | 2 pontos ao ano | — |

**A reserva pelo CDI usa o Focus** (`ReturnSource::CdiFocus`, `Focus::long_run_cdi`).
Quando a carteira ainda não tem 6 meses de série, a rentabilidade padrão é a da
renda fixa: CDI líquido de 15% de IR, descontada a inflação. O CDI de hoje,
parado por até 100 anos, é premissa frágil: a Selic de um ciclo alto não dura o
prazo de um objetivo. Por isso o padrão usa o CDI que o Focus espera no fim do
**último ano** que ele publica (a meta Selic daquele ano menos 0,10 ponto, a
mesma folga do caminho do CDI acima) e só cai no CDI de hoje sem Focus no banco.
Exemplo fictício (R$ 250.000 → R$ 1 milhão, R$ 2.400 por mês, inflação de
4,25%): CDI de hoje de 14,89% → 12,66% líquido → **8,06% real**, 123 meses; com
a Selic de 10% no último ano do Focus → CDI de 9,9% → **4,0% real**, 174 meses.
A tela diz o ano ("o CDI que o Focus do Banco Central espera para o fim de 2029").

**O aporte médio é dinheiro novo, não compra bruta** (`average_new_money` em
`domain/objectives.rs`, os fluxos em `Store::contribution_flows`):

```text
dinheiro novo = Σ compras − Σ retiradas − (reinveste ? Σ proventos : 0)
aporte médio  = max(dinheiro novo, 0) ÷ meses
```

- **Compras**: o lançamento `buy`, valor mais taxas no câmbio do lançamento.
  Saldo inicial, bonificação, ajuste e transferência entre carteiras não são
  dinheiro que a pessoa pôs.
- **Retiradas**: venda e resgate (valor menos taxas) e amortização, os mesmos
  fluxos do Desempenho, mais o provento do tipo amortização (devolve capital;
  o que já tem a amortização do livro no mesmo ativo e dia não conta duas vezes).
- **Proventos**: os líquidos recebidos, pela data de pagamento, sem a
  estimativa. Só saem da conta com "reinvestir" ligado (o padrão): aí a
  rentabilidade real é a **total**, com o provento dentro (a cota do
  Desempenho), e a compra feita com ele não pode contar de novo como aporte.
  Sem reinvestir, a conta do valor já tira o rendimento da taxa e o provento
  não é descontado.
- **Meses**: o que caiu nos últimos 12 meses ÷ os meses desde a primeira compra
  (de 1 a 12, em meses de 30 dias arredondados para cima). Piso em zero: quem
  tirou mais do que pôs tem aporte zero (a projeção não modela retirada).

Por que: somar compras brutas conta como dinheiro novo o giro (vendeu X,
comprou Y) e o provento reinvestido, que a rentabilidade total já conta. No
contraexemplo fictício, carteira de R$ 200.000 com R$ 24.000 do bolso no ano,
R$ 12.000 de proventos reinvestidos e uma troca de R$ 24.000: o livro tem
R$ 60.000 de compras (**R$ 5.000 por mês**), mas o dinheiro novo é **R$ 2.000
por mês** (R$ 3.000 sem reinvestir). Para R$ 1 milhão em reais de hoje a 5%
real, isso é **110 meses contra 190**: a média bruta prometia a meta quase sete
anos antes. Teste: `new_money_is_buys_minus_sells_minus_income` e a
propriedade "trocar um ativo por outro de mesmo valor não muda o aporte médio".

Faixas aceitas (as mesmas do `check` da tabela): rentabilidade de −50% a 50%,
inflação de −10% a 50%, crescimento de −50% a 50%, rendimento de 0% a 50%,
amplitude de 0 a 20 pontos.

**A premissa de rentabilidade passou a ser real.** Até a migração `0026` a
premissa informada (`expected_return`) era nominal. A migração a converte
descontando o IPCA dos 12 últimos meses que o banco tem (a mesma série do
Desempenho): `real = (1 + nominal) ÷ (1 + ipca_12m) − 1`, e troca a coluna por
`real_return`. Sem os 12 meses de IPCA no banco não há como converter, e a
premissa volta ao padrão (testado com banco nas migrações anteriores e dado
fictício: `tests/projection.rs`).

### Exemplo fictício

Patrimônio de R$ 250.000, meta de R$ 1.000.000, aporte de R$ 2.400 por mês,
rentabilidade real de 5%, inflação de 4%, reinvestindo, amplitude de 2 pontos,
hoje em nov/2026:

| Cenário | Em reais da época | Em reais de hoje |
|---|---|---|
| Otimista (7% real) | nov/2034 (96 meses) | dez/2037 (133) |
| Base (5% real) | out/2035 (107 meses) | jan/2040 (158) |
| Pessimista (3% real) | dez/2036 (121 meses) | fev/2043 (195) |

Meta de renda de R$ 3.000 por mês (média), partindo de R$ 1.000 por mês de
renda estimada, aporte de R$ 2.000, rendimento de 8% ao ano, reinvestindo, sem
crescimento real: base em nov/2031 (60 meses) em reais da época e abr/2033
(77) em reais de hoje; faixa de jul/2031 (otimista, 2% de crescimento real) a
mai/2032 (pessimista, −2%).

### A meta de renda é um objetivo

A meta de renda mensal (`kind = monthly_income`; pode haver várias, que são
degraus, ver "Degraus e conquistas" abaixo) aparece em
`GET /objectives` com a projeção e as premissas e se edita por
`PATCH /objectives/{id}` (o modo `income_mode`, a meta, as premissas); a tela
Renda continua com `/income/goal`, que agora diz o `mode`. O progresso, nos
**dois** modos, usa o recebido dos 12 meses **fechados** antes do mês de hoje
(o mês corrente ainda tem pagamento por vir): na **média**, a soma deles ÷ 12;
no **piso**, o menor deles. Sem nada recebido neles, a estimativa da Renda (na
média) ou ela × o peso do pior mês do calendário da carteira (no piso),
marcada como estimativa.

Por que fechados também na média: a janela antiga terminava no mês de hoje. No
começo do mês ele ainda não recebeu quase nada e o mesmo mês do ano passado já
saiu da janela, e o progresso virava uma serra de até 1/12. Exemplo fictício,
R$ 500 todo dia 15: no dia 4, 11 pagamentos, média **R$ 458,33** (91,7% da
meta); no dia 20, **R$ 500,00**; no dia 4 do mês seguinte, R$ 458,33 de novo.
Pelos meses fechados é R$ 500,00 o mês inteiro (teste
`income_average_ignores_the_open_month`, em `progress.rs`). "Recebido em 12
meses" e a média mensal do topo da Renda continuam com o mês de hoje: o que
mudou é só o número da meta. Só o recebido conquista a meta, nos dois modos. Trocar o modo
apaga a data de conquista (o que a meta mede mudou), como trocar o valor.

O impacto do aporte (`POST /objectives/impact`, no Aportar) usa a mesma
simulação (cenário base, nas duas leituras: `projection_today` no título,
`projection` em reais da época ao lado) e cobre só os objetivos de valor: a
renda que o aporte soma já está no plano.

## Quanto falta e o aporte para o prazo (`need.rs`)

A conta inversa da data: dado um **prazo** (o mês guardado no objetivo,
`target_date`, ou um mês "só para ver" na consulta), quanto aportar por mês
para chegar lá. Rota `GET /objectives/{id}/need` ([`api.md`](api.md)).

**Quanto falta** (`need::missing`), sempre em reais de hoje no título: a meta
menos o ponto de partida, no centavo, para cima, e nunca negativo. No valor e
na classe, o ponto de partida é o valor de hoje. Na renda é o **recebido** nos
12 meses fechados no modo da meta (decisão do dono, 2026-12-04, abaixo): o
`missing` de `GET /objectives`. A capacidade do cenário (`income_capacity`,
pela média de até 5 anos e pelos 12 meses) vem ao lado como previsão, e é dela
que saem o capital e o aporte para o prazo. Com prazo, ao lado, a leitura da
época: a meta como número fixo trazida a reais de hoje no mês do prazo,
`meta ÷ (1 + inflação)^(n/12)`, menos o mesmo ponto de partida.

**O aporte para o prazo** (`need::required_contribution`) é o **menor centavo
por mês** com que a simulação de cima chega à meta até o mês `n` do prazo, num
cenário e numa leitura. Sai por **busca binária no centavo sobre a mesma
simulação** de `months_to` (`need::least_contribution`: dobra o aporte até
chegar e divide o intervalo ao meio; a mesma busca que Estratégias roda no piso
com dois calendários), não pela fórmula fechada: assim o número é coerente, por construção, com
a data que a tela mostra, nos três modos (valor, renda média e piso). As
fórmulas fechadas ficam como oráculo dos testes:

```text
valor  A(n) = (VF_n − P0·(1+i)^n)·i ÷ ((1+i)^n − 1)          (i = 0: (VF_n − P0)/n)
renda  A(n) = (M_n − I0·a^n)·(a − 1) ÷ (a^n − 1) × 12 ÷ y     a = 1 + g_m + ρ·y/12
       VF_n, M_n = a meta (reais de hoje) ou a meta ÷ (1+π)^(n/12) (reais da época)
```

Garantias (testadas por propriedade): com o aporte da resposta a meta chega
até o prazo e com um centavo a menos não chega; prazo maior nunca pede mais; o
otimista nunca pede mais que o base, nem o base mais que o pessimista; a busca
é a fórmula fechada no centavo de cima. Zero quer dizer "chega no prazo sem
aporte novo"; `already_enough`, que o aporte das premissas já basta. Não há
aporte quando a meta de renda tem rendimento do dinheiro novo zero
(`no_yield`), quando o piso tem um mês que a carteira nunca paga
(`uncovered_month`) ou acima de R$ 10^15 por mês (`out_of_reach`). Prazo no mês
de hoje ou antes é erro (`deadline_in_the_past`). "N vezes o seu aporte"
(`times_average`) é o aporte do base sobre o das premissas.

Exemplo fictício (o mesmo de cima: R$ 250.000 → R$ 1 milhão, 5% real, inflação
de 4%, amplitude de 2 pontos), em reais de hoje: para 60, 120 e 180 meses, a
conta pede **R$ 10.041,18**, **R$ 3.840,15** e **R$ 1.813,54** por mês. Para
120 meses: R$ 4.761,79 no pessimista (3%) e R$ 2.971,11 no otimista (7%); em
reais da época (a meta vira R$ 675.564,17 de hoje), R$ 1.738,38 no base. Na
renda (R$ 180 de partida, meta de R$ 500, rendimento de 9,6%, reinvestindo),
36 meses pedem **R$ 783,19** por mês (R$ 1.447,01 a 6%; R$ 606,53 em reais da
época, com inflação de 4,25%); com R$ 783,18, a meta chega em 37 meses
(testes `net_worth_months_and_payment`, `payment_by_scenario_and_reading`,
`contribution_for_a_deadline_is_the_least_that_arrives`).

**E se as premissas forem outras** (`need::sensitivity`, `eta_by_contribution`):
a mesma conta, no cenário base e em reais de hoje, com outra taxa e com outro
aporte, lado a lado com a da pessoa (a linha dela marcada). No patrimônio e na
classe varia a **rentabilidade real** (0, 2, 4, 6 e 8% e a premissa): no
exemplo, o aporte para 120 meses vai de R$ 6.250,00 (0%) a R$ 5.243,35,
R$ 4.294,19, R$ 3.399,26 e R$ 2.555,29 (8%), e a data com R$ 2.400 de 313 a 124
meses (teste `sensitivity_table`). Na renda a rentabilidade não muda a conta;
varia o **rendimento do dinheiro novo** (4, 6, 8, 10 e 12% e a premissa), com o
capital à vista para a meta ao lado: `12 × falta ÷ rendimento`, no centavo para
cima (R$ 500 de meta, partindo de R$ 180, a 9,6%: R$ 40.000,00; teste
`missing_capital_uses_todays_capacity`); no piso, pela fórmula do piso
(`need::capital_for_floor`, a mesma de Estratégias) com o calendário da
carteira, que dá a renda média que põe o pior mês na meta. A segunda tabela é a data com 0,5, 1, 1,5 e 2 vezes o aporte
de hoje. A tabela não diz qual taxa vai acontecer: mostra quanto a resposta
depende dela.

O prazo da consulta não grava nada: a tela troca o mês "só para ver" e grava
com "Guardar este prazo" (`PATCH /objectives/{id}` com `target_date`), em
Objetivos e em Estratégias, que usa o mesmo prazo guardado quando a consulta
não traz outro. O prazo
fica na coluna `objectives.target_date` (migração `0056`, só expande: o dia 1
do mês, opcional).

## Calculadoras

Em **Planejar**, uma página por calculadora (`frontend/src/features/calculators/`),
quatro contas puras, feitas **no navegador** (a regra em `frontend/src/lib/calculators.ts`,
com teste; nenhum dado vai ao servidor). Todas são **cenário com premissas à vista
e editáveis**, rotuladas assim na tela, nunca promessa. O que vem pré-preenchido é o
patrimônio (`GET /portfolio`), o aporte médio (`GET /objectives`,
`defaults.monthly_contribution`: o mesmo dinheiro novo dos objetivos, acima, uma
definição só; antes as calculadoras somavam os aportes registrados ÷ 12, outro
número para a mesma pergunta) e o rendimento líquido da carteira (`GET /objectives`,
`defaults.income_yield_percent`); a pessoa troca qualquer um, e o que ela trocou
deixa de seguir o pré-preenchimento. Cada página tem por título a pergunta que
a calculadora responde ("De quanto é a sua reserva de emergência?") e o
**resultado como primeiro painel**, com o título-conclusão (a resposta), antes das
premissas: no celular, a resposta fica acima da dobra. O termo da conta (juros
compostos, rendimento em proventos, número mágico; CDI e Selic na reserva) leva
`Term`. Todo R$ e quantidade passa por
`useMoney()`: com o olho fechado a tela mostra a máscara (os campos mostram a
máscara fora do foco), inclusive para o leitor de tela.

### Juros compostos

`taxa mensal = (1 + taxa anual)^(1/12) − 1`; o que a pessoa já tem rende desde o
início e cada aporte entra **no fim do mês**:
`saldo(n) = P·(1 + i)^n + A·((1 + i)^n − 1) ÷ i` (com `i = 0`, `P + A·n`). Com uma
meta, o tempo até ela é o menor `n` com `saldo(n) ≥ meta` (a fórmula com logaritmo
dá a primeira estimativa, e a conta confere o mês para não errar na borda; até 100
anos, depois "não chega"). Sem meta, o saldo no horizonte (1 a 60 anos). A tabela
mostra ano a ano o que a pessoa pôs, os juros e o saldo (todos os anos até 15; depois
de 5 em 5 e o último). Sem imposto, taxa nem inflação: use a taxa acima da inflação
para ler em reais de hoje. Exemplo fictício: R$ 1.000.000, sem aporte, a 8% ao ano,
para R$ 2.000.000: `ln 2 ÷ ln 1,08 = 9,006 anos`, ou 9 anos e 1 mês.

### Reserva de emergência

Abre com um gasto de exemplo de R$ 5.000 por mês (como a renda de exemplo da
calculadora de renda), para a página já responder; o campo é da pessoa.
`meta = gasto mensal × meses`; `falta = max(0, meta − o que já guardou)`; o tempo
para completar é `⌈falta ÷ o que separa por mês⌉` (sem rendimento, que só encurtaria).
Os meses são 3, 6 ou 12 (ou um número seu); 3 a 6 meses é a referência comum de
quem tem renda fixa e 6 a 12 de quem tem renda variável, dito como referência, não
regra. **Onde guardar** é informação neutra: o que costuma importar (liquidez, risco
de perda baixo, rendimento que acompanha o CDI ou a Selic) e os instrumentos que
costumam reunir isso (Tesouro Selic, CDB com liquidez diária, fundo DI ou conta
remunerada), sem apontar um e dizendo "informação, não recomendação".

### Renda com proventos

`patrimônio necessário = renda por mês × 12 ÷ rendimento ao ano`. O rendimento é
**premissa da pessoa** (proventos de 12 meses ÷ patrimônio; começa no rendimento
líquido que a carteira de hoje mede, ou 8% se não houver, e é editável), e a tela
mostra a mesma renda a outros rendimentos lado a lado (4, 6, 8, 10 e 12%, mais o
escolhido). Também diz quanto o patrimônio de hoje já paga e o que falta. Exemplo
fictício: R$ 5.000 por mês a 8% ao ano pedem R$ 750.000.

### Várias carteiras

Objetivo é de uma carteira ou de "Todas" (resposta 5 do dono). O de uma
carteira é medido sobre ela (patrimônio, classe, renda, a média de aporte dos
últimos 12 meses e a rentabilidade do Desempenho dela); o de "Todas" sobre a
soma das carteiras não arquivadas (a cota de "Todas" e as compras de todas).
A tarefa diária apura cada carteira e o "Todas" de cada pessoa. A meta de
renda mensal é uma por alcance.

### Número mágico de FII

`número mágico = ⌈preço da cota ÷ rendimento por cota de um mês⌉`: com tantas
cotas, o rendimento de um mês paga uma cota nova. A conta é em **inteiros** (preço e
rendimento ×10⁶), porque em ponto flutuante `0,07 ÷ 0,01` dá `7,000000000000001` e o
teto, 8. Com as cotas da pessoa: `faltam = max(0, número − cotas)` e
`custo = faltam × preço`. A frase é um fato ("Você tem 10 cotas; faltam 140 cotas
para o rendimento do mês comprar uma cota, que ao preço informado custariam R$
19.880,00"), nunca uma sugestão de compra. Exemplo fictício: cota de R$ 142,00 e
rendimento de R$ 0,95 → 150 cotas.

Dois lugares:

- **Folha do FII** (`MagicNumberSection`, recebe `symbol` e a classe, só aparece em
  FII): os números vêm de `GET /fii/magic-number?symbol=` (a última cotação guardada, o
  último rendimento por cota do histórico de proventos do Yahoo, em reais, bruto, e as
  cotas da pessoa). Sem preço ou rendimento guardados, a seção diz isso.
- **Calculadora**: escolhe um FII da carteira (o preço, o último rendimento e as
  cotas já preenchidos) ou digita os valores; **preço, rendimento e cotas são
  editáveis**, e trocar de fundo larga o que foi editado.

O "último rendimento" é o da data ex mais recente do histórico (o do mês, bruto, por
cota): a tela diz a data ex, e quem quiser outro mês troca o valor.

## A meta de renda pela média de até 5 anos

A meta de renda parte da **capacidade do cenário**, e o dinheiro novo rende o
do caminho balanceado nessa mesma base. É a mesma conta da tela Estratégias
([`estrategias.md`](estrategias.md)). Os 12 meses vão sempre ao lado.

- **Renda de partida** (`assumptions.starting_income`): `I0`, a renda média
  por mês da carteira de hoje pela média de até 5 anos de cada ativo, com o
  líquido de hoje. `starting_income_12m` é a mesma conta pelos 12 meses.
- **Rendimento do dinheiro novo** (`income_yield_source: "scenario"`), quando
  a pessoa não informou:
  - com metas por classe e a meta ainda longe: `12 × (meta − I0) ÷ x*`, onde
    `x*` é o capital do balanceado;
  - com a meta já alcançada: o rendimento de um aporte da premissa;
  - sem metas por classe ou sem capital: o da carteira de hoje,
    `12 × I0 ÷ patrimônio`.

  `income_yield_12m_percent` é a mesma conta pelos 12 meses. O rendimento
  informado vale para as duas bases.
- **Piso**: o calendário da carteira (`Measure::IncomeFloor`) passa a ser o do
  cenário, ou seja, o que cada mês paga, escalado para a média.
- `GET /objectives` ganha `income_capacity`: as duas bases, o piso e o mês
  dele, os 12 meses, o que faltaria no modo da meta pela previsão, se as bases
  diferem mais de 10% (`bases_diverge`), e os ativos marcados `stopped`,
  `history_pending`, `insufficient_history`, `never_paid` ou sem fonte. O
  `missing` do objetivo é o do recebido (abaixo).

Por que: com a renda de partida pelos 12 meses e o capital pela média, o mesmo
objetivo teria dois pontos de partida conforme a tela. Um ano bom (ou ruim)
mudaria a data da meta sem nada ter mudado na carteira. A média de até 5 anos
amortece isso, e os 12 meses ficam à vista quando as duas diferem.

O **progresso** da meta (o recebido dos 12 meses fechados) e a conquista não
mudam: só o recebido conquista.

## O objetivo de renda conta pelo recebido (decisão do dono, 2026-12-04)

Caso que levou à decisão: uma meta de renda pela média, já coberta pela
estimativa (a média de até 5 anos × as cotas de hoje), mas não pelo recebido. A
tela dizia "a carteira já paga a meta" enquanto o recebido ainda não tinha
chegado, porque parte das cotas era recente: elas não estavam na carteira
quando os proventos dos 12 meses foram pagos.

- **O número do objetivo é o recebido.** "Faltam R$ X" e o título vêm do
  recebido nos 12 meses fechados (na média, a soma ÷ 12; no todo mês, o menor
  mês recebido). É o mesmo número que marca a conquista. Em Objetivos,
  Estratégias, Aportar e Renda.
- **A estimativa é previsão, numa linha de baixo e no condicional.** "Os ativos
  de hoje, pelo que pagaram por cota, pagariam R$ X por mês (12 meses: R$ Y);
  o recebido ainda não chegou lá porque parte das cotas de hoje ainda não
  estava na carteira quando os proventos dos 12 meses foram pagos."
- **Capital e aporte ficam na previsão**, porque é ela que dinheiro novo muda,
  e a frase diz as duas leituras sem contradição: "Pelo recebido faltam
  R$ 52,30 por mês; os ativos que você já tem pagariam R$ 1.120,00 pela média,
  então nenhum capital a mais é preciso; o recebido passa da meta em
  mai/2027."
- **Nunca "já atingiu", "já paga a meta" ou "meta alcançada"** antes do recebido
  chegar, inclusive no "Seus objetivos" do Aportar ("Com este aporte, a
  previsão passa da meta; o objetivo é marcado quando o recebido nos 12 meses
  fechados chegar lá").
- As tabelas "e se" (rendimento e aporte) dizem que a conta **parte acima** da
  meta, com a cauda "é a previsão pelos ativos de hoje, e o objetivo é marcado
  quando o recebido chegar lá"; a célula curta da data é "parte acima" (antes
  "já" / "já chega"), em qualquer objetivo. As linhas da previsão mostram a
  folga como a capacidade menos a meta (o `missing` da capacidade é preso em
  zero), e o aviso das duas bases fala em previsão ("faltariam R$ X").

### Quando o recebido chega (`received_eta`)

Com a previsão na meta e o recebido abaixo, a data do objetivo não é a da
projeção (que já parte acima), e sim a do **recebido**
(`progress::received_reaches`):

```text
janela = o recebido de verdade nos 12 meses fechados, do mais velho ao mais novo
para m = 0, 1, …, 11 (o mês de hoje e os seguintes):
    a janela perde o mês mais velho e ganha o calendário das cotas de hoje
    naquele mês do ano (months, ou months_12m, × cotas: o Book já soma)
    se a média da janela (ou o menor mês, no todo mês) ≥ meta: chega no mês m
```

Exemplo fictício (teste `received_reaches_the_target_when_todays_calendar_fills_the_window`):
recebeu R$ 300 por mês nos 12 fechados, as cotas de hoje pagam R$ 600 todo
mês, meta de R$ 500 pela média: (4 × 300 + 8 × 600) ÷ 12 = 500 no oitavo mês
contando o de hoje. No todo mês, só quando a janela inteira for das cotas de
hoje (o 12º). A conta roda nas duas bases (`month` pela média de até 5 anos,
`month_12m` pelos 12 meses), sem aporte: é o que os ativos que a pessoa já tem
entregam. Se a previsão não cobre a meta, nenhum mês chega em 12 e o campo da
base fica `null`: vale a projeção com aporte de sempre. Um pessimista e um
otimista não entram: o calendário já é o da base escolhida, e as duas bases
estão à vista.

### Degraus e conquistas

Vários objetivos do mesmo tipo (também de renda) são **degraus**, do menor
valor para o maior (R$ 500, depois R$ 1.000), cada um com o seu "faltam" e a
sua conquista. A Renda mostra o **próximo** (a menor meta ainda não
conquistada; com todas conquistadas, a maior) e a lista de todos
(`goal_steps`); `PUT /income/goal` muda só o próximo. O objetivo conquistado
guarda o recebido do dia da conquista (`received_at_achievement`), pelo livro.

