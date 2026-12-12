//! Typed loads: the standard files read into Rust types through serde,
//! with each crate's deserializer. Fields the types don't name are skipped
//! (as most programs' types skip them).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The inputs of the typed section.
pub const INPUTS: &[&str] = &["twitter.json", "citm_catalog.json", "canada.json"];

/// The crates that load typed values.
pub const LOADERS: &[&str] = &[
    "forgo_lib_json",
    "forgo_lib_json (from a document)",
    "serde_json",
    "simd-json",
    "sonic-rs",
];

// ---------------------------------------------------------------------------
// twitter.json
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct Twitter {
    pub statuses: Vec<Status>,
    pub search_metadata: SearchMetadata,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct Status {
    pub metadata: Metadata,
    pub created_at: String,
    pub id: u64,
    pub id_str: String,
    pub text: String,
    pub source: String,
    pub truncated: bool,
    pub in_reply_to_status_id: Option<u64>,
    pub in_reply_to_status_id_str: Option<String>,
    pub in_reply_to_user_id: Option<u64>,
    pub in_reply_to_user_id_str: Option<String>,
    pub in_reply_to_screen_name: Option<String>,
    pub user: User,
    pub retweeted_status: Option<Box<Status>>,
    pub retweet_count: u32,
    pub favorite_count: u32,
    pub entities: Entities,
    pub favorited: bool,
    pub retweeted: bool,
    pub possibly_sensitive: Option<bool>,
    pub lang: String,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct Metadata {
    pub result_type: String,
    pub iso_language_code: String,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct User {
    pub id: u64,
    pub id_str: String,
    pub name: String,
    pub screen_name: String,
    pub location: String,
    pub description: String,
    pub url: Option<String>,
    pub protected: bool,
    pub followers_count: u32,
    pub friends_count: u32,
    pub listed_count: u32,
    pub created_at: String,
    pub favourites_count: u32,
    pub utc_offset: Option<i32>,
    pub time_zone: Option<String>,
    pub geo_enabled: bool,
    pub verified: bool,
    pub statuses_count: u32,
    pub lang: String,
    pub profile_background_color: String,
    pub profile_image_url_https: String,
    pub profile_banner_url: Option<String>,
    pub default_profile: bool,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct Entities {
    pub hashtags: Vec<Hashtag>,
    pub urls: Vec<Url>,
    pub user_mentions: Vec<UserMention>,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct Hashtag {
    pub text: String,
    pub indices: (u32, u32),
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct Url {
    pub url: String,
    pub expanded_url: String,
    pub display_url: String,
    pub indices: (u32, u32),
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct UserMention {
    pub screen_name: String,
    pub name: String,
    pub id: u64,
    pub id_str: String,
    pub indices: (u32, u32),
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct SearchMetadata {
    pub completed_in: f64,
    pub max_id: u64,
    pub max_id_str: String,
    pub next_results: String,
    pub query: String,
    pub refresh_url: String,
    pub count: u32,
    pub since_id: u64,
    pub since_id_str: String,
}

// ---------------------------------------------------------------------------
// citm_catalog.json
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Citm {
    pub area_names: BTreeMap<u64, String>,
    pub audience_sub_category_names: BTreeMap<u64, String>,
    pub block_names: BTreeMap<u64, String>,
    pub events: BTreeMap<u64, Event>,
    pub performances: Vec<Performance>,
    pub seat_category_names: BTreeMap<u64, String>,
    pub sub_topic_names: BTreeMap<u64, String>,
    pub subject_names: BTreeMap<u64, String>,
    pub topic_names: BTreeMap<u64, String>,
    pub topic_sub_topics: BTreeMap<u64, Vec<u64>>,
    pub venue_names: BTreeMap<String, String>,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub description: Option<String>,
    pub id: u64,
    pub logo: Option<String>,
    pub name: String,
    pub sub_topic_ids: Vec<u64>,
    pub subject_code: Option<String>,
    pub subtitle: Option<String>,
    pub topic_ids: Vec<u64>,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Performance {
    pub event_id: u64,
    pub id: u64,
    pub logo: Option<String>,
    pub name: Option<String>,
    pub prices: Vec<Price>,
    pub seat_categories: Vec<SeatCategory>,
    pub seat_map_image: Option<String>,
    pub start: u64,
    pub venue_code: String,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    pub amount: u64,
    pub audience_sub_category_id: u64,
    pub seat_category_id: u64,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeatCategory {
    pub areas: Vec<Area>,
    pub seat_category_id: u64,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    pub area_id: u64,
    pub block_ids: Vec<u64>,
}

// ---------------------------------------------------------------------------
// canada.json
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct Canada {
    #[serde(rename = "type")]
    pub kind: String,
    pub features: Vec<Feature>,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct Feature {
    #[serde(rename = "type")]
    pub kind: String,
    pub properties: BTreeMap<String, String>,
    pub geometry: Geometry,
}

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct Geometry {
    #[serde(rename = "type")]
    pub kind: String,
    pub coordinates: Vec<Vec<(f64, f64)>>,
}

// ---------------------------------------------------------------------------
// Loading
// ---------------------------------------------------------------------------

/// FNV-1a of a value's `Debug` text: equal for equal values.
fn digest(value: &impl std::fmt::Debug) -> u64 {
    let text = format!("{value:?}");
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Deserialize `text` with `krate`, as `T`.
fn with<T: serde::de::DeserializeOwned>(krate: &str, text: &str) -> Result<T, String> {
    match krate {
        "forgo_lib_json" => forgo_lib_json::from_str(text).map_err(|e| e.to_string()),
        "forgo_lib_json (from a document)" => {
            let doc = forgo_lib_json::Document::parse(text).map_err(|e| e.to_string())?;
            forgo_lib_json::from_document(&doc).map_err(|e| e.to_string())
        }
        "serde_json" => serde_json::from_str(text).map_err(|e| e.to_string()),
        "simd-json" => {
            let mut bytes = text.as_bytes().to_vec();
            simd_json::serde::from_slice(&mut bytes).map_err(|e| e.to_string())
        }
        "sonic-rs" => sonic_rs::from_str(text).map_err(|e| e.to_string()),
        other => Err(format!("no loader {other}")),
    }
}

/// Load `input`'s `text` into its type with `krate`: with `check`, a
/// digest of every value (to compare crates); else a cheap number.
pub fn load(krate: &str, input: &str, text: &str, check: bool) -> Result<u64, String> {
    match input {
        "twitter.json" => {
            let t: Twitter = with(krate, text)?;
            Ok(if check {
                digest(&t)
            } else {
                t.statuses.len() as u64
            })
        }
        "citm_catalog.json" => {
            let c: Citm = with(krate, text)?;
            Ok(if check {
                digest(&c)
            } else {
                c.performances.len() as u64
            })
        }
        "canada.json" => {
            let c: Canada = with(krate, text)?;
            Ok(if check {
                digest(&c)
            } else {
                c.features.len() as u64
            })
        }
        other => Err(format!("no typed input {other}")),
    }
}

/// The value of `input`, as the type of its typed load (for writing).
pub enum Typed {
    Twitter(Twitter),
    Citm(Citm),
    Canada(Canada),
}

/// `input` read into its type with serde_json.
pub fn value(input: &str) -> Result<Typed, String> {
    let text = crate::input_text(input)?;
    Ok(match input {
        "twitter.json" => Typed::Twitter(with("serde_json", &text)?),
        "citm_catalog.json" => Typed::Citm(with("serde_json", &text)?),
        "canada.json" => Typed::Canada(with("serde_json", &text)?),
        other => return Err(format!("no typed input {other}")),
    })
}
