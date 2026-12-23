// The two local functions have the same name, and two test files load this module.
export function lowest(prices: string[]): number {
  function parse(price: string) {
    return Number(price);
  }
  return Math.min(...prices.map(parse));
}

export function highest(prices: string[]): number {
  function parse(price: string) {
    return Number(price);
  }
  return Math.max(...prices.map(parse));
}
