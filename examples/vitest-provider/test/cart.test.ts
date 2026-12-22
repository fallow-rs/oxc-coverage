import { expect, test } from 'vitest';
import { Cart, Discount, format, total } from '../src';

test('adds prices', () => {
  expect(total([{ name: 'tea', price: 3, quantity: 2 }])).toBe(6);
});

test('uses the discount', () => {
  expect(new Cart(Discount.Member).add({ name: 'tea', price: 10 }).total).toBe(9);
});

test('formats a price', () => {
  expect(format(2, 'EUR')).toBe('€2.00');
});
