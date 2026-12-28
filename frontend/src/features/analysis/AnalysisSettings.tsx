import { useEffect, useId, useMemo, useState, type ReactNode } from "react";
import { errorMessage } from "../../api/client";
import type { AnalysisConfig, AnalysisRuleId, ConfigRequest, DimensionId, RuleChange, RuleConfig } from "../../api/analysisTypes";
import { GlassCard } from "../../components/GlassCard";
import { InfoTip } from "../../components/InfoTip";
import { Grid, Page, PageHeader, Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { SaveBar } from "../../components/SaveBar";
import { Skeleton } from "../../components/Skeleton";
import { TermText } from "../../components/TermText";
import { useToast } from "../../components/toastContext";
import { COUNT_MAX, DIMENSION_TEXT, RULE_TEXT, ruleName } from "../../lib/analysisText";
import { brickTargetMath, cdiText, paperTargetMath, realRateText } from "../../lib/ceilingText";
import { parseDecimal } from "../../lib/format";
import { jumpTo } from "../../lib/jumpTo";
import { hashQuery } from "../../lib/route";
import { isReturning } from "../../lib/historyEntry";
import { formatRuleValue, thresholdError } from "../../lib/healthText";
import { countChanges } from "./settingsStory";
import { useAnalysisConfig, useSaveAnalysisConfig } from "./useAnalysis";
import { useIsAllScope } from "../../app/portfolioScope";

/**
 * As dimensões em duas colunas, na ordem da tela (uma coluna só no celular):
 * as duas pilhas ficam com altura parecida (10 + 6 + 1 regras e 9 + 8).
 */
const COLUMNS: [DimensionId[], DimensionId[]] = [
  ["diversification", "dividends"],
  ["returns", "quality"],
];

type Draft = {
  rules: Record<AnalysisRuleId, { enabled: boolean; threshold: string }>;
  bazinYield: string;
  bazinYieldUs: string;
  brickPremium: string;
  paperPremium: string;
};

const text = (value: number | null): string => (value === null ? "" : String(value).replace(".", ","));

function toDraft(config: AnalysisConfig): Draft {
  return {
    rules: Object.fromEntries(config.rules.map((r) => [r.rule, { enabled: r.enabled, threshold: text(r.threshold) }])) as Draft["rules"],
    bazinYield: text(config.bazin_yield),
    bazinYieldUs: text(config.bazin_yield_us),
    brickPremium: text(config.market.brick_premium),
    paperPremium: text(config.market.paper_premium),
  };
}

/** O rendimento-alvo do Bazin: percentual maior que 0 e até 100, com até duas casas. */
const bazinError = (value: string) => thresholdError("percent", parseDecimal(value));

/** O prêmio de um tipo de FII: de 0 a 20 pontos percentuais, com até duas casas. */
function premiumError(value: string): string | null {
  const number = parseDecimal(value);
  if (number === null || number < 0 || number > 20) return "Use de 0 a 20 pontos percentuais.";
  if (Math.round(number * 100) !== number * 100) return "Use até duas casas decimais.";
  return null;
}

type PremiumKey = "brickPremium" | "paperPremium";

/** O rendimento-alvo padrão do Bazin dos EUA (o mesmo do servidor). */
const DEFAULT_BAZIN_YIELD_US = 3;

/** Um número do rascunho que mudou e é válido; senão `undefined`. */
function changedNumber(now: string, before: string): number | undefined {
  const value = parseDecimal(now);
  return now !== before && value !== null ? value : undefined;
}

/** As regras que mudaram em relação ao que está salvo (ligar/desligar e o limite). */
function ruleChanges(rules: readonly RuleConfig[], draft: Draft, saved: Draft): NonNullable<ConfigRequest["rules"]> {
  const changed: NonNullable<ConfigRequest["rules"]> = {};
  for (const rule of rules) {
    const now = draft.rules[rule.rule];
    const before = saved.rules[rule.rule];
    const change: RuleChange = {};
    if (now.enabled !== before.enabled) change.enabled = now.enabled;
    const threshold = rule.default_threshold === null ? undefined : changedNumber(now.threshold, before.threshold);
    if (threshold !== undefined) change.threshold = threshold;
    if (Object.keys(change).length > 0) changed[rule.rule] = change;
  }
  return changed;
}

/** O corpo do PUT: só o que mudou e está válido. */
function changesOf(rules: readonly RuleConfig[], draft: Draft, saved: Draft): ConfigRequest {
  const body: ConfigRequest = {};
  const changedRules = ruleChanges(rules, draft, saved);
  if (Object.keys(changedRules).length > 0) body.rules = changedRules;
  const bazin = changedNumber(draft.bazinYield, saved.bazinYield);
  if (bazin !== undefined) body.bazin_yield = bazin;
  const bazinUs = changedNumber(draft.bazinYieldUs, saved.bazinYieldUs);
  if (bazinUs !== undefined) body.bazin_yield_us = bazinUs;
  const brick = changedNumber(draft.brickPremium, saved.brickPremium);
  if (brick !== undefined) body.brick_premium = brick;
  const paper = changedNumber(draft.paperPremium, saved.paperPremium);
  if (paper !== undefined) body.paper_premium = paper;
  return body;
}

/** O painel das referências: a Página do ativo leva para cá (`?secao=referencias-de-preco`). */
const REFERENCES_PANEL_ID = "referencias-de-preco";

/**
 * Ajustes, Análise: liga, desliga e escolhe o limite de cada regra da Análise
 * (e o rendimento-alvo da referência de Bazin). O que era a "Saúde da
 * carteira" é a Análise; o endereço antigo (`#/ajustes/saude`) leva para cá.
 */
export function AnalysisSettings() {
  const config = useAnalysisConfig();
  const all = useIsAllScope();

  return (
    <Page className="analysis-settings">
      <PageHeader
        title="Regras da análise"
        summary={
          all
            ? "Em Todas, as regras são as da carteira 1, só para ler: cada carteira muda as dela. O rendimento-alvo do Bazin e os prêmios dos FIIs são seus e valem em todas."
            : undefined
        }
        infoLabel="Sobre as regras da análise"
        info={
          <>
            Cada regra é uma pergunta com um limite que é seu: você liga, desliga e escolhe o número. A pontuação de uma
            dimensão é só o percentual das regras ligadas, com dado, que estão ok.
          </>
        }
        actions={
          <a className="link-btn" href="#/analise">
            Ver a análise
          </a>
        }
      />

      {config.isPending && (
        <GlassCard as="section" aria-label="Carregando as regras" className="analysis__loading">
          <Skeleton height={28} width="55%" />
          <Skeleton height={64} />
        </GlassCard>
      )}
      {config.isError && (
        <GlassCard as="section" role="alert" className="analysis__error">
          <p>{errorMessage(config.error)}</p>
          <MagneticButton variant="ghost" magnetic={false} onClick={() => void config.refetch()}>
            Tentar de novo
          </MagneticButton>
        </GlassCard>
      )}
      {config.data && <RulesCard config={config.data} />}
    </Page>
  );
}

function RulesCard({ config }: Readonly<{ config: AnalysisConfig }>) {
  const saved = useMemo(() => toDraft(config), [config]);
  const [draft, setDraft] = useState<Draft>(saved);
  const [touched, setTouched] = useState(false);
  const save = useSaveAnalysisConfig();
  const toast = useToast();
  const baseId = useId();
  // Em "Todas" a regra é da carteira (só leitura); o Bazin e os prêmios são da pessoa.
  const rulesLocked = useIsAllScope();

  // Enquanto a pessoa não mexeu, a tela acompanha o que o servidor diz.
  useEffect(() => {
    if (!touched) setDraft(saved);
  }, [saved, touched]);

  // Vindo de "Mudar o rendimento-alvo" na Página do ativo, o painel das referências vem para a tela.
  useEffect(() => {
    if (hashQuery(window.location.hash).get("secao") === REFERENCES_PANEL_ID && !isReturning()) jumpTo(REFERENCES_PANEL_ID);
  }, []);

  const errors = useMemo(() => {
    const found: Partial<Record<AnalysisRuleId | "bazin" | "bazinUs" | PremiumKey, string>> = {};
    for (const rule of config.rules) {
      if (rule.default_threshold === null || !draft.rules[rule.rule].enabled) continue;
      const message = thresholdError(rule.unit, parseDecimal(draft.rules[rule.rule].threshold), COUNT_MAX[rule.rule]);
      if (message) found[rule.rule] = message;
    }
    const bazin = bazinError(draft.bazinYield);
    if (bazin) found.bazin = bazin;
    const bazinUs = bazinError(draft.bazinYieldUs);
    if (bazinUs) found.bazinUs = bazinUs;
    for (const key of ["brickPremium", "paperPremium"] as const) {
      const message = premiumError(draft[key]);
      if (message) found[key] = message;
    }
    return found;
  }, [config, draft]);

  const changes = useMemo(() => changesOf(config.rules, draft, saved), [config, draft, saved]);

  const changeCount = countChanges(changes);
  const invalidCount = Object.keys(errors).length;

  const edit = (rule: AnalysisRuleId, patch: Partial<Draft["rules"][AnalysisRuleId]>) => {
    setTouched(true);
    setDraft((current) => ({ ...current, rules: { ...current.rules, [rule]: { ...current.rules[rule], ...patch } } }));
  };

  const submit = () => {
    save.mutate(changes, {
      onSuccess: () => {
        setTouched(false);
        toast({ tone: "success", message: "Regras salvas." });
      },
      onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
    });
  };

  const row = (rule: RuleConfig, seen: Set<string>) => {
    const copy = RULE_TEXT[rule.rule];
    const id = `${baseId}-${rule.rule}`;
    const state = draft.rules[rule.rule];
    const error = errors[rule.rule];
    const editable = rule.default_threshold !== null;
    const defaultText = text(rule.default_threshold);

    return (
      <li key={rule.rule} className="rule-row">
        <div className="rule-row__main">
          <div className="rule-row__sentence">
            <span className="rule-row__lead">
              <TermText seen={seen}>{copy.lead}</TermText>
            </span>
            {editable && (
              <span className="rule-row__field">
                <input
                  id={`${id}-limit`}
                  className="text-input rule-row__input"
                  inputMode="decimal"
                  value={state.threshold}
                  aria-label={`Limite: ${ruleName(rule.rule)}`}
                  aria-invalid={error ? true : undefined}
                  aria-describedby={error ? `${id}-error` : undefined}
                  disabled={rulesLocked || !state.enabled}
                  onChange={(event) => edit(rule.rule, { threshold: event.target.value })}
                />
                {rule.unit === "percent" && <span className="rule-row__unit">%</span>}
              </span>
            )}
            {copy.tail && (
              <span className="rule-row__tail">
                <TermText seen={seen}>{copy.tail}</TermText>
              </span>
            )}
            <InfoTip label={`Por que: ${ruleName(rule.rule)}`}>{copy.why}</InfoTip>
          </div>
          {error && state.enabled && (
            <p id={`${id}-error`} className="rule-row__error" role="alert">
              {error}
            </p>
          )}
          {!rulesLocked && editable && state.threshold !== defaultText && rule.default_threshold !== null && (
            <div className="rule-row__meta">
              <button type="button" className="link-btn" onClick={() => edit(rule.rule, { threshold: defaultText })}>
                Voltar para {formatRuleValue(rule.unit, rule.default_threshold)}
              </button>
            </div>
          )}
        </div>
        <input
          id={`${id}-switch`}
          type="checkbox"
          role="switch"
          className="switch"
          aria-label={ruleName(rule.rule)}
          checked={state.enabled}
          disabled={rulesLocked}
          onChange={(event) => edit(rule.rule, { enabled: event.target.checked })}
        />
      </li>
    );
  };

  type ValueRow = {
    id: string;
    label: string;
    unit: string;
    value: string;
    error: string | undefined;
    onChange: (value: string) => void;
    /** O padrão de fábrica, para o "Voltar para". */
    defaultValue?: number;
    /** Como o padrão se escreve depois do número: " p.p." (prêmio) ou "%" (rendimento-alvo). */
    defaultSuffix?: string;
    tip?: ReactNode;
  };

  /** Uma linha com campo numérico (o rendimento-alvo, um prêmio). */
  const valueRow = ({ id, label, unit, value, error, onChange, defaultValue, defaultSuffix = " p.p.", tip }: ValueRow, seen: Set<string>) => (
    <li className="rule-row">
      <div className="rule-row__main">
        <div className="rule-row__sentence">
          {/* Sem <label>: um botão de termo dentro dele não é HTML válido; o campo é nomeado pelo texto. */}
          <span id={`${id}-label`} className="rule-row__lead">
            <TermText seen={seen}>{label}</TermText>
          </span>
          <span className="rule-row__field">
            <input
              id={id}
              className="text-input rule-row__input"
              inputMode="decimal"
              value={value}
              aria-labelledby={`${id}-label`}
              aria-invalid={error ? true : undefined}
              aria-describedby={error ? `${id}-error` : undefined}
              onChange={(event) => {
                setTouched(true);
                onChange(event.target.value);
              }}
            />
            <span className="rule-row__unit">
              <TermText seen={seen}>{unit}</TermText>
            </span>
          </span>
          {tip && <InfoTip label={`Sobre: ${label}`}>{tip}</InfoTip>}
        </div>
        {error && (
          <p id={`${id}-error`} className="rule-row__error" role="alert">
            {error}
          </p>
        )}
        {defaultValue !== undefined && value !== text(defaultValue) && (
          <div className="rule-row__meta">
            <button
              type="button"
              className="link-btn"
              onClick={() => {
                setTouched(true);
                onChange(text(defaultValue));
              }}
            >
              Voltar para {text(defaultValue)}
              {defaultSuffix}
            </button>
          </div>
        )}
      </div>
    </li>
  );

  // Cada painel é um bloco: a sigla leva a marca na primeira vez em que ele a apresenta.
  const panel = (group: DimensionId) => {
    const seen = new Set<string>();
    return (
      <Panel key={group} className="rules-panel" title={DIMENSION_TEXT[group].title} info={DIMENSION_TEXT[group].lead}>
        <ul className="rule-list">{config.rules.filter((r) => r.dimension === group).map((rule) => row(rule, seen))}</ul>
      </Panel>
    );
  };
  const referenceSeen = new Set<string>();

  return (
    <>
      <Grid cols={2} alignStart>
        <div className="rules-column">
          {COLUMNS[0].map(panel)}
          <Panel
            id={REFERENCES_PANEL_ID}
            tabIndex={-1}
            className="rules-panel"
            title="Referências de preço"
            infoLabel="Sobre o rendimento-alvo e os prêmios"
            info="O Bazin é a média anual de dividendos por cota dividida pelo rendimento-alvo. O Rendimento dos FIIs divide os proventos de 12 meses pelo alvo do tipo: juro real do Tesouro mais o prêmio do tijolo, ou CDI líquido mais o prêmio do papel. São referências públicas, não recomendação."
          >
            <ul className="rule-list">
              {valueRow({
                id: `${baseId}-bazin-yield`,
                label: "Rendimento-alvo do Bazin",
                unit: "% ao ano",
                value: draft.bazinYield,
                error: errors.bazin,
                onChange: (value) => setDraft((current) => ({ ...current, bazinYield: value })),
              }, referenceSeen)}
              {valueRow({
                id: `${baseId}-bazin-yield-us`,
                label: "Rendimento-alvo do Bazin nos EUA",
                unit: "% ao ano",
                value: draft.bazinYieldUs,
                error: errors.bazinUs,
                onChange: (value) => setDraft((current) => ({ ...current, bazinYieldUs: value })),
                defaultValue: DEFAULT_BAZIN_YIELD_US,
                defaultSuffix: "%",
                tip: "O Bazin dos papéis dos EUA, em dólar, na Página do ativo: a média de dividendos por ação dividida por este alvo. Separado do da B3 porque o dividendo de lá rende outra coisa (e tem 30% retidos na fonte).",
              }, referenceSeen)}
              {valueRow({
                id: `${baseId}-brick-premium`,
                label: "Prêmio do FII de tijolo",
                unit: "p.p. sobre o juro real",
                value: draft.brickPremium,
                error: errors.brickPremium,
                onChange: (value) => setDraft((current) => ({ ...current, brickPremium: value })),
                defaultValue: config.market.default_brick_premium,
                tip: (
                  <>
                    Sobre o {realRateText(config.market)}.{" "}
                    {brickTargetMath(config.market) ? `Alvo de hoje: ${brickTargetMath(config.market)}.` : ""} O prêmio paga o
                    risco do imóvel (vacância, inadimplência) acima do título público.
                  </>
                ),
              }, referenceSeen)}
              {valueRow({
                id: `${baseId}-paper-premium`,
                label: "Prêmio do FII de papel",
                unit: "p.p. sobre o CDI líquido",
                value: draft.paperPremium,
                error: errors.paperPremium,
                onChange: (value) => setDraft((current) => ({ ...current, paperPremium: value })),
                defaultValue: config.market.default_paper_premium,
                tip: (
                  <>
                    Sobre o {cdiText(config.market)}.{" "}
                    {paperTargetMath(config.market) ? `Alvo de hoje: ${paperTargetMath(config.market)}.` : ""} O prêmio paga o
                    risco de crédito dos recebíveis acima do CDI.
                  </>
                ),
              }, referenceSeen)}
            </ul>
            <p className="rules-market" aria-live="polite">
              <span>Hoje: {realRateText(config.market)}.</span> <span>{cdiText(config.market)}.</span>
            </p>
          </Panel>
        </div>
        <div className="rules-column">{COLUMNS[1].map(panel)}</div>
      </Grid>

      <SaveBar
        changes={changeCount}
        invalid={invalidCount}
        saving={save.isPending}
        saveLabel="Salvar regras"
        onSave={submit}
        onDiscard={() => {
          setTouched(false);
          setDraft(saved);
        }}
      />
    </>
  );
}
