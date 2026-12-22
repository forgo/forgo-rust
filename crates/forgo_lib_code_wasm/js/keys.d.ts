// Types for keys.js.

export type System = "mac" | "win" | "linux";

/** The system the page is on. */
export function system(): System;

/** A command a key is bound to. */
export interface Bound {
  id: string;
  args?: object;
}

/**
 * VS Code's keys on a system (the page's by default), as a function of
 * `keydown` events: the command bound, "chord" for the first of two keys
 * (Cmd+K, then another), or null.
 */
export function keymap(on?: System): (event: KeyboardEvent) => Bound | "chord" | null;
