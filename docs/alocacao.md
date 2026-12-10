# Como o Prumo decide o aporte

O código é `backend/src/domain/allocation.rs`; este documento explica o porquê
de cada passo. A rota é `POST /api/v1/plans` ([contrato](api.md)).

## A pergunta

> Tenho `A` reais para investir hoje. O que compro para a carteira ficar o mais
> perto possível das minhas metas?

As **metas** são percentuais por classe (somam 100). A **nota** de cada ativo
— do checklist, sins − nãos, que pode ser negativa; ou manual, de 0 a 10 —
diz, pelo **peso** (nota + 1), quanto da classe aquele ativo deveria ocupar em
relação aos outros da mesma classe. Nota negativa fica fora do aporte (ver o
[passo 4](#4-dentro-da-classe-a-nota-vira-peso-e-o-peso-vira-fatia)).

Dois guarda-corpos opcionais, os dois escolhidos pela própria pessoa, mudam a
conta só quando estão ligados (ver [Teto de preço e limite de
concentração](#teto-de-preço-e-limite-de-concentração)): o **teto de preço**
de cada ativo e o **limite de concentração** por ativo. Desligados, o resultado
é o de sempre, centavo por centavo.

## Os seis passos

### 1. O tamanho da carteira depois do aporte

`N = patrimônio atual + A`. A meta de cada classe em reais é `meta% × N`, e o
**que falta** nela (`gap`) é `max(0, meta − atual)`.

Usar `N` (e não o patrimônio de hoje) é o que faz o aporte de hoje já contar
para a meta de amanhã.

### 2. Quem pode receber

Uma classe é **elegível** quando tem pelo menos um ativo **avaliado com nota
≥ 0**, preço conhecido e preço até o teto da pessoa (quando ela definiu um) —
e, com o limite de concentração ligado, espaço sob o limite em algum desses
ativos. Classe abaixo da meta e sem ativo elegível fica **bloqueada**, e o
aviso diz o motivo (`reason`): nenhum ativo (`no_assets`), nenhum avaliado
(`unrated`), os avaliados todos com nota negativa (`negative_scores`), os com
nota ≥ 0 sem preço (`unpriced`), os com nota ≥ 0 e preço acima do teto
(`above_ceiling`) ou os que receberiam já no limite (`concentration_limit`).

O ativo não precisa existir na carteira para ser elegível: cadastrado com
quantidade 0, ele vale 0 hoje, tem nota e preço, e recebe a fatia dele. É assim
que a pessoa monta a lista do que quer ter numa classe ainda vazia — sem isso,
uma carteira concentrada numa classe acima da meta não teria para onde mandar
o aporte, e ele inteiro voltaria como `unallocated`. O motor nunca manda o
dinheiro para a classe que já passou da meta para "não sobrar": isso desfaria
a diversificação que ele existe para manter.

### 3. Entre classes: proporcional ao que falta, com teto no que falta

O aporte é dividido entre as classes elegíveis na proporção do `gap` de cada
uma. Nenhuma classe recebe mais que o próprio `gap`.

Com o limite de concentração ligado, a classe também não recebe mais do que
**cabe** nos ativos elegíveis dela sem nenhum passar do limite (a soma de
`limite − valor atual` de cada um). A classe que bate nesse teto sai da rodada,
e o que ela não comportou é redividido entre as outras elegíveis pelo que ainda
falta em cada uma — de novo com teto no que falta. É a mesma regra de sempre:
uma classe bloqueada já não entra na divisão, e a parte dela vai para as
outras até a meta delas.

Como `Σ metas = N` e `Σ atual = N − A`, vale sempre:

```
Σ gap positivo = A + Σ excesso das classes acima da meta  ≥  A
```

Então o aporte **sempre cabe** no que falta — exceto quando parte do que falta
está numa classe bloqueada, ou numa classe que o limite não deixa encher. Só
nesses casos sobra dinheiro depois de encher as elegíveis, e essa sobra volta
como `unallocated`, com o aviso do motivo: `class_blocked` (qual classe
precisa de um ativo) ou `concentration_limit` (quanto ficou sem destino por
causa do limite).

**Por que não espalhar a sobra entre as outras classes?** Porque isso
empurraria classes elegíveis para cima da meta — exatamente o que a carteira
não quer. Dinheiro sem destino é informação ("cadastre um ativo internacional"),
não algo a esconder.

### 4. Dentro da classe: a nota vira peso, e o peso vira fatia

A nota do checklist é **sins − nãos** sobre as perguntas respondidas, **sem
piso**: vai de −N a +N (N = respondidas), como a pontuação dos checklists de
onde as perguntas vieram (onze "não" = −11). As respostas que contam são as da
pessoa e, **só nas perguntas que ela deixou em branco**, as automáticas que
dizem Sim ou Não (o dado público aplicado à pergunta,
[respostas-automaticas.md](respostas-automaticas.md)): a resposta dada à mão
vence sempre, e a automática conta como uma resposta. Automática sem resposta
não pesa. Quando o dado muda, a automática que conta muda junto, e com ela a
nota e o peso no aporte (a Carteira avisa). A nota manual vai de 0 a 10.

**Qual checklist** depende do ativo, não só da classe: a ação responde o de
empresas, o FII o de imóveis, e o ETF (da B3, BDR de ETF ou dos EUA) o
questionário de ETF, um núcleo de custo e veículo mais um bloco pelo que ele
carrega ([questionario-etf.md](questionario-etf.md)). O ETF que já tinha
resposta no de empresas fica nele até a pessoa trocar, com prévia; o que a
regra da CVM garante num ETF fica **fora da nota**, para não inflar o ETF contra
as ações da mesma classe. A regra da nota e do peso é a mesma para todos.

A nota vira **peso** (`domain::scoring::weight`):

| Nota | Peso | No aporte |
|---|---|---|
| ≥ 0 | nota + 1 | recebe (nota 0 recebe com peso 1) |
| negativa | 0 | fora, com o aviso `assets_with_negative_score` |
| sem nota (nunca avaliado) | 0 | fora, com o aviso `assets_without_score` |

**Sem nota ≠ nota 0.** Sem nota é o ativo **nunca avaliado**: nenhuma pergunta
do checklist respondida e nenhuma nota manual (`score_source: "none"`). Ele fica
fora, como sempre ficou. Nota 0 é uma avaliação (tantos "sim" quanto "não", ou
0 escolhido na mão) e recebe a menor fatia.

A fatia ideal de cada ativo é `peso / Σ pesos dos elegíveis da classe`. Com
notas 10, 5, 0 e −3 na mesma classe, os pesos são 11, 6, 1 e 0: **61,1%,
33,3%, 5,6% e 0%** (o exemplo está nos testes do motor e da tela).

Ativos sem nota, de nota negativa, sem preço ou acima do teto continuam
ocupando espaço: o valor deles é descontado antes de dividir a classe entre os
elegíveis. O dinheiro vai para quem está abaixo da própria fatia, na proporção
do que falta a cada um.

Com o limite ligado, a fatia de um ativo não passa do limite (ou do que ele já
vale, se já passou: o motor não vende). Quem bate no limite fica nele, e o
resto da classe é redividido **pelo peso** entre os outros — o excedente vai
para os outros ativos da classe. Como a classe só recebeu o que cabe (passo
3), a divisão sempre fecha.

**O % ideal que a Carteira mostra** é esta mesma fatia, `peso / Σ pesos`, em
percentual: `ideal_class_percents` em `allocation.rs`, e o motor e a tela
passam pela mesma função de fatia. Ativo sem nota, de nota negativa ou sem
preço tem ideal 0, e numa classe com algum elegível os ideais somam 100
(conferido por teste de propriedade). Com `KNRI11` e `HGLG11` de nota 6,
`BTLG11` e `TRXF11` de nota 4 e `MXRF11` de nota −2 (pesos 7, 7, 5, 5 e 0):
29,2%, 29,2%, 20,8%, 20,8% e 0%.

**O ideal não muda com o teto de preço.** O ideal é a **composição-alvo** pela
nota: a carteira que a pessoa quer ter. O teto é um **filtro temporário de
compra**: tira o ativo deste aporte enquanto o preço estiver acima dele, sem
tirá-lo da carteira desejada. Por isso um ativo acima do teto mantém o
`ideal_class_percent` dele (e pode até aparecer "abaixo do ideal"), e a
Carteira mostra ao lado o selo "acima do teto" para dizer por que ele não
recebe agora. No plano, o passo 4 trabalha com quem recebe hoje: o ativo acima
do teto ocupa o espaço que já tem, e os outros dividem o resto pelo peso. O
limite de concentração também não entra no ideal: ele depende do valor do
aporte e aparece só no plano.

### 5. Unidades compráveis

A unidade vem do **mercado** do ativo, não da classe:

| Mercado | Unidade |
|---|---|
| B3 (ações, FIIs, ETFs, BDRs) e bolsa americana | inteira, arredondada para baixo |
| Cripto | até 8 casas |
| Título do Tesouro Direto | centésimos de título (0,01) |
| Treasury americano | lote inteiro de US$ 100 de face |
| Renda fixa por valor | centavos |

O **título do Tesouro Direto** é Renda Fixa na carteira (a meta e a fatia são
as da classe), mas tem mercado próprio: a quantidade é fracionária — o Tesouro
vende a partir de 0,01 título — e o preço é o de resgate da tabela diária
(`docs/tesouro.md`). O motor compra o que cabe em centésimos de título, para
baixo, e o que sobra do arredondamento (no máximo um centésimo de título,
algo como R$ 25 num título de R$ 2.500) entra no troco ou vai para o ativo
fracionável mais atrasado. Não modela o valor mínimo de compra do Tesouro
(R$ 30): quem monta o aporte confere na hora de comprar.

O **Treasury americano** (Renda Fixa Internacional, `docs/treasuries.md`)
conta em **lotes de US$ 100 de valor de face**, inteiros: o Tesouro americano
emite em múltiplos de US$ 100 e o preço do mercado é cotado "por 100 de face".
O motor compra lotes inteiros pelo valor do lote em reais (preço sujo × index
ratio × câmbio), como uma cota da B3; o pedido mínimo da corretora não entra.

Quase sempre o mercado é o natural da classe. A exceção é o ativo marcado como
negociado na B3 (`listed_on_b3`) fora de Ações Nacionais e FIIs: um ETF de
bitcoin da B3 conta em Criptomoedas — a meta e a fatia são de cripto —, mas sai
em cota inteira e cotado em reais.

### 6. O troco

Arredondar para baixo deixa troco. Em vez de devolvê-lo, uma rodada gulosa:

1. Entre os ativos de unidade inteira com preço ≤ troco, compra **mais uma
   unidade** do que estiver mais atrás da meta — **desde que** isso aproxime da
   meta o ativo **e a classe dele** (o que falta a cada um é maior que meio
   preço). Repete.
2. Quando nenhuma unidade inteira couber, o resto vai para o ativo
   **fracionável** (cripto, título do Tesouro, renda fixa por valor) mais
   atrasado, até o que falta a ele e à classe dele.
3. O que sobrar depois disso é `change`.

Com o limite ligado, a unidade extra só sai se couber **inteira** sob o limite,
e o fracionável recebe no máximo o que falta até ele. Aqui não há a folga de
meia unidade da meta: o limite é teto duro.

A conferência da classe fecha uma brecha: um ativo pode estar abaixo da
própria fatia numa classe que, somada, já passou da meta (um FII recém-
cadastrado ao lado de um que pesa demais). Olhando só o ativo, o troco ia para
ele e a classe acima da meta aparecia "recebendo".

## Teto de preço e limite de concentração

Os dois são critério da própria pessoa, opcionais e desligados por padrão.
Nenhum vira "preço justo" de terceiros nem recomendação.

### Teto de preço por ativo (`ceiling`)

O teto é **escolha da pessoa**, uma de quatro: **sem teto** (o padrão de todo
ativo novo), **Bazin**, **Graham** ou **Pelas duas** nas ações, **VP**,
**Rendimento** ou **Pelas duas** nos FIIs, ou um **valor próprio** em reais por
unidade. Com um método, grava-se o método, e o teto de hoje é a referência de
hoje ([`analise.md`](analise.md#referências-de-preço)): ele acompanha o balanço,
os proventos e as taxas sem a pessoa mexer. O teto de hoje sai de uma função só
(`domain::ceiling::effective`, lida por `crate::ceiling::resolve_ceilings`), a
mesma do plano, da Análise, da carteira e dos alertas.

Com o preço de hoje **acima** do teto, o ativo sai da divisão daquele aporte
(preço igual ao teto ainda compra), e o plano diz por quê:
`asset_above_ceiling`, com o preço, o teto e de onde ele veio (`manual` ou o
método).

**Método sem valor.** Se o método escolhido fica sem valor — prejuízo zera o
Graham, unit não tem Graham (`unit`), FII sem proventos em 12 meses, sem VP,
tipo do FII desconhecido, taxa de mercado que ainda não chegou —, o teto **não
cai calado para "sem teto"**: o ativo sai do aporte, como o que está acima do
teto, e o plano diz `asset_ceiling_unavailable` com o método e o motivo. Se
todos os ativos com nota ≥ 0 e preço da classe estiverem fora pelo teto e ao
menos um por método sem valor, a classe fica bloqueada com
`reason: "ceiling_unavailable"`. A pessoa
escolhe outro método, um valor próprio ou "sem teto" para o ativo voltar.
Fora da divisão, ele continua ocupando o espaço dele na classe, como o ativo
sem nota. Se todos os ativos com nota ≥ 0 e preço da classe estiverem acima do
teto, a classe fica bloqueada com `reason: "above_ceiling"`, e a parte dela vai
para as outras classes abaixo da meta. Ativo de nota negativa acima do teto
ganha só o aviso da nota: ele já estava fora por ela.

Exemplo fictício: Ações Nacionais com meta de 100%, R$ 1.000 hoje e R$ 1.000
de aporte (`N` = R$ 2.000).

| Ativo | Valor hoje | Preço | Teto | Nota | Recebe |
|---|---|---|---|---|---|
| CARA3 | R$ 500 | R$ 32,50 | R$ 30,00 | 8 | nada (acima do teto) |
| BOA3 | R$ 500 | R$ 20,00 | R$ 25,00 | 4 | 50 ações, R$ 1.000 |

CARA3 ocupa R$ 500 da classe; BOA3 pode ir a R$ 2.000 − R$ 500 = R$ 1.500 e
leva o aporte inteiro. O teto é por ativo e serve para quem tem preço por
unidade (renda fixa por valor não tem). Em ativo cotado em dólar, o teto é em
reais, contra o preço já convertido. Métodos só existem para Ações Nacionais e
FIIs da B3; nos outros ativos o teto é valor próprio ou nenhum.

Exemplo fictício do teto pelo método: PREJ3 com nota 8 e teto pelo Graham, e
BOA3 com nota 4, sem teto, numa classe com R$ 1.000 e R$ 1.000 de aporte.

| Situação de PREJ3 | Teto de hoje | PREJ3 recebe | Aviso |
|---|---|---|---|
| lucro, Graham R$ 30,00, preço R$ 10,00 | R$ 30,00 (Graham) | sim, pelo peso | — |
| lucro, Graham R$ 8,00, preço R$ 10,00 | R$ 8,00 (Graham) | não | `asset_above_ceiling`, `method: "graham"` |
| prejuízo nos 12 meses | sem valor | não | `asset_ceiling_unavailable`, `reason: "loss"` |

Nos dois últimos casos PREJ3 ocupa o espaço dele na classe e BOA3 recebe o
aporte inteiro (vai a R$ 2.000 − R$ 500).

### Sem teto: o aviso do aporte (informativo)

O teto é **opcional**, e a escolha de aportar ao preço de hoje, sem teto
nenhum, é da pessoa: nada bloqueia, nada preenche o teto sozinho e o motor não
olha para o aviso. No resultado do plano, cada ativo que **recebe** dinheiro e
**não tem teto** ganha, quando há, as referências públicas de Bazin e de
Graham (as da Análise, ver [`analise.md`](analise.md#referências-de-preço)) ao
lado do preço de hoje: a tela mostra um chip por método com o veredito ("✓
Bazin R$ 18,69" quando o preço de hoje está até o do método, "✗" quando está
acima) e a explicação no toque (ver [`design.md`](design.md)). A decisão de
aportar é da pessoa. Nos FIIs, os chips são o **VP** e o **Rendimento** (Bazin e
Graham não valem para FII).

- É só informação, calculada **depois** do plano (`ceiling::plan_references`),
  só com o que já está guardado (dividendos em cache e fundamentos gravados), sem
  rede, e só para os ativos do plano. As quantidades, os valores, as sobras e os
  avisos do motor são **idênticos** com e sem ela (há teste de integração).
- Ativo **com** teto não ganha aviso: o critério já é o da pessoa. Ativo sem
  nenhuma referência com valor (cripto, exterior, renda fixa, sem dividendo e sem
  lucro e patrimônio por ação) também não.
- O texto não diz "compre", "oportunidade", "preço justo" nem "upside": são
  referências públicas, não recomendação.

### Limite de concentração (`max_asset_percent`)

Um percentual por pessoa: nenhum ativo passa de X% de `N`, a carteira depois do
aporte — a mesma base das metas. Vale para todo ativo, inclusive renda fixa.
Quem já está acima do limite antes do aporte não recebe (o motor nunca vende).
O que o limite tira de um ativo vai primeiro para os outros da classe (passo
4); o que não cabe em nenhum deles vai para as outras classes abaixo da meta
(passo 3); o que não cabe em lugar nenhum volta como `unallocated`. O aviso
`concentration_limit` diz quem parou no limite e quanto ficou sem destino por
causa dele.

Exemplo fictício: carteira de R$ 10.000, metas 50% Ações Nacionais e 50% Renda
Fixa, R$ 2.000 de aporte (`N` = R$ 12.000; ações faltam R$ 2.000, renda fixa
está na meta).

| Ativo | Valor hoje | Nota | Sem limite | Limite 30% (R$ 3.600) | Limite 20% (R$ 2.400) |
|---|---|---|---|---|---|
| Tesouro (RF) | R$ 6.000 | 5 | — | — | — |
| AAAA3 (R$ 10) | R$ 2.000 | 8 | +R$ 2.000 (vai a 33%) | +R$ 1.600 (para em 30%) | +R$ 400 |
| BBBB3 (R$ 10) | R$ 2.000 | 2 | nada | +R$ 400 | +R$ 400 |
| Sem destino | | | R$ 0 | R$ 0 | R$ 1.200 |

- **Sem limite**, a nota 8 (peso 9, contra 3 da nota 2) pede R$ 4.500 dos
  R$ 6.000 da classe para AAAA3, e o aporte inteiro vai para ele.
- **Com 30%**, AAAA3 para em R$ 3.600; os R$ 2.400 restantes da classe são de
  BBBB3, que recebe R$ 400.
- **Com 20%**, cada ação só cabe até R$ 2.400 — R$ 400 a mais cada. A renda
  fixa já está na meta, então R$ 1.200 ficam sem destino, com o aviso dizendo
  que é por causa do limite. Se outra classe ainda estivesse abaixo da meta,
  eles iriam para ela.

O limite é teto duro: toda conversão em unidade arredonda para baixo, e o troco
só compra a unidade que cabe inteira sob ele. A única folga é o centavo do
valor arredondado de cada item.

## O que o motor não usa: preço médio

**Decisão:** o motor **não** usa o preço médio, a rentabilidade nem o "caiu,
compra mais" para decidir. O preço médio é só informação para a pessoa (por
exemplo, "você paga R$ 25,00; seu PM é R$ 22,10").

Comprar mais do que caiu **porque caiu** é viés de preço médio, não critério: o
preço que a pessoa pagou no passado não diz nada sobre o ativo hoje, e baixar o
PM vira objetivo no lugar da carteira. O que decide continua sendo a meta da
classe e a nota do ativo. Quem quer reagir a preço tem o teto, que é critério
da própria pessoa sobre o preço de **hoje**, e só tira o ativo do aporte — não
puxa dinheiro para ele.

**De onde vem a quantidade.** A quantidade de cada ativo que o motor usa é a
soma do livro de lançamentos (compras, vendas, eventos, ajustes — ver
[Lançamentos](api.md#lançamentos)). O "Já comprei" grava compras no livro;
nada muda a quantidade por fora dele. Para o motor, isso não muda nada: ele lê
o valor de hoje (`quantidade × preço`), como antes. `domain/allocation.rs` não
recebe nada do livro além disso — nem o preço médio, nem o custo, nem a
rentabilidade, que saem do livro só para a pessoa ver.

## O que o resultado garante

Conferido por teste de propriedade (300 carteiras aleatórias por propriedade, a
cada execução):

- `amount = invested + change + unallocated`, ao centavo.
- Ativo de nota negativa, sem nota (nunca avaliado), sem preço ou acima do teto
  nunca recebe; nota 0 recebe (peso 1).
- Numa classe com algum ativo elegível, os ideais somam 100.
- Nenhum ativo passa da própria meta por mais de meia unidade.
- Classe acima da meta não recebe nada; a que recebe passa da meta por no
  máximo meia unidade de cada item.
- Com o limite ligado, nenhum ativo que recebe termina acima de X% de `N` (com
  a folga do centavo do arredondamento do valor).
- O aviso de quem está sem teto não entra na conta: o plano com e sem ele é o
  mesmo, número por número.
- Sem teto e sem limite, o plano é **idêntico** ao do motor anterior às duas
  regras (uma cópia congelada dele, `domain/allocation/legacy.rs`, é o
  oráculo, atualizada com a regra do peso `nota + 1`, que vale com e sem as
  duas); e um limite de 100% não muda nada.

E por dois cenários fixos (carteira fictícia de R$ 120 mil):

- **R$ 6.000**: cripto (muito abaixo da meta) leva a maior parte, os FIIs mais
  atrasados recebem cotas inteiras, e o troco fica em centavos.
- **R$ 200.000**: as classes elegíveis param na meta, e o que caberia na classe
  sem ativo aparece como `unallocated` — R$ 95.994,15, que é o buraco dela
  (R$ 96.000) menos o excesso de outra classe (R$ 5,85).

## O que o motor não olha

O motor decide só pela meta e pela nota. Renda e proventos entram **ao lado**,
nunca dentro dele:

- **Caixa no valor do aporte.** `GET /cash` devolve o que os proventos líquidos
  recebidos e as vendas do livro deixaram, menos o que aportes anteriores já
  usaram (nunca negativo), e a tela oferece "+ R$ X em caixa — incluir?".
  Aceitando, o valor digitado sobe; o motor recebe um número a mais no mesmo
  campo e roda como sempre — **o caixa só muda o valor de entrada, o motor não
  muda**. Ao registrar o aporte, `cash_used` diz quanto dele era caixa e o saldo
  baixa; o resto do aporte é dinheiro de fora e não toca o caixa
  ([`api.md`](api.md#caixa)).
- **Renda estimada no resultado.** Depois do plano pronto, cada item ganha a
  renda mensal que soma (`estimated_monthly_income`) e o plano ganha `income`
  (o que o aporte soma e a renda de antes e de depois). É informação sobre o
  plano: nenhum ativo ganha ou perde cota por render mais ou menos.

## Várias carteiras

O motor roda **numa carteira**: as metas (`goals`, com o histórico em
`goal_history`), o limite de concentração (`allocation_settings`), o caixa e
os ativos são dela. `POST /plans`, `POST /contributions`, `PUT /goals` e
`/settings/allocation` levam o prefixo da carteira (`/portfolios/{id}/…`; sem
prefixo, a carteira 1) e recusam "Todas" com `422 portfolio_required`: não há
um aporte de "Todas" a dividir. "Todas" mostra a distribuição real somada, sem
meta (com uma carteira só, as metas dela). Os critérios dos checklists são da
pessoa (resposta 6 do dono): a nota de um papel usa as mesmas perguntas em
qualquer carteira, com as respostas do ativo daquela carteira.

### Transferência entre carteiras

Levar cotas de uma carteira à outra (`POST /transfers`, resposta 1 do dono)
**não é venda nem compra**: duas pernas no livro com o mesmo `transfer_id`,
`transfer_out` no ativo da origem e `transfer_in` no ativo do mesmo papel no
destino (criado com o cadastro da origem, se não existir), mesma data e
quantidade.

- **Custo:** as duas pernas levam o custo médio por unidade da origem na data
  (`domain::ledger::transfer_price`, 8 casas). A origem perde o custo médio do
  que saiu e não realiza lucro; o destino soma `quantidade × custo médio`.
  Custo desconhecido na origem segue desconhecido no destino. O livro mantém o
  preço em dia: quando a origem muda (um lançamento antigo editado), o preço
  das duas pernas é refeito e o destino também, na mesma transação.
- **Validação:** carteiras diferentes da mesma pessoa, destino ativo,
  quantidade dentro da posição na data (o livro recusa como a venda) e da
  unidade do ativo. Apagar ou editar (data e quantidade) uma perna mexe nas
  duas; se o destino já vendeu o que recebeu, o livro não fecha e nada muda.
- **Caixa:** nenhum (não entrou nem saiu dinheiro).
- **IR:** não é evento (`domain::tax_book` ignora as duas pernas, que têm o
  mesmo ticker e se anulam no livro do titular); a apuração entre titulares
  diferentes é da fatia do IR.
- **Desempenho:** na série de cada carteira (`domain::retro::movement`), a
  perna é fluxo pelo **valor de mercado do dia**, como a posição que vem de
  fora: sai da origem (−) e entra no destino (+) pelo preço do dia — renda
  fixa por valor, pelo próprio valor. A cota de nenhuma das duas mexe por
  causa da transferência. Em "Todas", a soma dos fluxos das carteiras no dia
  se anula (mesmo papel, mesmo preço): não é aporte nem resgate.
- **Variação do dia** (`/portfolio/day-reference`): as cotas transferidas
  contam como se já estivessem na carteira que as recebeu no fechamento;
  somadas as carteiras, a variação do dia é a mesma.

## Problemas que este desenho evita

Vistos em calculadoras de rebalanceamento por aí:

| Problema | Aqui |
|---|---|
| Limitar cada classe a `meta × N` em vez de `meta × N − atual`: com aporte grande, a classe passa da meta | teto é o que falta |
| Dinheiro sem destino que some sem aviso | `unallocated` + `class_blocked` / `concentration_limit` |
| Troco do arredondamento perdido | rodada gulosa + fracionável |
| Nota tratada só como ordem de prioridade | a nota vira peso da fatia (nota + 1) |
| Limite de concentração que corta o ativo e devolve o resto | o excedente vai para os outros da classe, depois para as outras classes abaixo da meta |
| "Caiu, compra mais" pelo preço médio | o PM não entra na conta; o teto é da pessoa e só tira do aporte |

## Estratégias: o motor com outra meta

As estratégias de aporte ([`estrategias.md`](estrategias.md)) são montadas
**fora** do motor (`domain/strategy`, `crate::strategy`). O motor ganhou estas
mudanças aditivas, e só elas:

- **`Holding.excluded`** ("fora desta estratégia"). O ativo não recebe
  (`BlockReason::Excluded`), mas **ocupa o espaço dele** na classe, como o que
  está acima do teto, e não gera aviso. Quem usa é a cesta da fase 2: quem
  não é membro e quem está fora da carteira. Fora dela ninguém é excluído
  (`excluded: false` em `AssetView::holding`).
- **`Notice::BasketPartMoved`**, só no plano da cesta
  (`domain/strategy/basket_plan.rs`): a parte de uma classe que não compra
  nenhum membro da carteira passa para as outras classes da cesta, com o
  aviso. O motor não muda; a cesta chama `plan()` de novo com as partes
  refeitas ([`estrategias.md`](estrategias.md), "A parte que não compra").
- **`desired_allocation(amount, targets, holdings, limits) -> Desired`**: os
  passos 1 a 4 sem o arredondamento das cotas. `per_holding` é o que o motor
  quer pôr em cada ativo, e `unallocated` é o que fica sem destino. É a base do
  capital e do rendimento do dinheiro novo de cada caminho. `plan()` usa os
  mesmos passos (`steps()`), então os dois não divergem.

Conferido por proptest em `allocation.rs`:

- um ativo excluído nunca recebe e mantém o espaço dele;
- sem ninguém excluído, o plano é **idêntico** ao do oráculo `legacy.rs`;
- `Σ desired + unallocated = amount`;
- cada `desired_i` é monótono no aporte (sem limite de concentração).

**O direcionado** chama o motor uma vez por classe escolhida:
`plan(amount × parte, Targets{só a classe = 100%}, holdings, limits)`. A última
classe leva o resto dos centavos, e os planos se somam. O que continua valendo
é o de sempre:

- nota negativa, sem nota, sem preço, teto e limite tiram o ativo;
- a cota é inteira;
- `amount = invested + change + unallocated`.

O que **deixa** de valer, de propósito e à vista, é "classe acima da meta não
recebe". O motor decide pela meta e pela nota. Passar da meta é escolha da
pessoa, numa estratégia que ela escolheu, com a distância escrita
(`goal_effect`). Como `holdings` vai inteiro, o limite de concentração continua
sobre a carteira toda. A base dele é o patrimônio mais a parte da classe, um
pouco menor que a do plano inteiro, e por isso é uma leitura conservadora. Os
avisos de ativo saem só das classes escolhidas, sem repetição. A fatia por
classe (`classes[]`) é sempre medida contra a meta de verdade.

**`POST /plans` sem `strategy`** (ou com `balanced`) é o plano de sempre, campo
a campo. O teste `tests/strategies.rs` compara a resposta com o
`service::plan` do motor.

**`POST /plans/paths`** roda o mesmo plano para cada caminho (o balanceado, um
direcionado por classe com meta ou valor e o sob medida) com o mesmo valor,
numa chamada só. Cada `goal_effect` é o que `POST /plans` daria com aquela
estratégia: o teste compara os dois.

**Ressalva (R1).** "Nunca passa da meta" vale sobre `N = patrimônio + aporte`.
Com uma classe **bloqueada**, parte do aporte volta como `unallocated`. Sobre o
que foi de fato investido, a classe que recebeu pode ficar acima da meta.

Exemplo fictício: A = 60.000 (meta 60%, bloqueada) e B = 40.000 (meta 40%). Um
aporte de 100.000 leva `N` a 200.000. B recebe 40.000, e 60.000 ficam sem
destino. Depois, B fica com 80.000 de 140.000, ou 57,1%. `D` vai de 0,00 a
17,14 p.p.

Por isso o antes e o depois das estratégias medem `D` sobre o que foi
investido, com o `unallocated` ao lado. "O balanceado nunca afasta" só é
afirmado com `unallocated = 0`.
