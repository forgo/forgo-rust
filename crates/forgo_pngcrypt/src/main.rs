//! `forgo-pngcrypt`: hides files in PNG pictures, encrypted. Run on its
//! own, or as `forgo pngcrypt` once forgo has it as a plugin.

#![forbid(unsafe_code)]

use forgo_lib_cli::{App, Arg, Command, Context, Failure, secret};
use forgo_lib_crypto::Key;
use forgo_lib_stego::analysis;
use forgo_pngcrypt::{DEFAULT_RATE, Options, describe, hide, reveal, room};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn spec() -> Command {
    let rate = || {
        Arg::option("rate")
            .short('r')
            .value_name("BITS")
            .help("The most bits per pixel to use")
            .default(DEFAULT_RATE.to_string())
            .config("rate")
    };
    Command::new("forgo-pngcrypt")
        .about("Hides files in PNG pictures, encrypted")
        .long_about(
            "Hides a file in a PNG picture's pixels, encrypted with XChaCha20-Poly1305 and spread \
             over the picture by the key, changing as few pixels as it can by as little as it can.\n\n\
             The key is 64 hex digits, read from standard input, never typed: make one with \
             'keygen' and pipe it in.",
        )
        .command(
            Command::new("encrypt")
                .about("Hide a file in a picture")
                .alias("hide")
                .arg(Arg::positional("file").required().help("The file to hide"))
                .arg(Arg::positional("cover").required().help("The picture to hide it in: a camera photo, never published"))
                .arg(Arg::positional("out").required().help("Where to write the new picture"))
                .arg(rate())
                .arg(Arg::flag("no-name").help("Don't store the file's name"))
                .arg(Arg::flag("force").help("Use a poor cover, or a rate over 0.5"))
                .arg(Arg::flag("overwrite").help("Replace OUT if it exists"))
                .example("encrypt notes.txt cat.png out.png < key.hex", "Hide notes.txt in a copy of cat.png"),
        )
        .command(
            Command::new("decrypt")
                .about("Get a file back out of a picture")
                .alias("reveal")
                .arg(Arg::positional("picture").required().help("The picture it's hidden in"))
                .arg(Arg::positional("out").help("Where to write it ('-' for standard output); by default, its stored name"))
                .arg(Arg::flag("overwrite").help("Replace OUT if it exists"))
                .example("decrypt out.png < key.hex", "Write the file hidden in out.png, under its own name"),
        )
        .command(
            Command::new("capacity")
                .about("How much a picture can hold, and whether it's a good cover")
                .arg(Arg::positional("cover").required())
                .arg(rate()),
        )
        .command(
            Command::new("analyze")
                .about("Run the classic detectors on a picture")
                .arg(Arg::positional("picture").required()),
        )
        .command(Command::new("keygen").about("Print a new random key"))
}

fn main() -> ExitCode {
    App::new(spec(), env!("CARGO_PKG_VERSION"))
        .requires_forgo("^0.1")
        .run(|cx| match cx.matches.command() {
            Some("encrypt") => encrypt(cx),
            Some("decrypt") => decrypt(cx),
            Some("capacity") => capacity(cx),
            Some("analyze") => analyze(cx),
            Some("keygen") => {
                let mut cx = cx;
                let key = Key::generate()?;
                cx.print(&format!("{}\n", key.to_hex()))
            }
            _ => unreachable!("the parser requires a command"),
        })
}

fn read(path: &str) -> Result<Vec<u8>, Failure> {
    std::fs::read(path).map_err(|e| Failure::error(format!("{path}: {e}")))
}

fn key() -> Result<Key, Failure> {
    let secret = secret::from_stdin("the key").map_err(Failure::Error)?;
    let text = secret
        .as_str()
        .map_err(|_| Failure::error("the key isn't 64 hex digits"))?;
    Key::from_hex(text)
        .map_err(|_| Failure::error("the key isn't 64 hex digits (make one with 'keygen')"))
}

/// Writes `data` to `path` whole or not at all.
fn write(path: &Path, data: &[u8], overwrite: bool) -> Result<(), Failure> {
    let shown = path.display();
    if !overwrite && path.exists() {
        return Err(Failure::error(format!(
            "{shown} exists (--overwrite to replace it)"
        )));
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, data).map_err(|e| Failure::error(format!("{shown}: {e}")))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Failure::error(format!("{shown}: {e}"))
    })
}

fn rate(cx: &Context<'_>) -> Result<f64, Failure> {
    let rate = cx
        .matches
        .get::<f64>("rate")
        .map_err(|e| Failure::Usage(e.to_string()))?;
    Ok(rate.unwrap_or(DEFAULT_RATE))
}

fn encrypt(mut cx: Context<'_>) -> Result<(), Failure> {
    let m = &cx.matches;
    let arg = |id: &str| m.value(id).unwrap().to_string();
    let (file, cover, out) = (arg("file"), arg("cover"), arg("out"));
    let (file, cover, out) = (file.as_str(), cover.as_str(), out.as_str());
    if same_file(cover, out) {
        return Err(Failure::Usage(
            "OUT can't be the cover: keep the cover private, and apart".into(),
        ));
    }
    let name = match m.flag("no-name") {
        true => None,
        false => Path::new(file)
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_owned),
    };
    let options = Options {
        rate: rate(&cx)?,
        name,
        force: m.flag("force"),
    };
    let overwrite = m.flag("overwrite");
    let (data, picture) = (read(file)?, read(cover)?);
    let key = key()?;
    let hidden =
        hide(&picture, &data, &key, &options).map_err(|e| Failure::error(e.to_string()))?;
    write(Path::new(out), &hidden.png, overwrite)?;
    for p in &hidden.problems {
        cx.note(&format!("warning: {}\n", describe(p)))?;
    }
    cx.note(&format!(
        "Hid {} bytes ({}) in {out}: {:.3} bits per pixel, {} samples changed by one\n",
        data.len(),
        if hidden.compressed {
            format!("{} sealed, compressed", hidden.frame)
        } else {
            format!("{} sealed", hidden.frame)
        },
        hidden.rate,
        hidden.changed
    ))
}

fn same_file(a: &str, b: &str) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn decrypt(mut cx: Context<'_>) -> Result<(), Failure> {
    let picture = cx.matches.value("picture").unwrap().to_string();
    let out = cx.matches.value("out").map(str::to_owned);
    let overwrite = cx.matches.flag("overwrite");
    let data = read(&picture)?;
    let key = key()?;
    let found = reveal(&data, &key).map_err(|e| Failure::error(format!("{picture}: {e}")))?;
    let target = match (out.as_deref(), &found.name) {
        (Some("-"), _) => return cx.print_bytes(&found.data),
        (Some(o), _) => PathBuf::from(o),
        (None, Some(name)) => PathBuf::from(name),
        (None, None) => {
            return Err(Failure::Usage(
                "no name was stored with the file: give OUT".into(),
            ));
        }
    };
    write(&target, &found.data, overwrite)?;
    cx.note(&format!(
        "Wrote {} ({} bytes)\n",
        target.display(),
        found.data.len()
    ))
}

fn capacity(mut cx: Context<'_>) -> Result<(), Failure> {
    let path = cx.matches.value("cover").unwrap().to_string();
    let rate = rate(&cx)?;
    let png =
        forgo_lib_png::decode(&read(&path)?).map_err(|e| Failure::error(format!("{path}: {e}")))?;
    let r = room(&png.image, rate);
    let problems = analysis::check_cover(&png.image);
    let mut s = format!(
        "{path}: {}×{}, {} pixels\nAt {rate} bits per pixel: {} bytes (before compression)\nAt most: {} bytes (easily detected)\n",
        png.image.width(),
        png.image.height(),
        r.pixels,
        r.at_rate,
        r.most
    );
    if problems.is_empty() {
        s.push_str("A good cover: noisy, never a JPEG, many colors.\n");
    }
    for p in &problems {
        s.push_str(&format!("Poor cover: {}\n", describe(p)));
    }
    cx.print(&s)
}

fn analyze(mut cx: Context<'_>) -> Result<(), Failure> {
    let path = cx.matches.value("picture").unwrap().to_string();
    let png =
        forgo_lib_png::decode(&read(&path)?).map_err(|e| Failure::error(format!("{path}: {e}")))?;
    let img = &png.image;
    let s = format!(
        "{path}\n\
         Noise:          {:.2} (under {} is too flat to hide in)\n\
         JPEG history:   {:.3} (over {} was a JPEG)\n\
         Colors:         {}\n\
         Chi-square:     {:.3} (near 1: LSB replacement everywhere)\n\
         RS:             {:.4} (estimated share of samples replaced)\n\
         Sample pairs:   {:.4} (likewise)\n\
         These detect LSB replacement; ±1 embedding at a low rate moves RS and\n\
         sample pairs by under 0.02, and photos vary by more than that.\n",
        analysis::noise(img),
        analysis::MIN_NOISE,
        analysis::jpeg_history(img),
        analysis::MAX_JPEG_HISTORY,
        analysis::distinct_colors(img, 1 << 24),
        analysis::chi_square(img),
        analysis::rs(img),
        analysis::spa(img),
    );
    cx.print(&s)
}
