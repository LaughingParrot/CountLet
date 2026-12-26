//! How long something rests.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "Value", try_from = "Value")]
pub enum Pause {
    /// UTC in milliseconds.
    Until(i64),
    /// Until CountLet starts again.
    Restart,
}

const RESTART: &str = "restart";

impl Pause {
    pub fn lasts(self, wall: i64) -> bool {
        wall < self.end()
    }

    /// The moment it ends, as far as a clock can tell.
    pub fn end(self) -> i64 {
        match self {
            Pause::Until(end) => end,
            Pause::Restart => i64::MAX,
        }
    }
}

/// Earlier versions wrote only the moment, as a number.
impl From<Pause> for Value {
    fn from(p: Pause) -> Value {
        match p {
            Pause::Until(end) => end.into(),
            Pause::Restart => RESTART.into(),
        }
    }
}

impl TryFrom<Value> for Pause {
    type Error = &'static str;

    fn try_from(v: Value) -> Result<Self, Self::Error> {
        match v.as_i64() {
            Some(end) => Ok(Pause::Until(end)),
            None if v == RESTART => Ok(Pause::Restart),
            None => Err("no pause"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_settings_keep_their_time() {
        let read = |text: &str| serde_json::from_str::<Option<Pause>>(text).ok();
        assert_eq!(read("1700000000000"), Some(Some(Pause::Until(1_700_000_000_000))));
        assert_eq!((read("null"), read("\"restart\""), read("\"x\"")), (Some(None), Some(Some(Pause::Restart)), None));
        for p in [Pause::Until(-5), Pause::Restart] {
            assert_eq!(serde_json::from_str::<Pause>(&serde_json::to_string(&p).unwrap()).unwrap(), p);
        }
    }

    #[test]
    fn how_long_it_lasts() {
        assert!(Pause::Until(5).lasts(4) && !Pause::Until(5).lasts(5) && Pause::Restart.lasts(i64::MAX - 1));
    }
}
