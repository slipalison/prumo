import { useState } from "react";

/**
 * Um valor que começa no que veio pré-preenchido (o patrimônio, o aporte médio)
 * e que a pessoa pode trocar: enquanto ela não mexe, segue o pré-preenchimento
 * (que pode chegar depois, quando a carteira carrega); depois que mexe, é dela.
 */
export function useEditable<T>(prefill: T): [T, (value: T) => void, boolean] {
  const [edited, setEdited] = useState<{ value: T } | null>(null);
  return [edited ? edited.value : prefill, (value) => setEdited({ value }), edited !== null];
}
