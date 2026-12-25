/// One row of a machine written with [`table!`](crate::table!), as
/// written: its `TABLE` lists them, for documentation and checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Row {
    /// The state pattern.
    pub from: &'static str,
    /// The event pattern.
    pub event: &'static str,
    /// The guard, if any.
    pub guard: Option<&'static str>,
    /// The state it goes to (`None`: it stays).
    pub to: Option<&'static str>,
    /// The effect, if any.
    pub effect: Option<&'static str>,
}

/// Implements [`Machine`](crate::Machine) from a table of transitions,
/// one a row: `state, event [if guard] => next [, effect];`, or `=> stay`.
/// Patterns can bind data for the guard, the next state and the effect.
/// Rows are tried in order, and an event no row matches is unhandled.
///
/// ```
/// use forgo_lib_state::{Runner, table};
///
/// #[derive(Clone, Debug, PartialEq)]
/// enum Login { Asking { tries: u8 }, In, Locked }
/// enum Input { Good, Bad }
/// #[derive(Debug, PartialEq)]
/// enum Say { Welcome, Again, Bye }
///
/// struct Rules;
///
/// table! {
///     Rules: Login, Input => Say {
///         Login::Asking { .. }, Input::Good => Login::In, Say::Welcome;
///         Login::Asking { tries }, Input::Bad if *tries < 2 => Login::Asking { tries: tries + 1 }, Say::Again;
///         Login::Asking { .. }, Input::Bad => Login::Locked, Say::Bye;
///         Login::Locked, _ => stay;
///     }
/// }
///
/// let mut login = Runner::new(Rules, Login::Asking { tries: 0 });
/// assert_eq!(login.collect(&Input::Bad), [Say::Again]);
/// assert_eq!(login.collect(&Input::Bad), [Say::Again]);
/// assert_eq!(login.collect(&Input::Bad), [Say::Bye]);
/// assert_eq!(login.state(), &Login::Locked);
/// assert_eq!(Rules::TABLE.len(), 4);
/// assert_eq!(Rules::TABLE[1].guard, Some("*tries < 2"));
/// ```
///
/// For hierarchy, or entry and exit effects, implement the trait.
#[macro_export]
macro_rules! table {
    ($machine:ty : $state:ty, $event:ty => $effect:ty { $($rows:tt)* }) => {
        $crate::table!(@rows ($machine, $state, $event, $effect) [] [] $($rows)*);
    };
    (@rows $head:tt [$($arms:tt)*] [$($meta:tt)*]
        $from:pat, $ev:pat $(if $guard:expr)? => stay $(, $fx:expr)?; $($rest:tt)*) => {
        $crate::table!(@rows $head
            [$($arms)* ($from, $ev) $(if $guard)? => $crate::Step::stay() $(.emit($fx))?,]
            [$($meta)* $crate::Row {
                from: stringify!($from),
                event: stringify!($ev),
                guard: $crate::__table_text!($($guard)?),
                to: None,
                effect: $crate::__table_text!($($fx)?),
            },]
            $($rest)*);
    };
    (@rows $head:tt [$($arms:tt)*] [$($meta:tt)*]
        $from:pat, $ev:pat $(if $guard:expr)? => $to:expr $(, $fx:expr)?; $($rest:tt)*) => {
        $crate::table!(@rows $head
            [$($arms)* ($from, $ev) $(if $guard)? => $crate::Step::go($to) $(.emit($fx))?,]
            [$($meta)* $crate::Row {
                from: stringify!($from),
                event: stringify!($ev),
                guard: $crate::__table_text!($($guard)?),
                to: Some(stringify!($to)),
                effect: $crate::__table_text!($($fx)?),
            },]
            $($rest)*);
    };
    (@rows ($machine:ty, $state:ty, $event:ty, $effect:ty) [$($arms:tt)*] [$($meta:tt)*]) => {
        impl $crate::Machine for $machine {
            type State = $state;
            type Event = $event;
            type Effect = $effect;

            #[inline]
            #[allow(unreachable_patterns, unused_variables)]
            fn on(&self, state: &$state, event: &$event) -> $crate::Step<$state, $effect> {
                match (state, event) {
                    $($arms)*
                    _ => $crate::Step::unhandled(),
                }
            }
        }

        impl $machine {
            /// The rows this machine was written with.
            pub const TABLE: &'static [$crate::Row] = &[$($meta)*];
        }
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __table_text {
    () => {
        None
    };
    ($e:expr) => {
        Some(stringify!($e))
    };
}
