import { useId } from "react";
import { useMagicNumberInputs } from "../../api/news";
import type { AssetClass } from "../../api/types";
import { InfoTip } from "../../components/InfoTip";
import { Skeleton } from "../../components/Skeleton";
import { magicNumber } from "../../lib/calculators";
import { isoDay } from "../../lib/dates";
import { useMoney } from "../../lib/privacy";
import { magicFact, magicTitle, perShareText } from "./calculatorsStory";
import "./calculators.css";

/**
 * O número mágico de um FII, na folha do ativo (e em qualquer página de FII):
 * recebe o `symbol` e a classe, nunca um ativo da carteira. A frase é um fato
 * ("faltam 37 cotas para o rendimento do mês comprar uma cota"), nunca uma
 * sugestão. Fora de FII a seção não aparece; sem preço ou rendimento
 * guardados, diz isso e aponta para a calculadora, onde os valores são editáveis.
 */
export function MagicNumberSection({ symbol, assetClass }: Readonly<{ symbol: string; assetClass: AssetClass }>) {
  const headingId = useId();
  const money = useMoney();
  const inputs = useMagicNumberInputs(assetClass === "br_reits" ? symbol : null);
  if (assetClass !== "br_reits") return null;

  const data = inputs.data;
  const price = data?.price ?? null;
  const rate = data?.last_yield ?? null;
  const result = price !== null && rate !== null ? magicNumber(price, rate, data?.owned ?? null) : null;
  return (
    <section className="magic-section" aria-labelledby={headingId}>
      <div className="magic-section__head">
        <h3 id={headingId} className="section-title">
          Número mágico
        </h3>
        <InfoTip label="Como o número mágico é calculado" align="start">
          O preço da cota ÷ o último rendimento por cota, arredondado para cima: com tantas cotas, o rendimento de um mês paga uma cota
          nova. É uma conta com o preço e o rendimento de hoje, que mudam todo mês, não uma sugestão.
        </InfoTip>
      </div>
      {inputs.isPending && <Skeleton height={64} radius={14} />}
      {inputs.isError && <p className="field__hint">Não consegui carregar o preço e o rendimento agora.</p>}
      {data && !result && (
        <p className="field__hint">Sem preço ou rendimento guardados para {symbol} ainda. Digite os seus na calculadora.</p>
      )}
      {data && result && price !== null && rate !== null && (
        <>
          <p className="magic-section__title">{magicTitle(symbol, result)}</p>
          <p>{magicFact(result, money)}</p>
          <p className="field__hint">
            Preço de {money.brl(price)} e último rendimento de {perShareText(rate, money)} por cota
            {data.last_yield_ex_date ? ` (data ex em ${isoDay(data.last_yield_ex_date, true)})` : ""}.
          </p>
        </>
      )}
      <a className="link-btn" href="#/planejar/numero-magico">
        Trocar o preço e o rendimento na calculadora
      </a>
    </section>
  );
}
