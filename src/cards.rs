//! Review cards: a question the user missed, asked again at growing intervals
//! until it sticks. The agent asks and grades; the binary only keeps the dates.

use anyhow::{bail, Context, Result};
use jiff::{civil::Date, ToSpan};

use crate::memory::{Memory, MemoryType};
use crate::store;

/// Days until the next review after 0, 1, 2, … passes in a row. Passing the
/// last one retires the card into archive/.
const INTERVALS: [i64; 5] = [1, 3, 7, 21, 60];

fn today() -> Date {
    jiff::Zoned::now().date()
}

fn due_in(step: usize) -> Date {
    let days = INTERVALS[step.min(INTERVALS.len() - 1)];
    today().saturating_add(days.days())
}

/// Schedule a new card for tomorrow.
pub fn schedule(mem: &mut Memory) {
    mem.step = 0;
    mem.due = Some(due_in(0));
}

/// Cards due today or earlier across every project, oldest first. What the
/// user has not understood yet does not depend on the open repository.
pub fn due() -> Result<Vec<Memory>> {
    let now = today();
    let mut cards: Vec<Memory> = store::load_all()?
        .into_iter()
        .filter(|m| m.mtype == MemoryType::Card && m.due.is_none_or(|d| d <= now))
        .collect();
    cards.sort_by(|a, b| a.due.cmp(&b.due).then_with(|| a.id.cmp(&b.id)));
    Ok(cards)
}

/// Record an answer and return what happens to the card next.
pub fn answer(id: &str, passed: bool) -> Result<String> {
    let mut card = store::find_by_id(id)?.with_context(|| format!("no memory with id '{id}'"))?;
    if card.mtype != MemoryType::Card {
        bail!("'{id}' is a {}, not a card", card.mtype.as_str());
    }
    // A repeated command must not skip a step.
    if let Some(due) = card.due.filter(|d| passed && *d > today()) {
        return Ok(format!("{id}: not due until {due} — unchanged"));
    }
    if passed && card.step + 1 >= INTERVALS.len() {
        store::archive(id)?;
        return Ok(format!("{id}: learned — archived"));
    }
    card.step = if passed { card.step + 1 } else { 0 };
    let due = due_in(card.step);
    card.due = Some(due);
    store::write_schedule(&card)?;
    Ok(format!("{id}: next review {due}"))
}
