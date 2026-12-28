# Movimento do preço

De quantos negócios e de quanto volume saiu o preço de um papel num pregão, e se o dia
foi fora do comum **para ele**. O fechamento é o preço de um negócio só: uma queda de 8%
pode ser o último de 14 negócios ou o resultado de 8 mil. A B3 publica o bastante para
separar os dois, e é isso que a leitura faz.

**Informa, não prevê e não recomenda.** A leitura descreve o que aconteceu. A pesquisa que
escreveu a regra procurou o que vem depois em cada leitura e não achou volta que se possa
prever ([a prova](#a-prova)). "Euforia" e "Pânico" são nomes de alta e de queda com muito
volume, não juízo sobre o preço. Nada daqui entra na nota, no aporte ou na cesta.

Código: a conta pura em `backend/src/domain/movement.rs` (e submódulos); a tarefa em
`backend/src/movement.rs`; o banco em `backend/src/store/movement.rs` e na migração
`0093_movement.sql`; as rotas em `backend/src/http/movement.rs` (e submódulos)
([contrato](api.md#movimentos)); o assistente em `backend/src/mcp/movement.rs`
([mcp.md](mcp.md#movimentos)). As notícias e os comunicados perto de um pregão estão em
[agenda.md](agenda.md#9-o-que-saiu-perto-de-um-pregão).

## Fonte

Só o que o Prumo já guarda; a tarefa não vai à rede.

| Dado | De onde vem |
|---|---|
| fechamento, preço médio, negócios, quantidade e volume | a série histórica da B3 (`b3_history_quotes`, [mercado.md](mercado.md#histórico-desde-1995)) |
| desdobramento, grupamento, bonificação e provento | os do [ajuste do histórico](mercado.md#o-ajuste), pela mesma função (`domain::b3_history::session_steps`) |
| setor | o do Rastreador: a classificação da B3 na ação, o tipo pelo balanço no FII |
| títulos emitidos | o total da página do emissor na B3, dividido entre ON e PN pelo capital que a CVM publica; no FII, as cotas da B3 |

**Quem tem leitura**: ações e units, num grupo; FIIs, em outro. ETF e BDR não têm, porque
seguem um preço de fora. **Fiagro também não**: pelo código da pesquisa ele entraria com
os FIIs, mas não havia nenhum Fiagro nos dados da prova, e a regra só vale onde foi
provada. Mudar isso é uma linha (`Group::of`) depois de uma prova com Fiagros.

## A conta do dia

Por papel e por pregão, só com o que se sabia até ele.

1. **Variação**: o retorno de quem tinha o papel, do último negócio até o fechamento, já
   sem o provento e o evento em ações que entraram na abertura.
2. **Mercado do dia**: a mediana das variações do grupo, entre os papéis que costumam ter
   100 negócios ou mais (com menos de 10 desses, entre todos; com menos de 5, zero).
   Mediana e não índice: o índice que pesa pelo tamanho conta o que fez meia dúzia de papéis
   grandes.
3. **Além do mercado**: a variação menos a do mercado.
4. **Oscilação normal**: 1,2533 × a média do que o papel andou além do mercado, sem sinal,
   nos 60 pregões anteriores. Precisa de 30 dias válidos: negociou no dia e na véspera, sem
   quebra.
5. **Vezes o que costuma**: além do mercado ÷ oscilação normal. **Fora do comum é 2 ou
   mais.**
6. **O preço médio foi junto?** (variação pelo preço médio − mercado) ÷ além do mercado.
   Perto de 1, o dinheiro do dia trocou de mãos perto do fechamento; perto de 0, só o
   fechamento andou.
7. **Volume**: o do dia ÷ a mediana dos 60 pregões anteriores, com zero no dia sem negócio.

| Leitura | Código | Quando |
|---|---|---|
| Euforia | `euphoria` | como Com lastro, volume de 3 vezes o normal ou mais, e **subiu** |
| Pânico | `panic` | o mesmo, e **caiu** |
| Com lastro | `backed` | fora do comum, 100 negócios ou mais, e o preço médio mostra 25% ou mais do movimento |
| Poucos negócios | `few_trades` | fora do comum, de 20 a 99 negócios, com o preço médio junto |
| Preço frágil | `fragile` | fora do comum, com menos de 20 negócios **ou** o preço médio longe (menos de 25%) |
| Com o mercado | `with_market` | dia comum, mas andou 2 oscilações normais ou mais, e o mercado explica metade ou mais |
| Dia comum | `common` | o resto |
| Sem leitura | `no_reading` | negociou e falta base para comparar |
| Não negociou | `no_trade` | nenhum negócio no pregão |

Toda fronteira é "maior ou igual". As janelas e as fronteiras são as da pesquisa: mudar
uma pede prova nova.

**Duas etapas.** A regra da pesquisa dá uma **classe** (`domain::movement::Class`, gravada em
`movement_days.class`), com o lado medido **contra o mercado**. A tela mostra a **leitura**
(`Reading`), com o lado do **fechamento**. No dia em que o mercado cai 10%, o papel que cai 4%
ficou "acima" e a pesquisa o chamaria de euforia; quem olha a tela vê uma queda. De
outubro a dezembro de 2026, 111 dos 774 dias de euforia e pânico da classe tinham o lado
trocado. A troca é uma só: euforia só com alta e pânico só com queda; o resto vira Com lastro.
A outra leitura que a classe não tem é Com o mercado, tirada do dia comum. A comparação com
a pesquisa é sempre sobre a classe.

**Sem leitura**, com o motivo:

| Motivo | Código |
|---|---|
| Não negociou no pregão anterior: a variação de um dia não existe | `no_prior_trade` |
| Menos de 30 dias válidos nos 60, ou menos de 60 pregões antes | `short_history` |
| Evento que o Prumo não ajusta (cisão, incorporação), evento grande que o preço nega, provento acima de metade do preço, ou o preço mais que dobrou ou caiu a menos da metade | `corporate_event` |
| Em mais da metade dos pregões não negocia: o volume normal é zero | `zero_normal_volume` |

**A parte dos títulos emitidos** que trocou de mãos vai ao lado, e não entra na leitura:
na pesquisa ela não separou nada que o número de negócios já não separasse. A unit não
tem o número (é um pacote de ações), nem a PNA e a PNB (a CVM soma as preferenciais).

### Os 5 e os 20 pregões

A mesma pergunta para a queda ou a alta feita aos poucos: o que o papel andou além do
mercado no período ÷ (a oscilação normal no começo dele × √pregões). Sai do comum com 2 ou
mais. No período não há Euforia nem Pânico. Fica sem número quando houve quebra no meio
(`corporate_event`), quando o papel negociou em menos de 60% dos pregões (`few_sessions`)
ou sem história antes do começo (`short_history`).

### O mercado e o setor

De cada grupo e de cada setor, por pregão: a mediana das variações (no setor, com 5 papéis
ou mais), a mediana do volume de cada papel contra o normal dele, quantos papéis saíram do
comum para cima e para baixo, e as altas e quedas fortes: 2 oscilações normais ou mais com o
dobro do volume, entre os papéis com 100 negócios ou mais. As fortes **não** descontam o
mercado; a Euforia desconta.

As duas medianas saem só dos papéis com 100 negócios ou mais num dia comum, quando há dez
deles; senão, de todos. O volume não é a soma em reais do setor: em 22/12/2026 um negócio só,
de R$ 325 milhões, num fundo que quase não negocia, fazia os FIIs híbridos parecerem com 16
vezes o volume normal.

### O contador de negócios da B3

O número de negócios da COTAHIST tem cinco dígitos: acima de 99.999 recomeça do zero, e o
papel mais negociado do dia aparece com 15 negócios. A volta se desfaz pelo costume do
próprio papel (`domain::movement::trade_count`): volume acima de R$ 200 milhões, valor por
negócio acima de 1,8 vez o costume **e** costume de 10 mil negócios ou mais; o número de
voltas é o que deixa o dia mais perto do esperado para o volume dele.

É mais exigente que o desenrolar usado na prova da pesquisa, que não pedia o costume: ele
inventava 100 mil negócios em FIIs de 40 por dia quando saía um bloco grande.

## O pregão de hoje

A leitura precisa do número de negócios e do preço médio, que só vêm no arquivo da B3, à
noite. Durante o pregão, e até o arquivo chegar, a página do ativo mostra o que há ao vivo:
o preço, a variação e quantos **títulos** já negociaram, ao lado de um dia inteiro comum.
Sem nome de leitura.

A variação desconta o provento e o evento em ações que entraram hoje, pelo mesmo ajuste
dos outros dias: sem isso, todo FII "cairia" no dia em que fica sem o rendimento. O
Prumo não diz se o volume está alto para a hora: falta a curva do volume ao longo do dia.

## As maiores altas e baixas

`GET /market/movers` (`backend/src/http/movement/movers.rs`;
[contrato](api.md#get-apiv1marketmoverslimit3min_normal_volume1000000)) escolhe, do
último pregão com leitura, os papéis que mais subiram e os que mais caíram, ações, units
e FIIs juntos. Não há conta nova: a variação, o volume normal e o `session_state` são os
desta página.

O corte é pelo **volume normal** do papel (a mediana dos pregões de antes), e não pelo do
dia. Sem corte, a lista seria de papéis em que um negócio só muda o preço, que é o que a
leitura chama de Poucos negócios. Pelo volume do dia, entraria o papel parado que teve um
dia agitado, e sairia o papel grande num dia fraco. O padrão é de R$ 1 milhão por pregão.
Quem não negociou fica fora, porque a variação dele é de outro dia. A lista mostra o que
aconteceu, não o que comprar ou vender.

## A tarefa

`MovementService` (`backend/src/movement.rs`) lê 210 pregões, faz a conta e grava os
últimos 60. Os 150 a mais são o alcance da conta: com eles, o dia mais velho dos 60 sai
igual ao que sairia do histórico inteiro.

- **Quando**: a cada 10 minutos ela compara a impressão do dado (os pregões da janela e os
  eventos e proventos com data neles). Pregão novo: refaz na volta seguinte. Evento ou
  provento descoberto ou corrigido: refaz também, no máximo uma vez por hora, porque os
  emissores são relidos o dia inteiro. Conta de versão nova (`RULE_VERSION`): refaz na
  subida, e a réplica da versão anterior não desfaz.
- **Uma réplica por vez** (`job_leases`), com a conexão única das tarefas.
- **Refaz tudo e grava só o que mudou.** O mercado do dia é a mediana de todos: um evento
  num papel pode mudar os outros. O dia que faltou entra sozinho; o que passou dos 60 sai.
- **Numa transação**: as telas leem a rodada anterior até a nova fechar.
- **Primeira leitura**: com 61 pregões no histórico. Antes, a API diz quantos já há.

Tabelas: `movement_papers` (o papel e o normal dele para o próximo pregão),
`movement_days` (um pregão de um papel), `movement_crowds` (um pregão de um grupo ou setor)
e `movement_runs` (a rodada).

### Quanto custa

Medido em 23/12/2026 com a bolsa de verdade (os 210 pregões até 21/12/2026, 866 papéis),
binário de produção, Postgres 17 no Docker e uma conexão
(`backend/tests/movement_load.rs`, fora da suíte). Cada volta num processo só dela, que
parado ocupa 13,6 MiB:

| Volta | Tempo | Pico de memória | Dias de papel escritos |
|---|---|---|---|
| primeira carga | 6,0 s | 35,5 MiB | 51.286 |
| nada mudou | 0,02 s | 13,8 MiB | 0 |
| pregão novo | 5,4 s | 35,1 MiB | 867 (um por papel) |
| refeita com o mesmo dado | 5,5 s | 35,4 MiB | 0 |

São 22 MiB a mais num pod de 192. No banco, 31 MiB para os 60 pregões, e não cresce. Os
pregões e os eventos são lidos em lotes de 50 papéis e os dias saem em lotes de 10. No
servidor, com outro disco e outra CPU, o tempo muda; a memória não deve mudar. No fim, a
classe dos 36.854 dias que a pesquisa também tem é conferida com a dela: nenhuma
diferente.

## A prova

A pesquisa congelou a regra, as previsões e o juiz antes de abrir 2024 a 2026. Do resultado:

- O movimento com menos de 20 negócios, ou de fechamento longe do preço médio, perde cerca
  de um quinto do tamanho já no preço médio do pregão seguinte (21% nas ações, 26% nos
  FIIs); com lastro, 0% nas ações e 6% nos FIIs. É o último negócio longe dos outros, não o
  valor indo e voltando.
- Medido pelo preço médio e pulando um dia, não há volta em nenhuma leitura (32 testes). A
  queda de 10% ou mais com até 1% dos títulos emitidos, que a intuição diria exagerada,
  continuou caindo em média (118 casos, sinal fraco).

**A conta do Prumo contra a da pesquisa** (`backend/tests/movement_measure.rs`, fora da
suíte: os arquivos dela não entram no repositório), em 637.560 dias de papel, 478.059 deles
de 2024 a 2026:

| Entrada | Classes diferentes |
|---|---|
| o ajuste e o contador da pesquisa | 0 |
| o ajuste do Prumo, com os mesmos eventos | 3 |
| o ajuste do Prumo e o contador restaurado | 3 |

As três, uma a uma: PDGR3 em 28/02/2025 fica sem leitura, porque o grupamento está
registrado com a data trocada e o Prumo quebra ali; CPLE6 no mesmo dia passa de comum a
com lastro, porque a mediana do mercado mudou com os outros papéis; e PDGR3 em
23/05/2025 passa de comum a com lastro, porque aquela quebra saiu da oscilação normal. Os dois
ajustes só discordam em 28 passos: quando o provento e a bonificação têm a mesma data com,
o Prumo conta o provento por ação antiga, e a pesquisa, por ação nova.

## Limites

- **Sem a causa.** A leitura não sabe de oferta de ações, leilão nem bloco: a oferta cai em
  Euforia ou Pânico sem ser; o leilão de fechamento forte vira Preço frágil.
- **Papel que se mexe muito esconde muito.** Em recuperação judicial a oscilação normal é
  enorme, e coisa grande passa por dia comum. A resposta traz `judicial_recovery` para a tela
  avisar.
- **O pior dia pode sair sem leitura**: queda de mais da metade é tratada como quebra.
- **O dia em que tudo cai é comum** para quem caiu junto. Quem mostra isso é o mercado do
  grupo, não a leitura do papel.
- **Papel de centavos**: um centavo pode ser vários por cento.
- **Evento sem registro** abaixo de 2 vezes (uma bonificação de 10% que nenhuma fonte traz)
  aparece como queda. Quando o registro chega, a tarefa refaz os dias.
- **O setor de hoje vale para trás**: a classificação é a atual.
- **A leitura muda** quando um evento ou provento novo muda o ajuste. É a mesma conta com
  dado melhor.
- **Horário da B3**: o "pregão em andamento" vai das 10h às 18h de Brasília, o fechamento mais
  tarde do ano.
