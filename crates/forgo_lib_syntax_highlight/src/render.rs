//! [`Render`]: where highlighted code goes.

use crate::scope::Scope;

/// Something highlighted code is written to: scopes opened and closed
/// around pieces of text, in order. The HTML and ANSI writers
/// ([`html::Writer`](crate::html::Writer), [`ansi::Writer`](crate::ansi::Writer))
/// are renderers, and a [`Highlighter`](crate::Highlighter) renders into
/// any of them.
///
/// Implement it to take the scopes yourself, or call a writer's methods to
/// draw scopes from elsewhere (another parser, a language server) with
/// this crate's themes.
///
/// ```
/// use forgo_lib_syntax_highlight::{Render, Scope};
///
/// /// Collects each piece of text with its innermost scope.
/// #[derive(Default)]
/// struct Pieces {
///     open: Vec<Scope>,
///     pieces: Vec<(String, Option<Scope>)>,
/// }
///
/// impl Render for Pieces {
///     fn push(&mut self, scope: Scope) {
///         self.open.push(scope);
///     }
///     fn pop(&mut self) {
///         self.open.pop();
///     }
///     fn text(&mut self, text: &str) {
///         self.pieces.push((text.to_string(), self.open.last().copied()));
///     }
/// }
///
/// let mut p = Pieces::default();
/// p.push(Scope::new("keyword.other.rust"));
/// p.text("fn");
/// p.pop();
/// p.text(" main");
/// assert_eq!(p.pieces[0], ("fn".into(), Some(Scope::new("keyword.other.rust"))));
/// assert_eq!(p.pieces[1], (" main".into(), None));
/// ```
pub trait Render {
    /// A scope opens: the text until the matching [`pop`](Render::pop) is
    /// inside it (and inside the scopes already open).
    fn push(&mut self, scope: Scope);

    /// The innermost open scope closes. Renderers ignore a `pop` with no
    /// scope open.
    fn pop(&mut self);

    /// Text inside the open scopes. It may hold line breaks.
    fn text(&mut self, text: &str);
}
