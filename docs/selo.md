# Selo Prumo

O Selo Prumo resume, num sinal só, como uma ação ou um FII da B3 está em quatro
critérios. Três saem de **dado público** (CVM e B3); o quarto, a estabilidade do
segmento, é **nota da pessoa**. Os limites de cada critério também são dela.

**Informa, não recomenda.** O selo não considera o preço, não diz comprar nem
vender, não entra na nota do checklist, no aporte nem na cesta, e não ordena
lista nenhuma. No Rastreador ele é só um filtro.

Código: a regra pura em `backend/src/domain/seal.rs`; os fatos (dado de mercado,
iguais para todo mundo) e a tarefa em `backend/src/seal.rs`; o banco em
`backend/src/store/seal.rs`; o tag along declarado em
`backend/src/fundamentals/tag_along.rs`, `backend/src/itag.rs` e
`backend/src/store/tag_along.rs`; as rotas em `backend/src/http/seal.rs`; o assistente
em `backend/src/mcp/seal.rs`; a tela em `frontend/src/features/seal/`.

## Os critérios

Cada critério fica num estado (`state`):

| Estado | Código | O que quer dizer |
|---|---|---|
| Atende | `met` | dentro do primeiro limite (verde) |
| Atenção | `caution` | entre os dois limites (amarelo) |
| Não atende | `unmet` | fora do segundo limite (vermelho) |
| Sem dado | `missing` | falta o número (ou a nota de segmento); `reason` diz por quê |
| Não se aplica | `not_applicable` | o critério não vale para este ativo; sai da conta |

A cor nunca vai sozinha: todo estado tem ícone e texto.

### Ações e units

| Critério (`criterion`) | Atende | Atenção | Não atende | Não se aplica | Sem dado |
|---|---|---|---|---|---|
| `profit` Lucro | lucro em pelo menos `profit_met_years` (10) dos últimos 10 exercícios **e** em bolsa há `listed_met_years` (10) anos ou mais | lucro em pelo menos `profit_caution_years` (8) dos 10; **ou** em bolsa há pelo menos `listed_caution_years` (5) anos e lucro em todos os exercícios que a CVM tem na janela | o resto; em bolsa há menos de `listed_caution_years` anos | — | menos exercícios que o preciso para decidir; companhia que parou de entregar |
| `debt` Dívida líquida/EBITDA | o maior dos últimos 5 exercícios ≤ `debt_met_max` (2) | ≤ `debt_caution_max` (3) | acima | banco, seguradora e holding | falta o número de algum dos 5 anos e os outros não decidem |
| `tag_along` Tag along | ≥ `tag_along_met_min` (100%) | ≥ `tag_along_caution_min` (80%) | abaixo | — | PN e unit fora do Novo Mercado e do Nível 2, quando as leituras públicas faltam ou se contradizem |
| `segment` Segmento | nota **Estável** (`perennial`) | nota **Intermediário** (`intermediate`) | nota **Instável** (`unstable`) | — | sem nota da pessoa (`segment_not_graded`) |

**Lucro.** Lucro dos controladores > 0 na DFP. A janela é a dos 10 exercícios que
terminam no mais novo que a CVM tem. "Há quantos anos em bolsa" é a data mais
velha entre a que a companhia declara no Formulário Cadastral
(`Data_Inicio_Listagem`, `Data_Inicio_Negociacao`; datas fora de 1950 a hoje não
contam) e o primeiro pregão do emissor na série histórica da B3 (que começa em
1995). Só a série da B3 enganaria quando a empresa troca o código. Com exercício
faltando, o critério só responde se os que faltam não mudam a resposta (três
prejuízos já decidem que não chega a 8 de 10); senão, `insufficient_history`.
Menos de `listed_caution_years` anos em bolsa é "não atende" mesmo com lucro nos
10 exercícios: a coluna "Não atende" vence a "Atenção". A data da B3 só vale
quando a série está carregada desde 1995 até ela; com ano faltando na carga, ela
diz só que o papel está em bolsa **pelo menos** desde ali, e o que depender do
resto fica `no_listing_date`.

**Dívida.** O maior valor manda, com o ano dele na evidência. EBITDA zero ou
negativo num ano: com dívida líquida positiva, o ano conta como **não atende**
(não há geração de caixa para pagar a dívida); com caixa líquido, conta como
atende. Um ano acima do segundo limite decide mesmo com outro ano faltando. A
dívida e o EBITDA são os de [fundamentos.md](fundamentos.md): a dívida inclui o
arrendamento, como no plano de contas da CVM, e o EBITDA não tira item não
recorrente, então o número pode ser maior que o que a companhia divulga.

**Tag along.** Sai do nível de governança do papel na B3 (`NM`, `N2`, `N1`, na
especificação do papel): Novo Mercado e Nível 2 garantem 100% (na units também);
ação ON fora deles tem o mínimo da lei, 80% (Lei 6.404/1976, art. 254-A), e a
evidência diz "pelo menos 80%, o mínimo da lei". Papel que não está na série da B3
fica `no_governance_data`: sem a linha, não se sabe que ele está fora dos níveis.

PN e unit fora do Novo Mercado e do Nível 2 dependem do estatuto. O percentual sai
do que a companhia declarou à CVM, conferido com o que ela mesma respondeu depois:

1. **O declarado** (`d`): o Formulário de Referência de 2022, o último em que a CVM
   publicou o percentual por espécie e classe (o campo saiu do formulário). Vale a
   versão mais nova de cada companhia. PNA, PNB e as outras leem a linha da classe;
   sem ela, só a linha de PN que não separa classe (a de outra classe não serve).
   PN sem classe, com mais de uma linha: a menor. Unit: a linha de certificado de
   depósito; sem ela, a menor entre a ON e a PN que a compõem.
2. **A resposta** (`r`): o informe de governança (Código Brasileiro de Governança
   Corporativa) mais novo entre o ano corrente e o anterior, prática 1.5.1: a venda
   do controle vem com oferta a **todos** os acionistas, pelo mesmo preço?
3. **A lista da B3** (ITAG): a carteira do dia do índice das ações com tag along
   melhor que o da lei. Estar nela confirma; não estar não contradiz nada (o índice
   parece exigir também liquidez). Lista com mais de uma semana conta como não lida.

| `d` | `r` | Resultado |
|---|---|---|
| 100 ou mais | Sim ou Parcialmente | 100 (o declarado, que pode ser 300, fica na evidência) |
| entre 0 e 100 | Não ou Parcialmente | `d` |
| 0 | Não, e o papel fora da lista da B3 (ou ela não lida) | 0 |
| qualquer outra combinação | | sem dado, `tag_along_conflict`, com as três leituras à vista |
| há | sem informe, ou informe sem a resposta | sem dado, `no_governance_report` |
| sem linha no Formulário de Referência de 2022 | | sem dado, `no_tag_along_data` |
| Formulário de Referência de 2022 ainda não lido | | sem dado, `tag_along_not_read` |
| há | informe de governança ainda não lido | sem dado, `tag_along_not_read` |

**Não lido não é "a fonte não traz".** Enquanto o Prumo não leu um arquivo com
sucesso nenhuma vez (a primeira subida, um download que falhou), o motivo é
`tag_along_not_read`: a falta é da leitura, e a companhia pode estar lá. O informe
conta como não lido quando a companhia não aparece no do ano corrente e o do ano
anterior nunca foi lido (em janeiro, o do ano ainda está quase vazio); com o do ano
anterior lido, a falha no do corrente não muda nada. Reler e falhar depois não apaga
o que já se leu nem volta para "não lido".

O número é de 2022 e a conferência é de agora: a resposta diz se ele continua
coerente, não o substitui. O estatuto da companhia é a fonte final.

### FIIs

Só o fundo **de tijolo** e o **híbrido** (o tipo pelo balanço, `docs/mercado.md`).

| Critério (`criterion`) | Atende | Atenção | Não atende | Sem dado |
|---|---|---|---|---|
| `vacancy` Vacância física | ≤ `vacancy_met_max` (5%) | ≤ `vacancy_caution_max` (10%) | acima | sem informe trimestral recente, preenchimento implausível ou nenhum imóvel para renda no informe |
| `properties` Imóveis | ≥ `properties_met_min` (10) | ≥ `properties_caution_min` (5) | abaixo | sem informe trimestral recente, ou informe sem imóvel nenhum |
| `leverage` Alavancagem | ≤ `leverage_met_max` (15%) | ≤ `leverage_caution_max` (25%) | acima | sem o balanço do mês, sem patrimônio, ou dívida que não dá para separar |
| `segment` Segmento | Estável | Intermediário | Instável | sem nota |

**Imóveis.** O informe trimestral lista só o que é do fundo direto. O de tijolo
pode ter os imóveis dentro de empresas (SPE), que entram no tipo pelo balanço e
não na lista: informe com zero imóvel é `no_properties`, não "menos de 5".

**Alavancagem.** (obrigações por aquisição de imóveis + obrigações por
securitização de recebíveis) ÷ patrimônio líquido, do mesmo informe mensal da CVM
(`Obrigacoes_Aquisicao_Imoveis`, `Obrigacoes_Securitizacao_Recebiveis`). Há fundo
que lança dívida em `Outros_Valores_Pagar`. Por isso a conta é feita duas vezes,
sem e com essa linha: se as duas dão o mesmo estado, ele vale; se não, o critério
fica `missing` com `debt_may_be_elsewhere` e os dois números à vista. Quando a
linha existe, a evidência sempre mostra o valor dela. Conta que o arquivo não traz
fica sem número (não zero); célula vazia é zero só quando a linha tem o passivo
total. Sem o número de "outros a pagar", o critério só responde quando já não
atende (o que falta só aumentaria a dívida); nos outros casos fica `missing`. Valor negativo é erro de preenchimento: sem número.

### Quem não tem selo

`level: "none"`, com o motivo: `paper_fund` (papel), `fund_of_funds`,
`unknown_fund_type`, `etf`, `not_b3` (EUA, cripto, renda fixa, Tesouro),
`no_data` (sem companhia ou fundo na CVM) e `pending` (ainda não calculado).

## O nível

Conta só os critérios que se aplicam:

| Nível | Código | Regra |
|---|---|---|
| Atende a tudo | `all_met` | todos atendem |
| Atende com ressalva | `caveat` | um em atenção e nenhum que não atende |
| Pede atenção | `attention` | dois ou mais em atenção, ou um que não atende |
| Não atende | `not_met` | dois ou mais que não atendem |
| Incompleto | `incomplete` | falta algum critério e o que falta pode mudar o nível |

Falta um critério, mas dois já não atendem: `not_met`, porque nada muda isso. Em
todos os outros casos com falta, `incomplete`, e a tela mostra os estados que já
existem e o que falta.

A mesma regra vale para ação e FII.

## As escolhas da pessoa

**Limites** (`seal_limits`): uma linha por limite mudado; sem linha, o padrão
(gravar o valor padrão tira a linha). Os dois limites de um critério podem ser
iguais, mas não se invertem (422). Até quatro casas decimais.

| Chave | Padrão | Faixa aceita |
|---|---|---|
| `profit_met_years` | 10 | 1 a 10, inteiro |
| `profit_caution_years` | 8 | 0 a 10, inteiro |
| `listed_met_years` | 10 | 0 a 30, inteiro |
| `listed_caution_years` | 5 | 0 a 30, inteiro |
| `debt_met_max` | 2 | 0 a 20 |
| `debt_caution_max` | 3 | 0 a 20 |
| `tag_along_met_min` | 100 | 0 a 100 |
| `tag_along_caution_min` | 80 | 0 a 100 |
| `vacancy_met_max` | 5 | 0 a 100 |
| `vacancy_caution_max` | 10 | 0 a 100 |
| `properties_met_min` | 10 | 1 a 200, inteiro |
| `properties_caution_min` | 5 | 0 a 200, inteiro |
| `leverage_met_max` | 15 | 0 a 200 |
| `leverage_caution_max` | 25 | 0 a 200 |

**Notas de segmento** (`seal_grades`): a pessoa dá a nota por setor e abre exceção
por segmento ou por ativo. Vale a mais específica: ativo, depois segmento, depois
setor. O Prumo não traz nota pronta nem sugere uma: é opinião.

| Escopo (`scope`) | Chave (`key`) |
|---|---|
| `sector` | o setor da B3 (`Financeiro`) |
| `segment` | `setor\|subsetor\|segmento` da B3 (há segmento com o mesmo nome em dois subsetores) |
| `fund_segment` | o segmento que o administrador declara (`Logística`); vazio na CVM: `none` |
| `asset` | o código (`HGLG11`) |

A resposta diz de onde veio a nota (`grade_scope`).

O que cada nota quer dizer, com os textos que a tela e o assistente mostram:

| Código | Nome | Respostas | Significado |
|---|---|---|---|
| `perennial` | Estável | sim nas três | a receita se mantém em qualquer fase da economia |
| `intermediate` | Intermediário | sim em uma ou duas | a receita varia com a economia |
| `unstable` | Instável | não nas três | a receita muda muito de uma fase da economia para outra |

As três perguntas ficam à vista onde a pessoa dá a nota:

1. Na crise, os clientes continuam comprando ou alugando?
2. A receita vem de contrato longo ou de conta de todo mês?
3. Juros, dólar e matéria-prima pesam pouco no resultado?

As perguntas só orientam: o Prumo não guarda resposta e não marca nota por elas.
Os textos moram em três lugares (`sealText.ts`, `domain/seal/grades.rs` e esta
tabela), e um teste do servidor confere que são os mesmos.

## A tarefa

`seal_facts` guarda, por papel do rastreador (ação, unit e FII), os números de
cada critério com período e fonte: nada da pessoa. A tarefa roda junto do ritmo
das respostas do universo: confere a impressão do dado a cada 30 minutos,
recalcula quando ela muda ou depois de 24 horas, uma réplica por vez. O estado, o
nível e a nota são calculados na leitura, com os limites e as notas de quem pede:
mudar um limite vale na hora.

As leituras do tag along são de outras tarefas, e a impressão as inclui: o
Formulário de Referência de 2022 e os informes de governança vêm na rodada da CVM
([fundamentos.md](fundamentos.md#quando-busca)); a lista da B3 tem tarefa própria
(`backend/src/itag.rs`), uma leitura por dia, uma réplica por vez. A lista precisa
vir inteira: vazia, sem a contagem ou com menos papéis que a contagem diz é falha,
que não apaga a lista boa de antes. Passada uma semana da data dela, o selo a trata
como não lida.

## API

Percentual vai em unidade de percentual (`5` = 5%) em **todo** o selo: `limits`,
`value` e `facts`. A evidência das respostas automáticas manda fração; os `facts`
do selo têm a mesma forma, mas não a mesma escala, e a tela usa formatador
próprio.

`GET /api/v1/seal/settings`

```json
{
  "limits": [
    { "key": "debt_met_max", "criterion": "debt", "kind": "company", "role": "met",
      "bound": "max", "unit": "multiple", "value": 2, "default": 2,
      "min": 0, "max": 20, "integer": false, "custom": false }
  ],
  "grades": [ { "scope": "sector", "key": "Financeiro", "grade": "perennial" } ],
  "catalog": {
    "sectors": [
      { "name": "Financeiro", "count": 63,
        "segments": [ { "key": "Financeiro|Intermediários Financeiros|Bancos",
                        "subsector": "Intermediários Financeiros", "name": "Bancos",
                        "count": 20, "examples": ["AAAA3", "BBBB4", "CCCC3"] } ] }
    ],
    "fund_segments": [ { "key": "Logística", "name": "Logística", "count": 32,
                         "examples": ["AAAA11", "BBBB11", "CCCC11"] },
                       { "key": "none", "name": null, "count": 39, "examples": [] } ]
  },
  "coverage": { "companies": 385, "companies_graded": 0, "funds": 209, "funds_graded": 0 }
}
```

`unit`: `years`, `multiple`, `percent` ou `count`. `kind`: `company` ou `fund`.
`catalog.fund_segments` e `coverage.funds` contam só os fundos que têm selo.
`name: null`: o administrador não declara segmento. `examples`: até três códigos
do segmento, os de maior liquidez, para a pessoa saber de que empresas se fala
(vazio no `none`, que não é um segmento).

`PATCH /api/v1/seal/settings` — só o que muda; `null` volta ao padrão (limite) ou
tira a nota. Responde o mesmo corpo do `GET`. A chave de uma nota nova precisa
existir no catálogo (ou, no `asset`, ser um papel que tem selo); tirar vale
também para a chave que saiu dele.

```json
{ "limits": { "debt_met_max": 2.5, "vacancy_met_max": null },
  "grades": [ { "scope": "sector", "key": "Financeiro", "grade": "perennial" },
              { "scope": "asset", "key": "FORT3", "grade": null } ] }
```

Erro: 422 `validation_failed`, com a mensagem do que não vale (limite que não
existe, fora da faixa, os dois limites do critério invertidos; escopo, chave ou
nota que não existe; a mesma chave em duas notas do pedido). `grade` é
obrigatório: sem o campo, o pedido não diz se é para pôr ou tirar. O pedido vale
inteiro ou não vale. Até 200 notas por pedido.

`POST /api/v1/seals` com `{ "symbols": ["FORT3", "FAKE11"] }` (1 a 200) — no
corpo, não na URL, para a carteira não ir para log de endereço.

```json
{ "computed_at": "2026-12-22T21:00:00Z",
  "seals": { "FORT3": { …selo… }, "BTC": { "level": "none", "reason": "not_b3", "criteria": [] } } }
```

As chaves vêm em maiúsculas, sem espaço nas pontas. `computed_at` de fora é o da
última rodada da tarefa (`null` antes da primeira). Quem não tem selo vem com
todos os campos: `kind` é `null` quando não se sabe, `counts` zerado, `criteria`
vazio e `computed_at` `null` se nunca foi calculado.

`GET /api/v1/seals/{symbol}` — o mesmo selo de um ativo, para a página dele.

O **selo**:

```json
{
  "symbol": "FORT3",
  "kind": "company",
  "level": "caveat",
  "reason": null,
  "counts": { "met": 3, "caution": 1, "unmet": 0, "missing": 0, "not_applicable": 0 },
  "criteria": [
    {
      "criterion": "debt",
      "state": "caution",
      "reason": null,
      "value": 2.4,
      "unit": "multiple",
      "limits": { "met": 2, "caution": 3 },
      "facts": [ { "label": "2023", "value": "1.8", "unit": "multiple", "key": false },
                 { "label": "2024", "value": "2.4", "unit": "multiple", "key": true } ],
      "period": { "from": "2021", "to": "2025" },
      "source": "cvm_annual",
      "note": null
    },
    {
      "criterion": "segment", "state": "met", "reason": null, "value": null, "unit": null,
      "limits": null, "facts": [], "period": null, "source": "person",
      "note": null, "grade": "perennial", "grade_scope": "sector",
      "sector": "Financeiro", "subsector": "Intermediários Financeiros", "segment": "Bancos",
      "segment_key": "Financeiro|Intermediários Financeiros|Bancos"
    }
  ],
  "computed_at": "2026-12-22T21:00:00Z"
}
```

`period` e `source` têm a forma da evidência das respostas automáticas
([respostas-automaticas.md](respostas-automaticas.md)); fontes: `cvm_annual`,
`b3_governance` (nível de governança), `cvm_reference_form` (o tag along declarado
no Formulário de Referência), `cvm_fund_monthly`, `cvm_fund_quarterly` e `person`.

`value`: no lucro, os anos com lucro na janela; na dívida, o maior valor; no tag
along, o percentual; na alavancagem, a conta sem "outros a pagar".

`facts` (`value` é texto decimal, ou `null` sem o número):

| Critério | `label` | `unit` |
|---|---|---|
| `profit` | um por exercício da janela (`"2016"`): o lucro dos controladores | `brl` |
| `debt` | um por exercício da janela; `key` no que decide | `multiple` |
| `tag_along` | `governance` (`novo_mercado`, `level_2`, `level_1`, `basic`) e `share_type` (`common`, `preferred`, `unit`) | `text` |
| `tag_along`, só PN e unit fora do Novo Mercado e do Nível 2 | `declared`: o percentual declarado, como veio (`"300"`) | `percent` |
| | `governance_report`: a resposta do informe (`yes`, `partially`, `no`, `not_read`) | `text` |
| | `itag`: a lista da B3 (`listed`, `not_listed`, `not_read`) | `text` |
| `vacancy` | `vacancy` | `percent` |
| `properties` | `properties` | `count` |
| `leverage` | `without_other_payables`, `with_other_payables` e `other_payables` | `percent`, `percent`, `brl` |

**Tag along de PN e unit.** Os três fatos do declarado vêm sempre juntos, depois de
`governance` e `share_type`, e só neles aparece `date` (`AAAA-MM-DD`), o dia de cada
leitura; em todos os outros fatos o campo não vem. Sem a leitura, `date` também não
vem:

```json
{ "criterion": "tag_along", "state": "caution", "reason": null,
  "value": 80, "unit": "percent", "limits": { "met": 100, "caution": 80 },
  "facts": [
    { "label": "governance", "value": "level_1", "unit": "text", "key": false },
    { "label": "share_type", "value": "preferred", "unit": "text", "key": false },
    { "label": "declared", "value": "80", "unit": "percent", "key": true, "date": "2022-11-10" },
    { "label": "governance_report", "value": "partially", "unit": "text", "key": false, "date": "2026-07-29" },
    { "label": "itag", "value": "not_listed", "unit": "text", "key": false, "date": "2026-12-22" }
  ],
  "period": { "from": "2022-11-10", "to": "2022-11-10" },
  "source": "cvm_reference_form", "note": null }
```

| Fato | `value` | `date` |
|---|---|---|
| `declared` | o percentual, ou `null` sem linha no formulário ou com o formulário ainda não lido (`reason` diz qual) | a entrega, na CVM, da versão do formulário que valeu |
| `governance_report` | a resposta; `not_read` (sem `date`) com o informe ainda não lido; `null` sem informe (sem `date`) ou com o informe entregue sem a resposta (com `date`) | a entrega do informe na CVM |
| `itag` | `listed` (está), `not_listed` (não está) ou `not_read` (não há lista de menos de uma semana; **não** quer dizer que não está) | a data da carteira da B3; no `not_read`, a da última lista lida, se houve |

`value` do critério é o que valeu (100 quando o declarado passa de 100). Com o
declarado, `key` é dele, `source` é `cvm_reference_form` e `period` é a entrega do
formulário, também quando o critério fica sem dado (`tag_along_conflict`,
`no_governance_report`, `tag_along_not_read` por causa do informe): o número existe,
falta a confirmação. Sem o declarado (`no_tag_along_data`, `tag_along_not_read` por
causa do formulário), `key`, `source` e `period` são os do nível de governança.

O critério `profit` tem dois pares de limites e o tempo em bolsa:

```json
{ "criterion": "profit", "state": "met", "value": 10, "unit": "years",
  "limits": { "met": 10, "caution": 8, "listed_met": 10, "listed_caution": 5 },
  "listed_years": 28, "listed_since": "1998-04-20" }
```

`listed_years` e `listed_since` são `null` sem a data. `value` é `null` quando o
critério fica sem dado. Os `facts` do critério que não se aplica vêm vazios.

O critério `segment` de um FII tem `sector` e `subsector` nulos, `segment` como o
administrador declara (ou `null`), `segment_key` (`"Logística"` ou `"none"`) e
`grade_scope` `fund_segment` ou `asset`. Na empresa que a B3 não classifica, os
quatro são nulos e só a nota do ativo vale.

`reason` do critério (lista fechada):

| Código | Estado | Quando |
|---|---|---|
| `insufficient_history` | `missing` | menos exercícios que o preciso para decidir |
| `stale_data` | `missing` | a companhia parou de entregar |
| `missing_figure` | `missing` | falta o número de um exercício, e ele pode mudar a resposta |
| `no_listing_date` | `missing` | sem data de início em bolsa, e ela pode mudar a resposta |
| `no_governance_data` | `missing` | o papel não está na série da B3 |
| `no_tag_along_data` | `missing` | PN ou unit fora do Novo Mercado e do Nível 2, sem o percentual no Formulário de Referência de 2022 |
| `tag_along_conflict` | `missing` | o percentual declarado em 2022 e o que se leu depois (informe de governança, lista da B3) não combinam |
| `no_governance_report` | `missing` | há o percentual declarado, mas nenhum informe de governança recente responde à prática 1.5.1 |
| `tag_along_not_read` | `missing` | o Prumo ainda não leu o Formulário de Referência de 2022, ou leu e ainda não leu os informes de governança |
| `segment_not_graded` | `missing` | sem a nota da pessoa |
| `debt_may_be_elsewhere` | `missing` | "outros a pagar" muda o estado da alavancagem |
| `no_quarterly_report` | `missing` | sem informe trimestral recente |
| `no_properties` | `missing` | o informe trimestral não traz imóvel (na vacância, nenhum para renda) |
| `implausible` | `missing` | preenchimento fora do possível |
| `no_monthly_report` | `missing` | sem informe mensal recente com o balanço |
| `no_net_assets` | `missing` | o balanço não traz o patrimônio |
| `financial_template` | `not_applicable` | banco ou seguradora |
| `holding` | `not_applicable` | holding |

`note` (código, a tela escreve): `legal_minimum` (tag along pelo mínimo da lei),
`recently_listed` (o estado saiu pelo tempo em bolsa), `negative_ebitda` (o ano
que decide tem EBITDA zero ou negativo; o `value` do fato dele é `null`) e
`other_payables` (há valor em "outros a pagar", e o estado é o mesmo com ele).

**Rastreador** (`POST /api/v1/market/screen`): `criteria.seals`, uma lista de
níveis (`["all_met", "caveat"]`, com `none` entre os que valem; vazia ou ausente:
sem filtro). Cada linha traz
`seal: { "level", "reason", "counts", "states": { "profit": "met", … } }`, e
`facets.seals` conta os papéis de cada nível no universo pedido, sem os outros
filtros: `{ "all_met": 41, "caveat": 63, "attention": 88, "not_met": 97,
"incomplete": 84, "none": 12 }`, sempre com os seis (zero incluso), somando
`facets.universe`. `seal` é `null` fora do Rastreador (seguidos e página do ativo
usam `/seals`). Não há ordem por selo: `sort: "seal"` é 422, como qualquer nome
que não existe. A lista salva guarda `seals` como os outros critérios.

## Assistente (MCP)

- `get_seal` (leitura): o selo de 1 a 20 ativos, com critérios e fontes; sem
  símbolos, os limites e as notas da pessoa e o catálogo de segmentos.
- `set_seal` (escrita): limites e notas, a mesma regra do `PATCH`, com histórico
  e Desfazer. A nota é da pessoa: o assistente não propõe.
- `screen_assets` aceita `seals`, e cada linha traz o nível.
