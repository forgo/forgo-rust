// The documentation sites' script: the theme switch, a button to copy each
// code block, and the heading being read. The pages work without it.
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

  addEventListener("DOMContentLoaded", () => {
    const button = document.getElementById("theme");
    button.hidden = false;
    button.addEventListener("click", () => {
      try { localStorage.setItem("theme", now() === "dark" ? "light" : "dark"); } catch { return; }
      show();
    });
    dark.addEventListener("change", show);
    show();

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
