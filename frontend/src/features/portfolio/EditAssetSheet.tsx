import { useId, useState, type Dispatch, type ReactNode, type SetStateAction } from "react";
import { useFundProperties } from "../../api/fundProperties";
import { useTypicalMonths } from "../../api/typicalMonths";
import { useAssetReferences } from "../../api/ceiling";
import { errorMessage } from "../../api/client";
import { useDeleteAsset, useUpdateAsset } from "../../api/queries";
import type { FundReference, References, StockReference } from "../../api/ceilingTypes";
import type { Asset, AssetQuestionnaire, ChecklistQuestion, Checklists, Portfolio, UpdateAssetRequest } from "../../api/types";
import { TAX_INSTRUMENTS, type TaxInstrument } from "../../api/taxTypes";
import { IconAlert, IconChevronDown, IconSparkle, IconTrash } from "../../components/icons";
import { InfoTip } from "../../components/InfoTip";
import { Grid } from "../../components/Layout";
import { Term } from "../../components/Term";
import { MagneticButton } from "../../components/MagneticButton";
import { MoneyInput } from "../../components/MoneyInput";
import { QuantityInput } from "../../components/QuantityInput";
import { ScoreBadge } from "../../components/ScoreBadge";
import { ScoreSlider } from "../../components/ScoreSlider";
import { Sheet } from "../../components/Sheet";
import { useToast } from "../../components/toastContext";
import { CeilingPicker } from "../ceiling/CeilingPicker";
import { MagicNumberSection } from "../calculators/MagicNumberSection";
import { FundamentalsYearly } from "../fundamentals/FundamentalsHistory";
import { FundamentalsSection } from "../fundamentals/FundamentalsSection";
import { TypicalMonthsSection } from "../income/TypicalMonthsSection";
import { NewsSection } from "../news/NewsSection";
import { FundPropertiesSection } from "../fundProperties/FundPropertiesSection";
import { sectionMode } from "../fundProperties/fundPropertiesStory";
import { TransactionsSection } from "../ledger/TransactionsSection";
import { SealSection } from "../seal/SealSection";
import { UsTreasurySection } from "../usTreasury/UsTreasurySection";
import { INSTRUMENT_HINT, INSTRUMENT_LABEL } from "../tax/taxText";
import { acceptsB3Listing, bondVenue, CLASS_META, isUsTreasury, unitOf, type UnitKind } from "../../lib/assetClasses";
import {
  choiceOf,
  draftChanges,
  draftOf,
  METHOD_LABEL,
  methodValue,
  referenceFamily,
  type CeilingDraft,
  type ReferenceFamily,
} from "../../lib/ceilingText";
import { formatDay, formatRelative } from "../../lib/format";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { assetName } from "../../lib/rating";
import { answeredCount, answerOrigins, answersDiff, checklistScore, type Answer } from "../../lib/score";
import { AdoptPreview } from "../autoAnswers/AdoptPreview";
import { ChecklistAnswer } from "../autoAnswers/ChecklistAnswer";
import { PortfolioBatchBanner } from "../answers/PortfolioBatchBanner";
import { mcpOrigins, usePortfolioAnswers } from "../answers/portfolioAnswers";
import { EtfScoreHow, GuaranteesBand, LayerTitle, QuestionReading } from "../etf/EtfNotes";
import { etfScoreReading, isEtfKind, layersOf, questionnaireOf, questionsOf } from "../etf/etfQuestionnaire";
import { QuestionnaireHeader } from "../etf/QuestionnaireHeader";
import { MovementSection } from "../movement/MovementSection";
import { AssetPageLine } from "./AssetPageLink";
import { ASSET_TAB_LABEL, assetTabs, openingTab, type AssetTab } from "./assetTabs";
import { NearViewport } from "../../components/NearViewport";
import { SheetTabPanel, SheetTabs } from "../../components/SheetTabs";
import { useSheetHeightGlide } from "./useSheetHeightGlide";

type EditAssetSheetProps = {
  asset: Asset | null;
  portfolio: Portfolio;
  onClose: () => void;
  /**
   * Dica curta no topo. Com ela, a folha abre para DAR NOTA: o checklist vem
   * primeiro, antes de quantidade e preço.
   */
  intro?: string;
  /** Chamado depois de salvar de verdade (não quando fecha sem mudança). */
  onSaved?: (asset: Asset) => void;
  /** A aba que abre (`?aba=` do endereço); sem ela, ou se o ativo não a tem, Posição (ou Nota, com `intro`). */
  initialTab?: AssetTab | null;
  /** Avisado a cada troca de aba (a Carteira guarda a aberta no endereço). */
  onTabChange?: (tab: AssetTab) => void;
};

export function EditAssetSheet({ asset, portfolio, onClose, intro, onSaved, initialTab, onTabChange }: Readonly<EditAssetSheetProps>) {
  return (
    <Sheet
      open={asset !== null}
      onClose={onClose}
      title={asset ? assetName(asset) : ""}
      description={asset ? sheetDescription(asset) : undefined}
      size="wide"
    >
      {asset && (
        <EditAssetForm
          key={asset.id}
          asset={asset}
          portfolio={portfolio}
          intro={intro}
          onDone={onClose}
          onSaved={onSaved}
          initialTab={initialTab ?? null}
          onTabChange={onTabChange}
        />
      )}
    </Sheet>
  );
}

/** Renda fixa por valor: sem preço por unidade, sem teto. */
function valueBasedClass(asset: Asset): boolean {
  return unitOf(asset.asset_class, asset.listed_on_b3, asset.treasury) === "value";
}

function sheetDescription(asset: Asset): string {
  const listed = asset.listed_on_b3 && acceptsB3Listing(asset.asset_class) ? " · B3" : "";
  if (isUsTreasury(asset)) return `${CLASS_META[asset.asset_class].label} · ${bondVenue(asset.asset_class)} · ${asset.symbol ?? ""}`;
  if (asset.treasury) return `${CLASS_META[asset.asset_class].label} · Tesouro Direto`;
  return `${asset.display_name} · ${CLASS_META[asset.asset_class].label}${listed}`;
}

function priceCaption(asset: Asset): string {
  if (asset.price_source === "manual") return "preço manual";
  if (asset.price_source === "missing") return "sem cotação";
  // O Tesouro publica um preço por dia: a data-base diz de quando ele é. O
  // Treasury é avaliado pela curva do dia, por lote de US$ 100 de face.
  if (isUsTreasury(asset) && asset.quote_updated_at) return `por lote de US$ 100 · curva de ${formatDay(asset.quote_updated_at)}`;
  if (asset.treasury && asset.quote_updated_at) return `preço de resgate de ${formatDay(asset.quote_updated_at)}`;
  return `cotação ${formatRelative(asset.quote_updated_at)}`;
}

type ReferenceItem = StockReference | FundReference;

/** A referência de hoje do ativo (ação ou FII), para a escolha do teto; `null` enquanto carrega ou sem ela. */
function referenceOf(data: References | undefined): ReferenceItem | null {
  if (!data) return null;
  return data.stocks[0] ?? data.funds[0] ?? null;
}

/** O preço de hoje que o motor vai ver: o manual em edição vence a cotação. */
function todayPrice(asset: Asset, useManualPrice: boolean, manualPrice: number): number | null {
  if (useManualPrice) return manualPrice;
  return asset.price_source === "missing" ? null : asset.unit_price;
}

/** O valor do teto em edição: o próprio, o do método pela referência de hoje, ou nenhum. */
function ceilingValue(ceiling: CeilingDraft, item: ReferenceItem | null): number | null {
  if (ceiling.kind === "manual") return ceiling.value;
  if (ceiling.kind === "method" && item) return methodValue(item, ceiling.method).value;
  return null;
}

/** O teto em edição em poucas palavras: "Sem teto", "Graham · R$ 9,50", "Valor próprio · R$ 10,00". */
function ceilingText(ceiling: CeilingDraft, item: ReferenceItem | null, value: number | null, money: Money): string {
  if (ceiling.kind === "none") return "Sem teto";
  if (ceiling.kind === "manual") return `Valor próprio · ${money.brl(ceiling.value)}`;
  if (!item) return METHOD_LABEL[ceiling.method];
  return `${METHOD_LABEL[ceiling.method]} · ${value === null ? "sem valor" : money.brl(value)}`;
}

/** O que está na folha na hora de salvar. */
type EditDraft = {
  listedOnB3: boolean;
  unit: UnitKind;
  valueBased: boolean;
  quantity: number;
  useManualPrice: boolean;
  manualPrice: number;
  ceiling: CeilingDraft;
  manualScoreActive: boolean;
  scoreOverride: number;
  hasChecklist: boolean;
  answers: Record<string, Answer>;
  taxInstrument: TaxInstrument;
};

function setHoldingChange(body: UpdateAssetRequest, asset: Asset, draft: EditDraft): void {
  // O campo de cota inteira mostra o número arredondado; é ele que vai.
  const units = draft.unit === "unit" ? Math.round(draft.quantity) : draft.quantity;
  if (units === asset.quantity) return;
  if (draft.valueBased) body.amount = units;
  else body.quantity = units;
}

function setPriceChanges(body: UpdateAssetRequest, asset: Asset, draft: EditDraft): void {
  if (draft.useManualPrice && draft.manualPrice !== asset.manual_price) {
    body.manual_price = draft.manualPrice;
  } else if (!draft.useManualPrice && asset.manual_price !== null) {
    body.manual_price = null;
  }
  if (draftChanges(draft.ceiling, asset.ceiling)) body.ceiling = choiceOf(draft.ceiling);
}

function setScoreChange(body: UpdateAssetRequest, asset: Asset, draft: EditDraft): void {
  if (draft.manualScoreActive) {
    if (draft.scoreOverride !== asset.score_override) body.score_override = draft.scoreOverride;
  } else if (asset.score_override !== null) {
    body.score_override = null;
  }
}

/** O corpo do `PATCH` só com o que mudou: sem mudança, sai vazio e a folha fecha sem gravar. */
function updateRequest(asset: Asset, draft: EditDraft): UpdateAssetRequest {
  const body: UpdateAssetRequest = {};
  if (draft.listedOnB3 !== asset.listed_on_b3) body.listed_on_b3 = draft.listedOnB3;
  setHoldingChange(body, asset, draft);
  if (!draft.valueBased) setPriceChanges(body, asset, draft);
  setScoreChange(body, asset, draft);
  if (draft.hasChecklist) {
    const diff = answersDiff(asset.answers, draft.answers);
    if (diff) body.answers = diff;
  }
  // Escolher o padrão é voltar a segui-lo (ele muda com a B3 e o nome).
  if (draft.taxInstrument !== asset.tax_instrument) {
    body.tax_instrument = draft.taxInstrument === asset.tax_instrument_default ? null : draft.taxInstrument;
  }
  return body;
}

type SwitchRowProps = {
  id: string;
  label: string;
  /** A explicação de uma frase, sob demanda (ⓘ ao lado do nome). */
  tip?: ReactNode;
  checked: boolean;
  onChange: (checked: boolean) => void;
};

/** Interruptor de uma linha: o nome, o ⓘ com o porquê e a chave à direita. */
function SwitchRow({ id, label, tip, checked, onChange }: Readonly<SwitchRowProps>) {
  return (
    <div className="switch-row edit-asset__switch">
      <span className="edit-asset__switch-label">
        <label htmlFor={id} className="switch-row__label">
          {label}
        </label>
        {tip && (
          <InfoTip label={`Sobre ${label.toLowerCase()}`} align="start">
            {tip}
          </InfoTip>
        )}
      </span>
      <input
        id={id}
        type="checkbox"
        role="switch"
        className="switch"
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
      />
    </div>
  );
}

/** Um campo com o ⓘ na linha do rótulo (canto direito), no lugar da dica sob o campo. */
function FieldTip({ label, tip, children }: Readonly<{ label: string; tip: ReactNode; children: ReactNode }>) {
  return (
    <div className="field-tip">
      {children}
      <InfoTip label={label} align="end">
        {tip}
      </InfoTip>
    </div>
  );
}

type HoldingFieldProps = {
  ids: { amount: string; quantity: string };
  valueBased: boolean;
  treasury: boolean;
  /** Treasury americano: a quantidade é em lotes de US$ 100 de face. */
  lots: boolean;
  fractional: boolean;
  value: number;
  onChange: (value: number) => void;
};

function holdingTip(treasury: boolean, lots: boolean): string {
  if (lots) return "Cada lote é US$ 100 de valor de face. Mudar aqui grava um ajuste em Lançamentos; compra e venda, lance lá, com data, preço em dólar e câmbio.";
  if (treasury) return "Pode ser fração, como 0,35. Mudar aqui grava um ajuste em Lançamentos; compra e venda, lance lá, com data e preço.";
  return "Mudar aqui grava um ajuste em Lançamentos. Compra e venda, lance lá, com data e preço.";
}

function holdingLabel(treasury: boolean, lots: boolean): string {
  if (lots) return "Lotes de US$ 100 de face";
  return treasury ? "Quantidade de títulos" : "Quantidade";
}

/** A quantidade (ou o valor, na renda fixa por valor), com o ⓘ do que mudar aqui grava. */
function HoldingField({ ids, valueBased, treasury, lots, fractional, value, onChange }: Readonly<HoldingFieldProps>) {
  if (valueBased) {
    return (
      <FieldTip label="Sobre o valor atual" tip="Mudar o valor aqui grava uma atualização do saldo em Lançamentos.">
        <MoneyInput id={ids.amount} label="Valor atual" value={value} onChange={onChange} />
      </FieldTip>
    );
  }
  return (
    <FieldTip
      label="Sobre a quantidade"
      tip={holdingTip(treasury, lots)}
    >
      <QuantityInput
        id={ids.quantity}
        label={holdingLabel(treasury, lots)}
        value={value}
        onChange={onChange}
        fractional={fractional}
      />
    </FieldTip>
  );
}

type PriceFieldsProps = {
  ids: { price: string; priceToggle: string; ceiling: string; ceilingPicker: string };
  asset: Asset;
  name: string;
  useManualPrice: boolean;
  onUseManualPrice: (on: boolean) => void;
  manualPrice: number;
  onManualPrice: (price: number) => void;
  ceiling: CeilingDraft;
  onCeiling: (draft: CeilingDraft) => void;
  ceilingOpen: boolean;
  onToggleCeiling: () => void;
  family: ReferenceFamily | null;
  referenceItem: ReferenceItem | null;
  references: References | undefined;
  referencesLoading: boolean;
};

/**
 * Preço manual e teto lado a lado quando a coluna comporta; o campo do preço
 * e a escolha do teto (a mesma da Análise) abrem embaixo.
 */
function PriceFields({
  ids,
  asset,
  name,
  useManualPrice,
  onUseManualPrice,
  manualPrice,
  onManualPrice,
  ceiling,
  onCeiling,
  ceilingOpen,
  onToggleCeiling,
  family,
  referenceItem,
  references,
  referencesLoading,
}: Readonly<PriceFieldsProps>) {
  const money = useMoney();
  // O preço de hoje que o motor vai ver contra o teto que a pessoa está escolhendo.
  const priceNow = todayPrice(asset, useManualPrice, manualPrice);
  const ceilingNow = ceilingValue(ceiling, referenceItem);
  const aboveNow = ceilingNow !== null && ceilingNow > 0 && priceNow !== null && priceNow > ceilingNow;
  const ceilingSummary = ceilingText(ceiling, referenceItem, ceilingNow, money);
  return (
    <>
      <div className="edit-asset__switches">
        <SwitchRow
          id={ids.priceToggle}
          label="Usar preço manual"
          tip="Vence a cotação automática."
          checked={useManualPrice}
          onChange={onUseManualPrice}
        />
        <div className="edit-asset__ceiling-head">
          <span className="edit-asset__ceiling-title">
            <h3 id={ids.ceiling} className="edit-asset__ceiling-label">
              Teto de preço
            </h3>
            <InfoTip label="Sobre o teto de preço" align="end">
              Seu critério: acima do teto o ativo fica fora do aporte até voltar. Pode seguir um método (o valor muda com o
              balanço, os proventos e as taxas) ou ser um valor seu. Não é preço justo de ninguém.
            </InfoTip>
          </span>
          <button
            type="button"
            className="btn btn--ghost edit-asset__ceiling-toggle"
            aria-expanded={ceilingOpen}
            aria-controls={ids.ceilingPicker}
            aria-label={`Mudar o teto de preço (agora: ${ceilingSummary})`}
            onClick={onToggleCeiling}
          >
            <span>{ceilingSummary}</span>
            <IconChevronDown width={14} height={14} className={ceilingOpen ? "is-open" : undefined} />
          </button>
        </div>
      </div>
      {useManualPrice && <MoneyInput id={ids.price} label="Preço por unidade" value={manualPrice} onChange={onManualPrice} />}
      {ceilingOpen && (
        <fieldset id={ids.ceilingPicker} className="edit-asset__ceiling" aria-labelledby={ids.ceiling}>
          <CeilingPicker
            name={name}
            priceNow={priceNow}
            family={family}
            item={referenceItem}
            market={references?.market ?? null}
            bazinYield={references?.bazin_yield ?? null}
            value={ceiling}
            onChange={onCeiling}
            manualStart={asset.unit_price ?? 0}
            loading={referencesLoading}
          />
        </fieldset>
      )}
      {aboveNow && priceNow !== null && (
        <p className="inline-notice">
          <IconAlert width={16} height={16} style={{ verticalAlign: "-3px" }} /> Hoje está a {money.brl(priceNow)}, acima do teto: fica fora do aporte.
        </p>
      )}
    </>
  );
}

/**
 * A dica do imposto muda com a escolha e diz o que o Prumo faria sozinho: fica
 * à vista, numa linha pequena (a tela de Impostos confere o texto).
 */
function TaxField({
  id,
  asset,
  value,
  onChange,
}: Readonly<{ id: string; asset: Asset; value: TaxInstrument; onChange: (value: TaxInstrument) => void }>) {
  return (
    <div className="field">
      <label htmlFor={id} className="field__label">
        No imposto de renda
      </label>
      <select id={id} className="text-input" value={value} onChange={(event) => onChange(event.target.value as TaxInstrument)}>
        {TAX_INSTRUMENTS.map((option) => (
          <option key={option} value={option}>
            {INSTRUMENT_LABEL[option]}
            {option === asset.tax_instrument_default ? " (padrão)" : ""}
          </option>
        ))}
      </select>
      <span className="field__hint">
        {INSTRUMENT_HINT[value]}{" "}
        {value === asset.tax_instrument_default
          ? "É o padrão do Prumo pela classe, pela B3 e pelo nome."
          : `O padrão do Prumo seria ${INSTRUMENT_LABEL[asset.tax_instrument_default]}.`}
      </span>
    </div>
  );
}

type ScoreFieldsProps = {
  ids: { score: string; manualToggle: string };
  /** O ativo como está salvo: as respostas automáticas, as mudanças e as respostas gravadas. */
  asset: Asset;
  hasChecklist: boolean;
  /** O questionário do ativo (o da classe ou um de ETF) e as perguntas de cada parte. */
  questionnaire: AssetQuestionnaire;
  checklists: Checklists;
  questions: ChecklistQuestion[];
  answers: Record<string, Answer>;
  onAnswers: Dispatch<SetStateAction<Record<string, Answer>>>;
  useManualScore: boolean;
  onUseManualScore: (on: boolean) => void;
  manualScoreActive: boolean;
  scoreOverride: number;
  onScoreOverride: (score: number) => void;
  liveScore: number;
  /** Tem avaliação: nota na mão ou ao menos uma resposta. Sem ela, o ativo fica sem nota. */
  liveRated: boolean;
  /** O rascunho das respostas difere do salvo (o lote espera salvar). */
  dirty: boolean;
};

/** "11 de 11 respondidas: 8 suas, 3 automáticas" (sem automática, como antes: "8 de 11 respondidas"). */
function answeredText(answers: Record<string, Answer>, questions: ChecklistQuestion[], asset: Asset): string {
  const { mine, data, total } = answerOrigins(answers, questions, asset.auto_answers);
  const head = `${mine + data} de ${total} respondidas`;
  if (data === 0) return head;
  return `${head}: ${mine} ${mine === 1 ? "sua" : "suas"}, ${data} ${data === 1 ? "automática" : "automáticas"}`;
}

/** Há resposta da pessoa, salva, numa pergunta que o dado responde (Sim ou Não): o lote tem o que fazer. */
function canHandOver(asset: Asset, questions: ChecklistQuestion[]): boolean {
  return questions.some((q) => typeof asset.answers[q.id] === "boolean" && typeof asset.auto_answers[q.id]?.answer === "boolean");
}

/** O que a nota de agora faz no aporte: sem nota e negativa ficam fora; 0 ainda recebe. */
function ScoreEffect({ score, rated }: Readonly<{ score: number; rated: boolean }>) {
  if (!rated) {
    return (
      <p className="inline-notice">
        Sem nenhuma resposta, este ativo fica sem nota e fora do aporte. Responda ao menos uma pergunta: nota 0 já recebe.
      </p>
    );
  }
  if (score < 0) {
    return <p className="inline-notice">Com nota negativa (mais “não” que “sim”), este ativo fica fora do aporte.</p>;
  }
  if (score === 0) return <p className="field__hint">Nota 0 ainda recebe aporte, com o menor peso (nota + 1).</p>;
  return null;
}

/** O checklist (ou a nota na mão) e o que a nota faz no aporte. */
function ScoreFields({
  ids,
  asset,
  hasChecklist,
  questionnaire,
  checklists,
  questions,
  answers,
  onAnswers,
  useManualScore,
  onUseManualScore,
  manualScoreActive,
  scoreOverride,
  onScoreOverride,
  liveScore,
  liveRated,
  dirty,
}: Readonly<ScoreFieldsProps>) {
  // O conjunto das siglas já marcadas no checklist (uma marca por bloco); o `TermText` sabe quem é dono de cada uma entre desenhos.
  const [checklistSeen] = useState(() => new Set<string>());
  const etf = isEtfKind(questionnaire.kind);
  // As respostas pelo símbolo dizem quais vieram do assistente e trazem o lote mais novo dele.
  const study = usePortfolioAnswers(asset, hasChecklist);
  const origins = mcpOrigins(study.data);
  const answer = (q: ChecklistQuestion) => (
    <div key={q.id}>
      <ChecklistAnswer
        question={q}
        seen={checklistSeen}
        origin={origins[q.id]}
        value={answers[q.id] ?? null}
        auto={asset.auto_answers[q.id]}
        changes={asset.auto_changes.filter((c) => c.question_id === q.id)}
        onChange={(value) => onAnswers((current) => ({ ...current, [q.id]: value }))}
      />
      {etf && <QuestionReading question={q} auto={asset.auto_answers[q.id]} />}
    </div>
  );
  const layers = layersOf(questionnaire);
  return (
    <>
      <QuestionnaireHeader asset={asset} dirty={dirty} />
      {hasChecklist && <PortfolioBatchBanner target={study.target} data={study.data} dirty={dirty} />}
      {etf && <GuaranteesBand q={questionnaire} />}
      {hasChecklist && (
        <section className="edit-asset__checklist" aria-label="Checklist">
          <div className="edit-asset__checklist-head">
            <h3 className="section-title">
              <Term id="checklist">Checklist</Term>
            </h3>
            <span className="field__hint">{answeredText(answers, questions, asset)}</span>
          </div>
          {!useManualScore && Object.keys(asset.auto_answers).length > 0 && (
            <p className="auto-answer__note">
              As <Term id="resposta-automatica">automáticas</Term> são o dado público aplicado à sua pergunta, não uma
              opinião. A sua resposta vence sempre.
            </p>
          )}
          {!useManualScore && !etf && (
            <div className="answers">
              {/* As siglas das perguntas (ROE, P/VP…) com a explicação no lugar, uma vez no checklist. */}
              {questions.map(answer)}
              {questions.length === 0 && <p className="field__hint">Nenhuma pergunta. Crie as suas em Critérios.</p>}
            </div>
          )}
          {!useManualScore && etf && (
            <>
              {/* Duas camadas: o veículo (custo, tamanho, idade, volume) e o que ele carrega. */}
              {(["vehicle", "holdings"] as const).map((layer) => {
                const part = layers[layer].flatMap((c) => checklists[c] ?? []);
                return (
                  <section key={layer} className="etf-layer" aria-label={layer === "vehicle" ? "O veículo e o custo" : "O que ele carrega"}>
                    <LayerTitle layer={layer} />
                    <div className="answers">
                      {part.map(answer)}
                      {part.length === 0 && <p className="field__hint">Nenhuma pergunta nesta parte. Crie as suas em Critérios.</p>}
                    </div>
                  </section>
                );
              })}
              <EtfScoreHow
                yours={etfScoreReading(answers, questions, asset.auto_answers, CLASS_META[asset.asset_class].label)}
              />
            </>
          )}
          {!useManualScore && canHandOver(asset, questions) && (
            <AdoptPreview
              assetIds={[asset.id]}
              label="Usar o dado em todas as perguntas que ele responde"
              blockedReason={dirty ? "Salve ou desfaça as respostas mudadas antes de usar o dado em todas." : null}
            />
          )}
          <SwitchRow
            id={ids.manualToggle}
            label="Definir a nota na mão"
            tip="Ignora o checklist para este ativo."
            checked={useManualScore}
            onChange={onUseManualScore}
          />
        </section>
      )}
      {manualScoreActive && <ScoreSlider id={ids.score} value={scoreOverride} onChange={onScoreOverride} />}
      <ScoreEffect score={liveScore} rated={liveRated} />
    </>
  );
}

/** O valor de hoje, o preço com a origem dele e a nota ao vivo. */
function AssetSummary({
  asset,
  valueBased,
  liveScore,
  liveRated,
}: Readonly<{ asset: Asset; valueBased: boolean; liveScore: number; liveRated: boolean }>) {
  const money = useMoney();
  return (
    <div className="edit-asset__summary">
      <div>
        <span className="eyebrow">Hoje</span>
        <strong className="edit-asset__value">{money.brl(asset.current_value)}</strong>
        {!valueBased && (
          <span className="edit-asset__caption">
            {asset.unit_price !== null && asset.price_source !== "missing" ? money.brl(asset.unit_price) : "—"} ·{" "}
            {priceCaption(asset)}
          </span>
        )}
      </div>
      <ScoreBadge score={liveScore} rated={liveRated} size="lg" />
    </div>
  );
}

/** "Proventos": os meses em que costuma pagar e, no FII, o número mágico; sem histórico na fonte, a frase do porquê. */
function IncomeTab({ asset, symbol }: Readonly<{ asset: Asset; symbol: string }>) {
  const target = { symbol, assetClass: asset.asset_class, listedOnB3: asset.listed_on_b3 };
  const months = useTypicalMonths(target);
  const status = months.data?.assets[0]?.status;
  const noHistory = months.data !== undefined && (status === undefined || status === "unsupported");
  return (
    <>
      <TypicalMonthsSection {...target} />
      <MagicNumberSection symbol={symbol} assetClass={asset.asset_class} />
      {noHistory && asset.asset_class !== "br_reits" && (
        <p className="field__hint">A fonte não tem o histórico de proventos deste ativo: os meses em que costuma pagar não aparecem.</p>
      )}
    </>
  );
}

/** "Imóveis" do FII; fundo de papel ou de fundos, que não lista imóvel, ganha a frase do porquê no lugar da seção. */
function PropertiesTab({ symbol }: Readonly<{ symbol: string }>) {
  const query = useFundProperties(symbol);
  const hidden = query.data !== undefined && sectionMode(query.data) === "hidden";
  return (
    <>
      <FundPropertiesSection symbol={symbol} assetClass="br_reits" />
      {hidden && (
        <p className="field__hint">
          O informe trimestral da CVM não lista imóveis deste fundo: é o caso dos fundos de papel e dos fundos de fundos.
        </p>
      )}
    </>
  );
}

type EditAssetFormProps = {
  asset: Asset;
  portfolio: Portfolio;
  intro: string | undefined;
  onDone: () => void;
  onSaved: ((asset: Asset) => void) | undefined;
  initialTab: AssetTab | null;
  onTabChange: ((tab: AssetTab) => void) | undefined;
};

function EditAssetForm({ asset, portfolio, intro, onDone, onSaved, initialTab, onTabChange }: Readonly<EditAssetFormProps>) {
  const ids = {
    quantity: useId(),
    amount: useId(),
    price: useId(),
    score: useId(),
    manualToggle: useId(),
    priceToggle: useId(),
    b3Toggle: useId(),
    ceiling: useId(),
    ceilingPicker: useId(),
    tax: useId(),
    tabs: useId(),
  };
  const meta = CLASS_META[asset.asset_class];
  // O questionário do ativo: o da classe ou um de ETF (núcleo, bloco e complemento).
  const questionnaire = questionnaireOf(asset);
  const questions = questionsOf(questionnaire, portfolio.checklists);
  const hasChecklist = questionnaire.kind !== null;

  const [listedOnB3, setListedOnB3] = useState(asset.listed_on_b3);
  const unit = unitOf(asset.asset_class, listedOnB3, asset.treasury);
  const valueBased = unit === "value";
  // Renda fixa por valor e renda fixa com ticker são cadastros diferentes: a
  // chave só aparece onde trocar de mercado mantém o ativo com ticker.
  const b3Editable = acceptsB3Listing(asset.asset_class) && meta.unit !== "value";

  const [quantity, setQuantity] = useState(asset.quantity);
  // A quantidade é a soma do livro: um lançamento salvo aqui embaixo muda a
  // do servidor, e o campo acompanha — senão "Salvar" gravaria um ajuste
  // desfazendo o lançamento.
  const [serverQuantity, setServerQuantity] = useState(asset.quantity);
  if (serverQuantity !== asset.quantity) {
    setServerQuantity(asset.quantity);
    setQuantity(asset.quantity);
  }
  const [useManualPrice, setUseManualPrice] = useState(asset.manual_price !== null);
  const [manualPrice, setManualPrice] = useState(asset.manual_price ?? asset.unit_price ?? 0);
  const [useManualScore, setUseManualScore] = useState(asset.score_override !== null);
  const [scoreOverride, setScoreOverride] = useState(asset.score_override ?? 5);
  const [ceiling, setCeiling] = useState<CeilingDraft>(() => draftOf(asset.ceiling, asset.unit_price ?? 0));
  // A escolha do teto fica recolhida numa linha (o teto de hoje à vista) e abre no toque.
  const [ceilingOpen, setCeilingOpen] = useState(false);
  // As referências de hoje do ativo (ações e FIIs da B3), para a escolha do teto.
  const family = referenceFamily(asset);
  const references = useAssetReferences(asset.id, family !== null && !valueBasedClass(asset));
  const referenceItem = referenceOf(references.data);
  const [answers, setAnswers] = useState<Record<string, Answer>>({ ...asset.answers });
  // As respostas salvas mudaram no servidor ("usar o dado" em lote): o rascunho
  // acompanha. (O lote só roda sem rascunho por salvar.)
  const savedAnswers = JSON.stringify(asset.answers);
  const [serverAnswers, setServerAnswers] = useState(savedAnswers);
  if (serverAnswers !== savedAnswers) {
    setServerAnswers(savedAnswers);
    setAnswers({ ...asset.answers });
  }
  const [taxInstrument, setTaxInstrument] = useState<TaxInstrument>(asset.tax_instrument);
  const [confirmDelete, setConfirmDelete] = useState(false);

  // As partes da folha, em abas com nome; a que abre vem do endereço, ou da razão de ter aberto (dar nota).
  const tabs = assetTabs(asset);
  const [tab, setTab] = useState<AssetTab>(() => openingTab(tabs, initialTab, intro !== undefined));
  const chooseTab = (next: AssetTab) => {
    setTab(next);
    onTabChange?.(next);
  };
  // Trocar de aba não faz a folha saltar de tamanho: ela desliza até a altura da aba nova.
  const glide = useSheetHeightGlide(tab);

  const update = useUpdateAsset();
  const remove = useDeleteAsset();
  const toast = useToast();
  const name = assetName(asset);

  const manualScoreActive = useManualScore || !hasChecklist;
  // A nota ao vivo já conta as automáticas onde a pessoa deixou em branco, como o servidor.
  const liveScore = manualScoreActive ? scoreOverride : checklistScore(answers, questions, asset.auto_answers);
  // A nota na mão sempre é avaliação (salvar grava o valor); no checklist, só com resposta.
  const liveRated = manualScoreActive || answeredCount(answers, questions, asset.auto_answers) > 0;

  const save = () => {
    const body = updateRequest(asset, {
      listedOnB3,
      unit,
      valueBased,
      quantity,
      useManualPrice,
      manualPrice,
      ceiling,
      manualScoreActive,
      scoreOverride,
      hasChecklist,
      answers,
      taxInstrument,
    });
    if (Object.keys(body).length === 0) {
      onDone();
      return;
    }
    update.mutate(
      { id: asset.id, body },
      {
        onSuccess: (saved) => {
          toast({ tone: "success", message: `${name} atualizado.` });
          onSaved?.(saved);
          onDone();
        },
      },
    );
  };

  const confirmRemove = () => {
    remove.mutate(asset.id, {
      onSuccess: () => {
        toast({ tone: "info", message: `${name} saiu da carteira.` });
        onDone();
      },
    });
  };

  const amountBlock = (
    <>
      {b3Editable && (
        <SwitchRow
          id={ids.b3Toggle}
          label="Negociado na B3"
          tip="ETF ou BDR da B3: cotado em reais pelo ticker, cota inteira."
          checked={listedOnB3}
          onChange={setListedOnB3}
        />
      )}
      <HoldingField
        ids={ids}
        valueBased={valueBased}
        treasury={asset.treasury}
        lots={isUsTreasury(asset)}
        fractional={unit === "fraction"}
        value={quantity}
        onChange={setQuantity}
      />
    </>
  );

  const priceBlock = !valueBased && (
    <PriceFields
      ids={ids}
      asset={asset}
      name={name}
      useManualPrice={useManualPrice}
      onUseManualPrice={setUseManualPrice}
      manualPrice={manualPrice}
      onManualPrice={setManualPrice}
      ceiling={ceiling}
      onCeiling={setCeiling}
      ceilingOpen={ceilingOpen}
      onToggleCeiling={() => setCeilingOpen((open) => !open)}
      family={family}
      referenceItem={referenceItem}
      references={references.data}
      referencesLoading={references.isPending && family !== null}
    />
  );

  const taxBlock = !valueBased && <TaxField id={ids.tax} asset={asset} value={taxInstrument} onChange={setTaxInstrument} />;

  const scoreBlock = (
    <ScoreFields
      ids={ids}
      asset={asset}
      dirty={answersDiff(asset.answers, answers) !== null}
      hasChecklist={hasChecklist}
      questionnaire={questionnaire}
      checklists={portfolio.checklists}
      questions={questions}
      answers={answers}
      onAnswers={setAnswers}
      useManualScore={useManualScore}
      onUseManualScore={setUseManualScore}
      manualScoreActive={manualScoreActive}
      scoreOverride={scoreOverride}
      onScoreOverride={setScoreOverride}
      liveScore={liveScore}
      liveRated={liveRated}
    />
  );

  return (
    <div ref={glide} className="edit-asset">
      {intro && (
        <p className="edit-asset__intro">
          <IconSparkle /> {intro}
        </p>
      )}

      {/* O valor de hoje, a nota ao vivo e o caminho para a página do ativo ficam acima das abas, à vista em
          qualquer uma: a nota muda enquanto se responde o checklist. */}
      <div className="edit-asset__top">
        <AssetSummary asset={asset} valueBased={valueBased} liveScore={liveScore} liveRated={liveRated} />
        <AssetPageLine asset={asset} />
      </div>

      <SheetTabs
        label={`Partes de ${name}`}
        idBase={ids.tabs}
        tabs={tabs.map((id) => ({ id, label: ASSET_TAB_LABEL[id] }))}
        value={tab}
        onChange={chooseTab}
      />

      <SheetTabPanel idBase={ids.tabs} tab="posicao" active={tab === "posicao"}>
        {/* Quantidade e imposto de um lado; o preço e o teto, que andam juntos, do outro. */}
        <Grid cols={2} alignStart className="edit-asset__cols">
          <div className="edit-asset__col">
            {amountBlock}
            {taxBlock}
          </div>
          {priceBlock && <div className="edit-asset__col">{priceBlock}</div>}
        </Grid>
      </SheetTabPanel>

      {tabs.includes("titulo") && (
        <SheetTabPanel idBase={ids.tabs} tab="titulo" active={tab === "titulo"}>
          <UsTreasurySection assetId={asset.id} />
        </SheetTabPanel>
      )}

      <SheetTabPanel idBase={ids.tabs} tab="nota" active={tab === "nota"}>
        <div className="edit-asset__col">{scoreBlock}</div>
      </SheetTabPanel>

      <SheetTabPanel idBase={ids.tabs} tab="lancamentos" active={tab === "lancamentos"}>
        <TransactionsSection asset={asset} />
      </SheetTabPanel>

      {asset.symbol && tabs.includes("movimento") && (
        <SheetTabPanel idBase={ids.tabs} tab="movimento" active={tab === "movimento"}>
          {/* São 60 pregões e o preço ao vivo: só são pedidos quando a aba aparece. */}
          <NearViewport height={900}>
            <MovementSection symbol={asset.symbol} sheet />
          </NearViewport>
        </SheetTabPanel>
      )}
      {asset.symbol && tabs.includes("selo") && (
        <SheetTabPanel idBase={ids.tabs} tab="selo" active={tab === "selo"}>
          <SealSection symbol={asset.symbol} sheet />
        </SheetTabPanel>
      )}

      {tabs.includes("fundamentos") && (
        <SheetTabPanel idBase={ids.tabs} tab="fundamentos" active={tab === "fundamentos"}>
          <FundamentalsSection
            symbol={asset.symbol}
            assetClass={asset.asset_class}
            price={asset.price_source === "missing" ? null : asset.unit_price}
          />
          <FundamentalsYearly symbol={asset.symbol} assetClass={asset.asset_class} />
        </SheetTabPanel>
      )}

      {asset.symbol && tabs.includes("proventos") && (
        <SheetTabPanel idBase={ids.tabs} tab="proventos" active={tab === "proventos"}>
          <IncomeTab asset={asset} symbol={asset.symbol} />
        </SheetTabPanel>
      )}

      {asset.symbol && tabs.includes("noticias") && (
        <SheetTabPanel idBase={ids.tabs} tab="noticias" active={tab === "noticias"}>
          <NewsSection symbol={asset.symbol} />
        </SheetTabPanel>
      )}

      {asset.symbol && tabs.includes("imoveis") && (
        <SheetTabPanel idBase={ids.tabs} tab="imoveis" active={tab === "imoveis"}>
          <PropertiesTab symbol={asset.symbol} />
        </SheetTabPanel>
      )}

      {(update.isError || remove.isError) && (
        <p className="form-error" role="alert">
          {errorMessage(update.error ?? remove.error)}
        </p>
      )}

      <div className="edit-asset__bar">
        {confirmDelete ? (
          <fieldset className="danger-zone__confirm" aria-label="Confirmar remoção">
            <span>Remover {name} da carteira?</span>
            <MagneticButton variant="danger" magnetic={false} loading={remove.isPending} onClick={confirmRemove}>
              Remover
            </MagneticButton>
            <MagneticButton variant="ghost" magnetic={false} onClick={() => setConfirmDelete(false)}>
              Cancelar
            </MagneticButton>
          </fieldset>
        ) : (
          <button type="button" className="link-btn link-btn--danger" onClick={() => setConfirmDelete(true)}>
            <IconTrash /> Remover da carteira
          </button>
        )}
        <MagneticButton onClick={save} loading={update.isPending} className="edit-asset__save">
          Salvar
        </MagneticButton>
      </div>
    </div>
  );
}
