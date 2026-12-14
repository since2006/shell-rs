//! How hard a resource is worked: what its colour says.

/// Green, orange or red, in every app alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Normal,
    /// From 70%.
    High,
    /// From 90%: shown with a warning sign too, not by colour alone.
    Critical,
}

impl Level {
    pub fn of(percent: f64) -> Self {
        if percent >= 90. {
            Level::Critical
        } else if percent >= 70. {
            Level::High
        } else {
            Level::Normal
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_goes_high_at_seventy_and_critical_at_ninety() {
        assert_eq!(Level::of(0.), Level::Normal);
        assert_eq!(Level::of(69.9), Level::Normal);
        assert_eq!(Level::of(70.), Level::High);
        assert_eq!(Level::of(89.9), Level::High);
        assert_eq!(Level::of(90.), Level::Critical);
        assert_eq!(Level::of(250.), Level::Critical);
    }
}
