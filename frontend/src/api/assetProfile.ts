import { useQuery, useQueryClient } from "@tanstack/react-query";
import { request } from "./client";
import type { MarketProfile, UsProfile } from "./assetProfileTypes";

const enc = encodeURIComponent;

export const assetProfileApi = {
  b3: (symbol: string) => request<MarketProfile>("GET", `/market/assets/${enc(symbol)}/profile`),
  us: (symbol: string) => request<UsProfile>("GET", `/market/us/${enc(symbol)}/profile`),
};

export const assetProfileKeys = {
  all: ["assetProfile"] as const,
  b3: (symbol: string) => ["assetProfile", "b3", symbol] as const,
  us: (symbol: string) => ["assetProfile", "us", symbol] as const,
};

/** Enquanto a primeira leitura não chega, a tela pede de novo a cada 5 s. */
export const PROFILE_POLL_MS = 5_000;
/**
 * Quantas vezes ela pede de novo: 3 minutos, para ver o fim da leitura sozinha.
 * A tarefa leva até 60 s para pegar o pedido (`CHECK_EVERY` em
 * `backend/src/profiles/mod.rs`) e a B3 tem até 90 s para responder (`TIMEOUT`
 * em `backend/src/profiles/b3.rs`); o resto é folga para a fila. Se um dos dois
 * mudar, este muda junto.
 */
export const PROFILE_POLLS = 36;

/** Na B3, quem diz que falta a leitura pedida é o estado da página (a CVM chega pela rodada diária, sem pedido). */
const awaitsB3 = (profile: MarketProfile) => profile.status === "pending";

/**
 * Nos EUA, a página fica `ready` com a primeira das duas fontes: a espera segue
 * enquanto a outra não chega, senão os fatos dela ficariam dez minutos em
 * "Ainda não lido" com o dado já no banco.
 */
const awaitsUs = (profile: UsProfile) => profile.sources.some((source) => source.status === "pending");

/** Quantas consultas já voltaram, com resposta ou com erro. */
const answered = (state: { dataUpdateCount: number; errorUpdateCount: number } | undefined) => (state?.dataUpdateCount ?? 0) + (state?.errorUpdateCount ?? 0);

/**
 * O cadastro e a espera: `gaveUp` quando a leitura pedida (`awaits`) não chegou
 * em `PROFILE_POLLS` consultas. A tela diz o que falta ler e oferece "Tentar de
 * novo", que recomeça a contagem sem apagar o que já veio.
 */
function useProfile<T>(key: readonly unknown[], fetcher: () => Promise<T>, enabled: boolean, awaits: (profile: T) => boolean) {
  const client = useQueryClient();
  const query = useQuery({
    queryKey: key,
    queryFn: fetcher,
    enabled,
    // O cadastro muda por dia: dez minutos sem pedir de novo, fora a espera da primeira leitura.
    staleTime: 10 * 60_000,
    refetchInterval: ({ state }) => (state.data !== undefined && awaits(state.data) && answered(state) <= PROFILE_POLLS ? PROFILE_POLL_MS : false),
    // A última consulta pode voltar igual à anterior: sem isto a tela não redesenha e o fim da espera não aparece.
    notifyOnChangeProps: "all",
    retry: false,
  });
  const gaveUp = query.data !== undefined && awaits(query.data) && answered(client.getQueryState(key)) > PROFILE_POLLS;
  const retry = () => {
    client.getQueryCache().find({ queryKey: key, exact: true })?.setState({ dataUpdateCount: 0, errorUpdateCount: 0 });
    void query.refetch();
  };
  return { query, gaveUp, retry };
}

/** "A empresa" / "O fundo" de um papel da B3 (sai junto com o topo da página: só precisa do símbolo). */
export function useMarketProfile(symbol: string) {
  return useProfile(assetProfileKeys.b3(symbol), () => assetProfileApi.b3(symbol), symbol.length > 0, awaitsB3);
}

/** "A empresa" de um papel dos EUA (SEC primeiro, Yahoo de reserva, tudo pelo servidor). */
export function useUsProfile(symbol: string) {
  return useProfile(assetProfileKeys.us(symbol), () => assetProfileApi.us(symbol), symbol.length > 0, awaitsUs);
}
