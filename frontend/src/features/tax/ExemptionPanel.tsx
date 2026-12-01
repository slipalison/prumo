import type { TaxMonth, TaxMonths } from "../../api/taxTypes";
import { Panel } from "../../components/Layout";
import { HowToRead } from "../../components/HowToRead";
import { LimitBar } from "../../components/LimitBar";
import { Term } from "../../components/Term";
import { formatPercent } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { reaisText } from "./coverage";
import { DoubtTip } from "./DoubtTip";
import { exemptionTitle, type MeterMonth } from "./taxStory";
import { monthName } from "./taxText";

/** O mês de hoje, se o ano é o de hoje; senão dezembro (que, num ano que passou, já fechou). */
function meterMonth(data: TaxMonths): { month: TaxMonth | undefined; at: MeterMonth } {
  const [todayYear = data.year, todayMonth = 12] = data.today.split("-").map(Number);
  const month = todayYear === data.year ? todayMonth : 12;
  const past = data.year < todayYear;
  return { month: data.months.find((m) => m.month === month), at: { year: data.year, month, past } };
}

/**
 * O isentômetro do mês: o título diz quanto ainda cabe nas vendas de ações
 * sem perder a isenção (ou quanto passou), a barra mostra as vendas contra o
 * limite, no fio de prumo, e a frase embaixo diz o que isso faz com o lucro.
 * Só a venda de ações e units soma aqui; o resto da regra fica no ⓘ.
 */
export function ExemptionPanel({ data }: Readonly<{ data: TaxMonths }>) {
  const money = useMoney();
  const { month, at } = meterMonth(data);
  const stocks = month?.exemptions.find((e) => e.id === "stock_sales");
  const crypto = month?.exemptions.find((e) => e.id === "crypto_sales");
  if (!month || !stocks) return null;
  const name = monthName(month.month);
  const percent = stocks.limit > 0 ? (stocks.sales / stocks.limit) * 100 : 0;
  const cryptoSales = crypto?.sales ?? 0;
  const lucro = at.past ? "foi" : "é";
  const pagou = at.past ? "pagou" : "paga";

  return (
    <Panel
      className="tax-meter"
      title={exemptionTitle(stocks, at, money)}
      subtitle={
        <>
          <Term id="isentometro">Isentômetro</Term>: vendas de ações e units no mês contra o limite de {reaisText(stocks.limit)}
        </>
      }
      info="Só a venda de ações e units soma aqui. ETF, BDR e FII não têm essa isenção. Cripto tem a própria, de 35 mil reais em vendas no mês."
      infoLabel="O que entra no isentômetro"
    >
      <p className="tax-meter__value">
        <span>
          <strong>{money.brl(stocks.sales)}</strong> de {money.brl(stocks.limit)}
        </span>
        <span className="tax-meter__percent">{formatPercent(percent)}</span>
      </p>
      <LimitBar
        current={percent}
        limit={100}
        label={`Vendas de ações em ${name}: ${formatPercent(percent)} do limite de isenção`}
      />
      <p className={stocks.exempt ? "tax-meter__status" : "tax-meter__status tax-meter__over"}>
        {stocks.exempt
          ? <>O lucro das ações em <Term id="day-trade">operação comum</Term> neste mês {lucro} isento.</>
          : `Passou do limite: o lucro das ações neste mês ${pagou} 15%.`}
        {month.doubts.includes("day_trade_in_stock_exemption") && <DoubtTip doubt="day_trade_in_stock_exemption" />}
      </p>
      {cryptoSales > 0 && crypto && (
        <p className="tax-meter__status">
          Cripto tem a própria: {money.brl(cryptoSales)} vendidos de {money.brl(crypto.limit)} no mês.
        </p>
      )}
      <HowToRead
        measures={`Quanto você vendeu em ações e units no mês, contra o limite de ${reaisText(stocks.limit)} em vendas que deixa o lucro dessas vendas isento.`}
        scale="O que conta é o total vendido, não o lucro: até o limite, o lucro das ações em operação comum não paga imposto; passando dele, o lucro do mês inteiro paga 15%."
      />
    </Panel>
  );
}
