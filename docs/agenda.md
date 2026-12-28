# Agenda

A tela **Agenda** (`#/agenda`, área própria da navegação) junta, numa linha do tempo e num calendário
mensal, o que acontece com os ativos que a pessoa **tem na carteira**: data com
e pagamento dos proventos, o provento anunciado fora do padrão, o resultado
entregue à CVM, fato relevante, comunicado ao mercado, aviso aos acionistas e
cotistas, assembleia e os dias sem pregão da B3. Filtra por tipo de evento,
classe e ativo. **Informa, não recomenda**: nenhum evento diz o que fazer, e o
"fora do padrão" é uma conta contra o próprio histórico do ativo.

Nada sai por Telegram: a pessoa disse que não usa. Tudo está na tela.

Ao lado de Linha do tempo e Calendário, o seletor tem **Notícias**: as manchetes
dos ativos da B3 da carteira (só título, veículo, data, link e a miniatura da capa),
explicadas na [seção 8](#8-notícias).

Código: regra pura em `backend/src/domain/agenda.rs` e
`backend/src/domain/agenda/unusual.rs`; leitura dos arquivos e a tarefa em
`backend/src/agenda/` (`cvm.rs`, `fundos_net.rs`, `mod.rs`); banco em
`backend/src/store/agenda.rs` (migrações `0028_agenda.sql` e
`0094_movement_sources.sql`); rota em
`backend/src/http/agenda.rs`; tela em `frontend/src/features/agenda/`. Contrato
em [api.md](api.md#agenda).

## 1. Fontes

Conferidas em 27/11/2026, todas públicas, sem login, chave nem cadastro, pelo
`http_client()` do app (identificação genérica, nenhum dado da pessoa).

| O quê | Endereço | Tamanho | Atualização |
|---|---|---|---|
| Documentos eventuais das companhias (IPE) | `dados.cvm.gov.br/dados/CIA_ABERTA/DOC/IPE/DADOS/ipe_cia_aberta_<ANO>.zip` | ~2 MB compactado, ~20 MB aberto, ~50 mil linhas por ano | **semanal** (a CVM regera o ano corrente e o anterior aos domingos) |
| Entrega do ITR | `dados.cvm.gov.br/dados/CIA_ABERTA/DOC/ITR/DADOS/itr_cia_aberta_<ANO>.zip`, só a entrada `itr_cia_aberta_<ANO>.csv` | o arquivo tem ~30 MB; o índice é a **primeira** entrada do zip (~45 KB compactado), e o download para nela | semanal |
| Entrega da DFP | `.../DFP/DADOS/dfp_cia_aberta_<ANO>.zip`, só `dfp_cia_aberta_<ANO>.csv` | idem (~23 KB lidos de ~13 MB) | semanal |
| Documentos dos FIIs | `fnet.bmfbovespa.com.br/fnet/publico/pesquisarGerenciadorDocumentosDados?d=0&s=0&l=100&o[0][dataEntrega]=desc&cnpjFundo=<CNPJ>` (Fundos.NET, B3) | ~100 KB por fundo (os 100 documentos mais novos) | na hora em que o fundo entrega |
| Proventos | `b3_cash_announcements` (proventos automáticos) e `income_events` (Renda) | já no banco | de hora em hora |
| Dias sem pregão | `domain/tax/calendar.rs` | no código | anos cadastrados (hoje até 2027) |

**FII não tem IPE.** A CVM publica nos dados abertos de FII só os informes
mensal, trimestral e anual e as demonstrações (`dados.cvm.gov.br/dados/FII/DOC/`:
`DFIN`, `INF_ANUAL`, `INF_MENSAL`, `INF_TRIMESTRAL`). Fato relevante,
comunicado, aviso aos cotistas e assembleia de FII são entregues no
**Fundos.NET**, o sistema da B3 que a própria CVM indica para fundos; a página
de consulta é pública e responde em JSON. A Agenda consulta um fundo por vez,
pelo CNPJ do caminho único de ticker de FII → fundo (`Store::fund_cnpjs`: o
que a B3 lista para a sigla, ou o desempate entre os fundos que declaram o ISIN
no informe mensal; [`fundamentos.md`](fundamentos.md)). Nada contorna
bloqueio: se o Fundos.NET recusar, a falha fica registrada e o gravado continua.

### O IPE

CSV com `;`, ISO-8859-1, sem aspas como delimitador (o mesmo leitor dos
fundamentos). Colunas:
`CNPJ_Companhia;Nome_Companhia;Codigo_CVM;Data_Referencia;Categoria;Tipo;Especie;Assunto;Data_Entrega;Tipo_Apresentacao;Protocolo_Entrega;Versao;Link_Download`.

| `Categoria` | Na Agenda |
|---|---|
| Fato Relevante | `material_fact` |
| Comunicado ao Mercado (todos os tipos: outros comunicados, apresentações a analistas, aquisição de participação relevante, esclarecimentos à CVM/B3...) | `market_notice` |
| Aviso aos Acionistas | `shareholder_notice` |
| Assembleia (edital, ata, proposta) | `meeting` |
| Dados Econômico-Financeiros (press-release e demonstrações) | fora: a Agenda mostra o resultado pelo ITR e pela DFP. Vai para `corporate_results` ([O IPE de toda a bolsa](#o-ipe-de-toda-a-bolsa)) |
| o resto (ata de reunião da administração, valores mobiliários negociados, políticas, estatuto, relatório de proventos...) | fora |

- O documento é identificado pelo `numSequencia` do `Link_Download` (o
  `Protocolo_Entrega` vem vazio em parte das linhas, e o arquivo repete
  algumas linhas idênticas: contam uma vez).
- O link do original é o `Link_Download` (RAD da CVM). Só um link
  `https://www.rad.cvm.gov.br/…` com caracteres de URL é aceito; o `http://`
  do índice do ITR/DFP vira `https://`. Outro endereço não é guardado.
- Reapresentação é outro documento, com outro número: aparece como outra linha.

### O IPE de toda a bolsa

A Agenda, os alertas e as notícias continuam só com os ativos da pessoa. O que se
**guarda** é maior: os documentos de todas as companhias da tabela do mercado
(`Store::market_company_codes`, umas 400), do ano corrente e do anterior, para a
tela do movimento do dia mostrar o que saiu perto de um pregão, do papel e do
setor ([seção 9](#9-o-que-saiu-perto-de-um-pregão)). Quem filtra é a leitura:
`Store::agenda_documents` recebe os códigos das carteiras, e é o único leitor de
`corporate_documents` da Agenda (a tela e o MCP passam por ela; as notícias e os
alertas não leem essa tabela).

- **A entrega de resultado** (categoria "Dados Econômico-Financeiros", tipos
  press-release, demonstrações anuais completas, intermediárias e em padrões
  internacionais) entra numa tabela à parte, `corporate_results`: na outra, a
  Agenda mostraria o press-release como um segundo resultado.
- **Em fluxo.** O arquivo é lido linha a linha do `.zip` em disco e gravado em
  lotes de 500 documentos; o leitor espera o banco (um canal curto), então o
  arquivo aberto (~20 MB) nunca fica na memória. O que saiu do arquivo desde a
  última leitura é apagado no fim, pelo conjunto dos números lidos.
- **O índice do ITR e da DFP continua só das carteiras**: 352 das 358 companhias
  do universo que estão no arquivo de 2023 têm a entrega de resultado no próprio
  IPE, e ninguém mais lê o índice.
- **Versão do leitor** (`cvm_sources.reader_version`): o arquivo lido por um leitor
  mais velho é lido inteiro de novo uma vez, mesmo sem mudar na CVM. Depois,
  companhia que entra na tabela do mercado faz ler o arquivo só para ela.
- **Até que dia a CVM publicou** (`cvm_sources.covered_until`): a entrega mais nova
  do arquivo e, no máximo, a véspera do dia em que a CVM o gerou (`Last-Modified`):
  o dia da geração não tinha acabado. O arquivo é semanal: nenhuma tela pode dizer
  "não saiu nada hoje", e sim até quando a fonte vai.

Medido com os arquivos de verdade de 2023 e 2022 (os dois anos que uma rodada lê) e
as 434 companhias do universo, na compilação de desenvolvimento
(`backend/tests/agenda_measure.rs`):

| O quê | Medida |
|---|---|
| Linhas do arquivo de 2023 | 49.919 (20,2 MB abertos, 2,2 MB compactados) |
| Guardadas de 2023 | 18.648: 6.143 de assembleia, 6.096 comunicados, 2.808 de resultado, 2.037 fatos relevantes, 1.564 avisos |
| No banco, os dois anos | `corporate_documents`: 32.477 linhas, 13,2 MiB; `corporate_results`: 5.713 linhas, 2,0 MiB (com os índices) |
| Tempo dos dois arquivos, do download ao banco | 6,8 s |
| Memória | 3 a 5 MiB acima do que o processo usava; pico de 26 a 31 MiB no processo inteiro |
| A mesma edição no dia seguinte | dois `304`, 0,02 s, nada gravado |

### Fato, rotina e consequência

`domain::agenda::disclosure` diz o que cada documento é para quem olha um movimento
de preço, só com a categoria, o tipo, o assunto e a versão já guardados:

| O que é | Quando |
|---|---|
| Resultado (é fato) | entrega de resultado, versão 1, que não é a tradução para o inglês |
| Fato (é fato) | Fato Relevante, versão 1, cujo assunto não é rotina |
| Fato de rotina | Fato Relevante sobre recompra, juros sobre capital, dividendo, formador de mercado, calendário, plano de opções, debênture, notas promissórias, letras financeiras e certificados de recebíveis |
| Esclarecimento | Comunicado ao Mercado em que a companhia responde a um pedido da CVM ou da B3 |
| Outro | o resto: comunicado, aviso, assembleia, tradução e reapresentação |

**O esclarecimento é consequência do movimento, não causa.** Na pesquisa que deu
origem à regra, a entrega dele tem o pico no pregão **seguinte** ao movimento (2,6
vezes o normal), enquanto o resultado e o fato relevante saem na véspera e no dia.
A lista de termos é a que a pesquisa mediu: mudar um pede medir de novo. Em 2023,
nas companhias do universo: 2.035 resultados, 1.600 fatos, 292 fatos de rotina e
751 esclarecimentos. O fato relevante sem assunto (84 deles) conta como fato: sem
saber, não se diz que é rotina.

### A entrega do ITR e da DFP

O índice de cada `.zip` de ITR e DFP tem uma linha por documento entregue:
`CNPJ_CIA;DT_REFER;VERSAO;DENOM_CIA;CD_CVM;CATEG_DOC;ID_DOC;DT_RECEB;LINK_DOC`.
O evento "Resultado" é o `DT_RECEB` (o dia em que o ITR ou a DFP chegou à CVM),
na versão mais alta, com o `LINK_DOC`. É a fonte certa: o IPE também tem
"Demonstrações Financeiras Intermediárias", mas só de um terço das companhias.
O `.zip` vem inteiro para um arquivo temporário (`fundamentals::download`: o
zip escrito em fluxo, com *data descriptor*, não se lê em fluxo) e só o índice
é descompactado; a conferência diária é um GET condicional (304 sem corpo
quando nada mudou).

### O Fundos.NET

| `categoriaDocumento` (e `tipoDocumento`) | Na Agenda |
|---|---|
| Fato Relevante | `material_fact` |
| Comunicado ao Mercado | `market_notice` |
| Aviso aos Cotistas | `shareholder_notice` |
| Assembleia | `meeting` |
| Informes Periódicos › Demonstrações Financeiras ou Informe Trimestral Estruturado | `results` |
| Relatórios › Relatório Gerencial | `management_report` |
| Aviso aos Cotistas - Estruturado (rendimentos e amortizações), informe mensal e anual estruturado, regulamento... | fora (o provento vem da B3) |

Só o documento ativo (`situacaoDocumento = "A"`) entra; o substituído (`I`)
sai. O link é sempre `https://fnet.bmfbovespa.com.br/fnet/publico/exibirDocumento?id=<id>`,
montado do número, nunca copiado da resposta. Os 100 mais novos cobrem mais de
um ano de um FII ativo; o que o Fundos.NET deixou de listar dentro do período
que a resposta cobre (substituído ou retirado) sai do banco, e o mais velho
fica.

**O FII que ninguém tem, sob demanda.** A página de qualquer FII pede os documentos
dele quando alguém a abre (a leitura da [seção 9](#9-o-que-saiu-perto-de-um-pregão)).
Cabe nas regras da fonte: é uma consulta pública de ~100 KB, o host não publica
`robots.txt` (responde `404`), e o pedido segue o mesmo ritmo dos fundos das
carteiras: **no máximo um por fundo a cada 20 horas**, entre todas as réplicas
(`fund_document_fetches`), 6 h depois de uma falha, 0,8 s entre fundos, uma tarefa só.
A página nunca espera: ela põe o pedido numa fila da réplica (no máximo 20) e responde
com o que há. Os documentos entram em `corporate_documents`, onde a Agenda só enxerga
os fundos das carteiras.

## 2. Quando busca

Uma tarefa em segundo plano confere **de hora em hora** o que venceu, na mesma
chave dos fundamentos (`FUNDAMENTALS_ENABLED`):

- **Arquivos da CVM** (IPE, índice do ITR e da DFP do ano corrente e do
  anterior: seis arquivos). Cada um é conferido **uma vez por dia** com GET
  condicional (`ETag`/`Last-Modified`; a CVM responde 304 quando nada mudou),
  com o estado em `cvm_sources` (chaves `documents:<ano>`,
  `receipts_quarterly:<ano>`, `receipts_annual:<ano>`), a reserva por réplica
  (`claimed_until`) e a regra de quando ler (`fundamentals::due_with`) dos
  fundamentos. Companhia nova (na tabela do mercado, para o IPE; na carteira,
  para o ITR e a DFP), numa versão já lida, faz ler o arquivo de novo **só para
  ela**. Arquivo do ano que ainda não existe
  (janeiro) responde 404 e é conferido no dia seguinte.
- **Fundos.NET**: cada FII das carteiras uma vez por dia, reservado em
  `fund_document_fetches` (quem marca primeiro busca; a outra réplica pula),
  com 0,8 s entre fundos. Falha espera 6 h. O FII cuja página alguém abriu é
  buscado na hora, na mesma regra.
- **De quem.** O IPE é de todas as companhias da tabela do mercado; o índice do
  ITR e da DFP, das companhias das carteiras (pelo código CVM que a tarefa dos
  fundamentos acha na B3); os fundos, os FIIs das carteiras e os pedidos pela
  página. A Agenda mostra só os da pessoa.
- **Fonte fora do ar não quebra nada**: a falha fica registrada, o gravado
  continua, a próxima tentativa vem em 6 h. Arquivo sem as colunas esperadas é
  falha, não "nenhum documento".
- **Nenhuma conexão presa durante a rede**: toda gravação é uma transação curta
  com `pg_advisory_xact_lock`.
- Documento entregue há mais de 800 dias é apagado (a tela mostra até 400 dias
  de uma vez).

A leitura (`GET /agenda`) só lê o banco: nenhuma requisição espera fonte
externa.

## 3. Os eventos

| Tipo (`type`) | Dia | De onde |
|---|---|---|
| `income_record` (Data com) | a data com | provento da Renda; anúncio da B3 "a definir" |
| `income_payment` (Pagamento) | a data de pagamento | provento da Renda |
| `unusual_income` (Fora do padrão) | o dia do anúncio | anúncio da B3 (seção 4) |
| `results` (Resultado) | a entrega | ITR/DFP da companhia; demonstrações e informe trimestral do FII |
| `material_fact` (Fato relevante) | a entrega | IPE; Fundos.NET |
| `notice` (Comunicados e avisos) | a entrega | comunicado, aviso, assembleia, relatório gerencial |
| `maturity` (Vencimento) | o vencimento | título da carteira com posição: Treasury americano (`docs/treasuries.md`) ou Tesouro Direto |
| `market_closed` (Sem pregão) | o dia | calendário de pregões |

### Proventos

- **O que está na Renda.** Cada provento de `income_events` (lançado à mão,
  importado do extrato ou automático da B3) de um ativo que a pessoa tem
  cadastrado dá dois eventos: a data com e o pagamento, com o **líquido** que a
  Renda mostra (o JCP sem o IR retido, os 30% dos EUA...). Recebido ou a
  receber pela data de pagamento, como na Renda.
- **A data com** do automático é a do anúncio (está no `external_ref`); no
  lançado à mão, o pregão anterior à data ex (`previous_trading_day`, pelo
  calendário da B3). Sem data ex, só o pagamento aparece.
- **"A definir".** O anúncio da B3 ainda sem data de pagamento não vira
  provento automático (inventar a data poria o dinheiro no mês errado). Na
  Agenda ele aparece **só na data com**, com o líquido **estimado**: o valor por
  cota vezes as cotas do livro no fim da data com (`entitlement::quantity_on`),
  o JCP pela alíquota de hoje. Sem cota na data com, não aparece. Se a pessoa
  já lançou à mão o mesmo valor por cota (a 1%) com a mesma data com, não
  repete.
- Com os proventos automáticos **desligados**, a Agenda mostra o que está na
  Renda (o que a pessoa lançou ou importou) e os "a definir".

- **O cupom do Treasury americano** é provento da Renda (tipo `interest`,
  origem `us_treasury`, sem a retenção de 30%): aparece só no pagamento (o
  registro do Fed não tem data ex). O **vencimento** do título é um evento
  próprio, com o valor de face e o principal que volta, em dólar
  ([`treasuries.md`](treasuries.md#renda-e-agenda)).

### Documentos

O documento aparece em cada ativo da carteira da mesma companhia (ITSA3 e
ITSA4 recebem o mesmo fato relevante numa linha só) e leva ao original
("Abrir", em nova aba). O resultado diz qual: "ITR do trimestre até
30/09/2026", "DFP de 2025".

### Dias sem pregão

Os dias **de semana** sem pregão da B3 (`trading_closures` em
`domain/tax/calendar.rs`): feriados nacionais, Carnaval, Corpus Christi, 24/12 e
31/12, com o motivo. Fim de semana não entra (o calendário já mostra). O dia sem
pregão não é de nenhum ativo: só o filtro de tipo o tira. Depois do último ano
cadastrado (hoje 2027) a tela avisa que o mês ainda não tem os dias sem pregão.

## 4. Provento fora do padrão

O anúncio da B3 cujo valor por cota se afasta do que o ativo costuma pagar —
**aumento ou corte** — vira um evento na Agenda (no dia do anúncio, o
`approvedOn` da B3) e um selo na data com, no pagamento e em **Próximos
pagamentos** da Renda ("Corte de 25%", "Aumento de 519% · 3 parcelas"). Uma
data com é **um** item, por mais parcelas que pague.

### A conta

1. **O pagamento**: o que a empresa declarou numa data com, **por cota de
   hoje** (cada bonificação, desdobramento e grupamento posterior divide o
   valor, a mesma base da estimativa da Renda, `shares_after`), **bruto**, com
   as **parcelas somadas** (o dividendo pago em 2026, 2027 e 2028 é um
   pagamento de 3 × 0,4128). Separado **por tipo** — dividendo, JCP,
   rendimento de FII — e no total. Amortização (devolve capital) e o "outro"
   da B3 numa ação (a correção do valor entre a data com e o pagamento) não
   formam padrão: entram só no total.
2. **O histórico**: por tipo, os anúncios da B3 (só ela diz o tipo; cobre de 12
   a 18 meses e cresce com o tempo); no total, a B3 e, antes dela, o Yahoo (10
   anos em cache, já na base de hoje, sem o tipo).
3. **Três maneiras de estar fora do padrão**, nesta ordem:

| Base (`basis`) | Quando | Referência |
|---|---|---|
| `similar` — corte ou aumento de um pagamento regular | o tipo tem pelo menos **2 pagamentos parecidos** (de metade ao dobro do valor) nos 12 meses antes da data ex | a média deles |
| `regular` — corte do pagamento regular | sem parecido, o valor fica **abaixo de todos** do tipo e **ocupa o lugar do pagamento regular**: o tipo tem pelo menos 2 pagamentos nos 12 meses, intervalo típico (mediana) de até 200 dias, e o pagamento anterior ficou a pelo menos 60% desse intervalo | a mediana do tipo nos 12 meses |
| `largest` — aumento extraordinário | o **total** da data com passa de `limiar ×` o **maior** pagamento dos 12 meses (com pelo menos 2 pagamentos neles) | o maior |

4. **Os 5 anos confirmam**: com 2 anos ou mais de histórico, o total da data
   com tem de dar o mesmo veredito contra os pagamentos de até 5 anos (os
   parecidos, com pelo menos **3**; o lugar do regular; ou o maior, com pelo
   menos 3 pagamentos). Com menos de 2 anos, só os 12 meses valem, como na
   média do habitual da Renda.
5. **O limiar**:

| Classe | Limiar | Aumento a partir de | Corte a partir de |
|---|---|---|---|
| FII | 1,25 | +25% | −20% |
| Ação (e o resto) | 1,5 (o mesmo do "acima do habitual") | +50% | −33% |

Pagamento que não cai em nenhuma das três — sem parecido e fora do lugar do
regular, ou entre dois padrões — é **avulso** e não vira nada: nem corte, nem
aumento. A tela diz o valor, as parcelas e a referência pela base ("R$ 0,60 por
cota; habitual de R$ 0,80 nos 12 meses e R$ 0,79 em 5 anos"; "R$ 1,2384 por
cota em 3 parcelas; o maior pagamento dos 12 meses foi de R$ 0,20").

### Por que assim

- **Parecidos, não todos.** Muita empresa paga em duas cadências: um banco com
  JCP mensal de R$ 0,018 e complementos de R$ 0,35 duas vezes por ano. A média
  de todos os pagamentos de um ano (R$ 0,065) faria todo JCP mensal parecer um
  corte de 72%. Com "de metade ao dobro", o JCP mensal é comparado aos mensais
  e o complemento aos complementos.
- **Nunca contra um pagamento só.** A primeira versão (27/11/2026) comparava o
  valor sem parecido com o **pagamento mais próximo**, e o `payments: 1` da
  resposta era isso — não um histórico curto: o pagador anual tinha os 5 anos
  no histórico, mas nenhum pagamento entre metade e o dobro de um resíduo de
  0,0046. Na carteira real isso deu dois "cortes" falsos (0,0046 contra 1,1166
  e 0,0449 contra 0,7302): um resíduo pequeno contra um único pagamento grande
  não é corte. Agora a referência tem pelo menos 2 pagamentos nos 12 meses e 3
  em 5 anos, a comparação é dentro do mesmo tipo (o JCP residual não é medido
  contra o dividendo), e o corte sem parecido só vale no **lugar** do pagamento
  regular: o FII que paga 0,30 no lugar dos 0,80 do mês é corte; o resíduo que
  cai três meses depois do dividendo anual, ou vinte dias depois do semestral,
  é avulso.
- **O aumento extraordinário não precisa de parecido.** Uma antecipação é, por
  definição, sem parecido: ela é marcada quando passa do maior pagamento dos 12
  meses (e dos 5 anos) pelo limiar. O corte, ao contrário, só existe contra um
  padrão.
- **Pagador anual**: um pagamento por ano não forma padrão em 12 meses, e ele
  não é avaliado.
- **Os dois períodos.** Pedir os 12 meses **e** os 5 anos no mesmo sentido
  corta o falso alarme de quem volta ao normal: o FII que pagou R$ 1,00 durante
  um ano extraordinário e volta aos R$ 0,80 de sempre não é "corte".
- **Limiar por classe.** O FII distribui quase todo o resultado do semestre e
  o rendimento mês a mês varia pouco: nas páginas públicas da B3 e no Yahoo
  (27/11/2026), FIIs mensais variaram 5–6% de um mês ao outro, e um corte de
  20% já é notícia para quem vive da renda. Em ação, o provento por data com
  segue o lucro e o calendário da empresa: com limiar de 1,25, elétrica,
  petroleira e banco seriam marcados a cada trimestre; com 1,5, sobram os de
  fato fora da curva.
- **Calibragem** (páginas públicas da B3 de 7 emissores — bancos com JCP mensal,
  FIIs mensais, elétrica, petroleira, holding —, 27/11/2026): nenhum FII mensal
  sem mudança é marcado; o JCP mensal e os complementos do banco ficam quietos;
  os testes com números fictícios no formato da carteira real
  (`domain/agenda/unusual.rs` e `tests/agenda.rs`) mostram o corte de 25% e o
  de 62% do FII mensal, o aumento extraordinário em três parcelas, e o resíduo
  avulso sem marca.
- Ativo sem anúncio da B3 (ETF, BDR, EUA) não é avaliado: não há "anunciado"
  antes do pagamento. Anúncio sem nada antes dele no histórico também não.

## 5. A tela

- **Resposta do topo**: o que há no período, contado por tipo, com a soma
  líquida dos pagamentos ("Nos próximos 30 dias: 2 pagamentos (R$ 18,50), 2
  datas com e 1 resultado."). Segue os filtros.
- **Período**: a linha do tempo abre nos **próximos 30 dias**, numa consulta só
  (`from` = primeiro dia do mês de hoje, `to` = hoje + 30 dias: a rota já aceita
  qualquer período de até 400 dias). "Por mês" (e o calendário) consulta do
  primeiro ao último dia do mês escolhido (‹ ›, "Voltar para hoje"). O "hoje" é
  o que o servidor devolve.
- **Linha do tempo**: nos próximos 30 dias, hoje no topo (mesmo vazio), os dias
  que vêm em ordem e o que passou do mês num recolher fechado acima de hoje;
  por mês, o mês inteiro, com os dias que passaram mais apagados.
- **Calendário**: o mês de domingo a sábado; cada dia é um botão com os tipos
  em pontos coloridos (o nome dos tipos está no rótulo do botão) e a lista do
  dia ao lado. Dia sem pregão é listrado.
- **Filtros**: os tipos (com quantos há no período da resposta), a classe e
  o ativo (o ativo só oferece os da classe escolhida). "Limpar filtros" volta
  tudo.
- **Ocultar valores**: todo R$ (líquido do provento, valor por cota, habitual
  e a soma da resposta do topo) passa por `useMoney()`, inclusive o texto só de
  leitor de tela.
- O ⓘ diz quando cada fonte foi conferida.

## 6. Limites

- **Fato relevante de companhia chega com até uma semana de atraso**: é o que
  os dados abertos da CVM dão (atualização semanal). O RAD da CVM tem consulta
  em tempo real, mas não como dado aberto; a Agenda usa só o que a CVM publica
  como aberto. FII é em tempo real (Fundos.NET).
- **A data de divulgação futura não existe como dado aberto.** As companhias
  entregam o "Calendário de Eventos Corporativos" no IPE, mas em PDF livre: a
  Agenda mostra o resultado quando ele é entregue, não a data prevista.
- **Proventos futuros** só aparecem quando a empresa anuncia (a B3 publica no
  anúncio). Não há projeção de provento na Agenda.
- **Fundos.NET** é uma página pública da B3, sem documentação formal: mudança
  de formato vira falha registrada (e o gravado fica), não dado errado.
- O "fora do padrão" com menos de 2 anos de histórico usa só os 12 meses, e o
  pagador anual não é avaliado (um pagamento por ano não forma padrão).

## 7. Banco (migrações 0028 e 0094)

| Tabela | O quê |
|---|---|
| `corporate_documents` | documento entregue (`cvm_ipe` por código CVM, `fundos_net` por CNPJ): categoria, título, assunto, data de referência, entrega, versão, link |
| `corporate_results` | a entrega de resultado das companhias (IPE), fora da Agenda |
| `cvm_filing_receipts` | entrega de cada ITR e DFP das companhias da carteira (versão mais alta) |
| `fund_document_fetches` | a vez de cada réplica buscar um fundo e a última falha |
| `cvm_sources` (já existia) | o estado de cada arquivo da CVM, com as chaves da Agenda; `covered_until`, até que dia o IPE vai |

Tudo é referência compartilhada entre as carteiras (como os fundamentos): o
que filtra pela pessoa é a leitura, pelos ativos dela.

## 8. Notícias

As manchetes em três listas (`GET /news?list=…`): as dos ativos da B3 da carteira, as
dos papéis que a pessoa segue e não tem, e as do mercado em geral, cada uma com a capa
quando há. Aparecem na página **Agenda › Notícias** e no Início, e as de um papel só, numa
seção **Notícias** da folha do ativo (`NewsSection`, que recebe só o `symbol`, nunca um
ativo da carteira: a página de ativo de mercado a monta igual).

São duas fontes. O **Google Notícias** dá a cobertura por papel. Os **portais** lidos
direto dão o mercado em geral, o link direto e a capa.

| O quê | Onde |
|---|---|
| Ligar a manchete ao papel | `backend/src/domain/news.rs` |
| A lista dos portais | `backend/src/domain/news_portals.rs` |
| O que é do mercado, e o que é a mesma história | `backend/src/domain/news_market.rs` |
| Reduzir a capa, com os limites | `backend/src/domain/news_cover.rs` |
| Endereço proibido e `robots.txt` | `backend/src/domain/public_address.rs`, `backend/src/domain/robots.rs` |
| A tarefa do Google | `backend/src/news/` (`mod.rs`, `google.rs`) |
| A tarefa dos portais | `backend/src/news/portals/` (`mod.rs`, `feed.rs`, `page.rs`, `web.rs`) |
| O banco | `backend/src/store/news.rs`, `backend/src/store/news_portals.rs` (migrações `0042_news.sql` e `0095_news_portals.sql`) |
| As rotas | `backend/src/http/news.rs` (e submódulos) |
| A tela | `frontend/src/features/news/` |

Contrato em [api.md](api.md#notícias-e-número-mágico).

**Várias carteiras.** Sem `symbol`, `/news` lê os papéis da B3 da carteira
do prefixo (sem prefixo, a carteira 1; em "Todas", a união das carteiras); os seguidos
são os que não estão nela, e o mercado é o mesmo em qualquer alcance. O
número mágico (`/fii/magic-number`) conta as cotas dela (em "Todas", a soma).
A Agenda e os proventos fora do padrão de uma carteira são os dos ativos e
proventos dela; os de "Todas", os de todas.

### O que se guarda (e o que não)

**Só título, veículo, data de publicação, link e a miniatura da capa.** O texto da
matéria nunca é guardado (direito autoral). No feed, o trecho em HTML serve só para
achar o endereço da imagem. Da página da matéria lê-se só o começo, até fechar o
`<head>`, atrás do `og:image`. O título é dado de fora: entra como texto, sem HTML. O link
só é aceito com `https://` e abre em outra aba com `rel="noopener noreferrer"`.

| Tabela | O quê | Fica |
|---|---|---|
| `news_items` | a manchete do Google, por papel, e a matéria do portal que é a mesma | 45 dias |
| `news_articles` | a matéria do portal: título, endereço, data, se é do mercado, a história de que faz parte e em que pé está a capa | 45 dias |
| `news_article_symbols` | os papéis que o título cita | com a matéria |
| `news_covers` | a capa em duas medidas e o endereço de onde veio | [30 ou 5 dias](#capas) |
| `news_sources` | a vez de cada réplica, a versão do feed e a última falha | sempre |

A visão `news_lines` junta os dois lados, e é dela que as rotas leem: a manchete do
Google que tem a matéria do portal some, e fica a do portal, com o link direto.

### O Google Notícias

O avaliado em 30/11/2026:

| Fonte | Resultado |
|---|---|
| **Feed RSS de busca do Google Notícias** (`news.google.com/rss/search?q="TICKER" when:30d&hl=pt-BR&gl=BR&ceid=BR:pt-419`) | Escolhida: 200, uns 100 itens e uns 100 KB por busca, sem chave nem cadastro, com `title` ("Manchete - Veículo"), `link`, `guid`, `pubDate` e `source`. Cobre qualquer ticker. O `copyright` do feed o restringe a "leitor de feed pessoal, uso não comercial": é o caso do Prumo (uso pessoal, autohospedado), mas quem integra deve decidir se o mantém (ver os limites). |
| Feeds gerais dos portais (InfoMoney, Money Times, Seu Dinheiro, Investing.com Brasil, E-Investidor, Exame Invest) | Funcionam, mas trazem só as 10 mais novas de cada portal (assunto geral, quase nada de FII pequeno): cobertura fraca por ticker. |
| Busca por termo dos portais (`/?s=TICKER&feed=rss2`) | O InfoMoney responde, mas o `robots.txt` do Money Times proíbe `/?s=` e o do Funds Explorer proíbe `/feed`. Não usada. |

- **Host novo para o `egress`:** `news.google.com` (só `GET /rss/search`).
- **O que vai para o serviço externo:** só o **ticker** de cada ativo da B3 de
  alguma carteira, de cada papel que alguém segue, ou de um papel cuja página alguém
  abriu (uma busca por ticker, `"PETR4" when:30d`), sem dizer de quem é,
  quantas cotas nem nenhum outro dado da pessoa. O cliente é o `http_client()` do
  app (identificação genérica, sem cookie nem cabeçalho de autorização).
- **Frequência:** a tarefa confere a cada 30 minutos o que venceu; **cada ticker é
  buscado no máximo a cada 6 horas**, com 2 s entre buscas e no máximo 30 por
  rodada, os da carteira de alguém na frente e depois os seguidos. Com 80 papéis, a
  volta inteira leva três rodadas, uma hora e meia. Duas réplicas não repetem a busca
  (`news_fetches`, reserva de 5 minutos e `pg_advisory_xact_lock` na gravação). A falha
  espera 3 horas antes de tentar o mesmo ticker. **Se a fonte pedir espera (`429` ou `503`), a rodada para e a tarefa
  fica quieta por 3 horas.** Falha nunca derruba nada: o gravado continua e a tela
  mostra o que há. Só roda com `QUOTES_ENABLED` (as fontes externas ligadas).
- **Sob demanda.** O papel que ninguém tem é buscado quando alguém abre as notícias
  perto de um pregão na página dele ([seção 9](#9-o-que-saiu-perto-de-um-pregão)), com
  os papéis do setor. O pedido entra numa fila da réplica (no máximo 40), acorda a
  tarefa e passa na frente da rodada, com as mesmas regras: um pedido por ticker a cada
  6 h entre as réplicas, 2 s entre buscas, nada enquanto a fonte pede espera.
- **Guarda:** 45 dias (a tela mostra 30 por padrão, até 90).
- **Não serve de capa:** o feed não traz imagem nem o endereço da matéria.

### Portais

Conferidos em 28/12/2026: o feed responde ao cliente do app, e o `robots.txt` deixa
buscar o feed e a matéria.

| Portal | O que se lê | A capa vem | Matérias do mercado | Tentadas | Com capa |
|---|---|---|---|---|---|
| Acionista | `acionista.com.br/feed/` | do feed ou da página | 10 | 10 | 3 |
| Agência Brasil | `agenciabrasil.ebc.com.br/rss/economia/feed.xml` | do feed | 9 | 2 | 2 |
| Ativo Virtual | `www.ativovirtual.com.br/avnews/api/v1/sitemap-news` | da página | 49 | 49 | 49 |
| BP Money | `bpmoney.com.br/feed/` | do feed ou da página | 4 | 2 | 1 |
| Brazil Journal | `braziljournal.com/feed` | da página | 12 | 0 | 0 |
| CNN Brasil | `admin.cnnbrasil.com.br/sitemap-news.xml` | do feed | 29 | 27 | 27 |
| Exame | `exame.com/invest/feed/` e `exame.com/feed/` | do feed | 20 | 11 | 11 |
| Guia do Investidor | `guiadoinvestidor.com.br/feed/` | do feed | 17 | 14 | 14 |
| InfoMoney | `www.infomoney.com.br/news-sitemap.xml` | da página | 42 | 40 | 36 |
| Investidor10 | `investidor10.com.br/sitemap-news.xml` | da página | 9 | 9 | 9 |
| InvestNews | `investnews.com.br/sitemap-news.xml` | do feed | 11 | 9 | 9 |
| Money Times | `www.moneytimes.com.br/feed/` | da página | 8 | 7 | 7 |
| NeoFeed | `neofeed.com.br/feed/` | da página | 1 | 1 | 1 |
| O Petróleo | `opetroleo.com.br/feed/` | da página | 2 | 2 | 2 |
| Seu Dinheiro | `www.seudinheiro.com/news-sitemap.xml` | da página | 6 | 6 | 6 |
| Suno | `www.suno.com.br/noticias/news-sitemap.xml` | do feed | 10 | 10 | 10 |
| TradeMap | `trademap.com.br/noticias/feed.xml` | do feed | 28 | 4 | 4 |
| Valor Econômico | `pox.globo.com/rss/valor/` | da página | 49 | 46 | 45 |
| Valor Investe | `pox.globo.com/rss/valorinveste/` | da página | 54 | 4 | 3 |
| Visno Invest | `visnoinvest.com.br/rss-news.xml` | só do feed (a página recusa robô) | 50 | 9 | 9 |

Os números são de uma leitura só, às 10h27 de uma segunda entre o Natal e o ano-novo
(`backend/tests/news_portals_measure.rs`, fora da suíte: roda a tarefa inteira contra os
portais de verdade). Do mercado, só se tenta a capa da matéria com menos de três dias, e
de uma por história: por isso alguns portais têm muita matéria e pouca tentativa. Das histórias do
mercado dos três últimos dias, **246 de 257 (96%) tinham capa**; das matérias de 40 papéis
muito negociados, **26 de 26**.

**Ficaram de fora:** o SpaceMoney, porque a seção de economia dele traz mais de cem
matérias de outro assunto por dia e ele não aparece entre os veículos dos papéis; o feed
`/noticias/feed/` do Suno, que manda a mesma imagem para tudo e a data com três horas a
menos (o mapa do site está certo); e as miniaturas do Bing, que o `robots.txt` dele proíbe.

- **Frequência:** a tarefa roda a cada 10 minutos, e cada feed é lido no máximo a cada
  30. O pedido leva a versão que já se tem (`If-None-Match`, `If-Modified-Since`): sem
  novidade, a resposta vem vazia. A falha de um portal não toca nos outros nem no gravado.
- **Educação:** um pedido por vez, 2 s entre dois do mesmo servidor (ou o `Crawl-delay`
  dele, até 60 s), e o `robots.txt` de cada servidor lido antes, inclusive o de imagens, e
  guardado por 24 horas (RFC 9309: sem o arquivo, liberado; com erro, nada é pedido ali por
  uma hora). Quem responde `429` ou `503` fica 3 horas sem pedido.
- **O que sai do app:** nada da pessoa. São endereços públicos, e o Prumo se apresenta só
  pelo nome do programa e a versão, sem cookie.
- **Endereço de fora é suspeito.** O da matéria, o da imagem e o de cada
  redirecionamento (no máximo 3) só passam com `https`, na porta 443, com nome, sem
  usuário e senha. O nome é resolvido pelo app, e só vale o IP da internet: nunca privado,
  de loopback, link-local nem reservado, nem escrito dentro de um IPv6. A página de matéria
  só é buscada no domínio do próprio portal. Nada passa por proxy do ambiente.
- **Tetos:** feed de 3 MiB e mil itens; começo de página de 256 KiB; imagem de 4 MiB.

**A mesma matéria dos dois lados.** A manchete do Google casa com a do portal pelo
veículo (o nome sem acento, caixa nem o fim do domínio, com os apelidos da lista) e pelo
título normalizado, publicadas com no máximo três dias de diferença. Casou: a lista mostra
uma só, com o link do portal e a capa.

**A mesma matéria com dois códigos.** O Google às vezes manda a mesma matéria duas vezes,
cada uma com o seu código. Pela mesma medida (veículo, título e três dias), só a primeira
fica gravada em cada papel.

### A regra do mercado

Os portais publicam também política, esporte, carro e loteria. `is_market` decide pelo
endereço, pelas categorias e pelo título, nesta ordem:

1. código de papel no título: é do mercado;
2. seção ou assunto barrado (loteria, esporte, concurso, turismo, conteúdo pago), ou
   título que todo dia é igual ("Destaques do dia", "EUA - PIB"): não é;
3. termo de mercado no título (juros, dólar, Ibovespa, inflação, dividendos…): é;
4. seção de política, mundo ou contas de casa: não é;
5. seção de mercado, economia ou empresas: é; sem pista, vale do que o portal trata.

**Quanto ela erra.** A regra foi feita e ajustada com as manchetes da manhã de 28/12/2026
e medida depois, à mão, nas 157 que saíram em seguida e que ela nunca tinha visto. Entraram
86, e 5 não são do mercado (6%); ficaram fora 71, e 7 eram (10%). Outras 4 que entraram e 4
que ficaram dão para julgar dos dois jeitos. Exemplos:

| | Certo | Errado |
|---|---|---|
| Entrou | "Juros futuros têm leve alta com cautela externa", "Preço do minério de ferro tem pouca variação na China" | "Guincho na rodovia: como informar o km certo e pedir ajuda" (o portal pôs em economia), "Google reforça salvaguardas do Gemini" (em negócios) |
| Ficou fora | "Até quando vai a trégua do calor", "Passagens no Free Flow sobem 232%" (é conteúdo pago) | "Escala 5x2 é aprovada por 71%, mas cresce preocupação para empresas", "Brasil realiza seus primeiros leilões de armazenamento em baterias" (em ESG) |

Dois dos cinco erros de entrada viraram regra depois da medida: concurso, e a seção
"global" de negócios. O dia era de notícia de guerra, que põe muita matéria na fronteira.

**A mesma história em cinco portais ocupa uma linha.** `Gist` compara as palavras que
dizem do que o título trata. Dois títulos quase iguais, publicados com menos de 20 horas
de diferença, são a mesma história; se cada um cita um papel diferente, nunca são
("aprova JCP de R$ 0,26 por ação" sai igual para dez empresas). A lista mostra a primeira
matéria que tem capa, ou a primeira de todas. As listas por papel não juntam nada: ali, a
pessoa quer ver tudo o que saiu. Na
leitura de 28/12/2026, 27 histórias juntaram mais de uma matéria; em 3 delas eram duas
notícias da mesma empresa ou do mesmo pregão, e não uma.

### Capas

Só a matéria que vai aparecer ganha capa: a que cita um papel que alguém tem ou segue, de
até 30 dias (o papel parado mostra matéria antiga), e a primeira de cada história do
mercado, de até três dias. As duas filas se alternam, cada uma da mais nova à mais velha:
na primeira leitura elas são longas, e nenhuma lista fica sem foto à espera da outra. O
endereço vem do
feed; quando o feed não traz, traz pequena ou traz uma que não abre, vem do `og:image` da
página. A mesma foto usada em duas matérias é buscada uma vez. São no máximo 40 capas e 5
minutos por rodada; a que falha é tentada de novo depois de duas horas, três vezes no
total. A imagem padrão do portal (o logotipo que ele põe na matéria sem foto) não conta
como capa.

**Os bytes de fora nunca saem.** A foto é decodificada, reduzida e escrita de novo em JPEG
(qualidade 75), em 640 px e em 240 px, na mesma decodificação. Metadado, perfil de cor e
qualquer coisa escondida no arquivo ficam para trás. Só entram JPEG, PNG e WebP, e a
[rota](api.md#get-apiv1newscoversidsizethumb) serve do domínio do Prumo, com os
cabeçalhos dos [logos](icones.md).

**Memória.** O pod tem 192 MiB e chega a usar 125. A foto é medida pelo cabeçalho, antes
de reservar memória: passa a que precisa de até 32 MiB para abrir, com lado de até 8.000
px, e uma por vez. A conta do JPEG é do Prumo, porque o decodificador dele não respeita o
teto da crate `image`. A imagem inteira é liberada antes do acabamento.

Medido no Linux com 87 fotos de verdade dos portais: 80 viraram capa, em 31 ms cada uma na
mediana e 114 ms no máximo; pico de 28 MiB a mais, e de 36 MiB na maior foto aceita. A
glibc ficava com 30 a 40 MiB depois da rodada, sem uso: com `MALLOC_MMAP_THRESHOLD_` fixo
no `Dockerfile`, cada bloco grande volta ao sistema, e sobram 2 MiB.

**Quanto tempo ficam, e a conta.** A capa ocupa em média 42,4 KB em 640 px e
8,5 KB em 240 px, e 57 KB no banco, com o que o Postgres põe em volta. Às 10h27 de 28/12/2026
já havia 144 fotos do dia, umas 25 por hora: um dia útil cheio deve chegar a 400, e um de fim
de semana ficou entre 35 e 56. São 17 MB por dia na média da semana, e guardar tudo pelos 45
dias da manchete daria 770 MB, num banco que hoje tem 1,1 GB. Quase tudo isso é do mercado
em geral, que é lido no dia. Por isso são dois prazos:

| A capa de | Fica | Ocupa, por essa conta |
|---|---|---|
| matéria do mercado em geral | 5 dias | 2.000 capas, 110 MB |
| matéria que cita um papel que alguém tem ou segue | 30 dias, a janela das telas | umas 60 por dia útil com 80 papéis: 1.400 capas, 80 MB |

O papel pouco comentado mostra matéria de semanas atrás, e é nele que a capa velha ainda
aparece. Com as manchetes (uns 20 MB), são até 210 MB. Depois do prazo, a matéria fica sem a
capa até sair.

### Ligar a manchete ao ativo

Conservador (`domain::news::mentions`): a manchete só é do ativo quando o **título**
cita o ticker como palavra inteira (sem importar a caixa: `PETR4`, `(petr4)`) ou o
**nome** do ativo como frase inteira (sem acento nem caixa), e o nome só vale com 6
letras ou mais depois de tirar a sigla da classe (`ON`, `PN`, `UNT`, `FII`...) e o
"S.A.": "Vale" e "Cosan" ficam de fora (palavra comum demais), o ticker já os cobre. Nome
de pregão que é palavra comum (`COMMON_WORDS`: "BRASIL", "MUNDIAL", "AMERICANAS") também não
liga; vale o nome que a imprensa usa ("Banco do Brasil"), quando há um. Numa leitura de
911 manchetes de 28/12/2026, "Brasil" ligava 58 ao BBAS3 que não citavam o banco. Outro ticker
da mesma empresa (`PETR3` para quem tem `PETR4`) não liga. A busca da fonte também
devolve matéria que só cita o ticker no corpo: essa **não** é guardada. Na dúvida,
não liga.

### A tela

- **Agenda › Notícias** (`#/agenda/noticias`) tem três listas, no seletor do alto:
  **Minhas posições**, **Títulos que sigo** (os seguidos que a pessoa não tem) e
  **Mercado em geral**. A escolha tem endereço (`?lista=posicoes`, `?lista=seguidos`,
  `?lista=mercado`; é para onde o "Ver todas" do Início leva) e fica lembrada no
  aparelho (`useNewsListChoice`). Cada lista monta de novo: a conclusão do título é
  sempre da lista que está na tela.
- O título do painel é a conclusão ("5 notícias dos seus ativos nos últimos 30 dias;
  KNRI11 aparece mais (3)": o destaque é neutro e some no empate). Embaixo, as
  manchetes em **cartões compactos, todos do mesmo tamanho** (aqui a pessoa procura, e
  tamanhos iguais varrem melhor), em duas colunas quando o painel é largo; "Ordenar
  por" e o filtro por ativo. O filtro não existe no mercado, e a API não aceita `list`
  com `symbol`: com um ativo escolhido, vai só o `symbol`.
- **Início**: as três listas abertas ao mesmo tempo, com uma matéria em destaque e
  três compactas em cada uma. O destaque é a mais nova **com capa** entre as das
  últimas 24 horas; sem nenhuma, a mais nova (`pickFront`, em
  `features/home/frontNews.ts`). As compactas vão da mais nova para a mais velha, sem
  ele. Uma atualização em segundo plano só o troca quando ele sai da lista
  (`useSteadyFront`). A tela pede 12 por lista para ter o que escolher. A matéria que
  apareceu numa lista não volta na seguinte.
- **Folha e página do ativo**: a seção mostra as 6 mais novas do ticker, no mesmo
  cartão compacto e sem etiqueta de papel (a página já é dele). Falha na fonte nunca
  vira erro da folha.
- **O cartão** (`NewsCard`): capa em 16:9, título inteiro (sem reticências: cortar
  manchete muda o sentido dela), veículo e há quanto tempo saiu ("há 2 h", "ontem",
  "há 3 dias" e, depois de uma semana, "18/12"; a data completa está no `<time>`).
  O título é o link, com a área esticada sobre o cartão; cada papel citado é um link
  irmão para a página dele, ou texto quando o Prumo não tem página para ele.
- **A capa** (`NewsCover`): por baixo está sempre a **capa do Prumo**, o fio de prumo
  com o logo de quem é citado (até três no destaque, um na compacta) sobre a tinta da
  classe do primeiro papel, ou o monograma do veículo sobre o neutro. A foto entra por
  cima quando carrega, e vem do Prumo, nunca do portal, para o navegador não contar
  ao portal o que a pessoa lê. Sem foto, com a foto a caminho ou com a foto que falha, o que
  se vê é um desenho com assunto, nunca uma imagem quebrada nem um retângulo vazio.
  Na folha e na página do ativo a capa sem foto usa o monograma do veículo: seis vezes
  o mesmo logo não diria nada. Toda ela é enfeite (`aria-hidden`, `alt=""`).
- **Sem fonte**: os papéis de fora da B3 aparecem pelo nome no fim da lista. Enquanto
  a primeira busca não acaba (`updated: null`), a tela diz que as notícias estão a
  caminho, e não que não há.
- Não há valor em reais nas notícias: a manchete é texto da fonte, não dado da pessoa.

### Limites

- **A capa não é de toda matéria.** A que só veio pelo Google fica sem, e a publicada
  antes de o portal entrar na lista também.
- A regra do mercado erra, para os dois lados: a taxa está [acima](#a-regra-do-mercado).
- Papel de fora da B3 não tem fonte de notícia: a resposta diz quais são (`uncovered`).
- Portal que muda o endereço do feed para de trazer matéria sem derrubar nada: a falha
  fica em `news_sources` e no log.
- O `robots.txt` do Google Notícias proíbe `/rss/search` a robôs em geral. O Prumo o usa
  desde a primeira versão como leitor pessoal de feed; é mais um motivo para a fonte ser
  trocável (abaixo).
- A busca do Google não é completa: ela dá o que a fonte lista (até ~100 itens) e a
  ligação conservadora descarta o resto. Ativo pouco comentado fica sem notícia.
- Sem a matéria do portal, o `link` é o do Google, que leva a ela; se o Google mudar o
  formato, a falha fica registrada e o gravado continua.
- **Se a restrição de "uso pessoal" do Google for um problema** (o repositório é
  público e outras pessoas podem hospedar o Prumo), a fonte é a única peça
  trocável: `NewsFeed` (`backend/src/news/mod.rs`) tem uma implementação só,
  `GoogleNews`, e o resto não depende dela.

## 9. O que saiu perto de um pregão

`GET /market/assets/{symbol}/movement/news` (`backend/src/http/movement_news.rs`;
contrato em [api.md](api.md)) junta, para a tela do movimento do dia, as manchetes e os
comunicados do papel ou do setor dele perto de um pregão. São **duas listas que não se
misturam**: a manchete é o que um veículo escreveu; o comunicado é o que a empresa
entregou. Só a data liga as duas ao pregão, e nada aqui diz por que o preço se mexeu.

- **A janela** (`domain::around_session`): da véspera a três pregões depois, pelo
  calendário da B3 que o app já usa. O que sai em dia sem pregão conta no seguinte: o
  fato do sábado é da segunda, e entra na janela de terça como véspera. A outra janela é
  a dos últimos 30 dias, até hoje.
- **O setor nas manchetes**: os até **5 papéis mais negociados** do mesmo setor e do
  mesmo tipo (ação ou FII), um por empresa, sem a própria. São cinco pedidos à fonte,
  cada um no ritmo do papel dele. Se um falha, a resposta diz de quais é a lista.
- **O setor nos comunicados**: todas as companhias dele (já estão no banco), só fato
  relevante e resultado. Nos FIIs, os mesmos até 5, um pedido por fundo.
- **A rota só lê o banco.** O que venceu é pedido às tarefas, e a resposta volta com
  `searching` e o que já havia. Fonte desligada, em espera ou que acabou de falhar é
  `failed`, nunca `searching`: a tela não fica esperando o que não vem.
- **Lista vazia não é "nada saiu"**: `published_through` diz até que dia a CVM publicou
  (ou, no Fundos.NET, a véspera da última busca), e `kept_since`, desde quando há
  manchetes.
