import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { MotionGlobalConfig } from "motion/react";
import { afterAll, afterEach, beforeAll, beforeEach, vi } from "vitest";
import { setScope } from "../api/scope";
import { resetAgenda } from "./agendaHandlers";
import { resetAnalysis } from "./analysisHandlers";
import { resetAssetPage } from "./assetPageHandlers";
import { resetCompare } from "./compareHandlers";
import { FakeEventSource } from "./eventSource";
import { resetFundamentals } from "./fundamentalsHandlers";
import { resetFundProperties } from "./fundPropertiesHandlers";
import { resetFundamentalsHistory } from "./fundamentalsHistoryHandlers";
import { resetIcons } from "./iconsHandlers";
import { VisibleIntersectionObserver } from "./intersection";
import { resetBasket } from "./basketHandlers";
import { resetMarket } from "./marketHandlers";
import { resetPanel } from "./panelHandlers";
import { resetResults } from "./resultsHandlers";
import { resetStrategies } from "./strategyHandlers";
import { resetStudyList } from "./studyListHandlers";
import { FIRST_PORTFOLIO_ID, getScopeState, resetScopeState } from "./scope";
import { resetDb, server } from "./server";
import { resetTaxDb } from "./taxHandlers";

// Animação pulada: o teste mede o estado final, não o caminho até ele.
MotionGlobalConfig.skipAnimations = true;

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
  resetFundamentals();
  resetFundProperties();
  resetFundamentalsHistory();
  resetResults();
  resetStrategies();
  resetTaxDb();
  resetMarket();
  resetStudyList();
  resetBasket();
  window.localStorage.clear();
  window.location.hash = "";
  delete document.documentElement.dataset.theme;
  document.body.style.overflow = "";
  if (misrouted.length > 0) throw new Error(`Pedido com o prefixo de carteira errado: ${misrouted.join("; ")}`);
});

afterAll(() => server.close());
