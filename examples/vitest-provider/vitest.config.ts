import vue from '@vitejs/plugin-vue';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [vue()],
  test: {
    projects: [
      {
        extends: true,
        test: {
          name: 'node',
          include: ['test/!(*.web).test.ts'],
          includeSource: ['src/hints.ts'],
        },
      },
      {
        extends: true,
        test: { name: 'web', include: ['test/*.web.test.ts'], environment: 'happy-dom' },
      },
    ],
    coverage: {
      provider: 'custom',
      customProviderModule: 'oxc-coverage-instrument/vitest-provider',
      include: ['src/**/*.{ts,js,vue,json}'],
      reporter: ['text', 'json', 'html', 'lcovonly'],
    },
  },
});
