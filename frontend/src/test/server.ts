import { setupServer } from "msw/node";
import { allHandlers } from "./handlers";
import { usTreasuryHandlers } from "./usTreasuryHandlers";

export { getDb, resetDb } from "./handlers";

/** O banco falso servido aos testes (Node). Cada teste começa do zero (`setup.ts`). */
export const server = setupServer(...allHandlers, ...usTreasuryHandlers);
