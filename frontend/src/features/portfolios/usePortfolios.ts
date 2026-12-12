import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { b3InstitutionsApi, b3InstitutionsKeys } from "../../api/b3Institutions";
import type { B3InstitutionRequest } from "../../api/b3InstitutionsTypes";
import { keys } from "../../api/queries";
import { portfoliosApi, portfoliosKeys } from "../../api/portfolios";
import type { CreatePortfolioRequest, UpdatePortfolioRequest } from "../../api/portfoliosTypes";
import { ledgerKeys } from "../../api/ledger";
import { taxKeys } from "../../api/tax";
import { taxpayersApi, taxpayersKeys } from "../../api/taxpayers";
import { transfersApi } from "../../api/transfers";
import type { TransferRequest } from "../../api/transfersTypes";
import { usePortfolioScope } from "../../app/portfolioScope";

/*
 * O que é da pessoa (a lista de carteiras, os titulares, as ligações da B3)
 * mora no `QueryClient` de fora, o mesmo para todas as carteiras: mudar o nome
 * de uma carteira aparece no seletor e em qualquer carteira aberta depois.
 */

/** O `QueryClient` da pessoa; fora da raiz (testes de uma tela só), o da tela. */
function usePersonClient() {
  const local = useQueryClient();
  return usePortfolioScope().personClient ?? local;
}

export function useUpdatePortfolio() {
  const client = usePersonClient();
  return useMutation(
    {
      mutationFn: ({ id, body }: { id: string; body: UpdatePortfolioRequest }) => portfoliosApi.update(id, body),
      onSuccess: () => client.invalidateQueries({ queryKey: portfoliosKeys.all }),
    },
    client,
  );
}

export function useCreatePortfolio() {
  const client = usePersonClient();
  return useMutation(
    {
      mutationFn: (body: CreatePortfolioRequest) => portfoliosApi.create(body),
      onSuccess: () => client.invalidateQueries({ queryKey: portfoliosKeys.all }),
    },
    client,
  );
}

/**
 * O titular do IR de uma carteira (`PUT /portfolios/{pid}/tax/taxpayer`): a
 * lista de carteiras e a de titulares (com as carteiras de cada um) mudam, e o
 * IR das carteiras abertas também.
 */
export function useSetPortfolioTaxpayer() {
  const client = usePersonClient();
  const local = useQueryClient();
  return useMutation(
    {
      mutationFn: ({ portfolioId, taxpayerId }: { portfolioId: string; taxpayerId: string | null }) =>
        taxpayersApi.setPortfolioTaxpayer(portfolioId, { taxpayer_id: taxpayerId }),
      onSuccess: () =>
        Promise.all([
          client.invalidateQueries({ queryKey: portfoliosKeys.all }),
          client.invalidateQueries({ queryKey: taxpayersKeys.all }),
          local.invalidateQueries({ queryKey: taxKeys.all }),
        ]),
    },
    client,
  );
}

export function useRenameTaxpayer() {
  const client = usePersonClient();
  return useMutation(
    {
      mutationFn: ({ id, name }: { id: string; name: string }) => taxpayersApi.rename(id, { name }),
      onSuccess: () => client.invalidateQueries({ queryKey: taxpayersKeys.all }),
    },
    client,
  );
}

export function useRemoveTaxpayer() {
  const client = usePersonClient();
  return useMutation(
    {
      mutationFn: (id: string) => taxpayersApi.remove(id),
      onSuccess: () => client.invalidateQueries({ queryKey: taxpayersKeys.all }),
    },
    client,
  );
}

export function useTaxpayers() {
  const client = usePersonClient();
  return useQuery({ queryKey: taxpayersKeys.all, queryFn: taxpayersApi.list, retry: false, staleTime: 5 * 60_000 }, client);
}

export function useCreateTaxpayer() {
  const client = usePersonClient();
  return useMutation(
    {
      mutationFn: (name: string) => taxpayersApi.create({ name }),
      onSuccess: () => client.invalidateQueries({ queryKey: taxpayersKeys.all }),
    },
    client,
  );
}

export function useB3Institutions() {
  const client = usePersonClient();
  return useQuery({ queryKey: b3InstitutionsKeys.all, queryFn: b3InstitutionsApi.list, retry: false }, client);
}

export function useSaveB3Institution() {
  const client = usePersonClient();
  return useMutation(
    {
      mutationFn: (body: B3InstitutionRequest) => b3InstitutionsApi.save(body),
      onSuccess: (data) => client.setQueryData(b3InstitutionsKeys.all, data),
    },
    client,
  );
}

/**
 * Transferir para outra carteira: a origem (esta) relê a carteira e o livro; o
 * destino e "Todas" releem quando abrirem (trocar de carteira relê o que ficou
 * velho, `PortfolioScopeRoot`).
 */
export function useTransfer() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (body: TransferRequest) => transfersApi.create(body),
    onSuccess: () =>
      Promise.all([
        client.invalidateQueries({ queryKey: keys.portfolio }),
        client.invalidateQueries({ queryKey: ledgerKeys.all }),
        client.invalidateQueries({ queryKey: keys.contributions }),
      ]),
  });
}
