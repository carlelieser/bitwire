//! A step as a failure lists it: jobs by the order the model made them
//! (`j0`), and removals by the order the model learned of them (`u0`).

use super::oracle::Oracle;
use super::steps::Step;
use super::world::World;

pub fn step(world: &World, oracle: &Oracle, step: &Step) -> String {
    named(world, oracle, format!("{step:?}"))
}

/// `text` with every job and removal by its short name.
pub fn named(world: &World, oracle: &Oracle, mut text: String) -> String {
    for (index, (id, _)) in world.made().iter().enumerate() {
        for form in [format!("{id:?}"), id.to_string()] {
            text = text.replace(&form, &format!("j{index}"));
        }
    }
    for (index, id) in oracle.undos.ids().iter().enumerate() {
        for form in [format!("{id:?}"), id.to_string()] {
            text = text.replace(&form, &format!("u{index}"));
        }
    }
    text
}

/// The legend of the job names, with their links.
pub fn jobs(world: &World) -> String {
    let made = world.made();
    let named = made
        .iter()
        .enumerate()
        .map(|(index, (id, link))| format!("j{index}={id} {link}"));
    named.collect::<Vec<_>>().join(", ")
}
