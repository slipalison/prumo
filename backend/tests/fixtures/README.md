# Amostras gravadas das fontes de setor

Arquivos reais, baixados em **25/11/2026**, usados pelos testes dos clientes
(`src/sectors/` e `tests/sectors.rs`). Nenhum tem dado de carteira.

- `b3_classificacao_setorial.xlsx`: resposta inteira de
  `GET https://sistemaswebb3-listados.b3.com.br/listedCompaniesProxy/CompanyCall/GetDownloadIndustryClassification/eyJsYW5ndWFnZSI6InB0LWJyIn0=`
  (a planilha que o botão de download de "Classificação setorial" da B3 entrega;
  355 emissores).
- `cvm_inf_mensal_fii_2026.zip`: recorte de
  `https://dados.cvm.gov.br/dados/FII/DOC/INF_MENSAL/DADOS/inf_mensal_fii_2026.zip`.
  Ficaram só os dois CSV que o Prumo lê (`geral` e `ativo_passivo`), com o
  cabeçalho e a codificação ISO-8859-1 originais, onze fundos e os informes de
  setembro e outubro de 2026. As colunas de endereço, telefone, site e e-mail
  do administrador foram esvaziadas.

Para regravar, baixe de novo e ajuste os números esperados nos testes.

# Amostras da brapi (logos)

- `brapi_v2_quote_petr4.json`: resposta real de
  `GET https://brapi.dev/api/v2/stocks/quote?symbols=PETR4`, gravada em
  **26/11/2026**. PETR4 é um dos quatro tickers que a brapi atende sem token (o
  sandbox dela); com token, o formato é o mesmo. O campo que o Prumo lê é
  `results[].data.logourl`. Os testes trocam `https://icons.brapi.dev` pelo
  endereço do servidor falso.
- `logo_exemplo.svg`: logo **fictício** no formato dos que a brapi serve
  (`<svg width="56" height="56">` com um fundo e caminhos preenchidos). Os logos
  reais são marcas de terceiros e não entram no repositório; o saneador foi
  conferido à parte contra 24 logos reais (ações e FIIs), todos aceitos sem
  mudança.
- `logo_malicioso.svg`: SVG **fictício** com `onload`, `<script>` e
  `<foreignObject>` com `javascript:`. Nenhuma parte dele pode chegar à resposta.
- Sem token a brapi responde 401 com
  `{"error":true,"message":"Token de autenticação não fornecido","code":"MISSING_TOKEN"}`
  (medido em 26/11/2026).

# Amostras do IFIX (estatísticas históricas da B3)

Respostas reais de
`GET https://sistemaswebb3-listados.b3.com.br/indexStatisticsProxy/IndexCall/GetPortfolioDay/<base64>`,
com `{"index":"IFIX","language":"pt-br","year":"<ano>"}` em base64, gravadas
em **27/11/2026** às 14h de Brasília (sem login nem chave; é a tabela da página
"Estatísticas históricas" do IFIX). Dado público de índice, nenhum de carteira.

- `b3_ifix_2025.json`: o ano inteiro, 250 pregões.
- `b3_ifix_2026.json`: até 26/11/2026; o pregão de 27/11, ainda aberto, não
  aparece.
- `b3_ifix_2010.json`: o primeiro ano, só com a base de 1.000 pontos em
  30/12/2010.
- `b3_ifix_empty.json`: um ano antes do índice existir (1999).

# Amostras do SMLL, do IDIV e do IBrX 100 (estatísticas históricas da B3)

O mesmo endereço do IFIX, com `"index":"SMLL"`, `"IDIV"` e `"IBXX"` (o código
do IBrX 100 nessa tabela) e `"year":"2026"`, gravadas em **11/12/2026** de
manhã: o último dia é 10/12/2026. Dado público de índice, nenhum de carteira.

- `b3_smll_2026.json`, `b3_idiv_2026.json`, `b3_ibxx_2026.json`: 235 pregões
  cada, de 02/01 a 10/12/2026.

# Amostra do histórico inteiro de um símbolo dos EUA (Yahoo)

- `history/yahoo_msft_full.json`: recorte da resposta real de
  `GET https://query1.finance.yahoo.com/v8/finance/chart/MSFT?period1=0&period2=<hoje>&interval=1d&events=split,div`,
  gravada em **14/12/2026** (a busca sob demanda, `src/history/on_demand.rs`).
  A resposta inteira tinha 10.267 pregões desde 13/03/1986, 9 desdobramentos e
  92 proventos (~1 MB); ficaram os três primeiros pregões, os de 13 a
  21/02/2003 (o desdobro de 2 para 1 em 18/02/2003 e o primeiro dividendo, de
  US$ 0,08, em 19/02/2003), os 9 desdobramentos e os proventos até outubro de
  2003. O `meta` ficou só com os campos que o cliente lê e alguns de contexto.
  Dado público de mercado, nenhum de carteira.
