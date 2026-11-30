import { useState } from "react";
import { PortfolioScopeRoot } from "./PortfolioScopeRoot";
import { Providers } from "./Providers";
import { createQueryClient } from "./queryClient";
import { Shell } from "./Shell";

/**
 * O `QueryClient` daqui é o da pessoa (a lista de carteiras); cada carteira
 * ganha o seu dentro do `PortfolioScopeRoot`.
 */
export function App() {
  const [client] = useState(createQueryClient);
  return (
    <Providers client={client}>
      <PortfolioScopeRoot>
        <Shell />
      </PortfolioScopeRoot>
    </Providers>
  );
}
