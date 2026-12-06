import { useEffect, useId, useState } from "react";
import { useBasketPages, useBasketSettings, useSaveBasketSettings } from "../../api/basket";
import type { BasketSettings, Candidate, CandidatesPage } from "../../api/basketTypes";
import { errorMessage } from "../../api/client";
import type { StrategiesResponse, StrategyClassShare } from "../../api/strategyTypes";
import { ASSET_CLASSES, type AssetClass } from "../../api/types";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { useToast } from "../../components/toastContext";
import { jumpTo } from "../../lib/jumpTo";
import { hashQuery, navigate } from "../../lib/route";
import { AddAssetSheet } from "../portfolio/AddAssetSheet";
import { CriteriaSheet, type CriteriaTarget } from "../market/CriteriaParts";
import { BasketClassPanel } from "./BasketClassPanel";
import { BasketRule } from "./BasketRule";
import { BASKET_ANCHOR, basketSummary } from "./basketStory";
import { defaultShares } from "./strategyStory";
import "./basket.css";

/*
 * Visão 7 de Estratégias, "A cesta, a régua inteira" (telas-f2-h § 1.2): a
 * regra no topo, sempre à vista, e um painel por classe, todos abertos. A
 * cesta é dos critérios da pessoa aplicados a dado público; quem está fora da
 * carteira leva o aviso fixo e nunca recebe dinheiro no Aportar.
 */

type BasketViewProps = {
  data: StrategiesResponse;
  /** As classes escolhidas na tela (`null`: as do servidor). */
  shares: StrategyClassShare[] | null;
  onShares: (shares: StrategyClassShare[] | null) => void;
};

/** O ativo que a pessoa quer cadastrar, com a classe da cesta de onde veio. */
type Adding = { symbol: string; assetClass: AssetClass };

/** Chegando do Aportar ("Ver a cesta", `?secao=estrategias-cesta`), a visão vem para a tela quando a cesta chega. */
function useArrival(ready: boolean) {
  useEffect(() => {
    if (ready && hashQuery(window.location.hash).get("secao") === BASKET_ANCHOR) jumpTo(BASKET_ANCHOR);
  }, [ready]);
}

export function BasketView({ data, shares, onShares }: Readonly<BasketViewProps>) {
  const entry = data.strategies.find((e) => e.params.kind === "basket");
  if (!entry || entry.params.kind !== "basket") return null;
  return <Basket data={data} serverShares={entry.params.classes} shares={shares} onShares={onShares} />;
}

type BasketProps = Omit<BasketViewProps, "data"> & { data: StrategiesResponse; serverShares: StrategyClassShare[] };

function Basket({ data, serverShares, shares, onShares }: Readonly<BasketProps>) {
  const toast = useToast();
  const titleId = useId();
  const settings = useBasketSettings();
  const save = useSaveBasketSettings();
  const [draft, setDraft] = useState<BasketSettings | null>(null);
  const [opened, setOpened] = useState<CriteriaTarget | null>(null);
  const [adding, setAdding] = useState<Adding | null>(null);
  const chosen = shares ?? serverShares;
  const classes = chosen.map((s) => s.asset_class);
  const queries = useBasketPages(classes, data.objective_id, draft, settings.data !== undefined);
  const pages = new Map<AssetClass, CandidatesPage>();
  queries.forEach((q, i) => {
    const c = classes[i];
    if (c && q.data) pages.set(c, q.data);
  });
  const loaded = queries.flatMap((q) => (q.data ? [q.data] : []));
  const ready = loaded.length === classes.length && loaded.length > 0;
  useArrival(ready);

  // As classes da carteira, na ordem da Carteira (as que têm meta ou valor).
  const balanced = data.strategies.find((e) => e.params.kind === "balanced");
  const portfolioClasses = ASSET_CLASSES.filter((c) => balanced?.classes_once.some((k) => k.asset_class === c));
  const toggle = (assetClass: AssetClass) => {
    const next = classes.includes(assetClass) ? classes.filter((c) => c !== assetClass) : [...classes, assetClass];
    const ordered = (balanced?.classes_once ?? [])
      .filter((k) => next.includes(k.asset_class))
      .map((k) => ({ asset_class: k.asset_class, percent: k.percent_before, target_percent: k.target_percent }));
    onShares(defaultShares(ordered));
  };

  const onSave = (next: BasketSettings) =>
    save.mutate(next, {
      onSuccess: () => {
        setDraft(null);
        toast({ tone: "success", message: "Regra da cesta guardada." });
      },
      onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
    });

  return (
    <section id={BASKET_ANCHOR} className="basket" aria-labelledby={titleId} tabIndex={-1}>
      <header className="basket__head">
        <h2 id={titleId} className="basket__title">
          A cesta, a régua inteira
        </h2>
        {ready && <p className="basket__summary">{basketSummary(loaded)}</p>}
      </header>
      <Panel title="A regra da cesta" titleAs="h3" className="basket-rule-panel">
        {settings.data ? (
          <BasketRule
            classes={portfolioClasses}
            shares={chosen}
            pages={pages}
            onToggle={toggle}
            saved={settings.data}
            draft={draft}
            onDraft={setDraft}
            onSave={onSave}
            saving={save.isPending}
          />
        ) : (
          <Skeleton height={120} />
        )}
        {settings.isError && (
          <p className="form-error" role="alert">
            Não consegui ler a regra da cesta agora. {errorMessage(settings.error)}
          </p>
        )}
      </Panel>
      {queries.map((query, i) => (
        <BasketClassPanel
          key={classes[i]}
          query={query}
          onOpen={(row) => setOpened({ symbol: row.symbol, market: row.market, assetClass: row.asset_class })}
          onAdd={(row: Candidate) => setAdding({ symbol: row.symbol, assetClass: row.asset_class })}
        />
      ))}
      <CriteriaSheet
        target={opened}
        onClose={() => setOpened(null)}
        onAdd={(symbol) => {
          const row = loaded.flatMap((p) => p.rows).find((r) => r.symbol === symbol);
          setOpened(null);
          if (row) setAdding({ symbol, assetClass: row.asset_class });
        }}
      />
      <AddAssetSheet
        open={adding !== null}
        initialClass={adding?.assetClass}
        initialSymbol={adding?.symbol}
        onClose={() => setAdding(null)}
        onCreated={(asset) => {
          setAdding(null);
          // O questionário só existe depois do cadastro: a folha abre na aba Nota.
          navigate(`carteira?ativo=${encodeURIComponent(asset.symbol ?? "")}&aba=nota`);
        }}
      />
    </section>
  );
}
