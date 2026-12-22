import type { CoverageProviderModule } from 'vitest/node';

/**
 * A Vitest `customProviderModule`. Set `coverage.provider` to `'custom'` and
 * `coverage.customProviderModule` to the name of this module.
 */
declare const provider: CoverageProviderModule;
export default provider;
