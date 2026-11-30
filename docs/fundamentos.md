# Fundamentos

Os indicadores fundamentalistas de cada empresa e de cada FII da carteira, de
fontes públicas e gratuitas: os **dados abertos da CVM** e, para ligar o
ticker à companhia e contar as ações, a **página pública do emissor na B3**.
Servem à folha do ativo (seção "Fundamentos") e à Análise da carteira
(dimensão Qualidade, pontos de atenção e o Graham), que os consome pelo
contrato do fim deste arquivo.

**Nada é inventado.** Toda medida é o número ou o motivo de não haver número
(`gap`). Conta que o plano do banco não tem, patrimônio negativo no
denominador, ano sem balanço: vira motivo, nunca zero.

O código: regra pura em `backend/src/domain/fundamentals.rs` (com
`fundamentals/company.rs` e `fundamentals/fund.rs`), leitura dos arquivos em
`backend/src/fundamentals/cvm.rs`, download em `fundamentals/download.rs`, a B3
em `fundamentals/b3.rs`, a tarefa em `fundamentals/mod.rs`, o banco em
`store/fundamentals.rs` (migrações 0020 e 0031) e a rota em `http/fundamentals.rs`.
Os resultados trimestrais e a série mensal dos FIIs, que saem dos mesmos
arquivos, estão em [resultados.md](resultados.md).
Os imóveis de cada FII e a vacância por trimestre têm módulo próprio (ver
[Imóveis do FII](#imóveis-do-fii)).

## Fontes

Conferidas em 26/11/2026 (todas respondem 200, sem login nem chave):

| Arquivo | Endereço | O que o Prumo usa |
|---|---|---|
| Cadastro das companhias | `dados.cvm.gov.br/dados/CIA_ABERTA/CAD/DADOS/cad_cia_aberta.csv` | código CVM, CNPJ, nome, `SIT`, `SIT_EMISSOR`, setor |
| DFP (anual) | `.../CIA_ABERTA/DOC/DFP/DADOS/dfp_cia_aberta_<ANO>.zip` | BPA, BPP, DRE, DFC (MD e MI), DVA; consolidada e individual |
| ITR (trimestral) | `.../CIA_ABERTA/DOC/ITR/DADOS/itr_cia_aberta_<ANO>.zip` | o mesmo, com o acumulado do ano |
| Informe mensal de FII | `.../FII/DOC/INF_MENSAL/DADOS/inf_mensal_fii_<ANO>.zip` | `geral` (ISIN, nome) e `complemento` (patrimônio líquido, cotas emitidas e o rendimento do mês sobre o valor patrimonial, de cada mês) |
| Informe trimestral de FII | `.../FII/DOC/INF_TRIMESTRAL/DADOS/inf_trimestral_fii_<ANO>.zip` | `geral` (o informe de cada trimestre), `imovel` (cada imóvel: nome, endereço, área, vacância, inadimplência e parte da receita) e `terreno`; os fundamentos leem o informe mais novo, e os [imóveis](#imóveis-do-fii) guardam todos os trimestres |
| Emissor na B3 | `sistemaswebb3-listados.b3.com.br/listedCompaniesProxy/CompanyCall/GetListedSupplementCompany/<base64>` | `codeCVM` e `totalNumberShares` |

Formato dos CSV da CVM: `;` como separador, ISO-8859-1 (latin1), datas ISO,
ponto decimal. **Sem aspas como delimitador**: há descrição com aspas no meio
(`Garantia "Escrow"`, `"Baia Formosa", em zona urbana...`), e o leitor as trata
como texto. Valores com `ESCALA_MOEDA = MIL` são multiplicados por mil (o
banco guarda reais); linha em outra moeda ou escala é ignorada.

### Ticker → companhia, ticker → fundo

- **Companhia:** as quatro letras do ticker (`WEGE3` → `WEGE`) vão à página do
  emissor na B3, que devolve `codeCVM` (`5410`) — o `CD_CVM` dos arquivos da CVM
  (lá com zeros à esquerda, `005410`). ETF cadastrado em Ações Nacionais
  (`BOVA11`) volta com `codeCVM` `0`: fica sem fundamentos, com o motivo.
- **FII:** o ISIN da cota no informe mensal é `BR` + emissor + `CTF` + série
  (`BRKNRICTF007` → `KNRI`), a mesma regra da referência de setor. O emissor
  leva ao CNPJ do fundo, e o CNPJ liga o mensal ao trimestral. Quando mais de
  um CNPJ declara o mesmo emissor, a escolha é a de "Ticker de FII → fundo",
  logo abaixo.

### Ticker de FII → fundo

O informe da CVM não traz o código de negociação, e o ISIN que o fundo declara
pode estar errado: em 27/11/2026, 31 raízes de ISIN tinham mais de um CNPJ nos
informes de 2025 e 2026. No caso que apareceu na tela, um fundo novo preencheu
o ISIN de um fundo antigo e entregou um informe mais novo; o Prumo, que pegava
o informe mais novo do emissor, mostrava o valor patrimonial (R$ 0,75 em vez de
~R$ 97), o tipo e o "Pelas duas" do fundo errado, e o mesmo CNPJ errado ia para
o Fundos.NET da Agenda e para a fonte pagadora do informe de rendimentos do IR.

Agora há um caminho só, `Store::fund_cnpjs` (`store/fund_issuer.rs`), com a
regra em `domain::fund_issuer::choose_fund`, e tudo sai dele: fundamentos (VP,
P/VP), a série mensal dos Resultados (pelo CNPJ dos fundamentos), a referência
de setor (tipo e composição), o CNPJ do Fundos.NET e o da fonte pagadora.

1. **A B3, primeiro.** A página pública de fundos listados da B3 (a que o site
   dela usa, sem login nem chave) dá o CNPJ pelo código:
   `fundsListedProxy/Search/GetListFunds` com a sigla acha o fundo (`id`) e
   `GetDetailFund` devolve o `cnpj` e o `fundName`. A rodada dos fundamentos
   pergunta pelos FIIs das carteiras e guarda em `b3_fund_cnpj` (migração
   0036), com as mesmas idades do código CVM das companhias (achado: 20 horas;
   não achado: 7 dias) e a reserva por réplica. O que a B3 diz vale mesmo que
   nenhum informe tenha esse CNPJ: o fundo fica sem os números da CVM (com o
   motivo), nunca com os de outro; a fonte pagadora sai com o CNPJ e o nome da
   B3 (`payer_source: "b3_fund"`).
2. **Sem a B3** (fora do ar, ou a sigla não está na lista), entre os fundos em
   dia (último informe a até 3 meses do mais novo deles: o CNPJ antigo de um
   fundo que virou classe fica para trás), o que declara o emissor **há mais
   tempo** (primeiro mês na série guardada, que cobre os dois anos de informe
   que o Prumo lê); empate, o informe mais novo; depois, o menor CNPJ. Medido
   nos informes de 2025 e 2026 contra a B3: das 20 raízes disputadas em que a B3
   lista um fundo do informe, essa regra acertou 17 (o maior número de
   cotistas, 16; "negociado em bolsa" e depois cotistas, 15). As três que ela
   erra são fundos que declaram o mesmo ISIN desde o começo da série: só a B3
   separa. A rodada registra no log cada emissor disputado decidido sem a B3.

O que já estava gravado do fundo errado se corrige sozinho, sem depender de
migração: fundamentos, IR e Agenda são calculados na leitura; a referência de
setor guarda o CNPJ de onde cada linha saiu (`sector_reference.cnpj`) e é lida
de novo enquanto houver linha sem ele ou com um CNPJ diferente do que a B3
lista para a sigla (ver [`saude.md`](saude.md)).

### Número de ações (LPA e VPA)

`totalNumberShares` da B3 (ON + PN, em ações, **com** as em tesouraria). A
CVM tem a composição do capital (`*_composicao_capital_*.csv`), mas o arquivo
**não tem coluna de escala** e as companhias preenchem de jeitos diferentes:
medido em 26/11/2026, no mesmo arquivo uma companhia informa o total em ações
(4.197.317.998) e outra em milhares (11.026.869 para 11 bilhões de ações).
Usar a CVM daria LPA mil vezes errado sem aviso. A B3 publica em ações para
todas. As ações em tesouraria não são descontadas (a B3 não as publica e a CVM
as tem na mesma escala incerta); a diferença costuma ficar abaixo de 1%.

## Quando busca, e o quanto baixa

- **Uma tarefa em segundo plano**, que confere de hora em hora o que venceu.
  Cada arquivo é conferido **uma vez por dia** com GET condicional (`ETag` e
  `Last-Modified`): a CVM responde **304** quando nada mudou, e nada é baixado.
  O emissor na B3 é conferido uma vez por dia (o número de ações muda com
  desdobramento e grupamento); "a B3 não tem código" espera uma semana.
- **As companhias da carteira** (de todas as pessoas) **e as do universo do
  mercado** ([mercado.md](mercado.md#os-balanços-do-universo): as ações
  negociadas na B3, cujo código CVM a página do emissor deu) saem do arquivo,
  em passadas de até 150 companhias (`CODES_PER_PASS`, para caber nos 192 MiB
  do pod; cada passada baixa o arquivo de novo). Cada
  arquivo guarda os códigos CVM que a versão lida já cobriu
  (`cvm_sources.scanned_codes`). Companhia nova na carteira, numa versão já
  lida, obriga a ler o arquivo de novo **só para ela**; o resto fica como está.
- **Ativo novo dispara a busca:** cadastrar (ou importar da B3) uma ação ou FII
  acorda a tarefa, que roda 30 s depois (para juntar vários ativos de uma
  importação), sem esperar a hora.
- **Arquivos lidos:** cadastro; DFP do ano corrente e dos cinco anteriores
  (seis arquivos, ~13 MB cada); ITR do ano corrente e do anterior (~30 MB cada);
  informes de FII do ano corrente e do anterior (~1,5 MB e ~2 MB). Arquivo do
  ano que ainda não existe (janeiro) responde 404 e é conferido de novo no dia
  seguinte.
- **Em fluxo:** o corpo é lido enquanto chega, entrada a entrada do `.zip` e
  linha a linha do CSV, sem guardar o arquivo em memória nem em disco (o pod tem
  192 MiB; o ITR aberto passa de 700 MB). As demonstrações que o Prumo não usa
  (DMPL, DRA, parecer) nem são descompactadas. Medido com os arquivos reais de
  26/11/2026: as seis DFP e um ITR lidos para sete companhias em ~1,2 s
  (binário de release).
- **Fonte fora do ar não quebra nada:** a falha fica em
  `cvm_sources.last_error`, o gravado continua valendo e a próxima tentativa
  vem em 6 h. Arquivo que não é o esperado (sem a DRE, coluna renomeada, HTML
  de manutenção) é falha, não "zero companhias".
- **Duas réplicas, quatro conexões:** cada arquivo e cada emissor é reservado
  no banco (`claimed_until`; quem marca primeiro lê, a outra réplica pula) e
  cada gravação é uma transação curta com `pg_advisory_xact_lock`. Nenhuma
  conexão fica presa durante o download. A reserva devolve o estado do
  arquivo naquele instante, e é com ele que a réplica decide se lê: a lista
  lida no começo da rodada pode estar velha, porque a outra réplica pode ter
  acabado de ler o arquivo e soltado a reserva.
- `FUNDAMENTALS_ENABLED=false` desliga as buscas; o gravado continua servido.
- **A Agenda lê outros arquivos da CVM** com as mesmas peças (GET condicional,
  `cvm_sources`, reserva, `due_with`): o IPE do ano (fato relevante,
  comunicados) e só o índice do ITR e da DFP (a data de entrega), que é a
  primeira entrada do `.zip` — o download para ali. Ver [agenda.md](agenda.md).

## O que é guardado

Só as contas que a conta usa (`domain::fundamentals::keeps_line`), não o
balanço inteiro: na DRE, as contas de nível 1 e as de nível 2 com
"controlador" ou "equivalência patrimonial" na descrição (3.04.06, que diz se
a companhia é holding); no BPP, as de nível 1, a 2.01.04, a 2.02.01 e as
de nível 2 com "controlador"; no BPA, 1.01.01 e 1.01.02; na DFC, 6.01; na DVA,
7.04.01. Por documento (DFP ou ITR de uma data), a versão mais alta. (A data
de entrega de cada documento é da Agenda: `cvm_filing_receipts`.)

- **Reapresentação:** `VERSAO` maior vence; um arquivo velho com versão menor
  nunca desfaz a reapresentação.
- **Consolidada ou individual:** a consolidada, quando a companhia entrega;
  senão, a individual (companhia sem controladas só entrega a individual).
- **ITR:** o resultado vem duas vezes (o trimestre e o acumulado do ano); fica
  o acumulado.

## Contas e fórmulas

### Plano de contas

A conta 3.01 diz o plano:

| 3.01 | Plano |
|---|---|
| "Receita de Venda de Bens e/ou Serviços" | comercial (industrial, serviços, holding) |
| "Receitas da/de Intermediação Financeira" | banco |
| "Receitas das Atividades Seguradoras/Resseguradoras", "Receitas das Operações" (o plano antigo, até 2022) | seguradora |
| outra | desconhecido |

Em 2021–2025 só existiram esses cinco textos na conta 3.01 das DFP.

### Por período (exercício, ou últimos 12 meses)

| Medida | Conta da CVM | Banco / seguradora |
|---|---|---|
| Receita líquida | DRE 3.01 | não se aplica |
| EBIT | DRE 3.05 ("Resultado Antes do Resultado Financeiro e dos Tributos") | não se aplica |
| Lucro líquido | DRE "Lucro/Prejuízo ... do Período" (3.11 no comercial, 3.09 ou 3.11 nos bancos, 3.13 nas seguradoras), **a parte atribuída aos controladores** (3.11.01) quando há; divisão entregue toda em zero com total diferente de zero (há companhia sem minoritários que faz isso) vale como não preenchida, e conta o total | sim |
| Patrimônio líquido | BPP "Patrimônio Líquido" (2.03 no comercial, 2.07 ou 2.08 nos bancos), total | sim |
| Patrimônio dos controladores | a conta-filha "atribuído ao controlador" (bancos) ou o total menos "não controladores" (2.03.09) | sim |
| Dívida bruta | BPP 2.01.04 + 2.02.01 (empréstimos e financiamentos, curto e longo prazo; no plano da CVM incluem debêntures e arrendamento) | não se aplica |
| Caixa e aplicações | BPA 1.01.01 + 1.01.02 (caixa e equivalentes, aplicações financeiras de curto prazo) | não se aplica |
| Dívida líquida | dívida bruta − caixa e aplicações (negativa = caixa líquido) | não se aplica |
| D&A | DVA 7.04.01 ("Depreciação, Amortização e Exaustão"), em módulo | não se aplica |
| EBITDA | EBIT + D&A | não se aplica |
| Caixa operacional | DFC 6.01 | não se aplica |

O lucro e o patrimônio são achados pela **descrição** da conta de nível 1,
porque o código muda de plano para plano. As contas fixas (3.01, 3.05,
2.01.04...) só valem se a descrição for a esperada ("emprestimo",
"deprecia"...): o mesmo código com outro conteúdo é "a conta não veio".

**D&A vem da DVA, não da DFC.** Na DFC a depreciação é uma linha livre
(`6.01.01.xx`, `ST_CONTA_FIXA = N`), com nome e posição que cada companhia
escolhe; na DVA é a conta fixa 7.04.01, obrigatória para companhia aberta. Nas
amostras conferidas os dois números batem.

**O EBITDA é uma aproximação:** EBIT + D&A pela DVA. Não desconta itens não
recorrentes nem segue a Instrução CVM 527 (que pede o EBITDA da própria
companhia com reconciliação); o da companhia pode ser diferente.

| Razão | Fórmula | Sem número quando |
|---|---|---|
| ROE | lucro dos controladores ÷ patrimônio dos controladores **no fim do período** | patrimônio ≤ 0 |
| Margem líquida | lucro dos controladores ÷ receita | receita ≤ 0; holding (`holding`) |
| Margem EBITDA | EBITDA ÷ receita | receita ≤ 0; holding |
| Dívida líquida / EBITDA | dívida líquida ÷ EBITDA | EBITDA ≤ 0; holding |
| Dívida líquida / PL | dívida líquida ÷ patrimônio total | patrimônio ≤ 0 |

**ROE pelo patrimônio final, não pelo médio:** é o mesmo para o exercício e
para os 12 meses (no ITR, o balanço de 12 meses antes estaria noutro arquivo),
e é o que os sites de cotação costumam mostrar. Com o médio, o ROE de quem
aumentou o patrimônio no ano sairia maior. A dívida líquida é do grupo e divide
pelo patrimônio total (com os não controladores).

Razões com seis casas decimais; valores em reais, sem arredondar.

### Os últimos 12 meses

Se há ITR depois do último exercício, e os períodos se encaixam (o ano do ITR
começa no dia seguinte ao fim do exercício, e o acumulado de comparação do ITR
começa no mesmo dia que o exercício):

`12 meses = exercício + acumulado do ano − acumulado do ano anterior`

para receita, EBIT, D&A, lucro e caixa operacional; o balanço (patrimônio,
dívida, caixa) é o do ITR. Sem ITR posterior (ou sem encaixe), os 12 meses são
o próprio exercício. As datas (`period_start`, `period_end`) e as fontes
(`sources`) dizem sempre qual.

### A série de cinco exercícios

O último exercício entregue e os quatro de antes. Cada exercício vem da DFP
dele (a coluna `ÚLTIMO`); sem ela, da coluna de comparação (`PENÚLTIMO`) da DFP
do ano seguinte — que já traz a reapresentação. Sem nenhuma das duas, o ano
fica vazio (`figures: null`).

| Medida | Regra |
|---|---|
| Anos com lucro | exercícios com lucro > 0, sobre os exercícios com o lucro conhecido |
| Anos com caixa operacional positivo | o mesmo com a DFC 6.01 |
| CAGR de receita e de lucro | `(último ÷ primeiro)^(1/4) − 1`, entre as pontas da janela (cinco exercícios, quatro passos). Sem uma das pontas: sem CAGR (`insufficient_history`); com prejuízo (ou receita ≤ 0) numa ponta: sem CAGR (`non_positive_endpoint`) |

### Por ação

| Medida | Fórmula |
|---|---|
| LPA | lucro dos controladores dos últimos 12 meses ÷ total de ações da B3 |
| VPA | patrimônio dos controladores no fim dos 12 meses ÷ total de ações da B3 |

Prejuízo dá LPA negativo e patrimônio negativo, VPA negativo: o número sai, e
quem usa (o Graham) decide. Sem o número de ações: `no_shares`.

### Holding de participações

`holding: true` quando o cadastro põe a companhia no setor de administração de
participações (`SETOR_ATIV` começando por "Emp. Adm. Part.") **e** o resultado
de equivalência patrimonial dos 12 meses (`trailing`) é pelo menos **metade**
do lucro, em módulo. O setor sozinho não basta (WEG, CPFL, Neoenergia, BRF e
dezenas de grupos estão nele e consolidam as controladas: a margem deles vale);
a régua e a medida que a justifica estão em
[resultados.md](resultados.md#não-se-aplica-holding-banco-e-seguradora). Na
holding, as margens, a dívida líquida ÷ EBITDA e o CAGR da receita vêm com
`gap: "holding"` (o EBITDA dela leva a equivalência, que não é caixa nem
receita); o motivo de banco e seguradora (`financial_template`) tem
precedência. A classificação é da companhia: a série de cinco exercícios usa a
mesma régua.

### Recuperação judicial

`SIT_EMISSOR` do cadastro começando por "EM RECUPERAÇÃO JUDICIAL". O texto
inteiro da situação (falida, liquidação extrajudicial, em recuperação
extrajudicial, paralisada) também é exposto (`issuer_status`), para a tela e a
Análise mostrarem.

### FII

| Medida | Fórmula |
|---|---|
| Valor patrimonial por cota | `Patrimonio_Liquido ÷ Cotas_Emitidas` do informe mensal mais novo |
| P/VP | cotação do Prumo ÷ valor patrimonial por cota (a folha recalcula com o preço ao vivo) |
| Vacância física | média da `Percentual_Vacancia` dos **imóveis para renda acabados** do informe trimestral mais novo, **ponderada pela área**; o informe em que quase todos os imóveis declaram 100% fica de fora, e vale o trimestre anterior (ver [Imóveis do FII](#imóveis-do-fii)) |
| Caixa (`cash_share`) | `Total_Necessidades_Liquidez` (do `ativo_passivo`) ÷ `Valor_Ativo` (do `complemento`), do mesmo informe (mês e versão) |

A vacância é a **física** (área vaga), a que a CVM publica imóvel a imóvel; a
financeira (receita perdida) não está nos dados abertos. Imóvel sem área ou com
vacância fora de 0 a 1 (erro de preenchimento: há valor negativo no arquivo)
fica fora da média. Fundo de papel ou de fundos não tem imóvel para renda
(`no_rental_property`); fundo fora do trimestral, `no_quarterly_report`.

**O caixa.** `Total_Necessidades_Liquidez` é o grupo "ativos para manter
liquidez" do balanço do informe mensal: `Disponibilidades` + `Titulos_Publicos`
+ `Titulos_Privados` + `Fundos_Renda_Fixa` (sem o total preenchido, o Prumo soma
as quatro). `Valor_Ativo` é o ativo total. Conferido em 27/11/2026 nas 13 mil
linhas do informe de 2026: o grupo é sempre a soma das quatro contas, e o ativo
total é sempre a soma dos três grupos do balanço (liquidez, investido e a
receber). Ativo total zero: `non_positive_base`; caixa negativo ou maior que o
ativo total (três linhas assim no arquivo): `implausible`; sem um dos dois
números (ou o arquivo sem o `ativo_passivo`): `not_reported`. O informe gravado
antes dessa conta (sem a marca `cvm_funds.balance_read`, migração 0037) faz a
rodada ler o arquivo do ano de novo, inteiro, enquanto houver linha sem ela.

### FII completo: liquidez, crescimento e rendimento

Os indicadores que saem do histórico de mercado, e não do informe
(`domain::fund_market`, lidos por `crate::fund_indicators` do que está guardado:
nada vai à rede na hora da tela). Aparecem na folha do ativo, na linha aberta da
tabela de FIIs da Análise e nas linhas de fundo do Comparador.

| Medida | Conta |
|---|---|
| Liquidez média diária, 30 e 90 pregões | média do volume financeiro dos últimos 30 e 90 pregões guardados com volume |
| Proventos por cota, CAGR 3 e 5 anos | `(soma dos proventos por cota com data ex nos 365 dias até hoje ÷ a mesma soma nos 365 dias até n anos antes)^(1/n) − 1` |
| Cota, CAGR 3 e 5 anos | `(último fechamento ÷ fechamento de n anos antes)^(1/n) − 1`, os dois no pé de hoje |
| Rendimento de 12 meses | proventos por cota com data ex nos 365 dias até hoje ÷ cotação de agora |

- **Volume financeiro.** O `chart` do Yahoo traz, por pregão, a quantidade de
  cotas negociadas, ajustada por desdobramento como o fechamento; o produto
  das duas (cotas × fechamento) é o volume em reais e não muda com o ajuste. É o
  que fica em `price_history.traded_value` (migração 0037), gravado pelo mesmo
  caminho do fechamento (`Store::record_prices`): entra só com o fechamento do
  mesmo pregão (nunca do pregão aberto nem do fechamento ruim), preenche o que
  está nulo e, nos últimos 7 dias, corrige o que a fonte mudou. O símbolo
  guardado antes do volume (sem linha em `traded_value_coverage`) tem o pedido
  que vai até hoje começando 150 dias antes, uma vez, sem pedido a mais.
- **Pregão sem negócio** não tem fechamento nem volume e não entra. Menos
  pregões com volume que a janela, ou o último há mais de 10 dias:
  `insufficient_history`.
- **Cota.** O fechamento guardado é o real do dia; o de antes de um
  desdobramento é dividido pelo fator (`price_splits`), como no comparador e no
  risco. A série precisa começar até 10 dias depois da data da base.
- **Proventos.** A mesma série da estimativa de renda (`dividend_history`, do
  Yahoo: bruta, já no pé do preço ajustado). Só conta ano **inteiro**: precisa
  de provento conhecido de antes do começo do ano da base (a regra da média do
  Bazin); senão a base sairia menor e o crescimento, inflado
  (`insufficient_history`). Ponta zerada (o fundo não pagou num dos dois anos):
  `non_positive_endpoint`.
- **O rendimento de 12 meses** fica ao lado do **CDI de 12 meses depois do IR de
  15%** e do **juro real** da NTN-B de referência (`domain::market_rates`, as
  mesmas taxas do alvo de rendimento da Análise), só como contexto: nenhuma
  conta compara um com o outro, e a tela não diz "acima" nem "abaixo".
- **P/VP com a marca em 1**: a tela mostra uma régua de 0,5 a 1,5 com o traço
  em 1 e o ponto no valor, e diz em palavras quanto a cotação está acima ou
  abaixo do valor patrimonial. Sem cor de bom ou ruim.

## Imóveis do FII

O que cada FII declara de cada imóvel no informe trimestral da CVM, e a
vacância do fundo trimestre a trimestre. Aparece na seção "Imóveis" da folha do
ativo (e de qualquer página de FII: a rota recebe o símbolo, não um ativo da
carteira; contrato em [`api.md`](api.md#get-apiv1fundssymbolproperties)).

O código: regra pura em `backend/src/domain/fund_properties.rs` (e
`fund_properties/location.rs`, o estado), leitura do arquivo e tarefa em
`backend/src/fund_properties/` (`cvm.rs` e `mod.rs`), o banco em
`store/fund_properties.rs` (migração 0040) e a rota em `http/fund_properties.rs`.
Na tela, `frontend/src/features/fundProperties/`.

### Fonte

O mesmo arquivo anual do informe trimestral (`inf_trimestral_fii_<ANO>.zip`,
~2,2 MB em 2026 e ~2,6 MB em 2025), sem host novo. Das 16 tabelas do `.zip` o
Prumo lê três (nomes e colunas conferidos nos arquivos de 28/11/2026):

| Tabela | Colunas usadas |
|---|---|
| `inf_trimestral_fii_geral_<ANO>` | `CNPJ_Fundo_Classe`, `Data_Referencia`, `Versao`: um informe por fundo e trimestre; vale a versão mais alta |
| `inf_trimestral_fii_imovel_<ANO>` | as mesmas três, `Classe`, `Nome_Imovel`, `Endereco`, `Area`, `Percentual_Vacancia`, `Percentual_Inadimplencia`, `Percentual_Receitas_FII` |
| `inf_trimestral_fii_terreno_<ANO>` | as mesmas três, `Endereco`, `Outras_Caracteristicas_Relevantes`, `Area` |

- `Classe` (4 valores em 2026, do maior para o menor): "Imóveis para renda
  acabados" (12.090 linhas), "para venda acabados" (3.790), "para venda em
  construção" (672) e "para renda em construção" (210). Só o primeiro tem
  vacância; classe nova é contada no log e fica de fora, sem perder o arquivo.
- Porcentagens são fração de 0 a 1 (`0.103933`); área em m², ponto decimal;
  latin-1, `;`, sem aspas como delimitador (as mesmas regras do resto da CVM).
  Coluna vazia é "não informou", nunca zero. A CVM não descreve as colunas no
  dicionário de dados (`META/`); `Percentual_Receitas_FII` é lida como a parte da
  receita do fundo que vem do imóvel, e as somas medidas (abaixo) conferem.
- **Não há coluna de cidade nem de UF**: o endereço é texto livre de 255
  caracteres. O Prumo não mostra "cidade": mostra o endereço como o fundo o
  escreveu e lê só a UF dele (abaixo).
- O informe trimestral é entregue até 45 dias depois do trimestre. Em 28/11/2026
  o arquivo de 2026 tinha o informe de 30/09 de 1.371 dos 1.418 fundos (97%); 36
  ficaram no de 30/06 e 11 no de 31/03. A tela diz a data do informe de cada
  fundo e, quando ela é mais velha que o mais novo da CVM, as duas datas.

### Como busca e guarda

- **Tarefa própria** (`PropertiesService`, uma conferência por hora), do mesmo
  molde dos fundamentos: arquivo conferido **uma vez por dia** com GET
  condicional (`ETag` e `Last-Modified`, 304 quando nada mudou), reservado no
  banco para uma réplica só (`cvm_sources`, chave `fund_properties:<ANO>`),
  gravado numa transação curta com `pg_advisory_xact_lock`. Só lê quando alguma
  carteira tem FII. Falha (fonte fora do ar, HTML de manutenção, coluna
  renomeada, tabela faltando) fica em `cvm_sources.last_error`, o gravado
  continua servido e a próxima tentativa vem em 6 h. `FUNDAMENTALS_ENABLED=false`
  desliga.
- **Em fluxo**: o corpo é lido enquanto chega, entrada a entrada do `.zip` e
  linha a linha do CSV; o que fica em memória são os imóveis (2026: 18.325
  linhas, ~1,4 MB de texto; a leitura inteira levou 0,45 s num binário de
  depuração). As outras 13 tabelas passam pelo fluxo sem ser guardadas. O pod
  tem 192 MiB.
- **Lê o ano corrente e o anterior** e guarda os informes de todos os fundos do
  arquivo (não só os das carteiras: a página de qualquer FII precisa deles), de
  1º de janeiro do ano anterior em diante; o que é mais velho é apagado ao gravar.
- **Reapresentação**: um informe só troca o guardado se a versão for igual ou
  maior, e troca com os imóveis dele inteiros; um arquivo velho nunca desfaz a
  reapresentação. O informe que existe sem imóvel também é guardado ("sem
  imóvel" é uma resposta, "sem informe" é outra).
- **Ticker → fundo**: o caminho único de sempre, `Store::fund_cnpjs` (o CNPJ que
  a B3 lista, ou o desempate do informe mensal). O tipo (tijolo, papel,
  híbrido, fundo de fundos) é o `sector` da referência de setor.
- O estado e a vacância de cada trimestre **não são gravados**: saem da conta na
  leitura, então mudar a regra não pede baixar de novo.

### Estado (UF) lido do endereço

Em ordem, a primeira regra que acha ganha (`location::state_of`): (1) a sigla de
duas letras maiúsculas no fim de um trecho do endereço ("... Rio de Janeiro -
RJ", "Jundiaí / SP", "Porto Alegre-RS.", "Belo Horizonte MG"), a última do
endereço; rodovia ("SC-401", "SP 101") e abreviatura no começo ("AL. Santos")
não valem; (2) o nome do estado no fim ("..., Minas Gerais", "Estado de São
Paulo") ou "Brasília"; (3) a sigla no nome do imóvel. Não se adivinha pelo nome da
cidade nem pelo CEP: sem estado achado, o imóvel fica **sem estado**.

Medido no informe mais novo de cada um dos 592 fundos com imóvel para renda
acabado (4.269 imóveis), com o código de produção: o estado saiu de 2.875 imóveis
(67%); em 412 fundos (70%) todos os imóveis têm estado; 25 estados aparecem. As
somas de receita estão em 344 dos 592 fundos (58%). Por isso a tela diz o título
com a conta do que tem estado ("10 imóveis, 9 deles em 5 estados") e, abaixo, que
o estado é lido do endereço.

### Parte da receita do fundo

`revenue_share` vale só nos imóveis para renda acabados. A soma deles, `revenue`
na resposta, só é usada quando faz sentido: sem nenhuma parte, ou todas zero (o
caso da metade dos fundos): `not_reported`; uma parte fora de 0 a 1, ou soma
acima de 1,05 (12 dos 684 informes de 30/09/2026 passam disso; a soma chega a
6): `implausible`. Soma abaixo de 1 é normal (o resto é receita de aplicações).
Sem `revenue` usável, o "maior imóvel" do título é pela área (só se todos os
imóveis têm área) e a visão por estado conta imóveis em vez de receita.

### Vacância trimestre a trimestre

A mesma conta da vacância do fundo (média ponderada pela área dos imóveis para
renda acabados, com área positiva e vacância de 0 a 1), feita para cada
trimestre guardado. Trimestre sem imóvel para renda: `no_rental_property`.

**Preenchimento errado que o Prumo não leva para a linha.** Em 47 dos 707
trimestres de fundo com três imóveis ou mais, 80% ou mais dos imóveis declaram
vacância de exatamente 1 (35 deles, todos): é o campo preenchido com "sim", não
vacância (o XP Malls tem 5,2% no informe de 30/06/2026, 91,8% no de 31/03 e 92,0%
no de 30/09, com 17 dos 19 imóveis em "1"). Nesses trimestres o ponto da linha
fica sem número (`implausible`) e a tela diz por quê; a lista mostra o que cada
imóvel declarou. Com um ou dois imóveis vale o que o fundo declarou (um prédio
vago é possível).

**O card Fundamentos usa a mesma conta.** A "Vacância física" do card lê a linha
trimestral guardada (`Store::fund_vacancy_histories` e `card_vacancy`), não mais a
do informe mais novo lida à parte: as duas visões nunca divergem. Se o informe
mais novo foi deixado de fora pela guarda acima, o card mostra a vacância do
último trimestre que tem número, com a data (`vacancy_reference_date`), e diz qual
informe ficou de fora (`vacancy_skipped`: "informe de 30/09/2026 fora: quase todos
os imóveis declaram 100% vagos"); sem nenhum trimestre válido, mostra o motivo
(`implausible`). A conta é feita na leitura, sem migração: enquanto os imóveis do
fundo não foram lidos, vale a vacância do informe mais novo que os fundamentos
leem (`cvm_fund_vacancy`), como antes. A regra de Qualidade da Análise que usa a
vacância passa a ver o mesmo número.

### Conferido contra o CSV cru (arquivo de 28/11/2026)

Três fundos públicos, a saída do código de produção contra o CSV lido à parte:

- **Via Parque Shopping** (00.332.266/0001-31): 1 imóvel em Rio de Janeiro - RJ;
  vacância 10,3939%, 16,9062% e 13,5552% em 31/03, 30/06 e 30/09/2026; receita
  95,7663%. Igual ao CSV.
- **Pátria Log** (11.728.688/0001-47, HGLG11): 37, 37 e 36 imóveis; vacância
  3,2785%, 2,4133% e 2,454%; receita 70,8532% (o informe de 31/03 está na versão
  2). Dos 36 imóveis do último informe, 22 têm estado no endereço (SP, MG, RJ, SC,
  PE) e 14 não ("HGLG Embu", "Estrada Santa Clara, nº 150, Bairro Maria
  Imaculada"). Igual ao CSV.
- **XP Malls** (28.757.546/0001-00, XPML11): 12, 17 e 19 imóveis na conta;
  91,8135%, 5,2039% e 91,7997% no CSV; os dois trimestres de 91% são o
  preenchimento errado acima e ficam fora da linha.

### Limites

- O estado é lido de texto livre: 67% dos imóveis têm estado; o resto fica sem.
  Cidade não é mostrada.
- A inadimplência e a parte da receita são as que o fundo declara; sem descrição
  oficial das colunas, a leitura da receita foi conferida pelas somas.
- Só a vacância **física**; a financeira não está nos dados abertos.
- **Soma dos imóveis da carteira por UF ou segmento: não foi feita.** Ponderar
  pela posição exige um peso por imóvel dentro do fundo: a receita só é usável em
  58% dos fundos e a área tem zero em muitos (os fundos de apartamentos), e com o
  estado em 67% dos imóveis o total por UF seria uma estimativa mais precisa do
  que o dado permite, com um "sem estado" grande ao lado. A visão por estado de
  cada fundo mostra a mesma coisa sem inventar o peso.
- Sem mapa: exigiria tiles de um serviço externo.

## Motivos (`gap`)

| Código | Quer dizer |
|---|---|
| `financial_template` | banco ou seguradora: a conta não existe no plano |
| `unknown_template` | plano que o Prumo não reconhece |
| `not_reported` | a conta não veio (ou veio com outro conteúdo) |
| `no_filing` | sem balanço do exercício |
| `non_positive_base` | denominador zero ou negativo |
| `non_positive_endpoint` | CAGR com valor ≤ 0 numa ponta |
| `insufficient_history` | faltam exercícios na janela |
| `no_quote` | sem cotação (P/VP) |
| `no_rental_property` | FII sem imóvel para renda acabado |
| `no_quarterly_report` | FII fora do informe trimestral |
| `no_shares` | sem número de ações (B3) ou de cotas (informe), ou zero |
| `holding` | holding de participações: o lucro vem das participadas, a medida não se aplica |
| `implausible` | número informado fora do possível (rendimento mensal de FII negativo ou acima de 10%) |

E por que um ativo inteiro fica sem fundamentos (`reason`):

| Código | Quer dizer |
|---|---|
| `not_listed_on_b3` | EUA, cripto, Tesouro, renda fixa |
| `exchange_traded_product` | ETF ou BDR da B3 fora de Ações Nacionais e FIIs |
| `no_cvm_code` | a B3 não informa código CVM (ETF em Ações Nacionais) |
| `no_filings` | código CVM sem DFP nem ITR nos arquivos lidos |
| `fund_not_found` | FII fora do informe mensal |
| `pending` | a primeira busca ainda não terminou |

## Limitações

- **Holding** (Itaúsa, por exemplo) está no plano comercial, mas o lucro vem
  da equivalência patrimonial e não da receita: a margem líquida passaria de
  100%. Desde a migração 0031 a margem dela vem como `holding` ("não se
  aplica"); a régua está acima.
- **Ano fiscal fora do calendário** funciona (o exercício é o ano do fim do
  período), mas os 12 meses só são montados quando os períodos se encaixam.
- **Banco e seguradora:** só lucro, patrimônio, ROE, anos com lucro, CAGR do
  lucro e LPA/VPA. Índice de Basileia, inadimplência e índice combinado não
  estão nos arquivos abertos da CVM.
- **Ações em tesouraria** não são descontadas no LPA/VPA (ver acima).
- **Vacância** só física, e só do que o fundo declara. Os imóveis, o estado de
  cada um e a vacância trimestre a trimestre estão em [Imóveis do FII](#imóveis-do-fii).
- **Empresas dos EUA, BDR e ETF:** fora (não entregam DFP à CVM; o SEC EDGAR
  pede contato pessoal no User-Agent, ver `docs/saude.md`).
- **Dados atrasam:** a DFP sai até março do ano seguinte e o ITR até 45 dias
  depois do trimestre; o Prumo mostra a data do documento e a da conferência.

## Contrato para a Análise (estável)

Em Rust, para quem roda no servidor:

```rust
// backend/src/store/fundamentals.rs
impl Store {
    pub async fn fundamentals_for_user(&self, user: Uuid)
        -> Result<HashMap<String /* símbolo do ativo */, AssetFundamentals>, StoreError>;
}

// backend/src/domain/fundamentals.rs
pub enum AssetFundamentals {
    Company(Box<CompanyMetrics>),
    Fund(Box<FundMetrics>),
    Unsupported(Unsupported),
}
```

- A chave é `assets.symbol` (`WEGE3`, `KNRI11`); ativo sem símbolo (renda fixa
  por valor) não entra. ETF, BDR, cripto, EUA, Tesouro: `Unsupported(reason)`.
- `Company` e `Fund` vêm em `Box` (o `CompanyMetrics` é grande; sem a caixa, o
  `clippy::large_enum_variant` recusa o enum). `match` com `Company(m)` e `&**m`
  ou `m.as_ref()`.
- Toda medida é `Figure`: `figure.value() -> Option<Decimal>` e
  `figure.gap() -> Option<Gap>` (exatamente um dos dois). Razões como fração
  (`0.15` é 15%).
- `CompanyMetrics`: `cvm_code`, `name`, `template`, `holding`, `judicial_recovery:
  Option<bool>` (`None`: cadastro sem a companhia), `issuer_status`,
  `registration_status`, `years: Vec<FiscalYear>` (cinco, do mais velho ao mais
  novo; `figures: None` = ano faltando), `trailing: Option<PeriodFigures>` (os
  últimos 12 meses), `profitable_years` e `positive_operating_cash_years`
  (`YearCount { positive, known, window, gap }`), `revenue_cagr`,
  `earnings_cagr`, `latest_filing`, `shares: Option<Decimal>`,
  `earnings_per_share` (LPA), `book_value_per_share` (VPA), `synced_at`.
- `PeriodFigures`: `period_start`, `period_end`, `template`, `sources`,
  `revenue`, `net_income`, `equity`, `equity_controlling`, `gross_debt`,
  `cash`, `net_debt`, `ebit`, `depreciation_amortization`, `ebitda`,
  `operating_cash_flow`, `roe`, `net_margin`, `ebitda_margin`,
  `net_debt_to_ebitda`, `net_debt_to_equity`.
- `FundMetrics`: `cnpj`, `issuer`, `name`, `reference_date`, `net_assets`,
  `shares`, `nav_per_share` (o VPA da cota), `price`, `price_to_book`,
  `vacancy`, `vacancy_reference_date`, `vacancy_skipped`, `synced_at`.
- Para o Graham (`analysis::PerShare { earnings, book_value }`):
  `earnings_per_share.value()` e `book_value_per_share.value()` da companhia.

Pela rede, para a tela: `GET /api/v1/fundamentals` (ver
[`api.md`](api.md#fundamentos)).
