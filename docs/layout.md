# Layout: densidade, grade e movimento

O pedido: aproveitar a tela larga, rolar menos, entender mais rápido, menos
texto à vista (explicação sob demanda), minimalista sem perder o vidro e o
movimento, e animações mais rápidas. A referência é a **densidade** de um
painel de análise de carteira com muita coisa acima da dobra — cartões lado a
lado, tabelas compactas com estado —, nunca a identidade visual de terceiros.

Este documento é o plano. A **etapa 1** (feita) mediu as telas, escreveu este
plano e entregou a base comum: tokens, primitivas, toggletip de uso geral,
casca nova e o CSS repartido por área. A **etapa 2** redesenha as telas, em
quatro grupos que rodam em paralelo com arquivos disjuntos (§ 8).

## 1. Onde estamos (medida "antes")

Medido no modo de demonstração (§ 9) sobre a `main` em `ab25259`. "Telas" é
a altura da página dividida pela altura da janela: 1,0 cabe sem rolar.

| Tela | 1440×900 | 1920×1080 | iPad 1366×1024 | iPad 1024×1366 | Celular 390×844 |
|---|---|---|---|---|---|
| Aportar (vazio) | 1,03 | 1,02 | 1,02 | 1,02 | 1,00 |
| Aportar (plano calculado) | 2,20 | 1,83 | 2,11 | 1,71 | 4,14 |
| Carteira | 3,01 | 2,51 | 2,64 | 2,02 | 4,05 |
| Renda | 2,61 | 2,17 | 2,28 | 1,61 | 3,42 |
| Desempenho | 1,84 | 1,53 | 1,62 | 1,27 | 2,74 |
| **Análise** | **11,16** | **9,30** | **9,90** | **7,85** | **17,25** |
| Ajustes › Metas | 1,44 | 1,20 | 1,29 | 1,02 | 2,77 |
| Ajustes › Critérios | 1,03 | 1,02 | 1,02 | 1,02 | 2,13 |
| Ajustes › Objetivos (1 objetivo) | 1,03 | 1,02 | 1,02 | 1,02 | 1,36 |
| Ajustes › Análise | 4,70 | 3,92 | 4,16 | 3,69 | 8,78 |
| Ajustes › Importar da B3 (antes de ler) | 1,03 | 1,02 | 1,02 | 1,02 | 1,71 |
| Ajustes › Impostos | 4,30 | 3,58 | 3,82 | 3,10 | 6,38 |
| Ajustes › Alertas | 2,18 | 1,82 | 1,99 | 1,60 | 3,65 |
| Ajustes › Proventos automáticos | 1,03 | 1,02 | 1,02 | 1,02 | 1,91 |

Folhas (conteúdo ÷ altura da folha; a folha rola por dentro):

| Folha | Desktop (1440–1920) | Celular |
|---|---|---|
| Ativo (ação, com Lançamentos e Fundamentos) | 1,82–1,89 | 2,31 |
| Ativo (FII, checklist de 6 perguntas) | 2,31–2,40 | 2,89 |
| Checklist (aberta do aviso do plano) | 2,36–2,45 | 2,98 |
| Novo ativo, Registrar aporte, Lançar provento, Meta de renda, Objetivo, Teto | 1,00 | 1,00–1,18 |

### Depois da etapa 2 (consolidado)

Medido de novo, no modo de demonstração, depois da integração dos quatro
grupos e dos acertos da frente `layout-fix` (§ 10), com a mesma carteira
fictícia e o mesmo script (§ 9). Cada célula é **antes → depois**, em telas
(altura da página ÷ altura da janela; 1,02 é o piso da casca, que nunca é menor
que a janela).

| Tela | 1440×900 | 1920×1080 | iPad 1366×1024 | iPad 1024×1366 | Celular 390×844 |
|---|---|---|---|---|---|
| Aportar (vazio) | 1,03 → 1,02 | 1,02 → 1,01 | 1,02 → 1,02 | 1,02 → 1,01 | 1 → 1 |
| Aportar (plano calculado) | 2,2 → 1,02 | 1,83 → 1,01 | 2,11 → 1,02 | 1,71 → 1,02 | 4,14 → 2,48 |
| Carteira | 3,01 → 1,19 | 2,51 → 1,01 | 2,64 → 1,1 | 2,02 → 1,13 | 4,05 → 2,47 |
| Renda | 2,61 → 1,23 | 2,17 → 1,02 | 2,28 → 1,08 | 1,61 → 1,15 | 3,42 → 2,26 |
| Desempenho | 1,84 → 1,02 | 1,53 → 1,01 | 1,62 → 1,02 | 1,27 → 1,01 | 2,74 → 1,86 |
| Análise | 11,16 → 2,76 | 9,3 → 2,25 | 9,9 → 2,5 | 7,85 → 2,27 | 17,25 → 6,4 |
| Ajustes › Metas | 1,44 → 1,02 | 1,2 → 1,01 | 1,29 → 1,02 | 1,02 → 1,01 | 2,77 → 1,81 |
| Ajustes › Critérios | 1,03 → 1,02 | 1,02 → 1,01 | 1,02 → 1,02 | 1,02 → 1,01 | 2,13 → 1,63 |
| Ajustes › Objetivos | 1,03 → 1,02 | 1,02 → 1,01 | 1,02 → 1,02 | 1,02 → 1,01 | 1,36 → 1 |
| Ajustes › Análise | 4,7 → 1,61 | 3,92 → 1,24 | 4,16 → 1,47 | 3,69 → 1,34 | 8,78 → 4,49 |
| Ajustes › Importar da B3 | 1,03 → 1,02 | 1,02 → 1,01 | 1,02 → 1,02 | 1,02 → 1,01 | 1,71 → 1,05 |
| Ajustes › Impostos | 4,3 → 1,93 | 3,58 → 1,41 | 3,82 → 1,71 | 3,1 → 1,77 | 6,38 → 4,41 |
| Ajustes › Alertas | 2,18 → 1,02 | 1,82 → 1,01 | 1,99 → 1,02 | 1,6 → 1,01 | 3,65 → 2,25 |
| Ajustes › Proventos automáticos | 1,03 → 1,02 | 1,02 → 1,01 | 1,02 → 1,02 | 1,02 → 1,01 | 1,91 → 1 |

Folhas (conteúdo ÷ altura da folha; 1 cabe sem rolar por dentro):

| Folha | 1440×900 | 1920×1080 | iPad 1366×1024 | iPad 1024×1366 | Celular 390×844 |
|---|---|---|---|---|---|
| Folha do ativo (ação) | 1,89 → 1 | 1,82 → 1 | 1,82 → 1 | 1,82 → 1 | 2,31 → 1,71 |
| Folha do ativo (FII) | 2,4 → 1,17 | 2,31 → 1,13 | 2,31 → 1,13 | 2,31 → 1,14 | 2,89 → 2,04 |
| Folha novo ativo | 1 → 1 | 1 → 1 | 1 → 1 | 1 → 1 | 1 → 1 |
| Folha do checklist | 2,45 → 1,17 | 2,36 → 1,13 | 2,36 → 1,13 | 2,36 → 1,14 | 2,98 → 2,13 |
| Folha registrar aporte | 1 → 1 | 1 → 1 | 1 → 1 | 1 → 1 | 1 → 1 |
| Folha lançar provento | 1 → 1 | 1 → 1 | 1 → 1 | 1 → 1 | 1,18 → 1,18 |
| Folha meta de renda | 1 → 1 | 1 → 1 | 1 → 1 | 1 → 1 | 1 → 1 |
| Folha objetivo | 1 → 1 | 1 → 1 | 1 → 1 | 1 → 1 | 1 → 1 |
| Folha teto | 1 → 1 | — → 1 | — → 1 | 1 → 1 | 1 → 1 |

Rolagem lateral, medida em todas as telas e folhas, nas cinco larguras e nos
dois temas (`document.documentElement.scrollWidth > clientWidth`, e o mesmo
dentro de qualquer bloco que rola): **nenhuma página rola de lado**, e no desktop
e no iPad (1366 e 1024) nenhum bloco rola de lado por dentro. Sobram só os blocos
que rolam **de propósito** no celular: a lista de seções de Ajustes (uma linha
de pílulas) e as tabelas de 13 colunas de Renda (Ano por mês) e Desempenho (Mês
a mês). Em 768–820 px (iPad mini e Air em pé, fora da lista medida) as tabelas
de Análise, Renda, Desempenho e Impostos também rolam por dentro, nunca a página.

### O que a medida mostrou

- **Coluna estreita numa tela larga.** O conteúdo parava em 1100 px e o trilho
  ocupava 252 px + 56 px de margem: em 1920 px, ~40% da largura era fundo. As
  telas são uma pilha de cartões de largura total, um embaixo do outro; nada
  fica lado a lado, então a altura cresce com tudo que entra.
- **Texto que explica à vista o tempo todo.** Cada tela abre com um parágrafo
  de 2 a 3 linhas; cada cartão tem uma frase de "como se calcula"; a Análise
  repete "O que fazer" e a conta em cada regra; Referências de preço abrem com
  três parágrafos de fórmula; Impostos tem um aviso de 3 linhas e duas listas
  fixas. Tudo isso é útil uma vez e ruído nas outras: vira ⓘ (§ 5).
- **Análise: 11 telas.** Cada regra é um bloco de 120–330 px (estado, frase,
  Agora/Limite grandes, barra, conta, "O que fazer", link), inclusive as que
  estão ok. 36 regras × ~150 px. As quatro dimensões só aparecem uma depois da
  outra; o resumo por dimensão (a pontuação) fica no topo de cada bloco, não
  junto.
- **Carteira: uma seção por classe, um ativo por bloco de 70 px** (ícone,
  nome, quantidade, valor, nota, barra do ideal embaixo), mais rosca por setor
  dentro da classe. A informação de ativo cabe numa linha de tabela de 40 px.
- **Renda e Desempenho:** gráficos com 300–380 px de altura e largura total;
  números-resumo em cartões separados com recheio grande.
- **Ajustes:** a lista de oito seções quebra em duas linhas de pílulas no topo;
  Ajustes › Análise repete o cartão-por-regra da Análise (4,7 telas).
- **Folhas:** coluna única de 620 px no desktop, com dicas de uma a três
  linhas sob cada campo.
- **Espaço vazio:** na tela de plano há ~180 px em branco antes de "Seus
  objetivos" (o espaço do botão flutuante "Já comprei"); a Carteira termina com
  "Sem meta e sem ativo" e "Histórico de aportes" em cartões inteiros.

### Movimento antes

Medido no código (molas convertidas em tempo de assentamento a 2%):

| Onde | Antes | Assenta em |
|---|---|---|
| Troca de tela (`Shell`, `AnimatePresence mode="wait"`) | sai 220 ms + entra 220 ms | **~440 ms** sem conteúdo |
| Contagem dos números (`CountUp`) | mola 70/18 | ~690 ms |
| Rosca (`Donut`) | mola 60/16 | ~660 ms |
| Barras de classe, limite, meta de renda, objetivos | mola 80/18 (+250 ms de atraso no pedaço dourado) | ~640–900 ms |
| Barras do mês a mês | mola 90/18 + 25 ms por barra + 200 ms | até ~1 s |
| Linha do gráfico de desempenho | mola 70/20 | ~720 ms |
| Cartões do plano | cascata de 60 ms, mola 260/24 | ~550 ms no último |
| Rosca antes → depois no plano | espera fixa de 650 ms | 650 ms + mola |
| Folha | mola 320/30 | ~300 ms |
| Hover e cor no CSS | 0,2–0,4 s soltos em cada arquivo | — |

## 2. Princípios

1. **Largura vira colunas, não espaço em branco.** O conteúdo vai até 1680 px;
   a partir de ~1000 px de conteúdo, as telas usam 2 ou 3 colunas.
2. **Acima da dobra fica o que responde a pergunta da tela** e o resumo de tudo
   o que está embaixo (números lado a lado, contagens, estado).
3. **Uma linha por item** nas listas longas (tabela compacta com estado). O
   detalhe de um item vai para a folha, para um ⓘ ou para um recolher.
4. **Explicação é sob demanda.** Texto que se lê uma vez vira ⓘ (§ 5). Fica à
   vista só o que muda a decisão: o número, o estado, a ação. Duas exceções,
   em [design.md](design.md) § "Explicações no lugar": o termo do glossário
   leva uma marca discreta no próprio texto, e a análise leva o "como ler" à
   vista (que a pessoa desliga uma vez para todas as telas).
5. **Menos moldura.** Um título por bloco (sem eyebrow + título + subtítulo),
   recheio de 16 px, sem cartão dentro de cartão quando uma linha resolve.
6. **O vidro, a aurora, o prumo e o dourado ficam.** O minimalismo é de
   conteúdo, não de identidade.
7. **Rápido.** Nada que a pessoa espera passa de ~300 ms (§ 6).
8. **Nada se perde para quem usa leitor de tela ou teclado**: tabela é
   `<table>`, estado é texto, ⓘ tem nome, recolher é `<details>`.

## 3. Grade e casca

### Larguras

| Faixa da janela | Navegação | Margem lateral | Largura do conteúdo |
|---|---|---|---|
| < 960 px (celular, iPad em retrato estreito) | barra de abas embaixo, com as seis áreas principais e o nome de cada uma | 16 px | toda |
| 960–1599 px (iPad deitado, notebook, 1440) | **trilho estreito, 84 px**: ícone com o nome embaixo | 16 px, vão de 20 px | toda (1440 → ~1300 px) |
| ≥ 1600 px (monitor largo) | trilho de 208 px, nome ao lado do ícone, e-mail e versão | 24 px, vão de 28 px | até **1680 px** (`--content-max`) |

- O trilho estreito devolve 168 px ao conteúdo em 1440 px e cabe no iPad
  deitado; o nome continua visível (11 px) sob cada ícone, e o olho e o tema
  ficam só com o ícone (o nome acessível não muda). O trilho e o item quase não
  têm recheio (74 px por item): "Desempenho", o nome mais largo, cabe inteiro, sem
  reticências. Cada item tem 48 px de altura; até 950 px de janela, 44 px; até
  885 px, 40 px, com a moldura mais justa. As doze áreas ficam à vista de 768 px
  de altura para cima, e abaixo disso a lista rola por dentro. No trilho largo, os
  cortes são 985 e 885 px (medido a 960, 1024, 1440, 1600 e 1920 px de largura, de
  768 a 1080 px de altura: nenhuma rolagem).
- As páginas da área ficam numa linha de abas no alto do conteúdo (`SubNav`,
  44 px): é a única altura que a navegação em dois níveis custa à tela. No
  celular a linha quebra em vez de rolar de lado (até três linhas, em Planejar):
  o nome de toda página fica à vista.
- O conteúdo tem uma largura só, `--content-max` (`.main`), em toda tela e no
  esqueleto. Não depende do que está dentro: enquanto dependia
  (`.main:has(.page)`), o primeiro quadro saía na coluna antiga de 1100 px e a
  tela inteira pulava no seguinte (0,25 de deslocamento de layout a 1440 px).
- O que é fixo e centrado no conteúdo (o "Já comprei") usa
  `--content-center-x`, que já desconta o trilho.

### Grade (`<Grid>`, `.grid`)

A grade responde à largura **do conteúdo** (container query em `.page`,
`.panel` e `.sheet__body`), não à da janela: a seção de Ajustes com lista
lateral, uma coluna de 1/3 ou uma folha larga mudam a largura disponível e a
grade acompanha sem media query por tela.

| `cols` | < 640 px de conteúdo | 640–999 px | ≥ 1000 px |
|---|---|---|---|
| `2` | 1 coluna | 2 | 2 |
| `3` | 1 | 2 | 3 |
| `4` | 1 | 2 | 4 |
| `main-aside` / `aside-main` | 1 | 1 | 2/3 + 1/3 |
| `auto` (`minWidth`, padrão 260 px) | quantas couberem | | |

`.span-2` ocupa duas colunas (a partir de 640 px) e `.span-full` a linha
inteira. `alignStart` alinha os cartões no topo em vez de esticar.

### Celular e iPad

- Celular continua celular: uma coluna, barra de abas, folha que sobe de
  baixo. O ganho no celular vem do texto que vira ⓘ, das tabelas compactas (que
  empilham abaixo de 560 px em duas colunas iguais, com o nome da coluna acima
  de cada valor e tudo à esquerda) e dos
  recolheres — a meta é **metade da altura** de hoje nas telas longas.
- A barra de abas traz as seis áreas principais (Início, Aportar, Carteira,
  Renda, Agenda e Tudo), todas com o nome à vista; cada aba tem a largura do
  próprio nome, nunca menos que 44 px, e reparte o que sobra. As outras áreas se
  alcançam por "Tudo" ([design.md](design.md), § "Navegação"). Os seis nomes cabem
  inteiros de 320 px para cima.
- iPad em retrato (1024 px): trilho estreito e 2 colunas onde a grade pede.
  iPad deitado (1366 px): 3 colunas nas grades de 3.
- Alvos de toque seguem ≥ 44 px (o ⓘ tem 16 px à vista e 44 px de alvo).

## 4. Espaço e densidade

Tokens em `styles/tokens.css`:

- **Escala de 4 px:** `--space-1` (4) `-2` (8) `-3` (12) `-4` (16) `-5` (20)
  `-6` (24) `-8` (32). Tela redesenhada usa só estes passos.
- **Painel:** recheio `--pad-panel` 16 px (`--pad-panel-compact` 12 px); vão
  entre painéis `--gap-grid` 12 px; vão entre blocos da página
  `--gap-stack` 12 px. (Antes: 18–22 px de recheio e 18 px de vão.)
- **Linha de tabela** `--row-height` 40 px; com botão na linha, `--touch` 44 px.
- **Texto:** `--text-2xs` 0,7 rem, `-xs` 0,75, `-sm` 0,85, `-md` 0,92,
  `-lg` 1,05. Título de tela ~1,35–1,7 rem (antes até 2,3 rem); título de
  painel 1 rem.
- **Menos molduras e títulos:** o cabeçalho da tela é uma linha (título + ⓘ +
  ações); o eyebrow só onde ajuda a se localizar (Ajustes); painel tem um
  título, sem subtítulo; números dentro de painel ficam em fundo afundado, sem
  borda (`StatStrip inset`).

## 5. Tooltip, recolher ou folha

| Use | Quando | Exemplo |
|---|---|---|
| **ⓘ toggletip** (`InfoTip`, `Toggletip`) | Explicação de uma a três frases, que a pessoa lê uma vez: como se calcula, de onde vem, o que um termo quer dizer, a ressalva fixa. Nunca o único lugar de um número ou de uma ação. | "Renda dos últimos 12 meses ÷ o que você pagou", a fórmula do Bazin, "Hoje é parcial", o porquê de uma regra, a nota de que o índice saiu até tal data. |
| **Recolher** (`Disclosure`, `<details>`) | Só ajuste em linha e detalhe por linha (docs/design.md, "Recolher, cortar ou apagar conta como tirar"). Fechado, a frase diz o que tem dentro e quantos. | "De onde vem esse caixa", cada mês de "Como cada mês foi apurado", a linha de cada FII nas Referências de preço. |
| **Folha** (`Sheet`) | Editar, confirmar, um formulário, ou o detalhe inteiro de um item (que tem as próprias seções). | Ativo, lançar provento, objetivo, definir teto. |
| **Termo** (`Term`) | A sigla ou o jargão do rótulo, do cabeçalho de coluna ou do subtítulo: o que é e como ler, pelo glossário. Uma vez por bloco, nunca em cada valor. | "P/VP", "DY 12m", "a.a.", "p.p.", "Volatilidade". |
| **Como ler** (`HowToRead`) | A leitura de uma análise: o que o número da pessoa significa, o que se mede e como ler a escala. À vista, embaixo do gráfico. | Os painéis do Risco. |
| **À vista** | O número que responde a pergunta, o estado (ok / ponto a ver / sem dado), a ação principal, e o aviso que muda a decisão (o de responsabilidade do imposto fica à vista, mas em uma linha, com o resto no ⓘ). | |

Regras do toggletip:

- O gatilho tem nome próprio, que já diz o que ele explica ("Como se calcula o
  yield on cost"); num chip, o nome leva o veredito ("Bazin R$ 9,50: não
  aprova").
- Abre no toque (iPad), no foco e no mouse; fecha com Esc, tocando fora ou
  saindo do foco. O texto entra numa região `role="status"`.
- Abre em cima (`placement="top"`, padrão) e vira para baixo se não couber;
  desloca-se para dentro da janela nas bordas. `align`: `center` (padrão),
  `start`, `end` ou `stretch` (largura do bloco posicionado mais próximo, para
  cartões que cortam o que passa da borda).
- Com o olho fechado, todo R$ dentro do balão passa por `useMoney()`, como no
  resto.

## 6. Movimento

Tokens em `lib/motion.ts` (motion) e `styles/tokens.css` (CSS), com um teste
que confere que os dois lados batem e que tudo é rápido. O sistema inteiro —
as duas famílias (resposta e entrada de gráfico), as primitivas e os efeitos
de gráfico — está em [design.md](design.md), "Movimento" e "Efeitos de
gráfico"; aqui ficam os números da resposta:

| Token | Valor | Para |
|---|---|---|
| `DURATION.instant` / `--dur-instant` | 90 ms | pressão, saída de tela |
| `DURATION.fast` / `--dur-fast` | 140 ms | hover, cor, toggletip, recolher |
| `DURATION.base` / `--dur-base` | 200 ms | entrada de tela, folha, bloco |
| `DURATION.slow` / `--dur-slow` | 280 ms | barras, roscas, linhas |
| `SPRING.snappy` | 520/40 (~0,2 s) | alternâncias, indicador da navegação, nota que vira |
| `SPRING.enter` | 420/36 (~0,22 s) | folha, aviso, cartão que entra |
| `SPRING.value` | 190/27 (~0,3 s) | barras, roscas, contadores, linha do gráfico |
| `SPRING.magnet` | 320/24 | botão magnético |
| `STAGGER` / `--stagger` | 30 ms, teto de 8 itens (`STAGGER_MAX`, `--stagger-max`) | cascata de listas e de marcas de gráfico |
| `CHART.draw` / `--chart-dur-draw` | 480 ms | a linha que se desenha, a rosca que varre |
| `CHART.grow` / `--chart-dur-grow` | 360 ms | a barra que cresce do zero |
| `CHART.pop` / `--chart-dur-pop` | 280 ms | a bolha e a célula que surgem |
| `EASE_IN_OUT` / `--ease-in-out` | (0,65, 0, 0,35, 1) | o que se move dentro da tela |
| `EASE_OUT` / `--ease-out` | (0,22, 1, 0,36, 1) | o que entra |
| `EASE_IN` / `--ease-in` | (0,4, 0, 1, 1) | o que sai |

Já aplicado na etapa 1 em todo o app: troca de tela 90 + 200 ms (antes 440),
contadores, roscas e barras ~0,3 s (antes 0,6–1 s), folha ~0,22 s, cascata do
plano 30 ms, rosca antes → depois em 400 ms (antes 650), todo `transition` do
CSS por token. Ficam de fora, por serem ambiente ou identidade: a aurora, o
prumo balançando enquanto calcula, o brilho do esqueleto, o pulso do "Ao vivo"
e o lampejo de 1,6 s do preço (que diz o sentido).

`prefers-reduced-motion`: `MotionConfig reducedMotion="user"` e a regra
global de `base.css` (que zera duração e atraso) continuam valendo; marca que
o `motion` anima por atributo (largura, traço, recorte) usa `useEntrance`
para nascer no estado final. Tela nova não precisa fazer nada além de usar os
tokens e as primitivas.

## 7. As telas

Meta de altura em 1440×900, com a carteira fictícia da demonstração. "Sobe"
é o que passa a ficar acima da dobra; "ⓘ" é o texto que sai da tela para um
toggletip.

### 7.1 Aportar (grupo 1)

```
┌ Aportar ──────────────────────────────────────────────── [Já comprei] ┐
│┌ Quanto você vai aportar? ┐ ┌ Compre 4 ativos ─────────────────────────┐│
││ R$ 6.000,00              │ │ Investe R$ 5.947 · Troco R$ 52 · Renda   ││
││ + R$ 812 em caixa Incluir│ │ +~R$ 34/mês ⓘ                            ││
││ [500][1.000][2.000][5mil]│ │┌ITSA4──────┐┌BTLG11─────┐┌TRXF11────┐┌BTC─┐││
││ [Calcular]               │ ││R$ 2.721   ││R$ 756     ││R$ 914    ││... │││
││ ▸ De onde vem esse caixa │ ││243 × 11,20││8 × 94,55  ││17 × 53,81│└────┘││
│└──────────────────────────┘ ││✗Bazin ✓Gr.││✓Bazin ✓Gr.││✗Graham   │      ││
│                             │└───────────┘└───────────┘└──────────┘      ││
│                             └──────────────────────────────────────────┘│
│┌ Avisos (2) ─────────────────┐┌ Carteira depois ──┐┌ Seus objetivos ─────┐│
││⚠ Ações Int. sem ativo  + Adic││ rosca  barras     ││ 25,6% da meta ⓘ    ││
││⚠ HGLG11 acima do teto Abrir →││                   ││ fev/2031           ││
│└─────────────────────────────┘└───────────────────┘└────────────────────┘│
```

- Desktop: `Grid cols="aside-main"`: o campo à esquerda (1/3, compacto, o prumo
  pequeno), o resultado à direita (2/3). Antes do primeiro cálculo, o campo
  fica centrado como hoje.
- A manchete vira uma `StatStrip`: ativos, investido, troco e a renda que o
  aporte soma (o "estimativa" e a frase "sua renda vai de X para Y" no ⓘ).
- Cartões do plano em `Grid cols="auto" minWidth="200px"`, mais baixos: valor,
  "cotas × preço", a renda do cartão em uma linha curta; as referências sem teto
  continuam em chips (já com a explicação no ⓘ).
- Avisos num painel só, uma linha por aviso com a ação à direita.
- "A carteira depois do aporte" e "Seus objetivos" lado a lado; as premissas
  dos objetivos e "a data é uma estimativa…" vão para o ⓘ.
- "Já comprei": no desktop, no cabeçalho do resultado (sem o espaço vazio de
  hoje); no celular, continua flutuante.
- **Meta:** ≤ 1,2 tela com plano (antes 2,2); celular ≤ 2,5 (antes 4,1).

**Como ficou (grupo 1, medido em 1440×900 e demais larguras):**

- Com plano: 1,02 tela em 1440×900, 1920×1080 e iPad deitado; 1,02–1,05 no iPad em
  pé; celular 2,48 (antes 2,20 / 1,83 / 2,11 / 1,71 / 4,14). Tudo cabe acima da
  dobra no desktop; 1,0 é o piso da casca (a página nunca é menor que a janela).
- A região `Resultado do aporte` virou `display: contents` dentro da grade da
  tela: o painel "Compre N ativos" fica ao lado do campo e os painéis de avisos,
  carteira depois e objetivos ocupam a linha de baixo. Uma região só, porque
  testes de outros grupos (`privacy.test`, `IncomePrivacy.test`) procuram os
  avisos e a frase da renda dentro dela.
- **Desvio do plano:** a manchete não virou `StatStrip`. A frase "com R$ X · troco
  de R$ Y" e a frase da renda ("Este aporte soma ~R$ …/mês: sua renda vai de A
  para B") seguem escritas, porque `privacy.test.tsx` (congelado) e
  `IncomePrivacy.test.tsx` (grupo 3) as conferem por texto. Se quem integra
  atualizar esses dois testes, a faixa de números e o ⓘ da renda cabem sem custo.
- O "Já comprei" fica fora do painel de vidro (o `backdrop-filter` prenderia a doca
  fixa do celular dentro dele): posição absoluta no canto do painel no desktop,
  fixa no rodapé abaixo de 960 px.
- Em painel estreito (< 460 px) a rosca de antes/depois some: as barras já são
  `meter` com o antes e o depois por extenso. Cartões do plano: dois por linha
  no celular.
- Premissas dos objetivos no plano: ⓘ por objetivo; a frase da data passou a dizer
  "No ritmo das premissas" (valia "da conta abaixo", e abaixo deixou de haver conta).

**Revisão do Aportar (frente aporte-comprei).** A pessoa pediu outra ordem e um
"Comprei" por ativo; este desenho **substitui** o da caixa acima.

```
┌ Aportar ────────────────────────────────────────────────────────────────┐
│┌ Quanto você vai aportar? ┐ ┌ A carteira depois do aporte  [Antes|Depois]┐│
││ R$ 6.000,00              │ │ rosca   Ações Nac.  ▬▬▬│▬   Fundos Imob. ▬││
││ + R$ 812 em caixa Incluir│ │         Ações Int.  ▬▬▬│▬   Cripto      ▬││
││ [500][1.000][2.000][5mil]│ │         Renda Fixa  ▬▬▬│▬                 ││
││ [Calcular]               │ └─────────────────────────────────────────────┘│
│└──────────────────────────┘                                                │
│┌ Compre 4 ativos ──────────────────────────────── [Registrar 4 comprados] ┐│
││ com R$ 5.947,92 · troco de R$ 52,08        4 de 4 marcados · [atalho]    ││
││┌ITSA4────┐┌BTLG11───┐┌TRXF11───┐┌BTC──────┐   (quebra quando não cabe)    ││
│││R$ 56,00 ││R$ 756,40││R$ 914,77││R$1.555  │                               ││
│││✓ Comprado││✓ Comprado││...                                              ││
│││Plano: 243││[Editar][Desfazer]                                            ││
││└─────────┘└─────────┘└─────────┘└─────────┘                               ││
│└───────────────────────────────────────────────────────────────────────────┘│
│┌ Avisos (2) ──────────────────┐ ┌ Seus objetivos ────────────────────────┐ │
```

- **Linha de cima:** `Grid cols="aside-main"` com o campo (1/3) e a carteira
  (2/3), de altura igual. A carteira é um painel só, `BalancePanel`, que serve
  aos dois estados.
- **Antes do cálculo:** o painel mostra a carteira **de hoje** (barras com a
  meta, rosca, sem Antes/Depois). Decisão: em vez de um espaço vazio ou de
  centralizar o campo, mostrar o ponto de partida mantém o campo no mesmo lugar e
  tamanho quando o plano chega (nada pula), custa zero clique e responde ao que
  a pessoa se pergunta enquanto decide o valor. Sem nenhuma classe com meta ou
  valor, o campo volta a ficar centrado e sozinho.
- **Com o plano:** o mesmo painel vira Antes/Depois (nasce no "antes" e
  escorrega para o "depois" em 400 ms; um toque no Antes ou no Depois antes
  disso cancela o escorregão). Painel ≥ 620 px: as barras em duas colunas.
- **Embaixo, na largura inteira:** "Compre N ativos", os cartões em
  `Grid cols="auto" minWidth="200px"` com `auto-fill` (uma linha até onde couber;
  poucos ativos não esticam), depois Avisos e Objetivos lado a lado.
- **Uma coluna só** (< 1000 px de conteúdo): o DOM segue a ordem do desktop
  (campo, carteira, plano, avisos) e vale também aqui, sem `order` no CSS: a
  carteira (hoje, ou depois do aporte) fica logo abaixo do campo, depois "Compre
  N ativos", depois Avisos e Objetivos. Leitura, tab e tela andam juntas.
- **"Comprei" por ativo:** botão em cada cartão → folha pequena (`BoughtSheet`,
  quantidade + preço) → cartão marcado ("✓ Comprado: …", "Plano: …" se
  diferente) com Editar/Desfazer. "Registrar N comprados" no canto do painel (flutua
  no rodapé abaixo de 960 px) → conferência (`ContributionSheet`) → um
  `POST /contributions` só com os marcados. Detalhes em docs/design.md, Aportar.
- **Folha:** `Sheet` guarda quem tinha o foco ao abrir num efeito de layout, antes
  dos efeitos do conteúdo; um campo com `focusOnMount` dentro da folha rodava antes
  e se passava por "quem abriu", e o foco não voltava ao botão ao fechar.
- **Defeito do "R$ 0,00" dourado:** o campo do valor ganha foco na abertura e
  `MoneyInput` selecionava o texto inteiro, para o próximo dígito substituir o
  valor; o `::selection` do app é o dourado cheio (`base.css`), então o zero
  aparecia como um bloco de seleção. Correção: com o valor zerado não há o que
  substituir, o cursor vai para o fim (o dígito entra como centavo, igual) e
  nada é selecionado; com valor, a seleção segue (o próximo dígito começa um
  valor novo), mas no campo de dinheiro ela é um véu dourado de 28% com o texto
  na cor própria (`.money-field__input::selection`), nos dois temas.

**Medido (demonstração, plano de R$ 6.000 com o caixa incluído, 4 ativos):**

| Aportar | 1440×900 | 1920×1080 | iPad 1366×1024 | iPad 1024×1366 | Celular 390×844 |
|---|---|---|---|---|---|
| Vazio (carteira de hoje ao lado) | 1,02 | 1,01 | 1,02 | 1,01 | 1,03 |
| Com plano | 1,23 | 1,01 | 1,10 | 1,01 | 2,64 |
| Com os 4 marcados | 1,25 | 1,02 | 1,12 | 1,01 | 2,62 |

O desktop passou de 1,02 (desenho do grupo 1) para 1,23 porque os cartões agora
têm o botão e ocupam a largura inteira, embaixo da carteira, como a pessoa
pediu; a meta pedida era ~1,2. No celular o botão de cada cartão custa ~0,15 tela
(2,48 → 2,64). Nenhuma rolagem lateral em nenhuma largura.

### 7.2 Ajustes › Metas, Critérios e Objetivos (grupo 1)

- **Metas:** perfis prontos numa linha de botões segmentados (a descrição de
  cada perfil no ⓘ); os sete controles em `Grid cols={2}` dentro de um painel;
  à direita (`main-aside`) o anel de soma, a rosca, Equilibrar/Salvar e o
  **Limite por ativo** (o texto longo do limite no ⓘ). Meta ≤ 1,0 (antes 1,44).
- **Critérios:** o parágrafo de abertura vira ⓘ; as duas listas como hoje
  (já lado a lado). Meta ≤ 1,0 em 1440 e −30% no celular.
- **Objetivos:** cartões em `Grid cols="auto" minWidth="340px"` (a curva
  projetada precisa da largura); as premissas ficam à vista (é a regra da tela:
  nenhuma data sem a conta), numa lista de definição compacta, rótulo e número
  numa linha, a origem no ⓘ. Medido depois da projeção (onda 3): 1,2 tela em
  1440 com três objetivos ativos e um concluído; sem rolagem lateral em 1440 e
  390, claro e escuro.

**Como ficou (grupo 1):** Metas, Critérios e Objetivos ficam em 1,01–1,02 tela
nas quatro larguras largas (o piso da casca) e, no celular, 2,01 / 1,84 / 1,10
(antes 2,77 / 2,13 / 1,36). Metas: os perfis prontos vão para o cabeçalho da
tela (botões segmentados, descrições no ⓘ); sliders em duas colunas; à direita
o anel de soma e a rosca lado a lado, e o Limite por ativo. Objetivos: o título
leva uma linha com o link da Renda e o resto no ⓘ; cartões em `Grid auto`
320 px. Medida com a casca de Ajustes antiga (a lista de seções ainda em duas
linhas de pílulas, do grupo 4).

### 7.3 Carteira e folhas do ativo (grupo 2)

```
┌ Carteira ─────────────────────────────────────────────────── [+ Ativo] ┐
│ Patrimônio R$ 120.132 ●Ao vivo │ Lucro total +R$ 3.120 ⓘ │ 2 abaixo do  │
│ (StatStrip)                    │                         │ ideal │ Análise: 13 →│
│┌ Ações Nacionais 23,3% · meta 30% ▬▬▬▬▬▬|▬ ─────────┐┌ Por classe ─────┐│
││ Ativo   Qtd·Preço·PM      Valor   Rent.  % classe/ideal  Nota││ rosca + legenda ││
││ ITSA4   2.500·11,20·10,00 28.000  +12,0%  ▬▬| 100/100   3   │└─────────────────┘│
│└───────────────────────────────────────────────────────┘┌ Setores (Ações)─┐│
│┌ Fundos Imobiliários 5,4% · meta 10% ──────────────────┐│ barras de setor ││
││ KNRI11 …  ↓ abaixo do ideal                            │└─────────────────┘│
││ HGLG11 …                                               │┌ Histórico ──────┐│
│└───────────────────────────────────────────────────────┘│ (recolhido)     ││
│ Sem meta e sem ativo: [+ REITs] [+ RF Internacional]     └─────────────────┘│
```

- Topo: `StatStrip` com patrimônio (e o selo ao vivo), resultado do dia (R$ e
  % desde o fechamento anterior, `docs/painel.md`), lucro total (as três
  parcelas no ⓘ, "parcial" escrito), "N abaixo do ideal" e o resumo da Análise
  ("13 pontos a ver", link).
- `Grid cols="main-aside"`: à esquerda, um painel por classe com o cabeçalho de
  uma linha (nome, %, meta, a barra com o prumo) e uma `DataTable` dos ativos:
  ativo (botão que abre a folha), quantidade · preço · PM (`wideOnly`), valor,
  rentabilidade com sinal, % da classe × ideal (a barra fina na célula) com o
  selo "↓ abaixo do ideal"/"⚠ acima do teto", nota. À direita: a rosca por
  classe, as roscas por setor (saem de dentro da classe), o histórico de
  aportes recolhido.
- Classes sem ativo numa linha de chips (como hoje "Sem meta e sem ativo").
- **Folha do ativo** `size="wide"`: duas colunas no desktop — à esquerda hoje,
  quantidade, preço manual, teto, IR, checklist ou nota; à direita Lançamentos
  e Fundamentos. Dicas sob os campos viram ⓘ ("Mudar aqui grava um ajuste…",
  o texto do teto, o do IR). O checklist em linhas compactas (pergunta +
  sim/não à direita). A folha do checklist (aberta do plano) segue o mesmo
  desenho.
- **Ajustes › Importar da B3** (também deste grupo): o passo a passo vira
  lista numerada curta com o resto no ⓘ; a prévia usa `DataTable` com
  `StatusPill` na situação ("entra", "já existe", "conflito"); a conferência
  continua em blocos (é formulário).
- **Meta:** Carteira ≤ 1,3 (antes 3,0); celular ≤ 2,5 (antes 4,1). Folha do
  ativo ≤ 1,2 no desktop (antes 1,9–2,4).

**Depois (grupo 2, feito).** Medido pelo grupo no modo de demonstração, em
telas (altura da página ÷ altura da janela; 1,01 é o piso da casca):

| Tela | 1440×900 | 1920×1080 | iPad 1366×1024 | iPad 1024×1366 | Celular 390×844 |
|---|---|---|---|---|---|
| Carteira (antes 3,01 / 2,51 / 2,64 / 2,02 / 4,05) | 1,19 | 1,01 | 1,10 | 1,13 | 2,47 |
| Ajustes › Importar da B3, antes de ler (antes 1,03 / 1,02 / 1,02 / 1,02 / 1,71) | 1,02 | 1,01 | 1,02 | 1,01 | 1,25 |

Folhas (conteúdo ÷ altura da folha; antes entre parênteses):

| Folha | Desktop e iPad deitado (1366–1920) | iPad 1024×1366 | Celular |
|---|---|---|---|
| Ativo, ação (1,82–1,89) | 1,00 | 1,00 | 1,71 (antes 2,31) |
| Ativo, FII (2,31–2,40) | 1,13–1,17 | 1,14 | 2,04 (antes 2,89) |
| Checklist aberta do plano (2,36–2,45) | 1,13–1,17 | 1,14 | 2,13 (antes 2,98) |
| Novo ativo | 1,00 | 1,00 | 1,00 |

O que mudou:

- **Carteira:** a faixa de números (patrimônio com o selo ao vivo, lucro total
  com as três parcelas no ⓘ, "abaixo do ideal" e o resumo da Análise) em três ou
  duas colunas conforme a largura; um painel por classe com a barra e o prumo no
  cabeçalho e uma `DataTable` dos ativos; à direita a rosca por classe, os
  setores e o histórico de aportes recolhido. Quando a grade vira uma coluna, os
  painéis laterais ficam lado a lado e o setor vira recolher só no celular.
- **Folha do ativo** em duas colunas (`size="wide"`), dicas em ⓘ e o checklist em
  linhas compactas; a folha do checklist segue o mesmo desenho. Ação: 1,0 (cabe
  sem rolar por dentro); FII e checklist: 1,13–1,17 (meta 1,2).
- **Importar da B3:** passo a passo curto com os limites num recolher, os
  números da prévia em faixas e a tabela por ativo em `DataTable` com
  `StatusPill` na situação.
- Em `components/`: nada foi alterado pelo grupo.

### 7.4 Renda, Desempenho, Proventos automáticos e Impostos (grupo 3)

**Renda**

```
┌ Renda ⓘ ─────────────────────────────────────────── [Lançar provento] ┐
│┌ Meta de renda ───────────┐ Recebido 12m │ Média/mês │ A receber │ YoC ⓘ│
││ R$ 97,91/mês ▬▬▬──── 20% │ (StatStrip)                                 │
│└──────────────────────────┘                                             │
│┌ Mês a mês (220 px) ──────────────────────┐┌ Próximos pagamentos ──────┐│
││ ▮ ▮   ▮ ▮   ▮ ▮   ▮ ▨                     ││ 30/11 KNRI11 Rend. R$ 90 ││
│└──────────────────────────────────────────┘│ Eventos da B3            ││
│┌ Quem pagou ───────────┐┌ Ano por mês ─────┴──────────────────────────┐│
││ rosca + tabela (YoC)  ││ tabela compacta                              ││
│└───────────────────────┘└──────────────────────────────────────────────┘│
│ ▸ Estimativa da carteira de hoje (~R$ 410/mês)  ▸ Proventos lançados (N) │
```

- Parágrafo da tela, "Média do que você recebeu…", a conta do yield on cost, o
  aviso da estimativa: ⓘ. O "estimativa" continua escrito onde o número é
  estimado (a regra da tela).
- Meta ≤ 1,2 (antes 2,6); celular ≤ 2,0 (antes 3,4).

**Desempenho**

- Período nos botões do cabeçalho (`actions`); `StatStrip`: 12 meses, desde o
  início (a frase do CDI no detalhe de cada um), patrimônio, aplicado, ganho,
  proventos. Os dois gráficos lado a lado (`Grid cols={2}`), 240–260 px de
  altura; "Mês a mês" embaixo, inteiro. As notas (o ganho é o do preço, hoje é
  parcial, até quando cada índice saiu) viram ⓘ no título de cada gráfico.
- Meta ≤ 1,0 (antes 1,84).
- **Onda 3 (frente desempenho):** "Patrimônio × aportado" no lugar de
  "Patrimônio no tempo" (a ponte do período em `StatStrip inset`), e uma
  segunda linha `Grid cols="aside-main"` com **Por classe** e **Ano a ano** (o
  antigo "Mês a mês"). Medido no modo de demonstração (12 meses; Tudo +
  Acumulado + IFIX; 5 anos + IPCA), temas claro e escuro: 1920×1080 1,16
  tela, 1440×900 1,35–1,47, iPad 1024×1366 1,24, celular 390×844 3,33–3,35
  (antes 1,01 / 1,02 / 1,01 / 1,86: são dois painéis novos). Os gráficos foram
  conferidos em 1920 com a revelação por recorte (`a38adde`): linha inteira e
  tracejado visível. Nenhuma rolagem lateral de página; no desktop
  e no iPad nenhum bloco rola de lado (o acumulado tem uma casa decimal para a
  tabela caber em 1024); no celular só a tabela do ano a ano rola por dentro,
  como a de antes. Nenhum texto passa da borda do painel.

**Ajustes › Proventos automáticos**: os três cartões em `Grid cols={3}`;
"Como funciona" (seis linhas) recolhido ou no ⓘ. Meta ≤ 1,0, celular −40%.

**Ajustes › Impostos**

- O aviso de responsabilidade fica à vista em **uma linha** (o resto no ⓘ).
- `Grid cols="main-aside"`: à esquerda os meses numa `DataTable` (situação com
  `StatusPill`: "A pagar", "Em atraso", "Pago"; marcar como pago e "Multa e
  juros" por botão na linha) e, embaixo, o prejuízo a compensar mês a mês; à
  direita o ano (chips), o isentômetro e o saldo de antes do Prumo.
- Declaração em `Grid cols={2}`: Bens e Direitos (tabela com "Copiar" na linha)
  e rendimentos (tabelas por código), e os rendimentos por fonte pagadora em
  largura inteira. "Como cada mês foi apurado", "O que o Prumo não calculou" e
  "O que o Prumo cobre" ficam recolhidos, com a contagem.
- Os "Pontos a confirmar com contador" continuam ao lado do número que mexem,
  mas como ⓘ azul (o padrão da tela), não caixa de três linhas.
- Meta ≤ 2,0 (antes 4,3).

**Depois (grupo 3, feito).** Medido no modo de demonstração, em telas (altura
da página ÷ altura da janela; 1,02 é o piso da casca, que nunca é menor que a
janela):

| Tela | 1440×900 | 1920×1080 | iPad 1366×1024 | iPad 1024×1366 | Celular 390×844 |
|---|---|---|---|---|---|
| Renda (antes 2,61 / 2,17 / 2,28 / 1,61 / 3,42) | 1,23 | 1,02 | 1,08 | 1,16 | 2,27 |
| Desempenho (antes 1,84 / 1,53 / 1,62 / 1,27 / 2,74) | 1,02 | 1,01 | 1,02 | 1,01 | 1,86 |
| Ajustes › Impostos (antes 4,30 / 3,58 / 3,82 / 3,10 / 6,38) | 1,81 | 1,40 | 1,63 | 1,79 | 4,66 |
| Ajustes › Proventos automáticos (antes 1,03 / 1,02 / 1,02 / 1,02 / 1,91) | 1,02 | 1,01 | 1,02 | 1,01 | 1,11 |

As folhas de lançar provento e de meta de renda não mudaram (1,0; 1,18 no
celular na de provento).

O que mudou, e onde o desenho do plano foi outro:

- **Renda:** a meta e os quatro números (o yield on cost é um deles, com a
  conta no ⓘ) lado a lado no topo; o mês a mês e o "Quem pagou" na coluna de 2/3
  e, na de 1/3, próximos pagamentos, eventos da B3 e estimativa; Ano por mês em
  largura inteira e Proventos lançados recolhido. **Desvio:** a estimativa
  fica à vista (e não recolhida) porque o número dela é o que a tela diz; e as
  barras se desenham na largura real do painel, com a barra limitada a 48 px.
  No celular a rosca de "Quem pagou" sai (a lista já diz o nome, o valor e a
  parte): 2,27 telas, acima da meta de 2,0.
- **Desempenho:** período nos botões do cabeçalho, seis números numa faixa,
  patrimônio e rentabilidade lado a lado (196 px de gráfico, 270 px a partir de
  1500 px de conteúdo), Mês a mês embaixo.
- **Impostos:** 1,81 em 1440×900 (meta 2,0). **Desvio:** o isentômetro, o saldo
  de antes e os recolheres "O que o Prumo não calculou" e "O que o Prumo cobre"
  (antes "Nunca entra na conta") ficam na coluna da direita, ao lado dos meses, em vez de no fim da
  tela; "Como cada mês foi apurado" fica recolhido embaixo da declaração.
  No celular o mês sem movimento mostra só o nome: 4,66 telas.
  **Onda 3 (cobertura de IR):** a tabela dos meses ganhou a coluna do prejuízo
  a compensar (o cabeçalho quebra em duas linhas e, abaixo de 670 px, a linha
  do DARF quebra entre o código e o valor; empilhada, a situação toma a linha
  inteira), e a declaração junta os rendimentos numa tabela por fonte pagadora.
  Medido no modo de demonstração, nos dois temas, sem rolagem lateral nem texto
  cortado: 2,18 telas em 1440×900, 1,96 no iPad deitado, 1,92 em pé e 5,16 no
  celular (acima da meta de 2,0 no desktop: a tabela tem um dado a mais por
  mês, e a calculadora do atraso e o IR retido ficam em folha e no recolher).
  **Onda 4 (fichas do IRPF):** a declaração abre "Ficha a ficha" (cada campo
  do programa IRPF, em cartões de três colunas no desktop e uma no celular, o
  rótulo à esquerda e o valor com o "Copiar" à direita; o que o programa
  calcula numa tabela miúda). A página cresce com a carteira (um cartão por
  bem, por fonte pagadora e por mês com movimento): na demonstração, 6,07
  telas em 1440×900 e 14,5 no celular, nos dois temas, sem rolagem lateral
  da página nem texto cortado. É a ferramenta de preencher a declaração, aberta
  à vista como pede a regra de densidade; o "Resumo" (as tabelas de antes)
  fica no seletor do painel.
- **Proventos automáticos:** dois painéis lado a lado (a chave e os eventos em
  ações; desligado, só a chave, em largura inteira) e "Como funciona" recolhido,
  em vez de três painéis em `Grid cols={3}`.
- Em `components/`: nada foi alterado. Os arquivos novos são de `features/`
  (`income/FoldPanel` e os painéis de `tax/`).

**Renda, explorar (rodada depois da integração).** A pessoa pediu para
*explorar* "Quem pagou" e a estimativa, e achou um vazio enorme no meio da tela
(a rosca e a legenda ocupavam só o topo de um painel esticado até o fim da coluna
da direita). O desenho passou a ser:

```
┌ Quanto sua carteira paga? ⓘ ─────────────────────────── [Lançar provento] ┐
│ Meta de renda        │ Recebido 12m │ Média/mês │ A receber │ YoC ⓘ        │
│┌ Mês a mês ────────────────────────┐┌ Próximos pagamentos ┐ (mesma altura,│
││ barras                            ││ lista que rola      │  rola por     │
│└───────────────────────────────────┘└─────────────────────┘  dentro)      │
│┌ Quem pagou ───────────── [Filtro ✕]┐┌ Estimativa da carteira de hoje ────┐│
││ rosca   Pagador  Recebido % YoC    ││ ~R$ 2.052/mês   estimativa         ││
││ (hover) ▸ ALFA3 … ▸ Outros (19) →  ││ 5 maiores · Ver todos os 28 ativos ││
│└────────────────────────────────────┘└─────────────────────────────────────┘│
│ Ano por mês                                                                │
│ ▸ Proventos lançados (20)                                                  │
```

- **Altura constante entre os estados.** A tabela de "Quem pagou" tem altura
  fixa (20 rem) e rola por dentro: "Outros (19)" não empurra a página, não estica
  o painel ao lado e não deixa buraco nele. Os "Próximos pagamentos" tomam a
  altura do mês a mês (posição absoluta dentro do painel, que não conta na altura
  da linha) e rolam por dentro; abaixo de 1000 px de conteúdo (uma coluna) a lista
  tem no máximo 20 rem.
- **Quem pagou ao lado da estimativa**, na mesma linha (`Grid cols="main-aside"`,
  os dois painéis esticam à mesma altura). A estimativa mostra os cinco que mais
  rendem e abre a lista inteira numa folha (uma lista longa no painel o alongaria
  e abriria vazio no vizinho).
- **Entrar em Outros, filtrar por pagador e a rosca ao ponteiro**: ver
  `docs/design.md`, Renda, item 4. A rosca própria (`PayerDonut`) é da Renda; a
  `Donut` comum não mudou (`components/` congelado).
- **No celular** a rosca continua fora, e cada pagador é um bloco de duas linhas.
  O filtro por pagador age em Próximos pagamentos e em Proventos lançados.

Medido no modo de demonstração com 25 pagadores ("Outros (19)"), 14 pagamentos a
receber e 28 ativos na estimativa (`demo/demoIncome.ts`; o dado de antes só tinha
3 pagadores e 1 pagamento, por isso o 1,23 de cima). Telas (altura da página ÷
altura da janela), **antes → depois** com o mesmo dado:

| Renda | 1440×900 | 1920×1080 | iPad 1366×1024 | iPad 1024×1366 | Celular 390×844 |
|---|---|---|---|---|---|
| Quem pagou fechado | 1,83 → 1,48 | 1,53 → 1,23 | 1,61 → 1,30 | 1,80 → 1,62 | 3,45 → 3,11 |
| Dentro de "Outros (19)" | — → 1,48 | — → 1,23 | — → 1,30 | — → 1,63 | — → 3,17 |

Sem rolagem lateral da página em nenhuma largura. Em 1440×900 a linha de baixo
fecha com os dois painéis em ~425 px, sem vazio. Resta uma folga de ~35 px acima
e abaixo da rosca e da tabela quando o painel é mais alto que ela (o conteúdo fica
centrado).

**Renda, estimativa líquida (frente estimativa-liquida).** A estimativa passou
a mostrar o líquido do IR retido na fonte em destaque e o bruto ao lado, a fonte de cada
ativo, a média de até 5 anos e a marca "acima do habitual" (regra em
`docs/proventos-automaticos.md`, seção 9; desenho em `docs/design.md`, Renda,
item 5). O painel ficou assim:

```
┌ Estimativa da carteira de hoje ⓘ ─────────── estimativa ┐
│ ~R$ 2.052,40 por mês, líquido                            │
│ bruto ~R$ 2.133,80 por mês                               │
│ ⚠ ~R$ 331,20/mês de 3 ativos acima do habitual ⓘ         │
│ Ativo              Por mês          Média 5 anos         │
│ AL ALFA3 [B3]      ~R$ 130,00       ~R$ 123,50           │
│                    bruto R$ 144,44                       │
│ BR BRAV11 [B3]     ~R$ 125,80       ~R$ 69,89            │
│                                     (⚠ acima)            │
│ … (quatro linhas)                                        │
│ Ver todos os 28 ativos →                                 │
└──────────────────────────────────────────────────────────┘
```

- **Quatro linhas, não cinco.** Com o bruto embaixo do líquido e a linha de
  "acima do habitual", cinco linhas levavam o painel a 552 px em 1440×900, mais
  alto que o "Quem pagou" ao lado (que ganhava ~65 px vazios em cima e embaixo
  da rosca: o vazio que a rodada anterior tinha tirado). Com quatro, e a
  segunda linha de cada célula dentro da altura de linha de sempre (40 px,
  `padding-block` de 4 px só nas tabelas da estimativa), o painel fica em
  440 px.
- **A marca na coluna da média**, e não embaixo do código: assim a coluna do
  ativo tem uma linha só. No painel o texto visível é "acima" (o leitor de
  tela ouve "acima do habitual"; a linha do total diz por extenso); na folha,
  por extenso.
- **No celular** o ícone do ativo sai da tabela do painel (`@container` até
  380 px): sem isso as três colunas rolavam de lado dentro do painel.
- A folha "Estimativa por ativo" ganhou Por cota com o bruto embaixo e a Média
  5 anos; as colunas ficaram mais juntas (`padding-inline` de 8 px) para as
  cinco caberem sem rolar de lado.

Medido no modo de demonstração (`demo/demoIncome.ts`: 28 ativos, 3 acima do
habitual, 2 pelo Yahoo), com Playwright headless, altura da página ÷ altura da
janela, **antes → depois**:

| Renda | 1440×900 | 1920×1080 | iPad 1366×1024 | iPad 1024×1366 | Celular 390×844 |
|---|---|---|---|---|---|
| Página | 1,48 → 1,49 | 1,23 → 1,25 | 1,30 → 1,31 | 1,62 → 1,63 | 3,11 → 3,16 |
| Painel da estimativa (px) | ~425 → 440 | ~425 → 440 | → 440 | → 440 | → 463 |

Sem rolagem lateral da página, da tabela do painel nem da folha em nenhuma
largura, com os valores à mostra ou ocultos; com o olho fechado nenhum "R$"
seguido de número aparece na página nem na folha.

### 7.5 Análise e Ajustes › Análise, Alertas, casca de Ajustes (grupo 4)

**Análise**

```
┌ Análise da carteira ⓘ ─────────────────────────────── Ajustar as regras ┐
│┌ 13 pontos a ver ─┐┌ Diversificação ┐┌ Dividendos ┐┌ Rentab. ┐┌ Qualidade┐│
││ prumo · 26 regras││ 33,3%  ▬▬───    ││ 40%        ││ 66,7%   ││ 66,7%    ││
││ Perfil: Conserv. ││ 3 ok·6 ver·1 s/d││ …          ││ …       ││ …        ││
││ agora ▨▨▨▬ metas ││                 ││            ││         ││          ││
│└──────────────────┘└─────────────────┘└────────────┘└─────────┘└──────────┘│
│┌ Diversificação: pontos a ver ────────────────────────────────────────────┐│
││ Estado      Regra                              Agora   Limite  O que fazer││
││ ⚠ Ponto a ver Nenhum ativo acima de 15%          70,8%   15%    Aportar → ││
││   ▸ Tesouro IPCA+ 2035 70,76% · ITSA4 23,31% (achados recolhidos)         ││
││ ▸ 3 regras ok · 1 sem dado                                                ││
│└───────────────────────────────────────────────────────────────────────────┘│
│ (um painel por dimensão, em Grid cols={2} no ≥ 1000 px)                     │
│┌ Pontos de atenção ─┐┌ Destaques de 12 meses ┐┌ Referências de preço ⓘ ──┐│
││ ITSA4 ⚠ ROE 4,1%…  ││ Subiram / Caíram      ││ Ativo Bazin Graham Teto … ││
│└────────────────────┘└───────────────────────┘└───────────────────────────┘│
│ ▸ De onde vêm os dados                                                      │
```

- Primeira dobra: o veredito com o perfil de risco compacto (as duas barras
  finas, os percentuais escritos, os limiares no ⓘ) e os **quatro cartões de
  dimensão lado a lado** (`Grid cols={4}` ou `auto`): pontuação grande, o
  número exato em contagens ("3 ok · 6 a ver · 1 sem dado") e o `meter`.
- Regras numa `DataTable` por dimensão: `StatusPill`, a frase, Agora, Limite
  (ou o índice), "O que fazer" como link curto. A conta ("0% da carteira está
  no exterior") e o "O que fazer" por extenso vão para o ⓘ da linha; os
  achados de cada regra (os cartões `Finding`) ficam num recolher na própria
  linha, com o nome dos ativos à vista. As regras **ok, sem dado e desligadas**
  ficam num recolher "N regras ok · M sem dado" no fim de cada dimensão.
- Pontos de atenção, destaques e referências em `Grid cols={3}`; Referências
  numa `DataTable` (ativo, Bazin, Graham, pelas duas, seu teto, hoje, e o botão
  "Usar como teto" na linha). Os três parágrafos de fórmula e o aviso
  "referência pública" viram ⓘ no título do painel (o aviso continua escrito,
  em uma linha).
- "De onde vêm os dados" recolhido no fim.
- **Meta:** ≤ 3,0 telas (antes 11,2); celular ≤ 7 (antes 17).

**Ajustes › Análise**: as quatro dimensões em `Grid cols={2}`; cada regra numa
linha compacta (frase com o campo do limite, o interruptor à direita), o porquê
de cada uma no ⓘ. Meta ≤ 2,0 (antes 4,7).

**Ajustes › Alertas**: `Grid cols="main-aside"`: à esquerda Telegram e "O que
avisar" (linhas compactas, explicação no ⓘ); à direita "Quando e com quê" e o
exemplo do resumo. Meta ≤ 1,2 (antes 2,2).

**Casca de Ajustes** (`SettingsScreen`): a partir de 1000 px de conteúdo, a
lista das seções vira uma coluna à esquerda (180–200 px, fixa ao rolar) e a
seção ocupa o resto (`.page` em volta, para as grades das seções enxergarem a
largura certa). No celular, as pílulas numa linha só que rola de lado (hoje
quebram em 2–3 linhas).

**Depois (grupo 4, feito).** Medido no modo de demonstração, em telas (altura
da página ÷ altura da janela; 1,02 é o piso da casca):

| Tela | 1440×900 | 1920×1080 | iPad 1366×1024 | iPad 1024×1366 | Celular 390×844 |
|---|---|---|---|---|---|
| Análise (antes 11,16 / 9,30 / 9,90 / 7,85 / 17,25) | 2,76 | 2,25 | 2,50 | 2,27 | 6,40 |
| Ajustes › Análise (antes 4,70 / 3,92 / 4,16 / 3,69 / 8,78) | 1,61 | 1,24 | 1,47 | 1,30 | 4,49 |
| Ajustes › Alertas (antes 2,18 / 1,82 / 1,99 / 1,60 / 3,65) | 1,02 | 1,01 | 1,02 | 1,01 | 2,25 |

A folha de teto (aberta da tabela de referências) segue em 1,0 (ver § 7.6, onde
ela virou a escolha do teto).

O que mudou, e onde o desenho foi outro:

- **Análise, primeira dobra:** o veredito com o perfil de risco compacto (os
  limiares no ⓘ) à esquerda e as quatro pontuações em **2 × 2** ao lado (no
  plano eram cinco cartões numa linha: com o perfil dentro do veredito, os
  cartões de pontuação ficavam altos e vazios). Abaixo de 1100 px de conteúdo,
  o veredito ocupa a linha e as pontuações ficam 4 lado a lado (2 × 2 no
  celular). Cada pontuação tem o selo "N a ver" e leva até a tabela da dimensão.
- **Regras:** uma `DataTable` por dimensão em **largura inteira** (o plano dizia
  `Grid cols={2}`): Regra, Estado (`StatusPill`), **Diagnóstico** (a conta,
  em uma linha, à vista — o pedido era "diagnóstico em uma linha"), Agora (com a
  barra fina do limite), Limite ("máx. 15%", "mín. 10%", "CDI 13,20%") e O que
  fazer (o link à vista, o texto inteiro com o valor do aporte no ⓘ). Em duas
  colunas o diagnóstico não caberia. Os achados das sete regras originais são
  linhas do diagnóstico com o ícone dos ativos (o cartão `Finding` saiu); o
  "o que fazer" de cada achado vai junto no ⓘ. Ok, sem dado e desligadas num
  recolher no fim de cada dimensão. Entre 561 e 1000 px de tabela (iPad em pé)
  cada regra vira duas linhas; abaixo de 560 px, um bloco.
- **Embaixo:** Pontos de atenção e Destaques lado a lado; Referências de preço
  numa tabela em largura inteira (o plano punha as três em `Grid cols={3}`: a
  tabela de sete colunas não cabe em 1/3). "De onde vêm os dados" recolhido,
  com a falha de fonte já na frase fechada.
- **Ajustes › Análise:** duas pilhas de painéis (Diversificação, Dividendos e
  o Bazin; Rentabilidade e Qualidade), de altura parecida, em vez de uma grade
  de 2 colunas linha a linha; a frase da regra é texto corrido com o campo no
  meio e o ⓘ colado; a barra de salvar (`SaveBar`) fica presa embaixo, com a
  contagem do que mudou, no desktop e no celular.
- **Alertas:** o painel do Telegram primeiro, em largura inteira; embaixo,
  duas colunas iguais (`Grid cols={2}`, não `main-aside`): com o exemplo do
  resumo na coluna estreita a tela passava de 1,1.
- **Casca de Ajustes:** `<Page>` em volta; coluna de 188 px fixa ao rolar a
  partir de 1000 px de conteúdo; pílulas numa linha que rola no celular, com a
  seção aberta trazida à vista.
- Em `components/` e nos congelados: nada foi alterado. A `DataTable` comum
  rolava de lado (`overflow-x: auto`) e isso cortava o ⓘ da primeira linha; o G4
  contornou com `overflow: visible` no `analysis.css`. O contorno foi desfeito na
  integração (§ 10): a causa estava na primitiva.

### 7.6 Teto por escolha e referências de FII (frente teto-fii)

**Análise › Referências de preço** virou duas `DataTable` no mesmo painel:
**Ações** (Bazin, Graham, Pelas duas, Seu teto, Hoje, Teto ▾) e **FIIs** (Tipo,
VP, Rendimento, Pelas duas, Seu teto, Hoje, Teto ▾), com o nome do grupo no
cabeçalho da primeira coluna (a legenda fica só para o leitor de tela). O botão
longo "Usar R$ X como meu teto" deu lugar ao "Teto ▾" compacto (36 px; 44 px com
toque), que abre uma folha pequena com a escolha. Para a tela não crescer além
do que entrou, a linha fica em 44 px (o recheio vertical da célula cai para um
passo em vez de a linha ir a 53 px) e o aviso "Referência pública" sobe para a
linha do título. No celular
cada ativo é um cartão empilhado, e o "Teto ▾" fecha a última linha à direita
(antes ocupava uma linha só para ele).

**A escolha do teto** (`features/ceiling/CeilingPicker`) é uma lista de rádio de
44 px por opção: o nome à esquerda, o valor de hoje e o chip aprova/não aprova à
direita, a conta no ⓘ. A opção marcada ganha fundo afundado e filete dourado;
foco visível no rádio. Na **folha do ativo**, ela fica recolhida numa linha ao
lado de "Usar preço manual" (o lugar da antiga chave "Teto de preço"): "Teto de
preço ⓘ … [Graham · R$ 9,50 ▾]", e abre embaixo no toque — fechada, a folha
tem a mesma altura de antes.

**Ajustes › Análise**: o painel Referências de preço ganhou os dois prêmios
(linhas iguais à do rendimento-alvo) e uma linha com as taxas de hoje.

Medido no modo de demonstração, em telas (altura ÷ altura da janela; folhas:
conteúdo ÷ altura da folha); escuro e claro dão os mesmos números, e o celular
foi medido com o "Teto ▾" já na última linha do cartão. A demonstração
ganhou dois FIIs fictícios (um híbrido e um fundo de fundos) para a Análise
mostrar um FII de cada tipo: a tabela de FIIs tem 6 linhas.

| Tela | 1440×900 | 1920×1080 | iPad 1366×1024 | iPad 1024×1366 | Celular 390×844 |
|---|---|---|---|---|---|
| Análise (antes 2,76 / 2,25 / 2,50 / 2,27 / 6,40) | 2,97 | 2,43 | 2,69 | 2,46 | 7,22 |
| Ajustes › Análise (antes 1,61 / 1,24 / 1,47 / 1,30 / 4,49) | 1,69 | 1,33 | 1,58 | 1,45 | 4,79 |
| Folha do ativo, ação (antes 1,00 / 1,00 / 1,00 / 1,00 / 1,71) | 1,00 | 1,00 | 1,00 | 1,00 | 1,71 |
| Folha do ativo, FII (antes 1,17 / 1,13 / 1,13 / 1,14 / 2,04) | 1,17 | 1,13 | 1,13 | 1,15 | 2,04 |
| Folha do teto, ação (ITSA4) | 1,00 | 1,00 | 1,00 | 1,00 | 1,00 |
| Folha do teto, FII (KNRI11) | 1,00 | 1,00 | 1,00 | 1,00 | 1,00 |

- A Análise cresce pelo que entrou: a segunda tabela, com uma linha de 45 px
  por FII (a carteira da demonstração tem uma ação e seis FIIs nas referências;
  antes, só os ativos com Bazin ou Graham apareciam), e os links "Comparar
  ativos" e "Resultados trimestrais" que entraram no cabeçalho. Na primeira medida dava 3,17 em 1440×900; com a
  linha de 44 px, o aviso na linha do título e o grupo no cabeçalho da primeira
  coluna (sem a linha da legenda), fica em 2,97, dentro da meta de 3,0. Lado a
  lado as duas tabelas não cabem em 1440 (oito colunas na de FIIs). A altura
  acompanha quantos FIIs a carteira tem.
- A folha do ativo não cresceu: fechada, a escolha do teto ocupa a mesma linha
  da chave antiga; aberta, soma ~230 px.
- Rolagem lateral: nenhuma nova (as que aparecem no celular são as pílulas de
  Ajustes e as tabelas anuais da Renda, de antes).

### 7.7 FII completo (frente teto-fii)

O caixa, a liquidez média diária, o CAGR de proventos e da cota, o P/VP com a
marca em 1 e o rendimento de 12 meses ao lado do CDI líquido e do juro real
(contas em [`fundamentos.md`](fundamentos.md#fii-completo-liquidez-crescimento-e-rendimento))
entram em três lugares, sem estourar a altura:

- **Análise › tabela de FIIs: linha expansível.** O nome do FII vira botão
  (`aria-expanded`, `aria-controls` na linha aberta, nome acessível "KNRI11:
  caixa, liquidez e crescimento", seta que gira). A linha aberta
  (`DataTable` ganhou `detail`/`detailId`, genéricos) fica logo abaixo, sem o fio
  entre as duas e sem altura fixa: em 1440 os seis indicadores lado a lado
  (contêiner de 1000 px ou mais), 115 px; no celular, em duas colunas, 315 px.
  Fechada por padrão, então a Análise segue em **2,97 telas em 1440** (a medida
  de 7.6 não muda).
- **Folha do ativo › Fundamentos.** O P/VP ganha a régua (0,5 a 1,5, traço em 1,
  ponto no valor, cor neutra, e o texto "42% acima do valor patrimonial" no
  `aria-label`); abaixo da grade do informe, uma segunda grade com rendimento
  (mais o contexto), caixa, liquidez e os dois CAGRs. A folha do FII **não
  cresce**: a coluna da esquerda (quantidade, teto, IR, checklist) segue a mais
  alta (1,17 / 1,13 / 1,13 / 1,15 telas, como antes).
- **Comparador.** Sete linhas de fundo (caixa, liquidez de 30 e 90 pregões, os
  quatro CAGRs) no bloco "Fundos imobiliários", e o CDI líquido e o juro real
  numa linha pequena sob o nome "Rendimento em 12 meses (DY)". Só aparecem com
  fundo na escolha.

Rolagem lateral: nenhuma nova (medida nas cinco larguras, a linha aberta
incluída em 1440 e no celular).

## 8. Etapa 2: grupos e arquivos

Quatro agentes em paralelo, um por grupo. Cada um mexe **só** nos arquivos do
seu grupo (e nos testes que os acompanham). Classe CSS de outro grupo pode ser
**usada**, nunca editada; precisou de algo comum, pede a quem integra (ou faz
no próprio arquivo com seletor do próprio bloco).

### Grupo 1 — Aportar, Metas, Critérios, Objetivos

- `features/contribute/**` (`ContributeScreen`, `PlanResult`,
  `ContributionSheet`, testes, `icons.test.tsx`)
- `features/cash/**`, `features/onboarding/**`
- `features/goals/**`, `features/criteria/**`, `features/allocation/**`
- `features/objectives/**` (tela, folha, `PlanObjectives` e testes)
- `features/income/PlanIncomeLine.tsx`, `features/income/IncomeInPlan.test.tsx`
- `lib/planText.ts`, `lib/celebrate.ts`, `lib/goals.ts`, `lib/objectives.ts`
- `styles/contribute.css`, `styles/goals.css`, `styles/criteria.css`,
  `styles/objectives.css`

### Grupo 2 — Carteira, folhas do ativo, Importar da B3

- `features/portfolio/**` (inclui `EditAssetSheet`, `RateAssetSheet` — a folha
  do checklist que o Aportar abre —, `AddAssetSheet`, `AssetForm`,
  `SymbolCombobox`, `ContributionHistory`, `ProfitSummary`, `SectorBreakdown`,
  testes, `icons.test.tsx`)
- `features/ledger/**`, `features/fundamentals/**`, `features/importB3/**`
- `features/analysis/AnalysisSummary.tsx` e `AnalysisSummary.test.tsx` (o
  resumo da Análise que mora na Carteira)
- `lib/ideal.ts`, `lib/sectors.ts`
- `styles/portfolio.css`, `styles/health.css` (paleta e rosca de setor, resumo
  na Carteira), `features/ledger/ledger.css`,
  `features/fundamentals/fundamentals.css`, `features/importB3/importB3.css`

### Grupo 3 — Renda, Desempenho, Proventos automáticos, Impostos

- `features/income/**`, **exceto** `PlanIncomeLine.tsx` e
  `IncomeInPlan.test.tsx`
- `features/incomeAuto/**`, `features/performance/**`, `features/tax/**`
- `styles/income.css`, `features/incomeAuto/incomeAuto.css`,
  `features/performance/performance.css`, `features/tax/tax.css`

### Grupo 4 — Análise, Ajustes › Análise, Alertas, casca de Ajustes

- `features/analysis/**`, **exceto** `AnalysisSummary.tsx` e o teste dele
- `features/settings/**` (a casca de Ajustes e `sections.ts`)
- `features/alerts/**`
- `lib/analysisText.ts`, `lib/healthText.ts`, `lib/alertsText.ts`
- `styles/analysis.css` (inclui `.rule-row`/`.rule-list`, que Objetivos e
  Alertas usam: muda a classe, mantém o contrato), `styles/settings.css`,
  `styles/alerts.css`

### Congelados depois da etapa 1

Ninguém da etapa 2 edita (mudança aqui passa por quem integra, numa rodada à
parte):

- `styles/tokens.css`, `styles/base.css`, `styles/components.css` (inclui os
  padrões compartilhados: `.asset-form`, `.chips-field`, `.danger-zone*`,
  `.income-tag*`, `.income-confirm`, `.rule-row__error`, `.limit-bar*`),
  `styles/layout.css`, `styles/icons.css`
- `components/**` (as primitivas `Layout`, `DataTable`, `Disclosure`,
  `InfoTip`, `Toggletip`, `Sheet`, e todo componente comum)
- `lib/motion.ts` e o resto de `lib/` que não está num grupo acima
- `app/**` (casca, rotas, provedores), `main.tsx`
- `api/**` (o contrato não muda nesta frente)
- `test/handlers.ts`, `test/server.ts`, `test/setup.ts`, `test/render.tsx`,
  `test/fixtures.ts`, `test/icons.ts` e os `test/*Handlers.ts` existentes
  (dado de teste novo vai num arquivo novo do grupo)
- `demo/**`, `scripts/measure-layout.mjs`, `vite.config.ts`, `package.json`,
  `eslint.config.js`
- Este arquivo: cada grupo escreve a medida "depois" e o desvio do plano no
  relatório; quem integra atualiza o § 1. Em `docs/design.md`, cada grupo
  edita só a seção das suas telas.

### O que cada grupo entrega

1. As telas do grupo com `<Page>`/`<PageHeader>` e a grade; listas longas em
   `DataTable`; explicação no ⓘ conforme § 5; só tokens de espaço e de
   movimento.
2. Testes de tela atualizados (o texto que virou ⓘ é conferido abrindo o ⓘ),
   olho fechado conferido no que mudou de lugar, `npm run build` e `npm test`
   2× verdes.
3. A medida "depois" (§ 9) nas cinco larguras, com as capturas fora do
   repositório, contra a meta da seção da tela.

## 9. Como medir

```bash
cd frontend
npm run dev:demo            # http://localhost:5180, carteira fictícia, sem backend
```

`dev:demo` sobe o Vite no modo `demo`: o `main.tsx` liga o service worker do
msw (`src/demo/startDemo.ts`) com os handlers dos testes (`test/handlers.ts`)
mais os da demonstração (`src/demo/demoHandlers.ts`: Renda, Desempenho,
Alertas, objetivos e um plano com renda, referências e aviso de teto). O
worker vem direto do pacote `msw` instalado (plugin em `vite.config.ts`) e o
ramo inteiro sai do build de produção. Recarregar volta ao começo. Nenhum dado
é real.

As medidas e capturas saem do script, com o Playwright instalado **fora** do
repositório (não é dependência do projeto):

```bash
mkdir -p /tmp/pw && cd /tmp/pw && npm init -y && npm i playwright@1.65.1 && npx playwright install chromium
node <repo>/frontend/scripts/measure-layout.mjs <pasta-das-capturas>
# só algumas larguras:          MEASURE_VIEWPORTS=1440x900,1920x1080
# sem animação (comparar pixel): MEASURE_REDUCED_MOTION=1
# outro endereço:                MEASURE_URL=http://localhost:5180
# tema claro (padrão: escuro):  MEASURE_THEME=light
```

Ele abre cada tela e folha em 1440×900, 1920×1080, iPad deitado e em pé e
celular, espera a rede e as animações, mede a altura, a largura útil e quais
títulos ficam acima da dobra, tira uma captura de página inteira e escreve
`medidas.json` e `medidas.md`. As capturas "antes" estão em
`D:\REPO\prumo-wt\layout-shots\antes\` (fora do repositório).

## 10. Integração (frente layout-fix)

Acertos feitos depois dos quatro grupos, com a causa de cada um:

- **ⓘ cortado pela tabela.** `overflow-x: auto` obriga `overflow-y: auto`, e o
  balão (`position: absolute`) era cortado na primeira linha de qualquer
  `DataTable`. Conserto na primitiva, em dois passos: (1) o `Toggletip` abre na
  **camada de topo** do navegador (atributo `popover="manual"`, posição na janela
  calculada em `lib/placeBubble.ts` e refeita a cada rolagem), então nenhum
  `overflow` nem o `backdrop-filter` do vidro o corta, nem na tabela que rola;
  sem `popover` (navegador velho, jsdom) o balão fica no fluxo como antes;
  (2) a `DataTable` só rola de lado (`data-scrolls`) quando a tabela de fato
  não cabe, medida por `ResizeObserver`: a área de toque de 44 px do ⓘ no canto
  da tabela não cria mais uma rolagem fantasma de 2 px, e o `overflow: visible`
  local do `analysis.css` saiu (ele deixava a tabela larga e o texto só de leitor
  de tela alargarem a **página** em 768–820 px).
- **Impostos.** A tabela de meses tinha 764 px para 641–690 px. O vencimento foi
  para baixo do DARF e o recheio lateral das células ficou em um passo menor.
- **Metas no celular (1 px).** A suspeita do `::after` do ⓘ estava certa pela
  metade: a fileira de três perfis e o ⓘ passava 9 px da largura do cabeçalho, e
  a área de toque do ⓘ chegava a 1 px além da janela. A fileira encolhe.
- **Menu lateral (84 px).** "Desempenho" tem 73 px e o item tinha 62 px. O recheio
  do trilho e do item caiu; na barra de baixo do celular, abaixo de 380 px, letra
  e recheio cedem.
- **Consistência.** Eyebrow repetido sai de Metas, Critérios, Objetivos,
  Importar da B3 e Proventos automáticos (a casca de Ajustes já situa); o botão
  primário do cabeçalho tem 44 px em toda tela; as pílulas de Ajustes quebram em
  duas linhas no iPad em pé em vez de esconder as últimas; as tabelas anuais de
  Renda e Desempenho cabem em 1024 px.
- **Medida.** O `measure-layout.mjs` passou a apontar rolagem lateral (da página,
  da folha e de blocos internos) e aceita `MEASURE_THEME=light`.

## 11. Gráficos e números (revisão de design, fase 1)

A revisão de design juntou o que todo gráfico usa, com as convenções em
[design.md](design.md), § "Gráficos e números":

- `components/chart/LineChart.tsx` e `Legend.tsx` (antes em
  `features/performance/`, e o Comparador importava de lá): eixo redondo
  (`lib/chartScale.ts`, `niceScale`), peso por série (`weight`) e rótulo
  direto na ponta (`endLabels`). O CSS comum está em `styles/chart.css`.
- `components/Delta.tsx`: número com comparação e direção.
- `Panel` ganhou `subtitle` (o que o gráfico mede, sob o título-conclusão).
- Cores de série em `styles/tokens.css` (`--series-*`, `--chart-*`), no lugar
  de `--perf-*`, `--risk-portfolio`, `--risk-benchmark` e `--proj-base`.
- Formatadores num lugar só: `lib/format.ts`, `lib/money.ts` (`signedMoney`,
  `axis`) e `lib/dates.ts` (dia, mês e as listas de meses); o tamanho de um
  elemento em `lib/useElementSize.ts`.

## 12. Revisão de design, fase 2 (medida depois)

Seis frentes aplicaram as convenções de [design.md](design.md), § "Gráficos e
números", tela a tela: pergunta e resposta no topo, título-conclusão, cinza
por padrão e cor só na mensagem, `Delta` em todo número com comparação. Visão
alternativa do mesmo dado não sai (decisão do dono): fica no seletor de visão
(`components/Segmented.tsx` + `lib/viewChoice.ts`) ou recolhida. O cabeçalho
de painel com segmentado quebra linha pela regra comum de `layout.css`.

Altura em telas (página ÷ janela), tema escuro (o claro dá igual), antes → depois:

| Tela | 1440×900 | iPad 1024×1366 | Celular 390×844 |
|---|---|---|---|
| aportar | 1,02 → 1,02 | 1,01 → 1,01 | 1,03 → 1,23 |
| aportar-plano | 1,33 → 1,27 | 1,08 → 1,16 | 2,79 → 2,96 |
| carteira | 2,06 → 1,37 | 2,06 → 1,49 | 4,43 → 3,17 |
| renda | 3,02 → 2,39 | 2,67 → 2,41 | 6,32 → 4,93 |
| agenda | 1,31 → 1,27 | 1,01 → 1,01 | 2,26 → 2,32 |
| agenda-calendario | 1,02 → 1,02 | 1,01 → 1,01 | 1,24 → 1,28 |
| desempenho | 1,51 → 1,30 | 1,26 → 1,33 | 3,38 → 3,69 |
| desempenho-risco | 4,18 → 1,90 | 3,16 → 1,64 | 10,6 → 4,87 |
| analise | 2,97 → 2,97 | 2,49 → 2,49 | 7,30 → 7,30 |
| analise-resultados | 1,46 → 1,48 | 1,16 → 1,21 | 3,81 → 3,86 |
| analise-comparar | 2,02 → 1,70 | 1,22 → 1,14 | 2,76 → 2,79 |
| ajustes-objetivos | 1,20 → 1,19 | 1,35 → 1,37 | 3,28 → 3,25 |
| ajustes-impostos | 2,18 → 2,18 | 1,92 → 1,89 | 5,16 → 5,14 |
| ajustes-importar-b3-previa (nova) | 1,75 | 1,41 | 3,22 |
| folha-ativo-acao | 1,03 → 1,00 | 1,01 → 1,01 | 2,29 → 2,27 |

As outras telas e folhas não mudaram de altura. Nenhuma rolagem lateral de
página. As que existem são dentro de bloco e de propósito: a matriz de
correlação do Risco (recolhida), a tabela do ano a ano no celular e a prévia
da B3 no iPad em pé e no celular; a tabela da prévia em 1440 deixou de rolar
(empilha quantidade e valor). O celular cresce onde a resposta no topo e os
subtítulos entram (Aportar, Desempenho); Carteira, Renda e Risco encolhem
porque a revisão recolheu o detalhe e tirou o que se repetia na faixa.

Capturas: `layout-shots/design-antes` e `layout-shots/design-final` (ao lado
do repositório, fora dele).

## 13. Visões de volta (medida depois)

O dono contou como tirar o que a fase 2 recolheu, cortou ou deixou em cinza
sem nome para caber na meta de altura (design.md, "Recolher, cortar ou apagar
conta como tirar"). Voltaram, abertas: no Risco, o nome de todos os ativos no
risco × retorno (com a cor da classe; a leitura só com os destaques ficou no
seletor), a matriz de correlação (ordenada por grupo) e a tabela por ativo
inteira; na Carteira, as altas e baixas de hoje; na Renda, a conta da
projeção por tipo; nas Metas, a rosca da composição. A meta de altura destas
telas deixa de valer: a densidade é desejada.

Altura em telas, tema escuro (o claro dá igual), fase 2 → agora:

| Tela | 1440×900 | 1920×1080 | iPad 1024×1366 | Celular 390×844 |
|---|---|---|---|---|
| carteira | 1,37 → 1,65 | 1,14 → 1,28 | 1,49 → 1,70 | 3,17 → 3,60 |
| renda | 2,39 → 2,65 | 1,99 → 2,21 | 2,41 → 2,63 | 4,93 → 5,97 |
| desempenho-risco | 1,90 → 4,00 | 1,63 → 3,48 | 1,64 → 3,74 | 4,87 → 11,7 |
| ajustes-metas | 1,02 → 1,02 | 1,01 → 1,01 | 1,01 → 1,01 | 1,81 → 1,94 |

O Risco no computador fica um pouco abaixo de antes da revisão (4,18 em
1440×900) com mais coisa à vista, porque a linha da tabela por ativo passou a
ter uma linha só (a queda e as datas lado a lado). Nenhuma rolagem lateral de
página nova; a matriz rola de lado por dentro no iPad e no celular, como antes.
Capturas: `layout-shots/design-visoes-antes` e `design-visoes-depois` (e os
`-claro`).

## 14. Acabamento da onda 5 (medida depois)

As telas das ondas 4 e 5 vieram de várias frentes, cada uma com o acabamento
provisório dela. A frente de acabamento as alinhou sem tirar visão nem texto:

- **Número da faixa (`StatStrip`) fluido pela caixa.** O valor se mede pela
  largura da própria caixa (`container-type` no `.stat`, `clamp(1rem, 13cqi,
  1,3rem)`): encolhe até 1 rem antes de quebrar. "R$ 19.880,00" quebrava em
  "R$ 19.880,0" / "0" na calculadora do número mágico. Saíram os acertos por
  largura da janela do Desempenho e da calculadora.
- **Renda › meses em que costuma pagar.** Abaixo de 1000 px de painel, cada
  ativo é o nome numa linha e os 12 meses numa fileira só (células de 24 px),
  com o cabeçalho dos meses visível; em qualquer largura o cabeçalho fica preso
  ao rolar (no celular, em `--sticky-top-mobile`, abaixo da marca que flutua).
  Abaixo de 300 px de painel volta o bloco de quatro meses com o nome em cada
  célula. No computador a linha caiu de 32 para 28 px.
- **Página de qualquer ativo.** Os meses que paga à esquerda; notícias e número
  mágico empilhados à direita, fechando na mesma altura; os imóveis do FII na
  linha inteira, sem painel dentro de painel; indicadores e fundamentos com a
  mesma altura. A demonstração mostra os imóveis no FAKE11.
- **Impostos › ficha a ficha.** O "Copiar" tem a altura do texto (no toque, o
  alvo de 44 px vem da margem negativa e não empurra a linha) e o valor usa o
  corpo do texto: cada campo cai de 52–60 px para 25–40 px.
- **Rastreador.** O nome do critério é a primeira linha da caixa (a legenda
  flutua); numa fileira, as caixas têm a mesma altura e os campos e a caixa de
  marcar ficam alinhados (o critério sem a caixa guarda o lugar dela, só com
  critérios lado a lado).
- **Risco › pares.** Par, coeficiente e leitura em colunas (subgrade); no painel
  estreito, linha corrida como antes.
- **Desempenho.** Nos 12 meses o resumo do cabeçalho não repete o título dos
  sinais vitais; os links dos sinais vitais seguem o `.link-btn` (sublinhado
  só no ponteiro e no foco).

Altura em telas (página ÷ janela), demonstração, antes (`40ff81e`) → depois;
escuro e claro deram os mesmos números:

| Tela | 1440×900 | Celular 390×844 |
|---|---|---|
| renda | 3,87 → 3,77 | 10,26 → 8,09 |
| ajustes-impostos | 6,07 → 5,40 | 14,50 → 12,92 |
| analise-ativo-fii (com os imóveis) | 3,78 → 3,24 | 6,38 → 6,29 |
| desempenho | 2,17 → 2,15 | 5,79 → 5,74 |
| desempenho-risco | 4,78 → 4,78 | 13,83 → 13,80 |
| analise-rastreador | 1,72 → 1,74 | 5,22 → 5,27 |
| carteira | 2,50 → 2,50 | 6,92 → 6,89 |
| ajustes-objetivos | 1,97 → 1,97 | 5,24 → 5,19 |

As outras (notícias, seguidos, página da ação, calculadoras, folhas do ativo e
de compartilhar) não mudaram de altura. Nenhuma rolagem lateral de página; as
de dentro de bloco são as de antes (o histórico ano a ano da página e da folha
do ativo, a matriz de correlação, a tabela mês a mês no celular, as pílulas de
Ajustes). Capturas: `layout-shots/o5-acabamento-antes` e `-depois` (e os
`-claro`), ao lado do repositório.

## 15. Revisão de usabilidade, fundação visual (medida depois)

A fase 1 da revisão de usabilidade mexeu na camada comum — cor, movimento,
efeitos de gráfico e acabamento dos componentes de todos — sem tocar em
estrutura, ordem nem texto de tela. O contrato está em [design.md](design.md):
"Personalidade e princípios visuais", "Cor: os tokens e o que o teste confere",
"Movimento" e "Efeitos de gráfico".

- **Altura e rolagem não mudaram.** Demonstração, 1440×900 e celular 390×844,
  escuro e claro: as 34 telas e as 13 folhas medem o mesmo antes (`0fa8e13`) e
  depois, em toda medida numérica do script (altura, largura útil, rolagem
  lateral) — 68 + 26 medidas por tema, nenhuma diferente; nenhuma rolagem
  lateral de página. O que mudou é cor, estado e movimento.
- **Como a medida foi tirada.** A captura "depois" só vale com a árvore parada:
  a primeira rodada foi descartada porque o código mudou por baixo dela (o Vite
  recarrega a cada edição e a pasta ficou com telas de versões diferentes). A
  que vale foi feita com a impressão digital da árvore conferida antes e depois.
- **Movimento se prova por sonda, não só por captura.** O screenshot leva
  ~500 ms e o screencast anda a ~10 quadros/s: a prova de uma entrada é o valor
  que ela move, lido quadro a quadro dentro da página, em **carga fria** e
  depois de sair e voltar da tela (os roteiros de quadros saem e voltam, e isso
  esconde o que só falha na primeira tela). As sondas ficam ao lado do
  Playwright, fora do repositório.
- **O que a sonda achou.** Na primeira tela da sessão, toda entrada pelo
  `motion` nascia pronta: o `AnimatePresence initial={false}` do `Shell`
  bloqueia a entrada de quem é criado dentro da primeira tela. A linha e a
  rosca foram consertadas com `EntranceBoundary`, e na integração o `Shell`
  deixou de passar `initial={false}`: as outras entradas pelo `motion` também
  animam na abertura (design.md, "Efeitos de gráfico › Entrada").

Capturas, ao lado do repositório: `layout-shots/ux-visual-antes` e `-depois` (e
os `-claro`); quadros em `ux-visual-movimento-antes` e `-depois`.

## 16. Revisão de usabilidade, fase 1: navegação em dois níveis

A arquitetura de informação, a regra "nada escondido", o glossário e o "como
ler" estão em [design.md](design.md) (§ "Navegação" e § "Explicações no
lugar"). O que muda no layout:

- **Ajustes perdeu a coluna lateral de seções** (188 px a partir de 1000 px de
  conteúdo): as páginas de toda área, Ajustes inclusive, ficam na mesma linha
  de abas no alto. As telas de Ajustes ganham essa largura de volta.
- **As calculadoras deixaram de ficar embaixo dos Objetivos**: a tela de
  Objetivos encurta (1,97 → 1,25 tela em 1440 px; 5,19 → 3,34 no celular, na
  demonstração) e cada calculadora cabe em uma tela de 1440 px (1,02) e em
  duas no celular (2,07; antes ficava no fim de uma tela de 5,06).
- Os nomes das tabelas de medida das seções anteriores são os da época
  ("Ajustes › Objetivos", "Ajustes › Impostos", "Ajustes › Importar da B3"):
  hoje são Planejar › Objetivos, Impostos e Carteira › Importar da B3. O
  script de medida (`frontend/scripts/measure-layout.mjs`) manteve os `id`
  das telas e trocou só os endereços, para as capturas continuarem
  comparáveis; ganhou `tudo`, `tudo-busca`, `tudo-glossario`,
  `tudo-glossario-termo`, `planejar-juros-compostos` e `mercado-ativo-busca`.

## 17. Revisão de usabilidade, fase 2: acabamento da navegação (F0)

O acabamento da navegação, do balão do termo e do "como ler" está em
[design.md](design.md) (§ "Os dois níveis", § "Glossário e `Term`", § "Como
ler" e a tabela de decisões). O que muda no layout — quase nada, de
propósito: a estrutura e as alturas do designer ficaram.

- **Alturas do trilho.** Itens de 48 px (40 px até 820 px de altura), como na
  fundação. O seletor de carteira passa de 58 a 61 px, porque o nome vai
  inteiro em duas linhas; as onze áreas continuam à vista sem rolar a lista em
  1440×900, 1366×768 e 1180×820. Em 1024×700 a lista rola por dentro (já era
  assim abaixo de ~768 px). Medido na demonstração com `f0-measure.mjs`.
- **Nomes inteiros.** "Desempenho" em 700 (a área de agora pesa mais) mede
  72 px no item de 74 px do trilho estreito; na barra do celular, os seis
  nomes cabem de 320 px para cima, sem rolagem lateral.
- **Alvos.** Barra do celular: itens de 56 px de altura; abas da
  subnavegação: 44 px; termo: o alvo passa do texto 12 px para cima e para
  baixo sem empurrar nada.
- **Faixa do alto no celular.** O fundo da página esmaece nos primeiros 80 px
  (sólido até 48 px) atrás da marca, do seletor, do olho e do tema; não ocupa
  lugar no fluxo.
- **Balão.** Até 320 px de largura, sempre a 8 px da borda da janela,
  conferido junto à borda direita em 1440, 1920 e 390.

Capturas, ao lado do repositório: `layout-shots/ux-f0-antes` e `-depois` (e os
`-claro`), em 1440, 1920, 1180×820 (iPad deitado, janela baixa), 820×1180
(iPad em pé, barra de baixo) e 390; folha dos ícones em
`ux-f0-icones-antes.png` e `-depois.png`. Movimento provado por sonda
(`pw-aporte/f0-probe.mjs`): valor cru por quadro a partir do gesto, com e sem
"menos movimento".
## 18. Revisão de usabilidade, fase 2: Planejar, Impostos, Importar e Carteiras (F5)

A estrutura está em [design.md](design.md) (§§ 7, 9, 10 e 14) e em
[projecao.md](projecao.md) ("Calculadoras"). Medida na demonstração, escuro e claro,
`layout-shots/ux-f5-antes[-claro]` × `ux-f5-depois[-claro]` (altura ÷ janela):

| Tela | 1440 antes | 1440 depois | 390 antes | 390 depois |
|---|---|---|---|---|
| Impostos (antes uma tela; agora Imposto do mês) | 4,68 | 1,48 | 12,82 | 3,90 |
| Impostos › Declaração anual (nova; antes era o fim da mesma tela) | — | 3,87 | — | 10,66 |
| Planejar › Objetivos | 1,25 | 1,22 | 3,34 | 3,39 |
| Calculadoras (juros, reserva, renda, número mágico) | 1,02 | 1,02 | 1,69–2,25 | 1,67–2,23 |
| Importar da B3 › prévia | 2,05 | 2,09 | 3,60 | 4,96 |
| Gerenciar carteiras | 1,02 | 1,02 | 1,82 | 1,86 |

- **Impostos**: a tarefa do mês cabe em uma tela e meia em 1440; a declaração é
  página própria, aberta no ano que se entrega agora.
- **Calculadoras**: a altura não muda; muda a ordem. No celular, o título do resultado
  termina a ~397 px (antes, na reserva, ~980 px, abaixo da dobra), acima do primeiro
  campo, nas quatro (sonda `pw-aporte/f5/dobra.cjs`).
- **Prévia da importação**: no celular, a tabela empilha e a rolagem lateral de
  637 px some; a página fica mais alta (3,60 → 4,96), o preço de não esconder coluna
  nenhuma. No iPad em pé (1024) ela ainda rola 107 px por dentro, como antes.
- **Objetivos**: as premissas viram uma linha por cartão; o "como ler" das curvas
  (um só, embaixo da grade) devolve quase toda a altura que a linha poupou.

### Acabamento da F5 (design-engineer, medida depois)

Capturas `layout-shots/ux-f5-eng-antes[-claro]` × `ux-f5-eng-depois[-claro]` (1440 e 390).
Sondas por quadro em `pw-aporte/f5/probe.mjs` (carga fria e "menos movimento"):

- **Objetivos** (carga fria): o recorte da curva vai de 0 a 656 em 0 → 136 → 445 → 632 → 655 → 656
  (~0,5 s); a barra de progresso, 0 → 26 → 78 → 97 → 98; o ponto de chegada surge depois do traço.
  Com "menos movimento", curva e barra nascem no estado final.
- **Calculadoras** (muda o aporte): o saldo conta 567.975 → 927.318 → 1.102.139 → 1.132.371 → 1.136.975 em ~1,2 s,
  e a barra da composição vai de 78,5% a 68,2% em 280 ms; a largura do botão, constante.
- **Impostos** (carga fria): a opacidade das linhas 1, 4, 8 e 12 vai de 1 / 0,91 / 0 / 0 num quadro a 1 / 1 / 0,97 / 0,91 no
  seguinte (cascata de 30 ms por linha, teto de 8); o isentômetro enche de 0% a 60% (4,9 → 37,6 → 56,3 → 60); com
  "menos movimento", as linhas nascem juntas e o isentômetro já cheio.
- **Copiar**: o visto aparece e some em ~1,6 s, com a largura do botão em 51 px o tempo todo.
- **Importar**: ao ler a planilha o passo 1 troca o número pelo visto e o fio até o passo 2 preenche (0% → 97% → 100%).
## 19. Revisão de usabilidade, fase 2: Renda e Agenda (F2, estrutura)

A estrutura está em [design.md](design.md) § 8 (Renda) e § 13 (Agenda). Medido
na demonstração (altura da página ÷ altura da janela; escuro e claro iguais):

| Tela | 1440 × 900 antes → depois | 390 × 844 antes → depois |
|---|---|---|
| Renda (uma tela) → Renda › Proventos | 3,77 → 2,53 | 8,09 → 5,44 (com o livro **aberto**, que antes era recolhido) |
| Renda › Histórico (nova) | — → 1,99 | — → 3,80 |
| Renda › Projeção (nova; por ativo e premissas abertos) | — → 1,73 | — → 4,17 |
| Agenda › Eventos | 1,21 → 1,29 (o rótulo "Tipo de evento") | 2,26 → 2,35 |
| Agenda › Notícias (era visão; de 2026-12-28 em diante, três listas com capa) | 1,02 → 1,02 | 1,10 → 1,13 |

- Nenhuma rolagem lateral nas telas da Renda e da Agenda, em 1440 e 390.
- **O livro aberto no celular** pedia um conserto: a linha do provento (data,
  ícone, nome, estado, valor, lixeira) espremia o nome até 7 px, uma letra por
  linha (o livro tinha 7.717 px). O nome agora tem base de 10rem e o resto
  desce para a linha de baixo (1.772 px para os 20 proventos da demonstração).
- O script de medida ganhou `renda-historico` e `renda-projecao`;
  `agenda-noticias` passou a abrir `#/agenda/noticias` em vez de clicar na
  visão.

Capturas, ao lado do repositório: `layout-shots/ux-f2-antes` e `-depois` (e os
`-claro`).

## 20. Revisão de usabilidade, fase 2: Renda e Agenda (F2, acabamento)

Medido na demonstração (Chromium sem janela, modo de desenvolvimento; não em
navegador de verdade nem no build de produção), com a sonda por quadro
`pw-aporte/f2e-probe.mjs` (valor cru por `requestAnimationFrame` a partir de
quando a marca aparece; saída em `layout-shots/ux-f2-eng-sonda*.txt`):

| Marca | Carga fria (ou depois do clique) | Menos movimento |
|---|---|---|
| Barra do mês a mês (altura) | 0 → 34 → 105 → 121 px em ~450 ms | 121 px desde o 1º quadro |
| Barra da meta (`scaleX`) | 0,15 → 0,68 → 0,76 em ~300 ms | 0,76 desde o 1º quadro |
| Barra do histórico (altura) | 0 → 34 → 85 → 88 px; de novo ao voltar para "Barras" | final desde o 1º quadro |
| Barra da projeção; trocar para 24 meses | 11 → 36 → 40 px; 40 → 1,5 → 33 → 40 (redesenha) | final desde o 1º quadro |
| Rosca de Quem pagou (varredura) | 0 → 32 → 424 → 496 (volta inteira) em ~560 ms | volta inteira desde o 1º quadro |
| Linha dos 12 meses móveis (recorte) | 0 → 524 → 656 px | 656 px desde o 1º quadro |
| Células (mapa, típicos), semanas, dias, linhas, manchetes (CSS) | opacidade 0 → 0,5–0,9 → 1 entre 250 e 550 ms | 1 no 2º quadro (ver abaixo) |

- **Ponteiro e teclado**: apontar um mês deixa ele em 1 e os outros em 0,38;
  o balão traz o mês e as linhas com o traço do desenho. Foco por teclado no
  desenho acende o mês mais recente e ← → andam (anel de foco sólido). Do
  evento até a classe nova: 12–17 ms (mês a mês, histórico).
- **Menos movimento**: o que o `motion` desenha nasce no estado final; as
  entradas em CSS mostram o estado de partida por 1–3 quadros, porque a regra
  global de `base.css` usa duração de 0,01 ms (a animação espera o próximo
  quadro para começar). É da fundação, não da tela.
- **Valores soltos** (tamanho, raio, cor, sombra) nos CSS da frente, antes →
  depois: income.css 3/1/0/2 → 1/0/0/1 (o 1,3 rem do número da meta repete o
  teto de `.stat__value`); incomeHistory.css 2/2/30/1 → 0/0/30/0 (as 30 cores
  são a escala `--heat-*`, testada); agenda.css 1/0/15/0 → 1/0/15/0;
  typicalMonths.css 0/4/0/0 → 0/0/0/0; incomeProjection.css 0/1/0/0 → 0;
  monthlyBars.css 1/0/0/1 → 0; news.css 1/0/0/0 → 0. Os raios de célula e de
  marca viraram dois tokens locais nomeados (`--r-cell` 6 px, `--r-mark` 3 px,
  em incomeHistory.css), candidatos a `tokens.css`.
- **Dourado acima da dobra** em Renda › Proventos 1440 (sem contar a navegação):
  o botão, o recebido, a barra da meta, o link do cenário e os meses que
  chegaram à meta; os seis valores dos próximos pagamentos saíram do dourado.

Capturas: `layout-shots/ux-f2-eng-antes[-claro]`, `-depois[-claro]` e
`ux-f2-eng-ponteiro` (balão e recuo nos dois temas).
## 21. Revisão de usabilidade, fase 2, F4: Análise, Mercado e as seções do ativo

O que mudou de estrutura (design.md § 5, § 5.1, § 5.2 e § 5.3):

- **Análise**: as referências de preço viraram a página `#/analise/referencias`
  e as regras ok, sem dado e desligadas saíram do recolher (ficam abertas,
  agrupadas pelo estado). A tela cresce: 3,04 → ~4,3 telas em 1440 na
  demonstração (o dono quer densidade nas telas de análise; recolher contava
  como tirar). A página nova cabe em uma tela de 1440.
- **Histórico anual**: em 1440 deixou de rolar de lado (era +596 px na página do
  ativo); no celular, cada um dos dois blocos rola por dentro, menos que antes.
- **Rastreador**: os 13 indicadores continuam cabendo em 1440 sem rolar de lado
  com os nomes sem ponto, que quebram em duas linhas no cabeçalho.

As medidas antes e depois estão nas capturas `layout-shots/ux-f4-antes[-claro]`
e `ux-f4-depois[-claro]` (`medidas.md` em cada pasta).

### Acabamento da F4 (design-engineer, medida depois)

Demonstração, Chromium sem janela, modo de desenvolvimento; capturas em
`layout-shots/ux-f4-eng-antes[-claro]` e `ux-f4-eng-depois[-claro]`.

- **Análise: a altura volta pela densidade, sem recolher.** 1440×900: 4,27 →
  3,54 telas (3840 → 3184 px); celular 390: 9,60 → 8,58 (8104 → 7238 px). Os
  grupos ok, sem dado e desligadas viraram linhas de uma linha (28 px contra
  ~50; sem dado de 52 para 26 px, com o diagnóstico até o fim da linha), cada
  ponto a ver ficou com 44 px (era 61, pelo link de 44 px) e o veredito com o
  perfil de 486 para 423 px. As 3,04 telas de antes da F4 tinham esses grupos
  recolhidos: o que sobra é a regra à vista.
- **Os números das tabelas de um painel continuam na mesma coluna**: a borda
  direita de "Agora" e de "Limite" mede o mesmo (1088 e 1192 px em 1440) nos
  pontos a ver e nos grupos de contexto.
- **Histórico anual**: em 1440 continua sem rolar de lado (a coluna do nome
  quebra dentro dos 200 px em vez de alargar a tabela); no celular e na folha,
  cada bloco rola um pouco mais que antes (a coluna de ano tem no mínimo
  92 px nos dois blocos, para os anos ficarem alinhados).
- As outras telas da frente medem o mesmo antes e depois (±20 px; o rastreador
  encurta 17 px sem a borda dos critérios). A folha do FII cresce 43 px em
  1440 (o nome do indicador quebra na coluna de 200 px).

## 22. Revisão de usabilidade, fase 2: Carteira em duas páginas e folha em abas (F1)

O desenho está em [design.md](design.md) § 2 (Carteira) e § 1 (Aportar). O que
muda no layout, medido na demonstração (altura da página ÷ janela; folhas:
conteúdo ÷ altura da folha), antes → depois:

| Tela ou folha | 1440×900 | Celular 390×844 |
|---|---|---|
| Carteira › Posições | 2,56 → 1,89 | 7,01 → 3,78 |
| Carteira › Composição (nova) | — → 1,97 | — → 4,93 |
| Carteira em "Todas" | 2,25 → 1,95 | 5,69 → 3,77 |
| Aportar (com o plano) | 1,27 → 1,32 | 2,96 → 3,06 |
| Folha do ativo, ação (aba Posição) | 3,00 → 1,00 | 4,77 → 1,05 |
| Folha do ativo, FII (aba Posição) | 4,38 → 1,00 | 6,34 → 1,13 |
| Folha do checklist aberta do plano (aba Nota) | 3,52 → 1,00 | 5,47 → 1,10 |
| Transferir (aba Lançamentos) | 3,36 → 1,00 | 5,26 → 1,51 |

- **Posições**: a grade `main-aside` ganhou quatro áreas: a resposta e as
  classes à esquerda, o resumo dos números e o dia à direita (a grade de hoje
  está em "O quadro da meta", no fim desta seção). A faixa de cinco cartões
  virou um vidro só, em duas colunas (quatro
  quando o bloco passa de 620 px), com o patrimônio na linha inteira. O que
  ia embaixo das classes (história e composição) foi para Composição: no
  celular a tela caiu à metade sem recolher nada.
- **Composição**: o diagrama na largura inteira, os setores em grade `auto`
  (320 px), concentração e lucro × prejuízo lado a lado, a meta no tempo na
  largura inteira. No celular o diagrama sai (barras e tabela no seletor) e os
  setores ficam abertos; o nível e as visões quebram em duas linhas em vez de
  empurrar a página para o lado.
- **Folha do ativo**: as partes que eram duas colunas e rolagem (até 4,4
  alturas) viraram abas; cada aba cabe numa altura, menos as de leitura longa
  (Fundamentos da ação 2,45, Imóveis do FII 1,50), que rolam por dentro da
  folha com a barra Salvar presa. A aba Posição tem duas colunas (quantidade e
  imposto; preço e teto). A linha de abas quebra no celular (três linhas no FII).
- A tabela do histórico anual dentro da aba Fundamentos ainda rola de lado
  (934 px em 1440): é da F4 (`features/fundamentals`), que a revê.
- O script de medida ganhou `carteira-composicao` e as abas da folha
  (`folha-ativo-<acao|fii>-aba-<nome>`); `folha-transferir` abre a aba
  Lançamentos antes de "Transferir".

### Acabamento da F1 (design-engineer)

Medido na demonstração (Chromium sem janela, modo de desenvolvimento), sem
mudar estrutura, ordem nem texto:

- **Resumo.** Os rótulos das quatro células caem na mesma linha.
- **Setores.** Linha flexível: painel com desenho `2 1 380px`, painel só com a
  frase `1 1 260px`.
- **Folha do ativo.** A altura da folha acompanha a aba (como antes), agora
  deslizando: de Posição (580 px) a Fundamentos (828 px) em 200 ms em 1440.
- Capturas: `layout-shots/ux-f1-eng-antes[-claro]` e `-depois[-claro]` (1440 e
  390). Movimento: `layout-shots/f1e-sonda-movimento.txt` e
  `-reduzido.txt` (sonda `pw-aporte/f1e-probe.mjs`, valor cru por quadro; as
  animações do documento a 1/10 da velocidade pelo CDP, porque o headless desta
  máquina dá ~6 quadros/s).

### O quadro da meta (frente meta-da-carteira)

A grade de Posições, a partir de 1000 px de conteúdo:

```
grid-template-areas:            grid-template-rows: auto auto 1fr
  "goal    summary"             o quadro, na altura do que ele mostra
  "classes summary"             as classes sobem até ele; a sobra do resumo é delas
  "classes aside"               o dia, embaixo do resumo
```

O quadro responde à largura do lugar dele (`container: goal`), não à da janela.
Alturas do quadro na demonstração (`?metas=longe`), em px; "1ª classe" é a distância
do topo da página ao primeiro painel de classe, antes → depois:

| Janela | Antes | Faixas | Anéis | 1ª classe |
|---|---|---|---|---|
| 1440 | 514 | 228 | 228 | 783 → 497 |
| 1280 (título em duas linhas) | 514 | 250 | 250 | 783 → 519 |
| 390 | 404 | 311 | 351 | 1402 → 1309 e 1349 |
| 320 | 496 | 382 | 415 | 1739 → 1625 e 1658 |

Com sete classes: 284 e 252 a 1440; 367 e 407 a 390. Sem metas: 228 a 1440, 295 e
315 a 390. Em "Todas": 200 a 1440, 253 e 315 a 390.

| Largura do conteúdo | O que muda |
|---|---|
| até 299 px | anel de 132 px; "meta 25,0%" desce para a quarta linha da célula |
| até 339 px | as colunas das células têm a largura do texto, não um terço |
| até 499 px | anel à esquerda, três classes ao lado e as outras embaixo |
| 560 px | o seletor sobe para a linha do título; a fita passa de 26 a 34 px |
| 620 px | nas Faixas, as seis classes numa linha |
| 720 px | "p.p." volta para a célula |
| 800 px | nomes inteiros e "47,0% · meta 25,0%" |

Conferido em 22 larguras, de 320 a 1440 px, e em quatro estados: nenhum texto
encosta no vizinho nem passa da borda. Alvos no toque: seletor, ⓘ e convite com
44 px de altura, células com 48 ou mais.

## 23. Revisão de usabilidade, fase 2: Desempenho e Risco (frente F3)

O contrato está em [design.md](design.md) (§ 6 e § 6.1, e § "Como ler"). O que
muda no layout, medido na demonstração (1440×900 e celular 390×844, escuro e
claro iguais):

- **O Risco virou três páginas** (a tela única media 4,82 telas em 1440 e
  13,78 no celular). Com o "Como ler" ligado e, entre parênteses, desligado:

  | Página | 1440×900 | celular 390×844 |
  |---|---|---|
  | Risco (`desempenho-risco`) | 1,26 (1,06) | 3,57 (2,79) |
  | Risco: o que anda junto (`desempenho-risco-anda-junto`) | 2,18 (1,83) | 4,81 (3,66) |
  | Risco: de onde vem (`desempenho-risco-de-onde-vem`) | 3,24 (3,06) | 11,47 (10,59) |

  Nenhuma passa da tela única de antes. A terceira é longa no celular porque a
  tabela por ativo vem inteira (36 ativos empilhados): é consulta, no fim da
  página, e a resposta dela está na primeira dobra.
- **O "como ler" fecha cada painel** e, em painéis da mesma linha, todos
  terminam nele na mesma altura (`margin-top: auto` no corpo esticado). No
  painel estreito (até 460 px) o rótulo de cada linha sobe para cima da frase.
- **A linha de cima da segunda página tem três colunas** (`Grid cols={3}`: a
  média, os pares juntos, os opostos), duas até 1000 px de conteúdo e uma no
  celular; a matriz, na largura inteira, embaixo. Ela rola de lado por dentro o
  mesmo que antes no celular (+985 px).
- **Desempenho**: a faixa de seis números entre os sinais vitais e os gráficos
  saiu (um resumo só antes do primeiro gráfico); os números foram para dentro
  do painel do gráfico que os desenha. 1440×900: 2,22 → 2,34 telas com o "Como
  ler" ligado e 2,26 desligado (o que sobra é a linha "O seu número" da
  contribuição, que fica sempre); celular 5,75 → 6,38 e 6,05 (a subnavegação em
  duas linhas, com as páginas novas do Risco, e o botão "Como ler" numa linha
  própria contam uns 85 px). A tabela do ano a ano continua rolando de lado por
  dentro no celular (+454 px, como antes).
- O script de medida ganhou `desempenho-risco-anda-junto` e
  `desempenho-risco-de-onde-vem`; `desempenho-risco` é a primeira página.

Capturas, ao lado do repositório: `layout-shots/ux-f3-antes` e `-depois` (e os
`-claro`); com o "Como ler" desligado, `layout-shots/ux-f3-como-ler-desligado`.

**Acabamento da frente (design-engineer).** Cor, movimento e efeitos em
[design.md](design.md) § 6.1, "Acabamento das quatro páginas". No layout,
medido na demonstração (escuro e claro iguais):

| Página | 1440×900 antes → depois | celular 390×844 antes → depois |
|---|---|---|
| Desempenho | 2,44 → 2,36 | 6,40 → 6,13 |
| Risco | 1,38 → 1,38 | 3,63 → 3,60 |
| Risco: o que anda junto | 2,31 → 2,31 | 4,89 → 4,87 |
| Risco: de onde vem | 3,36 → 3,36 | 11,57 → 11,58 |

- O Desempenho encolhe porque os números dentro dos painéis perderam a caixa
  (o recheio dela): mesmos números, menos moldura.
- No celular, a cápsula do período tem duas linhas de três e a da janela do
  Risco três e duas (as duas de baixo mais largas); o "Como ler" fica na linha
  dele, à esquerda.
- As cinco barras das partes do risco se distribuem na altura do gráfico ao
  lado: o vão antes do "como ler" sumiu sem mudar a altura da linha.
- Nenhuma rolagem lateral nova: a tabela do ano a ano (+454 px) e a matriz
  (+985 px) continuam rolando por dentro, como antes.

Capturas: `layout-shots/ux-f3-eng-antes[-claro]` e `ux-f3-eng-depois[-claro]`.
Movimento provado por sonda (`pw-aporte/f3e-probe.mjs`: valor cru por quadro
desde que a marca aparece, em carga fria, depois de sair e voltar, na troca de
janela e com "menos movimento"); interações em `pw-aporte/f3e-shot.mjs`.

## 24. Revisão de usabilidade, etapa final: troca de tela, fundação e acessibilidade

O contrato está em [design.md](design.md) ("Cor: os tokens e o que o teste
confere", "Movimento", "Acessibilidade" e as decisões de 2026-12-01 da etapa
final). O que muda no layout e no tempo:

### Troca de tela

Medida no **build de produção com a demonstração** (`vite build --mode demo`,
o service worker do msw copiado para o `dist`, `vite preview --mode demo`), em
Chromium sem janela, 1440×900, máquina dividida com outras frentes; 10 saltos
(trilho e subnavegação, inclusive os que fazem a subnavegação aparecer ou
sumir) × 3 rodadas; tempo do clique até o quadro em que a coisa aparece.

| | Antes (`7cf25ed`) | Depois |
|---|---|---|
| Navegação marcada (mediana) | 77 ms | 78 ms |
| 1º quadro da tela nova (mediana / pior) | 301 / 693 ms | 78 / 93 ms |
| Tela nova a meia opacidade (mediana / pior) | 301 / 693 ms | 91 / 133 ms |
| Tela opaca (mediana / pior) | 413 / 815 ms | 232 / 299 ms |
| Última mudança no DOM, com as contagens (mediana) | 1.122 ms | 704 ms |
| CPU ×4 (aparelho modesto): 1º quadro (mediana / pior) | 338 / 800 ms | 137 / 264 ms |

A espera era o `AnimatePresence mode="wait"` do `Shell`: a tela nova só
montava depois da saída da antiga, e quando a subnavegação aparecia ou sumia
(Aportar ↔ qualquer área) o botão do `Segmented`, então com `layoutId`,
animava o deslocamento pela projeção de layout do `motion` e prendia a saída
por ~0,7 s. A tela nova agora monta no quadro do clique (a montagem custa
~50–70 ms de React no fio principal nas telas pesadas, medido por trace) e
entra com o próprio fade; o destaque do segmentado desliza por
`useSlidingMark`. Testado e descartado: `useDeferredValue` na tela (a
navegação responder antes e a tela vir depois) deu 95 ms no 1º quadro, pior.

### Rolagem na troca de tela

A tela nova abre do topo. O Voltar, o Avançar e o recarregar devolvem o ponto em
que a pessoa estava, em qualquer tela (`lib/historyEntry.ts`, ligado pelo
`Shell`). Nunca com animação.

- **O navegador não faz isto sozinho aqui.** Com `scrollRestoration = "auto"` ele
  rola uma vez, entre o `popstate` e o `hashchange`: ainda é a tela que sai, que
  dá um pulo, e a nova chega sem o ponto. Por isso `manual`, dito a cada entrada
  (no Safari, a entrada nova nasce em `auto`).
- **Cada entrada do histórico tem um nome**, em `history.state`, e o ponto dela
  fica guardado na aba (`sessionStorage`, as 50 mais novas). Quem troca o endereço
  sem entrada nova usa `replaceHash`, que mantém o nome; o ESLint recusa o
  `replaceState` direto.
- **A lista chega depois dos dados.** O ponto espera a página ter altura para ele
  (até meia tela antes, já vale: a página pode ter encurtado) e acompanha o que
  ainda cresce acima. Para no primeiro gesto da pessoa (roda, toque, tecla), na
  primeira rolagem que não é daqui e, no máximo, em 4 s. Quem rolou antes dos
  dados não é puxado.
- **A mesma tela com outro recorte** (`?periodo=`, a folha que abre) fica onde
  está. De um ativo para outro, a tela é outra: abre do topo.
- **Quem salta até uma seção pelo endereço** (`?secao=`, `?termo=`) só salta na
  chegada (`isReturning`): na volta, vale o ponto em que a pessoa estava.

Conferido em Chromium e WebKit, a 1440 e 390 px: Carteira → ativo → Voltar →
Avançar, a folha aberta numa aba, o Início até as notícias, recarregar e a
resposta lenta. No Voltar, o primeiro quadro da Carteira já é o do ponto certo.

### Altura das telas

Capturas de antes e depois em `layout-shots/ux-final-visual-antes[-claro]` e
`-depois[-claro]` (1440×900, 1920×1080, iPad e celular 390×844). Nenhuma tela
ficou mais alta: Carteira 1728 → 1723 px em 1440 e 3225 → 3220 no celular;
Todas › Carteira 1782 → 1775; Rastreador 1608 → 1554 (a coluna do ativo mais
larga tira uma linha de metade dos nomes). As outras ficaram iguais ao pixel.
Os tamanhos soltos que viraram token arredondam para o degrau mais próximo
sem crescer (1,1rem → `--text-lg`); onde 0,98 virou 1rem, a entrelinha
compensa.

### O que mais foi medido

- **Menos movimento**: sonda em carga fria nas 37 rotas com
  `prefers-reduced-motion`: nenhuma entrada a meio caminho (era 1 a 3 quadros
  no estado de partida), nenhuma transformação com quadro intermediário (o
  `motion` salta), nenhum desfoque.
- **Termo e pontuação**: parágrafo estreitado de 1 em 1 px de 140 a 360 px;
  "Selic" e ")" em linhas diferentes em 9 larguras antes, 0 depois.
- **Botão do segmentado**: no meio do deslize (92 ms) o `transform` computado
  está a −75 px do destino; em 450 ms, no lugar.
- **Alvos de toque** (390, toque): chips, ícones pequenos, links de ação, "x"
  do comparador, chave "Com proventos", símbolo de ativo nas tabelas e campos
  densos chegam a 44 px; ficam abaixo só o termo do glossário e o link dentro
  de frase (a exceção de alvo em linha de texto).
- **Foco**: Tab por todas as rotas no claro; todo controle tem marca (o anel,
  ou a borda do campo na cor do anel).
- **Nome acessível**: nenhum controle sem nome nas 37 rotas (os cinco
  `MoneyInput` apontados na F5 têm rótulo; não se reproduziu).

Sondas fora do repositório, em `pw-aporte/fin-e-*.mjs`.

## 25. Planejar › Estratégias e o caminho no Aportar (Metas, fase 1, frente C)

O contrato está em [design.md](design.md) (§ 9.1 e as decisões de
2026-12-04). O que muda no layout:

- **Quadro "Lado a lado"** por `@container` do `.panel`: até 700 px, um cartão
  por caminho; de 700 a 1100 px, dois por linha; a partir de 1100 px, tabela.
  Na tabela, a coluna do nome tem pelo menos 9 rem, e as outras quebram na
  palavra.
- **Rendimento por ativo**: tabela acima de 820 px de contêiner, cartões
  abaixo. **Sensibilidade**: empilha abaixo de 560 px.
- **Mês a mês** e **No tempo** lado a lado (`.strategies__pair`) a partir de
  1440 px; uma coluna abaixo disso.
- **Segmentados** da página e do "Como este aporte entra?" em largura inteira
  abaixo de 640 px, com a opção em até duas linhas.
- Os campos novos (objetivo, prazo, parte da classe) usam `.text-input`. No
  cabeçalho, têm a altura do segmentado ao lado (`--touch`, `--r-sm`).

Verificado na demonstração (`vite --mode demo`), em Chromium sem janela
(Playwright), a 1440 e a 390 px, claro e escuro: Estratégias (renda,
patrimônio e classe sem prazo) e Aportar com o direcionado calculado. A
rolagem lateral do documento ficou em 0 em todas as capturas. Antes do ajuste
das tabelas, era de 203 px a 1440 e de 60 px a 390.

## 26. Metas, fase 1 integrada: prazo único, link e o mesmo valor em cada caminho

O contrato está em [design.md](design.md) (§ 9 e § 9.1, decisões de
2026-12-04). O que muda no layout:

- **Campo de prazo** (`.deadline-field`): o mesmo em Objetivos e Estratégias,
  rótulo em cima, `input type="month"` e o estado escrito embaixo, com
  "Guardar este prazo" e "Voltar a …" como links na mesma linha. No cabeçalho
  de Estratégias ele tem a altura do segmentado; abaixo de 640 px, largura
  inteira.
- **"Estratégias deste objetivo"** no cabeçalho da faixa, antes de Editar e
  Remover; abaixo de 640 px o grupo vira `display: contents` e o link desce
  para o fim do cabeçalho em largura inteira (`order: 3`).
- **Quadro de Estratégias**: a célula do prazo ganha uma terceira linha (a
  faixa) e a do aporte, "o aporte de hoje já basta", em tinta apagada; quem
  quebra é a linha, não a coluna. Onde o nome da coluna tem termo do
  glossário, a seta de ordenar é um botão de 24 px ao lado do nome (sem botão
  dentro de botão).
- **"O mesmo valor em cada caminho"** (`.same-paths`), no fim do plano, na
  grade de baixo ao lado de Avisos e "Seus objetivos": a lista é um
  contêiner; acima de 640 px de lista, quatro colunas por linha (nome e os três
  números); abaixo (a coluna de ~400 px ao lado de "Seus objetivos", e o
  celular), cada linha empilha com o rótulo à esquerda e o valor à direita.
- **"E se" da renda empilhado** (até 560 px de contêiner): cada número numa
  linha inteira, rótulo à esquerda e valor à direita. Na grade de duas colunas
  de antes, o valor do aporte espremia o rótulo do capital palavra por
  palavra; a faixa de renda a 390 px caiu de 4.344 para 2.988 px e a página de
  Objetivos, de 10.206 para 8.849 px.

Verificado na demonstração (`vite --mode demo`), em Chromium sem janela
(Playwright), a 1440 e a 390 px, claro e escuro: Objetivos, Estratégias
(renda), Aportar com o plano e o painel novo, e Carteira › Posições com um
aporte registrado pelo painel. Rolagem lateral 0 em todas; nenhum erro no
console. A captura de página inteira de Estratégias mostra o trilho da
navegação só no topo: ele é `sticky` com `100dvh`, e a captura não rola.
Rolado até o fim da página, o trilho está inteiro na tela (topo a 0 px,
868 px de altura numa janela de 900).

## 27. Metas, fase 2, frente H-front: a cesta pelos seus critérios

Medido na demonstração (`vite --mode demo`, Chromium sem janela, Playwright),
a 1440 e a 390 px, claro e escuro: Estratégias (visão 7 e a linha da cesta no
quadro), Aportar com a cesta e Para estudar, Rastreador com a coluna Seus
critérios e a Página do ativo da B3 (FAKE11) e dos EUA (ACME), mais os
cenários `?cenario=cesta-vazia`, `cesta-carteira`, `sem-lista` e
`sec-desligada`. Rolagem lateral 0 em todas; nenhum erro novo no console.

- **Tabela da cesta a 1440**: oito colunas (Respostas e aderência juntas). O
  intervalo da nota completa cabe em duas linhas; antes, com nove colunas,
  quebrava em três.
- **Para estudar a 1440**: duas colunas de membros (mínimo 30 rem cada); com
  onze membros a lista caiu de cerca de 4.000 para 1.850 px. A 390, uma
  coluna.
- **Rastreador**: a coluna Seus critérios é a última, com largura máxima de
  9,5 rem para a contagem; a tabela continua rolando dentro do próprio
  contêiner, como antes, e a página não rola de lado.
- **Cesta a 390**: cada linha empilha numa coluna, rótulo à esquerda e valor
  à direita; o membro de fora leva o aviso inteiro logo abaixo, com Estudar e
  Adicionar à carteira em largura inteira (alvo de 44 px).
- **Segmentado "Como este aporte entra?" a 390**: "Cesta pelos seus
  critérios" quebra em três linhas dentro da opção, sem rolagem lateral.

## 28. Planejar › Estratégias e a página Cesta (frente B, 2026-12-09)

O contrato está em [design.md](design.md), nas decisões de 2026-12-09 da
frente B. O que muda no layout:

- **A régua sai de Estratégias** e ganha a página **Cesta**, que mostra 50
  linhas por página. No lugar, Estratégias fica com o painel "A cesta pelos
  seus critérios": a cesta de hoje e um link com a contagem.
- **Valor e Tempo** (`.vt`) vem antes do quadro, numa tabela de layout fixo:
  nome 26%, Valor 28%, Tempo e prazo no resto. Os números usam a fonte de
  exibição em `--text-2xl`, com barras de 8 px. Abaixo de 760 px de
  contêiner, cada caminho empilha, e o "sem conta" do caminho que não fecha
  fica só no motivo. No patrimônio, um par só ocupa o lugar da tabela.
- **Tabela da régua** (`.ruler-table`): linhas de 40 px a 1440, com o
  cabeçalho preso ao rolar a partir de 561 px de contêiner (abaixo de 960 px,
  preso sob a barra do celular, `--sticky-top-mobile`). O nome do ativo tem
  no máximo 7,5 rem. Até 560 px, cada linha empilha em quatro pares de
  células: ativo e estado, respostas e aderência, nota e rendimento, liquidez
  e marcas.
- **Filtros** (`.ruler-filters`): a busca, os chips com contagem num
  `fieldset` "Mostrar", a ordem e, embaixo, a frase de estado com o link que
  desfaz. Os motivos de fora são chips numa lista. Os botões de página têm
  40 px.

Medido na demonstração (`vite --mode demo`, Chromium sem janela, Playwright
1.65.1, `scripts/measure-layout.mjs` com as quatro telas novas), a 1440 e a
390 px, nos temas escuro e claro, com as mesmas alturas nos dois. Rolagem
lateral 0 em todas as telas. No teclado, todo controle da Cesta recebe o
anel de foco, Enter e Espaço ligam e desligam os chips, e o link de
Estratégias abre a Cesta com o objetivo e as classes.

| Tela | 1440 antes | 1440 depois | 390 antes | 390 depois |
|---|---|---|---|---|
| Estratégias, renda (`?objetivo=g-1`) | 11.389 | 7.035 | 29.608 | 16.395 |
| Estratégias, patrimônio (`?objetivo=o-1`) | 9.676 | 4.629 | 25.061 | 11.464 |
| A cesta, antes dentro de Estratégias | 6.428 | — | 15.588 | — |
| Cesta, renda (`planejar/cesta?objetivo=g-1`) | — | 3.847 | — | 11.592 |
| Cesta, patrimônio (`planejar/cesta?objetivo=o-1`) | — | 3.833 | — | 11.759 |

Alturas em px. A meta era Estratégias abaixo de 10 mil px a 1440 e no máximo
50 linhas por página na Cesta. Estratégias com o objetivo de FIIs (valor numa
classe) mede cerca de 5.060 px a 1440.

## 29. Movimentos: a página, a seção do ativo e o bloco da Carteira (frente movimento-tela, 2026-12-23)

O contrato está em [design.md](design.md), § 16. As medidas abaixo são as do CSS e
as dos testes de geometria (`movementDrawing.test.ts`); a altura das telas
renderizadas ainda não foi medida no navegador.

- **Página** (`.movements`, `container: page`). Contexto em duas colunas a partir de
  1.000 px de contêiner, na razão 1 : 1,2: O dia em cima de 60 pregões à esquerda, Por
  setor à direita. As duas terminam juntas, e a sobra de altura vai para os 60
  pregões. Abaixo disso, uma coluna na mesma ordem.
- **Lista** (`.movements-table`, dentro de `WideTable`). No dia, oito colunas; no
  período, seis. O ativo tem no mínimo 10 rem. Entre 561 px e a largura em que a
  tabela cabe, ela rola de lado por dentro com o ativo preso; a página não rola. O
  cabeçalho fica preso no alto (abaixo de 960 px, sob a barra do celular). Da segunda
  tela em diante, uma barra de 44 px com a contagem e "Voltar aos filtros" fica
  presa, e o cabeçalho para embaixo dela.
- **60 pregões**: o desenho ocupa a altura que sobra no cartão, de 220 a 340 px. O
  número do dia cortado mora entre a barra e a data, em faixas de 14 px (uma por
  número vizinho, até três), e a faixa do pregão escolhido para na ponta das barras.
- **Filtros da lista**: a partir de 1.150 px de contêiner, Setor, Buscar e "Ordenar
  por" ficam numa linha de base só, com o último encostado à direita. Abaixo disso,
  "Ordenar por" desce para a linha seguinte.
- **Cabeçalho da página**: o título na linha inteira, os controles embaixo, em toda
  largura.
- **Celular estreito** (conteúdo de até 18 rem, a tela de 320 px): os segmentados do
  painel ocupam a largura toda com o texto um passo menor, e a tabelinha de períodos
  desce um passo de texto. Nenhum número nem cabeçalho dela quebra.
- **Lista no celular** (até 560 px de contêiner): duas linhas por papel, com 56 px no
  mínimo: ticker, leitura e variação; embaixo, negócios, volume e, se for outra, a
  medida que ordena, à direita. A linha inteira é o link. As que estão fora da tela não são
  desenhadas (`content-visibility`).
- **Pé da lista** (`.show-more`): 30 papéis por vez, 15 até 640 px de janela. Dois
  botões de 44 px no centro; no celular, "Mostrar mais" na largura toda e "Mostrar
  todos" embaixo.
- **Por setor no celular**: duas linhas por setor, cerca de 57 px. A célula do nome
  cobre as duas e usa a grade da linha (`subgrid`): o texto de baixo ocupa a largura
  toda, e a linha inteira é o botão.
- **Seção do ativo**. Porquê, origem e notícias em duas colunas onde o painel tem
  lugar, uma na folha e no celular. Régua: 48 px de desenho e uma faixa de rótulo de
  20 px em cada beira, duas quando os rótulos se encostam. Barras de 14 px, com o nome
  e o número ao lado a partir de 440 px e em cima delas abaixo disso.
- **Alturas guardadas**: a seção guarda 1.500 px na página e 900 px na aba da folha
  até montar; as notícias, 320 px; a linha embaixo de cada desenho e o bloco da
  Carteira (132 px, três linhas) não mudam de altura quando o texto muda.
- **Toque**: seletor de pregão, setas, linhas do bloco da Carteira e fichas com 44 px
  onde o ponteiro é o dedo. O histograma tem um controle deslizante invisível para o
  teclado; nos 60 pregões, quem escolhe é o seletor.
