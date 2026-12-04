# Treasury americano no Prumo

Título público dos Estados Unidos — **Treasury Bill, Note, Bond e TIPS** — na
classe Renda Fixa Internacional, cadastrado pelo **CUSIP**, com o valor de face,
a data e o preço da compra, e avaliado sozinho todo dia pela curva do Tesouro
americano. O cupom entra na Renda e na Agenda (sem a retenção de 30%), o
vencimento entra na Agenda, e a folha do ativo mostra cupom, vencimento, preço
limpo e sujo, juros acumulados, YTM, current yield, duration e, no TIPS, o
index ratio. O Tesouro Direto brasileiro está em [`tesouro.md`](tesouro.md);
o contrato, em [`api.md`](api.md#treasury-americano).

O Prumo **informa, não recomenda**: a folha diz quanto o título rende pelo
preço de hoje e o que a duration faz com o preço, nunca o que fazer com ele.

## As fontes

Todas oficiais, abertas, sem chave nem cadastro, pelo cliente HTTP do app (que
se identifica de forma genérica, sem dado da pessoa). Conferidas com `curl` em
02/12/2026.

| O quê | Onde | Quando o Prumo pede |
|---|---|---|
| Dados do título (tipo, cupom, datas, TIPS, CPI da dated date) | Fiscal Data, "Treasury Securities Auctions Data": `https://api.fiscaldata.treasury.gov/services/api/fiscal_service/v1/accounting/od/auctions_query?filter=cusip:eq:<CUSIP>&fields=…&sort=auction_date` | No cadastro (uma vez por CUSIP; fica em `us_treasury_securities`) |
| CPI de referência diário (TIPS) | Fiscal Data, "TIPS and CPI Data": `…/v1/accounting/od/tips_cpi_data_detail?filter=cusip:eq:<CUSIP>,index_date:gte:<de>,index_date:lte:<até>&fields=index_date,ref_cpi` | No máximo 1× por dia, só com TIPS na carteira (até 45 dias à frente: o Tesouro publica o mês seguinte inteiro) |
| Curva par nominal (1 mês a 30 anos) | `https://home.treasury.gov/resource-center/data-chart-center/interest-rates/daily-treasury-rate-archives/par-yield-curve-rates-<ano>.csv` | A cada hora, com download condicional (`If-None-Match`/`If-Modified-Since`: 304 quando não mudou); anos fechados 1× por semana |
| Curva par real (5 a 30 anos, a dos TIPS) | `…/daily-treasury-rate-archives/par-real-yield-curve-rates-<ano>.csv` | Igual, só com TIPS na carteira |
| CPI-U mensal (all items, U.S. city average, **não dessazonalizado**), para calcular o CPI de referência que o Fiscal Data ainda não tem | BLS, API pública v1 sem chave: `https://api.bls.gov/publicAPI/v1/timeseries/data/CUUR0000SA0` (`Results.series[0].data[]`, com `year`, `period` `M01`…`M12` e `value`; os últimos três anos) | Só quando falta o CPI de referência de um dia recente (até 90 dias) de um TIPS da carteira ou da prévia, e o CPI-U guardado não basta; **no máximo uma tentativa por dia** (a v1 sem chave aceita uns 25 pedidos por dia por IP) |

**Nada sai do app sem Treasury na carteira**: a rodada só busca curva e CPI
quando alguma carteira guarda um título. A exceção é a prévia do cadastro
(`GET /api/v1/us-treasuries/{cusip}`): é a pessoa pedindo aquele título, e ela
busca a curva (e o CPI, no TIPS) que falta para mostrar o preço e o YTM antes
de salvar, com o mesmo download condicional da rodada. Fontes desligadas com
`QUOTES_ENABLED=false`, como as outras.

**O que ficou de fora, e por quê.**

- **FedInvest/TreasuryDirect** (o preço de fim de dia de cada CUSIP,
  `www.treasurydirect.gov/GA-FI/FedInvest/…`): não é uma API, é um formulário
  com sessão e token CSRF (sem eles, 403), num host cujo `robots.txt` diz
  `Disallow: /` para qualquer robô. Usar exigiria imitar o navegador: o Prumo
  não contorna bloqueio, então não usa. O preço sai da curva (abaixo).
- **API de títulos do TreasuryDirect** (`/TA_WS/securities/search`): documentada,
  mas no mesmo host do `robots.txt` acima, e o Fiscal Data traz os mesmos
  campos numa API aberta de verdade.
- **FRN** (Floating Rate Note, taxa flutuante): o cadastro recusa (`422`), com o
  motivo.

Hosts de saída: **`api.fiscaldata.treasury.gov`**, **`home.treasury.gov`** e
**`api.bls.gov`** (HTTPS, porta 443; o do BLS entrou com o CPI de referência
calculado, abaixo).

## O preço do dia: a curva par

Sem preço publicado aberto, o Prumo **precifica pela curva**: a taxa par do dia
no prazo que falta até o vencimento vira a taxa do título, e dela sai o preço
pela fórmula do Tesouro (abaixo).

- **Prazo**: dias até o vencimento ÷ 365,25, em anos.
- **Interpolação linear** entre os dois vértices vizinhos da curva. Fora da
  curva (Bill de 2 semanas antes do vértice de 1 mês; TIPS com menos de 5
  anos, antes do primeiro vértice da curva real), vale a taxa da ponta mais
  próxima, e a folha diz isso ("o prazo fica fora da curva").
- **Note, Bond e Bill** pela curva nominal ("Daily Treasury Par Yield Curve
  Rates"); **TIPS** pela real ("Par Real Yield Curve Rates").
- **A data do preço é o dia da curva** (a meia-noite dele em Brasília, como o
  Tesouro Direto). A liquidação da conta é esse dia: os juros acumulados correm
  até ele.

É um **modelo**: a curva par é a taxa de um título hipotético que negocia a
100; um título de cupom diferente, ou muito procurado, negocia um pouco fora
dela (dezenas de centavos por 100 de face). Quem quiser o preço exato da
corretora usa o preço manual (`manual_price`, em reais por lote de US$ 100),
que vence a curva como em qualquer ativo.

O valor de uma unidade (um lote de US$ 100 de face) é **o preço sujo × index
ratio** (o index ratio é 1 fora do TIPS), em dólar, gravado em `quotes` com o
símbolo `UST-<CUSIP>` e convertido pelo câmbio do dia (`USDBRL=X`) como as
ações americanas. Cada rodada grava também o preço de cada dia de curva desde o
primeiro lançamento em `price_history`, para o Desempenho.

## As fórmulas

Do **31 CFR Part 356, Appendix B** (o regulamento das ofertas do Tesouro
americano: "Formulas and Tables"), as mesmas que o Tesouro usa para calcular o
preço dos leilões. Código em `backend/src/domain/us_treasury.rs`.

### Calendário

O cupom é semestral, no dia do vencimento e seis meses antes, com a **regra de
fim de mês** (vence em 30/11 → paga em 31/05 e 30/11). A grade é montada do
vencimento para trás até a dated date (a data de que os juros correm na emissão
original). O primeiro cupom pode ser **curto** (emissão no meio do período) ou
**longo** (o Tesouro pula uma data da grade; o Fiscal Data informa o primeiro
pagamento): o valor dele é o que correu, período a período da grade.

### Juros acumulados (actual/actual)

```
AI = (cupom ÷ 2) × dias desde o último cupom ÷ dias do período
```

por US$ 100 de face, somando período a período da grade quando o primeiro cupom
é irregular. Zero no Bill, no dia do cupom e no vencimento. Conferido contra o
leilão do TIPS 91282CRE3 (reabertura de 17/09/2026): 77 dos 184 dias de 2,375%/2
= 0,496943 por 100, os 4,969430 por 1.000 que o Tesouro publicou.

### Preço pela taxa (Note, Bond, TIPS)

```
P + AI = [1 ÷ (1 + (r/s)(y/2))] × Σₖ CFₖ × v^(k−1),   v = 1 ÷ (1 + y/2)
```

`r` = dias da liquidação ao próximo cupom, `s` = dias do período corrente,
`CFₖ` = o que a k-ésima data da grade paga (cupom e, no vencimento, os 100).
É a **convenção do Tesouro**: juro simples na fração do período corrente,
composto semestral no resto. A "de rua" (composta também na fração) dá outro
número: no leilão do TIPS acima, 97,6149 contra os **97,612784** que o Tesouro
publicou — o Prumo bate o publicado. E no leilão da Note de 5 anos 91282CJN2
(27/11/2023, cupom 4,375%), a taxa de corte de 4,420% dá o preço de
**99,800095**, o publicado.

**Preço limpo** = sujo − juros acumulados (o que a corretora cota); **preço
sujo** = o que se paga.

### YTM (rentabilidade até o vencimento)

A taxa `y` (ao ano, semestral, "bond equivalent") que leva a fórmula acima ao
preço sujo, por bissecção (−50% a 200% ao ano, 200 passos). No TIPS é a taxa
**real** (sobre o preço real, sem o index ratio); no Bill, a taxa de
investimento (abaixo).

### Bill (desconto)

```
Preço = 100 × (1 − d × t ÷ 360)                         (taxa de desconto d, actual/360)
i = (100 − P) ÷ P × y ÷ t                                 (até meio ano: t ≤ y/2)
i = [−2t/y + 2√((t/y)² − (2t/y − 1)(1 − 100/P))] ÷ (2t/y − 1)   (acima de meio ano)
```

`t` = dias até o vencimento; `y` = **365, ou 366 se um 29 de fevereiro cai no
ano que segue a liquidação** (31 CFR 356, Appendix B, II). A "taxa de
desconto" é a da cotação do Bill; a "taxa de investimento" (equivalente ao
cupom) é a que se compara com a das Notes. Conferido contra os leilões do
912797WJ2 (52 semanas: desconto 4,400% → 95,551111 → investimento 4,616%) e do
912797UE5 (26 semanas: 4,200% → 97,876667 → 4,351%). A curva par traz a taxa
equivalente ao cupom; o Bill é precificado pelo inverso da taxa de
investimento.

### Current yield e duration modificada

```
current yield = cupom anual ÷ preço limpo × 100
duration modificada = −(1/P) × dP/dy
```

A duration sai da própria fórmula de preço (diferença central de 0,01 ponto na
taxa), em anos: `ΔP/P ≈ −D × Δy`. Na Note do leilão acima, 4,45 anos.

### TIPS

```
index ratio = CPI de referência do dia ÷ CPI de referência da dated date
              (truncado em 6 casas e arredondado em 5)
principal   = face × index ratio
cupom       = (taxa ÷ 2) × face × index ratio   (sobre o principal corrigido)
vencimento  = face × max(index ratio, 1)        (o piso: nunca abaixo da face)
valor       = (preço limpo real + juros acumulados reais) × index ratio × face ÷ 100
```

O CPI de referência de cada dia é o que o Tesouro publica, guardado em
`us_treasury_ref_cpi`. Conferido no leilão acima: 333,91913 ÷ 333,96974 =
**0,99985**, e 97,612784 × 0,99985 = **97,598142**, o preço corrigido
publicado.

#### O CPI de referência que o Fiscal Data ainda não tem

O Tesouro publica a tabela do mês seguinte em meados do mês (o arquivo
`CPI_<aaaammdd>` do TreasuryDirect), mas o Fiscal Data só a incorpora semanas
depois: do dia 1º até lá, o dia da curva fica sem CPI de referência e o TIPS
ficaria sem index ratio, sem preço e sem valor. Nesses dias o Prumo **calcula
pela regra do Tesouro** (`domain/us_treasury/ref_cpi.rs`), do **31 CFR Part
356, Appendix B, I.B.3** ("Reference CPI"):

```
Ref CPI(dia t do mês M) = CPI-U(M−3) + (t − 1) ÷ D × [CPI-U(M−2) − CPI-U(M−3)]
```

`D` = dias do mês `M`; o CPI-U é o **NSA** (all items, U.S. city average, não
dessazonalizado, série `CUUR0000SA0` do BLS). "We truncate calculations with
regard to the Ref CPI and the Index Ratio for a specific date to six decimal
places" e arredonda em cinco: o Ref CPI sai com cinco casas, como o publicado
(e o index ratio continua como acima). Conferido contra o Fiscal Data: CPI-U
de agosto/2026 = 334,980 e de setembro/2026 = 336,940 → 01/11/2026 =
**334,98000** e 30/11/2026 = 334,980 + 29/30 × 1,960 = 336,874666… →
**336,87467**, os dois iguais ao `ref_cpi` publicado.

- **O oficial vence.** O calculado é gravado com a origem `computed` e só no
  dia sem o oficial; a consulta diária ao Fiscal Data continua a partir do
  último dia **oficial** e, quando ele publica o dia, troca o calculado
  (`official`).
- **A tela diz quando o index ratio veio da fórmula**: na folha do ativo e na
  prévia do cadastro, uma linha discreta ("calculado pela regra do Tesouro
  americano com o CPI-U do BLS; troca pelo oficial quando o Tesouro
  publicar"); na API, `valuation.index_ratio_source`.
- **O CPI-U** fica em `us_cpi_u` (um mês por linha). O BLS é pedido só quando
  falta um dia recente que o CPI-U guardado não fecha, no máximo uma vez por
  dia (a tentativa conta, mesmo a que falha).
- **Sem o CPI-U de `M−2`** (o BLS ainda não o publicou, ou o mês não saiu,
  como outubro de 2025 na paralisação do governo americano), o dia continua
  sem índice, com o motivo (`missing_index_ratio`). O Prumo não aplica a regra
  de substituição do Tesouro para o CPI que não sai: espera o oficial.
- **BLS fora do ar** não derruba nada: fica como antes (sem índice até o
  oficial ou a próxima tentativa).
- A compra de TIPS num dia sem o oficial usa o calculado para o custo. Para o cupom que ainda vai cair, vale o index ratio mais recente que
se conhece (o futuro depende da inflação que ainda não saiu). A curva real não
precifica o piso (a opção de deflação): o valor fica um pouco abaixo do de
mercado só num TIPS perto do vencimento e com index ratio perto de 1.

## Cadastro

`POST /api/v1/us-treasuries` com o **CUSIP**, o **valor de face** em dólares
(múltiplos de US$ 100), a **data** da compra (a liquidação) e o **preço limpo**
pago por US$ 100 de face (no TIPS, o preço real, como a corretora mostra).

- O CUSIP é conferido pelo **dígito verificador** (o "Modulus 10 Double Add
  Double" da CUSIP Global Services: o valor de cada caractere — letra A = 10 —,
  dobrado nas posições pares, somando os algarismos; o dígito completa o
  próximo múltiplo de 10) na tela e no servidor, antes de ir à fonte.
- O título vem do Fiscal Data; desconhecido, FRN ou vencido é `422` com o
  motivo.
- **Custo**: o preço sujo da compra (limpo + juros acumulados até a data, × o
  index ratio do dia no TIPS) por lote, em dólar, com o **câmbio do dia** — o
  informado (`fx_rate`) ou o fechamento do dólar guardado (até 7 dias antes, o
  fim de semana); sem nenhum, `422` pedindo o câmbio. Vira uma compra (`buy`) em
  dólar no livro, datada, como a de uma ação americana: o preço médio e o lucro
  saem em reais, cada compra pelo câmbio dela.
- Sem preço, a posição nasce com custo desconhecido (como os outros ativos).
  Face zero cadastra o título "ainda não comprado", que entra na divisão do
  aporte pela nota.
- O cadastro busca na hora a curva e o CPI que faltam, grava o preço e os
  cupons; com a fonte fora do ar, o título nasce sem preço e a rodada seguinte
  completa.

`POST /assets` com `asset_class: "intl_fixed_income"` e `treasury: true` é
`422` apontando para esta rota.

## Unidade, aporte e desempenho

- **Uma unidade = um lote de US$ 100 de face**, inteiro (`UnitKind::Whole`).
  O Tesouro americano emite em múltiplos de US$ 100 (mínimo US$ 100), e o preço
  do mercado é cotado "por 100 de face": a unidade é a do próprio título. Na
  tela, quantidade é "50 lotes de US$ 100" e o valor de face (US$ 5.000).
- O **motor do aporte** compra lotes inteiros, pelo valor do lote em reais,
  como uma cota da B3 ([`alocacao.md`](alocacao.md)). Não respeita o pedido
  mínimo de cada corretora.
- **Mercado** `Market::UsTreasury` (`asset_class.rs`): a marca `treasury` na
  Renda Fixa Internacional (migração `0050` alarga a restrição
  `assets_treasury_is_fixed_income`). Fora do provedor Yahoo e do streamer.
- **Desempenho**: a série usa o `price_history` que a rodada grava (o Yahoo não
  é consultado para `UST-…`). **Risco por ativo**: fica de fora, como o
  Tesouro Direto que paga cupom (série modelada e cupom no caminho).
- **IR (Lei 14.754/2023, [`ir.md`](ir.md) § 10)**: o Treasury entra na
  apuração anual do exterior. A compra (em dólar, pelo preço sujo) vira custo
  pela PTAX de venda do dia; o cupom é juro tributado a 15%, sem imposto pago
  lá para deduzir; a venda ou o resgate no vencimento é ganho ou perda em
  reais, com a variação cambial. Na ficha "Bens e Direitos" vai em 04/02
  (país 249), com o valor de face e o CUSIP. Os juros acumulados pagos na
  compra ficam no custo (dúvida § 5.22). O IR da B3 continua sem ele (o livro
  da B3 o lista como `IncomeFromAbroad`).

## Renda e Agenda

- **O cupom vira provento** (`income_events`, tipo `interest`, origem
  `us_treasury`): o calendário do título vezes o livro, para quem tinha o
  título na **véspera do pagamento** (no registro do Fed não há data ex como na
  bolsa). No TIPS, sobre o principal corrigido. Em reais pelo câmbio do **dia
  do pagamento** (o que já caiu, do fechamento guardado) ou o **de hoje** (o
  que vai cair, até um ano à frente).
- **Sem a retenção de 30%.** Juro de Treasury pago a não residente é isento nos
  EUA: é "portfolio interest" (Internal Revenue Code § 871(h) e § 1441(c)(9);
  IRS Publication 515, "Portfolio interest"), com o formulário W-8BEN na
  corretora. O desconto do Bill é juro do mesmo tipo (original issue discount
  de obrigação registrada). A regra é a da retenção por tipo de rendimento
  (`domain::income::withholding`): o Treasury é `Origin::Us` da Renda Fixa
  Internacional, e o juro, `UsIncome::TreasuryInterest` (0%).
- Derivado como o provento automático da B3: refeito a cada rodada (atualiza o
  que mudou, apaga o que não vale mais), na chave dos proventos automáticos
  (desligada, os cupons saem). O que a pessoa apagou não volta; o que ela já
  lançou à mão ou importou (juro do mesmo ativo a até 7 dias) não duplica.
- **Estimativa** (`/income/summary`, fonte `us_treasury`): o cupom é contrato,
  então a estimativa é **o calendário dos próximos 12 meses** (não a média do
  passado), em reais pelo câmbio de hoje. O Bill não paga cupom e fica de fora.
  O **líquido** da estimativa é **85% do bruto**: o cupom não tem retenção nos
  EUA, mas paga 15% na declaração anual daqui (Lei 14.754/2023, art. 2º, § 1º;
  `domain::tax::abroad::ANNUAL_RATE`, o mesmo que a apuração do exterior
  cobra). Sem isso, a "renda líquida" do cupom (a que a meta de renda e as
  estratégias usam) seria 100% enquanto a de uma ação americana já desconta os
  30% de lá. O **recebido** continua sendo o que caiu na conta (no provento,
  bruto = líquido): o imposto sai depois, na declaração, e a tela da estimativa
  diz isso no ⓘ.
- **Projeção** (`/income/projection`, grupo `us_treasuries`): o cupom parado
  até o **mês do vencimento**; depois, nada.
- **Agenda**: o pagamento de cada cupom (da Renda) e o **vencimento** (tipo
  `maturity`), com o valor de face e o principal que volta em dólar (no TIPS,
  com o index ratio mais recente e o piso). O título do Tesouro Direto também
  ganha o vencimento.

## Limites conhecidos

- Preço **modelado pela curva par**, não o negociado (diferença de centavos a
  dezenas de centavos por 100 de face); o preço manual vence.
- O vencimento não gera o resgate no livro sozinho: depois dele o título fica
  com o último preço, e a folha diz "venceu"; o resgate entra em Lançamentos.
- Data de pagamento em fim de semana ou feriado americano: a Agenda mostra a
  data contratual (o Tesouro paga no dia útil seguinte).
- O pedido mínimo e as taxas da corretora não entram.
- O CPI de referência calculado só tapa os últimos 90 dias (a v1 do BLS traz
  três anos); um dia antigo sem o oficial continua sem índice. O mês cujo
  CPI-U de dois meses antes ainda não saiu também.

## Operação

- Variável de ambiente nova: nenhuma (segue `QUOTES_ENABLED`).
- Migração **`0050_us_treasuries.sql`**: restrição alargada, tabelas
  `us_treasury_securities`, `us_treasury_curves`, `us_treasury_ref_cpi`,
  `us_treasury_downloads`, tipo `interest` e origem `us_treasury` em
  `income_events`. Só expande.
- Migração **`0051_us_treasury_cpi_u.sql`**: coluna `source` (`official` ou
  `computed`, padrão `official`) em `us_treasury_ref_cpi` e a tabela
  `us_cpi_u`. Só expande.
- Hosts de saída no `egress`: `api.fiscaldata.treasury.gov`,
  `home.treasury.gov` e `api.bls.gov`.
- Rodada de hora em hora (`us_treasury::CHECK_EVERY`); a gravação sob o advisory
  lock `us_treasury::LOCK_KEY`.
- Logs: `treasuries atualizados` (`priced`, `history_days`, `curve_files`,
  cupons), `curva do tesouro americano nao atualizada`, `cpi de referencia dos
  tips nao atualizado`, `cpi-u do bls nao atualizado`, `treasuries nao
  atualizados`.
- Conferir na mão: `curl -sS
  "https://home.treasury.gov/resource-center/data-chart-center/interest-rates/daily-treasury-rate-archives/par-yield-curve-rates-2026.csv" | head -3`
  e `curl -gsS
  "https://api.fiscaldata.treasury.gov/services/api/fiscal_service/v1/accounting/od/auctions_query?filter=cusip:eq:91282CJN2"`
  e `curl -sS "https://api.bls.gov/publicAPI/v1/timeseries/data/CUUR0000SA0" |
  head -c 600` (conta no limite diário da v1).

## Testes

- Fórmulas: `backend/src/domain/us_treasury/tests.rs` — CUSIP (com proptest:
  um só dígito fecha cada prefixo), calendário de fim de mês, juros acumulados
  (normal, curto e longo), o preço dos leilões publicados (Note 91282CJN2, TIPS
  91282CRE3, Bills 912797WJ2 e 912797UE5), YTM (com proptest: preço e taxa são
  inversos), current yield, duration, index ratio e piso, curva. O CPI de
  referência calculado: `domain/us_treasury/ref_cpi.rs` (o exemplo publicado
  de novembro/2026, virada de ano, fevereiro comum e bissexto, mês de 31 dias,
  truncar antes de arredondar, deflação, mês sem CPI-U).
- Cupom: `domain/us_treasury/income.rs` (véspera do pagamento, sem retenção,
  TIPS corrigido); leitura das fontes: `us_treasury/sources.rs` (respostas
  escritas à mão).
- Postgres de verdade: `backend/tests/us_treasuries.rs` — consulta, cadastro
  com custo em reais, preço pela curva, folha, cupons na Renda e na Agenda sem
  retenção, estimativa, apagado não volta, Bill com vencimento na Agenda, TIPS
  com index ratio, histórico, automáticos desligados; o CPI de referência que
  o Fiscal Data não tem (BLS fora do ar e pedido uma vez por dia, a fórmula
  tapando o dia, o oficial trocando o calculado, a compra no dia calculado, o
  mês sem CPI-U); e o cliente HTTP de verdade contra um servidor de mentira
  (filtro do Fiscal Data, 304, resposta gravada do BLS, BLS fora do ar).
- Tela: `frontend/src/features/usTreasury/` (cadastro pelo CUSIP, aba Título,
  vencimento na Agenda, textos).
