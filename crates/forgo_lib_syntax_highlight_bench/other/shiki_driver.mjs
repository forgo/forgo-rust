// One measurement of Shiki, as the `measure` binary does one of a Rust
// highlighter: run by `report` in a fresh Node process, replying
// `ok <numbers>` (or `err <why>`) on stdout.
//
//   node shiki_driver.mjs <section> <file> <language> [--quick]
//
// Sections: cold (ms to the first HTML, Shiki's loading included), html
// (MB/s), latency (µs: the first call, then percentiles).
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const [section, file, language, ...rest] = process.argv.slice(2);
const quick = rest.includes("--quick");
const THEME = "github-dark-default";

function reply(values) {
  console.log(`ok ${values.map((v) => v.toExponential()).join(" ")}`);
}

try {
  const text = readFileSync(file, "utf8");
  const modules = process.env.SHIKI_MODULES;
  const start = performance.now();
  const shiki = await import(pathToFileURL(`${modules}/node_modules/shiki/dist/index.mjs`).href);
  const highlighter = await shiki.createHighlighter({ themes: [THEME], langs: [language] });
  const html = (code) => highlighter.codeToHtml(code, { lang: language, theme: THEME });
  if (section === "cold") {
    const head = text.slice(0, Math.max(0, text.lastIndexOf("\n", 2048)) + 1) || text.slice(0, 2048);
    html(head);
    reply([performance.now() - start]);
  } else if (section === "html") {
    const [warm, window] = quick ? [50, 100] : [100, 250];
    let n = 0;
    let t0 = performance.now();
    while (performance.now() - t0 < warm) {
      html(text);
      n++;
    }
    const per = (performance.now() - t0) / n;
    const batch = Math.max(1, Math.round(window / per));
    t0 = performance.now();
    for (let i = 0; i < batch; i++) html(text);
    const secs = (performance.now() - t0) / 1000 / batch;
    reply([text.length / secs / 1e6]);
  } else if (section === "latency") {
    const n = quick ? 5000 : 50000;
    let t0 = performance.now();
    html(text);
    const cold = (performance.now() - t0) * 1000;
    const times = new Float64Array(n);
    for (let i = 0; i < n; i++) {
      t0 = performance.now();
      html(text);
      times[i] = (performance.now() - t0) * 1000;
    }
    times.sort();
    const at = (q) => times[Math.min(n - 1, Math.floor(q * n))];
    reply([cold, at(0.5), at(0.9), at(0.99), at(0.999)]);
  } else {
    console.log(`err no section ${section}`);
  }
} catch (e) {
  console.log(`err ${String(e).replace(/\s+/g, " ")}`);
}
