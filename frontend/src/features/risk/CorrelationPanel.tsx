import { useMemo, useState } from "react";
import type { Risk } from "../../api/riskTypes";
import { HowToRead } from "../../components/HowToRead";
import { Panel } from "../../components/Layout";
import { Segmented } from "../../components/Segmented";
import { Term } from "../../components/Term";
import { useViewChoice } from "../../lib/viewChoice";
import { CorrelationMatrix, CorrelationScale } from "./CorrelationMatrix";
import { clusterOrder } from "./correlationOrder";
import { windowLabel } from "./riskFormat";
import { MATRIX_HOW } from "./riskHowTo";
import { matrixReading, type Pair } from "./riskStory";

/** A ordem da matriz: os que andam juntos lado a lado (a principal) ou a do peso. */
type MatrixOrder = "grupos" | "peso";
const MATRIX_ORDERS: ReadonlyArray<{ id: MatrixOrder; label: string }> = [
  { id: "grupos", label: "Por grupo" },
  { id: "peso", label: "Por peso" },
];

/**
 * A matriz de correlação, aberta: a mensagem curta está nos painéis dos pares,
 * e aqui fica a consulta inteira. A ordem principal agrupa quem anda junto
 * (`clusterOrder`), para os grupos virarem blocos perto da diagonal; a outra é
 * a do peso, a mesma da Carteira. A régua da tinta (−1, 0, 1) é a legenda da
 * matriz e fica em cima dela, sempre à vista: é o que diz o que a tinta de
 * cada célula quer dizer, e com a célula apontada marca onde o número cai. A
 * frase que a explica continua no "Como ler", embaixo.
 */
export function CorrelationPanel({ risk, pairs }: Readonly<{ risk: Risk; pairs: readonly Pair[] }>) {
  const [order, setOrder] = useViewChoice<MatrixOrder>("risco.correlacao", ["grupos", "peso"], "grupos");
  // O valor da célula apontada na matriz: a régua, em cima dela, marca onde ele cai.
  const [pointed, setPointed] = useState<number | null>(null);
  const all = risk.correlation.asset_ids;
  const { ids, values, labels } = useMemo(() => {
    const byId = new Map(risk.assets.map((a) => [a.asset_id, a.label]));
    const sequence = order === "grupos" ? clusterOrder(risk.correlation.values) : all.map((_, i) => i);
    const ordered = sequence.map((i) => all[i] ?? "");
    return {
      ids: ordered,
      values: sequence.map((i) => sequence.map((j) => risk.correlation.values[i]?.[j] ?? null)),
      labels: ordered.map((id) => byId.get(id) ?? "?"),
    };
  }, [risk, all, order]);
  const left = risk.assets.filter((a) => a.status === "ok" && !a.in_correlation).map((a) => a.label);
  const outside = left.length > 0 && (
    <p className="field__hint">
      Fora da matriz, com menos de {risk.limits.min_common} pregões na janela: {left.join(", ")}.
    </p>
  );
  const title = (
    <>
      <Term>Correlação</Term> entre os ativos
    </>
  );
  if (all.length < 2) {
    return (
      <Panel compact title={title} infoLabel="Como se calcula a correlação">
        <p className="field__hint">
          A correlação precisa de dois ativos com pelo menos {risk.limits.min_common} pregões em comum na janela.
        </p>
        {outside}
        <HowToRead measures={MATRIX_HOW.measures} scale={MATRIX_HOW.scale} />
      </Panel>
    );
  }
  return (
    <Panel
      compact
      className="corr-card"
      title={title}
      subtitle={
        order === "grupos"
          ? `${ids.length} ativos; quem anda junto fica lado a lado, e os grupos viram blocos perto da diagonal`
          : `${ids.length} ativos, do maior peso para o menor`
      }
      info={
        <>
          Correlação dos retornos diários (com proventos, em reais; o ativo dos EUA já convertido), só nos pregões em que os
          dois têm preço, com pelo menos {risk.limits.min_common} em comum. Perto de 1: sobem e caem juntos; perto de 0: sem
          relação; perto de −1: um sobe quando o outro cai. A tinta de cada célula é mais forte quanto mais perto de 1 ou de −1,
          lisa quando andam juntos e listrada quando andam em sentidos opostos. Por grupo, a ordem junta os ativos mais
          parecidos (agrupamento pela média da distância 1 − correlação).
        </>
      }
      infoLabel="Como se calcula a correlação"
      actions={<Segmented label="Ordem da matriz" options={MATRIX_ORDERS} value={order} onChange={setOrder} />}
    >
      <CorrelationScale value={pointed} />
      <CorrelationMatrix
        labels={labels}
        ids={ids}
        values={values}
        pairs={pairs}
        caption={`Correlação dos retornos diários entre os ativos, em ${windowLabel(risk.window)}`}
        onPoint={setPointed}
      />
      {outside}
      <HowToRead
        yours={matrixReading(risk.correlation.values) ?? undefined}
        measures={MATRIX_HOW.measures}
        scale={MATRIX_HOW.scale}
      />
    </Panel>
  );
}
