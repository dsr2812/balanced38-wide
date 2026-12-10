//! Tests for the little-endian digit-vector `Display` / `FromStr` form.

use wide_b38::{ParseError, WideBalanced38};

#[test]
fn display_examples() {
    assert_eq!(WideBalanced38::zero().to_string(), "[]");
    assert_eq!(WideBalanced38::from_i128(1).to_string(), "[1]");
    assert_eq!(WideBalanced38::from_i128(19).to_string(), "[19]");
    assert_eq!(WideBalanced38::from_i128(20).to_string(), "[-18, 1]");
    assert_eq!(WideBalanced38::from_i128(38).to_string(), "[0, 1]");
    assert_eq!(WideBalanced38::from_i128(-1).to_string(), "[-1]");
    assert_eq!(WideBalanced38::from_i128(-19).to_string(), "[19, -1]");
}

#[test]
fn round_trip_small_i128() {
    for value in -10_000i128..=10_000 {
        let x = WideBalanced38::from_i128(value);
        let text = x.to_string();
        let y: WideBalanced38 = text.parse().unwrap();
        assert_eq!(x, y, "round trip {value} via {text}");
        assert_eq!(text, y.to_string(), "display is stable for {value}");
    }
}

#[test]
fn round_trip_constructed_wide() {
    let digits: Vec<i8> = (0..200)
        .map(|index| match index % 3 {
            0 => 19,
            1 => -18,
            _ => 0,
        })
        .collect();
    let x = WideBalanced38::try_from_digits(digits).unwrap();
    let text = x.to_string();
    let y: WideBalanced38 = text.parse().unwrap();
    assert_eq!(x, y);
    assert_eq!(text, y.to_string());
    assert!(text.starts_with('[') && text.ends_with(']'));
}

#[test]
fn parse_ignores_whitespace() {
    let parsed: WideBalanced38 = "  [ -18 , 1 ]  ".parse().unwrap();
    assert_eq!(parsed, WideBalanced38::from_i128(20));
    let empty: WideBalanced38 = " [ ] ".parse().unwrap();
    assert!(empty.is_zero());
}

#[test]
fn parse_trims_trailing_zero_digits() {
    assert_eq!(
        "[1, 0]".parse::<WideBalanced38>().unwrap(),
        WideBalanced38::from_i128(1)
    );
    assert!("[0]".parse::<WideBalanced38>().unwrap().is_zero());
    assert!("[0, 0, 0]".parse::<WideBalanced38>().unwrap().is_zero());
    assert_eq!(
        "[0, 1]".parse::<WideBalanced38>().unwrap(),
        WideBalanced38::from_i128(38)
    );
    assert_eq!(
        "[0, 0, 1]".parse::<WideBalanced38>().unwrap().as_digits(),
        &[0i8, 0, 1]
    );
}

#[test]
fn parse_rejects_malformed_input() {
    assert_eq!("".parse::<WideBalanced38>(), Err(ParseError::Empty));
    assert_eq!("   ".parse::<WideBalanced38>(), Err(ParseError::Empty));
    assert_eq!(
        "1".parse::<WideBalanced38>(),
        Err(ParseError::MissingOpenBracket)
    );
    assert_eq!(
        "[1".parse::<WideBalanced38>(),
        Err(ParseError::MissingCloseBracket)
    );
    assert_eq!(
        "[1] extra".parse::<WideBalanced38>(),
        Err(ParseError::MissingCloseBracket)
    );
    assert_eq!(
        "[1,]".parse::<WideBalanced38>(),
        Err(ParseError::EmptyDigit { index: 1 })
    );
    assert_eq!(
        "[,1]".parse::<WideBalanced38>(),
        Err(ParseError::EmptyDigit { index: 0 })
    );
    assert_eq!(
        "[1,,2]".parse::<WideBalanced38>(),
        Err(ParseError::EmptyDigit { index: 1 })
    );
    assert_eq!(
        "[a]".parse::<WideBalanced38>(),
        Err(ParseError::InvalidDigit { index: 0 })
    );
    assert_eq!(
        "[1 2]".parse::<WideBalanced38>(),
        Err(ParseError::InvalidDigit { index: 0 })
    );
}

#[test]
fn parse_rejects_out_of_range_digits() {
    assert_eq!(
        "[20]".parse::<WideBalanced38>(),
        Err(ParseError::DigitOutOfRange {
            index: 0,
            digit: 20
        })
    );
    assert_eq!(
        "[-19]".parse::<WideBalanced38>(),
        Err(ParseError::DigitOutOfRange {
            index: 0,
            digit: -19
        })
    );
    assert_eq!(
        "[1, 20, 3]".parse::<WideBalanced38>(),
        Err(ParseError::DigitOutOfRange {
            index: 1,
            digit: 20
        })
    );
}

#[test]
fn parse_error_display_is_informative() {
    assert!(ParseError::Empty.to_string().contains("empty"));
    assert!(ParseError::MissingOpenBracket.to_string().contains('['));
    assert!(ParseError::MissingCloseBracket.to_string().contains(']'));
    assert!(ParseError::EmptyDigit { index: 2 }
        .to_string()
        .contains('2'));
    assert!(ParseError::InvalidDigit { index: 1 }
        .to_string()
        .contains('1'));
    assert!(ParseError::DigitOutOfRange {
        index: 0,
        digit: 20
    }
    .to_string()
    .contains("20"));
}
