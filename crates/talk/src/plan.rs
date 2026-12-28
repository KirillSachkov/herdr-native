//! What is left of the person's plan with an agent.

use crate::{Time, item::is_false};
use serde::{Deserialize, Serialize};

/// Past the end of a limit before it is asked for again: clocks differ.
const LATER: Time = 1_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub limits: Vec<Limit>,
    /// When these were told. 0: never.
    pub at: Time,
    /// Why the last question got no answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Only present when the agent reports reset credits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets: Option<Resets>,
}

/// Public snapshot for one explicit confirmation. No account or credit IDs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resets {
    pub count: u32,
    pub until: Option<Time>,
    /// A one-use offer for the desktop. It is not the provider's idempotency key.
    pub offer: Option<[u8; 16]>,
    #[serde(default)]
    pub state: ResetState,
}

impl Resets {
    pub fn can_confirm(self) -> bool {
        self.offer.is_some()
            && !matches!(self.state, ResetState::Running | ResetState::Unverified)
            && (self.count > 0 || self.state == ResetState::Unknown)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResetState {
    #[default]
    Ready,
    Running,
    Unknown,
    Reset,
    AlreadyRedeemed,
    NothingToReset,
    NoCredit,
    Changed,
    /// The count is available but the service gave no usable account or credit ID.
    Unverified,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    pub span: Stretch,
    /// One of a single model stops that model only: it does not speak for the plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// In percent. More than 100 is possible.
    pub used: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets: Option<Time>,
    /// The agent does not say what it counts.
    #[serde(default, skip_serializing_if = "is_false")]
    pub vague: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stretch {
    #[default]
    Unknown,
    Hours(u64),
    Days(u64),
    Week,
}

impl Limit {
    pub fn left(&self) -> u8 {
        (100. - self.used).round().clamp(0., 100.) as u8
    }

    pub fn of_plan(&self) -> bool {
        self.model.is_none() && !self.vague
    }
}

impl Plan {
    /// Percent of the limit that runs out first. None: not known, which is not zero.
    pub fn left(&self) -> Option<u8> {
        let plan = self.limits.iter().filter(|l| l.of_plan());
        plan.map(Limit::left).min()
    }

    /// When a used-up limit is there again, of those not asked about since.
    fn returns(&self) -> Option<Time> {
        let spent = self.limits.iter().filter(|l| l.of_plan() && l.used >= 100.);
        spent
            .filter_map(|l| l.resets)
            .filter(|t| *t > self.at)
            .min()
    }
}

/// When the plans should be asked again by themselves: once a used-up limit
/// has come back.
pub fn returns<'a>(plans: impl IntoIterator<Item = &'a Plan>) -> Option<Time> {
    let all = plans.into_iter().filter_map(Plan::returns);
    all.min().map(|t| t + LATER)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(used: f64, resets: Option<Time>, model: Option<&str>) -> Limit {
        Limit {
            span: Stretch::Week,
            model: model.map(str::to_owned),
            used,
            resets,
            vague: false,
        }
    }

    fn plan(at: Time, limits: Vec<Limit>) -> Plan {
        Plan {
            limits,
            at,
            error: None,
            resets: None,
        }
    }

    #[test]
    fn the_tightest_limit_of_the_plan_speaks_for_it() {
        let own = limit(100., None, Some("Big"));
        let all = [limit(42.4, None, None), limit(91., None, None), own.clone()];
        assert_eq!(plan(1, all.to_vec()).left(), Some(9));
        assert_eq!(plan(1, vec![limit(130., None, None)]).left(), Some(0));
        assert_eq!(
            (plan(1, vec![own]).left(), Plan::default().left()),
            (None, None)
        );
    }

    #[test]
    fn only_a_used_up_plan_is_asked_for_again() {
        let models = limit(100., Some(150), Some("Big"));
        let mut one = plan(
            100,
            vec![
                limit(100., Some(100), None),
                models,
                limit(99., Some(500), None),
            ],
        );
        assert_eq!(returns([&one]), None);
        one.limits.push(limit(100., Some(60_000), None));
        assert_eq!(returns([&one]), Some(61_000));
        let other = plan(100, vec![limit(100., Some(500), None)]);
        assert_eq!(returns([&one, &other]), Some(1_500));
    }
}
