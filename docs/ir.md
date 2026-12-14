# IR: isentômetro, apuração mensal, DARF e IRPF

> **Aviso de responsabilidade.** O Prumo calcula uma **estimativa** do imposto a
> partir do que a pessoa lançou. Não é orientação tributária e não substitui o
> contador, o programa da Receita nem o informe de rendimentos da corretora.
> Confira cada DARF e cada linha da declaração antes de pagar ou entregar. Erro
> de imposto gera multa e juros, e a responsabilidade pelo que vai para a
> Receita é de quem declara.

O cálculo mora em `backend/src/domain/tax.rs` e `backend/src/domain/tax/`
(domínio puro, sem banco nem rede). Esta página diz **que regra vale em cada
ano, de onde ela vem** e o que o Prumo **não** calcula.

O IR é **por titular** (o CPF), não por carteira: a apuração junta todas as
carteiras do mesmo titular, e a de outro titular (carteira de familiar) é à
parte (§ 7.5).

- Fontes consultadas em **25/11/2026**; as do IR retido pela regra, da multa e
  dos juros do DARF em atraso e da Selic do mês (§§ 2.7 e 2.11), em
  **27/11/2026**; as do que o programa IRPF importa e do leiaute da DIRPF
  (§ 9), em **30/11/2026**; as do exterior (§ 10), em **02/12/2026**.
- "P&R" é o **Perguntas e Respostas IRPF 2026** da Receita (v1.00, de
  23/04/2026; ano-calendário 2025), em
  [gov.br/receitafederal › Perguntas e respostas › DIRPF](https://www.gov.br/receitafederal/pt-br/centrais-de-conteudo/publicacoes/perguntas-e-respostas/dirpf/p-r-irpf-2026-v1-00-2026-04-23.pdf/view).
- Leis no [planalto.gov.br](https://www.planalto.gov.br/); a IN RFB
  1.585/2015 em [normas.receita.fazenda.gov.br](http://normas.receita.fazenda.gov.br/sijut2consulta/link.action?idAto=67494).
- "P&R PJ" é o **Perguntas e Respostas Pessoa Jurídica**, cap. XVIII
  (Acréscimos Legais), da Receita, em
  [gov.br/receitafederal › ECF](https://www.gov.br/receitafederal/pt-br/assuntos/orientacao-tributaria/declaracoes-e-demonstrativos/ecf/perguntas-e-respostas-pessoa-juridica-2021-arquivos/capitulo-xviii-acrescimos-legais-2021.pdf).

## 1. Como a regra fica no código

- Cada ano-calendário é uma função em `domain/tax/rules.rs` (`year_2025`,
  `year_2026`). Cada alíquota, limite, código de DARF, código da declaração,
  taxa do IR retido e acréscimo do DARF em atraso vem com a fonte ao lado
  (`Sourced { value, source }`). `GET /tax/rules/{year}` devolve a tabela
  inteira, e a tela mostra cada regra com a fonte ("O que o Prumo cobre").
- **Ano sem regra cadastrada é erro** (`TaxError::NoRulesForYear`). O Prumo
  nunca usa a regra de outro ano em silêncio. Hoje a tabela cobre **2025 e
  2026**. Vendas de anos anteriores só formam o preço médio e não são
  apuradas; o prejuízo acumulado até 31/12/2024 entra como saldo inicial
  (`Carryforward`).
- Ano novo entra como uma função nova, revisada contra a lei daquele ano, com
  teste. Não basta copiar o ano anterior.
- O calendário de dias úteis (`domain/tax/calendar.rs`) também é tabela por
  ano: 2025, 2026 e 2027 (o imposto de dezembro de 2026 vence em janeiro de
  2027). Ano fora da tabela é `TaxError::NoCalendarForYear`.

## 2. Regras de 2025 e 2026

As regras do ganho em bolsa e em cripto são **iguais nos dois anos**. O que
mudou de 2025 para 2026 foi o JCP e a retenção sobre dividendos altos (§ 2.9).

### 2.1 Ações — operação comum

- **Alíquota:** 15% sobre o ganho líquido do mês. Fonte: Lei 11.033/2004, art.
  2º, II; IN RFB 1.585/2015, art. 57; P&R 706.
- **Isenção:** o lucro das ações em operação comum é isento no mês em que o
  **total das vendas de ações** não passa de **R$ 20.000,00** ("igual ou
  inferior"; R$ 20.000,00 exatos ainda é isento). Fonte: Lei 11.033/2004, art.
  3º, I; IN RFB 1.585/2015, art. 59, I; P&R 707.
- O limite é sobre **valor vendido** (bruto, quantidade × preço), não sobre o
  lucro. Units contam como ações.
- **Prejuízo em mês isento continua compensável** com lucro tributável de
  meses seguintes (IN RFB 1.585/2015, art. 59, § 1º; P&R 729). O lucro isento
  não consome o prejuízo acumulado.
- Custo: média ponderada dos custos unitários, com corretagem e emolumentos
  somados à compra e abatidos da venda. A média é por ativo, mesmo em
  corretoras diferentes (e, no Prumo, em carteiras diferentes do mesmo
  titular: § 7.5). Fonte: IN RFB 1.585/2015, arts. 56, § 3º, e 58; P&R
  708, 719 e 720.
- Desdobramento e grupamento não mudam o custo total (art. 58, § 7º, II; P&R
  722). Bonificação entra pelo valor capitalizado por ação que a empresa
  informa (P&R 721).

### 2.2 Day trade

- **O que é:** compra e venda do mesmo ativo no mesmo dia, na mesma
  instituição. A quantidade casada é day trade, casando a primeira compra com a
  primeira venda, sucessivamente. O estoque de antes do dia não entra. Fonte:
  IN RFB 1.585/2015, art. 65, §§ 1º a 3º; P&R 705.
- **Alíquota:** 20%. Fonte: Lei 11.033/2004, art. 2º, I; P&R 706.
- **Sem isenção:** o limite de R$ 20 mil não se aplica ao day trade (art. 65,
  § 15; P&R 707).
- **Compensação separada:** prejuízo de day trade só abate lucro de day trade,
  e prejuízo comum só abate lucro comum (art. 64; P&R 709).
- **IR retido de 1%** sobre o resultado positivo, pela corretora (Lei
  9.959/2000, art. 8º; P&R 712 e 713).
- O Prumo identifica o day trade sozinho, pelo dia e pelo ativo do
  lançamento (o livro não guarda a corretora: ver § 7.2). FII e Fiagro também
  têm day trade (o casamento tira a compra do preço médio), mas o resultado
  fica no grupo do próprio fundo, que já é 20%.
- A base do 1% retido é o resultado positivo **de cada dia**, com a perda de
  day trade do mesmo dia compensada (IN RFB 1.585/2015, art. 65, § 1º, II, e
  § 4º; P&R 705). Dia de prejuízo não retém nada e não abate o lucro de outro
  dia. Ver § 2.7 e a dúvida § 5.11.

### 2.3 FII e Fiagro

- **Venda de cotas:** 20% sobre o ganho líquido, **sem a isenção de R$ 20
  mil**. Fonte: Lei 8.668/1993, art. 18 (red. Lei 9.779/1999) para FII e art.
  20-D (Lei 14.130/2021) para Fiagro; IN RFB 1.585/2015, arts. 37 e 56, § 1º,
  I, "e".
- **Compensação:** prejuízo na venda de cotas só compensa com ganho de fundo
  **da mesma espécie** (IN RFB 1.585/2015, art. 37, § 2º). O Prumo mantém um
  grupo para FII e outro para Fiagro (ver dúvidas, § 5).
- **Rendimento distribuído:** isento para pessoa física quando as cotas são
  negociadas só em bolsa ou balcão organizado, o fundo tem **pelo menos 100
  cotistas**, a pessoa tem **menos de 10%** das cotas (ou dos rendimentos) e o
  grupo de cotistas ligados tem menos de 30%. Fonte: Lei 11.033/2004, art. 3º,
  III e § 1º (red. Lei 14.754/2023); P&R 738, VII.

### 2.4 ETF de renda variável e BDR

- **Alíquota:** 15% na operação comum, 20% no day trade, no mesmo grupo de
  compensação das ações.
- **Sem a isenção de R$ 20 mil:** a isenção é só para ações. ETF: IN RFB
  1.585/2015, art. 59, § 2º ("quotas dos fundos de investimento em índice de
  ações"); P&R 707. BDR: IN RFB 1.585/2015, art. 56, § 1º, I, "a" (BDR em bolsa
  é ganho líquido) e Lei 11.033/2004, art. 3º, I (isenção só para ações).
  Solução de Consulta Cosit 39/2022 no mesmo sentido.
- As vendas de ETF e BDR não somam no isentômetro de ações.

### 2.5 Criptoativos (no Brasil)

- **Isenção:** mês em que o **total alienado do conjunto de criptoativos**
  (todos os tipos: bitcoin, altcoins, stablecoins, NFT) não passa de **R$
  35.000,00**. Passou, todo o ganho do mês é tributado. Fonte: Lei 9.250/1995,
  art. 22, II (red. Lei 11.196/2005); P&R 653, item 2.
- **Alíquotas:** ganho de capital pela tabela progressiva: 15% até R$ 5
  milhões de ganho, 17,5% de R$ 5 a 10 milhões, 20% de R$ 10 a 30 milhões e
  22,5% acima. Fonte: Lei 8.981/1995, art. 21 (red. Lei 13.259/2016); P&R 574.
- **Sem compensação:** o ganho é apurado por alienação, e prejuízo de uma não
  abate o lucro de outra (IN SRF 84/2001, art. 2º, parágrafo único; P&R 583).
- **DARF 4600**, até o último dia útil do mês seguinte (P&R 653).
- Cripto custodiada ou negociada **no exterior** segue outra regra desde
  1/1/2024: é aplicação financeira no exterior, a **mesma lei** das ações e
  REITs dos EUA (§ 10): 15% na declaração anual, sem isenção (Lei
  14.754/2023, art. 3º, § 1º, I; IN RFB 2.180/2024, art. 9º, §§ 1º e 2º;
  P&R 473 e 653, item 1). Em custódia própria, vale a residência da pessoa
  (P&R 473). O Prumo **não** sabe onde a cripto está guardada (exchange
  brasileira ou estrangeira): ela fica na regra do Brasil, e o caso do
  exterior não é calculado.

### 2.6 Compensação de prejuízo: o que compensa com o quê

| Grupo no Prumo | Entra | Alíquota | Prejuízo compensa com |
|---|---|---|---|
| `common` | ações, ETF e BDR em operação comum | 15% | lucro comum de ações, ETF e BDR |
| `day_trade` | day trade de ações, ETF e BDR | 20% | lucro de day trade |
| `real_estate_fund` | FII (comum e day trade) | 20% | lucro na venda de FII |
| `agribusiness_fund` | Fiagro (comum e day trade) | 20% | lucro na venda de Fiagro |
| — | cripto | 15% a 22,5% | não compensa |

- O prejuízo vale nos meses seguintes, sem prazo, e atravessa o ano: prejuízo
  de dezembro compensa em qualquer mês do ano seguinte (P&R 711).
- Prejuízo não volta para meses anteriores (P&R 710).
- A tela mostra o saldo de cada grupo **mês a mês**, na coluna "Prejuízo a
  compensar" da tabela dos meses: o que sobra no fim do mês, o que compensou
  lucro e o que entrou, mais o saldo de 1º de janeiro e o de 31/12. É o que
  vai, mês a mês, no Demonstrativo de Renda Variável (P&R 711).

### 2.7 IR retido na fonte ("dedo-duro")

- **Operação comum em bolsa:** a corretora retém **0,005%** do valor de cada
  venda no mercado à vista (ações, ETF, BDR, FII e Fiagro). A retenção do mês
  é a **soma** das operações; se a soma dá **R$ 1,00 ou menos**, nada é
  retido. Fonte: Lei 11.033/2004, art. 2º, § 1º, IV, e §§ 4º e 5º; IN RFB
  1.585/2015, art. 63, IV, e §§ 4º e 5º; P&R 706.
- **Day trade:** **1%** do resultado positivo de cada dia, com as perdas de
  day trade do mesmo dia compensadas (Lei 9.959/2000, art. 8º; IN RFB
  1.585/2015, art. 65, § 1º, II, e § 4º; P&R 705 e 712). O day trade não paga
  os 0,005%.
- Cripto não tem retenção (não é bolsa).
- O retido **abate o imposto do mês** em bolsa (código 6015). O que sobra passa
  para os meses seguintes **só dentro do ano-calendário**. A sobra de dezembro
  não vai para o ano seguinte: a do 0,005% compensa na declaração anual, e a
  do day trade pode ser pedida em restituição. Fonte: Lei 11.033/2004, art. 2º,
  § 7º; IN RFB 1.585/2015, art. 63, § 8º, e art. 65, §§ 8º e 9º; P&R 714 e 715.

**De onde vem o valor.** O livro não guarda a nota de corretagem. Por mês:

1. se a pessoa informou o IR retido do mês ("Informar o valor da nota", na
   apuração do mês), vale o dela (`tax_withholding_informed`);
2. senão, vale **a regra**: o que a corretora é obrigada a reter, pela conta
   acima, com as vendas do próprio livro. O mês leva o aviso
   `withholding_by_rule` ("confira na nota de corretagem").

A regra supõe **uma corretora só**, como o casamento do day trade: a dispensa
de R$ 1,00 e o day trade são por instituição, e com duas corretoras a conta
pode dar um pouco diferente da nota. É por isso que o valor da nota, quando
informado, substitui a regra. Exemplo (P&R 725, item 1): venda à vista de R$
130.000,00 com ganho de R$ 20.000,00: imposto de R$ 3.000,00, retenção de R$
6,50 (0,005%), DARF de R$ 2.993,50.

### 2.8 DARF

- **Código 6015** (ganho líquido em bolsa: comum, day trade, FII e Fiagro
  juntos num DARF só) e **4600** (ganho de capital: cripto). Fonte: P&R 730 e
  653.
- **Vencimento:** último dia útil do mês seguinte ao da apuração. Fonte: IN
  RFB 1.585/2015, art. 56, § 5º; P&R 730.
- **Valor mínimo:** DARF abaixo de **R$ 10,00** não é pago. O valor soma ao
  imposto do mesmo código dos meses seguintes até chegar a R$ 10,00, e então
  vence no prazo do último mês. Fonte: Lei 9.430/1996, art. 68, caput e § 1º.
  O acúmulo atravessa o ano.
- **Dia útil:** dia com expediente bancário. Fora sábado, domingo e feriado
  nacional (Leis 662/1949, 6.802/1980, 9.093/1995 e 14.759/2023), o calendário
  também fecha Carnaval, Corpus Christi e 31/12. Na dúvida, o vencimento vai
  para antes. A tabela foi conferida contra a
  [Agenda Tributária da Receita](https://www.gov.br/receitafederal/pt-br/assuntos/agenda-tributaria)
  (código 6015, jan/2025 a nov/2026). Por exemplo, o DARF de novembro de 2025
  venceu em **30/12/2025**.

### 2.9 Proventos: dividendos e JCP, e o que mudou

**JCP:** tributação exclusiva na fonte. O imposto retido não compensa na
declaração (P&R 320).

- **2025:** 15%. Fonte: Lei 9.249/1995, art. 9º, § 2º (redação até 2025); P&R
  320.
- **2026:** **17,5%**. Fonte: Lei 9.249/1995, art. 9º, § 2º, na redação da
  [LC 224/2025](https://www.planalto.gov.br/ccivil_03/leis/lcp/Lcp224.htm), art.
  8º, publicada em 26/12/2025 e com efeitos desde 1/1/2026 (art. 14, III).

**Dividendos:**

- **2025:** isentos, sem retenção (Lei 9.249/1995, art. 10).
- **2026:** continuam isentos na declaração, mas a
  [Lei 15.270/2025](https://www.planalto.gov.br/ccivil_03/_ato2023-2026/2025/lei/L15270.htm)
  (de 26/11/2025, efeitos desde 1/1/2026) criou o art. 6º-A da Lei 9.250/1995:
  - quando uma **mesma empresa** paga a uma pessoa **mais de R$ 50.000,00 no
    mês**, retém **10% sobre o total** (não só sobre o excedente);
  - lucro apurado até 2025, com distribuição aprovada até 31/12/2025 e paga nos
    termos aprovados, fica de fora;
  - a retenção é antecipação do **IRPF mínimo** (art. 16-A): a partir do
    ano-calendário 2026, para quem tem renda total acima de R$ 600 mil no ano,
    alíquota de até 10%. A base inclui os ganhos líquidos em bolsa; ficam de
    fora, entre outros, a poupança e os rendimentos de FII e Fiagro com pelo
    menos 100 cotistas e cotas só em bolsa.
- Os pagamentos do mês da mesma empresa somam (P&R 276): o Prumo junta os
  dividendos por **CNPJ** (ON e PN da mesma empresa são um pagador só, § 2.10)
  e marca o mês que passou de R$ 50 mil, com os 10% que a regra manda reter e
  o retido que veio no provento, lado a lado. A exceção do lucro de até 2025
  aprovado até 31/12/2025 o Prumo não tem como saber: por isso a retenção da
  regra é só mostrada, nunca somada.
- **Não calcula o IRPF mínimo.**

**O que caducou: MP 1.303/2025.**

- A [MP 1.303](https://www.planalto.gov.br/ccivil_03/_ato2023-2026/2025/Mpv/mpv1303.htm),
  de 11/06/2025, unificaria em 17,5% a tributação de aplicações financeiras e
  de cripto a partir de 2026. Ela também acabaria com a isenção de R$ 20 mil e
  com a de R$ 35 mil, taxaria em 5% os rendimentos novos de FII e Fiagro e
  levaria o JCP a 20%.
- Ela **perdeu a eficácia em 8/10/2025**, depois de retirada de pauta na
  Câmara (Ato do Presidente do Congresso Nacional 67/2025), e não foi
  convertida em lei. Como os efeitos só começariam em 2026, nada dela vale em
  2025 nem em 2026.
- O único ponto que voltou foi o JCP, e com outra alíquota (17,5%), por outra
  lei (LC 224/2025).

### 2.10 IRPF: Bens e Direitos e rendimentos

**Bens e Direitos**, pelo **custo de aquisição** em 31/12 (não pelo valor de
mercado):

| Instrumento | Grupo | Código |
|---|---|---|
| Ações e units | 03 | 01 |
| FII | 07 | 03 |
| Fiagro | 07 | 02 |
| ETF de renda variável | 07 | 09 |
| BDR | 04 | 04 |
| Bitcoin | 08 | 01 |
| Outras criptomoedas (altcoins) | 08 | 02 |
| Stablecoins (USDT, USDC, BRZ, DAI...) | 08 | 03 |

- Os códigos de cripto vêm da P&R 473.
- Os demais vêm do programa IRPF 2026 e só foram confirmados em fonte
  secundária (informes de corretoras). Para 2026, são os mesmos até a Receita
  publicar o programa IRPF 2027. Ver dúvidas (§ 5).

**Rendimentos:**

- **Isentos:**
  - `09`: lucros e dividendos;
  - `20`: lucro de ações em mês com vendas até R$ 20 mil;
  - `05`: ganho em cripto em mês com alienações até R$ 35 mil;
  - rendimento de FII e Fiagro, informado em "Outros" (`99`).
- **Tributação exclusiva:** `10`, JCP, pelo valor líquido.
- **Renda variável:** os meses apurados vão para o "Demonstrativo de Apuração
  de Ganhos – Renda Variável". O prejuízo a compensar em 31/12 fica para o ano
  seguinte (P&R 711 e 729).

**Por fonte pagadora.** A ficha de rendimentos pede, em cada linha, o CNPJ e o
nome de quem pagou. O Prumo soma cada código por fonte pagadora e preenche os
dois do cadastro da CVM que ele já guarda para os fundamentos:

- **companhia** (dividendo e JCP): o emissor do ticker (as quatro letras) dá o
  código CVM que a B3 informa (`b3_issuer_cvm`), e o código dá o CNPJ e a razão
  social no cadastro de companhias abertas (`cvm_companies`,
  `cad_cia_aberta.csv`);
- **FII e Fiagro** (rendimento): o fundo do ticker pelo caminho único de
  ticker de FII → fundo (`Store::fund_cnpjs`): o CNPJ que a B3 lista para a
  sigla ou, sem ela, o desempate entre os fundos que declaram a raiz de ISIN no
  informe mensal ([`fundamentos.md`](fundamentos.md), "Ticker de FII →
  fundo"), com a razão social do informe (ou da B3, quando o fundo dela não
  está no informe: `payer_source: "b3_fund"`). É o CNPJ do fundo (ou da
  classe, depois da Resolução CVM 175). Antes, valia o informe mais novo da
  raiz de ISIN, e um fundo que preencheu o ISIN de outro levava o CNPJ errado
  ao informe de rendimentos.

Tickers com o mesmo CNPJ somam numa linha só. Sem cadastro (ativo que nunca
teve os fundamentos buscados, emissor fora da CVM), a linha sai pelo ticker,
escrito "CNPJ não encontrado": confira no informe de rendimentos. Cada linha
tem "Copiar" (ficha, código, CNPJ, nome e valor), e "Copiar o relatório" leva
todas de uma vez.

### 2.11 DARF pago em atraso: multa e juros

- **Multa de mora:** **0,33% por dia** de atraso, contado do dia seguinte ao
  vencimento até o dia do pagamento (dias corridos), com teto de **20%**.
  Fonte: Lei 9.430/1996, art. 61, caput e §§ 1º e 2º; P&R PJ, cap. XVIII, 001.
- **Juros de mora:** a **soma** da Selic de cada mês (a "acumulada
  mensalmente": as taxas mensais somadas, não compostas), do mês seguinte ao do
  vencimento até o mês anterior ao do pagamento, mais **1%** no mês do
  pagamento, sobre o imposto **sem** a multa. Fonte: Lei 9.430/1996, art. 61,
  § 3º, e art. 5º, § 3º; P&R 064; P&R PJ, cap. XVIII, 001.
- Os juros só começam no primeiro dia do mês seguinte ao do vencimento: pago
  ainda no mês do vencimento (o 6015 vence no último dia útil, então só sobra o
  fim de semana ou o 31/12), há multa e **não há juros**.
- O vencimento é o do DARF do mês; o DARF que somou meses abaixo do mínimo
  vence no prazo do último deles (Lei 9.430/1996, art. 68, § 1º), que é o que
  o Prumo já mostra.
- **A Selic do mês:** série **4390** do SGS do Banco Central (Selic acumulada
  no mês, % a.m.), em
  `https://api.bcb.gov.br/dados/serie/bcdata.sgs.4390/dados?formato=json`. É a
  taxa da tabela de acréscimos legais da Receita: o teste
  `interest_matches_the_receita_table_for_july_2026` refaz a tabela de juros
  para pagamento em julho de 2026 (a da Receita, republicada pelo CNB/SP) (vencimentos de janeiro de 2025 a junho de
  2026, de 20,11% a 1,00%) somando a série, e bate em todos os meses.
- O SGS publica o mês corrente acumulado até a véspera (em 27/11/2026, o de
  novembro dizia 0,87%). O Prumo só guarda **mês fechado há 4 dias**
  (`tax_selic_monthly`); mês que falta deixa os juros e o total **sem valor**,
  com o mês dito, em vez de somar uma taxa pela metade.
- A tarefa `tax_selic` roda a cada 6 horas e só vai à rede quando falta um mês
  fechado (uma resposta de menos de 1 KB, de janeiro de 2025 até hoje). Falha
  da fonte não derruba nada: o que está guardado continua valendo.
- A calculadora fica na linha do mês, em DARF vencido e não marcado como pago
  ("Multa e juros"): a
  pessoa escolhe o dia do pagamento e vê a conta e o que vai em cada campo do
  DARF (código, período de apuração, vencimento, principal, multa e juros). É
  estimativa; o Sicalc da Receita é quem emite.

## 3. O que o Prumo NÃO calcula

- Opções, termo, futuro, swap e mercado de balcão fora de bolsa.
- Exercício de opções. A venda por exercício não tem a isenção de R$ 20 mil, e
  o Prumo não sabe que uma venda veio de exercício.
- Aluguel de ações (BTC), tanto a remuneração do doador quanto a operação do
  tomador.
- Ouro ativo financeiro.
- ETF de renda fixa (outra regra, Lei 13.043/2014), fundos fora de bolsa,
  clubes de investimento e come-cotas.
- Ações fora de bolsa (ganho de capital).
- No exterior (§ 10): cripto em exchange estrangeira (o Prumo não sabe onde
  está guardada), renda fixa internacional lançada por valor (sem o valor em
  dólar de cada aplicação), entidade controlada e trust, e a opção de
  atualização a valor de mercado de 2023 (Abex). Ações, REITs, ETFs e
  títulos cotados nos EUA têm conta própria (§ 10).
- Cripto:
  - permuta de cripto por cripto (é alienação, mas o livro só tem compra e
    venda em reais);
  - alienações no exterior somando no limite de R$ 35 mil;
  - a regra de somar alienações parciais do mesmo bem até o fim do ano seguinte
    para escolher a faixa (P&R 574). O Prumo avisa quando o ganho do mês passa
    de R$ 5 milhões.
- Eventos societários além de desdobramento, grupamento e bonificação:
  incorporação, cisão, troca de ticker, amortização e devolução de capital,
  subscrição.
- A retenção na fonte da nota: sem o valor informado, o Prumo usa o que a
  regra manda reter, como se fosse uma corretora só (§ 2.7). Não confere se a
  corretora reteve certo.
- A corretora de cada negócio: o day trade é casado como se tudo fosse numa
  instituição só (§ 7.2).
- As condições de isenção do rendimento de FII e Fiagro (100 cotistas, menos de
  10% das cotas): o Prumo supõe que valem.
- IRPF mínimo (Lei 15.270/2025, art. 16-A) e a retenção de dividendos acima de
  R$ 50 mil: o Prumo guarda a regra, mas não apura o mínimo.
- O DARF pago de verdade: a marca de "pago" é da pessoa, na tela (§ 8), e não
  muda a conta. A multa e os juros (§ 2.11) são calculados para o dia que a
  pessoa escolhe, não lidos do DARF pago.
- Declaração em conjunto, espólio e não residente.
- Transferência de ativos entre pessoas (doação, herança, venda fora da
  bolsa): a transferência entre carteiras de titulares diferentes fica
  pendente, sem imposto (§ 7.5 e dúvida 5.15).
- CNPJ da fonte pagadora fora do cadastro da CVM (§ 2.10): a linha sai pelo
  ticker, e a pessoa confere no informe de rendimentos.

## 4. Arredondamento

- Valores intermediários com precisão total.
- O resultado de cada grupo, o imposto, o IR retido e o DARF são arredondados
  a centavos (meio centavo para cima).
- A Receita não publica a regra de arredondamento por linha do demonstrativo.
  Diferença de centavos contra o programa IRPF é esperada.

## 5. Dúvidas que pedem confirmação humana (contador ou Receita)

1. **Day trade no limite de R$ 20 mil.** O art. 59, I, da IN 1.585 fala no
   "total das alienações desse ativo" no mercado à vista, e o art. 65, § 15,
   diz só que o *ganho* de day trade não é isento. O Prumo **soma** as vendas
   em day trade no total, a leitura conservadora: pode tirar a isenção de um
   mês que outra leitura deixaria isento.
2. **FII e Fiagro, mesma espécie?** O art. 37, § 2º, da IN 1.585 limita a
   compensação a "fundo da mesma espécie". O Prumo separa FII de Fiagro, também
   a leitura conservadora. Falta confirmar como o programa IRPF trata Fiagro no
   demonstrativo de FII.
3. **Códigos de Bens e Direitos de ações, FII, Fiagro, ETF e BDR.** Os
   códigos (03/01, 07/03, 07/02, 07/09, 04/04) e os de rendimentos (09, 20, 05,
   99, 10) não aparecem na P&R 2026. Vieram de informes de corretoras: conferir
   no programa IRPF 2026 e, para 2026, no IRPF 2027.
4. **Cripto: ganho por alienação ou por mês?** O Prumo soma os lucros por
   alienação do mês e ignora os prejuízos (P&R 583). Confirmar se o lucro e o
   prejuízo do mesmo criptoativo no mesmo mês podem se compensar.
5. **31 de dezembro.** A Agenda Tributária de 2025 venceu o DARF em 30/12. O
   Prumo trata todo 31/12 como dia sem expediente. Conferir a Agenda de dezembro
   de 2026 quando sair. Carnaval e Corpus Christi também ficam fechados; nenhum
   dos dois cai no último dia útil de um mês entre 2025 e 2027.
6. **Sobra de IR retido no fim do ano.** O Prumo não leva a sobra para janeiro
   (P&R 715 para day trade e, por analogia, o § 7º do art. 2º da Lei 11.033
   para o 0,005%). Confirmar onde informar a sobra do 0,005% na declaração.
7. **Dividendos com retenção em 2026.** Confirmar em que ficha do IRPF 2027
   entram o dividendo com retenção de 10% e o imposto retido, que é antecipação
   do IRPF mínimo.
8. **JCP pelo valor líquido.** O Prumo leva o valor líquido para a linha 10.
   Confirmar no programa.
9. **Arredondamento.** Arredondar por grupo e por mês (§ 4) contra o que o
   programa IRPF faz.
10. **P&R 706** remete à "pergunta 682" para o IR retido no day trade. Parece
    um erro de numeração: o tema está na 712.
11. **Base do 1% do day trade.** O art. 65, § 1º, II, da IN 1.585 fala no
    resultado positivo "por dia, ativo e instituição"; o § 4º e a P&R 705
    admitem compensar as perdas de day trade do mesmo dia. O Prumo calcula o 1%
    sobre o resultado do dia com as perdas de todos os ativos compensadas.
    Confirmar com a nota da corretora: o mês com IR retido pela regra já leva o
    aviso "confira na nota", e o valor da nota, quando informado, vale no lugar.
12. **ETF e BDR em "Mercado à vista – ações".** O demonstrativo de renda
    variável só tem, no mercado à vista, "ações", "ouro" e "ouro fora da bolsa"
    (leiaute da DIRPF, registro 40). O Prumo soma ETF e BDR ao grupo das ações
    (o mesmo grupo de compensação, § 2.6) e os leva nesse campo. Confirmar no
    programa IRPF.
13. **1% do day trade de FII e Fiagro.** A ficha de FII não tem campo de IR na
    fonte de day trade (leiaute, registro 42: só o retido da Lei 11.033). O
    Prumo põe o 1% de todo o day trade no campo "IR fonte de day trade" da
    ficha das ações. Confirmar com o contador (é raro: só com day trade de
    fundo).
14. **DARF 6015 pago: em que mês e em que ficha.** Um DARF só paga as
    operações comuns, o day trade e os FII do mês, e o programa tem "Imposto
    pago" nas duas fichas. O Prumo mostra o DARF pago uma vez, no mês de
    apuração (o que juntou meses abaixo de R$ 10, no último deles, que é o mês
    em que ele aparece a pagar). Confirmar como repartir e em que mês informar.
15. **Transferência entre carteiras de titulares diferentes.** Ações que
    saem da carteira de um CPF para a de outro (ou para uma carteira fora do
    IR) podem ser doação (com ITCMD estadual e, quando o bem vai por valor
    acima do da declaração, ganho de capital de quem doa; a Lei 9.532/1997,
    art. 23, trata da doação em adiantamento da legítima), venda
    entre pessoas fora da bolsa (ganho de capital no GCAP, não renda variável)
    ou só um acerto de cadastro (a ação sempre foi do outro). O livro não diz
    qual. O Prumo **não calcula imposto nenhum** sobre o ticker transferido: ele
    sai da conta dos dois titulares, inteiro (inclusive as vendas de antes da
    transferência, como os outros eventos que tiram o ticker, § 7.2), e
    aparece como pendente ("O que não foi calculado" e a lista de
    transferências pendentes). Confirmar com o contador o que foi e como
    declarar, nos dois CPFs.

16. **Códigos dos bens no exterior.** Ação e REIT em 03/01, ETF em 07/09,
    título do Tesouro americano em 04/02 e o país 249 (Estados Unidos)
    vieram de guias de corretoras, não da Receita (a P&R 474 diz só "no
    respectivo Grupo e Código"); há guia que põe o REIT em 07/99. Conferir no
    programa IRPF.
17. **Dia sem PTAX.** A lei manda a cotação "para a data do fato gerador"
    (Lei 14.754/2023, art. 15) e não diz o que fazer em fim de semana ou
    feriado. O Prumo usa a PTAX do último dia útil antes (até 7 dias) e
    mostra de que dia ela é ao lado do valor.
18. **PTAX de venda no custo.** A IN RFB 2.180/2024 (art. 57) e a P&R 474
    convertem o custo pela PTAX de **venda** da data da compra; o Perguntas e
    Respostas da Fazenda sobre a Lei 14.754 (versão após a IN 2.180, item 21)
    fala na de **compra** para o custo. O Prumo segue a IN e a P&R (a norma e
    o texto mais novo) e marca o ponto.
19. **Custo médio no exterior.** A lei não diz o método de custo para
    aplicação financeira (para a controlada fala em "custo de aquisição
    médio", art. 7º, § 1º; para a moeda em espécie, custo médio ponderado,
    IN, art. 7º, § 3º). O Prumo usa o custo médio ponderado em reais, como no
    Brasil. Confirmar (a outra leitura seria PEPS).
20. **Dedução com perda no ano.** A dedução do imposto pago lá fora "não
    poderá exceder a diferença entre o IRPF calculado com a inclusão do
    respectivo rendimento e o IRPF devido sem a sua inclusão" (Lei, art. 4º,
    § 1º), e a de uma aplicação não serve a outra (IN, art. 12, § 2º).
    Quando a base cobre todos os rendimentos com imposto lá fora, o teto de
    cada um é 15% dele. Quando a perda come parte deles (base positiva menor
    que a soma), o teto depende da ordem em que se tira cada rendimento: a
    dedução e o imposto ficam **pendentes**, sem conta.
21. **O campo "Imposto pago no Exterior".** A P&R 474 pede o imposto pago
    "passível de ser deduzido". O Prumo mostra o retido (30%) e, ao lado,
    quanto dele deduz (até 15% de cada rendimento): confirmar qual dos dois
    o programa espera (ele pode aplicar o limite sozinho).
22. **Juros acumulados na compra do Treasury.** Comprado entre dois cupons,
    o Treasury sai pelo preço sujo (limpo + juros acumulados até a
    liquidação, `docs/treasuries.md`). O Prumo soma tudo ao custo de
    aquisição e trata o cupom inteiro como juro (15%); a diferença volta
    como ganho menor na venda ou no vencimento. A Lei 14.754/2023 e a IN RFB
    2.180/2024 não dizem se a parte dos juros acumulados pagos abate o
    primeiro cupom (o que mudaria a repartição entre os anos, não o total):
    confirmar com o contador. A conta segue feita, com a dúvida à vista, como
    nas 5.18 e 5.19.

## 6. Como ler a saída

- `monthly::assess(&TaxInput, até_o_ano)` devolve um `MonthReport` por mês,
  com estas partes:
  - `sales`: vendas e resultados por instrumento, comum e day trade;
  - `exemptions`: o isentômetro, com vendas, limite, quanto falta, se o mês é
    isento e o lucro isento;
  - `pools`: resultado, prejuízo antes, usado e depois, base, alíquota e
    imposto de cada grupo;
  - `capital_gain`: a cripto;
  - `withholding`: o IR retido, com as bases e o valor da regra (0,005% e
    1%), o informado (se houver), o que abateu e o que sobra;
  - `darfs`: código, imposto, acumulado, se paga, valor, vencimento e o que
    fica para o mês seguinte;
  - `notices`: avisos.
- `irpf::annual_report(&TaxInput, proventos, ano)` devolve:
  - `assets`: Bens e Direitos;
  - `exempt_income` e `exclusive_income`: os rendimentos;
  - os meses do ano;
  - o prejuízo e o DARF pendente em 31/12;
  - a sobra de IR retido.
- Cada linha de rendimento traz `by_payer`: os tickers, o CNPJ e o nome da
  fonte pagadora (`Payer`, quando o Prumo achou na CVM), o bruto, o retido e o
  líquido, e os meses de dividendo acima do limite da retenção de 2026.
- `late::late_charge(regra, principal, vencimento, pagamento, selic)` devolve
  os dias de atraso, a multa (taxa e valor), os meses de Selic somados, o 1% do
  mês do pagamento, os juros e o total (sem valor quando falta a Selic de algum
  mês).

## 7. Ligação com o livro

A ponte mora em `backend/src/domain/tax_book.rs` (pura, com teste) e é lida
por `http/tax.rs`. Ela monta o `TaxInput` a partir do livro de lançamentos
(`transactions`) e dos proventos (`income_events`), sempre em reais.

### 7.1 Instrumento fiscal de cada ativo

O IR não vê a carteira como a carteira se vê. Cada ativo tem
`assets.tax_instrument` (migração 0015):

| Instrumento | Quando é o padrão |
|---|---|
| `stock` | Ações Nacionais que não são ETF nem BDR |
| `etf` | ETF de renda variável da B3: fundo de índice pelo nome ("fundo de índice", "ETF"), o ETF de bitcoin (Cripto negociado na B3), o de S&P 500 (Ações Internacionais na B3), o de IFIX |
| `bdr` | código com 31 a 35 ou 39 no fim (`AAPL34`) ou DRN/DR1/DR2/DR3/DRE no nome |
| `real_estate_fund` | FIIs |
| `agribusiness_fund` | FIIs com "agro" no nome |
| `crypto` | Cripto fora da B3 |
| `unsupported` | Renda Fixa e Renda Fixa Internacional (inclusive Tesouro e ETF de IMA-B), ETF de renda fixa em outra classe, Ações Internacionais e REITs fora da B3 (estes têm a conta do exterior, § 10) |

- O padrão sai de `TaxInstrument::default_for` (classe, `listed_on_b3` e as
  mesmas pistas de ETF e BDR que `quotes::classify_b3` usa). A migração 0015
  faz a mesma conta em SQL para os ativos que já existiam, e o teste dela
  confere as duas com uma carteira fictícia.
- A pessoa troca na folha do ativo ("No imposto de renda"), com a explicação
  de cada escolha. Sem escolha (`tax_instrument_custom = false`), o
  instrumento acompanha o padrão quando a marca da B3 ou o nome mudam.
- `unsupported` tira o ativo inteiro da conta e o lista em "não calculado".
- Lançamento de ativo já removido usa o instrumento do mesmo ticker que
  ainda está na carteira, ou o padrão da foto que o lançamento guardou.

### 7.2 Do lançamento à operação do IR

O preço médio da Receita é por ticker: os lançamentos se juntam pelo
símbolo. Cada ticker é convertido na ordem do livro.

| Lançamento | No IR |
|---|---|
| `opening` no começo do livro | posição de partida (`OpeningPosition`), com o custo do saldo inicial |
| `opening` no meio do livro, com posição | bonificação com o custo informado (entram cotas com custo, sem negócio) |
| `opening` depois de a posição zerar | compra |
| `opening` sem preço | o ticker sai: sem custo não há preço médio |
| `buy` / `sell` | compra e venda, com preço e taxas × câmbio do lançamento |
| `split` / `reverse_split` | fator = (posição ± cotas) ÷ posição |
| `bonus` | bonificação com o custo atribuído (zero sem preço) |
| `adjustment` | muda a quantidade com o custo total igual, como no livro, e vira aviso |
| `adjustment` que zera a posição | o ticker sai (se foi venda, falta o preço) |
| `amortization` | o lançamento sai e vira aviso: o custo fica maior que o real |
| `redemption` | o ticker sai (é regra de renda fixa) |
| `transfer_out` / `transfer_in` entre carteiras do mesmo titular | nada: as duas pernas saem (a posição e o custo do CPF não mudam) |
| `transfer_out` / `transfer_in` com outro titular ou carteira fora do IR | o ticker sai, pendente (§ 7.5, dúvida 5.15) |

- **Desdobramento e grupamento.** A B3 informa as cotas recebidas ou
  perdidas, e o livro guarda assim; o domínio do IR quer o fator. A conversão
  usa a posição do próprio IR naquele dia: o IR aplica os eventos do dia antes
  dos negócios (`positions::replay`), então o fator sai sobre a posição antes
  das compras e vendas do dia, e a quantidade no fim do dia fecha com a do
  livro. Um grupamento de 3 para 1 tem fator 1/3, que não cabe em decimal: o
  domínio arredonda a quantidade a 10 casas depois do fator (a precisão do
  livro), e 99 cotas viram 33, não 32,999….
- **Dólar.** Preço e taxa de cada lançamento vão a reais pelo `fx_rate`
  gravado nele (o câmbio do dia do negócio).
- **Corretora e IR retido.** O livro não guarda a corretora nem a nota: o day
  trade é casado como se fosse uma corretora só, e o IR retido do mês sai pela
  regra (§ 2.7), com o aviso "confira na nota". A pessoa informa o retido da
  nota por mês, e ele vale no lugar da regra.
- Um evento que não fecha com a posição do dia (desdobramento sem posição,
  venda maior que a posição pela ordem do IR) tira o ticker da conta, com o
  motivo.

### 7.3 Proventos

Entram os recebidos até hoje; estimativa (`source = estimate`) e
provisionado (pagamento no futuro) não entram.

| Provento | Ativo | No IRPF |
|---|---|---|
| dividendo | ação (ou ativo removido) | isento, `09` |
| JCP | ação (ou ativo removido) | tributação exclusiva, `10` |
| rendimento ou dividendo | FII ou Fiagro | isento, `99` |
| rendimento | ativo removido | isento, `99` |
| qualquer | BDR | fora: rendimento do exterior |
| dividendo, rendimento, juro | ação, REIT ou título cotado nos EUA (ou removido, com o ticker no livro do exterior) | exterior (§ 10) |
| qualquer | ETF, cripto, fora do IR | fora |
| amortização, outro | qualquer | fora |

O JCP retido na fonte é **15% até 2025 e 17,5% desde 2026**, pela data do
pagamento (`domain::income::jcp_withholding_rate`, a mesma alíquota da tabela
do IR, conferida em teste).

### 7.4 Saldo de antes do Prumo e DARF pago

As três tabelas abaixo são **por titular** (`taxpayer_id`, migração 0045): o
saldo, a marca de pago e o IR retido de um titular nunca valem para outro.

- `tax_carryforward` (0015): o prejuízo a compensar por grupo e o imposto
  abaixo do mínimo ainda não pago, como estavam em 1º de janeiro do primeiro
  ano apurado (`year`). Sem linha, a conta começa do zero no primeiro ano com
  regra (2025). Com o saldo em 1/1/2026, pedir 2025 é erro
  (`tax_year_before_balance`).
- `tax_darf_payments` (0015): a marca de "paguei" por ano, mês e código, com o
  valor de quando a pessoa marcou. Se o livro muda depois, a tela avisa que o
  DARF de agora é outro valor. A marca não muda a conta.
- `tax_withholding_informed` (0029): o IR retido do mês que a pessoa leu na
  nota (ano, mês, valor). Sem linha, vale a regra.
- `tax_selic_monthly` (0029): a Selic de cada mês fechado (SGS 4390), dado
  público compartilhado entre as carteiras, para os juros do DARF em atraso.

### 7.5 Por titular (várias carteiras)

A Receita apura por CPF: o preço médio é um só por ativo, o limite de R$ 20
mil é do total vendido pela pessoa no mês, e o prejuízo a compensar é dela.
Com várias carteiras (migração 0045, `docs/carteiras-migracao.md`):

- **Titular** (`taxpayers`): quem declara (o CPF, sem guardar o número). Toda
  pessoa tem o "Eu"; a carteira de familiar ganha outro titular.
  `portfolios.taxpayer_id` diz de quem é cada carteira; nulo = fora do IR.
- **A apuração de um titular** lê o livro e os proventos de **todas** as
  carteiras dele, arquivadas inclusive (a venda aconteceu), e `tax_book::book`
  junta tudo por ticker: preço médio único por CPF (o mesmo ticker em duas
  carteiras), o day trade casado entre carteiras (compra numa e venda na outra
  no mesmo dia), o isentômetro com as vendas de todas, o prejuízo, os DARFs, o
  IR retido, Bens e Direitos e a ficha a ficha (§ 9.4) do titular.
- **Outro titular, apuração à parte** (resposta 4 do dono): isenção, prejuízo
  a compensar, DARF, IR retido, saldo de antes do Prumo e Bens e Direitos
  próprios. Nunca soma com os do "Eu". Carteira **fora do IR** não entra em
  apuração nenhuma.
- **Rotas**: `/portfolios/{pid}/tax/*` apura o titular da carteira (duas
  carteiras do mesmo titular dão a mesma resposta); "Todas" apura o "Eu";
  carteira fora do IR responde `not_taxed` (`docs/api.md`, "IR por titular").
- **Transferência entre carteiras** (`transfer_out`/`transfer_in`, com o custo
  médio): não é venda. Entre carteiras do mesmo titular é **não-evento**: as
  duas pernas saem do livro do IR, e a posição e o custo do CPF seguem iguais.
  Com outro titular, ou com carteira fora do IR, não há regra segura (dúvida
  5.15): o ticker sai da conta dos dois lados e aparece como **pendente**, sem
  imposto calculado.
- O mesmo ticker com instrumento fiscal diferente em duas carteiras do mesmo
  titular (FII numa, ETF na outra) não fecha: o ticker sai
  (`conflicting_instruments`), como no livro de uma carteira só.
- **Isentômetro no Telegram** (`tax_exemption`): um aviso por titular, com a
  apuração dele; o do outro titular leva o nome ("Ana já vendeu 85% do limite
  de isenção de ações do mês"). A chave do aviso do "Eu" é a de antes das
  carteiras (nada é reenviado); a de outro titular leva o id dele.
- As três tabelas de § 7.4 têm a chave pelo titular desde a contração 0046:
  carteira de outro titular grava o saldo, o DARF pago e o IR retido dele.

## 8. A tela Impostos

Impostos (`#/impostos`; antes, uma seção de Ajustes). Desenho em `docs/design.md` § 10.

- A tela é do **titular** da carteira escolhida ("Todas" = o "Eu"), com o
  nome dele no topo quando a pessoa tem mais de um; carteira fora do IR diz
  isso em vez da apuração. A transferência com outro titular aparece como
  pendente, com a dúvida 5.15 (§ 7.5).

- A **resposta do topo**: DARF em atraso ou a pagar de todos os anos com
  regra (soma, vencimento e o link para a linha de cada mês), ou "Nenhum DARF
  em aberto". Em atraso é o DARF de R$ 10 ou mais, não marcado como pago, com
  vencimento antes de hoje (em Brasília).
- O **aviso de responsabilidade** do topo desta página, sempre à vista (em uma
  linha; o resto do aviso de cima desta página vai no ⓘ).
- O **isentômetro** do mês de hoje: o título diz quanto ainda cabe nas vendas
  de ações (ou quanto passou), com a barra das vendas contra o limite.
- Os **meses do ano**: vendas de ações, imposto, DARF (código e valor),
  vencimento e a marca de pago; abaixo do mínimo, "soma no mês seguinte". DARF
  vencido e não pago fica "Em atraso", com "Multa e juros" (§ 2.11). Cada mês
  com movimento abre a apuração por grupo (resultado, prejuízo antes,
  compensado, base, alíquota, imposto, prejuízo que fica), a cripto e o IR
  retido (pela regra ou da nota, com "Informar o valor da nota").
- O **prejuízo a compensar** de cada grupo, mês a mês, numa coluna da mesma
  tabela (§ 2.6).
- A **declaração do ano**, em duas visões no seletor do painel: **ficha a
  ficha** (a que abre; § 9), com cada campo do programa IRPF, o "Copiar" por
  campo, o CSV de cada ficha e a impressão; e o **resumo**: Bens e Direitos
  com o custo em 31/12 e os rendimentos isentos e de tributação exclusiva numa
  tabela só, uma linha por fonte pagadora com ficha, código, CNPJ e nome
  (§ 2.10), cada linha com "Copiar" e o relatório inteiro em "Copiar o
  relatório". O título diz quanto há para preencher ("Declaração de 2025: 7
  bens, 4 linhas de rendimento e 3 meses de renda variável").
- **O que não foi calculado**: o que saiu do livro e dos proventos, com o
  motivo.
- **Exterior: Lei 14.754** (§ 10), na Declaração anual: o título diz quanto
  vai de imposto na declaração (ou por que não vai, ou que fica pendente), a
  apuração do ano, as vendas com a PTAX de cada data, os dividendos e juros
  com o retido nos EUA e quanto dele deduz, os avisos, o que ficou fora e a
  regra com a fonte. No Imposto do mês, uma nota curta lembra que o exterior
  é anual e leva à declaração. O provento de ativo dos EUA já removido
  deixou de entrar como dividendo brasileiro (09).
- **O que o Prumo cobre**: cada regra do ano com o número e a fonte (da tabela
  do servidor) e o que fica fora (§ 3), com o porquê.
- As **dúvidas do § 5** aparecem como "Ponto a confirmar com contador" ao lado
  do número que elas mexem: o day trade no isentômetro (5.1), o prejuízo de
  Fiagro (5.2), os códigos da declaração (5.3), a cripto por venda (5.4), o
  DARF de novembro perto de 31/12 (5.5), a sobra de IR retido (5.6), o
  dividendo com retenção (5.7), o JCP líquido (5.8) e, nas fichas, ETF e BDR
  em "Mercado à vista – ações" (5.12), o 1% do day trade de FII (5.13), o
  DARF pago (5.14), no titular, a transferência entre titulares (5.15) e,
  no exterior, os códigos (5.16), o dia sem PTAX (5.17), a PTAX do custo
  (5.18), o custo médio (5.19), a dedução com perda no ano (5.20) e o campo
  do imposto pago lá fora (5.21) e os juros acumulados na compra do
  Treasury (5.22).
- O **saldo de antes do Prumo**, para informar e editar.
- O olho fechado mascara todo R$ e toda quantidade (percentuais e datas
  ficam), inclusive na discriminação das fichas e no nome dos botões. O
  "Copiar" e o CSV levam o valor de verdade, só quando a pessoa clica: é o que
  ela pediu. A impressão sai como a tela está (mascarada com o olho fechado,
  e a tela avisa).

## 9. Arquivo para importar no programa: por que não há

A análise de mercado apontou a lacuna "arquivo da declaração pronto para
importar". Antes de gerar qualquer arquivo, a pergunta foi: o programa IRPF
aceita importar dados de outro programa, num formato oficial e documentado?

### 9.1 O que o programa IRPF importa hoje

- **A declaração do ano anterior** da própria pessoa (o arquivo `.DEC`
  gravado pelo programa, ou a cópia baixada do e-CAC), para começar a nova.
- **A pré-preenchida**: entrando com a conta gov.br prata ou ouro, o programa
  (ou o online, ou o aplicativo) baixa da Receita a declaração do ano
  anterior, o Carnê-Leão e o que **terceiros mandam à Receita** (empregador
  pelo eSocial e pela EFD-Reinf, imobiliárias pela Dimob, cartórios pela DOI,
  saúde pela DMED, bancos e corretoras pela e-Financeira, exchanges de
  cripto). De 2014 a 2020 isso era um arquivo baixado do e-CAC; hoje é pela
  conta gov.br, sem arquivo.
  ([gov.br › Declaração pré-preenchida](https://www.gov.br/receitafederal/pt-br/assuntos/meu-imposto-de-renda/preenchimento/declaracao-pre-preenchida))
- **Carnê-Leão e GCAP**: os programas auxiliares da própria Receita.

Nenhum desses caminhos aceita dado vindo de um programa de terceiros: a
corretora entra na pré-preenchida mandando a e-Financeira à Receita, não por
arquivo do investidor.

### 9.2 Leiaute oficial

- A Receita publica o **leiaute do arquivo da declaração** (`.DEC`, "o
  arquivo IRPF gravado para entrega à RFB") em
  [Documentos técnicos › DIRPF](https://www.gov.br/receitafederal/pt-br/centrais-de-conteudo/publicacoes/documentos-tecnicos/dirpf).
  O mais novo é o **de 2023**
  ([PDF](https://www.gov.br/receitafederal/pt-br/centrais-de-conteudo/publicacoes/documentos-tecnicos/dirpf/leiaute-dirpf-2023.pdf));
  a página foi atualizada em 27/05/2024 e não há leiaute de 2024, 2025 nem
  2026.
- É o leiaute da **declaração inteira** (cabeçalho com CPF e identificação,
  totais, recibo, trailer), não um formato de entrada de bens e rendimentos.
- Ele traz `NR_HASH` ("hash calculado sobre todos os registros") e
  `NR_CONTROLE` ("número de controle") em cada registro, **sem dizer como se
  calculam**. Gerar um arquivo que o programa aceite exigiria engenharia
  reversa dessas somas, num leiaute de três exercícios atrás.
- Não existe validador público para arquivo de terceiros: quem valida é o
  próprio programa, na importação e na transmissão.

### 9.3 Decisão

Pela regra da frente, só se gera arquivo num leiaute oficial e documentado.
O único leiaute publicado não serve: somas de controle não documentadas,
desatualizado e para a declaração inteira. Um arquivo que o programa
aceitasse com um campo trocado em silêncio poderia estragar a declaração da
pessoa. **O Prumo não gera arquivo de importação.** A tela diz isso e por quê,
no topo da visão "Ficha a ficha".

### 9.4 Ficha a ficha (o que o Prumo entrega)

`GET /tax/irpf/{year}/program` (`domain/tax/program.rs`, puro) e a visão
"Ficha a ficha" da declaração (`features/tax/ProgramSheets.tsx`, com os
campos em `programFields.ts`). Os nomes dos campos seguem o leiaute da DIRPF
(registros 27, 40 e 42), que espelha as telas do programa; o programa do ano
pode renomear um campo, e a pessoa confere.

- **Bens e Direitos**, um cartão por ativo com posição em 31/12 do ano
  anterior **ou** do ano: Grupo (com o nome: 03 Participações societárias, 04
  Aplicações e investimentos, 07 Fundos, 08 Criptoativos), Código, Localização
  (105 – Brasil), CNPJ do emissor (do cadastro da CVM; sem ele, "não
  encontrado", para conferir no informe), "Negociados em bolsa?" (Sim),
  Código de negociação, **Discriminação** e a **situação em 31/12 dos dois
  anos**. O vendido no ano entra com zero no ano; o comprado no ano, com zero
  no anterior. Cripto não tem CNPJ nem bolsa.
- **Discriminação**, montada do dado no navegador (com acento): "2.500 ações
  (EMPRESA EXEMPLO S.A., CNPJ 00.000.000/0001-91, código de negociação XMPL3).
  Custo de aquisição: R$ 25.000,00, preço médio de R$ 10,00 por ação." Sem
  posição no fim do ano: "Sem posição em 31/12/2026. Em 31/12/2025: …". Até
  512 caracteres (o tamanho do campo no leiaute); passando, o nome do emissor
  sai.
- **Rendimentos Isentos e Não Tributáveis** e **Sujeitos à Tributação
  Exclusiva**: um cartão por fonte pagadora em cada código (§ 2.10): Tipo de
  rendimento (código), CNPJ e nome da fonte pagadora, Valor. O lucro isento
  das próprias vendas (20, 05) vai só com o código e o valor; no JCP, o valor
  líquido (5.8), com o bruto e o retido ao lado.
- **Renda Variável, mês a mês**, só os meses com resultado, prejuízo a levar,
  IR retido ou DARF. Em cada um, por ficha (operações comuns e day trade; FII;
  Fiagro; cada uma só com movimento, e os campos do day trade só no mês que
  teve day trade), **"Você digita"**: "Mercado à vista – ações"
  (comuns e day trade; no comum, o resultado do grupo já sem o lucro isento
  das ações, que vai na linha 20), em janeiro o "Resultado negativo até o mês
  anterior" (quando não veio da declaração do ano anterior), "IR fonte de day
  trade no mês" e "Imposto retido na fonte (Lei 11.033/2004)"; no FII,
  "Resultado líquido do mês" e o retido. E **"O programa calcula
  (confira)"**, numa tabela miúda (uma coluna por grupo): resultado negativo
  até o mês anterior, base de cálculo, prejuízo a compensar, alíquota e
  imposto devido. Embaixo, "Imposto pago
  (DARF 6015)": o valor marcado como pago, ou "Não marcado como pago" com o
  valor e o vencimento (5.14). O DARF 4600 da cripto é lembrado: vai no GCAP,
  não no demonstrativo.
- **IR retido por ficha.** A apuração tem um retido por mês; o programa pede
  por ficha. Pela regra (§ 2.7), o 0,005% de cada ficha sai das vendas comuns
  dela (ações, ETF e BDR; FII; Fiagro), em centavos, e o centavo da diferença
  do arredondamento vai no maior pedaço, para a soma fechar com o retido do
  mês (proptest). O 1% do day trade vai no campo do day trade (5.13). O valor
  da nota é um total: vai inteiro para a única ficha que teve venda no mês;
  com venda em mais de uma, o campo fica "Separe na nota".
- **DARFs do ano**: período, código, vencimento, valor e a marca de pago (a
  da tabela dos meses; o comprovante do banco é o que vale).
- **Passo a passo** no topo: começar pela declaração do ano anterior ou pela
  pré-preenchida (que já traz os bens de 31/12 do ano anterior), atualizar ou
  incluir cada bem, uma linha por fonte pagadora, os meses da renda variável,
  e conferir com os informes antes de entregar.

### 9.5 Copiar, CSV e impressão

- **Copiar** por campo leva o valor do jeito que o campo do programa aceita
  colado: dinheiro só com dígitos e vírgula, sem "R$" nem ponto de milhar,
  com o hífen comum no negativo (`25000,00`, `-1234,50`); texto (CNPJ,
  discriminação, código) como está. O nome do botão diz o campo e de quem é
  ("Copiar Situação em 31/12/2026 (R$), XMPL3"), nunca o valor.
- **CSV** por ficha (`prumo-irpf-<exercício>-bens-e-direitos.csv`,
  `-rendimentos`, `-renda-variavel`, `-darfs`), para o **Excel em português**:
  UTF-8 **com BOM** (sem ele o Excel do Windows lê como ANSI e estraga o
  acento), separador `;` (a vírgula é o decimal), fim de linha CRLF, número
  com vírgula decimal e sem milhar (o Excel lê como número). Célula com `;`,
  aspas ou quebra vai entre aspas; texto que começa com `=`, `+`, `-` ou `@`
  ganha um apóstrofo, para não virar fórmula. A renda variável vai em linhas
  (ficha, mês, campo, valor, observação).
- **Imprimir ou salvar em PDF** imprime só as fichas (sem botões), pela
  impressão do navegador. Com o olho fechado sai mascarada.

### 9.6 Limites

- Os nomes de campo vêm do leiaute de 2023, o último publicado. Os códigos de
  Bens e Direitos e de rendimentos continuam a dúvida 5.3.
- O CNPJ do emissor de ETF não está no cadastro que o Prumo guarda: o campo
  sai "não encontrado".
- O Prumo não sabe se o bem já veio na declaração do ano anterior ou na
  pré-preenchida: o passo a passo pede para conferir antes de incluir.

## 10. Exterior: aplicações financeiras nos EUA (Lei 14.754/2023)

Desde **1/1/2024**, o que a pessoa residente ganha com aplicações financeiras
no exterior tem regra própria. O cálculo mora em `domain/tax/abroad.rs` (puro,
com teste), a ponte com o livro em `http/tax_abroad.rs` e a PTAX em
`tax_ptax.rs` (`GET /tax/abroad/{year}`, [api.md](api.md#ir-do-exterior-lei-147542023)).

Fontes (consultadas em 02/12/2026):

- [Lei 14.754/2023](https://www.planalto.gov.br/ccivil_03/_ato2023-2026/2023/lei/l14754.htm),
  arts. 2º a 4º, 9º, 15 e 47;
- IN RFB 2.180/2024, de 11/03/2024 (DOU de 13/03/2024), arts. 8º a 12, 57 e
  58, no [Sijut da Receita](http://normas.receita.fazenda.gov.br/sijut2consulta/consulta.action)
  (o texto foi lido na cópia de normaslegais.com.br);
- P&R IRPF 2026, perguntas 140, 142, 171, 473, 474, 476, 640, 641 e 653;
- [Perguntas e Respostas da Fazenda](https://www.gov.br/fazenda/pt-br/acesso-a-informacao/perguntas-frequentes/tributacao-offshore/29-4-24-perguntas-e-respostas-offshores-lei-14-754-e-in-rfb-2-180.pdf)
  sobre a Lei 14.754 (versão após a IN 2.180), itens 21, 23 e 45;
- IRS, [Publication 515](https://www.irs.gov/publications/p515) (2026), para
  a retenção nos EUA (§ 10.6).

### 10.1 O que entra

- **Ativo do exterior**: Ações Internacionais, REITs e Renda Fixa
  Internacional **cotados nos EUA** (não negociados na B3). O BDR e o ETF da
  B3 ficam no IR da B3. Lançamento de ativo removido vale pela moeda (dólar é
  do exterior).
- O ETF é separado da ação pelo nome ("ETF"); o título do Tesouro americano é
  a Renda Fixa Internacional com cotação: o **Treasury cadastrado pelo CUSIP**
  (`docs/treasuries.md`). A compra entra no livro em dólar pelo preço sujo
  (com os juros acumulados, dúvida 5.22) e vira custo pela PTAX de venda do
  dia; o cupom (`interest`, sem retenção lá: "portfolio interest") é juro
  tributado a 15%; o resgate no vencimento ou a venda é ganho ou perda em
  reais, com a variação cambial do principal (no TIPS, a correção pelo index
  ratio também). Na ficha, grupo 04, código 02 (dúvida 5.16), com o valor de
  face e o CUSIP na discriminação.
- Fica fora (e aparece em "O que ficou fora no exterior"): renda fixa
  internacional lançada por valor (sem o valor em dólar de cada aplicação),
  o ticker com transferência para outro titular (§ 5.15), o saldo inicial sem
  preço, o livro que não fecha, o negócio sem PTAX do dia (até a série
  chegar) e o provento de amortização ou "outro" de ação ou REIT.
- A apuração da B3 não muda: os ativos do exterior já ficavam fora dela
  (`unsupported`); agora só deixam de aparecer como "não calculado" lá (o
  teste `the_abroad_block_follows_the_law_per_taxpayer` compara os meses e a
  declaração da B3 com e sem eles).

### 10.2 A apuração

- **Anual**, na declaração de ajuste, separada dos demais rendimentos, à
  alíquota de **15%** sobre a parcela anual dos rendimentos, **sem dedução**
  da base (Lei, art. 2º, § 1º; IN, art. 10). Não há DARF por mês.
- **Rendimento** é o dividendo, o juro e o ganho na venda, no resgate, na
  amortização ou no vencimento, **inclusive a variação cambial** do principal
  (Lei, art. 3º, § 1º, II, e § 2º; P&R 640), pelo **regime de caixa** (IN, art.
  10, parágrafo único).
- **Sem isenção** de pequeno valor: os R$ 35 mil não valem (P&R 641), nem os R$
  20 mil das ações da B3.
- **Ganho** de cada venda = valor em reais − custo médio em reais da quantidade
  vendida (dúvida 5.19). Taxas somam ao custo e abatem da venda.
- **Perda** compensa com os rendimentos do exterior do mesmo ano (ganhos,
  dividendos e juros) e, o que sobrar, com os dos anos seguintes, **uma vez
  só, pelo valor nominal** (Lei, art. 9º, caput e §§ 2º e 3º; IN, art. 11; P&R
  476). A perda de antes de 2024 (regime antigo) não entra.
- **Base** = ganhos + dividendos e juros − perdas do ano − prejuízo de anos
  anteriores, sem ficar negativa; o que sobra de perda passa para o ano
  seguinte (proptest: um dos dois é sempre zero e a conta fecha).
- Venda de antes de 2024 só forma o custo (o ganho era do regime antigo, MP
  2.158-35/2001, art. 24, que o Prumo não calcula). Ano antes de 2024 ou depois
  de 2026 é `tax_year_not_covered`.
- **Por titular**, como o resto do IR: o livro de todas as carteiras dele, o
  custo médio por ticker juntando as carteiras, e o prejuízo dele.
- O **saldo de antes do Prumo** ganhou o "Prejuízo no exterior" em 1º de
  janeiro do mesmo ano dos outros saldos (`tax_carryforward.abroad_loss`,
  migração 0049). Sem saldo informado, a conta parte de 1/1/2024.

### 10.3 Imposto pago no exterior

- Deduz do imposto brasileiro **daquele rendimento**, quando há tratado ou
  **reciprocidade** (Lei, art. 4º, I e II). Os EUA têm reciprocidade
  reconhecida pela Receita (P&R 142; Ato Declaratório SRF 28/2000).
- **Limite**: a diferença entre o imposto com e sem o rendimento (art. 4º, §
  1º). O de uma aplicação não deduz o de outra (IN, art. 12, § 2º), nem os
  demais rendimentos e ganhos de capital, inclusive os do Brasil (IN, art.
  12, § 7º; Perguntas da Fazenda, item 23). O que não deduzir no ano **não
  passa** para outro ano (art. 4º, § 4º).
- Na prática: dividendo de R$ 540 com R$ 162 retidos (30%) entra inteiro na
  base, o imposto brasileiro sobre ele é R$ 81 (15%), e só R$ 81 deduzem; os
  outros R$ 81 se perdem.
- Quando a perda do ano come parte dos rendimentos com imposto lá fora, o
  limite depende da ordem: a dedução fica **pendente** (dúvida 5.20). Sem
  base nenhuma, não há o que deduzir (zero).
- Imposto **passível de restituição** lá fora não deduz (art. 4º, § 3º): o
  retido sobre juro de Treasury, que é isento nos EUA (§ 10.6), seria
  restituível, e a dedução fica pendente com o aviso.

### 10.4 Conversão em reais: a PTAX

- **Custo, venda e rendimento**: a PTAX de fechamento de **venda** do Banco
  Central **da data do fato gerador** (Lei, art. 15; IN, art. 57; P&R 171,
  item 2, I, e 474). A compra vai pela PTAX do dia da compra, a venda pela do
  dia da venda, e a diferença do dólar entra no ganho. Ver a dúvida 5.18
  (compra × venda no custo).
- **Imposto pago no exterior**: a PTAX de fechamento de **compra** do dia do
  pagamento do imposto lá fora (Lei, art. 4º, § 2º; IN, art. 12, § 3º; P&R 140).
- A lei **não distingue** o valor "originalmente investido em moeda
  estrangeira": a variação cambial é rendimento (art. 3º, § 1º, II), e a IN
  2.180 revogou a IN SRF 118/2000, que tinha essa regra (art. 58).
- **De onde vem**: as séries **1** (dólar, venda) e **10813** (dólar,
  compra) do SGS, na mesma API da Selic
  (`https://api.bcb.gov.br/dados/serie/bcdata.sgs.1/dados?formato=json`):
  nenhum host novo. Conferidas em 02/12/2026 contra a PTAX do Olinda
  (`CotacaoDolarPeriodo`) de 26/12/2025 a 05/01/2026: os mesmos números; o
  31/12 repete a PTAX do último dia útil (o Olinda também publica o 31/12).
- A tarefa `tax_ptax` roda a cada 6 horas: a primeira rodada baixa desde
  1/1/1995 (o começo do Plano Real, para a simulação em dólar; em janelas de
  dez anos), as seguintes, da semana antes do último dia guardado até hoje. O
  banco que guardava desde 1/1/2000 recebe, uma vez, o que falta antes do
  primeiro dia guardado (as duas séries têm a PTAX desde 02/01/1995: venda
  0,8450 e compra 0,8430, medido em 14/12/2026). Guarda em `tax_ptax_daily` (migração 0049),
  compartilhada entre as carteiras, sob advisory lock. Falha da fonte não
  derruba nada.
- Dia sem PTAX (fim de semana, feriado): a do último dia útil antes, até 7
  dias, com o dia escrito ao lado (dúvida 5.17). Sem PTAX nessa janela, o
  ativo sai da conta com a data que falta.
- O **saldo inicial** (`opening`) fica com o câmbio gravado nele: a data dele
  é a do cadastro, não a da compra, e a PTAX daquele dia não seria o custo.
  Aviso "confira com a declaração do ano anterior".
- **Limite do dado**: o provento é guardado **em reais**, como a pessoa lançou
  (o formulário pede o valor em reais). O Prumo usa esse valor como o
  rendimento e o retido como o imposto pago, e mostra a PTAX de venda e de
  compra do dia do pagamento ao lado, para conferir. Aviso
  `payment_in_reais`.

### 10.5 Na declaração (ficha a ficha)

- **Bens e Direitos no exterior**, um cartão por bem nos EUA com posição em
  31/12 do ano anterior ou do ano, ou com rendimento no ano (P&R 474): Grupo e
  Código (ação e REIT 03/01, ETF 07/09, Treasury 04/02; dúvida 5.16),
  **Localização 249 – Estados Unidos**, a **Discriminação** ("4 cotas de
  REIT (Realty Exemplo Trust, código RLTY, Estados Unidos). Custo de
  aquisição em dólar: US$ 200,00; em reais: R$ 1.100,00, pela PTAX de venda do
  dia de cada compra (Lei 14.754/2023, art. 15).") e a **situação em 31/12**
  dos dois anos pelo custo em reais.
- O quadro **"Aplicação Financeira (R$)"** de cada bem: **"Rendimento ou
  Perda"** (o ganho ou a perda nas vendas mais os proventos do ano daquele
  bem) e **"Imposto pago no Exterior"** (o retido, com quanto dele deduz;
  dúvida 5.21).
- **Aplicações financeiras e lucros e dividendos no exterior**: o programa
  soma os quadros dos bens e calcula os 15%; o Prumo mostra, em "O programa
  calcula (confira)", ganhos, dividendos e juros, perdas, o prejuízo de anos
  anteriores, a base, o imposto, a dedução e o imposto devido (ou
  "Pendente").
- O CSV `prumo-irpf-<exercício>-exterior.csv` leva os bens no exterior; o
  olho fechado mascara R$, US$ e quantidade (a PTAX, cotação de mercado,
  fica).

### 10.6 A retenção nos EUA (renda)

O Brasil não tem tratado contra a bitributação com os EUA: vale a regra geral
do não residente (IRC §§ 871 e 1441; IRS, Publication 515, 2026), por tipo
de rendimento (`domain/income/withholding.rs`):

| Rendimento | Retido nos EUA | Fonte |
|---|---|---|
| dividendo de ação americana | 30% | Pub. 515, "Dividends paid by U.S. corporations—general (income code 6)" |
| distribuição de REIT (a parte de ganho de capital, para quem tem até 10% de REIT em bolsa, vira dividendo) | 30% | Pub. 515, "Qualified investment entities (QIEs)"; IRC § 897(h) |
| juro de título do Tesouro americano | 0% ("portfolio interest exemption"; T-Bill de até 183 dias também) | Pub. 515, "Portfolio interest exempt from chapter 3 withholding" e "Short-term obligations"; IRC § 871(h) |
| ganho na venda | sem retenção (não é renda FDAP) | Pub. 515, "Gains" |

- A devolução de capital do REIT entra na retenção quando o pagador não
  separa (Pub. 515: "apply chapter 3 withholding on the full amount of the
  distribution"). O Prumo não tem a separação (o Yahoo e o lançamento dão um
  valor só): fica nos 30%, e a pessoa digita o que o extrato mostrar.
- ETF domiciliado fora dos EUA (Irlanda, por exemplo) não tem retenção
  americana, mas o Prumo não sabe o domicílio: o ativo cotado nos EUA conta
  como americano. ETF de renda fixa americano distribui dividendo (30%), salvo
  a parte que o fundo declara como "interest-related dividend" (Pub. 515):
  vale o extrato.
- Isso vale para a renda líquida, a estimativa, o yield on cost e a projeção
  dos ativos dos EUA ([renda.md](renda.md), "Líquido ou bruto").

### 10.7 O que fica fora

- Entidade controlada no exterior, trust e a opção de atualização a valor de
  mercado de 2023 (Abex; Lei, arts. 5º a 8º e 10 a 14).
- Cripto no exterior (§ 2.5) e renda fixa internacional por valor (§ 10.1).
- A moeda estrangeira em espécie e a conta corrente no exterior (Lei, art. 2º,
  §§ 3º a 5º).
- O IRPF mínimo (Lei 15.270/2025), que soma esses rendimentos à renda total.
- O provento em dólar: o Prumo guarda o provento em reais (§ 10.4).
