import type { ComponentType } from "react";
import type { Portfolio } from "../../api/types";
import { AlertsScreen } from "../alerts/AlertsScreen";
import { AnalysisSettings } from "../analysis/AnalysisSettings";
import { CriteriaScreen } from "../criteria/CriteriaScreen";
import { GoalsScreen } from "../goals/GoalsScreen";
import { ImportB3Screen } from "../importB3/ImportB3Screen";
import { IncomeAutoScreen } from "../incomeAuto/IncomeAutoScreen";
import { ObjectivesScreen } from "../objectives/ObjectivesScreen";
import { PortfoliosSettings } from "../portfolios/PortfoliosSettings";
import { TaxScreen } from "../tax/TaxScreen";

export type SettingsSection = {
  /** O trecho do endereço: `#/ajustes/<id>`. */
  id: string;
  /** O nome na lista de seções de Ajustes. */
  label: string;
  Component: ComponentType<{ portfolio: Portfolio }>;
  /**
   * O que a seção grava e que vale para uma carteira só ("mudar as metas"). Com
   * ele, em "Todas" a seção dá lugar à frase que pede a carteira; sem ele, a
   * seção abre em "Todas" (é da pessoa, ou "Todas" tem a sua: objetivos, IR).
   */
  singleAction?: string;
};

/**
 * As seções de Ajustes, na ordem em que aparecem. Seção nova é uma linha aqui:
 * a lista, o endereço e o foco saem dela.
 */
export const SETTINGS_SECTIONS: readonly SettingsSection[] = [
  { id: "metas", label: "Metas por classe", Component: GoalsScreen, singleAction: "mudar as metas e o limite por ativo" },
  { id: "criterios", label: "Critérios", Component: CriteriaScreen },
  { id: "objetivos", label: "Objetivos", Component: ObjectivesScreen },
  { id: "analise", label: "Análise", Component: AnalysisSettings, singleAction: "ajustar as regras da análise" },
  { id: "importar-b3", label: "Importar da B3", Component: ImportB3Screen, singleAction: "importar da B3" },
  { id: "impostos", label: "Impostos", Component: TaxScreen },
  { id: "alertas", label: "Alertas", Component: AlertsScreen },
  { id: "proventos-automaticos", label: "Proventos automáticos", Component: IncomeAutoScreen },
  { id: "carteiras", label: "Carteiras", Component: PortfoliosSettings },
];
