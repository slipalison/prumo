# Dados de ETF

Os dados que respondem as regras de ETF do checklist
([respostas-automaticas.md](respostas-automaticas.md#etfs-b3-e-eua)). Código:
`backend/src/etf_data/` (leitores e tarefa), `backend/src/store/etf_data.rs`
(banco, migrações 0053 e 0054) e `backend/src/domain/etf_metrics.rs` (contas e
respostas). O Prumo informa: a resposta é o dado aplicado à pergunta da
pessoa, e a resposta dela vence.

## Fontes

Nenhum host novo: todos já estão na lista de saída (`deploy/values.yaml`).

| Fonte | URL | Frequência da fonte | Leitura no Prumo |
|---|---|---|---|
| Registro de fundos da CVM | `dados.cvm.gov.br/dados/FI/CAD/DADOS/registro_fundo_classe.zip` (`registro_fundo.csv`, `registro_classe.csv`) | diária | 1×/dia, GET condicional |
| Carteira (CDA) | `dados.cvm.gov.br/dados/FI/DOC/CDA/DADOS/cda_fi_AAAAMM.zip` (`cda_fie_AAAAMM.csv`, `cda_fie_CONFID_AAAAMM.csv`) | mensal, publicada aos poucos (em 03/12/2026 a de novembro tinha 35 dos ~250 fundos de índice) | os últimos 4 meses (os 2 mais novos 1×/dia, os outros 1×/semana); cada fundo fica com a carteira mais nova que tem |
| Balancete | `dados.cvm.gov.br/dados/FIE/DOC/BALANCETE/DADOS/balancete_fie_AAAAMM.zip` | mensal | os últimos 24 meses: os 3 mais novos 1×/dia, os outros 1×/semana |
| Lista de ETFs da B3 | `sistemaswebb3-listados.b3.com.br/fundsListedProxy/Search/GetListFunds/{base64}` (`ETF`, `ETF-RF`, `ETF-CRIPTO`) | contínua | 1×/dia; cada tipo em até 4 tentativas (a B3 às vezes responde `totalRecords: 0`). É a única leitura da lista no Prumo: a identificação do ETF no questionário lê a mesma tabela (`etf_b3_listing`) |
| Detalhe do ETF | `…/fundsListedProxy/Search/GetDetailFund/{base64}` (`idFNET` numérico; o mesmo caminho para os 3 tipos) | contínua | CNPJ e código de negociação: dos ETFs de alguém 1×/semana, dos demais 1×/mês, sem CNPJ 1×/dia; 1 s entre dois detalhes e até 4 tentativas cada (a B3 às vezes responde 200 sem corpo; ver "Detalhe da B3") |
| Índices da B3 | `…/indexStatisticsProxy/IndexCall/GetPortfolioDay/{base64}` | diária | junto da diferença para o índice |
| Fechamento ajustado | `query1.finance.yahoo.com/v8/finance/chart/{XXXX11.SA ou ^SP500TR}` (`adjclose`) | diária | ETFs de alguém 1×/dia; os demais com índice aberto 1×/semana (para a mediana) |
| PTAX de venda | já guardada pelo Prumo (`api.bcb.gov.br`, série SGS 1) | diária | — |
| Fundos da SEC | `www.sec.gov/files/company_tickers_mf.json` | diária | 1×/dia |
| N-CEN | `www.sec.gov/files/dera/data/form-n-cen-data-sets/AAAAqT_ncen.zip` (`SUBMISSION.tsv`, `FUND_REPORTED_INFO.tsv`) | trimestral | os 4 últimos trimestres; o mais novo 1×/dia, os outros 1×/semana |
| Risk/Return | `www.sec.gov/files/dera/data/mutual-fund-prospectus-risk/return-summary-data-sets/AAAAqT_rr1.zip` (`sub.tsv`, `num.tsv`) | trimestral | como o N-CEN; ~37 MB compactado, escrito em fluxo (o tamanho de cada entrada só no *data descriptor*); o `txt.tsv` (~210 MB aberto) não é descompactado |
| N-PORT | `www.sec.gov/cgi-bin/browse-edgar?action=getcompany&CIK={série}&type=NPORT-P&output=atom` e `www.sec.gov/Archives/edgar/data/{cik}/{envio}/primary_doc.xml` | trimestral (público 60 dias depois) | séries de alguém, 1×/semana |

Os arquivos da CVM e os trimestrais da SEC vão inteiros (até 256 MiB) para um
arquivo temporário anônimo no `/tmp` do pod (que o sistema apaga ao fechar) e o
`.zip` é lido pelo **diretório central**, entrada a entrada, com o CSV linha
por linha: só o que interessa fica em memória. Não se lê o `.zip` em fluxo: o
Risk/Return da SEC é escrito em fluxo e põe o tamanho de cada entrada num
*data descriptor* depois dos dados (bit 3 das flags, medido no `2025q4_rr1.zip`
de 04/12/2026), e a leitura em fluxo do crate `zip` recusa ("The file length is
not available in the local header"). Os zips da CVM e o N-CEN trazem o tamanho
no cabeçalho local hoje; o diretório central serve aos dois jeitos. A CVM pede `Crawl-Delay: 10`: a tarefa espera 10 s entre dois
pedidos e faz no máximo 8 por volta (de 15 em 15 minutos).

"De alguém" = um ativo de alguma carteira, um papel seguido ou um ETF aberto
na página do ativo nos últimos 30 dias (`Store::request_etf_symbol`; nos EUA,
`sec_requests`). As leituras por ETF (detalhe da B3, Yahoo, N-PORT) são só
desses, com uma exceção declarada: a diferença para o índice dos demais ETFs
da B3 com índice aberto, uma vez por semana, porque a mediana dessa medida
precisa do universo. Os arquivos da CVM e da SEC são de todos os fundos de uma
vez (é assim que a fonte publica).

### SEC

Os pedidos levam o `User-Agent` da variável `SEC_USER_AGENT` (nome e contato
que a política de acesso justo da SEC exige; nunca no repositório) e passam
pelo cliente da SEC que já existe (no máximo 4 por segundo por réplica). Sem a
variável, ou com `FUNDAMENTALS_ENABLED=false`, nada vai à SEC: a tarefa grava
o motivo (`etf_sources.disabled_reason` da chave `sec`) e as regras dos EUA
respondem em branco com `sec_disabled`.

### Falha

Cada fonte falha sozinha: o erro fica em `etf_sources.last_error` (no N-PORT,
`sec_nport.last_error`), o dado gravado continua valendo e as outras fontes
seguem. Um erro do banco num passo da volta (registro da CVM, carteira,
balancete, lista e detalhe da B3, distância para o índice, SEC, medianas) vai
para o log e conta em `failures`, e os passos seguintes rodam do mesmo jeito
(desde 2026-12-06; antes ele interrompia a volta inteira). Arquivo que falhou espera 20 h para a nova tentativa (é também como o
mês ainda não publicado é tratado): `attempted_at` é gravado na falha, não na
reserva.

### Detalhe da B3

A B3 às vezes responde o `GetDetailFund` com **200 e corpo vazio**
(`Content-Type: application/json`, `Content-Length: 0`, em ~0,1 s em vez de
~0,6 s). Medido em 04/12/2026 com a página pública: ao acaso, em qualquer ETF
e com qualquer pausa (de 1 em 25 a 1 em 4 pedidos; 40 detalhes seguidos deram
10 vazios), e o mesmo pedido, repetido, volta com o detalhe. Não é endereço
errado nem tipo errado: o caminho é o mesmo para renda variável, renda fixa e
cripto (o `typeFund` só ecoa em `typeName`), e os ETFs de cripto (o caso visto
em produção) vêm com `cnpj` como os outros. O que o log de produção mostrava
(`EOF while parsing a value at line 1 column 0`) era esse corpo vazio lido como
JSON, e o ETF voltava a ser pedido a cada volta de 15 minutos.

Agora o corpo vazio é a falha `B3 respondeu o detalhe vazio`, e a volta tenta
de novo na hora (até 4 tentativas, espera de 2 s que dobra; 1 s entre dois
ETFs). Se todas vierem vazias, o ETF guarda quando e por quê
(`etf_b3_listing.detail_attempted_at` e `detail_error`, migração 0054), o
detalhe gravado continua valendo e a próxima tentativa espera 20 h, como os
arquivos. O aviso no log sai na primeira falha; a repetição fica no banco e
no log de depuração. A leitura que dá certo apaga o motivo.

Além do advisory lock da volta, cada arquivo, cada detalhe da B3 e cada N-PORT
é reservado no banco (`claimed_until`). A reserva devolve o estado lido na
mesma consulta, e a volta decide de novo com ele (o lido antes pode estar
velho: outra réplica pode ter acabado de ler e soltado a reserva); se não
precisa mais, solta a reserva e segue. É a regra de `docs/fundamentos.md`
("Duas réplicas"). A lista da B3 só é trocada inteira: um
tipo vazio, com menos ETFs do que o `totalRecords` da própria B3 ou com uma
página que falhe derruba a leitura, para uma lista pela metade não apagar ETF
que continua listado.

## Ligações

- **Ticker da B3 → CNPJ**: o detalhe da B3 (`GetDetailFund`) dá o CNPJ da
  classe e o código de negociação. A lista de ETFs vem dos 3 tipos da B3
  (renda variável, renda fixa, cripto). É o CNPJ que liga o ETF (o de cripto
  também) aos dados da CVM: idade, patrimônio, carteira e taxa estimada; sem
  ele (o detalhe da B3 ainda não lido), essas regras ficam em branco com
  `etf_data_pending`, o volume responde pela sigla na COTAHIST e a distância
  para o índice é lida pelo código de negociação.
- **Ticker dos EUA → série e classe**: `company_tickers_mf.json`. O N-CEN, o
  N-PORT e o giro são por série; a taxa é da classe (a da série, quando o
  prospecto não separa).

## Onde as regras entram

As oito regras de dados (`etf_metrics::RULES`) respondem pelo registro de
regras do questionário de ETF (`domain::auto_answers::etf::answer`): a tarefa
das respostas automáticas monta, para cada ETF de alguma carteira, o
`IndexFundData` com os dados de `Store::etf_data_for` (B3 e EUA; o BDR não tem)
e a idade do ETF da B3 pela constituição do fundo no registro da CVM. A
impressão do dado (`Store::etf_data_fingerprint`) entra na das respostas
automáticas: fonte lida, detalhe novo da B3, preço × índice, mediana ou N-PORT
novos recalculam.

A rodada do universo (ETFs de fora de carteira) tem impressão própria, pelo
**conteúdo** e não pela hora da leitura (`Store::etf_universe_fingerprint`):
listagem e CNPJ da B3, registro da CVM, carteira (CDA), balancete, distância
para o índice, medianas e o último pregão. Dado novo de ETF dispara a rodada
na próxima volta de 30 minutos, sem esperar as 24 h; a conferência das fontes
que não trouxe nada novo não dispara (teste
`new_etf_data_triggers_the_universe_answers_without_waiting_a_day`).

## Na régua de quem está fora (Metas, fase 2)

Os ~244 ETFs da lista da B3 ganham respostas automáticas e renda por cota,
não só os "de alguém", para a régua "Seus critérios" e a cesta
([estrategias.md](estrategias.md#o-etf-da-b3-na-régua)). A frente **calcula,
não baixa nada novo**: registro, carteira e balancete da CVM já são de todos os
fundos, o volume (COTAHIST) de todos, e o detalhe da B3 dos ETFs sem dono
continua mensal (os sem CNPJ, diário).

- **Respostas** (`universe_answers.rs`, sujeito `Etf`): cada ETF da lista que
  nenhuma carteira tem passa pelo mesmo caminho da carteira
  (`auto_answers::etf_subject` com o mercado B3 e
  `domain::auto_answers::etf_answers`) e vai para o mesmo cache
  (`auto_answers`, por código de negociação). O ETF de fora responde, regra a
  regra, como o mesmo ETF cadastrado sem escolha de tipo (teste
  `tests/etf_universe.rs`). Os de carteira continuam com a tarefa de 10
  minutos.
- **Renda por cota** (`market/income.rs`, `refresh_etfs`, na tarefa da renda
  por cota do universo, que refaz quando a lista, o dado de ETF ou o
  histórico mudam; ver [mercado.md](mercado.md#a-renda-por-cota-do-universo)): as cinco janelas do
  histórico do Yahoo (`XXXX11.SA`), com o IR retido na distribuição: 15% no
  ETF de renda variável e 25% (marca `etf_tax_by_duration`) no de renda
  fixa, o mesmo fator da carteira (`TaxOrigin::b3_etf`; fontes em
  [estrategias.md](estrategias.md#o-rendimento-do-cenário-a-média-de-até-5-anos)).
  Quem acumula tem o histórico vazio: rendimento zero e `never_paid` (ou
  `stopped`, se parou). O histórico vem da rodada semanal do universo
  (`Store::etf_dividend_fetches`: todos os listados, porque "distribui" só se
  sabe depois de ler).
- **Sem CNPJ ainda**: as regras da CVM e a idade ficam com `etf_data_pending`;
  com 1 resposta de 9, o ETF fica fora da cesta por dado insuficiente, com o
  motivo em cada regra.

### Medida da rodada

Banco de demonstração com 244 ETFs fictícios (138 de renda variável, 79 de
renda fixa, 27 de cripto; 4 sem CNPJ; 24 meses de balancete; 30 pregões; 5
anos de proventos dos que distribuem), pool de 4 conexões como no pod,
binário de release (`examples/etf_universe_round.rs`):

| Passo | Tempo | Memória do processo | Conexões do app |
|---|---|---|---|
| Respostas automáticas dos 244 (sujeitos, `answer`, cache) | 7,2 s | 9,8 → 11,3 MiB | até 2 abertas, 1 ativa |
| As mesmas de novo, sem mudança | 9,4 s | 11,3 → 11,5 MiB | até 3 abertas, 1 ativa |
| Renda por cota (`refresh_etfs`, 240 com histórico) | 0,05 s | pico 12,6 MiB | até 3 abertas, 1 ativa |
| Leitura da régua (`b3_etfs` + `etf_market`) | 0,02 s | 12,0 MiB | até 3 abertas, 1 ativa |

Medido em 06/12/2026 numa máquina Windows com o Postgres no Docker (cada
consulta paga a ida e volta do Docker Desktop; no cluster é menor). O tempo
das respostas é ~30 ms por ETF, quase todo de consultas pequenas, uma por
vez; a memória cresce menos de 3 MiB sobre o processo conectado (conjunto de
trabalho do Windows, a medida mais próxima do RSS do pod). Nada passa de uma
conexão ativa: a rodada não disputa o pool de 4 com as telas.

## Fórmulas

### Taxa do ETF da B3: estimativa pela despesa contábil

O ETF da B3 não publica a taxa em dado aberto estruturado. A estimativa é a
**despesa de taxa de administração do balancete** (plano COFI, conta
8.1.7.81.00-1 "Despesas de taxa de administração do fundo", que soma
administração, gestão, consultoria, controladoria e distribuição) **sobre o
patrimônio médio**:

- O saldo da conta é **acumulado desde o início do exercício** (o registro dá
  o fim do exercício, quase sempre 31/03) e às vezes tem estorno no
  fechamento. Por isso, quando o registro dá o mês de fim do exercício, a
  conta usa o **último exercício completo**: o acumulado no mês do fim sobre a
  média dos 12 patrimônios de fim de mês do exercício.
- Sem exercício completo (o fundo que começou no meio do primeiro exercício)
  ou sem o mês de fim do exercício: os **últimos 12 meses**, somando a
  variação do acumulado mês a mês sobre a média dos 12 patrimônios. Precisa de
  13 meses seguidos. Com o mês de fim conhecido, o exercício novo começa no
  mês seguinte a ele, e uma queda no meio do exercício é estorno ou ajuste
  (entra negativa). Sem ele, o acumulado que cai marca o começo de um
  exercício novo.
- Patrimônio = ativo (conta 1.0.0.00.00-7) menos passivo (4.0.0.00.00-8).

O número sai como "Estimativa pela despesa contábil", com o valor da despesa,
o patrimônio médio, o período, a conta e "onde confirmar: regulamento ou site
do fundo (o regulamento está no Fundos.NET da CVM e da B3)".

#### Validação

Comparada em 02/12/2026 com a taxa declarada no regulamento (ou no site da
gestora) de 13 ETFs de 6 gestoras (BlackRock, Itaú, Nu, Bradesco, Hashdex,
Investo); exercício abr/2025–mar/2026, salvo HASH11 e ALUG11 (sem exercício no
registro: últimos 12 meses).

| ETF | Declarada | Estimada | Diferença |
|---|---|---|---|
| BOVA11 | 0,10% | 0,0846% | −0,015 p.p. |
| IVVB11 | 0,20% (regulamento) | 0,1983% | −0,002 p.p. |
| SMAL11 | 0,50% | 0,4689% | −0,031 p.p. |
| ECOO11 | 0,38% (regulamento) | 0,3556% | −0,024 p.p. |
| BOVV11 | 0,10% | 0,0879% | −0,012 p.p. |
| PIBB11 | 0,059% (total) | 0,0561% | −0,003 p.p. |
| DIVO11 | 0,50% (total) | 0,4588% | −0,041 p.p. |
| SPXI11 | 0,1755% (do próprio fundo) | 0,163% | −0,013 p.p. |
| NDIV11 | 0,50% | 0,4742% | −0,026 p.p. |
| NSDV11 | 0,50% | 0,4801% | −0,020 p.p. |
| BOVB11 | 0,20% | 0,195% | −0,005 p.p. |
| HASH11 | 0,30% | 0,3018% | +0,002 p.p. |
| ALUG11 | 0,30% (do próprio fundo) | 0,2948% | −0,005 p.p. |

**Tolerância declarada: ±0,05 p.p.** Os 13 cabem (maior diferença: 0,041 p.p.,
DIVO11). A estimativa **bate**: a regra responde como estimativa e, a até
0,05 p.p. do limite, fica em branco (`estimate_near_threshold`) para a pessoa
conferir no regulamento.

O viés é para baixo: a taxa declarada total inclui custódia (que fica em outra
conta), e no ETF que investe em cotas de outro fundo (IVVB11, SPXI11, ALUG11) a
taxa do fundo de fora não entra na conta — a evidência avisa quando mais da
metade da carteira está em cotas de fundo. A alternativa de anualizar o
exercício corrente foi descartada: deu SMAL11 0,583% (+0,083 p.p., fora da
tolerância).

Nos EUA a taxa é a do prospecto (`NetExpensesOverAssets`, a despesa líquida
depois de isenção da gestora; sem ela, `ExpensesOverAssets`).

### Diferença para o índice (B3)

Retorno em 12 meses do **fechamento ajustado por proventos** do ETF (Yahoo
`adjclose`) menos o do índice, do último dia que os dois têm até o
fechamento de um ano antes (ou o anterior mais próximo, até 7 dias). A
evidência diz "pelo preço de fechamento": é o que a pessoa ganhou na bolsa,
com o ágio ou deságio do dia nas duas pontas, não a diferença da cota.

- Índice da B3 (Ibovespa, IBrX 100, IBrX 50, Small Cap, IDIV, ICO2, ISE, IFNC,
  IMAT, IGCT, UTIL, IEE, IFIX): a série das estatísticas históricas da B3 (já
  de retorno total).
- S&P 500: `^SP500TR` (dividendos reinvestidos) × a PTAX de venda do mesmo dia.
- O índice sai do nome do fundo, só nos casos sem ambiguidade; variação de
  índice (BR+, pesos iguais, hedge, futuros, alavancado, renda) não é
  confundida com o índice amplo.
- IMA-B, IRF-M (ANBIMA), TEVA, ou nome sem índice conhecido: sem resposta
  (`index_not_open`), com o índice na evidência quando se sabe qual é.

Nos EUA é a diferença anual depois das taxas que o próprio fundo informa no
N-CEN (`RETURN_AFTR_FEES_AND_EXPENSES`, em %; o desvio
`STDV_AFTR_FEES_AND_EXPENSES` vai junto como erro de aderência).

### Carteira

- CDA: as linhas do fundo somadas por ativo (código de negociação; título
  público por código SELIC e vencimento; senão emissor e descrição). Caixa,
  valores a pagar e receber, futuros, termo, swap e opção ficam fora da cesta.
  Ação cedida em empréstimo conta como ativo e como emprestada. Peso = valor
  sobre o patrimônio da CDA.
- Fundo com posição confidencial no mês (`cda_fie_CONFID`): a carteira aberta
  está incompleta e as contas de concentração ficam em branco.
- **Alimentador**: mais de 50% em cotas de outro fundo (o ETF da B3 de índice
  de fora compra o ETF de lá). A carteira aberta tem 1 ou 2 posições, então nº
  de ativos, maior peso, 10 maiores e só títulos públicos ficam em branco
  (`feeder_fund`, com a fração em cotas como fato) e o fundo fica fora das
  medianas de concentração. Na taxa estimada, um aviso: a do fundo de fora não
  entra.
- **Emprestado**: a fração da carteira cedida em empréstimo vai na faixa "O
  que a regra garante" do ETF da B3 (`questionnaire.lending` em
  [api.md](api.md)), fora da nota; com posição confidencial ou carteira com
  mais de 150 dias, não aparece.
- N-PORT: as posições compradas (`payoffProfile` diferente de `Short`) somadas
  por ISIN, CUSIP ou nome; `pctVal` vem em %.

### Mediana dos ETFs da B3

Para cada medida (taxa estimada, diferença 12m, patrimônio, idade, nº de
ativos, maior peso, 10 maiores), a mediana dos fundos de índice (`FIIM`) em
funcionamento com patrimônio positivo no registro da CVM, com os mesmos
limites de idade do dado das regras (carteira confidencial fora das contas de
concentração, e o alimentador também). Recalculada no fim de toda volta em que alguma fonte trouxe
dado novo (`etf_medians`), e mostrada como fato em cada resposta da B3, com o
tamanho da amostra.

## Universo

Vale o dos ETFs listados na B3: **243** em 02/12/2026 (138 de renda variável,
78 de renda fixa, 27 de cripto; 244 em 03/12, com 79 de renda fixa), todos
`FIIM` em funcionamento no registro da CVM.

- 138 é só a lista de renda variável da B3;
- 219 é o número que a B3 divulga (desatualizado);
- 282 é a contagem de `FIIM` com classe no registro da CVM: inclui 30
  pré-operacionais e 1 em liquidação. Em funcionamento são 249, 6 a mais que
  os listados (recém-criados, ainda sem negociação).

A mediana usa os `FIIM` em funcionamento com patrimônio (até 6 fundos a mais
que os listados, menos de 3%); a calibração usa exatamente os listados.

## Calibração dos limiares

Uma vez, sobre os ETFs listados, com os mesmos leitores e a rede de verdade:

```text
cd backend
cargo run --example etf_calibration -- ../../fundos-pesquisa/calibracao.md
```

O exemplo escreve a distribuição (mínimo, quartis, mediana, máximo) de cada
medida, por tipo (todos, renda variável, renda fixa, cripto), e quantos ETFs
passam em cada limiar padrão (`domain::questionnaire::limits`). Regra
declarada: **a pergunta só informa se separa** — o padrão fica se passam entre
20% e 80% dos ETFs; fora disso, a proposta é o número redondo perto da
mediana. Nº de ativos e concentração só sobre renda variável, sem os
alimentadores e sem carteira confidencial. O arquivo fica fora do repositório.

Resultado de 03/12/2026 (244 ETFs; CDA de novembro, com os fundos que ainda
não a tinham pela de outubro):

- Ficam: patrimônio > 100 milhões (passam 43% de 236), idade ≥ 3 anos (34% de
  244), volume > R$ 1 milhão (44% de 207), ≥ 50 ativos (36% de 90), maior
  peso ≤ 20% (68% de 90), 10 maiores ≤ 50% (27% de 90).
- Passam de 80%: taxa ≤ 0,50% (84% de 109; mediana 0,30%) e distância ≤ 1
  p.p. (todos os 20; mediana +0,51%). Pela regra, a proposta seria 0,30% e
  "pelo menos 0,5 p.p. à frente".
- **Decisão do dono em 2026-12-03**: taxa padrão **0,30%** ao ano (o texto da
  N1 e `limits::FEE_MAX`); no alimentador a evidência avisa que a taxa do
  fundo de fora não está somada e aponta a X1 (custo em cascata). Distância
  **fica em 1 p.p.** atrás: a amostra é de 20 ETFs, puxada para cima pela
  receita de empréstimo, e exigir ficar à frente do índice não é critério de
  fundo de índice.
  Trocar é decisão do dono, junto com o texto padrão das perguntas.
- A rodada mostrou o SPXI11 com −85% num ano em que o S&P 500 subiu 15%:
  desdobramento sem ajuste no Yahoo. Daí a guarda `unadjusted_price` (salto de
  mais de 25% num pregão), que tirou 4 dos 24 da conta.

## Limites

- A taxa da B3 é estimativa: o fundo de fundos não soma a taxa do fundo de
  fora, e a custódia não entra.
- A diferença para o índice da B3 é pelo preço de fechamento (com ágio e
  deságio), não pela cota; índice sem série aberta fica sem resposta, e
  fechamento com salto de mais de 25% num pregão (`MAX_DAILY_MOVE`,
  desdobramento sem ajuste na fonte) também.
- O giro da carteira do ETF da B3 não tem dado aberto; o "só títulos públicos"
  dos EUA não é calculado (o leitor do N-PORT guarda só a concentração).
- O N-PORT é público 60 dias depois do trimestre: a carteira dos EUA tem de 2
  a 5 meses.
