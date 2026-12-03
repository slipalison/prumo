import type { Asset } from "../../api/types";
import { Term } from "../../components/Term";
import { plural } from "../../lib/format";
import { assetName } from "../../lib/rating";
import { questionnaireOf } from "./etfQuestionnaire";
import "../../styles/etf.css";

/**
 * Na Carteira, um aviso só: há ETF que ainda responde o questionário de
 * empresas (já tinha resposta lá) e pode passar ao de ETF. Cada nome abre a
 * aba Nota dele, com a prévia; nada muda sem a pessoa confirmar.
 */
export function EtfOfferNotice({ assets, onOpen }: Readonly<{ assets: readonly Asset[]; onOpen: (asset: Asset) => void }>) {
  const offered = assets.filter((a) => questionnaireOf(a).offer);
  if (offered.length === 0) return null;
  return (
    <section className="etf-notice" aria-label="ETFs que podem trocar de questionário">
      <p className="etf-notice__text">
        {offered.length} {plural(offered.length, ["ativo é", "ativos são"])} <Term id="etf">ETF</Term> e{" "}
        {plural(offered.length, ["responde", "respondem"])} o questionário de empresas porque você já respondeu lá. O de ETF
        pergunta o que importa num fundo de índice (taxa, tamanho, volume, concentração). A nota só muda se você trocar.
      </p>
      <ul className="etf-notice__list">
        {offered.map((asset) => (
          <li key={asset.id}>
            <button type="button" className="link-btn" onClick={() => onOpen(asset)}>
              Ver como fica {assetName(asset)}
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}
