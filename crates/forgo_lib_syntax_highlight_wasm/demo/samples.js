// What the demo opens: a short file per language, each a real program.

export const SAMPLES = [
  {
    name: "Word count (Rust)",
    language: "rust",
    text: String.raw`// This is a live editor: type anywhere. Every line is highlighted as
// VS Code highlights Rust, by the same grammar, run in WebAssembly.
//
// Try opening a block comment with /* on the line below, and watch the
// lines after it change; close it again with */.

use std::collections::HashMap;

/// Counts each word in a text.
pub fn word_counts(text: &str) -> HashMap<&str, usize> {
    let mut counts = HashMap::new();
    for word in text.split_whitespace() {
        *counts.entry(word).or_insert(0) += 1;
    }
    counts
}

fn main() {
    let text = "the quick brown fox jumps over the lazy dog";
    let counts = word_counts(text);
    let mut words: Vec<_> = counts.iter().collect();
    words.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (word, n) in words.iter().take(3) {
        println!("{word:>8} {n}");
    }
}
`,
  },
  {
    name: "Debounce (TypeScript)",
    language: "typescript",
    text: `/** Calls \`f\` once calls stop coming for \`ms\` milliseconds. */
export function debounce<A extends unknown[]>(f: (...args: A) => void, ms = 200) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  return (...args: A): void => {
    clearTimeout(timer);
    timer = setTimeout(() => f(...args), ms);
  };
}

interface Query {
  text: string;
  limit?: number;
}

const search = debounce(async ({ text, limit = 10 }: Query) => {
  const response = await fetch(\`/search?q=\${encodeURIComponent(text)}&limit=\${limit}\`);
  const results: string[] = await response.json();
  console.log(results.length, "results for", JSON.stringify(text));
});

document.querySelector("input")?.addEventListener("input", (e) => {
  search({ text: (e.target as HTMLInputElement).value });
});
`,
  },
  {
    name: "Fibonacci (Python)",
    language: "python",
    text: String.raw`from functools import cache


@cache
def fib(n: int) -> int:
    """The nth Fibonacci number, from fib(0) = 0."""
    if n < 2:
        return n
    return fib(n - 1) + fib(n - 2)


class Sequence:
    def __init__(self, f, name="sequence"):
        self.f, self.name = f, name

    def __getitem__(self, i):
        return self.f(i)

    def __repr__(self):
        return f"<{self.name}: {', '.join(str(self[i]) for i in range(8))}, ...>"


if __name__ == "__main__":
    print(Sequence(fib, "fibonacci"))
`,
  },
  {
    name: "Server (Go)",
    language: "go",
    text: String.raw`package main

import (
	"encoding/json"
	"log"
	"net/http"
	"time"
)

type status struct {
	Up    bool          ` + "`json:\"up\"`" + String.raw`
	Since time.Duration ` + "`json:\"since\"`" + String.raw`
}

func main() {
	start := time.Now()
	http.HandleFunc("/status", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		json.NewEncoder(w).Encode(status{Up: true, Since: time.Since(start)})
	})
	log.Fatal(http.ListenAndServe(":8080", nil))
}
`,
  },
  {
    name: "Page with style and script (HTML)",
    language: "html",
    text: String.raw`<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>Clock</title>
  <style>
    body { display: grid; place-items: center; min-height: 100vh; margin: 0; }
    time { font: 600 4rem/1 system-ui, sans-serif; font-variant-numeric: tabular-nums; }
  </style>
</head>
<body>
  <time id="clock">--:--:--</time>
  <script>
    const clock = document.getElementById("clock");
    setInterval(() => {
      clock.textContent = new Date().toLocaleTimeString();
    }, 1000);
  </script>
</body>
</html>
`,
  },
  {
    name: "Notes with code (Markdown)",
    language: "markdown",
    text: String.raw`# Release notes

Highlighting follows **VS Code** exactly, even inside a fenced block:

` + "```rust" + String.raw`
let total: u64 = (1..=10).sum();
` + "```" + String.raw`

- [x] Lines on screen only
- [ ] Folding, from the language's own rules

> A quote, with a [link](https://example.com) and ` + "`code`" + String.raw`.
`,
  },
  {
    name: "Settings (JSON)",
    language: "json",
    text: String.raw`{
  "editor.fontSize": 13,
  "editor.tabSize": 4,
  "editor.wordWrap": "off",
  "files.exclude": { "**/target": true, "**/node_modules": true },
  "languages": ["rust", "typescript", "python", null],
  "telemetry": false
}
`,
  },
];

/** A large file: the Rust sample many times over, to scroll and to type in. */
export function large(lines = 20000) {
  const base = SAMPLES[0].text.split("\n");
  const out = [];
  for (let i = 0; out.length < lines; i++) {
    out.push(...base.map((l) => l.replace("word_counts", `word_counts_${i}`)));
  }
  return out.slice(0, lines).join("\n");
}
