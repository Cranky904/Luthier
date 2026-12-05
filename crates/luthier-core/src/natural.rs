//! Natural ("human") ordering, so `Chapter 2` sorts before `Chapter 10`.

use std::cmp::Ordering;

pub fn compare(a: &str, b: &str) -> Ordering {
    let tiebreak = a.cmp(b);
    let mut a = a.chars().peekable();
    let mut b = b.chars().peekable();

    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return tiebreak,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let na = take_number(&mut a);
                let nb = take_number(&mut b);
                // Compare by length first (no leading-zero overflow issues), then lexically.
                let na_trim = na.trim_start_matches('0');
                let nb_trim = nb.trim_start_matches('0');
                let ord = na_trim
                    .len()
                    .cmp(&nb_trim.len())
                    .then_with(|| na_trim.cmp(nb_trim))
                    .then_with(|| na.len().cmp(&nb.len()));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                let ord = x.to_lowercase().cmp(y.to_lowercase());
                if ord != Ordering::Equal {
                    return ord;
                }
                a.next();
                b.next();
            }
        }
    }
}

fn take_number(it: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut s = String::new();
    while let Some(c) = it.peek().copied() {
        if c.is_ascii_digit() {
            s.push(c);
            it.next();
        } else {
            break;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_sort_numerically() {
        let mut v = vec!["Chapter 10", "Chapter 2", "chapter 1", "Arc"];
        v.sort_by(|a, b| compare(a, b));
        assert_eq!(v, ["Arc", "chapter 1", "Chapter 2", "Chapter 10"]);
    }
}
