import { expect, test } from 'vitest';
import { createApp, nextTick } from 'vue';
import CartList from '../src/CartList.vue';

test('hides the items', async () => {
  const root = document.createElement('div');
  createApp(CartList, { items: [{ name: 'tea', price: 3 }] }).mount(root);
  expect(root.querySelectorAll('li')).toHaveLength(1);
  root.querySelector('button')?.click();
  await nextTick();
  expect(root.querySelectorAll('li')).toHaveLength(0);
});
