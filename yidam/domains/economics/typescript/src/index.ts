export function gdpExpenditure(c: number, i: number, g: number, nx: number): number {
  return c + i + g + nx
}

export function priceElasticity(pctQtyChange: number, pctPriceChange: number): number {
  return pctPriceChange === 0 ? 0 : pctQtyChange / pctPriceChange
}

export function opportunityCost(foregone: number, chosen: number): number {
  return foregone - chosen
}

// The ratio first, as the Rust reference takes it: the order is part of the parity contract.
export function deflate(nominal: number, periodIndex: number, baseIndex: number): number {
  return periodIndex <= 0 || baseIndex <= 0 ? 0 : nominal * (baseIndex / periodIndex)
}
