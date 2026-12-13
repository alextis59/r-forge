//! Default-serialized game event records from the pinned Java release.
use super::records::Field;
use std::sync::LazyLock;

const SCHEMA: &str = include_str!("../../../resources/netplay/game-event-records.tsv");
type Fields = Vec<(&'static str, Field)>;

static RECORDS: LazyLock<Vec<(&str, Fields)>> = LazyLock::new(|| {
    let rows = SCHEMA
        .lines()
        .map(|line| {
            let (class, fields) = line.split_once('\t').expect("event class and field layout");
            let fields = fields
                .split_ascii_whitespace()
                .map(|field| {
                    let (kind, name) = field.split_once(':').expect("event field type and name");
                    let kind = match kind {
                        "I" => Field::Integer,
                        "Z" => Field::Boolean,
                        "L" => Field::Object,
                        _ => panic!("unsupported event field kind {kind}"),
                    };
                    (name, kind)
                })
                .collect();
            (class, fields)
        })
        .collect::<Vec<_>>();
    assert!(rows.windows(2).all(|pair| pair[0].0 < pair[1].0));
    rows
});

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(in crate::netplay) struct EventClass(u8);

impl EventClass {
    pub(super) fn from_name(name: &str) -> Option<Self> {
        let index = RECORDS
            .binary_search_by_key(&name, |(class, _)| *class)
            .ok()?;
        Some(Self(index.try_into().expect("too many event classes")))
    }

    pub(super) fn name(self) -> &'static str {
        RECORDS[usize::from(self.0)].0
    }

    pub(super) fn fields(self) -> &'static [(&'static str, Field)] {
        &RECORDS[usize::from(self.0)].1
    }
}

pub(super) fn names() -> impl ExactSizeIterator<Item = &'static str> {
    RECORDS.iter().map(|(class, _)| *class)
}
