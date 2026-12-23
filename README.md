# Prumo

**Mantém a carteira no eixo.** Você diz quanto vai aportar; o Prumo diz o que
comprar para a carteira ficar o mais perto possível das suas metas.

- **Metas por classe** — Ações Nacionais, FIIs, Ações Internacionais, REITs,
  Cripto, Renda Fixa e Renda Fixa Internacional, somando 100%.
- **Nota por checklist** — cada ativo responde sim/não a critérios que você
  edita; cada sim soma 1, cada não tira 1, e a nota pode ficar negativa. No
  aporte, o ativo pesa nota + 1 dentro da classe (nota 0 ainda recebe); nota
  negativa fica fora.
- **O aporte** — proporcional ao que falta em cada classe, nunca além da meta,
  em cotas inteiras, com o troco reaproveitado. O que não tem destino aparece
  com o motivo. Detalhes em [`docs/alocacao.md`](docs/alocacao.md).
- **A lista do que você quer ter** — ativo cadastrado com quantidade 0 já
  entra na divisão pela nota: é assim que uma classe vazia passa a receber.
- **Teto de preço e limite por ativo** — guarda-corpos opcionais seus: acima
  do teto, o ativo fica fora do aporte; com o limite, nenhum ativo passa de X%
  da carteira, e o excedente vai para os outros da classe. Preço médio não entra
  na conta: o Prumo não compra mais só porque caiu. O teto é escolha sua, na
  Análise ou na folha do ativo: nenhum, um valor próprio ou um método — Bazin,
  Graham ou o menor dos dois nas ações; VP, Rendimento ou o menor dos dois nos
  FIIs —, que acompanha o balanço, os proventos e as taxas sozinho; se o método
  ficar sem valor, o ativo fica fora do aporte com o motivo. Sem teto, o aporte
  segue pelo preço de hoje e o ativo que recebe dinheiro traz uma nota com as
  referências públicas e se o preço está acima ou abaixo de cada uma, só para
  informar.
- **Negociado na B3** — um ETF de bitcoin conta em Cripto, um BDR ou ETF de
  S&P 500 em Ações Internacionais, cotados na B3 em cota inteira.
- **Atual × ideal por ativo** — a Carteira mostra, em cada ativo, quanto ele é
  da classe hoje e quanto deveria ser (a fatia que o motor usa), com um selo
  "abaixo do ideal" e a contagem no topo.
- **Ocultar valores** — o olho na navegação mascara R$, quantidades e totais em
  todas as telas, inclusive para o leitor de tela; a escolha fica salva no
  navegador.
- **Tesouro Direto** — cadastre o título pelo nome ("Tesouro IPCA+ 2035") e a
  quantidade, com fração (0,35). O preço de resgate vem sozinho da tabela
  pública do Tesouro Transparente, uma vez por dia; o aporte compra em
  centésimos de título. CDB e LCI seguem por valor. Detalhes em
  [`docs/tesouro.md`](docs/tesouro.md).
- **Importar da B3** — suba as planilhas da Área do Investidor (Negociação,
  Movimentação, Proventos), confira o que é novo, o que já está na carteira e o
  que conflita, ajuste a classe e o saldo inicial de antes de 2019 e importe:
  compras, vendas, desdobros, bonificações, Tesouro e proventos entram de uma
  vez, e importar de novo não duplica. Ver
  [`docs/importacao-b3.md`](docs/importacao-b3.md).
- **Livro de lançamentos** — compra, venda, desdobramento, grupamento,
  bonificação, amortização, resgate, saldo inicial e ajuste, com data. A
  quantidade é a soma do livro; dele saem o preço médio (regra da Receita,
  com taxas), o lucro realizado e a rentabilidade de cada ativo, em reais
  mesmo no que é cotado em dólar. O "Já comprei" grava as compras sozinho.
- **Renda** — dividendos, JCP e rendimentos de FII que você recebeu ou vai
  receber, mês a mês, contra uma meta de renda mensal. O aporte mostra quanto de
  renda estimada ele soma. A renda "da carteira de hoje" é **estimativa**: o
  que cada cota pagou em 12 meses, **líquido do IR retido na fonte** (o do
  JCP e os 30% dos dividendos de ações e REITs americanos, nada no juro de
  Treasury; o bruto ao lado),
  pelos anúncios da B3 para ações e FIIs e pelo Yahoo para o resto (buscados
  em segundo plano: nenhuma tela espera por eles). Cada ativo mostra a fonte, a
  média de até 5 anos e a marca "acima do habitual" quando os 12 meses passam
  bem dela (antecipações que podem não se repetir). O que você lança, e depois
  o que importa da B3, vale mais. O
  provento lançado sem quantidade vale as cotas que o livro tinha na **data com**,
  não as de hoje. **Proventos automáticos:** o Prumo lê na B3 os dividendos, JCP
  e rendimentos anunciados para os seus ativos e calcula o que você recebe com
  as cotas do livro na data com (selo "automático (B3)"); o que você lançou à
  mão ou importou sempre vence, e bonificação, desdobramento e grupamento
  aparecem como pendência para lançar. Liga e desliga em Ajustes. Cada pagador, o ativo e a carteira mostram o **yield on cost**
  (renda de 12 meses ÷ o que você pagou; sem preço médio, a tela pede o preço
  médio em vez de inventar). O **histórico** soma o que entrou por mês,
  trimestre, semestre ou ano, pela data de pagamento ou pela data com, por
  classe, segmento ou ativo, líquido ou bruto; o **mapa de calor** mostra cada
  mês de cada ano em reais, em DY (sobre o patrimônio médio do mês) ou em yield
  on cost (sobre o custo médio do mês).
- **Agenda** — a linha do tempo e o calendário do mês, só dos seus ativos:
  data com e pagamento dos proventos (o líquido, como na Renda; o anunciado
  ainda sem data de pagamento, estimado pelas cotas da data com), o provento
  anunciado **fora do padrão** (corte ou aumento contra a média dos pagamentos
  parecidos dos 12 meses e dos 5 anos; o selo aparece também em "Próximos
  pagamentos" da Renda), o resultado entregue à CVM (ITR e DFP), fatos
  relevantes, comunicados, avisos e assembleias com o link do documento
  original, e os dias sem pregão da B3. Filtra por tipo, classe e ativo. Tudo
  na tela, sem recomendação. Os documentos das companhias vêm dos dados abertos
  da CVM (atualizados uma vez por semana) e os dos FIIs, do Fundos.NET. Detalhes
  em [`docs/agenda.md`](docs/agenda.md).
- **Caixa** — o que os proventos recebidos e as vendas deixaram e você ainda não
  aportou. O campo do aporte oferece "+ R$ X em caixa — incluir?", com um detalhe
  de onde o saldo veio; registrar o aporte baixa o que foi usado, e o resto é
  dinheiro de fora. O motor não muda, só o valor que você digita.
- **Painel da Carteira** — faixa do mês (patrimônio, rentabilidade, proventos e
  aporte contra o mês anterior), composição em diagrama de Sankey (ou barras no
  celular) e as maiores altas e baixas do dia por classe (`docs/painel.md`).
- **Compartilhar a carteira** — na Carteira, um cartão em imagem (PNG) ou PDF com a
  composição por classe, a distância da meta e a rentabilidade contra o CDI em 12
  meses, para mandar a alguém sem dar acesso ao Prumo. Só percentuais por padrão;
  R$ é uma opção que a pessoa liga, e com o olho fechado nunca sai. Sem link
  público: tudo é feito no navegador (`docs/painel.md`).
- **Lucro total** — na Carteira: ganho de capital (realizado + não realizado)
  mais os proventos recebidos. O que falta saber (preço médio, cotação) deixa o
  número marcado como parcial, sem estimativa.
- **Objetivos** — em Planejar: um patrimônio total, um valor numa classe
  ("R$ 1 milhão", "R$ 100 mil em FIIs") ou uma renda por mês ("quando a renda
  cobre R$ 3 mil", pela média ou pelo pior mês de 12), com um **prazo**
  opcional. Cada um mostra **quanto falta**, o progresso e **quando chega em
  três cenários** (pessimista, base, otimista), com a curva projetada, a faixa
  e o prazo num gráfico, e com a meta lida de dois jeitos: com o poder de
  compra de hoje (o título) e o número fixo, que a inflação come (reais da
  época, ao lado). Com prazo, **quanto aportar por mês para chegar lá** nos
  três cenários (trocar o mês mostra outro prazo sem gravar), e tabelas "e
  se" com outras rentabilidades (na renda, outros rendimentos do dinheiro
  novo) e outros aportes. **A conta fica sempre à vista e é editável**: aporte (a média real das
  suas compras nos últimos 12 meses), rentabilidade acima da inflação (a da
  carteira em Desempenho menos o IPCA), inflação (o IPCA esperado pelo Focus do
  Banco Central), proventos reinvestidos ou não, crescimento e rendimento dos
  proventos e a amplitude dos cenários. O Aportar diz quanto cada aporte
  aproxima você da meta. É cenário, não promessa (método em
  [`docs/projecao.md`](docs/projecao.md)).
- **Renda projetada** — na Renda, a renda dos próximos 12 ou 24 meses em três
  cenários, mês a mês e por tipo: FII de papel acompanha o CDI esperado (Selic
  do Focus), FII de tijolo o reajuste pelo IPCA do Focus, ações a média do que
  pagaram. As premissas e a data da pesquisa do Focus ficam à vista, e você
  troca o CDI, o IPCA e a amplitude para refazer a conta.
- **Preço ao vivo** — patrimônio e ativos mudam na tela sem recarregar, pelo
  streamer do Yahoo: EUA, câmbio e cripto em segundos; B3 com os 15 minutos
  de atraso do dado gratuito. Tudo convertido para reais.
- **Análise da carteira** — o que olhar além da meta por classe, em quatro
  dimensões: diversificação (concentração, setores, classes, exterior, renda
  fixa), dividendos (yield, quem paga, renda que cresce e cai todo mês),
  rentabilidade (contra CDI, Ibovespa e IPCA em 12 meses e 5 anos, anos no azul,
  volatilidade, perda desde a compra) e qualidade dos ativos (ROE, lucro,
  dívida, margem, caixa, recuperação judicial, P/VP e vacância de FII, pelos
  balanços da CVM, ponderados pelo valor). Cada regra é sua: liga, desliga e escolhe o limite, e a
  pontuação de uma dimensão é só o percentual das regras com dado que estão ok,
  com o número exato. Regra sem dado não é falha. Traz ainda o perfil de risco
  (carteira e metas), os destaques de 12 meses e referências de preço públicas
  para comparar com o seu teto — Bazin e Graham nas ações; nos FIIs, o valor
  patrimonial por cota e o Rendimento contra o juro de mercado do tipo do fundo
  (tijolo: juro real do Tesouro IPCA+ + prêmio; papel: CDI líquido + prêmio;
  híbrido, pela composição; prêmios editáveis) —, e pontos de atenção por ativo, sem
  recomendar nada. O setor vem da B3 (ações) e da CVM (FIIs). Detalhes em
  [`docs/analise.md`](docs/analise.md) e [`docs/saude.md`](docs/saude.md).
- **Selo Prumo** — um resumo de quatro critérios por ação ou FII de tijolo e
  híbrido, no lugar de uma nota: nas empresas, anos com lucro e em bolsa, dívida
  líquida/EBITDA, tag along e estabilidade; nos FIIs, vacância, número de imóveis,
  alavancagem e estabilidade. Cada critério diz se atende, pede atenção ou não atende,
  com o número, a data e a fonte, e o que falta fica escrito em vez de virar
  "sim". Os limites são seus. A nota de estabilidade (Estável, Intermediário ou
  Instável) das ações é calculada com os balanços na CVM: em que parte dos anos a
  operação das empresas do segmento, e a da própria empresa, deu prejuízo. A sua,
  com três perguntas para ajudar, vence a calculada, e nos FIIs é a única. Aparece
  na página do ativo, na Carteira, em Seguidos e em Comparar, e filtra o Rastreador
  sem ordenar a lista. Não olha o preço nem entra na nota, no aporte ou na cesta ([`docs/selo.md`](docs/selo.md)).
- **Resultados trimestrais** — em Análise, o último trimestre que cada empresa
  da carteira entregou à CVM (receita, lucro, margem e a data de entrega)
  contra o mesmo trimestre do ano anterior e contra o anterior, com prejuízo
  dito por rótulo ("saiu do prejuízo", "prejuízo menor") em vez de percentual
  enganoso; bolhas de lucro × receita do tamanho do peso na carteira, oito
  trimestres por empresa e os FIIs mês a mês pelo informe mensal. Banco e
  seguradora mostram o resultado bruto da atividade; holding, banco e
  seguradora dizem "não se aplica" onde a margem enganaria. Detalhes em
  [`docs/resultados.md`](docs/resultados.md).
- **Fundamentos** — na folha de cada ação e FII da B3, os números da CVM com a
  fonte e a data: receita, lucro, ROE, margem, dívida líquida sobre EBITDA e
  sobre o patrimônio, LPA e VPA, anos com lucro e com caixa operacional
  positivo, crescimento de receita e lucro em 5 anos e o aviso de recuperação
  judicial; nos FIIs, valor patrimonial por cota, P/VP com o preço ao vivo e a
  vacância física declarada. Em banco, seguradora e holding, o indicador que
  enganaria (margem acima de 100% em holding, por exemplo) diz "não se aplica",
  com o porquê. Tudo dos dados abertos da CVM, conferidos uma vez por dia;
  número que falta aparece como "—" com o motivo, nunca como zero. Detalhes em
  [`docs/fundamentos.md`](docs/fundamentos.md).
- **Alertas** — um resumo por dia no Telegram, só quando há algo a dizer:
  provento que cai amanhã, classe fora da meta, ativo de volta ao teto de
  preço, objetivo atingido, aviso novo de saúde e isentômetro de ações do mês. Cada tipo liga e desliga, a
  hora é sua, e dá para mandar sem valores em reais. Você cria o bot no
  @BotFather e o vincula por um código, sem procurar chat id. Passo a passo em
  [`docs/alertas.md`](docs/alertas.md).
- **Logos dos ativos** — cada ação e FII da B3 mostra o logo da empresa ou do
  fundo; Tesouro, cripto e o que não tem logo usam ícone próprio ou as iniciais
  do ticker na cor da classe. A fonte é a [brapi](https://brapi.dev): o
  servidor busca cada logo **uma vez** (o plano gratuito dá 15 mil pedidos por
  mês), saneia o SVG e o serve do domínio do Prumo; o navegador não fala com
  terceiros. Para ligar: crie uma conta gratuita na brapi e guarde a chave em
  `BRAPI_TOKEN`; sem ela, tudo segue com as iniciais. Detalhes, segurança e a
  nota sobre a licença em [`docs/icones.md`](docs/icones.md).
- **Desempenho** — patrimônio × aportado (quanto da variação veio de aporte,
  quanto do mercado, e os proventos) e rentabilidade pelo método de cotas, com
  os proventos como retorno, contra CDI, IPCA, Ibovespa e IFIX (da B3); o peso
  e a rentabilidade de cada classe, ao lado do índice dela (S&P 500 em reais
  para as ações e REITs dos EUA, Bitcoin em reais para cripto); e o ano a ano
  (mês a mês ou acumulado, melhor e pior mês, meses acima do índice), de um mês
  a cinco anos ou tudo. A série começa no primeiro
  lançamento do livro: importou a B3, o histórico aparece desde a primeira
  negociação, com desdobramentos e o Tesouro Direto. Lançamento antigo editado
  ou apagado refaz a série dali em diante, em segundo plano. Detalhes em
  [`docs/desempenho.md`](docs/desempenho.md).
- **Risco** — em Desempenho › Risco: a volatilidade da carteira e de cada ativo
  contra o Ibovespa (6 meses a 5 anos), a queda máxima com as datas de pico,
  fundo e recuperação, a correlação entre os ativos (mapa de calor com os
  números, e os pares que mais andam juntos) e o risco × retorno, com a parte
  de cada ativo na oscilação da carteira de hoje. Em reais, com os proventos e
  os desdobramentos. Só informação: retrato do passado, sem recomendação.
  Fórmulas e limites em [`docs/risco.md`](docs/risco.md).
- **Impostos** — em Ajustes: o isentômetro do mês (vendas de ações contra os
  R$ 20 mil), o DARF de cada mês (6015 e 4600) com vencimento, a marca de pago
  e o IR retido na fonte abatido (0,005% e 1% do day trade pela regra, ou o da
  nota, que você informa), o prejuízo a compensar de cada grupo mês a mês, a
  calculadora de multa e juros do DARF em atraso (Selic do Banco Central), e a
  declaração do ano para copiar (Bens e Direitos pelo custo em 31/12, isentos e
  JCP por fonte pagadora, com o CNPJ da CVM), também ficha a ficha, na ordem
  dos campos do programa IRPF (situação em 31/12 dos dois anos, discriminação
  montada do dado, renda variável mês a mês, DARFs), com Copiar por campo, CSV
  para o Excel e impressão; não há arquivo para importar, porque a Receita não
  publica formato para isso. Ações, REITs, ETFs e títulos nos EUA têm o bloco
  **Exterior: Lei 14.754** (apuração anual de 15%, perdas compensadas, o
  imposto pago lá deduzido até o limite, PTAX do Banco Central de cada data) e
  os Bens e Direitos no exterior ficha a ficha. Tudo sai do livro e dos proventos. Cada ativo tem o instrumento fiscal (ação, ETF, BDR, FII, Fiagro,
  cripto ou fora), com padrão pela classe e pelo nome e editável na folha. A
  tela diz o que o Prumo cobre (cada regra com a fonte) e o que fica fora
  (opções, termo, futuro…) e por quê; o que não foi calculado aparece com o
  motivo, e as dúvidas jurídicas como "ponto a confirmar com contador".
  É **estimativa**: não substitui o contador. Regras por ano (2025 e 2026),
  com a fonte, em [`docs/ir.md`](docs/ir.md).

No ar em <https://prumo.alisonamorim.com>, atrás do Cloudflare Access.

## Como é feito

| | |
|---|---|
| Backend | Rust 1.98, Axum 0.8, sqlx 0.9, Postgres 17 |
| Frontend | React 19, Vite, TypeScript, Motion |
| Imagem | uma só: o binário serve a API e o PWA (`Dockerfile`) |
| Esteira | [`slipalison/github-workflows`](https://github.com/slipalison/github-workflows) (`.github/workflows/ci.yml`) |
| Deploy | [`slipalison/homelab-gitops`](https://github.com/slipalison/homelab-gitops), `apps/prumo/` — chart `app`, ArgoCD, canary |

Documentos:

- [`docs/api.md`](docs/api.md) — contrato da API
- [`docs/alocacao.md`](docs/alocacao.md) — o algoritmo do aporte
- [`docs/tesouro.md`](docs/tesouro.md) — o Tesouro Direto: fonte, modelo e limites
- [`docs/analise.md`](docs/analise.md) — a Análise: regras, fórmulas, limiares e o que ela não faz
- [`docs/saude.md`](docs/saude.md) — as sete regras originais (hoje dentro da Análise), fontes de setor e limitações
- [`docs/importacao-b3.md`](docs/importacao-b3.md) — planilhas da B3: formato, mapeamento e limites
- [`docs/design.md`](docs/design.md) — interface, identidade e movimento
- [`docs/ir.md`](docs/ir.md) — regras de IR por ano, com fonte, e o que não é calculado
- [`docs/alertas.md`](docs/alertas.md) — alertas no Telegram: criar o bot, vincular, tipos, privacidade
- [`docs/icones.md`](docs/icones.md) — logos dos ativos: fonte (brapi), como ligar, segurança do SVG e licença
- [`docs/fundamentos.md`](docs/fundamentos.md) — fundamentos da CVM: fontes, contas, fórmulas, limites e o contrato
- [`docs/resultados.md`](docs/resultados.md) — resultados trimestrais: como sai cada trimestre, a variação com prejuízo, FIIs e "não se aplica"
- [`docs/desempenho.md`](docs/desempenho.md) — rentabilidade por cotas, índices e fontes
- [`docs/selo.md`](docs/selo.md) — Selo Prumo: os critérios, os limites, as notas de estabilidade, de onde sai cada dado e o contrato
- [`docs/movimento.md`](docs/movimento.md) — o movimento do preço: de quantos negócios ele saiu, a regra, a prova, os limites e o que a tarefa grava
- [`docs/comparador.md`](docs/comparador.md) — comparar até 5 ativos: indicadores lado a lado e rentabilidade comparada
- [`docs/risco.md`](docs/risco.md) — volatilidade, queda máxima, correlação e parte do risco: fórmulas, séries e limites
- [`deploy/README.md`](deploy/README.md) — como o app chega ao cluster

## Rodar na máquina

Pré-requisitos: Rust 1.98, Node 24, Docker.

```bash
# Postgres descartável
docker run -d --name prumo-db -e POSTGRES_PASSWORD=prumo -p 55432:5432 postgres:17-alpine

# Backend (porta 8080; sondas na 9090)
cd backend
DATABASE_URL=postgres://postgres:prumo@localhost:55432/postgres AUTH_MODE=dev cargo run

# Frontend (porta 5173, com proxy de /api para a 8080)
cd frontend
npm ci --ignore-scripts
npm run dev
```

`AUTH_MODE=dev` aceita toda requisição como `DEV_USER_EMAIL` (padrão
`dev@prumo.local`). Em produção é `cloudflare-access`.

Só para olhar a interface, sem backend nem banco: `npm run dev:demo` (porta
5180) serve a carteira **fictícia** dos testes pelo service worker do msw, no
próprio navegador; recarregar volta ao começo. É o modo usado para medir as
telas (`docs/layout.md`, "Como medir").

### Variáveis do backend

| Variável | Padrão | |
|---|---|---|
| `DATABASE_URL` | — | obrigatória |
| `DATABASE_MAX_CONNECTIONS` | `4` | teto de conexões por réplica (1–100); com o limite de 20 do papel no Postgres, cabe o canário de 4 pods. A partir de 3, as telas ficam com todas menos uma e as tarefas em segundo plano dividem a última, num pool só delas (`Config::pool_split`): uma rodada pesada nunca deixa as telas sem conexão |
| `AUTH_MODE` | — | obrigatória: `cloudflare-access` ou `dev` |
| `CF_ACCESS_TEAM_DOMAIN` | — | obrigatória no Access (`<team>.cloudflareaccess.com`) |
| `CF_ACCESS_AUD` | — | obrigatória no Access (AUD da aplicação) |
| `DEV_USER_EMAIL` | `dev@prumo.local` | só no modo `dev` |
| `PORT` / `OPERATIONAL_PORT` | `8080` / `9090` | pública / sondas e métricas |
| `STATIC_DIR` | `static` | onde está o build do frontend |
| `QUOTES_ENABLED` | `true` | `false` desliga o provedor de cotações |
| `QUOTES_STREAM` | `true` | `false` desliga o preço ao vivo (fica o `chart` a cada `QUOTES_REFRESH_SECS`) |
| `QUOTES_REFRESH_SECS` | `900` | intervalo da atualização automática (mín. 60) |
| `SECTORS_ENABLED` | `true` | `false` desliga a busca de setor (B3 e CVM, a cada 30 dias) |
| `FUNDAMENTALS_ENABLED` | `true` | `false` desliga a busca de fundamentos (CVM e página do emissor na B3, conferidas uma vez por dia) |
| `SNAPSHOT_AT` | `19:00` | horário de Brasília da foto diária do desempenho (`HH:MM`), ou `off` |
| `BRAPI_TOKEN` | — | segredo: chave da brapi (conta gratuita em brapi.dev), só do servidor. Sem ela, os logos dos ativos ficam desligados (iniciais no lugar); precisa de saída HTTPS para `brapi.dev` e `icons.brapi.dev` |
| `SEC_USER_AGENT` | — | segredo: o `User-Agent` dos pedidos à SEC (EDGAR), "Nome Sobrenome contato@exemplo.com", que a política de acesso justo da SEC exige. Sem ela, os fundamentos das ações e REITs dos EUA ficam desligados (a tela diz o motivo); precisa de saída HTTPS para `www.sec.gov` e `data.sec.gov` |
| `TELEGRAM_BOT_TOKEN` | — | segredo: token do bot do Telegram (criado por você no @BotFather). Sem ele, os alertas ficam desligados e a tela diz isso; precisa de saída HTTPS para `api.telegram.org` |

O binário recusa subir com configuração pela metade.

## Testes

```bash
cd backend && cargo test          # unitários + integração (sobe Postgres 17 no Docker)
cd frontend && npm test           # vitest com cobertura
```

## Licença

MIT.
