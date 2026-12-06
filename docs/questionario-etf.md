# Questionário de ETF

Um ETF não tem lucro, dívida nem margem: perguntar "o ROE está acima de 10%?"
para um fundo de índice não tem resposta. Até esta versão o Prumo escolhia o
questionário **só pela classe** (o ETF da B3 caía em Ações Nacionais com as
perguntas de empresa; o de bitcoin ou de Tesouro ficava sem questionário). Agora
o questionário depende do **ativo**; a classe continua decidindo meta, mercado e
imposto.

Código: o domínio em `backend/src/domain/questionnaire.rs` (identidade,
`checklist_for`, limiares em `limits`), as perguntas padrão em
`backend/src/domain/defaults.rs`, as regras automáticas de ETF em
`backend/src/domain/auto_answers/etf.rs`, a identidade de cada ativo em
`backend/src/questionnaire.rs`, a tarefa que lê a lista da B3 e o tipo do Yahoo
em `backend/src/etf.rs`, as rotas em `backend/src/http/questionnaire.rs`
(contrato em [api.md](api.md#questionário-do-ativo)); a tela em
`frontend/src/features/etf/`.

## Três camadas

O que o mercado olha num fundo de índice (Morningstar, CFA Institute, BlackRock,
Vanguard, CVM), na ordem que a tela mostra:

1. **O que a regra garante**: fatos iguais para todo ETF do tipo. Ficam **fora
   da nota** (abaixo).
2. **O veículo e o custo**: taxa, distância para o índice, tamanho, idade,
   volume. O núcleo, igual para todo ETF.
3. **O que ele carrega**: a cesta. Um bloco por tipo de índice.

## Qual questionário

`domain::questionnaire::checklist_for(classe, mercado, instrumento, identidade,
escolha, tem_resposta_na_classe)`, na ordem:

1. **A escolha da pessoa vence** (`assets.checklist_choice`, "Trocar tipo"): um
   tipo de ETF, ou o da classe.
2. Não é ETF: o da classe, como sempre (empresas ou imóveis; nenhum em cripto e
   renda fixa).
3. É ETF e **já tem resposta** no questionário da classe: fica nele
   (**congelado**). A nota não muda; a tela avisa e oferece a troca.
4. É ETF sem resposta na classe: o de ETF do tipo que o Prumo sugere.

A identidade (`identify`) usa só o que o Prumo sabe do ativo:

| Mercado | Evidência (`etf.evidence`) | De onde |
|---|---|---|
| B3 | `b3_list` / `b3_list_fixed_income` | a sigla do emissor está na lista de ETFs da B3 (`fundsListedProxy`, `typeFund` ETF ou ETF-RF) |
| B3 | `bdr_code` | BDR (instrumento do IR) com código terminado em 39 ou "DRE" no nome: BDR de ETF |
| B3 | `tax_instrument` | a pessoa (ou o padrão) diz que o instrumento do IR é ETF |
| B3 | `index_fund_name` | o nome diz "fundo de índice" ou "ETF" |
| B3 | `listed_outside_stocks` | papel da B3 na classe Renda Fixa: só pode ser ETF de renda fixa |
| EUA | `yahoo_etf` | o Yahoo diz `instrumentType` = ETF |

Cripto sem papel na B3, Tesouro e preço manual nunca são ETF.

O **tipo sugerido** (`suggested_type`): ETF-RF da lista ou classe Renda Fixa →
renda fixa; classe Cripto → cripto; nas outras, o nome do fundo com palavra de
recorte (dividendos, small, valor, ESG, setor, ouro, dólar…) → setorial; senão,
índice amplo. É só a sugestão: a pessoa confirma ou troca.

## As partes

Cada parte é um checklist editável em Ajustes › Critérios, no grupo **Fundos de
índice (ETF)**. O questionário de um ETF é o núcleo, o bloco do tipo e, quando a
exposição é de fora (classe Ações Internacionais, REITs ou Renda Fixa
Internacional), o complemento internacional. Todas as perguntas têm **Sim =
favorável** (a nota é Sim − Não) e nenhum questionário passa de 12 perguntas.

| Parte (`checklist`) | Perguntas | Regras automáticas |
|---|---|---|
| Núcleo (`etf_core`) | N1 taxa total ≤ 0,30% a.a.; N2 até 1 p.p. atrás do índice em 12 meses; N3 patrimônio > 100 milhões; N4 negocia há ≥ 3 anos; N5 volume médio de 30 pregões > R$ 1 milhão; N6 proventos (acumular ou distribuir) como você quer | `etf_fee_max`, `etf_tracking_12m`, `etf_net_assets_min`, `etf_age_min`, `etf_volume_30d_min` |
| Bloco A, índice amplo (`etf_broad`) | ≥ 50 ativos; maior peso ≤ 20%; 10 maiores ≤ 50% | `etf_holdings_min`, `etf_top_weight_max`, `etf_top10_max` |
| Bloco B, setorial, fator ou tema (`etf_sector`) | razão do recorte em uma frase; índice com ≥ 5 anos de vida real; maior peso ≤ 20%; giro ≤ 50% | `etf_top_weight_max`, `etf_turnover_max` |
| Bloco C, renda fixa (`etf_fixed_income`) | só títulos públicos federais; duration cabe no horizonte; prazo de repactuação > 720 dias; indexador | `etf_government_only` |
| Bloco D, cripto (`etf_crypto`) | à vista, não futuros; custodiante nomeado; um ativo ou cesta | — |
| Internacional: o câmbio (`etf_foreign`) | exposição ao dólar (com ou sem hedge) como você quer | — |
| Internacional: o custo em cascata (`etf_feeder`) | taxa daqui + a do ETF de fora ≤ 0,60% a.a. (só ETF da B3 de índice de fora e BDR) | — |

Totais: ETF da B3 de S&P 500 = 6 + 3 + 2 = 11; ETF americano amplo = 6 + 3 + 1 =
10; ETF de Ibovespa = 9.

### De onde vem cada limiar

| Limiar | Fonte |
|---|---|
| Taxa 0,30%, distância 1 p.p., patrimônio 100 mi, idade 3 anos, 50 ativos, 10 maiores 50%, giro 50%, vida real 5 anos, cascata 0,60% | **Prumo**: padrão sugerido, editável, sem norma por trás. Referências: Morningstar compara custo com a categoria e usa janelas de 1 e 3 anos; justETF sugere € 100 mi; a CVM obriga assembleia acima de 4 p.p. (renda variável) ou 2 p.p. (renda fixa) de distância em 12 meses (Res. CVM 175, Anexo V) |
| Volume R$ 1 milhão | o mesmo limiar da liquidez de FII que o Prumo já usa |
| Maior peso 20% | teto por emissor de fundo de índice na Europa (Diretiva UCITS, art. 53) |
| Repactuação 720 dias | Lei 13.043/2014, art. 2º (IR de 15% acima disso) |

Os limiares estão em `domain::questionnaire::limits`; trocar um pede trocar o
texto padrão (o teste `etf_texts_carry_the_thresholds` confere).

**Decisão do dono em 2026-12-03**, pela calibração dos ETFs da B3
([dados-etf.md](dados-etf.md#calibração-dos-limiares)): a taxa total padrão
passa de 0,50% para **0,30%** ao ano (com 0,50%, 84% dos ETFs passavam; a
mediana é 0,30%), e a distância para o índice **fica em 1 p.p.** atrás. O
padrão vale para quem recebe as perguntas de ETF a partir de agora; quem já
tem a pergunta (ou a editou) mantém a sua. No ETF alimentador, a evidência da
taxa diz que a taxa do fundo de fora não está somada e aponta a pergunta X1
(custo em cascata). A calibração
pela distribuição real dos ETFs da B3 está em
[dados-etf.md](dados-etf.md#calibração-dos-limiares).

## As perguntas padrão chegam uma vez

As perguntas são da pessoa (`checklist_questions`), como as de empresas. Quem
chega depois desta versão já nasce com todas (`users.seeded_checklists`). Quem
já existia recebe as de ETF **uma vez**, no primeiro acesso: um
`array_append` atômico marca a etiqueta `etf`, e só recebe a parte que não tem
pergunta nenhuma. Quem apagar uma pergunta de ETF não a recebe de volta; nada
mexe nas perguntas que já existiam.

## Respostas automáticas

O mesmo desenho de [respostas-automaticas.md](respostas-automaticas.md): a
pessoa vence, a automática conta só na pergunta em branco, a evidência diz
número, período e fonte.

- **N4, idade** (`etf_age_min`): ETF dos EUA pelo primeiro pregão do Yahoo
  (`firstTradeDate` do `chart`); ETF da B3 pela data de constituição do fundo
  no registro da CVM (`source: "cvm_fund_registry"`, a do fundo, nunca a da
  classe), com a mediana dos ETFs da B3 ao lado. Antes da leitura do registro:
  `pending`; na lista sem o CNPJ do detalhe ainda: `etf_data_pending`; sigla fora da lista de ETFs da B3: `not_an_etf`. BDR: sem
  resposta, `no_open_data` (não há data aberta do programa).
- **N5, volume** (`etf_volume_30d_min`): ETF da B3 pela média do volume
  financeiro dos últimos 30 pregões da COTAHIST (BDI 14, guardados em
  `etf_sessions`); BDR pela série de preço e volume em reais; ETF dos EUA pelo
  volume do Yahoo × preço × câmbio do dia (`USDBRL=X`), a conta dos REITs. Menos
  de 30 pregões, ou o mais novo com mais de 10 dias: sem resposta.
- As outras oito (taxa, distância para o índice, patrimônio, nº de ativos,
  maior peso, 10 maiores, giro, só títulos públicos) saem dos dados de ETF
  (`domain::etf_metrics`, fontes e fórmulas em [dados-etf.md](dados-etf.md)):
  registro, carteira (CDA) e balancete da CVM e o preço contra o índice na B3;
  N-CEN, N-PORT e Risk/Return da SEC nos EUA. O BDR não tem esses dados:
  `no_open_data`. `etf_data_pending`: o ativo no questionário de ETF sem
  símbolo e o ETF da lista da B3 cujo CNPJ (o detalhe da B3) ainda não foi
  lido; aí ficam em branco as regras da CVM e a idade.

## O que a regra garante (fora da nota)

No alto da aba Nota, com a fonte e o aviso "não entra na nota":

- **ETF da B3**: não é alavancado nem inverso; pelo menos 95% nos ativos do
  índice; carteira divulgada todo dia; índice de provedor independente, com
  metodologia pública; assembleia se a distância para o índice passar do limite
  (Res. CVM 175, Anexo V). Imposto: 15% no ganho, sem a isenção de R$ 20 mil;
  renda fixa 25/20/15% pelo prazo de repactuação.
- **BDR de ETF**: o mesmo imposto da B3 (Solução de Consulta Cosit 39/2022); a
  garantia é a do país do ETF de baixo.
- **ETF dos EUA**: domiciliado lá, distribui; 30% retidos nos dividendos;
  imposto americano sobre herança acima de US$ 60 mil (IRS).
- **% da carteira emprestada**: no ETF da B3, o emprestado a terceiros na
  carteira mensal da CVM (CDA), com o mês (`questionnaire.lending`); sem a
  carteira, com posição confidencial no mês ou carteira com mais de 150 dias,
  a linha diz que o dado não está no Prumo. Fora da B3: não há dado aberto.

Se essas garantias contassem, todo ETF ganharia 5 pontos contra as ações da
mesma classe sem nenhum critério da pessoa mudar (o ETF de nota 4 iria a 9, e a
fatia dele na classe de 50% para 67%).

## A migração congelada

Ninguém perde a nota:

- O ETF **já respondido** no questionário de empresas fica nele por regra (não
  por dado gravado): `checklist_choice` nulo + resposta na classe + ETF
  reconhecido = congelado. A nota e o aporte não mudam.
- A aba Nota avisa ("É um ETF e tem um questionário próprio…") com **Ver como
  fica** → a prévia (nota, peso e fatia na classe, hoje e depois) → **Confirmar
  a troca** ou **Manter o de empresas** (grava a escolha e o aviso some). Na
  Carteira, um aviso só lista os ETFs que podem trocar.
- As respostas antigas ficam guardadas: voltar ao de empresas traz a nota de
  volta.
- ETF com **nota manual** (o de cripto, por exemplo) mantém a nota; o
  questionário fica oferecido (o tipo e "Trocar tipo" à vista; desligar "Definir
  a nota na mão" mostra as perguntas).
- Teste-guarda: `tests/etf_questionnaire.rs::migrating_keeps_every_score` sobe o
  banco até a 0051, grava ativos de todo caso, aplica a 0052 e confere que toda
  nota antes é igual depois.

A nota e o peso não mudam de regra: Sim − Não, peso nota + 1, negativa fora com
motivo ([alocacao.md](alocacao.md#4-dentro-da-classe-a-nota-vira-peso-e-o-peso-vira-fatia)).
Muda só quais perguntas valem para o ativo.

## A identidade em segundo plano

- A lista de ETFs da B3 é a dos dados de ETF ([dados-etf.md](dados-etf.md)):
  `etf_b3_listing`, os três tipos (ETF, ETF-RF e cripto) lidos 1× por dia,
  trocada inteira só com a lista completa (tipo vazio ou menor que o
  `totalRecords` da B3 não troca). A identificação lê dela; ETF-RF marca
  renda fixa.
- `crate::etf::EtfService` (advisory lock `0x50_52_55_4d_4f_45`, a cada hora):
  o `chart` do Yahoo (`query1.finance.yahoo.com`) dos papéis dos EUA de alguma
  carteira, no máximo 50 por rodada com pausa, guardado por 30 dias em
  `us_instruments` (falha tenta de novo em 6 horas).

Tudo pelo `http_client()`; falha registra o erro e não derruba nada. A
COTAHIST dos ETFs vem do mesmo arquivo que o rastreador já baixa (sem
download novo); o pregão já lido por uma versão anterior é lido de novo uma vez
(`market_sessions.etf_read`).

## Migração e compatibilidade

A 0052 só expande: valores novos no check de `checklist_questions.checklist`,
`assets.checklist_choice` nula, `users.seeded_checklists` com padrão vazio,
`market_sessions.etf_read` com padrão falso e tabelas novas (`b3_etfs`,
`etf_list_state`, `us_instruments`, `etf_sessions`). Nenhum texto de pergunta
vai na migração. A versão anterior sobe sobre o banco novo: ela ignora a
pergunta de checklist que não conhece (leitura tolerante, lançada antes) e não
lê o que é novo. Escolha de questionário que este binário não conhece (de uma
versão mais nova) vira o padrão do Prumo, com um aviso no log.

`b3_etfs` e `etf_list_state` ficaram **sem uso** desde que a lista da B3 passou
a ser uma só (a dos dados de ETF, `etf_b3_listing`): esta versão não lê nem
grava as duas, e nenhuma migração mexe nelas. A versão anterior, se voltar,
continua lendo e gravando nelas (a lista dela). Saem numa contração futura,
quando nenhuma versão no ar as usar.
