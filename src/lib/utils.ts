import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

export const cn = (...inputs: ClassValue[]) => twMerge(clsx(inputs));

export function bytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(v >= 100 ? 0 : 1)} ${units[i]}`;
}

/** "42.0% smaller" / "3.1% larger" */
export function savings(before: number, after: number): string {
  if (!before) return "–";
  const pct = 100 * (1 - after / before);
  return `${Math.abs(pct).toFixed(1)}% ${pct >= 0 ? "smaller" : "larger"}`;
}
