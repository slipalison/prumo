import { useState } from "react";
import type { Portfolio } from "../../../api/types";
import { Svg } from "../../../components/icons";
import { MagneticButton } from "../../../components/MagneticButton";
import { ShareSheet } from "./ShareSheet";

/** O ícone de compartilhar: uma caixa aberta com a seta para cima. */
function IconShare() {
  return (
    <Svg width={18} height={18}>
      <path d="M12 15V3" />
      <path d="M8 7l4-4 4 4" />
      <path d="M5 12v7a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-7" />
    </Svg>
  );
}

/**
 * O botão "Compartilhar" do cabeçalho da Carteira e a folha que ele abre. A
 * folha só existe depois do primeiro toque (nada é pedido ao servidor antes) e
 * nasce de novo a cada abertura, com as opções no padrão: só percentuais.
 */
export function ShareCardAction({ portfolio }: Readonly<{ portfolio: Portfolio }>) {
  const [session, setSession] = useState({ id: 0, open: false });

  return (
    <>
      <MagneticButton variant="ghost" onClick={() => setSession((s) => ({ id: s.id + 1, open: true }))}>
        <IconShare /> Compartilhar
      </MagneticButton>
      {session.id > 0 && (
        <ShareSheet
          key={session.id}
          open={session.open}
          portfolio={portfolio}
          onClose={() => setSession((s) => ({ ...s, open: false }))}
        />
      )}
    </>
  );
}
