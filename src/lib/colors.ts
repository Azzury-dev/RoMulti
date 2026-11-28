import type { AccountColor } from "./types";

/** Display labels for the palette (keys = ACCOUNT_COLORS). */
export const COLOR_LABELS: Record<AccountColor, string> = {
  red: "Red",
  orange: "Orange",
  yellow: "Yellow",
  green: "Green",
  teal: "Teal",
  blue: "Blue",
  purple: "Purple",
  pink: "Pink",
  gray: "Gray",
};

/** Swatch CSS class for a color (or "none" when missing/unknown). */
export function swatchClass(color: string | null): string {
  return color && color in COLOR_LABELS ? color : "none";
}
