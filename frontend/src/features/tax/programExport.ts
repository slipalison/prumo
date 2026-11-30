/*
 * O que sai das fichas para fora da tela: o arquivo CSV baixado e a impressão
 * (ou PDF) só das fichas. Efeito no navegador, sem regra: a regra do que vai
 * em cada campo está em `programFields.ts`.
 */

/** A classe que deixa só as fichas na impressão (tax.css, `@media print`). */
export const PRINT_CLASS = "tax-printing";

/** Baixa um texto como arquivo (o CSV das fichas). */
export function downloadText(name: string, text: string, type = "text/csv;charset=utf-8"): void {
  const url = URL.createObjectURL(new Blob([text], { type }));
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  document.body.append(link);
  link.click();
  link.remove();
  URL.revokeObjectURL(url);
}

/** Imprime (ou salva em PDF) só as fichas: a classe sai quando a impressão termina. */
export function printSheets(): void {
  const root = document.documentElement;
  const done = () => {
    root.classList.remove(PRINT_CLASS);
    window.removeEventListener("afterprint", done);
  };
  root.classList.add(PRINT_CLASS);
  window.addEventListener("afterprint", done);
  window.print();
}
