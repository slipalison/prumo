import { motion } from "motion/react";
import { useEffect, useLayoutEffect, useRef } from "react";
import { useInfo, useMe, usePortfolio } from "../api/queries";
import type { Portfolio } from "../api/types";
import { AuroraBackground } from "../components/AuroraBackground";
import { ErrorState } from "../components/ErrorState";
import { Page } from "../components/Layout";
import { NavBar } from "../components/NavBar";
import { ScreenSkeleton } from "../components/Skeleton";
import { SubNav } from "../components/SubNav";
import { AllScopeNote, ChoosePortfolio } from "../features/portfolios/AllScope";
import { arrive, followHistory } from "../lib/historyEntry";
import { screenTransition } from "../lib/motion";
import { hashSegments, useHash, useRoute } from "../lib/route";
import { NavAreasContext } from "./navContext";
import { useIsAllScope } from "./portfolioScope";
import { pagePath, pageTitle, resolvePage, type NavPage } from "./navigation";
import { AREA_IDS, NAV_AREAS } from "./routes";
import { ScreenBoundary } from "./ScreenBoundary";
import { useLivePrices } from "./useLivePrices";
import { useSearchShortcut } from "./useSearchShortcut";

/**
 * A tela nova abre do topo; o Voltar, o Avançar e o recarregar, no ponto em que
 * a pessoa estava (`lib/historyEntry.ts`). Sem animação de rolagem: um salto
 * seco não incomoda quem pede menos movimento, e a tela já entra com o próprio
 * fade. Roda antes de o navegador pintar a tela (efeito de layout). `place` é a
 * tela sem o recorte: o `?periodo=` não a muda, e o ativo da página do ativo, sim.
 */
function useScrollPosition(hash: string, place: string): void {
  const previous = useRef(place);
  useLayoutEffect(followHistory, []);
  useLayoutEffect(() => {
    const isNewPlace = previous.current !== place;
    previous.current = place;
    arrive(isNewPlace);
  }, [hash, place]);
}

/**
 * A página de agora. Em "Todas" (a soma das carteiras, só de leitura), a que
 * vale para uma carteira só pede a carteira: a tela inteira (Aportar) ou só a
 * escrita (mudar as metas, importar da B3).
 */
function Screen({ page, portfolio }: Readonly<{ page: NavPage; portfolio: Portfolio }>) {
  const all = useIsAllScope();
  const { Screen: Current } = page;
  if (all && page.singleReason !== undefined) {
    return <ChoosePortfolio screen={page.label} reason={page.singleReason} />;
  }
  if (all && page.singleAction !== undefined) {
    return (
      <Page>
        <section className="single-scope" aria-label={page.label}>
          <h1 className="page-header__title">{page.label}</h1>
          <AllScopeNote action={page.singleAction} />
        </section>
      </Page>
    );
  }
  return <Current portfolio={portfolio} />;
}

/** O Início: para onde leva o aviso da tela que caiu. */
const [HOME_AREA] = NAV_AREAS;
const HOME_HREF = `#/${pagePath(HOME_AREA, HOME_AREA.pages[0])}`;

export function Shell() {
  const { id, section } = useRoute(AREA_IDS);
  const { area, page } = resolvePage(NAV_AREAS, id, section);
  const portfolio = usePortfolio();
  const me = useMe();
  const info = useInfo();
  const mainRef = useRef<HTMLElement>(null);
  useLivePrices(portfolio.isSuccess);
  useSearchShortcut();

  const screenKey = `${area.id}/${page.id}`;
  const hash = useHash();
  useScrollPosition(hash, [screenKey, ...hashSegments(hash).slice(2)].join("/"));

  const title = pageTitle(area, page);
  useEffect(() => {
    document.title = title;
  }, [title]);

  return (
    <NavAreasContext.Provider value={NAV_AREAS}>
      <button type="button" className="skip-link" onClick={() => mainRef.current?.focus()}>
        Pular para o conteúdo
      </button>
      <AuroraBackground />
      <div className="layout">
        <NavBar area={area.id} email={me.data?.email} version={info.data?.version} />
        <main ref={mainRef} className="main" tabIndex={-1}>
          <SubNav area={area} current={page} />
          {portfolio.isPending && <ScreenSkeleton />}
          {portfolio.isError && <ErrorState error={portfolio.error} onRetry={() => void portfolio.refetch()} />}
          {/* A tela nova entra com o próprio fade e a antiga sai na hora (a `key`
              remonta). Sem `AnimatePresence`: no modo "wait" ele segurava a tela vazia
              até a saída acabar (~0,3 s, e ~0,8 s quando a subnavegação aparecia ou
              sumia junto: o botão do `Segmented`, então com `layoutId`, animava o
              deslocamento e prendia a saída; docs/layout.md, "Troca de tela"). Sem ele
              também não há contexto de presença para bloquear a entrada de quem nasce
              na primeira tela. */}
          {portfolio.data && (
            <motion.div key={screenKey} className="route" initial={screenTransition.initial} animate={screenTransition.animate}>
              <ScreenBoundary
                name={page.label}
                hash={hash}
                homeHref={area === HOME_AREA ? undefined : HOME_HREF}
                onRetried={() => mainRef.current?.focus({ preventScroll: true })}
              >
                <Screen page={page} portfolio={portfolio.data} />
              </ScreenBoundary>
            </motion.div>
          )}
        </main>
      </div>
    </NavAreasContext.Provider>
  );
}
