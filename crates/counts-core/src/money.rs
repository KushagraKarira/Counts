use crate::CoreError;
use rust_decimal::Decimal;
use std::str::FromStr;

/// Parses a user-entered monetary string (commas and leading ₹/Rs allowed).
pub fn parse_amount(input: &str) -> Result<Decimal, CoreError> {
    let cleaned = input
        .trim()
        .replace(['₹', ',', ' '], "")
        .replace("Rs.", "")
        .replace("Rs", "")
        .replace("INR", "");

    if cleaned.is_empty() {
        return Err(CoreError::InvalidAmount(input.to_string()));
    }

    let val = Decimal::from_str(&cleaned)
        .map_err(|_| CoreError::InvalidAmount(input.to_string()))?;
    Ok(val.round_dp(2))
}

/// Formats a Decimal using Indian digit grouping (e.g. `12,34,567.89`) without a symbol.
pub fn format_inr_plain(amount: Decimal) -> String {
    let rounded = amount.round_dp(2);
    let negative = rounded.is_sign_negative() && !rounded.is_zero();
    let abs = rounded.abs();
    let raw = format!("{abs:.2}");
    let (int_part, frac_part) = raw.split_once('.').unwrap_or((&raw, "00"));

    let grouped = group_indian_digits(int_part);
    if negative {
        format!("-{grouped}.{frac_part}")
    } else {
        format!("{grouped}.{frac_part}")
    }
}

/// Formats a Decimal with the rupee sign (`₹ 12,34,567.89`).
pub fn format_inr(amount: Decimal) -> String {
    let rounded = amount.round_dp(2);
    if rounded.is_sign_negative() && !rounded.is_zero() {
        format!("-₹ {}", format_inr_plain(rounded.abs()))
    } else {
        format!("₹ {}", format_inr_plain(rounded))
    }
}

fn group_indian_digits(digits: &str) -> String {
    let len = digits.len();
    if len <= 3 {
        return digits.to_string();
    }
    let last_three = &digits[len - 3..];
    let mut rest = &digits[..len - 3];
    let mut groups = Vec::new();
    while rest.len() > 2 {
        groups.push(&rest[rest.len() - 2..]);
        rest = &rest[..rest.len() - 2];
    }
    if !rest.is_empty() {
        groups.push(rest);
    }
    groups.reverse();
    format!("{},{last_three}", groups.join(","))
}

/// Converts an INR amount into words using the Indian numbering system
/// (Thousand, Lakh, Crore) for printed bills and thermal slips.
pub fn amount_in_words_inr(amount: Decimal) -> String {
    let rounded = amount.abs().round_dp(2);
    let scaled = (rounded * Decimal::from(100))
        .round_dp(0)
        .to_string()
        .parse::<u128>()
        .unwrap_or(0);
    let rupees = scaled / 100;
    let paise = (scaled % 100) as u64;

    if rupees == 0 && paise == 0 {
        return "Rupees Zero Only".to_string();
    }

    let mut parts = Vec::new();
    if rupees > 0 {
        parts.push(format!("Rupees {}", number_to_words_indian(rupees)));
    }
    if paise > 0 {
        let p_words = number_to_words_indian(paise as u128);
        if rupees > 0 {
            parts.push(format!("and {p_words} Paise"));
        } else {
            parts.push(format!("{p_words} Paise"));
        }
    }
    parts.push("Only".to_string());
    parts.join(" ")
}

fn number_to_words_indian(mut n: u128) -> String {
    if n == 0 {
        return "Zero".to_string();
    }
    let mut out = Vec::new();

    let crore = n / 10_000_000;
    if crore > 0 {
        out.push(format!("{} Crore", number_to_words_indian(crore)));
        n %= 10_000_000;
    }

    let lakh = n / 100_000;
    if lakh > 0 {
        out.push(format!("{} Lakh", below_hundred(lakh as u64)));
        n %= 100_000;
    }

    let thousand = n / 1_000;
    if thousand > 0 {
        out.push(format!("{} Thousand", below_hundred(thousand as u64)));
        n %= 1_000;
    }

    let hundred = n / 100;
    if hundred > 0 {
        out.push(format!("{} Hundred", ONES[hundred as usize]));
        n %= 100;
    }

    if n > 0 {
        out.push(below_hundred(n as u64));
    }

    out.join(" ")
}

fn below_hundred(n: u64) -> String {
    if n < 20 {
        ONES[n as usize].to_string()
    } else {
        let t = TENS[(n / 10) as usize];
        let o = n % 10;
        if o == 0 {
            t.to_string()
        } else {
            format!("{t} {}", ONES[o as usize])
        }
    }
}

const ONES: [&str; 20] = [
    "",
    "One",
    "Two",
    "Three",
    "Four",
    "Five",
    "Six",
    "Seven",
    "Eight",
    "Nine",
    "Ten",
    "Eleven",
    "Twelve",
    "Thirteen",
    "Fourteen",
    "Fifteen",
    "Sixteen",
    "Seventeen",
    "Eighteen",
    "Nineteen",
];

const TENS: [&str; 10] = [
    "", "", "Twenty", "Thirty", "Forty", "Fifty", "Sixty", "Seventy", "Eighty", "Ninety",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_indian_grouping() {
        assert_eq!(format_inr_plain(Decimal::from_str("0").unwrap()), "0.00");
        assert_eq!(
            format_inr_plain(Decimal::from_str("950.5").unwrap()),
            "950.50"
        );
        assert_eq!(
            format_inr_plain(Decimal::from_str("12345.6").unwrap()),
            "12,345.60"
        );
        assert_eq!(
            format_inr_plain(Decimal::from_str("1234567.89").unwrap()),
            "12,34,567.89"
        );
        assert_eq!(
            format_inr(Decimal::from_str("-250000").unwrap()),
            "-₹ 2,50,000.00"
        );
    }

    #[test]
    fn parses_formatted_amounts() {
        assert_eq!(
            parse_amount("₹ 1,25,000.50").unwrap(),
            Decimal::from_str("125000.50").unwrap()
        );
        assert_eq!(
            parse_amount("Rs. 450").unwrap(),
            Decimal::from_str("450.00").unwrap()
        );
        assert!(parse_amount("abc").is_err());
    }

    #[test]
    fn converts_amount_to_indian_words() {
        assert_eq!(
            amount_in_words_inr(Decimal::from_str("125450.75").unwrap()),
            "Rupees One Lakh Twenty Five Thousand Four Hundred Fifty and Seventy Five Paise Only"
        );
        assert_eq!(
            amount_in_words_inr(Decimal::ZERO),
            "Rupees Zero Only"
        );
    }
}
