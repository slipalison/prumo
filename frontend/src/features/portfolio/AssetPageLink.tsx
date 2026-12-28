import type { ReactNode } from "react";
import type { Asset } from "../../api/types";
import { IconArrowRight } from "../../components/icons";
import { NameTip } from "../../components/NameTip";
import { Term } from "../../components/Term";
import { assetPage, pagelessKind, type PagelessKind } from "../../lib/assetPage";
import { assetName } from "../../lib/rating";

/**
 * A seta no fim da linha do ativo: abre a página dele em Mercado. É irmã do
 * botão da linha (que abre a folha), com alvo e destaque próprios. Quem não tem
 * página fica com a célula vazia, sem nada apagado no lugar: o motivo está na
 * folha (`AssetPageLine`).
 */
export function AssetRowPage({ asset }: Readonly<{ asset: Asset }>) {
  const page = assetPage(asset);
  if (page === null) return null;
  const name = assetName(asset);
  return (
    <span className="asset-row-page">
      <NameTip text={`Página de ${name}`} place="above">
        {(tip) => (
          <a className="asset-row-page__link" href={page} aria-label={`Abrir a página de ${name}`} {...tip.props}>
            <IconArrowRight aria-hidden="true" width={18} height={18} />
          </a>
        )}
      </NameTip>
    </span>
  );
}

/** Por que não há página, por tipo; a segunda frase só cabe onde há abas. */
const PAGELESS: Record<PagelessKind, { reason: ReactNode; elsewhere?: string }> = {
  etf: { reason: <><Term id="etf">ETF</Term> não tem página no Prumo.</>, elsewhere: "O que há dele está nas abas desta folha." },
  bdr: { reason: <><Term id="bdr">BDR</Term> não tem página no Prumo.</>, elsewhere: "O que há dele está nas abas desta folha." },
  agribusiness_fund: { reason: <><Term id="fiagro">Fiagro</Term> não tem página no Prumo.</>, elsewhere: "O que há dele está nas abas desta folha." },
  crypto: { reason: "Criptomoeda não tem página no Prumo.", elsewhere: "O que há dela está nas abas desta folha." },
  fixed_income: { reason: "Título de renda fixa não tem página no Prumo: não há balanço nem negócios em bolsa para mostrar." },
  other: { reason: "Este ativo não tem página no Prumo.", elsewhere: "O que há dele está nas abas desta folha." },
};

/**
 * O caminho da folha para a página do ativo, no resumo do topo e acima das
 * abas; quem não tem página ganha a frase do porquê no mesmo lugar. `tabs`
 * falso (a folha de "Todas", que não tem abas) para na primeira frase.
 */
export function AssetPageLine({ asset, tabs = true }: Readonly<{ asset: Asset; tabs?: boolean }>) {
  const page = assetPage(asset);
  if (page !== null) {
    return (
      <a className="link-btn asset-page-line" href={page}>
        Abrir a página de {assetName(asset)}
        <IconArrowRight aria-hidden="true" width={16} height={16} />
      </a>
    );
  }
  const { reason, elsewhere } = PAGELESS[pagelessKind(asset) ?? "other"];
  return (
    <p className="field__hint asset-page-line">
      {reason}
      {tabs && elsewhere && ` ${elsewhere}`}
    </p>
  );
}
