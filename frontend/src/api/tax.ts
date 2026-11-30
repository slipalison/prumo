import { request } from "./client";
import { scoped } from "./scope";
import type {
  Carryforward,
  CarryforwardRequest,
  Darf,
  DarfCode,
  InformedWithholding,
  Irpf,
  IrpfProgram,
  LateCharge,
  TaxMonths,
  TaxRules,
} from "./taxTypes";

export const taxKeys = {
  all: ["tax"] as const,
  months: (year: number) => ["tax", "months", year] as const,
  irpf: (year: number) => ["tax", "irpf", year] as const,
  program: (year: number) => ["tax", "irpf", year, "program"] as const,
  rules: (year: number) => ["tax", "rules", year] as const,
  late: (year: number, month: number, code: DarfCode, payOn: string) => ["tax", "late", year, month, code, payOn] as const,
  carryforward: ["tax", "carryforward"] as const,
};

export const taxApi = {
  months: (year: number) => request<TaxMonths>("GET", scoped(`/tax/months?year=${year}`)),
  irpf: (year: number) => request<Irpf>("GET", scoped(`/tax/irpf/${year}`)),
  program: (year: number) => request<IrpfProgram>("GET", scoped(`/tax/irpf/${year}/program`)),
  rules: (year: number) => request<TaxRules>("GET", scoped(`/tax/rules/${year}`)),
  late: (year: number, month: number, code: DarfCode, payOn: string) =>
    request<LateCharge>("GET", scoped(`/tax/darfs/${year}/${month}/late?code=${code}&pay_on=${payOn}`)),
  markPaid: (year: number, month: number, code: DarfCode) =>
    request<Darf>("POST", scoped(`/tax/darfs/${year}/${month}/paid`), { code }),
  unmarkPaid: (year: number, month: number, code: DarfCode) =>
    request<undefined>("DELETE", scoped(`/tax/darfs/${year}/${month}/paid?code=${code}`)),
  saveWithholding: (year: number, month: number, amount: number) =>
    request<InformedWithholding>("PUT", scoped(`/tax/withholding/${year}/${month}`), { amount }),
  clearWithholding: (year: number, month: number) =>
    request<undefined>("DELETE", scoped(`/tax/withholding/${year}/${month}`)),
  carryforward: () => request<Carryforward>("GET", scoped("/tax/carryforward")),
  saveCarryforward: (body: CarryforwardRequest) => request<Carryforward>("PUT", scoped("/tax/carryforward"), body),
};
