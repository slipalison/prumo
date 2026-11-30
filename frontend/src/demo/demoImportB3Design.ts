import { http, HttpResponse, type HttpHandler } from "msw";
import { FIRST_PORTFOLIO_ID } from "../test/scope";
import type {
  B3AssetCounts,
  B3AssetGroup,
  B3AssetPlan,
  B3AssetTotals,
  B3CommitResult,
  B3Decisions,
  B3LineStatus,
  B3PlanSummary,
  B3PreviewResponse,
} from "../api/b3ImportTypes";

/*
 * Importar da B3 na demonstração: qualquer planilha enviada vira a mesma
 * prévia FICTÍCIA, de três ativos da carteira de exemplo. A Itaúsa tem uma
 * venda que passa da posição (um conflito, que trava o Importar até a pessoa
 * deixar o ativo de fora); o KNRI11 tem um provento que já está na Renda e um
 * novo; o XPML11 entra na carteira. Nada é gravado: a "importação" responde
 * com o resumo do que entraria.
 */

const zeroTotals: B3AssetTotals = {
  bought_quantity: 0,
  sold_quantity: 0,
  bought_value: 0,
  sold_value: 0,
  net_quantity: 0,
  income_received: 0,
  income_provisioned: 0,
};

const zeroCounts: B3AssetCounts = {
  new_transactions: 0,
  existing_transactions: 0,
  new_income: 0,
  replaced_income: 0,
  existing_income: 0,
  not_imported: 0,
};

const ITSA: B3AssetGroup = {
  key: "ITSA4",
  name: "ITAUSA S.A.",
  suggested_class: "br_stocks",
  class_basis: "name",
  listed_on_b3: true,
  treasury: false,
  totals: { ...zeroTotals, bought_quantity: 100, sold_quantity: 3000, bought_value: 980, sold_value: 31_200, net_quantity: -2900 },
  trades: [
    { external_ref: "demo:trade:itsa-1", date: "2026-03-10", side: "buy", market: "spot", code: "ITSA4", institution: null, quantity: 100, unit_price: 9.8, total: 980, line: 2 },
    { external_ref: "demo:trade:itsa-2", date: "2026-05-12", side: "sell", market: "spot", code: "ITSA4", institution: null, quantity: 3000, unit_price: 10.4, total: 31_200, line: 3 },
  ],
  events: [],
  income: [],
};

const KNRI: B3AssetGroup = {
  key: "KNRI11",
  name: "KINEA RENDA IMOBILIARIA FDO INV IMOB",
  suggested_class: "br_reits",
  class_basis: "name",
  listed_on_b3: true,
  treasury: false,
  totals: { ...zeroTotals, bought_quantity: 2, bought_value: 300, net_quantity: 2, income_received: 18, income_provisioned: 9 },
  trades: [
    { external_ref: "demo:trade:knri-1", date: "2026-02-10", side: "buy", market: "spot", code: "KNRI11", institution: null, quantity: 2, unit_price: 150, total: 300, line: 4 },
  ],
  events: [],
  income: [
    { external_ref: "demo:income:knri-1", kind: "yield", status: "received", date: "2026-10-14", code: "KNRI11", product: "KNRI11 - KINEA RENDA IMOBILIARIA", quantity: 10, unit_price: 0.9, net_amount: 9, institution: null, source: "income_received", line: 2 },
    { external_ref: "demo:income:knri-2", kind: "yield", status: "received", date: "2026-11-13", code: "KNRI11", product: "KNRI11 - KINEA RENDA IMOBILIARIA", quantity: 10, unit_price: 0.9, net_amount: 9, institution: null, source: "income_received", line: 3 },
    { external_ref: "demo:income:knri-3", kind: "yield", status: "provisioned", date: null, code: "KNRI11", product: "KNRI11 - KINEA RENDA IMOBILIARIA", quantity: 10, unit_price: 0.9, net_amount: 9, institution: null, source: "income_provisioned", line: 2 },
  ],
};

const XPML: B3AssetGroup = {
  key: "XPML11",
  name: "XP MALLS FDO INV IMOB",
  suggested_class: "br_reits",
  class_basis: "name",
  listed_on_b3: true,
  treasury: false,
  totals: { ...zeroTotals, bought_quantity: 5, bought_value: 520, net_quantity: 5 },
  trades: [
    { external_ref: "demo:trade:xpml-1", date: "2026-08-20", side: "buy", market: "spot", code: "XPML11", institution: null, quantity: 5, unit_price: 104, total: 520, line: 5 },
  ],
  events: [],
  income: [],
};

/** O que a prévia diz de cada ativo; `skipItsa`: a pessoa deixou a Itaúsa de fora. */
function plannedAssets(skipItsa: boolean): B3AssetPlan[] {
  const base = {
    listed_on_b3: true,
    treasury: false,
    class_basis: "name" as const,
    class_editable: false,
    class_needs_confirmation: false,
    opening: null,
    replaced: [],
    conflict: null,
  };
  return [
    {
      ...base,
      key: "ITSA4",
      action: skipItsa ? "skip" : "update",
      asset_id: "a-itsa",
      symbol: "ITSA4",
      display_name: "Itaúsa",
      asset_class: "br_stocks",
      current_quantity: 2500,
      final_quantity: skipItsa ? null : -400,
      conflict: skipItsa ? null : { reason_code: "exceeds_position", detail: "venda maior que a posicao" },
      counts: skipItsa ? { ...zeroCounts, not_imported: 2 } : { ...zeroCounts, new_transactions: 2 },
    },
    {
      ...base,
      key: "KNRI11",
      action: "update",
      asset_id: "a-knri",
      symbol: "KNRI11",
      display_name: "Kinea Renda Imobiliária",
      asset_class: "br_reits",
      current_quantity: 10,
      final_quantity: 10,
      counts: { ...zeroCounts, existing_transactions: 1, new_income: 1, existing_income: 1, not_imported: 1 },
    },
    {
      ...base,
      key: "XPML11",
      action: "create",
      asset_id: null,
      symbol: "XPML11",
      display_name: "XPML11",
      asset_class: "br_reits",
      class_editable: true,
      current_quantity: 0,
      final_quantity: 5,
      counts: { ...zeroCounts, new_transactions: 1 },
    },
  ];
}

function plannedLines(skipItsa: boolean): Record<string, B3LineStatus> {
  const itsa: B3LineStatus = skipItsa
    ? { status: "not_imported", reason_code: "asset_skipped" }
    : { status: "new", reason_code: null };
  return {
    "demo:trade:itsa-1": itsa,
    "demo:trade:itsa-2": skipItsa ? itsa : { status: "conflict", reason_code: "exceeds_position" },
    "demo:trade:knri-1": { status: "existing", reason_code: "same_entry" },
    "demo:income:knri-1": { status: "existing", reason_code: "same_income" },
    "demo:income:knri-2": { status: "new", reason_code: null },
    "demo:income:knri-3": { status: "not_imported", reason_code: "provisioned_without_date" },
    "demo:trade:xpml-1": { status: "new", reason_code: null },
  };
}

function planSummary(skipItsa: boolean): B3PlanSummary {
  return {
    assets_created: 1,
    assets_updated: skipItsa ? 1 : 2,
    assets_skipped: skipItsa ? 1 : 0,
    transactions_new: skipItsa ? 1 : 3,
    transactions_existing: 1,
    income_new: 1,
    income_replaced: 0,
    income_existing: 1,
    openings: 0,
    not_imported: skipItsa ? 3 : 1,
    conflicts: skipItsa ? 0 : 1,
    needs_confirmation: 0,
  };
}

/** A prévia fictícia, com a escolha de deixar a Itaúsa de fora aplicada. */
export function demoB3Preview(decisions: B3Decisions): B3PreviewResponse {
  const skipItsa = decisions.assets.ITSA4?.skip === true;
  const chosen = decisions.institutions?.["outra corretora ficticia"];
  const plan = {
    digest: skipItsa ? "demo-2" : "demo-1",
    ready: skipItsa,
    assets: plannedAssets(skipItsa),
    lines: plannedLines(skipItsa),
    summary: planSummary(skipItsa),
  };
  return {
    files: [
      {
        index: 0,
        name: "negociacao.xlsx",
        status: "read",
        kinds: ["trades", "income_received", "income_provisioned"],
        problem: null,
        message: null,
        missing_columns: [],
        rows: 9,
        accepted: 7,
        unrecognized: 1,
        ignored: 1,
      },
    ],
    assets: [ITSA, KNRI, XPML],
    unrecognized: [
      {
        file: 0,
        sheet: "Negociação",
        line: 6,
        reason_code: "unsupported_market",
        reason: "mercado ainda nao suportado",
        text: "05/03/2026 | Compra | Opção de Compra sobre Ações | ITSAC100",
      },
    ],
    ignored: [{ reason_code: "settlement", reason: "liquidacao", count: 1 }],
    summary: {
      assets: 3,
      trades: 4,
      events: 0,
      income: 3,
      unrecognized: 1,
      ignored: 1,
      first_date: "2026-02-10",
      last_date: "2026-11-13",
    },
    plan,
    // Várias carteiras: uma corretora ligada e uma por escolher (a demonstração tem duas carteiras).
    plans: [{ portfolio_id: FIRST_PORTFOLIO_ID, name: "Aposentadoria", plan }],
    institutions: [
      { key: "corretora exemplo s/a", name: "CORRETORA EXEMPLO S/A", lines: 6, portfolio_id: FIRST_PORTFOLIO_ID, source: "link" },
      { key: "outra corretora ficticia", name: "OUTRA CORRETORA FICTÍCIA", lines: 2, portfolio_id: chosen?.portfolio_id ?? null, source: chosen ? "choice" : null },
    ],
    needs_portfolio: chosen ? 0 : 1,
    digest: `${plan.digest}${chosen ? "-c" : ""}`,
    ready: plan.ready && chosen !== undefined,
  };
}

/** O ativo de uma linha da prévia. */
function keyOf(ref: string): string {
  const group = [ITSA, KNRI, XPML].find((asset) =>
    [...asset.trades, ...asset.income, ...asset.events].some((line) => line.external_ref === ref),
  );
  return group?.key ?? "";
}

async function decisionsOf(request: Request): Promise<B3Decisions> {
  const body = await request.formData();
  const raw = body.get("decisions");
  const parsed = typeof raw === "string" ? (JSON.parse(raw) as Partial<B3Decisions>) : {};
  return { assets: parsed.assets ?? {}, ...(parsed.institutions ? { institutions: parsed.institutions } : {}) };
}

export const demoImportB3Handlers: HttpHandler[] = [
  http.post("/api/v1/imports/b3/preview", async ({ request }) => HttpResponse.json(demoB3Preview(await decisionsOf(request)))),
  http.post("/api/v1/imports/b3/commit", async ({ request }) => {
    const preview = demoB3Preview(await decisionsOf(request));
    const result: B3CommitResult = {
      summary: preview.plan.summary,
      not_imported: Object.entries(preview.plan.lines)
        .filter(([, line]) => line.status === "not_imported")
        .map(([ref, line]) => ({ key: keyOf(ref), external_ref: ref, reason_code: line.reason_code ?? "" })),
      skipped_assets: preview.plan.assets.filter((asset) => asset.action === "skip").map((asset) => asset.key),
      unrecognized: preview.summary.unrecognized,
      ignored: preview.summary.ignored,
    };
    return HttpResponse.json(result);
  }),
];
