import "@testing-library/jest-dom/vitest";
import { cleanup, configure } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, beforeEach, vi } from "vitest";
import { setScope } from "../api/scope";
import { resetHistoryEntry } from "../lib/historyEntry";
import { resetSortMemory } from "../lib/sortStore";
import { resetAgenda } from "./agendaHandlers";
import { resetAnalysis } from "./analysisHandlers";
import { resetAssetPage } from "./assetPageHandlers";
import { resetCompare } from "./compareHandlers";
import { resetContributions } from "./contributionsHandlers";
import { FakeEventSource } from "./eventSource";
import { resetFundamentals } from "./fundamentalsHandlers";
import { resetFundProperties } from "./fundPropertiesHandlers";
import { resetFundamentalsHistory } from "./fundamentalsHistoryHandlers";
import { resetIcons } from "./iconsHandlers";
import { VisibleIntersectionObserver } from "./intersection";
import { resetBasket } from "./basketHandlers";
import { resetMarket } from "./marketHandlers";
import { resetMovement } from "./movementHandlers";
import { resetAnswers } from "./answersFake";
import { resetAssistants } from "./assistantsHandlers";
import { resetMovers } from "./moversHandlers";
import { resetPanel } from "./panelHandlers";
import { resetResults } from "./resultsHandlers";
import { resetSeal } from "./sealHandlers";
import { resetStrategies } from "./strategyHandlers";
import { resetStudyList } from "./studyListHandlers";
import { FIRST_PORTFOLIO_ID, getScopeState, resetScopeState } from "./scope";
import { resetDb, server } from "./server";
import { resetTaxDb } from "./taxHandlers";

// Animação pulada: o teste mede o estado final, não o caminho até ele.
MotionGlobalConfig.skipAnimations = true;

// O prazo dos `findBy*` e do `waitFor`: 3 s em vez de 1 s. Medido no Aportar
// ("calcula e mostra o que comprar…", o primeiro teste do arquivo), sem nada
// evitável no teste nem na tela: uma renderização por tecla (~5 ms), o banco
// falso responde em 5–15 ms e cada `getByRole` custa menos de 1 ms. O que
// espera é a primeira montagem do app (GET /portfolio → tela → caixa, aportes
// e objetivos): 130–170 ms com o arquivo sozinho, 260 ms com a suíte inteira
// em paralelo, e às vezes estourava o 1 s com a máquina ocupada. No Windows o
// relógio anda em degraus de 15,6 ms, e cada `setTimeout(0)` do user-event, do
// React Query e do Testing Library custa um degrau. 3 s é ~11× o pior medido
// na suíte e fica abaixo dos 5 s do teste no Vitest.
configure({ asyncUtilTimeout: 3000 });

// O happy-dom não desenha em canvas; o confete é conferido pela chamada.
vi.mock("canvas-confetti", () => ({ default: vi.fn(() => null) }));

// O happy-dom não fala SSE, e o msw não intercepta `EventSource`: o stream da
// carteira é este falso, dirigido pelo teste.
vi.stubGlobal("EventSource", FakeEventSource);

// As seções que montam perto da tela montam logo (test/intersection.ts).
vi.stubGlobal("IntersectionObserver", VisibleIntersectionObserver);

beforeAll(() => server.listen({ onUnhandledRequest: "error" }));

// Toda chamada por carteira sai com o prefixo, como no app (a carteira 1, até o
// teste trocar); o banco falso confere que nenhuma rota errou o lado.
beforeEach(() => setScope(FIRST_PORTFOLIO_ID));

afterEach(() => {
  cleanup();
  const misrouted = [...getScopeState().misrouted];
  resetScopeState();
  FakeEventSource.reset();
  server.resetHandlers();
  resetDb();
  resetIcons();
  resetAssetPage();
  resetPanel();
  resetAgenda();
  resetAnalysis();
  resetCompare();
  resetContributions();
  resetFundamentals();
  resetFundProperties();
  resetFundamentalsHistory();
  resetResults();
  resetStrategies();
  resetTaxDb();
  resetMarket();
  resetMovement();
  resetMovers();
  resetAnswers();
  resetAssistants();
  resetStudyList();
  resetSeal();
  resetBasket();
  window.localStorage.clear();
  window.sessionStorage.clear();
  resetSortMemory();
  resetHistoryEntry();
  window.location.hash = "";
  delete document.documentElement.dataset.theme;
  document.body.style.overflow = "";
  if (misrouted.length > 0) throw new Error(`Pedido com o prefixo de carteira errado: ${misrouted.join("; ")}`);
});

afterAll(() => server.close());
