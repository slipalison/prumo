import type { FundProperty, PropertyKind } from "../../api/fundPropertiesTypes";

/** O que a pessoa lê de cada tipo de imóvel do informe. */
export const KIND_LABEL: Record<PropertyKind, string> = {
  rental: "Para renda",
  rental_construction: "Para renda, em construção",
  sale: "Para venda",
  sale_construction: "Para venda, em construção",
  land: "Terreno",
};

/** A ordem do tipo na lista: o que rende primeiro, o terreno por último. */
export const KIND_ORDER: readonly PropertyKind[] = ["rental", "rental_construction", "sale", "sale_construction", "land"];

/** Os 27 estados, pela sigla. */
export const STATE_NAME: Record<string, string> = {
  AC: "Acre",
  AL: "Alagoas",
  AP: "Amapá",
  AM: "Amazonas",
  BA: "Bahia",
  CE: "Ceará",
  DF: "Distrito Federal",
  ES: "Espírito Santo",
  GO: "Goiás",
  MA: "Maranhão",
  MT: "Mato Grosso",
  MS: "Mato Grosso do Sul",
  MG: "Minas Gerais",
  PA: "Pará",
  PB: "Paraíba",
  PR: "Paraná",
  PE: "Pernambuco",
  PI: "Piauí",
  RJ: "Rio de Janeiro",
  RN: "Rio Grande do Norte",
  RS: "Rio Grande do Sul",
  RO: "Rondônia",
  RR: "Roraima",
  SC: "Santa Catarina",
  SP: "São Paulo",
  SE: "Sergipe",
  TO: "Tocantins",
};

/** "São Paulo" para `SP`; a própria sigla se não for estado conhecido. */
export function stateName(state: string): string {
  return STATE_NAME[state] ?? state;
}

/**
 * Palavras que ficam em minúscula no meio do nome ("Torre de Ouro"). O "a" e o
 * "o" sozinhos não entram: em endereço quase sempre são a letra ("Rua A").
 */
const SMALL_WORDS = new Set(["as", "os", "e", "de", "da", "do", "das", "dos", "em", "na", "no", "nas", "nos", "com", "para", "por"]);

const hasLower = (text: string) => text !== text.toUpperCase();

/** Abreviações de tratamento que, sem vogal, não são sigla ("Dr. Cardoso"). */
const TITLES = new Set(["DR", "DRS", "SR", "SRS", "PR", "PRF"]);

/** Sem vogal ("BPS", "SP", "CNPJ"): sigla, não palavra. */
const isAcronym = (word: string) => !TITLES.has(word) && !/[aeiouáàâãéêíóôõúü]/i.test(word);

/** Algarismo romano até 39 de duas letras ou mais ("II", "XIV"): fica em maiúscula ("CIVIL" não é). */
const isRoman = (word: string) => word.length >= 2 && /^X{0,3}(IX|IV|V?I{0,3})$/.test(word);

function capitalizeWord(word: string, first: boolean): string {
  // Código ("NM_604_5", "CA2974", "G04-1", "5.526"): como o fundo escreveu.
  if (/[\d_]/.test(word)) return word;
  if (STATE_NAME[word] !== undefined || isAcronym(word) || isRoman(word)) return word;
  const lower = word.toLowerCase();
  if (!first && SMALL_WORDS.has(lower)) return lower;
  return lower.charAt(0).toUpperCase() + lower.slice(1);
}

/**
 * O nome (ou o endereço) de um imóvel como o fundo escreveu, só mais fácil de
 * ler: espaços repetidos (e os espaços sem quebra do arquivo) viram um, e o
 * texto inteiro em CAIXA ALTA vira "Caixa Alta" (as palavras de ligação ficam em
 * minúscula; códigos com número ou sublinhado, siglas sem vogal e os estados
 * ficam como estão). Texto que já mistura maiúscula e minúscula não é tocado: o
 * dado não muda, só a leitura.
 */
export function readableText(raw: string): string {
  const text = raw.replace(/\s+/g, " ").trim();
  if (text === "" || hasLower(text)) return text;
  let first = true;
  return text.replace(/[^\s\-/(),;.]+/g, (word) => {
    const out = capitalizeWord(word, first);
    first = false;
    return out;
  });
}

/** O título da linha de um imóvel: o nome, ou o endereço quando o fundo não deu nome. */
export function propertyTitle(property: Pick<FundProperty, "name" | "address">): string {
  return readableText(property.name) || readableText(property.address) || "Imóvel sem nome";
}

/**
 * O endereço sob o nome, quando acrescenta algo: sem repetir o título, e sem o
 * texto do fundo que diz que não informou ("Não possui informação apresentada").
 */
export function propertyAddress(property: Pick<FundProperty, "name" | "address">): string | null {
  const address = readableText(property.address);
  if (address === "" || address === propertyTitle(property)) return null;
  return address;
}

/** m² com separador de milhar: `56.484 m²`; área grande demais vira inteira. */
export function formatArea(value: number): string {
  const digits = value < 100 && !Number.isInteger(value) ? 1 : 0;
  return `${value.toLocaleString("pt-BR", { minimumFractionDigits: digits, maximumFractionDigits: digits })} m²`;
}
