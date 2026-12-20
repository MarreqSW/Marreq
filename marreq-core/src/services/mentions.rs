// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! `@username` mentions in comment bodies.
//!
//! A mention is `@` followed by a username (`[A-Za-z0-9_-]`, 3–50 characters, with
//! no hyphen at either end: the same rule user validation applies). Hyphens that
//! end the run are punctuation, so `@bob-` mentions `bob`. The `@` must start the
//! text or follow a character that is neither a word character nor `@`, so e-mail
//! addresses such as `alice@example.com` are not mentions. The frontend mirrors
//! this rule in `frontend/src/utils/mentions.ts`.

const MIN_LEN: usize = 3;
const MAX_LEN: usize = 50;

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_username_char(c: char) -> bool {
    is_word(c) || c == '-'
}

/// Usernames mentioned in `body`, lower-cased and de-duplicated, in order of first
/// appearance.
pub fn extract_mentions(body: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut prev: Option<char> = None;
    for (i, c) in body.char_indices() {
        // Any letter before the `@`, ASCII or not, makes it part of a word.
        let boundary = prev.is_none_or(|p| !p.is_alphanumeric() && p != '_' && p != '@');
        if c == '@' && boundary {
            let start = i + 1;
            let run_end = body[start..]
                .find(|ch: char| !is_username_char(ch))
                .map_or(body.len(), |n| start + n);
            // A username starts and ends with a word character.
            let name = body[start..run_end].trim_end_matches('-');
            let end = start + name.len();
            let next = body[end..].chars().next();
            if name.starts_with(is_word)
                && (MIN_LEN..=MAX_LEN).contains(&name.len())
                && !next.is_some_and(char::is_alphanumeric)
            {
                let name = name.to_ascii_lowercase();
                if !found.contains(&name) {
                    found.push(name);
                }
            }
        }
        prev = Some(c);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::extract_mentions;

    #[test]
    fn finds_mentions_at_start_middle_and_end() {
        assert_eq!(
            extract_mentions("@bob please ask @carol, then @dave"),
            vec!["bob", "carol", "dave"]
        );
    }

    #[test]
    fn accepts_punctuation_around_mentions() {
        assert_eq!(
            extract_mentions("(@bob) @carol: @dave.\n@erin!"),
            vec!["bob", "carol", "dave", "erin"]
        );
    }

    #[test]
    fn ignores_email_addresses_and_double_at() {
        assert!(extract_mentions("mail alice@example.com or @@bob").is_empty());
    }

    #[test]
    fn ignores_too_short_and_too_long_names() {
        let long = format!("@{}", "a".repeat(51));
        assert!(extract_mentions(&format!("@ab @ {long}")).is_empty());
        assert_eq!(extract_mentions(&format!("@{}", "a".repeat(50))).len(), 1);
    }

    #[test]
    fn finds_hyphenated_usernames() {
        assert_eq!(
            extract_mentions("@ramon-valles, ask @siot-ramon-valles and @a-b"),
            vec!["ramon-valles", "siot-ramon-valles", "a-b"]
        );
    }

    #[test]
    fn trailing_hyphens_are_punctuation() {
        assert_eq!(
            extract_mentions("@bob- then @carol-- and (@ramon-valles-)"),
            vec!["bob", "carol", "ramon-valles"]
        );
    }

    #[test]
    fn ignores_leading_hyphen_and_hyphen_before_email() {
        assert!(extract_mentions("@-bob and mail ramon-valles@example.com").is_empty());
    }

    #[test]
    fn hyphen_counts_toward_length() {
        assert!(extract_mentions("@a-").is_empty());
        assert_eq!(extract_mentions("@a-b"), vec!["a-b"]);
        let long = format!("@{}-{}", "a".repeat(25), "b".repeat(25));
        assert!(extract_mentions(&long).is_empty());
    }

    #[test]
    fn deduplicates_case_insensitively() {
        assert_eq!(extract_mentions("@Bob @bob @BOB"), vec!["bob"]);
    }

    #[test]
    fn handles_non_ascii_text() {
        assert_eq!(
            extract_mentions("Gràcies @jordi — ñ@bob @añé"),
            vec!["jordi"]
        );
    }
}
