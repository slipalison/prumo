import { request } from "./client";
import { scoped } from "./scope";
import type { TaxAbroad } from "./taxAbroadTypes";

export const taxAbroadKeys = {
  year: (year: number) => ["tax", "abroad", year] as const,
};

export const taxAbroadApi = {
  year: (year: number) => request<TaxAbroad>("GET", scoped(`/tax/abroad/${year}`)),
};
