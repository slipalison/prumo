import { useEffect, useState } from "react";

export function useDebouncedValue<T>(value: T, delayMs: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const timer = window.setTimeout(() => setDebounced(value), delayMs);
    return () => window.clearTimeout(timer);
  }, [value, delayMs]);
  return debounced;
}

/**
 * O valor com a espera só enquanto a pessoa digita (`typing`): clicar,
 * escolher e marcar valem na hora e levam junto o que ainda esperava. Um
 * clique responde no clique; a espera é para não pedir a cada tecla. O
 * Rastreador filtra assim: os campos de número esperam, a lista de setores,
 * as caixas de marcar e a troca Ações ↔ FIIs não.
 */
export function useTypingValue<T>(value: T, typing: boolean, delayMs: number): T {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    if (!typing) return;
    const timer = window.setTimeout(() => setSettled(value), delayMs);
    return () => window.clearTimeout(timer);
  }, [value, typing, delayMs]);
  // Fora da digitação, o valor de agora; guardado para a próxima digitação começar dele.
  if (!typing && settled !== value) setSettled(value);
  return typing ? settled : value;
}
