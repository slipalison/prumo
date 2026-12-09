import { useId, useState } from "react";
import { useMagicNumberInputs } from "../../api/news";
import { Grid, Panel, StatStrip } from "../../components/Layout";
import { CountUp } from "../../components/CountUp";
import { MoneyInput } from "../../components/MoneyInput";
import { Term } from "../../components/Term";
import { QuantityInput } from "../../components/QuantityInput";
import { Skeleton } from "../../components/Skeleton";
import { magicNumber } from "../../lib/calculators";
import { isoDay } from "../../lib/dates";
import { useMoney } from "../../lib/privacy";
import { magicFact, magicTitle } from "./calculatorsStory";
import { DecimalField } from "./Fields";
import { CoverageMeter } from "./ResultMeter";

/** O que a pessoa trocou à mão; `null` = o que veio do servidor (ou zero, se digitando tudo). */
type Edits = { price: number | null; monthlyYield: number | null; owned: number | null };

const NO_EDITS: Edits = { price: null, monthlyYield: null, owned: null };

/** O número mágico é uma contagem de cotas: inteiro, sem casas, enquanto conta. */
const integerText = (value: number) => String(Math.round(value));

/**
 * Número mágico de FII: quantas cotas fazem o rendimento de um mês comprar uma
 * cota nova (`⌈preço ÷ último rendimento por cota⌉`). Escolhe um FII da carteira
 * (preço, rendimento e cotas já preenchidos) ou digita os valores; tudo editável.
 * Abre no primeiro FII da carteira, para a calculadora nunca abrir vazia
 * (revisão do designer, P15); sem FII, abre para digitar.
 * É uma conta, não um conselho: a frase diz quantas cotas faltam, nunca o que fazer.
 */
export function MagicNumberCalculator({ funds }: Readonly<{ funds: readonly string[] }>) {
  const money = useMoney();
  const ids = { fund: useId(), price: useId(), owned: useId() };
  // `null` até a pessoa escolher: vale o primeiro FII da carteira (a lista chega depois da tela).
  const [picked, setPicked] = useState<string | null>(null);
  const symbol = picked ?? funds[0] ?? "";
  const [edits, setEdits] = useState<Edits>(NO_EDITS);
  const inputs = useMagicNumberInputs(symbol || null);
  const source = inputs.data;

  const price = edits.price ?? source?.price ?? 0;
  const monthlyYield = edits.monthlyYield ?? source?.last_yield ?? 0;
  const owned = edits.owned ?? source?.owned ?? 0;
  const result = magicNumber(price, monthlyYield, owned);

  // Trocar de fundo larga o que foi editado: os valores do outro fundo não valem neste.
  const choose = (next: string) => {
    setPicked(next);
    setEdits(NO_EDITS);
  };

  return (
    <Grid cols="main-aside" alignStart className="calc-grid">
      <Panel
        title={magicTitle(symbol || null, result)}
        subtitle={
          <>
            <Term id="numero-magico">Número mágico</Term> com o preço e o rendimento ao lado; os dois mudam de mês a mês
          </>
        }
        info="Número mágico = o preço da cota ÷ o rendimento por cota de um mês, arredondado para cima: com tantas cotas, o rendimento de um mês paga uma cota nova. Usa o último rendimento (bruto) e o preço que você vê aqui; os dois mudam todo mês."
        infoLabel="Como a conta é feita"
        className="calc-result"
      >
        {result ? (
          <>
            <StatStrip
              inset
              items={[
                { label: "Número mágico", value: <CountUp value={result.needed} format={integerText} />, detail: "cotas", tone: "gold" },
                { label: "Você tem", value: <CountUp value={owned} format={(n) => money.quantity(n, false)} />, detail: "cotas" },
                {
                  label: "Faltam",
                  value: result.missing === null ? "—" : <CountUp value={result.missing} format={(n) => money.quantity(n, false)} />,
                  detail: "cotas",
                },
                { label: "Custo das que faltam", value: result.cost === null ? "—" : <CountUp value={result.cost} />, detail: "ao preço informado" },
              ]}
            />
            <CoverageMeter covered={result.needed > 0 ? owned / result.needed : 0} />
            <p>{magicFact(result, money)}</p>
          </>
        ) : (
          <p className="field__hint">Preencha o preço da cota e o rendimento por cota (maiores que zero).</p>
        )}
      </Panel>
      <Panel title="Premissas" subtitle="Troque à vontade; o resultado acompanha" compact>
        <div className="calc-form">
          <div className="field">
            <label htmlFor={ids.fund} className="field__label">
              Fundo
            </label>
            <select id={ids.fund} className="text-input" value={symbol} onChange={(event) => choose(event.target.value)}>
              <option value="">Digitar os valores</option>
              {funds.map((fund) => (
                <option key={fund} value={fund}>
                  {fund}
                </option>
              ))}
            </select>
          </div>
          {symbol && inputs.isPending && <Skeleton height={48} radius={14} />}
          {symbol && inputs.isError && (
            <p className="field__hint">Não consegui carregar o preço e o rendimento de {symbol}: digite os valores.</p>
          )}
          <MoneyInput id={ids.price} label="Preço da cota" value={price} onChange={(value) => setEdits({ ...edits, price: value })} />
          <DecimalField
            label="Último rendimento por cota"
            value={monthlyYield}
            onChange={(value) => setEdits({ ...edits, monthlyYield: value })}
            money
            digits={4}
            min={0}
            max={1000}
            hint={
              source?.last_yield_ex_date && edits.monthlyYield === null
                ? `O último do histórico, com data ex em ${isoDay(source.last_yield_ex_date, true)} (bruto, por cota). Troque se quiser outro mês.`
                : "Por cota, bruto, em reais."
            }
          />
          <QuantityInput id={ids.owned} label="Cotas que você tem" value={owned} onChange={(value) => setEdits({ ...edits, owned: value })} />
        </div>
      </Panel>
    </Grid>
  );
}
