import { mergeConfig } from 'vitest/config';
import config from './vitest.config';

export default mergeConfig(config, {
  test: {
    coverage: { customProviderModule: 'oxc-coverage-instrument/vitest-provider/v8' },
  },
});
