import { request } from "./client";
import { scoped } from "./scope";
import type { Cash } from "./cashTypes";

export const cashApi = {
  cash: () => request<Cash>("GET", scoped("/cash")),
};
