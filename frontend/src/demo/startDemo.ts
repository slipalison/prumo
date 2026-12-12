import { setupWorker } from "msw/browser";
import { allHandlers, getDb } from "../test/handlers";
import { treasuryAsset, usTreasuryHandlers } from "../test/usTreasuryHandlers";
import { seedDemoAssistants } from "./demoAssistants";
import { demoExtraAssets, demoHandlers, seedDemoAutoAnswers } from "./demoHandlers";
import { demoIconsHandlers } from "./demoIcons";
import { seedDemoContributions } from "./demoContributions";
import { demoPrices, seedDemoPortfolios } from "./demoPortfolios";

/**
 * O stream da carteira na demonstração: o service worker do msw não
 * intercepta `EventSource`, então este manda um evento `prices` com a carteira
 * falsa logo ao abrir — o selo fica "Ao vivo", como no app de verdade. A
 * carteira vem do caminho (`/portfolios/{pid}/portfolio/stream`), como no
 * servidor: trocar de carteira abre outro stream, com os preços dela.
 */
class DemoEventSource extends EventTarget {
  static readonly CONNECTING = 0;
  static readonly OPEN = 1;
  static readonly CLOSED = 2;
  readonly url: string;
  readonly withCredentials = true;
  readyState = DemoEventSource.CONNECTING;
  onerror: ((event: Event) => void) | null = null;

  constructor(url: string | URL) {
    super();
    this.url = String(url);
    setTimeout(() => {
      if (this.readyState === DemoEventSource.CLOSED) return;
      this.readyState = DemoEventSource.OPEN;
      const prices = demoPrices(this.url);
      this.dispatchEvent(new MessageEvent("prices", { data: JSON.stringify(prices) }));
    }, 300);
  }

  close(): void {
    this.readyState = DemoEventSource.CLOSED;
  }
}

/**
 * Liga o modo de demonstração (`npm run dev:demo`): a API inteira é o banco
 * falso dos testes, servido pelo service worker do msw no próprio navegador.
 * Nada sai da máquina e nenhum dado é real. Recarregar a página volta ao
 * começo.
 */
export async function startDemo(): Promise<void> {
  window.EventSource = DemoEventSource as unknown as typeof EventSource;
  // Um FII híbrido e um fundo de fundos fictícios: a Análise mostra um de cada tipo.
  getDb().assets.push(...demoExtraAssets());
  // Um Treasury americano fictício na Renda Fixa Internacional (a aba "Título" da folha).
  getDb().assets.push(treasuryAsset());
  seedDemoAutoAnswers(getDb().assets);
  seedDemoPortfolios();
  seedDemoContributions();
  seedDemoAssistants();
  const worker = setupWorker(...demoIconsHandlers, ...demoHandlers, ...allHandlers, ...usTreasuryHandlers);
  await worker.start({ onUnhandledRequest: "bypass", quiet: true });
}
