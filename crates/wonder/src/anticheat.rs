//! The anti-cheat pool (`anti_cheat/pool.txt`): Gutenberg books peesoML never trains on.
//! The list is compiled in, so `wonder fetch` skips them and `wonder learn` refuses any data
//! directory that holds one, whatever files are on disk.

use std::collections::HashSet;
use std::sync::OnceLock;

const POOL: &str = include_str!("../../../anti_cheat/pool.txt");

pub fn pool_ids() -> &'static HashSet<u32> {
    static IDS: OnceLock<HashSet<u32>> = OnceLock::new();
    IDS.get_or_init(|| POOL.lines().filter_map(|l| l.trim().parse().ok()).collect())
}

pub fn is_pool(id: u32) -> bool {
    pool_ids().contains(&id)
}

#[cfg(test)]
mod tests {
    #[test]
    fn pool_has_at_least_40_books() {
        assert!(super::pool_ids().len() >= 40);
    }

    #[test]
    fn learning_refuses_pool_books() {
        let pool = *super::pool_ids().iter().next().unwrap();
        let err = crate::sequence::train::refuse_pool(&[1, pool]).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(crate::sequence::train::refuse_pool(&[1, 2, 3]).is_ok());
    }
}
