import { useId } from "react";
import { CopyButton } from "../../components/CopyButton";
import { Panel } from "../../components/Layout";
import { SheetTabPanel, SheetTabs } from "../../components/SheetTabs";
import { useToast } from "../../components/toastContext";
import { copyText } from "../../lib/clipboard";
import { useViewChoice } from "../../lib/viewChoice";
import { CLIENT_GUIDES, fillUrl, type ClientGuide, type StepPart } from "./clientGuides";
import { CAN, CANNOT, canFooter, LATER_CLIENTS } from "./assistantsStory";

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

export function CanPanel({ perMinute }: Readonly<{ perMinute: number }>) {
  const yesId = useId();
  const noId = useId();
  return (
    <Panel title="O que o assistente pode e não pode fazer" className="mcp-can">
      <section aria-labelledby={yesId}>
        <h3 id={yesId} className="mcp-subtitle">
          Pode
        </h3>
        <ul className="mcp-marks mcp-marks--yes">
          {CAN.map((line) => (
            <li key={line}>{line}</li>
          ))}
        </ul>
      </section>
      <section aria-labelledby={noId}>
        <h3 id={noId} className="mcp-subtitle">
          Não pode
        </h3>
        <ul className="mcp-marks mcp-marks--no">
          {CANNOT.map((line) => (
            <li key={line}>{line}</li>
          ))}
        </ul>
      </section>
      <p className="mcp-footnote">{canFooter(perMinute)}</p>
    </Panel>
  );
}
