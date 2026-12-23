import type { ReactNode } from "react";
import type { Reading } from "../../api/movementTypes";
import { Panel } from "../../components/Layout";
import { ReadingLabel } from "./ReadingLabel";
import "./movements.css";

/** Quando cada leitura sai, na ordem de quantos negócios há atrás dela. */
const RULES: ReadonlyArray<{ reading: Reading; when: string }> = [
  { reading: "fragile", when: "menos de 20 negócios, ou o preço médio do dia não foi junto com o fechamento" },
  { reading: "few_trades", when: "de 20 a 99 negócios" },
  { reading: "backed", when: "100 negócios ou mais, com o preço médio do dia junto" },
  { reading: "euphoria", when: "Com lastro, o papel subiu e o volume foi de 3 vezes o normal ou mais" },
  { reading: "panic", when: "Com lastro, o papel caiu e o volume foi de 3 vezes o normal ou mais" },
];

const LIMITS: ReadonlyArray<{ lead: string; text: string }> = [
  { lead: "Se o preço volta.", text: "Testada nos pregões de 2024 a 2026, nenhuma das leituras antecipou o que veio depois." },
  { lead: "Se o preço está certo.", text: "Nenhuma conta daqui mede quanto vale a empresa ou o fundo." },
  { lead: "O motivo.", text: "Notícias e comunicados aparecem ao lado pela data." },
  { lead: "Quem negociou.", text: "Um negócio pode ser de uma pessoa ou de um fundo grande: 100 negócios não são 100 pessoas." },
];

function Note({ title, children }: Readonly<{ title: string; children: ReactNode }>) {
  return (
    <section className="movement-method__note">
      <h3>{title}</h3>
      {children}
    </section>
  );
}

/** Como a leitura é feita, o que ela não diz e onde falha: texto fixo, sempre aberto, no fim da página. */
export function MovementMethod({ id }: Readonly<{ id: string }>) {
  return (
    <Panel id={id} tabIndex={-1} title="Como a leitura é feita" className="movement-method">
      <div className="movement-method__columns">
        <div className="movement-method__column">
          <Note title="1. O que é comum para cada papel">
            <p>
              O Prumo olha os 60 pregões anteriores: quanto ele costuma se mexer num dia, sem contar o que o mercado andou, quantos negócios tem e quanto dinheiro
              negocia.
            </p>
          </Note>
          <Note title="2. Quanto ele se mexeu">
            <p>
              Tira-se do fechamento o que o mercado andou. Menos de 2 vezes o que ele costuma é Dia comum. Se ele se mexeu bastante e o mercado explica a metade ou mais,
              é Com o mercado.
            </p>
          </Note>
          <Note title="3. De quantos negócios saiu">
            <p>Do que sobrou fora do comum:</p>
            <dl className="movement-method__rules">
              {RULES.map(({ reading, when }) => (
                <div key={reading} className="movement-method__rule">
                  <dt>
                    <ReadingLabel reading={reading} term />
                  </dt>
                  <dd>{when}</dd>
                </div>
              ))}
            </dl>
          </Note>
        </div>
        <div className="movement-method__column">
          <Note title="O que a leitura não diz">
            <ul className="movement-method__limits">
              {LIMITS.map(({ lead, text }) => (
                <li key={lead}>
                  <b>{lead}</b> {text}
                </li>
              ))}
            </ul>
          </Note>
          <Note title="Por que a parte dos títulos emitidos não decide">
            <p>
              Num dia comum, metade das ações negocia menos de 0,24% do que existe; numa queda forte, 0,81%. O preço de qualquer empresa sai de uma parte pequena das
              ações, até nas maiores. Por isso o número aparece ao lado do normal do papel e não entra na leitura.
            </p>
          </Note>
          <Note title="Onde ela falha">
            <p>
              Oferta de ações e negócio grande combinado aumentam o volume sem ser euforia. Um leilão forte no fim do pregão afasta o fechamento da média e parece preço
              frágil. A unit, a ON e a PN da mesma empresa são lidas cada uma sozinha.
            </p>
          </Note>
          <Note title="O que fica de fora">
            <p>ETF, BDR, Fiagro, cripto e papéis dos EUA: a regra foi testada só em ações, units e FIIs.</p>
          </Note>
          <Note title="De onde vêm os dados">
            <p>
              Preços e negócios, do arquivo que a B3 publica à noite. Comunicados das companhias, do arquivo semanal da CVM; dos FIIs, do Fundos.NET. Manchetes, da busca
              do Google Notícias.
            </p>
          </Note>
        </div>
      </div>
    </Panel>
  );
}
