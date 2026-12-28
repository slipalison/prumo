import { useMemo, type ReactNode } from "react";
import { useMarketProfile, useUsProfile } from "../../api/assetProfile";
import type { CompanyProfile, FundProfile, ProfileSource, ProfileStatus, UsCompanyProfile } from "../../api/assetProfileTypes";
import { CopyButton } from "../../components/CopyButton";
import { ExternalLink } from "../../components/ExternalLink";
import { InfoTip } from "../../components/InfoTip";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { Term } from "../../components/Term";
import { TermText } from "../../components/TermText";
import { useToast } from "../../components/toastContext";
import { assetPath } from "../../lib/assetPage";
import { formatQuantity } from "../../lib/format";
import {
  audienceText,
  classificationLevels,
  controlText,
  dayText,
  descriptionSourceText,
  durationText,
  emptyFactText,
  errorText,
  filerText,
  fiscalYearText,
  formerNameText,
  fundSource,
  fundTypeText,
  listingSentence,
  incorporationText,
  loadingText,
  locationText,
  managementText,
  NO_MANAGER_TEXT,
  noDescriptionText,
  noOtherCodesText,
  noticeText,
  type ProfileKind,
  registrarText,
  searchingText,
  siteLabel,
  situationText,
  sourceRead,
  sourcesText,
  unavailableText,
  usSourcesText,
} from "./profileText";

/*
 * "A empresa" e "O fundo" da Página do ativo (ativo/designer.md § 1.3, 1.4 e
 * 1.6; o acabamento em ativo/design-engineer.md § 4): um `dl` sobre o painel,
 * sem caixa por fato, separação por espaço. Fato vazio fica com o rótulo e o
 * estado dele: "Não informado pela B3" só com a B3 lida; sem leitura, "Não lido
 * na B3". O porquê aparece uma vez, no aviso do topo. A estrutura não muda de um
 * ativo para outro, nem com a fonte fora do ar. Nada recolhido.
 */

export const COMPANY_SECTION_ID = "a-empresa";
export const FUND_SECTION_ID = "o-fundo";

type FactProps = {
  label: ReactNode;
  /** Na linha inteira: valor longo ou com ação (D1.5). */
  wide?: boolean;
  /** O valor; `null` (ou o `false` de um `x && …`) mostra o texto de `missing`. */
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

/** Os fatos e o estado de cada fonte: é ele que diz por que um fato está vazio. */
type SourcedFacts<T> = Readonly<T & { sources: readonly ProfileSource[] }>;

/** Os fatos de uma companhia da B3, na ordem da pergunta de quem estuda (D1.10). */
function CompanyFacts({ company, sources }: SourcedFacts<{ company: CompanyProfile }>) {
  // "Tag along" leva a marca do glossário na primeira vez em que aparece no bloco.
  const seen = useMemo(() => new Set<string>(), []);
  const b3 = emptyFactText(sources, "b3");
  const cvm = emptyFactText(sources, "cvm");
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
      <Fact label="Outros códigos" wide value={company.other_codes.length > 0 && <OtherCodes codes={company.other_codes} />} missing={noOtherCodesText(sources)} />
      <Fact label="Site" wide value={company.website && <Site url={company.website} />} missing={b3} />
    </dl>
  );
}

/** Os fatos de um FII (D1.4): tipo, gestão, quem administra, cotas e prazo. */
function FundFacts({ fund, sources }: SourcedFacts<{ fund: FundProfile }>) {
  const cvm = emptyFactText(sources, fundSource(sources));
  const b3 = emptyFactText(sources, "b3");
  return (
    <dl className="asset-facts">
      <Fact label="Tipo e segmento" wide value={fundTypeText(fund)} missing={cvm} />
      <Fact label="Mandato" value={fund.mandate} missing={cvm} />
      <Fact label="Gestão" value={fund.management && managementText(fund.management)} missing={cvm} />
      <Fact label="Nome do fundo" wide value={fund.name} missing={cvm} />
      <Fact label="Nome de pregão" value={fund.trading_name} missing={b3} />
      <Fact label="CNPJ" wide value={fund.cnpj && <Cnpj cnpj={fund.cnpj} />} missing={cvm} />
      <Fact label="Administrador" wide value={fund.administrator?.name} missing={cvm} />
      <Fact label="Gestor" wide value={fund.manager?.name} missing={NO_MANAGER_TEXT} />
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
function UsCompanyFacts({ company, sources }: SourcedFacts<{ company: UsCompanyProfile }>) {
  const sec = emptyFactText(sources, "sec");
  const description = company.description;
  const descriptionSource = description && descriptionSourceText(description, sourceRead(sources, "sec"));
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
        missing={noDescriptionText(sources)}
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
        missing={emptyFactText(sources, "yahoo")}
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
        missing={emptyFactText(sources, "sec", "yahoo")}
      />
    </dl>
  );
}

/** O esqueleto no formato do bloco pronto: a atividade em quatro linhas e oito pares (a altura fica perto da final). */
function FactsSkeleton() {
  return (
    <div className="asset-facts" aria-hidden="true">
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
    </div>
  );
}

function RetryButton({ onRetry }: Readonly<{ onRetry: () => void }>) {
  return (
    <button type="button" className="link-btn" onClick={onRetry}>
      Tentar de novo
    </button>
  );
}

type NoticeProps = {
  text: string | null;
  /** Só para quem ouve: o esqueleto já diz "carregando" para quem vê. */
  spokenOnly: boolean;
  /** Só quando pedir de novo faz alguma coisa. */
  onRetry: (() => void) | null;
};

/**
 * A região viva do painel, uma só, montada do carregamento ao fim: o leitor de
 * tela ouve a troca porque o texto muda dentro do mesmo elemento. Sem texto,
 * não ocupa espaço (`sr-only`; `display: none` a tiraria da árvore de
 * acessibilidade). O botão fica fora dela, para não entrar na frase.
 */
function Notice({ text, spokenOnly, onRetry }: Readonly<NoticeProps>) {
  const seen = text !== null && !spokenOnly;
  return (
    <div className={seen ? "asset-facts__error" : "sr-only"}>
      <output className="asset-facts__status">{text}</output>
      {onRetry && <RetryButton onRetry={onRetry} />}
    </div>
  );
}

type Stage = "loading" | "error" | "unavailable" | "searching" | "facts";

type ProfileRead = {
  data: { status: ProfileStatus; sources: ProfileSource[] } | undefined;
  isError: boolean;
  gaveUp: boolean;
  retry: () => void;
};

/** Se há fatos, a tela mostra os fatos: erro e espera só tomam o painel quando não há nada para mostrar. */
function profileStage({ data, isError, gaveUp }: ProfileRead, hasFacts: boolean): Stage {
  if (!data) return isError ? "error" : "loading";
  if (data.status === "unavailable") return "unavailable";
  if (data.status !== "pending" || hasFacts) return "facts";
  return gaveUp ? "error" : "searching";
}

type ProfileFrameProps = {
  id: string;
  title: string;
  symbol: string;
  kind: ProfileKind;
  read: ProfileRead;
  hasFacts: boolean;
  /** Os EUA com a leitura da SEC desligada, mesmo com um cadastro guardado. */
  secDisabled?: boolean;
  /** Os fatos e o rodapé das fontes. */
  children: ReactNode;
};

/** O que é comum aos três painéis: o aviso no topo, o esqueleto, o erro e, com dado, os fatos. */
function ProfileFrame({ id, title, symbol, kind, read, hasFacts, secDisabled, children }: Readonly<ProfileFrameProps>) {
  const stage = profileStage(read, hasFacts);
  const input = { symbol, kind, sources: read.data?.sources ?? [] };
  const notice: Record<Stage, () => string | null> = {
    loading: () => loadingText(symbol),
    error: () => null,
    unavailable: () => unavailableText(input),
    searching: () => searchingText(input),
    facts: () => noticeText({ ...input, waiting: !read.gaveUp, secDisabled }),
  };
  // O botão some ao ser tocado: o foco vai para o painel antes, para não cair no nada.
  const retry = () => {
    document.getElementById(id)?.focus({ preventScroll: true });
    read.retry();
  };
  return (
    <Panel id={id} tabIndex={-1} title={title} className="asset-profile">
      <Notice text={notice[stage]()} spokenOnly={stage === "loading"} onRetry={stage === "facts" && read.gaveUp ? retry : null} />
      {stage === "error" && (
        <div className="asset-facts__error">
          <p className="form-error" role="alert">
            {errorText(symbol)}
          </p>
          <RetryButton onRetry={retry} />
        </div>
      )}
      {(stage === "loading" || stage === "searching") && <FactsSkeleton />}
      {stage === "facts" && children}
    </Panel>
  );
}

/** "A empresa" (ação e unit) ou "O fundo" (FII) de um papel da B3. */
export function MarketProfilePanel({ symbol, fund }: Readonly<{ symbol: string; fund: boolean }>) {
  const { query, gaveUp, retry } = useMarketProfile(symbol);
  const profile = query.data;
  const sources = profile?.sources ?? [];
  return (
    <ProfileFrame
      id={fund ? FUND_SECTION_ID : COMPANY_SECTION_ID}
      title={fund ? "O fundo" : "A empresa"}
      symbol={symbol}
      kind={fund ? "fund" : "company"}
      read={{ data: profile, isError: query.isError, gaveUp, retry }}
      hasFacts={Boolean(profile?.company ?? profile?.fund)}
    >
      {profile?.fund && <FundFacts fund={profile.fund} sources={sources} />}
      {profile?.company && <CompanyFacts company={profile.company} sources={sources} />}
      <Sources text={sourcesText(sources, fund)} />
    </ProfileFrame>
  );
}

/** "A empresa" de um papel dos EUA. */
export function UsProfilePanel({ symbol }: Readonly<{ symbol: string }>) {
  const { query, gaveUp, retry } = useUsProfile(symbol);
  const profile = query.data;
  return (
    <ProfileFrame
      id={COMPANY_SECTION_ID}
      title="A empresa"
      symbol={symbol}
      kind="us"
      read={{ data: profile, isError: query.isError, gaveUp, retry }}
      hasFacts={Boolean(profile?.company)}
      secDisabled={profile?.sec_disabled}
    >
      {profile?.company && <UsCompanyFacts company={profile.company} sources={profile.sources} />}
      <Sources text={profile ? usSourcesText(profile) : null} />
    </ProfileFrame>
  );
}
