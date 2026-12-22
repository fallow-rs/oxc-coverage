export interface Item {
  name: string;
  price: number;
  quantity?: number;
}

export enum Discount {
  None = 0,
  Member = 10,
}

/** The price of all items, less the discount. */
export function total(items: Item[], discount: Discount = Discount.None): number {
  let sum = 0;
  for (const { price, quantity = 1 } of items) {
    if (quantity < 0) {
      throw new RangeError('quantity must not be negative');
    }
    sum += price * quantity;
  }
  return discount ? sum - (sum * discount) / 100 : sum;
}

export const label = (item: Item): string =>
  item.quantity === undefined || item.quantity === 1
    ? item.name
    : `${item.quantity} x ${item.name}`;

export class Cart {
  static readonly currency = 'EUR';
  #items: Item[] = [];

  constructor(private readonly discount?: Discount) {}

  add(item: Item): this {
    this.#items.push(item);
    return this;
  }

  get total(): number {
    return total(this.#items, this.discount ?? Discount.None);
  }

  clear(): void {
    this.#items = [];
  }
}

/* istanbul ignore next */
export function debugCart(cart: Cart): void {
  console.log(cart.total);
}
