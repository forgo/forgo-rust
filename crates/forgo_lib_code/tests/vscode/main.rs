//! VS Code's editor tests (release 1.150.0), ported case by case: see
//! tests/README.md for which suites, and which cases are left out and why.

// The case tables mirror VS Code's typed ones.
#![allow(clippy::type_complexity)]

mod harness;

mod comments;
mod copy_lines;
mod cursor;
mod cursor_move;
mod editing;
mod indentation;
mod lines;
mod mouse;
mod move_lines;
mod multicursor;
mod pairs;
mod shift_command;
mod sort_lines;
mod trim_trailing_whitespace;
mod undo_stops;
mod words;
