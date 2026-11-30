import { http, HttpResponse, type HttpHandler } from "msw";
import type { DayReferences, MonthReturn, PanelMonth } from "../api/panelTypes";

/** Uma rentabilidade de mês trocada no teste: sem o CDI, ela vem sem taxa publicada (`null`). */
type ReturnOverride = Omit<MonthReturn, "cdi_percent" | "cdi_as_of"> &
  Partial<Pick<MonthReturn, "cdi_percent" | "cdi_as_of">>;

type MonthOverrides = Omit<Partial<PanelMonth>, "current_return" | "previous_return"> & {
  current_return?: ReturnOverride | null;
  previous_return?: ReturnOverride | null;
};

const withCdi = (value: ReturnOverride | null): MonthReturn | null =>
  value && { cdi_percent: null, cdi_as_of: null, ...value };

/** O mês FICTÍCIO do painel: novembro de 2026, com outubro fechado para comparar. */
export function sampleMonth(overrides: MonthOverrides = {}): PanelMonth {
  const { current_return, previous_return, ...rest } = overrides;
  const month: PanelMonth = {
    as_of: "2026-11-25",
    month_starts_on: "2026-11-01",
    previous_month_end: { date: "2026-10-30", value: 112_000 },
    // O CDI fictício do mês: a carteira rendeu 1,84% contra 0,92% do CDI (200% do CDI).
    current_return: {
      from: "2026-10-30",
      to: "2026-11-25",
      return_percent: 1.84,
      full_window: true,
      cdi_percent: 0.92,
      cdi_as_of: "2026-11-25",
    },
    previous_return: {
      from: "2026-09-30",
      to: "2026-10-30",
      return_percent: 2.31,
      full_window: true,
      cdi_percent: 1.05,
      cdi_as_of: "2026-10-30",
    },
    current: { income: 410.25, contribution: 1750 },
    previous: { income: 380, contribution: 1200 },
    ...rest,
  };
  if (current_return !== undefined) month.current_return = withCdi(current_return);
  if (previous_return !== undefined) month.previous_return = withCdi(previous_return);
  return month;
}

/**
 * O fechamento anterior dos ativos cotados do banco falso: ITSA4 e KNRI11 em
 * alta, HGLG11 e MXRF11 em baixa, BTLG11 sem mudança; BTC e TRXF11 sem referência.
 * Sem negócio depois do fechamento: as cotas são as de agora. O dia da carteira
 * dá +R$ 496,60 (ações +500,00; FIIs −3,40) sobre R$ 32.868,25.
 */
export function sampleReferences(): DayReferences {
  const date = "2026-11-24";
  const held = (asset_id: string, previous_close: number, previous_quantity: number) => ({
    asset_id,
    previous_close,
    date,
    previous_quantity,
    bought: 0,
    sold: 0,
  });
  return {
    assets: [
      held("a-itsa", 11.0, 2500),
      held("a-knri", 140, 10),
      held("a-hglg", 142.5, 12),
      held("a-btlg", 94.55, 15),
      held("a-mxrf", 8.4, 100),
    ],
  };
}

export const panelState: { month: PanelMonth; references: DayReferences } = {
  month: sampleMonth(),
  references: sampleReferences(),
};

export function resetPanel(): void {
  panelState.month = sampleMonth();
  panelState.references = sampleReferences();
}

export const panelHandlers: HttpHandler[] = [
  http.get("/api/v1/portfolio/month", () => HttpResponse.json(panelState.month)),
  http.get("/api/v1/portfolio/day-reference", () => HttpResponse.json(panelState.references)),
];
