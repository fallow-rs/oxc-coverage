const symbols = { EUR: '€', USD: '$' };

export function format(value, currency) {
  switch (currency) {
    case 'EUR':
    case 'USD':
      return `${symbols[currency]}${value.toFixed(2)}`;
    default:
      return `${value.toFixed(2)} ${currency || 'EUR'}`;
  }
}

export default async function* lines(items) {
  for (const item of items) {
    yield item?.name ?? 'unknown';
  }
}
