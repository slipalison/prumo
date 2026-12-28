import { useId, useState, type SubmitEvent } from "react";
import { AssetIcon } from "../../components/AssetIcon";
import { errorMessage } from "../../api/client";
import { useStudyList, useStudyListAdd, useStudyListRemove } from "../../api/studyList";
import type { StudyClass, StudyItem, StudyList } from "../../api/studyListTypes";
import type { SymbolSuggestion } from "../../api/types";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { IconInfo } from "../../components/icons";
import { InfoTip } from "../../components/InfoTip";
import { Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { Term } from "../../components/Term";
import { assetPath } from "../../lib/assetPage";
import { moneyIn } from "../../lib/currency";
import type { Money } from "../../lib/money";
import { useMoney } from "../../lib/privacy";
import { useSort, useStableOrder } from "../../lib/useSort";
import { QuestionnaireCell, QuestionnaireScoreCell } from "../answers/QuestionnaireCell";
import { SCORE_COLUMN_INFO } from "../answers/answersStory";
import { SymbolCombobox } from "../portfolio/SymbolCombobox";
import { STUDY_SORT } from "./studyListSort";
import {
  addedText,
  answersDetail,
  answersLine,
  countText,
  incomeMarks,
  STUDY_CLASS_LABEL,
  STUDY_KIND_LABEL,
  STUDY_NOTICE,
  statusText,
  studySummary,
  studyTitle,
  yield12mLine,
  yieldLine,
} from "./studyListStory";

/** O aviso fixo: estar na lista não é recomendação. Sempre à vista. */
export function StudyNotice() {
  return (
    <p className="study-notice">
      <IconInfo className="study-notice__icon" width={16} height={16} aria-hidden="true" />
      <span>{STUDY_NOTICE}</span>
    </p>
  );
}

/** A classe que a busca sugere, quando é dos EUA (senão, a escolhida fica). */
function usClassOf(suggestion: SymbolSuggestion): StudyClass | null {
  if (suggestion.listed_on_b3) return null;
  if (suggestion.suggested_class === "us_reits" || suggestion.suggested_class === "intl_stocks") return suggestion.suggested_class;
  return null;
}

function StudyAddForm({ full }: Readonly<{ full: boolean }>) {
  const ids = { symbol: useId(), cls: useId() };
  const [text, setText] = useState("");
  const [assetClass, setAssetClass] = useState<StudyClass>("intl_stocks");
  const [notice, setNotice] = useState<string | null>(null);
  const add = useStudyListAdd();
  const symbol = text.trim().toUpperCase();
  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    if (!symbol) return;
    add.mutate(
      { symbol, assetClass },
      {
        onSuccess: (added) => {
          setText("");
          setNotice(addedText(added));
        },
        onError: (error) => setNotice(errorMessage(error)),
      },
    );
  };
  return (
    <form className="study-add" onSubmit={submit}>
      <div className="field study-add__symbol">
        <SymbolCombobox
          id={ids.symbol}
          label="Papel dos EUA (ação, REIT ou ETF)"
          placeholder="AAPL, O, VTI…"
          value={text}
          onChange={(next) => {
            setText(next);
            setNotice(null);
          }}
          onSelect={(suggestion) => {
            const usClass = usClassOf(suggestion);
            if (usClass === null) {
              setNotice("A lista de estudo é para papéis dos EUA. Para a B3, use Seguir, acima.");
              return;
            }
            setText(suggestion.symbol);
            setAssetClass(usClass);
          }}
        />
      </div>
      <div className="field">
        <label htmlFor={ids.cls} className="field__label">
          Classe
        </label>
        <select id={ids.cls} className="text-input" value={assetClass} onChange={(event) => setAssetClass(event.target.value as StudyClass)}>
          <option value="intl_stocks">{STUDY_CLASS_LABEL.intl_stocks}</option>
          <option value="us_reits">{STUDY_CLASS_LABEL.us_reits}</option>
        </select>
      </div>
      <button type="submit" className="btn btn--soft" disabled={!symbol || full || add.isPending}>
        Pôr na lista
      </button>
      {notice && <output className="field__hint study-add__notice">{notice}</output>}
    </form>
  );
}

function StudyIncomeCell({ item, money }: Readonly<{ item: StudyItem; money: Money }>) {
  const income = item.income;
  if (!income) return <span className="study-muted">ainda sem dado de proventos</span>;
  const recent = yield12mLine(income);
  const marks = incomeMarks(income, money);
  return (
    <span className="study-cell">
      <span>{yieldLine(income)}</span>
      {recent && <span className="study-muted">{recent}</span>}
      {marks.map((mark) => (
        <span key={mark} className="study-mark">
          {mark}
        </span>
      ))}
    </span>
  );
}

function StudyPriceCell({ item, money }: Readonly<{ item: StudyItem; money: Money }>) {
  const price = item.price;
  if (!price) return <span className="study-muted">sem cotação ainda</span>;
  return (
    <span className="study-cell">
      <span>{moneyIn(money, price.currency).perShare(price.price)}</span>
      {price.price_brl !== null && price.currency !== "BRL" && <span className="study-muted">{money.brl(price.price_brl)}</span>}
    </span>
  );
}

/** As colunas da lista; `onRemove` tira o papel da linha. */
function studyColumns(money: Money, onRemove: (symbol: string) => void): DataColumn<StudyItem>[] {
  return [
    {
      key: "paper",
      label: "Papel",
      rowHeader: true,
      sortBy: "symbol",
      cell: (item) => (
        <span className="market-asset market-asset--icon">
          <AssetIcon symbol={item.symbol} name={item.name ?? item.symbol} assetClass={item.asset_class} size="sm" />
          <a className="market-asset__symbol" href={`#/${assetPath(item.symbol)}`}>
            {item.symbol}
          </a>
          <span className="market-asset__name">
            {[item.name, STUDY_KIND_LABEL[item.kind], STUDY_CLASS_LABEL[item.asset_class]].filter(Boolean).join(" · ")}
            {item.in_portfolio && " · na carteira"}
          </span>
        </span>
      ),
    },
    { key: "status", label: "Leitura", sortBy: "status", cell: (item) => <span className="study-status">{statusText(item.status)}</span> },
    {
      key: "answers",
      label: "Seus critérios",
      sortBy: "answers_yes",
      cell: (item) => (
        <span className="study-cell">
          {item.answers && <span>{answersLine(item.answers)}</span>}
          <span className="study-muted">{answersDetail(item)}</span>
        </span>
      ),
    },
    { key: "income", label: "Rendimento", sortBy: "yield", cell: (item) => <StudyIncomeCell item={item} money={money} /> },
    { key: "price", label: "Preço", align: "end", sortBy: "price", cell: (item) => <StudyPriceCell item={item} money={money} /> },
    {
      key: "questionnaire",
      label: "Questionário",
      sortBy: "questionnaire",
      cell: (item) => <QuestionnaireCell symbol={item.symbol} progress={item.questionnaire} inPortfolio={item.in_portfolio} />,
    },
    {
      key: "score",
      label: "Nota",
      sortBy: "score",
      headerInfo: <InfoTip label="Sobre a nota do questionário">{SCORE_COLUMN_INFO}</InfoTip>,
      cell: (item) => <QuestionnaireScoreCell symbol={item.symbol} progress={item.questionnaire} inPortfolio={item.in_portfolio} />,
    },
    {
      key: "remove",
      label: "Ação",
      align: "end",
      cell: (item) => (
        <button type="button" className="link-btn market-unfollow study-remove" onClick={() => onRemove(item.symbol)}>
          Tirar da lista<span className="sr-only"> {item.symbol}</span>
        </button>
      ),
    },
  ];
}

function StudyBody({ list }: Readonly<{ list: StudyList }>) {
  const money = useMoney();
  const remove = useStudyListRemove();
  const full = list.count >= list.limit;
  const sort = useSort(STUDY_SORT, { count: list.items.length });
  const rows = useStableOrder(list.items, (item) => item.symbol, STUDY_SORT, sort.state);
  return (
    <>
      <p className="study-summary">{studySummary(list)}</p>
      <StudyNotice />
      {list.sec_disabled && (
        <output className="study-alert">
          A leitura da SEC está desligada neste servidor: nenhum papel da lista ganha régua até ela voltar. Preço e proventos continuam
          sendo lidos.
        </output>
      )}
      <StudyAddForm full={full} />
      <p className="field__hint study-count">
        {countText(list)}
        {full && ". Tire um papel para pôr outro."}
      </p>
      <DataTable
        caption="Lista de estudo dos EUA"
        columns={studyColumns(money, (symbol) => remove.mutate(symbol))}
        rows={rows}
        rowKey={(item) => item.symbol}
        sorting={sort}
        cozy
        empty="Nenhum papel dos EUA na lista. Ponha pela busca acima ou pelo botão “Pôr na lista de estudo” da página do ativo dos EUA."
      />
      {remove.isError && (
        <p className="form-error" role="alert">
          {errorMessage(remove.error)}
        </p>
      )}
    </>
  );
}

/**
 * A lista de estudo dos EUA em Seguidos: até 100 ações, REITs ou ETFs dos EUA
 * que ganham a régua e a renda por cota sem estar na carteira. Nunca
 * recebem dinheiro num plano.
 */
export function StudyListPanel() {
  const query = useStudyList();
  return (
    <Panel
      title={studyTitle(query.data?.count ?? 0)}
      subtitle="Para estudar papéis dos EUA: o estado da leitura da SEC, a régua das suas perguntas e o rendimento por cota, líquido dos 30% retidos lá."
      info={
        <>
          Não há tabela de mercado dos EUA (não existe preço em lote gratuito), então a régua dos EUA vale para a carteira e para esta lista. A{" "}
          <Term id="lista-de-estudo">lista de estudo</Term> entra nas leituras que o Prumo já faz: a SEC, o Yahoo e as respostas automáticas.
        </>
      }
      infoLabel="Sobre a lista de estudo"
    >
      {query.isPending && <Skeleton height={120} />}
      {query.isError && (
        <p className="form-error" role="alert">
          {errorMessage(query.error)}
        </p>
      )}
      {query.data && <StudyBody list={query.data} />}
    </Panel>
  );
}
