import { useAssistants, useAssistantsActivity } from "../../api/assistants";
import { errorMessage } from "../../api/client";
import { Grid, Page, PageHeader, Panel } from "../../components/Layout";
import { Skeleton } from "../../components/Skeleton";
import { orderParams } from "../../lib/sort";
import { AccessPanel } from "./AccessPanel";
import { ActivityPanel } from "./ActivityPanel";
import { ANSWERS_SORT } from "./assistantsSort";
import { assistantsSummary, DISCONNECT_STEPS } from "./assistantsStory";
import { CanPanel, ConnectPanel } from "./ConnectPanel";
import "../answers/answers.css";
import "./assistants.css";

/*
 * Ajustes › Assistentes de IA (`#/ajustes/assistentes`; designer.md § 3): o
 * interruptor do acesso, como conectar cada assistente, o que ele pode e não
 * pode fazer, o que ele fez e como desconectar. A ordem é a mesma em todo
 * estado; no celular, uma coluna na mesma ordem.
 */

const ABOUT =
  "MCP (Model Context Protocol) é o padrão que deixa um assistente de IA usar ferramentas de outro app. Conectado, o assistente lê a sua carteira com valores, busca ativos, usa o Rastreador e responde o questionário; também pode seguir ativos, adicioná-los a uma carteira, escolher o teto e gerir as carteiras, as metas e os lançamentos. Tudo passa pelo seu login do Cloudflare, e toda mudança fica marcada e se desfaz.";

function Disconnect() {
  return (
    <Panel title="Como desconectar" className="mcp-disconnect">
      <ol className="mcp-steps">
        {DISCONNECT_STEPS.map((step) => (
          <li key={step.rest}>
            {step.lead && <strong>{step.lead}</strong>}
            {step.rest}
          </li>
        ))}
      </ol>
    </Panel>
  );
}

export function AssistantsScreen() {
  const query = useAssistants();
  const settings = query.data;
  // Só as contas da semana: na ordem padrão das respostas, o mesmo pedido que a atividade faz ao abrir.
  const week = useAssistantsActivity("7d", "answers", orderParams(ANSWERS_SORT, null), settings?.server.enabled === true);
  const summary = settings ? assistantsSummary(settings, week.data?.counts["7d"] ?? null) : undefined;
  return (
    <Page className="mcp">
      <PageHeader title="Assistentes de IA" summary={summary} info={ABOUT} infoLabel="O que é um assistente com MCP" />
      {query.isPending && <Skeleton height={220} />}
      {query.isError && (
        <Panel title="Acesso">
          <p className="form-error" role="alert">
            Não consegui ler o estado dos assistentes agora. {errorMessage(query.error)}
          </p>
          <button type="button" className="link-btn" onClick={() => void query.refetch()}>
            Tentar de novo
          </button>
        </Panel>
      )}
      {settings && (
        <>
          <AccessPanel settings={settings} />
          <Grid cols={2} alignStart>
            <ConnectPanel url={settings.server.url} />
            <CanPanel perMinute={settings.rate_limit_per_minute} />
          </Grid>
          {settings.server.enabled && <ActivityPanel retentionDays={settings.access_log_days} />}
          <Disconnect />
        </>
      )}
    </Page>
  );
}
