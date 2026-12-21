#![doc = include_str!("../README.md")]
#![expect(clippy::test_attr_in_doctest, reason = "the README shows a whole test")]
#![forbid(unsafe_code, clippy::disallowed_methods, clippy::disallowed_types)]

use core::ops::ControlFlow;
use ephyra::{Gen, GenExt, Source};
use openchaos::Plan;

/// Generates fault plans for this many hosts, with openchaos's shrinker.
///
/// Combine it with a generator of your own and call [`Plan::check`] in the property.
#[must_use]
pub fn plans(hosts: usize) -> impl Gen<Value = Plan> {
    let any = move |g: &mut Source| Plan::random(g.int(..), hosts);
    any.with_shrink(
        |plan: &Plan, visit: &mut dyn FnMut(Plan) -> ControlFlow<()>| {
            plan.smaller().into_iter().try_for_each(visit)
        },
    )
    .with_mutate(move |plan: &Plan, g: &mut Source| {
        let mut plan = plan.clone();
        plan.seed = g.int(..);
        if !plan.faults.is_empty() {
            let replaced = g.index(plan.faults.len());
            plan.faults.remove(replaced);
        }
        plan.faults.extend(any(g).faults.into_iter().next());
        plan
    })
}
