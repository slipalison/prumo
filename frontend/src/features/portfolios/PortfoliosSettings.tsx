import { useId, useState, type FormEvent, type ReactNode } from "react";
import { ApiError, errorMessage } from "../../api/client";
import type { B3InstitutionLink } from "../../api/b3InstitutionsTypes";
import type { PortfolioSummary } from "../../api/portfoliosTypes";
import type { Taxpayer, TaxpayerWithPortfolios } from "../../api/taxpayersTypes";
import { usePortfolioScope } from "../../app/portfolioScope";
import { IconArrowDown, IconCheck, IconClose, IconEdit, IconPlus, IconTrash } from "../../components/icons";
import { Grid, Page, PageHeader, Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Skeleton } from "../../components/Skeleton";
import { useToast } from "../../components/toastContext";
import { cx } from "../../lib/cx";
import { plural } from "../../lib/format";
import { useFocusOnMount } from "../../lib/useFocusOnMount";
import {
  useB3Institutions,
  useCreatePortfolio,
  useCreateTaxpayer,
  useRemoveTaxpayer,
  useRenameTaxpayer,
  useSaveB3Institution,
  useSetPortfolioTaxpayer,
  useTaxpayers,
  useUpdatePortfolio,
} from "./usePortfolios";
import { taxLine, taxpayerOption } from "./portfoliosText";
import "./portfolios.css";

/** O que o `PUT /portfolios/{pid}/tax/taxpayer` respondeu, em palavras. */
function taxResultText(taxpayer: Taxpayer | null): string {
  if (taxpayer === null) return "fora do IR";
  return taxpayer.is_self ? "conta no seu IR" : `IR de ${taxpayer.name}, à parte`;
}

/** O valor do `<select>` de IR para "fora do IR" (`taxpayer_id: null`). */
const OUT_OF_TAX = "none";
/** O valor do `<select>` da corretora para "perguntar na prévia" (`portfolio_id: null`). */
const ASK = "ask";

/** Rota que este servidor ainda não tem (a fatia que a cria entra junto com esta tela). */
function notYet(error: unknown): boolean {
  return error instanceof ApiError && (error.status === 404 || error.status === 405);
}

/**
 * Ajustes › Carteiras: o nome, a ordem, o IR (titular) e o arquivo de cada
 * carteira; os titulares do IR; e as ligações corretora → carteira da
 * importação da B3. Tudo é da pessoa: vale igual em qualquer carteira aberta.
 */
export function PortfoliosSettings() {
  const { everything, canCreate } = usePortfolioScope();
  const active = everything.filter((p) => !p.archived).sort((a, b) => a.position - b.position);
  const archived = everything.filter((p) => p.archived).sort((a, b) => a.position - b.position);
  const taxpayers = useTaxpayers();

  return (
    <Page className="portfolios-settings">
      <PageHeader
        title="Carteiras"
        summary={
          active.length > 1
            ? `${active.length} carteiras ativas, cada uma com metas, ativos, caixa e livro próprios; "Todas" mostra a soma.`
            : "Uma carteira por enquanto. Com duas ou mais, o seletor aparece no alto da navegação."
        }
        infoLabel="Sobre as carteiras"
        info='Cada carteira é independente: metas, ativos, lançamentos, caixa e desempenho são dela. "Todas" soma as carteiras ativas, só para ler. Os critérios dos checklists e os alertas são seus, valem para todas.'
        actions={<NewPortfolio canCreate={canCreate} />}
      />

      <Panel title="Suas carteiras" subtitle={canCreate ? "Nome, ordem no seletor, IR e arquivo" : "De quem é o IR de cada uma"}>
        <ol className="portfolio-rows">
          {active.map((portfolio, index) => (
            <PortfolioRow
              key={portfolio.id}
              portfolio={portfolio}
              taxpayers={taxpayers.data?.taxpayers ?? []}
              taxpayersReady={taxpayers.isSuccess}
              canMoveUp={index > 0}
              canMoveDown={index < active.length - 1}
              manageable={canCreate}
            />
          ))}
        </ol>
        {!canCreate && (
          <p className="field__hint portfolio-rows__later">Renomear, mudar a ordem e arquivar chegam com a próxima versão do Prumo.</p>
        )}
        {archived.length > 0 && (
          <section className="portfolio-rows__archived" aria-label="Carteiras arquivadas">
            <h3 className="section-title">
              {archived.length} {plural(archived.length, ["arquivada", "arquivadas"])}
            </h3>
            <p className="field__hint">Fora de "Todas" e do seletor; os dados continuam guardados.</p>
            <ol className="portfolio-rows">
              {archived.map((portfolio) => (
                <PortfolioRow
                  key={portfolio.id}
                  portfolio={portfolio}
                  taxpayers={taxpayers.data?.taxpayers ?? []}
                  taxpayersReady={taxpayers.isSuccess}
                  canMoveUp={false}
                  canMoveDown={false}
                  manageable={canCreate}
                />
              ))}
            </ol>
          </section>
        )}
      </Panel>

      <Grid cols={2} alignStart>
        <TaxpayersPanel />
        <InstitutionsPanel portfolios={active} />
      </Grid>
    </Page>
  );
}

/** "Nova carteira": pronto, mas só cria quando o servidor diz que pode (`can_create`). */
function NewPortfolio({ canCreate }: Readonly<{ canCreate: boolean }>) {
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const create = useCreatePortfolio();
  const toast = useToast();
  const hintId = useId();
  const inputId = useId();
  const newNameRef = useFocusOnMount<HTMLInputElement>(open);

  if (!canCreate) {
    return (
      <div className="new-portfolio">
        <MagneticButton variant="soft" magnetic={false} aria-disabled="true" aria-describedby={hintId} onClick={() => undefined}>
          <IconPlus width={18} height={18} /> Nova carteira
        </MagneticButton>
        <span id={hintId} className="field__hint new-portfolio__hint">
          Criar outra carteira chega na próxima versão do Prumo.
        </span>
      </div>
    );
  }

  const submit = (event: FormEvent) => {
    event.preventDefault();
    const trimmed = name.trim();
    if (!trimmed) return;
    create.mutate(
      { name: trimmed },
      {
        onSuccess: (created) => {
          setOpen(false);
          setName("");
          toast({ tone: "success", message: `Carteira ${created.name} criada.` });
        },
      },
    );
  };

  if (!open) {
    return (
      <MagneticButton onClick={() => setOpen(true)}>
        <IconPlus width={18} height={18} /> Nova carteira
      </MagneticButton>
    );
  }
  return (
    <form className="new-portfolio new-portfolio--form" onSubmit={submit}>
      <label htmlFor={inputId} className="sr-only">
        Nome da carteira nova
      </label>
      <input
        id={inputId}
        className="text-input"
        value={name}
        maxLength={60}
        placeholder="Nome da carteira"
        ref={newNameRef}
        onChange={(event) => setName(event.target.value)}
      />
      <MagneticButton type="submit" loading={create.isPending} disabled={name.trim().length === 0}>
        Criar
      </MagneticButton>
      <MagneticButton variant="ghost" magnetic={false} onClick={() => setOpen(false)}>
        Cancelar
      </MagneticButton>
      {create.isError && (
        <p className="form-error" role="alert">
          {errorMessage(create.error)}
        </p>
      )}
    </form>
  );
}

type PortfolioRowProps = {
  portfolio: PortfolioSummary;
  taxpayers: readonly Taxpayer[];
  taxpayersReady: boolean;
  canMoveUp: boolean;
  canMoveDown: boolean;
  /**
   * O servidor já muda nome, ordem e arquivo (`PATCH /portfolios/{id}`, da versão
   * de contração, junto com o `POST`: a tela o liga pelo `can_create`). Sem ele,
   * a linha não oferece o que não funcionaria.
   */
  manageable: boolean;
};

function PortfolioRow({ portfolio, taxpayers, taxpayersReady, canMoveUp, canMoveDown, manageable }: Readonly<PortfolioRowProps>) {
  const update = useUpdatePortfolio();
  const setTaxpayer = useSetPortfolioTaxpayer();
  const toast = useToast();
  const [renaming, setRenaming] = useState(false);
  const [name, setName] = useState(portfolio.name);
  const nameId = useId();
  const taxId = useId();
  const renameRef = useFocusOnMount<HTMLInputElement>(renaming);

  const save = (body: Parameters<typeof update.mutate>[0]["body"], done: string) =>
    update.mutate(
      { id: portfolio.id, body },
      {
        onSuccess: () => toast({ tone: "success", message: done }),
        onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
      },
    );

  const rename = (event: FormEvent) => {
    event.preventDefault();
    const trimmed = name.trim();
    if (!trimmed || trimmed === portfolio.name) {
      setRenaming(false);
      return;
    }
    update.mutate(
      { id: portfolio.id, body: { name: trimmed } },
      {
        onSuccess: () => {
          setRenaming(false);
          toast({ tone: "success", message: `Carteira renomeada para ${trimmed}.` });
        },
      },
    );
  };

  const taxValue = portfolio.taxpayer_id ?? OUT_OF_TAX;

  return (
    <li className={cx("portfolio-row", portfolio.archived && "is-archived", !manageable && "portfolio-row--tax-only")}>
      {manageable && <div className="portfolio-row__order">
        <button
          type="button"
          className="icon-btn icon-btn--sm portfolio-row__up"
          aria-label={`Subir ${portfolio.name} na ordem`}
          disabled={!canMoveUp || update.isPending}
          onClick={() => save({ position: portfolio.position - 1 }, `${portfolio.name} subiu na ordem.`)}
        >
          <IconArrowDown width={16} height={16} />
        </button>
        <button
          type="button"
          className="icon-btn icon-btn--sm"
          aria-label={`Descer ${portfolio.name} na ordem`}
          disabled={!canMoveDown || update.isPending}
          onClick={() => save({ position: portfolio.position + 1 }, `${portfolio.name} desceu na ordem.`)}
        >
          <IconArrowDown width={16} height={16} />
        </button>
      </div>}

      <div className="portfolio-row__name">
        {renaming ? (
          <form className="portfolio-row__rename" onSubmit={rename}>
            <label htmlFor={nameId} className="sr-only">
              Novo nome de {portfolio.name}
            </label>
            <input
              id={nameId}
              className="text-input"
              value={name}
              maxLength={60}
              ref={renameRef}
              onChange={(event) => setName(event.target.value)}
            />
            <button type="submit" className="icon-btn" aria-label="Salvar o nome" disabled={update.isPending}>
              <IconCheck />
            </button>
            <button
              type="button"
              className="icon-btn"
              aria-label="Cancelar"
              onClick={() => {
                setName(portfolio.name);
                setRenaming(false);
              }}
            >
              <IconClose />
            </button>
          </form>
        ) : (
          <>
            <strong className="portfolio-row__title">{portfolio.name}</strong>
            {portfolio.first && <span className="portfolio-row__tag">carteira 1</span>}
            {manageable && (
              <button type="button" className="icon-btn icon-btn--sm" aria-label={`Renomear ${portfolio.name}`} onClick={() => setRenaming(true)}>
                <IconEdit />
              </button>
            )}
          </>
        )}
        {renaming && update.isError && (
          <p className="form-error" role="alert">
            {errorMessage(update.error)}
          </p>
        )}
      </div>

      <div className="portfolio-row__tax">
        <label htmlFor={taxId} className="sr-only">
          IR de {portfolio.name}
        </label>
        {taxpayersReady ? (
          <select
            id={taxId}
            className="text-input portfolio-row__select"
            value={taxValue}
            disabled={setTaxpayer.isPending}
            onChange={(event) => {
              const value = event.target.value;
              const taxpayerId = value === OUT_OF_TAX ? null : value;
              setTaxpayer.mutate(
                { portfolioId: portfolio.id, taxpayerId },
                {
                  onSuccess: (result) =>
                    toast({ tone: "success", message: `${portfolio.name}: ${taxResultText(result.taxpayer)}.` }),
                  // Outro titular que não o "Eu" é 422 `taxpayer_unavailable` até a contração: a frase diz isso.
                  onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
                },
              );
            }}
          >
            {taxpayers.map((t) => (
              <option key={t.id} value={t.id}>
                {taxpayerOption(t)}
              </option>
            ))}
            <option value={OUT_OF_TAX}>Fora do IR</option>
          </select>
        ) : (
          <span className="field__hint">{taxLine(portfolio, taxpayers)}</span>
        )}
      </div>

      {manageable && (
        <div className="portfolio-row__archive">
          {portfolio.first ? (
            <span className="field__hint">Não se arquiva</span>
          ) : (
            <button
              type="button"
              className="link-btn"
              disabled={update.isPending}
              onClick={() =>
                save(
                  { archived: !portfolio.archived },
                  portfolio.archived ? `${portfolio.name} voltou para "Todas".` : `${portfolio.name} arquivada.`,
                )
              }
            >
              {portfolio.archived ? "Reativar" : "Arquivar"}
            </button>
          )}
        </div>
      )}
    </li>
  );
}

/** Os titulares do IR: o "Eu" e quem tem carteira à parte (resposta 4 do dono: apuração própria). */
function TaxpayersPanel() {
  const taxpayers = useTaxpayers();
  const create = useCreateTaxpayer();
  const toast = useToast();
  const [name, setName] = useState("");
  const inputId = useId();

  const submit = (event: FormEvent) => {
    event.preventDefault();
    const trimmed = name.trim();
    if (!trimmed) return;
    create.mutate(trimmed, {
      onSuccess: (created) => {
        setName("");
        toast({ tone: "success", message: `Titular ${created.name} incluído.` });
      },
    });
  };

  return (
    <Panel
      title="Titulares do IR"
      subtitle="De quem é o CPF de cada carteira"
      infoLabel="Sobre os titulares"
      info="A carteira de outro CPF (um familiar) apura o imposto à parte: isenção, prejuízo a compensar, DARF e bens e direitos próprios. Nunca soma com a sua. Fora do IR, a carteira não entra em apuração nenhuma."
    >
      {taxpayers.isPending && <Skeleton height={44} />}
      {taxpayers.isError &&
        (notYet(taxpayers.error) ? (
          <p className="field__hint">Os titulares chegam com a próxima versão do servidor; até lá, toda carteira conta no seu IR.</p>
        ) : (
          <p className="form-error" role="alert">
            {errorMessage(taxpayers.error)}
          </p>
        ))}
      {taxpayers.data && (
        <>
          <ul className="taxpayer-list">
            {taxpayers.data.taxpayers.map((t) => (
              <TaxpayerRow key={t.id} taxpayer={t} />
            ))}
          </ul>
          <form className="inline-form" onSubmit={submit}>
            <label htmlFor={inputId} className="field__label">
              Novo titular
            </label>
            <div className="inline-form__row">
              <input
                id={inputId}
                className="text-input"
                value={name}
                maxLength={60}
                placeholder="Nome"
                onChange={(event) => setName(event.target.value)}
              />
              <MagneticButton type="submit" variant="soft" magnetic={false} loading={create.isPending} disabled={name.trim().length === 0}>
                Incluir
              </MagneticButton>
            </div>
            {create.isError && (
              <p className="form-error" role="alert">
                {errorMessage(create.error)}
              </p>
            )}
          </form>
        </>
      )}
    </Panel>
  );
}

/** Um titular: o nome (renomear), quantas carteiras são dele e tirar (só o que não é o "Eu" e está sem carteira). */
function TaxpayerRow({ taxpayer }: Readonly<{ taxpayer: TaxpayerWithPortfolios }>) {
  const rename = useRenameTaxpayer();
  const remove = useRemoveTaxpayer();
  const toast = useToast();
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState(taxpayer.name);
  const inputId = useId();
  const inputRef = useFocusOnMount<HTMLInputElement>(editing);
  const count = taxpayer.portfolio_ids.length;
  const owns = count === 0 ? "sem carteira" : `${count} ${plural(count, ["carteira", "carteiras"])}`;

  const submit = (event: FormEvent) => {
    event.preventDefault();
    const trimmed = name.trim();
    if (!trimmed || trimmed === taxpayer.name) {
      setEditing(false);
      return;
    }
    rename.mutate(
      { id: taxpayer.id, name: trimmed },
      {
        onSuccess: () => {
          setEditing(false);
          toast({ tone: "success", message: `Titular renomeado para ${trimmed}.` });
        },
      },
    );
  };

  const drop = () =>
    remove.mutate(taxpayer.id, {
      onSuccess: () => toast({ tone: "info", message: `Titular ${taxpayer.name} tirado.` }),
      onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
    });

  return (
    <li className="taxpayer-list__item">
      {editing ? (
        <form className="portfolio-row__rename" onSubmit={submit}>
          <label htmlFor={inputId} className="sr-only">
            Novo nome de {taxpayer.name}
          </label>
          <input id={inputId} ref={inputRef} className="text-input" value={name} maxLength={60} onChange={(event) => setName(event.target.value)} />
          <button type="submit" className="icon-btn" aria-label="Salvar o nome do titular" disabled={rename.isPending}>
            <IconCheck />
          </button>
          <button
            type="button"
            className="icon-btn"
            aria-label="Cancelar"
            onClick={() => {
              setName(taxpayer.name);
              setEditing(false);
            }}
          >
            <IconClose />
          </button>
        </form>
      ) : (
        <>
          <span className="taxpayer-list__name">
            <strong>{taxpayer.name}</strong>
            <span className="muted">
              {taxpayer.is_self ? "você" : "apura à parte"} · {owns}
            </span>
          </span>
          <span className="taxpayer-list__actions">
            <button type="button" className="icon-btn icon-btn--sm" aria-label={`Renomear o titular ${taxpayer.name}`} onClick={() => setEditing(true)}>
              <IconEdit />
            </button>
            {!taxpayer.is_self && (
              <button
                type="button"
                className="icon-btn icon-btn--sm icon-btn--danger"
                aria-label={`Tirar o titular ${taxpayer.name}`}
                disabled={remove.isPending}
                onClick={drop}
              >
                <IconTrash />
              </button>
            )}
          </span>
        </>
      )}
      {editing && rename.isError && (
        <p className="form-error" role="alert">
          {errorMessage(rename.error)}
        </p>
      )}
    </li>
  );
}

/** As ligações corretora → carteira da importação da B3 (resposta 3 do dono). */
function InstitutionsPanel({ portfolios }: Readonly<{ portfolios: PortfolioSummary[] }>) {
  const links = useB3Institutions();
  const save = useSaveB3Institution();
  const toast = useToast();
  const [institution, setInstitution] = useState("");
  const [target, setTarget] = useState(portfolios[0]?.id ?? ASK);
  const nameId = useId();
  const targetId = useId();

  const link = (body: B3InstitutionLink, done: string, after?: () => void) =>
    save.mutate(body, {
      onSuccess: () => {
        after?.();
        toast({ tone: "success", message: done });
      },
      onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
    });

  const nameOf = (id: string | null) => portfolios.find((p) => p.id === id)?.name;

  const submit = (event: FormEvent) => {
    event.preventDefault();
    const trimmed = institution.trim();
    if (!trimmed) return;
    const portfolioId = target === ASK ? null : target;
    link({ institution: trimmed, portfolio_id: portfolioId }, `${trimmed} ligada a ${nameOf(portfolioId) ?? "perguntar na prévia"}.`, () =>
      setInstitution(""),
    );
  };

  const options = (
    <>
      {portfolios.map((p) => (
        <option key={p.id} value={p.id}>
          {p.name}
        </option>
      ))}
      <option value={ASK}>Perguntar na prévia</option>
    </>
  );

  return (
    <Panel
      title="Importação da B3"
      subtitle="Cada corretora manda as linhas dela para uma carteira"
      infoLabel="Sobre as corretoras"
      info='O extrato da B3 é do CPF inteiro, com a corretora de cada linha (coluna "Instituição"). Ligada a uma carteira, a corretora manda as linhas para lá; sem ligação, a prévia da importação pergunta.'
    >
      {links.isPending && <Skeleton height={44} />}
      {links.isError &&
        (notYet(links.error) ? (
          <p className="field__hint">As ligações chegam com a próxima versão do servidor; até lá, a importação vai toda para a carteira aberta.</p>
        ) : (
          <p className="form-error" role="alert">
            {errorMessage(links.error)}
          </p>
        ))}
      {links.data && (
        <>
          {links.data.institutions.length === 0 ? (
            <p className="field__hint">Nenhuma corretora ligada ainda: a importação pergunta a carteira de cada uma.</p>
          ) : (
            <ul className="institution-list">
              {links.data.institutions.map((item) => (
                <InstitutionRow key={item.institution} item={item} options={options} onChange={link} busy={save.isPending} />
              ))}
            </ul>
          )}
          <form className="inline-form" onSubmit={submit}>
            <span className="field__label">Ligar uma corretora</span>
            <div className="inline-form__row inline-form__row--wrap">
              <label htmlFor={nameId} className="sr-only">
                Corretora (como vem na planilha)
              </label>
              <input
                id={nameId}
                className="text-input"
                value={institution}
                placeholder="Nome na planilha"
                onChange={(event) => setInstitution(event.target.value)}
              />
              <label htmlFor={targetId} className="sr-only">
                Carteira da corretora
              </label>
              <select id={targetId} className="text-input" value={target} onChange={(event) => setTarget(event.target.value)}>
                {options}
              </select>
              <MagneticButton type="submit" variant="soft" magnetic={false} loading={save.isPending} disabled={institution.trim().length === 0}>
                Ligar
              </MagneticButton>
            </div>
          </form>
        </>
      )}
    </Panel>
  );
}

type InstitutionRowProps = {
  item: B3InstitutionLink;
  options: ReactNode;
  busy: boolean;
  onChange: (body: B3InstitutionLink, done: string) => void;
};

function InstitutionRow({ item, options, busy, onChange }: Readonly<InstitutionRowProps>) {
  const selectId = useId();
  return (
    <li className="institution-list__item">
      <label htmlFor={selectId} className="institution-list__name">
        {item.institution}
      </label>
      <select
        id={selectId}
        className="text-input"
        value={item.portfolio_id ?? ASK}
        disabled={busy}
        onChange={(event) => {
          const value = event.target.value;
          onChange(
            { institution: item.institution, portfolio_id: value === ASK ? null : value },
            value === ASK ? `${item.institution}: a importação pergunta.` : `${item.institution} ligada.`,
          );
        }}
      >
        {options}
      </select>
    </li>
  );
}
