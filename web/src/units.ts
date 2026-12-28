// Numbers with their units, as the panels and the board's marks write them.

/** Three significant digits, without an exponent or trailing zeros. */
export function threeDigits(v: number): string {
  if (!Number.isFinite(v) || v === 0) return "0";
  const places = Math.min(9, Math.max(0, 2 - Math.floor(Math.log10(Math.abs(v)))));
  const s = v.toFixed(places);
  return s.includes(".") ? s.replace(/0+$/, "").replace(/\.$/, "") : s;
}
/** "1.2 V", or in thousandths under one: "35 mV". */
export function inUnit(v: number, unit: string): string {
  return v !== 0 && Math.abs(v) < 1 ? `${threeDigits(v * 1000)} m${unit}` : `${threeDigits(v)} ${unit}`;
}
