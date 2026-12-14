//! How the panel lays out the cores. What the host is asked and what its
//! answers say is the monitor core's (`shellrs-monitor`).

/// How many of the per-core bars fit on a row `width` wide, at the
/// interface's `rem`: bars are 0.375 rem with 0.125 rem between.
pub fn bars_per_row(width: f32, rem: f32) -> usize {
    let (bar, gap) = (0.375 * rem, 0.125 * rem);
    // Layout rounds; half a pixel to spare keeps a bar that fits exactly.
    (((width + gap + 0.5) / (bar + gap)).floor() as usize).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_of_the_usual_width_holds_twenty_three_cores() {
        // The column beside the gauge in the default 320 px sidebar.
        assert_eq!(bars_per_row(184., 16.), 23);
        assert_eq!(bars_per_row(183.9, 16.), 23);
        assert_eq!(bars_per_row(400., 16.), 50);
        assert_eq!(bars_per_row(0., 16.), 1);
    }
}
