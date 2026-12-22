export function neverCalled(value: number): string {
  if (value > 1) {
    return 'many';
  }
  return value === 1 ? 'one' : 'none';
}
