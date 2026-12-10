import { useState, type ReactNode } from "react";
import { useCurrentPortfolioId, useIsAllScope } from "../../app/portfolioScope";
import { useAssetChanges } from "../../api/assistants";
import type { AnswerMarket } from "../../api/answersTypes";
import type { MarketRates } from "../../api/ceilingTypes";
import { errorMessage } from "../../api/client";
import { useMarketReferences, useUsReferences } from "../../api/priceReferences";
import type {
  BazinDetail,
  CombinedDetail,
  FundReferences,
  GrahamDetail,
  MarketReferences,
  PageRefValue,
  UsGrahamDetail,
  UsReferences,
} from "../../api/priceReferencesTypes";
import { HowToRead } from "../../components/HowToRead";
import { IconInfo } from "../../components/icons";
import { Panel } from "../../components/Layout";
import { PriceRefScale, type ScaleMark } from "../../components/PriceRefScale";
import { Skeleton } from "../../components/Skeleton";
import { TermText } from "../../components/TermText";
import { METHOD_LABEL } from "../../lib/ceilingText";
import { formatBRL, formatUSD } from "../../lib/format";
import { useMoney } from "../../lib/privacy";
import { scaleMax } from "../../lib/refScale";
import { ceilingOrigin, ceilingTrail } from "../assistants/changesStory";
import { PriceToBook } from "../fundamentals/FundIndicators";
import { DividendWindows } from "./DividendWindows";
import { PageCeilingSheet } from "./PageCeilingSheet";
import { dayText } from "./profileText";
import {
  bazinGapText,
  ceilingLine,
  combinedNote,
  countText,
  DISTANCE_TIP,
  distance,
  distanceArrow,
  fundTargetName,
  fundTargetText,
  fundYieldGapText,
  fundYours,
  gapLine,
  grahamGapText,
  grahamSourceText,
  HOW_TO_READ_FUND,
  HOW_TO_READ_STOCK,
  missingValueText,
  navGapText,
  REFERENCE_NOTE,
  REFERENCES_SECTION_ID,
  referencesTitle,
  scaleSummary,
  stockYours,
  targetText,
  type NamedRef,
} from "./referencesText";

/*
 * "Referências de preço" na Página do ativo (ativo/designer.md § 1.7; o
 * acabamento em ativo/design-engineer.md § 5): o título é a conclusão, o aviso
 * fixo, a régua desde o zero, a lista dos métodos com a conta aberta à vista e,
 * no fim, a ligação com o teto (que é escolha da pessoa). Nada recolhido.
 */

const SECTION_NAME = "Referências de preço";
const SETTINGS_HREF = "#/ajustes/analise?secao=referencias-de-preco";

/** Como cada moeda se escreve na conta (com o olho fechado, a máscara). */
type Fmt = {
  unit: "R$" | "US$";
  money: (value: number) => string;
  /** "1,90", sem a unidade (o número sobre a barra). */
  amount: (value: number) => string;
  hidden: boolean;
  /** "≈ R$ 2.200,00" sob o valor em dólar; `null` em reais ou sem câmbio. */
  inReais: (value: number) => string | null;
};

const decimal2 = new Intl.NumberFormat("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
const MASK_USD = "US$ ••••";

function useFmt(currency: "BRL" | "USD", usdBrl: number | null = null): Fmt {
  const money = useMoney();
  if (currency === "BRL") {
    return { unit: "R$", money: money.brl, amount: (v) => decimal2.format(v), hidden: money.hidden, inReais: () => null };
  }
  return {
    unit: "US$",
    money: money.hidden ? () => MASK_USD : formatUSD,
    amount: (v) => decimal2.format(v),
    hidden: money.hidden,
    inReais: (v) => {
      if (usdBrl === null) return null;
      const reais = money.hidden ? money.brl(0) : formatBRL(v * usdBrl);
      return `≈ ${reais}`;
    },
  };
}

type Pointing = { pointed: string | null; onPoint: (id: string | null) => void };

type MethodRowProps = Pointing & {
  id: string;
  name: string;
  figure: PageRefValue;
  price: number | null;
  fmt: Fmt;
  /** O complemento da distância ("o menor dos dois: o Bazin"). */
  aside?: ReactNode;
  /** O que vem junto da distância na mesma linha (a régua do P/VP). */
  extra?: ReactNode;
  children?: ReactNode;
};

/** Uma linha da lista: nome e valor na mesma linha de base, a distância embaixo, depois a conta ou o motivo. */
function MethodRow({ id, name, figure: value, price, fmt, aside, extra, children, pointed, onPoint }: Readonly<MethodRowProps>) {
  const gap = gapLine(price, value.value);
  const arrowOf = distance(price, value.value);
  const reais = value.value === null ? null : fmt.inReais(value.value);
  return (
    <div
      className="ref-method"
      data-ref={id}
      data-pointed={pointed === id || undefined}
      onPointerEnter={() => onPoint(value.value === null ? null : id)}
      onPointerLeave={() => onPoint(null)}
    >
      <dt>{name}</dt>
      {value.value === null ? (
        <dd className="ref-method__value ref-method__value--none">{missingValueText(value.gap)}</dd>
      ) : (
        <dd className="ref-method__value">
          {fmt.money(value.value)}
          {reais && <span className="ref-method__reais">{reais}</span>}
        </dd>
      )}
      {gap && (
        <dd className="ref-method__gap">
          {arrowOf !== null && (
            <span className="ref-method__arrow" aria-hidden="true">
              {distanceArrow(arrowOf)}{" "}
            </span>
          )}
          {gap}
          {aside && <span className="ref-method__aside"> · {aside}</span>}
          {extra}
        </dd>
      )}
      {children}
    </div>
  );
}

function Why({ children }: Readonly<{ children: ReactNode }>) {
  return <dd className="ref-method__why">{children}</dd>;
}

function Note({ children }: Readonly<{ children: ReactNode }>) {
  return <dd className="ref-method__note">{children}</dd>;
}

/** Uma parte da conta: sem quebra por dentro; o espaço depois dela é onde a linha quebra. */
function MathPart({ children }: Readonly<{ children: ReactNode }>) {
  return (
    <>
      <span className="ref-math__part">{children}</span>{" "}
    </>
  );
}

/** A conta aberta: as partes (`MathPart`) na ordem fixa da fórmula; o link à direita. */
function MathLine({ children, action }: Readonly<{ children: ReactNode; action?: ReactNode }>) {
  return (
    <dd className="ref-math">
      <span className="ref-math__parts">{children}</span>
      {action}
    </dd>
  );
}

const Op = ({ children }: Readonly<{ children: string }>) => <span className="ref-math__op">{children}</span>;

type BazinRowProps = Pointing & {
  symbol: string;
  bazin: BazinDetail;
  price: number | null;
  fmt: Fmt;
  /** "o seu rendimento-alvo" ou "o seu rendimento-alvo dos EUA". */
  targetName: string;
  lead: string;
};

function BazinRow({ symbol, bazin, price, fmt, targetName, lead, pointed, onPoint }: Readonly<BazinRowProps>) {
  const hasWindows = bazin.windows.some((w) => w.amount !== null);
  const target = targetText(bazin.target_yield);
  const yearsText = bazin.years === 1 ? "de 1 ano" : `de ${bazin.years ?? 5} anos`;
  return (
    <MethodRow id="bazin" name="Bazin" figure={bazin} price={price} fmt={fmt} pointed={pointed} onPoint={onPoint}>
      {bazin.value === null && <Why>{bazinGapText(bazin.gap, { symbol, money: fmt.money, noHistory: !hasWindows && bazin.gap === "no_dividends" })}</Why>}
      {hasWindows && <dd className="ref-math__lead">{lead}</dd>}
      {hasWindows && (
        <dd className="ref-method__chart">
          <DividendWindows windows={bazin.windows} average={bazin.annual_average} unit={fmt.unit} amount={fmt.amount} hidden={fmt.hidden} />
        </dd>
      )}
      {bazin.value !== null && bazin.annual_average !== null && (
        <>
          <MathLine
            action={
              <a className="link-btn" href={SETTINGS_HREF}>
                Mudar o rendimento-alvo
              </a>
            }
          >
            <MathPart>
              média {yearsText} <b>{fmt.money(bazin.annual_average)}</b>
            </MathPart>
            <MathPart>
              <Op>÷</Op> <b>{target}</b> ao ano
            </MathPart>
            <MathPart>({targetName})</MathPart>
            <MathPart>
              <Op>=</Op> <b>{fmt.money(bazin.value)}</b>
            </MathPart>
          </MathLine>
          <Note>É o preço em que a média de dividendos renderia {target} ao ano.</Note>
        </>
      )}
    </MethodRow>
  );
}

type GrahamRowProps = Pointing & {
  symbol: string;
  graham: GrahamDetail | UsGrahamDetail;
  price: number | null;
  fmt: Fmt;
  market: "b3" | "us";
};

function GrahamRow({ symbol, graham, price, fmt, market, pointed, onPoint }: Readonly<GrahamRowProps>) {
  const epsBasis = "eps_basis" in graham ? graham.eps_basis : null;
  const ctx = { symbol, money: fmt.money, eps: graham.eps, bvps: graham.bvps, filings: market === "us" ? ("SEC" as const) : ("CVM" as const) };
  return (
    <MethodRow id="graham" name="Graham" figure={graham} price={price} fmt={fmt} pointed={pointed} onPoint={onPoint}>
      {graham.value === null && <Why>{grahamGapText(graham.gap, ctx)}</Why>}
      {graham.value !== null && graham.eps !== null && graham.bvps !== null && (
        <>
          <MathLine>
            <MathPart>
              √(22,5 <Op>×</Op> LPA <b>{fmt.money(graham.eps)}</b>
            </MathPart>
            <MathPart>
              <Op>×</Op> VPA <b>{fmt.money(graham.bvps)}</b>)
            </MathPart>
            <MathPart>
              <Op>=</Op> <b>{fmt.money(graham.value)}</b>
            </MathPart>
          </MathLine>
          <Note>{grahamSourceText({ periodEnd: graham.period_end, shares: graham.shares, market, epsBasis })}</Note>
        </>
      )}
    </MethodRow>
  );
}

type CombinedRowProps = Pointing & {
  combined: CombinedDetail;
  first: NamedRef;
  second: NamedRef;
  price: number | null;
  fmt: Fmt;
  notApplicable?: string;
};

function CombinedRow({ combined, first, second, price, fmt, notApplicable, pointed, onPoint }: Readonly<CombinedRowProps>) {
  const both = first.value !== null && second.value !== null;
  const lowestName = combined.source ? METHOD_LABEL[combined.source] : null;
  const lowest = [first, second].find((ref) => ref.name === lowestName) ?? null;
  const other = lowest === first ? second : first;
  return (
    <MethodRow
      id="combined"
      name="Pelas duas"
      figure={combined}
      price={price}
      fmt={fmt}
      aside={both && lowestName ? `o menor dos dois: o ${lowestName}` : undefined}
      pointed={pointed}
      onPoint={onPoint}
    >
      {combined.value === null ? (
        <Why>{combinedNote({ lowest: null, other })}</Why>
      ) : (
        <Note>{both ? "Abaixo dele, o preço fica abaixo das duas referências." : combinedNote({ lowest, other, notApplicable })}</Note>
      )}
    </MethodRow>
  );
}

type FundRowsProps = Pointing & { symbol: string; fund: FundReferences; market: MarketRates; price: number | null; fmt: Fmt };

function NavRow({ symbol, fund, price, fmt, pointed, onPoint }: Readonly<FundRowsProps>) {
  const nav = fund.nav;
  const ratio = price !== null && nav.value !== null && nav.value > 0 ? price / nav.value : null;
  return (
    <MethodRow
      id="nav"
      name="VP"
      figure={nav}
      price={price}
      fmt={fmt}
      extra={
        ratio !== null && (
          <>
            {/* O espaço fica fora da caixa flexível, que o engoliria. */}{" "}
            <span className="ref-method__pvp">
              · P/VP <PriceToBook figure={{ value: ratio, gap: null }} />
            </span>
          </>
        )
      }
      pointed={pointed}
      onPoint={onPoint}
    >
      {nav.value === null && <Why>{navGapText(nav.gap, { symbol, money: fmt.money, reportDate: nav.as_of })}</Why>}
      {nav.value !== null && nav.net_assets !== null && nav.shares !== null && (
        <MathLine>
          <MathPart>
            Patrimônio líquido <b>{fmt.hidden ? fmt.money(0) : `R$ ${countText(nav.net_assets)}`}</b>
          </MathPart>
          <MathPart>
            <Op>÷</Op> <b>{countText(nav.shares)}</b> cotas
          </MathPart>
          <MathPart>
            <Op>=</Op> <b>{fmt.money(nav.value)}</b> por cota
          </MathPart>
        </MathLine>
      )}
      {nav.value !== null && <Note>{nav.as_of ? `Informe mensal da CVM de ${dayText(nav.as_of)}. ` : ""}É o preço de P/VP 1.</Note>}
    </MethodRow>
  );
}

function FundYieldRow({ symbol, fund, market, price, fmt, pointed, onPoint }: Readonly<FundRowsProps>) {
  const found = fund.fund_yield;
  const target = found.target;
  const explain = fundTargetText(fund, market);
  const premium = fund.fund_type === "brick" || fund.fund_type === "paper";
  return (
    <MethodRow id="fund_yield" name="Rendimento" figure={found} price={price} fmt={fmt} pointed={pointed} onPoint={onPoint}>
      {found.value === null && <Why>{fundYieldGapText(found.gap, { symbol, money: fmt.money })}</Why>}
      {found.value !== null && found.dividends_12m !== null && target && (
        <>
          <MathLine>
            <MathPart>
              Proventos por cota em 12 meses <b>{fmt.money(found.dividends_12m)}</b>
            </MathPart>
            <MathPart>
              <Op>÷</Op> {fundTargetName(fund)} <b>{targetText(target.percent)}</b>
            </MathPart>
            <MathPart>
              <Op>=</Op> <b>{fmt.money(found.value)}</b>
            </MathPart>
          </MathLine>
          {explain && (
            <dd className="ref-math ref-math--explain">
              <span>{explain}</span>
              {premium && (
                <a className="link-btn" href={SETTINGS_HREF}>
                  Mudar o prêmio
                </a>
              )}
            </dd>
          )}
          <Note>É o preço em que os proventos de 12 meses renderiam o alvo do tipo do fundo.</Note>
        </>
      )}
    </MethodRow>
  );
}

/** O aviso fixo, à vista (D1.13): regra que vale sempre, não notícia — neutro, sem azul. */
function ReferenceNote() {
  return (
    <p className="ref-note" role="note">
      <IconInfo width={16} height={16} aria-hidden="true" />
      <span>{REFERENCE_NOTE}</span>
    </p>
  );
}

type ScaleProps = Pointing & { price: number | null; fmt: Fmt; refs: readonly NamedRef[] };

/** A régua com as referências que têm valor; sem nenhuma, nada (um trilho vazio seria cinza sem nome). */
function Scale({ price, fmt, refs, pointed, onPoint }: Readonly<ScaleProps>) {
  const marks: ScaleMark[] = refs
    .filter((ref): ref is NamedRef & { value: number } => ref.value !== null && ref.value > 0)
    .map((ref) => ({ id: idOfName(ref.name), label: ref.name, value: ref.value, text: fmt.money(ref.value) }));
  if (marks.length === 0) return null;
  const priceText = price === null ? "" : fmt.money(price);
  const max = scaleMax(
    price,
    marks.map((mark) => mark.value),
  );
  const label = scaleSummary({
    price,
    priceText,
    refs: marks.map((mark) => ({ name: mark.label, value: mark.value, text: mark.text })),
    maxText: fmt.money(max),
    zeroText: fmt.money(0),
  });
  return (
    <PriceRefScale
      price={price}
      priceText={priceText}
      marks={marks}
      ariaLabel={label}
      noPriceText="Sem preço de hoje para comparar"
      pointed={pointed}
      onPoint={onPoint}
    />
  );
}

const NAME_ID: Record<string, string> = { Bazin: "bazin", Graham: "graham", VP: "nav", Rendimento: "fund_yield" };
const idOfName = (name: string) => NAME_ID[name] ?? name;

/** O teto de agora escolhido pelo assistente: "Escolhido via MCP · Claude · 10/12/2026 11:32". */
type CeilingOrigin = { tag: string; when: string };

type CeilingRowProps = { text: string; action: "change" | "choose" | null; onAction?: () => void; href?: string; origin?: CeilingOrigin | null };

function CeilingRow({ text, action, onAction, href, origin = null }: Readonly<CeilingRowProps>) {
  const [seen] = useState(() => new Set<string>());
  const label = action === "choose" ? "Escolher o teto" : "Mudar o teto";
  let control: ReactNode = null;
  if (action && href) {
    control = (
      <a className="link-btn" href={href}>
        {label}
      </a>
    );
  } else if (action) {
    control = (
      <button type="button" className="link-btn" onClick={onAction}>
        {label}
      </button>
    );
  }
  return (
    <p className="ref-ceiling">
      <span className="ref-ceiling__text">
        <span>{text}</span>
        {origin && (
          <>
            {" "}
            {/* A origem fica onde o valor está, como o rastro de cada resposta; sem Desfazer aqui (o da faixa basta). */}
            <span className="ref-ceiling__origin">
              <span className="ref-ceiling__part">
                Escolhido{" "}
                <span className="auto-answer__tag">
                  <TermText seen={seen}>{origin.tag}</TermText>
                </span>
              </span>{" "}
              <span className="ref-ceiling__part">· {origin.when}</span>
            </span>
          </>
        )}
      </span>
      {control}
    </p>
  );
}

/**
 * O rastro do teto escolhido pelo assistente na carteira de agora: só com uma
 * carteira escolhida (não "Todas"), com o ativo nela e a mudança de teto mais
 * nova ainda valendo. O teto que entrou junto com o ativo não ganha rastro.
 */
function useCeilingOrigin(market: AnswerMarket, symbol: string, inPortfolio: boolean, allScope: boolean): CeilingOrigin | null {
  const changes = useAssetChanges(market, symbol);
  const portfolioId = useCurrentPortfolioId();
  if (!inPortfolio || allScope || !changes.data) return null;
  const trail = ceilingTrail(changes.data, portfolioId);
  return trail ? ceilingOrigin(trail) : null;
}

function RefsSkeleton({ symbol }: Readonly<{ symbol: string }>) {
  return (
    <output className="ref-skeleton" aria-label={`Carregando as referências de preço de ${symbol}`}>
      <Skeleton height={36} radius={10} />
      <Skeleton height={12} radius={999} />
      {[0, 1, 2].map((row) => (
        <span key={row} className="ref-skeleton__row">
          <Skeleton height={16} width="28%" radius={6} />
          <Skeleton height={24} width="22%" radius={6} />
        </span>
      ))}
    </output>
  );
}

function RefsError({ symbol, error, onRetry }: Readonly<{ symbol: string; error: unknown; onRetry: () => void }>) {
  return (
    <div className="asset-facts__error">
      <p className="form-error" role="alert">
        Não consegui calcular as referências de preço de {symbol} agora. {errorMessage(error)}
      </p>
      <button type="button" className="link-btn" onClick={onRetry}>
        Tentar de novo
      </button>
    </div>
  );
}

const PENDING = new Set(["dividends_pending", "fundamentals_pending"]);
const reading = (...values: PageRefValue[]) => values.every((value) => value.value === null) && values.some((value) => value.gap !== null && PENDING.has(value.gap));

/** O corpo da ação da B3: Bazin, Graham e as duas juntas. */
function StockBody({ refs, price, pointing }: Readonly<{ refs: MarketReferences & { stock: NonNullable<MarketReferences["stock"]> }; price: number | null; pointing: Pointing }>) {
  const fmt = useFmt("BRL");
  const { bazin, graham, combined } = refs.stock;
  const named: [NamedRef, NamedRef] = [
    { name: "Bazin", value: bazin.value },
    { name: "Graham", value: graham.value },
  ];
  return (
    <>
      <Scale price={price} fmt={fmt} refs={named} {...pointing} />
      <dl className="ref-methods">
        <BazinRow
          symbol={refs.symbol}
          bazin={bazin}
          price={price}
          fmt={fmt}
          targetName="o seu rendimento-alvo"
          lead="Dividendos por ação em cada 12 meses (brutos, pela data ex, do Yahoo):"
          {...pointing}
        />
        <GrahamRow symbol={refs.symbol} graham={graham} price={price} fmt={fmt} market="b3" {...pointing} />
        <CombinedRow combined={combined} first={named[0]} second={named[1]} price={price} fmt={fmt} {...pointing} />
      </dl>
      <HowToRead
        className="ref-how"
        yours={stockYours({ price, average: bazin.annual_average, target: bazin.target_yield, eps: graham.eps, bvps: graham.bvps })}
        measures={HOW_TO_READ_STOCK.measures}
        scale={HOW_TO_READ_STOCK.scale}
      />
    </>
  );
}

/** O corpo do FII: VP, Rendimento e os dois juntos. */
function FundBody({ refs, price, pointing }: Readonly<{ refs: MarketReferences & { fund: FundReferences }; price: number | null; pointing: Pointing }>) {
  const fmt = useFmt("BRL");
  const fund = refs.fund;
  const named: [NamedRef, NamedRef] = [
    { name: "VP", value: fund.nav.value },
    { name: "Rendimento", value: fund.fund_yield.value },
  ];
  const rows = { symbol: refs.symbol, fund, market: refs.market, price, fmt, ...pointing };
  return (
    <>
      <Scale price={price} fmt={fmt} refs={named} {...pointing} />
      <dl className="ref-methods">
        <NavRow {...rows} />
        <FundYieldRow {...rows} />
        <CombinedRow combined={fund.combined} first={named[0]} second={named[1]} price={price} fmt={fmt} {...pointing} />
      </dl>
      <HowToRead className="ref-how" yours={fundYours({ price, fund })} measures={HOW_TO_READ_FUND.measures} scale={HOW_TO_READ_FUND.scale} />
    </>
  );
}

function b3Title(refs: MarketReferences, price: number | null): string {
  if (refs.fund) {
    const { nav, fund_yield } = refs.fund;
    return referencesTitle({
      symbol: refs.symbol,
      price,
      refs: [
        { name: "VP", value: nav.value },
        { name: "Rendimento", value: fund_yield.value },
      ],
      reading: reading(nav, fund_yield),
    });
  }
  const stock = refs.stock;
  return referencesTitle({
    symbol: refs.symbol,
    price,
    refs: [
      { name: "Bazin", value: stock?.bazin.value ?? null },
      { name: "Graham", value: stock?.graham.value ?? null },
    ],
    reading: stock ? reading(stock.bazin, stock.graham) : false,
  });
}

/**
 * As referências de preço de uma ação, unit ou FII da B3, para quem está e
 * para quem não está na carteira. `livePrice` é o preço de agora da página
 * (o mesmo da faixa de números); sem ele, o preço que veio com as referências.
 */
export function MarketReferencesPanel({ symbol, livePrice }: Readonly<{ symbol: string; livePrice: number | null }>) {
  const query = useMarketReferences(symbol);
  const money = useMoney();
  const allScope = useIsAllScope();
  const [pointed, setPointed] = useState<string | null>(null);
  const [choosing, setChoosing] = useState(false);
  const refs = query.data;
  const pointing: Pointing = { pointed, onPoint: setPointed };
  const origin = useCeilingOrigin("b3", symbol, refs?.in_portfolio === true, allScope);

  if (!refs) {
    return (
      <Panel id={REFERENCES_SECTION_ID} tabIndex={-1} title={SECTION_NAME} className="asset-refs">
        {query.isError ? <RefsError symbol={symbol} error={query.error} onRetry={() => void query.refetch()} /> : <RefsSkeleton symbol={symbol} />}
      </Panel>
    );
  }
  const price = livePrice ?? refs.price;
  const ceiling = ceilingLine({ symbol: refs.symbol, inPortfolio: refs.in_portfolio, allScope, ceiling: refs.ceiling, money: money.brl });
  return (
    <Panel
      id={REFERENCES_SECTION_ID}
      tabIndex={-1}
      title={b3Title(refs, price)}
      info={DISTANCE_TIP}
      infoLabel="Como a distância é calculada"
      className="asset-refs"
    >
      <ReferenceNote />
      {refs.stock && <StockBody refs={{ ...refs, stock: refs.stock }} price={price} pointing={pointing} />}
      {refs.fund && <FundBody refs={{ ...refs, fund: refs.fund }} price={price} pointing={pointing} />}
      <CeilingRow text={ceiling.text} action={ceiling.action} onAction={() => setChoosing(true)} origin={origin} />
      <PageCeilingSheet refs={refs} open={choosing} onClose={() => setChoosing(false)} />
    </Panel>
  );
}

const NOT_FOR_REIT = "Graham não vale para REIT";

/** As referências de preço de uma ação ou REIT dos EUA, em dólar (D1.19). */
export function UsReferencesPanel({ symbol, livePrice }: Readonly<{ symbol: string; livePrice: number | null }>) {
  const query = useUsReferences(symbol);
  const money = useMoney();
  const allScope = useIsAllScope();
  const [pointed, setPointed] = useState<string | null>(null);
  const refs = query.data;
  const fmt = useFmt("USD", refs?.usd_brl?.rate ?? null);
  const pointing: Pointing = { pointed, onPoint: setPointed };

  if (!refs) {
    return (
      <Panel id={REFERENCES_SECTION_ID} tabIndex={-1} title={SECTION_NAME} className="asset-refs">
        {query.isError ? <RefsError symbol={symbol} error={query.error} onRetry={() => void query.refetch()} /> : <RefsSkeleton symbol={symbol} />}
      </Panel>
    );
  }
  return <UsReferencesBody refs={refs} price={livePrice ?? refs.price} fmt={fmt} pointing={pointing} allScope={allScope} usd={money.hidden ? () => MASK_USD : formatUSD} />;
}

type UsBodyProps = { refs: UsReferences; price: number | null; fmt: Fmt; pointing: Pointing; allScope: boolean; usd: (value: number) => string };

function UsReferencesBody({ refs, price, fmt, pointing, allScope, usd }: Readonly<UsBodyProps>) {
  const reit = refs.graham.gap === "not_for_reit";
  const origin = useCeilingOrigin("us", refs.symbol, refs.in_portfolio, allScope);
  const named: [NamedRef, NamedRef] = [
    { name: "Bazin", value: refs.bazin.value },
    { name: "Graham", value: refs.graham.value },
  ];
  const title = referencesTitle({
    symbol: refs.symbol,
    price,
    refs: named,
    reading: reading(refs.bazin, refs.graham) || (refs.sec_reason === "pending" && refs.bazin.value === null),
    notApplicable: reit ? NOT_FOR_REIT : undefined,
  });
  const ceiling = ceilingLine({ symbol: refs.symbol, inPortfolio: refs.in_portfolio, allScope, ceiling: refs.ceiling, money: usd, us: true });
  return (
    <Panel id={REFERENCES_SECTION_ID} tabIndex={-1} title={title} info={DISTANCE_TIP} infoLabel="Como a distância é calculada" className="asset-refs">
      <ReferenceNote />
      <Scale price={price} fmt={fmt} refs={named} {...pointing} />
      <dl className="ref-methods">
        <BazinRow
          symbol={refs.symbol}
          bazin={refs.bazin}
          price={price}
          fmt={fmt}
          targetName="o seu rendimento-alvo dos EUA"
          lead="Dividendos por ação em cada 12 meses (brutos, antes dos 30% retidos nos EUA, pela data ex, do Yahoo):"
          {...pointing}
        />
        <GrahamRow symbol={refs.symbol} graham={refs.graham} price={price} fmt={fmt} market="us" {...pointing} />
        <CombinedRow
          combined={refs.combined}
          first={named[0]}
          second={named[1]}
          price={price}
          fmt={fmt}
          notApplicable={reit ? "Graham não vale para REIT" : undefined}
          {...pointing}
        />
      </dl>
      <HowToRead
        className="ref-how"
        yours={stockYours({
          price,
          average: refs.bazin.annual_average,
          target: refs.bazin_yield_us,
          eps: reit ? null : refs.graham.eps,
          bvps: reit ? null : refs.graham.bvps,
          targetName: "o seu alvo dos EUA",
        })}
        measures={HOW_TO_READ_STOCK.measures}
        scale={HOW_TO_READ_STOCK.scale}
      />
      <CeilingRow text={ceiling.text} action={ceiling.action} href={`#/carteira?ativo=${encodeURIComponent(refs.symbol)}`} origin={origin} />
    </Panel>
  );
}
