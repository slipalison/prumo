import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { CopyButton } from "./CopyButton";

describe("CopyButton: o Copiar que confirma no próprio botão", () => {
  it("copiou: o botão mostra o visto, sem mudar o nome nem o rótulo", async () => {
    const onCopy = vi.fn().mockResolvedValue(true);
    render(
      <CopyButton onCopy={onCopy} label="Copiar CNPJ, ITSA4">
        Copiar
      </CopyButton>,
    );
    const button = screen.getByRole("button", { name: "Copiar CNPJ, ITSA4" });
    expect(button).not.toHaveAttribute("data-copied");
    await userEvent.click(button);
    expect(onCopy).toHaveBeenCalledOnce();
    expect(button).toHaveAttribute("data-copied");
    expect(button.querySelector(".copy-btn__done")).toHaveAttribute("aria-hidden", "true");
    expect(screen.getByText("Copiar")).toBeInTheDocument();
  });

  it("com o aviso, o leitor de tela ouve a cópia numa região viva ao lado do botão", async () => {
    render(
      <CopyButton onCopy={() => Promise.resolve(true)} label="Copiar endereço do servidor" announce="Endereço copiado.">
        Copiar endereço
      </CopyButton>,
    );
    const button = screen.getByRole("button", { name: "Copiar endereço do servidor" });
    const live = button.nextElementSibling;
    expect(live).toHaveAttribute("aria-live", "polite");
    expect(live).toHaveTextContent("");
    await userEvent.click(button);
    expect(live).toHaveTextContent("Endereço copiado.");
  });

  it("não copiou (a área de transferência recusou): nada de visto", async () => {
    render(
      <CopyButton onCopy={() => Promise.resolve(false)} label="Copiar">
        Copiar
      </CopyButton>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Copiar" }));
    expect(screen.getByRole("button", { name: "Copiar" })).not.toHaveAttribute("data-copied");
  });

  it("com announce, o leitor de tela ouve a confirmação numa região educada (sem aviso flutuante)", async () => {
    render(
      <CopyButton onCopy={() => Promise.resolve(true)} label="Copiar o CNPJ de FORT3" announce="CNPJ copiado.">
        Copiar CNPJ
      </CopyButton>,
    );
    const region = document.querySelector('[aria-live="polite"]');
    expect(region).toHaveTextContent("");
    await userEvent.click(screen.getByRole("button", { name: "Copiar o CNPJ de FORT3" }));
    expect(region).toHaveTextContent("CNPJ copiado.");
  });
});
