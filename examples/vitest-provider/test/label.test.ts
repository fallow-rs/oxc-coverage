import { expect, test } from 'vitest';
import { label, total } from '../src/cart';
import { lowest } from '../src/prices';

test('shows a quantity above one', () => {
  expect(label({ name: 'tea', price: 3, quantity: 2 })).toBe('2 x tea');
});

test('rejects a negative quantity', () => {
  expect(() => total([{ name: 'tea', price: 3, quantity: -1 }])).toThrow(RangeError);
});

test('finds the lowest price', () => {
  expect(lowest(['3.5', '4'])).toBe(3.5);
});
