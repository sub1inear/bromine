const ADDRESS = /\b0x[0-9a-f]{7,8}\b/gi;
const HEX = 16;
const DIGITS = 8;
const IMAGE_START = 0x03800000;
const IMAGE_END = 0x08000000;

export interface FoundAddress {
  readonly index: number;
  readonly length: number;
  readonly address: number;
}

export function parseAddress(text: string): number {
  return Number.parseInt(text, HEX);
}

export function formatAddress(address: number): string {
  return `0x${address.toString(HEX).padStart(DIGITS, "0")}`;
}

export function inImage(address: number): boolean {
  return address >= IMAGE_START && address < IMAGE_END;
}

export function findAddresses(line: string): FoundAddress[] {
  return [...line.matchAll(ADDRESS)]
    .map((match) => ({
      index: match.index,
      length: match[0].length,
      address: parseAddress(match[0]),
    }))
    .filter(({ address }) => inImage(address));
}
