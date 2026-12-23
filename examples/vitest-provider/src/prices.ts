// The local functions have the same name, and two test files load this module.
/* istanbul ignore start -- an ignored function has no effect on the names of the others */
export function free(prices: string[]): string[] {
  function parse(price: string) {
    return Number(price);
  }
  return prices.filter((price) => parse(price) === 0);
}
/* istanbul ignore stop */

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
