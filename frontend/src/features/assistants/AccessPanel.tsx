import { useId, useState } from "react";
import { useSetAssistantBlocked, useSetAssistantsAccess } from "../../api/assistants";
import type { AssistantClient, AssistantsSettings } from "../../api/assistantsTypes";
import { errorMessage } from "../../api/client";
import { CopyButton } from "../../components/CopyButton";
import { DataTable, type DataColumn } from "../../components/DataTable";
import { InfoTip } from "../../components/InfoTip";
import { Panel } from "../../components/Layout";
import { MagneticButton } from "../../components/MagneticButton";
import { Reveal } from "../../components/Reveal";
import { TermText } from "../../components/TermText";
import { useToast } from "../../components/toastContext";
import { copyText } from "../../lib/clipboard";
import { cx } from "../../lib/cx";
import { useSort, useStableOrder } from "../../lib/useSort";
import { day } from "../answers/answersStory";
import {
  ACCESS_SCOPE_OFF,
  ACCESS_SCOPE_ON,
  accessLine,
  ADDRESS_HINT,
  CLIENT_NAME_INFO,
  clientName,
  lastUseText,
  NO_CLIENTS,
  serverOffSteps,
  TURNED_OFF_NOW,
  UNKNOWN_CLIENT_NOTE,
} from "./assistantsStory";
import { CLIENTS_SORT } from "./assistantsSort";

/*
 * O painel "Acesso" (designer.md § 3.3; design-engineer.md § 7.1): o estado em
 * palavra antes da cor, o único botão principal da tela (ligar), o endereço
 * para copiar e quem já entrou. Desligar é seguro e volta: sem confirmação, com
 * o Desfazer na própria linha de estado.
 */

/** O endereço do servidor, em fonte de código, selecionável, com o Copiar ao lado. */
function Address({ url }: Readonly<{ url: string }>) {
  const toast = useToast();
  return (
    <div className="mcp-address">
      <p className="mcp-address__label">Endereço do servidor</p>
      <div className="mcp-address__row">
        <code className="mcp-address__code">{url}</code>
        <CopyButton
          label="Copiar endereço do servidor"
          announce="Endereço copiado."
          onCopy={async () => {
            const ok = await copyText(url);
            if (!ok) toast({ tone: "error", message: "Não consegui copiar: selecione o endereço e copie à mão." });
            return ok;
          }}
        >
          Copiar endereço
        </CopyButton>
      </div>
      <p className="field__hint">{ADDRESS_HINT}</p>
    </div>
  );
}

function clientColumns(onBlock: (client: AssistantClient, blocked: boolean) => void, busy: boolean): DataColumn<AssistantClient>[] {
  return [
    {
      key: "name",
      label: "Assistente",
      // O nome ordena; o ⓘ vem depois, fora do botão (o espaço separa os dois quando a tabela não ordena).
      headerInfo: (
        <>
          {" "}
          <InfoTip label="Sobre o nome do assistente">{CLIENT_NAME_INFO}</InfoTip>
        </>
      ),
      rowHeader: true,
      sortBy: "name",
      cell: (client) => (
        <span className="mcp-client">
          <span className="mcp-client__name">{clientName(client)}</span>
          {client.id === "unknown" && <span className="mcp-client__note">{UNKNOWN_CLIENT_NOTE}</span>}
          {client.blocked_at && <span className="mcp-client__note">Bloqueado em {day(client.blocked_at)}</span>}
        </span>
      ),
    },
    { key: "first", label: "Primeira vez", sortBy: "first_seen", cell: (client) => day(client.first_seen) },
    { key: "last", label: "Último uso", sortBy: "last_seen", cell: (client) => lastUseText(client.last_seen) },
    { key: "answers", label: "Respostas", align: "end", sortBy: "answers", cell: (client) => client.answers },
    {
      key: "action",
      label: "Ação",
      align: "end",
      cell: (client) => (
        <button type="button" className="link-btn mcp-client__action" disabled={busy} onClick={() => onBlock(client, client.blocked_at === null)}>
          {client.blocked_at ? "Desbloquear" : "Bloquear"}
          <span className="sr-only"> {clientName(client)}</span>
        </button>
      ),
    },
  ];
}

function ServerOff({ missing }: Readonly<{ missing: readonly string[] }>) {
  return (
    <div className="mcp-access__off">
      <p className="mcp-access__state">O acesso por assistentes está desligado neste servidor.</p>
      <p className="field__hint">Para quem administra o Prumo:</p>
      <ol className="mcp-steps">
        {serverOffSteps(missing).map((step) => (
          <li key={step}>{step}</li>
        ))}
      </ol>
    </div>
  );
}

type StateRowProps = {
  settings: AssistantsSettings;
  turnedOff: boolean;
  onToggle: (on: boolean) => void;
  pending: boolean;
  /** O parágrafo do que ligar abre: vem depois no DOM, e o botão de ligar o tem como descrição. */
  scopeId: string;
};

/** "Ligado desde 09/12/2026" com o ponto, ou "Desligado" com o anel; o botão do lado. */
function StateRow({ settings, turnedOff, onToggle, pending, scopeId }: Readonly<StateRowProps>) {
  const on = settings.access.enabled;
  return (
    <div className="mcp-access__row">
      <p className={cx("mcp-access__state", on ? "is-on" : "is-off")}>
        <span className="mcp-access__dot" aria-hidden="true" />
        {turnedOff && !on ? TURNED_OFF_NOW : accessLine(settings.access)}
        {turnedOff && !on && (
          <button type="button" className="link-btn mcp-access__undo" disabled={pending} onClick={() => onToggle(true)}>
            Desfazer
          </button>
        )}
      </p>
      {on ? (
        <MagneticButton variant="ghost" magnetic={false} loading={pending} onClick={() => onToggle(false)}>
          Desligar o acesso
        </MagneticButton>
      ) : (
        <MagneticButton loading={pending} aria-describedby={scopeId} onClick={() => onToggle(true)}>
          Ligar o acesso dos assistentes
        </MagneticButton>
      )}
    </div>
  );
}

export function AccessPanel({ settings }: Readonly<{ settings: AssistantsSettings }>) {
  const access = useSetAssistantsAccess();
  const block = useSetAssistantBlocked();
  const toast = useToast();
  const [turnedOff, setTurnedOff] = useState(false);
  const scopeId = useId();
  const [seen] = useState(() => new Set<string>());
  // Bloquear relê a lista: a linha fica no lugar (a ordem só muda quando a pessoa escolhe).
  const clientSort = useSort(CLIENTS_SORT, { count: settings.clients.length });
  const clients = useStableOrder(settings.clients, (client) => client.id, CLIENTS_SORT, clientSort.state);
  const toggle = (on: boolean) =>
    access.mutate(on, {
      // Desligado, a linha de estado diz "Desligado agora" com o Desfazer, até sair da página (sem aviso com prazo).
      onSuccess: () => setTurnedOff(!on),
      onError: (error) => toast({ tone: "error", message: errorMessage(error) }),
    });
  const onBlock = (client: AssistantClient, blocked: boolean) =>
    block.mutate({ id: client.id, blocked }, { onError: (error) => toast({ tone: "error", message: errorMessage(error) }) });

  return (
    <Panel title="Acesso" className="mcp-access">
      {!settings.server.enabled && <ServerOff missing={settings.server.missing} />}
      {settings.server.enabled && (
        <>
          <StateRow settings={settings} turnedOff={turnedOff} onToggle={toggle} pending={access.isPending} scopeId={scopeId} />
          {/* O consentimento, colado ao botão: corpo de texto, não dica atenuada. */}
          <p id={scopeId} className="mcp-access__scope">
            <TermText seen={seen}>{settings.access.enabled ? ACCESS_SCOPE_ON : ACCESS_SCOPE_OFF}</TermText>
          </p>
          {settings.server.url && (
            <Reveal>
              <Address url={settings.server.url} />
            </Reveal>
          )}
          <section className="mcp-clients" aria-label="Assistentes que já entraram">
            <h3 className="mcp-subtitle">Assistentes que já entraram</h3>
            <DataTable
              caption="Assistentes que já entraram"
              columns={clientColumns(onBlock, block.isPending)}
              rows={clients}
              rowKey={(client) => client.id}
              sorting={clientSort}
              cozy
              empty={NO_CLIENTS}
            />
          </section>
        </>
      )}
    </Panel>
  );
}
