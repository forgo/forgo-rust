//! Typed loads: the k8s and CI streams read into Rust types through serde.
//! Every library must produce the same values before it's timed.
//!
//! The CI workflows share their jobs' settings through a `<<` merge key,
//! so a library that doesn't apply merge keys can't read them.

use serde::Deserialize;
use std::collections::BTreeMap;

/// A Kubernetes Deployment, as the k8s input writes it.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deployment {
    pub api_version: String,
    pub kind: String,
    pub metadata: Metadata,
    pub spec: DeploymentSpec,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct Metadata {
    pub name: String,
    pub namespace: Option<String>,
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
    #[serde(default)]
    pub annotations: BTreeMap<String, String>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeploymentSpec {
    pub replicas: u32,
    pub selector: Selector,
    pub template: Template,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selector {
    pub match_labels: BTreeMap<String, String>,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct Template {
    pub metadata: TemplateMetadata,
    pub spec: PodSpec,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct TemplateMetadata {
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct PodSpec {
    pub containers: Vec<Container>,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct Container {
    pub name: String,
    pub image: String,
    #[serde(default)]
    pub ports: Vec<Port>,
    #[serde(default)]
    pub env: Vec<EnvVar>,
    pub resources: Resources,
    #[serde(default)]
    pub command: Vec<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Port {
    pub container_port: u16,
    pub protocol: String,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct EnvVar {
    pub name: String,
    pub value: String,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct Resources {
    #[serde(default)]
    pub limits: BTreeMap<String, String>,
    #[serde(default)]
    pub requests: BTreeMap<String, String>,
}

/// A GitHub Actions workflow, as the CI input writes it.
#[derive(Debug, PartialEq, Deserialize)]
pub struct Workflow {
    pub name: String,
    pub on: BTreeMap<String, Option<Trigger>>,
    pub jobs: BTreeMap<String, Job>,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct Trigger {
    #[serde(default)]
    pub branches: Vec<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Job {
    pub runs_on: String,
    pub timeout_minutes: u32,
    pub steps: Vec<Step>,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct Step {
    pub name: Option<String>,
    pub uses: Option<String>,
    pub run: Option<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

/// The loaders, as named in the report.
pub const LOADERS: &[&str] = &[
    "forgo_lib_yaml",
    "forgo_lib_yaml (document)",
    "serde_yaml",
    "serde_yaml_ng",
    "serde_norway",
    "yaml_serde",
    "serde-saphyr",
    "noyalib",
];

pub const INPUTS: &[&str] = &["k8s", "CI"];

/// The documents of `text` read as `T`s by `lib`.
fn all<T: for<'de> Deserialize<'de> + 'static>(lib: &str, text: &str) -> Result<Vec<T>, String> {
    macro_rules! serde_yaml_like {
        ($krate:ident) => {{
            let mut out = Vec::new();
            for doc in $krate::Deserializer::from_str(text) {
                out.push(T::deserialize(doc).map_err(|e| e.to_string())?);
            }
            Ok(out)
        }};
    }
    match lib {
        "forgo_lib_yaml" => forgo_lib_yaml::from_str_all(text).map_err(|e| e.to_string()),
        "forgo_lib_yaml (document)" => {
            let stream = forgo_lib_yaml::Stream::parse(text).map_err(|e| e.to_string())?;
            stream
                .iter()
                .map(|d| forgo_lib_yaml::from_document(d).map_err(|e| e.to_string()))
                .collect()
        }
        "serde_yaml" => serde_yaml_like!(serde_yaml),
        "serde_yaml_ng" => serde_yaml_like!(serde_yaml_ng),
        "serde_norway" => serde_yaml_like!(serde_norway),
        "yaml_serde" => serde_yaml_like!(yaml_serde),
        "serde-saphyr" => {
            // As in its load: no budget (the default stops at 1,024
            // documents).
            let mut options = serde_saphyr::Options::default();
            options.budget = None;
            serde_saphyr::from_multiple_with_options(text, options).map_err(|e| e.to_string())
        }
        "noyalib" => {
            let cfg = noyalib::ParserConfig::default().max_documents(usize::MAX);
            noyalib::load_all_as_with_config(text, &cfg).map_err(|e| e.to_string())
        }
        other => Err(format!("no typed loader {other}")),
    }
}

/// Load `input` with `lib`; with `check`, the values' `Debug` text, for
/// comparing libraries.
pub fn load(lib: &str, input: &str, text: &str, check: bool) -> Result<String, String> {
    fn done<T: std::fmt::Debug>(v: Vec<T>, check: bool) -> String {
        forgo_bench_harness::alloc::checkpoint();
        if check {
            format!("{v:?}")
        } else {
            std::hint::black_box(&v);
            String::new()
        }
    }
    match input {
        "k8s" => all::<Deployment>(lib, text).map(|v| done(v, check)),
        "CI" => all::<Workflow>(lib, text).map(|v| done(v, check)),
        other => Err(format!("no typed input {other}")),
    }
}
