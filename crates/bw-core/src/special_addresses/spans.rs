//! Inclusive runs of address bits within one family: merging and cutting.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Span {
    pub first: u128,
    pub last: u128,
}

/// Sorted, with overlapping and touching spans joined.
pub(super) fn merged(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort();
    let mut joined: Vec<Span> = Vec::with_capacity(spans.len());
    for span in spans {
        match joined.last_mut() {
            Some(previous) if span.first <= previous.last.saturating_add(1) => {
                previous.last = previous.last.max(span.last);
            }
            _ => joined.push(span),
        }
    }
    joined
}

/// `spans` with every address in `holes` taken out; `holes` sorted.
pub(super) fn without(spans: Vec<Span>, holes: &[Span]) -> Vec<Span> {
    spans.into_iter().flat_map(|span| cut(span, holes)).collect()
}

fn cut(span: Span, holes: &[Span]) -> Vec<Span> {
    let mut pieces = Vec::new();
    let mut start = span.first;
    let overlapping = holes
        .iter()
        .filter(|hole| hole.first <= span.last && hole.last >= span.first);
    for hole in overlapping {
        if hole.first > start {
            pieces.push(Span {
                first: start,
                last: hole.first - 1,
            });
        }
        let Some(next) = hole.last.checked_add(1) else {
            return pieces;
        };
        start = start.max(next);
    }
    if start <= span.last {
        pieces.push(Span {
            first: start,
            last: span.last,
        });
    }
    pieces
}
