// Display formatting only; every value comes from Rust. Follows core/src/fmt.rs.
import type { Unit } from './types';

const DAY = 86_400_000;

function trim(value: number, decimals: number): string {
  const s = value.toLocaleString('en-US', { maximumFractionDigits: decimals });
  return s === '-0' ? '0' : s;
}

/** Thousands separators, at most two decimals, millions and billions shortened. */
export function number(value: number): string {
  const a = Math.abs(value);
  if (a >= 1e9) return `${trim(value / 1e9, 2)}B`;
  if (a >= 1e6) return `${trim(value / 1e6, 2)}M`;
  return trim(value, a >= 1000 ? 0 : a >= 100 ? 1 : 2);
}

/** Short enough for an axis. */
export function compact(value: number): string {
  const a = Math.abs(value);
  if (a >= 1e9) return `${trim(value / 1e9, 1)}B`;
  if (a >= 1e6) return `${trim(value / 1e6, 1)}M`;
  if (a >= 1e4) return `${trim(value / 1e3, 1)}K`;
  return trim(value, 2);
}

export function withUnit(text: string, unit: Unit): string {
  if (unit.percent) return `${text}%`;
  if (!unit.currency) return text;
  if ('$€£¥'.includes(unit.currency)) return text.startsWith('-') ? `-${unit.currency}${text.slice(1)}` : `${unit.currency}${text}`;
  return `${unit.currency} ${text}`;
}

export function value(v: number | null | undefined, unit: Unit): string {
  return v === null || v === undefined ? '–' : withUnit(number(v), unit);
}

export function share(part: number): string {
  return `${trim(part * 100, part >= 0.1 ? 0 : 1)}%`;
}

/** yyyy-mm-dd, the form date inputs use. */
export function isoDay(day: number): string {
  return new Date(day * DAY).toISOString().slice(0, 10);
}

export function dayNumber(iso: string): number | null {
  const t = Date.parse(`${iso}T00:00:00Z`);
  return Number.isNaN(t) ? null : Math.round(t / DAY);
}
