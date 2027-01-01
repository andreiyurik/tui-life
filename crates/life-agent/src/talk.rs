use std::hash::{BuildHasher, RandomState};

pub fn new_request() -> String {
    format!("{:016x}", RandomState::new().hash_one(std::time::SystemTime::now()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn no_two_requests_share_a_name() {
        let names: BTreeSet<String> = (0..10_000).map(|_| new_request()).collect();
        assert_eq!(names.len(), 10_000);
    }
}
