import type { Place } from "./view";
import { View } from "./view";

/** What a keystroke did: its edit (places as the text was), and the selection after it. */
export interface Keystroke {
  from: Place;
  to: Place;
  text: string;
  removed: string;
  anchor: Place;
  head: Place;
  /** Where a closing character the editor put in is. */
  closed: Place | null;
}

/** A text being edited, kept highlighted as it changes. */
export class Document extends View {
  constructor(code: string, language: string);
  edit(from: Place, to: Place, text: string): void;
  typing(anchor: Place, head: Place, text: string, closed?: Place[]): Keystroke;
  enter(anchor: Place, head: Place, indent?: string): Keystroke;
  backspace(anchor: Place, head: Place, closed?: Place[], indent?: number): Keystroke;
  toggleLineComment(anchor: Place, head: Place): Keystroke | null;
}
