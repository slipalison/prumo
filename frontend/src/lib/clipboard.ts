/** Leva o texto para a área de transferência; `false` quando o navegador recusa (sem permissão, sem HTTPS). */
export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}
