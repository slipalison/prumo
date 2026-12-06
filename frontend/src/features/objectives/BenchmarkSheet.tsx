import type { BenchmarkObjective } from "../../api/benchmarkTypes";
import { Sheet } from "../../components/Sheet";
import { BenchmarkForm } from "./BenchmarkForm";
import { BENCHMARK_SHEET_DESCRIPTION } from "./benchmarkStory";

/** Editar um objetivo de índice: o valor e a janela principal (o índice e a regra ficam). */
export function BenchmarkSheet({ objective, onClose }: Readonly<{ objective: BenchmarkObjective | null; onClose: () => void }>) {
  return (
    <Sheet open={objective !== null} onClose={onClose} title="Editar objetivo" description={BENCHMARK_SHEET_DESCRIPTION}>
      {objective && <BenchmarkForm key={objective.id} objective={objective} onDone={onClose} />}
    </Sheet>
  );
}
