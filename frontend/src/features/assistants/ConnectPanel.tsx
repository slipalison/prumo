import { useId, useState } from "react";
import { CopyButton } from "../../components/CopyButton";
import { Panel } from "../../components/Layout";
import { SheetTabPanel, SheetTabs } from "../../components/SheetTabs";
import { TermText } from "../../components/TermText";
import { useToast } from "../../components/toastContext";
import { copyText } from "../../lib/clipboard";
import { useViewChoice } from "../../lib/viewChoice";
import { CLIENT_GUIDES, fillUrl, type ClientGuide, type StepPart } from "./clientGuides";
import { CAN_CHANGE, CAN_CHANGE_LEAD, CAN_READ, CANNOT, canFooter, LATER_CLIENTS } from "./assistantsStory";

/*
 * "Como conectar" e "O que o assistente pode e não pode fazer" (designer.md
 * §§ 3.4 e 3.5; design-engineer.md §§ 7.2 e 7.3): uma aba com nome por
 * cliente, todas à vista, com os passos numerados e o trecho de configuração
 * já com o endereço do servidor.
 */

const CLIENT_IDS = CLIENT_GUIDES.map((guide) => guide.id);

function Step({ parts }: Readonly<{ parts: readonly StepPart[] }>) {
  return (
    <li>
      {parts.map((part, i) => {
        const key = `${i}-${typeof part === "string" ? part : part.code}`;
        return typeof part === "string" ? <span key={key}>{part}</span> : <code key={key} className="mcp-inline-code">{part.code}</code>;
      })}
    </li>
  );
}

function Snippet({ snippet, url }: Readonly<{ snippet: NonNullable<ClientGuide["snippet"]>; url: string | null }>) {
  const toast = useToast();
  const code = fillUrl(snippet.code, url);
  return (
    <figure className="code-block">
      <figcaption className="code-block__head">
        <span className="code-block__title">{snippet.title}</span>
        {url && (
          <CopyButton
            label={snippet.copyLabel}
            announce="Trecho copiado."
            onCopy={async () => {
              const ok = await copyText(code);
              if (!ok) toast({ tone: "error", message: "Não consegui copiar: selecione o trecho e copie à mão." });
              return ok;
            }}
          >
            Copiar
          </CopyButton>
        )}
      </figcaption>
      <pre className="code-block__body">
        <code>{code}</code>
      </pre>
    </figure>
  );
}

function Guide({ guide, url }: Readonly<{ guide: ClientGuide; url: string | null }>) {
  return (
    <div className="mcp-guide">
      {guide.lead && <p className="field__hint">{guide.lead}</p>}
      <ol className="mcp-steps">
        {guide.steps.map((parts) => (
          <Step key={parts.map((p) => (typeof p === "string" ? p : p.code)).join("")} parts={parts} />
        ))}
      </ol>
      {guide.snippet && <Snippet snippet={guide.snippet} url={url} />}
    </div>
  );
}

export function ConnectPanel({ url }: Readonly<{ url: string | null }>) {
  const idBase = useId();
  const [client, setClient] = useViewChoice("assistentes.cliente", CLIENT_IDS, "claude");
  return (
    <Panel title="Como conectar" className="mcp-connect">
      {!url && <p className="field__hint">O endereço entra nos trechos quando o MCP estiver ligado neste servidor.</p>}
      <SheetTabs label="Escolha o seu assistente" idBase={idBase} tabs={CLIENT_GUIDES} value={client} onChange={setClient} />
      {CLIENT_GUIDES.map((guide) => (
        <SheetTabPanel key={guide.id} idBase={idBase} tab={guide.id} active={guide.id === client}>
          <Guide guide={guide} url={url} />
        </SheetTabPanel>
      ))}
      <p className="mcp-later">{LATER_CLIENTS}</p>
    </Panel>
  );
}

type MarksProps = { id: string; title: string; lines: readonly string[]; tone: "yes" | "no"; seen: Set<string>; lead?: string };

/** Uma das listas, com o título (sem termo: título não leva a marca) e as siglas marcadas na primeira vez do painel. */
function Marks({ id, title, lines, tone, seen, lead }: Readonly<MarksProps>) {
  return (
    <section aria-labelledby={id}>
      <h3 id={id} className="mcp-subtitle">
        {title}
      </h3>
      {lead && (
        <p className="mcp-can__lead">
          <TermText seen={seen}>{lead}</TermText>
        </p>
      )}
      <ul className={`mcp-marks mcp-marks--${tone}`}>
        {lines.map((line) => (
          <li key={line}>
            <span>
              <TermText seen={seen}>{line}</TermText>
            </span>
          </li>
        ))}
      </ul>
    </section>
  );
}

/**
 * O que o assistente pode e não pode fazer (mcp2 § 2.3): ler e mudar são
 * decisões diferentes para quem consente, então são duas listas com título,
 * mais a do que ele não pode. ✓ nas duas primeiras, ✕ na terceira, no tom
 * atenuado (o título diz qual é qual).
 */
export function CanPanel({ perMinute }: Readonly<{ perMinute: number }>) {
  const readId = useId();
  const changeId = useId();
  const noId = useId();
  const [seen] = useState(() => new Set<string>());
  return (
    <Panel title="O que o assistente pode e não pode fazer" className="mcp-can">
      <Marks id={readId} title="Pode ler" lines={CAN_READ} tone="yes" seen={seen} />
      <Marks id={changeId} title="Pode mudar, com Desfazer" lines={CAN_CHANGE} tone="yes" seen={seen} lead={CAN_CHANGE_LEAD} />
      <Marks id={noId} title="Não pode" lines={CANNOT} tone="no" seen={seen} />
      <p className="mcp-footnote">
        <TermText seen={seen}>{canFooter(perMinute)}</TermText>
      </p>
    </Panel>
  );
}
