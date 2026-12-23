# Fundamentos

Os indicadores fundamentalistas de cada empresa e de cada FII da carteira, de
fontes públicas e gratuitas: os **dados abertos da CVM** e, para ligar o
ticker à companhia e contar as ações, a **página pública do emissor na B3**.
As ações e os REITs dos EUA vêm da **SEC** (EDGAR), com as mesmas contas e as
fórmulas próprias de lá ([seção EUA](#eua-ações-e-reits-pela-sec)).
Servem à folha do ativo (seção "Fundamentos", o histórico ano a ano e o
desconto de holding) e à Análise da carteira (dimensão Qualidade, pontos de
atenção e o Graham), que os consome pelo contrato do fim deste arquivo.

**Nada é inventado.** Toda medida é o número ou o motivo de não haver número
(`gap`). Conta que o plano do banco não tem, patrimônio negativo no
denominador, ano sem balanço: vira motivo, nunca zero.

O código: regra pura em `backend/src/domain/fundamentals.rs` (com
`fundamentals/company.rs` e `fundamentals/fund.rs`), leitura dos arquivos em
`backend/src/fundamentals/cvm.rs`, download em `fundamentals/download.rs`, a B3
em `fundamentals/b3.rs`, a tarefa em `fundamentals/mod.rs`, o banco em
`store/fundamentals.rs` (migrações 0020 e 0031) e a rota em `http/fundamentals.rs`.
O histórico ano a ano e o desconto de holding: regra em
`domain/fundamentals/history.rs` e `holding.rs`, o Formulário de Referência e
o Cadastral em `fundamentals/reference.rs`, a junção com preço e proventos em
`fundamentals/views.rs`, o banco em `store/fundamentals_history.rs` (migração
0039) e as rotas em `http/fundamentals_history.rs`.
Os resultados trimestrais e a série mensal dos FIIs, que saem dos mesmos
arquivos, estão em [resultados.md](resultados.md).
Os imóveis de cada FII e a vacância por trimestre têm módulo próprio (ver
[Imóveis do FII](#imóveis-do-fii)).
O resultado da operação de todas as companhias, para a nota de estabilidade do
[Selo Prumo](selo.md#a-nota-calculada), sai das mesmas DFP noutra leitura
([seção própria](#o-resultado-da-operação-de-todas-as-companhias)): o leitor em
`fundamentals/operating.rs` e o banco em `store/stability.rs` (migração 0092).

## Fontes

Conferidas em 26/11/2026 (todas respondem 200, sem login nem chave):

| Arquivo | Endereço | O que o Prumo usa |
|---|---|---|
| Cadastro das companhias | `dados.cvm.gov.br/dados/CIA_ABERTA/CAD/DADOS/cad_cia_aberta.csv` | código CVM, CNPJ, nome, `SIT`, `SIT_EMISSOR`, setor, data de constituição, controle, categoria do registro (`CATEG_REG`) e mercado (`TP_MERC`) |
| DFP (anual) | `.../CIA_ABERTA/DOC/DFP/DADOS/dfp_cia_aberta_<ANO>.zip` | BPA, BPP, DRE, DFC (MD e MI), DVA; consolidada e individual. Numa segunda leitura, só as duas DRE, de [todas as companhias](#o-resultado-da-operação-de-todas-as-companhias) |
| ITR (trimestral) | `.../CIA_ABERTA/DOC/ITR/DADOS/itr_cia_aberta_<ANO>.zip` | o mesmo, com o acumulado do ano |
| Informe mensal de FII | `.../FII/DOC/INF_MENSAL/DADOS/inf_mensal_fii_<ANO>.zip` | `geral` (ISIN, nome), `complemento` (patrimônio líquido, cotas emitidas e o rendimento do mês sobre o valor patrimonial, de cada mês) e `ativo_passivo` (o [caixa e as dívidas](#fii) do informe mais novo) |
| Informe trimestral de FII | `.../FII/DOC/INF_TRIMESTRAL/DADOS/inf_trimestral_fii_<ANO>.zip` | `geral` (o informe de cada trimestre), `imovel` (cada imóvel: nome, endereço, área, vacância, inadimplência e parte da receita) e `terreno`; os fundamentos leem o informe mais novo, e os [imóveis](#imóveis-do-fii) guardam todos os trimestres |
| Emissor na B3 | `sistemaswebb3-listados.b3.com.br/listedCompaniesProxy/CompanyCall/GetListedSupplementCompany/<base64>` | `codeCVM` e `totalNumberShares` |
| Formulário de Referência (FRE) | `.../CIA_ABERTA/DOC/FRE/DADOS/fre_cia_aberta_<ANO>.zip` | `participacao_sociedade` (o percentual declarado em cada sociedade), `posicao_acionaria` (acionistas com 5% ou mais de uma classe, e os acionistas deles) e `capital_social` (capital emitido por classe, em ações) |
| Formulário Cadastral (FCA) | `.../CIA_ABERTA/DOC/FCA/DADOS/fca_cia_aberta_<ANO>.zip` | `valor_mobiliario`: os códigos de negociação em bolsa de cada companhia, com o começo da negociação e da listagem de cada um |
| FRE de 2022 | `.../CIA_ABERTA/DOC/FRE/DADOS/fre_cia_aberta_2022.zip` | `direito_acao`: o tag along declarado por espécie e classe, para o [Selo Prumo](selo.md). É o último ano com o percentual |
| Informe de governança (Código Brasileiro de Governança Corporativa) | `.../CIA_ABERTA/DOC/CGVN/DADOS/cgvn_cia_aberta_<ANO>.zip` | `praticas`, só o item 1.5.1: a resposta (Sim, Parcialmente ou Não) à oferta a todos os acionistas na venda do controle, para o [Selo Prumo](selo.md) |

O FRE e o FCA foram conferidos em 30/11/2026 (mesmo host, sem login): o FRE
do ano tem 8 MB compactado (57 MB aberto), o FCA, 360 KB. Os informes de FII
até 2022 chamam as colunas de `CNPJ_Fundo` e `Nome_Fundo` (sem o "Classe"): o
leitor aceita os dois nomes.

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
- **Arquivos lidos:** cadastro; **todas as DFP abertas**, do ano corrente até
  a de 2010 (17 arquivos; de 9 a 13 MB cada, ~180 MB ao todo); ITR do ano
  corrente e do anterior (~30 MB cada); FRE e FCA do ano corrente e do
  anterior; informes de FII de **2016 em diante** (de 60 KB a 2 MB cada). Os
  anos mais novos vêm primeiro na rodada. Por último, depois do que alguma tela
  usa, as mesmas DFP pelo resultado da operação de todas as companhias: outra
  leitura, com o estado dela (`operating:<ano>`), e mais ~180 MB na primeira
  rodada. Arquivo do ano que ainda não existe
  (janeiro) responde 404 e é conferido de novo no dia seguinte.
- **Os arquivos antigos quase nunca mudam** (as DFP de 2010 a 2019 têm a mesma
  data desde agosto de 2024): a conferência diária deles é um 304 sem corpo.
  Companhia nova na carteira faz ler de novo, só para ela, cada arquivo de
  companhia (as 17 DFP: ~180 MB de rede, a memória de sempre).
- **Os informes de FII antigos** (do ano retrasado para trás) só alimentam o
  histórico ano a ano (`cvm_fund_years`): não tocam o informe de hoje
  (`cvm_funds`) nem a série mensal (`cvm_fund_months`), que a escolha do fundo
  de um emissor disputado lê com a janela de dois anos de sempre.
- **Linha a linha, compactado em disco:** o corpo vai para um arquivo
  temporário anônimo (o `/tmp` do pod; some ao fechar) e o `.zip` é lido pelo
  diretório central, entrada a entrada, e o CSV linha a linha, sem guardar o
  arquivo em memória (o pod tem 192 MiB; o ITR aberto passa de 700 MB, o
  compactado tem ~31 MB). Não se lê o `.zip` em fluxo: o arquivo escrito em
  fluxo põe o tamanho de cada entrada num *data descriptor* depois dos dados,
  e a leitura em fluxo do crate `zip` recusa (foi o que derrubou o Risk/Return
  da SEC em 04/12/2026). As demonstrações que o Prumo não usa (DMPL, DRA,
  parecer) nem são descompactadas. Medido com os arquivos reais de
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
  arquivo (ou do emissor, ou do fundo) naquele instante, lido na mesma
  consulta que reservou, e é com ele que a réplica decide se lê: a lista
  lida no começo da rodada pode estar velha, porque a outra réplica pode ter
  acabado de ler e soltado a reserva. Se o estado novo diz que não precisa,
  a réplica solta a reserva e segue. É a regra de **toda** reserva de
  leitura do Prumo (CVM, código CVM e fundo da B3, pregões, emissores e
  tabela do mercado, dados de ETF, SEC); as que decidem tudo dentro da
  própria consulta de reserva (Fundos.NET, proventos da B3, notícias, Focus,
  ícones) já nascem certas. A reserva não grava `attempted_at`: ele marca a
  última falha, e a espera depois dela é decidida com o estado que a reserva
  devolve (gravado na reserva, a fonte que falhou uma vez nunca mais seria
  lida).
- **Leitor novo relê o arquivo** (`cvm_sources.reader_version`, migração
  0039): o leitor de DFP passou a guardar os proventos da DVA (o payout), depois
  deixou de ler a consolidada em branco como zero (a versão 2), e arquivo lido
  por uma versão menor do leitor é lido de novo, inteiro. A versão
  é gravada pelo código que lê; o pod antigo do canário não conhece a coluna e
  não a mexe, então não "consome" a releitura. **Com as passadas**, a versão só
  é gravada junto com a última passada, lida inteira e da mesma versão do
  arquivo: passada que falha ou arquivo trocado no meio deixam a versão de
  antes (as companhias já gravadas ficam, e a próxima rodada relê o arquivo).
  O cadastro está na versão 2 (a categoria do registro e o mercado) e o
  resultado da operação, na 1.
- **O tamanho no banco** (medido nos arquivos de 30/11/2026, com as contas que
  `keeps_line` guarda, a consolidada ou a individual, as duas colunas): as 336
  companhias listadas com DFP de 2025 dão 17.276 linhas (51 por companhia); a
  DFP de 2015, 12.636 (249 companhias); a de 2010, 11.659 (231); o ITR de 2026,
  49.798 (968 documentos). As 16 DFP de 2010 a 2025 com os dois ITR somam
  ~340 mil linhas em `cvm_filing_lines` — com os ~290 B por linha medidos em
  produção, ~100 MB (~115 MB com o universo de ~400 companhias do mercado). A
  DFP inteira dessas companhias tem 185 mil linhas só na consolidada (sem a
  DMPL), 11 vezes mais; guardar só
  as contas que os indicadores usam já deixa o banco do Prumo longe de 1 GB, sem
  uma tabela de indicadores calculados à parte (a conta continua na leitura, e
  mudar a regra não pede baixar de novo).
- `FUNDAMENTALS_ENABLED=false` desliga as buscas; o gravado continua servido.
- **A Agenda lê outros arquivos da CVM** com as mesmas peças (GET condicional,
  `cvm_sources`, reserva, `due_with`): o IPE do ano (fato relevante,
  comunicados e entrega de resultado, de todas as companhias da tabela do
  mercado) e só o índice do ITR e da DFP (a data de entrega), que é a
  primeira entrada do `.zip` — o download para ali. Ver [agenda.md](agenda.md).

## O que é guardado

Só as contas que a conta usa (`domain::fundamentals::keeps_line`), não o
balanço inteiro: na DRE, as contas de nível 1 e as de nível 2 com
"controlador" ou "equivalência patrimonial" na descrição (3.04.06, que diz se
a companhia é holding); no BPP, as de nível 1, a 2.01.04, a 2.02.01 e as
de nível 2 com "controlador"; no BPA, 1.01.01 e 1.01.02; na DFC, 6.01; na DVA,
7.04.01 e os proventos do exercício (os filhos de "Remuneração de Capitais
Próprios" que são juros sobre capital próprio e dividendos: 7.08.04.01 e
7.08.04.02 no plano comercial, 7.09.04.x nos bancos, 7.11.04.x nas
seguradoras; medido nas DFP de 2025, os três únicos lugares dessas contas). Por documento (DFP ou ITR de uma data), a versão mais alta. (A data
de entrega de cada documento é da Agenda: `cvm_filing_receipts`.)

- **Reapresentação:** `VERSAO` maior vence; um arquivo velho com versão menor
  nunca desfaz a reapresentação.
- **Consolidada ou individual:** a consolidada, quando a companhia a preenche;
  senão, a individual. Sem controladas, há quem entregue só a individual e há
  quem entregue a consolidada toda em zero (3 companhias nas DFP de 2022 a
  2025): quadro em branco não é resultado zero. Com as duas em branco, o
  documento fica sem números, e a tela diz que falta o dado.
- **ITR:** o resultado vem duas vezes (o trimestre e o acumulado do ano); fica
  o acumulado.
- **Cadastro:** a companhia com mais de uma linha fica com a ativa; entre
  iguais, com a de situação mais recente; e, no empate, com a da bolsa. O
  arquivo repete a companhia por mercado (`BALCÃO ORGANIZADO` numa linha,
  `BOLSA` na outra) com o resto igual: são 107 em 22/12/2026, e a ordem das
  linhas não quer dizer nada. Quem está nos dois está na bolsa.

### O resultado da operação de todas as companhias

A nota de estabilidade do [Selo Prumo](selo.md#a-nota-calculada) pergunta quantas
vezes a operação de um tipo de negócio dá prejuízo, e a resposta precisa da bolsa
inteira, inclusive de quem saiu. Os balanços acima são só das companhias da
carteira e do universo; aqui é o contrário: **todas** as do arquivo, e de cada uma
um número por exercício.

Lê só as duas DRE do `.zip` da DFP (`fundamentals/operating.rs`):

- as contas de nível 1 (`3.NN`) e a primeira filha de cada uma (`3.NN.01`), só da
  coluna `ÚLTIMO`;
- só o exercício inteiro, de 360 a 371 dias. O de companhia nova, ou o de quem
  mudou a data de fechamento, é mais curto e não conta;
- a maior `VERSAO` de cada companhia em cada quadro;
- quadro todo em zero, ou sem a linha do lucro ou prejuízo do período, é quadro
  não preenchido. A consolidada preenchida substitui a individual, mesmo quando
  não diz o resultado da operação: o da individual é só o da controladora.

O número é a conta de nível 1 "antes do resultado financeiro" (3.05 no plano
comercial). Sem ela (banco, seguradora), a "antes dos tributos" ou "antes da
tributação". É também a de quem vive de juros: receitas financeiras maiores que a
receita de vendas (3.01) no ano. Se mais de uma conta tem o texto, vale a de
código maior. Resultado zero não entra.

O que fica em `cvm_operating_results` (migração 0092): a companhia, o ano em que o
exercício termina, o ano do arquivo e o resultado em reais. Cada leitura troca as
linhas do arquivo, numa transação só; a linha que não mudou não é regravada, e o
`updated_at` dela não anda, porque a CVM regera os arquivos com o mesmo conteúdo e
o selo recalcula tudo quando a impressão do dado muda.

Arquivo sem uma das DRE, ou sem companhia nenhuma com resultado, é falha: o motivo
fica em `cvm_sources.last_error`, e o que se leu antes continua valendo.

Medido nos arquivos de 22/12/2026: as 16 DFP de 2010 a 2025 (175 MB) dão **10.345
linhas**, de 591 a 732 companhias por ano, em ~1 MB de tabela com o índice.
Lidas uma atrás da outra, o processo inteiro não passou de 26 MB de memória.
Conferido contra a pesquisa que validou a regra (outro programa, os mesmos
arquivos): as 10.345 companhias-ano são iguais em sinal e em valor, e as outras 270
do painel dela não entram em nenhum dos dois (246 sem nenhuma das linhas do
resultado e 24 com zero). A conferência é o teste ignorado de
`backend/tests/operating_results.rs`.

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

**As dívidas** (para a alavancagem do [Selo Prumo](selo.md)). Do mesmo
`ativo_passivo`, no mesmo informe e versão do patrimônio:
`Obrigacoes_Aquisicao_Imoveis`, `Obrigacoes_Securitizacao_Recebiveis` e
`Outros_Valores_Pagar` (`cvm_funds.property_acquisition_debt`,
`securitized_receivables_debt` e `other_payables`, migração 0090). Coluna que o
arquivo não traz fica sem número; célula vazia é zero só quando a linha tem o
`Total_Passivo` (o fundo preencheu o balanço e não tem aquela conta).
`debt_reference_date` e `debt_version` dizem de que informe elas são: diferentes
do informe do patrimônio (ou nulas, na linha gravada antes da 0090 ou por um pod
antigo durante o canário), as dívidas não valem e a rodada lê o arquivo do ano de
novo, inteiro, uma vez.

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
- **Linha a linha**: o `.zip` vai para um arquivo temporário e é lido pelo
  diretório central, entrada a entrada, e o CSV linha a linha; o que fica em
  memória são os imóveis (2026: 18.325
  linhas, ~1,4 MB de texto; a leitura inteira levou 0,45 s num binário de
  depuração). As outras 13 tabelas nem são descompactadas. O pod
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

## Histórico ano a ano

O que cada empresa e cada FII mostra em cada ano que os dados abertos da CVM
cobrem, numa tabela inteira (os anos nas colunas) e, no seletor, num gráfico
por indicador. Seção da folha do ativo que recebe o símbolo
(`FundamentalsHistorySection`), pela rota
[`GET /fundamentals/history`](api.md#get-apiv1fundamentalshistorysymbolwege3classbr_stocks).
A conta é feita na leitura (`domain::fundamentals::history`): mudar a regra não
pede baixar de novo.

### Companhias: um exercício por coluna

Todos os exercícios das DFP guardadas, de 2009 (a coluna de comparação da DFP
de 2010) ao último entregue, sem pular ano (o ano sem balanço entre dois
entregues fica vazio). A escolha de cada exercício é a da série de cinco anos:
o exercício entregue (`ÚLTIMO`) vence a coluna de comparação do ano seguinte.

| Medida | Fórmula | Sem número quando |
|---|---|---|
| Receita líquida, lucro líquido | as de "Contas e fórmulas" (o lucro dos controladores) | |
| Margem bruta | DRE 3.03 ("Resultado Bruto") ÷ receita | receita ≤ 0; holding |
| Margem EBIT | DRE 3.05 ÷ receita | receita ≤ 0; holding |
| Margem líquida | lucro ÷ receita | receita ≤ 0; holding |
| ROE | lucro ÷ patrimônio dos controladores no fim do exercício | patrimônio ≤ 0 |
| ROIC | `EBIT × (1 − t) ÷ (patrimônio total + dívida bruta − caixa)`, com `t = −IR ÷ resultado antes dos tributos` (DRE 3.08 e 3.07) | `t` fora de 0 a 1 ou resultado antes do IR ≤ 0 (`tax_rate_undefined`); capital investido ≤ 0; holding |
| Dívida líquida ÷ EBITDA | a de "Contas e fórmulas" | EBITDA ≤ 0; holding |
| Payout | (juros sobre capital próprio + dividendos da DVA) ÷ lucro | lucro ≤ 0; DVA sem as duas contas, ou as duas em zero com lucro (`not_reported`) |

**ROIC sem chute.** A alíquota de 34% seria uma suposição; a taxa efetiva da
própria DRE é dado. Quando ela não tem sentido (crédito fiscal que deixa o IR
positivo, prejuízo antes do imposto), o ROIC fica sem número, com o motivo, em
vez de usar outra taxa. O capital investido é o do fim do exercício (a mesma
escolha do ROE).

**Payout pela DVA.** Os juros sobre capital próprio (brutos do IR na fonte) e
os dividendos que a DVA distribui do lucro do exercício, a regra de
competência. Há companhia que entrega as duas linhas em zero e põe tudo em
"lucros retidos" (a Vale, em todas as DFP de 2010 a 2025, embora pague
dividendos): a mesma lição da divisão do lucro em zero, divisão não preenchida
não é "pagou zero".

### Os indicadores de mercado no fim do exercício

| Medida | Fórmula |
|---|---|
| Cotação | o fechamento real do último pregão até o fim do exercício (até 10 dias antes; senão `no_quote`) |
| Ações | o total de hoje da B3 ÷ o produto dos fatores dos desdobramentos, grupamentos e bonificações com data depois do fim do exercício (`price_splits`, os eventos do Yahoo) |
| Valor de mercado | cotação × ações |
| P/L | valor de mercado ÷ lucro (lucro ≤ 0: sem número) |
| P/VP | valor de mercado ÷ patrimônio dos controladores |
| EV/EBIT | (valor de mercado + dívida líquida) ÷ EBIT (holding, banco e seguradora: não se aplica) |
| Dividend yield | proventos por ação com data ex no exercício ÷ a cotação |

- **O fechamento real.** `price_history` guarda o preço que se pagava no dia
  (o ajuste do Yahoo desfeito, ver [desempenho.md](desempenho.md)); o preço e
  os eventos vêm do mesmo cache do comparador, buscados sob demanda na
  primeira vez que alguém abre o histórico (uma conferência por símbolo por
  dia, do primeiro exercício até hoje).
- **As ações daquele dia** saem da contagem de hoje desfeitos os eventos que
  mudam a contagem sem mudar o valor (desdobramento, grupamento,
  bonificação). **Emissão, recompra e cancelamento entre a data e hoje não
  entram**: numa companhia que fez uma oferta de ações grande, o valor de
  mercado dos anos de antes sai maior do que foi. A resposta diz a base
  (`shares_basis: "current_adjusted_by_splits"`). A contagem por ano da CVM
  existe (`composicao_capital` da DFP, de 2018 em diante), mas sem escala
  (ver "Número de ações"): no mesmo arquivo de 2025, a WEG informa
  4.197.317.998 ações e o Itaú Unibanco 11.026.869 (milhares).
- **Os proventos do ano** são os do cache da estimativa de renda
  (`dividend_history`, do Yahoo, brutos, na base de ações de hoje), voltados à
  base do fim do exercício pelos mesmos fatores. O cache pede 10 anos: ano que
  começa antes do primeiro provento conhecido fica sem DY
  (`insufficient_history`), nunca com zero.

### FIIs: um ano por coluna

Os anos fechados (até o ano passado), do primeiro com informe guardado (2016,
o primeiro aberto) ou com fechamento.

| Medida | Fórmula |
|---|---|
| Rendimento por cota | proventos por cota com data ex no ano (na base de cotas do fim do ano) |
| Dividend yield | rendimento por cota ÷ fechamento real do último pregão do ano |
| Valor patrimonial por cota | patrimônio ÷ cotas do informe mensal mais novo do ano (em geral, dezembro) |
| P/VP | fechamento do último pregão do ano ÷ valor patrimonial por cota |
| Vacância física | a de "FII", do informe trimestral mais novo do ano |

Cada ano de cada fundo listado fica em `cvm_fund_years` (migração 0039): o
patrimônio e as cotas do mês mais novo do arquivo mensal do ano, e a vacância
do trimestre mais novo do arquivo trimestral; cada lado só é trocado por um
informe igual ou mais novo do mesmo ano.

### A tela

Título-conclusão por função testada (`features/fundamentals/historyStory.ts`):
em quantos dos últimos cinco anos o indicador subiu contra o ano anterior ("O
lucro cresceu em 4 dos últimos 5 anos"; "A margem líquida subiu em 3 dos
últimos 5 anos"). Só conta o par de anos seguidos com os dois números; no
lucro, na receita e no rendimento por cota, só é alta o ano com o número
positivo (prejuízo menor não é lucro maior). Sem par para comparar, o título
diz só o que é ("Lucro líquido por ano"). A tabela abre com o título do lucro
(FII: do rendimento por cota); o gráfico, com o do indicador escolhido no
seletor (a escolha é lembrada). Nenhum juízo: "cresceu", "subiu", nunca
"melhorou".

### Conferido contra o CSV cru

Leitor do Prumo nos arquivos reais de 30/11/2026 (DFP de 2010 a 2025), contra
as linhas do CSV, companhias públicas:

- **WEG (5410), 2025:** receita (3.01) R$ 40.804.110 mil e resultado bruto
  (3.03) R$ 13.681.633 mil: margem bruta 33,53%. Lucro dos controladores
  (3.11.01) R$ 6.376.219 mil sobre o patrimônio dos controladores (2.03
  menos 2.03.09: 18.553.364 − 1.136.179): ROE 36,61%. Taxa efetiva 1.371.719 ÷
  8.147.677 (3.08 ÷ 3.07) = 16,84%; EBIT (3.05) 7.998.741 × 0,8316 sobre o
  capital investido 15.864.321 (2.03 + 2.01.04 + 2.02.01 − 1.01.01 − 1.01.02):
  ROIC 41,93%. JCP (7.08.04.01) 1.662.728 + dividendos (7.08.04.02) 2.153.023
  sobre o lucro: payout 59,84%. O Prumo deu os mesmos números.
- **Petrobras (9512), 2010:** ROE 11,47% (35.189.366 ÷ 306.765.182) e ROIC
  9,14% (taxa efetiva 25,42%; capital investido 371.798.056). De 2014 a 2016,
  prejuízo: P/L e payout sem número (`non_positive_base`), ROIC sem taxa
  efetiva.
- **Vale (4170), 2010 a 2025:** JCP e dividendos da DVA em zero todos os anos,
  com "lucros retidos" igual ao resultado: payout `not_reported` nos anos de
  lucro.
- **Itaúsa (7617), 2025:** IR (3.08) positivo, R$ 161.000 mil de crédito, sobre
  R$ 16.389.000 mil antes dos tributos: taxa efetiva negativa, ROIC sem número
  (e, por ser holding, `holding` antes disso).
- **Velocidade:** as 16 DFP de 2010 a 2025 lidas para quatro companhias em
  3,7 s (binário de release, em fluxo).

## Desconto de holding

Para holding listada (o mesmo `holding` dos fundamentos: setor de
participações no cadastro e a equivalência patrimonial com pelo menos metade
do lucro), o valor de mercado das participações em companhias listadas contra
o valor de mercado da holding. Seção da folha (`HoldingDiscountSection`, por
símbolo) pela rota
[`GET /fundamentals/holding`](api.md#get-apiv1fundamentalsholdingsymbolitsa4).
Regra em `domain::fundamentals::holding`.

**Definição (escrita na tela):** `desconto = 1 − valor da holding ÷ soma das
participações listadas`, a preço de agora. Positivo: a holding vale menos que
as participações; negativo: vale mais. É o fato, sem "barato" ou "caro". As
participações sem ação em bolsa ficam fora da soma, mas o mercado as conta no
valor da holding: parte da diferença é o valor delas (a tela diz isso).

### De onde sai cada número

| Peça | Fonte |
|---|---|
| As participações e o percentual declarado | FRE da holding, `participacao_sociedade` (`Participacao_Emissor`, % do capital total), da versão mais nova |
| Se a investida é listada, e os códigos | FCA, `valor_mobiliario`: ações ON, PN e units com `Mercado = Bolsa` e sem `Data_Fim_Negociacao` |
| Quantas ações de cada classe a holding tem | FRE da investida, `posicao_acionaria`: as linhas da holding como acionista direta, mais, para cada linha dela dentro de uma intermediária que é acionista direta da investida, `Percentual_Total_Acoes_Circulacao ÷ 100 × ações da intermediária` |
| O capital da investida e da holding, por classe | FRE, `capital_social`, linha "Capital Emitido" (a aprovada por último na versão mais nova) |
| Cotação de cada código | a cotação guardada no Prumo; sem ela, a do provedor agora (sem gravar, como no comparador) |

- **Valor de uma participação:** ações ON × cotação da ON + ações PN × cotação
  da PN. Cada classe com ações precisa de um código único (a PN de mais de
  uma classe, ou só em unit, fica fora com `class_not_traded`).
- **Valor da holding:** capital emitido ON × cotação da ON + PN × cotação da
  PN (com as ações em tesouraria, como o LPA).
- **Conferência:** a soma da posição acionária sobre o capital da investida
  tem de fechar com o percentual que a holding declara, até **0,5 ponto**;
  passou disso, a participação fica fora (`position_mismatch`). A diferença
  pequena vem das datas das duas tabelas e da base com ou sem as ações em
  tesouraria. Sem o capital ou o percentual para conferir:
  `position_unverified`.
- **O desconto só sai com todas as participações listadas contadas**
  (`incomplete_stakes`): a soma seria menor que a verdadeira, e o desconto,
  falso.

### O que a fonte aberta não dá (e o Prumo não inventa)

A posição acionária do FRE só traz quem tem **5% ou mais de uma classe**.
Participação menor aparece só como percentual na lista da holding, e o
percentual não diz a classe nem se a base tem as ações em tesouraria: a
quantidade sairia de uma suposição. Ela fica fora com
`quantity_not_declared`, e o desconto da holding fica sem número. As notas
explicativas da DFP (onde a holding escreve a quantidade) não estão nos dados
abertos estruturados. Exemplo medido em 30/11/2026: a Bradespar declara 3,60%
da Vale, e a Vale tem cerca de 6% do capital em tesouraria; % do total ou das
ações em circulação mudaria a conta em 6% — sem a quantidade declarada, o
Prumo diz que não dá.

### Conferido contra o CSV cru (FRE de 2026)

- **Itaúsa no Itaú Unibanco:** 2.202.446.151 ON + 191.842 PN direto, e
  66,532% da IUPAR, que tem 2.905.107.629 ON do Itaú: 4.135.272.359 ON e
  191.842 PN, 37,504% dos 11.026.869.192 do capital emitido, contra 37,52%
  declarados pela Itaúsa (0,016 ponto).
- **Itaúsa na Alpargatas, na Dexco e na Motiva:** 30,442% contra 30,16%,
  37,279% contra 37,75% e 10,330% contra 10,38% (abaixo de 0,5 ponto).
- **Bradespar na Vale:** 3,60% declarados e nenhuma linha na posição acionária
  da Vale: `quantity_not_declared`, sem desconto.

### Quando busca

O FRE e o FCA entram na rodada dos fundamentos (ano corrente e anterior, GET
condicional uma vez por dia). Do FRE o leitor guarda só: as participações das
companhias da carteira (`cvm_holding_stakes`), as posições delas nas
investidas declaradas (`cvm_holding_positions`, a versão mais nova do
formulário da investida troca as dela) e o capital das duas
(`cvm_share_capital`). Do FCA, os códigos de todas as companhias
(`cvm_tickers`, ~1.500 linhas), com `Data_Inicio_Negociacao` e
`Data_Inicio_Listagem` (`trading_since` e `listed_since`, migração 0090; o mesmo
código em duas linhas fica com as datas mais velhas). As datas são as que a
companhia declara, e há data impossível no arquivo: quem usa confere (o
[Selo Prumo](selo.md)). A linha gravada antes da 0090 não tem a marca
`dates_read`, e a rodada lê o arquivo do ano de novo, inteiro, enquanto houver
uma assim. Companhia nova na carteira relê o FRE.

O **FRE de 2022** e o **informe de governança** (ano corrente e anterior) entram
na mesma rodada, para o tag along de PN e unit do [Selo Prumo](selo.md)
(`backend/src/fundamentals/tag_along.rs`, migração 0091). São lidos inteiros,
porque valem para qualquer papel do Rastreador: o percentual vai para
`cvm_declared_tag_along` (839 linhas de direitos no arquivo) e a resposta para
`cvm_governance_answers` (360 companhias no de 2026), sempre a versão mais nova de
cada companhia, com o dia da entrega. O FRE de 2022 é lido **uma vez**: a CVM
regera o arquivo toda semana, com o mesmo conteúdo e outro ETag, e o GET
condicional baixaria 10 MB à toa. Só um leitor de versão nova o relê. O informe do
ano que ainda não existe (404, em janeiro) ou vem quase vazio não apaga o do
anterior, e a falha de um arquivo já lido deixa o que ele trouxe.

## EUA: ações e REITs pela SEC

As mesmas análises da B3 — Fundamentos (12 meses), histórico ano a ano,
resultados trimestrais, página do ativo, comparador e respostas automáticas —
para **Ações Internacionais** (`intl_stocks`) e **REITs** (`us_reits`)
negociados nos EUA, com o que as empresas entregam à **SEC** (EDGAR) em XBRL.
BDR e ETF negociados na B3 continuam fora (não entregam balanço à CVM nem à SEC
pelo ticker da B3).

O código: regra pura em `backend/src/domain/fundamentals/us.rs` (com
`us/concepts.rs`, os conceitos XBRL de cada conta), a leitura dos arquivos e a
tarefa em `backend/src/sec/` (`parse.rs`, `client.rs`, `mod.rs`), a junção com
preço, proventos e câmbio em `sec/views.rs`, as respostas automáticas em
`sec/answers.rs`, o banco em `store/us_fundamentals.rs` (migração 0048) e as
rotas em `http/us_fundamentals.rs` (contrato em
[api.md](api.md#fundamentos-dos-eua)). Na tela,
`features/fundamentals/UsFundamentals.tsx` e `features/market/UsAssetScreen.tsx`.

### Fontes

Conferidas em 02/12/2026 (respondem 200 com o `User-Agent` de contato):

| Arquivo | Endereço | O que o Prumo usa |
|---|---|---|
| Lista de tickers | `www.sec.gov/files/company_tickers.json` | ticker → CIK (~10 mil linhas), trocada inteira uma vez por dia |
| Cadastro | `data.sec.gov/submissions/CIK##########.json` | nome, SIC (e a descrição), fim do exercício, todos os tickers do CIK, o formulário anual mais novo (10-K, 20-F ou 40-F) |
| Fatos XBRL | `data.sec.gov/api/xbrl/companyfacts/CIK##########.json` | os fatos dos conceitos da conta, das taxonomias `us-gaap`, `ifrs-full`, `dei` e `srt`, dos formulários 10-K, 10-Q, 20-F e 40-F (com as emendas `/A`) |

**Hosts novos: `www.sec.gov` e `data.sec.gov`** (para o `egress` do deploy).

**Identificação.** A política de acesso justo da SEC exige um `User-Agent` com
nome e contato e no máximo 10 pedidos por segundo. O valor vem da variável
**`SEC_USER_AGENT`** ("Nome Sobrenome contato@exemplo.com"), lida como segredo
(nunca vai a log nem ao repositório). **Sem ela, a tarefa não pede nada** e
grava o motivo (`sec_sources.disabled_reason`); a tela diz "a leitura da SEC
está desligada neste servidor" (`reason: "sec_disabled"`). O mesmo com
`FUNDAMENTALS_ENABLED=false`. O pedido sai pelo `http_client()` do app, com o
`User-Agent` trocado só nos pedidos à SEC, um a cada 250 ms por réplica (duas
réplicas: no máximo 8 por segundo).

### Quando busca, e o quanto baixa

- **Quem:** os papéis dos EUA de alguma carteira (Ações Internacionais e REITs
  fora da B3), os seguidos e os **abertos na página do ativo** (ou no comparador,
  ou no histórico) nos últimos 30 dias (`sec_requests`). Abrir a página pede a
  leitura; a tarefa confere a cada **minuto** quem está pedindo e lê em seguida.
- **Uma vez por dia por empresa** (20 h), com GET condicional na `companyfacts`
  (`ETag` e `Last-Modified`; a SEC responde 304 quando nada mudou). O
  `submissions` (~100 KB a 1 MB) vem inteiro. No máximo 40 empresas por volta;
  as nunca lidas primeiro.
- **O tamanho:** a `companyfacts` de uma empresa grande tem de 3 a 20 MB (a da
  Realty Income, 3,3 MB); a leitura pula os conceitos fora da lista sem montar a
  árvore na memória, e guarda só os fatos da conta, um por conceito, unidade e
  período (algumas centenas a poucos milhares de linhas por empresa em
  `sec_facts`).
- **Falha não quebra nada:** o gravado continua valendo, a falha fica em
  `sec_companies.last_error` (a tela diz "a última leitura da SEC não deu certo:
  os números são os da leitura de …") e a próxima tentativa vem em 6 h. A SEC
  respondendo 404 na `companyfacts` (ETF, fundo, empresa sem XBRL) vira
  `not_in_sec`.
- **Duas réplicas:** cada empresa e a lista são reservadas no banco
  (`claimed_until`), e a gravação é uma transação com `pg_advisory_xact_lock`.
  A reserva devolve o estado lido na mesma consulta, e a réplica decide de
  novo com ele (a lista lida antes pode estar velha); `attempted_at` é gravado
  na falha, não na reserva, para a espera de 6 h contar da falha.
- **Nada vai à SEC na hora da tela.** A conta é feita na leitura, do que está
  gravado: mudar a regra não pede baixar de novo.

### O período é o do próprio fato

- **Reapresentação:** o mesmo conceito, na mesma unidade e no mesmo período,
  vem de vários documentos (o 10-K repete o ano anterior; o 10-Q, o trimestre do
  ano anterior). Vale o **entregue por último** (`filed`; empate, o número do
  documento) — `latest_facts`.
- **O campo `fy` da SEC não é o exercício do fato**: é o do documento que o
  trouxe (o trimestre de 2023 repetido no 10-Q de 2025 vem com `fy` 2025). O
  Prumo usa só `start` e `end` do fato.
- **Exercício:** um período de 350 a 380 dias do lucro (ou da receita) — o ano
  de 52 ou 53 semanas (a Apple fecha no último sábado de setembro) entra. O
  exercício é o **ano do fim** (como na CVM); o que fecha na primeira semana de
  janeiro é do ano anterior. Período de transição (10-KT) que se sobrepõe a outro
  fica de fora.
- **Trimestre:** um período de 80 a 100 dias. O 10-Q traz o trimestre e o
  acumulado; o caixa operacional e os outros fluxos de caixa vêm **só
  acumulados** e saem da diferença (acumulado − acumulado anterior). O **4º
  trimestre não tem 10-Q**: sai do exercício do 10-K menos o acumulado de 9
  meses (ou menos os três trimestres). A tela de resultados diz como cada um saiu
  (`method`: `reported`, `year_to_date_difference`, `annual_less_nine_months`).
- **Os 12 meses** são a **soma dos quatro trimestres mais novos que se
  encaixam** (cada um começa no dia seguinte ao fim do anterior) e terminam
  depois do último exercício; o balanço é o do fim do último trimestre. Sem os
  quatro, os 12 meses são o último exercício. As datas dizem qual.
- **Unidades:** dinheiro na moeda do balanço (a do lucro mais novo: `USD`; no
  emissor estrangeiro, `EUR`, `TWD`...), ações em `shares`, LPA em
  `<moeda>/shares`. Fato em outra moeda que não a do balanço não entra.

### Contas

Cada conta é o **primeiro conceito da lista que a empresa declara no período**
(a lista inteira em `us/concepts.rs`). As da CVM passam pelas mesmas funções
(`Raw` → ROE, margens, ROIC, payout, CAGR, anos com lucro):

| Medida | US GAAP (`us-gaap:`) | IFRS (`ifrs-full:`) |
|---|---|---|
| Receita | `Revenues`, `RevenueFromContractWithCustomerExcludingAssessedTax`, `…IncludingAssessedTax`, `SalesRevenueNet`… | `Revenue`, `RevenueFromContractsWithCustomers` |
| Resultado bruto | `GrossProfit` | `GrossProfit` |
| EBIT | `OperatingIncomeLoss` | `ProfitLossFromOperatingActivities` |
| Lucro antes do IR | `IncomeLossFromContinuingOperationsBeforeIncomeTaxes…` | `ProfitLossBeforeTax` |
| IR | `IncomeTaxExpenseBenefit`, **com o sinal trocado** (na SEC a despesa é positiva; na DRE da CVM, negativa) | `IncomeTaxExpenseContinuingOperations` |
| Lucro dos controladores | `NetIncomeLoss` (já é o da controladora no US GAAP), `ProfitLoss` | `ProfitLossAttributableToOwnersOfParent`, `ProfitLoss` |
| D&A | `DepreciationDepletionAndAmortization`, `DepreciationAmortizationAndAccretionNet`, `DepreciationAndAmortization` | `DepreciationAndAmortisationExpense` |
| Caixa operacional | `NetCashProvidedByUsedInOperatingActivities` | `CashFlowsFromUsedInOperatingActivities` |
| Capex | `PaymentsToAcquirePropertyPlantAndEquipment`, `PaymentsToAcquireProductiveAssets` | `PurchaseOfPropertyPlantAndEquipment…` |
| Dividendos pagos | `PaymentsOfDividendsCommonStock`, `PaymentsOfDividends` | `DividendsPaidClassifiedAsFinancingActivities` |
| Recompra / emissão | `PaymentsForRepurchaseOfCommonStock` / `ProceedsFromIssuanceOfCommonStock` | `PaymentsToAcquireOrRedeemEntitysShares` / `ProceedsFromIssuingShares` |
| Patrimônio (controladores / total) | `StockholdersEquity` / `…IncludingPortionAttributableToNoncontrollingInterest` | `EquityAttributableToOwnersOfParent` / `Equity` |
| Dívida bruta | longo prazo (`LongTermDebtNoncurrent`) + corrente (`DebtCurrent`, ou `LongTermDebtCurrent` + `CommercialPaper` + `ShortTermBorrowings`); sem as duas, `LongTermDebt` | `NoncurrentPortionOfNoncurrentBorrowings` + `CurrentBorrowingsAndCurrentPortionOfNoncurrentBorrowings` |
| Caixa e aplicações | `CashAndCashEquivalentsAtCarryingValue` + `ShortTermInvestments` (ou `MarketableSecuritiesCurrent`) | `CashAndCashEquivalents` |
| Ações | `dei:EntityCommonStockSharesOutstanding` (capa do documento); sem ela, `CommonStockSharesOutstanding` | a mesma da capa |

- **Dívida sem conceito nenhum é "não declarada", nunca zero:** a
  `companyfacts` só traz as taxonomias padrão; a empresa que declara a dívida
  num conceito próprio (extensão) fica com a dívida líquida e a dívida ÷ EBITDA
  sem número (`not_reported`).
- **Plano de contas pelo SIC:** banco e corretora (SIC 6000–6299) e seguradora
  (6311, 6321, 6331, 6351, 6361, 6399) recebem os mesmos "não se aplica" da CVM
  (`financial_template`: receita, margens, EBIT, dívida). Plano de saúde (6324)
  e corretor de seguros (6411) têm receita de verdade e ficam no plano comercial.
  Na tela de resultados, a linha de cima do banco é a receita líquida de juros
  (`InterestIncomeExpenseNet`).
- **Holding** não existe na régua dos EUA (o setor de participações é do
  cadastro da CVM): `holding` é sempre `false`.

### Fórmulas próprias dos EUA

| Medida | Fórmula | Fonte |
|---|---|---|
| **FFO** (REIT) | lucro dos acionistas ordinários (`NetIncomeLossAvailableToCommonStockholdersBasic`; sem ele, `NetIncomeLoss`) + depreciação e amortização + impairment de imóveis (`ImpairmentOfRealEstate`) − ganho na venda de imóveis (`GainLossOnSaleOfProperties`, `GainsLossesOnSalesOfInvestmentRealEstate`) | Nareit, *Funds From Operations White Paper* (restatement de 2018): "net income (GAAP), excluding gains (or losses) from sales of certain real estate assets [...] and impairment write-downs of certain real estate assets [...], plus depreciation and amortization related to real estate" |
| FFO por ação | FFO ÷ ações diluídas médias do período (`WeightedAverageNumberOfDilutedSharesOutstanding`; nos 12 meses, a do trimestre mais novo) | a base que os REITs usam no FFO por ação diluído |
| **P/FFO** | valor de mercado ÷ FFO dos 12 meses | o "P/L dos REITs" |
| Dividendos ÷ FFO | dividendos pagos ÷ FFO (acima de 100%: pagou mais do que a operação gerou) | — |
| **AFFO** | **não calculado** (`not_computable`): pede o capex de manutenção e o ajuste do aluguel linear, que cada REIT define e que o dado estruturado não separa; qualquer número seria chute | — |
| **Recompra líquida** | pagamentos de recompra − emissão de ações (do fluxo de caixa) | — |
| **Shareholder yield** | (dividendos pagos + recompra líquida dos 12 meses) ÷ valor de mercado; `buyback_yield` = só a recompra líquida ÷ valor de mercado | Meb Faber, *Shareholder Yield* (2013); Faber soma também a redução de dívida, o Prumo fica com o que vai ao acionista: dividendos + recompra líquida |
| **Fluxo de caixa livre** | caixa operacional − capex (compra de imobilizado) | — |
| **FCF yield** | fluxo de caixa livre dos 12 meses ÷ valor de mercado | — |
| LPA diluído | `EarningsPerShareDiluted` **como a empresa reporta**, do último exercício (o do 4º trimestre não é reportado e a soma dos trimestres não é o do ano) | 10-K |
| Valor de mercado | preço do Yahoo (o mesmo da carteira) × ações da capa levadas a hoje pelos desdobramentos depois da data delas; em reais pelo câmbio do dia (`USDBRL=X`) | — |
| P/L, P/VP, EV/EBIT, DY | as da B3: valor de mercado ÷ lucro dos 12 meses; ÷ patrimônio dos controladores; (valor de mercado + dívida líquida) ÷ EBIT; proventos por ação do Yahoo com data ex nos 365 dias ÷ preço | — |

- **Impairment e ganho que a empresa não declarou contam como zero** (nenhuma
  baixa no ano não vira fato), e a tela diz "não declarado (zero)". O mesmo com a
  emissão de ações na recompra líquida ("emissão não declarada: recompra bruta").
- **A depreciação** é a do conceito de D&A da empresa: inclui a de móveis e
  equipamentos, que a Nareit tira (na Realty Income, US$ 2,9 milhões de US$ 2,4
  bilhões).
- **O FFO da própria empresa**: os REITs publicam o FFO no release (8-K) e no
  texto do 10-K, quase nunca em XBRL. A `companyfacts` **só traz as taxonomias
  padrão** (`us-gaap`, `ifrs-full`, `dei`, `srt`), então o FFO numa extensão
  própria não costuma vir. Quando vier (conceito de extensão com
  `FundsFromOperations` no nome), a tela mostra os dois e diz que o principal é
  o calculado pela definição da Nareit (`ffo.reported`).
- **No REIT, o P/L engana**: a depreciação dos imóveis derruba o lucro. A tela
  mostra o FFO e o P/FFO primeiro (e o histórico abre no FFO), o P/L como
  "contexto".

### O que a conta da B3 erraria num papel dos EUA

- **Classes de ação com direitos diferentes.** BRK-A e BRK-B (uma A vale 1.500
  B), GOOGL e GOOG: a contagem da SEC é por classe (vem com dimensão, que a
  `companyfacts` não traz) ou em "equivalentes de classe A", e o preço é de uma
  classe só. Quando o CIK tem **outra classe ordinária listada** (o `submissions`
  traz os tickers; preferencial `-P*`, warrant, unit e direito não contam), o
  valor de mercado, o P/L, o P/VP, o EV/EBIT, os yields e as contas por ação
  ficam sem número (`share_classes`), com as classes escritas na tela. ROE,
  margens, crescimento e FFO valem.
- **ADR de emissor estrangeiro.** Quem entrega 20-F ou 40-F (Taiwan
  Semiconductor, por exemplo) costuma ser negociado nos EUA por ADR, que
  representa um número de ações que **a SEC não publica em dado estruturado**
  (está no contrato do depósito), e o balanço vem na moeda do país. O valor de
  mercado e as contas por ação ficam sem número (`foreign_issuer`); os valores
  aparecem na moeda do balanço, com o código; ROE, margens e crescimento valem.
- **Desdobramento.** O Yahoo já ajusta o preço; a SEC reporta a contagem da
  época e **reapresenta** as médias e o LPA dos anos antes do desdobramento. Por
  isso: (1) o valor de mercado de hoje usa a contagem da **capa** (nunca
  reapresentada) levada a hoje pelos desdobramentos depois da data dela
  (`price_splits`, os eventos do Yahoo); (2) o histórico usa, em cada exercício,
  a contagem da capa do 10-K daquele ano, desfeitos os desdobramentos entre o fim
  do exercício e a capa, contra o fechamento **real** do fim do exercício — os
  dois sem reapresentação, então casam (`shares_basis: "cover_of_each_year"`).
  Melhor que a B3, onde emissão e recompra entre a data e hoje não entram.
- **O P/VP do REIT** é o patrimônio a custo histórico menos depreciação (US
  GAAP), não o valor dos imóveis a mercado do FII: a tela avisa ("patrimônio a
  custo histórico"), o comparador não põe o P/VP do REIT ao lado do FII
  (`gaap_book_value`) e a resposta automática de P/VP fica sem resposta.
- **Imposto sobre o dividendo** (30% retido nos EUA para residente no Brasil)
  é da renda e do IR do exterior, outra frente: os yields aqui são brutos, como
  os da B3.

### Conferido contra o 10-K (dado da `companyconcept` da SEC, 02/12/2026)

- **Apple (CIK 320193), exercício de 01/10/2023 a 28/09/2024** (52 semanas,
  fecha em setembro): receita `RevenueFromContractWithCustomerExcludingAssessedTax`
  US$ 391.035 milhões; caixa operacional US$ 118.254 milhões − capex US$ 9.447
  milhões = **fluxo de caixa livre US$ 108.807 milhões**; recompra US$ 94.949
  milhões; dividendos pagos US$ 15.234 milhões — os números da demonstração do
  fluxo de caixa do 10-K de 2024. Os trimestres do 10-Q vêm com o 3 meses e o
  acumulado (`2024-09-29` a `2024-12-28`, US$ 124.300 milhões de receita) e o
  `fy` de cada fato é o do documento (o 1º trimestre de 2024 aparece no 10-Q de
  2025 com `fy` 2025) — por isso o Prumo usa as datas do fato. A contagem da
  capa (`dei:EntityCommonStockSharesOutstanding`) vem a cada documento, com a
  data dela (14.776.353.000 em 17/10/2025).
- **Realty Income (CIK 726728), 2024:** lucro dos ordinários US$ 847,9 milhões +
  D&A US$ 2.395,6 milhões + `ImpairmentOfRealEstate` US$ 425,8 milhões − ganho
  na venda (`GainLossOnSaleOfProperties`) US$ 117,3 milhões = **FFO pelo Prumo
  US$ 3.552,1 milhões**, contra **US$ 3.467,7 milhões** que a empresa divulga
  (release do 4º trimestre, 8-K): **+2,4%**. A diferença, linha a linha da
  reconciliação dela: o impairment dela "de imóveis" é US$ 319,0 milhões (o
  conceito XBRL tem US$ 106,8 milhões de outras baixas), ela tira a depreciação
  de móveis (US$ 2,9 milhões), soma a parte das coligadas (US$ 29,1 milhões) e
  tira a dos não controladores (US$ 3,9 milhões) — ajustes que o dado
  estruturado não separa. O FFO dela não está em XBRL. AFFO dela: US$ 3.621,4
  milhões (não calculado pelo Prumo).

### O que fica guardado (migração 0048)

`sec_tickers` (a lista), `sec_sources` (o estado da lista e o motivo de estar
desligada), `sec_companies` (o cadastro e o estado de cada empresa),
`sec_facts` (os fatos, trocados inteiros a cada leitura) e `sec_requests` (os
papéis abertos na página). A migração só expande; também alarga a checagem do
símbolo de `auto_answers` e `auto_answer_changes` para o ticker americano (`O`,
`BRK-B`).

### Limites

- **A Análise da carteira (Qualidade, Graham, pontos de atenção) continua só
  B3:** o Graham em dólar contra o preço da carteira em reais daria um teto
  errado; os fundamentos dos EUA não entram em `fundamentals_for_scope`.
- **Rastreador dos EUA: não entregue.** A SEC tem a API `frames` (um conceito
  de todas as empresas num período: `api/xbrl/frames/us-gaap/Revenues/USD/CY2025.json`),
  que daria os balanços de ~6 mil empresas com poucos pedidos, mas o **preço** de
  milhares de papéis não tem arquivo diário gratuito como a COTAHIST da B3: o
  Yahoo é um papel por pedido, e milhares de pedidos por dia a uma fonte não
  oficial seriam frágeis e abusivos. Um universo limitado (os papéis já
  conhecidos do app) seria uma tabela com meia dúzia de linhas que não cumpre o
  que um rastreador promete. Fica documentado o que falta (fonte de preço em
  lote) e a página de qualquer papel dos EUA cobre a consulta um a um.
- **Lista de estudo, não rastreador:** para estudar papéis dos EUA sem tê-los,
  a pessoa põe até **100** ações, REITs ou ETFs na lista de estudo (Mercado ›
  Seguidos, ou o botão da página do ativo). A lista entra nas uniões que as
  tarefas já leem (`sec_wanted_symbols`, `us_instrument_candidates`, as cotações,
  os proventos, o histórico de preço e as respostas automáticas), então cada
  papel ganha a régua e a renda por cota na volta seguinte, sem pedido novo à
  SEC fora do limite de 40 companhias por volta. Sem `SEC_USER_AGENT`, os papéis
  ficam `sec_disabled`: fora da régua, com o motivo. Estar na lista não é
  recomendação. Contrato em [api.md](api.md#lista-de-estudo-dos-eua-apiv1study-list).
- **Seguir papel dos EUA:** os seguidos leem a tabela do mercado da B3; um papel
  americano entra pela lista de estudo, acima.
- **Setor dos EUA:** o SIC fica guardado (`sec_companies.sic`) e aparece na
  página do ativo, mas o painel de setores ([saude.md](saude.md)) não o usa.
- **Vacância, inquilino e ocupação do REIT** estão no texto do 10-K, não no dado
  estruturado.
- **Banco e seguradora dos EUA:** só lucro, patrimônio, ROE e o que não depende
  da receita, como na CVM.
- **20-F semestral:** emissor estrangeiro não entrega 10-Q; os 12 meses são o
  último exercício.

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
| `tax_rate_undefined` | a taxa efetiva de IR da DRE fica fora de 0 a 100% (crédito fiscal, prejuízo antes do IR): sem ROIC |
| `share_classes` | EUA: mais de uma classe de ação ordinária listada (BRK-A e BRK-B): o valor de mercado pelo preço de uma classe engana |
| `foreign_issuer` | EUA: emissor estrangeiro (20-F/40-F, ADR): a SEC não publica a razão ADR/ação, e o balanço pode vir em outra moeda |
| `not_computable` | a medida pede ajustes que cada empresa define e o dado estruturado não traz (o AFFO dos REITs) |

E por que um ativo inteiro fica sem fundamentos (`reason`):

| Código | Quer dizer |
|---|---|
| `not_listed_on_b3` | cripto, Tesouro, renda fixa (na Análise da carteira, também os EUA) |
| `exchange_traded_product` | ETF ou BDR da B3 fora de Ações Nacionais e FIIs |
| `no_cvm_code` | a B3 não informa código CVM (ETF em Ações Nacionais) |
| `no_filings` | código CVM sem DFP nem ITR nos arquivos lidos |
| `fund_not_found` | FII fora do informe mensal |
| `pending` | a primeira busca ainda não terminou |
| `sec_disabled` | EUA: a leitura da SEC está desligada (sem `SEC_USER_AGENT`, ou `FUNDAMENTALS_ENABLED=false`) |
| `not_in_sec` | EUA: a lista de tickers da SEC não tem o papel, ou a SEC não tem balanço em XBRL dele (ETF, fundo) |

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
- **Empresas e REITs dos EUA:** pela SEC, com `SEC_USER_AGENT` (ver [EUA: ações
  e REITs pela SEC](#eua-ações-e-reits-pela-sec)). **BDR e ETF:** fora (não
  entregam balanço à CVM nem à SEC pelo ticker da B3).
- **Dados atrasam:** a DFP sai até março do ano seguinte e o ITR até 45 dias
  depois do trimestre; o Prumo mostra a data do documento e a da conferência.
- **Histórico de mercado:** as ações de cada ano são as de hoje desfeitos os
  desdobramentos (emissão e recompra não entram); o DY anual só cobre os 10
  anos do cache de proventos.
- **Desconto de holding:** só com a quantidade de ações declarada (5% ou mais
  de uma classe) e conferida; participação menor deixa o desconto sem número.
  O histórico e o desconto valem para as companhias da carteira e do universo
  do mercado (a página de qualquer ativo monta as duas seções); papel fora dos
  dois fica `pending`.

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
