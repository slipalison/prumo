# Painel da Carteira

O que a faixa do topo da Carteira conta do mês e do dia, a composição
(recolhida no fim da tela) e as altas e baixas de hoje (abertas no topo da
coluna ao lado das classes). Informa o que aconteceu; não recomenda nada.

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
  na resposta, mas **saíram da Carteira** (decisão do dono): estão na Renda e no
  histórico de aportes.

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

## Resultado do dia e altas e baixas de hoje (`GET /portfolio/day-reference`)

O servidor devolve, por ativo cotado, o **fechamento anterior**: o preço na
última foto diária anterior ao dia da cotação (fim de semana: cotação de sexta
mede contra quinta). Sem referência: ativo por valor, preço manual, foto a mais
de 7 dias da cotação ou cotação com mais de 5 dias.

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

- **Resultado do dia** (cartão na faixa do topo, ao lado do Patrimônio): a soma
  dos ativos medidos, em reais, e em % sobre a soma das bases (duas casas).
  Diz contra qual fechamento mediu (o mais recente). Com os valores ocultos, o
  real vira máscara e o percentual fica. Sem nenhum ativo medido, "—"; com a
  API fora, o cartão some.
- **Altas e baixas de hoje** (painel aberto no topo da coluna ao lado das
  classes, logo abaixo da distância da meta; o total do dia fica só no cartão): o dia por
  classe (resultado e % sobre a base da classe) e as 5 maiores altas e baixas
  pela **variação do preço** (preço agora ÷ fechamento − 1); filtro por classe. Ativo comprado pela primeira vez no dia
  e ativo vendido inteiro contam no total e na classe, mas não nas listas.

Em ativo no exterior a variação inclui o câmbio (valores em reais).
