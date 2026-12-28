# Painel da Carteira

O que a faixa do topo da Carteira conta do mês e do dia, a composição
(recolhida no fim da tela) e as altas e baixas de hoje (abertas na
coluna ao lado das classes, embaixo do resumo). Informa o que aconteceu; não recomenda nada.
Abaixo da grade das classes, três painéis abertos contam a história da
carteira: a distância da meta mês a mês, a concentração e as posições no lucro e
no prejuízo (seções no fim deste arquivo).

## O mês na faixa do topo (`GET /portfolio/month`)

Tudo sai da série diária (`portfolio_snapshots`, mais a foto parcial de hoje).

- **Variação do patrimônio no mês**, sob o patrimônio: patrimônio ao vivo menos
  o patrimônio do último dia do mês anterior ("▲ R$ 9.858,23 acima do fim de
  outubro"). A conta final é feita na tela com o total ao vivo; o servidor
  entrega o patrimônio do fim do mês anterior. Inclui aportes e proventos.
- **Rentabilidade no mês** (cartão próprio): TWR pela cota, do fechamento do
  mês anterior até hoje, com duas casas; ao lado, a do mês anterior (do
  fechamento de dois meses atrás ao do mês passado). Série que começou no meio
  do mês mede da primeira cota (`full_window: false`).
- **CDI do mês**: em cada rentabilidade, o CDI acumulado na mesma janela, da
  mesma base (o último fechamento do mês anterior, ou a primeira cota) até a
  última taxa publicada (`cdi_percent`, `cdi_as_of`), pela conta do Desempenho
  (`Π (1 + taxa/100) − 1` sobre as datas `base <= d < fim`). O CDI de hoje só
  sai amanhã: no mês corrente ele vai até hoje, e a carteira até agora (a foto
  parcial). Sem taxa publicada na janela (nos primeiros dias do mês, antes de
  sair a taxa do dia de base), os dois vêm `null` e a tela não compara. Com
  eles, a tela diz "x% do CDI no mês" no cartão de rentabilidade (`percentOf`, só com o CDI positivo; com
  ele parado, a diferença).
- Proventos e aporte do mês (`current.income`, `current.contribution`) seguem
  na resposta, mas **saíram da Carteira** (decisão do dono): estão na Renda e em
  Carteira › Aportes.

Mês em andamento contra mês fechado tende a mostrar menos; o ⓘ avisa. O sentido
vem escrito ("acima", "abaixo", "igual"), nunca só pela seta ou cor. Com os
valores ocultos, a variação do patrimônio vira "R$ •••• no mês", sem seta nem
palavra; o percentual da rentabilidade fica. Sem série (ou com a API fora), a
variação e o cartão da rentabilidade não aparecem. Conta:
`backend/src/domain/panel.rs`.

## Composição (só tela, sobre `GET /portfolio`)

Recolhida no fim da Carteira, na largura inteira; o título conta o maior item
do último nível ("Tesouro IPCA+ 2035 é 69,8% da carteira"). Diagrama e barras
empilhadas são as duas visões, no seletor do cabeçalho, com a escolha lembrada.
Árvore carteira → classe → ... com altura proporcional ao valor. Último nível
à escolha: **Setor** (em FIIs, o tipo do fundo), **Segmento** (pula o setor) ou
**Ativo** (carteira → classe → setor → ativo). Sem classificação da fonte,
"Sem setor"/"Sem segmento". No diagrama, fatias do último nível abaixo de 1%
da carteira, duas ou mais sob o mesmo pai, viram "Outros (n)"; rótulos que se
sobreporiam ficam de fora (a tabela traz tudo). SVG próprio, sem dependência.
No celular só há as barras empilhadas (uma por classe, legenda escrita). A
tabela "Ver como tabela" dá valor e fatia de cada item.

## Resultado do dia e altas e baixas (`GET /portfolio/day-reference`)

O servidor devolve, por ativo cotado, o **fechamento anterior**: o preço na
última foto diária anterior ao dia da cotação (fim de semana: cotação de sexta
mede contra quinta). Sem referência: ativo por valor, preço manual, foto a mais
de 7 dias da cotação ou cotação com mais de 5 dias.

A foto é gravada todo dia corrido e repete o último preço, então a de domingo
guarda o fechamento de sexta. `date` é o dia desse fechamento, e não o da foto
(`domain::panel::closing_day`): o último pregão da B3 até ela; no Tesouro Direto,
o último dia de banco; no papel e no título dos EUA, o último dia de semana (o
calendário de feriados de lá não está no Prumo, e depois de um feriado americano
a data pode ser a dele); na cripto, a própria foto.

Como a medida depende do dia da cotação, a tela pede de novo quando esse dia
muda (o primeiro preço do pregão, com a aba aberta desde o dia anterior), e
enquanto a resposta não chega não usa o fechamento antigo do ativo que mudou.

Junto vai o que os lançamentos **depois** dessa foto mudaram no ativo:

- `previous_quantity`: as cotas que havia no fechamento — a quantidade de agora
  menos o que compras, vendas, resgates, desdobramentos, grupamentos e
  bonificações trouxeram ou levaram depois dele. Saldo inicial e ajuste não
  descontam: dizem a quantidade que a pessoa já tinha.
- `bought`: o que as compras custaram, com as taxas, em reais (câmbio do
  lançamento).
- `sold`: o líquido das vendas e resgates (preço × quantidade − taxas).

Amortização fica de fora, como provento. Ativo que não estava na foto (ou
estava sem preço) só entra se teve compra ou venda depois dela, com
`previous_close: null`.

**A conta, na tela, com o preço ao vivo.** Por ativo:

```
resultado = quantidade_agora × preço_agora
          − previous_quantity × previous_close
          − bought + sold
base      = previous_quantity × previous_close + bought
```

Sem `previous_close`, as cotas que já havia entram pelo preço de agora (não há
o que medir nelas). É a variação do preço nas cotas do fechamento mais o ganho
de cada negócio contra o próprio preço: a compra do dia não ganha o pulo desde
o fechamento de ontem, e a venda realiza até o preço de venda. Proventos não
entram.

**O dia mostrado** é o da cotação mais nova dos papéis da B3 com cotas (`shownDay`; a
carteira sem nenhum usa a cotação mais nova que tiver). Quem não teve negócio
nele conta como **parado**: `resultado = 0` e `base = quantidade × preço`; o título
do Tesouro sem referência, de preço velho demais para o servidor medir, também.
Cripto e papel dos EUA que já andaram depois, e título do Tesouro, cujo preço sai um
dia depois, entram na soma com a variação deles, e ficam fora das altas e baixas. A
regra inteira, com os textos, está em [design.md](design.md), "Início", "De quando são
os números".

- **Resultado do dia** (cartão na faixa do topo, ao lado do Patrimônio): a soma
  dos ativos medidos, em reais, e em % sobre a soma das bases (duas casas).
  Diz contra qual fechamento mediu: o dos papéis da B3 com preço do dia mostrado (no
  sábado, o de quinta, mesmo que a cripto já se meça contra sexta; na segunda depois
  do Natal, o de 23/12, e não o domingo da cripto). Sem nenhum, o de quem tem preço do
  dia; sem ninguém, o mais novo que houver. Quando a soma leva preço de depois, diz
  de quem ("contando a cripto de 19/12"). Com os valores ocultos, o
  real vira máscara e o percentual fica. Sem nenhum ativo medido, "—"; com a
  API fora, "—" com o motivo e "Tentar de novo": o lugar fica, e o cartão ao lado
  não anda. A rentabilidade no mês faz igual.
- **Altas e baixas** (painel aberto na coluna ao lado das
  classes, logo abaixo do resumo dos números; o total do dia fica só no cartão): o dia por
  classe (resultado e % sobre a base da classe) e as 5 maiores altas e baixas
  pela **variação do preço** (preço agora ÷ fechamento − 1); filtro por classe. Ativo comprado pela primeira vez no dia
  e ativo vendido inteiro contam no total e na classe, mas não nas listas. Quem tem
  preço de outro dia, quem ficou parado e quem não tem fechamento anterior também não
  entram nelas: aparecem embaixo, o primeiro com a variação e o dia, os outros pelo nome.
  Sem a variação de ninguém, uma frase toma o lugar das duas listas. A classe em que ninguém
  negociou fica de fora.
  Cada linha das listas abre a página do ativo ou, se ele não tem, a folha.

Em ativo no exterior a variação inclui o câmbio (valores em reais).

O resumo do dia que o assistente lê (`get_portfolio`, em `domain::panel`) segue a
mesma conta.

## Distância da meta ao longo do tempo (`GET /history/allocation`)

Pergunta: os aportes estão aproximando a carteira das metas? Painel aberto, na
largura inteira, abaixo das classes (`GoalHistoryPanel`). O título é a conclusão
(`allocationStory.ts`): "Renda Fixa foi de 78,2% para 69,8% desde nov/2025; a
meta é 35,0%" (a classe mais longe da meta no último mês), ou "Todas as classes
com meta estão na meta" (até 0,5 p.p.). Período (12 meses, 2 anos, Tudo) e visão
no cabeçalho, com a escolha lembrada (`carteira.historico-periodo`,
`carteira.distancia-tempo`).

- **Por classe** (visão principal): pequenos múltiplos, um por classe com meta,
  todos na **mesma escala** (a altura das linhas se compara entre as classes). A
  fatia na cor da classe, a meta tracejada, a fatia de hoje escrita no alto e a
  distância ("34,8 p.p. acima") embaixo. A classe sem meta fica fora e é dita
  ("Sem meta, fora dos gráficos: Criptomoedas (3,1%)").
- **Soma**: Σ |fatia − meta| ÷ 2 a cada mês, uma linha só: o quanto da carteira
  teria de mudar de lugar para todas as classes chegarem na meta (as metas somam
  100%, então o que sobra numa classe falta em outra).

**A fatia de cada mês** sai de `portfolio_snapshots.positions`: a última foto de
cada mês, valor de cada posição (quantidade × preço do dia, ou o valor da renda
fixa por valor) dividido pelo total das posições com classe conhecida. A foto não
guarda a classe: vale a do cadastro de hoje (ativo que mudou de classe aparece na
nova em todos os meses; ativo que saiu do cadastro fica fora da fatia e do total,
até a série ser refeita). **Mês sem foto não vira ponto**: o gráfico quebra a
linha nele (o ponto sozinho entre duas lacunas leva uma bolinha) e a rota só
devolve os meses que têm foto.

**A meta de cada mês.** A tabela `goals` só guarda a meta de agora; a migração
`0038_goal_history.sql` cria `goal_history` (uma versão por mudança: as sete
classes, com `effective_on`, o dia de Brasília). Cada `PUT /goals` que muda o
conjunto grava uma versão (igual à última: nada; duas mudanças no mesmo dia: vale
a última). A migração grava, para quem já tinha metas, a meta de hoje com a data
do deploy. Cada mês compara com a última versão que já valia no dia do ponto;
**antes da primeira versão, com a meta de hoje**, e o subtítulo diz qual das duas
vale ("contra a meta de cada mês desde 01/06/2026; antes, a de hoje"). O passado
anterior ao registro não é recuperável: quem mudou de meta antes do deploy vê o
histórico antigo medido pela meta atual.

## Concentração

Pergunta: a carteira está concentrada em poucos ativos, e isso melhora ou piora?
Painel aberto (`ConcentrationPanel`), seletor "Hoje | No tempo"
(`carteira.concentracao`).

- **Número efetivo de ativos** = 1 ÷ Σ peso² (os pesos somam 1): quatro ativos
  iguais dão 4; um ativo dominando, perto de 1. É retrato, não limite (o limite
  por ativo é regra da pessoa, na Análise).
- **Hoje** (pelo `GET /portfolio`, com o preço ao vivo): barra empilhada da
  carteira inteira; os cinco maiores nomeados na lista abaixo, o resto em "Outros
  N ativos"; três números (ativos de mesmo peso, maior posição, cinco maiores),
  os dois primeiros comparados com o primeiro mês do histórico, em palavras e sem
  seta ("0,2 acima de nov/2025"). Título: "A carteira equivale a 1,9 ativos de
  mesmo peso; o maior, Tesouro IPCA+ 2035, é 69,8%" (um ativo só: "A carteira tem
  um ativo só: …").
- **No tempo** (pelos pesos de cada ativo em `/history/allocation`): duas linhas,
  uma por unidade (ativos de mesmo peso; maior posição em %), cada uma na sua
  escala. Título: "…; eram 1,6 em nov/2025". A conta do mês usa o nome e a
  classe de hoje, como a distância da meta.

## Posições no lucro e no prejuízo

Pergunta: quantas posições valem hoje mais do que custaram? Painel aberto
(`PositionsResultPanel`), só do `GET /portfolio` (preço ao vivo; nenhuma rota
nova). A variação é `return_percent` (valor de hoje ÷ custo do livro − 1) e o R$,
`unrealized_gain`.

- Posição é ativo com quantidade acima de zero. **Sem preço médio** (sem custo no
  livro) e **sem cotação** contam à parte, escritas, e **nunca** como lucro ou
  prejuízo; o título diz o que ficou de fora ("9 de 11 posições estão no lucro; 1
  sem preço médio"). Variação que arredonda para 0,00% é "sem variação".
- Quatro a cinco números (no lucro, no prejuízo, e os que existem) e duas listas,
  **Maiores ganhos** e **Maiores perdas**, cinco linhas cada, com o nome, uma
  barra cinza do tamanho da variação e os dois números (% e R$, com o sinal
  escrito). O seletor "Em % | Em R$" (`carteira.posicoes`) escolhe por qual a
  lista se ordena e qual vai em destaque. Cada linha de classe da Carteira já
  mostra a rentabilidade de todas as posições.
- Destaque neutro: sem verde nem vermelho além do sinal escrito; com o olho
  fechado o R$ vira máscara e o percentual fica.

## Compartilhar a carteira

Pergunta: como mostro a minha carteira a alguém (cônjuge, sócio, assessor) sem
dar acesso ao Prumo? Resposta: um **cartão** em imagem (PNG) ou PDF, que a
pessoa manda por onde quiser. **Não há link público**: nenhuma rota nova, nada
no Cloudflare Access; o app inteiro continua atrás do login e o servidor não
sabe que o cartão existe (nenhum dado novo, nenhuma API nova). Tudo é feito no
navegador, em `features/portfolio/share/`.

**Onde:** botão "Compartilhar" no cabeçalho da Carteira (some com patrimônio
zero), que abre a folha "Compartilhar a carteira": opções, prévia e saídas.

**O que o cartão diz** (`shareCard.ts`, função pura testada):

- **Composição e meta por classe**: título é a conclusão da tela
  (`goalTitle`: "Renda Fixa está 34,8 p.p. acima da meta; Ações Internacionais,
  20,0 p.p. abaixo"; sem meta nenhuma, "Renda Fixa é 69,8% da carteira"). Uma
  barra por classe, na cor da classe (aqui a classe é o assunto), todas na mesma
  escala, com a meta marcada, "Meta 35,0%" e a distância escrita ("34,8 p.p.
  acima", "na meta"). Mesma ordem da tela: a mais longe da meta primeiro.
- **Rentabilidade × CDI, 12 meses**: o título de `returnTitle` ("A carteira
  rendeu 96% do CDI em 12 meses"; "desde dd/mm/aaaa" se a série é mais nova) e
  duas barras a partir do zero, carteira (dourado) e CDI (azul), com o sinal
  escrito. É a mesma conta do Desempenho (`GET /performance?period=12m`, o mesmo
  cache). Sem série, ou com ela sendo refeita (`rebuilding_since`), a parte some
  e a folha diz por quê.
- **Data de referência** ("Posição em 25/11/2026": a das cotações, ou a de hoje)
  e a ressalva "rentabilidade passada não garante rentabilidade futura; o Prumo
  informa, não recomenda".
- **Nada de nome nem e-mail.** Só o que a pessoa escrever no título opcional
  (até 40 caracteres).

**Só percentuais por padrão.** Duas opções, **desligadas a cada abertura** (a
folha nasce de novo, com o estado no padrão):

- "Mostrar os ativos de cada classe": nome e parte na carteira, só em %; só os
  que a pessoa tem (valor acima de zero), do maior para o menor, nome cortado em
  22 caracteres.
- "Mostrar valores em R$": o patrimônio e o valor de cada classe, por
  `useMoney()`. **Com o olho fechado, R$ nunca sai**: a opção fica desabilitada
  (com a explicação) e, mesmo que já estivesse ligada, `buildShareCard` a ignora
  (`options.showValues && !money.hidden`); a máscara "R$ ••••" também não vai
  para o cartão, porque num cartão para fora ela diria que havia um valor.

**O desenho** (`shareCardSvg.ts`): um SVG próprio, em texto, de 1.080 de largura
(altura pelo conteúdo). Sai **claro, seja qual for o tema da tela**: as cores
são literais do tema claro (`CARD_PALETTE`, `CARD_CLASS_COLORS`), copiadas dos
tokens, e um teste confere que não se separam e que passam de 4,5:1 (texto) e
3:1 (barras) sobre o papel branco. Tipografia do Prumo (Space Grotesk nos
títulos e números, Inter no resto), tamanho mínimo 24 (o resto 26 a 60), para
ler no chat do celular. Sem `foreignObject` (suja o canvas no Safari) e sem
recurso externo (um SVG usado como imagem não carrega nada de fora). As quebras
de linha usam um orçamento de caracteres (não há como medir texto sem DOM), com
o número colado à unidade ("20,0 p.p.", "12 meses").

**As fontes** vão embutidas no SVG como `data:` (`shareFontData.ts`, o
subconjunto latino das duas fontes variáveis do `@fontsource-variable`, 70 KB
em woff2). O módulo é carregado só quando a folha abre (chunk próprio de 94 KB, que o
`manualChunks` do `vite.config.ts` não manda para o `vendor` de toda tela), e **o cartão só é desenhado e rasterizado depois da carga**;
sem ela o texto cairia na fonte do sistema. Se a carga falhar, a folha diz e
segue com a fonte do sistema.

**Saídas** (`shareRaster.ts`):

- **Imagem PNG**: o mesmo SVG, desenhado num `<canvas>` e exportado, sem
  dependência nova de captura de DOM nem serviço externo. Sai em **2× a largura
  do desenho (2.160 px)**: 1.080 já enche a tela do chat no celular e o dobro
  deixa o texto nítido no zoom, no download e na impressão; os mensageiros
  recomprimem de qualquer jeito. Cartão alto demais (todos os ativos) perde
  resolução para ficar em até 12 milhões de pixels, o que o canvas dos
  navegadores de celular aguenta. O PNG é feito já na prévia, não no toque: o
  "Compartilhar" do sistema só abre dentro do gesto da pessoa e ali não dá para
  esperar o canvas. O arquivo tem nome fixo (`prumo-carteira-aaaa-mm-dd.png`),
  sem o título que a pessoa escreveu.
- **Compartilhar imagem** (Web Share API com arquivo): só oferecido onde
  `navigator.canShare({ files })` aceita (celular, Safari, Edge) e vira o botão
  principal; nos outros, o principal é **Baixar imagem**. A pessoa fechar a
  folha do sistema não é erro.
- **PDF**: "Imprimir ou salvar PDF" abre o diálogo de impressão do navegador
  (`window.print()`). Uma folha de estilo `@media print` (`share.css`), ativa só
  com a classe que `printCard` põe na página durante a impressão, esconde tudo
  menos uma cópia do cartão (centrada, uma página A4). Nenhum PDF é gerado no
  servidor. Limite: cartão muito alto (com todos os ativos) cabe inteiro numa
  página, então fica pequeno.

**Acessibilidade:** a folha é um `dialog` (foco preso, Esc fecha, foco volta ao
botão); o foco entra na primeira opção; as opções são `switch` com rótulo e
dica ligada por `aria-describedby`; a prévia é uma imagem cujo texto alternativo
é o cartão inteiro em palavras (começa pela conclusão), sem R$ quando as opções
não o incluem.

**Verificado:** Chromium (Playwright, demonstração), com as fontes certas no
PNG e a impressão em uma página; Safari e Firefox não foram testados. Se o
Safari desenhar o primeiro PNG sem as fontes (relato conhecido de SVG com fonte
`data:`), é a primeira coisa a olhar.
