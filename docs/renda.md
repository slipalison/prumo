# Renda: histórico flexível e mapa de calor

A tela Renda responde "quanto minha carteira paga?". Este documento é do
painel **Histórico**: o livro de proventos somado do jeito que a pessoa escolhe
(barras), o **mapa de calor** mês × ano em reais, DY e yield on cost, e o **ano
por mês** (os mesmos reais do mapa, só os números) e os **12 meses móveis** —
quatro visões do mesmo painel, escolhidas no seletor do cabeçalho. A estimativa de 12 meses, a média
de 5 anos, "Quem pagou" e os próximos pagamentos estão em
[proventos-automaticos.md](proventos-automaticos.md), § 9; o desenho, em
[design.md](design.md), Renda.

Código: regra em `backend/src/domain/income_history.rs` e
`backend/src/domain/income_history/heatmap.rs`, rotas em
`backend/src/http/income_history.rs`, leitura do patrimônio médio em
`backend/src/store/income_history.rs`; tela em
`frontend/src/features/income/IncomeHistory.tsx`, `HistoryBars.tsx` e
`IncomeHeatmap.tsx`. Contrato em [api.md](api.md#histórico-e-mapa-de-calor).
Nenhuma fonte externa nova: tudo sai do livro de proventos, do livro de
lançamentos, das fotos diárias do Desempenho e da classificação setorial que a
Saúde já guarda.

O Prumo **informa, não recomenda**: o painel mostra o que entrou e quanto isso
é do patrimônio e do custo; não diz o que comprar.

## 1. O que entra

Todo provento do livro (`income_events`): lançado à mão, importado da B3 e o
automático. Recebido ou a receber, sempre pela **data de pagamento** contra o
dia de hoje no Brasil, qualquer que seja a data do agrupamento.

### Líquido ou bruto

O valor é o **gravado em cada provento**. O líquido de cada um já seguiu, quando
foi gravado, a mesma regra da estimativa (`domain::income::default_withholding`):

- JCP: 15% retidos até 31/12/2025 e 17,5% desde 1/1/2026, pela data de
  pagamento;
- dividendo de ação e distribuição de REIT dos EUA: **30%** retidos lá (sem
  tratado Brasil–EUA; IRS, Publication 515, "Dividends paid by U.S.
  corporations" e "Qualified investment entities");
- juro de título do Tesouro americano (Renda Fixa Internacional): **nada**,
  pela "portfolio interest exemption" (Pub. 515; IRC § 871(h)); o cupom
  do Treasury cadastrado pelo CUSIP entra sozinho na Renda
  ([`treasuries.md`](treasuries.md#renda-e-agenda)). Na **estimativa** de 12
  meses (só nela), o líquido do cupom é 85% do bruto: ele paga 15% na
  declaração anual daqui (Lei 14.754/2023, art. 2º, § 1º), e a renda líquida
  que a meta e as estratégias usam precisa descontar isso como desconta os 30%
  da ação americana; o provento recebido continua com o que caiu na conta;
- BDR, FII, dividendo brasileiro, amortização, "outro" e o resto: nada.

A regra é por **tipo de rendimento** (`domain/income/withholding.rs`: ação,
REIT e Treasury) e vale igual na estimativa de 12 meses, no yield on cost, na
projeção e no padrão do provento lançado. Ganho na venda não tem retenção nos
EUA (não é renda FDAP). Limites: a parte da distribuição do REIT que é ganho
de capital ou devolução de capital fica nos 30% (o dado não separa, e o
pagador também retém sobre tudo quando não separa); ETF domiciliado fora dos
EUA (Irlanda) não tem retenção americana, mas o Prumo não sabe o domicílio e
conta o ativo cotado nos EUA como americano. Em qualquer caso, o valor do
extrato digitado vale no lugar. O imposto dos EUA e o do Brasil sobre esses
rendimentos estão em [ir.md](ir.md) § 10.

A retenção que a pessoa digitou (inclusive 0) e a que o extrato da B3 trouxe
valem como estão: o líquido é o dinheiro que caiu na conta. O histórico **não
recalcula** o líquido de proventos antigos com a regra de hoje — o que está
gravado é o que aconteceu (`015b542`: "lançamentos já gravados não mudam").

### Data de pagamento ou data com

- **Pagamento**: o mês em que o dinheiro caiu.
- **Data com**: o mês em que o direito foi garantido — o **último pregão antes
  da data ex** (`income_auto::record_date_before`, o inverso de
  `ex_date_after`, pelo calendário de pregões da B3). Não é o dia anterior de
  calendário: a data com de sexta 30/01/2026 tem data ex na segunda 02/02, e o
  dia anterior (domingo, 01/02) poria o provento em fevereiro.
- Sem data ex (lançamento manual que não a informou), vale a data de pagamento.

## 2. Barras

- **Intervalo**: mês, trimestre, semestre ou ano civil. Os intervalos vão do
  primeiro provento ao de hoje (ou ao do último a receber), **sem buraco**: mês
  sem provento aparece vazio.
- **Período à vista** (só na tela): 12 meses, 2 anos (padrão), 5 anos ou tudo —
  os intervalos que começam a partir do intervalo de `N − 1` meses atrás, mais
  os de depois de hoje.
- **Agrupar**:
  - **Total**: o recebido cheio e o a receber listrado.
  - **Classe**: a cor de cada classe, a mesma do resto do app.
  - **Segmento**: nas **ações**, o segmento da B3 ("Bancos", "Energia
    Elétrica"; sem ele, o subsetor e, por fim, o setor); nos **FIIs**, o
    **tipo** que o Prumo tira do balanço (tijolo, papel, fundo de fundos,
    híbrido), porque o segmento que o administrador declara à CVM é
    "Multicategoria" ou "Outros" em cerca de três quartos dos fundos
    ([saude.md](saude.md#fiis-informe-mensal-da-cvm)). As outras classes não
    têm fonte de segmento e aparecem pela classe; ação ou FII que a fonte não
    classificou é "sem segmento".
  - **Ativo**: o pagador, como em "Quem pagou".
  - Ativo **apagado** da carteira continua no histórico: pelo nome no
    agrupamento por ativo e como "Ativos removidos" por classe e segmento (o
    evento guarda o símbolo, não a classe).
- **Cores**: no total, as barras são cinza e o recebido da janela que o título
  compara é dourado (abaixo). Agrupado, a ordem dos grupos é a do **histórico
  inteiro** (do que mais pagou ao que menos), e a cor segue o grupo, não a
  posição no período à vista — trocar o período não repinta ninguém. Segmento e
  ativo levam as seis cores de "Quem pagou"; o sétimo em diante vai para
  "Outros (N)".
- **Título** (a conclusão, `historyStory` em
  `frontend/src/features/income/incomeStory.ts`): o recebido do último ano
  contra o do ano anterior. Por mês, os 12 meses até o de hoje (a mesma janela
  do "Recebido em 12 meses" do topo) contra os 12 antes deles; por trimestre,
  semestre e ano, os intervalos fechados do último ano (o de hoje ainda está
  pela metade) contra os do ano anterior. Conta o recebido, sem o a receber.
  Só compara quando o livro começa antes da janela anterior e o período à vista
  a mostra (com 12 meses à vista, não há com o que comparar na tela); senão, o
  título diz só o recebido da janela recente. Agrupado, a frase é a do maior
  grupo da janela recente. O `Delta` do "Recebido em 12 meses" do topo usa as
  mesmas duas janelas por mês, vindas do resumo (`total_prev_12m` em
  [api.md](api.md#get-apiv1incomesummary)): o mesmo livro dá o mesmo
  percentual nos dois lugares. Como o mês de hoje ainda recebe, no começo do
  mês as duas comparações tendem a sair menores que no fim dele.
- **Acessível**: a cor nunca é a única pista. A legenda dá o nome e o total de
  cada grupo no período; o balão de cada barra lista as partes; o a receber é
  listrado; uma tabela escondida traz cada intervalo × grupo para o leitor de
  tela. Com o olho fechado, todo R$ (eixo, legenda, balão e tabela) sai
  mascarado.

## 3. Mapa de calor

Mês × ano, de janeiro do ano do primeiro provento a dezembro do ano de hoje (ou
do último a receber). Data e valor são os mesmos das barras.

### Em reais

O provento do mês, recebido e a receber. O mês que ainda tem algo a receber leva
borda tracejada (e "dos quais R$ X a receber" no texto do leitor de tela).

### DY do mês

```
DY do mês = provento do mês ÷ patrimônio médio do mês × 100
```

- **Patrimônio médio do mês**: a média das fotos diárias da carteira
  (`portfolio_snapshots.market_value`, uma por dia corrido desde o primeiro
  lançamento do livro, refeitas quando o livro muda — [desempenho.md](desempenho.md)).
- A **carteira inteira**, inclusive o que não paga provento (cripto, Tesouro,
  renda fixa): é quanto a carteira toda rendeu em provento naquele mês.
- **Média, e não a foto do fim do mês**: um aporte grande no dia 30 derrubaria o
  DY do mês inteiro; com a média, ele pesa os dias em que esteve lá.
- Mês sem foto não tem DY: antes do primeiro lançamento do livro (por exemplo,
  provento automático de antes do saldo inicial) e depois de hoje.

### Yield on cost do mês

```
yield on cost do mês = provento do mês ÷ custo médio do mês × 100
```

- **Custo médio do mês**: o `cost_basis` do livro (preço médio × quantidade, com
  taxas — o que a pessoa pagou), somado entre os ativos e em média nos **dias do
  mês em que havia alguma posição**, até hoje. A primeira compra no dia 20 não
  divide o custo pelos 19 dias sem nada.
- O **saldo inicial vale para trás**, a mesma regra da quantidade na data com
  (`entitlement::normalized`): o provento que ele gerou antes do cadastro (o
  automático da B3 alcança 12 a 18 meses) tem o custo dele para dividir. Por
  isso um mês pode ter yield on cost e não ter DY.

### O ano

```
DY do ano = Σ provento dos meses com base ÷ média da base desses meses × 100
```

Igual para o yield on cost. É o DY **daquele ano**, nunca anualizado (um ano
com patrimônio só desde junho mostra o rendimento de junho a dezembro). Mês
depois do de hoje não entra (não tem base), e o a receber dele fica só em R$.

### Fica de fora (e a célula diz "parcial")

- **Ativo apagado** da carteira: o patrimônio e o custo dele saíram junto com o
  ativo (as fotos são refeitas sem ele), então o provento dele sai do DY e do
  yield on cost daquele mês. Continua em R$.
- **Custo desconhecido** (saldo inicial sem preço médio) em algum dia do mês: o
  provento e o custo daquele ativo saem do yield on cost do mês — a mesma regra
  do yield on cost da carteira ([api.md](api.md#yield-on-cost)). Livro que não
  fecha (venda além da posição) conta como custo desconhecido em todo mês e vai
  para o log.
- No ano, mês com provento e sem base também deixa o total parcial.

A célula parcial leva um `*` e, no texto do leitor de tela, "(parcial: parte do
provento fica fora da conta)".

### Escala e acessibilidade

- Um tom só (o dourado do dinheiro), em cinco passos pela fração do **maior
  mês** à vista na métrica escolhida; zero e sem base ficam sem cor. O total do
  ano não entra na escala.
- Cada célula traz o **número escrito** (a cor só reforça): R$ com centavos até
  R$ 100, sem centavos até mil e "R$ 1,2 mil" daí para cima; DY e yield on cost
  com duas casas. O leitor de tela ouve o valor exato e a conta ("0,83%: R$
  41,25 do patrimônio médio de R$ 5.000,00"); o mesmo texto vai no balão do
  mouse.
- O texto de cada passo tem 4,5:1 ou mais sobre o fundo dele, nos dois temas
  (`styles/incomeHistory.test.ts`).
- É uma `<table>` de verdade. Abaixo de 1000 px de largura do painel, cada ano
  vira um bloco com os meses em grade (seis por linha; quatro no celular) e o
  nome do mês antes do valor — sem rolagem lateral.
- Com o olho fechado, os reais saem mascarados; DY e yield on cost ficam
  (percentual não é patrimônio, a mesma regra do resto da Renda).

### Várias carteiras

Com o prefixo de uma carteira (`/portfolios/{id}/income/…`), o histórico, o
mapa de calor, o yield on cost, a estimativa, a projeção e os meses típicos
leem só o livro e os ativos dela. Em "Todas", a soma: o livro de todas, os
ativos de todas (o mesmo papel em duas carteiras são dois ativos, cada um com
a própria estimativa; o total é o mesmo) e, no DY do mapa de calor, o
patrimônio médio do mês somado dia a dia entre as carteiras. Cada provento diz
de que carteira veio (`portfolio_id`). A meta de renda é uma por alcance: a de
cada carteira e a de "Todas", medida sobre a soma.

### A meta de renda lê os meses fechados

O progresso da meta (média ou piso) conta o recebido nos **12 meses fechados**
antes do mês de hoje, não nos 12 que terminam no mês de hoje como o "Recebido
em 12 meses" do topo. O mês corrente ainda tem pagamento por vir: com ele, a
barra da média caía no começo de cada mês e voltava no fim (R$ 500 todo dia 15
dá R$ 458,33 no dia 4 e R$ 500,00 no dia 20, exemplo fictício). Regra e teste
em [`projecao.md`](projecao.md#a-meta-de-renda-é-um-objetivo).

## 4. Limites

- O DY é da **carteira inteira**; não há filtro por classe nem por ativo.
- A fração do mês conta o provento pela data escolhida e a base pela média do
  mês: quem vendeu depois da data com recebe o provento num mês em que a
  posição já não está no patrimônio, e quem comprou no fim do mês pesa pouco na
  média. Num ano inteiro isso se dilui.
- O patrimônio vem das fotos do Desempenho: enquanto a série é refeita (depois
  de um lançamento retroativo), o DY usa as fotos de antes.
- O histórico é do que está no livro. Provento que o livro não tem (anterior ao
  alcance da B3 e não importado) não aparece.

## 5. Exemplo (carteira fictícia)

R$ 1.000 em um FII e R$ 4.000 em uma ação desde 05/01/2026, fotos diárias de
R$ 5.000 em fevereiro e março:

| Mês | Provento líquido | DY | Yield on cost |
|---|---|---|---|
| fev/26 | R$ 10,00 (FII) | 0,2% | 0,2% |
| mar/26 | R$ 41,25 (JCP de R$ 50 bruto) + R$ 20,00 de um ativo apagado | 0,825% (parcial) | 0,825% (parcial) |
| 2026 | R$ 71,25 | 1,025% (parcial) | 1,025% (parcial) |

Pela data com, o rendimento pago em 13/02 (data ex 02/02) é de janeiro, e o JCP
pago em 10/03 (data ex 20/02), de fevereiro. É o cenário de
`backend/tests/income_history.rs`.

## 6. 12 meses móveis e meses em que costuma pagar

### 12 meses móveis (quarta visão do Histórico)

Pergunta: a renda está crescendo de forma constante, e quando chega à meta?
Linha da **soma dos últimos 12 meses**, mês a mês: o recebido (sem o a receber)
no mês e nos 11 anteriores, pela data e o valor escolhidos no painel (padrão:
pagamento, líquido). É a conta do "Recebido em 12 meses" do topo repetida a cada
mês (`lib/incomeRolling.ts`, sobre os baldes mensais de `/income/history`, sem
endpoint novo): o ponto de hoje é o `total_12m` e o de 12 meses atrás, o
`total_prev_12m` (teste em `backend/tests/income_typical.rs` e
`lib/incomeRolling.test.ts`). O ponto só existe quando a janela inteira está no
livro (a mesma regra do `total_prev_12m`); com menos de 12 meses de livro a tela
diz isso. O mês de hoje conta só o que já caiu.

- Dourado (`--series-focus`) para a soma; a meta de renda por mês × 12, tracejada
  em `--chart-reference`; nome e valor na ponta (legenda embaixo no painel
  estreito); a escala parte do zero.
- Título (`rollingTitle`): "A renda de 12 meses cresceu 18% em um ano: de R$ 3,9
  mil para R$ 4,6 mil; a meta pede R$ 6 mil" (ou "está acima da meta de R$ X
  desde mmm/aaaa"). Sem o ponto de um ano atrás, só o valor de hoje.

### Meses em que costuma pagar

Lacuna da análise de mercado: o Prumo só mostrava os proventos anunciados. Agora
mostra, do histórico de proventos do mercado do símbolo (não só do que a pessoa
recebeu), em quantos dos últimos 5 anos cada mês teve pagamento. Regra em
`backend/src/domain/typical_months.rs`, rota
[`GET /income/typical-months`](api.md#meses-em-que-o-ativo-costuma-pagar-get-apiv1incometypical-months).

- **Fonte**: o histórico de dividendos do Yahoo guardado (`dividend_history`, até
  10 anos; a B3 só cobre uns 12 meses e dá a data de pagamento, que o Yahoo não
  tem). Nenhum host novo. Ativo sem histórico no banco volta `pending` e a rota
  dispara a busca (`IncomeService::prefetch`).
- **Mês = data com** (na B3 o último pregão antes da data ex; nos EUA a data ex).
  O dinheiro costuma cair em seguida; a tela diz "mês da data com".
- **Janela**: os 60 meses **fechados** antes do de hoje (cada mês do calendário
  aparece 5 vezes). Ativo mais novo conta desde o mês do primeiro pagamento: a
  tela diz "pagou em 2 dos 3 anos de histórico" e "o histórico tem 2 anos e 8
  meses". Um pagamento anterior à janela diz que o ativo já existia.
- **Valor típico**: mediana, por cota, da soma do mês nos anos em que pagou
  (resiste a um provento extraordinário); em reais (EUA pelo câmbio guardado);
  **bruto, JCP e dividendos juntos**, porque a fonte não separa. A Renda, que
  tem o tipo de cada provento, continua separando no histórico.
- **"Costuma pagar"**: pagou em pelo menos metade dos anos observados. É só o
  critério dos títulos e da contagem da última linha.
- **Mudança de frequência**: meses com pagamento por ano nos últimos 12 meses
  contra a média dos anos completos anteriores; diferença de 3 ou mais vira nota
  ("Pagava em 12 meses por ano; nos últimos 12 meses, em 2.") e o ponto no canto
  da célula marca os meses que também pagaram nos últimos 12 meses.
- **Telas**: (a) Renda › calendário típico (`TypicalMonthsPanel`, tabela ativo ×
  mês com o número escrito, cor dourada do mapa de calor, linha "Costumam pagar",
  notas por ativo; no celular cada ativo é um bloco de meses em grade); (b) seção
  "Meses em que costuma pagar" da folha do ativo (`TypicalMonthsSection`,
  recebe `symbol` + classe, nunca um `Asset`; a frente `mercado` a monta numa
  página de qualquer ativo).
- **Limites**: é histórico, nunca promessa; a janela do Yahoo é de 10 anos; ativo
  que a fonte não conhece fica `pending`; valor por cota sai com centavos (um
  JCP de menos de R$ 0,005 aparece como R$ 0,00).
