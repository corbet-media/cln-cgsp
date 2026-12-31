//! `cdst` tone integration via `cgs-tone`, plus print heading/text transform helpers.

use std::collections::{BTreeMap, BTreeSet};

use cgs::descriptions::{EntryView, MadeNotFollowed, Uses};
use cgs_tone::{ExampleWordsRef, FieldInput, HeadingCase, Tone, ToneSetting, WordSwap};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Resolved `cdst` tone guidance carried into `PrintPlan`, `settings`, and `p.tone.*` checks.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToneGuidance {
    pub entry: Option<String>,
    pub language_tag: Option<String>,
    pub prefer_words: Vec<WordSwap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading_case: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    #[serde(skip)]
    pub spec: Tone,
}

pub fn resolve_tone(
    entries: &BTreeMap<String, EntryView>,
    uses: Option<&Uses>,
    order_language: Option<&str>,
    used_fields: &mut BTreeMap<String, Vec<String>>,
    not_followed: &mut Vec<MadeNotFollowed>,
) -> ToneGuidance {
    let mut out = ToneGuidance::default();
    let Some(entry) = entries.get("tone") else {
        return out;
    };
    let cat = entry.category.as_str();
    out.entry = Some(entry.resolved.clone());
    for w in &entry.words {
        if !w.text.trim().is_empty() {
            out.words.push(w.text.clone());
        }
    }

    let followed_tone = uses.and_then(|u| u.category.get("tone"));
    let read = cgs_tone::Tone::read(
        entry
            .fields
            .iter()
            .filter(|f| followed_tone.is_some_and(|m| m.contains_key(f.id.as_str())))
            .map(|f| FieldInput {
                id: &f.id,
                value: f.value.as_ref(),
                example: f.example.as_ref().map(|ex| ExampleWordsRef {
                    id: &ex.id,
                    level: &ex.level,
                    note: &ex.note,
                }),
            }),
    );

    let mut used_set: BTreeSet<String> = read.used_fields.into_iter().collect();
    for nf in read.not_followed {
        not_followed.push(MadeNotFollowed {
            category: cat.to_owned(),
            field: nf.field,
            value: nf.value,
            reason: nf.reason,
        });
    }

    let mut spec = read.tone;
    if let Some(ToneSetting::Value(HeadingCase::Custom(raw))) = &spec.heading_case {
        let bad = raw.clone();
        used_set.remove("heading-case");
        spec.heading_case = None;
        not_followed.push(MadeNotFollowed {
            category: cat.to_owned(),
            field: "heading-case".to_owned(),
            value: Value::String(bad),
            reason: "expected sentence, title-ap, title-chicago, or upper".to_owned(),
        });
    }

    // Only report `not_followed` when `order.language` actually differs from `tone.language-tag` or overrides an example.
    if let Some(ord_lang) = order_language
        && let Some(tag_setting) = &spec.language_tag
    {
        let same = match tag_setting {
            ToneSetting::Value(tag) => ord_lang.eq_ignore_ascii_case(tag),
            ToneSetting::Example(_) => false,
        };
        if !same {
            used_set.remove("language-tag");
            let overridden_val = match spec.language_tag.take() {
                Some(ToneSetting::Value(tag)) => Value::String(tag),
                Some(ToneSetting::Example(ex)) => Value::String(ex.id),
                None => Value::Null,
            };
            not_followed.push(MadeNotFollowed {
                category: cat.to_owned(),
                field: "language-tag".to_owned(),
                value: overridden_val,
                reason: "overridden by order.language".to_owned(),
            });
        }
    }

    if let Some(ToneSetting::Value(tag)) = &spec.language_tag {
        out.language_tag = Some(tag.clone());
    }
    if let Some(ToneSetting::Value(swaps)) = &spec.prefer_words {
        out.prefer_words = swaps.clone();
    }
    if let Some(ToneSetting::Value(hc)) = &spec.heading_case {
        out.heading_case = Some(hc.label().to_owned());
    }

    out.spec = spec;
    if !used_set.is_empty() {
        used_fields.insert(cat.to_owned(), used_set.into_iter().collect());
    }
    out
}

/// Applies `prefer-words` swaps on whole-word boundaries case-insensitively, skipping spans that
/// already match `prefer`.
pub fn apply_prefer_words(text: &str, swaps: &[WordSwap]) -> String {
    let mut out = text.to_owned();
    for swap in swaps {
        if swap.avoid.is_empty() {
            continue;
        }
        out = replace_whole_word_ci(&out, &swap.avoid, &swap.prefer);
    }
    out
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

fn whole_word_matches_ci(haystack: &str, needle: &str) -> Vec<(usize, usize)> {
    let n_lower = needle.to_lowercase();
    let n_chars = needle.chars().count();
    if n_chars == 0 {
        return Vec::new();
    }
    let mut hits = Vec::new();
    let mut i = 0usize;
    while i < haystack.len() {
        let rest = &haystack[i..];
        let mut iter = rest.char_indices();
        let mut take_end = None;
        for step in 0..n_chars {
            if let Some((off, ch)) = iter.next() {
                if step + 1 == n_chars {
                    take_end = Some(i + off + ch.len_utf8());
                }
            } else {
                break;
            }
        }
        if let Some(end) = take_end
            && haystack[i..end].to_lowercase() == n_lower
        {
            let left_ok = haystack[..i]
                .chars()
                .next_back()
                .is_none_or(|c| !is_word_char(c));
            let right_ok = haystack[end..]
                .chars()
                .next()
                .is_none_or(|c| !is_word_char(c));
            if left_ok && right_ok {
                hits.push((i, end));
                i = end;
                continue;
            }
        }
        i += rest.chars().next().map_or(1, char::len_utf8);
    }
    hits
}

fn replace_whole_word_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    let hits = whole_word_matches_ci(haystack, needle);
    if hits.is_empty() {
        return haystack.to_owned();
    }
    let rep_hits = if needle.eq_ignore_ascii_case(replacement) {
        Vec::new()
    } else {
        whole_word_matches_ci(haystack, replacement)
    };
    let mut out = String::with_capacity(haystack.len());
    let mut cursor = 0usize;
    for (s, e) in hits {
        if rep_hits.iter().any(|&(rs, re)| s >= rs && e <= re) {
            continue;
        }
        out.push_str(&haystack[cursor..s]);
        out.push_str(replacement);
        cursor = e;
    }
    out.push_str(&haystack[cursor..]);
    out
}

const AP_MINOR: [&str; 20] = [
    "a", "an", "and", "as", "at", "but", "by", "for", "in", "nor", "of", "on", "or", "per", "so",
    "the", "to", "up", "via", "yet",
];

const CHICAGO_MINOR: [&str; 28] = [
    "a", "an", "and", "as", "at", "but", "by", "for", "from", "in", "into", "near", "nor", "of",
    "off", "on", "onto", "or", "over", "per", "so", "the", "through", "to", "under", "up", "upon",
    "with",
];

/// Formats a heading string according to `cdst.heading-case`.
pub fn format_heading(text: &str, heading_case: &str) -> String {
    if heading_case == "upper" {
        return text.to_uppercase();
    }
    // Headings written wholly in ALL CAPS (with >= 2 letters) have no mixed-case signal, so
    // normalize to lowercase before applying sentence or title rules.
    let alpha_count = text.chars().filter(|c| c.is_alphabetic()).count();
    let all_caps = alpha_count >= 2 && text.chars().all(|c| !c.is_lowercase());
    let normalized = if all_caps {
        text.to_lowercase()
    } else {
        text.to_owned()
    };
    match heading_case {
        "title-ap" => to_title_case(&normalized, &AP_MINOR, true),
        "title-chicago" => to_title_case(&normalized, &CHICAGO_MINOR, false),
        _ => to_sentence_case(&normalized),
    }
}

fn to_sentence_case(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return String::new();
    }
    words
        .iter()
        .enumerate()
        .map(|(idx, word)| {
            let core_upper = word
                .chars()
                .filter(|c| c.is_alphabetic())
                .collect::<Vec<_>>();
            let is_acronym = core_upper.len() >= 2 && core_upper.iter().all(|c| c.is_uppercase());
            if is_acronym {
                (*word).to_owned()
            } else if idx == 0 {
                capitalize_word(word)
            } else {
                word.to_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn to_title_case(text: &str, minor: &[&str], ap_4_letter_rule: bool) -> String {
    let raw_words: Vec<&str> = text.split_whitespace().collect();
    if raw_words.is_empty() {
        return String::new();
    }
    let last_idx = raw_words.len() - 1;
    let mut after_sep = true;
    raw_words
        .iter()
        .enumerate()
        .map(|(idx, word)| {
            let core = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '-');
            let lower = core.to_ascii_lowercase();
            let is_edge = idx == 0 || idx == last_idx || after_sep;
            let is_minor = !is_edge
                && minor.contains(&lower.as_str())
                && (!ap_4_letter_rule || core.chars().count() < 4);
            after_sep = word.ends_with(':')
                || word.ends_with('—')
                || word.ends_with('–')
                || word.ends_with('/');
            if is_minor {
                word.to_lowercase()
            } else {
                capitalize_word(word)
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn capitalize_word(word: &str) -> String {
    let alpha: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
    if alpha.len() >= 2 && alpha.iter().all(|c| c.is_uppercase()) {
        return word.to_owned();
    }
    let lower = word.to_lowercase();
    let mut chars = lower.chars();
    match chars.next() {
        Some(first) => {
            let mut s = first.to_uppercase().to_string();
            s.push_str(chars.as_str());
            s
        }
        None => String::new(),
    }
}
