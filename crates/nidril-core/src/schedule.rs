//! A daily run is named after its local day, so it happens once a day whatever
//! the clock or the scheduler does.

use std::collections::BTreeSet;

#[derive(Debug, Default)]
pub struct Daily {
    /// Days already run; kept across restarts.
    pub done: BTreeSet<u64>,
}

impl Daily {
    /// `offset` is the zone's difference with UTC at `utc`, in seconds. `at` is
    /// the local time of day wanted, in seconds after midnight.
    pub fn due(&mut self, utc: u64, offset: i64, at: u64) -> bool {
        let local = utc.saturating_add_signed(offset);
        let day = local / 86_400;
        local % 86_400 >= at && self.done.insert(day)
    }
}
