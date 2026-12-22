const PEERS = ['@vitest/istanbul-lib-coverage', '@vitest/istanbul-lib-report'];

/** Import a provider, and name the packages to install when one is missing. */
export async function loadProvider(load) {
  try {
    return await load();
  } catch (error) {
    const missing = PEERS.some((name) => error?.message?.includes(name));
    if (error?.code !== 'ERR_MODULE_NOT_FOUND' || !missing) throw error;
    throw new Error(
      `The coverage provider of oxc-coverage-instrument needs ${PEERS.join(' and ')}. ` +
        `Install them: npm install -D ${PEERS.join(' ')}`,
      { cause: error },
    );
  }
}
