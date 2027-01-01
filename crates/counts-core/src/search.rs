/// Computes lowercase word initials for short-form matching (e.g. "Fresh Mart" -> "fm").
pub fn word_initials(name: &str) -> String {
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|tok| !tok.is_empty())
        .filter_map(|tok| tok.chars().next())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Returns `true` when `query` matches either the full `name`, explicit short-form `code`,
/// or computed word initials. Empty query matches everything.
pub fn matches_query(query: &str, name: &str, code: Option<&str>) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    let name_l = name.to_lowercase();
    let code_l = code.map(|c| c.trim().to_lowercase()).unwrap_or_default();
    let initials = word_initials(name);

    if (!code_l.is_empty() && code_l.contains(&q))
        || name_l.contains(&q)
        || initials.starts_with(&q)
    {
        return true;
    }

    // Multi-word token matching across combined code + name
    let tokens: Vec<&str> = q.split_whitespace().collect();
    if tokens.len() > 1 {
        let haystack = format!("{code_l} {name_l}");
        return tokens.iter().all(|t| haystack.contains(t));
    }
    false
}

/// Ranks match quality (lower is better) so exact short codes and prefixes always float to top.
pub fn rank_match(query: &str, name: &str, code: Option<&str>) -> u8 {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return 5;
    }
    let name_l = name.to_lowercase();
    let code_l = code.map(|c| c.trim().to_lowercase()).unwrap_or_default();
    let initials = word_initials(name);

    if !code_l.is_empty() && code_l == q {
        0
    } else if !code_l.is_empty() && code_l.starts_with(&q) {
        1
    } else if initials == q {
        2
    } else if name_l.starts_with(&q) {
        3
    } else if initials.starts_with(&q) {
        4
    } else {
        5
    }
}

/// Formats an item's display label with its short-form code prefix if present (e.g. "FM · Fresh Mart").
pub fn format_code_name(code: Option<&str>, name: &str) -> String {
    match code.map(str::trim).filter(|s| !s.is_empty()) {
        Some(c) => format!("{c} — {name}"),
        None => name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_name_short_code_and_initials() {
        assert!(matches_query("", "Fresh Mart", Some("FM")));
        assert!(matches_query("fm", "Fresh Mart", Some("FM")));
        assert!(matches_query("FM", "Fresh Mart", Some("fm")));
        assert!(matches_query("fresh", "Fresh Mart", Some("FM")));
        assert!(matches_query("rkp", "Ramesh Kumar Patil", None));
        assert!(matches_query("ramesh p", "Ramesh Kumar Patil", Some("RKP")));
        assert!(!matches_query("xyz", "Fresh Mart", Some("FM")));

        assert_eq!(rank_match("am", "Alphonso Mango", Some("AM")), 0);
        assert!(rank_match("am", "Alphonso Mango", Some("AM")) < rank_match("am", "Amrapali", None));
        assert_eq!(format_code_name(Some("AM"), "Alphonso Mango"), "AM — Alphonso Mango");
        assert_eq!(format_code_name(None, "Banana"), "Banana");
    }
}
