//! Shared pure statistics for the counting built-in watchers.
//!
//! When several counting built-ins are scheduled, one pass over the text
//! computes every count they need, instead of one pass each. A built-in is
//! recognized when it is registered by name (the CLI `--watch` and the
//! portable `Observers::set_builtin`) or as the exact function item of
//! [`default_watchers`] (`set_watcher("words", default_watchers::word_count)`).
//! Closures and function pointers stay opaque: they run as written.
use super::default_watchers;
use std::any::TypeId;

const CHARACTERS: u16 = 1;
const WORDS: u16 = 1 << 1;
const LINES: u16 = 1 << 2;
const WHITESPACE: u16 = 1 << 3;
const DIGITS: u16 = 1 << 4;
const LETTERS: u16 = 1 << 5;
const UPPERCASE: u16 = 1 << 6;
const LOWERCASE: u16 = 1 << 7;

/// A counting built-in watcher whose value comes from [`Statistics`].
///
/// ```
/// use textforge::watchers::{WatcherList, default_watchers, ExecutionWindows};
/// let mut list = WatcherList::new();
/// list.set_watcher("words", default_watchers::word_count);
/// list.schedule_watcher("words", ExecutionWindows::All)?;
/// # Ok::<(), textforge::errors::TextForgeError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SharedMetric {
    Characters,
    Words,
    Lines,
    CharacterDelta,
    WordDelta,
    Whitespace,
    Digits,
    Letters,
    Uppercase,
    Lowercase,
}

fn type_of<T: 'static>(_: T) -> TypeId {
    TypeId::of::<T>()
}

impl SharedMetric {
    /// The metric of an exact built-in function item; `None` for anything else.
    pub(super) fn identify<F: 'static>() -> Option<Self> {
        let kind = TypeId::of::<F>();
        [
            (
                type_of(default_watchers::current_len_chars),
                Self::Characters,
            ),
            (type_of(default_watchers::word_count), Self::Words),
            (type_of(default_watchers::line_count), Self::Lines),
            (type_of(default_watchers::char_delta), Self::CharacterDelta),
            (type_of(default_watchers::word_count_delta), Self::WordDelta),
            (
                type_of(default_watchers::whitespace_count),
                Self::Whitespace,
            ),
            (type_of(default_watchers::digit_count), Self::Digits),
            (type_of(default_watchers::alpha_count), Self::Letters),
            (type_of(default_watchers::uppercase_count), Self::Uppercase),
            (type_of(default_watchers::lowercase_count), Self::Lowercase),
        ]
        .into_iter()
        .find(|(id, _)| *id == kind)
        .map(|(_, metric)| metric)
    }

    /// The metric of the built-in registered as `name` (see
    /// [`default_watchers::BUILTINS`]); `None` for built-ins that are not counts.
    pub(super) fn from_builtin(name: &str) -> Option<Self> {
        Some(match name {
            "current_len_chars" => Self::Characters,
            "word_count" => Self::Words,
            "line_count" => Self::Lines,
            "char_delta" => Self::CharacterDelta,
            "word_count_delta" => Self::WordDelta,
            "whitespace_count" => Self::Whitespace,
            "digit_count" => Self::Digits,
            "alpha_count" => Self::Letters,
            "uppercase_count" => Self::Uppercase,
            "lowercase_count" => Self::Lowercase,
            _ => return None,
        })
    }

    /// The counts of the current text this metric reads.
    pub(super) fn current_mask(self) -> u16 {
        match self {
            Self::Characters | Self::CharacterDelta => CHARACTERS,
            Self::Words | Self::WordDelta => WORDS,
            Self::Lines => LINES,
            Self::Whitespace => WHITESPACE,
            Self::Digits => DIGITS,
            Self::Letters => LETTERS,
            Self::Uppercase => UPPERCASE,
            Self::Lowercase => LOWERCASE,
        }
    }

    /// The counts of the previous text this metric reads.
    pub(super) fn before_mask(self) -> u16 {
        match self {
            Self::CharacterDelta => CHARACTERS,
            Self::WordDelta => WORDS,
            _ => 0,
        }
    }

    pub(super) fn evaluate(self, current: &Statistics, before: &Statistics) -> String {
        let delta = |now: usize, then: usize| (now as i64 - then as i64).to_string();
        match self {
            Self::Characters => current.characters.to_string(),
            Self::Words => current.words.to_string(),
            Self::Lines => current.lines.to_string(),
            Self::CharacterDelta => delta(current.characters, before.characters),
            Self::WordDelta => delta(current.words, before.words),
            Self::Whitespace => current.whitespace.to_string(),
            Self::Digits => current.digits.to_string(),
            Self::Letters => current.letters.to_string(),
            Self::Uppercase => current.uppercase.to_string(),
            Self::Lowercase => current.lowercase.to_string(),
        }
    }
}

/// Per-step counts, computed in one pass for every metric that asks for them.
///
/// Words follow `split_whitespace` (as the word instructions and `<<words>>`);
/// lines follow `docs/lines.md` (as `__LINES__`, the line instructions and
/// `<<lines>>`).
///
/// ```
/// use textforge::watchers::{WatcherList, default_watchers, ExecutionWindows, WatcherContext};
/// let mut list = WatcherList::new();
/// list.set_watcher("words", default_watchers::word_count);
/// list.set_watcher("chars", default_watchers::current_len_chars);
/// list.schedule_watcher("words", ExecutionWindows::All)?;
/// list.schedule_watcher("chars", ExecutionWindows::All)?;
/// list.run_watchers(WatcherContext::new("é 🦀", "", None::<&str>, "null"))?;
/// # Ok::<(), textforge::errors::TextForgeError>(())
/// ```
#[derive(Default, Debug)]
pub(super) struct Statistics {
    characters: usize,
    words: usize,
    lines: usize,
    whitespace: usize,
    digits: usize,
    letters: usize,
    uppercase: usize,
    lowercase: usize,
}

impl Statistics {
    pub(super) fn compute(text: &str, mask: u16) -> Self {
        let mut counts = Self::default();
        if mask & LINES != 0 {
            counts.lines = crate::context::builtins::count_lines(text);
        }
        let per_character = mask & !LINES;
        if per_character == 0 {
            return counts;
        }
        if per_character == CHARACTERS {
            counts.characters = text.chars().count();
            return counts;
        }
        if per_character == WORDS {
            counts.words = text.split_whitespace().count();
            return counts;
        }
        let mut in_word = false;
        for character in text.chars() {
            counts.characters += 1;
            let whitespace = character.is_whitespace();
            counts.words += usize::from(!whitespace && !in_word);
            in_word = !whitespace;
            if per_character & !(CHARACTERS | WORDS) == 0 {
                continue;
            }
            counts.whitespace += usize::from(whitespace);
            counts.digits += usize::from(per_character & DIGITS != 0 && character.is_numeric());
            if per_character & (LETTERS | UPPERCASE | LOWERCASE) != 0 && character.is_alphabetic() {
                counts.letters += 1;
                counts.uppercase += usize::from(character.is_uppercase());
                counts.lowercase += usize::from(character.is_lowercase());
            } else if per_character & (UPPERCASE | LOWERCASE) != 0 {
                // A few non-alphabetic characters have case (Ⓐ, ⅰ).
                counts.uppercase += usize::from(character.is_uppercase());
                counts.lowercase += usize::from(character.is_lowercase());
            }
        }
        counts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXTS: [&str; 12] = [
        "",
        "x",
        "\n",
        "\r",
        "\r\n",
        "a\r\nb\n",
        " \t\u{b}\u{c}\r\n",
        "é 👩🏽‍💻 🇧🇷",
        "a\u{85}b\u{a0}c\u{2028}d\u{3000}",
        "\n\nlast",
        "Ab9 Ⓐⅰ ٣ ǅ",
        "a\rb\rc",
    ];

    #[test]
    fn fused_counts_match_the_definitions_for_all_requested_combinations() {
        for text in TEXTS {
            for mask in 1..=u16::MAX >> 8 {
                let counts = Statistics::compute(text, mask);
                let expect = |bit: u16, got: usize, want: usize, what: &str| {
                    if mask & bit != 0 {
                        assert_eq!(got, want, "{what} of {text:?} with mask {mask:#b}");
                    }
                };
                expect(
                    CHARACTERS,
                    counts.characters,
                    text.chars().count(),
                    "characters",
                );
                expect(
                    WORDS,
                    counts.words,
                    text.split_whitespace().count(),
                    "words",
                );
                expect(
                    LINES,
                    counts.lines,
                    crate::utils::lines::lines(text).count(),
                    "lines",
                );
                let count = |f: fn(&char) -> bool| text.chars().filter(f).count();
                expect(
                    WHITESPACE,
                    counts.whitespace,
                    count(|c| c.is_whitespace()),
                    "whitespace",
                );
                expect(DIGITS, counts.digits, count(|c| c.is_numeric()), "digits");
                expect(
                    LETTERS,
                    counts.letters,
                    count(|c| c.is_alphabetic()),
                    "letters",
                );
                expect(
                    UPPERCASE,
                    counts.uppercase,
                    count(|c| c.is_uppercase()),
                    "uppercase",
                );
                expect(
                    LOWERCASE,
                    counts.lowercase,
                    count(|c| c.is_lowercase()),
                    "lowercase",
                );
            }
        }
    }

    #[test]
    fn function_pointers_and_custom_closures_are_not_treated_as_builtins() {
        fn identify<F: 'static>(_: F) -> Option<SharedMetric> {
            SharedMetric::identify::<F>()
        }
        assert_eq!(
            identify(default_watchers::word_count),
            Some(SharedMetric::Words)
        );
        let pointer: fn(super::super::WatcherContext) -> String = default_watchers::word_count;
        assert_eq!(identify(pointer), None);
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let captured = std::sync::Arc::clone(&calls);
        let custom = move |context| {
            captured.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            default_watchers::word_count(context)
        };
        assert_eq!(identify(custom), None);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[test]
    fn every_counting_builtin_is_shared_by_name_and_by_function() {
        for (name, callback) in default_watchers::BUILTINS {
            let by_name = SharedMetric::from_builtin(name);
            let context = super::super::WatcherContext::new("Ab 1\nc", "x", None::<&str>, "n");
            if let Some(metric) = by_name {
                let current = Statistics::compute("Ab 1\nc", metric.current_mask());
                let before = Statistics::compute("x", metric.before_mask());
                assert_eq!(
                    metric.evaluate(&current, &before),
                    callback(context),
                    "{name}"
                );
            }
        }
        // Every metric has a built-in name.
        for name in [
            "current_len_chars",
            "word_count",
            "line_count",
            "char_delta",
            "word_count_delta",
            "whitespace_count",
            "digit_count",
            "alpha_count",
            "uppercase_count",
            "lowercase_count",
        ] {
            assert!(SharedMetric::from_builtin(name).is_some(), "{name}");
        }
    }
}
