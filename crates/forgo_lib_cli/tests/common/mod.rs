//! The spec the tests use: a plugin shaped like forgo-pngcrypt.

#![allow(dead_code)]

use forgo_lib_cli::{Arg, Command};

pub fn spec() -> Command {
    Command::new("forgo-demo")
        .about("Hides files in pictures")
        .long_about(
            "Hides a file in a PNG's pixels, encrypted.\n\nThe key is read from standard input.",
        )
        .arg(Arg::flag("verbose").short('v').help("Say more").global())
        .arg(
            Arg::option("color")
                .value_name("WHEN")
                .choices(["auto", "always", "never"])
                .default("auto")
                .global(),
        )
        .command(
            Command::new("hide")
                .about("Hide a file in a picture")
                .alias("encrypt")
                .arg(Arg::positional("file").required().help("The file to hide"))
                .arg(
                    Arg::positional("cover")
                        .required()
                        .help("The picture to hide it in"),
                )
                .arg(
                    Arg::option("out")
                        .short('o')
                        .value_name("PNG")
                        .help("Where to write the picture"),
                )
                .arg(
                    Arg::option("rate")
                        .short('r')
                        .help("Bits per pixel")
                        .default("0.15")
                        .config("rate"),
                )
                .arg(
                    Arg::option("level")
                        .choices(["fast", "best"])
                        .config("level"),
                )
                .arg(
                    Arg::flag("force")
                        .short('f')
                        .help("Overwrite the output")
                        .env("DEMO_FORCE"),
                )
                .example(
                    "hide notes.txt cat.png -o out.png",
                    "Hide notes.txt in cat.png",
                ),
        )
        .command(
            Command::new("reveal")
                .about("Get a file back out")
                .arg(Arg::positional("picture").required())
                .arg(Arg::positional("extra").multiple()),
        )
        .command(Command::new("debug").about("Internals").hidden())
}

pub fn words(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}
