//! Typed loads: every library that reads the inputs reads the same values
//! as forgo_lib_yaml, and the ones that can't say why.

use forgo_lib_yaml_bench::inputs::synthetic_inputs;
use forgo_lib_yaml_bench::typed::{INPUTS, LOADERS, load};

fn text(name: &str) -> String {
    synthetic_inputs()
        .into_iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no input {name}"))
        .text
}

#[test]
fn every_loader_reads_the_same_values_or_fails() {
    for input in INPUTS {
        let text = text(input);
        let want = load("forgo_lib_yaml", input, &text, true).unwrap();
        assert!(want.len() > 1000, "{input}: {want:.100}");
        for lib in LOADERS {
            match load(lib, input, &text, true) {
                Ok(got) => assert_eq!(got, want, "{lib} on {input}"),
                // libyaml's serde_yaml family doesn't apply merge keys, so
                // the CI workflows' jobs miss their shared settings.
                Err(e)
                    if *input == "CI"
                        && (lib.starts_with("serde_yaml")
                            || matches!(*lib, "serde_norway" | "yaml_serde")) =>
                {
                    assert!(
                        e.contains("missing field `runs-on`"),
                        "{lib} on {input}: {e}"
                    );
                }
                Err(e) => panic!("{lib} on {input}: {e}"),
            }
        }
    }
}
