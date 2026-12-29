use std::borrow::Cow;

use super::*;

fn run(input: &str) -> String {
    Tasc::default()
        .transform(input.into(), None)
        .unwrap()
        .into_owned()
}

#[test]
fn latin_letters_with_modifiers_lose_them() {
    let cases = [
        // Portuguese, French, Spanish, German, Nordic, Central European.
        (
            "Ação, coração, avô, São Paulo",
            "Acao, coracao, avo, Sao Paulo",
        ),
        ("crème brûlée à la française", "creme brulee a la francaise"),
        ("niño, pingüino, ¿qué?", "nino, pinguino, ¿que?"),
        ("Über Größe", "Uber Grosse"),
        ("Ørsted, Ålesund, Åsa", "Orsted, Alesund, Asa"),
        (
            "Łódź, Đorđe, Dvořák, Şişli, İstanbul",
            "Lodz, Dorde, Dvorak, Sisli, Istanbul",
        ),
        ("ħ ŧ ƀ ŀ ı ȷ ƒ ǿ", "h t b l i j f o"),
        ("ÁÉÍÓÚÂÊÔÃÕÇ", "AEIOUAEOAOC"),
    ];
    for (input, expected) in cases {
        assert_eq!(run(input), expected, "{input}");
    }
}

#[test]
fn latin_ligatures_are_expanded() {
    assert_eq!(run("æ Æ œ Œ ǽ Ǣ ß ẞ ĳ Ĳ"), "ae AE oe OE ae AE ss SS ij IJ");
    assert_eq!(run("ﬁ ﬂ ﬀ ﬃ ﬄ ﬆ ſ"), "fi fl ff ffi ffl st s");
    assert_eq!(run("Ǆ ǅ ǆ Ǉ ǈ ǉ"), "DZ Dz dz LJ Lj lj");
    // A capital ligature gives two capitals.
    assert_eq!(run("Æble, Œuvre"), "AEble, OEuvre");
}

#[test]
fn combining_marks_after_latin_letters_are_removed() {
    assert_eq!(run("e\u{301}"), "e");
    assert_eq!(run("a\u{301}\u{323}b"), "ab");
    assert_eq!(run("Ca\u{327}a"), "Caa");
    // After a replaced letter too: ø + acute.
    assert_eq!(run("\u{f8}\u{301}"), "o");
    // A mark at the start or after something that is not a Latin letter stays.
    assert_eq!(run("\u{301}a"), "\u{301}a");
    assert_eq!(run("1\u{301} -\u{301}"), "1\u{301} -\u{301}");
}

#[test]
fn other_scripts_and_their_marks_are_left_as_they_are() {
    for text in [
        "Ἀθῆναι",
        "α\u{301}",
        "Москва́",
        "日本語",
        "한국어",
        "ภาษาไทย",
        "हिन्दी",
        "مَرحَبًا",
        "שָׁלוֹם",
        "👩🏽‍💻🇧🇷",
        "€ © ™ “quotes” – … ½ ² Ａ",
        "ð þ ŋ ʒ ə ɐ ᴀ ᵃ",
    ] {
        assert_eq!(run(text), text, "{text}");
    }
    // Mixed: only the Latin letters change.
    assert_eq!(run("José (Ἰωσήφ) — 日本"), "Jose (Ἰωσήφ) — 日本");
}

#[test]
fn unchanged_text_keeps_its_ownership() {
    for text in ["", "plain ASCII\r\n\0", "日本 ð", "€"] {
        let result = Tasc::default()
            .transform(Cow::Borrowed(text), None)
            .unwrap();
        assert!(matches!(result, Cow::Borrowed(_)), "{text:?}");
    }
    let changed = Tasc::default().transform(Cow::Borrowed("é"), None).unwrap();
    assert!(matches!(changed, Cow::Owned(_)));
}

#[test]
fn idempotent() {
    let text = "Ação e\u{301} æ ß Ἀθῆναι 日本 ð";
    assert_eq!(run(&run(text)), run(text));
}

#[test]
fn table_is_sorted_unique_and_maps_to_ascii_letters() {
    let entries = table::TABLE;
    for pair in entries.windows(2) {
        assert!(pair[0].0 < pair[1].0, "{:?} before {:?}", pair[0], pair[1]);
    }
    for (character, letters) in entries {
        assert!(!character.is_ascii(), "{character:?}");
        assert!(
            !letters.is_empty() && letters.bytes().all(|b| b.is_ascii_alphabetic()),
            "{character:?} -> {letters:?}"
        );
    }
}

/// The table is a contract: entries are added, never changed. These are pinned.
#[test]
fn pinned_entries() {
    for (character, letters) in [
        ('á', "a"),
        ('Ç', "C"),
        ('ü', "u"),
        ('ø', "o"),
        ('Ł', "L"),
        ('đ', "d"),
        ('ı', "i"),
        ('æ', "ae"),
        ('Œ', "OE"),
        ('ß', "ss"),
        ('ẞ', "SS"),
        ('ǅ', "Dz"),
        ('ﬁ', "fi"),
        ('ſ', "s"),
        ('ǽ', "ae"),
    ] {
        assert_eq!(replacement(character), Some(letters), "{character}");
    }
    for untouched in ['ð', 'þ', 'ŋ', 'ʒ', 'ə', 'ᴀ', 'Ａ', 'α', '€'] {
        assert_eq!(replacement(untouched), None, "{untouched}");
    }
    assert_eq!(table::UNICODE_VERSION, "15.1.0");
}

#[test]
fn takes_no_parameters() {
    let mut token = Tasc::default();
    assert!(token.set_params(&[]).is_ok());
    assert!(
        token
            .set_params(&[TextForgeParamTypes::String("x".into())])
            .is_err()
    );
    assert_eq!(token.to_textforge_line(), "tasc;\n");
    assert_eq!(token.get_string_repr(), "tasc");
}

#[test]
fn works_in_a_pipeline_and_inside_sections() {
    use crate::api::processor::{TextForgeProcessor, TextForgeProcessorMethods};
    use crate::text::reader::read_from_text;
    let mut processor = TextForgeProcessor::new();
    let id = processor.add_transform(vec![read_from_text("onln 1 apply tasc;").unwrap()]);
    assert_eq!(
        processor.process_all(&id, "Ação\nAção\nAção").unwrap(),
        "Ação\nAcao\nAção"
    );
}

#[cfg(feature = "bytecode")]
#[test]
fn bytecode_has_the_opcode_and_no_parameters() {
    let token = Tasc::default();
    assert_eq!(token.get_opcode(), 0x5b);
    let bytes = token.to_bytecode().unwrap();
    let total = u64::from_be_bytes(bytes[0..8].try_into().unwrap());
    assert_eq!(total as usize, bytes.len() - 8);
    assert_eq!(u32::from_be_bytes(bytes[8..12].try_into().unwrap()), 0x5b);
    assert_eq!(bytes[12], 0);
}
