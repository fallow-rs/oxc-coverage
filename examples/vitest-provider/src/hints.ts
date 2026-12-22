/* istanbul ignore start -- both coverage modes read this comment */
export function legacyName(name: string): string {
  return name ? name.toUpperCase() : 'NONE';
}
/* istanbul ignore stop */

export function initials(name: string): string {
  let result: string | undefined;
  for (const word of name.split(' ')) {
    /* istanbul ignore if */
    if (word === '') {
      continue;
    }
    result = (result ?? '') + word[0];
  }
  result ??= '?';
  return result;
}

if (import.meta.vitest) {
  const { expect, test } = import.meta.vitest;
  test('takes the first letters', () => {
    expect(initials('green tea')).toBe('gt');
  });
}
