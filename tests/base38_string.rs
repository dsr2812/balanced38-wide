//! Tests for the compact `libb38`-style base-38 string.

use wide_b38::{Base38ParseError, WideBalanced38};

fn parse(s: &str) -> Result<WideBalanced38, Base38ParseError> {
    WideBalanced38::try_from_base38_str(s)
}

fn alphabet_digit(digit: u8) -> char {
    match digit {
        0..=9 => char::from(b'0' + digit),
        10..=35 => char::from(b'a' + (digit - 10)),
        36 => '_',
        37 => '~',
        _ => unreachable!(),
    }
}

#[test]
fn documented_examples() {
    assert_eq!(WideBalanced38::zero().to_base38_string().unwrap(), "0");
    assert_eq!(
        WideBalanced38::from_i128(15).to_base38_string().unwrap(),
        "+f"
    );
    assert_eq!(
        WideBalanced38::from_i128(-7).to_base38_string().unwrap(),
        "-7"
    );
    assert_eq!(
        WideBalanced38::from_i128(38).to_base38_string().unwrap(),
        "+10"
    );
    assert_eq!(
        WideBalanced38::from_i128(-38).to_base38_string().unwrap(),
        "-10"
    );
    assert_eq!(
        WideBalanced38::from_i128(19).to_base38_string().unwrap(),
        "+j"
    );
    assert_eq!(
        WideBalanced38::from_i128(-19).to_base38_string().unwrap(),
        "-j"
    );
}

#[test]
fn full_alphabet_round_trip() {
    for digit in 0..=37u8 {
        let x = WideBalanced38::from_i128(i128::from(digit));
        let text = x.to_base38_string().unwrap();
        let expected = if digit == 0 {
            "0".to_string()
        } else {
            format!("+{}", alphabet_digit(digit))
        };
        assert_eq!(text, expected, "compact spelling of {digit}");
        assert_eq!(parse(&text).unwrap(), x, "parse {text}");
    }
}

#[test]
fn round_trip_small_i128() {
    for value in -10_000i128..=10_000 {
        let x = WideBalanced38::from_i128(value);
        let text = x.to_base38_string().unwrap();
        let y = parse(&text).unwrap();
        assert_eq!(x, y, "round trip {value} via {text}");
        assert_eq!(text, y.to_base38_string().unwrap());
    }
}

#[test]
fn round_trip_constructed_wide() {
    let digits: Vec<i8> = (0..200)
        .map(|index| match index % 5 {
            0 => 19,
            1 => -18,
            2 => 0,
            3 => 7,
            _ => -7,
        })
        .collect();
    let x = WideBalanced38::try_from_digits(digits).unwrap();
    let text = x.to_base38_string().unwrap();
    assert_eq!(text.starts_with('-'), x.is_negative());
    assert!(text[1..]
        .chars()
        .all(|ch| ch.is_ascii_digit() || ('a'..='z').contains(&ch) || ch == '_' || ch == '~'));
    let y = parse(&text).unwrap();
    assert_eq!(x, y);
    assert_eq!(text, y.to_base38_string().unwrap());
}

#[test]
fn parse_examples() {
    assert!(parse("0").unwrap().is_zero());
    assert_eq!(parse("+1").unwrap(), WideBalanced38::from_i128(1));
    assert_eq!(parse("+k").unwrap(), WideBalanced38::from_i128(20));
    assert_eq!(parse("+~").unwrap(), WideBalanced38::from_i128(37));
    assert_eq!(parse("+_").unwrap(), WideBalanced38::from_i128(36));
    assert_eq!(parse("+10").unwrap(), WideBalanced38::from_i128(38));
    assert_eq!(parse("-j").unwrap(), WideBalanced38::from_i128(-19));
    assert_eq!(parse("-f").unwrap(), WideBalanced38::from_i128(-15));
}

#[test]
fn parse_rejects_malformed_input() {
    assert_eq!(parse(""), Err(Base38ParseError::Empty));
    assert_eq!(parse("+"), Err(Base38ParseError::EmptyDigits));
    assert_eq!(parse("-"), Err(Base38ParseError::EmptyDigits));
    assert_eq!(parse("1"), Err(Base38ParseError::MissingSign));
    assert_eq!(parse("00"), Err(Base38ParseError::MissingSign));
    assert_eq!(parse("0 "), Err(Base38ParseError::MissingSign));
    assert_eq!(parse(" +1"), Err(Base38ParseError::MissingSign));
    assert_eq!(parse("~"), Err(Base38ParseError::MissingSign));
    assert_eq!(parse("+0"), Err(Base38ParseError::LeadingZero));
    assert_eq!(parse("-0"), Err(Base38ParseError::LeadingZero));
    assert_eq!(parse("+01"), Err(Base38ParseError::LeadingZero));
    assert_eq!(
        parse("+A"),
        Err(Base38ParseError::InvalidCharacter { index: 0, ch: 'A' })
    );
    assert_eq!(
        parse("+1A"),
        Err(Base38ParseError::InvalidCharacter { index: 1, ch: 'A' })
    );
    assert_eq!(
        parse("+1 "),
        Err(Base38ParseError::InvalidCharacter { index: 1, ch: ' ' })
    );
    assert_eq!(
        parse("+-1"),
        Err(Base38ParseError::InvalidCharacter { index: 0, ch: '-' })
    );
}

#[test]
fn parse_error_display_is_informative() {
    assert!(Base38ParseError::Empty.to_string().contains("empty"));
    assert!(Base38ParseError::MissingSign.to_string().contains('+'));
    assert!(Base38ParseError::EmptyDigits.to_string().contains("digits"));
    assert!(Base38ParseError::LeadingZero.to_string().contains("zero"));
    assert!(Base38ParseError::InvalidCharacter { index: 2, ch: 'A' }
        .to_string()
        .contains("'A'"));
}

#[test]
fn compact_and_bracket_values_agree() {
    for value in [-12345i128, -38, -19, -1, 0, 1, 19, 20, 38, 12345] {
        let x = WideBalanced38::from_i128(value);
        let compact = x.to_base38_string().unwrap();
        let bracket = x.to_string();
        assert_eq!(parse(&compact).unwrap(), x);
        assert_eq!(bracket.parse::<WideBalanced38>().unwrap(), x);
    }
}
