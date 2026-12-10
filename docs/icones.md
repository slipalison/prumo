# Logos dos ativos

Cada ação e cada FII da B3, e cada ação e REIT dos EUA, mostra o logo da
empresa ou do fundo, como nos apps de carteira. O que não tem logo (Tesouro,
cripto, renda fixa por valor) usa um ícone próprio ou as iniciais do ticker na
cor da classe ([design.md](design.md#ícone-do-ativo)). Contrato das rotas em
[api.md](api.md#logos-dos-ativos).

## Como ligar

1. Crie uma conta gratuita em <https://brapi.dev> e copie a chave no painel
   (`/dashboard`).
2. Guarde a chave como segredo do servidor, na variável **`BRAPI_TOKEN`** (no
   cluster, o Secret do app; **nunca** no front, no repositório ou numa URL).
3. Libere a saída HTTPS para **`brapi.dev`** (a API) e **`icons.brapi.dev`** (os
   arquivos dos logos) no `egress` do deploy.
4. Para os logos dos EUA, libere **`images.financialmodelingprep.com`**. Não há
   chave: a busca liga junto com as cotações (`QUOTES_ENABLED`, ligado por
   padrão).

Sem `BRAPI_TOKEN` os logos da B3 ficam **desligados**: o servidor não fala com a
brapi, todo ativo novo da B3 usa o ícone de iniciais e nada dá erro. O que já
estiver guardado no banco continua sendo servido. Com `QUOTES_ENABLED=false`, o
mesmo vale para os dos EUA.

## Quais símbolos

A tarefa de hora em hora busca, nesta ordem, até **40 símbolos por fonte** por
rodada:

1. os papéis das carteiras de todo mundo (`assets`);
2. os seguidos (`market_follows`) e a lista de estudo dos EUA;
3. o **universo do mercado**: as ações, units e FIIs do rastreador
   (`market_screen`, umas 650 linhas), dos mais negociados aos menos.

O primeiro enchimento do universo leva umas 16 horas e gasta umas 650 das 15
mil chamadas do mês da brapi; depois, cada símbolo só volta à fonte depois de 30
dias, o que dá umas 22 chamadas por dia. Um ativo novo continua disparando a
busca do próprio símbolo na hora (B3 na brapi, EUA na FMP). As duas fontes têm
fila e pausa próprias: o limite de uma não para a outra.

## De onde vem o logo

A [brapi](https://brapi.dev) (API de dados do mercado brasileiro). Medido em
26/11/2026:

1. `GET https://brapi.dev/api/v2/stocks/quote?symbols=ITSA4`, com
   `Authorization: Bearer <token>`, devolve `results[].data.logourl`
   (`https://icons.brapi.dev/icons/ITSA4.svg`). O token vai **só no cabeçalho**,
   nunca na URL (a brapi desaconselha `?token=` porque a URL cai em log). A rota
   antiga `/api/quote/{ticker}` devolve o mesmo campo, mas a brapi manda usar a
   v2 em integração nova (e sinaliza a v1 com `Link: rel="deprecation"`).
2. `GET <logourl>`, **sem token**: `icons.brapi.dev` é um host estático que
   serve `image/svg+xml` (24 logos de ações e FIIs medidos: de 263 B a 2,4 kB,
   56×56, só `<path>`, `<linearGradient>` e `<stop>`).
3. Sem token a API responde `401` com
   `{"error":true,"message":"Token de autenticação não fornecido","code":"MISSING_TOKEN"}`.
   Só PETR4, MGLU3, VALE3 e ITUB4 respondem sem token (sandbox, 20 pedidos por
   minuto por IP); o Prumo não usa isso.

Só o que está na B3 (`listed_on_b3`: ações, FIIs, ETFs, BDRs) vai à brapi.
Ações e REITs dos EUA vão à Financial Modeling Prep (abaixo). Cripto de verdade,
títulos do Tesouro e renda fixa por valor **não** buscam logo.

## Logo dos EUA: Financial Modeling Prep

`GET https://images.financialmodelingprep.com/symbol/<TICKER>.png`, sem chave,
sem conta, sem cabeçalho especial. Medido em 09/12/2026 com oito papéis
conhecidos: `image/png` RGBA de 8 bits, 100×100 ou 250×250, de 0,9 a 31 kB, só
os blocos `IHDR`, `IDAT`, `IEND` e `bKGD`/`sRGB`; ticker que ela não conhece
responde `404`. O ticker vai como o Prumo o guarda (`BRK-B`; `BRK.B` também
responde).

**Por que ela, e não outra** (pesquisa de 09/12/2026):

- **Financial Modeling Prep** (escolhida): não pede conta nem chave (nada de
  segredo novo), responde pelo ticker e devolve 404 quando não tem. Os termos
  permitem o uso **pessoal** ("personal capacity") e proíbem redistribuir o
  dado a terceiros; pedem apagar o cache se o acesso acabar. Não achei exigência
  de atribuição. O Prumo é uso pessoal de uma pessoa só, mostra o logo só a ela,
  e o cache é a tabela `asset_icons` (apagável por `delete from asset_icons
  where source = 'fmp'`).
- **logo.dev**: permite guardar o logo no próprio servidor em todos os planos,
  mas exige conta e uma chave secreta (`sk_…`) no servidor
  (`api.logo.dev/v2/brands/logo?ticker=`), com créditos mensais. **É o caminho
  se o Prumo abrir para outras pessoas**: aí o uso deixa de ser pessoal.
- **Parqet/Elbstream**: guardar no próprio servidor pede licença paga; o uso
  gratuito exige atribuição visível. Descartada.

**Segurança**: o PNG é de terceiro e sai do domínio do Prumo, então nunca é
repassado como chegou. O servidor confere o tipo (`image/png`) e o tamanho (até
128 KiB, lido aos poucos) na resposta, e depois **decodifica com limite de
memória (16 MiB) e escreve de novo** (`domain/icon_png.rs`): só os pixels, em
RGBA de 8 bits, sem nenhum bloco do arquivo de fora (texto, perfil de cor, dado
privado, quadros de animação). Recusa o arquivo inteiro (vira "sem logo") o que
não começa pela assinatura do PNG, não decodifica, tem um lado maior que 1024
pixels (conferido antes de alocar os pixels) ou passa de 128 KiB depois de
reescrito. O cliente HTTP não segue redirecionamento, o ticker só vai no caminho
se estiver no formato do cache (`^[A-Z0-9][A-Z0-9.-]{0,15}$`), e a resposta tem
os mesmos cabeçalhos do SVG. Os testes usam PNG feito no próprio teste
(fictício), nunca um logo real.

## Encaixe no círculo (`fit` e `plate`)

O índice `GET /api/v1/icons` diz como a tela encaixa cada logo, decidido **ao
guardar** (gravado em `asset_icons.fit` e `plate`, nunca recalculado a cada
pedido; `domain/icon_fit.rs`):

- **`bleed`**: o logo tem fundo próprio e cobre o círculo inteiro.
  - SVG: o **primeiro elemento que pinta** (fora de `defs`, `clipPath`,
    gradientes; com tinta, sem opacidade zero) cobre a `viewBox`: retângulo do
    tamanho dela (canto arredondado conta, porque a moldura redonda não mostra
    os cantos), caminho ou polígono que é esse retângulo (só retas), ou círculo
    e elipse centrados que cobrem o círculo inscrito. Com `transform` nele ou
    num grupo acima, não se arrisca: `inset`. Todo SVG da brapi começa por
    `<path d="M0 0h56v56H0z">`.
  - PNG: os **quatro cantos opacos** (alfa ≥ 250).
- **`inset`**: o logo é transparente e pousa numa placa, com margem. `plate` é
  a placa: **`light`** para marca escura, **`dark`** para marca clara, pela
  **luminância relativa média** da marca — dos pixels com alfa ≥ 128 no PNG, das
  cores de preenchimento reconhecidas no SVG (`#rgb`, `#rrggbb`, `rgb()` e
  alguns nomes; sem `fill`, preto; gradiente fica de fora). O corte é **0,186**:
  a luminância em que a placa clara do tema escuro (`#e4e8f1`) e a placa escura
  (`#1a2034`) dão o mesmo contraste com a marca. Sem marca medida, `light`.

A migração 0066 só acrescenta as colunas (e `framed_etag`, a versão dos bytes
para a qual o encaixe foi decidido). O logo guardado antes, ou regravado por
uma réplica antiga durante o deploy, ganha o encaixe na volta seguinte da
tarefa (até 200 por volta, só leitura e conta); até lá o índice manda o padrão
do tipo: SVG `bleed`, PNG `inset` com placa clara.

### Limites do plano gratuito e como o Prumo os respeita

Segundo a página de preços (26/11/2026): **15 mil pedidos por mês, 1 ticker por
pedido e 1 pedido por vez** (pedidos em paralelo podem receber 429 mesmo com
cota). Por isso:

- cada símbolo é buscado **uma vez** e guardado (`asset_icons`); só é conferido
  de novo depois de **30 dias** (logo achado ou "a brapi não tem") ou **6 horas**
  depois de uma falha. Uma carteira de 50 ativos gasta 50 pedidos, uma vez;
- as buscas de uma réplica passam por uma fila de uma (um pedido por vez);
- duas réplicas não buscam o mesmo símbolo: a reserva é feita no banco, numa
  transação curta sob um advisory lock, e **nenhuma conexão fica presa durante a
  ida à rede** (o pool tem 4). Reserva de réplica que caiu vence em 15 minutos;
- `429`, token recusado (`401`) ou plano sem o recurso (`403`) **param** a tarefa
  (pelo `Retry-After` da brapi, ou 6 horas); três falhas de rede seguidas
  encerram a rodada. Falha de revalidação **não apaga** o logo que já existia;
- a tarefa roda no arranque e de hora em hora; um ativo novo (cadastro, mudança
  de mercado ou importação da B3) dispara a busca do próprio símbolo.

## Segurança: o SVG é de terceiro e sai do nosso domínio

Um SVG pode carregar `<script>`, `onload=`, `<foreignObject>` com HTML e
referências a recursos de fora. Servido pelo domínio do Prumo, seria código de
terceiro na nossa origem. **Escolha: sanear no servidor e servir com cabeçalhos
que desligam tudo (opção "b"), em vez de rasterizar para PNG (opção "a").**

1. **Saneamento por lista de permitidos** (`domain/icon.rs`). O SVG é lido e
   **escrito de novo**: só passam formas e gradientes (`svg g defs path rect
   circle ellipse line polyline polygon linearGradient radialGradient stop
   clipPath`) e atributos de desenho (`d`, `fill`, `stroke`, `transform`,
   `viewBox`…). O namespace é escrito pelo Prumo. Recusam o logo inteiro (que
   vira "sem logo"): elemento fora da lista (`script`, `foreignObject`, `image`,
   `use`, `a`, `style`, `animate`, `set`, `text`…), atributo `on*`, valor com
   `javascript:`, `data:`, `http(s):`, `//`, `expression(`, `@import`, `url(` que
   não aponte para `#id` do próprio arquivo, `href` que não seja `#`, caracteres
   fora do alfabeto de `d` e `transform`, `DOCTYPE` (XXE e bomba de entidades),
   texto solto, CDATA, namespace trocado, mais de 128 KiB, 32 níveis ou 2 mil
   elementos. Atributo inofensivo desconhecido (`class`, `inkscape:*`) é
   descartado em silêncio; `<title>`, `<desc>` e `<metadata>` saem com o que há
   dentro. Só o resultado vai para o banco.
2. **Resposta endurecida** (`http/icons.rs`): `Content-Security-Policy:
   default-src 'none'; style-src 'unsafe-inline'; sandbox`, `X-Content-Type-Options:
   nosniff`, `Content-Disposition: inline`, `Cross-Origin-Resource-Policy:
   same-origin`, `Cache-Control: private`. A tela só usa o logo em `<img>`, onde
   o navegador não executa script de SVG de qualquer forma. A CSP da página
   (`img-src 'self' data:`) não muda.
3. **A URL vem de fora, então é conferida**: o `logourl` só vale se começar por
   `https://icons.brapi.dev/`, terminar em `.svg` e não tiver `..`, `?` ou `#`;
   o cliente HTTP do download **não segue redirecionamento**; o tipo precisa ser
   `image/svg+xml` e o corpo tem teto de 128 KiB (lido aos poucos, sem baixar o
   que passa disso). O token **nunca** vai para `icons.brapi.dev`.
4. O token nunca aparece em log, erro, resposta ou `Debug` (`Secret`, igual ao
   token do Telegram); os erros do cliente não citam URL nem corpo da resposta.

Os testes cobrem: um SVG malicioso fictício (`tests/fixtures/logo_malicioso.svg`,
com `onload`, `<script>` e `<foreignObject>`) que nunca chega ao banco nem à
resposta; dezenas de variações de ataque recusadas (as principais, cada uma pelo motivo certo); proptest
(a saída aceita nunca tem `<script`, `javascript:`, `DOCTYPE` ou `foreignObject`,
é estável ao sanear de novo, e bytes quaisquer nunca causam pânico); a rota
(autenticação, cabeçalhos, `ETag`/304, 404). Os 24 logos reais medidos passam
**sem mudar um byte**.

### Por que não rasterizar (opção "a")

Rasterizar (por exemplo com `resvg`) serviria PNG e dispensaria o saneamento,
mas o servidor passaria a **interpretar** o SVG inteiro de um terceiro (parser
completo, fontes, filtros, referências), com uma árvore grande de dependências
para desenhar umas 20 formas, e o PNG fixo borra em telas de alta densidade.
A lista de permitidos recusa por construção o que a rasterização teria de
tratar, não adiciona dependência (o `quick-xml` já estava) e entrega um SVG
pequeno e nítido. Não medi o peso do `resvg` nem rodei `cargo audit` nele: a
decisão veio antes disso. Se um dia um logo legítimo precisar de recursos fora da
lista, o caminho é rasterizar só esse caso.

## Licença e termos da brapi

- O plano **gratuito** é descrito pela brapi como para "testing, personal, and
  academic projects" (página de preços de 26/11/2026); planos pagos, para
  produtos em produção. O Prumo é uso pessoal de uma pessoa só.
- A página de preços lista "Logos das empresas" entre os dados, **sem dizer em
  quais planos**, e as chamadas de cotação do plano gratuito devolvem `logourl`.
  Se a brapi deixar de incluir o logo no plano gratuito, a API responde `403` e
  a tarefa para sozinha (iniciais no lugar).
- **Não consegui abrir uma página de termos de uso** (nenhum endereço público
  conhecido respondeu em 26/11/2026). Antes de depender disso, leia os termos
  no painel da brapi. Os logos são **marcas de terceiros**, de propriedade das
  empresas: o Prumo os mostra só à pessoa dona da carteira, dentro do app, e
  **não os guarda no repositório** (os testes usam um logo fictício).
- Os termos pedem o token só no servidor, nunca no front: é o que o Prumo faz.
  Não há atribuição obrigatória conhecida; se a brapi pedir, ela entra aqui.

## O que ficou de fora

- Logo de título do Tesouro e de cripto: ícone próprio (desenhado no front).
- Revalidação sob demanda: só a rodada de hora em hora (e a busca de ativo novo).
- Logo de papel dos EUA que não está em carteira nem na lista de estudo: não há
  universo dos EUA no Prumo; ele entra quando o papel entra na lista.
