/* istanbul ignore start -- both coverage modes read this comment */
export function legacyName(name: string): string {
  return name ? name.toUpperCase() : 'NONE';
}
/* istanbul ignore stop */

export function greeting(name: string): string {
  if (name === '') {
    /* istanbul ignore start -- the transform drops the last comment of this block */
    return 'Hello';
    /* istanbul ignore stop */
  }
  return `Hello ${name}`;
}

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
  test('greets by name', () => {
    expect(greeting('tea')).toBe('Hello tea');
  });
}
