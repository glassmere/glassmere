//! `TreeModel` against the visible rows worked out from scratch: whatever is
//! opened and closed, in whatever order, every query answers as a plain walk
//! of the items does.

use glassmere_core::{Icon, ItemId, ListModel, TreeItem, TreeModel};
use glassmere_scene::Image;
use std::collections::{HashMap, HashSet};

/// The tree as the test knows it: the items as given, what is open and the
/// heights set, with nothing kept between two questions.
#[derive(Default)]
struct Plain {
    items: Vec<TreeItem>,
    open: HashSet<ItemId>,
    heights: HashMap<ItemId, f32>,
}

impl Plain {
    fn children(&self, parent: Option<ItemId>) -> impl Iterator<Item = &TreeItem> {
        self.items.iter().filter(move |item| item.parent == parent)
    }

    fn has_children(&self, id: ItemId) -> bool {
        self.children(Some(id)).next().is_some()
    }

    /// The visible rows, first to last, each with its depth.
    fn rows(&self) -> Vec<(&TreeItem, usize)> {
        fn walk<'a>(
            plain: &'a Plain,
            parent: Option<ItemId>,
            depth: usize,
            rows: &mut Vec<(&'a TreeItem, usize)>,
        ) {
            for item in plain.children(parent) {
                rows.push((item, depth));
                if plain.open.contains(&item.id) {
                    walk(plain, Some(item.id), depth + 1, rows);
                }
            }
        }
        let mut rows = Vec::new();
        walk(self, None, 0, &mut rows);
        rows
    }

    fn set_expanded(&mut self, id: ItemId, open: bool) -> bool {
        self.has_children(id)
            && if open {
                self.open.insert(id)
            } else {
                self.open.remove(&id)
            }
    }

    fn set_row_height(&mut self, id: ItemId, height: Option<f32>) {
        if self.items.iter().any(|item| item.id == id) {
            match height {
                Some(height) => self.heights.insert(id, height),
                None => self.heights.remove(&id),
            };
        }
    }
}

/// Every query of `model`, for every row and every item, against `plain`.
#[track_caller]
fn check(model: &TreeModel, plain: &Plain) {
    let rows = plain.rows();
    assert_eq!(model.len(), rows.len());
    assert_eq!(model.is_empty(), rows.is_empty());
    for (index, (item, depth)) in rows.iter().enumerate() {
        assert_eq!(model.item_id(index), item.id, "row {index}");
        assert_eq!(model.index_of(item.id), Some(index), "row {index}");
        assert_eq!(model.depth(index), *depth, "row {index}");
        assert_eq!(model.label(index), item.label, "row {index}");
        assert_eq!(model.icon(index), item.icon, "row {index}");
        let open = plain
            .has_children(item.id)
            .then(|| plain.open.contains(&item.id));
        assert_eq!(model.expanded(index), open, "row {index}");
    }
    for item in &plain.items {
        let shown = rows.iter().position(|(row, _)| row.id == item.id);
        assert_eq!(model.index_of(item.id), shown, "item {}", item.id.0);
        assert_eq!(model.parent(item.id), item.parent, "item {}", item.id.0);
        let found = model.item(item.id).expect("an item of the tree");
        assert_eq!(
            (found.id, found.parent, &found.label, &found.icon),
            (item.id, item.parent, &item.label, &item.icon)
        );
    }
    assert_eq!(model.index_of(STRANGER), None);
    assert_eq!(model.parent(STRANGER), None);
    assert!(model.item(STRANGER).is_none());
    match model.row_heights() {
        None => assert!(plain.heights.is_empty()),
        Some(heights) => {
            assert!(!plain.heights.is_empty());
            assert_eq!(heights.len(), rows.len());
            for (index, (item, _)) in rows.iter().enumerate() {
                // A height under 1 is kept by the model and not by the index.
                let height = plain.heights.get(&item.id).filter(|height| **height >= 1.0);
                assert_eq!(heights.get(index), height.copied(), "row {index}");
            }
        }
    }
}

/// An identity no tree here has.
const STRANGER: ItemId = ItemId(u64::MAX);

/// xorshift64*: the same numbers on every run for the same seed.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }
}

/// A forest of up to 80 items with the model built from it. `reach` is how
/// far back an item looks for its parent, so a small one makes deep chains
/// and a large one wide rows; the items are then shuffled, since a model
/// takes them in any order.
fn forest(random: &mut Random) -> (TreeModel, Plain) {
    let count = 1 + random.below(80);
    let reach = 1 + random.below(count);
    let icon = Icon::new(Image::from_rgba8(1, 1, vec![0, 0, 0, 255]).unwrap());
    let mut items: Vec<TreeItem> = Vec::new();
    for index in 0..count {
        let parent = (index > 0 && random.below(5) > 0)
            .then(|| items[index - 1 - random.below(index.min(reach))].id);
        items.push(TreeItem {
            id: ItemId(index as u64 * 7 + 3),
            parent,
            label: format!("Node {index}"),
            icon: (random.below(4) == 0).then(|| icon.clone()),
        });
    }
    for index in (1..count).rev() {
        items.swap(index, random.below(index + 1));
    }
    let model = TreeModel::new(items.clone()).unwrap();
    let plain = Plain {
        items,
        ..Plain::default()
    };
    (model, plain)
}

/// An item of the forest, or once in sixteen an identity it does not have.
fn pick(random: &mut Random, plain: &Plain) -> ItemId {
    if random.below(16) == 0 {
        STRANGER
    } else {
        plain.items[random.below(plain.items.len())].id
    }
}

const SEEDS: [u64; 4] = [
    0x9E37_79B9_7F4A_7C15,
    0x0123_4567_89AB_CDEF,
    0xDEAD_BEEF_CAFE_F00D,
    42,
];
const FORESTS: usize = 60;
const STEPS: usize = 150;

#[test]
fn random_toggles_keep_every_query_equal_to_a_plain_walk() {
    for seed in SEEDS {
        let mut random = Random(seed);
        for _ in 0..FORESTS {
            let (mut model, mut plain) = forest(&mut random);
            check(&model, &plain);
            for step in 0..STEPS {
                match random.below(10) {
                    0 => {
                        let ids: Vec<_> = (0..random.below(6))
                            .map(|_| pick(&mut random, &plain))
                            .collect();
                        let mut opened = false;
                        for id in &ids {
                            opened |= plain.set_expanded(*id, true);
                        }
                        assert_eq!(model.expand_many(ids), opened, "step {step}");
                    }
                    1 => {
                        let id = pick(&mut random, &plain);
                        let height = [None, Some(40.0), Some(64.5), Some(0.5)][random.below(4)];
                        model.set_row_height(id, height);
                        plain.set_row_height(id, height);
                    }
                    _ => {
                        let id = pick(&mut random, &plain);
                        let open = random.below(2) == 0;
                        assert_eq!(
                            model.set_expanded(id, open),
                            plain.set_expanded(id, open),
                            "step {step}"
                        );
                    }
                }
                check(&model, &plain);
            }
        }
    }
}

fn item(id: u64, parent: Option<u64>) -> TreeItem {
    TreeItem {
        id: ItemId(id),
        parent: parent.map(ItemId),
        label: format!("Node {id}"),
        ..TreeItem::default()
    }
}

/// 1 > 2 > 3 > 4, with 5 beside 2 and 6 beside 1.
fn nested() -> (TreeModel, Plain) {
    let items = vec![
        item(1, None),
        item(2, Some(1)),
        item(3, Some(2)),
        item(4, Some(3)),
        item(5, Some(1)),
        item(6, None),
    ];
    let model = TreeModel::new(items.clone()).unwrap();
    let plain = Plain {
        items,
        ..Plain::default()
    };
    (model, plain)
}

fn ids(model: &TreeModel) -> Vec<u64> {
    (0..model.len())
        .map(|index| model.item_id(index).0)
        .collect()
}

#[test]
fn closing_what_is_closed_a_leaf_or_a_stranger_changes_nothing() {
    let (mut model, plain) = nested();
    assert!(!model.set_expanded(ItemId(1), false), "closed already");
    assert!(!model.set_expanded(ItemId(4), false), "a leaf");
    assert!(!model.set_expanded(ItemId(4), true), "a leaf");
    assert!(!model.set_expanded(ItemId(6), true), "a top-level leaf");
    assert!(!model.set_expanded(STRANGER, true));
    assert!(!model.expand_many([ItemId(4), ItemId(6), STRANGER]));
    assert_eq!(ids(&model), [1, 6]);
    check(&model, &plain);
}

#[test]
fn closing_a_top_level_row_hides_all_that_is_under_it() {
    let (mut model, mut plain) = nested();
    for id in [1, 2, 3] {
        assert!(model.set_expanded(ItemId(id), true));
        plain.set_expanded(ItemId(id), true);
    }
    assert_eq!(ids(&model), [1, 2, 3, 4, 5, 6]);
    check(&model, &plain);
    assert!(model.set_expanded(ItemId(1), false));
    plain.set_expanded(ItemId(1), false);
    assert_eq!(ids(&model), [1, 6]);
    assert_eq!(model.index_of(ItemId(4)), None);
    check(&model, &plain);
    assert!(!model.set_expanded(ItemId(1), false), "closed already");
    check(&model, &plain);
}

#[test]
fn opening_a_branch_again_keeps_what_was_closed_and_open_inside_it() {
    let (mut model, mut plain) = nested();
    let mut set = |model: &mut TreeModel, id: u64, open: bool, rows: &[u64]| {
        assert!(model.set_expanded(ItemId(id), open), "item {id}");
        plain.set_expanded(ItemId(id), open);
        assert_eq!(ids(model), rows, "item {id}");
        check(model, &plain);
    };
    set(&mut model, 1, true, &[1, 2, 5, 6]);
    set(&mut model, 2, true, &[1, 2, 3, 5, 6]);
    set(&mut model, 3, true, &[1, 2, 3, 4, 5, 6]);
    // 3 stays open under the closed 2, and 2 stays closed under the closed 1.
    set(&mut model, 2, false, &[1, 2, 5, 6]);
    set(&mut model, 1, false, &[1, 6]);
    set(&mut model, 1, true, &[1, 2, 5, 6]);
    set(&mut model, 2, true, &[1, 2, 3, 4, 5, 6]);
    // A row that is not shown opens and closes without a row changing.
    set(&mut model, 1, false, &[1, 6]);
    set(&mut model, 3, false, &[1, 6]);
    set(&mut model, 1, true, &[1, 2, 3, 5, 6]);
    set(&mut model, 1, false, &[1, 6]);
    set(&mut model, 3, true, &[1, 6]);
    set(&mut model, 1, true, &[1, 2, 3, 4, 5, 6]);
}

#[test]
fn a_height_follows_its_item_as_rows_above_it_come_and_go() {
    let (mut model, mut plain) = nested();
    for (id, height) in [(4, 50.0), (6, 30.0)] {
        model.set_row_height(ItemId(id), Some(height));
        plain.set_row_height(ItemId(id), Some(height));
    }
    check(&model, &plain);
    assert_eq!(model.row_heights().unwrap().get(1), Some(30.0));
    assert!(model.expand_many([ItemId(3), ItemId(2), ItemId(1)]));
    for id in [1, 2, 3] {
        plain.set_expanded(ItemId(id), true);
    }
    check(&model, &plain);
    let heights = model.row_heights().unwrap();
    assert_eq!((heights.get(3), heights.get(5)), (Some(50.0), Some(30.0)));
    assert!(model.set_expanded(ItemId(2), false));
    plain.set_expanded(ItemId(2), false);
    check(&model, &plain);
    assert_eq!(model.row_heights().unwrap().get(3), Some(30.0));
}
