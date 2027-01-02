pub const fn answer() -> u64 {
    42
}

#[cfg(test)]
mod tests {
    #[test]
    fn answer_is_correct() {
        assert_eq!(super::answer(), 42);
    }
}
