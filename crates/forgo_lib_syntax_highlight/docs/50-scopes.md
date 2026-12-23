# Bring your own scopes

The writers take scopes and text from anything (another parser, a language
server), through one small trait, `Render`:

```rust
use forgo_lib_syntax_highlight::{Render, Scope, html};

let mut w = html::Writer::new(&html::Options::scopes());
w.push(Scope::new("source.rust"));
w.push(Scope::new("keyword.other.fn.rust"));
w.text("fn");
w.pop();
w.text(" main() {}");
w.pop();
let html = w.finish();
assert_eq!(
    html,
    "<pre class=\"hl\"><code><span class=\"hl-source.rust\">\
     <span class=\"hl-keyword.other.fn.rust\">fn</span> main() {}</span></code></pre>"
);
```
