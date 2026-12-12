import { ASSET_CLASSES } from "../../api/types";
import { CONTRIBUTION_ORIGINS, type ContributionDay, type ContributionEntry, type ContributionEntryKind } from "../../api/contributionsTypes";
import type { SortField, SortSpec } from "../../lib/sort";

/*
 * A ordem das duas listas de Carteira › Aportes, que o servidor ordena antes
 * de paginar (docs/api.md, `GET /contributions/days` e `/contributions/entries`).
 * A tela não reordena o que chega; cada campo diz aqui o que o servidor
 * compara, porque é dele que saem a frase do sentido ("Na ordem das classes",
 * não "De A a Z"), a primeira direção do clique e o `aria-sort`. Um teste
 * confere que a ordem daqui é a do contrato.
 */

/** O nome da carteira pelo id (em "Todas"); a lista ordena pelo nome, como o servidor. */
export type PortfolioName = (id: string) => string | null;

/**
 * O tipo na ordem do servidor, a mesma dos filtros de tipo: compras,
 * retiradas, saldo inicial e as pernas de transferência. A transferência
 * inteira de "Todas" (`transfer`) fica fora da ordem: vai para o fim nos dois
 * sentidos, como no servidor. A origem também segue a ordem dos filtros (B3,
 * Manual, Aportar), e a classe, a ordem fixa das classes.
 */
export const ENTRY_KIND_RANK: readonly ContributionEntryKind[] = ["buy", "sell", "redemption", "amortization", "opening", "transfer_in", "transfer_out"];

function portfolioField<T extends { portfolio_id: string | null }>(portfolioName: PortfolioName): SortField<T> {
  return { key: "portfolio", label: "Carteira", kind: "text", value: (row) => (row.portfolio_id === null ? null : portfolioName(row.portfolio_id)) };
}

/** "Por aporte": o dia mais novo primeiro. Em "Todas" (`portfolioName`), também pela carteira. */
export function daysSort(portfolioName: PortfolioName | null): SortSpec<ContributionDay> {
  return {
    id: "aportes.por-aporte",
    defaultIs: { by: "date", dir: "desc" },
    fields: [
      { key: "date", label: "Data", kind: "date", value: (d) => d.date },
      { key: "bought", label: "Valor", kind: "number", value: (d) => d.bought },
      { key: "net", label: "Líquido", kind: "number", value: (d) => d.net },
      { key: "items", label: "Itens", kind: "number", value: (d) => d.items.length },
      ...(portfolioName ? [portfolioField<ContributionDay>(portfolioName)] : []),
    ],
  };
}

/** Preço e taxas comparam em reais: a moeda do lançamento vezes o câmbio dele. */
const inReais = (amount: number, entry: ContributionEntry) => amount * (entry.fx_rate ?? 1);

/** "Por lançamento": o dia mais novo primeiro. Em "Todas" (`portfolioName`), também pela carteira. */
export function entriesSort(portfolioName: PortfolioName | null): SortSpec<ContributionEntry> {
  return {
    id: "aportes.por-lancamento",
    defaultIs: { by: "date", dir: "desc" },
    fields: [
      { key: "date", label: "Data", kind: "date", value: (e) => e.date },
      { key: "symbol", label: "Ativo", kind: "text", value: (e) => e.symbol ?? e.display_name },
      {
        key: "asset_class",
        label: "Classe",
        kind: "ordinal",
        value: (e) => e.asset_class,
        rank: ASSET_CLASSES,
        phrases: ["Na ordem das classes", "Na ordem inversa das classes"],
      },
      { key: "kind", label: "Tipo", kind: "ordinal", value: (e) => e.kind, rank: ENTRY_KIND_RANK, phrases: ["Na ordem dos tipos", "Na ordem inversa dos tipos"] },
      { key: "quantity", label: "Quantidade", kind: "number", value: (e) => e.quantity },
      { key: "unit_price", label: "Preço", kind: "number", value: (e) => (e.unit_price === null ? null : inReais(e.unit_price, e)) },
      { key: "fees", label: "Taxas", kind: "number", value: (e) => inReais(e.fees, e) },
      { key: "value", label: "Valor", kind: "number", value: (e) => e.value },
      { key: "origin", label: "Origem", kind: "ordinal", value: (e) => e.origin, rank: CONTRIBUTION_ORIGINS, phrases: ["Na ordem das origens", "Na ordem inversa das origens"] },
      ...(portfolioName ? [portfolioField<ContributionEntry>(portfolioName)] : []),
    ],
  };
}
