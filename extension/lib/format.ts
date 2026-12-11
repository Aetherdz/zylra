export function humanBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let index = 0;
  while (value >= 1000 && index < units.length - 1) {
    value /= 1000;
    index += 1;
  }
  return `${value >= 10 || index === 0 ? Math.round(value) : value.toFixed(1)} ${units[index]}`;
}

export function humanDuration(raw: string): string {
  return raw.trim();
}

export function shortError(message: string, limit = 220): string {
  const first = message.split('\n').find((line) => line.trim().length > 0) ?? message;
  return first.length > limit ? `${first.slice(0, limit)}…` : first;
}
