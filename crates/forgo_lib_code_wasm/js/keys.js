// VS Code's default keys for the commands an Engine and an Editor run, on
// macOS, Windows and Linux (from the commands' `kbOpts` in VS Code 1.150).

/**
 * Each command, its keys, and those that differ by system. `Mod` is Cmd on
 * macOS and Ctrl elsewhere; `Ctrl` is macOS's Control key. ", " is between
 * alternatives, and a space between two keys pressed one after the other.
 */
const COMMANDS = [
  ...moves("cursorLeft", "Left", { mac: "Left, Ctrl+B" }, "Left"),
  ...moves("cursorRight", "Right", { mac: "Right, Ctrl+F" }, "Right"),
  ["cursorUp", "Up", { mac: "Up, Ctrl+P" }],
  ["cursorUpSelect", "Shift+Up", { win: "Shift+Up, Ctrl+Shift+Up" }],
  ["cursorDown", "Down", { mac: "Down, Ctrl+N" }],
  ["cursorDownSelect", "Shift+Down", { win: "Shift+Down, Ctrl+Shift+Down" }],
  ...moves("cursorPageUp", "PageUp"),
  ...moves("cursorPageDown", "PageDown"),
  ...moves("cursorHome", "Home", { mac: "Home, Mod+Left" }),
  ...moves("cursorEnd", "End", { mac: "End, Mod+Right" }),
  ...moves("cursorTop", "Mod+Home", { mac: "Mod+Up" }),
  ...moves("cursorBottom", "Mod+End", { mac: "Mod+Down" }),
  ...moves("cursorWordLeft", "Mod+Left", { mac: "Alt+Left" }),
  ...moves("cursorWordEndRight", "Mod+Right", { mac: "Alt+Right" }),
  // VS Code's cursorLineStart and cursorLineEnd.
  ["cursorMove", "", { mac: "Ctrl+A" }, { to: "wrappedLineStart" }],
  ["cursorMove", "", { mac: "Ctrl+Shift+A" }, { to: "wrappedLineStart", select: true }],
  ["cursorMove", "", { mac: "Ctrl+E" }, { to: "wrappedLineEnd" }],
  ["cursorMove", "", { mac: "Ctrl+Shift+E" }, { to: "wrappedLineEnd", select: true }],
  ["cursorColumnSelectLeft", "Mod+Shift+Alt+Left", { linux: "" }],
  ["cursorColumnSelectRight", "Mod+Shift+Alt+Right", { linux: "" }],
  ["cursorColumnSelectUp", "Mod+Shift+Alt+Up", { linux: "" }],
  ["cursorColumnSelectDown", "Mod+Shift+Alt+Down", { linux: "" }],
  ["cursorColumnSelectPageUp", "Mod+Shift+Alt+PageUp", { linux: "" }],
  ["cursorColumnSelectPageDown", "Mod+Shift+Alt+PageDown", { linux: "" }],
  ["editor.action.selectAll", "Mod+A"],
  ["cancelSelection", "Escape, Shift+Escape"],

  ["editor.action.addSelectionToNextFindMatch", "Mod+D"],
  ["editor.action.moveSelectionToNextFindMatch", "Mod+K Mod+D"],
  ["editor.action.selectHighlights", "Mod+Shift+L, Mod+F2"],
  ["editor.action.insertCursorAbove", "Mod+Alt+Up", { linux: "Shift+Alt+Up, Ctrl+Shift+Up" }],
  ["editor.action.insertCursorBelow", "Mod+Alt+Down", { linux: "Shift+Alt+Down, Ctrl+Shift+Down" }],
  ["editor.action.insertCursorAtEndOfEachLineSelected", "Shift+Alt+I"],

  ["type", "Enter, Shift+Enter", {}, { text: "\n" }],
  ["tab", "Tab"],
  ["outdent", "Shift+Tab"],
  ["deleteLeft", "Backspace, Shift+Backspace", { mac: "Backspace, Shift+Backspace, Ctrl+H, Ctrl+Backspace" }],
  ["deleteRight", "Delete", { mac: "Delete, Ctrl+D, Ctrl+Delete" }],
  ["deleteWordLeft", "Mod+Backspace", { mac: "Alt+Backspace" }],
  ["deleteWordRight", "Mod+Delete", { mac: "Alt+Delete" }],
  ["deleteAllLeft", "", { mac: "Mod+Backspace" }],
  ["deleteAllRight", "", { mac: "Ctrl+K, Mod+Delete" }],
  ["undo", "Mod+Z"],
  ["redo", "Mod+Y, Mod+Shift+Z", { mac: "Mod+Shift+Z" }],

  ["editor.action.indentLines", "Mod+]"],
  ["editor.action.outdentLines", "Mod+["],
  ["editor.action.moveLinesUpAction", "Alt+Up"],
  ["editor.action.moveLinesDownAction", "Alt+Down"],
  ["editor.action.copyLinesUpAction", "Shift+Alt+Up", { linux: "Ctrl+Shift+Alt+Up" }],
  ["editor.action.copyLinesDownAction", "Shift+Alt+Down", { linux: "Ctrl+Shift+Alt+Down" }],
  ["editor.action.deleteLines", "Mod+Shift+K"],
  ["editor.action.insertLineAfter", "Mod+Enter"],
  ["editor.action.insertLineBefore", "Mod+Shift+Enter"],
  ["editor.action.joinLines", "", { mac: "Ctrl+J" }],
  ["editor.action.trimTrailingWhitespace", "Mod+K Mod+X"],
  ["editor.action.commentLine", "Mod+/"],
  ["editor.action.addCommentLine", "Mod+K Mod+C"],
  ["editor.action.removeCommentLine", "Mod+K Mod+U"],
  ["editor.action.blockComment", "Shift+Alt+A", { linux: "Ctrl+Shift+A" }],

  // The editor's own.
  ["editor.fold", "Mod+Shift+[", { mac: "Mod+Alt+[" }],
  ["editor.unfold", "Mod+Shift+]", { mac: "Mod+Alt+]" }],
  ["editor.toggleFold", "Mod+K Mod+L"],
  ["editor.foldAll", "Mod+K Mod+0"],
  ["editor.unfoldAll", "Mod+K Mod+J"],
  ["scrollLineUp", "Ctrl+Up", { mac: "Ctrl+PageUp" }],
  ["scrollLineDown", "Ctrl+Down", { mac: "Ctrl+PageDown" }],
  ["scrollPageUp", "Alt+PageUp", { mac: "Mod+PageUp" }],
  ["scrollPageDown", "Alt+PageDown", { mac: "Mod+PageDown" }],
  ["editor.action.toggleTabFocusMode", "Ctrl+M", { mac: "Ctrl+Shift+M" }],
];

/** A move, and the same with Shift, selecting; `only`: the keys Shift goes with, when not all. */
function moves(id, keys, by = {}, only) {
  const shifted = (k) => k.split(", ").map((one) => one.replace(/([^+]+)$/, "Shift+$1")).join(", ");
  const select = only ? {} : Object.fromEntries(Object.entries(by).map(([s, k]) => [s, shifted(k)]));
  return [
    [id, keys, by],
    [`${id}Select`, shifted(only ?? keys), select],
  ];
}

/** The system the page is on: "mac", "win" or "linux". */
export function system() {
  const name = globalThis.navigator?.platform ?? "";
  if (/Mac|iPhone|iPad/.test(name)) return "mac";
  return /Win/.test(name) ? "win" : "linux";
}

/** A key's name with its modifiers, always in one order. */
function stroke({ ctrl, shift, alt, meta }, key) {
  return `${ctrl ? "Ctrl+" : ""}${shift ? "Shift+" : ""}${alt ? "Alt+" : ""}${meta ? "Meta+" : ""}${key}`;
}

function parsed(text, on) {
  const parts = text.split("+");
  const key = parts.pop();
  const has = (m) => parts.includes(m);
  const mod = has("Mod");
  return stroke(
    { ctrl: has("Ctrl") || (mod && on !== "mac"), shift: has("Shift"), alt: has("Alt"), meta: mod && on === "mac" },
    key,
  );
}

const CODES = { BracketLeft: "[", BracketRight: "]", Slash: "/" };

/** What an event's key may be bound as: what it types, then where it is. */
function names(e) {
  const typed = e.key.length === 1 ? e.key.toUpperCase() : e.key.replace(/^Arrow/, "");
  const placed = CODES[e.code] ?? /^(?:Key|Digit)(.)$/.exec(e.code ?? "")?.[1];
  // A letter or digit typed is the key's own name, wherever the layout has it.
  return !placed || typed === placed || /^[A-Z0-9]$/.test(typed) ? [typed] : [typed, placed];
}

/**
 * VS Code's keys on a system, as a function of `keydown` events: the
 * command bound (`{ id, args }`), "chord" for the first of two keys, or
 * null.
 */
export function keymap(on = system()) {
  const bound = new Map();
  const chords = new Set();
  for (const [id, keys, by = {}, args] of COMMANDS) {
    for (const one of (by[on] ?? keys).split(", ").filter(Boolean)) {
      const strokes = one.split(" ").map((s) => parsed(s, on));
      if (strokes.length > 1) chords.add(strokes[0]);
      bound.set(strokes.join(" "), { id, args });
    }
  }
  let first = "";
  return (e) => {
    if (["Shift", "Control", "Alt", "Meta"].includes(e.key)) return first ? "chord" : null;
    const held = { ctrl: e.ctrlKey, shift: e.shiftKey, alt: e.altKey, meta: e.metaKey };
    const strokes = names(e).map((name) => stroke(held, name));
    if (first) {
      const command = strokes.map((s) => bound.get(`${first} ${s}`)).find(Boolean);
      first = "";
      // Nothing bound: both keys are taken all the same, as in VS Code.
      return command ?? "chord";
    }
    const command = strokes.map((s) => bound.get(s)).find(Boolean);
    if (command) return command;
    first = strokes.find((s) => chords.has(s)) ?? "";
    return first ? "chord" : null;
  };
}
