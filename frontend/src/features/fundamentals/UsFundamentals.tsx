import type { Figure } from "../../api/fundamentalsTypes";
import type { UsFfo, UsFundamentals } from "../../api/usFundamentalsTypes";
import { HowToRead } from "../../components/HowToRead";
import { Term } from "../../components/Term";
import type { CurrencyMoney } from "../../lib/currency";
import { isoDay } from "../../lib/dates";
import { formatDay, formatMultiple, formatPercent } from "../../lib/format";
import type { Money } from "../../lib/money";
import { Missing } from "./Missing";
import { ffoStory, usSharesNote } from "./usStory";

const percent = (figure: Figure, name: string) =>
  figure.value === null ? <Missing gap={figure.gap} name={name} /> : formatPercent(figure.value * 100);

const times = (figure: Figure, name: string) =>
  figure.value === null ? <Missing gap={figure.gap} name={name} /> : formatMultiple(figure.value, 1);

const amount = (cash: CurrencyMoney, figure: Figure, name: string) =>
  figure.value === null ? <Missing gap={figure.gap} name={name} /> : cash.compact(figure.value);

const perShare = (cash: CurrencyMoney, figure: Figure, name: string) =>
  figure.value === null ? <Missing gap={figure.gap} name={name} /> : cash.perShare(figure.value);

/** As partes do FFO, escritas: o que entrou e o que a empresa não declarou. */
function FfoParts({ ffo, cash }: Readonly<{ ffo: UsFfo; cash: CurrencyMoney }>) {
  const value = (f: Figure) => (f.value === null ? "—" : cash.compact(f.value));
  const optional = (v: number, reported: boolean) => (reported ? cash.compact(v) : "não declarado (zero)");
  return (
    <p className="field__hint">
      <Term id="ffo">FFO</Term> = lucro dos acionistas ordinários {value(ffo.net_income)} + depreciação e amortização{" "}
      {value(ffo.depreciation)} + impairment de imóveis {optional(ffo.impairment, ffo.impairment_reported)} − ganho na venda de imóveis{" "}
      {optional(ffo.gains, ffo.gains_reported)}.
      {ffo.reported !== null && ` A empresa declara FFO de ${cash.compact(ffo.reported)} em extensão própria do XBRL; o número acima é o calculado pela definição da Nareit.`}
    </p>
  );
}

type UsBodyProps = Readonly<{ us: UsFundamentals; cash: CurrencyMoney; money: Money }>;

/** O FFO do REIT, o número principal dele (o P/L engana: a depreciação derruba o lucro). */
export function UsFfoBlock({ us, cash }: Readonly<{ us: UsFundamentals; cash: CurrencyMoney }>) {
  const ffo = us.trailing?.ffo;
  if (!us.reit || !ffo || !us.trailing) return null;
  return (
    <>
      <span className="field__hint">
        <Term id="ffo">FFO</Term> dos 12 meses até {isoDay(us.trailing.period_end, true)} (definição da Nareit)
      </span>
      <dl className="fundamentals__grid">
        <div>
          <dt>
            <Term id="ffo">FFO</Term>
          </dt>
          <dd>{amount(cash, ffo.value, "o FFO")}</dd>
        </div>
        <div>
          <dt>FFO por ação</dt>
          <dd>{perShare(cash, ffo.per_share, "o FFO por ação")}</dd>
        </div>
        <div>
          <dt>
            <Term id="p-ffo">P/FFO</Term>
          </dt>
          <dd>{times(us.market.price_to_ffo, "o P/FFO")}</dd>
        </div>
        <div>
          <dt>Dividendos ÷ FFO</dt>
          <dd>{percent(ffo.dividends_to_ffo, "os dividendos sobre o FFO")}</dd>
        </div>
        <div>
          <dt>
            <Term id="affo">AFFO</Term>
          </dt>
          <dd>{percent(ffo.affo, "o AFFO")}</dd>
        </div>
      </dl>
      <FfoParts ffo={ffo} cash={cash} />
      <HowToRead
        measures="O FFO é o lucro do REIT sem o efeito contábil dos imóveis (a depreciação e o impairment voltam; o ganho de vender imóvel sai)."
        scale="O P/FFO é o múltiplo comparável entre REITs (o P/L engana, porque a depreciação derruba o lucro); dividendos acima de 100% do FFO quer dizer que o REIT pagou mais do que a operação gerou no período."
        yours={ffoStory(ffo, us.market.price_to_ffo)}
      />
    </>
  );
}

/** Os indicadores de mercado e o que a empresa devolveu ao acionista. */
export function UsMarketBlock({ us, cash, money }: UsBodyProps) {
  const market = us.market;
  const trailing = us.trailing;
  const brl = market.market_cap_brl.value;
  const note = usSharesNote(us);
  return (
    <>
      <span className="field__hint">Mercado: o preço do Yahoo × as ações da SEC</span>
      <dl className="fundamentals__grid">
        <div>
          <dt>
            <Term id="valor-mercado">Valor de mercado</Term>
          </dt>
          <dd>
            {amount(cash, market.market_cap, "o valor de mercado")}
            {brl !== null && <span className="fundamentals__rule">≈ {money.compact(brl)}</span>}
          </dd>
        </div>
        <div>
          <dt>
            <Term id="pl">P/L</Term>
            {us.reit ? " (contexto)" : ""}
          </dt>
          <dd>{times(market.price_to_earnings, "o P/L")}</dd>
        </div>
        <div>
          <dt>
            <Term id="pvp">P/VP</Term>
          </dt>
          <dd>
            {times(market.price_to_book, "o P/VP")}
            {us.reit && <span className="fundamentals__rule">patrimônio a custo histórico</span>}
          </dd>
        </div>
        <div>
          <dt>
            <Term id="ev-ebit">EV/EBIT</Term>
          </dt>
          <dd>{times(market.ev_to_ebit, "o EV/EBIT")}</dd>
        </div>
        <div>
          <dt>
            <Term id="dy">DY</Term> 12 meses
          </dt>
          <dd>{percent(market.dividend_yield, "o DY")}</dd>
        </div>
        <div>
          <dt>
            <Term id="shareholder-yield">Shareholder yield</Term>
          </dt>
          <dd>{percent(market.shareholder_yield, "o shareholder yield")}</dd>
        </div>
        <div>
          <dt>
            <Term id="fcf">FCF yield</Term>
          </dt>
          <dd>{percent(market.fcf_yield, "o FCF yield")}</dd>
        </div>
        <div>
          <dt>
            <Term id="fcf">Fluxo de caixa livre</Term>, 12 meses
          </dt>
          <dd>{trailing ? amount(cash, trailing.free_cash_flow, "o fluxo de caixa livre") : <Missing gap="no_filing" name="o fluxo de caixa livre" />}</dd>
        </div>
        <div>
          <dt>Recompra líquida, 12 meses</dt>
          <dd>
            {trailing ? amount(cash, trailing.net_buyback, "a recompra líquida") : <Missing gap="no_filing" name="a recompra líquida" />}
            {trailing && !trailing.stock_issued_reported && trailing.net_buyback.value !== null && (
              <span className="fundamentals__rule">emissão não declarada: recompra bruta</span>
            )}
          </dd>
        </div>
        <div>
          <dt>
            <Term id="lpa">LPA</Term> diluído (reportado)
          </dt>
          <dd>{perShare(cash, us.annual_diluted_eps, "o LPA diluído")}</dd>
        </div>
      </dl>
      {note && <p className="field__hint">{note}</p>}
      {us.reit && (
        <p className="field__hint">
          REIT: o lucro leva a depreciação dos imóveis, então o P/L sai alto e engana; o <Term id="ffo">FFO</Term> e o{" "}
          <Term id="p-ffo">P/FFO</Term> acima são os números de comparação.
        </p>
      )}
    </>
  );
}

/** O aviso de dado velho: a leitura falhou ou foi desligada, e o número é o da última leitura. */
export function UsStaleNotice({ us }: Readonly<{ us: UsFundamentals }>) {
  if (!us.stale && !us.disabled_reason) return null;
  const when = us.synced_at ? ` de ${formatDay(us.synced_at)}` : "";
  return <p className="inline-notice">A última leitura da SEC não deu certo: os números são os da leitura{when}.</p>;
}
