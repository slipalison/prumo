import { useMemo, type ReactNode } from "react";
import { useMarketProfile, useUsProfile } from "../../api/assetProfile";
import type { CompanyProfile, FundProfile, MarketProfile, UsCompanyProfile, UsProfile } from "../../api/assetProfileTypes";
import { CopyButton } from "../../components/CopyButton";
import { ExternalLink } from "../../components/ExternalLink";
import { InfoTip } from "../../components/InfoTip";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { Term } from "../../components/Term";
import { TermText } from "../../components/TermText";
import { useToast } from "../../components/toastContext";
import { formatQuantity } from "../../lib/format";
import { assetPath } from "./marketText";
import {
  audienceText,
  b3MissingText,
  classificationLevels,
  controlText,
  dayText,
  descriptionSourceText,
  durationText,
  errorText,
  filerText,
  fiscalYearText,
  formerNameText,
  fundTypeText,
  listingSentence,
  incorporationText,
  locationText,
  managementText,
  missingText,
  pendingText,
  registrarText,
  SEC_DISABLED_TEXT,
  siteLabel,
  situationText,
  sourcesText,
  unavailableText,
  usPendingText,
  usSourcesText,
  usUnavailableText,
} from "./profileText";

/*
 * "A empresa" e "O fundo" da Página do ativo (ativo/designer.md § 1.3, 1.4 e
 * 1.6; o acabamento em ativo/design-engineer.md § 4): um `dl` sobre o painel,
 * sem caixa por fato, separação por espaço. Fato que a fonte não traz fica com
 * o rótulo e "Não informado pela B3": a estrutura não muda de um ativo para
 * outro. Nada recolhido.
 */

export const COMPANY_SECTION_ID = "a-empresa";
export const FUND_SECTION_ID = "o-fundo";

type FactProps = {
  label: ReactNode;
  /** Na linha inteira: valor longo ou com ação (D1.5). */
  wide?: boolean;
  /** O valor; `null` (ou o `false` de um `x && …`) mostra quem não informou. */
  value: ReactNode;
  missing: string;
  className?: string;
};

function Fact({ label, wide = false, value, missing, className }: Readonly<FactProps>) {
  const none = value === null || value === undefined || value === "" || value === false;
  return (
    <div className={wide ? "is-wide" : undefined}>
      <dt>{label}</dt>
      <dd className={none ? "asset-facts__none" : className}>{none ? missing : value}</dd>
    </div>
  );
}

/** "12.345.678/0001-90" + Copiar CNPJ (a declaração de Bens e Direitos pede o CNPJ: copiar é a tarefa). */
function Cnpj({ cnpj }: Readonly<{ cnpj: string }>) {
  const toast = useToast();
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(cnpj);
      return true;
    } catch {
      toast({ tone: "error", message: "Não consegui copiar. Selecione o CNPJ e copie à mão." });
      return false;
    }
  };
  return (
    <span className="asset-facts__inline">
      <span className="asset-facts__number">{cnpj}</span>
      <CopyButton className="link-btn" onCopy={copy} label="Copiar CNPJ" announce="CNPJ copiado.">
        Copiar CNPJ
      </CopyButton>
    </span>
  );
}

/** Os três níveis da B3 numa lista em linha: o "›" vem do CSS e o leitor de tela não lê "maior que". */
function Classification({ levels }: Readonly<{ levels: string[] }>) {
  return (
    <ol className="asset-facts__path">
      {levels.map((level) => (
        <li key={level}>{level}</li>
      ))}
    </ol>
  );
}

function OtherCodes({ codes }: Readonly<{ codes: CompanyProfile["other_codes"] }>) {
  return (
    <span className="asset-facts__codes">
      {codes.map((code) => (
        <span key={code.ticker} className="asset-facts__code">
          <a href={`#/${assetPath(code.ticker)}`}>{code.ticker}</a>
          {code.isin && <span className="asset-facts__isin">{code.isin}</span>}
        </span>
      ))}
    </span>
  );
}

function Site({ url }: Readonly<{ url: string }>) {
  return <ExternalLink href={url}>{siteLabel(url)}</ExternalLink>;
}

function Sources({ text }: Readonly<{ text: string | null }>) {
  return text ? <p className="asset-facts__sources">{text}</p> : null;
}

/** Os fatos de uma companhia da B3, na ordem da pergunta de quem estuda (D1.10). */
export function CompanyFacts({ company }: Readonly<{ company: CompanyProfile }>) {
  // "Tag along" leva a marca do glossário na primeira vez em que aparece no bloco.
  const seen = useMemo(() => new Set<string>(), []);
  const b3 = missingText("B3");
  const cvm = missingText("CVM");
  const levels = classificationLevels(company.classification);
  return (
    <dl className="asset-facts">
      <Fact label="O que faz" wide value={company.activity} missing={b3} className="asset-facts__prose" />
      <Fact label="Razão social" wide value={company.legal_name} missing={b3} />
      <Fact label="Nome de pregão" value={company.trading_name} missing={b3} />
      <Fact label="CNPJ" wide value={company.cnpj && <Cnpj cnpj={company.cnpj} />} missing={b3} />
      <Fact label="Classificação na B3" wide value={levels.length > 0 && <Classification levels={levels} />} missing={b3} />
      <Fact
        label={<Term id="segmento-listagem">Segmento de listagem</Term>}
        wide
        value={
          company.listing_segment && (
            <>
              <span className="listing-badge">{company.listing_segment.label}</span>
              <span className="asset-facts__explain">
                <TermText seen={seen}>{listingSentence(company.listing_segment.code)}</TermText>
              </span>
            </>
          )
        }
        missing={b3}
      />
      <Fact label="Controle acionário" value={company.share_control && controlText(company.share_control)} missing={cvm} />
      <Fact label="Situação na CVM" value={situationText(company)} missing={cvm} />
      <Fact
        label={
          <span className="asset-facts__label-tip">
            Constituição
            <InfoTip label="Por que a constituição pode ser mais nova que a empresa">
              É a data de constituição da pessoa jurídica no cadastro da CVM; quando a empresa passou por reorganização, ela é mais nova que a fundação.
            </InfoTip>
          </span>
        }
        value={company.constituted_on && dayText(company.constituted_on)}
        missing={cvm}
        className="asset-facts__number"
      />
      <Fact label="Na B3 desde" value={company.trading_since && dayText(company.trading_since)} missing={b3} className="asset-facts__number" />
      <Fact label={<Term id="escriturador">Escriturador</Term>} wide value={registrarText(company.registrar)} missing={b3} />
      <Fact label="Outros códigos" wide value={company.other_codes.length > 0 && <OtherCodes codes={company.other_codes} />} missing="Nenhum outro código na B3" />
      <Fact label="Site" wide value={company.website && <Site url={company.website} />} missing={b3} />
    </dl>
  );
}

/** Os fatos de um FII (D1.4): tipo, gestão, quem administra, cotas e prazo. */
export function FundFacts({ fund }: Readonly<{ fund: FundProfile }>) {
  const cvm = missingText("CVM");
  const b3 = missingText("B3");
  return (
    <dl className="asset-facts">
      <Fact label="Tipo e segmento" wide value={fundTypeText(fund)} missing={cvm} />
      <Fact label="Mandato" value={fund.mandate} missing={cvm} />
      <Fact label="Gestão" value={fund.management && managementText(fund.management)} missing={cvm} />
      <Fact label="Nome do fundo" wide value={fund.name} missing={cvm} />
      <Fact label="Nome de pregão" value={fund.trading_name} missing={b3} />
      <Fact label="CNPJ" wide value={fund.cnpj && <Cnpj cnpj={fund.cnpj} />} missing={cvm} />
      <Fact label="Administrador" wide value={fund.administrator?.name} missing={cvm} />
      <Fact label="Gestor" wide value={fund.manager?.name} missing={cvm} />
      <Fact
        label="Cotas emitidas"
        wide
        value={fund.shares && `${formatQuantity(fund.shares.count, false)} cotas (informe de ${dayText(fund.shares.as_of)})`}
        missing={cvm}
        className="asset-facts__number-wrap"
      />
      <Fact label="Público-alvo" value={fund.audience && audienceText(fund.audience)} missing={cvm} />
      <Fact label="Em funcionamento desde" value={fund.operating_since && dayText(fund.operating_since)} missing={cvm} className="asset-facts__number" />
      <Fact label="Prazo" value={fund.duration && durationText(fund.duration)} missing={cvm} />
      <Fact label="Site" wide value={fund.website && <Site url={fund.website} />} missing={cvm} />
    </dl>
  );
}

/** Os fatos de uma empresa dos EUA (D1.6): SEC primeiro, o Yahoo de reserva e sempre rotulado. */
export function UsCompanyFacts({ company }: Readonly<{ company: UsCompanyProfile }>) {
  const sec = missingText("SEC");
  const description = company.description;
  const descriptionSource = description && descriptionSourceText(description);
  return (
    <dl className="asset-facts">
      <Fact
        label="O que faz"
        wide
        value={
          description && (
            <>
              {descriptionSource && <span className="asset-facts__source">{descriptionSource}</span>}
              <span className="asset-facts__prose" lang={description.language}>
                {description.text}
              </span>
            </>
          )
        }
        missing="Sem descrição na SEC nem no Yahoo Finance"
      />
      <Fact label="Nome na SEC" wide value={company.legal_name} missing={sec} />
      <Fact
        label={<Term id="sic">Setor (código SIC)</Term>}
        wide
        value={company.sic && [company.sic, company.sic_description].filter(Boolean).join(" · ")}
        missing={sec}
      />
      <Fact label="Bolsa" value={company.exchanges.join(" · ")} missing={sec} />
      <Fact label="Constituída em" value={incorporationText(company.state_of_incorporation)} missing={sec} />
      <Fact label="Sede" value={locationText(company.business_location)} missing={sec} />
      <Fact label="Fim do ano fiscal" value={company.fiscal_year_end && fiscalYearText(company.fiscal_year_end)} missing={sec} />
      <Fact
        label={<Term id="10-k">Último relatório anual</Term>}
        wide
        value={company.latest_annual && `${company.latest_annual.form} entregue em ${dayText(company.latest_annual.filed)}`}
        missing={sec}
      />
      <Fact label="Porte na SEC" wide value={company.filer_category && filerText(company.filer_category)} missing={sec} />
      {company.former_names.length > 0 && (
        <Fact label="Nomes anteriores" wide value={company.former_names.map(formerNameText).join(" · ")} missing={sec} />
      )}
      <Fact
        label="Funcionários"
        value={company.employees && `${formatQuantity(company.employees.count, false)}${company.employees.source === "yahoo" ? " (Yahoo)" : ""}`}
        missing="Não informado"
        className="asset-facts__number"
      />
      <Fact label="CIK" value={company.cik} missing={sec} className="asset-facts__number" />
      <Fact
        label="Site"
        wide
        value={
          company.website && (
            <>
              <Site url={company.website.url} />
              {company.website.source === "yahoo" && <span className="asset-facts__isin"> (Yahoo)</span>}
            </>
          )
        }
        missing={sec}
      />
    </dl>
  );
}

/** O esqueleto no formato do bloco pronto: a atividade em quatro linhas e oito pares (a altura fica perto da final). */
function FactsSkeleton({ label }: Readonly<{ label: string }>) {
  return (
    <output className="asset-facts asset-facts--skeleton" aria-label={label}>
      <span className="is-wide asset-facts__skeleton-prose">
        <Skeleton height={12} width="22%" radius={6} />
        {[100, 96, 98, 62].map((width) => (
          <Skeleton key={width} height={16} width={`${width}%`} radius={6} />
        ))}
      </span>
      {Array.from({ length: 8 }, (_, index) => (
        <span key={index} className="asset-facts__skeleton-pair">
          <Skeleton height={12} width="46%" radius={6} />
          <Skeleton height={18} width={`${78 - (index % 3) * 12}%`} radius={6} />
        </span>
      ))}
    </output>
  );
}

function Retry({ text, onRetry }: Readonly<{ text: string; onRetry: () => void }>) {
  return (
    <div className="asset-facts__error">
      <p className="form-error" role="alert">
        {text}
      </p>
      <button type="button" className="link-btn" onClick={onRetry}>
        Tentar de novo
      </button>
    </div>
  );
}

type ProfileState<T> = { data: T | undefined; isPending: boolean; isError: boolean; gaveUp: boolean };

/** O estado comum dos três painéis: carregando, buscando pela primeira vez, erro ou nenhum cadastro. */
function profileStage<T extends { status: string }>(state: ProfileState<T>): "loading" | "pending" | "error" | "unavailable" | "ready" {
  if (state.isError || state.gaveUp) return "error";
  if (state.isPending || !state.data) return "loading";
  if (state.data.status === "unavailable") return "unavailable";
  return state.data.status === "pending" ? "pending" : "ready";
}

/** O cadastro lido da B3: o aviso de quando ela não tem, os fatos e as fontes. */
function MarketReady({ symbol, profile }: Readonly<{ symbol: string; profile: MarketProfile }>) {
  const missingB3 = b3MissingText(symbol, profile.sources);
  return (
    <>
      {missingB3 && <p className="asset-facts__status">{missingB3}</p>}
      {profile.fund && <FundFacts fund={profile.fund} />}
      {profile.company && <CompanyFacts company={profile.company} />}
      <Sources text={sourcesText(profile.sources, profile.fund !== null)} />
    </>
  );
}

/** Buscando pela primeira vez: a frase e, se já veio parte do cadastro, os fatos. */
function MarketPending({ symbol, company }: Readonly<{ symbol: string; company: CompanyProfile | null }>) {
  return (
    <>
      <p className="asset-facts__status" role="status">
        {pendingText(symbol)}
      </p>
      {company ? <CompanyFacts company={company} /> : <FactsSkeleton label={`Buscando o cadastro de ${symbol}`} />}
    </>
  );
}

/** "A empresa" (ação e unit) ou "O fundo" (FII) de um papel da B3. */
export function MarketProfilePanel({ symbol, fund }: Readonly<{ symbol: string; fund: boolean }>) {
  const { query, gaveUp, retry } = useMarketProfile(symbol);
  const profile: MarketProfile | undefined = query.data;
  const stage = profileStage({ data: profile, isPending: query.isPending, isError: query.isError, gaveUp });
  return (
    <Panel id={fund ? FUND_SECTION_ID : COMPANY_SECTION_ID} tabIndex={-1} title={fund ? "O fundo" : "A empresa"} className="asset-profile">
      {stage === "loading" && <FactsSkeleton label={`Carregando o cadastro de ${symbol}`} />}
      {stage === "pending" && <MarketPending symbol={symbol} company={profile?.company ?? null} />}
      {stage === "error" && <Retry text={errorText(symbol)} onRetry={retry} />}
      {stage === "unavailable" && <p className="asset-facts__status">{unavailableText(symbol)}</p>}
      {stage === "ready" && profile && <MarketReady symbol={symbol} profile={profile} />}
    </Panel>
  );
}

/** "A empresa" de um papel dos EUA. */
export function UsProfilePanel({ symbol }: Readonly<{ symbol: string }>) {
  const { query, gaveUp, retry } = useUsProfile(symbol);
  const profile: UsProfile | undefined = query.data;
  const stage = profileStage({ data: profile, isPending: query.isPending, isError: query.isError, gaveUp });
  const company = profile?.company ?? null;
  return (
    <Panel id={COMPANY_SECTION_ID} tabIndex={-1} title="A empresa" className="asset-profile">
      {stage === "loading" && <FactsSkeleton label={`Carregando o cadastro de ${symbol}`} />}
      {stage === "pending" && (
        <>
          <p className="asset-facts__status" role="status">
            {usPendingText(symbol)}
          </p>
          <FactsSkeleton label={`Buscando o cadastro de ${symbol}`} />
        </>
      )}
      {stage === "error" && <Retry text={errorText(symbol)} onRetry={retry} />}
      {stage === "unavailable" && <p className="asset-facts__status">{usUnavailableText(symbol)}</p>}
      {stage === "ready" && profile && (
        <>
          {profile.sec_disabled && (
            <p className="asset-facts__status" role="status">
              {SEC_DISABLED_TEXT}
            </p>
          )}
          {company && <UsCompanyFacts company={company} />}
          <Sources text={usSourcesText(profile)} />
        </>
      )}
    </Panel>
  );
}
