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
import { screenTransition } from "../lib/motion";
import { useRoute } from "../lib/route";
import { NavAreasContext } from "./navContext";
import { useIsAllScope } from "./portfolioScope";
import { pageTitle, resolvePage, type NavPage } from "./navigation";
import { AREA_IDS, NAV_AREAS } from "./routes";
import { useLivePrices } from "./useLivePrices";
import { useSearchShortcut } from "./useSearchShortcut";

/**
 * Cada tela abre do topo, e não na rolagem da anterior. Sem animação de
 * rolagem: um salto seco não incomoda quem pede menos movimento, e a tela nova
 * já entra com o próprio fade. Roda antes de o navegador pintar a tela nova
 * (efeito de layout), e nunca na abertura: ali a rolagem é a que o navegador
 * restaurou.
 */
function useScrollToTopOnChange(screenKey: string): void {
  const previous = useRef(screenKey);
  useLayoutEffect(() => {
    if (previous.current === screenKey) return;
    previous.current = screenKey;
    window.scrollTo({ top: 0, left: 0, behavior: "instant" });
  }, [screenKey]);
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
  useScrollToTopOnChange(screenKey);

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
              <Screen page={page} portfolio={portfolio.data} />
            </motion.div>
          )}
        </main>
      </div>
    </NavAreasContext.Provider>
  );
}
