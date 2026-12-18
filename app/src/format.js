// What a scan found that may be removed.
export const found = (items) => items.filter((i) => i.advice !== 'keep').reduce((n, i) => n + i.size, 0);
// Sizes use 1000-based units, the way macOS shows them.
export function bytes(n) {
  if (!Number.isFinite(n)) return '—';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  while (n >= 1000 && i < units.length - 1) { n /= 1000; i++; }
  return `${n >= 100 || i === 0 ? Math.round(n) : n.toFixed(1)} ${units[i]}`;
}
// Memory uses 1024-based units, matching Activity Monitor.
export const ram = (n) => (Number.isFinite(n) ? `${(n / 1024 ** 3).toFixed(1)} GB` : '—');
export const rate = (mbs) => (mbs >= 1 ? `${mbs.toFixed(1)} MB/s` : `${Math.round(mbs * 1024)} KB/s`);
export const pct = (n) => `${Math.round(n)}%`;
export const fahrenheit = (c) => (c > 0 ? `${Math.round(c * 9 / 5 + 32)} °F` : null);
export const title = (s) => (s ? s.charAt(0).toUpperCase() + s.slice(1) : '—');
