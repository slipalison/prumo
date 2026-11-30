import { useEffect, useId, useMemo, useState } from "react";
import { createPortal } from "react-dom";
import { usePerformance } from "../../../api/performance";
import type { Portfolio } from "../../../api/types";
import { MagneticButton } from "../../../components/MagneticButton";
import { Sheet } from "../../../components/Sheet";
import { useToast } from "../../../components/toastContext";
import { useDebouncedValue } from "../../../lib/useDebouncedValue";
import { useMoney } from "../../../lib/privacy";
import { buildShareCard, DEFAULT_SHARE_OPTIONS, MAX_TITLE_LENGTH, type ShareOptions } from "./shareCard";
import { renderShareCardSvg, svgDataUrl } from "./shareCardSvg";
import { loadCardFonts } from "./shareFonts";
import { canShareFile, cardFileName, downloadFile, printCard, shareFile, svgToPng, toPngFile } from "./shareRaster";
import "./share.css";

type Fonts = { status: "loading" } | { status: "ready"; css: string } | { status: "failed" };

/** O que a prévia mostra: o cartão, ou o aviso de que ele ainda se monta. */
function Preview({ src, alt, size }: Readonly<{ src: string | null; alt: string; size: { width: number; height: number } | null }>) {
  if (!src || !size) {
    return (
      <output className="share__preview share__preview--loading">Montando o cartão…</output>
    );
  }
  return (
    <figure className="share__preview">
      <img className="share__image" src={src} alt={alt} width={size.width} height={size.height} />
    </figure>
  );
}

/**
 * A folha "Compartilhar a carteira": as opções do cartão, a prévia (o mesmo SVG
 * que vira PNG e que sai na impressão) e as três saídas. Sem link público: o
 * cartão é uma imagem ou um PDF que a pessoa manda por onde quiser.
 */
export function ShareSheet({ open, portfolio, onClose }: Readonly<{ open: boolean; portfolio: Portfolio; onClose: () => void }>) {
  const ids = { assets: useId(), values: useId(), title: useId(), valuesHint: useId() };
  const money = useMoney();
  const toast = useToast();
  const performance = usePerformance("12m");
  const [now] = useState(() => new Date());
  const [options, setOptions] = useState<ShareOptions>(DEFAULT_SHARE_OPTIONS);
  const [fonts, setFonts] = useState<Fonts>({ status: "loading" });
  const [png, setPng] = useState<{ src: string; file: File } | null>(null);
  const [pngFailed, setPngFailed] = useState<string | null>(null);

  // O título espera a pessoa parar de digitar: cada letra refaria o cartão e o PNG.
  const title = useDebouncedValue(options.title, 250);
  // Com o olho fechado a opção de R$ não vale, mesmo marcada antes (nunca sai valor).
  const showValues = options.showValues && !money.hidden;

  useEffect(() => {
    let alive = true;
    loadCardFonts().then(
      (css) => alive && setFonts({ status: "ready", css }),
      () => alive && setFonts({ status: "failed" }),
    );
    return () => {
      alive = false;
    };
  }, []);

  const settled = !performance.isPending && fonts.status !== "loading";
  const card = useMemo(
    () =>
      buildShareCard({
        portfolio,
        performance: performance.data ?? null,
        options: { showAssets: options.showAssets, showValues, title },
        money,
        now,
      }),
    [portfolio, performance.data, options.showAssets, showValues, title, money, now],
  );
  // Sem as fontes do Prumo (falharam), o cartão sai com as do sistema.
  const fontCss = fonts.status === "ready" ? fonts.css : "";
  const rendered = useMemo(() => (settled ? renderShareCardSvg(card, fontCss) : null), [settled, card, fontCss]);
  const src = useMemo(() => (rendered ? svgDataUrl(rendered.svg) : null), [rendered]);

  // O PNG é feito já na prévia, não no toque: o "Compartilhar" do celular só
  // abre dentro do gesto da pessoa, e ali não dá para esperar o canvas.
  useEffect(() => {
    if (!rendered || !src) return undefined;
    let alive = true;
    svgToPng(src, rendered.width, rendered.height).then(
      (blob) => alive && setPng({ src, file: toPngFile(blob, cardFileName(now)) }),
      () => alive && setPngFailed(src),
    );
    return () => {
      alive = false;
    };
  }, [rendered, src, now]);

  const file = png?.src === src ? png.file : null;
  const canShare = file !== null && canShareFile(file);
  const failed = src !== null && pngFailed === src;

  const download = () => {
    if (!file) return;
    downloadFile(file);
    toast({ tone: "success", message: "Imagem baixada." });
  };
  const share = () => {
    if (!file) return;
    shareFile(file).catch(() =>
      toast({ tone: "error", message: "Não deu para abrir o compartilhamento. Baixe a imagem e envie por onde preferir." }),
    );
  };

  const downloadButton = (
    <MagneticButton variant={canShare ? "ghost" : "primary"} magnetic={false} loading={!file && !failed} disabled={!file} onClick={download}>
      Baixar imagem
    </MagneticButton>
  );

  return (
    <>
      <Sheet
        open={open}
        onClose={onClose}
        size="wide"
        title="Compartilhar a carteira"
        description="Um cartão para mandar a alguém, em imagem ou PDF. Sem link público."
        footer={
          <div className="share__actions">
            <MagneticButton variant="ghost" magnetic={false} disabled={!src} onClick={printCard}>
              Imprimir ou salvar PDF
            </MagneticButton>
            {canShare && downloadButton}
            {canShare ? (
              <MagneticButton magnetic={false} onClick={share}>
                Compartilhar imagem
              </MagneticButton>
            ) : (
              downloadButton
            )}
          </div>
        }
      >
        <div className="share">
          <fieldset className="share__options">
            <legend className="field__label">O que entra no cartão</legend>
            <div className="switch-row">
              <label htmlFor={ids.assets} className="switch-row__label">
                Mostrar os ativos de cada classe{" "}
                <span className="field__hint">Nome e parte de cada um na carteira, só em %.</span>
              </label>
              <input
                id={ids.assets}
                type="checkbox"
                role="switch"
                className="switch"
                data-autofocus=""
                checked={options.showAssets}
                onChange={(event) => setOptions((o) => ({ ...o, showAssets: event.target.checked }))}
              />
            </div>
            <div className="switch-row">
              <label htmlFor={ids.values} className="switch-row__label">
                Mostrar valores em R${" "}
                <span id={ids.valuesHint} className="field__hint">
                  {money.hidden
                    ? "Os valores estão ocultos: abra o olho na barra para poder incluir R$."
                    : "Patrimônio e valor de cada classe. Desligado, o cartão só tem percentuais."}
                </span>
              </label>
              <input
                id={ids.values}
                type="checkbox"
                role="switch"
                className="switch"
                aria-describedby={ids.valuesHint}
                disabled={money.hidden}
                checked={showValues}
                onChange={(event) => setOptions((o) => ({ ...o, showValues: event.target.checked }))}
              />
            </div>
            <div className="field">
              <label htmlFor={ids.title} className="field__label">
                Título do cartão (opcional)
              </label>
              <input
                id={ids.title}
                className="text-input"
                type="text"
                maxLength={MAX_TITLE_LENGTH}
                placeholder="Ex.: Carteira de longo prazo"
                value={options.title}
                onChange={(event) => setOptions((o) => ({ ...o, title: event.target.value }))}
              />
              <span className="field__hint">O cartão não leva seu nome nem e-mail; só o que você escrever aqui.</span>
            </div>
            {settled && card.returns === null && (
              <output className="field__hint share__note">
                Sem a rentabilidade de 12 meses (a série está vazia ou sendo refeita): o cartão sai só com a composição.
              </output>
            )}
            {fonts.status === "failed" && (
              <output className="field__hint share__note">
                As fontes do Prumo não carregaram: a imagem sai com a fonte do seu sistema.
              </output>
            )}
            {failed && (
              <p className="field__hint" role="alert">
                Não deu para gerar a imagem neste navegador. O PDF pela impressão continua disponível.
              </p>
            )}
          </fieldset>
          <Preview src={src} alt={card.description} size={rendered} />
        </div>
      </Sheet>
      {open && src && createPortal(<div className="share-print" aria-hidden="true"><img src={src} alt="" /></div>, document.body)}
    </>
  );
}
