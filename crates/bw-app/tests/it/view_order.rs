use bw_app::views::order::{Order, SPLIT};
use fastrand::Rng;

const SEED: u64 = 7;

#[test]
fn blocks_keep_the_order_a_sorted_vec_keeps() {
    let mut rng = Rng::with_seed(SEED);
    let mut order = Order::from_sorted((0..SPLIT as u32 * 2).map(|value| value * 4).collect());
    let mut expected: Vec<u32> = order.range(0, usize::MAX).into_iter().copied().collect();
    for round in 0..15_000 {
        let is_growing = (round / 3_000) % 2 == 0;
        if is_growing || expected.is_empty() {
            let value = rng.u32(..SPLIT as u32 * 16);
            match expected.binary_search(&value) {
                Err(at) => {
                    assert_eq!(order.index_of(&value, Ord::cmp), None, "find {value}");
                    assert_eq!(order.insert(value, &value, Ord::cmp), at, "insert {value}");
                    expected.insert(at, value);
                }
                Ok(at) => assert_eq!(order.index_of(&value, Ord::cmp), Some(at), "find {value}"),
            }
        } else {
            let at = rng.usize(..expected.len());
            let value = expected.remove(at);
            assert_eq!(order.remove(&value, Ord::cmp), Some(at), "remove {value}");
            assert_eq!(order.remove(&value, Ord::cmp), None, "remove {value} again");
        }
        assert_eq!(order.len(), expected.len());
    }
    assert_eq!(order.len(), expected.len());
    let offset = expected.len() / 3;
    let all: Vec<u32> = order.range(0, usize::MAX).into_iter().copied().collect();
    assert_eq!(all, expected);
    let part: Vec<u32> = order.range(offset, 700).into_iter().copied().collect();
    assert_eq!(part, expected[offset..(offset + 700).min(expected.len())]);
}

#[test]
fn lookup_by_a_probe_of_another_type_orders_by_the_probe() {
    struct Probe(u32);

    let mut order = Order::from_sorted(vec![1, 3, 5]);
    assert_eq!(
        order.index_of(&Probe(2), |stored, sought| stored.cmp(&sought.0)),
        None
    );
    assert_eq!(
        order.insert(2, &Probe(2), |stored, sought| stored.cmp(&sought.0)),
        1
    );
    assert_eq!(
        order.index_of(&Probe(2), |stored, sought| stored.cmp(&sought.0)),
        Some(1)
    );
    assert_eq!(
        order.remove(&Probe(2), |stored, sought| stored.cmp(&sought.0)),
        Some(1)
    );
    assert_eq!(
        order
            .range(0, usize::MAX)
            .into_iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![1, 3, 5]
    );
}
