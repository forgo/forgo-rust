import type { Place } from "./view";
import { View } from "./view";

/** A text being edited, kept highlighted as it changes. */
export class Document extends View {
  constructor(code: string, language: string);
  edit(from: Place, to: Place, text: string): void;
}
