import { usePortfolio } from "../../api/queries";
import { assetSheetHref, pagelessKind, sameTicker } from "../../lib/assetPage";

/**
 * Na página que não abriu: o papel está na carteira da pessoa, então o Prumo o
 * conhece e a folha dele tem o que há. ETF, BDR, Fiagro e cripto não têm página;
 * de uma ação que ficou fora da tabela por não negociar, a frase não diz isso.
 */
export function HeldNotice({ symbol }: Readonly<{ symbol: string }>) {
  const portfolio = usePortfolio();
  const asset = portfolio.data?.assets.find((one) => sameTicker(one.symbol, symbol));
  if (!asset) return null;
  return (
    <div className="market-held">
      <p>
        <strong>{symbol} está na sua carteira.</strong>
        {pagelessKind(asset) !== null && " Este tipo de ativo não tem página no Prumo."}
      </p>
      <a className="link-btn" href={assetSheetHref(asset)}>
        Abrir a folha de {symbol}
      </a>
    </div>
  );
}
