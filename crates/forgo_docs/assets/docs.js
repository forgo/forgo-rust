// The documentation sites' script: the theme switch, search, a button to copy
// each code block, and the heading being read. The pages work without it.
(() => {
  const root = document.documentElement;
  const dark = matchMedia("(prefers-color-scheme: dark)");
  const saved = () => {
    try { return localStorage.getItem("theme"); } catch { return null; }
  };
  const now = () => saved() ?? (dark.matches ? "dark" : "light");

  // Runs in <head>, before the page is painted: the saved theme picks the
  // colours (light-dark() in docs.css) and the code's stylesheet.
  const show = () => {
    const theme = saved();
    root.style.colorScheme = theme ?? "";
    for (const link of document.querySelectorAll("link[data-scheme]")) {
      const { scheme } = link.dataset;
      link.media = theme ? (theme === scheme ? "all" : "not all") : `(prefers-color-scheme: ${scheme})`;
    }
    const button = document.getElementById("theme");
    if (button) button.textContent = now() === "dark" ? "Light theme" : "Dark theme";
  };
  show();

  // The sections with every word of `query`, the best first: a word in a
  // heading counts for more than one in the text.
  const find = (index, query) => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return [];
    const found = [];
    for (const [url, page, heading, text] of index) {
      const [h, p, t] = [heading, page, text].map((s) => s.toLowerCase());
      let score = 0;
      for (const w of words) {
        const s = (h === w ? 20 : h.startsWith(w) ? 12 : h.includes(w) ? 8 : 0)
          + (p.includes(w) ? 3 : 0) + (t.includes(w) ? 1 : 0);
        if (!s) { score = 0; break; }
        score += s;
      }
      if (score) found.push({ url, page, heading, text, score, words });
    }
    return found.sort((a, b) => b.score - a.score).slice(0, 20);
  };

  // `text` with each of `words` marked, as nodes.
  const marked = (text, words) => {
    const low = text.toLowerCase();
    const nodes = [];
    let from = 0;
    // Lowercasing changes the length of a few letters: then, no marks.
    while (low.length === text.length) {
      const next = words.map((w) => [low.indexOf(w, from), w]).filter(([i]) => i >= 0)
        .sort((a, b) => a[0] - b[0] || b[1].length - a[1].length)[0];
      if (!next) break;
      const mark = document.createElement("mark");
      mark.textContent = text.slice(next[0], next[0] + next[1].length);
      nodes.push(text.slice(from, next[0]), mark);
      from = next[0] + next[1].length;
    }
    return [...nodes, text.slice(from)];
  };

  const search = () => {
    const dialog = document.createElement("dialog");
    dialog.id = "find";
    dialog.setAttribute("aria-label", "Search");
    dialog.innerHTML = `<input type="text" role="combobox" aria-label="Search this site" aria-controls="found"
      aria-expanded="false" aria-autocomplete="list" autocomplete="off" spellcheck="false" placeholder="Search this site">
      <p role="status"></p><ul id="found" role="listbox" aria-label="Results"></ul>`;
    document.body.append(dialog);
    const [input, status, list] = dialog.children;
    let results = [];
    let at = 0;

    const select = (i) => {
      at = i;
      [...list.children].forEach((li, n) => li.setAttribute("aria-selected", String(n === at)));
      list.children[at]?.scrollIntoView({ block: "nearest" });
      if (results.length) input.setAttribute("aria-activedescendant", `found-${at}`);
      else input.removeAttribute("aria-activedescendant");
    };
    const go = (i) => {
      if (!results[i]) return;
      dialog.close();
      location.href = results[i].url;
    };
    const update = () => {
      if (!window.searchIndex) return;
      results = find(window.searchIndex, input.value);
      list.replaceChildren(...results.map((r, i) => {
        const li = document.createElement("li");
        li.id = `found-${i}`;
        li.setAttribute("role", "option");
        const name = document.createElement("b");
        name.append(...marked(r.heading || r.page, r.words));
        const page = document.createElement("small");
        page.textContent = r.page;
        const text = document.createElement("div");
        const first = Math.max(0, r.text.toLowerCase().indexOf(r.words.find((w) => r.text.toLowerCase().includes(w)) ?? ""));
        const start = first < 40 ? 0 : r.text.indexOf(" ", first - 30) + 1;
        text.append(start ? "… " : "", ...marked(r.text.slice(start, start + 160), r.words));
        li.append(name, page, text);
        li.addEventListener("click", () => go(i));
        li.addEventListener("pointermove", () => at !== i && select(i));
        return li;
      }));
      input.setAttribute("aria-expanded", String(results.length > 0));
      status.textContent = input.value.trim() && !results.length ? "Nothing found. Try fewer or shorter words." : "";
      select(0);
    };
    const open = () => {
      if (dialog.open) return;
      if (!window.searchIndex) {
        const script = document.createElement("script");
        script.src = "search.js";
        script.onload = update;
        script.onerror = () => (status.textContent = "The search index didn't load. Reload the page to try again.");
        document.head.append(script);
      }
      dialog.showModal();
      input.select();
    };

    input.addEventListener("input", update);
    input.addEventListener("keydown", (e) => {
      if (e.isComposing) return;
      const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
      if (step && results.length) select((at + step + results.length) % results.length);
      else if (e.key === "Enter") go(at);
      else return;
      e.preventDefault();
    });
    dialog.addEventListener("click", (e) => e.target === dialog && dialog.close());
    const button = document.getElementById("search");
    button.hidden = false;
    button.addEventListener("click", open);
    addEventListener("keydown", (e) => {
      const slash = e.key === "/" && !e.metaKey && !e.ctrlKey && !e.altKey && !e.target.closest("input, textarea");
      if (slash || (e.key === "k" && (e.metaKey || e.ctrlKey))) {
        e.preventDefault();
        open();
      }
    });
  };

  addEventListener("DOMContentLoaded", () => {
    const button = document.getElementById("theme");
    button.hidden = false;
    button.addEventListener("click", () => {
      try { localStorage.setItem("theme", now() === "dark" ? "light" : "dark"); } catch { return; }
      show();
    });
    dark.addEventListener("change", show);
    show();

    search();

    if (navigator.clipboard) {
      for (const block of document.querySelectorAll(".code")) {
        const copy = document.createElement("button");
        copy.type = "button";
        copy.textContent = "Copy";
        copy.addEventListener("click", async () => {
          await navigator.clipboard.writeText(block.querySelector("code").textContent);
          copy.textContent = "Copied";
          setTimeout(() => (copy.textContent = "Copy"), 1500);
        });
        block.append(copy);
      }
    }

    const links = new Map(
      [...document.querySelectorAll(".contents a")].map((a) => [decodeURIComponent(a.hash.slice(1)), a]),
    );
    const headings = [...links.keys()].map((id) => document.getElementById(id)).filter(Boolean);
    const mark = () => {
      const read = headings.findLast((h) => h.getBoundingClientRect().top < 120) ?? headings[0];
      for (const [id, a] of links) {
        if (id === read?.id) a.setAttribute("aria-current", "true");
        else a.removeAttribute("aria-current");
      }
    };
    if (headings.length) {
      addEventListener("scroll", () => requestAnimationFrame(mark), { passive: true });
      mark();
    }
  });
})();
