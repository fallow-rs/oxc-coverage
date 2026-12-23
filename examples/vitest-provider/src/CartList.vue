<script setup lang="ts">
import { computed, ref } from 'vue';
import { label, type Item } from './cart';

const props = defineProps<{ items: Item[] }>();
const open = ref(true);
const count = computed(() => props.items.length);

function toggle(): void {
  open.value = !open.value;
}

function reset(): void {
  open.value = false;
}
</script>

<template>
  <section>
    <button type="button" @click="toggle">{{ count }}</button>
    <ul v-if="open">
      <li v-for="item in items" :key="item.name">{{ label(item) }}</li>
    </ul>
    <button v-else type="button" @click="reset">closed</button>
  </section>
</template>

<style scoped>
ul {
  margin: 0;
}
</style>
