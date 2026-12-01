import { useId } from "react";
import { Grid, Panel, StatStrip } from "../../components/Layout";
import { CountUp } from "../../components/CountUp";
import { MoneyInput } from "../../components/MoneyInput";
import { Term } from "../../components/Term";
import { Segmented, type SegmentedOption } from "../../components/Segmented";
import { reserve } from "../../lib/calculators";
import { formatPercent } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { reserveTimeline, reserveTitle } from "./calculatorsStory";
import { DecimalField } from "./Fields";
import { CoverageMeter } from "./ResultMeter";
import { useEditable } from "./useEditable";

/** O gasto mensal com que a calculadora abre, para já mostrar uma resposta. */
const EXAMPLE_EXPENSE = 5000;

const MONTH_CHOICES: SegmentedOption<string>[] = [
  { id: "3", label: "3 meses" },
  { id: "6", label: "6 meses" },
  { id: "12", label: "12 meses" },
];

/**
 * Reserva de emergência: quantos meses de gasto a reserva cobre, quanto isso é
 * em reais, o que falta e em quanto tempo completa. Onde guardar entra como
 * informação neutra (o que costuma importar), sem apontar um produto.
 */
export function ReserveCalculator() {
  const money = useMoney();
  const ids = { expense: useId(), saved: useId(), saving: useId() };
  // Um gasto de exemplo, como a renda de exemplo da calculadora de renda: a página abre respondendo, e o campo é da pessoa.
  const [expense, setExpense] = useEditable(EXAMPLE_EXPENSE);
  const [saved, setSaved] = useEditable(0);
  const [saving, setSaving] = useEditable(0);
  const [months, setMonths] = useEditable(6);

  const result = reserve({ monthlyExpense: expense, months, saved, monthlySaving: saving });
  const timeline = reserveTimeline(result, saving, money);
  const choice = String(months);
  const options = MONTH_CHOICES.some((c) => c.id === choice) ? MONTH_CHOICES : [...MONTH_CHOICES, { id: choice, label: `${months} meses` }];

  return (
    <Grid cols="main-aside" alignStart className="calc-grid">
      <Panel
        title={reserveTitle(months, result, money)}
        subtitle="Gasto por mês × meses de gasto, com o que você já guardou; sem rendimento"
        info="Meta = gasto mensal × meses. Falta = meta − o que já guardou. O tempo para completar é o que falta ÷ o que você separa por mês, sem rendimento (que só encurtaria)."
        infoLabel="Como a conta é feita"
        className="calc-result"
      >
        <StatStrip
          inset
          items={[
            { label: "Meta da reserva", value: <CountUp value={result.target} />, tone: "gold" },
            { label: "Já guardado", value: <CountUp value={saved} />, detail: `${formatPercent(result.covered * 100, 0)} da meta` },
            { label: "Falta", value: <CountUp value={result.missing} /> },
          ]}
        />
        <CoverageMeter covered={result.covered} />
        {timeline && <p>{timeline}</p>}
        <section className="calc-note" aria-label="Onde a reserva costuma ficar">
          <h3 className="calc-note__title">Onde guardar: o que costuma importar</h3>
          <ul>
            <li>
              <strong>Liquidez:</strong> poder resgatar no mesmo dia ou no dia útil seguinte, sem multa nem prazo.
            </li>
            <li>
              <strong>Risco de perda:</strong> baixo, porque o dinheiro é para uma urgência, não para esperar a cotação voltar.
            </li>
            <li>
              <strong>Rendimento:</strong> o que acompanha a taxa básica de juros (o <Term id="cdi">CDI</Term> ou a <Term id="selic" trailing=")">Selic</Term> é o que a reserva costuma buscar.
            </li>
          </ul>
          <p className="field__hint">
            Instrumentos que costumam reunir isso: o Tesouro Selic, o <Term id="cdb-lci">CDB</Term> com <Term id="liquidez">liquidez diária</Term> e o fundo DI ou a conta remunerada. Informação, não
            recomendação: compare as taxas e as condições de cada um.
          </p>
        </section>
      </Panel>
      <Panel title="Premissas" subtitle="Troque à vontade; o resultado acompanha" compact>
        <div className="calc-form">
          <MoneyInput id={ids.expense} label="Gasto por mês" value={expense} onChange={setExpense} />
          <div className="field">
            <span className="field__label">Meses de gasto que a reserva cobre</span>
            <Segmented label="Meses de gasto da reserva" options={options} value={choice} onChange={(next) => setMonths(Number(next))} />
            <span className="field__hint">
              3 a 6 meses é a referência comum de quem tem renda fixa; 6 a 12, de quem tem renda variável. Não é regra.
            </span>
          </div>
          <DecimalField
            label="Outro número de meses"
            value={months}
            onChange={(value) => setMonths(Math.max(1, Math.round(value)))}
            suffix="meses"
            digits={0}
            min={1}
            max={60}
          />
          <MoneyInput id={ids.saved} label="O que já guardou para isso" value={saved} onChange={setSaved} />
          <MoneyInput id={ids.saving} label="Quanto separa por mês" value={saving} onChange={setSaving} />
        </div>
      </Panel>
    </Grid>
  );
}
