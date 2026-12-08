/// The SQL `LIMIT` for a page of `first` rows plus the one look-ahead row
/// that decides `has_next_page`. Clamps at `i64::MAX`, which is the correct
/// meaning for a limit: no page can hold more rows than that.
pub(crate) fn limit_plus_one(first: usize) -> i64 {
    i64::try_from(first).unwrap_or(i64::MAX).saturating_add(1)
}

#[cfg(test)]
mod tests {
    use super::limit_plus_one;

    #[test]
    fn adds_the_look_ahead_row() {
        assert_eq!(limit_plus_one(0), 1);
        assert_eq!(limit_plus_one(50), 51);
    }

    #[test]
    fn clamps_at_i64_max() {
        assert_eq!(limit_plus_one(usize::MAX), i64::MAX);
    }
}
