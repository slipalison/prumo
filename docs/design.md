# Desenho da interface

## A ideia em uma frase

**Uma pergunta por tela.** A tela de abertura, Início, pergunta "como está a
carteira hoje?" e leva a cada resposta inteira. A tarefa do produto segue a mesma:
"quanto você vai aportar?", no lugar vizinho da navegação. Todo o resto — carteira,
metas, critérios — existe para essa resposta ficar certa, e fica a um toque de
distância, nunca no caminho.
A navegação agrupa as telas pela pergunta de quem usa (Início, Aportar, Carteira,
Renda, Agenda, Desempenho, Análise, Mercado, Planejar, Impostos, Ajustes) e **nada fica
escondido**: toda funcionalidade tem nome à vista e está a até dois cliques
(§ "Navegação").

## Identidade: o fio de prumo

O prumo é o peso na ponta de um fio que mostra a vertical verdadeira. É a
metáfora do produto: a carteira **balança**, e o aporte certo a traz de volta ao
eixo.

- **Marca:** um peso de prumo (gota invertida facetada) pendurado num fio fino.
- **Animação-assinatura:** enquanto calcula, o prumo **balança** e vai
  amortecendo até parar no centro (mola amortecida, ~1,2 s). Parou = carteira no
  eixo. É o loading do cálculo, a animação do vazio e o selo de sucesso.
- **Marcador de meta:** nas barras de cada classe, a meta é uma linha vertical
  fina com um pequeno prumo no topo — o "eixo" daquela classe.

## Atmosfera

Escura por padrão, com tema claro completo (a escolha da pessoa vence o
sistema; "sistema" remove o atributo e deixa a media query mandar).

- **Fundo aurora:** três a quatro manchas de gradiente (índigo, teal, violeta,
  um toque de âmbar) muito desfocadas, derivando devagar (40–60 s por ciclo),
  sobre um quase-preto azulado. Por cima, ruído granulado sutil (SVG
  `feTurbulence`, opacidade ~4%) para tirar o aspecto de gradiente digital.
- **Vidro:** cartões com `backdrop-filter: blur(20px) saturate(140%)`, fundo
  translúcido, borda de 1px em gradiente (máscara) que acende onde o cursor
  passa (spotlight radial que segue o ponteiro por variáveis CSS).
- **Dourado = dinheiro.** O acento principal é um âmbar/ouro quente; aparece no
  número do aporte, no botão principal, no que vai ser comprado e na série da
  carteira. Nunca como decoração gratuita, nem como marca de "escolhido" (o
  seletor de visão é neutro: ver "Personalidade e princípios visuais").
- **Tipografia:** Inter Variable para texto; Space Grotesk Variable para
  números grandes e títulos (algarismos tabulares nos valores). Fontes
  empacotadas (`@fontsource-variable/*`), nada de CDN.

### Cores das classes

Sete tons distintos, legíveis sobre o fundo escuro e o claro, sempre
acompanhados de nome (cor nunca é a única pista). Nenhum se confunde com o
dourado da carteira, e o teste confere a distância (`styles/palette.test.ts`):

| Classe | Tom |
|---|---|
| Ações Nacionais | verde-esmeralda |
| Fundos Imobiliários | amarelo-citrino (era âmbar: confundia-se com o dourado do dinheiro) |
| Ações Internacionais | azul-céu |
| REITs | rosa-orquídea |
| Criptomoedas | violeta |
| Renda Fixa | laranja-cobre |
| Renda Fixa Internacional | lavanda |

### Ícone do ativo

Cada ativo, em qualquer lista (Carteira, plano e registro do aporte, Renda,
busca de símbolo, Análise, Impostos, Rastreador, Seguidos, Lista de estudo, a
régua da Cesta e Para estudar), leva um círculo à esquerda do nome
(`AssetIcon`, quatro tamanhos: 24 px nas listas e tabelas, 36, 44 e 56 px no
cabeçalho da Página do ativo). O nome do ativo sempre está ao lado, então o
ícone é **enfeite**: `aria-hidden`, e a imagem leva `alt=""`.

- **Logo**, quando o servidor tem: um `<img>` de
  `/api/v1/icons/<símbolo>?v=<versão>` (mesmo domínio, CSP intacta), com
  `loading="lazy"` (no cabeçalho da página, `eager` e prioridade alta),
  recortado no círculo (`--r-pill`). O servidor diz o **encaixe**: `bleed`
  (o SVG da brapi, com fundo próprio, cobre o círculo) ou `inset` (o logo
  transparente dos EUA pousa numa **placa** com 16% de folga, `--logo-plate`
  para marca escura e `--logo-plate-dark` para marca clara; a placa é do logo,
  não do tema). Um **anel de 1 px** (`--border-strong`) por cima desenha a
  borda do logo que tem a cor do painel.
- **Iniciais do ticker** (`ITSA4` → IT; sem ticker, as do nome: `Caixa Reserva`
  → CR) no círculo **com a cor da classe**, quando não há logo. A tinta é
  `--icon-ink`: escura sobre as cores claras do tema escuro, branca sobre as
  cores escuras do tema claro; **4,5:1 ou mais** nas sete classes e no neutro,
  nos dois temas (conferido por teste, `lib/assetIcon.test.ts`). Sem como dizer a
  classe (lista que só traz o ticker e o ticker não ajuda), o círculo é neutro.
- **Desenhos próprios**, sem fonte externa, para o que não tem logo de empresa:
  Tesouro (um frontão com colunas), bitcoin (um "B" com dois traços) e cripto
  genérica (uma moeda com um losango), na cor da classe. O nome da marca vai
  como texto, nunca no desenho. O logo vence o desenho (um ETF de bitcoin da B3
  mostra o logo do gestor).
- **Não pisca**: o círculo de iniciais está sempre por baixo; o logo fica
  transparente até o `load` e só então aparece. Se a imagem falha, ela sai e
  ficam as iniciais (uma versão nova do logo tem nova chance).
- **Sem 404 em cascata**: a tela consulta `GET /icons` uma vez e só pede a
  imagem do que está na lista. Logo de ativo recém-adicionado chega em segundos
  e aparece quando a lista é pedida de novo (ao voltar para a aba ou ao abrir uma tela, se já passou 1 minuto da última).

## Personalidade e princípios visuais

O Prumo deve parecer **preciso, calmo e vivo** para quem cuida do próprio
dinheiro:

- **Preciso:** número alinhado e tabular, eixo redondo, cor com significado
  fixo, contraste conferido por conta (não por olho).
- **Calmo:** superfícies neutras dominam; um só destaque (o dourado) e ele é
  do dinheiro; o que está escolhido, apontado ou em foco fala baixo.
- **Vivo:** o gráfico entra desenhando e responde ao ponteiro, ao toque e ao
  teclado. É o momento expressivo da tela; o resto fica quieto para ele
  aparecer.

Cada decisão de acabamento é conferida contra esses três. Os princípios:

1. **A beleza vem de espaço, alinhamento, hierarquia e consistência**, nessa
   ordem. Cor, sombra e movimento são acabamento por cima.
2. **Poucos valores, usados sempre do mesmo jeito**: um destaque, duas
   famílias de fonte com papel fixo, uma escala de raio (`--r-*`), sombra só em
   quem flutua, quatro durações de resposta e três de gráfico.
3. **Dourado é dinheiro e ação principal.** Seleção (o `Segmented`, a pílula
   escolhida) é uma superfície neutra um passo acima (`--surface-raised`), para
   o seletor não disputar com a série da mensagem.
4. **Separar por espaço, depois por superfície, por último por linha.** O
   painel em repouso não projeta sombra (`--shadow-panel`); sombra projetada é
   de quem flutua (folha, menu, aviso, balão).
5. **Um efeito por superfície.** O vidro desfoca; o véu da folha só escurece.
6. **Todo interativo tem todos os estados**: padrão, ponteiro, foco visível,
   pressionado, desabilitado, carregando; erro e escolhido quando cabem. O anel
   de foco é um só (`--focus-ring`, 2 px + 2 px) e passa de 3:1 em toda
   superfície dos dois temas.
7. **Movimento tem função** (de onde veio, o que mudou, para onde olhar) e
   **nunca custa leitura**: o dado final está no DOM desde o primeiro quadro
   para o leitor de tela e para o teste, e quem pede menos movimento recebe o
   estado final.
8. **Nada some para ficar limpo** (ver "Recolher, cortar ou apagar conta como
   tirar"). O ruído que sai é borda, sombra, halo e cor repetida, nunca dado.

## Cor: os tokens e o que o teste confere

Tudo em `styles/tokens.css`; as telas usam só os nomes. Estrutura:

| Grupo | Tokens | Papel |
|---|---|---|
| Página e superfícies | `--bg`, `--surface` (o vidro), `--surface-strong` (opaca), `--surface-popover` (o que flutua), `--surface-sunken`, `--surface-hover`, `--surface-raised` (o escolhido) | elevação por superfície |
| Linhas | `--border`, `--border-strong`, `--border-field` (campo: 3:1) | |
| Texto | `--text`, `--text-muted`, `--text-subtle` | hierarquia por tom antes de tamanho |
| Destaque | `--gold-1`, `--gold`, `--gold-2`, `--gold-ink`, `--gold-text` | dinheiro e ação principal |
| Semânticas | `--success`, `--danger`, `--info`, `--warning` | direção de valor e estado, sempre com sinal, seta ou palavra; `--warning` (âmbar) é o "a ver", que não é dinheiro nem erro |
| Foco | `--focus-ring` | o anel, igual em todo o produto |
| Séries | `--series-portfolio`, `-cdi`, `-ipca`, `-ibov`, `-ifix`, `-context` | uma cor por coisa (ver "Gráficos e números › Cor") |
| Classes | `--c-<classe>` | só quando o assunto é a classe |
| Categorias | `--cat-1` … `--cat-7`, `--cat-other`, `--cat-none` | setor, pagador: sem cor fixa no produto |
| Sombra e véu | `--shadow-panel`, `--shadow-raised`, `--shadow-md`, `--shadow-lg`, `--scrim` | |
| Gráfico | `--chart-grid`, `--chart-baseline`, `--chart-label`, `--chart-reference`, `--chart-dim` | estrutura e o recuo de quem não é apontado |
| Logo | `--logo-plate`, `--logo-plate-dark` | a placa do logo transparente, escolhida pelo logo |
| Fonte | `--font-display`, `--font-mono` | o mono só no que se copia ou confere caractere a caractere (CNPJ, ISIN) |

Tamanho e raio também só por token: texto `--text-2xs` (0,7rem), `-xs`
(0,75), `-sm` (0,85), `-md` (0,92), `-base` (1), `-lg` (1,05) e, para número e
título que pesam mais, `-xl` (1,15), `-2xl` (1,3), `-3xl` (1,5), `-4xl` (2,2);
raio `--r-2xs` (3 px: ponta de barra, quadradinho de legenda), `--r-xs` (6 px:
célula, selo), `--r-sm` 12, `--r-md` 16, `--r-lg` 22, `--r-xl` 28,
`--r-pill`. Exceções com motivo: o tamanho fluido (`clamp`) dos números de
destaque e dos títulos de página, os rótulos em px do Sankey (SVG) e os dois
do trilho do celular, e os raios aninhados da navegação.

Os neutros são azulados (matiz 270), tingidos na direção do fundo. No escuro
as séries ficam mais claras que no claro (L 0,71–0,82 em OKLCH contra
0,54–0,63): cor de linha lida sobre fundo escuro precisa de luz, não de
saturação.

O que `styles/tokens.test.ts` e `styles/palette.test.ts` conferem, nos dois
temas, com a superfície translúcida pousada sobre `--bg`:

| Par | Mínimo |
|---|---|
| Texto (`--text`, `-muted`, `-subtle`, `--gold-text`, `--success`, `--danger`, `--info`, `--warning`) sobre o vidro, o painel opaco e o balão | 4,5:1 |
| O âmbar de aviso contra o dourado, o dourado do texto e o vermelho | ΔE ≥ 0,08 |
| Ponto de cada tipo de evento da Agenda (`--agenda-*`) sobre as três superfícies; o texto de corte e de aumento | 3:1; 4,5:1 |
| Série, classe e categoria sobre as três superfícies | 3:1 |
| Anel de foco sobre a página e as três superfícies | 3:1 |
| Borda de campo sobre as três superfícies | 3:1 |
| Tinta do botão principal sobre cada parada do degradê dourado | 4,5:1 |
| Tinta do ícone do ativo sobre cada classe (`lib/assetIcon.test.ts`) | 4,5:1 |
| A série da carteira contra cada classe e cada categoria (distância em OKLab) | ΔE ≥ 0,08 |
| Classe contra classe; categoria contra categoria | ΔE ≥ 0,06 |
| O cinza de contexto fica abaixo do texto apagado | recua |
| O tema "do sistema" claro repete o claro, token por token | igual |

Colisões aceitas, porque são papéis que nunca dividem a mesma marca e a cor
nunca é a única pista: verde de alta × Ações Nacionais, IPCA × Renda Fixa, CDI
× Ibovespa (o tracejado distingue).

## Movimento

Biblioteca `motion` para o que depende de estado (folha, número que conta,
valor que muda de lugar) e **CSS** para as entradas (só `opacity`, `scale`,
`translate` e `clip-path`: sem JavaScript por item, e inertes no teste). Os
tokens moram em `lib/motion.ts` e em `styles/tokens.css`, com um teste que
confere que os dois lados não se separam.

### Duas famílias, dois tetos

| Família | Tokens | Teto | Para |
|---|---|---|---|
| **Resposta** | `DURATION` / `--dur-instant` 90 ms, `-fast` 140, `-base` 200, `-slow` 280; `SPRING.snappy`, `.enter`, `.value`, `.magnet` | ~300 ms | o que acontece porque a pessoa agiu: pressionar, abrir folha, trocar de tela, de visão ou de período |
| **Entrada de gráfico** | `CHART` / `--chart-dur-draw` 480 ms, `-grow` 360, `-pop` 280 | 0,5 s (0,75 s com a cascata) | a linha que se desenha, a barra que cresce, a rosca que varre, a bolha e a célula que surgem |

Curvas: `EASE_OUT` (`--ease-out`) em tudo que entra ou responde; `EASE_IN`
(`--ease-in`) no que sai, sempre mais rápido do que entrou; `EASE_IN_OUT`
(`--ease-in-out`) no que se move dentro da tela; linear só em movimento
contínuo. **Cascata:** `STAGGER` 30 ms por item, com teto de `STAGGER_MAX` 8
itens (240 ms): do nono em diante entram juntos (`staggerDelay`, `--stagger`,
`--stagger-max`).

Ficam fora dos tetos, por serem ambiente ou identidade: a aurora, o prumo que
balança enquanto calcula, o brilho do esqueleto, o pulso do "Ao vivo" e o
lampejo de 1,6 s do preço (que diz o sentido).

### Primitivas

| Para | Use | Como é |
|---|---|---|
| Entrada de painel, bloco ou item de lista | `<Reveal index>` (`components/Reveal.tsx`, classe `.m-enter`) ou `listItem(index)` no `motion` | sobe 6 px com fade em 200 ms, em cascata |
| Troca de visão ou de período num painel | **automática**: o `Segmented` dentro de um `Panel` avisa o painel (`components/viewSwap.ts`) e o corpo reentra | fade + 4 px em 200 ms, sem remontar o conteúdo (campo, foco e estado ficam) |
| A mesma troca fora de um `Panel`, ou quando se quer o gráfico entrando de novo | `<ViewSwap view>` (`.m-view`) | monta o conteúdo de novo: as marcas do gráfico redesenham |
| Número que muda | `<CountUp>` | conta até o valor em 0,48 s desacelerando (`CHART.draw`, `EASE_OUT`): termina com o gráfico ao lado; nasce em 92% do valor, nunca do zero, e o valor já visto na sessão nasce pronto; o leitor de tela ouve só o final |
| Carregando | `<Skeleton>`, `<ChartSkeleton height>`, `<RowsSkeleton rows>` | na forma e na altura do que vem (a tela não pula); brilho por `transform` |
| Folha | `sheetMotion` | sobe 48 px com `SPRING.enter`; sai em 140 ms |
| Menu, lista de opções | `popoverMotion` | cresce de 0,97 a partir do gatilho em 140 ms; sai em 90 ms |
| Aviso (toast) | `toastMotion` | sobe 16 px; sai em 140 ms |
| Tela | `screenTransition` | a nova monta no quadro do clique e entra em 200 ms (fade + 6 px); a antiga sai na hora, sem esperar saída (layout.md, "Troca de tela") |
| Destaque que desliza entre opções (a placa e o traço da navegação, o botão do segmentado e do Sim/Não, o traço das abas da folha) | `useSlidingMark` | FLIP pelo WAAPI, só `transform`, no compositor: continua liso enquanto a tela nova monta. Não `layoutId`: a projeção de layout do `motion` mede a página a cada troca de tela |
| Marca que entra desenhando no `motion` | `const enter = useEntrance()` + `initial={enter({ … })}`, com `chartDraw(i)` ou `chartGrow(i)` | nasce no estado final para quem pediu menos movimento |

Regras:

- **`prefers-reduced-motion`:** `MotionConfig reducedMotion="user"` segura as
  transformações; a regra global de `base.css` tira **toda animação CSS**
  (`animation: none`, e não uma de 0,01 ms, que passava 1 a 3 quadros pendente
  no quadro de partida) e deixa as transições instantâneas; `useEntrance`
  cobre o que o `motion` anima por atributo (largura, altura, traço, recorte),
  que o `MotionConfig` deixa passar; filtro (desfoque) também passa por ele, e
  quem o usa troca por um esmaecer (`PlanResult`). Com menos movimento, tudo
  nasce no estado final.
- **O teste não espera tempo:** as entradas em CSS não existem no happy-dom e
  o `motion` é pulado (`test/setup.ts`). Texto, número, `aria-label` e tabela
  já estão no primeiro quadro.
- **`animation-fill-mode: backwards`** nas entradas em CSS: o estado de partida
  só vale durante o atraso da cascata e, terminada a entrada, a animação sai
  de cena (não deixa contexto de empilhamento nem prende um `position: fixed`
  de dentro).
- **`scale` e `translate` (propriedades individuais)** nos `@keyframes`:
  compõem com o `transform` que o elemento já usa para se posicionar.
- **Nada de `filter` persistente** em filho de painel com `backdrop-filter`
  (defeito de composição do Chrome): se precisar, anime só na entrada e termine
  com `transitionEnd: { filter: "none" }`.
- **Animar layout só quando não há saída:** a mira e o balão deslizam por
  `left` (percentual do desenho, quatro a seis elementos absolutos, 90 ms).

Outros movimentos que já existiam e ficam: o **preço ao vivo** pisca na cor do
sentido com a seta ▲/▼ por 1,6 s; as **barras de classe** crescem e o pedaço
do aporte entra em listras douradas; os **cartões do plano** entram em
cascata; o **botão principal** é magnético e brilha no ponteiro; **registrar
aporte** solta o confete dourado; a placa da área e o traço da página deslizam de um
item ao outro (`useSlidingMark`, abaixo); as **pílulas do checklist** têm
mola e a nota vira a cada resposta.

**Destaque que desliza** (`lib/useSlidingMark.ts`): a marca mora no item de
agora e, quando ele muda, parte do lugar e do tamanho da antiga (FLIP) pelo
WAAPI, só com `transform`, em `DURATION.slow` com `EASE_OUT`. Roda no
compositor: uma mola do `motion` roda no fio principal e era engolida pela
montagem da tela nova (medido: o trilho ia de 541 a 229 px sem quadro
intermediário). Com menos movimento, salta.

## Efeitos de gráfico

As primitivas de `styles/chart.css` e de `components/chart/*`. Gráfico novo
usa estas; gráfico antigo migra quando a tela dele é revista.

### Entrada

> **Medido em 2026-12-01** (sondas `uxv-dbg2.mjs`, `uxv-dbg5.mjs` e
> `uxv-probe.mjs`, ao lado do Playwright; Chromium sem janela, modo de
> desenvolvimento, demonstração — sem medida em navegador de verdade nem no
> build de produção):
>
> - **A causa.** O `Shell` troca de tela com `<AnimatePresence initial={false}>`.
>   O `motion` repassa `initial: false` à tela que já estava lá no primeiro
>   desenho, e todo componente `motion` criado dentro dela nasce com a entrada
>   bloqueada, mesmo depois, por um clique (`blockInitialAnimation`, em
>   `use-visual-element`). Na **primeira tela da sessão** o recorte da linha e a
>   máscara da rosca já nasciam no estado final; depois de qualquer troca de
>   tela, animavam. É anterior a esta revisão (`0fa8e13` faz o mesmo).
> - **O conserto, onde foi feito.** `EntranceBoundary`
>   (`components/chart/EntranceBoundary.tsx`) zera o contexto de presença em
>   volta das marcas. Está no recorte do `LineChart` e na máscara do `Donut`:
>   na primeira tela, a linha foi de parada em 656 para 0 → 215 → 552 → 637 →
>   654, e a rosca de parada em 311 para 233 → 298 → 310 → 311. Com "menos
>   movimento", as duas continuam nascendo no estado final. O `Shell` não foi
>   alterado.
> - **O bloqueio saiu na integração.** O `Shell` deixou de passar
>   `initial={false}` ao `AnimatePresence`: a primeira tela entra como as
>   outras, e as entradas pelo `motion` que nascem dentro dela (`ClassBar`,
>   `LimitBar`, barras por `scaleX` com `chartGrow`, `PayerDonut`, barras de
>   progresso) animam já na abertura. Medido em carga fria na Carteira (sonda
>   `uxi-cold.mjs`, mesmas condições): a tela vai de opacidade 0,67 a 1 e as
>   barras de 0,43 / 0,11 / 0 a 1. A `EntranceBoundary` continua no recorte do
>   `LineChart` e na máscara do `Donut` (não faz mal e protege as duas marcas se
>   o `Shell` voltar a mudar). As entradas em CSS não passam pelo `motion`.

| Marca | Primitiva | Como é |
|---|---|---|
| Linha, área | `LineChart` (recorte por série, `chartDraw`) | desenha da esquerda para a direita em 480 ms; **de novo quando o período muda**; a série ligada depois se desenha sozinha; o rótulo da ponta chega com o fim do traço |
| Traço pequeno | `Sparkline` (`.chart-draw`) | idem, por `clip-path` |
| Rosca | `Donut` (máscara, `chartDraw`) | **varre** no sentido do relógio a partir do topo; quando os valores mudam, cada arco escorrega (`SPRING.value`) |
| Faixas da meta | `GoalBands` (`.chart-draw`, `goal-pour`, `.chart-fade`) | a carteira de hoje se estende da esquerda, as fitas descem em cascata e o contorno da meta acende quando elas chegam: ~800 ms ao todo |
| Anéis da meta | `GoalRings` (máscara, `chartDraw`) | o de hoje varre a partir do topo e o da meta vem logo atrás |
| Barra horizontal | `.chart-grow-x` (ou `scaleX` + `chartGrow(i)` no `motion`) | cresce do zero em 360 ms, em cascata |
| Barra vertical | `.chart-grow-y` (`--down` para a negativa); em SVG, `height`/`y` + `chartGrow(i)` | cresce da linha do zero |
| Barra com rótulo junto | `.chart-rise` (`--down`) | revelada por recorte, para o texto não esticar; o rótulo aparece quando ela termina |
| Bolha, ponto | `.chart-pop` | surge de 0,6 a 1 com fade em 280 ms, em cascata |
| Célula de mapa, linha de matriz, faixa de fluxo | `.chart-fade` | acende em cascata (por coluna no mapa de calor e no Sankey, por linha na matriz) |

A posição na cascata vai no `style` (`staggerIndex(i)` → `--i`).

Com `vector-effect: non-scaling-stroke`, linha se revela por **recorte**
(`clipPath` / `clip-path`), nunca por `pathLength`: o Chrome mede o tracejado
da animação em pixels de tela e corta a linha num gráfico mais largo que o
`viewBox`.

### Destaque no ponteiro, no toque e no foco

- **O apontado fica, o resto recua** a `--chart-dim` (opacidade 0,38: o nome e
  o número de quem recua continuam legíveis). No `LineChart`, a série a até
  28 px do ponteiro engrossa 1 px e as outras recuam; longe de todas, nenhuma
  é destacada. Apontar o rótulo da ponta faz o mesmo.
- Para barras, fatias e colunas: o grupo leva `.chart-marks` e cada marca
  `.chart-mark`; o CSS recua as outras no ponteiro (`:hover`, só onde há
  ponteiro), no foco (`:focus-visible`) e quando quem controla marca
  `.is-active` (a linha da lista ao lado, por `Donut active`).
- **Mira e balão** (`ChartTooltip`): a mira é uma régua que some nas pontas e
  desliza de um ponto ao vizinho; cada série tem um ponto com halo da própria
  cor; o balão traz o título da posição e uma linha por série com **o mesmo
  traço do desenho** (cor e tracejado), valor em algarismos tabulares, a série
  apontada em negrito; segue a mira e vira de lado perto da borda sem pular.
  É `aria-hidden`: os números estão na tabela e no resumo.
- **Teclado e leitor de tela:** o `LineChart` é um controle deslizante
  (`<input type="range">` invisível sobre o desenho): ← → andam pelas datas,
  Home e End vão às pontas, ↑ ↓ escolhem a série em destaque, Esc sai; o
  `aria-valuetext` diz a data e o valor de cada série ("29/05/2026: Sua
  carteira +8,00%; CDI +4,00%"), já mascarado com o olho fechado. O anel de
  foco contorna o desenho.
- **Toque:** tocar abre a mira; arrastar na vertical continua rolando a página
  (`touch-action: pan-y`); soltar ou cancelar fecha.

### Troca de visão e de período

- **Visão** (`Segmented` no painel): o corpo do painel reentra (fade + 4 px) e
  o gráfico da visão nova entra com a entrada dele.
- **Período:** as linhas se redesenham (a chave do recorte é o período); os
  números da faixa contam até o valor novo (`CountUp`); as barras e a rosca vão
  ao valor novo com `SPRING.value`.

## Gráficos e números

As convenções de todo gráfico, número e tabela do Prumo. Elas existem para
cada gráfico contar **uma** coisa e a pessoa entender essa coisa sem ler a
legenda. Componente novo nasce assim; componente antigo é ajustado quando a
tela dele é revista. Os dois pilotos que mostram o padrão inteiro são
**Desempenho › Rentabilidade contra os índices** e **Renda › Mês a mês**.

### Pergunta e resposta no topo da tela

- O título da tela continua sendo **a pergunta** ("Você está ganhando do
  CDI?", "Quanto sua carteira paga?"): é a ideia de "uma pergunta por tela".
- Logo abaixo, no `summary` do `PageHeader`, vai **a resposta em uma frase**,
  montada pela mesma regra dos títulos-conclusão da tela ("Em 12 meses, a
  carteira rendeu 96% do CDI: +13,95% contra +14,60%."). Quem só lê o topo sai
  com a resposta; o resto da tela é a evidência, do resumo ao detalhe.
- **Sem a mesma frase duas vezes.** Quando o título do primeiro painel, logo
  abaixo do cabeçalho, já é a resposta (Desempenho em 12 meses: os sinais
  vitais; Carteira › Posições: a distância da meta), o `summary` cala. Ele volta
  a falar quando diz outra coisa (o período mudou, não há metas, "Todas").
- **Ordem das ações do cabeçalho**, igual em toda tela: o recorte (período, ano,
  janela), o "Como ler" e, por fim, o botão principal da tela.
- Página irmã (Risco, Comparar ativos, Rastreador) não é link do cabeçalho: é
  aba da subnavegação (§ "Navegação"). Nas ações do cabeçalho ficam o período, o
  botão principal e o atalho de contexto que leva um dado junto.

### Título-conclusão

- O título do painel de um gráfico é a **mensagem em uma frase**: fato, com
  número, comparação e período. "A carteira rendeu 96% do CDI em 12 meses",
  "6 dos 11 meses fechados chegaram à meta de R$ 500,00", "Renda Fixa está
  34,8 p.p. acima da meta".
- **Nunca conselho.** Nada de "hora de comprar", "barato", "caro",
  "oportunidade", "preço justo", medalha ou ranking de melhor ativo. Destaque
  neutro ("maior valor da linha") pode.
- A regra que monta o título é uma **função pura da tela**
  (`features/<área>/<área>Story.ts`: `performanceStory.ts`, `incomeStory.ts`),
  testada em cada ramo: com e sem referência, no negativo, sem dado, com um
  item só. As peças comuns ficam em `lib/story.ts`: `direction` (o sentido),
  `relationWord` ("acima", "abaixo", "igual"), `tone` (bom, ruim ou neutro
  pelo lado bom) e `percentOf` (a razão "x% de").
- **Sem mensagem, sem conclusão inventada.** Com dado de menos, o título diz
  só o que o gráfico é ("Renda por mês", "Rentabilidade da carteira em 12
  meses").
- **R$ no título passa por `useMoney()`**: com o olho fechado sai "meta de R$
  ••••"; a contagem e o percentual ficam.
- Embaixo do título, o **`subtitle` do `Panel`**: o que se mede, a unidade e o
  período ("Rentabilidade acumulada, de 25/11/2025 a 25/11/2026"). Ele
  descreve a região (`aria-describedby`). Explicação de método continua no ⓘ.
- **O ⓘ segue a última palavra do título**, em `Panel` e em `PageHeader`: os dois
  correm no mesmo bloco de texto, e a folga do ⓘ é reservada no fim do título. Quando
  o título quebra, ele quebra junto; nunca sobra sozinho numa linha. A folga e o
  recuo do ⓘ são a largura dele, no mesmo token (`--info-tip`): se um dia o ⓘ
  mudar de tamanho, o título acompanha (`titleTip.test.tsx`).
- O resumo do desenho para o leitor de tela (`aria-label`) **começa pelo
  título-conclusão** e depois traz os números.
- Painel que não é gráfico (lista, formulário, tabela de consulta) continua
  com rótulo curto.

### Rótulo direto

- O nome e o valor ficam **na série**: `LineChart endLabels` escreve "Sua
  carteira +13,95%" na ponta de cada linha, afastando os rótulos que se
  encostariam (`spreadLabels`, de `lib/chartScale.ts`); a meta e o limite têm
  o rótulo na própria linha, com halo da cor do painel quando passam sobre uma
  barra; o valor que o título cita vai escrito sobre a barra.
- **Legenda só quando o rótulo direto não cabe** (painel com menos de 480 px,
  onde os rótulos da ponta saem) ou quando ela também é o **controle** que
  liga e desliga uma série. Nesse caso ela fica embaixo do gráfico e, no
  painel estreito, passa a trazer os valores.
- Texto nunca usa a cor da série: o traço ao lado do nome faz a ligação.

### Cor

- **Cinza por padrão** (`--series-context`); cor só no que sustenta a
  mensagem. A série da mensagem leva `weight="focus"` (traço mais grosso,
  desenhada por cima, rótulo em negrito); o contexto, `weight="context"`.
- **Uma cor por coisa, em todo gráfico** (`styles/tokens.css`):

  | Papel | Token | Exemplo |
  |---|---|---|
  | A carteira, o seu dinheiro | `--series-portfolio` (dourado) | linha da carteira, cenário base da projeção, a carteira no risco × retorno |
  | A marca da mensagem que não é a carteira | `--series-focus` (o mesmo dourado) | o mês que chegou à meta |
  | CDI | `--series-cdi` (azul) | a referência de "estou ganhando do CDI?" |
  | IPCA | `--series-ipca` (laranja) | |
  | Ibovespa | `--series-ibov` (violeta) | |
  | IFIX | `--series-ifix` (verde-água) | |
  | Contexto | `--series-context` (cinza) | índice que não é a referência da pergunta, barra comum |
  | Meta, limite, teto | `--chart-reference` (tracejado na tinta de texto) | a meta de renda no mês a mês |
  | Classe | `--c-<classe>` | só quando o assunto do gráfico é a classe (composição) |
  | Setor, pagador, ativo escolhido no comparador | `--cat-*`, `--cmp-*` | categorias sem cor fixa no produto (nunca as cores das classes) |

- A cor de uma coisa vale quando ela é o assunto; quando é contexto, ela vira
  cinza (o Ibovespa é violeta no Risco, onde a pergunta é contra ele, e cinza
  no gráfico contra o CDI e no comparador, onde os ativos são o assunto).
  A cor **nunca muda de dono**: azul é o CDI, não "os ativos".
- Verde e vermelho (`--success`, `--danger`) são só **direção de valor** (alta e
  baixa, ou bom e ruim pela comparação), sempre com sinal, seta ou palavra.
- Dourado não é preenchimento padrão de barra: é dinheiro em destaque.
- Toda cor de série passa de 3:1 sobre o painel e sobre o vidro nos dois temas,
  e o cinza de contexto fica abaixo do texto apagado, para recuar
  (`styles/tokens.test.ts`, `styles/palette.test.ts`). No ponteiro e no foco, a
  série apontada sobe e as outras recuam (ver "Efeitos de gráfico").
  A estrutura do desenho usa `--chart-grid`, `--chart-baseline` (o zero) e
  `--chart-label` (as marcas do eixo).

### Número com comparação e direção

- Número sozinho não diz nada: vem com a **referência** (meta, CDI, período
  anterior, média) e o **sentido**. O componente é `components/Delta`:
  "▼ 0,65% abaixo do CDI (96% do CDI)". A seta e a palavra dizem o sentido;
  o tom vem do lado bom (`better`): `up` para rentabilidade, renda e
  patrimônio, `down` para custo, queda e risco, `none` para distância de meta
  (estar acima da meta numa classe não é bom nem ruim, é o fato).
- Quando a pergunta da tela é a comparação, **o tom vai na comparação**, não no
  número: "+13,95%" sem cor (o sinal já está escrito) e "abaixo do CDI" em
  vermelho, em vez de um verde que brigaria com a resposta.
- Diferença entre percentuais em **pontos percentuais** (`formatSignedPoints`,
  "+4,0 p.p."), nunca em %.
- "x% do CDI" (`percentOf`) só com a referência que subiu; com ela parada ou
  negativa, a tela diz a diferença.
- Olho fechado: valor em reais sai como máscara, **sem seta, sem sentido e sem
  cor** (`Delta hidden`, `signedMoney`).

### Formatação pt-BR

- **Um lugar só.** `lib/format.ts` (`formatBRL`, `formatCompactBRL`,
  `formatAxisBRL`, `formatPercent`, `formatSignedPercent`, `formatSignedPoints`,
  `formatSignedBRL`), `lib/money.ts` (os mesmos pela tela: `useMoney()` com
  `brl`, `compact`, `axis` e `quantity`, mais `signedMoney`) e `lib/dates.ts`
  (`isoDay`, `spansYears`, `monthLabel`, `isoMonthLabel`, `MONTH_SHORT`,
  `MONTH_ABBR`, `MONTH_NAMES`). Tela nenhuma escreve formatador
  ou lista de meses própria, nem importa formatador de outra tela.
- **Casas decimais por tipo**, iguais na série inteira: rentabilidade e
  retorno com 2 (faixa, tabela, rótulo, balão); eixo com as casas do passo
  (`signedPercentTick`: "+5%", "+2,5%", "0,0%" num passo de 0,5); peso e
  participação com 1; p.p. com 1 (com 2 quando a diferença subtrai ou soma
  números escritos com 2 na mesma tela: a atribuição do Desempenho e a coluna
  Contra do Rastreador); "% do CDI" sem casa; R$ com centavos em
  posição e lançamento, compacto ("R$ 1,2 mil") em título, aviso e eixo
  (`axis`: "R$ 750", sem centavo à toa).
- **Sinal sempre escrito** em variação (`+`, e o menos tipográfico `−`); o que
  arredonda a zero sai sem sinal.
- Data "25/11/2026", mês "nov/2026"; com o ano sempre que a série passa de um
  ano.

### Escala e eixos

- Eixo em **números redondos** (`niceScale`, de `lib/chartScale.ts`: passos de
  1, 2, 2,5 e 5 vezes uma potência de dez), nunca "+6,6%" ou "+14,4%".
- **Barras sempre do zero.** Rentabilidade e variação com o zero marcado
  (`zeroLine`). Uma linha de patrimônio pode não partir do zero quando a
  mensagem é a distância entre duas linhas.
- Unidade no subtítulo ou no eixo; datas nas pontas.
- O desenho cresce com o painel: na linha da grade, o vizinho mais alto não
  deixa vão embaixo do gráfico.

### Que gráfico para quê

| Para mostrar | Use |
|---|---|
| Comparação entre categorias | barras horizontais, ordenadas pelo valor |
| Evolução no tempo | linha (barras quando são poucos períodos) |
| Parte do todo | uma barra empilhada; rosca só com duas ou três fatias |
| Distância de uma meta | barra com o marcador da meta e a diferença em p.p. escrita |
| A divisão inteira contra a divisão da meta | as duas na mesma escala, cheio para hoje e contorno para a meta, com a diferença de cada parte escrita (`GoalBands`, `GoalRings`) |
| Distribuição | histograma |
| Relação entre duas medidas | dispersão (bolhas só quando o tamanho também informa) |
| Um número só | número grande com a comparação (`Delta`) |
| Valores exatos para consultar | tabela (`DataTable`) |

No Prumo, evite: legenda longe do dado; cinco séries com o mesmo peso e cinco
cores; eixo duplo; 3D.

### Mais de uma visão do mesmo dado

Ter outra forma de ver o mesmo dado (barras e rosca, barras e mapa de calor,
o fluxo do Sankey) não é problema: é escolha de quem lê. O que não pode é a
tela empilhar as duas abertas.

- A visão que abre é a **principal**: a que responde a pergunta do painel
  (barras ordenadas para comparar, linha para o tempo).
- As outras ficam a um clique, no **seletor de visão** do canto de ações do
  `Panel`: o `Segmented` (`components/Segmented.tsx`) com a escolha lembrada
  por `useViewChoice` (`lib/viewChoice.ts`, chave `<tela>.<painel>`). Um
  componente só, no mesmo lugar, em todo o produto. A ordem de uma matriz ou
  de um gráfico (por grupo ou pelo peso) também é visão: mesmo seletor, também
  lembrada. A ordem de uma tabela ou de uma lista não é visão: é ordenação
  (§ "Ordenar tabelas e listas").
- Quando trocar de visão esconderia algo de que a tela depende (o anel das
  Metas libera o Salvar), as duas ficam **à vista** no mesmo painel, uma
  embaixo da outra, em vez de uma esconder a outra.
- Cada visão segue as regras desta seção: título-conclusão, uma cor por
  coisa, rótulo direto. A rosca nomeia as fatias junto delas.
- Caso degenerado não é visão: uma rosca de uma fatia só (100% num setor)
  vira frase.

### Ordenar tabelas e listas

Toda tabela e toda lista de itens comparáveis com duas linhas ou mais ordena
por qualquer campo que está escrito na linha.

- **Cabeçalho**: o nome da coluna é o botão. Se o nome é um termo do
  glossário, a seta ao lado é o botão. Setas finas: `↕` ordena, `↑`
  crescente, `↓` decrescente. `▲ ▼` ficam para subiu e caiu.
- **Ciclo**: o primeiro clique usa a direção natural do tipo (número, maior
  primeiro; data passada, mais recente; data futura, mais próxima; texto, de A
  a Z; estado, o que pede atenção). Os outros cliques invertem. O clique nunca
  volta sozinho ao padrão.
- **Ordenar por**: sempre à vista, em toda largura, acima da tabela ou da
  lista e no fim da linha dos filtros. Tem um `<select>` com os campos e um
  botão com o sentido em palavras. Frase própria comprida leva também a versão
  curta (`shortPhrases`: "Mais longe" para "Mais longe do comum primeiro"), que
  é a do botão no celular; o nome lido continua inteiro. A ordem padrão tem
  nome: é a opção
  "Padrão: …" ou o campo marcado "(padrão)", e é por ela que se volta.
- **Comparação**: sem dado vai para o fim nos dois sentidos. Empate mantém a
  ordem padrão. Texto em pt-BR, sem acento nem caixa, com números em ordem
  natural. Moedas diferentes não se comparam.
- **Estrutura**: total, linha fixa e "Outros" não se movem. Grupo de
  categoria fica, e a ordem vale dentro dele. Grupo de tempo cede. Linha
  marcada se move com a ordem. Preço ao vivo e edição na linha não movem a
  linha.
- **Lembrar**: por tabela, neste aparelho (`prumo.sort.v1.<id>`). Na ordem
  padrão, nada fica gravado.
- **Lista paginada ou com teto**: o servidor ordena antes de cortar (`sort` +
  `direction`), e o subtítulo diz o recorte ("Os 30 maiores proventos").
  Trocar a ordem pede de novo, sem piscar para vazio. A lista paginada volta
  à primeira página a cada gesto da ordem (`onGesture` do `useSort`): a
  página 3 de outra ordem é outra lista.
- **Lista comprida que já está inteira no aparelho**: 30 linhas no começo (15 no
  celular) e, no pé, "Mostrar mais 30 · faltam 295" e "Mostrar todos"
  (`components/ShowMore.tsx`, `lib/useShowMore.ts`). A ordem e o filtro valem para
  a lista inteira, e o corte vem depois. Trocar filtro, ordem ou período volta ao
  começo. O foco vai para a primeira linha nova. O título e a legenda da tabela
  dizem o total, para o trecho não passar pela lista toda.
- **Nunca recomenda**: a ordem não numera linhas, não destaca a primeira e não
  diz "melhor".
- **Fora**: gráficos e legendas (a ordem é a mensagem), rankings ("as 5
  maiores": a ordem é a lista), grades de dois eixos, matrizes com unidade por
  linha, contas em sequência e formulários.

As peças (`lib/sort.ts`, `lib/useSort.ts`, `lib/sortStore.ts`,
`lib/useReorderGlide.ts`, `components/SortHeader.tsx`,
`components/SortBar.tsx`, as props `sortBy`/`sorting` do `DataTable` e, para
tabela própria, `components/SortTh.tsx` e `components/SortCaption.tsx`, que
desenham o mesmo cabeçalho e a mesma legenda da `DataTable`):

- **Movimento**: ao trocar a ordem por gesto, as linhas deslizam da posição
  antiga à nova (FLIP, só `transform`, 200 ms, `EASE_IN_OUT`). Sem deslize
  acima de 50 linhas, com movimento reduzido e quando a ordem muda sem gesto. A
  exceção são as altas e baixas do Início (`useLiveGlide`): ali a ordem **é** o
  dado ao vivo, e a linha que troca de lugar sem deslizar parece outra linha.
- **Servidor**: o controle mostra a ordem nova na hora, a lista anterior fica
  um tom abaixo (`aria-busy`) até a nova chegar, e nada é gravado antes disso.
  Lista que não é `DataTable` leva a classe `sort-list` e o `aria-busy`; o tom
  abaixo sai do `sort.css`, nunca de uma cópia na tela.
  Na falha, o controle volta à ordem mostrada e aparece "Não deu para ordenar
  agora." com "Tentar de novo", em texto atenuado (não é erro de quem lê).
- **Ordem estável**: `useStableOrder` guarda a ordem das chaves enquanto
  os números mudam. Só a linha que a tela marca como carregando
  (`isLoading`: "Para o prazo" no placar, "No dia" na Carteira) reordena
  quando o valor chega; o valor que a pessoa dá a quem não tinha (o teto, na
  linha) não move a linha.
- **Várias tabelas iguais** (as classes da Carteira, as seis janelas de cada
  objetivo de índice): uma ordem e um "Ordenar por" só, acima da primeira;
  o cabeçalho de qualquer uma muda a mesma ordem. Quando as tabelas têm
  colunas diferentes, o seletor junta os campos de todas (com o nome comum,
  "Alvo", quando cada uma tem o seu) e cada tabela lê a ordem pelos nomes das
  suas colunas (`withSpec`).
- **Coluna ativa**: só o cabeçalho e a seta mudam de tinta (texto atenuado →
  texto). O dourado nunca marca a coluna: dourado é a ação, não o estado da
  tabela. Empilhada no estreito, a coluna ativa só das telas largas aparece
  em cada linha, e o rótulo dela sobe um tom.
- **Toque**: com ponteiro grosso, o `<select>` e o botão de sentido têm 44 px.
  O cabeçalho que ordena ganha em cima o vão que falta para 44 px e a área de
  toque cresce só até ali, dentro dele: não cobre a borda do "Ordenar por" de
  cima, a primeira linha nem o termo da coluna vizinha (para o lado, só 4 px).
  A linha de cabeçalho fica mais alta no toque; é o preço de acertar o alvo.
- **Painel estreito** (contêiner até 560 px, inclusive a coluna de ~400 px do
  layout largo): "Ordenar por", o seletor esticado e o sentido numa linha só,
  com a frase curta ("↓ Maior"; o nome acessível tem a frase inteira). Quando
  o seletor ficaria abaixo de 9 rem, o sentido desce para baixo dele, alinhado
  com ele, e o rótulo fica na altura da primeira linha: o botão nunca desce
  sozinho embaixo do rótulo. Seletor cortado ("Rentabil…") seria pior que
  duas linhas.
- **Legenda**: a `<caption>` termina com a ordem em frase ("Ordenada por
  Preço, maior primeiro. Os cabeçalhos com botão ordenam."), e a região de
  status diz a ordem nova uma vez, só quando a pessoa troca.

### Recolher, cortar ou apagar conta como tirar

Quem usa o Prumo quer **densidade** nas telas de análise: várias visões da
saúde e do andamento da carteira. A altura da tela nunca é motivo para
esconder informação que ele usa.

- **Nada de análise recolhido por padrão.** Matriz, tabela, conta da
  projeção, altas e baixas do dia e composição ficam abertas. `Disclosure`
  só para o que é **ajuste em linha** ("De onde vem esse caixa", no Aportar) e
  para **detalhe por linha** (cada mês de "Como cada mês foi apurado", a linha
  de cada FII nas Referências de preço). Na varredura final (2026-12-01) são os
  únicos três que restam no app. Bloco de método que se lê uma vez também fica aberto, no fim da tela,
  com título: "De onde vêm os dados" (Análise), "O que o Prumo cobre"
  (Declaração anual), "Como funciona" (Proventos automáticos), os limites da B3
  (Importar). A lista de quem ficou fora ("N ativos sem resultados") e o que já
  passou no mês na Agenda também ficam à vista (varredura final da revisão de
  usabilidade, 2026-12-01).
- **Tabela inteira.** Nada de "mostrar os outros N": a tabela traz todas as
  linhas, na ordem que responde a pergunta, com as outras ordens no Ordenar por.
- **Cinza não tira o nome.** "Cinza por padrão" vale para a cor; o nome de
  quem está no gráfico fica à vista. Quando todos os nomes pesam demais, a
  leitura limpa (só os destaques) é a **outra** visão do seletor, não a única.
- Antes de recolher, cortar ou apagar qualquer coisa, pergunte: a pessoa usava
  isto? Se sim, ele fica; o trabalho é arrumar, não esconder.
- **Vale para função, não só para dado.** Função atrás de link discreto, dentro
  de um seletor de outra tela ou no fim de uma página que não é dela também
  conta como tirada: ela ganha nome na navegação (§ "Navegação", "Nada
  escondido"). "Clean" vem de cada coisa no lugar certo e de menos ruído
  (borda, caixa dentro de caixa, cor competindo, rótulo repetido), nunca de
  sumir com dado ou com função.
- **Densidade e explicação convivem.** A análise fica aberta e inteira; a
  leitura dela (§ "Como ler") vem em três linhas embaixo, e quem já sabe ler a
  desliga uma vez para todas as telas. Explicar não é motivo para recolher o
  dado, e densidade não é motivo para tirar a explicação.

### Acessibilidade do gráfico

- O desenho é `role="img"` com um resumo que começa pela conclusão; os números
  estão numa tabela (`sr-only`) ou na lista ao lado.
- Cor nunca sozinha: tracejado, listrado, forma ou texto dizem o mesmo.
- O balão do ponteiro e os rótulos da ponta são só para quem vê
  (`aria-hidden`): o que eles dizem está no resumo e na tabela.

### Antes de entregar um gráfico

1. O título é a conclusão, montado por uma função testada, sem conselho?
2. O subtítulo diz o que se mede, a unidade e o período?
3. O que mais chama a atenção é a série da mensagem (e só ela tem cor)?
4. Cada série tem o nome junto dela, sem precisar da legenda?
5. O eixo é redondo, as barras partem do zero e a série tem as mesmas casas?
6. Todo número tem a referência e o sentido escritos?
7. Com o olho fechado, nenhum R$ (inclusive no título e no resumo do leitor de
   tela) e nenhum sentido de valor em reais?
8. Claro, escuro, 1440 e 390 conferidos na demonstração?

## Explicações no lugar

O Prumo usa o vocabulário do mercado (P/VP, a.a., p.p., volatilidade), e quem
usa não é obrigado a conhecê-lo. Duas peças, com a mesma voz em todo o app:
o **termo** explica a palavra; o **como ler** explica a análise. Nenhuma das
duas dá conselho: dizem o que a medida é e o que o número quer dizer, nunca o
que fazer com o dinheiro.

### Glossário e `Term`

- **Uma fonte só**: `lib/glossaryTerms.ts`. Cada termo tem `what` (o que é) e
  `how` (como ler), **uma frase cada**, em linguagem comum, com um exemplo de
  número quando ajuda ("DY de 8% quer dizer R$ 8 pagos no ano para cada R$ 100
  do preço atual"). Sem "bom", "ruim", "barato", "caro", "compre", "evite"
  (um teste varre). Termo novo é uma entrada: o `Term`, a página, a busca de
  "Tudo" e os rótulos comuns saem da lista.
- **`Term`** (`components/Term.tsx`): a sigla ou o jargão com um **pontilhado
  discreto** embaixo, na tinta apagada; o texto não muda de cor nem de peso
  (quem não precisa lê como antes); no ponteiro e aberto, o pontilhado ganha o
  dourado do texto. A explicação abre **no ponteiro, no foco do teclado e no
  toque** (é o `Toggletip`), fecha com Esc ou tocando fora, e traz o termo, o
  nome por extenso, o que é e "Como ler:". O balão é a superfície que flutua
  (a do menu: borda fina e sombra), em `--text-sm` com entrelinha 1,5: o nome
  e a definição em `--text`, a leitura um tom abaixo. Entra crescendo do
  gatilho (0,98 → 1, 4 px, 140 ms) e sai em 90 ms por uma cópia muda, fora da
  árvore de acessibilidade: o balão de verdade esvazia na hora, como o leitor
  de tela espera. Fica sempre a 8 px da borda da janela (`placeBubble`) e vira
  para baixo quando não cabe em cima. O nome acessível do
  gatilho é o próprio texto (a coluna "P/VP" continua se chamando "P/VP"). Com
  `id`, o texto da tela pode ser outro (`<Term id="cotas">pelo método de
  cotas</Term>`); texto que não cita termo nenhum sai sem marca.
- **Onde marcar** (para não virar ruído nem uma fila de paradas de teclado):
  - **Uma vez por bloco, onde o termo é apresentado**: o rótulo do número, o
    cabeçalho da coluna, o subtítulo do painel ou a legenda. **Nunca em cada
    valor** ("+4,0 p.p." numa célula não é marcado; a coluna ou o subtítulo é).
  - Já sai marcado, sem a tela pedir: o rótulo de `StatStrip` (quando o número
    não tem ⓘ próprio) e o cabeçalho de `DataTable` (quando a coluna não tem
    `header` próprio), por `TermLabel`.
  - Número que já tem ⓘ explicando *a conta daquela tela* fica só com o ⓘ:
    dois gatilhos lado a lado é ruído. O ⓘ diz como aquele número foi
    calculado; o `Term` diz o que a palavra quer dizer.
  - Palavra comum demais ("nota", "classe", "caixa", "aporte", "proventos")
    está no glossário mas não é marcada sozinha num rótulo (`auto: false`); a
    tela a marca com `id` onde ela é apresentada pela primeira vez.
  - Sigla só casa com a caixa exata e como palavra inteira ("DY", nunca "dy" no
    meio de um texto nem "PM" em "PMT").
  - Frase corrida que cita siglas no meio (a linha de uma regra, um aviso) usa
    `TermText`: marca só a sigla, não a frase, e só na primeira vez em que o
    bloco a cita (o bloco cria o conjunto de termos já vistos). `Term` não vai
    dentro de `<label>` (botão dentro de rótulo não é HTML válido): o campo é
    nomeado por `aria-labelledby`, ou o termo vai no título ou no subtítulo.
- **Onde não usar sigla**: nome de navegação, título de tela e botão vão por
  extenso. Sigla é para rótulo curto e cabeçalho de coluna, sempre com `Term`.
- **Página Glossário** (`#/tudo/glossario`): todos os termos por grupo
  (unidades e taxas, índices, tipos de ativo, carteira e aporte, renda,
  desempenho, risco, fundamentos, impostos), com busca; `?termo=<id>` abre no
  termo (é o link dos resultados da busca de "Tudo"). No alto, "Onde as
  explicações aparecem", com um exemplo de cada peça.

### Como ler

Para análise (o Risco é o primeiro caso): `components/HowToRead.tsx`. Três
linhas curtas, sempre com os mesmos rótulos e na mesma ordem, embaixo do
gráfico ou do número, em fundo afundado e sem moldura. Calmo, porque aparece
em todo painel de análise: "O seu número" em `--text` (é conclusão) e, depois
de um respiro, "O que mede" e "Como ler" um tom abaixo (é explicação); os
rótulos na tinta apagada; a frase até 70 caracteres por linha. Ao ligar o
"Como ler", as duas linhas voltam com um fade:

| Linha | O que diz | Regra de escrita |
|---|---|---|
| **O seu número** | O que o número da pessoa significa, em linguagem comum e com a comparação. | Sai de função pura testada da tela (`<área>Story.ts`), como o título-conclusão. Começa pelo sujeito ("A carteira oscilou 8,4% ao ano, menos da metade do Ibovespa"). Com o olho fechado, R$ passa por `useMoney()`. |
| **O que mede** | O que a análise mede, em uma frase. | Sem sigla solta e sem fórmula (a fórmula fica no ⓘ). "O tamanho do sobe e desce do valor de um dia para o outro, levado para o ano." |
| **Como ler** | A escala: o que quer dizer mais, menos, perto de zero, acima de um. | Diz os dois lados e o limite da medida ("mede o tamanho da oscilação, não o sentido"). Faixa só quando é da própria medida (correlação de −1 a 1), nunca um juízo ("acima de 20% é arriscado"). |

- **Nunca conselho**: nada de "reduza", "diversifique mais", "está alto demais".
  Comparar com uma referência (o Ibovespa, o CDI, a própria meta) pode; dizer se
  isso é bom ou ruim, não.
- **À vista por padrão.** "Explicação é sob demanda" (layout.md § 2) continua
  valendo para texto que se lê uma vez; a leitura de uma análise não é esse
  texto: sem ela o número não se entende. Para quem já sabe ler, o botão
  **"Como ler"** (`HowToReadToggle`, nas ações do cabeçalho de cada tela de
  análise e na página Glossário; uma pílula neutra com uma chave desenhada que
  diz o estado pela posição da bolinha, não só pela cor) esconde "O que mede" e "Como ler" em **todas**
  as telas de uma vez, e a escolha é lembrada
  (`localStorage["prumo.how-to-read"]`). **"O seu número" fica sempre**: é
  conclusão, não explicação.
- **Não repete o título.** O título-conclusão do painel diz o fato com o
  número; "O seu número" diz o que ele significa para quem não conhece a
  medida. Se as duas frases ficarem iguais, o título já basta e a linha sai.
- **Um por painel de análise**, no fim do corpo. A explicação do método (a
  fórmula, de onde vem o dado, a ressalva) continua no ⓘ do painel.
- Ordem das perguntas ao montar uma tela de análise: o que a pessoa quer saber
  (o título), o que o número dela significa (O seu número), o que é isso (O que
  mede), como se lê (Como ler), de onde vem (ⓘ).
- **Exemplo em dinheiro, sempre sobre R$ 100.** "O seu número" traduz o
  percentual num valor que se imagina ("no pior momento, cada R$ 100,00 que a
  carteira valia no pico valia R$ 93,15"; "num pregão comum, cada R$ 100,00
  subiu ou caiu cerca de R$ 0,53"). Nunca sobre o patrimônio da pessoa. O valor
  passa por `useMoney()`: **com o olho fechado a frase sai em percentual**
  ("valia 6,85% menos que no pico"), sem R$ nenhum (a máscara no meio da frase
  não diria nada).
- **As linhas fixas ficam num arquivo da tela** (`features/risk/riskHowTo.ts`,
  `features/performance/performanceHowTo.ts`), sem R$ e sem termo marcado
  (somem com o botão "Como ler": o `Term` fica no rótulo, no cabeçalho da
  coluna ou no subtítulo, que não somem). Um teste varre as fixas e as
  montadas contra palavras de conselho e de juízo (`ADVICE`, em
  `test/riskPages.ts`): mandar fazer, "alto", "baixo", "demais", "bom",
  "ruim", "arriscado", "melhor". "Pior momento" (o fundo da queda) é a única
  exceção.
- **O ⓘ do painel deixa de se chamar "Como ler…"** onde há `HowToRead`: vira
  "Como se calcula…" (é o método; a leitura está à vista).

## Telas

Celular primeiro. No celular, barra de abas embaixo (as seis áreas principais,
com o nome); de 960 px para cima, um trilho à esquerda com as doze áreas —
estreito (84 px, ícone com o nome embaixo) até 1599 px e com o nome ao lado do
ícone a partir de 1600 px. As páginas de cada área ficam na subnavegação, no
alto do conteúdo. O conteúdo vai até 1680 px em toda tela. A
grade, a densidade, a tabela compacta e quando usar ⓘ, recolher ou folha
estão em [layout.md](layout.md).

### Navegação

A arquitetura de informação mora em `NAV_AREAS` (`frontend/src/app/routes.tsx`):
doze **áreas**, cada uma com as suas **páginas**. Área é o primeiro nível e
responde uma pergunta de quem usa; página é o segundo nível e tem nome e
endereço próprios. Página nova é **uma linha** nessa lista: o trilho, a barra
do celular, a subnavegação, o mapa e a busca de "Tudo", o título da aba, o
`aria-current` e o roteamento saem dela.

| Área (a pergunta) | Páginas | Endereço |
|---|---|---|
| **Início** — como está a carteira hoje? | Início (a abertura) | `#/inicio` (e `#/`) |
| **Aportar** — quanto aportar, e em quê? | Aportar | `#/aportar` |
| **Carteira** — o que eu tenho, e está na meta? | Posições · Composição · Aportes · Importar da B3 · Gerenciar carteiras | `#/carteira` · `#/carteira/composicao` · `#/carteira/aportes` · `#/carteira/importar-b3` · `#/carteira/gerenciar` |
| **Renda** — quanto a carteira paga? | Proventos · Histórico · Projeção | `#/renda` · `#/renda/historico` · `#/renda/projecao` |
| **Agenda** — o que vem para os meus ativos, e quando? | Eventos · Notícias | `#/agenda` · `#/agenda/noticias` |
| **Desempenho** — estou ganhando do CDI, e com que risco? | Rentabilidade · Risco · Risco: o que anda junto · Risco: de onde vem | `#/desempenho` · `#/desempenho/risco` · `…/risco-anda-junto` · `…/risco-de-onde-vem` |
| **Análise** — a carteira está dentro das minhas regras? | Pontos a ver · Referências de preço · Resultados trimestrais | `#/analise` · `#/analise/referencias` · `#/analise/resultados` |
| **Mercado** — o que existe na B3, e o que se mexeu? | Rastreador · Movimentos: euforia e pânico · Seguidos · Comparar ativos · Página do ativo | `#/mercado/rastreador` · `…/movimentos` · `…/seguidos` · `…/comparar?ativos=` · `…/ativo/<SÍMBOLO>` |
| **Planejar** — para onde a carteira vai? | Objetivos · Estratégias · Cesta · Juros compostos · Reserva de emergência · Renda com proventos · Número mágico | `#/planejar/objetivos` · `…/estrategias` · `…/cesta` · `…/juros-compostos` · `…/reserva-de-emergencia` · `…/renda-com-proventos` · `…/numero-magico` |
| **Impostos** — quanto devo de imposto, e o que declaro? | Imposto do mês · Declaração anual | `#/impostos` · `#/impostos/declaracao` |
| **Ajustes** — como o Prumo trabalha para mim? | Metas por classe · Critérios · Regras da análise · Selo Prumo · Alertas · Assistentes de IA · Proventos automáticos | `#/ajustes/metas` · `…/criterios` · `…/analise` · `…/selo` · `…/alertas` · `…/assistentes` · `…/proventos-automaticos` |
| **Tudo** — o que o Prumo faz, e o que cada termo quer dizer? | Todas as funções · Glossário | `#/tudo` · `#/tudo/glossario` |

#### Nada escondido

Funcionalidade que a pessoa não acha é só custo. As regras:

1. **Toda funcionalidade tem nome visível na navegação**, e o nome é o que a
   pessoa procura ("Reserva de emergência", "Risco", "Rastreador"), nunca uma
   sigla solta nem o nome interno.
2. **Até dois cliques de qualquer tela**: a área (primeiro nível, sempre à
   vista) e a página (segundo nível, à vista dentro da área). No celular, o que
   não cabe na barra de baixo está a dois toques por "Tudo".
3. **Link de cabeçalho não é navegação.** Página irmã não mora num link solto
   nas ações do `PageHeader` ("Risco →", "Rastreador", "Voltar à análise"): mora
   na subnavegação. No cabeçalho só fica o atalho de contexto que leva um dado
   junto ("Comparar" já com o ativo, "Ajustar as regras" a partir da Análise).
4. **Ajustes é só ajuste**: o que a pessoa configura uma vez e raramente revê
   (metas, critérios, regras, alertas, proventos automáticos). O que ela *usa*
   (objetivos, calculadoras, impostos, importar, gerenciar carteiras) tem lugar
   pela pergunta que responde.
5. **Uma opção dentro de uma tela não esconde uma função.** Função com
   resultado próprio (cada calculadora) é página, não opção de um seletor
   dentro de outra tela. O seletor (`Segmented`) continua sendo para *visões do
   mesmo dado* (§ "Mais de uma visão do mesmo dado").
6. **O que mora dentro de uma folha também tem nome**: as seções da folha do
   ativo e os botões de toda tela estão no mapa de "Tudo" (`INNER_FEATURES`, em
   `features/guide/featureMap.ts`), com o caminho para chegar. Função nova dentro
   de folha é uma linha lá.
7. **Dividir vale, recolher não.** Tela longa pode virar duas páginas com nome
   na subnavegação; sanfona fechada, link discreto e aba sem nome não valem
   (§ "Recolher, cortar ou apagar conta como tirar").

A conferência é por teste (`app/navigation.test.tsx`): cada área lista todas as
suas páginas pelo nome, com o endereço de cada uma; nenhum nome é sigla solta;
e o mapa de "Tudo" traz todas as páginas de `NAV_AREAS`.

#### Os dois níveis

- **Primeiro nível, as áreas** (`NavBar`). De 960 px para cima, o trilho à
  esquerda traz as doze, com o ícone e o nome (embaixo do ícone até 1599 px, ao
  lado a partir de 1600 px). "Tudo" fica por último, com um respiro: não é uma
  área como as outras, é o mapa delas. No trilho estreito cada item tem 48 px de
  altura; em janela de até 950 px, 44 px; em janela baixa (até 885 px: notebook de
  768 px, iPad pequeno deitado), 40 px, com a moldura e os vãos menores. Assim as
  doze continuam à vista de 768 px de altura para cima, com o seletor de carteira
  em cima e o olho e o tema embaixo; abaixo disso a lista rola por dentro. O trilho
  largo encolhe do mesmo jeito (40 px até 985 px de altura; até 885 px o olho e o
  tema ficam lado a lado, sem o e-mail e a versão). No **celular**, a barra de
  baixo traz seis (`primary`): Início, Aportar, Carteira, Renda, Agenda e
  Tudo, **todas com o nome à vista** (antes, só a aba aberta mostrava o nome);
  cabem inteiras de 320 px para cima, com 44 px ou mais cada uma (em 390 px cedem
  o recheio e o vão; a letra só cede até 340 px). **Desempenho** saiu da barra em
  2026-12-28: é consulta de período, o número principal dele está no Início e o
  rótulo leva até lá. Numa área que não está na barra, "Tudo" leva o
  realce (foi por ela que se chegou) e a subnavegação diz o nome da área.
- **A Agenda é área própria**, a um clique, no endereço de sempre (`#/agenda`),
  e está na barra do celular: é consulta do dia a dia ("o que cai esta
  semana?"), e a dois toques ela custaria mais do que as outras seis que ficam
  em "Tudo" (Desempenho, Análise, Mercado, Planejar, Impostos, Ajustes), todas de uso
  ocasional.
- **Segundo nível, as páginas** (`SubNav`): uma linha de abas de texto no alto
  do conteúdo, no mesmo lugar em todo o app, com a página de agora marcada
  (`aria-current="page"` e o traço dourado, que desliza de uma aba à outra e,
  ao trocar de área, nasce no lugar). Estreita, a linha **quebra** em vez
  de rolar de lado (no celular, as cinco páginas de Planejar ocupam três
  linhas): aba fora da tela é nome escondido. Área de uma página só (Início,
  Aportar) não tem a linha. As abas são texto com traço, não pílula
  cheia: a placa é do trilho e o dourado cheio, do botão principal da tela.
- **Uma marca por nível.** A área de agora é uma **placa neutra** um passo
  acima (`--surface-raised`, a mesma do escolhido do `Segmented`) com o **fio
  de prumo** dourado na borda (de pé, à esquerda, no trilho; deitado, no alto,
  na barra do celular); a página de agora é o traço dourado sob o nome. Nada
  de bloco dourado cheio na navegação: ele era o elemento mais forte de toda
  tela e disputava com o botão principal. Ponteiro: fundo `--surface-hover` e
  tinta `--text` (só onde há ponteiro); na aba, um traço neutro de prévia.
  Pressionado: o item encolhe a 0,96 em 90 ms. Foco: o anel do produto **por
  dentro** do item e da aba (a lista do trilho rola por dentro e cortava o
  anel afastado).
- **O seletor de carteira** no trilho tem contorno (as áreas não têm) e uma
  linha fina o separa da lista: é um controle, não uma área, e não pode
  parecer a placa da área de agora. O nome vai inteiro em até duas linhas
  ("Aposenta-doria"), em vez de "Aposenta…".
- **No celular**, a marca, o seletor, o olho e o tema flutuam no alto; o fundo
  da página esmaece embaixo deles (80 px), para o texto que rola não passar
  por trás dos botões. A barra de baixo sobe ao aparecer; o nome das áreas no
  trilho entra de novo quando ele troca de estreito para largo.
- **A primeira página** de uma área de mesmo sentido mora no endereço da área
  (`rootFirst`: `#/carteira` é Posições); nas outras, `#/<área>` abre a primeira
  (`#/ajustes` abre Metas por classe).
- **O título da aba do navegador** diz a página e a área ("Risco · Desempenho ·
  Prumo"; "Aportar · Prumo" quando são a mesma coisa).
- **A abertura é o Início** (2026-12-28; antes, Aportar). O app é aberto muito
  mais vezes do que se aporta, e a pessoa pediu para ver o resumo ao chegar.
  Aportar é a segunda área e fica a um toque em toda tela. `#/`, o logo e o
  endereço que não existe abrem o Início. O que o app faz está a um clique, em
  "Tudo".

#### Tudo: o mapa e a busca

`#/tudo` (`features/guide/AllFeaturesScreen.tsx`) lista **tudo o que o Prumo
faz**: cada área com a pergunta que responde, cada página com uma linha dizendo
o que faz (a `description` de `NAV_AREAS`), mais o que mora dentro da folha de
cada ativo e os botões de toda tela. Sem caixa em volta de cada grupo: título,
pergunta e lista.

- **Busca** no alto: acha por nome, por sinônimo (`keywords`: "filtro" acha o
  Rastreador, "declaração" acha o Imposto de renda) e por termo do glossário,
  sem acento e sem caixa. As funções vêm antes dos termos; cada resultado diz
  onde fica. Enter abre o primeiro; Esc limpa.
- **Atalho**: `/` (fora de um campo) ou Ctrl/⌘ + K, de qualquer tela, abrem
  "Tudo" com o foco na busca (`app/useSearchShortcut.ts`). Quem chega tocando em
  "Tudo" não ganha o foco: no celular o teclado não sobe à toa.
- **Frase de quem não sabe o nome**: "declarar o IR", "calcular minha reserva",
  "trocar de tema" acham a função. As palavras de ligação (de, o, minha, como…)
  não contam e cada palavra vale pela raiz ("declarar" acha "declaração"); todas
  têm de aparecer no nome, nos sinônimos ou na descrição, e vem primeiro a
  função com mais delas no nome (`searchStems`, `featureMap.ts`). Vem depois das
  buscas por nome, sinônimo e descrição.
- O grupo "Em toda tela" (o mais longo) ocupa duas colunas do mapa, em duas
  listas, quando a página tem duas colunas ou mais.
- Sem resultado, a tela diz o que tentar e oferece limpar a busca.

#### Endereços antigos

Todo endereço que já existiu continua abrindo: `LEGACY_PATHS`
(`lib/route.ts`) leva o começo do endereço antigo ao novo, o resto do caminho e
a consulta seguem junto, e o endereço é trocado sem entrada nova no histórico.

| Antes | Agora |
|---|---|
| `#/renda/agenda` (durou só a revisão: a Agenda chegou a morar na Renda) | `#/agenda` |
| `#/analise/comparar?ativos=…` | `#/mercado/comparar?ativos=…` |
| `#/analise/rastreador` | `#/mercado/rastreador` |
| `#/analise/seguidos` | `#/mercado/seguidos` |
| `#/analise/ativo/<SÍMBOLO>` | `#/mercado/ativo/<SÍMBOLO>` |
| `#/ajustes/objetivos` (e as calculadoras dentro dela) | `#/planejar/objetivos` (cada calculadora com a sua página) |
| `#/ajustes/impostos` | `#/impostos` |
| `#/ajustes/importar-b3` | `#/carteira/importar-b3` |
| `#/ajustes/carteiras` | `#/carteira/gerenciar` |
| `#/metas`, `#/criterios` | `#/ajustes/metas`, `#/ajustes/criterios` |
| `#/ajustes/saude` | `#/ajustes/analise` |

Não mudaram: `#/aportar`, `#/carteira`, `#/renda`, `#/agenda`, `#/desempenho`,
`#/desempenho/risco`, `#/analise`, `#/analise/resultados` e as outras páginas
de Ajustes. As referências de preço ganharam página (`#/analise/referencias`)
sem endereço antigo a redirecionar: antes eram o fim de `#/analise`.
de Ajustes. O Risco virou três páginas, e a primeira ficou no endereço de
sempre (`#/desempenho/risco`); as outras duas são endereços novos.

- No canto (junto do tema; na barra do desktop) ficam o **olho** e o tema.
  O nome de cada um está **à vista** onde só há o ícone (trilho estreito e
  celular): `NameTip` (`components/NameTip.tsx`), no lugar do `title`, que não
  existe no toque. Abre ao passar o ponteiro, ao chegar com o teclado (só foco
  de teclado) e, no toque, por 2,2 s depois de tocar, já com o estado novo
  ("Valores ocultos · mostrar", "Tema claro · trocar"); Esc fecha. O balão é
  `aria-hidden` (o botão já tem o nome dele) e não existe de 1600 px para cima,
  onde o nome está escrito ao lado do ícone. Fora da navegação (a seta da linha
  do ativo), `place="above"`: abre em cima, alinhado à direita, em toda largura.

### 0. Início (abertura)

`#/inicio` (`features/home/`). **A pergunta é "Como está a carteira hoje?"**, e a
resposta é a frase embaixo dela: "Hoje a carteira sobe R$ 496,60 (+1,51%). Maior
alta: FORT3, +3,10%. Maior baixa: GAMA11, −1,94%." É uma tela de leitura: cada
bloco é menor que a tela do assunto e leva até ela. Em "Todas", "Como estão as
carteiras hoje?" e "a soma das 2 carteiras".

1. **Resumo**: patrimônio, resultado do dia, rentabilidade no mês e lucro total, os
   mesmos cartões da Carteira. O rótulo é o link para a tela que explica o número
   (Carteira, Desempenho, Carteira › Composição no bloco de lucro e prejuízo). O
   cartão inteiro não é link: há um ⓘ e um botão dentro. O dia não leva a lugar
   nenhum porque está todo nesta tela.
2. **Altas e baixas**, em três blocos sempre abertos: "Na sua carteira" (até cinco
   de cada lado), "Dos que você segue" (três, sem os que a pessoa já tem) e "Na
   bolsa" (três).
3. **Metas por classe** e **Objetivos**, lado a lado e em painéis separados: os dois
   são percentual, e lidos juntos parecem a mesma coisa. A meta é a fatia de hoje
   contra a que a pessoa quer, com o fio dourado (`ShareBar`, na mesma régua para
   todas as classes); o objetivo é o caminho andado, numa barra neutra que enche até
   a borda. O percentual é o do placar de Planejar (`scoreProgress`), e na renda ele
   conta só o recebido. O nome leva à faixa do objetivo (`?objetivo=<id>`), e "Ver as
   conquistas", ao fim da mesma tela (`?secao=conquistas`).
4. **Notícias**: as três listas, com uma matéria em destaque e três compactas em cada
   (o cartão, a capa e qual vira o destaque estão em [agenda.md](agenda.md) § 8). Nenhuma se repete: a que
   saiu numa lista não volta na seguinte, reconhecida pelo endereço ou por título e
   veículo. Uma lista espera as anteriores, para a matéria não aparecer e sumir. Com
   as três lado a lado (conteúdo a partir de 1000 px), "Mercado em geral" leva duas
   compactas a mais: as matérias dela não citam papel, e sem a linha das etiquetas a
   coluna acabava uns 200 px antes das outras. Empilhada, ou ao lado de duas listas
   curtas, ela tem o tamanho de sempre.

**De quando são os números.** O dia sai das **cotações**, e não do relógio
(`shownDay`, em `lib/panel.ts`): é o mais novo entre os preços dos papéis da B3 que a
pessoa **tem** (com cotas), no fuso de Brasília. O papel da lista, ainda não comprado, só
decide se ela não tem cota de nada. O pregão abre às 10h e o primeiro preço chega uns 15 minutos
depois; até lá todos são do último pregão, e a tela diz a data dele. Do relógio do
servidor (`session_state`) saem só três coisas: se esse dia é hoje, se o pregão está
aberto e se é feriado (`dayMoment`, em `features/portfolio/dayMoment.ts`; a Carteira
usa a mesma regra).

| O preço mais novo da B3 | O relógio | A frase | A segunda linha dos blocos |
|---|---|---|---|
| de hoje | aberto | "Hoje a carteira sobe…" | "Hoje, ao vivo" |
| de hoje | fechado | "Hoje a carteira subiu…" | "Hoje, no fechamento" |
| de sexta | segunda às 10h05, sábado, antes da abertura | "No pregão de sexta, 18/12, a carteira subiu…" | "Pregão de sexta, 18/12" |
| de quarta | feriado | a mesma, com a data | "Bolsa fechada hoje, feriado. Pregão de quarta, 23/12" |
| de sexta | fora do ar | a mesma, com o ano na data | "Pregão de sexta, 18/12/2026" |

**Embaixo de uma data, só o que é daquela data.** Quem tem preço de outro dia sai das
listas e de "Maior alta" e "Maior baixa", e aparece embaixo delas com o nome, a variação e o
dia. A soma continua com todos, e a tela diz que continua. Todo ativo com cotas e cotação
está em uma linha só desta tabela (`Timing`, em `lib/panel.ts`):

| O preço do ativo | Listas | Soma | Onde a tela diz |
|---|---|---|---|
| é do dia mostrado | entra | entra | a data do bloco |
| é de depois (cripto, papel dos EUA, título num dia sem B3) | fora | entra | a frase, o cartão e a linha embaixo das listas |
| é de antes e sai sempre atrasado (Tesouro) | fora | entra | a linha embaixo das listas |
| é de antes, sem negócio no dia | fora | entra como parado | "Sem preço de sexta, 18/12: HOLD4." |
| existe, sem fechamento anterior para comparar | fora | só o que se comprou ou vendeu no dia | "Sem fechamento anterior: NOVA3." |

- **Cripto e papéis dos EUA não decidem o dia**: a cripto negocia no sábado, e o papel
  dos EUA, no feriado daqui. Quando o preço deles já é de depois do pregão, a frase diz
  junto do número: "No pregão de sexta, 18/12, a carteira subiu R$ 976,86 (+1,30%),
  **contando a cripto de hoje**." Fala do tipo, não dos nomes, para ter sempre o mesmo
  tamanho ("a cripto e os papéis dos EUA de hoje"). O cartão "Resultado do dia" diz o
  mesmo com a data, porque também vive na Carteira, onde não há frase: "desde o fechamento
  de 17/12, contando a cripto de 19/12". Vale toda noite depois da meia-noite, toda manhã
  até o primeiro preço da B3 e todo feriado. Nunca "o que a cripto andou depois do pregão":
  ela se mede contra a véspera, e no domingo a conta tem só o domingo.
- **A linha embaixo das listas** (`dayNotes`), uma por dia, do mais novo para o mais
  antigo: "Também no resultado do dia, com o preço de hoje: BTC, −1,94%." Leva as casas das
  listas da tela, sem cor e sem seta, e não muda com o filtro de classe. Acima de cinco no
  mesmo dia, ficam os cinco que mais andaram "e mais 3, na lista da Carteira". Na Carteira
  ela fica no mesmo lugar.
- **O fechamento que o cartão escreve** é o dos papéis da B3 com preço do dia: na segunda
  depois do Natal, "desde o fechamento de 23/12", e não 27/12, o domingo contra o qual a
  cripto se mede. Sem papel da B3, é o de quem tem preço do dia.
- **Carteira sem nenhum papel da B3 com cotação** (só cripto, por exemplo): vale a
  cotação mais nova que ela tiver, e a tela fala de cotação, nunca de pregão: "Hoje a
  carteira subiu…" com "Hoje, na última cotação", ou "Na cotação de sexta, 18/12, a
  carteira subiu…" com "Cotação de sexta, 18/12". É a única data verdadeira que
  existe ali. O verbo fica no passado porque não há pregão aberto a que se referir, e o
  feriado da B3 não é citado.
- **Papel sem negócio no dia mostrado** sai das listas e aparece pelo nome, na carteira e
  nos seguidos, com o pregão aberto ou fechado: "Sem preço de hoje: KNRI11.", "Sem
  preço de sexta, 18/12: HOLD4." A variação que o preço dele guarda é a de outro dia. Na
  soma ele conta como parado: nenhum real, e a posição na base do percentual, porque a
  carteira é ele também. Vale também para o papel dos EUA antes da abertura de lá.
- **Não saber não é "nenhum".** "Nenhum ativo em alta." só se escreve quando há variação
  medida e ninguém subiu. Sem a variação de nenhum papel do bloco, uma frase toma o lugar
  das duas colunas ("Ainda não há variação do dia para estes papéis.", `hasChange`); com a
  de alguns, as colunas ficam e os outros aparecem pelo nome, nas palavras de Mercado ›
  Seguidos ("Sem fechamento anterior: NOVA3."). Vale para os três blocos do Início e para
  as altas e baixas da Carteira.
- **Título do Tesouro** (Tesouro Direto e Treasury): o preço sai um dia depois, sempre. A
  variação dele entra na soma uma vez só, no dia em que chega, e a linha embaixo das listas
  diz de que dia ela é ("com o preço de terça, 22/12"). Tirá-lo como parado faria o
  rendimento dele não aparecer em dia nenhum. A frase e o cartão **não** o citam: o preço
  chega hoje e muda o patrimônio hoje, e um aviso igual todo dia útil deixaria de ser lido.
  O título de preço tão velho que o servidor não o mede mais conta como parado.
- **Os seguidos têm o dia dos preços deles** (`followsDay`), e não o da carteira: às
  10h16 a carteira pode ter um preço de hoje e eles, nenhum. Mercado › Seguidos usa a mesma
  regra (§ 5.3).
- **O fechamento anterior acompanha a cotação.** O servidor o mede contra o dia do preço
  de cada ativo; por isso `useDayReferences` pede de novo quando esse dia muda. A aba
  aberta desde sexta, na segunda, mede contra sexta, e não contra quinta.

A frase, o cartão "Resultado do dia", o bloco "Na sua carteira" e a Carteira leem a mesma
conta (`usePortfolioDay`): dizem o mesmo número e falam do mesmo dia.

A bolsa leva sempre a data ("Fechamento de terça, 22/12"), porque a B3 publica o dia
inteiro só à noite, e a regra de quem entra fica escrita no bloco ("Só papéis que
costumam negociar R$ 1 milhão ou mais por dia.").

**Estados.** Cada parte carrega e falha sozinha: o esqueleto tem a altura do que
vem, e o erro fica no lugar dele, com "Tentar de novo". As cotações chegam antes do
fechamento anterior e já dizem quem vai ter linha própria (`expectedMovers`): o lugar da
frase maior e das linhas embaixo das listas fica guardado. O número do resumo que falta é
"—" com o motivo, e não some.

Um dado num formato que a tela não sabe desenhar também derruba só a parte dele: cada bloco,
cada número do resumo, a frase do alto e cada lista de notícias tem a própria barreira
(`HomePart`, `HomeNumber`, sobre `components/ErrorBoundary.tsx`). Ficam o nome, o lugar e o
mesmo "Não consegui carregar… agora.", e "Tentar de novo" busca o dado outra vez antes de
desenhar. Para isso cada parte busca o que mostra, em vez de receber da tela.

Fora do Início, a rede é da tela inteira (`app/ScreenBoundary.tsx`, no `Shell`): a que cai
não leva a navegação. No lugar do conteúdo ficam o nome dela, "Não consegui carregar
“Seguidos” agora.", "Tentar de novo" (que também busca o dado antes de desenhar) e "Ir para
o Início"; o Início, se ele mesmo cair, fica sem esse link. Qualquer mudança no endereço
limpa o erro: outra tela, o Voltar, ou a mesma com outro recorte.

Sem nenhum ativo, o convite de primeiro uso (o mesmo de
Aportar, `features/onboarding/FirstUse.tsx`) toma o lugar do resumo, e a bolsa e as
notícias continuam. Sem seguidos, sem metas e sem objetivos, a frase diz o que falta e
traz o link. Com o olho fechado saem os reais e ficam os percentuais.

**Altura.** A 1440 × 900 a primeira dobra tem a frase, os quatro números e os três
blocos de altas e baixas. As colunas seguem a largura do conteúdo: três blocos lado a
lado a partir de 1180 px, dois até 640, um no celular (com o índice "Nesta página").
Onde o código e a variação não cabem lado a lado, a variação desce para a linha de
baixo, e a linha do ativo passa de 44 para 50 px, para o número ficar mais perto do
código dele que do seguinte.

**Movimento.** Os números contam, as barras crescem uma vez e os blocos entram em
cascata. Quando o preço ao vivo muda a ordem das altas e baixas, as linhas deslizam
para o lugar novo (`useLiveGlide`), e a ordem **espera** enquanto o ponteiro ou o foco
está na lista: um link não foge do dedo, e os números continuam andando
(`useSteadyRanking`). Com menos movimento, tudo nasce no estado final.

Na demonstração, `?inicio=` no fim do endereço liga os estados (`demo/demoHome.ts`,
vários com vírgula: `sem-metas`, `sem-seguidos`, `sem-objetivos`, `carteira-vazia`,
`buscando-noticias`, `devagar`, `precos-andando`, `erro-bolsa` e os outros de
`HOME_STATES`), e `?movimento=`, o momento do pregão. As cotações acompanham o momento;
`cotacoes-de-antes` é o pregão aberto sem preço novo, `papel-parado`, um ativo sem
negócio no dia, `sem-variacao`, nenhum papel com fechamento anterior, `bloco-caido`, os
seguidos com uma hora que a tela não lê, e `so-cripto`, a carteira sem papel da B3.

### 1. Aportar

1. Pergunta grande: **"Quanto você vai aportar?"**
2. Campo de valor enorme, em reais, com máscara (digitar `600000` mostra
   `R$ 6.000,00`), foco automático.
   - **Caixa**, logo abaixo do campo, quando há saldo: "+ R$ 812 em caixa —
     **Incluir**". Incluir soma o saldo ao valor digitado; "Tirar" desfaz; digitar
     um valor menor que o caixa incluído desfaz a inclusão (o caixa nunca passa
     do aporte). Na mesma linha do caixa, o botão "De onde vem" (nome
     acessível "De onde vem esse caixa", `aria-expanded`) abre embaixo quanto vem de
     proventos recebidos e de vendas, quanto os aportes já usaram e os movimentos
     mais novos, cada um com o sinal escrito. Um ⓘ na linha do caixa ("Como o
     caixa entra no aporte") diz desde que dia a conta vale e lembra que, para
     aportar dinheiro de fora, basta digitar o valor total: só o que se incluiu
     do caixa sai dele. Ao registrar, a folha avisa "R$ X deste aporte saem do
     caixa" e o saldo baixa. Com o aporte parcial (só parte do plano
     registrada) o caixa é gasto primeiro e nunca passa do registrado: `cash_used`
     = o menor entre o caixa incluído e a soma dos marcados.
   - Com o valor zerado, uma frase sob o campo diz por que "Calcular" está
     desligado ("Digite quanto vai aportar para ver o que comprar"; é a
     descrição acessível do botão) e sai assim que há valor.
3. Chips rápidos: R$ 500 · R$ 1.000 · R$ 2.000 · R$ 5.000 · último aporte (o
   aporte mais recente do livro, o mesmo de Carteira › Aportes:
   `GET /contributions/days?period=all&kinds=buy&page_size=1`).
4. Botão **Calcular** (Enter também calcula). Com o plano na tela, ele vira
   **Recalcular**, secundário (contorno, sem dourado): a ação principal passa a
   ser registrar o que foi comprado, e a tela tem um único botão dourado cheio
   ("Registrar N comprados"). Mudar o valor descarta o plano, e o "Calcular"
   volta a ser o primário.
5. A **linha de cima** (docs/layout.md, 7.1): no desktop (a partir de 1000 px
   de conteúdo) o campo fica na coluna da esquerda, compacto (prumo e pergunta
   na mesma linha), e ao lado dele **a carteira por classe** (`BalancePanel`, um ⓘ
   explica o traço da meta). A visão principal são as **barras com a meta e a
   distância escrita** ("70,8% · meta 35,0% · 35,8 p.p. acima"), da classe mais
   longe da meta para a mais perto; a **rosca** é a outra visão do mesmo dado,
   no seletor do cabeçalho (`Segmented` + `useViewChoice`, chave
   `aportar.classes`, a escolha fica lembrada). **Antes do cálculo** o painel
   mostra a carteira **de hoje**, com o título "Renda Fixa está 34,8 p.p. acima
   da meta" (a mesma regra da Carteira): o campo já nasce no lugar e no
   tamanho em que vai ficar e a pessoa vê o ponto de partida enquanto decide
   quanto aportar. **Com o plano**, o título diz o que o aporte faz: "O aporte
   aproxima 4 classes da meta; Renda Fixa segue 32,4 p.p. acima" (as classes
   cuja distância até a meta diminui e a que segue mais longe depois;
   "Este aporte não aproxima nenhuma classe da meta" ou "Com este aporte,
   todas as classes ficam na meta" nos extremos). Cada barra mostra
   "23,3% → 24,4%" (o depois em dourado só onde entra dinheiro; a fatia de
   quem não recebe também muda, porque o total cresce), o pedaço dourado do
   aporte e a distância **depois** do aporte. Na rosca, a alternância
   **Antes/Depois** (nasce no antes e escorrega para o depois; se a pessoa
   tocar numa das duas antes disso, a escolha dela fica) e o título
   "Renda Fixa é 67,4% da carteira depois do aporte".
   Sem carteira para mostrar, o campo fica sozinho e centrado. Em uma coluna só
   (celular, iPad em pé) a ordem é a mesma do desktop e a do DOM, sem `order`
   no CSS: campo, carteira, "Compre N ativos", Avisos e Objetivos.
6. Resultado, sem trocar de tela. A região "Resultado do aporte" reúne o que
   segue, abaixo do campo e da carteira:
   - Painel **"Compre 5 ativos"**, na largura inteira, com "com **R$ 5.999,97**
     · troco de …", a frase da renda com o selo "estimativa" e, no canto, o
     botão **"Registrar N comprados"** (no celular e no iPad em pé ele flutua
     no rodapé; desligado enquanto nada está marcado).
   - **Cartões** numa linha, até onde couberem (mínimo de 200 px), quebrando
     para a seguinte; dois por linha no celular: classe, ticker em destaque,
     nome, valor, "**12 cotas** × R$ 53,81" e a renda do cartão. A linha do
     nome existe em todo cartão (vazia no título do Tesouro), então o valor e
     as cotas caem na mesma altura lado a lado; as referências "Sem teto" e o
     "Comprei" vão para o rodapé do cartão.
   - Abaixo, dois painéis lado a lado: **Avisos (N)** e **Seus objetivos**. O
     subtítulo dos avisos diz do que eles falam ("teto, nota, limite, cotação ou
     classe sem ativo") e é onde "teto" e "nota" ganham o `Term`, uma vez para o
     painel; os avisos continuam frases inteiras, sem marca no meio.
   - Avisos em linguagem simples (no painel largo, a ação fica à direita da
     frase, na mesma linha; no estreito, embaixo dela) ("Ações Internacionais está abaixo da meta,
     mas você não tem nenhum ativo lá — R$ 37.800 ficaram sem destino"), cada
     um com a ação que resolve. "XPTO3 está a R$ 32,50, acima do seu teto de
     R$ 30,00" (ou "acima do seu teto pelo Graham de R$ 30,00") abre a folha do
     ativo, onde o teto está; "XPTO3 fica fora deste aporte: o teto pelo Graham
     está sem valor hoje (prejuízo: lucro por ação zero ou negativo). Troque o
     teto ou escolha Sem teto." também; "XPTO3 chegou no seu
     limite de 15% da carteira" (e a classe bloqueada pelo limite) leva ao
     controle do limite.
   - Ativo **sem teto** de preço, com referência (Bazin e Graham nas ações, VP e
     Rendimento nos FIIs): o cartão leva, abaixo
     da renda e separado por um filete, um bloco curto (`role="note"`): o rótulo
     "Sem teto" com um ⓘ e um chip por método, "✓ Bazin R$ 18,69" ou
     "✗ Graham R$ 77,77". ✓ = o preço de hoje está até o do método (igual, no
     centavo, conta, como no teto): o método **aprova** a compra a esse preço;
     ✗ = acima, **não aprova**. O veredito está no ícone e no nome acessível do
     chip ("Bazin R$ 18,69: não aprova"); a cor (verde/vermelho) só reforça. A
     explicação fica num **toggletip** (`components/Toggletip.tsx`): abre no
     toque (iPad), no foco e ao passar o mouse, fecha com Esc ou tocando fora, e
     entra numa região `role="status"`; o balão abre acima do bloco, porque o
     cartão corta o que passa da borda. O ⓘ diz que o teto é opcional, que são
     referências públicas e que a decisão de aportar é da pessoa. Só informa:
     não bloqueia, não preenche o teto e não tem botão de ação. Com o olho
     fechado, os R$ saem mascarados (chip, nome acessível e explicação) e o
     veredito continua. Ativo com teto, ou sem nenhuma referência com valor, não
     tem o bloco.
   - **"Comprei", por ativo.** A pessoa pode não comprar um ativo, ou comprar
     outra quantidade, então a compra é marcada cartão a cartão:
     - Cada cartão tem o botão **"Comprei"** (nome acessível "Comprei NVDA").
       Ele abre uma folha pequena "Comprei NVDA" com a **quantidade** e o
       **preço pago**, preenchidos com os do plano e editáveis, e o total. A
       unidade é a do ativo (`QuantityInput`/`MoneyInput`): inteiro em
       ação/FII/ETF, fração em cripto e título do Tesouro, valor aplicado em
       renda fixa por valor. Uma folha, e não um balão, porque o campo numérico
       sobe o teclado no celular e a folha prende o foco e fecha com Esc; o
       cartão corta o que passa da borda, e um balão não cabe nele.
     - Marcado, o cartão diz em texto **"✓ Comprado: 7 cotas × R$ 54,36"**
       (borda verde) e, quando a quantidade ou o preço diferem do plano, **"Plano:
       8 cotas × R$ 53,81"** (borda dourada); trocam o botão por **Editar** e
       **Desfazer** (com o ativo no nome acessível). O estado nunca é só cor.
       O foco vai para o botão que nasceu no lugar do usado.
     - Atalho **"Comprei todos como sugerido"** (marca todos com o plano); com
       algum marcado vira "Marcar os demais como sugerido" e só completa os que
       faltam, sem desfazer o que a pessoa ajustou. Uma linha diz "2 de 4
       marcados · 2 ficam de fora deste registro", sem julgamento.
     - **"Registrar N comprados"** abre a conferência "Registrar aporte": a lista
       só dos marcados, o total, "R$ X deste aporte saem do caixa" e quantos
       ficaram de fora. Registra **um** aporte (`POST /contributions`): `amount` =
       a soma dos marcados, `items` com a quantidade e o preço informados e
       `cash_used` pela regra do caixa acima. Depois, o mesmo confete, a mesma
       mensagem e o mesmo refresh de antes.
     - **Recalcular** (valor novo, chip, nota nova, ativo novo) limpa as marcas:
       elas valem para o plano em que foram feitas. Com o olho fechado, todo R$ e
       toda quantidade saem mascarados, e a folha "Comprei" não abre já com o
       foco no campo (para não revelar a quantidade sozinha).
7. Carteira vazia: o prumo balançando e um convite de um toque para montar a
   carteira (assistente de três passos: perfil → metas, primeiro ativo, pronto).

### 2. Carteira

**A pergunta da tela é "A carteira está na meta?"**, e a resposta é o título
do primeiro painel, logo abaixo do cabeçalho (o `summary` não repete a frase;
sem metas, ele diz o que fazer), pela regra do título da distância
(`features/portfolio/portfolioStory.ts`, `goalTitle`): "Renda Fixa está 34,8
p.p. acima da meta; Ações Internacionais, 20,0 p.p. abaixo." A classe mais
longe da meta, no sentido dela; com outra a 5 p.p. ou mais no sentido oposto,
ela entra junto; todas a até **0,5 p.p.** (a mesma folga do selo "abaixo do
ideal", `IDEAL_TOLERANCE`): "Todas as classes estão na meta". Sem meta
nenhuma, o resumo diz isso e leva às Metas.

- **Duas páginas** (revisão de usabilidade, F1; decisão do dono: tela longa
  vira página com nome, nada recolhido): **Carteira › Posições** (`#/carteira`)
  responde "está na meta?" — a distância da meta, o resumo dos números, as
  classes com os ativos e as altas e baixas de hoje;
  **Carteira › Composição** (`#/carteira/composicao`) responde "do que a carteira
  é feita?" — o diagrama da composição (aberto), os setores de cada classe, a
  concentração, o lucro × prejuízo por posição e a distância da meta no tempo.
  O livro dos aportes saiu de Posições e virou a página **Carteira › Aportes**
  (§ 2.1): o "Histórico de aportes" do fim da coluna da direita deixou de existir.
- Layout de Posições (docs/layout.md § 7.3 e § 22): `<Page>` com a pergunta e os botões
  **Compartilhar** (secundário: abre a folha do cartão da carteira, em imagem ou
  PDF, `docs/painel.md`) e **Adicionar ativo** (o único primário) no cabeçalho e, abaixo,
  a grade `main-aside` com quatro áreas. À esquerda, no alto, **a resposta** — o
  **quadro da meta**, da altura do que ele mostra — e, logo embaixo, um painel por
  classe (com as classes sem meta e sem ativo em chips no fim). À direita, **o
  resumo** (os cinco números num bloco só) e, embaixo dele, as **altas e baixas**,
  abertas. As duas colunas não esperam uma pela outra: a sobra da altura do resumo
  é das classes. No DOM e no celular a ordem é a mesma:
  resposta, resumo, classes, o dia.
- **O resumo** (um cartão de vidro só, região "Resumo da carteira"; dentro,
  cada número é uma região com nome, sem moldura própria; o patrimônio em
  destaque na linha de cima e os outros quatro com o mesmo peso, dois a dois —
  um por linha com o bloco abaixo de 350 px (celular de 320 a 375 px), quatro numa
  linha a partir de 840 px: "+R$ 123.456,78" com a seta cabe inteiro em toda largura,
  e nenhum número quebra no meio):
  - **Patrimônio** (count-up), com a variação do mês embaixo como `Delta`
    ("▲ R$ 9.858,23 acima do fim de outubro"; o ⓘ diz que inclui aportes e
    proventos) e a linha do **● Ao vivo** (o aviso "B3 com 15 min de atraso",
    "Conectando ao vivo…" ou a hora da última cotação) com o botão de atualizar.
    Olho fechado: "R$ •••• no mês", sem seta nem palavra.
  - **Resultado do dia** ("▲ +R$ 496,60", "+1,51% desde o fechamento de 24/11"; no
    sábado, com cripto, "…, contando a cripto de 19/12").
    As altas e baixas do dia estão abertas na coluna da direita (abaixo).
  - **Rentabilidade no mês** (TWR, duas casas) contra o mês anterior ("abaixo
    de outubro (+2,31%)"); contra o CDI do mês quando o servidor mandar (dado
    novo, ver o plano).
  - **Lucro total** (as três parcelas e o que falta no ⓘ).
  - **Análise**: os pontos a ver e, embaixo, "2 ativos abaixo do ideal" (com o ⓘ
    do ideal; some sem nenhum ativo que receba aporte).
  - "Proventos no mês" e "Aporte no mês" **saíram** (decisão do dono): estão na
    Renda e em Carteira › Aportes.
  - No celular, o mesmo bloco, logo abaixo da resposta: o patrimônio na linha
    inteira e os outros quatro dois a dois.
- **O quadro da meta** (`ClassGoalPanel`): o título é a conclusão, e todas as
  classes ficam à vista, com o nome, a distância ("22,0 p.p. acima", "na meta") e
  a conta ("47,0% · meta 25,0%"). **Tocar numa classe leva ao painel dela**, com o
  foco no título (`useClassTrace`); apontar para uma, no desenho ou na célula,
  acende as duas pontas dela e apaga o resto.
  - **A gramática é uma só:** cheio é o que a carteira tem, contorno é a meta, e a
    cor é a da classe. O prumo dourado marca "Meta". Acima e abaixo são palavras:
    sem setas e sem verde ou vermelho, porque longe da meta não é bom nem ruim.
  - **Duas visões**, no seletor do cabeçalho (`carteira.metas`; a chave antiga,
    `carteira.classes`, não vale mais). **Faixas** (`GoalBands`, `bandLayout.ts`)
    abre primeiro: hoje em cima, a meta embaixo e uma fita por classe entre as duas;
    ela afina em quem está acima e abre em quem está abaixo. As classes vão da mais
    acima para a mais abaixo, e as duas do título ficam nas pontas. **Anéis**
    (`GoalRings`, `ringLayout.ts`): hoje por fora, a meta por dentro, na ordem do
    tamanho, e no centro a **distância da meta** da carteira inteira (a mesma conta
    do Aportar e do Desempenho). A lista vai da mais longe para a mais perto.
  - **A célula é a mesma nas duas** (`GoalCells`), com os mesmos nomes e números. O
    leitor de tela ouve uma frase por classe; o desenho fica fora da leitura.
  - A ordem das classes espera enquanto alguém aponta ou está com o foco no quadro:
    o preço ao vivo não tira o alvo do lugar.
  - **Sem metas**, só a divisão de hoje, com o título "Renda Fixa é 47,0% da
    carteira" e o convite "Definir as metas" no lugar da faixa que falta; em
    "Todas", o mesmo sem o convite. **Sem valor**, o lugar de hoje fica tracejado,
    com "Nenhum valor ainda" (nos Anéis, "sem valor"). **Uma classe só** fica na
    célula, sem desenho nem seletor.
  - Os nove estados abrem na demonstração por `#/carteira?metas=<estado>`
    (`demo/demoGoals.ts`).
- **Altas e baixas** (`TodayPanel`), aberto na coluna da direita, logo
  abaixo do resumo. A segunda linha diz de quando são os números,
  pela regra do Início ("Hoje, ao vivo", "Pregão de sexta, 18/12"): o título não
  promete "hoje". O dia por classe (que filtra, e soma todos: fecha com o
  cartão) e as cinco maiores altas e baixas, só de quem tem preço do dia
  mostrado, lado a lado quando a coluna passa de 360 px. Embaixo, quem tem preço
  de outro dia, com a variação e o dia ("Também no resultado do dia, com o preço
  de hoje: BTC, −1,9%."), e, pelo nome, quem não teve negócio nesse dia; as duas
  não mudam com o filtro. O total do dia não se repete (está no cartão da faixa). Sem fechamento anterior, o painel diz que ainda não há o que medir.
  Cada linha das altas e baixas é um link: abre a página do ativo ou, se ele não
  tem, a folha. O leitor de tela ouve o destino ("FORT3, Ações Nacionais, mais
  3,1% no dia, abrir a página").
- Um painel por classe, **na ordem da distância até a meta** (a mais longe em
  cima; classe com meta e sem ativo no fim, com o convite para cadastrar): numa
  linha, o nome, a barra com o marcador de prumo, "% atual · meta %" e a
  **distância escrita** em texto neutro ("34,8 p.p. acima", "na meta": acima
  da meta não é bom nem ruim); embaixo, **uma linha por ativo**
  (botão que abre a folha): ícone, ticker e nome, quantidade · preço · PM, valor,
  rentabilidade, fatia da classe × ideal (com a barra fina) e a nota. A linha
  inteira é um botão (e não uma `<table>`) porque o teste de privacidade
  (`components/privacy.test.tsx`, congelado) lê quantidade e "da classe" no
  próprio botão da linha. No fim da linha, **fora do botão**, a seta **→** abre a
  página do ativo (abaixo). Classe sem ativo diz "Tem meta e nenhum ativo." (o
  resto no ⓘ) com o botão Adicionar; classes sem meta e sem ativo ficam numa
  linha de chips, depois das classes.
- **Cabeçalho das colunas**, uma vez por classe, em cima da lista de ativos:
  "Ativo · Quantidade · preço · PM · Valor · Rentabilidade · Fatia da classe ·
  ideal · Nota". É onde **PM**, **ideal** e **Nota** ganham o `Term` (uma vez
  por bloco), em vez de uma marca em cada linha; em "Todas" sai o "ideal". No
  painel estreito (abaixo de 742 px) as colunas empilham na linha e o cabeçalho
  vira uma linha só de rótulos. Ali, quantidade, preço e PM **quebram em vez de
  cortar**, e só entre eles (`PART_BREAK`, espaço que não quebra): "PM R$ 10,00"
  nunca se separa. A classe em que algum ativo tem página ganha a coluna **Página**,
  que não ordena; no estreito o rótulo leva a mesma seta da linha, e é a legenda
  dela.
- **No painel abaixo de 336 px** (janela até uns 368 px) o nome e as etiquetas ganham
  uma linha só deles, até a nota, e o valor desce para o lado da quantidade, com o
  dia e a rentabilidade na mesma borda direita. Nada encolhe e nada some: título
  longo quebra entre palavras, e etiqueta, entre etiquetas. No cabeçalho da classe,
  o nome ocupa a primeira linha, e os dois números ficam um embaixo do outro ao
  lado da barra. O corte veio do pior caso medido: a 360 px de janela, "4
  automáticas" passava 9 px por cima de um valor de sete dígitos.
- **Da Carteira para a página do ativo.** A linha tem dois destinos: tocar nela
  abre a folha (o que é da pessoa: posição, nota, lançamentos), e a seta abre a
  página em Mercado (o que é do papel). No `<li>`, o botão e o link são irmãos,
  nunca um dentro do outro: `<AssetRow>` e `<AssetRowPage>`. O link tem 44 × 44 px
  em toda largura, nome "Abrir a página de FORT3", balão "Página de FORT3"
  (`NameTip`) e destaque próprio, que não acende a linha. Os 44 px ficam
  reservados em toda linha, para as colunas não mudarem de lugar.
  - **Quem tem página** é uma regra só, `lib/assetPage.ts`: ação, unit e fundo
    imobiliário da B3; ação, REIT e ETF dos EUA. ETF, BDR e Fiagro da B3, cripto,
    Tesouro, Treasury e renda fixa não têm. Cripto não pode ter: "BTC" também é
    código de papel nos EUA, e o link abriria outro ativo. Na dúvida, sem link.
  - **Quem não tem** fica com a célula vazia, sem seta apagada, e o botão da linha
    vai até a borda: o toque ali abre a folha. O motivo está na folha, no lugar do
    link.
  - **Nas listas** (Altas e baixas; Composição em Barras e Tabela; Os maiores
    ativos; Ganhos e perdas), o nome é link para a página ou, sem ela, para a
    folha (`assetHref`, `AssetLink`). Onde a linha é um ativo só, o alvo é a linha
    inteira (`.asset-link-row`), com 44 px no toque.
  - **De volta**: "Na sua carteira", na página do ativo, abre a folha dele
    (`#/carteira?ativo=FORT3`). A página que não abriu (404) de um ativo que a
    pessoa tem diz "FAKE11 está na sua carteira", e, se é o caso, que o tipo não
    tem página, com o link da folha (`HeldNotice`). O Voltar do navegador devolve
    a lista no ponto em que ela estava ([layout.md](layout.md), "Rolagem na troca
    de tela").
- **Setores** (`SectorBreakdown`, em Carteira › Composição, um painel por
  classe, abertos também no celular): o título conta o maior setor da classe
  ("Tijolo é 70,3% dos Fundos Imobiliários"); a visão principal são barras
  horizontais ordenadas, cinza, com o maior em dourado ("Outros setores" e
  "Sem setor" no fim, em cinza); a rosca com a lista é a outra visão (chave
  `carteira.setores`). Com um setor só (100%), só a frase, sem desenho.
- **História da carteira** (`GoalHistoryPanel`, `ConcentrationPanel`,
  `PositionsResultPanel`; método em `docs/painel.md`), em Carteira ›
  Composição, depois do diagrama e dos setores, abertos: a **distância da meta ao longo do tempo** na largura inteira
  (pequenos múltiplos por classe com meta, mesma escala, a meta tracejada; a
  **soma** é a outra visão; o título conta a classe mais longe da meta e o que
  ela fez) e, lado a lado, a **concentração** (hoje: barra empilhada com os cinco
  maiores nomeados e o número efetivo de ativos; no tempo: duas linhas) e as
  **posições no lucro e no prejuízo** (contagem e as cinco maiores variações em %
  e em R$; destaque neutro, o sinal escrito diz o sentido). Nenhum usa seta ▲▼ (o
  teste de privacidade congelado as proíbe com o olho fechado): a comparação com
  o começo do histórico é escrita em palavras.
- **Composição** (Sankey), **aberta no alto de Carteira › Composição**
  (decisão do dono, 2026-12-01: a de deixá-la recolhida deixou de valer), na
  largura inteira: o título conta o maior item do último nível ("Tesouro IPCA+
  2035 é 69,8% da carteira"); diagrama, barras empilhadas e **tabela** são as
  três visões do seletor (chave `carteira.composicao`); no celular o diagrama
  sai e ficam barras e tabela. A resposta da página (`compositionAnswer`) fica
  no nível das classes para não repetir o título do diagrama: "10 ativos em 4
  classes; Renda Fixa é a maior, com 69,8% da carteira".
- **Atual × ideal por ativo.** Sob cada ativo que recebe aporte (avaliado com
  nota ≥ 0 e com preço), uma barra fina com um traço no ideal, e o texto
  "25,3% da classe · ideal 29,2%". O ideal é a fatia `peso ÷ soma dos pesos`
  (peso = nota + 1) que o motor usa
  (`ideal_class_percent`); o "atual" é o quanto o ativo vale entre os ativos
  da classe que recebem. Abaixo do ideal por mais de 0,5 ponto, aparece o selo
  **↓ abaixo do ideal** (seta e texto, nunca só cor). Com o preço acima do
  teto da pessoa, ao lado aparece o selo **⚠ acima do teto** (ícone e texto, em
  tom neutro): o ideal não muda por causa do teto, e o selo explica por que o
  ativo não recebe agora. Ativo sem nota ou sem
  preço não tem ideal nem selo: mostra só "% da classe" e o aviso que já tinha
  (⚠ com "Sem nota"/"Sem cotação" para o leitor de tela). Ativo de **nota
  negativa** também não tem ideal: ao lado de "% da classe" vem o selo neutro
  **⚠ fora do aporte: nota negativa**, e a nota aparece com o menos tipográfico
  ("−2"), na mesma tinta neutra do zero — o sinal escrito diz o que é, sem
  vermelho de juízo. O nunca avaliado mostra "—" no lugar da nota ("Sem nota"
  para o leitor de tela), para não parecer um 0 que receberia.
  No celular a barra fina sai (o texto já diz os dois números e o selo cabe na
  mesma linha), e o único ativo da classe (100% de 100%) não gasta a linha.
  Tudo acompanha o preço ao vivo, porque o evento `prices` leva o ideal.
- A **rentabilidade** é a própria coluna: `+9,2%` / `−3,0%`, em verde ou
  vermelho, com o **sinal escrito** (cor nunca sozinha; a seta ▲/▼ continua
  sendo só do preço que acabou de andar, para as duas coisas não se
  confundirem). O **preço médio** entra na coluna de quantidade ("10 cotas ·
  R$ 142,00 · PM R$ 130,00"). A linha responde à largura do painel (≥ 850 px:
  uma linha em colunas, com "No dia" na coluna dela; de 742 a 850 px, as
  mesmas colunas com "No dia" embaixo do valor; abaixo, três linhas: nome ·
  valor e dia, quantidade · rentabilidade, atual × ideal; e, à direita, uma
  coluna de 44 px com a nota em cima e a seta da página embaixo). Sem custo
  conhecido, nem PM nem rentabilidade aparecem — nada de "0%" que não é
  verdade. A rentabilidade anda com o preço ao vivo.
- A **variação do dia** é a coluna "No dia", entre Valor e Rentabilidade (no
  estreito, abaixo do valor, com "no dia"). É o mesmo número de "Altas e
  baixas", com a mesma seta e o sinal escrito. O ▲ ▼ em texto continua sendo
  só do preço que acabou de andar. Sem cotação da bolsa, ou sem negócio no dia
  mostrado, "—". Ordenável; o preço ao vivo não move a linha.
- O botão **Adicionar ativo** abre uma folha (sheet) com **um campo só**: digita o
  ticker, aparece o autocompletar (`/symbols`), escolhe, a classe já vem
  sugerida em chips (troca com um toque), informa a quantidade, pronto. Para
  renda fixa: nome + valor, ou "Tesouro Direto" (busca pelo nome, quantidade
  fracionária, preço automático).
- Tocar num ativo abre a **folha larga** (`Sheet size="wide"`), com as partes
  em **abas com nome, sempre à vista** (revisão de usabilidade, F1): no alto o
  resumo ("Hoje", o preço com a origem e a nota ao vivo, que acompanha o
  checklist de qualquer aba), o link **Abrir a página de FORT3 →** (ou a frase do
  porquê: "ETF não tem página no Prumo. O que há dele está nas abas desta
  folha."; `AssetPageLine`), que fica à vista em qualquer aba, e a linha de
  abas — **Posição** (quantidade, "Negociado na B3", imposto; ao
  lado, preço manual e teto), **Nota** (checklist em linhas, pergunta e sim/não
  na mesma linha, ou a nota manual 0–10 em cripto e renda fixa), **Lançamentos**
  (com "Transferir para outra carteira"), e, onde há fonte, **Selo** (o Selo
  Prumo do ativo, § 15; ações e FIIs da B3), **Fundamentos**
  (indicadores, histórico anual, desconto de holding), **Proventos** (meses em
  que costuma pagar; no FII, o número mágico), **Notícias** e **Imóveis** (FII).
  As abas valem pela classe e pelo cadastro (`assetTabs`), nunca pelo dado que
  ainda vai chegar, para a linha não piscar; parte sem dado diz o porquê no
  lugar (fundo de papel: "o informe não lista imóveis"). Uma aberta por vez,
  as outras montadas com `hidden` (o lançamento começado não se perde ao olhar
  outra aba). Teclado: setas andam e abrem, Home e End vão às pontas. Estreita,
  a linha de abas quebra em vez de rolar. A folha abre em Posição; aberta para
  dar nota (do plano ou do cadastro), em Nota. O endereço guarda o ativo e a
  aba (`#/carteira?ativo=KNRI11&aba=fundamentos`): o mapa de "Tudo" aponta para
  a aba (`?aba=` sem ativo: a tela diz "Toque num ativo para abrir a folha
  dele em …"), e fechar a folha limpa o endereço. Trocar o endereço com a
  Carteira já aberta troca a folha, e o Voltar da página do ativo reabre a folha
  na aba de onde se saiu. Um ativo que não está ali diz "NOVA3 não está nesta
  carteira." Em "Todas", o mesmo endereço abre a folha por carteira. **Salvar** e **Remover da
  carteira** ficam na barra que acompanha a rolagem, fora das abas: o que se
  mudou em Posição e em Nota é gravado junto, de qualquer aba. As dicas
  (quantidade, preço manual, teto, nota na mão, fonte dos fundamentos, o que são
  os lançamentos) são ⓘ; a do imposto fica à vista porque muda com a escolha.
  A folha do checklist aberta do plano (`RateAssetSheet`) é a mesma.
- Teto de preço: uma linha "Teto de preço" com a explicação curta no ⓘ e, à
  direita, um botão com o teto de agora ("Sem teto", "Graham · R$ 9,50", "Valor
  próprio · R$ 10,00", "Graham · sem valor"; nome acessível "Mudar o teto de
  preço (agora: …)", `aria-expanded`). O toque abre embaixo a **mesma escolha da
  Análise** (`features/ceiling/CeilingPicker`, uma implementação só): Sem teto,
  cada método da família do ativo com o valor de hoje e o chip aprova/não aprova,
  Valor próprio (abre o campo "Pagar no máximo, por unidade"). As referências vêm
  de `GET /assets/{id}/references`; ativo sem referência (exterior, cripto,
  título do Tesouro) só tem Sem teto e Valor próprio. Fechada, a folha não
  cresce. Com o preço de hoje acima do teto escolhido, um aviso com ícone e texto
  diz "Hoje está a R$ X, acima do teto: fica fora do aporte"; método sem valor
  avisa que o ativo fica fora do aporte até o método voltar a ter valor. Renda
  fixa por valor não tem a linha. Na Carteira, o selo ao lado do ideal diz
  "acima do teto" ou "teto sem valor". Remover fica no
  fim, discreto, com confirmação na própria folha (nunca `window.confirm`).
- **Lançamentos**, dentro da folha:
  - um resumo em quatro números — preço médio, custo (em renda fixa,
    "aplicado"), resultado com a rentabilidade e lucro realizado —, "—" onde
    o custo é desconhecido; um quinto, **yield on cost (12 meses)**, aparece só
    para o ativo que rendeu provento (nada de "0,0%" em quem não paga): o
    percentual, "(estimado)" quando não há recebido, ou "informe o preço médio"
    quando falta o custo;
  - custo desconhecido mostra o aviso dourado "Informe o preço médio para ver
    a rentabilidade" com o botão que abre o saldo inicial já com o foco no
    preço;
  - a lista, do mais novo para o mais antigo: tipo (com a etiqueta "do aporte"
    ou "de antes do livro"), quantidade × preço, taxa e data; editar e apagar
    por ícone, apagar com confirmação na própria linha;
  - adicionar abre o formulário no lugar: tipo, data (hoje por padrão, nunca
    futura), quantidade e, conforme o tipo, preço, taxas e — em ativo cotado
    em dólar — moeda e câmbio. Cada tipo diz o que a quantidade é
    (desdobramento: "as cotas novas que você recebeu"). Renda fixa troca os
    nomes (aplicação, resgate, atualização do saldo) e não pede preço;
  - salvar refaz a posição no servidor; a quantidade da folha acompanha o
    livro. Venda maior que a posição numa data volta com a frase que diz o
    que conferir, sem fechar o formulário.
- **Fundamentos**, dentro da folha, depois de Lançamentos, só em Ações
  Nacionais e FIIs. Mesmo desenho do resumo de Lançamentos (rótulo pequeno em
  cima, número tabular embaixo, fundo afundado), duas colunas no celular e três
  quando a coluna da folha comporta:
  - companhia: "Últimos 12 meses, até 30/09/2026" (ou "Exercício encerrado em
    …"), receita, lucro, ROE, margem líquida, dívida líquida sobre EBITDA e
    sobre o PL, LPA e VPA; embaixo, anos com lucro e com caixa operacional
    positivo ("4 de 5") e o crescimento de receita e lucro em 5 anos ("+10,0%
    a.a.", sinal escrito). Em banco, seguradora e holding a linha que enganaria
    continua lá, com **"não se aplica"** escrito (mais apagado que um número, o
    motivo no `title`), e uma dica embaixo diz por quê (o plano de contas de
    instituição financeira não tem a conta; o lucro da holding vem das
    participadas e não passa pela receita). Recuperação judicial (ou outra situação
    do emissor que não a operacional) é um aviso dourado com ícone e texto;
  - FII: valor patrimonial por cota, P/VP (com o preço ao vivo da carteira e a
    régua marcada em 1), vacância física e patrimônio líquido; embaixo,
    "Caixa do informe; mercado e proventos dos últimos pregões" e uma segunda
    grade: rendimento de 12 meses com o CDI de 12 meses líquido e o juro real
    em texto menor logo abaixo (só contexto, o ⓘ diz por quê), caixa ("6,4% do
    ativo"), liquidez média diária (30 pregões, e a de 90 embaixo) e o CAGR dos
    proventos por cota e da cota (3 anos, e o de 5 embaixo). Reais da
    liquidez passam pelo olho de ocultar valores;
  - com a regra de Qualidade ligada na Análise, o número leva embaixo, em
    texto neutro e menor, o corte dela: ROE "acima da regra de 10%", dívida
    sobre EBITDA "abaixo da regra de 3,0×", P/VP "acima da regra de 1,10",
    vacância "igual à regra de 15%" (os cortes do Prumo em
    `domain/analysis/quality.rs`); regra desligada, só o número;
  - número que falta é "—", com o motivo no `title` e em texto `sr-only`
    ("base zero ou negativa", "a conta não veio no balanço"), nunca zero;
  - a fonte e as datas no ⓘ do título ("De onde vêm os fundamentos"): "Fonte:
    CVM, ITR de 30/09/2026 · conferido em 26/11/2026";
  - ainda sem dado: "Buscando os dados na CVM"; sem fundamentos (ETF em Ações
    Nacionais, fundo fora do informe), a frase do motivo;
  - com o olho fechado, todo R$ (receita, lucro, LPA, VPA, valor patrimonial,
    patrimônio) sai como `R$ ••••`; percentuais, múltiplos e o P/VP ficam.
- **Imóveis**, dentro da folha do FII, depois de Fundamentos (componente
  `FundPropertiesSection`, que recebe o `symbol` e a classe, nunca um `Asset`:
  serve a qualquer página de FII). Só quando o informe trimestral da CVM lista
  imóveis; fundo de papel ou de fundos sem imóvel não ganha seção, e o de tijolo
  ou híbrido sem imóvel no informe ganha só uma frase do porquê. Um painel com
  título-conclusão (`fundPropertiesStory.ts`: "12 imóveis em 5 estados; o maior
  responde por 18% da receita"; sem a receita do fundo, o maior é pela área) e
  três visões no seletor, a escolha lembrada (`imoveis.visao`):
  - **Lista** (abre nela): todos os imóveis do informe, sem cortar: o nome
    (caixa alta vira Caixa Alta, só na leitura) com o endereço embaixo, UF, área,
    vacância, inadimplência e a parte da receita; os que rendem primeiro, do que
    mais pesa para o menor; os outros tipos (em construção, para venda, terreno)
    com o tipo escrito sob o nome e "—" nas colunas que não se aplicam. Na coluna
    estreita da folha a linha vira nome e endereço e, embaixo, os números lado a
    lado com o rótulo de cada um;
  - **Por estado**: barras da maior para a menor (a parte da receita quando o
    fundo a informa de modo usável, senão os imóveis), o maior em dourado, e os
    sem estado no endereço por último, com o nome dito. Só aparece quando algum
    endereço diz o estado;
  - **Vacância**: a linha da vacância física do fundo trimestre a trimestre
    (`LineChart`, escala do zero) com o valor de cada trimestre escrito embaixo
    (o rótulo da ponta não cabe na coluna estreita). Só com dois trimestres que
    tenham número; o trimestre em que três ou mais imóveis declaram, quase todos, 100%
    vagos fica fora da linha, com a frase que diz por quê.
  A data do informe vai no subtítulo; quando o informe do fundo é mais velho que
  o mais novo da CVM, uma frase diz as duas datas. A frase "a CVM não tem coluna
  de estado: o Prumo o lê do endereço" aparece quando algum imóvel ficou sem
  estado. Não há R$ na seção (área, percentuais e contagens), então ela não
  muda com o olho fechado. Sem mapa: ele exigiria tiles de um serviço externo.
- A quantidade editada na própria folha vira um "ajuste" em Lançamentos (a
  dica sob o campo diz isso); compra e venda vão em Lançamentos, com data e
  preço.
- No cadastro, com quantidade, um campo opcional de **preço médio** (renda
  fixa: "quanto você aplicou"). Sem ele, o ativo entra e a tela pede depois.

### 2.1 Carteira › Aportes (`#/carteira/aportes`)

Quanto a pessoa tem aportado, com que regularidade, para onde foi e o livro dos
aportes. Estrutura do designer (`aportes-design.md`), decisões da pessoa (D1 a
D6) e acabamento do design-engineer. Página de leitura com uma escrita só.

- **O que é um aporte**: o dia de compras numa carteira (dia × carteira), pelo
  valor das compras com as taxas. Venda, resgate e amortização do período são
  **retiradas**: descontam no **aporte líquido** (termo `aporte-liquido`), nunca
  na média. Venda no dia de uma compra fica no aporte, com a marca "com venda no
  dia" e o líquido escrito. O saldo inicial fica à parte (fora das médias, num
  bloco próprio, na lista só a pedido); transferência entre carteiras,
  desdobramento, grupamento, bonificação, ajuste de quantidade e o livro de
  ativo removido ficam fora.
- **Endereço**: período e filtros moram no endereço
  (`?periodo=2y&classe=br_reits&ativo=KNRI11&origem=b3,aportar&min=500&max=3000`;
  Datas: `periodo=custom&de=…&ate=…`; o ativo sem símbolo, como um CDB, vai
  pelo id: `ativo_id=…`). O padrão (12 meses, sem filtro) não se
  escreve; a troca usa `replaceState`, sem entrada nova no histórico. Nada é
  lembrado no aparelho. `lancar=1` abre o "Lançar compra" (a volta da escolha
  de carteira em "Todas") e sai do endereço depois.
- **Entradas de outras telas**: Desempenho (o número "Aportes" leva "ver em
  Aportes", com o mesmo período), a folha do ativo ("Ver nos aportes": Tudo,
  com o ativo; sem símbolo, pelo id) e o Aportar ("Ver em Aportes" depois de registrar: a origem
  Aportar).
- **Cabeçalho**: "Quanto você tem aportado?" e a resposta em frase ("Em 12
  meses, você aportou R$ 75,7 mil em 25 aportes, em 12 dos 12 meses: R$ 3.027,39
  por aporte, em média."). A contagem é link sublinhado dentro da frase e leva
  à lista (texto corrido: isenta do alvo de 44 px). Ações: o período (Mês · Ano
  atual · 12 meses · 2 anos · 5 anos · Tudo · Datas), Como ler e o único
  primário, **Lançar compra**.
- **Filtros** numa faixa (Classe, Ativo, Origem em chips com a contagem, Valor
  do aporte De/Até com "zero é sem limite"). Com filtro, "N de M aportes com
  esses filtros" e "Limpar filtros". Campos de 40 px no ponteiro fino e 44 no
  toque; abaixo de 560 px, dois a dois.
- **Números** (`StatStrip`, seis): Por aporte em média (o dourado, com a mediana
  e a comparação), Por mês em média, Aportado, Aporte líquido, Aportes (a
  regularidade e a sequência) e Maior aporte. A comparação é um `Delta` neutro
  (`better="none"`: aportar menos não é bom nem ruim) e abaixo de meio ponto
  diz "no mesmo nível". Seis numa linha onde cabem; três e três com o bloco
  entre 561 e 1019 px; no celular, a média na linha inteira, o resto dois a
  dois e o último sozinho também na linha inteira.
- **Painéis**, em duas grades com `alignStart` (o painel mais baixo não
  estica): **Mês a mês** (Barras, Acumulado, 12 meses móveis; intervalo Mês ou
  Ano; agrupar por classe ou carteira; comparar com a média do período ou um
  objetivo; barras mais altas com o painel ≥ 720 px; o nome do objetivo vem
  pronto do servidor (`label`, o mesmo da tela de Objetivos), e a tela só
  junta a meta quando dois têm o mesmo nome; todo objetivo entra no "Comparar
  com": o que não tem valor por mês para desenhar, sem conta para o prazo ou
  chegando sem aporte novo, aparece com isso no nome da opção e um aviso em
  texto no lugar da linha, com o motivo; com o aporte de hoje já bastando, a
  linha fica e o aviso vem junto) ao lado de **Para onde
  foi** (Classe, Ativo, Carteira; Barras ou Rosca; o nome filtra a página, com
  ✓ e `aria-pressed`; o ativo sem símbolo também, pelo id, e aparece pelo nome
  no campo Ativo e na resposta do topo); **Tamanho** (faixas de valor com a média e a mediana
  tracejadas e rotuladas em duas alturas; "Cada aporte" em pontos) ao lado do
  **Calendário** (mapa de calor ou ano por mês; Valor ou Aportes; a série
  inteira, que não segue o período).
- **Todos os aportes**: Por aporte (um bloco por dia × carteira: a data com o
  dia da semana, a carteira em "Todas", as origens, a linha "Pelo Aportar: …" e
  os itens, um por linha; o dia de um item só não repete o valor) ou Por
  lançamento (tabela). Nas duas o nome do ativo abre a folha dele, onde o
  lançamento se edita, e não a página. Chips de Tipo (ligados) e de Também mostrar (Saldo
  inicial, Transferências; desligados), com a contagem. O subtítulo conta os
  blocos pelo que são ("25 aportes e 1 retirada", "1 aporte, 1 saldo inicial
  e 1 transferência") com qualquer recorte (tipo desligado, Também mostrar
  ligado, filtro da página), pela contagem que o servidor manda (`counts`); a
  frase nunca some. Ordenada no servidor antes do corte, de 50 em 50, com
  "1–50 de N", Anterior e Próxima.
- **O que entra nesta página**: bloco aberto no fim, com o saldo inicial e o
  "Mostrar na lista" (de antes do período: "Mostrar na lista, desde
  04/03/2024", que abre Datas desde ele), o que conta, o que fica fora e as
  pontes com o Desempenho e com os Objetivos, com os números.
- **Lançar compra** (folha): escolher o ativo da carteira (agrupado por classe;
  o do filtro já vem escolhido) abre o `TransactionForm` do livro do ativo, sem
  cópia. Em "Todas", primeiro "Em qual carteira?"; a escolha troca a carteira
  e a folha volta aberta. Carteira sem ativo: o caminho para Posições. Ao
  salvar, a página pergunta de novo.
- **Estados**: carregando (esqueleto no formato dos blocos); falha (aviso com
  Tentar de novo); livro vazio ("Nenhum aporte ainda", com três caminhos); só
  saldo inicial ("Os números chegam com a primeira compra"); período ou filtro
  sem aporte (um aviso só, com "Ver o período inteiro" e "Limpar filtros", e o
  Calendário, no lugar de cada painel repetir "Nenhum aporte"); olho fechado
  (as frases trocam de forma, nenhum R$ com número).
- **Visões lembradas** (`useViewChoice`): `aportes.mes-a-mes`,
  `aportes.destino`, `aportes.tamanho`, `aportes.calendario`, `aportes.lista`.
  **Ordens** (`prumo.sort.v1.<id>`): `aportes.destino` (no aparelho),
  `aportes.por-aporte` e `aportes.por-lancamento` (no servidor).
- **Cor**: Mês a mês em cinza de contexto com a média tracejada; agrupado, as
  classes nas cores delas e as carteiras em `--cat-N` pela ordem da lista. O
  dourado fica com o número da pergunta, a ação e o foco.

### 3. Ajustes › Metas por classe

- Sob o título, uma frase que apresenta os dois termos do controle: "Mova cada
  <u>classe</u> até a meta que você quer; abaixo de cada uma, a distância de hoje
  em <u>p.p.</u>" (`Term`, uma marca de cada; os "p.p." de cada linha não são
  marcados). O título do painel **Limite por ativo** também é `Term`
  (`limite-ativo`).
- Perfis prontos (Conservador, Moderado, Arrojado) numa fileira de botões
  segmentados no cabeçalho, que preenchem as metas; a descrição de cada perfil
  fica num ⓘ ao lado ("O que cada perfil pronto faz") e a frase "os aportes vão
  sempre para o que está mais longe da meta" no ⓘ do título.
- Um controle deslizante por classe, com a cor da classe, em duas colunas
  dentro do painel "Metas por classe" (uma coluna no celular). O botão do
  controle é a meta; um **traço fino no trilho** marca onde a classe está hoje,
  e a linha de baixo diz os dois números e a distância: "hoje 69,8% · ▲ 34,8
  p.p. acima da meta" (o mesmo traço, pequeno, antes de "hoje", liga a frase ao
  desenho). A distância é o `Delta` com `better="none"` (estar acima ou abaixo
  da meta não é bom nem ruim) e acompanha o controle enquanto ele anda. Dentro
  de 0,5 p.p. (`IDEAL_TOLERANCE`, a folga do selo "abaixo do ideal") é "na
  meta" e o traço sai, para não cortar o botão. A frase é a descrição do
  controle para o leitor de tela (`aria-describedby`), e o valor lido é "35%".
  As frases saem de `features/goals/goalsStory.ts`, testado.
- À direita (embaixo, no celular), "Resumo das metas": o anel de soma, com
  os botões ao lado, **Salvar** (a ação principal) em cima de **Equilibrar**. O anel
  mostra o total, fica verde e "estala" (pulso) ao chegar em 100%; o brilho dele
  passa da caixa do desenho, sem quadrado em volta. Salvar só habilita em 100%;
  Equilibrar distribui o que falta/sobra proporcionalmente.
- A **rosca da composição** é a outra forma de ver os controles: fica no mesmo
  painel, **à vista** embaixo do anel (região "Composição das metas"), com o
  título-conclusão ("Renda Fixa tem a maior meta: 35%"; empate cita as duas),
  a rosca na cor das classes e, ao lado, o nome e o valor de cada fatia, da
  maior para a menor. Acompanha os controles antes de salvar. Uma classe só é
  frase ("Todas as metas em Renda Fixa."), sem rosca; sem meta nenhuma, ela
  não aparece. O anel não vira alternativa dela num seletor porque é ele que
  libera o Salvar; por isso as duas ficam abertas, uma embaixo da outra (o
  dono pediu a rosca; recolhida, ela contava como tirada).
- Embaixo do resumo, o painel **Limite por ativo**, com o próprio **Salvar limite** (não
  depende das metas fecharem 100%): uma chave "Limitar a concentração" que diz
  o estado salvo ("Desligado: cada ativo recebe pela nota, sem teto." / "Ligado
  em 15% da carteira.") e, ligada, um controle deslizante de 1% a 100% (começa
  em 20%). O ⓘ do título explica que o que passaria vai para os outros ativos da
  classe e que o motor nunca vende. Os avisos do plano sobre o limite levam
  para cá (`#/ajustes/metas`).

### 4. Ajustes › Critérios

- Duas listas (Ações e Imobiliário) lado a lado, num painel cada. O subtítulo
  do painel diz quantas perguntas são, para que classes valem e quantos ativos
  usam ("3 perguntas · vale para Ações Nacionais e Ações Internacionais · 1
  ativo usa"); o selo dourado com a contagem saiu (dourado é dinheiro).
  Perguntas editáveis no lugar, adicionar, remover, restaurar padrão.
- A regra da nota ("cada sim soma 1, cada não tira 1…") fica no ⓘ do título,
  com o que ela faz no aporte: a nota pode ficar negativa; nota 0 ou mais pesa
  nota + 1 (0 ainda recebe); negativa fica fora; sem resposta nenhuma, sem
  nota, também fora.
- Sob o título: "As perguntas do <u>checklist</u> de cada tipo de ativo. As
  respostas viram a <u>nota</u> que reparte o aporte." (`Term` em `checklist` e
  `nota`).
- Cada pergunta diz quem responde, à vista: "Responde sozinha: <regra em
  linguagem comum>" ou "Só você responde"; "Trocar" abre a escolha no lugar
  (as regras do checklist ou só você), um ajuste em linha
  ([respostas-automaticas.md](respostas-automaticas.md)).
- Embaixo de Ações e Imobiliário, o grupo **Fundos de índice (ETF)**
  ([questionario-etf.md](questionario-etf.md)): o painel do núcleo ("6
  perguntas · entra em todo ETF, de qualquer tipo · 1 ativo usa"), um painel
  por bloco (A a D) e os dois do complemento internacional, todos abertos e
  editáveis como os outros.
- No fim, o painel do lote: o título-conclusão conta as divergências ("1
  resposta sua diverge do dado em 1 ativo", `divergenceTitle`, testada) e
  "Usar o dado na carteira toda" abre a prévia (respostas que passam ao dado,
  as que mudam, a nota de cada ativo antes → depois, "o aporte muda com a
  nota") antes de "Confirmar". Em "Todas", pede escolher uma carteira.

### 5.1 Mercado › Comparar ativos (`#/mercado/comparar`)

Página de Mercado. O título é a pergunta ("Como os ativos escolhidos se
comparam?") e o resumo diz quem está lado a lado e de que tipo ("ITSA4, KNRI11
e HGLG11 lado a lado: 1 empresa e 2 fundos imobiliários";
`compareSummary`), porque o destaque só compara empresa com empresa e fundo
com fundo. A legenda do destaque ("maior" e "menor" marcam o maior e o menor
valor de cada linha… não diz qual é melhor) fica à vista antes da tabela, com
os mesmos selos das células. O nome de cada linha marca as siglas (P/L, P/VP,
DY, VPA, LPA, CAGR) uma vez por bloco (em comum, empresas, fundos); o ⓘ da linha
continua com a conta e o sentido do destaque. Painel de escolha (chips removíveis,
busca de ticker, ativos da carteira ao alcance de um toque), tabela lado a lado
em blocos (em comum, empresas, fundos) e rentabilidade comparada. O destaque é
um selo neutro com a palavra "maior" ou "menor"; nunca verde ou vermelho. Reais
passam pelo olho de ocultar valores. Indicador que não se aplica (linha de
empresa num fundo; margem e dívida sobre EBITDA em holding, banco e seguradora)
diz "não se aplica" escrito, fica fora do destaque, e uma linha embaixo do
bloco das empresas diz por quê, por ativo. Método em `docs/comparador.md`.

- **Tabela**: as colunas dos ativos têm a mesma largura, com teto de ~180 px
  (três ativos não se espalham por 1300 px), e o rótulo do indicador, 15rem;
  os blocos ficam alinhados uns com os outros. Os nomes dos ativos aparecem só
  no cabeçalho do primeiro bloco; os outros levam o nome do bloco, e o
  cabeçalho deles fica para o leitor de tela.
- **Selo Prumo lado a lado**, entre a tabela e a rentabilidade: o nível e cada
  critério com o estado e o número (§ 15).
- **Rentabilidade comparada**: o título é a conclusão sem ranking ("Em 12
  meses, os 3 ativos ficaram entre +7,50% e +17,50%; o CDI, +4,50%";
  `features/compare/compareStory.ts`) e o subtítulo diz as datas e o que entra
  na conta ("Retorno acumulado de 15/01/2026 a 15/06/2026, só o preço dos
  ativos"). Os ativos são o assunto: cores `--cmp-*`, tracejado próprio e traço
  da mensagem (`weight="focus"`); a carteira (dourado) e o CDI (azul) são a
  referência; o Ibovespa é contexto, em cinza. O nome e o retorno de cada linha
  ficam na ponta dela (`endLabels`); a legenda embaixo mostra só o que tem
  nota (linha que falta, linha que começa depois) e, no painel estreito, onde
  os rótulos da ponta saem, todas as linhas com o retorno. As notas viram um
  parágrafo só, que termina em "Retorno passado: não prevê o que vem depois nem
  diz qual ativo escolher."

### 5.3 Mercado: rastreador, seguidos e página de qualquer ativo

Links "Rastreador" e "Seguidos" no topo da Análise; a página de um ativo abre
pela busca de ticker, pelo rastreador e pelos seguidos
(`#/mercado/ativo/<SÍMBOLO>`). Método em `docs/mercado.md`.

- **Rastreador** (`#/mercado/rastreador`): o título da tela é a pergunta ("Que
  papéis da B3 passam nos seus critérios?") e o resumo, a contagem
  (`marketStory.ts`). Painel "Seus critérios" com o seletor Ações | FIIs (a
  escolha é lembrada), uma faixa por indicador (mínimo, máximo, unidade e
  "incluir quem não tem o dado"; liquidez primeiro), setor e segmento como lista
  que vira fichas e os filtros guardados. A busca de ativo saiu do painel (não
  é critério): mora em Mercado › Página do ativo. Embaixo, a tabela inteira com
  toda coluna ordenável (`aria-sort`, seta escrita); nas ações o setor vai sob
  o nome (a tabela das ações cabe inteira a partir de 1920; abaixo, rola de
  lado com o Ativo preso). Nenhum número leva cor de bom ou ruim.
- **Retorno no período** (`#/mercado/rastreador`, 2026-12-11): o grupo "Retorno
  no período" abre o painel Seus critérios, com:
  - o período ("No ano" | "12 meses", com 12 meses de padrão, lembrado);
  - "Comparar com" em fichas de alternar: Ibovespa, IBrX 100, SMLL, IDIV,
    IFIX, CDI e outro ativo da B3 pela busca (ação, unit, FII ou ETF). Escolhe-se
    uma ou mais, até 6, nunca nenhuma; a padrão da tabela leva "· padrão", e a
    escolha fica lembrada por tabela;
  - as três faixas.

  As colunas vêm logo depois de Preço:
  - "Valorização" (só o preço) e "Retorno total" (proventos reinvestidos na
    data ex), em % com 2 casas;
  - "Contra o Ibovespa", em p.p. com 2 casas. Com várias referências, é a
    diferença para a maior, com "a maior de N" embaixo do nome.

  O resto:
  - linha que foge da janela leva a data escrita sob o número ("desde
    23/12/2025"), sem botão;
  - o Preço cujo fechamento ficou mais de 5 pregões atrás do pregão da tabela
    (`stale_price`, contados pelo calendário da B3) leva, sob o número, o
    relógio e a data escrita ("preço de 19/11"), na tinta de apoio, nunca só a
    cor; tocar, focar ou passar o mouse abre o porquê (o último fechamento do
    lote padrão é daquele dia; o preço e os indicadores que usam o preço são
    dele). É botão porque o papel com preço antigo é raro: não vira fila de
    paradas de teclado;
  - o subtítulo diz a janela, o retorno de cada referência e quantos ficaram
    acima e abaixo;
  - o papel de referência continua na lista, com "· referência"; com faixa
    na Contra (mínimo ou máximo), ele sai do resultado e da contagem (a
    diferença dele para si mesmo é zero e não responde "quem ficou acima");
  - nenhuma cor de bom ou ruim; as palavras são "acima" e "abaixo";
  - "Limpar os critérios" não mexe em período nem em referência, e o filtro
    guardado guarda e aplica os dois;
  - o índice vale por qualquer nome que o servidor aceita (`IBrX`, `ibrx_100`,
    `Small Caps`; a mesma lista e a mesma dobra de `ReferenceIndex::from_name`,
    conferidas por teste): o filtro guardado pelo assistente vira a ficha do
    índice, nunca um ticker;
  - a escolha que o servidor recusa (a referência sem número ou um dado
    inválido na comparação) volta ao que a tabela mostra, com a frase, e os
    controles seguem vivos.

  A tabela das ações cabe a partir de 1920 px. Abaixo disso, ela rola de lado
  com o Ativo preso, a borda avisa que há mais e a rolagem fica ao alcance sem
  descer até o fim.
- **Siglas no rastreador**: cada indicador tem o seu termo do glossário
  (`INDICATOR[…].term`). O nome por extenso do critério ("Preço sobre lucro
  (P/L)") e o cabeçalho curto ("P/L") são o `Term`; o termo marca uma vez por
  bloco (a "Margem EBITDA" ao lado da "Margem líquida" não repete a explicação;
  `marked`). Com o nome virando `Term`, a **seta ao lado é o botão de ordenar**
  ("Ordenar por Preço sobre lucro (P/L)", 24 px): um botão não vai dentro do
  outro. Os cabeçalhos curtos não têm ponto de abreviação ("Margem líquida",
  "Dívida/patrimônio", "Receita 5 anos", "Valor de mercado") e quebram em duas
  linhas.
- **Seguidos** (`#/mercado/seguidos`): busca para seguir e a tabela (preço com o dia
  dele, variação do dia com `Delta` neutro, DY, P/L ou P/VP com o nome escrito
  na célula, liquidez, "Deixar de seguir").
  - **O resumo diz o dia** e conta só quem tem preço dele, pela regra do Início
    (`followsDay` e `dayMoment`, § 0), e nomeia os outros: "Você segue 12 ativos: 7
    subiram e 4 caíram no pregão de sexta, 18/12. Sem preço de sexta, 18/12: HOLD4."
    Com o pregão aberto, "7 sobem e 5 caem hoje". Quem tem preço do dia e nenhum
    fechamento antes dele também é nomeado ("Sem fechamento anterior: NOVA3."). A conta
    fecha: os que se mexeram, os estáveis e os nomeados dão o total. De quatro nomes em
    diante, só quantos são: a tabela tem o dia de cada um.
  - **O rótulo do preço conta a mesma história** (`priceLabel`): "ao vivo" só com o
    pregão aberto e o preço de hoje; fora disso, "fech. 16/12". Sem o relógio do
    servidor, "preço de 16/12". O `source` da API não decide: ela manda `live` também
    para a cotação de dias atrás.
- **Página do ativo**: logo de 56 px no cabeçalho, eyebrow com tipo, setor e
  segmento; resumo "FORT3 está a R$ 42,00 (…), +5,00% sobre o fechamento de
  …"; ações Seguir/Seguindo (`aria-pressed`), Adicionar à carteira (ou "Na sua
  carteira"), Comparar; faixa de números (preço, o movimento do último
  pregão com o caminho para a seção dele, § 16, DY, P/L, P/VP, liquidez e, por
  último, o nível do Selo Prumo com o caminho para a dele, § 15).
  Nunca "comprar".
- **A ordem, do resumo para o detalhe** (`ativo/designer.md` §1): faixa de
  números, o índice **Nesta página** (`PageIndex`, botões que levam à seção e
  põem o foco nela), **A empresa** (ou **O fundo**) ao lado de **Referências
  de preço** (empilham abaixo de ~60rem), **Movimento do preço** (§ 16), **Selo
  Prumo** (§ 15), Seus critérios, Indicadores, Histórico anual, Proventos, Notícias, Imóveis (FII) e Rentabilidade. Nos EUA:
  A empresa, Referências, Movimento do preço (por que fica de fora), Seus critérios,
  Fundamentos, Proventos, Histórico e Rentabilidade. Setor e segmento saíram dos indicadores: estão na
  classificação de A empresa. A primeira dobra faz até cinco pedidos (ativo,
  cadastro, referências, selo e o índice de logos); as seções de baixo montam perto
  da tela (`NearViewport`, com a altura reservada) e o índice monta a que falta
  antes de saltar.
- **A empresa / O fundo** (`ProfilePanel.tsx`, textos em `profileText.ts`):
  lista de definição em duas colunas (`.asset-facts`); CNPJ e site ocupam a
  linha. O CNPJ em mono com "Copiar CNPJ" (a confirmação aparece no botão e no
  leitor de tela, sem toast). O segmento de listagem é selo neutro com a frase
  das regras à vista, sem juízo. O painel só fala da empresa quando a fonte foi
  lida; sem leitura, ele fala da leitura. Fato vazio fica com o rótulo, no
  mesmo lugar e na mesma tinta atenuada, e diz o estado: "Não informado pela
  B3" (`found` ou `missing`), "Ainda não lido na B3" (`pending`) ou "Não lido na
  B3" (`failed`, `disabled` ou estado desconhecido); o mesmo para a CVM, a SEC e
  o Yahoo. O porquê e o que acontece em seguida aparecem uma vez, no aviso do
  topo, em texto neutro: "A leitura do cadastro de FORT3 na B3 falhou. O Prumo
  tenta de novo sozinho, de hora em hora." Se há fatos, a tela mostra os fatos:
  o esqueleto e o erro só aparecem sem nada para mostrar. "Tentar de novo" só
  onde pedir faz algo: no erro da consulta e quando a espera de três minutos
  acaba sem a leitura; ao tocar, o foco vai para o painel. O aviso mora num
  `<output>` só, montado do carregamento ao fim, para o leitor de tela ouvir a
  troca; vazio, não ocupa espaço. O rodapé diz a fonte e a data do que foi lido.
  Nos EUA, a descrição do Yahoo vem rotulada e com `lang="en"`.
- **Referências de preço** (`ReferencesPanel.tsx`, textos em
  `referencesText.ts`): o título é a conclusão com o preço como sujeito
  ("FORT3 está 18,3% acima do Bazin e 6,1% abaixo do Graham"; uma casa;
  "no valor" abaixo de 0,05%). Aviso fixo em superfície ("Referência pública,
  não é recomendação"). A régua (`PriceRefScale`) é uma barra do zero até o
  preço com um traço por referência e rótulo direto; rótulos que se encostam
  sobem para a segunda faixa. Cada método mostra o valor, a distância com seta
  e palavra, e a conta aberta (Bazin: as cinco janelas em `DividendWindows`,
  rotuladas pelo mês em que terminam, "dez/22", com a unidade na legenda;
  Graham: LPA, VPA e a raiz; FII: VP com o P/VP e Rendimento com o alvo do
  tipo). Sem valor, a linha fica com o porquê e o número que causou o "não"
  ("LPA de −R$ 0,42"); sem nenhuma, a régua sai. Nos EUA, os valores em US$
  com "≈ R$" embaixo e o rendimento-alvo próprio dos EUA (3% padrão, em
  Ajustes › Análise); no REIT, "Graham não vale para REIT". A linha do teto
  fecha o painel: só para ativo da carteira, "Mudar o teto" abre a mesma folha
  da Análise; fora da carteira, a frase diz que o teto é escolha da pessoa; nos
  EUA o teto é valor próprio e o link leva à folha do ativo. Quando o teto de
  agora foi escolhido pelo assistente (a `set_ceiling` mais nova do ativo nessa
  carteira, nem desfeita nem superada), a linha ganha o rastro "Escolhido
  [via MCP · Claude] · 10/12/2026 11:32" em `--text-subtle`, entre o texto e o
  botão, cada parte inteira numa linha a 390 px. Sem Desfazer ali (o da faixa
  basta), e nunca na visão "Todas" nem no teto que entrou junto com o ativo.
  `?secao=referencias-de-preco` leva direto à seção (o link que o assistente
  devolve).
- **O que o assistente mudou aqui** (`AssistantChangesNotice.tsx`, mcp2 § 3.2):
  logo abaixo do cabeçalho (na B3, depois do erro do Seguir e antes da
  recuperação judicial e da faixa de números; nos EUA, antes da faixa de
  números), a superfície do aviso do lote (tingida de informação, nunca de
  alerta) com o ícone uma vez e uma linha por mudança dos últimos 7 dias que
  ainda vale, da mais nova: "O assistente adicionou FORT3 à carteira
  Aposentadoria em … [via MCP · Claude]", o detalhe atenuado embaixo ("100
  ações · PM R$ 38,50 · teto pelo Bazin" ou "Valor próprio · R$ 92,00 →
  **Rendimento**") e "Desfazer" neutro de 36 px. Só a frase é região viva
  (`<output>`). Desfazer a entrada na carteira pede confirmação na linha
  ("Remover da carteira", o vermelho da remoção do app); os outros desfazem no
  toque. Desfeita, a linha fica com a frase do retorno, um tom abaixo, até sair
  da página, e a página se refaz (Seguir, Adicionar à carteira, o teto de
  antes). Bloqueada, o motivo em texto atenuado com o caminho ("Abrir na
  Carteira", "Abrir Seguidos"). A de uma versão mais nova do Prumo diz "O
  assistente fez uma mudança em FORT3 em …, por uma versão mais nova do
  Prumo", sem detalhe e sem Desfazer, com o motivo. Sem nenhuma, ou com o
  pedido falhando, a faixa não existe. Abaixo de ~26 rem de largura, o Desfazer desce para depois do
  detalhe (consulta de contêiner).
- **Página do ativo e seções da folha**: indicadores e fundamentos, histórico
  anual (com o desconto de holding), proventos (meses em que costuma pagar e,
  no FII, o número mágico), notícias e, no FII, os imóveis, na mesma ordem nas
  duas. A página fecha com a rentabilidade comparada, que a folha não tem.
- **Papel dos EUA** (`UsAssetScreen`, o endereço que não é ticker da B3): o
  preço em dólar com o valor em reais na faixa de números ("Em reais", com o
  câmbio e a hora), a seção Fundamentos da SEC (valores com "US$", o valor de
  mercado com "≈ R$" embaixo; no REIT, o bloco do FFO primeiro, com "Como ler" e
  "O seu número" por `ffoStory`, e o P/L rotulado "(contexto)"), o histórico
  anual (com as linhas de caixa e acionistas; no REIT, abre no FFO), os meses em
  que costuma pagar e a rentabilidade. FFO, AFFO, P/FFO, FCF e shareholder yield
  levam `Term`. Dólar passa pela máscara do olho (`US$ ••••`, `lib/currency.ts`).
- **"—" com o motivo no lugar**: nos blocos de indicadores (Indicadores,
  Fundamentos, a linha aberta do FII), o número que falta leva um ⓘ com o
  porquê ("Por que o ROE está sem número"), que abre no toque e no teclado; a
  nota sobre o "—" saiu do subtítulo. Nas tabelas longas (histórico anual,
  rastreador), o "—" segue com o motivo no cursor e no leitor de tela, para a
  tabela não virar uma fila de botões.
- **Histórico anual sem rolar de lado**: os anos que não cabem na largura descem
  para um segundo bloco com os mesmos indicadores ("de 2025 a 2018", "de 2017 a
  2010"; `yearBlocks`, no máximo dois blocos de tamanho igual). Em 1440 não rola;
  no celular e na folha, cada bloco ainda rola por dentro com o nome preso, bem
  menos que a tabela inteira (1.542 → 734 px no celular). As siglas das linhas
  (P/L, ROE, margem, EV/EBIT) marcam no primeiro bloco.
- R$ passa por `useMoney()` em tudo: tabelas, resumo, faixa de números e
  leitor de tela (o campo de filtro mostra o que a pessoa digitou).

### 5.4 Página do ativo › Seus critérios: responder fora da carteira

O painel "Seus critérios" da Página do ativo (B3 e papel dos EUA) lê só
`GET /market/assets/{símbolo}/answers` (`features/answers/`). Texto em
`answersStory.ts`; o fluxo de gravar, desfazer e refazer em `useAnswerFlow.ts`.

- **Fora da carteira** (seguido ou na lista de estudo): título-conclusão
  ("5 de 8 perguntas respondidas (3 por você, 2 pelo dado): 4 sim e 1 não."), a
  régua de traços com a nota até agora e a parte calculável, o aviso de quem
  está fora da carteira, o aviso do lote do assistente quando houver, o filtro
  "Todas · N | Faltam · M" (lembrado) e a lista. Cada pergunta é uma linha com
  o par Sim/Não à esquerda (132 px; tocar o ativo limpa) e, à direita, o
  enunciado e o rastro: "Sua resposta · via MCP · Claude · 09/12 18:36 ·
  Desfazer", o motivo do assistente entre aspas, a linha do dado ("Pelo dado:
  Sim — ROE médio…" ou "Só você responde.") e a divergência com "Usar o dado".
  Grava no toque; o anel "Gravando…" só aparece depois de 300 ms; a falha fica
  na linha com "Tentar de novo"; o Desfazer de uma resposta vira "Desfeito ·
  Refazer" ali mesmo. Duas colunas a partir de 30 rem por coluna.
- **Responder segue o ativo**: a primeira resposta de um ativo não seguido o
  segue, com o aviso e o toast ("ALFA4 entrou nos seus seguidos."). Deixar de seguir com
  respostas diz que elas ficam guardadas.
- **Histórico** ("Mudanças nas suas respostas · N"): por lote, com hora, origem
  (na tela, via MCP e o nome), "na carteira" quando foi lá, a contagem e
  "Desfazer as N" ou "Refazer"; cada mudança "“enunciado”: antes → **depois**".
  Limpar tudo pede confirmação na própria linha.
- **Lote do assistente**: aviso em superfície tingida de informação com ícone de
  histórico, "O assistente respondeu N perguntas de X em … via MCP · Claude" e
  "Desfazer as N" (botão neutro). As linhas do lote piscam uma vez por sessão
  (opacidade, 1,6 s, nunca com menos movimento). Desfeito, o aviso diz o que
  voltou e oferece "Refazer".
- **Na carteira**: o painel diz que as respostas moram na aba Nota (link
  "Abrir na aba Nota") e repete ali o aviso do lote e o histórico. Na aba Nota
  da folha, cada resposta do assistente leva a etiqueta "via MCP · nome" e o
  aviso do lote fica sobre o checklist; o Desfazer espera enquanto houver
  resposta mudada no rascunho ("Salve ou desfaça as respostas mudadas antes de
  desfazer as do assistente.").
- **Coluna Questionário** em Seguidos e na lista de estudo dos EUA: "5 de 8" com
  barra fina neutra (link para a Página do ativo) e o detalhe embaixo ("via MCP
  09/12", "nenhuma resposta"); na carteira, "na carteira: aba Nota".
- **Coluna Nota**, ao lado, nas mesmas duas listas: a nota do questionário com o
  nome e o número da Página do ativo. Com todas respondidas, "nota completa +6";
  com parte, "nota até agora +2" e embaixo "pode ir de −4 a +8 com as 6 que
  faltam"; sem nenhuma resposta, "sem respostas" escrito (nunca um "+0" que não
  é nota); na carteira, o link "ver na aba Nota". Só texto e sinal, sem cor de
  bom ou ruim. O ⓘ do cabeçalho diz de onde vem o número (sins menos nãos das
  respondidas, por você ou pelo dado público; a mesma da página do ativo).
  Ordena pela nota; quem está sem respostas (ou na carteira) vai para o fim nos
  dois sentidos.
- **Cadastrar leva as respostas**: em Adicionar ativo, com respostas de estudo
  do símbolo digitado, o interruptor "Levar as minhas N respostas do
  questionário" (ligado) manda `bring_study_answers`; o toast diz quantas foram.

### 5. Análise (tela de topo) e suas regras (seção de Ajustes)

A Análise (`#/analise`) fica na barra principal, entre Desempenho e Ajustes. Ela
evoluiu a antiga "Saúde da carteira": as sete regras de antes entram nas
dimensões certas e as regras são da pessoa, que as configura em **Ajustes,
Análise** (`#/ajustes/analise`). O endereço antigo `#/ajustes/saude` continua
abrindo a seção nova (`LEGACY_SECTIONS` em `lib/route.ts`). Pontuação simples e
à mostra, nunca uma nota de marca: o percentual das regras ligadas, com dado,
que estão ok, e o número exato ao lado.

Na tela (`AnalysisScreen`, `<Page>`), de cima para baixo (o desenho e as
medidas estão em [layout.md](layout.md) § 7.5):

- **Cabeçalho**: o título é a pergunta da área ("A carteira está dentro das
  suas regras?") e o `summary`, a resposta (`analysisAnswer`: "13 das 26
  regras medidas passaram do seu limite: 6 em Diversificação."; "Está: as 26
  regras medidas estão dentro dos seus limites."; sem o que medir, diz isso). O
  ⓘ explica a tela; à direita, "Como ler" e **Ajustar as regras**. Referências
  de preço e Resultados trimestrais são as outras páginas da área (abas).
- **Proventos, não Dividendos**: a dimensão de renda se chama "Proventos", como
  no resto do app (dividendos, JCP e rendimentos).
- **Primeira dobra.** À esquerda, o **veredito** (`role="status"`), que é a
  resposta da tela: o prumo parado e "Nenhum ponto a ver" quando está tudo
  dentro dos limites; "N pontos a ver" com onde está a maior parte e de quantas
  regras medidas eles saíram ("6 em Diversificação; 13 das 26 regras medidas
  passaram do limite.", `features/analysis/analysisStory.ts`); ou
  "Ainda sem o que medir". Nunca "tudo certo" quando não há o que medir. Logo abaixo, no mesmo cartão, o **perfil de
  risco** compacto: duas barras finas, **Agora** e **Suas metas**, renda fixa de
  um lado (**listrada**) e renda variável do outro (lisa), as duas no cinza de
  contexto (nenhuma das duas é "a mensagem"), com o rótulo (Conservador,
  Moderado, Arrojado) e os dois percentuais **escritos**. A barra é `role="img"`
  com a descrição completa. Embaixo, a diferença em p.p. e o link "Ver por
  classe na Carteira"; os limiares do Prumo (30% e 70% de renda variável) ficam
  no ⓘ. Sem ativos ou sem metas, diz o que falta.
  O cartão do veredito traz o número em destaque ("13 pontos a ver"); a frase
  com a conta é a do cabeçalho. Sem o que medir, ele diz o que fazer, com os
  links ("Cadastre ativos", "defina as metas"). O perfil leva o "como ler" (o
  que mede, os limiares de 30% e 70% como nome da mistura, não juízo) e o "p.p."
  marcado.
  À direita, as **quatro pontuações** (`DimensionScores`: Diversificação,
  Proventos, Rentabilidade, Qualidade dos ativos), em 2 × 2 na tela larga e
  lado a lado no iPad em pé: a **pontuação em número grande** ("62,5%"), o selo
  "N a ver" (ou "Tudo ok"), uma barra `role="meter"` neutra (pontuação não é
  dinheiro: o selo diz o estado) e o número exato ("5 de 8 regras ok · 2 regras
  sem dado, fora da conta"). O cartão inteiro é um botão
  ("Ver as regras de Proventos") que leva até a tabela da dimensão e põe o
  foco nela. Embaixo das quatro, o "como ler" das pontuações: "O seu número" é
  a dimensão com a menor pontuação (`scoresReading`), e a escala diz que regra
  sem dado não conta como falha e que não é nota da carteira.
- **As regras de cada dimensão, todas à vista, agrupadas pelo estado**
  (revisão de usabilidade, F4): uma tabela por grupo — **Pontos a ver · 6**,
  **Ok · 3**, **Sem dado · 1**, **Desligada · 1** —, com o estado no título do
  grupo e no nome da tabela ("Pontos a ver em Diversificação: 6"), em vez de um
  selo igual em cada linha: a coluna "Estado" saiu. Nada recolhido: as regras ok,
  sem dado e desligadas, que ficavam num recolher, ficam abertas embaixo dos
  pontos a ver. As tabelas do painel têm as mesmas larguras de coluna e o nome
  das colunas só no primeiro grupo. A coluna "O que fazer" virou **"Onde ver"**
  (o link é para a tela que mostra o dado; o texto inteiro continua no ⓘ). As
  siglas das frases das regras (ROE, P/VP, FIIs, volatilidade) marcam uma vez
  por dimensão (`TermText`). O desenho anterior, abaixo, fica como registro.
- **Uma tabela por dimensão** (`DimensionCard` + `RuleTable`, sobre a
  `DataTable`). O cabeçalho repete a pontuação ("3 de 9 regras ok 33,3%") e o
  ⓘ diz o que a dimensão mede. À vista ficam **só os pontos a ver**, uma linha
  por regra: a frase com o limite da pessoa ("Pelo menos 10% da carteira no
  exterior"), o **estado** (`StatusPill`: texto e ícone; Ponto a ver / Ok / Sem
  dado / Desligada), o **diagnóstico** em uma linha (a conta: "0% da carteira
  está no exterior."), **Agora** (com a barra fina do limite nas regras de teto
  em percentual), o **Limite** com o sentido escrito ("máx. 15%", "mín. 10%" ou
  o índice, "CDI 13,20%") e **O que fazer**: o link para a tela certa à vista e
  o texto inteiro — aportar (valor em reais) ou olhar uma tela do Prumo, nunca
  vender nem citar ativo de fora — no ⓘ da linha. As sete regras originais
  listam os **achados** no diagnóstico, um por linha, com o ícone dos ativos
  citados ("Tesouro IPCA+ 2035 é 70,76% da carteira", "Ações Nacionais tem 1
  ativo"); o "o que fazer" de cada achado fica no mesmo ⓘ. As regras **ok, sem
  dado e desligadas** ficam num recolher no fim ("3 regras ok · 1 sem dado"),
  na mesma tabela; "Sem dado" diz o motivo e **não** é aviso; "Desligada" diz
  que não entra na pontuação. Sem nenhum ponto a ver, a dimensão diz isso.
  No iPad em pé cada regra vira duas linhas (frase, estado e números em cima;
  diagnóstico e o que fazer embaixo) e, no celular, um bloco com a frase em
  cima.
- **Qualidade dos ativos**: uma dimensão como as outras. Cada regra diz
  "Entraram na conta 1 de 2 ativos. Abaixo do critério: FRAC3." — quem não tem
  o dado fica fora e aparece como "Sem dado", com o motivo (banco sem dívida,
  fundo de papel sem vacância). O "o que fazer" manda olhar a folha do ativo, em
  Fundamentos, e diz que o Prumo não manda vender.
- **Pontos de atenção dos ativos** e **Destaques de 12 meses**, lado a lado.
  Pontos de atenção (`AttentionCard`): uma lista por ativo, com o ícone dele e
  frases curtas e factuais ("ROE de 4,12%, abaixo de 10%", "Provento de 12
  meses caiu 22,50% em relação aos 12 meses anteriores"), cada uma com o ícone
  de alerta (o texto diz tudo). Sem ponto, "Nenhum ponto de atenção nos N ativos
  com fundamentos"; sem nenhum ativo avaliado, "Ainda sem dados de
  fundamentos", nunca "tudo certo". Rodapé de uma linha: quantos foram
  avaliados, quantos esperam a CVM e "não são recomendação". Destaques: duas
  medidas (preço em 12 meses e rentabilidade desde a compra), cada uma com
  "Mais subiram" e "Mais caíram" (até 3), o ícone, o nome e a variação **com
  sinal** (+18,40%, −12,80%); como cada medida é tirada fica no ⓘ.
- **Referências de preço** — página própria, **Análise › Referências de
  preço** (`#/analise/referencias`, `ReferencesScreen`): o título é a pergunta
  ("Que referências de preço os seus ativos têm?"), o resumo conta os ativos e
  os tetos escolhidos (`referencesSummary`), "Como ler" no cabeçalho e, no fim
  do painel, o "como ler" (O seu número: quantas referências têm valor hoje;
  "referência pública, não recomendação"). A tabela e a escolha do teto não
  mudaram (o teto é escolha da pessoa). Sem ação nem FII, o painel diz isso com
  o link "Adicionar um ativo na Carteira". O `ReferencesCard`: o aviso fixo (`role="note"`)
  "Referência pública, não é recomendação: não diz se o ativo está barato, caro
  ou se vale comprar", em uma linha, na própria linha do título (entre o ⓘ e o
  link; quebra para baixo quando a largura não comporta); as fórmulas (com o
  rendimento-alvo, o juro real e o CDI de hoje, com data e título) no ⓘ do
  título e "Mudar o rendimento-alvo e os prêmios" à direita. Duas **tabelas
  compactas** (linhas de 44 px, com o "Teto ▾" dentro), o grupo no cabeçalho da
  primeira coluna ("Ações", "FIIs"; a legenda da tabela fica para o leitor de
  tela):
  - **Ações**: Ativo, **Bazin** (a média de dividendos no ⓘ da célula),
    **Graham**, **Pelas duas** (o menor, ou o que existir; no mesmo tom das
    outras colunas, nunca destacado como "o preço certo"), **Seu teto**,
    **Hoje** e "Teto ▾".
  - **FIIs**: Ativo, **Tipo** (Tijolo, Papel, Híbrido, Fundo de fundos ou "Sem
    tipo"), **VP**, **Rendimento** (a conta de verdade no ⓘ: "Tijolo: alvo do
    tijolo 7,12% + 2,5 p.p. = 9,62%; proventos 12m R$ 13,20 ÷ 9,62% =
    R$ 137,21"; no híbrido, "60% tijolo (9,62%) + 40% papel (13,07%) = 11,00%";
    no fundo de fundos, a média e o porquê), **Pelas duas**, **Seu teto**,
    **Hoje** e "Teto ▾". O nome do FII é um botão que abre, logo abaixo, a
    **linha dos indicadores** (P/VP com a régua marcada em 1, rendimento de 12
    meses com o CDI líquido e o juro real em texto menor ao lado, caixa,
    liquidez média de 30 e 90 pregões, CAGR de proventos e da cota em 3 e 5
    anos), na mesma grade afundada da folha do ativo; fechada por padrão.
  - **Régua do P/VP** (`PriceToBook`): 64 px de trilho, traço em 1 no meio,
    ponto no valor (para na ponta abaixo de 0,5 ou acima de 1,5); só posição,
    sem verde nem vermelho, e o texto ("12% abaixo do valor patrimonial") no
    `aria-label`. O mesmo componente na folha do ativo.
  - **Seu teto**: o valor de hoje com o método embaixo em versalete ("R$ 9,50 ·
    GRAHAM", "VALOR PRÓPRIO") ou "Sem teto"; método sem valor diz "Graham: sem
    valor" com o motivo no ⓘ.
  - **"Teto ▾"** (nome acessível "Escolher o teto de ITSA4") abre uma folha
    pequena com o grupo de rádio (`fieldset` com legenda, foco visível, 44 px por
    opção): **Sem teto**, cada método com o valor de hoje e o chip ✓ aprova / ✗
    não aprova contra o preço de hoje (a explicação no ⓘ de cada um; o chip é
    leve, sem fundo nem borda de cor, e só o ícone leva o tom: ele não pesa mais
    que o nome do método), e **Valor próprio** (o campo abre ao escolher). O que está gravado vem marcado; nada
    vem pré-escolhido. **Confirmar** grava (`PATCH`); "Sem teto" tira o teto;
    confirmar sem mudar não grava. Método sem valor pode ser escolhido, com o
    aviso de que o ativo fica fora do aporte até ele voltar a ter valor.
  - Célula sem valor mostra "—" e diz o motivo ao leitor de tela. Nada de
    "oportunidade", "compre", "preço justo", "barato/caro" ou "upside".
- **De onde vêm os dados**, aberto no fim (painel compacto): a fonte de setor de cada classe,
  de quando é, se a última busca falhou (a falha aparece no subtítulo:
  "1 fonte falhou"), quantos ativos ficaram sem setor e por que os EUA não têm
  setor.

Em **Ajustes, Análise** (`AnalysisSettings`, `<Page>`), as dimensões em duas
colunas (Diversificação, Dividendos e o rendimento-alvo do Bazin à esquerda;
Rentabilidade e Qualidade à direita; uma coluna no celular), um painel por
dimensão com uma linha por regra: a frase corrida com o campo do limite no
meio ("Nenhum ativo acima de [15] % da carteira"), só nas regras com limite
editável, o porquê no ⓘ colado na frase e o interruptor à direita. "Voltar
para 60%" aparece quando o limite não é o de fábrica. A **barra de salvar**
(`components/SaveBar.tsx`) fica **presa embaixo** da janela o tempo todo, como o
rodapé da folha do ativo (no celular, acima da barra de áreas), com a contagem
do que mudou ("2 mudanças por salvar": uma regra conta uma vez, mesmo com ligar
e limite; o Bazin e cada prêmio contam à parte, `countChanges`) e, quando o
botão está apagado, o motivo ("Nenhuma mudança por salvar." ou "Corrija 1 campo
para salvar."). **Salvar regras** é o botão principal da tela e só habilita com
mudança válida; "Descartar mudanças" só aparece com o que descartar. O erro de
um limite aparece na própria linha (`role="alert"`, `aria-invalid`). As siglas
da frase (ROE, P/VP, EBITDA, FII, CDI…) levam `Term` **só na sigla**
(`TermText`), uma vez por painel; o campo do Bazin e dos prêmios é nomeado por
`aria-labelledby` (um botão de termo dentro de `<label>` não é HTML válido). A Qualidade tem as suas oito regras (a de
recuperação judicial só liga e desliga). Um painel à parte, **Referências de
preço**, guarda o **rendimento-alvo do Bazin** (% ao ano) e os **prêmios dos
FIIs** (tijolo, sobre o juro real; papel, sobre o CDI líquido; em p.p., de 0 a
20, com "Voltar para 2,5 p.p." quando não é o de fábrica). O ⓘ de cada prêmio
mostra o alvo de hoje ("7,12% + 2,5 p.p. = 9,62%"), e uma linha embaixo diz as
taxas de hoje com data e fonte ("juro real 7,12% em 19/11/2026 (Tesouro IPCA+
com Juros Semestrais 2037)", "CDI de 12 meses 14,20% até 18/11/2026, 12,07%
depois dos 15% de IR"); sem elas, que ainda não chegaram.

Na **Carteira**:

- Na faixa do topo, o cartão **Análise** ("3 pontos a ver", "Nenhum ponto a
  ver" ou "Ainda sem o que medir") com o link "Ver análise" para `#/analise`; os
  dois primeiros pontos, com o número de agora e "e mais N", moram no ⓘ. Junto
  com o "Abaixo do ideal", são os dois resumos do topo: o do ideal diz onde
  aportar, o da análise diz o que passou do limite. Some se a análise não
  carrega, para nunca atrapalhar a carteira.
- No painel lateral, uma **rosca por setor** de **Ações Nacionais** e de
  **Fundos Imobiliários** (por tipo de fundo nos FIIs) com a lista ao lado: nome e fatia sempre
  escritos; a cor só ajuda a achar. Sete setores têm cor; o resto vira "Outros
  setores", e o que a fonte não conhece vira "Sem setor" (cinza). Se a fonte
  nunca respondeu, uma linha diz isso no lugar da rosca.

Com o **olho fechado**, todo valor em reais da Análise vira `R$ ••••` (por
`useMoney()`, também para o leitor de tela e para a folha de confirmação): o
aporte sugerido (no ⓘ do "o que fazer"), o que o pagador pagou, a renda de 12
meses e a base do yield (o valor das ações e FIIs), o Bazin e a média de
dividendos do ⓘ, o Graham, o VP, o Rendimento (na conta do ⓘ, os proventos e o
resultado; os percentuais do alvo ficam), o "pelas duas", o teto, o preço de
hoje e os valores da escolha do teto (cujos nomes acessíveis não levam valor). Percentuais, contagens,
limites, o perfil e os destaques são percentuais e ficam à vista. O título do
Tesouro Direto (renda fixa) não tem setor e aparece nos achados pelo nome
("Tesouro IPCA+ 2035"), não pela chave `TD-…`.

A paleta de categorias (`--cat-1` a `--cat-7`, `--cat-other`, `--cat-none`),
usada nos setores e nos pagadores da Renda, tem tom próprio nos dois temas e
fica em `styles/tokens.css`;
todos passam de 3:1 sobre o fundo (elementos gráficos), e o texto de cada fatia
está na lista. O resto da Análise mora em `styles/analysis.css`.

### 5.2 Análise › Resultados trimestrais

`#/analise/resultados`, página da área Análise. Método em
[resultados.md](resultados.md). O título é a pergunta ("Como foi o último
trimestre das suas empresas?") e o resumo, a resposta (`resultsSummary`); "Como
ler" no cabeçalho. O painel do trimestre ganhou o subtítulo com "a/a" e "t/t"
explicados (o termo do glossário "a/a e t/t") e a margem líquida marcada no
cabeçalho; as bolhas, o "como ler" (O seu número: onde caiu a empresa que mais
pesa, `bubblesReading`). Layout denso (`<Page>`); de cima para baixo:

- **Cabeçalho**: eyebrow "Análise", título, ⓘ e o link **Voltar à análise**.
  Sob o título, a resposta da tela ("No trimestre mais novo, 4 de 5 empresas
  aumentaram lucro e receita contra um ano antes; VARE3 saiu do prejuízo.";
  `features/results/resultsStory.ts`).
- **O trimestre mais novo** (`Panel flush` + `DataTable`), uma linha por
  empresa, da que mais pesa na carteira para a que menos: empresa (ticker e
  nome), trimestre ("3º tri 2026"; fora do ano civil, "jul–set/2026") com
  "entregue em 09/11/2026" embaixo, receita, a variação da receita, lucro
  líquido, a variação do lucro e a margem com os pontos contra um ano antes.
  Cada variação é uma etiqueta com "a/a" ou "t/t" pequeno na frente, a seta e o
  texto: `+25,0%`, ou **"saiu do prejuízo"**, "entrou no prejuízo", "prejuízo
  menor/maior" — nunca percentual sobre base negativa. Verde e vermelho só
  reforçam; o texto diz o sentido. Em banco a receita vem com "resultado bruto da
  intermediação" escrito embaixo; a margem de banco, seguradora e holding é
  "não se aplica" com um ⓘ que diz por quê. No celular a tabela empilha.
- **Lucro × receita** (2/3 da largura): o título é a conclusão ("4 de 5
  empresas aumentaram lucro e receita contra um ano antes") e o subtítulo diz
  o que se mede. As bolhas em SVG, x = variação do lucro, y = variação da
  receita, tamanho = peso na carteira, com o zero marcado nos dois eixos,
  marcas redondas (`niceScale`), rótulos "lucro →" e "↑ receita" e o nome de
  cada bolha pelo mesmo arranjo do risco × retorno (`features/risk/labels.ts`:
  o maior peso escolhe primeiro; quem não cabe fica sem nome à vista). As
  bolhas são cinza; as do canto de cima à direita (lucro e receita subiram,
  as que o título conta) levam a cor de destaque, e o canto tem um fundo leve
  (o que ele quer dizer está no ⓘ: um rótulo dentro do desenho encavalava com
  o nome da bolha mais alta no celular). Um
  segmentado alterna **Ano anterior** / **Trimestre anterior** (as bolhas
  deslizam com `SPRING.value`). Embaixo, a linha "Fora do gráfico: VARE3 (lucro:
  saiu do prejuízo)". Tabela escondida para o leitor de tela.
- **Oito trimestres** (1/3): o título conta em quantas empresas o trimestre
  mais novo teve o maior lucro ("4 de 5 com o maior lucro no trimestre mais
  novo"), e o subtítulo diz o período ("Lucro líquido por trimestre, de 4T24 a
  3T26"). Um cartão afundado por empresa, só com o ticker, e barras pequenas do
  lucro (`MiniBars`): lucro sobe da linha do zero, cinza, com o trimestre mais
  novo no dourado de destaque; prejuízo desce, vermelho **e listrado**; o
  rótulo do primeiro e do último trimestre embaixo; o número de cada barra no
  `title` e no nome acessível.
- **FIIs mês a mês** (`DataTable`): fundo, mês do informe, rendimento do mês
  sobre o valor patrimonial, a média do período, o valor patrimonial por cota e
  as barras dos 12 meses (cinza, o mais novo em destaque; mês sem informe ou
  com número impossível como uma marca baixa e vazada, com o motivo no `title`). O ⓘ diz o que o informe mensal não tem (resultado do
  fundo, rendimento em reais) e onde está.
- **Rodapé**: "N ativos sem resultados", aberto, com o motivo de cada um (ETF, BDR, sem código CVM) e a
  fonte com a data da conferência.

Com o olho fechado, receita, lucro e valor patrimonial (na célula, no `title`
das barras e no nome acessível) viram `R$ ••••`; variações, margens e pesos
ficam. Estilo em `features/results/results.css`. Medida (demonstração, tema
escuro e claro): 1440×900 em 1,48 tela, iPad 1024 em 1,21, celular 390 em 3,86
(a resposta no topo e os subtítulos dos dois gráficos), sem rolagem lateral nem
bloco que role de lado.

### 6. Desempenho

Na barra principal, depois de Carteira.

Responde "estou ganhando do CDI?". Método e limites em
[`desempenho.md`](desempenho.md). Segue "Gráficos e números": cada painel de
gráfico tem o título-conclusão montado por uma função de
`features/performance/performanceStory.ts` (testada em cada ramo) e o
`subtitle` com o que mede.

- **Pergunta e resposta no topo** (`<Page>`, `docs/layout.md` § 7.4): o título
  é a pergunta, com o ⓘ do método; logo abaixo, no `summary`, a resposta pela
  mesma regra do gráfico do CDI (`returnAnswer`): "Em 12 meses, a carteira
  rendeu 96% do CDI: +13,95% contra +14,60%." (na queda, "a carteira caiu
  2,50%; o CDI rendeu +14,60%"; série mais nova que o período, "Desde
  27/03/2026, …"; sem dois fechamentos, nada). A resposta fica numa medida de
  leitura (até ~62 caracteres por linha). À direita, nas ações, o período
  num `Segmented` (Mês · Ano atual · 12 meses · 2 anos · 5 anos · Tudo: uma
  cápsula só, o escolhido numa superfície neutra que desliza; no celular,
  duas linhas de três) e, depois de um respiro, o botão **Como ler**
  (`HowToReadToggle`). O Risco é aba da subnavegação. O período vale para todos os
  painéis (menos o ano a ano, que é a série inteira); trocar o chip troca
  juntos a resposta, o título do gráfico e o primeiro número.
- **Um resumo só antes do primeiro gráfico** (revisão de usabilidade, fase 2):
  os sinais vitais são a resposta da tela. A faixa de seis números que vinha
  logo abaixo deles (doze caixas antes do primeiro gráfico) deixou de existir
  como bloco: cada número foi para junto do gráfico que o desenha. Nada saiu.
- **Os números da rentabilidade** (`StatStrip inset` em cima do gráfico
  "Rentabilidade contra os índices", `.return-stats`): o primeiro é **o período escolhido**, com o rótulo do chip ("Em 12
  meses", "No ano", "No mês", "Em 2 anos", "Em 5 anos"): a rentabilidade
  assinada (`+13,95%`, sem cor) e, por baixo, o `Delta` contra o CDI do mesmo
  período, "▼ 0,57% abaixo do CDI (96% do CDI)", com a diferença composta de
  `desempenho.md` calculada pela tela a partir de `GET /performance`
  (`excessOver`). Série mais nova que o período: "a série começa em
  DD/MM/AAAA" no detalhe. Ao lado, **Desde o início** (o do servidor); em
  "Tudo" os dois são o mesmo e fica um só. As datas e "o CDI rendeu +14,60%"
  ficam no ⓘ do número.
- **Os números do patrimônio**, no painel "Patrimônio × aportado", em dois
  grupos com nome (`role="group"`, o nome em sobrancelha): **Hoje**
  (**Patrimônio**, **Aplicado**, **Ganho** e **Proventos**, desde o começo: a
  ponta das duas linhas do gráfico, com o que cada um é no ⓘ) e a ponte do
  período, com o nome do período do chip (`bridgeLabel`: "Em 12 meses", "No
  mês", "Desde 27/03/2026", "Desde o começo").
- **Os dois gráficos lado a lado** (`Grid cols={2}`, uma coluna abaixo de 640
  px de conteúdo; 196 px de altura, 270 px em monitor largo): **Rentabilidade
  contra os índices** primeiro (é a pergunta da tela; no celular vem logo
  depois dos sinais vitais) e **Patrimônio × aportado** ao lado.
- **Termos** (uma marca por bloco, § "Glossário e `Term`"): o subtítulo da
  rentabilidade apresenta o **método de cotas** e cada índice do gráfico
  ("Rentabilidade acumulada pelo método de cotas, contra CDI, IPCA, Ibovespa e
  IFIX, de … a …"; a legenda é feita de botões de ligar e desligar, onde uma
  marca não cabe); o da contribuição, **Contribuição** e **pontos
  percentuais**; o dos 12 meses móveis, **12 meses móveis**. Nos sinais vitais
  o rótulo "Oscilação" passou a **Volatilidade** (o mesmo nome do Risco; o
  verbo "oscilar" fica nas frases), e os dois links do Risco abrem nele nos 12
  meses (`#/desempenho/risco?janela=12m`), a janela do número.
- **Como ler** (§ "Como ler"), no fim de dois painéis: **contribuição** ("Cada
  R$ 100,00 que estava na carteira no começo virou R$ 113,95 em 12 meses; dos
  R$ 13,95 de ganho, R$ 5,61 vieram de Renda Fixa, e Criptomoedas tirou
  R$ 0,56.", `attributionReading`: ponto percentual é exatamente isso) e **12
  meses móveis** ("Dos 13 períodos de 12 meses medidos, a carteira terminou
  acima do CDI em 9; no mais recente (dez/2025 a nov/2026), ficou 0,57% abaixo
  do CDI.", `rollingReading`; com menos de 12 períodos, só o mais recente,
  dizendo que ainda são poucos). A tabela do ano a ano é consulta e não leva.
- **Patrimônio × aportado**: o título diz o que o mercado fez com o dinheiro
  (`marketTitle`): "O mercado somou R$ 8,6 mil aos R$ 18 mil aportados em 12
  meses"; na baixa, "tirou R$ X dos R$ Y aportados"; com retirada no período,
  ", com R$ Y retirados"; sem base, "desde o começo"; mercado parado, "O
  mercado não mexeu no patrimônio". Com o olho fechado o valor e o sentido
  também são informação, e o título diz só "Patrimônio × aportado em 12
  meses". Embaixo, "Patrimônio e dinheiro aportado, em reais, de DD/MM/AAAA a
  DD/MM/AAAA". A ponte do período vem acima do gráfico numa linha só
  (`StatStrip inset`, quatro colunas iguais, ou três quando o período começa
  do zero; duas por linha no painel estreito): **Na base** (o patrimônio no
  fechamento de base, com a data; some quando o período começa do zero),
  **Aportes** (ou **Aportado**, desde o começo), **Mercado** (com sinal,
  alta/baixa; o ⓘ diz que é a distância entre as duas linhas) e **Proventos**
  (o ⓘ diz que saíram da carteira e que o reinvestido está nos aportes). O
  gráfico: o patrimônio é a linha da mensagem (dourado, traço grosso, por
  cima, sem área) e o aportado a base dela (cinza de contexto, tracejado); a
  escala **não força o zero** (a mensagem é a distância entre as duas, que no
  zero se colavam no alto do desenho), e o nome e o valor de cada linha ficam
  na ponta ("Patrimônio R$ 116,6 mil", numa coluna de rótulos mais larga, 11,5
  rem). No painel estreito, onde os rótulos da ponta saem, uma legenda embaixo
  traz o nome e o valor. O selo "Hoje é parcial" fica no cabeçalho do painel,
  e "o ponto de hoje usa o preço do momento" no ⓘ.
- **Patrimônio × aportado › Mês a mês** (visão 5 de `visoes-saude.md`, no
  seletor **Linhas | Mês a mês** do cabeçalho, ao lado do selo "Hoje é
  parcial"; chave `desempenho.patrimonio`): a ponte do período continua em
  cima, e no lugar das linhas, uma barra por mês empilhada a partir do zero —
  **aporte** em cinza, **mercado** em dourado (a mensagem: o que o dinheiro fez
  sozinho) e **proventos** em cinza listrado; o negativo (resgate maior que o
  aporte, mês de queda) vai para baixo. Um traço fino na tinta do texto liga a
  **soma de cada mês**, e a do maior mês vem escrita. Legenda embaixo (as
  partes não têm ponta para o rótulo direto), balão por mês e tabela para o
  leitor de tela, com os dias do mês incompleto. O título soma o aporte e o
  mercado e conta em quantos meses o mercado passou do aporte
  (`bridgeTitle`): "Em 12 meses, o aporte somou R$ 14 mil e o mercado somou
  R$ 8,3 mil; o mercado passou do aporte em 3 de 13 meses" ("as retiradas
  passaram dos aportes em R$ X", "o mercado tirou R$ X"). Olho fechado: o
  título diz só "Aporte, mercado e proventos, mês a mês, em 12 meses", e
  eixo, balão, valor escrito e tabela saem pela máscara, sem sinal.
- **Por classe e ano a ano** (`Grid cols="aside-main"`, alinhados no topo; uma
  coluna abaixo de 1000 px, com Por classe primeiro).
- **Por classe**: o título conta quantas classes bateram o índice delas
  (`classesTitle`), entre as que têm índice com dado, pela diferença composta:
  "2 de 3 classes renderam acima do índice delas em 12 meses" ("1 de 3 classes
  rendeu…", "As 3 classes…", "Nenhuma das 3 classes…"); com uma classe só, ela
  e o índice pelo nome ("Renda Fixa rendeu abaixo do CDI em 12 meses"); sem
  nenhuma, "Rentabilidade por classe em 12 meses". Embaixo, "Rentabilidade de
  cada classe e do índice dela, de DD/MM/AAAA a DD/MM/AAAA". A `DataTable`, do
  maior peso para o menor: classe (com "desde DD/MM" ou "até DD/MM" sob o nome
  quando entrou ou zerou no período), peso (com barra fina cinza: é
  magnitude), rentabilidade com sinal **sem cor** (o tom vai na comparação),
  **Contra o índice** (`Delta` "▲ 2,24% acima do Ibovespa (+7,42%)", verde
  acima e vermelho abaixo) e o patrimônio só na tabela larga. Os índices das
  classes de fora vão pelo nome, em reais: "S&P 500 em reais" (Ações
  Internacionais e REITs) e "Bitcoin em reais" (Criptomoedas). Eles não entram
  no gráfico de rentabilidade nem em **Comparar com**: a pergunta da tela é o
  CDI, e a escala do bitcoin achataria o desenho; por isso não têm cor própria
  (na tabela, o tom é do `Delta`). Classe sem índice (só Renda Fixa
  Internacional) diz "sem índice de referência"; índice sem dado, "Ibovespa
  sem dado no período". No painel estreito (empilhada), cada classe em duas linhas: o nome
  e a rentabilidade; embaixo, a diferença contra o índice e "Peso 41,2%".
- **Ano a ano** (substitui o "Mês a mês"): o título conta os meses acima do
  índice de **Comparar com** (`monthsTitle`): "A carteira ficou acima do CDI
  em 11 de 25 meses" (meses em que o índice tinha dado; "Ainda não há mês com o
  IPCA para comparar" quando nenhum tinha; com "Nenhum", "Ano a ano"). Embaixo,
  o que se mede: "Rentabilidade de cada mês e do ano, com o CDI nas mesmas
  janelas" (no acumulado, "Rentabilidade acumulada do começo da série ao fim de
  cada mês, …"). No cabeçalho, o seletor de visão **Ano | Acumulado** (a
  escolha fica lembrada neste navegador, `useStoredChoice`) e **Comparar com**
  (Nenhum, CDI, IPCA, Ibovespa, IFIX; padrão CDI), que quebram para baixo do
  título quando não cabem. Uma faixa com **Melhor mês**, **Pior mês** e
  **Meses positivos** ("20 de 25", os negativos no detalhe); a contagem acima
  do índice está no título e não se repete na faixa. A tabela tem uma linha do
  índice, menor e mais apagada, sob cada ano. No acumulado, uma casa decimal.
  Índice publicado só até antes do fim (o IPCA) ganha a nota "IPCA publicado
  até DD/MM/AAAA" sob a tabela.
- **Ano a ano › 12 meses móveis** (visão 2, terceira opção do seletor **Ano |
  Acumulado | 12 meses móveis**; o "Comparar com" some, a referência é o
  CDI): a diferença composta entre a carteira e o CDI em cada janela de 12
  meses terminada no fim de um mês, numa linha. O zero é o CDI (azul,
  tracejado, "CDI 0,00%" na ponta); a carteira é a linha da mensagem
  (dourado), sem cor de "bom" acima do zero (o sinal e a palavra dizem). Em
  cima, **Última janela**, **Maior diferença** e **Menor diferença**, cada uma
  com "acima/abaixo do CDI" e os meses da janela. O título conta as janelas
  acima (`rollingTitle`): "Em 8 das últimas 12 janelas de 12 meses, a
  carteira rendeu acima do CDI" ("Em todas…", "Em nenhuma…"); sem 24 meses de
  série, só "Rentabilidade em 12 meses contra o CDI, mês a mês". Com menos de
  duas janelas, uma frase diz quando a linha aparece. No painel estreito,
  uma legenda diz qual linha é qual.
- **De onde veio o retorno** (visão 3, painel inteiro abaixo do Por classe e
  do ano a ano; `GET /performance/attribution`, método em `desempenho.md`):
  responde "quem fez o resultado?". Seletor **Por classe | Por ativo** (chave
  `desempenho.atribuicao`). Barras divergentes em p.p. a partir do zero
  (tracejado), cinza, a linha do título em dourado, o valor com sinal na
  ponta; a última linha é **Sua carteira**, contornada (é a soma, não uma
  parte) — as linhas somam a rentabilidade da carteira. A barra tem teto de
  largura (36 rem) para o valor não ficar do outro lado da tela. Por classe,
  ao lado de cada barra, o **peso médio** e a **rentabilidade** da classe.
  Por ativo, os 10 que mais trouxeram e os 10 que mais tiraram com barra
  própria, os outros somados em "Outros N" (listrado, entre os dois lados), e
  a **tabela inteira aberta** ao lado (embaixo no estreito): ativo (com a
  classe e "desde/até DD/MM" ou "só proventos"), contribuição, peso médio e
  rentabilidade ("sem dia com dinheiro" quando só pagou provento depois da
  venda). O título (`attributionTitle`): "Renda Fixa trouxe 5,61 p.p. dos
  13,95% da carteira em 12 meses; Criptomoedas tirou 0,56 p.p." (quem tirou
  entra a partir de 0,5 p.p. por classe e 0,1 p.p. por ativo); na queda, "A
  carteira caiu 3,10% em 12 meses; BTC tirou 4,20 p.p.". A contribuição vai
  com **2 casas** (e não 1, como outros p.p.): ela soma a rentabilidade, que
  tem 2. É fato sobre o período, nunca ranking de "melhor ativo".
- **Série longa:** a série começa no primeiro lançamento do livro (anos, depois
  de importar a B3). As datas das pontas do eixo e o resumo do leitor de tela
  levam o ano quando a série passa de um ano.
- **Série sendo refeita:** depois de importar ou de mexer num lançamento
  antigo, uma nota (`role="status"`) diz "Refazendo a série desde DD/MM/AAAA
  com os lançamentos novos. Os números se acertam em instantes." e a tela
  pergunta de novo a cada 5 s até acabar.
- **Rentabilidade contra os índices** (piloto de "Gráficos e números"): o
  título é a resposta da tela, montado por `returnTitle`: "A carteira rendeu
  96% do CDI em 12 meses" (a razão `carteira / CDI` do período, a mesma conta de
  `desempenho.md`); com a carteira no negativo, "A carteira caiu 2,50% em 12
  meses; o CDI rendeu +14,60%"; sem CDI que subiu, a rentabilidade sozinha; com
  a série mais nova que o período, "desde 27/03/2026". Embaixo, "Rentabilidade
  acumulada pelo método de cotas, contra CDI, IPCA, Ibovespa e IFIX, de
  25/11/2025 a 25/11/2026" (cada termo com a marca). A carteira é a linha da mensagem
  (dourado, traço grosso, por cima), o CDI a referência (azul) e IPCA,
  Ibovespa e IFIX contexto (cinza, cada um com o próprio tracejado); o nome e o
  valor de cada linha ficam na ponta dela. Embaixo do gráfico, "Índices no
  gráfico" liga e desliga cada índice (`aria-pressed`); no painel estreito,
  onde os rótulos da ponta saem, ela traz os valores e a carteira. Eixo redondo
  com o zero. Ao passar o ponteiro (ou tocar), uma régua vertical marca o dia e
  uma caixa lista o valor de cada linha. Índice sem dado no período aparece
  como "sem dado", nunca como zero; o ⓘ do painel diz até quando cada índice
  foi publicado e quem ainda está sem dado.
- **Ano a ano, a tabela:** os anos (o mais novo em cima), os doze meses e o ano
  (ou o acumulado); no celular rola de lado dentro do painel, e no iPad em pé e
  no desktop cabe sem rolar. É também a alternativa ao gráfico para leitor de
  tela (o gráfico é `role="img"` com um resumo que começa pelo título); a linha
  do índice tem o ano no nome lido ("2026, CDI").
- **Gráficos:** o `LineChart` comum (`components/chart`), que se desenha ao
  entrar (recorte com mola), com grade discreta e eixo redondo, zero marcado
  na rentabilidade. As cores são as séries comuns de "Gráficos e números"
  (`--series-*`): o azul só no CDI, o dourado na carteira e no patrimônio, o
  resto em cinza de contexto; cada índice tem o próprio tracejado (o IFIX,
  traço-ponto-ponto), para a cor não ser a única pista. Texto nunca usa a cor
  da série. Alta e baixa levam sinal (+/−) além do verde/vermelho.
- **Olho fechado:** todo valor em R$ (os números da faixa e da ponte, o título
  e o eixo do gráfico de patrimônio, os rótulos da ponta, a legenda, a régua e
  o resumo para o leitor de tela) sai por `useMoney()` como `R$ ••••`; o ganho
  e o mercado perdem o sinal e a cor, e o título do patrimônio perde o
  "somou/tirou". As rentabilidades e a resposta do topo são percentuais e
  ficam à vista, como na Carteira.
- **Estado vazio honesto:** sem lançamento, "Ainda não há série" com o caminho
  para a Carteira e para a importação da B3; com uma foto só, "A série começa
  em DD/MM/AAAA" e nenhum número inventado (nem resposta no topo).
- **Medido** (demonstração, tema escuro): 1440×900 1,51 → **1,30** telas,
  1920×1080 1,21 → 1,14, iPad deitado 1,32 → 1,17, iPad em pé
  1,26 → 1,32, celular 3,48 → 3,64. Sem rolagem lateral da
  página; a tabela do ano a ano rola de lado por dentro só no celular.

### 6.1 Desempenho › Risco (três páginas, a partir de `#/desempenho/risco`)

Método em [`risco.md`](risco.md). Os títulos-conclusão e o "O seu número" de
cada painel saem de `features/risk/riskStory.ts` (testada em cada ramo); as
linhas fixas do "como ler", de `features/risk/riskHowTo.ts`.

**Três páginas com nome, uma pergunta cada** (revisão de usabilidade, fase 2;
decisão do dono: tela longa vira páginas com nome na subnavegação, nada
recolhido). A tela única media 4,82 telas em 1440×900 e 13,78 no celular, e
misturava três perguntas. Cada página é uma linha de `NAV_AREAS`, com a casca
comum `RiskPage` (pergunta, resposta, janela, "Como ler", estados):

| Página (aba) | Endereço | Pergunta e resposta (`summary`) | O que tem, na ordem |
|---|---|---|---|
| **Risco** | `#/desempenho/risco` (o de sempre) | "Sua carteira oscila mais que o Ibovespa?" · `riskAnswer` | a faixa de quatro números com o "como ler" da volatilidade; queda desde o pico; volatilidade móvel |
| **Risco: o que anda junto** | `#/desempenho/risco-anda-junto` | "Seus ativos sobem e caem juntos?" · `togetherAnswer`: "Em 12 meses, os ativos andam em parte juntos: a correlação média dos pares é 0,30, numa escala de −1 a 1; o par que mais anda junto é BTC e ETH (0,81)." | correlação média por janela; pares que mais andam juntos; pares em sentido oposto (`Grid cols={3}`); a matriz inteira |
| **Risco: de onde vem** | `#/desempenho/risco-de-onde-vem` | "De onde vem o risco da carteira?" · `sourcesAnswer`: "Com os pesos de hoje, a carteira teria oscilado 9,8% ao ano em 12 meses; BTC é quem mais pesa nisso: 11,1% do risco com 3,0% do peso." | as maiores partes do risco (1/3) e o risco × retorno (2/3), `Grid cols="aside-main"`; a tabela por ativo |

- **A janela vale para as três** (`riskWindow.ts`, na memória: trocar de aba não
  volta aos 12 meses; recarregar, sim). Um link pode dizer a janela
  (`?janela=12m`, o dos sinais vitais): a página abre nela e limpa o endereço.
- **A primeira página guarda o nome "Risco"** e o endereço antigo: é a que
  responde a pergunta que a pessoa procura; as outras duas levam "Risco:" na
  frente do nome, para a aba dizer de que são.
- **Estados, iguais nas três**: carregando; erro com "Tentar de novo"; sem série
  e sem ativo, "Ainda não há o que medir" com os links para a Carteira e a
  importação (e sem resposta no topo); série sendo refeita, o aviso
  (`role="status"`); "Todas", só leitura (nenhuma tem botão principal); olho
  fechado, nenhum R$.
- **Como ler em todo painel** (§ "Como ler"), no fim do corpo, e o botão **Como
  ler** nas ações do cabeçalho das três. "O seu número" de cada um:
  - **Volatilidade** (sob a faixa, `volatilityReading`): "Num pregão comum de
    12 meses, cada R$ 100,00 da carteira subiu ou caiu cerca de R$ 0,53; no
    Ibovespa, cerca de R$ 1,13." (a volatilidade do ano dividida por √252 é a
    do dia.)
  - **Queda desde o pico** (`drawdownReading`): "No pior momento de 12 meses,
    cada R$ 100,00 que a carteira valia no pico valia R$ 93,15 (no Ibovespa,
    R$ 87,60); o valor voltou ao pico em 21/05/2026." ("ainda não voltou ao
    pico"; série que só subiu diz isso.)
  - **Volatilidade móvel** (`rollingReading`): "Nos últimos 63 pregões, cada
    R$ 100,00 da carteira subiu ou caiu cerca de R$ 0,50 num pregão comum; há 6
    meses, cerca de R$ 0,69."; o "Como ler" diz por que a ponta não é o número
    do topo.
  - **Correlação média** (`averageReading`): "Em média, os ativos andam em
    parte juntos: num pregão em que um sobe ou cai, os outros tendem a ir para o
    mesmo lado, mas nem sempre. Em 12 meses andam mais juntos do que em 5 anos
    (0,30 contra 0,24)." As palavras seguem as faixas da própria medida:
    abaixo de 0,2 "quase não andam juntos", até 0,7 "em parte", daí "quase
    sempre"; −0,2 ou menos, "tendem a andar em sentidos opostos".
  - **Pares que andam juntos** (`pairReading`) e **opostos**
    (`oppositeReading`): o primeiro par em palavras, pela força ("na grande
    maioria dos pregões", "na maior parte", "a relação é fraca"); sem par que
    passe de 0,2 (ou de −0,2), dizem que nenhum anda junto (ou oposto) de forma
    clara. O "Como ler" dos pares explica as palavras da lista ("de 0,7 para
    cima, fortemente…").
  - **Matriz** (`matrixReading`): "Dos 561 pares, 353 andam juntos (0,2 ou
    mais), 32 deles fortemente (0,7 ou mais); 206 não têm relação clara e 2
    andam em sentido oposto (−0,2 ou menos)." **A régua da tinta é o "Como ler"
    dela**, em tamanho de texto, sobre a frase que a explica (antes ficava
    solta, em letra miúda, acima da matriz); desligado o "Como ler", a
    explicação da tinta continua no ⓘ.
  - **Risco × retorno** (`riskReturnReading`): "Mais à direita está ETH, quem
    mais oscilou (82,0% ao ano), com retorno de +6,00%; mais à esquerda,
    Tesouro Prefixado 2031 (7,1% ao ano), com +28,00%." (ensina os eixos com as
    duas pontas do próprio desenho.)
  - **Partes do risco** (`sharesReading`): "Os 5 ativos de maior parte
    respondem juntos por 28,9% do risco com 17,8% do peso: pesam mais na
    oscilação da carteira do que no valor dela."
  - **Tabela por ativo** (`assetsReading`): "Dos 36 ativos, 34 têm preço
    bastante para medir na janela e 34 entram na conta da parte do risco; os
    outros dizem o motivo na própria linha."
- **Termos** (uma marca por bloco): **Ibovespa** na resposta da primeira página;
  **Janela** e **pregões** na linha que diz de quando a quando a janela vai (nas
  três); **Volatilidade** e **Maior queda** no rótulo dos dois primeiros números;
  **Queda desde o pico** e **últimos 63 pregões** (o termo "móvel") nos
  subtítulos das duas linhas; **correlação** na resposta e no subtítulo (ou
  título) de cada painel da segunda página; **Parte do risco**, **Volatilidade**
  e **retorno** nos subtítulos da terceira e nos cabeçalhos da tabela.
- **Nomes unificados** (`siglas.md`): no rótulo, **Volatilidade** ("Oscilação"
  saiu dos rótulos; "oscilar" é o verbo das frases); **Maior queda** para o
  número e **Queda desde o pico** para a linha no tempo ("Queda máxima" saiu);
  **Rentabilidade** para a da carteira pelo método de cotas ("Retorno em 12
  meses" da faixa virou "Rentabilidade em 12 meses"); "Retorno" fica no eixo do
  risco × retorno e na coluna da tabela, com o termo.

O detalhe de cada painel (cor, desenho, visões, vazios) continua abaixo, como
era; onde ele diz "faixa", "ao lado do gráfico" ou "embaixo", vale a página e a
ordem da tabela acima.

- **Pergunta e resposta no topo**: sobrancelha "Desempenho", o título
  "Sua carteira oscila mais que o Ibovespa?" com o ⓘ (retrato do passado, com
  proventos e em reais, não previsão nem recomendação) e, no `summary`, a
  resposta (`riskAnswer`): "Em 12 meses, a carteira oscilou 8,4% ao ano, menos
  da metade do Ibovespa (17,9%); a maior queda foi de 6,85%, já recuperada."
  ("ainda não recuperada"; "não houve queda na janela"; sem a volatilidade da
  carteira, nada). A resposta fica numa medida de leitura (até ~62
  caracteres), para a janela (6 meses · **12 meses** · 2 anos · 3 anos · 5
  anos, no mesmo `Segmented` do período do Desempenho; no celular, três e
  duas) caber à direita. Embaixo, uma linha: "12 meses: do
  fechamento de 26/11/2025 ao último fechamento guardado, 26/11/2026 (249
  pregões; o de hoje entra depois do fechamento)" — o fim é sempre um pregão
  até hoje, em Brasília.
- **Faixa de quatro números** (`StatStrip`, primeira página): os dois da
  pergunta primeiro, **Volatilidade** ("8,4% ao ano", com "Ibovespa 17,9% ao
  ano" embaixo) e **Maior queda** (assinada, com "de 04/03/2026 a 08/04/2026;
  recuperou em 21/05/2026" ou "ainda não recuperou"), os dois com o termo no
  rótulo; depois o contexto, **Rentabilidade em 12 meses** (com a do Ibovespa)
  e **Volatilidade com os pesos de hoje**, que diz no rótulo e no detalhe por
  que difere da primeira ("se os pesos de hoje valessem os 12 meses inteiros",
  e quanto da carteira está na conta; o ⓘ diz que é dela que sai a parte do
  risco). Embaixo da faixa, no mesmo bloco, o "como ler" da volatilidade.
  Série curta ou mais nova que a janela: "histórico curto: N pregões"
  e "a série começa em DD/MM/AAAA" escritos no detalhe, nunca número inventado.
- **Queda desde o pico e volatilidade móvel** (`Grid cols={2}`, logo abaixo da
  faixa; o desenho do tempo vem antes do risco × retorno, que é o retrato da
  janela inteira). Visões da saúde 1 e 6 de
  `visoes-saude` (proposta do design); abrem à vista, sem
  seletor (cada uma é um gráfico só). Os dados vêm no `/risk`
  (`drawdown_series`, `rolling_volatility`), pela mesma conta dos números da
  faixa ([`risco.md`](risco.md#as-curvas-no-tempo-queda-desde-o-pico-e-volatilidade-móvel)):
  - **Queda desde o pico** (`DrawdownPanel`, `drawdownTitle`): título com onde a
    carteira está hoje ("A carteira está 2,10% abaixo do pico de 12/10/2026";
    "A carteira está no pico, renovado em 26/11/2026"). Subtítulo com a maior
    queda e a referência (`drawdownSummary`): "A maior queda em 12 meses foi de
    6,85% e levou 56 pregões para voltar; a do Ibovespa, 12,40%, ainda não
    voltou." (pregões do pico à volta). Gráfico "subaquático": 0% em cima, a
    carteira em dourado (série da mensagem) com a área até o zero, o Ibovespa em
    linha fina violeta e tracejada (no Risco a pergunta é contra ele), rótulo
    direto na ponta ("Sua carteira −2,10%"), eixo redondo (`signedPercentTick`).
    A maior queda da carteira leva três **bolinhas numeradas** no desenho
    (`LineChart marks`: 1 pico, 2 fundo, 3 volta) e, embaixo, a lista com os
    mesmos números e as datas escritas ("1 Pico 04/03/2026 · 2 Fundo 08/04/2026,
    −6,85% · 3 Volta ao pico 21/05/2026"); queda aberta: "Ainda não voltou ao
    pico", sem a terceira marca. Duas casas em todo o painel (como a queda máxima
    da faixa). Sem série: "O gráfico aparece com a carteira ou o Ibovespa com
    pelo menos 20 pregões na janela"; sem a carteira (nova), só o Ibovespa, sem
    marca.
  - **Volatilidade móvel** (`RollingVolatilityPanel`, `volatilityTitle`): título
    com a de hoje contra a de 6 meses atrás ("A volatilidade da carteira
    caiu de 11,2% para 8,0% ao ano em 6 meses"; mudança menor que 1 p.p. é
    "está em 8,6% ao ano, como há 6 meses (8,3%)"; linha com menos de 6 meses,
    só "está em 8,0% ao ano"). Subtítulo: "Volatilidade dos últimos 63 pregões,
    levada para o ano, em %; hoje a carteira oscila menos da metade do
    Ibovespa (16,8%)" (as palavras da razão do topo). Duas linhas (carteira
    dourada, Ibovespa violeta tracejado), eixo do zero, rótulo na ponta. **A
    ponta é a volatilidade dos últimos 63 pregões, não o número do topo (a
    janela inteira)**: o subtítulo e o ⓘ dizem isso. Série com menos de 63
    pregões na janela: estado vazio com o motivo; carteira sem 63 pregões, só o
    Ibovespa, com a nota.
  - Nos dois, no painel estreito (< 480 px) o rótulo da ponta sai e a legenda
    (`Legend`) traz os valores. Nenhuma cor de bom ou ruim: o sinal e a palavra
    escritos dizem o sentido.
- **Gráfico e destaques lado a lado** (`Grid cols="main-aside"`): o gráfico,
  que tem altura fixa, divide a linha com dois painéis compactos que repartem a
  altura dele (sem vão embaixo de nenhum lado, com 7 ou com 36 ativos):
  - **Risco × retorno** (2/3, terceira página): o título conta quantos ativos
    oscilaram mais que a carteira inteira (`riskReturnTitle`): "31 dos 34
    ativos oscilaram mais que a carteira inteira (8,4% ao ano)" ("Os 7
    ativos…", "Nenhum dos 7 ativos…"; com um ativo só, "ITSA4 oscilou 21,4% ao
    ano; a carteira inteira, 8,4%"); sem a volatilidade da carteira ou sem
    ativo no desenho, "Risco × retorno em 12 meses". (A comparação da carteira
    com o Ibovespa, que era o título daqui, é a resposta da primeira página:
    `riskAnswer`, pela razão carteira ÷ Ibovespa: < 0,5 "menos da metade do";
    < 0,9 "menos que o"; até 1,1 "como o"; < 2 "mais que o"; daí "2,3 vezes
    o".) A carteira é sempre o losango dourado. Duas visões no
    seletor do cabeçalho (`Segmented` "Ativos no gráfico", chave
    `risco.risco-retorno`, lembrada):
    - **Todos** (a que abre): cada ativo com o **nome à vista** e a **cor da
      classe** (`--c-<classe>`: o assunto passa a ser os ativos), com a chave
      das classes que estão no desenho embaixo; o Ibovespa vira contexto
      (quadrado cinza, com o nome). Subtítulo: "Volatilidade ao ano × retorno
      em 12 meses; cada círculo é um ativo, e a área é o peso; a cor é a
      classe". O desenho fica mais alto (400 px; 460 px a partir de 1500 px de
      página) para os nomes acharem lugar. O arranjo dos nomes
      (`features/risk/labels.ts`, `placeLabels` com `leaders`) põe a carteira e
      o Ibovespa primeiro; depois, quem está cercado de bolhas ganha o nome
      longe, ligado por um **fio** fino da borda da bolha até o nome; depois,
      quem cabe colado na bolha; depois, com fio, quem sobrou; por fim, por cima
      de uma bolha. Nenhum nome cobre outro, nenhum fio corta um nome, e todo
      nome fica numa camada por cima das bolhas. Quem não acha lugar nem assim
      (só no celular, com o desenho estreito) é contado embaixo: "3 nomes não
      couberam: aparece no ponteiro e na tabela por ativo".
    - **Destaques**: os ativos em cinza (`--series-context`), o Ibovespa no
      quadrado violeta, e o nome à vista só nos **cinco ativos com a maior parte
      do risco** (os mesmos do painel ao lado, com o anel na tinta do texto
      apagado); os outros mostram o nome no ponteiro. É a leitura limpa, para
      quando os nomes pesam.
    O desenho é `role="img"` com um resumo que começa pelo título; a tabela por
    ativo tem todos os números.
  - **Os pares que mais andam juntos** (1/3, em cima): o título é o par mais
    forte (`pairsTitle`): "BTC e ETH são o par que mais anda junto (0,81)"
    (abaixo de 0,2, "Nenhum par anda junto: o maior valor é 0,15"); a lista dos
    **8 maiores valores** da matriz (`strongestPairs`; o painel tem altura para
    eles) com "andam juntos fortemente". Destaque neutro: o maior valor, sem
    juízo.
  - **As maiores partes do risco** (1/3, embaixo): o título é o ativo que mais
    pesa no risco e o peso dele (`sharesTitle`): "BTC responde por 11,1% do
    risco com 3,0% do peso". Os cinco, em **barras duplas** na mesma escala: a
    parte do risco (dourada, a mensagem) sobre o peso (cinza), com "11,1% do
    risco" e "3,0% do peso" escritos ao lado; a barra de cima maior que a de
    baixo é o ativo que pesa mais no risco do que na carteira.
- **Diversificação do risco** (`Grid cols={2}`, entre o risco × retorno e a
  matriz; visão da saúde 9 de `visoes-saude`; `DiversificationRow`,
  `GET /risk/diversification`, uma consulta para as cinco janelas, com o
  carregando e o erro só dela: a matriz e a tabela seguem na tela). Abre à
  vista:
  - **Correlação média por janela** (`CorrelationAveragePanel`, `averageTitle`):
    "Em média, os pares andam juntos 0,34 em 12 meses; em 5 anos, 0,28" (a
    janela escolhida contra a de 5 anos; escolhida a de 5 anos, contra a de 12
    meses; abaixo de 0,2 "quase não andam juntos", negativa "em sentido
    oposto"). Cinco barras horizontais na **mesma escala (0 a 1)**, cinza, a
    janela do chip do topo em `--series-focus`, o número à direita e "N ativos,
    M pares" (cada janela só conta quem já existia nela). É média simples.
  - **Pares que menos andam juntos** (`OppositePairsPanel`, `oppositeTitle`):
    os 5 de menor correlação na janela do chip, no mesmo desenho da lista dos
    que andam juntos (valor com sinal e a força em palavras). Título: "IVVB11 e
    Tesouro Selic 2029 são o par que mais anda em sentido oposto (−0,21)"; acima
    de −0,2 "Nenhum par anda em sentido oposto: o menor valor é 0,02" (a mesma
    régua de 0,2 do painel dos pares que andam juntos). Destaque neutro.
- **Correlação entre os ativos** (largura inteira, embaixo), **aberta**: título
  "Correlação entre os ativos", o método no ⓘ, a régua e a matriz, uma
  `<table>` de verdade com o número escrito em cada célula (duas casas, sinal
  escrito). Duas ordens no seletor (`Segmented` "Ordem da matriz", chave
  `risco.correlacao`, lembrada): **Por grupo** (a que abre) junta quem anda
  junto (`clusterOrder`, agrupamento hierárquico pela média sobre 1 −
  correlação, determinístico), e os grupos viram blocos de tinta forte perto da
  diagonal (os títulos do Tesouro, os FIIs, as ações, os de fora, o par de
  cripto); **Por peso** é a ordem do servidor. O subtítulo diz a contagem e a
  ordem ("34 ativos; quem anda junto fica lado a lado, e os grupos viram blocos
  perto da diagonal"). A tinta por trás é **um cinza só** (`--series-context`,
  cor de índice nenhuma: o azul é do CDI), mais forte quanto mais perto de ±1
  (até 70%, e o número mantém contraste de texto nos dois temas), **lisa**
  quando andam juntos e **listrada** quando andam em sentidos opostos; a régua
  (−1 sentidos opostos · 0 sem relação · 1 juntos) mostra os dois padrões, e os
  8 pares do painel ao lado levam contorno. Com mais de 10 ativos a matriz fica
  densa (letra menor, nome das colunas na vertical, quebrando em linhas para não
  cortar nome longo de título); rola por dentro numa altura limitada (até 52 rem
  ou 82% da janela), com o nome das linhas e das colunas fixo nas bordas. Painel
  estreito e matriz grande: rola também de lado, dentro do painel. Ativo fora da
  matriz (menos pregões que o mínimo) é dito embaixo dela.
- **Por ativo** (`DataTable`, largura inteira), **inteira**: a carteira e o
  Ibovespa de referência no topo (fundo afundado), depois **todos** os ativos,
  sem "mostrar os outros". Duas ordens no seletor (`Segmented` "Ordem da
  tabela", chave `risco.por-ativo`, lembrada): **Parte do risco** (a que abre:
  a pergunta desta tela é risco; no empate e para quem está fora da conta, no
  fim, pelo peso) e **Peso** (a ordem da Carteira). O subtítulo diz a contagem
  e a ordem ("36 ativos, da maior parte do risco para a menor"). A parte do
  risco é a primeira coluna depois do nome (número + barrinha cinza), depois
  peso, volatilidade, retorno e queda máxima (com "04/03/26 a 08/04/26 ·
  recuperou em 21/05/26" numa linha menor; o `title` diz pico e fundo por
  extenso). O ativo sem número diz por quê na própria linha (sem preço de
  mercado, paga juros no caminho, histórico curto, histórico mais curto que a
  janela). No celular, cada ativo vira um bloco de três colunas com o nome da
  coluna em cima do número.
- **Olho fechado**: a tela não tem valor em reais (pesos, volatilidades e
  correlações são percentuais e números puros e ficam à vista, como na
  Carteira); o teste confere que nada que se vê ou se ouve traz "R$".
- **Medido** (demonstração com uma carteira fictícia de 36 ativos, 34 na
  matriz; tickers curtos e nomes longos de título; tema escuro). Antes da
  revisão 4,18 telas em 1440×900; a revisão levou a 1,90 recolhendo a matriz,
  cortando a tabela em 10 linhas e tirando os nomes, o que o dono contou como
  tirar informação. Com tudo de volta e aberto (a tabela com a queda e as datas
  numa linha só no computador): 1440×900 **4,00** telas, 1920×1080 3,48, iPad
  deitado 3,61, iPad em pé 3,74, celular 390×844 11,7 (antes da revisão: 4,18,
  3,54, 3,67, 3,16 e 10,6). Todos os 34
  nomes à vista no computador e nos dois iPads; no celular, 31 de 34 (os
  outros, contados embaixo do desenho). Sem rolagem lateral da página em
  nenhuma largura nem tema; a matriz rola de lado por dentro no iPad deitado
  (+47 px), no iPad em pé e no celular, com as bordas fixas.
  Com as três visões da saúde (queda desde o pico, volatilidade móvel e
  diversificação; onda 4), 1440×900 **4,78** telas (4.301 px) e celular
  390×844 13,8 (11.676 px), tema escuro e claro, sem rolagem lateral da página
  nem texto cortado: a queda e a volatilidade dividem uma linha (411 px de
  altura) e a diversificação outra (uns 270 px).
  **Em três páginas, com o "como ler"** (revisão de usabilidade, fase 2; antes
  4,82 e 13,78 telas numa tela só): Risco 1,26 telas em 1440×900 e 3,57 no
  celular (com o "Como ler" desligado, 1,06 e 2,79); o que anda junto 2,18 e
  4,81 (1,83 e 3,66); de onde vem 3,24 e 11,47 (3,06 e 10,59: a tabela
  inteira, 36 ativos, é o que pesa no celular). Nenhuma página passa da
  tela única de antes, com a explicação ligada ou não; a matriz rola de lado
  por dentro o mesmo que antes no celular (+985 px). Sem rolagem lateral da
  página, nos dois temas.

#### Acabamento das quatro páginas (revisão de usabilidade, fase 2, frente F3)

O desenho de cada painel acima vale; isto é o que o acabamento acrescenta,
com as primitivas de "Efeitos de gráfico":

- **Período e janela** num `Segmented` (`.period-picker`, em
  `performance.css`, que o Risco também importa): saiu o dourado do
  `chip--quick` (é o atalho de valor do Aportar). O "Como ler" fica fora da
  cápsula, 12 px adiante, e já não parece uma sexta opção.
- **Trocar de período ou de janela** não apaga a tela: os números de antes
  ficam (o pedido mantém o dado anterior) e recuam a 60% até os novos
  chegarem (`.is-stale`). No Risco, os painéis da janela nova **entram de
  novo** (`ViewSwap` pela janela do dado): as linhas se desenham, as barras
  crescem, as bolhas surgem. No Desempenho, as linhas redesenham (já era
  assim), as barras da contribuição deslizam ao valor novo e o mês a mês vai
  ao valor novo pela mola.
- **Números dentro de painel sem caixa**: os sinais vitais, o "Hoje" e a ponte
  do patrimônio, os dois números da rentabilidade e a faixa do ano a ano
  perderam o fundo afundado; separam-se por espaço e por um fio vertical fino
  à esquerda de cada número (o da primeira coluna cai fora do recorte).
- **Sinais vitais**: os seis traços se desenham em cascata (30 ms um do
  outro); os links "Ver … →" ficam na tinta do texto e ganham o dourado, o
  sublinhado e a seta que anda 3 px só no ponteiro e no foco.
- **Mês a mês**: o mês apontado (ponteiro, toque ou as setas, com o
  `aria-valuetext` mascarado) acende a coluna por trás, fica enquanto os
  outros recuam, e o balão comum (`ChartTooltip`) lista aporte, mercado,
  proventos e a soma. Saiu o `<title>` nativo, que duplicava o balão.
- **Contribuição e correlação média**: a linha apontada fica e as outras
  recuam (`.chart-marks`); as barras da média e as do peso por classe
  crescem do zero (`.chart-grow-x`).
- **Risco, faixa de quatro números**: os dois da pergunta como estão; os dois
  de contexto sem o fundo do cartão e com o número um passo menor, na tinta
  apagada.
- **Queda desde o pico**: as marcas 1, 2 e 3 surgem quando o traço termina; o
  "(1)", "(2)" e "(3)" do "Como ler" viram a mesma bolinha numerada do
  desenho e da lista das datas (o leitor de tela ouve os parênteses), e
  apontar uma das três acende as outras duas.
- **Pares**: as linhas acendem em cascata e a apontada fica.
- **Matriz**: apontar uma célula deixa a linha e a coluna dela (com os nomes
  nas bordas na tinta do texto) e recua as outras células, por uma folha de
  estilo pequena trocada a cada célula, sem redesenhar as 1.156; a régua do
  "Como ler" vira **legenda viva**, com uma pílula que desliza até o valor da
  célula. Sem transição nas células: é ação frequente.
- **De onde vem**: apontar um ativo na barra das partes do risco, na bolha ou
  na linha da tabela acende o mesmo ativo nos outros dois
  (`PointedAssetProvider`, só aparência). As bolhas: balão comum, a apontada
  fica e as outras (e os nomes e fios) recuam, setas do teclado da maior
  para a menor (`aria-valuetext` com volatilidade, retorno e peso); os nomes e
  os fios chegam depois das bolhas. As cinco barras das partes do risco se
  distribuem na altura do gráfico ao lado (sem vão antes do "como ler") e
  crescem do zero em cascata, a do risco antes da do peso. Na tabela, as duas
  linhas de referência fecham num fio mais forte, e a barrinha da parte do
  risco cresce do zero.

### 7. Carteira › Importar da B3

- **Passos à vista** (revisão de usabilidade, fase 2): logo abaixo do cabeçalho,
  uma linha numerada e nomeada, "1 Enviar · 2 Carteiras · 3 Conferir · 4
  Importar" (sem "Carteiras" com uma carteira ativa só), com o passo de agora
  marcado (`aria-current="step"`, número cheio) e o estado escrito para o leitor
  de tela ("feito", "passo de agora", "por vir"). É a mesma página de sempre, não
  um assistente: os passos seguem a ordem dos blocos, e o de agora é o primeiro
  que pede algo da pessoa (`features/importB3/importSteps.ts`: sem prévia,
  Enviar; corretora sem carteira, Carteiras; conflito, classe por confirmar,
  escolha mudada ou nada novo, Conferir; pronta, Importar). Gravada, todos ficam
  feitos.
- Duas colunas: "Suas planilhas" e, ao lado, o passo a passo em quatro itens
  de como baixar as planilhas na Área do Investidor (sem imagem de terceiros);
  o que a planilha não traz (corretagem), o limite do histórico e o prazo dos
  arquivos ficam num recolher "Limites da B3 e o que a planilha não traz". A
  frase de cima diz o que importa: nada é gravado antes de Importar.
- Seletor de um ou mais `.xlsx`; cada arquivo da lista mostra o que foi lido
  (tipo, linhas, quantas entram, quantas não foram entendidas) ou, se não abriu,
  o motivo em português.
- Prévia: duas faixas de números (o que foi lido; e, contra a carteira,
  quantas linhas **entram**, **já existem**, **conflitam** e **ficam de
  fora**). Só o número de conflitos leva cor de estado (vermelho, quando há):
  é o único que trava o Importar; os outros ficam neutros. Tabela compacta
  agrupada por ativo, em oito colunas que cabem inteiras no computador e no
  iPad deitado; no iPad em pé ela rola de lado dentro do próprio bloco, e com
  o bloco abaixo de 560 px (celular) **empilha**: cada ativo vira um bloco, com
  o nome da coluna em cima de cada valor (antes rolava 637 px de lado): classe (num ativo novo, um seletor com a
  sugestão; no que já está na carteira, a classe dele), a situação (selo com
  texto: "entra na carteira", "já está na carteira", "nada novo", "deixado de
  fora", mais "conflito" e "confira a classe"), compras e vendas (a quantidade
  em cima e o valor embaixo, mais apagado), saldo dos negócios, proventos
  recebidos (com o que está a receber embaixo: "R$ 9,00 a receber") e o botão
  curto "2 linhas" (o leitor de tela ouve "Ver 2 linhas de ITSA4"). Cada
  linha que expande diz o destino dela: "— entra", "— já existe: é o
  lançamento que você já fez", "— fica de fora: a receber sem data"...
- **Conferir antes de importar:** um bloco por ativo que pede atenção —
  classe só pelo código (botão "Confirmar Fundos Imobiliários"), saldo inicial
  sugerido (data, quantidade, preço médio ou "custo desconhecido", o porquê, e
  os campos de quantidade e preço médio para trocar), os saldos e ajustes
  digitados que dão lugar ao histórico, "na carteira hoje → depois de
  importar", o conflito em texto da tela (nunca o do servidor, que tem
  número) e a chave "Deixar de fora desta importação".
- Mudou uma escolha: aparece **Atualizar prévia** e o **Importar** espera; a
  gravação usa o `digest` da prévia que está na tela. Importar desligado diz
  por quê (conflito ou classe por confirmar; "Nada novo: tudo já está na
  carteira"). Ligado, diz quantos lançamentos e proventos grava.
- Depois de gravar, a prévia dá lugar ao **resultado**: quantos lançamentos e
  proventos entraram (e quantos substituíram um a receber), ativos novos e
  atualizados, saldos iniciais, o que já existia e o que ficou de fora, por
  motivo. Carteira, lançamentos, Renda, caixa, saúde e Desempenho são lidos de
  novo; o resultado avisa que o Desempenho refaz a série em segundo plano.
  Prévia vencida (`409`) avisa e lê as planilhas de novo.
- É uma página de Carteira (`#/carteira/importar-b3`; antes, uma seção de Ajustes). Quantidades e valores da
  prévia, da conferência e do resultado seguem o olho de ocultar valores,
  inclusive para o leitor de tela e nos campos fora do foco, e o texto cru das
  linhas não entendidas (que traz valores) também some. Contagem de linhas e
  de ativos fica à vista.

### 8. Renda

Área entre Carteira e Agenda (`NAV_AREAS`), em **três páginas com nome** na
subnavegação (decisão do dono, 2026-12-01: tela longa vira páginas, nada
recolhido), uma pergunta cada:

| Página | A pergunta | O que tem |
|---|---|---|
| **Proventos** (`#/renda`) | Quanto sua carteira paga? | meta e números; mês a mês e próximos pagamentos (e os eventos pendentes da B3); quem pagou e a estimativa da carteira de hoje; **proventos lançados**, aberto |
| **Histórico** (`#/renda/historico`) | Como a renda evoluiu? | o histórico com as quatro visões e o recorte; os meses em que os ativos costumam pagar, com o "como ler" |
| **Projeção** (`#/renda/projecao`) | Quanto a carteira pode pagar daqui para a frente? | o cenário (com a conta por tipo e o "como ler"); por ativo; premissas, com o formulário que refaz a conta, abertos |

- **Por que Quem pagou e o livro ficam em Proventos** (e não no Histórico,
  como o plano propunha): clicar num pagador filtra os **Próximos pagamentos**
  e os **Proventos lançados** juntos. Separar os três em páginas quebraria o
  filtro (ou o faria valer numa página que não está à vista). E o livro fica ao
  lado do botão que o alimenta, **Lançar provento**: lançou, a linha aparece na
  mesma tela.
- **A projeção tem página própria** porque é cenário, não fato: o recebido
  (Proventos), o que já passou (Histórico) e o que pode vir (Projeção) nunca
  dividem a mesma rolagem. É a hierarquia recebido × estimativa × cenário
  levada para a navegação.
- Histórico e Projeção têm o `HowToReadToggle` nas ações do cabeçalho (são as
  páginas com análise). A resposta do Histórico (`historyAnswer`) diz desde
  quando há provento e o ano de mais renda ("Desde 2024 entraram R$ 15,1 mil;
  o ano de mais renda foi 2025, com R$ 6,1 mil."), sem repetir o título das
  barras, que compara os últimos 12 meses. A Projeção não tem `summary`: a
  resposta é o título do cenário, logo abaixo.
- Nenhum `FoldPanel` nem `Disclosure` nas três páginas (um teste confere).

**Proventos.** O título é a
pergunta, "Quanto sua carteira paga?", com o ⓘ da explicação e o botão
**Lançar provento** à direita; logo abaixo, no `summary` do `PageHeader`, a
**resposta** (`incomeAnswer`, em `features/income/incomeStory.ts`): "Em 12
meses entraram R$ 4,6 mil (R$ 381,25 por mês, em média): 76% da meta de R$
500,00 por mês." Na meta pelo piso, a frase diz o menor mês ("…; o menor mês,
R$ 150,00, ficou em 30% da meta de R$ 500,00"); com a meta medida pela
estimativa, "pela estimativa, a carteira de hoje chega a…"; sem nada recebido,
"Nenhum provento recebido em 12 meses; pela estimativa, a carteira de hoje paga
~R$ 410,50 por mês." Com o olho fechado, todo R$ sai "R$ ••••" e o percentual
fica.

**Ordem** em Proventos (do resumo ao detalhe): meta e números; mês a mês e
próximos pagamentos; quem pagou e estimativa; proventos lançados (aberto).

**Hierarquia das rendas por mês.** Há quatro números de "renda por mês", com
definições diferentes, e eles não têm o mesmo peso: o **recebido** é o fato
(o número grande e dourado da meta, o "Recebido em 12 meses" e a resposta do
topo); a **estimativa** (a carteira de hoje) e o **cenário** (a projeção)
aparecem menores, no tamanho de título de painel, e sempre com a palavra
escrita ("estimativa" na etiqueta e o "~" no número; "Cenário base" no
título). Nenhum número de renda por mês fora do topo aparece sem uma das duas.
Na primeira dobra o **único número dourado** é o "Recebido em 12 meses" (o
fato, com a comparação): o número da meta ("R$ 381,25 recebidos por mês") é
contexto, na cor do texto, e o progresso dela é a barra (um teste confere que
há um `stat--gold` só, e que é o recebido).

**Mais de uma visão do mesmo dado** (a regra em "Gráficos e números"): Quem
pagou tem barras e rosca; o Histórico, barras, mapa de calor e ano por mês. O
painel abre na **visão principal**, a que responde a pergunta dele, e as outras
ficam a um clique no seletor de visão do cabeçalho (`components/Segmented`),
com a escolha lembrada por `useViewChoice` (`renda.pagadores`,
`renda.historico`). Duas visões do mesmo dado nunca ficam abertas uma embaixo
da outra. No painel estreito, o seletor desce para a linha de baixo do título,
à direita, sem espremer nem quebrar o texto dos botões.

**Layout denso** (`<Page>`; medidas em `docs/layout.md`):

1. **Meta de renda mensal** (coluna larga do topo, `Grid cols="main-aside"`, a
   mesma linha de colunas das faixas de baixo). Número grande (o recebido) com
   o que ele é escrito ao lado: "recebidos por mês" ou, na meta pelo **piso**
   (escolhida em Planejar › Objetivos), "recebidos no menor mês" (o menor mês
   recebido dos 12 fechados). Barra de progresso até a meta
   (`role="progressbar"` com texto para o leitor de tela: "R$ 135 de R$ 800 por
   mês, 17%"), "Editar meta" no cabeçalho e a data em que foi atingida, quando
   foi ("Meta atingida em 05/10/2026"). A explicação da base vai no ⓘ. Sem nada
   recebido ainda, a barra usa a **estimativa** e fica listrada, com a etiqueta
   "estimativa" ao lado do número: o desenho muda, não só a cor. Sob a barra,
   uma linha com a data do cenário base em reais de hoje e a faixa ("Cenário
   base, em reais de hoje: mai/2032. Faixa: …") e o link "Ver projeção e premissas" para Objetivos; se a consulta
   falha, a linha some. Com a previsão já acima da meta e o recebido abaixo, a
   linha diz quando o recebido chega ("Pelo recebido, a meta chega em
   mai/2027 só com os ativos de hoje, sem aporte…"), nunca que a meta chegou.
   Com vários degraus de renda, a barra é a do **próximo** (a menor meta ainda
   não conquistada) e embaixo vai a lista de todos, do menor para o maior
   (`.income-goal__steps`: "R$ 500,00 por mês · conquistado em 02/09/2026",
   "R$ 1.000,00 por mês · o próximo, na barra", "R$ 2.000,00 todo mês ·
   depois"), com o valor conquistado em `--success`. Um degrau só, sem lista.
2. **Três números** (`StatStrip` na coluna estreita, em duas linhas da altura
   da meta): **Recebido em 12 meses** na linha inteira (o fato, em dourado; na
   meta pelo piso, "R$ X por mês, em média" embaixo), e lado a lado **A
   receber** (com "N pagamentos"; "20 ou mais pagamentos" quando a lista do
   servidor chega ao limite) e o **yield on cost** da carteira. A "Média por
   mês" saiu da faixa: ela já é o número da meta (no piso, vai no detalhe do
   recebido). O yield é a renda dos 12 meses sobre o que foi pago; a conta
   ("Renda dos últimos 12 meses (recebida) ÷ o que você pagou. Hoje: R$ X
   sobre R$ Y") está no ⓘ. Sem recebido, a renda é a estimada, e o ⓘ diz
   "estimada, não é extrato". Ativo sem preço médio sai da conta: o rótulo vira
   "Yield on cost (parcial)" e o ⓘ diz quem ficou de fora. Sem nenhum custo
   conhecido, no lugar do número vem "informe o preço médio". O "Recebido em
   12 meses" tem o `Delta` contra os 12 meses antes deles (`total_prev_12m`, as
   mesmas janelas do título do Histórico): "▲ 25% acima dos 12 anteriores",
   sem casa, verde acima e vermelho abaixo, "no mesmo nível dos 12 anteriores"
   com menos de meio ponto. Sem os 12 anteriores (o livro não chega a eles, ou
   eles não tiveram renda), sem `Delta`. O ⓘ do número diz a janela e o valor
   ("Contra os 12 meses antes deles, de dez/2024 a nov/2025, quando entraram R$
   X"). Com o olho fechado o `Delta` fica (é percentual) e o R$ do ⓘ sai
   mascarado. Na meta pelo piso, "R$ X por mês, em média" vai na linha de baixo.
3. **Mês a mês** (linha do meio, 2/3; piloto de "Gráficos e números"): o
   título é a conclusão, montado por `monthlyTitle` só com os meses fechados
   (o de hoje ainda recebe): com meta, "6 dos 11 meses fechados chegaram à meta
   de R$ 500,00" (ou "Todos os…", "Nenhum dos…"); sem meta, "4 dos 11 meses
   fechados ficaram sem provento" ou, sem mês vazio, "A renda foi de R$ 150,00
   a R$ 640,00 por mês nos 11 meses fechados". Embaixo, "Proventos líquidos por
   mês, de dez/2025 a nov/2026". Barras em SVG próprio com Motion, desenhadas
   na largura real do painel (a barra não passa de 48 px), **cinza**; com meta,
   o mês fechado que chegou a ela fica **dourado** ("Chegou à meta" na
   legenda); sem meta, o valor do maior e do menor mês vai escrito sobre a
   barra. O recebido é cheio e embaixo; o a receber é **listrado** e em cima; a
   meta é uma referência tracejada neutra com o valor na própria linha; eixo
   redondo do zero, sem centavo; o ponteiro acende o mês. A legenda dá nome a
   cada desenho e uma tabela escondida (`sr-only`) traz os 12 meses para o
   leitor de tela; o resumo do desenho começa pelo título. À direita (1/3),
   **Próximos pagamentos** (data, ativo, tipo e líquido; o provento que o Prumo
   calculou do anúncio da B3 leva o selo **"automático (B3)"**, borda
   pontilhada e texto; o provento cujo valor por cota se afastou do habitual
   leva o selo da Agenda, **"Corte de 25%"** em vermelho ou **"Aumento de 71%"**
   em verde — "· 3 parcelas" quando a data com paga em parcelas, e o mesmo selo
   em cada uma —, com a referência no texto só de leitor de tela) com a
   **altura do mês a mês**: a lista rola por dentro, então pagamento demais não
   alonga a página. O painel **Eventos anunciados pela B3** (só com os
   automáticos ligados e alguma pendência) fica embaixo dela.
4. **Quem pagou** (linha de baixo, 2/3, ao lado da estimativa): para
   **explorar**. O título diz a concentração (`payersTitle`): o maior pagador e
   a parte dele, "ALFA3 pagou 17,1% da renda dos últimos 12 meses"; quando há
   mais de três pagadores e os três maiores passam de metade, "; os três
   maiores, 57,0%"; um só, "KNRI11 pagou toda a renda dos últimos 12 meses".
   Embaixo, "Proventos líquidos recebidos por pagador, nos últimos 12 meses". A
   tabela (Pagador, Recebido, % da renda, Yield on cost: "6,2%" ou "informe o
   preço médio") traz os seis maiores um a um e o resto em "Outros (N)", sem
   yield. Duas visões no seletor do cabeçalho:
   - **Barras** (a principal): na coluna "% da renda", uma barra de 0 a 100% da
     renda (o tamanho é a parte, não a posição no ranking) e o número; cinza, e
     a do pagador que filtra em dourado.
   - **Rosca**: a rosca ao lado da tabela (em cima dela no painel estreito: a
     pessoa escolheu a rosca, ela não some no celular), e a tabela vira a
     legenda (o ponto da cor ao lado do nome). A rosca responde ao mouse, ao
     foco e ao toque: o meio mostra o nome, o valor e a parte de quem está aceso
     (senão, "12 meses" e o total), o arco engorda e os outros escurecem; a
     linha da tabela acende junto, e passar numa fatia traz a linha dela para a
     janela da tabela. Cada arco é um botão com nome ("BBDC4: R$ 529,58, 9,6% da
     renda"); o teclado entra por uma parada só (as setas, Home e End andam
     entre as fatias; Enter ou Espaço escolhem).
   - Nas duas, **entrar em "Outros"**: clicar em "Outros" (na tabela, na fatia
     ou Enter nela) troca a tabela (e a rosca) pela dos N pagadores de dentro,
     com o mesmo valor, parte e yield on cost de cada um, e um "← Voltar a
     todos os pagadores" no cabeçalho; o foco vai para o "Voltar" e, ao voltar,
     para "Outros". A tabela tem altura fixa (20 rem, 34 rem no celular) e rola
     por dentro; uma linha cortada embaixo mostra que há mais.
   - Nas duas, **filtrar por pagador**: clicar numa linha (ou na fatia) a
     destaca (fundo dourado, filete e "✓" no nome, `aria-pressed`) e filtra
     **Próximos pagamentos** e **Proventos lançados** só por ele; um selo
     "Filtro: BBDC4 ✕" no cabeçalho dos painéis filtrados limpa; clicar de novo
     no pagador também. Sem pagamento dele, a lista diz isso. O filtro de quem
     está dentro de "Outros" some ao voltar.
   - Com o olho fechado, o meio da rosca, o nome acessível dos arcos e a tabela
     saem mascarados; o título (percentual) fica.
5. **Estimativa da carteira de hoje** (linha de baixo, 1/3): o **título é o
   número**, "~R$ 2,1 mil por mês com a carteira de hoje" (`estimateTitle`),
   com a etiqueta "estimativa" à direita, no tamanho de título (menor que o
   recebido do topo); embaixo, "Por mês, líquido do IR retido na fonte; bruto
   ~R$ 2.133,80" (o bruto só quando difere). Sem nenhum ativo ainda (o
   histórico chega em segundo plano), o título é "Estimativa da carteira de
   hoje" e o corpo diz "Estimativa indisponível por enquanto." O líquido
   desconta o IR retido na fonte (o do JCP e os 30% das ações e REITs dos EUA),
   como o "Recebido em 12 meses". Quando algum ativo está **acima do
   habitual**, uma linha com ícone de alerta diz "~R$ X/mês de N ativos acima do
   habitual", com um ⓘ. A tabela dos **quatro** papéis que mais rendem tem
   Ativo (com o rótulo pequeno da fonte, "B3" ou "Yahoo"), Por mês (o líquido
   em destaque e, menor embaixo, "bruto R$ Y" quando difere) e Média 5 anos (a
   média por mês do habitual e, embaixo, a marca **"acima do habitual"** com
   ícone, texto e borda tracejada — no painel o texto visível é "acima" —, ou
   quantos anos entraram, ou "histórico curto"). Os papéis sem nenhuma fonte
   ficam listados embaixo. Com mais de quatro, **"Ver todos os N ativos"** abre a
   folha **"Estimativa por ativo"** com a lista inteira (Ativo, Cotas,
   **Último, por cota**, **Por cota em 12 meses**, Por mês e Média 5 anos; no
   rodapé, o total). A coluna que se chamava só "Por cota" era a soma do ano e
   se lia como o valor de cada pagamento ("o fundo paga 0,10, não 1,19"): agora
   as duas visões ficam à vista, cada uma com o nome dela e um ⓘ. **Último,
   por cota** é o valor de um pagamento (o mais recente dos 12 meses: líquido,
   o bruto embaixo quando difere) com quando, por extenso: "pago em 14/11", "a
   pagar em 15/12", "data com 31/10, pagamento a definir" ou, no Yahoo, "data
   ex 20/10"; sem pagamento nos 12 meses, diz isso. **Por cota em 12 meses** é
   a soma de onde sai o Por mês. As duas ordenam. A descrição da folha diz o
   que é cada uma. No ⓘ do título: de onde vem cada número e que não é
   extrato. Com o olho fechado, tudo isso sai mascarado, inclusive o título e
   o subtítulo.
6. **Histórico** (página Renda › Histórico; sem provento no livro, um painel
   diz que o histórico começa no primeiro provento, com os links para lançar e
   para importar da B3). Quatro visões — **Barras** (a principal), **Mapa de
   calor**, **Ano por mês** e **12 meses móveis** —; os controles ficam embaixo
   do título em **dois grupos com nome**: **Ver como** (as visões) e
   **Recorte** (o que muda o dado: **Data** — Pagamento | Data com —, **Valor**
   — Líquido | Bruto —, e as de cada visão: nas barras, **Intervalo** (mês,
   trimestre, semestre, ano), **Agrupar por** (total, classe, segmento, ativo) e
   **Período** (12 meses, 2 anos — o padrão —, 5 anos, tudo); no mapa,
   **Métrica**: R$ | DY | Yield on cost). Antes eram sete controles numa linha,
   sem dizer qual mudava o quê (proximidade e rótulo: o que muda a mesma coisa
   fica junto e com nome). "Data" e "Valor" têm o `Term` de data com e de
   líquido × bruto; o subtítulo marca "Proventos", e o do mapa, DY e yield on
   cost. "YoC" saiu: é "Yield on cost" em todo lugar. O ⓘ do título explica a data com, o
   líquido, a comparação do título e as duas contas do mapa. Método em
   [renda.md](renda.md).
   - **Barras**: o título é a conclusão (`historyStory`): o recebido do último
     ano contra o do ano anterior, "Nos últimos 12 meses entraram R$ 8,3 mil, 8%
     acima dos 12 anteriores". Por mês, as janelas são os 12 meses até o de hoje
     (a mesma do "Recebido em 12 meses") e os 12 antes deles; por trimestre,
     semestre e ano, os intervalos **fechados** do último ano ("Nos 4 últimos
     trimestres fechados…", "Em 2025 entraram R$ X, 25% acima de 2024"). Só
     compara quando o livro chega até a janela anterior e o período à vista a
     mostra; senão, só o recebido ("Nos últimos 12 meses entraram R$ 690,00").
     Agrupado, a frase é a do maior grupo ("Maior classe nos últimos 12 meses:
     FIIs, com R$ 515,00, 18% acima dos 12 anteriores"; "Outros" só quando não
     há outro). Embaixo, "Proventos líquidos por mês, pela data de pagamento,
     nos últimos 2 anos". No total, as barras são **cinza** e o recebido da
     janela que o título compara é **dourado** ("Últimos 12 meses" na legenda),
     com uma chave sobre cada janela e a soma escrita ("12 anteriores: R$ 7,7
     mil", "Últimos 12 meses: R$ 8,3 mil"; só o valor quando a janela é
     estreita). Agrupado, cada grupo tem a cor dele (classe, a da classe;
     segmento e ativo, as seis cores de "Quem pagou" pela ordem do histórico
     inteiro, e o resto em "Outros (N)"; ativo apagado é cinza), sem dourado.
     SVG próprio na largura real do painel (barra até 48 px), uma parte por
     grupo, de baixo para cima na ordem da legenda, com um vão de 2 px entre as
     partes; dentro de cada parte o recebido é cheio e o a receber, listrado na
     mesma cor. Eixo redondo (`niceScale`) com `money.axis`. Os rótulos do eixo
     rareiam para não se encostar (`nov/26`, `4T26`, `2S26`, `2026`). A legenda
     dá o nome e o total de cada grupo no período e o total; o balão de cada
     barra lista as partes; a tabela escondida, cada intervalo × grupo; o resumo
     do desenho começa pelo título. Período sem provento: "Nenhum provento nesse
     período." (e o título "Histórico de proventos").
   - **Mapa de calor** e **Ano por mês**: tabelas de consulta, com o rótulo
     "Proventos por mês e ano". O mapa: um ano por linha, janeiro a dezembro e o
     total ("Total" em R$, "No ano" em DY e YoC); cada célula traz o número e um
     fundo dourado em cinco passos pela fração do maior mês — a cor só reforça
     o número; zero e sem base ficam "–"; o mês com algo a receber tem borda
     tracejada; o parcial, um `*`; embaixo, a escala ("menos ▪▪▪▪▪ mais"). O
     **Ano por mês** são os mesmos reais do mapa, só os números (a mesma data e o
     mesmo valor escolhidos), com o total do ano em dourado. Abaixo de 760 px
     (ano por mês) ou 1000 px (mapa) de largura do painel, cada ano vira um
     bloco com os meses em grade e o nome do mês antes do valor: sem rolagem
     lateral.
   - Com o olho fechado, todo R$ (título, chave das janelas, eixo, legenda,
     balão, células, tabela escondida) sai mascarado; percentual, DY e YoC
     ficam.
   **Meses em que os ativos costumam pagar** (`TypicalMonthsPanel`), embaixo do
   histórico: a grade ativo × mês, as **Notas sobre o histórico** (agora com
   título) e o `HowToRead`: o seu número (`typicalReading`: "Em média, 11,8 dos
   23 ativos costumam pagar em cada mês; o mês mais vazio, fevereiro, tem 9."),
   o que mede e como ler (5/5 foi todo ano, 1/5 uma vez só; é o padrão do
   passado, não calendário garantido). "data com" leva `Term` no subtítulo.
7. **Renda projetada** (página Renda › Projeção, `IncomeProjectionPanel`; método em
   [`projecao.md`](projecao.md)): a renda dos próximos 12 ou 24 meses (botões
   no cabeçalho) em três cenários. **À vista fica o resumo**: o título é o
   cenário base (`projectionTitle`), "Cenário base: R$ 3 mil em 12 meses, R$
   247,62 por mês em média"; o subtítulo, o período e os outros dois cenários,
   "Proventos líquidos por mês, de dez/2026 a nov/2027. Pessimista: R$
   2.936,81; otimista: R$ 3.005,83." (era uma faixa de três números). Barras
   mensais do base em **cinza** (cenário, não a carteira de hoje) com o traço do
   pessimista ao otimista — o mesmo calendário dos últimos 12 meses —, o **mês
   mais alto** com o valor escrito sobre ele ("R$ 497,98 em mai/2027"), eixo
   redondo; o ponteiro mostra o mês, a faixa e cada tipo. Embaixo, as
   **premissas à vista** numa linha corrida (o CDI de hoje e o do fim do
   período, a base do papel, o IPCA, a amplitude e a data da pesquisa do Focus)
   e, quando há, quem ficou fora da conta. **À vista**, logo abaixo das barras,
   a conta por tipo: a linha que liga a projeção à estimativa ("A estimativa
   de hoje é R$ X por mês (12 meses). A projeção parte de R$ Y: …") e a tabela
   por tipo (com "como anda" e a coluna **"Ponto de partida, por mês"**, cada
   valor com a origem embaixo, e os três cenários de cada tipo) e o `HowToRead`
   (o seu número, `projectionReading`: "No cenário base, a renda média por mês
   fica 4% abaixo da estimativa de hoje (R$ 260,00 por mês); entre o pessimista
   e o otimista, de R$ 240,00 a R$ 260,00 por mês."). Embaixo, dois blocos com
   título, **abertos** (na página própria há lugar; antes eram recolheres):
   **Por ativo** (a conta de cada ativo) e **Premissas** (a linha das premissas,
   com `Term` em CDI, IPCA e Focus, e **Trocar premissas**, que refaz a conta
   com o CDI, o IPCA e a amplitude da pessoa, sem gravar nada; "Voltar ao
   Focus" desfaz; "Refazer a conta" é a ação primária da página). Se a consulta
   falha, o painel diz e oferece **Tentar de novo**. Sem ativo com estimativa, o título é
   "Renda projetada" e uma frase diz que não há o que projetar; se a consulta
   falha, o painel diz e a tela segue. Com o olho fechado, todo valor sai
   mascarado (título, subtítulo, valor do mês mais alto, balão, tabelas e o
   resumo do leitor de tela); percentuais e datas ficam.
8. **Proventos lançados** (o livro, no fim de Renda › Proventos): painel
   **aberto** (era recolhido: função atrás de sanfona conta como tirada), com
   "Os 30 mais recentes, do mais novo para o mais velho" no subtítulo e o selo
   do filtro de Quem pagou nas ações; a lista com apagar (confirmação na
   própria linha). O automático tem o mesmo selo, e a confirmação diz que ele
   não volta na próxima busca. Vazio, diz como lançar e leva a Carteira ›
   Importar da B3; em "Todas", só para ler (sem lixeira). Estreita, o nome do
   ativo nunca encolhe abaixo de 10rem: o estado, o valor e a lixeira descem
   para a linha de baixo.
   - **Siglas em Proventos**: "Proventos" e "líquidos" no subtítulo do mês a
     mês e de Quem pagou; "líquido" e "IR retido" no da estimativa; "Yield on
     cost" no cabeçalho da tabela de Quem pagou. O yield on cost da faixa fica
     só com o ⓘ da conta (número com ⓘ próprio não ganha `Term`).
9. **Lançar provento:** folha com ativo, tipo (chips), data de pagamento, valor
   por cota, quantidade e data ex opcional. **Em branco, a quantidade vale a do
   livro na data com** (não a de hoje): o campo mostra o número que o servidor
   vai usar ("Em branco vale o que o livro tinha na data com (09/11/2026)") e ele
   muda quando a data ex muda. Sem cotas naquela data, a folha avisa e só deixa
   lançar com a quantidade informada. A prévia é um **recibo**: bruto, IR
   retido e, embaixo de um filete, o líquido em destaque, com os valores
   alinhados à direita (JCP perde 15% até 2025 e 17,5% desde 2026, pela data de
   pagamento; dividendo e rendimento de ação ou REIT dos EUA, 30%, com um ⓘ que
   explica), e fala com `aria-live`. O campo "Imposto retido" já vem com esse
   padrão e é editável (`0` vale); em branco, o servidor aplica o mesmo padrão.
   Só vale para o lançamento novo: o que já está gravado não muda. Renda fixa
   por valor pede só o valor recebido.

Na tela **Aportar**:

- Abaixo do campo de valor, quando há caixa: "+ R$ 812 em caixa —
  **Incluir**" (proventos recebidos e vendas, menos o que aportes anteriores já
  usaram; ver o item 1 de "Aportar"). Incluir soma ao valor; "Tirar" desfaz. Só
  mexe no valor de entrada.
- No resultado, abaixo da manchete, uma frase com o selo "estimativa": "Este aporte soma ~R$ 35/mês
  de renda: sua renda vai de R$ 410 para R$ 445 por mês". Os dois números são
  líquidos do IR retido na fonte, a mesma estimativa da Renda. Cada cartão mostra a
  renda mensal que ele soma. O plano não espera o provedor de dividendos: sem
  histórico em cache ainda, a frase vira "Estimativa de renda indisponível por
  enquanto".
- Com o olho fechado (ver "Ocultar valores"), tudo isso sai mascarado — meta,
  barras, tabelas, rosca, prévia do lançamento e a quantidade em branco (o que o
  livro tinha na data com), a renda do plano, o caixa (saldo, detalhe e
  movimentos), o lucro total, os valores do yield on cost e as cotas da data com das pendências da B3 —, inclusive o que só o leitor de tela lê (`aria-label`,
  `aria-valuetext`, tabelas `sr-only`). Só a proporção (percentual) continua — o yield on cost é percentual e fica; o
  motivo de um yield ausente ("informe o preço médio") e o "parcial" do lucro
  total também, porque são texto, não valor.

### 9. Planejar › Objetivos

Página de Planejar (`#/planejar/objetivos`, uma linha em `NAV_AREAS`; antes, uma seção de Ajustes):
patrimônio total, valor numa classe e a meta de renda mensal (a mesma da tela
Renda, que também a mostra; uma linha sob o título aponta para lá). O título
leva o resumo (`pageSummary`, `features/objectives/needStory.ts`): com algum
prazo, "Com o aporte de hoje, 1 de 2 objetivos com prazo chega a tempo no
cenário base."; sem prazo, "Cenários com premissas à vista, não promessa. Com um
prazo, cada objetivo mostra quanto aportar por mês para chegar lá." O método fica
no ⓘ, inteiro em [`projecao.md`](projecao.md).

- **Em andamento**: uma **faixa de largura inteira por objetivo** (decisão do
  dono, 2026-12-04; antes, cartões de 340 px em grade), na ordem da leitura:
  quanto falta → quando chega → para chegar no prazo → e se → premissas e
  avisos. A partir de ~1100 px de faixa, as três primeiras perguntas ficam lado
  a lado (1 : 1,4 : 1), na mesma coluna em toda faixa, e os "faltam" se leem de
  cima para baixo; de ~720 a 1099, falta e prazo lado a lado e a curva na
  largura inteira embaixo; no celular, uma coluna. A grade é por
  `@container`, o DOM não muda.
  - **Cabeçalho**: o nome ("Patrimônio total", "Valor em Fundos Imobiliários",
    "Renda mensal (média)", "Renda mensal (todo mês)"), "Meta de **R$
    1.000.000,00** em reais de hoje · prazo dez/2034" (ou "· sem prazo"; o termo
    `prazo-desejado` no "prazo"), **"Estratégias deste objetivo"** (secundário
    suave, leva a `#/planejar/estrategias?objetivo=<id>`), Editar e Remover; no
    celular, o link vira um botão de largura inteira no fim do cabeçalho.
  - **Quanto falta** (o ponto focal, o maior número da faixa, em dourado):
    "Faltam **R$ 750.000,00** em reais de hoje" e a barra de hoje; com prazo,
    "Em reais da época, até dez/2034 · R$ 509.411,56" (a meta como número fixo,
    trazida a reais de hoje no mês do prazo; sem prazo, as leituras não se
    separam e a linha não aparece). Na meta de renda o título é sempre pela
    **média de até 5 anos** (`income_capacity`, sempre presente na meta de
    renda ativa): na média, "Faltam R$ 109,17 por mês · pela carteira de hoje,
    na média de até 5 anos", com "Se repetir os 12 meses · faltam R$ 76,33" e
    "Pelo recebido nos 12 meses fechados · faltam R$ Y" na lista ao lado; no
    piso, "Faltam R$ X no menor mês", "fev é o menor mês: R$ 310,00, pela média
    de até 5 anos", os meses que chegam à meta ("4 de 12") e os de baixo, todos
    com valor, e os 12 meses ao lado. Atingida numa base só, uma frase diz as
    duas ("Pelos 12 meses, a carteira já paga a meta; pela média de até 5 anos,
    faltam R$ 23,10."). Renda já coberta pela conta, mas não pelo recebido:
    "Faltam R$ 0,00 pela média de até 5 anos: a carteira já paga a meta, com
    folga de R$ 12,40…", e o bloco do prazo some.
  - **Quando chega**: o título (`h4`) é a data do base na leitura escolhida,
    contra o prazo ("Cenário base: a meta chega em dez/2039, 5 anos depois do
    seu prazo." · "…, 7 meses antes do seu prazo." · "…, no mês do seu prazo.";
    sem prazo, "(daqui a 13 anos)"). O seletor "Leitura da curva" (termo
    `real-nominal`) tem **Reais de hoje primeiro e aberto** (decisão 5): a meta
    com o poder de compra de hoje é o título; reais da época ficam ao lado. A
    **curva** (`ProjectionChart`, SVG próprio): a linha do base, a faixa do
    pessimista ao otimista, a meta tracejada em `--chart-reference` com o nome
    na linha, o **ponto** onde o base cruza a meta com o mês escrito e um
    **traço em pé** no prazo, na mesma cor de referência, com "Prazo dez/2034"
    no topo (a curva vai até o prazo guardado; um "só para ver" além do fim não
    tem traço). O resumo do leitor de tela começa pela conclusão e cita o prazo;
    há a tabela de ano em ano. As **outras datas** numa lista: "Otimista",
    "Pessimista" (na leitura escolhida) e a outra leitura com o nome ("Em reais
    da época · ago/2035 no base").
  - **Para chegar no prazo** (`GET /objectives/{id}/need`): o campo "Prazo"
    (`DeadlineField`, o **mesmo componente** de Estratégias). Trocar o mês
    **recalcula sem guardar** (decisão 3); embaixo, o estado escrito:
    "guardado", "sem prazo" ou "só para ver · Guardar este prazo · Voltar a
    dez/2034" ("Voltar a sem prazo" sem prazo guardado). Só o "só para ver" vai
    na consulta; sem ele, o servidor usa o prazo guardado. Mês de hoje ou passado:
    "Escolha um mês depois de dez/2026." no campo, sem perguntar ao servidor (o
    422 `deadline_in_the_past` dá a mesma frase). O título (`needText`): "Para
    chegar em dez/2034, a conta pede R$ 5.335,64 por mês no cenário base: R$
    2.935,64 a mais que a premissa."; acima de 3 vezes, "…: 4,2 vezes o seu
    aporte médio."; "O aporte de hoje já basta para dez/2034: … R$ 500,00 a
    menos que a premissa."; "No cenário base, a meta chega em dez/2034 sem
    aporte novo."; sem conta, "Sem conta para este prazo: <o motivo>." Não
    existe "impossível": o número, os três cenários e as vezes. A lista dos
    três cenários em reais de hoje, com a taxa ("Otimista (7,10% ao ano) · R$
    4.447,72"), mais "Em reais da época (a meta como número fixo) · R$ 3.290,93
    no base". Sem prazo: "Sem prazo escolhido. Escolha um mês no campo acima…".
    Prazo guardado que já passou: diz, sem conta. Falha do `/need`: "Não
    consegui calcular o aporte para o prazo agora." e "Tentar de novo", só aqui
    e no "e se"; o resto da faixa segue.
  - **E se as premissas forem outras?** Duas tabelas (`DataTable` num `Panel`
    compacto, título-conclusão `h4`), lado a lado a partir de ~900 px e uma
    embaixo da outra no celular: "Entre 0% e 8% ao ano acima da inflação, a meta
    chega entre abr/2037 e jan/2053." (rentabilidade real 0, 2, 4, 6, 8% e a
    premissa: o aporte para o prazo e quando chega com o aporte de hoje; na
    renda, o **rendimento do dinheiro novo** 4–12% com o capital à vista) e
    "Com o dobro do aporte de hoje, a meta chega em ago/2035, 4 anos e 4 meses
    antes." (metade, o de hoje, 1,5 vez, o dobro). A linha da premissa vai em
    negrito com "(sua premissa)" ou "(o de hoje)": nunca só cor. O termo
    `sensibilidade` no subtítulo. Os cabeçalhos quebram em duas linhas para as
    três colunas caberem em 390 px sem rolar de lado; na renda (quatro
    colunas), a tabela empilha no celular, um número por linha com o rótulo à
    esquerda. Taxa sem aporte que chegue ao prazo diz "sem conta", nunca traço.
  - **Premissas e avisos** (rodapé da faixa): a linha de premissas
    (`premiseSummary`, agora com a inflação: "R$ 2.400,00 por mês · 5,10% ao
    ano acima da inflação · proventos reinvestidos · inflação de 4,25% ao ano")
    e o ⓘ "Todas as premissas e de onde vem cada uma", como antes; embaixo, os
    **avisos das premissas**, ⚠ e frase inteira, todos à vista, um por
    condição: a rentabilidade medida em 12 meses ("um ano não é premissa de
    longo prazo"); o livro curto ("O aporte de R$ 2.400,00 é a média do
    dinheiro novo de 7 meses do livro; com pouco histórico, essa média muda
    rápido.", com `contribution_months` entre 1 e 11); na renda, o rendimento
    do dinheiro novo pela média de até 5 anos com os 12 meses entre parênteses,
    as bases que diferem em mais de 10% (as duas com valor), os ativos que não
    pagaram nada em 12 meses (com os nomes) e o histórico de 5 anos ainda em
    leitura, e a estimativa que falta.
  - **Como ler**: dois, embaixo da lista em andamento (um por desenho): o das
    curvas (agora com "o traço em pé, o seu prazo") e o do "e se". O botão
    "Como ler" do cabeçalho liga e desliga os dois.
  - Carregando: um esqueleto por faixa; o `/need` chega depois, com esqueleto
    só no prazo e no "e se", e mantém a resposta anterior enquanto o mês "só
    para ver" muda (a faixa não pisca).
- **Renda: o recebido no título, a previsão embaixo** (decisão do dono,
  2026-12-04). "Faltam R$ X por mês" vem do recebido nos 12 meses fechados
  (no todo mês, do menor mês recebido); a linha de baixo diz a previsão, no
  condicional, pelos ativos de hoje nas duas bases ("pagariam R$ X por mês
  pela média de até 5 anos (12 meses: R$ Y)"), e as linhas "Previsão pela
  média de até 5 anos" e "Previsão se repetir os 12 meses" dizem o que
  faltaria ou a folga. Com a previsão acima da meta e o recebido abaixo, a
  linha de baixo ganha o tom do destaque (`objective-band__covered`) e explica
  por que o recebido ainda não chegou; o título de "Quando chega" passa a ser a
  data do recebido, só com os ativos de hoje ("Pelo recebido, a meta chega em
  mai/2027…"). Nada diz "já paga", "já atingiu" ou "meta alcançada" antes do
  recebido.
- **Degraus**: vários objetivos do mesmo tipo (o tipo e, na classe, a classe)
  ficam juntos na lista em andamento, do menor valor para o maior, e cada
  faixa leva ao lado do nome a pílula "Degrau 2 de 3" (`.objective-step`:
  contorno `--border-strong`, texto `--text-muted`, `--text-xs`). Cada uma tem
  o seu "faltam". Nos seletores (Estratégias, Aportar) e em "Seus objetivos",
  o nome que se repete leva a meta junto ("Renda mensal (média) · R$ 500,00
  por mês", `listedName`).
- **Conquistas** (antes "Concluídos"): a seção "Conquistas", a mais recente
  primeiro. O cartão (`.conquest`) é um prêmio, não um arquivo morto: borda e
  um halo de canto em `--gold` misturado ao vidro, o selo redondo com o troféu
  (`IconTrophy`) no degradê `--gold-1` → `--gold-2` com tinta `--gold-ink`, a
  meta em `--gold-text` ("Meta de R$ 500,00 por mês conquistada") e a barra
  cheia em `--success`. Embaixo, uma lista de definição: "Conquistada em", "Levou"
  (da criação à conquista, "1 ano e 2 meses desde a criação"), na renda o
  recebido do dia da conquista e o "Próximo degrau" do mesmo tipo com o que
  falta para ele. Na primeira vez que a conquista aparece, o selo entra com
  `conquest-arrive` (escala de 0,6 a 1, um giro de 12° que assenta, em
  `--chart-dur-draw` com `--ease-out`, depois de `--dur-slow`); as já vistas
  ficam guardadas no navegador (`prumo.conquests.seen`) e não brilham de novo.
  Com menos movimento, a regra global de `base.css` tira a animação e o selo
  nasce pronto. A conquista nunca some sozinha: só a pessoa apaga, pelo menu
  do cartão. A cor nunca vai sozinha: o estado, a data e o troféu estão
  escritos ou desenhados.
- **Novo objetivo / Editar** (folha): tipo (patrimônio, classe ou renda mensal;
  com uma meta de renda já criada, a folha avisa que a nova vira mais um
  degrau), classe, "Como a renda conta"
  (a média por mês ou todo mês, o menor mês de 12), a meta e as premissas: a
  chave "Informar o meu aporte" (desligada, a média do livro), a chave
  "Retirar os proventos todo mês" e os campos de taxa em grade (rentabilidade
  acima da inflação ou crescimento dos proventos, inflação, rendimento do
  dinheiro novo, amplitude). Campo de taxa em branco é o padrão, e cada um diz
  qual é e de onde vem ("Padrão: 4,25%: o IPCA esperado pelo Focus…"); fora da
  faixa, o campo explica e o botão trava. Na edição o tipo e a classe são texto
  fixo. Depois de "Meta" (com a dica "Em reais de hoje: o poder de compra de
  agora. A leitura em reais da época aparece ao lado, na tela."), o campo
  **"Prazo (opcional)"** (mês/ano), com "Com um prazo, o Prumo mostra quanto
  aportar por mês para chegar lá, em três cenários." e, ao sair do campo com um
  mês de hoje ou passado, "Escolha um mês depois de dez/2026." (o botão trava);
  vazio, sem prazo. "Como a renda conta" diz cada opção: "Média por mês: a soma
  do ano ÷ 12." · "Todo mês: o menor mês do ano precisa chegar à meta." Remover
  pede confirmação no próprio cartão.

Na tela **Aportar**, abaixo do resultado do plano, um painel "Seus objetivos"
(só aparece com objetivo ativo; se a consulta falha, some e o plano segue):

- "Com este aporte, você chega a **25,6%** da meta de R$ 1.000.000 (hoje,
  25,0%)." Se o aporte fecha a meta: "você completa a meta de R$ …".
- "Com aportes assim, a meta chega em **mar/2032** em reais de hoje (fev/2031
  em reais da época)." (com aporte informado: "Com aportes de R$ 1.500 por mês,
  …"). A data é a do cenário base com a meta em reais de hoje (decisão 5;
  `projection_today`), com a da época ao lado, e conta a partir do valor que a
  carteira passa a ter com o aporte. Com `objective_effects` no plano (frentes
  de Estratégias, 2026-12-04), todos os objetivos entram, a meta de renda
  inclusive ("Pela média de até 5 anos, a renda vai de … para …"), e o objetivo
  escolhido em "Para qual objetivo?" vem primeiro, com o rótulo "Objetivo deste
  aporte" (fundo dourado a 16%, texto na tinta do texto). Sem o campo, vale o
  `/objectives/impact` de antes, e nele a meta de renda não entra.
- Uma barra fina com o que a meta já tem (cinza) e o que o aporte soma
  (dourado), só como reforço do percentual escrito.
- As duas premissas principais (aporte e rentabilidade acima da inflação)
  ficam no ⓘ de cada objetivo ("Premissas da conta: …"), e o link "Trocar
  premissas" leva a Planejar › Objetivos, onde estão todas e se troca cada uma.
- Com o olho fechado, a meta e o aporte saem como `R$ ••••`, inclusive nos
  `aria-valuetext` e nos campos da folha; ficam o percentual, o mês estimado e
  os nomes.


### 9.1 Planejar › Estratégias (`#/planejar/estrategias`)

Página de Planejar logo depois de Objetivos ("Como chegar lá?"). Mostra, para
um objetivo em andamento, os caminhos de aporte lado a lado: pela meta da
carteira, um direcionado por classe e o sob medida. Informa e compara, nunca
recomenda: o rótulo "Cenário para estudo … Não é recomendação." fica à vista
(`role="note"`) e um teste de palavras (`strategyWords.test.tsx`) varre todo
texto fixo, toda frase montada e a tela renderizada, inclusive `aria-label`.
Método em `metas-pesquisa/proposta.md`; contrato e o adaptador do servidor em
`metas-pesquisa/contrato-f1.md`.

- **Cabeçalho**: o resumo é a resposta ("Para R$ 500 por mês faltam … Os
  caminhos pedem capitais diferentes…"). Ao lado, o objetivo (segmentado até
  quatro objetivos em tela larga, `select` no resto, com `?objetivo=` no
  endereço; o link "Estratégias deste objetivo" de Objetivos chega aqui), o
  **Prazo** (o mesmo `DeadlineField` de Objetivos, com o mesmo estado escrito:
  "guardado", "só para ver" ou "sem prazo", e "Guardar este prazo" / "Voltar a
  dez/2028" quando o prazo é só para ver) e o "Como ler". O prazo guardado vem
  do servidor (`saved_deadline`, `deadline_source`); a consulta só leva
  `deadline` com um "só para ver". Prazo guardado que já passou: a frase diz,
  e o aporte por mês espera um mês depois de hoje.
- **Lado a lado (2.1)**: a tabela é a peça principal. Uma linha por caminho,
  com o nome em negrito e, no balanceado, "onde o Aportar poria: …". Colunas:
  na renda, o rendimento do dinheiro novo, o capital (média e todo mês), o
  **prazo com o aporte de hoje** (hoje · época, com a **faixa** do otimista ao
  pessimista numa terceira linha: "faixa: 13 a 16 meses") e o **aporte por mês
  até o prazo** (o valor; "sem aporte novo"; "o aporte de hoje já basta" numa
  linha a mais; ou o motivo de não haver conta, "sem conta: o dinheiro novo
  deste caminho não rende proventos", nunca um traço mudo); no patrimônio e na
  classe, renda depois (média em cima, 12 meses embaixo, em tinta apagada) e
  maior fatia de um ativo; em todos, distância da meta hoje → fim (o verbo, "aproxima" ou
  "afasta", vem antes do número), virada, aporte de volta no fim e "No
  Aportar" (botão "Escolher"; na escolhida, o selo "Vem escolhida no Aportar"
  e "Tirar a escolha"). O cabeçalho ordena ao clicar; onde o nome tem termo do
  glossário (um botão), a seta ao lado é o botão de ordenar. A linha que não fecha a conta fica com o motivo
  escrito no lugar do número, nunca vazia. Abaixo de 1100 px de **contêiner**
  vira um cartão por caminho (dois por linha a partir de 700 px, um no
  celular), com cada número rotulado (`data-label`). Embaixo, "Montar um
  direcionado com mais de uma classe" (chips de classe com a parte de cada
  uma, e "Pôr no quadro").
- **A meta da carteira (2.2)**: pequenos múltiplos, um por caminho, com as
  barras das classes antes → depois e a meta em tracejado, na mesma escala.
  "Um aporte" × "O caminho inteiro" num segmentado.
- **De onde vem o rendimento (2.3)**: as cinco janelas de 12 meses de cada
  ativo, a média, o rendimento líquido e as marcas (corte, alta, histórico
  curto…) em frase, com o número que a marca cita. É uma tabela até 820 px de
  contêiner e cartões abaixo disso.
- **Mês a mês (2.4, só renda)**: uma faixa de 12 barras por caminho, todas na
  mesma escala, com a meta tracejada. O mês abaixo da meta é listrado (a cor
  nunca vai sozinha) e a linha "Abaixo da meta: jan R$ …" diz os meses por
  extenso. Os caminhos que não fecham são citados pelo nome, sem faixa.
- **No tempo (2.5)**: a curva do cenário base de cada caminho (`curve` do
  servidor, a mesma grade de meses em todos), a do caminho escolhido (ou do
  balanceado) em dourado, as outras no cinza de contexto, a meta tracejada
  (`--chart-reference`) e o prazo marcado. "Reais de hoje" × "Reais da época".
  A legenda embaixo dá o nome inteiro e o último valor (o rótulo na ponta
  cortava "Direcionado a …" em "D…").
- **E se o rendimento for outro (2.6)**: as taxas em ordem (na renda, 4 a 12%
  e uma linha por caminho com o rendimento dele; no valor, 0 a 8% e a
  premissa), e as linhas do caminho e da premissa com o nome em negrito. O
  aporte para o prazo diz "sem prazo" ou "sem conta" em vez de traço. Abaixo de 560 px de contêiner,
  empilha. Nada rola de lado.
- **Estados**: carregando (esqueleto do quadro), erro ("Tentar de novo"), sem
  objetivo em andamento ("Criar um objetivo"), sem metas por classe (o
  balanceado diz por que não divide e a distância some), sem prazo ("o aporte
  por mês aparece quando houver um mês no campo Prazo") e janela sem dado
  (em branco escrito, não zero).
- **Movimento**: o da casa. O corpo do painel reentra ao trocar o segmentado,
  as barras crescem em cascata contida e a curva entra desenhando. Trocar o
  prazo ou o sob medida mantém os números de antes na tela até os novos
  chegarem, sem esqueleto piscando.

Na tela **Aportar**, antes do "Calcular":

- **"Como este aporte entra?"**: segmentado "Pela meta da carteira" ×
  "Direcionado" (o primeiro desligado, com o motivo escrito, quando não há
  metas por classe). No direcionado, os chips de classe com a fatia e a meta
  de cada uma e a parte de cada classe quando há mais de uma. Antes de marcar,
  a frase é instrução em tinta apagada; com as partes fora de 100%, vira o
  aviso âmbar e o "Calcular" trava, com o motivo ligado por
  `aria-describedby`.
- **"Para qual objetivo?"**: `select` com os objetivos em andamento. O
  objetivo traz o caminho guardado em Estratégias ("Vem da estratégia
  escolhida em Estratégias. Ver") e fica lembrado para o próximo aporte.
- Trocar o caminho com o plano na tela refaz a conta na hora e limpa as
  marcas de Comprei, com aviso.
- **O plano**: o cabeçalho diz "O plano: N ativos" (antes "Compre N") e o
  caminho ("Direcionado a FIIs · para Renda mensal (média)"). O painel de
  classes ganha no título o efeito na meta ("Este aporte aproxima a carteira
  da meta: de 35,76 para 35,04 p.p."), a linha de como a classe se move e o
  "Aporte de volta à meta". A folha de registro diz o caminho gravado.
- **"O mesmo valor em cada caminho"** (no fim do plano, depois de "Seus
  objetivos"; `POST /plans/paths`, uma chamada com o valor do plano, o sob
  medida do seletor, se houver, e as classes da cesta, se ela está no
  seletor): título "Com R$ 6.000,00, 2 dos 5 caminhos aproximam a carteira
  da meta." e uma linha por caminho, na ordem do quadro de Estratégias, com a
  cesta antes do sob medida (etiqueta "só os da carteira recebem"), com Investido · Distância depois (o número e a palavra,
  "aproxima", "afasta" ou "não muda", nunca seta) · Renda a mais por mês
  (média · 12 meses). Cada linha é um botão: tocar troca o seletor e refaz o
  plano; a do caminho de agora fica marcada (`aria-pressed`, fundo dourado
  suave e borda). Quatro colunas no computador; no celular, empilha com o
  rótulo à esquerda. Olho fechado mascara os R$; os p.p. ficam. Se a conta
  falha, o painel some e o plano segue.
- **Carteira › Aportes, Todos os aportes**: o aporte registrado pelo Aportar
  leva a linha "Pelo Aportar: direcionado a FIIs · Renda mensal (média) ·
  distância 5,00 → 4,41 p.p. · …" (o caminho, o objetivo e a distância antes →
  depois). Os de antes da versão dizem "Pelo Aportar: sem caminho registrado".

### 9.2 Planejar › Ganhar de um índice

O objetivo de rentabilidade relativa: a carteira contra CDI, IPCA, Ibovespa,
IFIX ou S&P 500 em reais (método em [estrategias.md](estrategias.md) § "Ganhar
de um índice"; API em [api.md](api.md)). Não tem prazo nem valor em reais, e
mora nas mesmas telas dos outros objetivos.

- **A folha** ("Novo objetivo", "O que medir" = "Ganhar de um índice"): índice
  (`select`, com o `Term` e uma linha do que é cada um), "Como comparar" só no
  CDI (rádio "Um percentual do CDI" × "O CDI mais uma taxa ao ano"; nos outros,
  taxa ao ano fixa e 0 é o próprio índice), o valor com o sufixo ("% do CDI",
  "% ao ano") e a janela principal (12, 24, 36, 60 meses, desde o começo,
  desde que criei). A confirmação em `<output>` lê o objetivo em uma frase. A
  janela maior que a carteira é aviso ("só fecha em 10/03/2028"), não trava.
  Editar troca só o valor e a janela; índice e regra ficam (outro objetivo).
- **A faixa** em Objetivos, depois das faixas de valor: título "Ganhar de 110%
  do CDI", três blocos (o placar da janela principal com o número grande e a
  palavra "acima"/"abaixo"/"empatou", a carteira-sombra em reais, "Daqui para
  frente" com o retorno para empatar e a conta de empate) e, embaixo, a
  tabela das **seis janelas sempre abertas**, a principal marcada pelo nome.
  Janela sem placar ocupa a linha com o motivo e a data ("A carteira começa
  em 10/03/2023 … Fecha em 10/03/2028"; "Sem dado do S&P 500 em reais no
  começo desta janela"), nunca zero. A coluna do índice some quando o alvo é
  o próprio índice; "% do CDI" só no CDI. No celular a tabela empilha com o
  nome da coluna antes do valor. Índice diário ou de nível com mais de uma
  semana de atraso ganha a nota de até quando foi publicado.
- **A conquista**: no primeiro fim de mês fechado em que a janela principal
  (de 12 meses ou mais) fica acima, com o índice publicado até lá, o objetivo
  vira cartão em Conquistas ("conquistado no fechamento de ago/2026") com
  "Naquele dia" e "Hoje" lado a lado. O cartão escreve o alvo guardado naquele
  dia. A conquista fica; o placar de hoje segue mudando e pode estar abaixo,
  escrito. Editar uma conquista avisa que trocar o valor ou a janela a apaga
  (o objetivo volta para em andamento).
- **IPCA**: o placar para no último mês publicado, dos dois lados, e a nota
  diz "IPCA publicado até out/2026: carteira e índice param em 31/10/2026".
- **Conta de empate**: a frase diz que o resto é tudo fora da Renda Fixa,
  Treasuries incluídos.
- **Estratégias, visão 8** (o seletor lista os de índice, os conquistados com
  "(conquistado)"): rótulo de estudo próprio e quatro painéis com título-
  conclusão, base e "Como ler": (1) o placar por janela em halteres (ponto da
  carteira, anel do alvo, traço em pé no zero) ou tabela, com a leitura do
  CDI líquido de 15% ao lado; (2) a diferença em reais por janela em barras
  divergentes do zero, com a tabela base · sombra · hoje; (3) a conta de
  empate com o campo "Taxa da Renda Fixa" em % do CDI (vira % ao ano no
  pedido; Enter ou sair do campo aplica; "Voltar ao padrão"), a conta numa
  linha, a barra das duas fatias e o retorno para empatar por janela; (4) a
  frequência histórica dos outros índices em janelas móveis desde 2011, por
  índice ou por janela, com a faixa mín–máx, a mediana e o zero desenhados na
  linha. É fato sobre índices: o título dá a faixa de vezes acima, sem
  ranking.
- **Aportar**: em "Seus objetivos", cada objetivo de índice diz que o aporte
  não muda o placar (a cota não mexe com aporte) e como a fatia da Renda Fixa
  move a conta de empate ("Renda Fixa vai de 40,0% para 35,0%; o resto
  precisa render +14,83% → +14,50%"). Sem barra: não há meta em reais.
- **Ibovespa, IFIX e S&P**: sem conta para frente, escrito ("não existe
  projeção pública dele, como o Focus faz para o CDI e o IPCA").
- **Olho fechado**: os R$ da sombra viram máscara e a frase troca o valor por
  "valeria outro valor"; os % ficam.
- **Palavras**: o texto passa pela lista de palavras banidas
  (`benchmarkWords.test.tsx`); "Passado não garante futuro" vai na base de
  todo placar.

### 10. Impostos

Área própria, em **duas páginas com nome** (decisão do dono, 2026-12-01: tela
longa vira páginas; eram 5,4 telas em 1440 e 12,9 no celular, com a declaração a
quatro telas de rolagem):

- **Imposto do mês** (`#/impostos`, o endereço de sempre), título "Quanto devo
  de imposto?": a resposta do topo (item 0), os meses do ano com o DARF e o
  prejuízo a compensar (3), o isentômetro (4), as transferências entre
  titulares, o que ficou fora da conta dos meses, o saldo de antes do Prumo e
  "Como cada mês foi apurado" (6). Com o "Como ler" no cabeçalho.
- **Declaração anual** (`#/impostos/declaracao`), título "O que vai na
  declaração?", com o resumo "Ano-calendário 2026, no IRPF 2027: Bens e
  Direitos, rendimentos, renda variável e o exterior (Lei 14.754), campo a
  campo para copiar.": a declaração (5), o bloco **Exterior: Lei 14.754**
  (5b), o que ficou fora da declaração e o que o Prumo cobre. Abre
  no ano que se entrega agora (`declarationYear`): de janeiro a maio, o ano que
  passou; no resto do ano, o de hoje.

As duas têm os chips do ano, o titular (com mais de uma carteira) e o aviso de
responsabilidade; a escolha do ano é de cada página. **O que ficou fora da
conta** é um painel **aberto** em cada página, com o título que conta
(`skippedTitle`: "2 itens ficaram fora da conta"): o dos meses (`months.skipped`)
no Imposto do mês, o da declaração (`irpf.skipped`) na Declaração anual — é dado
que muda o DARF e a declaração, não método. "Como cada mês foi apurado" é um
painel aberto, com a contagem no subtítulo, em que cada mês é uma linha que abre
(detalhe por linha); "O que o Prumo cobre" é um painel aberto no fim da
Declaração anual, com a contagem no subtítulo e as fontes marcadas
(`Term id="fontes-receita"`: IN RFB e P&R). Termos com `Term`: DARF e
prejuízo a compensar (cabeçalho da tabela), isentômetro (subtítulo), operação
comum (frase do isentômetro), day trade (como ler do prejuízo), IR retido (a
apuração do mês), IRPF e Bens e Direitos (resumo da declaração). "Como ler" no
isentômetro e no prejuízo a compensar (o que mede e como ler; sem "O seu
número", porque o título e a linha embaixo da tabela já dizem o número).
Erro de carga com "Tentar de novo" nas duas páginas. A regra e a ligação com o
livro estão em `docs/ir.md` (não mudou).

**Layout denso** (`<Page>`): o título é uma linha com o ⓘ da explicação, e os
chips do ano-calendário ficam à direita dele (no Imposto do mês, depois do
"Como ler").

0. **Resposta do topo** (`taxStory.ts`), no resumo do cabeçalho: se há DARF
   em atraso ou a pagar, **de todos os anos com regra** (o DARF de dezembro
   vence em janeiro, no ano seguinte), com o mesmo `StatusPill` da tabela e
   cada mês citado como link: "**Em atraso**: 3 DARFs somam R$ 1.498,80: junho
   de 2025, maio de 2026 e setembro de 2026." (os a pagar vão no fim: "Mais 1 a
   pagar até 31/12/2026."); sem atraso, "**A pagar**: 1 DARF de R$ 120,00 até
   31/12/2026: novembro de 2026."; sem nada, "**Em dia**: Nenhum DARF em
   aberto.". Com atraso, a frase sobe para a tinta do texto. O link do mês abre
   o ano dele, rola até a linha, põe o foco no nome do mês e marca a linha;
   trocar de ano pelos chips tira a marca. Mais de três meses em atraso: só o
   mais antigo vai citado. Os valores vão com centavos (é o que se paga). Sem
   todos os anos lidos, a tela não afirma nada (sem resumo).
1. **Aviso de responsabilidade**, sempre visível no topo (`role="note"`), em
   faixa dourada e **em uma linha** em 1440: "É uma estimativa: não substitui o
   contador nem o informe da corretora. A responsabilidade é de quem declara."
   O cálculo a partir do que foi lançado, "não é orientação tributária", o
   programa da Receita e "Confira cada DARF… multa e juros" vão no ⓘ da faixa.
2. **Ano-calendário**: chips com os anos que têm regra (hoje 2025 e 2026). Abre
   no ano de hoje; sem regra para ele, no último com regra. Ano sem regra no
   servidor vira um cartão de erro com o motivo ("ainda não a de 2027"), nunca
   a conta de outro ano.
3. **Meses do ano** (`DataTable`, esquerda, 2/3): uma linha por mês: vendas de
   ações, imposto do mês, DARF (código e valor), vencimento e situação. A
   situação é um `StatusPill` escrito, "A pagar" (dourado, com ícone) ou "Pago"
   (verde, com ícone), com o botão "Marcar como pago"/"Desmarcar" na linha (o
   nome acessível diz o código e o mês). DARF abaixo de dez reais aparece como
   "abaixo do mínimo, soma no mês seguinte". Se o valor mudou depois de
   marcado, a linha avisa. As regras do DARF (6015, 4600, vencimento, mínimo de
   dez reais) estão no ⓘ do painel. Embaixo, o prejuízo a compensar em 31/12.
   No celular a tabela empilha, e o mês sem nada fica só com o nome. DARF
   vencido e não pago leva o selo "Em atraso" (vermelho, com ícone e escrito) e
   o botão **Multa e juros**, que abre uma `Sheet`: o dia do pagamento (campo
   de data, abre em hoje), e numa lista de termos o imposto, a multa (a taxa e
   a conta "0,33% × N dias, até 20%"), os juros (a taxa e a Selic de cada mês,
   por extenso, "+ 1% no mês do pagamento") e o total; mês sem Selic é dito
   ("Falta a Selic de novembro de 2026") e o total fica em traço; embaixo, o
   que vai em cada campo do DARF e a fonte.
   A coluna **Prejuízo a compensar** diz, mês a mês, o saldo de cada grupo
   que teve prejuízo ("Fiagro R$ 100,00", ou "zerado"), e embaixo "compensou
   R$ …" ou "mais R$ … no mês"; o cabeçalho quebra em duas linhas e, na coluna
   mais estreita (iPad deitado), a linha do DARF quebra entre o código e o
   valor, para as seis colunas caberem sem rolar de lado. Empilhada, a
   situação toma a linha inteira. Embaixo da tabela, o prejuízo de 1º de
   janeiro e o de 31/12. As regras do prejuízo (cada grupo só com o seu;
   cripto não compensa) estão no ⓘ do painel.
4. **Isentômetro** do mês de hoje (dezembro, num ano passado), na coluna da
   direita. O **título é a conclusão** (`exemptionTitle`): "Ainda cabem R$
   8.000,00 em vendas de ações isentas em novembro", "As vendas de ações de
   novembro passaram R$ 5.000,00 do limite de isenção" ou, no ano que passou,
   "As vendas de ações de dezembro de 2025 ficaram R$ X abaixo do limite de
   isenção" / "Nenhuma venda de ações em dezembro de 2025"; o R$ com centavos
   (o compacto arredondaria para cima o que ainda cabe) e pela máscara. O
   subtítulo diz o que se mede: "Isentômetro: vendas de ações e units no mês
   contra o limite de 20 mil reais". Embaixo, "R$ 12.000,00 de R$ 20.000,00" e
   o percentual na mesma linha, a barra (a `LimitBar`: cinza de contexto dentro
   do limite, vermelha só quando passa, e o fio neutro no limite, sem o prumo
   dourado da meta) e a frase do que isso faz com o lucro: "O lucro das ações em
   operação comum neste mês é isento." ou "Passou do limite: o lucro das ações
   neste mês paga 15%.", em vermelho e escrito (a cor só reforça). O lembrete de que ETF, BDR e FII não têm essa isenção vai no ⓘ;
   a cripto contra o limite dela continua escrita quando houve venda.
   Abaixo, o **Saldo de antes do Prumo**: o que foi informado (ou "a conta começa
   do zero em 1º de janeiro de 2025") e "Informar saldo"/"Editar saldo", que
   abre o ano (chips) e os seis campos de dinheiro em duas colunas. Na
   Declaração anual, o recolher **O que o Prumo cobre** (método; a
   contagem "10 calcula · 10 fora"; dentro, cada regra do ano em negrito, a
   frase com os números da tabela do servidor e a fonte em letra miúda, e o que
   fica fora — opções, termo, futuro, exterior, corretora… — com o porquê). Os
   limites da regra vão por extenso ("20 mil reais"): é regra, não valor da
   pessoa.
5. **Declaração do ano** (painel de largura inteira). O título conta o que há
   para preencher (`declarationTitle`: "Declaração de 2025: 7 bens, 4 linhas de
   rendimento e 3 meses de renda variável"; contagem, nada a mascarar) e o
   seletor do painel (`Segmented`, lembrado em `impostos.declaracao`) troca
   entre **Ficha a ficha** (a que abre) e **Resumo**. **Ficha a ficha**
   (`ProgramSheets`, docs/ir.md § 9): no topo, uma faixa neutra diz "Sem
   arquivo para importar" e por quê (o resto no ⓘ), com "Imprimir ou salvar
   em PDF"; o passo a passo no IRPF do exercício; e cada ficha com "Baixar
   CSV" no título: Bens e Direitos, Rendimentos (isentos e exclusivos) e Renda
   Variável em grade de cartões (`minmax(min(100%, 19rem), 1fr)`: um por linha
   no celular), cada cartão com os campos na ordem do programa (o rótulo à
   esquerda, o valor e o "Copiar" à direita, a dica miúda embaixo; a
   discriminação, longa, com o texto embaixo do rótulo); na renda variável, por
   mês e por ficha, "Você digita" e "O programa calcula (confira)" numa tabela
   miúda com uma coluna por grupo, e o imposto pago; e os DARFs do ano numa `DataTable`. O "Copiar" diz no nome o
   campo e de quem é, nunca o valor, e leva o valor só no clique; com o olho
   fechado a tela inteira (inclusive a discriminação) sai mascarada e avisa que
   a impressão também. A impressão (`@media print` com `html.tax-printing`)
   deixa só as fichas, sem botões. **Resumo**: **Bens e Direitos** numa
   `DataTable` (ticker com o ícone, ficha com grupo, código e rótulo com acento,
   quantidade, situação em 31/12 pelo custo, preço médio) com **Copiar** por
   linha; abaixo, **Rendimentos** numa `DataTable` só, uma linha por fonte
   pagadora em cada código (a ficha, "Isentos · Código 09" com o rótulo, e o
   total do código quando há mais de uma fonte; o nome da fonte com o CNPJ e os
   tickers embaixo, ou "CNPJ não encontrado na CVM"; o valor, líquido e
   bruto/retido no JCP; "Copiar"), o lucro isento das próprias vendas (20, 05)
   como "Lucro das suas vendas no ano" e nenhuma linha para código sem valor;
   **Copiar o relatório** e os ⓘ azuis das dúvidas no título; no dividendo
   acima de 50 mil reais de uma empresa no mês, a linha do mês com a retenção da
   regra e a informada; e a renda variável do ano (DARF do ano e o prejuízo que
   passa para o ano seguinte).
6. **Como cada mês foi apurado** (painel aberto, com a contagem dos meses que têm
   movimento no subtítulo, `detailsSubtitle`): por mês, um `<details>` com as vendas, a apuração por grupo
   (resultado, prejuízo antes, compensado, base, alíquota, imposto, prejuízo
   que fica), a cripto, o **IR retido na fonte** (o valor, "pela regra" com as
   bases ou "informado da nota", o que abateu e o que passa; com a regra, o
   lembrete "confira na nota"; "Informar o valor da nota" abre o campo de
   dinheiro com Salvar e Cancelar, e "Voltar para a regra" desfaz) e as dúvidas
   daquele mês. **O que ficou fora da conta** (aberto, o título conta os itens;
   um em cada página, ver o começo desta seção): cada item do livro ou dos
   proventos que ficou fora, com ticker, data, valor e o motivo em uma frase.
7. **Pontos a confirmar com contador**: as dúvidas de `docs/ir.md` § 5 são um
   **ⓘ azul** (`DoubtTip`) ao lado do número ou do bloco que elas mexem (o
   isentômetro, os títulos da declaração); o nome do botão diz do que se trata
   ("Ponto a confirmar com contador: JCP levado pelo valor líquido") e o texto
   abre no toque, no foco ou com o mouse. Na apuração de um mês, o ⓘ leva o
   nome da dúvida escrito ao lado.

Na **folha do ativo** (Carteira), abaixo do teto: "No imposto de renda", um
`<select>` com os sete instrumentos, o padrão marcado "(padrão)" e a frase do
que a escolha muda ("15% sobre o lucro, sem a isenção das ações…") e qual é o
padrão. Renda fixa por valor não tem a escolha.

Com o olho fechado, todo R$ e toda quantidade da seção (isentômetro, tabela,
apuração, IR retido, prejuízo, multa e juros, declaração, fontes pagadoras, não
calculado, saldo) sai mascarado, inclusive no nome
acessível dos botões e da barra; percentuais, datas, códigos e tickers ficam. O
"Copiar" leva o valor de verdade para a área de transferência: é o que a pessoa
pediu, e a tela continua mascarada.

**5b. Exterior: Lei 14.754** (`AbroadPanel`, docs/ir.md § 10), na Declaração
anual, depois da declaração: o título-conclusão (`abroadTitle`, testado: "Exterior
em 2025: R$ 282,75 de imposto na declaração (15% sobre R$ 2.535,00)"; "sem
imposto; R$ X de prejuízo passam para 2026"; "imposto pendente, falta confirmar
a dedução do imposto pago lá"), a linha que diz que é anual e sem DARF, o
"Como ler" (o que mede e como ler), a apuração numa tabela miúda (o pendente
escrito "Pendente", em negrito, nunca só cor), as vendas (valor em dólar, PTAX de
venda com o dia quando a data não teve cotação, valor, custo e resultado com
sinal escrito) e os dividendos e juros (retido nos EUA e quanto deduz) em
`DataTable`, os avisos, o que ficou fora e "A regra, com a fonte" aberta. As
dúvidas 5.16 a 5.21 ficam no ⓘ azul ao lado do título que elas mexem. Termos com
`Term`: DARF, PTAX, imposto pago no exterior e Lei 14.754 (no resumo do
cabeçalho). No ficha a ficha, "Bens e Direitos no exterior" (um cartão por bem,
com o quadro "Aplicação Financeira (R$)") e "Aplicações financeiras e lucros e
dividendos no exterior" (o que o programa calcula). No Imposto do mês, a nota
`AbroadNote` no lado (só com algo no exterior) leva à Declaração. O olho fechado
mascara R$, US$ e quantidade; a PTAX fica (cotação, não patrimônio).

### 11. Ajustes › Alertas

Seção `#/ajustes/alertas` (`<Page>`). Responde "como o Prumo me avisa fora do
app?" sem virar painel. **A tela abre no que fazer com o Telegram**, porque é
ele que decide se o resto serve a alguma coisa agora: o cabeçalho traz a
resposta em uma frase (`alertsSummary`: "Os alertas estão desligados: o
servidor ainda não tem o bot do Telegram." / "O Telegram não está ligado, então
nada é enviado por enquanto." / "Um resumo por dia, às 08:00, no Telegram, só
quando há algo a dizer."), o painel **Telegram** vem primeiro, em largura
inteira, e as escolhas vêm depois em **duas colunas** (uma no celular) — à
esquerda "O que avisar", à direita "Quando e com quê" e o exemplo do resumo.
O dono pode não usar o Telegram, então a tela **não insiste**: sem vínculo ela
diz o próximo passo e que não fazer nada também serve ("Se preferir não usar o
Telegram, não precisa fazer nada: o resto do Prumo funciona igual."). O
funcionamento e a configuração do bot estão em [alertas.md](alertas.md).

1. **Telegram.** Quatro estados, cada um com texto (nenhum só por cor):
   - **Desligado no servidor** (sem token do bot): "os alertas estão desligados
     neste servidor" e os três passos para ligar (criar o bot no @BotFather;
     guardar o token em `TELEGRAM_BOT_TOKEN` e reiniciar; voltar e vincular),
     com a indicação do `docs/alertas.md`. Não é erro (`role="status"`, não
     `alert`).
   - **Sem vínculo:** "Vincular o Telegram", o único botão principal da tela.
   - **Vinculando:** os passos numerados com o link `t.me/<bot>?start=<código>`,
     o comando `/start <código>` em destaque (selecionável de um toque), a
     validade ("uma vez só, até 15:10") e "Cancelar". A tela confere o estado a
     cada 3 s e, quando o chat liga, volta ao estado "vinculado" com um aviso
     "Telegram vinculado.".
   - **Vinculado:** "Vinculado em 20/11/2026", **Enviar teste agora** e
     **Desvincular**.
2. **O que avisar.** A mesma lista de regras da Análise (`rule-row`): uma frase,
   o limite quando o tipo tem (campo numérico, desligado junto do interruptor),
   quando o tipo avisa no ⓘ colado na frase e o interruptor à direita. Sem regra de IR para o
   ano de hoje, o isentômetro aparece **desligado e travado**, com a razão
   escrita ("o Prumo ainda não tem a regra de IR deste ano").
3. **Quando e com quê.** Hora do resumo (`<input type="time">`, horário de
   Brasília), o interruptor **Sem valores no resumo** ("só nomes e
   percentuais" à vista; no ⓘ, que o resumo passa pelos servidores do Telegram
   e que o olho só esconde a tela) e **Salvar alertas**. Erros
   ficam ao lado do campo (`role="alert"`) e travam o botão; "Descartar
   mudanças" volta ao salvo.
4. **Como o resumo fica.** Um exemplo, com dados **fictícios** (dito à vista, no
   subtítulo do painel: "Exemplo com dados fictícios"), só dos tipos ligados, no texto
   exato do servidor (com acento, como chega no Telegram). Acompanha "Sem valores no
   resumo" na hora, antes de salvar.

**As escolhas existem em todo estado** (nada some, e o servidor as guarda do
mesmo jeito), mas sem o Telegram ligado, inclusive com o servidor sem o bot,
vêm sob a frase "Estas escolhas valem a partir do dia em que o Telegram estiver
ligado. Pode deixá-las prontas agora.", e o **Salvar alertas** fica no peso
suave (`soft`), para a tela ter um botão principal só.

Com o olho fechado (ver "Ocultar valores"): a tela só tem valor em reais no
exemplo do resumo, e ali cada `R$` vira `R$ ••••`, inclusive para o leitor de
tela. O olho **não** muda o que o servidor envia: isso é "Sem valores no
resumo".

### 11.1 Ajustes › Assistentes de IA

Página `#/ajustes/assistentes` (`features/assistants/`), com nome na navegação
de Ajustes logo depois de Alertas. Texto em `assistantsStory.ts`; os passos de
cada cliente em `clientGuides.ts`. O endereço do MCP vem sempre do servidor
(`server.url`); o front nunca o escreve (o repositório é público).

- **Cabeçalho**: "Assistentes de IA" com o ⓘ do que é MCP (lê a carteira com
  valores, busca, usa o Rastreador e responde; segue, adiciona e escolhe teto;
  toda mudança marcada e com Desfazer) e o resumo em uma frase pelo estado
  ("Nenhum assistente pode entrar agora: o acesso está desligado." / "2
  assistentes já entraram (Claude e ChatGPT); 5 respostas e 11 mudanças via MCP
  nos últimos 7 dias.").
- **Acesso**: o estado em palavra com um ponto (cheio e verde ligado, anel
  vazado desligado) e um botão só ao lado: "Ligar o acesso dos assistentes"
  (o único primário da tela) ou "Desligar o acesso" (neutro). Desligar não pede
  confirmação: a linha vira "Desligado agora. Desfazer". Logo embaixo, o que
  ligar abre, em corpo de texto (`--text`, não dica atenuada) e como descrição
  acessível do botão de ligar: a carteira com valores, preço médio, aportes,
  proventos recebidos e impostos, o que ele pode mudar e para onde vai o que
  ele lê. Ligado, o parágrafo diz que pode ler e mudar e onde desfazer. Sem
  diálogo: o consentimento é lido antes do toque. O endereço em fonte de
  código, selecionável num toque, com "Copiar endereço" (a confirmação aparece
  no botão e é anunciada: "Endereço copiado."). Embaixo, "Assistentes que já
  entraram" (`DataTable`: nome informado pelo assistente, primeira vez, último
  uso, respostas, Bloquear/Desbloquear em texto neutro). Sem o MCP no servidor,
  o painel mostra os três passos de quem administra com as variáveis que faltam
  e nenhum botão.
- **Como conectar**: uma aba com nome por cliente (Claude, Claude Code,
  ChatGPT, Codex, Copilot (VS Code), Gemini CLI, OpenCode, Outro cliente; a
  escolha é lembrada), passos numerados e, quando há, o trecho de configuração
  com o endereço já dentro e "Copiar" no cabeçalho do bloco. Uma chave por
  linha; o bloco quebra em vez de rolar de lado. Os clientes que só entram com
  token de serviço (agente do Copilot no github.com, API Responses, Gemini
  Enterprise) ficam nomeados como próxima etapa.
- **O que o assistente pode e não pode fazer**: três listas com título, "Pode
  ler", "Pode mudar, com Desfazer" (com uma frase antes) e "Não pode", e
  marcador neutro (✓ nas duas primeiras, ✕ na última, no tom atenuado; o título
  diz qual é qual). As siglas passam pelo glossário uma vez no painel. O rodapé
  diz para onde vai o que ele lê e o limite de gravações por minuto (do
  servidor), somando respostas e mudanças.
- **Atividade**: título-conclusão pela visão ("5 respostas via MCP nos últimos 7
  dias, em 2 ativos", "11 mudanças via MCP nos últimos 7 dias"), "Respostas ·
  5 | Mudanças · 11 | Todos os acessos · 23" (lembrado; a conta num peso
  abaixo, com algarismos de largura fixa, e nenhuma conta enquanto carrega) e o
  período em chips com a conta da visão ("7 dias · 5"). Respostas: os lotes com
  o desenho do histórico da Página do ativo, o ativo como link e "Desfazer as
  N"/"Refazer". Mudanças: a mesma forma do lote, com quando, a etiqueta, o
  ativo como link (no teto, direto às referências de preço; nas do livro, a
  folha do ativo na Carteira) e "Desfazer" no cabeçalho; embaixo a frase com o
  ativo como sujeito ("Entrou na carteira Aposentadoria (Ações Nacionais): 100
  ações · PM R$ 38,50 · teto pelo Bazin."; no teto, o depois em negrito). Nas
  de carteira e de metas, a carteira é o sujeito e o link vai a Gerenciar
  carteiras ou às metas ("Carteira editada: nome Caixa → Reserva; arquivada.",
  "Metas por classe na carteira Aposentadoria: Ações Nacionais 100% → **Ações
  Nacionais 60% · Renda Fixa 40%**"); no livro, o lançamento por extenso
  ("Lançamento na carteira Aposentadoria: Compra · 10 ações a R$ 20,00 ·
  01/12/2026.", a edição com o antes → depois), o aporte ("Aporte registrado
  na carteira Aposentadoria: R$ 500,00 · 1 compra · R$ 100,00 do caixa.") e a
  transferência ("Transferido da carteira Aposentadoria para a carteira
  Reserva: 2 ações."). A importação da B3 tem "Importação da B3" no lugar do
  ativo, o link na Carteira e o que ela gravou em contagens, só o que
  aconteceu ("Extrato da B3 importado na carteira Aposentadoria: 2 lançamentos
  novos · 1 saldo inicial ou ajuste trocado · 1 provento atualizado · 1 ativo
  criado (BOVA11) · 1 corretora ligada."; em mais de uma carteira, "em 2
  carteiras"); são contagens de registros, e ficam à vista com o olho
  fechado. Renda fixa sem código: o nome do lançamento no lugar
  do ativo; aporte com vários ativos: "Aporte". Desfeita: "desfeita por você em …" no
  lugar do botão, a linha um tom abaixo. Bloqueada: o motivo em
  `--text-subtle`, sem ícone nem vermelho, com o caminho quando há. A mudança
  de uma versão mais nova do Prumo (depois de uma volta de versão) aparece com
  "Mudança feita por uma versão mais nova do Prumo.", sem Desfazer e com o
  motivo "Não dá para desfazer: ela foi feita por uma versão mais nova do
  Prumo e só se desfaz nela."; sem ativo, o assunto é a carteira ou "Sem
  ativo", em texto, sem link. A entrada na
  carteira pede confirmação na linha (`fieldset`, foco no "Remover da
  carteira", Cancelar devolve o foco). O retorno é anunciado por um `<output>`
  do painel. Acessos: tabela com quando, assistente, o que fez (frase pela
  ferramenta, no passado quando aceito e "Pediu para…" quando recusado; a
  desconhecida aparece pelo nome) e o resultado, com ícone e palavra na recusa,
  nunca vermelho.
- **Como desconectar**: quatro passos à vista no fim da página.

### 12. Ajustes › Proventos automáticos

Página de Ajustes, `#/ajustes/proventos-automaticos` (uma linha em `NAV_AREAS`).
Responde "o Prumo calcula meus proventos?" em painéis lado a lado (`Grid
cols={2}`, uma coluna no celular); a regra está em
[proventos-automaticos.md](proventos-automaticos.md). A explicação da tela e a
frase do que ligar e desligar faz estão nos ⓘ.

1. **Calcular pela B3.** O interruptor **Proventos automáticos** (`role="switch"`)
   com "Ligados"/"Desligados". Ligado, a situação da busca ("Anúncios da B3
   conferidos em 26/11/2026 09:00. A busca é diária." ou "A primeira busca na
   B3 acontece em até uma hora."), os códigos acompanhados e os que ficaram sem
   anúncio. Trocar a chave grava na hora, com aviso. Desligado, o painel ocupa a
   linha inteira.
2. **Eventos em ações** (ao lado, só ligado). O subtítulo apresenta o termo
   ("Desdobramento, grupamento e bonificação: mudam a quantidade de ações, não
   o valor", um `Term`); depois, as pendências, na mesma frase do painel da
   Renda, ou "Nenhuma bonificação, desdobramento ou grupamento pendente". Na
   frase da pendência, a "data com" leva `Term` só na primeira.
3. **Como funciona** (painel aberto, "O que a chave liga, em seis regras"). Os limites em seis linhas:
   data com, IR do JCP, data a definir, 12 a 18 meses de histórico, o que não
   duplica (e que apagar é definitivo) e ETF/ação como "Outro". As siglas das
   linhas levam `Term` na primeira vez (`TermText`).

Com o olho fechado, a quantidade da data com vira `••` ("Você tinha •• cotas
na data com"), sem singular que entregue o número; o fator do evento é
percentual e fica.

### 13. Agenda

Área própria, entre Renda e Desempenho (`#/agenda`, ícone de folha de
calendário), com duas páginas: **Eventos** (`#/agenda`, a agenda) e **Notícias
dos seus ativos** (`#/agenda/noticias`). Responde "o que vem para os meus
ativos?", só com os ativos da carteira. Regra e fontes em [agenda.md](agenda.md).

- **Notícias virou página** (era a terceira opção do seletor Linha do tempo |
  Calendário | Notícias): não é o mesmo dado visto de outro jeito — não tem data
  futura, nem os filtros e o período da agenda —, é outra função, e função com
  resultado próprio tem nome na navegação ("Nada escondido", regra 5). O título
  da página é a pergunta, "O que saiu sobre os seus ativos?"; a resposta é o
  título do painel (`newsAnswer`, que segue o filtro por ativo). Sem ativo da
  B3, o vazio leva a Carteira. A escolha antiga lembrada (`agenda.visao =
  news`) abre na linha do tempo.
- O filtro de tipos ganhou o rótulo **Tipo de evento**, como Classe e Ativo ao
  lado. "data com" tem o `Term` na resposta do topo ("2 datas com"), uma vez: o
  chip é botão e o selo da linha é valor, não levam a marca.

```
O que vem para os seus ativos? ⓘ                   [Linha do tempo | Calendário]
Nos próximos 30 dias: 2 pagamentos (R$ 18,50), 2 datas com e 1 resultado.  ← resposta
[● Data com 2] [● Pagamento 2] …                              [Classe] [Ativo]
┌ Próximos 30 dias ⓘ                      [Próximos 30 dias | Por mês] ┐
│ 30 de novembro a 30 de dezembro de 2026                                │
│ Seg., 30 de nov. HOJE   Nada hoje.                                     │
│ Sex., 4 de dez.  [● Fora do padrão] MX  Corte de 25% no rendimento…    │
│ …                                                                      │
│ Antes de hoje em novembro · 9 eventos                                  │
│ Seg., 2 de nov.  …                                                     │
└────────────────────────────────────────────────────────────────────────┘
```

- **Cabeçalho**: a pergunta "O que vem para os seus ativos?" (o par de "O que
  saiu sobre os seus ativos?", da página Notícias), o ⓘ (o que entra e "informa, não
  recomenda"), a **resposta** no resumo e, à direita, o seletor de visão
  **Linha do tempo / Calendário** (`Segmented`, escolha lembrada por
  `useViewChoice`, chave `agenda.visao`). Fica no topo da tela, não num painel,
  porque as duas visões trocam a tela inteira (no calendário são dois painéis).
- **Resposta do topo** (`agendaStory.ts`): o período e o que há nele, contado
  por tipo, o dinheiro primeiro: "Nos próximos 30 dias: 2 pagamentos (R$
  18,50), 2 datas com, 1 provento fora do padrão e mais 3 eventos." A soma dos
  pagamentos é o líquido, compacto, com "~" quando algum valor ainda é
  estimado; mais de quatro tipos viram três e "mais N eventos". Com filtro, "com
  esses filtros"; sem nada, "Nada na agenda nos próximos 30 dias.". No mês, "Em
  dezembro de 2026: …".
- **Período**: a linha do tempo **abre nos próximos 30 dias** (de hoje a 30
  dias depois, numa consulta só, do primeiro dia do mês para o que passou do mês
  caber no recolher). O `Segmented` **Próximos 30 dias / Por mês** fica no
  canto de ações do painel e não é lembrado: a tela sempre abre no que vem. Por
  mês (e no calendário), ‹ › andam de mês em mês (o nome acessível diz para
  onde: "Ver dezembro de 2026") e "Voltar para hoje" aparece fora do mês de
  hoje. Trocar de período deixa o anterior à vista, apagado (`aria-busy`), até
  o novo chegar. O "hoje" é o do servidor: se o relógio do aparelho discorda, a
  consulta segue o dele.
- **Filtros**: um chip por tipo (Data com, Pagamento, Fora do padrão,
  Resultado, Fato relevante, Comunicados e avisos, Sem pregão), com o ponto da
  cor do tipo (o chip ligado é neutro, a cor fica só no ponto; desligado, o
  ponto vira anel vazio) e quantos há no período da resposta (nos 30 dias, de hoje em
  diante: o chip e a frase contam igual), ligado e desligado com
  `aria-pressed`; a **classe** e o **ativo** em listas (o ativo só oferece os da
  classe), e "Limpar filtros". No celular as duas listas ficam lado a lado.
- **Linha do tempo** (painel): nos próximos 30 dias, **hoje no topo**, com a
  etiqueta e mesmo sem evento ("Nada hoje."), e os dias que vêm em ordem; o que
  já passou no mês fica à vista **depois** dos dias que vêm, num bloco com título
  e a contagem ("Antes de hoje em novembro · 9 eventos"): a resposta (o que vem)
  continua primeiro e nada fica recolhido; sem
  nada depois de hoje, "Nada mais até 30 de dezembro.". Por mês, o mês inteiro,
  com os dias que passaram mais apagados. Cada dia tem o nome ("Qua., 2 de
  dez."). Cada linha: o **selo do tipo** (o mesmo ponto colorido do chip e o
  nome, "Data com", "Assembleia"..., com o texto na tinta do texto; a cor só
  reforça), o ícone do ativo, o código e o que é, um detalhe ("data ex 11/11 · paga em 24/11", "entregue à
  CVM", o assunto do documento) e, à direita, o **líquido** do provento
  ("~R$ 41,25" no "a definir") ou **Abrir** (o documento original, nova aba,
  nome acessível "Abrir o documento: Fato relevante de ITSA4 (abre em nova
  aba)").
- **Fora do padrão**: a linha diz o tipo comparado ("Corte de 25% no rendimento
  de MXRF11"; no aumento extraordinário, que compara o total, "Aumento de 519% no
  provento de ITSA4") e o detalhe diz o valor, as parcelas e a referência pela
  base: "R$ 0,075 por cota; habitual de R$ 0,10 nos 12 meses e R$ 0,098 em 5
  anos · data com 10/11", "o pagamento regular é de…" ou "R$ 1,2384 por cota em
  3 parcelas; o maior pagamento dos 12 meses foi de R$ 0,20". A data com e o
  pagamento do mesmo provento levam o
  selo "Corte de 25%" (vermelho) ou "Aumento de 71%" (verde); o texto está
  sempre escrito, a cor só reforça.
- **Calendário**: o mês de domingo a sábado numa tabela; cada dia é um botão
  (≥ 44 px) com o número e um ponto por tipo de evento (até três e "+N"); o
  rótulo do botão diz o dia e os tipos ("quarta-feira, 10 de novembro: 1 evento:
  Data com"). Hoje tem o número sublinhado em dourado (a forma diz, não só a
  cor); o escolhido é neutro, como toda seleção (superfície um passo acima e
  borda forte); o dia sem pregão é listrado. Trocar de mês acende o mês novo
  semana a semana. Ao lado (abaixo, no celular), o painel do dia escolhido com
  as mesmas linhas da linha do tempo.
- **Vazio**: "Nada na agenda de novembro de 2026 com esses filtros." Período
  depois do calendário de pregões cadastrado: uma linha avisa que os dias sem
  pregão ainda não aparecem.
- **Olho fechado**: líquido, valor por cota, habitual e a soma da resposta do
  topo viram "R$ ••••" (a contagem fica), inclusive no texto só de leitor de
  tela.
- Medido no `dev:demo` (1440 e 390, claro e escuro): sem rolagem lateral nem
  texto cortado; a linha do tempo tem 1,27 tela em 1440x900 (antes 1,31) e o
  calendário 1,02.

### 14. Várias carteiras: seletor, "Todas" e Carteira › Gerenciar carteiras

Contrato em [`api.md`](api.md#carteiras); plano em `onda5-carteiras-plano.md`
(fora do repositório). A tela segue a regra do servidor: cada carteira é
independente e "Todas" é a soma, só de leitura.

- **Prefixo.** `api/scope.ts` guarda a carteira escolhida (`setScope`) e
  `scoped("/assets")` vira `/portfolios/{pid}/assets`; cada `api/*.ts` passa por
  `scoped(...)` só nas rotas por carteira (as da pessoa — `/me`, `/alerts`,
  `/market/…`, `/portfolios`, `/taxpayers`, `/imports/b3/institutions` — ficam
  sem prefixo; `/news` e `/fii/magic-number` são por carteira). O stream lê a
  carteira a cada conexão (`streamUrl()`). Sem carteira conhecida (servidor de
  antes das carteiras: `GET /portfolios` 404), o caminho vai sem prefixo, que é
  a carteira 1, e o seletor não aparece.
- **Um cache por carteira.** `PortfolioScopeRoot` (em `App.tsx`) lê
  `GET /portfolios` com o `QueryClient` da pessoa e monta o app com
  `<QueryClientProvider key={pid}>`, um `QueryClient` por carteira guardado num
  mapa: nenhuma `queryKey` muda, nada de uma carteira aparece na outra, e voltar
  a uma carteira já vista é instantâneo (o que ficou velho, como o destino de
  uma transferência, é relido por baixo). A escolha fica em
  `localStorage["prumo.portfolio"]`; id que não existe, ou arquivado, cai na
  primeira pela ordem; "Todas" guardada com uma carteira só abre a carteira (sem
  o seletor, não haveria como sair dela).
- **Seletor** (`features/portfolios/PortfolioSwitcher.tsx`), **só com duas
  carteiras ativas ou mais**, junto da marca, acima das telas: no trilho
  estreito, um botão com o ícone e o nome embaixo (o menu abre ao lado do
  trilho); no trilho largo, em uma linha; no celular, no alto, ao lado da marca
  (o nome "Prumo" cede o lugar). Botão de menu (`aria-haspopup="menu"`) com as
  carteiras ativas e "Todas" como itens de escolha única (`menuitemradio`,
  `aria-checked`) e "Gerenciar carteiras…" (→ `#/carteira/gerenciar`); setas,
  Home/End, Esc e Tab como num menu do sistema; tocar fora fecha.
- **"Todas"** (`singleReason` e `singleAction` das páginas de `NAV_AREAS`): Aportar pede a carteira ("Aportar em qual carteira?",
  um botão por carteira); Carteira, Renda, Agenda, Desempenho e Análise abrem
  com a soma, e no lugar dos botões de escrita fica a frase "Em Todas você vê a
  soma das N carteiras. Para … escolha uma:" com um botão por carteira
  (`AllScopeNote`). Ajustes › Metas e Importar da B3 dão lugar à mesma frase;
  Ajustes › Análise abre com as regras só para ler (são as da carteira 1) e o
  rendimento-alvo do Bazin e os prêmios dos FIIs editáveis (são da pessoa);
  Critérios, Objetivos (os de "Todas", resposta 5), Impostos (o titular "Eu"),
  Alertas, Proventos automáticos e Carteiras abrem igual. Na Carteira:
  sem meta (a pergunta vira "Como está a soma das carteiras?", a classe mostra
  só a fatia, o painel por classe só a rosca), sem ideal na linha do ativo, e o
  ativo que está em mais de uma carteira leva o selo "em N carteiras"; tocar
  nele abre a **quebra por carteira** (quantidade, valor, fatia, preço médio e
  "Abrir", que troca para aquela carteira; vem de `portfolios[]` de cada ativo,
  com o nome da lista de carteiras). A distância da meta no tempo diz que em
  "Todas" não há meta (`has_targets: false`). Carteira › Aportes e os
  proventos dizem a carteira de cada um; em Aportes, "Lançar compra" pergunta
  a carteira primeiro. Na Análise, "Ver as regras" no lugar de
  "Ajustar as regras" e sem a coluna de escolher o teto.
- **Carteira › Gerenciar carteiras** (`PortfoliosSettings`; o título da tela é
  o nome da aba, "Gerenciar carteiras", para dizer onde se está), em hierarquia:
  **"Suas carteiras"** primeiro e na largura inteira; embaixo, num bloco com
  título ("Imposto de renda e importação da B3"), os dois ajustes raros em
  painéis menores (`compact`, título `h3`), cada um com uma frase do para quê:
  "Titulares do IR" ("Para a carteira de outro CPF, como a de um familiar, ter
  o imposto apurado à parte.") e "Corretoras na importação da B3" ("Para as
  linhas de cada corretora irem direto para a carteira certa quando você
  importa da B3."). "Nova carteira" cria
  (`POST /portfolios`: no fim da ordem, no IR do "Eu"; nome repetido vira "Já
  existe uma carteira com esse nome"); com a segunda, o seletor aparece. No
  limite (`can_create: false`, 20 carteiras com as arquivadas), o botão fica
  `aria-disabled` com "Você chegou a 20 carteiras, o máximo do Prumo (as
  arquivadas contam)." Uma linha por carteira: subir/descer (a ordem do
  seletor), renomear na linha, o IR ("Conta no meu IR", "IR de Ana (à parte)"
  ou "Fora do IR", gravado em `PUT /portfolios/{pid}/tax/taxpayer`) e
  arquivar/reativar (a carteira 1 não se arquiva), tudo por
  `PATCH /portfolios/{id}`. As arquivadas ficam numa lista à vista, embaixo. Ao
  lado, os **titulares do IR** (incluir, renomear e tirar quem apura à parte,
  resposta 4, com quantas carteiras cada um tem; as recusas `taxpayer_is_self`,
  `taxpayer_in_use` e `taxpayer_name_taken` viram frase) e as **ligações
  corretora → carteira** da importação da B3 (resposta 3: pela chave da
  corretora; "Perguntar na prévia" desliga).
- **Importar da B3 com várias carteiras**: a prévia ganha o painel das
  corretoras (o título conta as que estão sem carteira; cada uma com as linhas,
  de onde veio a carteira — "ligada em Ajustes", "escolhida agora", "a única
  carteira" — e o `<select>` da carteira, com "Escolha a carteira" e a borda
  dourada enquanto falta; escolhida, "Lembrar para as próximas importações",
  marcado por padrão, grava a ligação junto com a importação). Corretora por
  escolher trava o Importar com a frase "Escolha a carteira de N corretoras".
  Com mais de um plano, "Por carteira" diz quanto entra em cada uma, e a
  conferência marca o ativo com "em Reserva": o saldo inicial e o deixar de
  fora de um papel de outra carteira vão nas decisões dela
  (`decisions.portfolios`). A gravação manda o `digest` do envio.
- **Transferir para outra carteira** (resposta 1): no livro do ativo, com outra
  carteira ativa e posição acima de zero, "Transferir para outra carteira" abre
  o formulário (carteira de destino, quantidade ou valor, data) com o preço
  médio e o custo que vão junto ("não é venda para o IR nem aporte no
  desempenho") e o disponível; se o ativo nasceu no destino, o aviso diz. As
  duas pernas (`transfer_out`/`transfer_in`) aparecem no livro como
  "Transferência para/de outra carteira"; editar uma muda só a data e a
  quantidade, nas duas, e apagar apaga as duas ("Apagar a transferência … nas
  duas carteiras").
- **Impostos por titular**: com mais de uma carteira (ou titular que não é o
  "Eu"), o topo diz de quem é a apuração ("Seu IR", "IR de Ana"); as
  transferências entre titulares (`pending_transfers`) ficam num painel à vista,
  "N transferências entre titulares sem imposto calculado", com quantidade,
  custo médio, de que carteira para qual e o ⓘ da dúvida 5.15 de `ir.md`.
- **Olho fechado**: a quebra por carteira, o formulário de transferência (preço
  médio, custo, disponível), o aviso de sucesso e as transferências pendentes
  do IR passam por `useMoney()`. O nome
  da carteira não é valor e fica à vista.
- **Testes**: o banco falso resolve o prefixo como o servidor
  (`test/scope.ts`, com `PERSON_ROUTES`/`ALL_ROUTES` conferidas letra por letra
  contra `backend/src/http/portfolios.rs`) e **falha o teste** que pede rota por
  carteira sem prefixo, rota da pessoa com prefixo ou rota de escrita em "Todas"
  — a prova de que "Todas" não oferece escrita. Um banco por carteira
  (`getDb(pid)`, `seedDb`), `scopedPath("/assets")` para o handler que quer o
  `pid`. A demonstração tem duas carteiras fictícias ("Aposentadoria" e
  "Reserva", com o mesmo KNRI11 nas duas) e o stream da demonstração lê o `pid`
  do caminho.

### 15. Selo Prumo (Ajustes, página do ativo, folha e listas)

Regra e contrato em [selo.md](selo.md). O selo é o resumo de quatro critérios de
uma ação ou de um FII da B3. Três saem de dado público; o quarto é a **nota de
estabilidade**: a da ação o Prumo calcula, a do FII é da pessoa, e a da pessoa
sempre vale no lugar da calculada. O código mora em `features/seal/`.

**O que vale em todas as telas**

1. **O selo mora sob o nome do ativo**, nunca numa coluna (`SealLevel`, no menor
   tamanho de texto): Carteira, Seguidos e Rastreador ganham uma linha, e nenhuma
   coluna muda de largura. O cabeçalho diz "Ativo · Selo" (`AssetSealHead`).
2. **Nenhuma lista ordena por ele**: não está em "Ordenar por", não tem seta nem
   `aria-sort`. O nível junta falta de dado com opinião da pessoa; ordenar por
   ele viraria um ranking.
3. **"Nota" no selo é sempre "nota de estabilidade"**, e o critério se chama
   "Estabilidade" (o código `segment` da API não muda): a nota do Prumo é outra, a
   do checklist, que reparte o aporte. "Segmento" é só o lugar da empresa na B3.
   O selo não aparece no Aportar, na Cesta nem na aba Nota.
4. **A cor fica só no ícone**; a palavra é tinta do texto, e cada nível e estado
   tem forma própria (`SealIcons`: o selo de gomos para os níveis; círculo,
   triângulo e traço para os estados). Sem dourado (é dinheiro), sem fundo de
   alerta, sem animação de chegada.
5. **Grava no toque**, sem botão de salvar (`useSealFlow`): o controle muda na
   hora, a linha embaixo dele diz "Gravado · antes: X · Desfazer" (e "Gravando…"
   só depois de 300 ms); na falha o controle volta e a linha oferece tentar de
   novo. A altura dessa linha está sempre guardada: nada desce, e quem dá várias
   notas em seguida não erra o alvo. O leitor de tela ouve o resultado uma vez.
6. **O Prumo calcula a nota da ação e mostra a conta; não sugere que nota nem que
   limite a pessoa deve dar.** Nenhuma tela diz que nível sairia com cada nota. As
   três pílulas (`GradePicker`) são neutras, sem cor: **cheia é a nota da pessoa;
   tracejada, a que vale sem ela ter escolhido** (a calculada ou a de um escopo
   mais amplo), e a origem vem sempre escrita. A ordem é fixa em todo lugar, também
   nas frases: Estável, Intermediário, Instável, com o Intermediário sempre entre
   as duas palavras parecidas. Antes da palavra, um desenho sem cor (`GradeMark`):
   a linha do resultado num eixo em L, reta, em onda ou em zigue-zague. Ele
   descreve o quanto o resultado balança, não diz certo nem errado; as três linhas
   saem e chegam à mesma altura, para nenhuma parecer que sobe ou desce. O nome da
   pílula é só a palavra; a resposta e o significado são a descrição dela para o
   leitor de tela.
7. Sem número, o motivo no lugar dele (`sealText.ts`), nunca "—" sozinho; código
   que a tela não conhece tem frase de reserva. O número à vista nunca contradiz
   o estado por arredondamento (2,004× com limite 2× sai "2,004×").
8. **A contagem é de ações e de FIIs, não de empresas**: o servidor conta papéis,
   e a ON e a PN da mesma empresa valem dois. "Empresa" fica só no que é da
   empresa: o histórico dela e as "empresas na conta" de um segmento.
9. **Nenhuma frase promete o selo completo**: com todas as notas dadas ainda há
   ativo Incompleto por falta de dado público. O que falta é sempre "nota de
   estabilidade", nunca só "nota", e só falta onde só a pessoa pode dar: FII e ação
   que a B3 não classifica. Balanço ainda não lido (`stability_not_read`) não é
   tarefa de ninguém.
10. O limite mínimo é "a partir de", na seção, em Comparar e em Ajustes ("com 10"
    pode ser lido como exatamente 10). No lucro, "com 10 de 10" fica: é o máximo.
11. **As três perguntas** (`GradeGuide`, "Para pensar na sua nota") ajudam a
    discordar; não explicam de onde a nota vem, que é papel da conta. Ficam
    escritas onde só a pessoa pode dar a nota (o FII e a ação sem classificação) e
    ao lado do controle da ação; nas tabelas de Ajustes, no ⓘ do título. São texto
    numerado: sem caixa de marcar, sem Sim e Não, sem contador. Em todas, "sim"
    puxa para Estável. Os textos são os mesmos no assistente
    ([selo.md](selo.md#as-escolhas-da-pessoa)).
12. **"Prejuízo" vem sempre com "da operação"** na conta da estabilidade: o
    critério Lucro mostra o lucro final, e os dois podem divergir.

**Ajustes › Selo Prumo** (`#/ajustes/selo`)

- Ordem da página: o que falta, os ativos da pessoa, os FIIs (ao lado deles a
  partir de 1.200 px), as ações, como a nota é calculada, os limites e os níveis.
- O título do primeiro painel é o tamanho da tarefa ("Faltam 2 notas de
  estabilidade, para 5 dos seus 14 ativos": a nota é por segmento, a barra embaixo
  conta ativos, e os dois números juntos não parecem erro de conta), muda a cada nota e, no fim, é só a frase
  "Os seus 14 ativos têm nota de estabilidade". A barra em partes diz de quem são
  as notas: cheia clara, calculada; cheia forte, da pessoa; vazada, sem nota. O
  rótulo de cada parte é escrito embaixo, com a mesma amostra. O botão principal
  só existe quando falta, e leva à primeira linha sem nota. Ao lado, o que cada
  nota quer dizer (`GradeMeanings`), escrito desde o carregamento.
- **Os seus ativos** (`OwnGradesTable`, `DataTable` que ordena): a nota que vale e
  de quem é, a do segmento e o que o histórico da empresa fez com ela. "Ver e
  trocar" abre a linha de baixo com a conta à esquerda e as pílulas à direita; um
  aberto não fecha o outro. O que a busca acha entra no topo, já aberto, e quem
  perde a nota não some até a pessoa sair da página: é nele que está o Desfazer.
- **FIIs, por segmento**, com as três perguntas escritas, e **Ações, por setor**
  (`GradeRows`): os que têm ativo da carteira ou dos seguidos vêm primeiro, com os
  códigos na linha; os grupos se decidem ao abrir e nenhuma linha muda de lugar
  enquanto a pessoa toca. O segmento com ativo da pessoa está sempre à vista; os
  outros abrem num botão com nome e número ("Ver os outros 5 segmentos"). Sob o
  setor, quantos segmentos têm cada calculada; com nota da pessoa, a quantos ela
  se aplica e quem tem nota própria e fica de fora. Título e linhas saem da mesma
  conta (`taskFromGrades`, `missingRows`).
- **"Voltar todas as ações às calculadas"** só existe com nota da pessoa em ação:
  tira todas num pedido (em lotes de 200) e o Desfazer regrava as mesmas. Quem
  tinha dado nota a todos os setores antes da calculada abre a página com todas
  elas cobertas.
- **Comparar segmentos** (`SegmentCompare`, a outra visão das ações): barras dentro
  da própria tabela, com o mesmo eixo desde o zero e o valor na ponta. A média da
  bolsa e a metade dela são duas linhas tracejadas que atravessam as linhas, com o
  nome no cabeçalho. Barra cinza; dourada no segmento que tem ativo da pessoa, com
  o código sempre escrito. Nenhuma cor por nota. Em largura média, "Empresas na
  conta", "Essencial" e "Ações" vão para a linha aberta; a que ordena fica.
- **Como a nota é calculada** (`GradeMethod`) é texto fixo e não depende da API: os
  quatro passos, o quanto ela acerta (tabela de verdade, com barras no mesmo eixo)
  e o que ela não acerta. Sem a média da bolsa, os cortes saem em palavras.
- As pílulas medem o seu conteúdo e repartem a sobra: "Intermediário" com o
  desenho não caberia num terço. Em tela de 360 px o desenho vai para cima da
  palavra. Embaixo delas há um lugar só, da altura do botão de voltar
  (`GradeControl`): dar e tirar a nota não empurra o que vem depois.
- Os limites em três linhas por critério (atende, atenção, não atende), com o
  padrão sempre escrito. O par é a unidade de gravação: invertido, espera o
  outro número e diz qual falta ajustar.
- `?secao=` leva à seção, com o foco: `notas`, `ativos`, `fiis`, `acoes`,
  `comparar` (abre a visão nesta visita, sem mudar a lembrada no aparelho),
  `calculo` e `limites`. `?setor=<nome>` abre "Por setor" com ele aberto e o foco
  na primeira pílula dele.

**Página do ativo e folha** (`SealSection`; `?secao=selo` e `?aba=selo`)

- O nível e a frase que diz por quê; embaixo, os três critérios de dado público
  lado a lado, cada um com nome, estado, número, desenho, limite e, logo embaixo
  dele, o período e a fonte. Nome, estado, número e o começo do desenho ficam na
  mesma altura dos vizinhos (subgrid de quatro faixas); a sobra de quem diz menos
  fica no fim da coluna. Entre um critério e outro, espaço e um fio no topo.
- A **Estabilidade tem a linha dela embaixo dos três** (`StabilityCriterion`), em
  três blocos sempre abertos, nesta ordem: a **resposta** (estado, nota, de quem
  ela é, o que quer dizer e onde a empresa está na B3), o **porquê** e a **nota da
  pessoa**. De 1.000 px, uma coluna cada, nas mesmas verticais de cima; de 720 a
  999 px, resposta e porquê à esquerda e a nota à direita, que é também a folha
  aberta no desktop; abaixo disso, tudo numa coluna.
- O porquê (`StabilityWhy`) é uma conta de três linhas numeradas: o segmento,
  serviço essencial e o histórico da empresa. O resultado de cada uma fica à
  direita e a frase com os números, embaixo: lendo só a direita, a conta fecha
  ("Intermediário · Não · Sobe um degrau"). Na primeira, a régua (`GradeScale`)
  põe o segmento entre metade da média da bolsa e a média; a empresa não entra
  nela, porque os cortes dela são outros. Com a nota da pessoa valendo, a conta
  continua ali e o título diz de qual nota ela é.
- Sem calculada, o bloco do meio diz por quê: no FII, as perguntas e a frase de que
  os dados não bastam; na ação sem classificação, que a B3 não a classifica; com
  os balanços por ler, que a leitura continua sozinha (`WhyNoGrade`).
- O desenho: as barras do lucro (as mesmas do histórico, sem o dourado do
  destaque) e a **régua de faixas** (`BandScale`) nos critérios com dois
  limites: só a faixa em que o ativo está ganha cor, no ícone.
- No **tag along de PN e unit** fora do Novo Mercado e do Nível 2, o número é o
  que a empresa declarou em 2022, e no lugar do desenho fica a lista do que cada
  fonte diz (`tagAlongReadings`): o Formulário de Referência de 2022, o informe de
  governança e a lista da B3, cada uma com o dia dela e a resposta, sempre à
  vista, sem ícone e sem caixa. A linha do formulário só entra quando diz algo que
  o número não disse: não há número, ou ele não é o que valeu (300% conta como
  100%). Sem número, o motivo diz quais duas coisas não combinam; "Não está na
  lista" vem sempre com "não prova nada"; e o que ainda não foi lido diz que não
  foi lido, nunca que a empresa não tem.
- **A data do número declarado fica colada nele, em todas as telas**: "declarado
  em 2022 e conferido em 2026" embaixo do número, "100%, declarado em 2022" no
  Comparar. O ano é o do formulário, texto fixo; o dia da entrega vai na fonte.
- A nota se dá ali mesmo: para onde vale (Setor, Segmento, Só o ativo), quantas
  ações ou FIIs alcança, as três pílulas e "Voltar à calculada (…)" com o destino
  escrito. Na ação abre em **"Só" ela**, o menor efeito: a de setor apaga o degrau
  de todas as outras empresas. No FII abre no segmento.
- Na faixa de números, o nível é a última caixa, em tamanho de texto (é palavra,
  não número), com o caminho para a seção.

**Listas**

- Carteira: um pedido por tela (`POST /seals`), só para as duas classes da B3; a
  linha guarda a altura enquanto ele não chega, e a falha é uma frase só, junto
  do "Ordenar por". Enquanto falta nota de estabilidade que só a pessoa pode dar,
  um aviso diz quantas e onde (com uma só, qual: "a de Logística, nos FIIs") e leva
  a elas; "Agora não" o tira deste aparelho de vez. Quem só tem ações com
  calculada nunca o vê.
- Seguidos: o selo é um link para a seção na página do ativo e diz o que falta.
- Comparar: "Selo Prumo lado a lado", com o nível e um bloco por tipo de ativo;
  o limite vai no nome da linha, e não há "maior" nem "menor". Na Estabilidade, a
  nota vem com a origem e, quando a da pessoa diverge, com a calculada entre
  parênteses.
- Rastreador: "Pelo Selo Prumo", uma ficha por nível com a contagem, várias ao
  mesmo tempo. A linha embaixo muda com o universo: nas ações, que a nota é
  calculada e a da pessoa vale no lugar; nos FIIs, quantos ainda dependem da nota
  da pessoa e por isso só chegam a Incompleto ou a Não atende.

Na demonstração, `?selo=` no fim do endereço troca o estado (`demo/demoSeal.ts`);
`?selo=tag-along-<n>` põe em HOLD4 um caso do tag along declarado.

### 16. Movimentos: euforia e pânico (Mercado, página do ativo, folha e Carteira)

Regra em [mercado.md](mercado.md) e contrato em [api.md](api.md). Cada pregão, o
Prumo compara o quanto o papel andou com o que ele costuma andar e diz de quantos
negócios saiu o preço. É uma **leitura**: um nome e o porquê. Descreve o dia; não
prevê o que vem depois. O código mora em `features/movement/`.

**O que vale em todas as telas**

1. **Leitura tem palavra e desenho, nunca cor** (`ReadingLabel`, `ReadingMark`).
   Verde, vermelho e fundo de alerta não aparecem nos desenhos: alta e queda são
   lado, não juízo. A variação do dia sai em tinta do texto, com o sinal.
2. **O desenho conta os negócios**: um ponto solto (Preço frágil), três pontos
   separados (Poucos negócios), o disco cheio (Com lastro). Euforia e Pânico são o
   cheio com ponta, para cima e para baixo. O que não é fora do comum é traço (um
   no Dia comum, dois em Com o mercado); sem base, contorno vazio; sem negócio,
   contorno tracejado. São nove formas, distintas em 14 px e em preto e branco.
3. **A ordem é fixa**: Euforia, Pânico, Com lastro, Poucos negócios, Preço frágil,
   Com o mercado, Dia comum, Sem leitura, Não negociou. "Fora do comum" são as cinco
   primeiras.
4. **"Euforia" e "Pânico" são nomes de leitura**, com a definição no mesmo bloco,
   nunca adjetivo. "Não diz se o preço volta" fica à vista junto da leitura.
5. **"Preço médio do dia"** é nome reservado: nunca "preço médio" sozinho, que na
   Carteira é o da compra da pessoa. Também não se usam giro, desvio, anormal,
   exagero nem especulação; a lista está em `test/movementWords.ts` e o teste varre
   todas as telas em todos os momentos.
6. **O número à vista nunca contradiz a leitura**: perto de um corte (2 e 3 vezes)
   entram as casas que faltam. 1,96 vez é dia comum e sai "1,96", nunca "2,0". A
   diferença para o mercado sai da conta com os números que estão na tela.
7. **O pregão de hoje não tem leitura antes de o arquivo da B3 sair.** O bloco de
   hoje diz o preço, quanto já negociou e quando a leitura chega; nenhum nome de
   leitura aparece nele. O volume só é julgado quando já passou de um dia inteiro. O
   provento e o evento em ações que entraram na abertura de hoje saem ali, com o
   texto das notas do dia ("Ficou sem direito ao provento de R$ 0,80 hoje. A variação
   daqui já desconta isso."). Sem negócio hoje, o preço e a hora são os do último
   negócio, e o bloco continua a falar de hoje.
8. **Notícia e comunicado ficam pela data, sem causa.** A frase da base histórica
   (3 em cada 4 quedas fortes não têm fato relevante nem resultado) aparece também
   quando há notícia, e nunca em FII.

**Página do ativo › Movimento do preço** (`MovementSection`; a mesma seção é a aba
Movimento da folha, com os títulos um nível abaixo e pedida só quando a aba abre)

- Ordem: hoje (com pregão em andamento), o seletor de pregão, a frase do dia com a
  leitura, a régua, o porquê, de onde veio ao lado do período, os 60 pregões, as
  notícias. Na faixa de números, "Movimento" vem logo depois do Preço.
- **A régua do dia** (`DayRuler`) desenha a própria regra: a faixa é o dia comum do
  papel (o mercado, mais ou menos duas vezes o que ele costuma) e o fechamento
  fora dela é o fora do comum. Em cima, fechamento e preço médio do dia; embaixo,
  véspera e mercado. Os rótulos são medidos antes de pintar: cada um fica colado na
  sua marca; se encostam, abrem um para cada lado; se nem assim cabem, o de fora vai
  para a segunda faixa com o fio até a marca.
- **O porquê** são cinco perguntas na ordem da regra, com o resultado à direita. Só
  a que decidiu leva "Definiu a leitura"; a dos títulos emitidos nunca decide. Ao
  lado, **as barras contra o normal** (`RatioBars`): negócios, volume e emitidos num
  eixo só, em vezes, com o tracejado em 1. A que decidiu leva a cor da mensagem.
  Acima de 10 vezes a barra é cortada e o número diz o resto.
- **De onde veio** (`MovementSource`): o papel, o outro da mesma empresa, o setor e o
  mercado, do zero, na mesma escala.
- **Os 60 pregões** (`TimelineChart`): dois desenhos com o mesmo eixo de datas, nunca
  eixo duplo. Em cima, a variação acumulada com a leitura nos dias fora do comum;
  embaixo, a medida escolhida contra o normal de cada dia. Apontar lê na linha de
  baixo; tocar escolhe. No teclado, quem escolhe é o seletor e os botões dos dias
  fora do comum: 60 colunas não viram 60 paradas. Todo número de escala fica na
  coluna da esquerda, e a linha do pregão escolhido para no vão entre os dois
  desenhos: nenhum texto fica embaixo dela.
- **O período** (`MovementPeriods`): a unidade mora no nome da linha ("Além do
  mercado, em p.p."), para o número não quebrar no celular. Sem número, o traço e o
  motivo na dica.
- **Notícias e comunicados** (`MovementNews`): o papel de um lado e o setor do outro,
  com a distância do pregão escrita ("véspera", "no dia", "1 pregão depois"). Manchete
  sem veículo começa pela data. O que o
  servidor ainda procura diz "Buscando manchetes de…" ou "Buscando comunicados de…"
  (o FII que ninguém leu no Fundos.NET) no lugar da lista, e a tela pergunta de novo
  até chegar: a cada 2,5 s no começo, a cada 30 s se demorar. A frase só vale enquanto
  ela pergunta. Lista vazia diz até que dia o arquivo da CVM vai.
- ETF, BDR, Fiagro, cripto e papel dos EUA têm a seção com o motivo escrito, e não
  pedem notícia.

**Mercado › Movimentos** (`#/mercado/movimentos`)

- O título é a pergunta ("O que se mexeu fora do comum na bolsa?") e o resumo, a
  resposta. No dia em que o mercado inteiro andou, ele vem primeiro. O título ocupa
  a linha inteira em toda largura, e os controles ficam embaixo dele.
- Três contextos antes da lista: **O dia** (`DayHistogram`, quantos papéis em cada
  passo da variação, ações e FIIs com a mesma escala), **60 pregões**
  (`SessionsBars`, altas para cima e quedas para baixo; tocar escolhe o pregão da
  página) e **Por setor** (tocar no nome filtra a lista). Na cor, o que é notícia:
  no dia, o fora do comum; nos 60 pregões, Euforia e Pânico. A legenda está escrita
  em cima de cada desenho.
- **O passo do dia acompanha o dia** (`dayStep`): 1 ponto num dia comum, com as pontas
  em 10%; quando mais de um em cada dez papéis de um dos grupos cairia na ponta, o
  passo alarga (2, 3, 5 ou 10 pontos), igual nos dois, até caber. A legenda diz
  "Cada barra: 3 pontos de variação".
- **A escala dos 60 pregões é a dos dias comuns** (`sessionsTop`): o dia que passa de
  três vezes o pregão do meio sai cortado, com a marca de corte e o número na ponta
  da barra. Números de dias vizinhos descem em degraus, cada um com o fio até a barra
  dele; num grupo de mais de três, os três maiores levam o número. Num dia cortado, a
  parte de Euforia ou Pânico guarda a proporção.
- **O número do grupo e do setor é sempre o do papel do meio** (mediana), na variação e
  no volume, com o termo `volume-do-meio` do glossário: na soma em reais, um negócio
  enorme num papel parado faria o setor inteiro parecer agitado.
- **Por setor abre do que mais andou para o que menos** ("Andou", pelo tamanho, sem
  olhar o sinal): a primeira linha é o setor do título. No celular, cada setor são
  duas linhas: nome, barra e percentual; embaixo, "volume 1,1 vez · 2 fora do comum",
  e as fortes só quando há ("2 altas fortes"), sem o lado que é zero.
- **Os papéis**: abre em "Fora do comum" e diz quantos ficaram de fora, por motivo,
  com "Ver todos". Cada filtro mostra quantos papéis traria com os outros como
  estão. Em 5 e em 20 pregões não há leitura: as fichas viram faixas de volume. A
  busca procura em todas as leituras. A lista aparece de 30 em 30 (15 no celular),
  com a conta do que falta. Da segunda tela em diante, uma barra presa leva de volta
  aos filtros.
- O recorte mora no endereço (`pregao`, `periodo`, `ver`, `meus`, `lado`, `leitura`,
  `grupo` e `setor`, este repetido porque há setor da B3 com vírgula no nome). O
  aparelho só lembra o grupo e a ordem: filtro esquecido engana.
- As leituras e as regras fecham a página, em lista de definição.

**Carteira › Altas e baixas** (`OwnMovements`): os até três ativos que mais
se afastaram do que costumam no último pregão lido, com o dia no título, porque o
painel em volta é o preço de agora. Sem nenhum, o bloco continua e diz quantos foram
olhados.

**Como aparecem.** Barra e traço crescem do zero ou da véspera; marca e rótulo
esmaecem depois da barra deles. Trocar de pregão desenha tudo de novo, porque é
outro dia; ordenar e filtrar não redesenham. Com menos movimento, tudo nasce pronto.

Na demonstração, `?movimento=` no fim do endereço troca o momento
(`demo/demoMovement.ts`): `calmo`, `extremo`, `andamento`, `a-caminho`, `atrasado`,
`sabado`, `primeiro-uso`, `ninguem`, `meus-oito`, `erro` e os outros de
`MOVEMENT_SCENARIOS`.

### Histórico

Carteira › Aportes (§ 2.1): o livro dos aportes, um por dia × carteira, com os
itens. Os registros do Aportar aparecem ali com a origem "Aportar" e a linha do
caminho.

## Painel da Carteira

A variação do mês no patrimônio, a rentabilidade do mês, a composição
(recolhida no fim) e as altas e baixas de hoje (abertas, ao lado das classes),
em `docs/painel.md`. Seta, sinal e palavra ("acima"/"abaixo"/"alta"/
"baixa") andam juntos; a cor só reforça. Os rótulos do Sankey mostram só
percentual; reais ficam na tabela e na faixa, todos por `useMoney`. No celular
o diagrama dá lugar às barras empilhadas.

## Ocultar valores

O **olho** (botão de alternância com `aria-pressed`, na barra de navegação,
junto do tema) mascara os valores em todas as telas e fica salvo no
`localStorage` (`prumo.hide-values`).

- O ponto central é o `PrivacyProvider`: toda tela formata dinheiro e
  quantidade por `useMoney()` (`brl`, `compact`, `quantity`), e nenhuma decide
  sozinha. Com o olho fechado, esses formatadores devolvem `R$ ••••` e `••`.
- Vale para Carteira, Aportar (plano, troco, frases dos avisos, "último
  aporte"), histórico, folhas de edição e de registro, o patrimônio (o
  `CountUp` não conta número nenhum) e a rosca do plano.
- O leitor de tela lê a máscara: não há `aria-label` nem texto `sr-only` com o
  valor, e o `CountUp` só tem texto escondido quando está contando.
- Os avisos do teto e do limite também: o preço e o teto do "acima do seu
  teto" e o que ficou sem destino por causa do limite saem como `R$ ••••`; o
  limite em si (15%) é percentual e fica.
- **Campos de valor** (aporte, quantidade, valor atual, preço manual, teto de
  preço) seguem
  editáveis: fora do foco mostram a máscara; com o foco mostram o número, para
  a pessoa ver o que digita — o campo do aporte abre vazio, então nada vaza ao
  abrir. Os botões − e + da quantidade continuam funcionando às cegas.
- O **sentido** do preço também é dado: com o olho fechado somem as setas ▲/▼ e
  o brilho verde/vermelho. O selo "Ao vivo" fica, porque diz só o estado.
- **Lançamentos e posição**: preço médio, custo, resultado e lucro realizado
  em reais viram `R$ ••••` (sem sinal: o sentido fica na rentabilidade em %);
  na lista, a linha diz só o tipo, a data e "•• cotas × R$ ••••"; os campos
  do formulário seguem a regra dos campos de valor acima. Na linha da
  Carteira, "PM R$ ••••". O câmbio do lançamento é cotação pública e fica.
- **Alertas**: o exemplo do resumo mostra `R$ ••••` no lugar de cada valor. O
  olho só protege a tela; o que o servidor manda ao Telegram é decidido por
  "Sem valores no resumo" (ver [alertas.md](alertas.md)).
- Ficam visíveis o que não é valor em reais: percentuais (inclusive a rentabilidade da posição), notas, nomes e
  tickers, e os atalhos fixos do campo do aporte (R$ 500, R$ 1.000...).

## Acessibilidade

- Contraste mínimo 4,5:1 para texto nos dois temas, sobre o vidro, o painel
  opaco e o balão; 3:1 para marca de gráfico, borda de campo e anel de foco
  (conferido por teste: ver "Cor: os tokens e o que o teste confere").
- Todo controle alcançável por teclado, foco visível: um anel só em todo o
  produto (`--focus-ring`, 2 px afastado 2 px), dourado no escuro e âmbar
  escuro no claro, com 3:1 ou mais sobre qualquer superfície. O gráfico de
  linha também: é um controle deslizante que percorre as datas.
- Folhas são `dialog` com foco preso e `Esc` fecha.
- Números com `aria-live="polite"` no resultado do aporte.
- Gráficos de barras e roscas têm descrição (`role="img"` + `aria-label`) e uma
  tabela escondida ou a lista ao lado com todos os números; recebido e a receber
  se distinguem por desenho (cheio × listrado), nunca só por cor.
- O preço ao vivo **não** é anunciado (mudaria a cada segundo); o selo de
  estado é `role="status"` e só fala quando o estado muda.
- O selo "abaixo do ideal" traz seta e texto; a barra de atual × ideal é só
  desenho (`aria-hidden`), e o texto ao lado diz os dois números.
- No trilho e na subnavegação, a área e a página de agora levam `aria-current="page"`; a subnavegação é um `nav` com nome ("Páginas de Desempenho").
- O termo do glossário (`Term`) é um botão com o próprio texto como nome; a explicação entra numa região de status ao abrir, por ponteiro, foco ou toque. A pontuação colada nele (")", ",", ":") vai junto para a linha seguinte: `TermText` cola sozinho; em frase escrita à mão, `<Term trailing=")">`. O botão é caixa atômica e o CSS sempre deixa quebrar depois dela, então nenhum truque de CSS (nem "word joiner") resolve: a cola é um `span` sem quebra.
- Alvos de toque ≥ 44px. No toque (`pointer: coarse`), controle denso de 32–36 px (chip, ícone pequeno, link de ação, "x" do comparador, chave, símbolo de ativo em tabela) alcança 44 px por uma margem invisível (`::after`), sem crescer o desenho; campo de texto denso ganha a altura (não tem `::after`). Link dentro de frase e termo do glossário ficam na exceção de alvo em linha de texto.
- Campo com foco: borda na cor do anel (3:1) e halo; o campo grande do Aportar troca a linha de baixo para a cor do anel (o dourado da marca tem 1,7:1 sobre o claro).
- Ícone do ativo: só enfeite (`aria-hidden`, `alt` vazio); nenhuma informação
  depende dele. Iniciais com contraste ≥ 4,5:1 nos dois temas.
- Régua das referências e barras do Bazin: `role="img"` com o resumo inteiro
  no nome ("Hoje R$ 42,00: 18,3% acima do Bazin (R$ 35,50) e …"); o desenho
  não carrega nada que o texto ao lado não diga. Link externo (site da
  empresa) com o ícone e "(abre em outra aba)" para o leitor de tela.
- Cor nunca sozinha: os avisos do teto e do limite são frase com ícone; o
  estado da chave do limite também vem escrito. O controle do limite anuncia
  o valor como "15% da carteira" (`aria-valuetext`).
- Rentabilidade: o leitor de tela ouve "rentabilidade +9,2%" (o rótulo é
  texto `sr-only`); o sinal é texto, não só cor. Verde e vermelho são os
  `--success`/`--danger` dos temas, com contraste ≥ 4,5:1 nos dois.
- Lançamentos: cada campo com rótulo; o que muda o sentido da quantidade é
  dito no `aria-describedby` do campo; os botões de editar e apagar dizem qual
  lançamento ("Apagar Compra de 10/02/2026"); erros em `role="alert"`.

## Texto

Português do Brasil, frases curtas, sem jargão. Valores em `pt-BR` (`R$ 1.234,56`).
Erros dizem o que fazer, não o código.

## Decisões de acabamento

| Data | Decisão | Motivo |
|---|---|---|
| 2026-11-30 | Nos 12 meses, o Desempenho não mostra o resumo do cabeçalho; o título dos sinais vitais é a resposta. Nos outros períodos o resumo volta. | Era a mesma frase duas vezes, uma embaixo da outra. |
| 2026-11-30 | A classe mais longe da meta sai sem artigo ("Ações Internacionais está 30,0 p.p. abaixo da meta"). | Artigo fixo erra a concordância com nome plural ou masculino. |
| 2026-11-30 | Link solto de ação (sinais vitais, `.link-btn`) sem sublinhado em repouso; sublinhado no ponteiro e no foco. Link dentro de frase continua sublinhado. | Seis sublinhados dourados competiam com os números; um padrão só para link de ação. |
| 2026-11-30 | Número de faixa encolhe pela largura da própria caixa antes de quebrar. | Número quebrado no meio não se lê. |
| 2026-11-30 | Tabela longa (calendário dos meses que pagam) com cabeçalho preso ao rolar; no celular, uma fileira de 12 meses por ativo. | Densidade sem esconder: a coluna de cada mês continua nomeada com dezenas de ativos. |
| 2026-11-30 | Seção da folha do ativo montada na página de qualquer ativo: as curtas empilham, as tabelas largas (imóveis) vão na linha inteira, e uma seção que já é painel não ganha outra moldura. | Ritmo da grade com 4–6 seções de alturas muito diferentes; nada de caixa dentro de caixa. |
| 2026-11-30 | Botão de texto em lista densa (o "Copiar" das fichas) tem a altura do texto; o alvo de 44 px no toque vem da margem negativa. | O alvo de toque não precisa custar a altura da linha. |
| 2026-12-01 | Fundos Imobiliários (`--c-br_reits`) passa de âmbar a amarelo-citrino; a segunda categoria (`--cat-2`), de dourado a amarelo-lima. | A classe e a categoria tinham a cor do dourado do dinheiro (ΔE 0,03 em OKLab): na Carteira, FII, nota e patrimônio liam como uma coisa só. Agora ΔE ≥ 0,08, com teste. |
| 2026-12-01 | O escolhido do `Segmented` e da pílula comum é uma superfície neutra um passo acima (`--surface-raised`), não dourada. | Num painel de gráfico o seletor de visão disputava com a série da mensagem; o dourado volta a ser só dinheiro e ação principal. |
| 2026-12-01 | Séries mais claras no tema escuro (a carteira `#f3ba44`, no tom do dourado da interface). | As linhas ficavam abaixo do resto da tela em luminosidade; a carteira era um mostarda ao lado do dourado. |
| 2026-12-01 | Anel de foco próprio (`--focus-ring`), sem mexer no raio de quem recebe o foco; borda de campo com 3:1 (`--border-field`); verde de alta do claro escurecido. | No claro o anel dourado tinha 1,8:1 e o verde, 4,4:1 sobre o vidro; o foco arredondava o elemento para 10 px. |
| 2026-12-01 | Entrada de gráfico tem teto próprio (0,5 s; 0,75 s com a cascata), separado do teto de 300 ms da resposta. | O dono pediu gráfico que entra desenhando; a 300 ms o desenho não se percebe. O dado está legível desde o primeiro quadro. |
| 2026-12-01 | Entradas em CSS (`.m-enter`, `.chart-*`), com `scale`/`translate` individuais e `fill-mode: backwards`; o `motion` fica para o que depende de estado. | Sem custo de JavaScript por marca, inertes no teste, e compõem com o `transform` de quem já se posiciona. |
| 2026-12-01 | Trocar a escolha de um `Segmented` dentro de um `Panel` faz o corpo do painel reentrar, sem remontar. | Transição em vez de corte seco em todo painel com seletor, de uma vez, sem perder campo, foco nem estado. |
| 2026-12-01 | O `LineChart` redesenha quando o período muda, destaca a série perto do ponteiro e é um controle deslizante no teclado. | Trocar de período cortava seco; o gráfico não tinha acesso por teclado; o balão não dizia qual linha era qual. |
| 2026-12-01 | A rosca entra varrendo por máscara; `useEntrance` faz nascer no estado final o que o `motion` anima por atributo. | Os arcos cresciam todos juntos; linha, rosca e barras ignoravam "menos movimento" (o `MotionConfig` só segura transformações). |
| 2026-12-01 | Painel em repouso sem sombra projetada (`--shadow-panel`); o véu da folha só escurece (`--scrim`); saem os halos dos pontos de classe. | Borda + sombra + luz interna + desfoque no mesmo cartão; duas camadas de desfoque na folha; dez halos numa lista. |
| 2026-12-01 | `EntranceBoundary` zera o contexto de presença em volta das marcas do `LineChart` e do `Donut`. | O `AnimatePresence initial={false}` do `Shell` bloqueava a entrada de todo componente `motion` criado na primeira tela da sessão (medido: linha parada em 656, rosca em 311; com a fronteira, 0 → 654 e 233 → 311). As outras entradas pelo `motion` ainda estão sob o bloqueio. |
| 2026-12-01 | Navegação em dois níveis: onze áreas pela pergunta de quem usa, com as páginas de cada uma numa linha de abas no alto do conteúdo. Objetivos, calculadoras, impostos, importar e gerenciar carteiras saíram de Ajustes; o mercado saiu de dentro da Análise. | "Funcionalidade escondida é somente custo": Risco, Rastreador, Comparador e as calculadoras estavam atrás de link de cabeçalho ou no fim de outra tela. |
| 2026-12-01 | Cada calculadora é uma página (Planejar), e não uma opção de seletor dentro de Objetivos. | A reserva de emergência ficava a três cliques e a quatro telas de rolagem no celular. |
| 2026-12-01 | No celular, a barra de baixo tem seis áreas com o nome à vista (Aportar, Carteira, Renda, Agenda, Desempenho, Tudo); as outras cinco ficam em "Tudo". | Sete ícones sem nome não diziam o que eram; onze não cabem. |
| 2026-12-01 | A Agenda é área própria, a um clique, em `#/agenda` (decisão do dono); a tentativa de pô-la dentro da Renda saiu, e `#/renda/agenda` redireciona. | É consulta frequente, e a dois cliques ela piorava em relação ao que já existia. |
| 2026-12-01 | A abertura continua sendo Aportar; o mapa do que o app faz é a tela "Tudo", com busca e atalho (`/`). | Um índice na abertura custaria um clique a mais na tarefa mais frequente. |
| 2026-12-01 | Sigla e jargão levam `Term` (pontilhado discreto; ponteiro, foco e toque), uma vez por bloco, com o texto do glossário. | O mesmo termo tinha explicações diferentes em telas diferentes, ou nenhuma. |
| 2026-12-01 | Análise leva "como ler" à vista (o seu número, o que mede, como ler), com um botão que o desliga em todas as telas. | Risco pedia interpretação; explicação só no ⓘ não era lida. |
| 2026-12-01 | A área de agora é uma placa neutra (`--surface-raised`) com o fio de prumo dourado na borda; a página de agora, o traço dourado. Saiu o bloco dourado cheio com brilho. | Era o elemento mais forte de toda tela e disputava com o botão principal; uma marca por nível, as duas no idioma do escolhido do `Segmented`. |
| 2026-12-01 | A placa e o traço deslizam por FLIP no compositor (`useSlidingMark`, WAAPI, `--dur-slow`), não por `layoutId`. | A mola do `motion` roda no fio principal: com a tela nova montando, o trilho saltava de 541 a 229 px sem quadro intermediário (sonda `f0-probe.mjs`). |
| 2026-12-01 | Trilho sem sombra; seletor de carteira com contorno, nome inteiro em duas linhas e uma linha fina antes das áreas. | O trilho não flutua (como o painel em repouso); o seletor parecia uma área ativa e cortava o nome ("Aposenta…"). |
| 2026-12-01 | Foco do trilho e das abas por dentro do item; balão e abas usam `--focus-ring` (antes, dourado fixo). | A lista do trilho rola por dentro e cortava o anel; no claro o dourado fixo tinha 1,8:1. |
| 2026-12-01 | No celular, o fundo esmaece sob os botões fixos do alto. | O texto que rola passava por trás da marca e do seletor. |
| 2026-12-01 | Balão do termo: superfície do menu, `--text-sm`, entra do gatilho em 140 ms e sai em 90 ms por cópia muda. | Saía seco e o tamanho da letra era solto (0,82rem); a saída não pode atrasar o esvaziamento da região de status. |
| 2026-12-01 | "Como ler": conclusão em `--text`, explicação um tom abaixo depois de um respiro; o interruptor é neutro, com chave desenhada. | Aparece em todo painel de análise e precisa ser calmo; o interruptor usava a pílula dourada do atalho de valor do Aportar. |
| 2026-12-01 | Ícones novos: Mercado é o prédio da bolsa, Impostos um recibo de cantos redondos, Tudo a grade com o raio da família. | A bússola do Mercado repetia o círculo do Planejar, logo abaixo; o recibo tinha cantos vivos. |
| 2026-12-01 | O interruptor (`.switch`) ligado é uma trilha neutra cheia (`--text-subtle`) com o botão na cor da página; desligado, trilha apagada com o botão cinza. Fim do dourado nas chaves. | Quarenta chaves ligadas nas regras da análise eram uma parede dourada, e o dourado é do dinheiro e da ação principal (aqui, "Salvar"). A posição do botão e o preenchimento dizem o estado, não a cor. |
| 2026-12-01 | A barra de salvar flutua com sombra e luz na aresta de cima, sem borda e sem desfoque, e é opaca; com mudança, a frase sobe de peso, ganha um ponto e o botão dá um estalo de escala (200 ms). | Borda, sombra e desfoque juntos eram três efeitos na mesma superfície; o texto que rolava por baixo aparecia através dela. O estalo mostra que o botão acendeu. |
| 2026-12-01 | O nome do olho e do tema (`NameTip`) é balão de popover só com sombra; entra de onde o ícone está (4 px, escala 0,97, 140 ms) e sai em 90 ms. | Mesma família do toggletip; borda forte e sombra juntas eram ruído. |
| 2026-12-01 | O anel das Metas é neutro enquanto a soma não fecha, verde ao fechar 100% e vermelho ao passar; o estalo de escala acontece só quando a soma fecha (não a cada abertura da tela) e o traço obedece a "menos movimento". Sem brilho. | O dourado do painel é do botão "Salvar"; o fechamento é o momento expressivo da tela; filtro persistente em painel com vidro repinta errado. |
| 2026-12-01 | Em "Tudo", o nome da função está em tinta de texto (não dourado), a linha inteira é o alvo (seta à direita, fundo e dourado só ao apontar ou focar), cada grupo abre com um filete e o ícone da área vai numa pastilha neutra. O trecho achado pela busca fica marcado (`<mark>`), no mapa de funções e no Glossário. | Sessenta nomes dourados em quatro colunas eram uma parede de texto; a hierarquia agora é nome, o que faz, onde fica. O destaque diz por que aquele resultado apareceu. |
| 2026-12-01 | No Glossário, a sigla vai em fonte de título, o nome por extenso ao lado, em tinta apagada; o título do grupo corre num filete; o termo pedido no endereço ganha superfície elevada e um lampejo dourado de 480 ms. | 86 termos em colunas sem hierarquia; o lampejo diz para onde olhar depois do salto da busca. |
| 2026-12-01 | Impostos em duas páginas: Imposto do mês e Declaração anual; o que ficou fora da conta, aberto, em cada uma. | Três tarefas numa tela de 5,4 alturas; a declaração, que se procura em abril, estava a quatro telas de rolagem (decisão do dono: tela longa vira páginas). |
| 2026-12-01 | Calculadoras: o título é a pergunta, o resultado é o primeiro painel (antes das premissas, também no celular) e a reserva abre com um gasto de exemplo. | O dono reclamou que elas ficavam escondidas; no celular o número estava uma tela abaixo dos campos, e a reserva abria zerada, sem resposta. |
| 2026-12-01 | Importar da B3 com os passos numerados e nomeados no alto, o de agora marcado; a prévia empilha no celular. | A pessoa não via em que passo estava; a tabela rolava 637 px de lado no celular. |
| 2026-12-01 | Premissas de cada objetivo em uma linha à vista, todas no ⓘ; um "como ler" só para as curvas da página. | 18 linhas de premissa com três objetivos; o mesmo texto de leitura repetido em cada cartão seria ruído (decisão do dono: linha-resumo + ⓘ). |
| 2026-12-01 | Curva dos objetivos: entra por recorte (não `pathLength`), a faixa é um degradê (mais denso junto ao otimista), o ponto de chegada leva halo e surge quando o traço o alcança; balão pelo `ChartTooltip` e controle deslizante no teclado. | `pathLength` corta a linha com `non-scaling-stroke`; o balão e o teclado só existiam no `LineChart`; a faixa chapada saía num marrom opaco no escuro. |
| 2026-12-01 | Barra de progresso do objetivo cresce com `chartGrow` e `useEntrance` (em cascata entre os cartões), não mais `SPRING.value` direto. | A mola de largura ignorava "menos movimento"; o cartão entra em cascata (`Reveal`). |
| 2026-12-06 | Aportar: a cesta entra em "O mesmo valor em cada caminho", com a etiqueta "só os da carteira recebem"; na cesta, o painel Avisos diz a parte de uma classe que não compra, o motivo e para onde o valor foi. | Com R$ 1.000, a cesta mostrava R$ 491,12 de troco sem explicação e não aparecia ao lado dos outros caminhos. |
| 2026-12-04 | Um campo de prazo só (`DeadlineField`) em Objetivos e Estratégias; o link "Estratégias deste objetivo" no cabeçalho da faixa; a faixa do prazo e o "já basta"/motivo no quadro; "O mesmo valor em cada caminho" no fim do plano do Aportar. | Dois campos com estados diferentes para o mesmo prazo confundiam; o objetivo e os caminhos dele estavam a duas telas sem ligação; traço mudo na célula escondia o porquê; comparar caminhos pedia trocar o seletor um a um. |
| 2026-12-04 | Objetivos em faixas de largura inteira (quanto falta, quando chega, para chegar no prazo, e se, premissas e avisos); o título da data em reais de hoje, com reais da época ao lado; prazo "só para ver" com "Guardar este prazo". | Em cartões de 340 px, as três perguntas mais a sensibilidade passavam de 1.100 px de altura e cartões de alturas diferentes; a meta com o poder de compra de hoje é a que a pessoa quer dizer (decisões 1, 3 e 5 do dono). |
| 2026-12-01 | Calculadoras: o resultado é o número, sem caixa dentro do painel (o principal ocupa a linha e tem tamanho de resposta; os de apoio vêm embaixo); os números contam (`CountUp`) e uma barra sob eles se ajusta a cada premissa (`clip-path` + transição de 280 ms); os juros compostos mostram a composição do saldo (o que se pôs × juros, só a proporção escrita). | O dono pediu que a resposta acompanhasse a premissa ao vivo; três cartões afundados dentro do painel eram caixa dentro de caixa. A barra é o "X% da meta" que o número já dizia, desenhada. |
| 2026-12-01 | "Copiar" das fichas confirma no próprio botão (um visto por 1,6 s, largura constante) e fica em tinta de apoio, com o dourado no ponteiro. | Cem links dourados disputavam com o dinheiro; o único retorno era um aviso longe do campo. |
| 2026-12-01 | Impostos: o aviso de responsabilidade e o "fora da conta" são neutros (superfície afundada, sem borda dourada); o ano-calendário escolhido é a superfície um passo acima (como o segmentado); as ações de cada mês ficam na tinta do texto com sublinhado (o dourado volta no ponteiro); os meses e as fichas entram em cascata (≤ 8 itens). | Aviso permanente não é alerta; o dourado é do dinheiro; sem o sublinhado a ação na tabela não pareceria clicável (exceção à regra de 2026-11-30, dentro de tabela onde a tinta já é a do texto). |
| 2026-12-01 | Passos da importação: círculo numerado, o feito vira um visto na tinta do texto, só o de agora leva o anel dourado (o fio de prumo da navegação) e um fio liga os passos e se preenche; a leitura da planilha guarda o lugar da prévia (`RowsSkeleton`). | O dourado cheio no passo de agora disputava com "Ler planilhas"; sem transição o avanço não se percebia. |
| 2026-12-01 | Gerenciar carteiras: os dois ajustes raros ficam sem o vidro (superfície afundada) e com o título de bloco em tinta de apoio; "Transferir", na folha, é `soft` (o principal da folha é Salvar). | A diferença de peso entre "Suas carteiras" e o resto era só de ordem; duas ações douradas na mesma folha. |
| 2026-12-01 | Renda (F2, acabamento): os três gráficos de barras (mês a mês, histórico, projeção) usam o balão comum (`ChartTooltip`), o recuo comum (`.chart-marks`) e são uma parada só de Tab (← → andam pelas barras, Home/End, Esc), por `features/income/useBarPointer.ts`; o histórico perdeu o `<title>` nativo. | Três balões próprios, um sem balão e nenhum com teclado; agora o mesmo gesto e o mesmo desenho do `LineChart`. |
| 2026-12-01 | Na Renda, o valor de cada linha (próximos pagamentos, livro) e o da estimativa ficam na tinta de texto; o número da meta desce ao tamanho do "Recebido em 12 meses" e fica sem dourado; a barra da meta perdeu o halo e a borda. | O dourado da página é o fato (o recebido) e a série da mensagem: eram 30 números dourados empilhados. Hierarquia por cor antes de tamanho. |
| 2026-12-01 | Listas da Renda e da Agenda separam por linha fina (como as tabelas da mesma tela), não por uma caixa funda por linha; "Recebido" no livro é só a palavra, "A receber" e "automático (B3)" mantêm a borda. | Caixa dentro de caixa; a exceção se vê pela forma. |
| 2026-12-01 | Mapa de calor e meses típicos: apontar uma célula acende a linha e a coluna (`useCross`); o resto recua a `--chart-dim`. No escuro, os três passos de cima da escala `--heat-*` com menos croma (mesma luz). | A grade típica tem metade das células no passo mais alto: o dourado cheio em centenas de células brigava com a mensagem. |
| 2026-12-01 | Agenda: chip de tipo escolhido é neutro (`--surface-raised`) e a cor do tipo fica só no ponto (anel vazio quando desligado); o dia escolhido do calendário é neutro e o de hoje tem o número sublinhado em dourado; os três rótulos do filtro na mesma linha. | Sete pílulas de borda e fundo coloridos; seleção neutra como no resto do app; hoje marcado pela forma. |
| 2026-12-01 | Entradas da F2: blocos das páginas em cascata (`.m-enter` por posição); a rosca de Quem pagou varre como a `Donut` (máscara, sem halo no arco aceso); barra da meta por `scaleX`; barras de Quem pagou por `.chart-grow-x`; células típicas e semanas do calendário por `.chart-fade`; dias da Agenda, linhas do livro e manchetes por `.m-enter`. Trocar de visão na Agenda, de mês, de horizonte da projeção e entrar em "Outros" remonta o conteúdo (`ViewSwap`), sem tirar o foco do ‹ ›. | Nenhuma troca com corte seco; tudo com as primitivas da fundação. |
| 2026-12-01 | Análise: os grupos ok, sem dado e desligadas ficam abertos, em linha compacta (frase em peso normal e tom atenuado, diagnóstico em letra menor, título do grupo um passo abaixo de "Pontos a ver"); em sem dado e desligada o diagnóstico segue até o fim da linha, com as colunas dos números alinhadas às da tabela de cima. | Recolher contava como tirar, mas a tela tinha crescido de 3,04 para 4,27 telas em 1440: a altura volta pela densidade (hierarquia por peso e tom), sem esconder regra. |
| 2026-12-01 | No cartão estreito do perfil de risco, o "como ler" leva o rótulo corrido ("O que mede · …") e a legenda da mistura fica na linha do nome; o link "onde ver" das regras tem a altura do texto (44 px no toque, pela margem negativa). | O rótulo empilhado e a legenda embaixo da barra somavam cinco linhas; o link de 44 px fazia cada ponto a ver ter 60 px. |
| 2026-12-01 | Rastreador: os nomes de duas linhas assentam na base, com a seta na última linha; a seta é alvo próprio (fundo no ponteiro, afunda ao pressionar); a coluna que ordena fica na tinta cheia; enquanto a ordem nova chega, a tabela fica um tom abaixo; o cabeçalho prende ao rolar e só ganha superfície opaca quando está preso (`scroll-state`). | A ordenação vem do servidor (350 ms de espera + rede): o clique precisa responder na hora. Uma faixa opaca fixa no cabeçalho parado virava caixa dentro do painel. |
| 2026-12-01 | Bolhas dos Resultados: surgem em cascata (`.chart-pop`), a apontada fica e as outras recuam, o balão é o `ChartTooltip` encostado na borda da bolha; deslizam só quando a comparação muda; preenchimento leve com contorno cheio. | Não tinham entrada, destaque nem balão; na abertura escorregavam ~130 px de lado (da largura provisória para a medida); o dourado a 35% virava marrom no escuro. |
| 2026-12-01 | Histórico anual: as colunas de ano têm a mesma largura nos dois blocos, os blocos se separam pelo espaço de grupo, o nome preso à esquerda só ganha fundo quando o bloco rola; trocar o indicador do gráfico redesenha as barras (`ViewSwap`). | O segundo bloco desalinhava os anos do primeiro, e o fundo do nome preso desenhava uma coluna-caixa mesmo sem rolagem. |
| 2026-12-01 | Barras em HTML da frente (pontuações da Análise, imóveis por estado, desconto de holding) crescem por `.chart-grow-x` (compositor); os imóveis por estado recuam as linhas não apontadas; o ponto do P/VP surge; a barra do perfil de risco se revela da esquerda (`.chart-draw`). | Uma primitiva só, que nasce no estado final com menos movimento e não anima largura. |
| 2026-12-01 | Seleção neutra também no teto (a opção escolhida em `--surface-raised`) e no período do comparador; o aviso de referência pública sem fio dourado; as cinco cores `--cmp-*` entram no teste de paleta (3:1 e distância entre si e das referências). | Dourado é dinheiro e ação principal; o teto escolhido e o período eram dourados sem ser dinheiro. |
| 2026-12-01 | O preço de agora nos Seguidos e na página do ativo pisca na cor do sentido, com a seta, quando muda (`PriceFlash`, oculto com o olho fechado). | O preço ao vivo trocava sem sinal; é o mesmo gesto da Carteira. |
| 2026-12-01 | Carteira › Posições: no resumo, os cinco números alinham pelo topo e um filete separa o patrimônio (herói) dos quatro de mesmo peso; a Distância da meta reparte a altura do painel (linhas de até 64 px, encostadas) com a meta num tracejado contínuo. | As células centradas na vertical ficavam em alturas diferentes; o painel da meta esticava até o resumo e sobrava um vão embaixo das barras. |
| 2026-12-01 | Na lista de ativos, a nota e o selo "abaixo do ideal" em tinta neutra; na folha do ativo a nota continua dourada. | Dez quadrados dourados por tela disputavam com o patrimônio e com "Adicionar ativo"; o número e a palavra já dizem o estado. |
| 2026-12-01 | Altas e baixas de hoje e Histórico de aportes em linhas (filete e superfície do ponteiro), não em caixas dentro do painel; a classe escolhida é a superfície um passo acima com o fio da cor dela. | Caixa dentro de caixa; a seleção tinha um terceiro desenho (moldura colorida). |
| 2026-12-01 | Preço ao vivo: só o número muda — a cor do sentido esmaece (1,6 s) e ele chega com um passo de 3 px na direção em que andou. | Transição discreta sem piscar a linha; o passo diz o sentido antes de a cor ser lida. |
| 2026-12-01 | Aportar: o cartão do plano sobe 2 px, clareia e engrossa a faixa da classe no ponteiro e no foco de dentro; a faixa perde o halo; "Comprei" em tinta neutra com contorno; "De onde vem" em tinta apagada. | O plano é o momento da tela e o cartão não respondia; o dourado fica com o valor (dinheiro) e com "Registrar N comprados" (um primário). Só `translate` e `scale`: nenhum `filter` sobre o vidro. |
| 2026-12-01 | Composição: as faixas do Sankey se revelam da esquerda para a direita, coluna a coluna, e apontar um bloco ou faixa destaca o caminho inteiro (o resto recua a `--chart-dim`); trocar de visão ou de nível redesenha (`ViewSwap`); o nível escolhido é superfície neutra. | O fluxo é a resposta da página; o caminho apontado mostra de onde o dinheiro vem e para onde vai. O nível em dourado repetia o "escolhido" com outro desenho ao lado do seletor de visão. |
| 2026-12-01 | Barras empilhadas, concentração e lucro × prejuízo crescem em cascata; a legenda aponta a fatia (e a linha da lista, a fatia da rosca); os pequenos múltiplos entram em cascata contida; trocar % por R$ refaz as barras. | Os quatro comportamentos de gráfico em todo desenho da frente. |
| 2026-12-01 | Setores em linha flexível: o painel com desenho pede o dobro da largura do que é só a frase. | A grade de colunas iguais deixava a terceira coluna vazia e as barras espremidas. |
| 2026-12-01 | Abas da folha do ativo: traço dourado que desliza (`useSlidingMark`, que passou a aceitar `role="tablist"`), ponteiro com traço neutro, foco por dentro; a aba que abre entra como troca de visão e a folha desliza até a altura nova em 200 ms (`useSheetHeightGlide`, a única animação de altura do app). | Trocar de aba cortava seco e a folha centrada saltava pelas duas bordas. |
| 2026-12-01 | Período do Desempenho e janela do Risco num `Segmented` neutro; o "Como ler" fora da cápsula, depois de um respiro. | O `chip--quick` dourado é do atalho de valor; ligado, o "Como ler" parecia a sexta janela escolhida (região comum separa escolha de preferência). |
| 2026-12-01 | Trocar de período ou janela: os números de antes recuam até os novos chegarem; no Risco, os painéis da janela nova entram de novo. | A troca era um corte seco: os números mudavam no lugar e as bolhas saltavam. |
| 2026-12-01 | Números dentro de painel no Desempenho sem fundo afundado: espaço e fio vertical fino. | Oito caixas afundadas no painel do patrimônio e seis nos sinais vitais: caixa dentro de caixa. |
| 2026-12-01 | Links dos sinais vitais na tinta do texto; dourado e seta que anda só no ponteiro e no foco. | Seis links dourados, mais seis pontas douradas dos traços, competiam com os números. |
| 2026-12-01 | Matriz: linha e coluna da célula apontada ficam, as outras recuam, e a régua do "Como ler" marca o valor. | 1.156 números sem guia; a régua não dizia onde a célula caía. |
| 2026-12-01 | Na página "de onde vem", barra, bolha e linha da tabela do mesmo ativo acendem juntas. | Três vistas do mesmo ativo lado a lado sem ligação entre elas. |
| 2026-12-01 | As bolinhas 1, 2 e 3 da queda também dentro da frase do "Como ler", ligadas às do desenho. | A explicação citava "(1)", "(2)", "(3)" sem mostrar quais eram. |
| 2026-12-01 | Etapa final: troca de tela sem `AnimatePresence` (a nova monta no quadro do clique, a antiga sai na hora); o botão do segmentado e do Sim/Não deslizam por `useSlidingMark`, não por `layoutId`. | O modo "wait" segurava a tela vazia ~0,3 s (0,7 s quando a subnavegação aparecia ou sumia); medido no build de produção, layout.md § 24. |
| 2026-12-01 | Degraus de texto acima de `--text-lg` (`-xl` a `-4xl`), `--text-base`, raios `--r-xs`/`--r-2xs` e `--warning`; os valores soltos dos CSS das telas viram token (74 → 5 tamanhos, 66 → 8 raios). | As frentes pediam os passos que faltavam; cada tela inventava o seu 1,1/1,2/1,25 rem. |
| 2026-12-01 | "A ver" (selo e ícone de atenção da Análise) em âmbar (`--warning`), não em dourado. | O dourado é dinheiro e ação; o aviso disputava com o patrimônio. |
| 2026-12-01 | Todo chip de escolha (período, nível, ano, valor rápido do Aportar) com o mesmo "escolhido": superfície um passo acima, como o segmentado. | Três desenhos de escolhido em três telas, um deles dourado; o valor já está dourado no campo. |
| 2026-12-01 | `CountUp`: 0,48 s desacelerando, nasce em 92% do valor, valor já visto na sessão nasce pronto. | A mola assentava os centavos em 1,5–2 s (o número divergia do título) e o patrimônio contava do zero a cada volta à Carteira. |
| 2026-12-01 | Menos movimento: `animation: none` em vez de 0,01 ms; os cartões do plano só esmaecem (sem desfoque). | A animação curtíssima mostrava o quadro de partida por 1 a 3 quadros; o desfoque escapava do `MotionConfig`. |
| 2026-12-01 | Gráficos que não são linha: um padrão só de ponteiro e teclado, sem primitiva nova. Uma parada de Tab por desenho; ← → (e ↑ ↓ onde há duas dimensões) andam pelas marcas, Home/End vão às pontas, Esc sai; a marca apontada fica e as outras recuam a `--chart-dim` (`.chart-marks`/`.chart-mark`); o balão é o `ChartTooltip`. Barras: `features/income/useBarPointer.ts`; grade (mapa de calor, meses típicos): `features/income/useCross.ts`, só ponteiro e foco por célula; bolhas do Risco: o controle por `input` escondido do `BubbleChart`. | Unir os três num hook comum pedia mexer em seis gráficos de quatro telas no fim da revisão, com risco de regressão de teclado; o comportamento visível já é o mesmo. As bolhas dos Resultados ainda não têm teclado (pendência). |
| 2026-12-01 | Respostas automáticas no checklist. Aba Nota: cada pergunta com o estado — sua (pílula cheia), "Automática" (selo de texto, pílula tracejada e a linha do dado: números, período, fonte), "Sem resposta — <motivo>" (sem regra: "só você responde"); a divergência "Pelo dado: Não — …" com "Usar o dado"; o contador "11 de 11 respondidas: 8 suas, 3 automáticas"; a mudança do dado embaixo da pergunta e o lote com prévia. Carteira: selo "N automáticas" na linha e o aviso da nota que mudou com o dado (30 dias ou até "Entendi"). Critérios: a regra de cada pergunta e o lote da carteira. | Pedido do dono ("facilita o preenchimento"): o dado responde onde a pessoa deixou em branco, nunca por cima dela, e diz de onde veio; tracejado + selo para a cor não ser a única pista. |
| 2026-12-01 | Nota do checklist sem piso (sins − nãos, pode ser negativa) e peso nota + 1 no aporte. Na Carteira, a nota negativa sai "−2" na tinta neutra do zero, com o selo neutro "⚠ fora do aporte: nota negativa" no lugar do ideal; o nunca avaliado sai "—" em vez de 0. Na folha do ativo, a aba Nota diz o efeito da nota de agora (sem resposta → sem nota, fora; negativa → fora; 0 → ainda recebe, com o menor peso). No plano, o aviso `assets_with_negative_score` e o motivo de classe `negative_scores`, cada um com "Dar nota ao …" quando há um ativo só. | Regra do dono: nota 0 recebe pelo peso e a negativa fica fora. Vermelho seria juízo sobre o ativo; o sinal escrito basta. "0" para quem nunca foi avaliado confundia com a nota 0, que agora recebe. |
| 2026-12-03 | Questionário de ETF na aba Nota: no alto, o tipo e o porquê ("ETF de índice amplo: está na lista de ETFs da B3.") com "Trocar tipo" (uma frase por tipo e a prévia da nota, do peso e da fatia antes de confirmar); a faixa "O que a regra garante · não entra na nota" com a fonte (Res. CVM 175, Anexo V; IRS no ETF dos EUA) e o "% emprestado: dado ainda não disponível"; as perguntas em duas camadas, "O veículo e o custo" e "O que ele carrega", cada uma com "Como ler" (seu número, o que mede, como ler) e "Onde achar". ETF já respondido no de empresas: aviso com "Ver como fica" → prévia → "Confirmar a troca" ou "Manter o de empresas". Carteira: um aviso só para os ETFs que podem trocar. Critérios: o grupo "Fundos de índice (ETF)", todos os painéis abertos. | Pedido do dono: ETF não é empresa. O garantido pela regra fica fora da nota para não inflar o ETF contra as ações da classe; a migração congelada não muda nota de ninguém sem a pessoa confirmar. |
| 2026-12-03 | Faixa "O que a regra garante" do ETF da B3: a linha do emprestado passa a dizer "Emprestado a terceiros: 4,2% da carteira em 10/2026." com a fonte (carteira mensal do fundo na CVM, CDA); sem a carteira, diz que o dado não está no Prumo; fora da B3, "não há dado aberto para este mercado". Fica na faixa, fora da nota, sem cor própria. | Dado da frente de dados (CDA da CVM). O empréstimo é fato da estrutura do fundo, não critério da pessoa: informa sem pontuar. |
| 2026-12-03 | Distância da meta (Carteira): a coluna do nome cresce até caber numa linha e encolhe até a palavra mais longa quando falta espaço ("Renda Fixa Internacional" quebra em duas a 390 px). | Com a coluna rígida no tamanho do nome inteiro, a grade passava 33 px do painel e a Carteira rolava 1 px para o lado a 390 px. |
| 2026-12-04 | Estratégias: o quadro "Lado a lado" é tabela em contêiner largo e cartão por caminho abaixo de 1100 px de contêiner; as células quebram na palavra, sem `nowrap`. | Com `nowrap`, a tabela passava 203 px do painel em 1440. Cartão rotulado em vez de rolagem lateral (rolar de lado esconde coluna). |
| 2026-12-04 | Caminho escolhido em dourado, os outros no cinza de contexto (curva e múltiplos); a meta sempre tracejada em `--chart-reference`. | Um momento por gráfico: a pessoa acha o seu caminho sem legenda; o resto fica para comparar. |
| 2026-12-04 | Mês abaixo da meta listrado, com a lista escrita embaixo. | A cor nunca vai sozinha; o listrado sobrevive em tons de cinza. |
| 2026-12-04 | Legenda embaixo do gráfico "No tempo" no lugar do rótulo na ponta. | Os nomes dos caminhos são longos e o rótulo na ponta cortava em "D…". |
| 2026-12-04 | Segmentado no celular em largura inteira, com a opção quebrando em duas linhas (página de Estratégias e "Como este aporte entra?"). | Os nomes dos objetivos e caminhos não cabem em 390 px numa linha; rolar de lado esconderia opção. |
| 2026-12-04 | Validação antes de qualquer interação em tinta apagada; âmbar só depois de a pessoa mexer. | "Escolha ao menos uma classe" em âmbar na primeira tela parecia erro de quem nem começou. |
| 2026-12-04 | Aportar: "Compre N" passa a "O plano: N ativos"; o painel "O mesmo valor em cada caminho" fica para a fase 2. | O Prumo informa, não manda comprar (teste de palavras). O painel pedia um plano por caminho a cada cálculo, e Estratégias já compara os caminhos. |
| 2026-12-06 | Seus critérios: a régua é uma fila de traços, cheio no Sim, vazado no Não e pontilhado sem dado, sempre no tom de texto atenuado; nunca verde e vermelho. | A régua é dos critérios da pessoa, não um juízo do Prumo: cor de status pareceria nota boa ou ruim. A forma do traço carrega a resposta e sobrevive em tons de cinza. |
| 2026-12-06 | Aviso de quem está fora da carteira numa superfície tingida de informação, com o ícone e as ações dentro, sem borda. | O aviso é fixo e aparece muitas vezes; superfície em vez de borda separa sem somar linha, e o tom de informação (não o de alerta) diz "leia antes" sem assustar. |
| 2026-12-06 | Cesta (visão 7): "Respostas" e "Aderência" numa coluna só, a célula da régua de todas as telas; o intervalo da nota completa em duas linhas ("de −10 a +18" e "possível"). | Com nove colunas a 1440 o intervalo quebrava em três linhas. A mesma célula no Rastreador, na cesta e em Para estudar ensina uma leitura só. |
| 2026-12-06 | A contagem da régua quebra só entre as partes ("5 sim · 1 não ·" / "2 sem dado"), nunca no meio de uma. | No Rastreador a coluna é a 15ª e estreita; "2" numa linha e "fora da régua" na outra lia como dois números. |
| 2026-12-06 | Para estudar em duas colunas onde cabem 30 rem por membro, separados só por espaço. | Onze membros com o aviso inteiro davam uma lista de 4.000 px; a caixa por membro seria caixa dentro de caixa, porque o aviso já é superfície. |
| 2026-12-06 | Tabela da cesta empilhada (até 560 px) em uma coluna, rótulo à esquerda e valor à direita. | Na grade de duas colunas da pilha comum, "Respostas e aderência" quebrava palavra por palavra. |
| 2026-12-06 | Motivo sem dado nos EUA cita a SEC; na B3, a CVM. | O texto do autopreenchimento é o da B3 e dizia "a CVM não traz o número" num papel dos EUA. |
| 2026-12-11 | Rastreador, retorno no período: abaixo de 1920 px a tabela das ações rola de lado com o Ativo preso, e a rolagem se mostra: a borda direita esmaece o que continua, o Ativo preso ganha sombra depois de rolar, uma barra de rolagem fica presa ao pé da janela (acima da barra de navegação no celular) e o cabeçalho acompanha a rolagem da página (animação ligada à rolagem, sem script). As fichas de referência são de alternar, com a marca de escolhida antes do nome além do tom; a linha que foge da janela leva a data escrita sob o número, na tinta de apoio. | Nada escondido (recolher conta como tirar) e nada cortado sem aviso; a cor não diz sozinha o que está escolhido; a data é fato da linha, não um botão a mais. |

### 2026-12-09 — Página do ativo (frente ap-front)

| Decisão | Motivo |
|---|---|
| A régua das referências é uma barra do zero até o preço, com um traço fino por referência e o rótulo direto em cima; não um intervalo entre as duas. | Do zero, a distância vira comprimento proporcional e o olho compara as três coisas; o intervalo sugeriria uma faixa "certa" de preço. |
| Só a barra do preço é dourada (`--series-focus`, o dinheiro de hoje); as referências são traços tracejados na tinta de texto, sem verde nem vermelho; "acima/abaixo" vem com seta e palavra. | A referência é pública e não é juízo do Prumo: cor de bom/ruim viraria recomendação. O dourado marca o que é dinheiro, como no resto do app. |
| O valor de cada referência em `--font-display` no tamanho xl; a conta embaixo em texto atenuado, com os operadores (× = √) em peso maior. | O número que responde vem primeiro; a conta fica à vista sem disputar com ele. |
| Janelas do Bazin rotuladas pelo mês em que terminam ("dez/22") e a unidade na legenda ("R$ por ação"); "sem histórico" é toco tracejado, zero é toco sólido. | Rótulo curto cabe em 390 px sem girar; zero e "sem dado" são coisas diferentes e a forma diz qual. |
| A empresa e as referências lado a lado na primeira dobra em telas largas, empilhadas abaixo de ~60rem. | São as duas perguntas de quem chega ("o que é isso?" e "como está o preço?"); embaixo vêm os detalhes. |
| Copiar o CNPJ confirma no próprio botão (ícone e texto por 1,6 s) e no leitor de tela; sem toast. | A confirmação aparece onde o olho já está. |
| As seções de baixo montam perto da tela, com a altura reservada. | A primeira dobra faz até quatro pedidos e a página não pula quando o dado chega. |
| Nos EUA, "Mudar o teto" leva à folha do ativo, não à folha de método. | O teto dos EUA é valor próprio; a folha de método mistura moedas. |

### 2026-12-09 — frente C

Aportar, Objetivos e calculadoras, pela análise do designer e do design-engineer
(BRIEF-ux-planejar). Medido no demo, tema escuro, 1709×1123, com R$ 1.000,00
calculado no Aportar.

| Decisão | Motivo |
|---|---|
| Aportar: "Para qual objetivo?" vem antes de "Como este aporte entra?". | Primeiro para quê, depois como: o caminho guardado vem do objetivo. |
| Aportar: lugar do Valor e Tempo embaixo do seletor (`PathHeadline`, `features/contribute/headline.ts`). Recebe o `headline` opcional do caminho (de `GET /strategies`) e não mostra nada até ele chegar: dois números lado a lado com rótulo ("Falta investir" e "Chega pelo recebido" ou "Quando chega"), o aporte para o prazo embaixo e, no patrimônio, a frase de por que é igual em todo caminho. Números em `--text`, não dourados. | Valor e Tempo eram a parte que faltava no seletor. Sem o dado, linha vazia ou número inventado enganaria. Na renda, o tempo principal é o do recebido; a previsão vem com o nome. |
| Aportar: "O mesmo valor em cada caminho" vira tabela de largura inteira depois de Avisos e Seus objetivos (`DataTable`, uma linha por caminho; tocar no nome escolhe o caminho; a linha do seletor com fundo dourado suave). | Na terceira coluna, os números quebravam e a comparação de cima para baixo não existia. |
| Aportar: com Avisos e Seus objetivos lado a lado (contêiner da página ≥ 1100 px), a grade é 1fr / 2fr. | As frases de "Seus objetivos" quebravam em duas linhas e decidiam a altura da linha, com um vão embaixo de Avisos. |
| Aportar › Para estudar: o aviso inteiro uma vez no alto; uma linha por membro com o ativo, a régua, a nota completa possível, a parte do aviso que é dele ("Fora da sua carteira. Esta nota é só a parte que o dado público responde: N de M perguntas dos seus critérios.") e "Estudar" / "Adicionar à carteira" neutros. Fica no fim do plano. A fonte dos dados é a mesma. | Onze membros com o aviso inteiro em cada um davam ~1.000 px. Nada sai: cada linha mantém o que é dela. Onze pares dourados apagariam o aporte. Ninguém compra a partir dele. |
| Aportar › "A cesta de hoje": a soma numa frase ("13 membros em 3 classes · Ver a cesta") e uma linha por classe ("Ações Nacionais: 5 membros, 2 na sua carteira"). Conta pela régua inteira ou pela resposta só com os membros. | A frase única com todas as classes quebrava sem ordem. |
| Objetivos: placar "Como está cada objetivo" no alto (`ObjectiveScoreboard`). Uma linha por objetivo em andamento, na ordem das faixas, com Quanto falta, Quando chega, Para o prazo e Andamento. O nome leva até a faixa, que recebe o foco. As conquistas são contadas embaixo. O título do placar é a conclusão da página, e o cabeçalho não a repete. | "Como estou em cada um?" pedia rolar faixa por faixa. As faixas ficam inteiras: o placar só junta o número de cada uma. |
| Objetivos › placar, renda: quanto falta, andamento e quando chega saem do recebido nos 12 meses fechados. A data da previsão leva o nome "previsão pelos ativos". Com a previsão acima da meta e o recebido abaixo, a data é a do recebido; sem ela, "Espera o recebido". | Renda conta pelo recebido: nada diz que a meta chegou antes de ele chegar. |
| Objetivos › placar, índice: a janela principal com a palavra e a cor ("abaixo: −2,16%"), o empate em 12 meses (CDI e IPCA) ou "sem conta para frente", e as janelas acima do alvo. | O mesmo dado da faixa, em uma linha. A cor nunca vai sozinha. |
| Objetivos: a barra do placar é fina e neutra. O aporte para o prazo usa a mesma consulta da faixa (mesma chave, uma ida ao servidor). | O dourado da faixa é o "Faltam". Cinco barras douradas a mais seriam ruído. |
| Objetivos: "Estratégias deste objetivo" vira botão neutro (`btn--ghost`, sem sublinhado). A meta no cabeçalho da faixa sai do dourado. | Dourado só para dinheiro e ação principal. Repetido em cada faixa, disputava com o "Faltam". |
| Objetivos › Ganhar de um índice: a tabela das seis janelas rola por dentro (`overflow-x: auto` no invólucro) quando não cabe. | Montada à mão (a linha sem placar ocupa várias colunas), ela não ganhava o `data-scrolls` do `DataTable`. A 1024 px, a do CDI (dez colunas, ~930 px) passava da faixa e a página rolava 46 px de lado; já acontecia antes desta frente. |
| Calculadoras: no resultado, a faixa de números é linha flexível. O principal ocupa a linha (`flex-basis: 100%`) e os de apoio dividem a seguinte em caixas de pelo menos 12rem. | Na grade `repeat(auto-fit, minmax(150px, 1fr))`, o principal em `1 / -1` impedia as trilhas vazias de sumir. Os de apoio ficavam com 161 px num painel de 908, e "R$ 1.083.066,21" quebrava no meio (Juros compostos). Agora: 441 px (Juros, Reserva, Renda) e 285 px (Número mágico), em uma linha; a 390 px, 324 px. |

Alturas, antes → depois (1709×1123, escuro):

- Aportar com R$ 1.000,00: 2.240 → 1.966 px.
- Com a cesta: 4.331 → 3.544 px.
- Objetivos: 6.347 → 6.913 px (o placar, ~570 px).
- Calculadoras: sem mudança de altura (1.139 px).

Fica para a integração, sem depender desta frente:

- o `headline` de `GET /strategies` ligado ao `StrategyPicker` (`headlineOf` em `headline.ts`);
- `status=members` na régua de "A cesta de hoje" e de Para estudar;
- "Ver a cesta" apontando para a página própria da cesta.

### 2026-12-09 — frente B

Estratégias e a página nova **Planejar › Cesta** (brief de UX do Planejar).

| Decisão | Motivo |
|---|---|
| A régua inteira sai de Estratégias e ganha a página **Cesta**, com nome e descrição na navegação, logo depois de Estratégias. Em Estratégias fica a cesta de hoje e o link "Ver a régua inteira: N ativos em K classes". O endereço antigo (`?secao=estrategias-cesta`) leva à página nova. | 873 linhas dentro do quadro de caminhos davam uma página de 29 mil px no celular. Funcionalidade com nome, nunca escondida. |
| Os links entre as duas páginas levam o objetivo e as classes no endereço (`?objetivo=g-1&cesta=br_stocks:60,br_reits:40`). | Quem vai e volta continua no mesmo objetivo e na mesma cesta, e pode compartilhar o endereço. |
| A régua vem em páginas de 50, sem virtualizar, com "1–50 de 103" e Anterior/Próxima. Ao trocar o filtro, volta à página 1. | Decisão do coordenador. A paginação preserva o leitor de tela, o Ctrl+F e a impressão. |
| **Sem nenhum Não** vem ligado por padrão e só filtra a lista. Membros e ativos da carteira aparecem sempre, com a marca "tem 1 Não". A tela nunca diz "nota negativa". (Decisão do dono 2) | Um Não vale −1 e, sozinho, não deixa a nota negativa. Esconder um membro tiraria a explicação da própria cesta. |
| No objetivo de renda, **Pagam proventos** vem ligado, com a linha "a lista traz só quem pagou nos últimos 12 meses". Desligado, quem não paga leva "não paga" e o motivo, para o leitor de tela. Pays e Young pagam; Stopped, NeverPaid e Unknown não. (Decisão do dono 3) | O objetivo é renda. Quem não paga não serve aos caminhos, mas não pode sumir sem contagem. |
| Nada some sem contagem. A frase de estado diz quantos ficaram fora e por quê ("7 não pagam proventos e 41 com algum Não ficaram fora"), e o link ao lado desfaz o filtro ("Ver todos os 109", "Voltar ao padrão", "Limpar busca", "Tirar o motivo"). Os motivos de fora são chips com a contagem. A busca e o motivo passam por cima dos chips. | Filtro ligado por padrão só é honesto se a conta do que ele tirou fica à vista. |
| As escolhas da régua (classe, respostas, proventos, carteira e ordem) ficam lembradas no navegador, como as visões. A busca não fica. | A pessoa volta e encontra a régua como deixou. Buscar é coisa de uma visita. |
| Linha de 40 px a 1440, com o estado e as marcas em selos curtos ("Na cesta", "Cortou 47%"). A frase inteira vai no balão. O cabeçalho da tabela fica preso ao rolar. A 390 px, cada linha empilha em quatro pares de células. | Com 50 linhas, a frase longa em cada célula dobrava a altura. O selo continua nomeado. |
| **Valor e Tempo** por caminho, antes do quadro, numa tabela própria: "Capital para a meta" e "Chega pelo recebido" na renda, "Falta investir" e "Chega aportando o de hoje" no valor. Na renda, a previsão dos ativos vem menor e com nome. O aporte por mês até o prazo só aparece quando há prazo. (Decisão do dono 1) | O dono quer ver primeiro quanto custa e quando chega. Na renda, o que conta é o recebido, e a previsão é uma estimativa. |
| No patrimônio, onde todos os caminhos pedem o mesmo capital e chegam no mesmo mês, aparece **um par só**, com o motivo escrito: a conta usa a rentabilidade das premissas, não a dos ativos. | Seis linhas iguais pareceriam um defeito. O motivo explica a igualdade. |
| As barras do Tempo usam a cor do caminho: a da carteira no balanceado, a da classe no direcionado e listras nas várias classes. Crescem do zero em até 240 ms, com cascata, e com menos movimento já nascem prontas. A faixa do otimista ao pessimista é um traço sobre a barra. Quando o pessimista não chega em 100 anos, o traço vai até o fim e a frase diz. | A cor nunca vem sozinha: a linha tem o nome e o número escritos. O movimento fica dentro do teto. |
| "Escolher" vira um botão neutro (`btn--ghost`). | O dourado fica só para o dinheiro e para a ação principal. |
| No objetivo de renda, quem não paga sai dos caminhos. O aviso diz "fica fora dos caminhos deste objetivo de renda", e "De onde vem o rendimento" põe esses ativos num grupo com nome, contagem e "ver". O grupo segue o `payer` do servidor. O direcionado à Renda Fixa diz "a classe não paga proventos". | Nada some sem nome. O grupo fecha a conta da tabela. |
| No objetivo de valor numa classe, o título diz que o capital "vai de A a B nos caminhos que somam", nunca "em qualquer caminho". | Cada caminho pede um capital. A frase antiga afirmava um número único que não existia. |

### 2026-12-09 — frente mcp-front

Responder o questionário fora da carteira, o lote do assistente e Ajustes ›
Assistentes de IA (`ativo/designer.md` § 3 e `ativo/design-engineer.md` § 7).

| Decisão | Motivo |
|---|---|
| O Sim escolhido no escuro usa `--text` sobre o botão neutro (era `--gold-ink`, 1,79:1); o par entra no teste de contraste. | O dourado escuro sobre a superfície neutra do botão some no tema escuro. |
| Pergunta é linha, não cartão: o par Sim/Não à esquerda, o rastro em partes que não quebram no meio ("·" em `::after`). | Oito cartões seriam caixa dentro de caixa; o rastro quebrado com "·" no começo da linha lia como item novo. |
| "Gravando…" só depois de 300 ms, na linha; a falha fica na linha com "Tentar de novo"; o Desfazer vira "Desfeito · Refazer" ali. | Gravar costuma levar menos que isso: um anel a cada toque piscaria. O retorno fica onde o olho está. |
| O lote do assistente é um aviso tingido de informação, com um único piscar das linhas por sessão (opacidade, 1,6 s, desligado com menos movimento). | Mostra o que mudou sem cor de alerta; repetido a cada visita, viraria ruído. |
| "Respondida agora" no filtro Faltam: a pergunta respondida fica até trocar o filtro. | Sumir no toque tiraria a linha de baixo do dedo e o Desfazer junto. |
| Copiar confirma no próprio botão e anuncia por região viva (`CopyButton` com `announce`); `CopyButton` e `SheetTabs` saem de `features/` para `components/`. | Toast para um copiar é ruído; as duas peças agora servem a mais de uma tela. |
| `--font-mono` nos tokens para o endereço e os trechos; os trechos quebram (`pre-wrap`) em vez de rolar. | Endereço e configuração se copiam ao pé da letra; rolagem lateral esconde a parte que muda. |
| Assistentes de IA: desligar não pede confirmação e traz o Desfazer na linha; bloquear é texto neutro; recusa tem ícone e palavra, sem vermelho. | Desligar é proteção e volta; vermelho diria erro de quem lê. |
| O filtro "Todas | Faltam" fica no tamanho dele (`justify-self: start`). | Na grade do painel, o `fieldset` esticava até a borda e virava uma barra vazia. |

### 2026-12-10 — frente mcp2-front

O assistente lê a carteira com valores e muda seguidos, carteira e teto, com
Desfazer (`mcp2-design.md` do designer; acabamento do design-engineer).

| Decisão | Motivo |
|---|---|
| O que ligar abre fica escrito ao lado do botão de ligar, com `aria-describedby`, sem diálogo. | O consentimento é lido antes do toque; um diálogo repetiria o texto e ensinaria a clicar sem ler. Desligar volta na hora. |
| "Pode" vira "Pode ler" e "Pode mudar, com Desfazer". | Ler e mudar são decisões diferentes para quem consente. |
| Atividade ganha "Mudanças" entre Respostas e Todos os acessos, com a conta em cada opção. | Uma visão nova sem número ficaria escondida atrás da aba lembrada. |
| A linha da mudança copia o lote de respostas: cabeçalho (quando, origem, ativo, ação) e a frase com o ativo como sujeito. | Uma forma só nas duas visões; o símbolo não se repete. |
| Desfazer a entrada na carteira pede confirmação na linha; os outros desfazem no toque. | É o único que tira um ativo da carteira e não tem Refazer; os outros voltam pela ação comum. |
| O "Remover da carteira" da confirmação é o botão vermelho (`btn--danger`), como o "Remover" da folha do ativo. | A mesma consequência com a mesma cara; o vermelho fica só no gesto que tira da carteira. |
| Recusa em "Todos os acessos" diz "Pediu para…". | "Adicionou FORT3 · Recusado" contradizia a si mesmo. |
| Página do ativo: uma faixa com o que o assistente mudou ali nos últimos 7 dias e ainda vale, logo abaixo do cabeçalho. | Quem chega pelo link do assistente vê a mudança na primeira dobra, ao lado dos botões que ela explica. |
| A faixa entra uma vez (a subida de 6 px do `Reveal`), sem cascata nas linhas; desfeita, a linha só troca a frase. | Duas ou três linhas não pedem cascata; a troca do texto já é o retorno. |
| Teto escolhido pelo assistente leva "Escolhido via MCP" na linha do teto, sem segundo Desfazer. | A origem fica onde o valor está; um Desfazer por mudança por tela. |
| Desfazer bloqueado é estado em texto atenuado, sem cor de erro. | É proteção funcionando (não apagar o que mudou depois), não erro de quem lê. |
| Sem o interruptor voltar a desligado no deploy, sem Refazer de mudança, sem coluna de mudanças por assistente e sem marca "via MCP" no lançamento de abertura (P1 a P4). | Decisões do coordenador para esta entrega. |

### 2026-12-10 — frente ordenar-front

Ordenar toda tabela e lista pela coluna (`ordenar-design.md` do designer;
acabamento do design-engineer). Fase 1: as peças e os pilotos Seguidos,
Carteira (com "No dia"), Rastreador, Caminhos, Risco › Por ativo e Agenda.

| Decisão | Motivo |
|---|---|
| Setas finas `↕ ↑ ↓` desenhadas pelo CSS (`::before` com `data-dir`), fora do texto da célula e do nome acessível. | A seta é desenho; o `aria-sort` e a legenda dizem a ordem. No texto, ela sujava o nome da coluna para leitor de tela e testes. |
| Coluna ativa só sobe um tom de tinta (atenuado → texto), sem fundo, sem dourado. | Dourado é a ação; uma coluna pintada competiria com o botão principal e pareceria destaque de "melhor". |
| Deslize FLIP de 200 ms com `EASE_IN_OUT`, só no gesto e até 50 linhas; nada com movimento reduzido. | Mostra para onde cada linha foi sem atrasar a próxima ação; mais de 50 linhas andando viram ruído. |
| Lista do servidor: um tom abaixo (opacidade .6) enquanto espera; falha em texto atenuado com "Tentar de novo". | A lista não pisca para vazio; falha de rede não é erro de quem lê, então sem vermelho. |
| "Ordenar por" com rótulo na linha, `<select>` e sentido em pílulas da superfície rebaixada; no contêiner estreito, o `<select>` ocupa a linha e o sentido desce. | O mesmo desenho dos filtros de pílula; a opção longa não estoura a largura de 390 px. |
| Carteira em três larguras (≥ 840 coluna própria; 740–840 "No dia" embaixo do valor; estreito embaixo do valor com "hoje"), em vez de "≥ 640 em colunas". | Com "No dia", sete colunas não cabem em 755 px (o painel a 1280 px de janela); embaixo do valor, o dia fica junto do número que ele move. |
| Risco › Por ativo: sai o segmentado "Ordem da tabela"; o subtítulo diz a ordem em frase ("por Peso, maior primeiro"). | As duas ordens viraram campos do "Ordenar por"; o subtítulo continua dizendo como a tabela está. |
| Agenda: o "Ordenar por" fecha a linha dos filtros; por Ativo, Tipo ou Valor os dias viram uma lista com a data (ou o selo "hoje") no começo de cada linha. | Grupo de tempo cede à ordem; a data escrita na linha mantém o que o cabeçalho do dia dizia. |

### 2026-12-11 — Carteira › Aportes (frente aportes-tela)

Página nova pelo `aportes-design.md` do designer, com as decisões da pessoa
(D6: "Lançar compra"). Medido na demonstração, 390 a 2560 px, claro e escuro.

| Decisão | Motivo |
|---|---|
| Um aviso só para o período ou filtro sem aporte, com o Calendário embaixo, em vez de cada painel dizer "Nenhum aporte". | Cinco painéis vazios repetiam a mesma frase; o Calendário é a série inteira e continua dizendo alguma coisa. |
| A contagem da resposta ("25 aportes") é link sublinhado dentro da frase, sem a altura de botão. | O botão de 44 px quebrava a frase; link em texto corrido é isento do alvo e o sublinhado diz que é link. |
| Números em três e três entre 561 e 1019 px de bloco; no celular, o último sozinho ocupa a linha. | Cinco e um, ou meia linha vazia, parecem erro de grade. |
| Comparação com o período anterior em tom neutro, sem casa decimal, e "no mesmo nível" abaixo de meio ponto. | "▼ 0% abaixo" não diz nada; aportar menos não é perda. |
| Histograma com a média e a mediana tracejadas, rótulos em duas alturas e o eixo com rótulos espaçados pela largura. | Os rótulos se cobriam quando a média ficava perto da mediana. |
| Grades dos painéis com `alignStart`; Mês a mês mais alto com o painel ≥ 720 px. | O painel curto esticava ao lado do mais alto e deixava um vão embaixo do gráfico. |
| Para onde foi estreito (contêiner ≤ 640 px): nome e valor na linha de cima, o resto embaixo sem pontos separadores. | A tabela de seis colunas quebrava palavra por palavra a 390 px. |
| Grupo de controles com nome ("Ver como", "Recorte") em `fieldset` sem moldura. | O agrupamento fica no HTML, sem `role` e sem caixa a mais na tela. |
| "Mostrar na lista" do saldo inicial de antes do período diz a data e abre Datas desde ela. | Ligar o chip sem trazer o período mostraria uma lista sem o saldo inicial. |
| O nome da referência no Mês a mês ganha halo da cor do painel (como a meta da Renda). | O rótulo corre sobre as barras e sumia em cima da barra dourada do mês que chegou. |
| A ponte com o Desempenho diz "mais" e "menos" em cada parte e, quando há, o resto que fecha a conta. | Transferência que sai entra com sinal negativo; "mais −R$ 526" não se lê. |

### 2026-12-11 — Carteira › Aportes: complementos (frente aportes-ajustes)

| Decisão | Motivo |
|---|---|
| A frase de Todos os aportes ("25 aportes e 1 retirada") vem da contagem de blocos do servidor e vale com qualquer recorte; antes, fora do padrão ela virava "N dias com lançamento". | A tela só sabia separar aporte de retirada com a lista no padrão; a frase que some conta como funcionalidade tirada. |
| O ativo sem símbolo (CDB, renda fixa por valor) filtra a página pelo id (`asset_id`, `ativo_id` no endereço): clicável em Para onde foi, escolhível no campo Ativo pelo nome e alcançável pelo "Ver nos aportes" da folha. Com símbolo, o filtro continua `symbol` (em "Todas" junta as carteiras). | A linha sem símbolo era a única de Para onde foi que não filtrava, e a folha desses ativos não tinha o caminho para os aportes. |
| O nome do objetivo em "Comparar com" vem pronto do servidor (`references[].label`, o da tela de Objetivos); a tela só junta a meta entre objetivos de mesmo nome. | Uma regra só para o nome: antes a tela montava o nome pela lista de objetivos ou, sem ela, pelo tipo com a meta, e o mesmo objetivo podia sair com dois nomes. |
| Objetivo sem valor por mês (sem conta para o prazo, ou que chega sem aporte novo) aparece em "Comparar com", com o motivo no nome da opção ("sem conta para o prazo", "chega sem aporte novo") e um aviso em texto no lugar da linha. Com o aporte de hoje já bastando (`already_enough` com valor), a linha fica e o aviso diz que o aporte de hoje já basta. Nenhum desses vira "atingido". | O objetivo que sumia da lista contava como funcionalidade tirada, e o motivo de não haver linha é informação. `already_enough` quer dizer que a premissa cobre o que a conta pede, não que a meta chegou: atingido é só pelo recebido, e o valor que a conta pede continua sendo uma linha que dá para desenhar. |

### 2026-12-22 — Selo Prumo (frente selo-tela)

Estrutura e texto do designer. Medido por conta de CSS e por teste; a
conferência na tela fica com quem integra.

| Decisão | Motivo |
|---|---|
| O ícone do nível é um selo de oito gomos: cheio com recorte em "Atende a tudo", contorno nos outros, com um traço por gomo em "Incompleto". | Uma família de forma para o nível e outra (círculo, triângulo, traço) para o critério: em tons de cinza dá para saber de qual se fala. O contorno aberto é o "falta fechar". |
| A cor fica só no ícone, também na seção e na régua; só a faixa em que o ativo está ganha cor. | Três faixas verde, âmbar e vermelha pareceriam um semáforo sobre o ativo; a cor num ponto só diz onde ele está. |
| As barras do lucro perdem o dourado do destaque dentro da seção (`--series-focus` em tinta atenuada). | Dourado é dinheiro e ação principal; ali o lucro é evidência de um critério. |
| Os quatro critérios sem caixa: colunas em subgrid, espaço e um fio no topo; o segmento é um quarto mais largo. | Caixa dentro do painel seria caixa dentro de caixa; as três pílulas cabem lado a lado na coluna do controle. |
| A nota herdada é um contorno tracejado neutro, sem `aria-pressed`. | Diz qual nota vale sem parecer uma escolha feita ali. |
| A linha do resultado tem a altura guardada desde o começo. | Dar sete notas em seguida é o uso principal: se a lista descesse a cada toque, o próximo alvo sairia do lugar. |
| Na faixa de números, o nível em `--text-base` com o ícone de 20 px. | No tamanho do preço, "Atende com ressalva" quebraria em três linhas na caixa de 150 px. |
| A frase do nível usa ponto e vírgula quando um grupo com nomes não é o último ("2 critérios ficam em atenção: tag along e segmento; 2 não atendem: …"). | Só com "e", os nomes de um grupo correm para o outro. |
| O botão dos segmentos se chama "9 segmentos: Dar nota por segmento de Financeiro" para quem ouve. | O nome começa pelo texto à vista: quem comanda por voz diz o que lê. |
| No Comparar, cada bloco do selo se chama "Selo Prumo: Empresas" para quem ouve. | O painel de Indicadores já tem regiões "Empresas" e "Fundos imobiliários": duas com o mesmo nome confundem a lista de regiões. |

Revisão do designer com dado real, no mesmo dia:

| Decisão | Motivo |
|---|---|
| A fonte sai do pé da coluna e fecha o corpo do critério, logo abaixo do limite. | A coluna do segmento é a mais alta: as fontes das outras três ficavam alinhadas entre si e longe do número que explicam. |
| "Falta a sua nota" na linha que falta, em tinta atenuada com o círculo aberto, sem cor. | O título dizia quantas e nenhuma linha dizia qual. É o mesmo sinal do critério sem nota na página do ativo: a mesma coisa, a mesma forma. |
| Depois do Desfazer, a linha diz "Desfeito." e volta a dizer o que dizia em repouso. | Se só dissesse "Desfeito.", o título contaria uma falta que nenhuma linha mostra. |
| O primeiro uso e o meio do caminho começam pela mesma frase, no título dos Ajustes e no aviso da Carteira. | Quem toca em "Dar as notas" reconhece onde chegou. O número pode ser outro: o aviso conta só a carteira; os Ajustes somam os seguidos. |
| "Ver todas as notas" e "Dar as notas" do Rastreador ficam do tamanho da frase em que estão, com 44 px no toque. | Um link maior que a própria frase puxava o olho para a nota de rodapé. |

### 2026-12-22 — Cadastro não lido na Página do ativo (frente cadastro-b3)

Estrutura e texto do designer. Medido por teste e conferido no navegador, nos
dois temas, a 1440 e a 390 px.

| Decisão | Motivo |
|---|---|
| Fato vazio do cadastro diz "Não informado pela B3" só com a B3 lida; sem leitura, "Não lido na B3" (ou "Ainda não lido"). O porquê aparece uma vez, no topo do painel, e a falha não tem "Tentar de novo". | A tela afirmava sobre a empresa o que era um problema da leitura. O servidor só tenta de novo depois de 1 hora: o botão não faria nada, e o aviso diz o ritmo. |
| Na primeira leitura, a página espera 3 minutos e diz "costuma aparecer em até dois minutos", igual para a B3, a SEC e o Yahoo. | São até 60 s para a tarefa pegar o pedido e até 90 s de limite da B3, com folga para a fila: a página vê o fim da leitura sozinha, e o botão não aparece com ela em andamento. "Um minuto" era falso no dia lento da B3. |

### 2026-12-22 — Nota de segmento: Estável e as três perguntas (frente selo-nota-estavel)

Estrutura e texto do designer. Medido por conta de CSS (largura das palavras na
Inter) e por teste; a conferência na tela fica com quem integra. O contrato não
muda: `perennial` continua sendo o código de Estável.

| Decisão | Motivo |
|---|---|
| D1. As perguntas ficam sempre abertas, em texto, nos dois lugares em que se dá a nota. | Reconhecer é mais fácil que lembrar; recolhido, para quem usa, conta como tirado. |
| D2. Um componente só (`GradeGuide`), completo em Ajustes e curto na seção do ativo. | A mesma coisa, com o mesmo texto e o mesmo desenho; o curto não empurra as pílulas para longe no celular. |
| D3. Texto numerado, sem caixa de marcar, sem Sim e Não, sem contador. | Um controle prometeria que o Prumo calcula a nota. |
| D4. Na seção do ativo, o Segmento sai da quarta coluna e vira uma linha própria. Revê a recusa do mesmo dia ("3 + 1": ficava mais alto e o Tag along seguia curto). | Com as perguntas dentro, a quarta coluna passaria de 500 px contra 320 das outras. A linha própria também separa o que é dado público do que é opinião. |
| D5. Cada nota tem um desenho neutro: a linha da receita reta, em onda ou em zigue-zague, sobre um eixo mais apagado que ela. | "Estável" e "Instável" diferem por três letras; a forma distingue sem cor e sem juízo. Sem o eixo, a reta seria o traço de "Não se aplica". |
| D6. A ordem é fixa, com o Intermediário no meio, também nas frases. | As duas palavras parecidas nunca ficam vizinhas, e a posição vira pista. |
| D7. Cada pílula tem descrição acessível: a resposta e o significado. | Falados, "estável" e "instável" soam quase iguais. |
| O zigue-zague sai e chega à meia altura, como a reta e a onda. | Terminando no alto, parecia um gráfico de alta. |
| Na seção do ativo, o título das perguntas tem o peso do nome do critério, não o de um título; em Ajustes, é título de nível 3. | Dentro de um critério, ele não pode falar mais alto que "Segmento" e "Falta a sua nota". |
| Os pontos em que as pílulas mudam de arranjo são em `rem`. | Com o texto do sistema maior, as palavras crescem e a troca precisa vir antes. |

### 2026-12-22 — Tag along declarado (frente selo-tag-along-tela)

Estrutura e texto do designer. Medido por conta de CSS (largura das palavras na
Inter) e por teste; a conferência na tela fica com quem integra.

| Decisão | Motivo |
|---|---|
| D1. A data mora colada no número, em texto comum, também no Comparar. | O número de 2022 sem a data engana; longe dele, ninguém liga uma coisa à outra. É informação, não alerta: sem ícone e sem cor. |
| D2. A palavra é "conferido", não "confirmado". | O informe responde Sim, Parcialmente ou Não, sem percentual: mostra que o número continua coerente, não o prova. |
| D3. As leituras numa lista curta, sempre à vista: duas linhas quando há número, três quando não há ou quando o declarado não é o que valeu. | Evidência ao lado da conclusão. O que o número já disse não se repete. |
| D4. No conflito, o estado continua "Sem dado", e a frase no lugar do número diz o que não combina. | O estado já existe com números à vista, na alavancagem. Um nome só para cada estado. |
| D5. "Não está na lista da B3" vem com "não prova nada". | Sem a ressalva, a ausência seria lida como reprovação. |
| D6. O ano do formulário é texto fixo. | A versão que valeu pode ter sido entregue depois; o ano a dizer é o do formulário. |
| D7. Nenhuma linha da lista leva ícone. | O ícone de estado é um só, no alto da coluna. Três a mais pareceriam três critérios. |
| "Formulário de Referência" leva a marca do glossário na linha da fonte quando não está na lista. | Com número, a fonte é o único lugar em que o nome aparece, e é o caso mais comum. |
| O motivo do conflito ocupa duas linhas na coluna de 1.440 px e até quatro na de 820 px. | Quatro é o que o motivo de antes e o da holding já ocupavam ali: a linha do número não cresce. |

### 2026-12-23 — Nota de estabilidade calculada (frente selo-nota-tela)

Estrutura e texto do designer; D1 a D10 são dele. Medido por conta de CSS e por
teste; a conferência na tela fica com quem integra. O código `segment` da API não
muda.

| Decisão | Motivo |
|---|---|
| D1. O critério passa de "Segmento" a "Estabilidade", e "nota de segmento" a "nota de estabilidade". | Com o histórico, a empresa pode ser Estável num segmento Intermediário: a mesma palavra teria dois valores na mesma tela. |
| D2. Na página do ativo, a ordem é resposta, porquê, controle. | Quem abre quer a nota; quem duvida lê o porquê; só quem discorda mexe. As três partes ficam abertas. |
| D3. O porquê é uma conta de três linhas, com o resultado à direita. | É a ordem da regra, e lendo só a direita ela fecha. |
| D4. Tracejado é a nota que não é escolha da pessoa; cheio, a da pessoa. | É a gramática que as pílulas e as respostas automáticas já tinham. A origem vem sempre escrita. |
| D5. Na ação, "Dar a nota para" abre em "Só" ela. | A nota de setor apaga em silêncio o degrau das outras empresas: o padrão é o de menor efeito. |
| D6. O porquê e o controle dizem o que a calculada diria, também quando vale a da pessoa. | Discordar bem exige ver do que se discorda, e voltar precisa de destino à vista. |
| D7. Em Ajustes, uma página com três visões da mesma nota: por ativo, por setor e a comparação dos segmentos. | Cada uma responde a uma pergunta: como estão os meus, quero mudar um setor, quem dá mais prejuízo. |
| D8. As três perguntas viram "Para pensar na sua nota". Revê o "sempre abertas" de 2026-12-22 nas tabelas de ações. | Elas ajudam a discordar; já não explicam de onde vem a nota. |
| D9. As notas continuam sem cor; a cor fica no ícone do estado e no dourado dos segmentos com ativo da pessoa. | Nota é classificação, não alarme. |
| D10. Nenhuma tela diz que nível sairia com cada nota. | Empurraria a escolha pelo resultado. |
| O lugar embaixo das pílulas é um só, da altura do botão de voltar: ali fica a frase da tracejada ou o "Voltar à calculada". | Dar e tirar a nota é o gesto da seção; o que vem embaixo não pode pular. |
| "Prejuízo da operação" e "Serviço essencial" levam a marca do glossário, em vez de um ⓘ ao lado. | É como o resto do app explica uma palavra no meio da frase; mais dois círculos por conta seriam ruído. |
| Até quatro anos de prejuízo, a frase diz quais ("2 de 16 anos: 2015 e 2020") e a parte dos anos vai na frase seguinte. | Quatro anos cabem na leitura; com mais, a lista esconderia o percentual, que é o que decide. |
| Na barra do topo, "2 sem nota", não "2 faltam". | Ao lado de "9 calculadas" e "3 suas", o rótulo descreve notas; o verbo mudava de assunto. |
| Na comparação, cada célula desenha o seu pedaço das duas linhas da bolsa, de fio a fio, só com CSS e no mesmo eixo; a barra entra por escala e nada mais se move. | Linha a linha, viram uma reta só pela tabela inteira, sem medir nada por código: mais de 60 segmentos rolam e se reordenam sem custo. |
| Em largura média, três colunas da comparação vão para a linha aberta; a que ordena fica. | Sem isso a barra, que é a comparação, teria a menor coluna da tabela. |
| Nas tabelas, a nota vai em cima e a origem embaixo, menor e mais apagada (`CellPair`); o histórico também ("2 de 16 anos" e "não muda"). O leitor de tela ouve a frase inteira. | A quebra é sempre no mesmo lugar, no ritmo do código e do nome do ativo, e não onde a largura da coluna mandar. |
| No gráfico por ano, o número fica em cima da barra dele quando ela é a mais alta por perto. Nos outros casos (negativa ou com vizinha mais alta), vai para uma faixa entre as barras e os anos, colado no ano dele, que ganha a mesma tinta e nunca some na coluna estreita. | O número é mais largo que a barra: em cima da vizinha ele a cobria e, no alto do desenho, parecia o valor dela. Um número errado para a barra certa é pior que um número sobreposto. |
| Nome comprido de ativo quebra em vez de cortar. | Numa tabela, o texto cortado ainda pede a largura inteira e empurra as outras colunas. |

### 2026-12-23 — Movimentos: euforia e pânico (frente movimento-tela)

Estrutura e texto do designer. Conferido por teste e por conta; a conferência na
tela fica com quem integra.

| Decisão | Motivo |
|---|---|
| As leituras não têm cor; o desenho é mais cheio quanto mais negócios houve. | Cor de alarme transformaria a descrição em veredito. A forma já diz de quantos negócios saiu o preço. |
| Nos desenhos, uma cor só: a da mensagem no que decide a leitura, cinza no resto. | Verde e vermelho em histograma, barras e linha seriam três códigos na mesma tela. O lado já está na posição. |
| Os rótulos da régua são medidos e colocados antes de pintar, com segunda faixa e fio quando não cabem. | Número longe da marca dele, ou em cima da vizinha, é número errado. |
| A linha dos 60 pregões e a medida de baixo são dois desenhos com o mesmo eixo de datas. | Com eixo duplo, o cruzamento das linhas depende da escala, não do dado. |
| Os desenhos são figura com legenda para o leitor de tela, que começa pela conclusão. | Os números estão no porquê ou na tabela; o desenho não precisa ser lido coluna a coluna. |
| "Como a leitura é feita" é lista de definição, não tabela. | Cada linha é um nome e a regra dele. Não há o que comparar nem ordenar. |
| Com filtro ligado, "Fora desta lista" dá lugar a "Os filtros deixaram X de Y". | A conta por leitura só fecha sem filtro. |
| Tocar num setor abre a lista em "Todos" e, se preciso, troca o grupo. | A pessoa quer ver o setor, não só os fora do comum dele; e tipo de FII não existe em "Ações". |
| O setor vai repetido no endereço. | "Petróleo, Gás e Biocombustíveis" quebraria uma lista separada por vírgula. |
| A tabela não desliza ao ordenar acima de 50 linhas, e a busca não espera a tabela. | São até 617 linhas: o movimento custaria o quadro em que a pessoa clicou. |
| Um pregão que saiu dos 60 mostra o erro com "Ver o último pregão". | Link guardado envelhece; "Tentar de novo" sozinho falharia sempre. |
| O dia extremo é cortado e leva o número; a escala é a dos dias comuns. | Um dia de 325 papéis deixava os outros 59 num risco, e o desenho existe para comparar os dias. |
| O passo do histograma alarga quando mais de 10% de um grupo cairia na ponta. | Com 279 ações numa barra só, o desenho não dizia o tamanho da queda. |
| "Por setor" abre pelo tamanho do movimento. | O setor do título era a última linha: título e tabela contavam histórias diferentes. |
| O ⓘ entra no fluxo do texto do título, em todo `Panel` e `PageHeader`. | Numa caixa ao lado, ele ficava longe do fim do texto quando o título quebrava. |
| No celular, a medida que ordena vai alinhada à direita, sem o ponto de separação. | Separador que cai no começo da linha parece sujeira. |
| O recuo do ⓘ e a caixa dele saem do mesmo token (`--info-tip`). | Com o recuo 2 px maior que o ⓘ, o bloco do título ficava estreito demais e a última palavra caía, em todo o app. |
| A lista aparece de 30 em 30, com a conta no botão, e a ordem vale para ela inteira. | Com 45 papéis a página tinha 9.400 px no celular; num dia extremo são 325, e 617 em "Todos". |
| No celular, o setor não diz "0 altas e 0 quedas". | Três linhas de texto miúdo para dizer que não houve nada escondiam os setores em que houve. |

### 2026-12-28 — Da Carteira para a página do ativo (frente carteira-pagina-do-ativo)

Estrutura e texto do designer. Medido no navegador a 1440, 1280, 390 e 320 px.

| Decisão | Motivo |
|---|---|
| A linha continua abrindo a folha; uma seta ao lado, irmã do botão, abre a página. | Quem mexe na posição não ganha um passo a mais. Um link dentro do botão não teria nome nem foco próprios. |
| A seta tem coluna com nome, "Página", à vista também no celular. | Ícone sem nome é função escondida. |
| Sem página, a célula fica vazia, e a folha diz o porquê. | Seta apagada sem explicação lê como defeito. |
| "Página" só aparece na classe em que algum ativo tem página. | Uma coluna com nome e nada embaixo, em Criptomoedas ou Renda Fixa, prometeria o que não há. |
| O link encosta na nota, sem vão, e o recuo direito da linha cai para 4 px. | O alvo já tem 13 px de folga em volta da seta; somar os dois recuos custaria a coluna de outro dado. |
| Os cortes da linha passam de 740 e 840 para 742 e 850 px, e "Fatia da classe · ideal" pode ter 150 px. | Com mais 44 px, a linha ainda fica em colunas a 1280 e com "No dia" na coluna dela a 1440. Revê a decisão de 2026-12-11. |
| Na coluna estreita, "ideal 20,6%" desce inteiro, e o selo comprido quebra em duas linhas. | O número sozinho na linha de baixo perdia o nome, e o selo invadia a nota. |
| No celular, a nota vai para o alto da coluna da direita e a seta fica embaixo dela. | Lado a lado, tirariam 44 px do nome e do valor. |
| Nas listas curtas, o alvo é a linha inteira e o anel de foco contorna a linha. | O nome sozinho é baixo demais para o dedo; a linha dá os 44 px sem crescer no ponteiro. |
| Em Aportes, o nome leva à folha, não à página. | O lançamento se edita na folha. |
| Todo rótulo do cabeçalho estreito fica na mesma linha de base. | Os que ordenam têm 44 px no toque, e "Selo" e "Página" ficavam mais altos que os vizinhos. |

### 2026-12-28 — Início, notícias com capa e a barra do celular (frente inicio)

Estrutura e texto do designer. Medido no navegador a 1440, 1024, 390 e 320 px, nos
dois temas.

| Decisão | Motivo |
|---|---|
| A abertura passa de Aportar para Início. | O app é aberto muito mais vezes do que se aporta. Aportar segue a um toque. |
| Desempenho sai da barra do celular. | Consulta de período. O número dele está no Início e leva até lá. |
| Altas e baixas em três blocos abertos, cada um com o momento escrito. | Ao vivo e pregão fechado não se comparam sem a data. |
| O dia mostrado vem das cotações; do relógio, só se é hoje, se está aberto e se é feriado. | Entre as 10h e o primeiro preço, a tela dizia "hoje" sobre a variação de sexta. |
| Papel sem negócio no dia sai das listas, conta como parado na soma e aparece pelo nome. | A variação dele é a de outro dia; somá-la afirma um ganho que hoje não houve, e escondê-lo faria parecer que não existe. |
| O título do Tesouro continua na soma com o preço do dia anterior, e a tela diz de que dia ele é. | O preço sai sempre um dia depois: tirá-lo faria o rendimento nunca aparecer. |
| Sem papel da B3, vale a cotação mais nova, e a tela diz "cotação", não "pregão". | É a única data verdadeira ali; inventar um pregão para a cripto seria falso. |
| "Altas e baixas de hoje", da Carteira, vira "Altas e baixas" com a data na segunda linha. | O título prometia hoje também no sábado. No estreito, "hoje" ao lado da variação vira "no dia". |
| A bolsa só lista papéis com volume normal de R$ 1 milhão ou mais por dia. | Sem corte, papel de poucos negócios domina e engana. |
| Metas e Objetivos em painéis separados, com unidade e desenho diferentes. | Os dois são "%", e lidos juntos parecem a mesma coisa. |
| Três listas de notícias abertas, sem seletor nem carrossel. | Recolher é tirar. |
| Matéria sem capa ganha uma capa do Prumo, com quem é citado. | Até 40% vêm sem foto; precisa ser um desenho, não uma falta. |
| O destaque é a mais nova com capa das últimas 24 horas; sem nenhuma, a mais nova. | A pessoa pediu notícia com capa e título. Em "Minhas posições" a mais nova quase sempre chega só pela busca, sem foto: o cartão grande ficava com o logo, e a foto, pequena embaixo. |
| A capa do Prumo fica sempre por baixo, e a foto esmaece por cima. | Enquanto a foto não chega, ou se ela falhar, o cartão já está pronto. |
| A página de Notícias pergunta "O que saiu nas notícias?". | "Notícias" sozinho não diz o que a tela responde. |
| O preço que pisca (`PriceFlash`) não entra nas altas e baixas. | A linha já desliza e a variação já muda: um terceiro sinal por linha, a cada poucos segundos, em até vinte e duas linhas, vira ruído. |
| A ordem das altas e baixas espera enquanto o ponteiro ou o foco está na lista. | Um link que foge na hora do toque abre o ativo errado. |
| Onde não cabem lado a lado, a variação desce para baixo do código, e a linha passa a 50 px. | Com 44 px, o número ficava mais perto do código seguinte do que do dele. |
| No celular o dia e o lucro ficam lado a lado, e o mês embaixo. | O mês tem a comparação com o CDI e precisa da largura; a frase, o patrimônio e o dia cabem na primeira dobra. |
| Uma largura de conteúdo só em todo o app, de até 1680 px. | A regra por tela (`:has(.page)`) valia um quadro depois do primeiro desenho, e toda tela abria estreita e pulava (CLS de 0,25 a 1440). |
| O trilho ganha uma densidade no meio (44 px) e duas no trilho largo. | Doze áreas não cabiam em 900 px de janela, e a lista rolaria escondendo as últimas. |
| Os números do dia e do mês que falham ficam no lugar, com "—" e o motivo. | Sumir movia os vizinhos e não dizia que faltava alguma coisa. |
| Embaixo de uma data, só o que é daquela data; o resto aparece embaixo, com o dia dele. | No sábado, a baixa da cripto saía como se fosse do pregão de sexta. |
| A soma do dia segue com todos, e a frase e o cartão dizem quando há preço de depois. | Tirar da soma esconderia uma parte da carteira; calar afirmava o que não houve. |
| O título do Tesouro fica na linha de baixo e não na frase. | O preço chega um dia depois, sempre: o aviso diário deixaria de ser lido. |
| Os Seguidos dizem o dia, contam só quem tem preço dele e nomeiam os outros. | "No último pregão" contava quem não negociava havia dias. |
| "Ao vivo" só com o pregão aberto e o preço de hoje. | A cotação de dias atrás também saía como "ao vivo". |
| Com o painel abaixo de 336 px, o nome tem uma linha só dele e o valor desce. | Título longo e etiqueta passavam por cima do valor. O corte era 320 px; a medida a 360 px de janela o subiu. |
| Na linha empilhada, quantidade, preço e PM quebram em vez de cortar. | Reticências escondiam o PM, que o cabeçalho promete. |
| Sem a variação de ninguém, uma frase no lugar das duas colunas; quem não tem fechamento anterior aparece pelo nome. | "Nenhum ativo em alta." afirmava o que não se sabia. |
| Cada parte do Início tem a própria barreira de erro. | Uma data num formato inesperado tirava a página inteira. |
| Cada tela tem uma barreira de erro no `Shell`, e a navegação fica fora dela. | O mesmo dado estranho em qualquer outra tela deixava o app em branco, sem caminho de saída. |
| "Mercado em geral" leva duas compactas a mais quando as três listas estão lado a lado. | Sem a linha dos papéis, sobravam uns 200 px vazios antes do "Ver todas". |
| O Voltar devolve o ponto da página; a tela nova abre do topo. | A Carteira voltava ao topo, e quem lia a lista perdia o lugar a cada ativo aberto. |
| No resumo da Carteira, um número por linha até 375 px de janela, dois a dois até o iPad em pé e quatro no deitado; no celular, o Início usa o mesmo tamanho de número. | A 320 px, "+R$ 976,86" quebrava antes do último dígito; com seis dígitos, o dia também quebrava a 390, a 744 e a 1440 px. |
| Na tabela empilhada, duas colunas iguais e o nome da coluna acima do valor, à esquerda; a ação fecha o bloco numa linha só dela. | A segunda coluna, no tamanho do conteúdo, tomava a linha toda: em Seguidos, "Preço" ficava embaixo de "No dia" e "Questionário" embaixo de "Nota". Vale para toda tabela do app. |
| No celular, a régua da Cesta fica em cima de "0 não" e, até 375 px, a linha tem duas colunas; a barra da parte do risco cede ao número; em "Fora do comum", a 320 px, a leitura desce de linha. | Três sobreposições do mesmo tipo, achadas ao medir toda tabela empilhada de 320 a 412 px. |
| O fechamento escrito no cartão é o dos papéis da B3. | Na segunda depois do Natal, a cripto fazia o cartão citar um domingo. |

### 2026-12-28 — O quadro da meta em Faixas e Anéis (frente meta-da-carteira)

Estrutura e texto do designer, com três direções montadas e fotografadas; a pessoa
ficou com duas. Medido no navegador a 1440, 1280, 390 e 320 px, nos dois temas.

| Decisão | Motivo |
|---|---|
| As barras de distância e a rosca saem deste quadro; entram Faixas e Anéis. | As barras tomavam 514 px a 1440 para dizer seis números, e a rosca não mostrava a meta. O Aportar continua com as dele. |
| O quadro tem a altura do que mostra, e as classes sobem para baixo dele. | Esticado até o resumo, ele empurrava os ativos para fora da primeira tela. A primeira classe foi de 783 para 497 px. |
| Hoje é cheio e a meta é contorno, na cor da classe; sem setas, verde ou vermelho. | Estar acima da meta não é ganho nem erro. As duas divisões se leem com a mesma chave. |
| Nas Faixas, as classes vão da mais acima para a mais abaixo da meta. | As duas classes do título ficam nas pontas, e a faixa se lê do que sobra para o que falta. |
| As fitas chegam à meta com metade da cor. | Escurecendo até quase sumir, o olho perdia a ligação com a faixa de baixo. |
| A célula de cada classe é igual nas duas visões, com 48 px no mínimo. | É ela que diz o número inteiro e que se toca; trocar de visão não pode trocar o texto. |
| Com até seis classes, as duas visões têm a mesma altura no computador. | Trocar de uma para a outra não move os ativos embaixo. |
| No celular, os Anéis ficam à esquerda, com as três classes mais longe ao lado. | Com o anel em cima e as seis embaixo, o quadro passava de 420 px. |
| No centro dos Anéis, a distância da carteira inteira; com tudo na meta, "na meta". | Oito décimos espalhados por seis classes contradiriam o título. |
| No meio da largura, "p.p." sai da célula e, no celular estreito, a meta desce de linha. | Com distâncias de dois dígitos em todas as classes, seis células não cabiam numa linha. A unidade está no título e no subtítulo. |
| O seletor tem 38 px no toque, com alvo de 44. | Com 52 px, ele sozinho tomava um sexto da altura do quadro. |
| Ao chegar na classe tocada, um véu da cor dela passa pelo cabeçalho, uma vez. | As últimas classes param no meio da tela, e sem ele não se sabe qual foi a tocada. |
