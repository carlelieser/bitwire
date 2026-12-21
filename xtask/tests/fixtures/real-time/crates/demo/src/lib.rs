pub fn seconds() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_wall_clock() {
        let now = std::time::SystemTime::now();
        assert!(super::seconds() > 0, "{now:?}");
    }
}
