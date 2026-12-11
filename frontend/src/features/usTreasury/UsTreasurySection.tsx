import { useId, useRef } from "react";
import { useAssetTreasury } from "../../api/usTreasury";
import type { AssetTreasury, TreasuryCoupon } from "../../api/usTreasuryTypes";
import { HowToRead } from "../../components/HowToRead";
import { StatStrip, type Stat } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { SortBar } from "../../components/SortBar";
import { Term } from "../../components/Term";
import { isoDay } from "../../lib/dates";
import { formatUSD } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { orderKey } from "../../lib/sort";
import { useReorderGlide } from "../../lib/useReorderGlide";
import { useSort, useStableOrder } from "../../lib/useSort";
import { COUPONS_SORT } from "./couponsSort";
import {
  couponText,
  KIND_HINT,
  KIND_LABEL,
  principalText,
  priceText,
  rateReading,
  rateText,
  ratioSourceText,
  ratioText,
  sourceText,
  treasuryHeadline,
  yearsText,
} from "./usTreasuryStory";
import "./usTreasury.css";

const RATES_MEASURES =
  "O YTM é a taxa ao ano que iguala o preço de hoje aos cupons e ao principal que faltam; a duration diz quanto o preço muda quando a taxa de juros muda.";
const RATES_SCALE =
  "YTM maior quer dizer preço mais baixo para o mesmo fluxo. Duration de 4 anos: 1 ponto percentual a mais na taxa tira perto de 4% do preço, e 1 a menos põe perto de 4%.";

/**
 * A linha discreta de quando o index ratio do dia veio da regra do Tesouro
 * (o oficial ainda não saiu), com as siglas explicadas no lugar.
 */
export function RatioSource({ text }: Readonly<{ text: string | null }>) {
  if (text === null) return null;
  const [before, after] = text.split("CPI-U");
  return (
    <p className="field__hint">
      {before}
      <Term id="cpi-u">CPI-U</Term>
      {after}
    </p>
  );
}

/** Os números do título: o preço por US$ 100 de face e as taxas. */
function priceStats(data: AssetTreasury): Stat[] {
  const v = data.valuation;
  if (!v) return [];
  const tips = data.security.kind === "tips";
  const stats: Stat[] = [
    { id: "clean", label: "Preço limpo", value: priceText(v.clean), detail: "por US$ 100 de face" },
    { id: "accrued", label: "Juros acumulados", value: priceText(v.accrued), detail: "desde o último cupom" },
    { id: "dirty", label: "Preço sujo", value: priceText(v.dirty), detail: "limpo + juros acumulados" },
  ];
  if (tips && v.index_ratio !== null) {
    stats.push({ id: "ratio", label: "Index ratio", value: ratioText(v.index_ratio), detail: "CPI do dia ÷ CPI da emissão" });
    stats.push({ id: "adjusted", label: "Preço corrigido", value: priceText(v.value_per_lot), detail: "sujo × index ratio" });
  }
  return stats;
}

function rateStats(data: AssetTreasury): Stat[] {
  const v = data.valuation;
  if (!v) return [];
  const stats: Stat[] = [
    { id: "ytm", label: "YTM", value: `${rateText(v.yield_percent)} a.a.`, detail: data.security.kind === "tips" ? "real" : "até o vencimento" },
  ];
  if (v.discount_rate !== null) stats.push({ id: "discount", label: "Taxa de desconto", value: rateText(v.discount_rate), detail: "base 360 dias" });
  if (v.current_yield !== null) stats.push({ id: "current", label: "Current yield", value: rateText(v.current_yield), detail: "cupom ÷ preço limpo" });
  if (v.modified_duration !== null) stats.push({ id: "duration", label: "Duration", value: yearsText(v.modified_duration), detail: "modificada" });
  return stats;
}

/** Os cupons dos próximos 12 meses: do mais próximo, ou na ordem que a pessoa escolher. */
function Coupons({ coupons, money, usd }: Readonly<{ coupons: TreasuryCoupon[]; money: Money; usd: (value: number) => string }>) {
  const sort = useSort(COUPONS_SORT, { count: coupons.length });
  const rows = useStableOrder(coupons, (coupon) => coupon.pay_date, COUPONS_SORT, sort.state);
  const list = useRef<HTMLUListElement>(null);
  useReorderGlide(list, sort.enabled ? COUPONS_SORT.id : "", `${orderKey(sort.state)}#${rows.map((coupon) => coupon.pay_date).join(",")}`);
  return (
    <>
      <div className="ust-coupons__head">
        <h4 className="ust-section__sub">Cupons dos próximos 12 meses</h4>
        <SortBar sort={sort} />
      </div>
      <ul ref={list} className="ust-coupons">
        {rows.map((coupon) => (
          <li key={coupon.pay_date} data-key={coupon.pay_date}>
            <span>{isoDay(coupon.pay_date, true)}</span>
            <strong>{usd(coupon.total_usd)}</strong>
            <span className="muted">{coupon.total_brl === null ? "sem câmbio" : money.brl(coupon.total_brl)}</span>
          </li>
        ))}
      </ul>
    </>
  );
}

/**
 * O bloco do Treasury na folha do ativo (aba "Título"): o título-conclusão
 * (quanto rende pelo preço de hoje), o cupom e o vencimento, o preço limpo e
 * sujo com os juros acumulados (e o index ratio no TIPS), as taxas com o
 * "Como ler", a posição em dólar e em reais e os cupons dos próximos 12 meses,
 * sem a retenção de 30% (portfolio interest).
 */
export function UsTreasurySection({ assetId }: Readonly<{ assetId: string }>) {
  const headingId = useId();
  const money = useMoney();
  const query = useAssetTreasury(assetId);
  if (query.isPending) return <Skeleton height={160} radius={14} />;
  if (query.isError) return <p className="field__hint">Não consegui carregar o título agora.</p>;
  const data = query.data;
  const { security, valuation, position } = data;
  const usd = (value: number) => (money.hidden ? "US$ ••••" : formatUSD(value));

  return (
    <section className="ust-section" aria-labelledby={headingId}>
      <h3 id={headingId} className="ust-section__title">
        {treasuryHeadline(data)}
      </h3>
      <p className="field__hint">
        {KIND_LABEL[security.kind]} ({security.term}): {KIND_HINT[security.kind]}. <Term id="cusip">CUSIP</Term> {security.cusip}.
      </p>
      <dl className="ust-facts">
        <div>
          <dt>Cupom</dt>
          <dd>{couponText(security)}</dd>
        </div>
        <div>
          <dt>Vencimento</dt>
          <dd>{isoDay(security.maturity, true)}</dd>
        </div>
        {security.next_coupon_dates.length > 0 && (
          <div>
            <dt>Próximos cupons</dt>
            <dd>{security.next_coupon_dates.map((d) => isoDay(d, true)).join(", ")}</dd>
          </div>
        )}
        <div>
          <dt>Valor de face</dt>
          <dd>{usd(position.face_value)}</dd>
        </div>
        <div>
          <dt>Hoje</dt>
          <dd>
            {position.value_usd === null ? "sem preço" : usd(position.value_usd)}
            {position.value_brl !== null && ` · ${money.brl(position.value_brl)}`}
          </dd>
        </div>
        <div>
          <dt>No vencimento</dt>
          <dd>{money.hidden ? "US$ ••••" : principalText(position.maturity_principal_usd, position.face_value, security.kind)}</dd>
        </div>
      </dl>

      {valuation && (
        <>
          <h4 className="ust-section__sub">Preço por US$ 100 de face</h4>
          <StatStrip items={priceStats(data)} inset />
          <h4 className="ust-section__sub">Taxas</h4>
          <StatStrip items={rateStats(data)} inset />
          <HowToRead measures={RATES_MEASURES} scale={RATES_SCALE} yours={rateReading(valuation, security.kind)} />
          <p className="field__hint">{sourceText(valuation)}</p>
          <RatioSource text={ratioSourceText(valuation)} />
        </>
      )}

      {data.coupons.length > 0 && (
        <>
          <Coupons coupons={data.coupons} money={money} usd={usd} />
          <p className="field__hint">
            Sem a retenção de 30% nos EUA: juro de Treasury pago a não residente é isento (portfolio interest), com o formulário W-8BEN na
            corretora. Em reais pelo câmbio de hoje; a Renda e a Agenda mostram cada cupom.
          </p>
        </>
      )}
    </section>
  );
}
