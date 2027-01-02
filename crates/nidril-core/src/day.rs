//! Days counted from 1970, and their date in the calendar everyone uses.

const SECONDS: u64 = 24 * 3600;

pub fn of(seconds: u64) -> u64 {
    seconds / SECONDS
}

fn months(year: u64) -> [u64; 12] {
    let is_leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let february = 28 + u64::from(is_leap);
    [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
}

/// `2027-01-31`, and nothing that only looks like a date.
pub fn read(text: &str) -> Option<u64> {
    let is_shaped = text.len() == 10
        && text.bytes().enumerate().all(|(at, b)| match at {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        });
    if !is_shaped {
        return None;
    }
    let number = |range: std::ops::Range<usize>| text[range].parse::<u64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let lengths = months(year);
    let before = usize::try_from(month).ok()?.checked_sub(1)?;
    if year < 1970 || !(1..=*lengths.get(before)?).contains(&day) {
        return None;
    }
    let years: u64 = (1970..year)
        .map(|year| months(year).iter().sum::<u64>())
        .sum();
    Some(years + lengths[..before].iter().sum::<u64>() + day - 1)
}

pub fn date(day: u64) -> String {
    let (mut year, mut month, mut left) = (1970, 1, day);
    loop {
        for length in months(year) {
            if left < length {
                return format!("{year:04}-{month:02}-{:02}", left + 1);
            }
            left -= length;
            month += 1;
        }
        (year, month) = (year + 1, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_goes_both_ways() {
        assert_eq!(read("1970-01-01"), Some(0));
        assert_eq!(read("2027-01-02"), Some(1_798_848_000 / SECONDS));
        for day in (0..40_000).step_by(13) {
            assert_eq!(read(&date(day)), Some(day));
        }
        assert_eq!(date(read("2028-02-29").unwrap() + 1), "2028-03-01");
    }

    #[test]
    fn what_is_no_date_is_refused() {
        for wrong in [
            "",
            "2027-02-29",
            "2100-02-29",
            "2027-13-01",
            "2027-00-10",
            "2027-01-00",
            "2027-04-31",
            "1969-12-31",
            "2027-1-01",
            "27-01-01",
            "2027-01-01 ",
            "2027/01/01",
            "+027-01-01",
            "é27-01-01",
        ] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }
}
