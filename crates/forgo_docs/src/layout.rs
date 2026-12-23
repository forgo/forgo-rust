//! The page around a document: its header, navigation, contents and links
//! to the pages before and after. Static HTML, which reads and works
//! without the script; that adds the theme switch and copying code.

use crate::api;
use crate::links::{REPOSITORY, between};
use crate::page::Body;
use crate::site::{Group, Page, Site, Workspace};
use forgo_lib_markdown::escape_html;
use forgo_lib_syntax_highlight::{CssOptions, Theme};
use std::fmt::Write as _;

/// The files every site has beside its pages.
pub fn assets() -> Vec<(&'static str, String)> {
    let css = |theme: &Theme| theme.css(&CssOptions::scopes());
    vec![
        ("docs.css", include_str!("../assets/docs.css").into()),
        ("docs.js", include_str!("../assets/docs.js").into()),
        ("code-light.css", css(Theme::github_light_default())),
        ("code-dark.css", css(Theme::github_dark_default())),
    ]
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    escape_html(text, &mut out);
    out
}

/// The whole page.
pub fn page(workspace: &Workspace, site: &Site, page: &Page, body: &Body) -> String {
    let brand = match site.slug.as_str() {
        "" => "forgo<span>/rust</span>".to_string(),
        slug => format!("forgo<span>/{slug}</span>"),
    };
    let site_name = format!(
        "forgo/{}",
        if site.slug.is_empty() {
            "rust"
        } else {
            &site.slug
        }
    );
    let title = match (&body.title, page.group) {
        (_, Group::Overview) => format!("{site_name}: {}", site.description),
        (Some(t), Group::Guides) => format!("{t} · {site_name}"),
        _ => format!("{} · {site_name}", page.label),
    };
    let home = &workspace.sites[0];
    let libraries = between(site, home, &home.pages[0]);
    format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{description}">
<link rel="stylesheet" href="docs.css">
<link rel="stylesheet" href="code-light.css" media="(prefers-color-scheme: light)" data-scheme="light">
<link rel="stylesheet" href="code-dark.css" media="(prefers-color-scheme: dark)" data-scheme="dark">
<script src="docs.js"></script>
</head>
<body>
<a class="skip" href="#content">Skip to content</a>
<header>
<a class="brand" href="index.html">{brand}</a>
<nav aria-label="Sites">
<a href="{libraries}#the-libraries">Libraries</a>
<a href="{REPOSITORY}">GitHub</a>
<button type="button" id="search" hidden>Search <kbd>/</kbd></button>
<button type="button" id="theme" hidden></button>
</nav>
</header>
<div class="columns">
<details class="pages">
<summary>{label}</summary>
{nav}</details>
<main id="content">
<article>
{html}</article>
<footer>
{turn}<p><a href="{REPOSITORY}/blob/main/{source}">Source of this page</a></p>
</footer>
</main>
{contents}</div>
</body>
</html>
"##,
        title = escaped(&title),
        description = escaped(&site.description),
        label = escaped(&page.label),
        nav = navigation(site, page, workspace.api),
        html = body.html,
        turn = turn(site, page),
        source = page.source,
        contents = contents(body),
    )
}

/// The site's pages, by part, and the API reference first in its part.
fn navigation(site: &Site, current: &Page, api: bool) -> String {
    let mut out = String::from("<nav aria-label=\"Pages\">\n");
    for group in Group::ALL {
        let mut links = String::new();
        if group == Group::Reference
            && let Some(url) = api::url(site).filter(|_| api)
        {
            let _ = writeln!(links, "<li><a href=\"{url}\">API reference</a></li>");
        }
        for page in site.pages.iter().filter(|p| p.group == group) {
            let here = if page.url == current.url {
                " aria-current=\"page\""
            } else {
                ""
            };
            let label = escaped(&page.label);
            let _ = writeln!(links, "<li><a href=\"{}\"{here}>{label}</a></li>", page.url);
        }
        if links.is_empty() {
            continue;
        }
        if !group.title().is_empty() {
            let _ = writeln!(out, "<h2>{}</h2>", group.title());
        }
        let _ = write!(out, "<ul>\n{links}</ul>\n");
    }
    out.push_str("</nav>\n");
    out
}

/// Links to the page before and the page after.
fn turn(site: &Site, current: &Page) -> String {
    let at = site.pages.iter().position(|p| p.url == current.url);
    let at = at.expect("a page of the site");
    let mut out = String::new();
    let mut link = |rel: &str, page: Option<&Page>| {
        if let Some(p) = page {
            let label = escaped(&p.label);
            let _ = writeln!(out, "<a rel=\"{rel}\" href=\"{}\">{label}</a>", p.url);
        }
    };
    link("prev", at.checked_sub(1).map(|i| &site.pages[i]));
    link("next", site.pages.get(at + 1));
    if out.is_empty() {
        return out;
    }
    format!("<nav class=\"turn\" aria-label=\"Previous and next\">\n{out}</nav>\n")
}

/// The headings on this page, when there are enough to want them.
fn contents(body: &Body) -> String {
    let headings: Vec<_> = body
        .headings
        .iter()
        .filter(|h| (2..=3).contains(&h.level) && !h.id.is_empty())
        .collect();
    if headings.len() < 2 {
        return String::new();
    }
    let mut out = String::from(
        "<nav class=\"contents\" aria-label=\"On this page\">\n<h2>On this page</h2>\n<ul>\n",
    );
    for h in headings {
        let _ = writeln!(
            out,
            "<li class=\"level-{}\"><a href=\"#{}\">{}</a></li>",
            h.level,
            escaped(&h.id),
            escaped(&h.text)
        );
    }
    out.push_str("</ul>\n</nav>\n");
    out
}
