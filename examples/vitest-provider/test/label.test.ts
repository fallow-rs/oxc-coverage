import { expect, test } from 'vitest';
import { label, total } from '../src/cart';

test('shows a quantity above one', () => {
  expect(label({ name: 'tea', price: 3, quantity: 2 })).toBe('2 x tea');
});

test('rejects a negative quantity', () => {
  expect(() => total([{ name: 'tea', price: 3, quantity: -1 }])).toThrow(RangeError);
});
