//! A rule over what an application measures of itself: how a measure is
//! reckoned, over how long, and on which side of a number it is a problem.

const MIN_MINUTES: u32 = 5;
const MAX_MINUTES: u32 = 1440;
const MAX_MEASURE: usize = 100;
const MAX_VALUE: usize = 64;

/// As it is said in an action, and kept in the declarations.
pub fn is_rule(words: &[&str]) -> bool {
    match words {
        ["share", part, "of", whole, window, side, bound] => {
            is_measure(part) && is_measure(whole) && is_bounded(window, side, bound)
        }
        ["rate" | "average" | "maximum", measure, window, side, bound] => {
            is_measure(measure) && is_bounded(window, side, bound)
        }
        _ => false,
    }
}

/// What can be drawn: a measure as a rule reckons it, or a share of the host, and
/// the hours it covers.
pub fn is_drawing(is_host: bool, words: &[&str]) -> bool {
    let Some((hours, what)) = words.split_last() else {
        return false;
    };
    let is_right = match what {
        ["cpu" | "memory" | "disk"] => is_host,
        _ => !is_host && is_rule(&[what, &["above", "0"]].concat()),
    };
    is_right && matches!(*hours, "1h" | "6h" | "24h" | "168h")
}

fn is_bounded(window: &str, side: &str, bound: &str) -> bool {
    let minutes = window.strip_suffix('m').filter(|m| !m.starts_with('0'));
    let is_window = minutes
        .filter(|m| m.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|m| m.parse().ok())
        .is_some_and(|m: u32| (MIN_MINUTES..=MAX_MINUTES).contains(&m));
    is_window && matches!(side, "above" | "below") && is_number(bound)
}

fn is_number(text: &str) -> bool {
    let (whole, part) = text.split_once('.').unwrap_or((text, "0"));
    let is_digits =
        |t: &str, most| (1..=most).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit());
    is_digits(whole, 12) && is_digits(part, 3) && (whole == "0" || !whole.starts_with('0'))
}

/// The name of a measure, and the value one of its labels has: `asked{code=5*}`.
fn is_measure(text: &str) -> bool {
    let (name, label) = match text.strip_suffix('}').map(|t| t.split_once('{')) {
        None => (text, None),
        Some(None) => return false,
        Some(Some((name, label))) => (name, Some(label)),
    };
    is_word(name, b"_:") && label.is_none_or(is_label)
}

fn is_label(text: &str) -> bool {
    let Some((name, value)) = text.split_once('=') else {
        return false;
    };
    let value = value.strip_suffix('*').unwrap_or(value);
    is_word(name, b"_")
        && (1..=MAX_VALUE).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_./-".contains(&b))
}

fn is_word(text: &str, others: &[u8]) -> bool {
    text.len() <= MAX_MEASURE
        && text
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic() || others.contains(&b))
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || others.contains(&b))
}

#[cfg(test)]
mod tests {
    use super::{is_drawing, is_rule};

    #[test]
    fn a_drawing_says_what_and_over_how_long() {
        let says = |is_host, text: &str| is_drawing(is_host, &text.split(' ').collect::<Vec<_>>());
        assert!(says(true, "cpu 24h"));
        assert!(says(false, "rate orders 5m 1h"));
        assert!(says(false, "share a{code=5*} of a 5m 168h"));
        for (is_host, text) in [
            (false, "cpu 24h"),
            (true, "rate orders 5m 1h"),
            (false, "rate orders 5m 2h"),
            (false, "rate orders 5m"),
            (false, "rate orders 5m above 1h"),
            (true, "load 1h"),
            (true, "1h"),
            (true, ""),
        ] {
            assert!(!says(is_host, text), "{text}");
        }
    }

    fn says(text: &str) -> bool {
        is_rule(&text.split(' ').collect::<Vec<_>>())
    }

    #[test]
    fn only_a_measure_a_window_and_a_bound_make_a_rule() {
        for right in [
            "share asked_total{code=5*} of asked_total 5m above 2.5",
            "rate orders_total 60m below 1",
            "average queue:size 5m above 0",
            "maximum seconds{path=/a.b-c} 1440m above 999999999999.999",
        ] {
            assert!(says(right), "{right}");
        }
        for wrong in [
            "rate orders_total 4m above 1",
            "rate orders_total 1441m above 1",
            "rate orders_total 05m above 1",
            "rate orders_total 5 above 1",
            "rate orders_total 5m over 1",
            "rate orders_total 5m above -1",
            "rate orders_total 5m above 1.",
            "rate orders_total 5m above 1e9",
            "rate orders_total 5m above 01",
            "share a 5m above 1",
            "rate a of b 5m above 1",
            "rate 9a 5m above 1",
            "rate a{b} 5m above 1",
            "rate a{b=} 5m above 1",
            "rate a{b=*} 5m above 1",
            "rate a{b=c\"} 5m above 1",
            "rate a{b=c,d=e} 5m above 1",
            "rate a} 5m above 1",
            "rate a) 5m above 1",
            "rate $(id) 5m above 1",
            "median a 5m above 1",
            "",
        ] {
            assert!(!says(wrong), "{wrong}");
        }
    }
}
