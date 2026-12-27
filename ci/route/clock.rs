pub(super) fn utc(input: &str) -> Option<u64> {
    let b: &[u8; 20] = input.as_bytes().try_into().ok()?;
    if [b[4], b[7], b[10], b[13], b[16], b[19]] != *b"--T::Z" {
        return None;
    }
    let digits = |bytes: &[u8]| {
        bytes.iter().try_fold(0u64, |n, &d| {
            d.is_ascii_digit().then(|| n * 10 + u64::from(d - b'0'))
        })
    };
    let year = digits(&b[..4])?;
    let month = digits(&b[5..7])?;
    let day = digits(&b[8..10])?;
    let hour = digits(&b[11..13])?;
    let minute = digits(&b[14..16])?;
    let second = digits(&b[17..19])?;
    if year < 1970 || !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let feb = 28 + u64::from(leap);
    let months = [31, feb, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let index = month as usize - 1;
    if !(1..=months[index]).contains(&day) {
        return None;
    }
    let leaps = |y: u64| y / 4 - y / 100 + y / 400;
    let prior = (year - 1970) * 365 + leaps(year - 1) - leaps(1969);
    let days = prior + months[..index].iter().sum::<u64>() + day - 1;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

#[cfg(test)]
mod tests {
    use super::utc;

    #[test]
    fn epoch_and_range() {
        assert_eq!(utc("1969-12-31T23:59:59Z"), None);
        assert_eq!(utc("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(utc("2038-01-19T03:14:08Z"), Some(2_147_483_648));
        assert_eq!(utc("9999-12-31T23:59:59Z"), Some(253_402_300_799));
        assert_eq!(utc("10000-01-01T00:00:00Z"), None);
    }

    #[test]
    fn gregorian_leap_days() {
        assert_eq!(utc("2000-02-29T00:00:00Z"), Some(951_782_400));
        assert_eq!(utc("2024-02-29T12:34:56Z"), Some(1_709_210_096));
        assert_eq!(utc("2100-02-29T00:00:00Z"), None);
        assert_eq!(utc("2100-03-01T00:00:00Z"), Some(4_107_542_400));
    }

    #[test]
    fn rejects_invalid_dates_times_and_wire_forms() {
        for input in [
            "2024-00-01T00:00:00Z",
            "2024-13-01T00:00:00Z",
            "2024-01-00T00:00:00Z",
            "2024-04-31T00:00:00Z",
            "2023-02-29T00:00:00Z",
            "2024-01-01T24:00:00Z",
            "2024-01-01T00:60:00Z",
            "2024-01-01T00:00:60Z",
            "2024-01-01 00:00:00Z",
            "2024-01-01T00:00:00z",
            "2024-01-01T00:00:00.0Z",
            "2024-01-01T00:00:00Z\n",
            "2024-01-01T00:00:00",
            "2024-01-01T00:+1:00Z",
            "20é-01-01T00:00:00Z",
        ] {
            assert_eq!(utc(input), None, "{input:?}");
        }
    }
}
