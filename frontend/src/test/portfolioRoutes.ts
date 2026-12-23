/**
 * As listas de rota do servidor (`backend/src/http/portfolios.rs`), para o
 * banco falso responder ao prefixo `/api/v1/portfolios/{pid}/…` como o
 * servidor responde: rota da pessoa com prefixo é 404, `all` fora de
 * `ALL_ROUTES` é 422 `portfolio_required`. `portfolioRoutes.test.ts` confere
 * que as duas listas daqui são as de lá, letra por letra.
 */

/** `PERSON_ROUTES` do servidor, na mesma ordem. */
export const PERSON_ROUTES: readonly string[] = [
  "/info",
  "/me",
  "/portfolios",
  "/portfolios/{id}",
  "/symbols",
  "/quotes/refresh",
  "/checklists/{checklist}/questions",
  "/checklists/{checklist}/reset",
  "/checklist-questions/{id}",
  "/auto-rules",
  "/income/auto",
  "/alerts",
  "/alerts/telegram",
  "/alerts/test",
  "/fundamentals",
  "/fundamentals/history",
  "/fundamentals/holding",
  "/funds/{symbol}/properties",
  "/compare",
  "/market/screen",
  "/market/assets/{symbol}",
  "/market/assets/{symbol}/fundamentals",
  "/market/us/{symbol}",
  "/market/assets/{symbol}/profile",
  "/market/us/{symbol}/profile",
  "/market/follows",
  "/market/follows/{symbol}",
  "/market/screens",
  "/market/screens/{id}",
  "/study-list",
  "/study-list/{symbol}",
  "/market/assets/{symbol}/criteria",
  "/market/us/{symbol}/criteria",
  "/market/assets/{symbol}/answers",
  "/market/us/{symbol}/answers",
  "/market/assets/{symbol}/answers/{question_id}",
  "/market/us/{symbol}/answers/{question_id}",
  "/market/assets/{symbol}/answers/clear",
  "/market/us/{symbol}/answers/clear",
  "/market/assets/{symbol}/answers/events",
  "/market/us/{symbol}/answers/events",
  "/market/answers/undo",
  "/checklists/{checklist}/reset-preview",
  "/settings/assistants",
  "/settings/assistants/clients/{id}",
  "/assistants/activity",
  "/assistants/changes",
  "/assistants/changes/{id}/undo",
  "/settings/strategy",
  "/seal/settings",
  "/seals",
  "/seals/{symbol}",
  "/icons",
  "/icons/{symbol}",
  "/imports/b3/institutions",
  "/taxpayers",
  "/taxpayers/{id}",
  "/us-treasuries/{cusip}",
];

/**
 * Rotas da pessoa que a tela já usa e o servidor ainda não tem. Quando o
 * servidor as ganhar, o teste das listas falha até elas saírem daqui e
 * entrarem na lista de cima. Hoje: as do movimento do preço (contrato em
 * docs/api.md § Movimentos), feitas em paralelo.
 */
export const PENDING_PERSON_ROUTES: readonly string[] = ["/market/assets/{symbol}/movement", "/market/assets/{symbol}/movement/news"];

/** `ALL_ROUTES` do servidor (método, rota), na mesma ordem. */
export const ALL_ROUTES: ReadonlyArray<readonly [string, string]> = [
  ["GET", "/portfolio"],
  ["GET", "/portfolio/stream"],
  ["GET", "/portfolio/month"],
  ["GET", "/portfolio/day-reference"],
  ["GET", "/assets/{id}/references"],
  ["GET", "/assets/{id}/us-treasury"],
  ["GET", "/market/assets/{symbol}/references"],
  ["GET", "/market/us/{symbol}/references"],
  ["GET", "/contributions"],
  ["GET", "/contributions/overview"],
  ["GET", "/contributions/days"],
  ["GET", "/contributions/entries"],
  ["GET", "/transactions"],
  ["GET", "/income"],
  ["GET", "/income/summary"],
  ["GET", "/income/yield-on-cost"],
  ["GET", "/income/projection"],
  ["GET", "/income/history"],
  ["GET", "/income/typical-months"],
  ["GET", "/income/heatmap"],
  ["GET", "/income/goal"],
  ["PUT", "/income/goal"],
  ["DELETE", "/income/goal"],
  ["GET", "/cash"],
  ["GET", "/analysis"],
  ["GET", "/analysis/rules"],
  ["PUT", "/analysis/rules"],
  ["GET", "/health"],
  ["GET", "/history/net-worth"],
  ["GET", "/history/allocation"],
  ["GET", "/performance"],
  ["GET", "/performance/classes"],
  ["GET", "/performance/attribution"],
  ["GET", "/risk"],
  ["GET", "/risk/diversification"],
  ["GET", "/agenda"],
  ["GET", "/agenda/unusual-income"],
  ["GET", "/results"],
  ["GET", "/compare/returns"],
  ["GET", "/news"],
  ["GET", "/fii/magic-number"],
  ["GET", "/objectives"],
  ["POST", "/objectives"],
  ["POST", "/objectives/impact"],
  ["PATCH", "/objectives/{id}"],
  ["DELETE", "/objectives/{id}"],
  ["GET", "/objectives/{id}/need"],
  ["GET", "/strategies/candidates"],
  ["GET", "/benchmark-objectives"],
  ["POST", "/benchmark-objectives"],
  ["GET", "/benchmark-objectives/{id}"],
  ["PATCH", "/benchmark-objectives/{id}"],
  ["DELETE", "/benchmark-objectives/{id}"],
  ["GET", "/tax/months"],
  ["GET", "/tax/irpf/{year}"],
  ["GET", "/tax/irpf/{year}/program"],
  ["GET", "/tax/abroad/{year}"],
  ["POST", "/tax/darfs/{year}/{month}/paid"],
  ["DELETE", "/tax/darfs/{year}/{month}/paid"],
  ["GET", "/tax/darfs/{year}/{month}/late"],
  ["PUT", "/tax/withholding/{year}/{month}"],
  ["DELETE", "/tax/withholding/{year}/{month}"],
  ["GET", "/tax/rules/{year}"],
  ["GET", "/tax/carryforward"],
  ["PUT", "/tax/carryforward"],
];

/**
 * Rotas por carteira que "Todas" aceita, que a tela já usa e o servidor ainda
 * não tem. Mesma regra das pendentes da pessoa. Hoje: as do movimento do preço
 * que dependem da carteira (o que é da pessoa, no pregão e no bloco do dia).
 */
export const PENDING_ALL_ROUTES: ReadonlyArray<readonly [string, string]> = [
  ["GET", "/market/movements"],
  ["GET", "/portfolio/movement"],
];

/** `/assets/{id}/references` → casa `/assets/abc/references`, e só ele. */
function matches(route: string, path: string): boolean {
  const pattern = route
    .split("/")
    .map((part) => (part.startsWith("{") ? "[^/]+" : part.replaceAll(/[.*+?^$()|[\]\\]/g, String.raw`\$&`)))
    .join("/");
  return new RegExp(`^${pattern}$`).test(path);
}

/** Caminho (sem `/api/v1`, sem query) de uma rota da pessoa: nunca leva prefixo. */
export function isPersonPath(path: string): boolean {
  return [...PERSON_ROUTES, ...PENDING_PERSON_ROUTES].some((route) => matches(route, path));
}

/** Se "Todas" aceita o método neste caminho (`HEAD` vale como `GET`). */
export function allowedInAll(method: string, path: string): boolean {
  const wanted = method === "HEAD" ? "GET" : method;
  return [...ALL_ROUTES, ...PENDING_ALL_ROUTES].some(([m, route]) => m === wanted && matches(route, path));
}
