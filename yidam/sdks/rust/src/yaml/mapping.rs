//! A YAML mapping and its iterator types.

use super::{private, Value};
use indexmap::IndexMap;
use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::cmp::Ordering;
use std::fmt::{self, Debug, Display};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::mem;

/// A YAML mapping: keys of any kind, kept in the order they were inserted.
///
/// Iteration and serialization follow insertion order, which is what makes a file written
/// from a `Mapping` stable. Equality does not: two mappings holding the same entries are
/// equal whatever order they hold them in.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct Mapping {
    map: IndexMap<Value, Value>,
}

impl Mapping {
    /// An empty mapping.
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty mapping with room for `capacity` entries.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            map: IndexMap::with_capacity(capacity),
        }
    }

    /// Makes room for `additional` more entries.
    pub fn reserve(&mut self, additional: usize) {
        self.map.reserve(additional);
    }

    /// Gives back spare capacity.
    pub fn shrink_to_fit(&mut self) {
        self.map.shrink_to_fit();
    }

    /// Sets `k` to `v` and returns the value it replaced. A replaced key keeps its place;
    /// a new one goes last.
    pub fn insert(&mut self, k: Value, v: Value) -> Option<Value> {
        self.map.insert(k, v)
    }

    /// Whether the mapping has this key. A `&str` finds a string key without allocating.
    pub fn contains_key<I: Index>(&self, index: I) -> bool {
        index.position_in(self).is_some()
    }

    /// The value under this key.
    pub fn get<I: Index>(&self, index: I) -> Option<&Value> {
        let at = index.position_in(self)?;
        self.map.get_index(at).map(|(_, v)| v)
    }

    /// The value under this key, to change in place.
    pub fn get_mut<I: Index>(&mut self, index: I) -> Option<&mut Value> {
        let at = index.position_in(self)?;
        self.map.get_index_mut(at).map(|(_, v)| v)
    }

    /// The entry for `k`, occupied or vacant.
    pub fn entry(&mut self, k: Value) -> Entry<'_> {
        match self.map.entry(k) {
            indexmap::map::Entry::Occupied(occupied) => Entry::Occupied(OccupiedEntry { occupied }),
            indexmap::map::Entry::Vacant(vacant) => Entry::Vacant(VacantEntry { vacant }),
        }
    }

    /// Removes a key and returns its value. This is [`Mapping::swap_remove`]: the last entry
    /// takes the removed one's place. Use [`Mapping::shift_remove`] to keep the order.
    pub fn remove<I: Index>(&mut self, index: I) -> Option<Value> {
        self.swap_remove(index)
    }

    /// Removes a key and returns it with its value, as [`Mapping::remove`] does.
    pub fn remove_entry<I: Index>(&mut self, index: I) -> Option<(Value, Value)> {
        self.swap_remove_entry(index)
    }

    /// Removes a key by moving the last entry into its place. Fast, and reorders.
    pub fn swap_remove<I: Index>(&mut self, index: I) -> Option<Value> {
        self.swap_remove_entry(index).map(|(_, v)| v)
    }

    /// [`Mapping::swap_remove`], returning the key as well.
    pub fn swap_remove_entry<I: Index>(&mut self, index: I) -> Option<(Value, Value)> {
        let at = index.position_in(self)?;
        self.map.swap_remove_index(at)
    }

    /// Removes a key by shifting every later entry up. Keeps the order.
    pub fn shift_remove<I: Index>(&mut self, index: I) -> Option<Value> {
        self.shift_remove_entry(index).map(|(_, v)| v)
    }

    /// [`Mapping::shift_remove`], returning the key as well.
    pub fn shift_remove_entry<I: Index>(&mut self, index: I) -> Option<(Value, Value)> {
        let at = index.position_in(self)?;
        self.map.shift_remove_index(at)
    }

    /// Keeps the entries `keep` answers `true` for, in order.
    pub fn retain<F>(&mut self, keep: F)
    where
        F: FnMut(&Value, &mut Value) -> bool,
    {
        self.map.retain(keep);
    }

    /// How many entries fit before the mapping reallocates.
    pub fn capacity(&self) -> usize {
        self.map.capacity()
    }

    /// How many entries the mapping holds.
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Whether the mapping holds nothing.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Removes every entry.
    pub fn clear(&mut self) {
        self.map.clear();
    }

    /// Entries in insertion order.
    pub fn iter(&self) -> Iter<'_> {
        Iter {
            iter: self.map.iter(),
        }
    }

    /// Entries in insertion order, with each value open to change.
    pub fn iter_mut(&mut self) -> IterMut<'_> {
        IterMut {
            iter: self.map.iter_mut(),
        }
    }

    /// Keys in insertion order.
    pub fn keys(&self) -> Keys<'_> {
        Keys {
            iter: self.map.keys(),
        }
    }

    /// The keys, consuming the mapping.
    pub fn into_keys(self) -> IntoKeys {
        IntoKeys {
            iter: self.map.into_keys(),
        }
    }

    /// Values in insertion order.
    pub fn values(&self) -> Values<'_> {
        Values {
            iter: self.map.values(),
        }
    }

    /// Values in insertion order, each open to change.
    pub fn values_mut(&mut self) -> ValuesMut<'_> {
        ValuesMut {
            iter: self.map.values_mut(),
        }
    }

    /// The values, consuming the mapping.
    pub fn into_values(self) -> IntoValues {
        IntoValues {
            iter: self.map.into_values(),
        }
    }
}

/// What a [`Mapping`] can be looked up by: a [`Value`], a `str`, a `String`, or a reference
/// to any of them. Sealed; the set is closed.
pub trait Index: private::Sealed {
    /// Where this key sits in the mapping, if it is there.
    #[doc(hidden)]
    fn position_in(&self, mapping: &Mapping) -> Option<usize>;
}

/// A `&str` that hashes and compares as the [`Value::String`] holding the same text, so a
/// string key is found without building a `Value` to look it up by.
struct StrKey<'a>(&'a str);

impl indexmap::Equivalent<Value> for StrKey<'_> {
    fn equivalent(&self, key: &Value) -> bool {
        matches!(key, Value::String(string) if string == self.0)
    }
}

/// Must stay in step with `Value`'s `Hash`: the variant's discriminant, then its content.
impl Hash for StrKey<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        const STRING: Value = Value::String(String::new());
        mem::discriminant(&STRING).hash(state);
        self.0.hash(state);
    }
}

impl Index for Value {
    fn position_in(&self, mapping: &Mapping) -> Option<usize> {
        mapping.map.get_index_of(self)
    }
}

impl Index for str {
    fn position_in(&self, mapping: &Mapping) -> Option<usize> {
        mapping.map.get_index_of(&StrKey(self))
    }
}

impl Index for String {
    fn position_in(&self, mapping: &Mapping) -> Option<usize> {
        self.as_str().position_in(mapping)
    }
}

impl<T> Index for &T
where
    T: ?Sized + Index,
{
    fn position_in(&self, mapping: &Mapping) -> Option<usize> {
        (**self).position_in(mapping)
    }
}

/// Insensitive to entry order, as `==` is: each entry is hashed on its own and the hashes
/// are combined by XOR.
impl Hash for Mapping {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let mut combined = 0;
        for (k, v) in self {
            let mut hasher = DefaultHasher::new();
            k.hash(&mut hasher);
            v.hash(&mut hasher);
            combined ^= hasher.finish();
        }
        combined.hash(state);
    }
}

/// An order over every value, used only to put a mapping's entries in one sequence before
/// comparing two mappings. Kinds sort in the order `Value` declares them.
fn total_cmp(a: &Value, b: &Value) -> Ordering {
    fn rank(v: &Value) -> u8 {
        match v {
            Value::Null => 0,
            Value::Bool(_) => 1,
            Value::Number(_) => 2,
            Value::String(_) => 3,
            Value::Sequence(_) => 4,
            Value::Mapping(_) => 5,
            Value::Tagged(_) => 6,
        }
    }
    match (a, b) {
        (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
        (Value::Number(a), Value::Number(b)) => a.total_cmp(b),
        (Value::String(a), Value::String(b)) => a.cmp(b),
        (Value::Sequence(a), Value::Sequence(b)) => lexicographic(a, b, total_cmp),
        (Value::Mapping(a), Value::Mapping(b)) => lexicographic(a, b, |(ak, av), (bk, bv)| {
            total_cmp(ak, bk).then_with(|| total_cmp(av, bv))
        }),
        (Value::Tagged(a), Value::Tagged(b)) => a
            .tag
            .cmp(&b.tag)
            .then_with(|| total_cmp(&a.value, &b.value)),
        _ => rank(a).cmp(&rank(b)),
    }
}

/// Element by element; the shorter of two that agree throughout sorts first.
fn lexicographic<I, F>(this: I, other: I, mut cmp: F) -> Ordering
where
    I: IntoIterator,
    F: FnMut(I::Item, I::Item) -> Ordering,
{
    let mut this = this.into_iter();
    let mut other = other.into_iter();
    loop {
        match (this.next(), other.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => match cmp(x, y) {
                Ordering::Equal => {}
                decided => return decided,
            },
        }
    }
}

/// Entry order does not count here either: both sides are sorted by key first.
impl PartialOrd for Mapping {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        let mut ours = Vec::from_iter(self);
        let mut theirs = Vec::from_iter(other);
        // No two keys of one mapping are equal, so sorting by key alone is a full sort.
        ours.sort_by(|(a, _), (b, _)| total_cmp(a, b));
        theirs.sort_by(|(a, _), (b, _)| total_cmp(a, b));
        ours.partial_cmp(&theirs)
    }
}

/// `mapping[key]`. Panics when the key is absent; use [`Mapping::get`] to ask.
impl<I> std::ops::Index<I> for Mapping
where
    I: Index,
{
    type Output = Value;

    #[track_caller]
    fn index(&self, index: I) -> &Value {
        match self.get(index) {
            Some(value) => value,
            None => panic!("the mapping has no entry for that key"),
        }
    }
}

impl<I> std::ops::IndexMut<I> for Mapping
where
    I: Index,
{
    #[track_caller]
    fn index_mut(&mut self, index: I) -> &mut Value {
        match self.get_mut(index) {
            Some(value) => value,
            None => panic!("the mapping has no entry for that key"),
        }
    }
}

impl Extend<(Value, Value)> for Mapping {
    fn extend<I>(&mut self, iter: I)
    where
        I: IntoIterator<Item = (Value, Value)>,
    {
        self.map.extend(iter);
    }
}

impl FromIterator<(Value, Value)> for Mapping {
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = (Value, Value)>,
    {
        Self {
            map: IndexMap::from_iter(iter),
        }
    }
}

macro_rules! iterator {
    ($(#[$doc:meta])* $name:ident $(<$lt:lifetime>)?, $item:ty, $inner:ty) => {
        $(#[$doc])*
        pub struct $name $(<$lt>)? {
            iter: $inner,
        }

        impl $(<$lt>)? Iterator for $name $(<$lt>)? {
            type Item = $item;

            fn next(&mut self) -> Option<Self::Item> {
                self.iter.next()
            }

            fn size_hint(&self) -> (usize, Option<usize>) {
                self.iter.size_hint()
            }
        }

        impl $(<$lt>)? ExactSizeIterator for $name $(<$lt>)? {
            fn len(&self) -> usize {
                self.iter.len()
            }
        }
    };
}

iterator!(
    /// Entries of a [`Mapping`], by reference.
    Iter<'a>, (&'a Value, &'a Value), indexmap::map::Iter<'a, Value, Value>
);
iterator!(
    /// Entries of a [`Mapping`], with each value open to change.
    IterMut<'a>, (&'a Value, &'a mut Value), indexmap::map::IterMut<'a, Value, Value>
);
iterator!(
    /// Entries of a [`Mapping`], by value.
    IntoIter, (Value, Value), indexmap::map::IntoIter<Value, Value>
);
iterator!(
    /// Keys of a [`Mapping`], by reference.
    Keys<'a>, &'a Value, indexmap::map::Keys<'a, Value, Value>
);
iterator!(
    /// Keys of a [`Mapping`], by value.
    IntoKeys, Value, indexmap::map::IntoKeys<Value, Value>
);
iterator!(
    /// Values of a [`Mapping`], by reference.
    Values<'a>, &'a Value, indexmap::map::Values<'a, Value, Value>
);
iterator!(
    /// Values of a [`Mapping`], each open to change.
    ValuesMut<'a>, &'a mut Value, indexmap::map::ValuesMut<'a, Value, Value>
);
iterator!(
    /// Values of a [`Mapping`], by value.
    IntoValues, Value, indexmap::map::IntoValues<Value, Value>
);

impl<'a> IntoIterator for &'a Mapping {
    type Item = (&'a Value, &'a Value);
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut Mapping {
    type Item = (&'a Value, &'a mut Value);
    type IntoIter = IterMut<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

impl IntoIterator for Mapping {
    type Item = (Value, Value);
    type IntoIter = IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        IntoIter {
            iter: self.map.into_iter(),
        }
    }
}

/// One key's place in a [`Mapping`], from [`Mapping::entry`].
pub enum Entry<'a> {
    /// The key is present.
    Occupied(OccupiedEntry<'a>),
    /// The key is absent.
    Vacant(VacantEntry<'a>),
}

/// A key that is in the [`Mapping`].
pub struct OccupiedEntry<'a> {
    occupied: indexmap::map::OccupiedEntry<'a, Value, Value>,
}

/// A key that is not in the [`Mapping`] yet.
pub struct VacantEntry<'a> {
    vacant: indexmap::map::VacantEntry<'a, Value, Value>,
}

impl<'a> Entry<'a> {
    /// The key this entry is for.
    pub fn key(&self) -> &Value {
        match self {
            Self::Occupied(e) => e.key(),
            Self::Vacant(e) => e.key(),
        }
    }

    /// The value under the key, after inserting `default` if there was none.
    pub fn or_insert(self, default: Value) -> &'a mut Value {
        match self {
            Self::Occupied(e) => e.into_mut(),
            Self::Vacant(e) => e.insert(default),
        }
    }

    /// As [`Entry::or_insert`], building the default only when it is needed.
    pub fn or_insert_with<F>(self, default: F) -> &'a mut Value
    where
        F: FnOnce() -> Value,
    {
        match self {
            Self::Occupied(e) => e.into_mut(),
            Self::Vacant(e) => e.insert(default()),
        }
    }

    /// Changes the value in place when the key is present.
    #[must_use]
    pub fn and_modify<F>(self, f: F) -> Self
    where
        F: FnOnce(&mut Value),
    {
        match self {
            Self::Occupied(mut e) => {
                f(e.get_mut());
                Self::Occupied(e)
            }
            Self::Vacant(e) => Self::Vacant(e),
        }
    }
}

impl<'a> OccupiedEntry<'a> {
    /// The key.
    pub fn key(&self) -> &Value {
        self.occupied.key()
    }

    /// The value.
    pub fn get(&self) -> &Value {
        self.occupied.get()
    }

    /// The value, to change in place.
    pub fn get_mut(&mut self) -> &mut Value {
        self.occupied.get_mut()
    }

    /// The value, borrowed for as long as the mapping is.
    pub fn into_mut(self) -> &'a mut Value {
        self.occupied.into_mut()
    }

    /// Replaces the value and returns the old one.
    pub fn insert(&mut self, value: Value) -> Value {
        self.occupied.insert(value)
    }

    /// Removes the entry as [`Mapping::swap_remove`] does and returns its value.
    pub fn remove(self) -> Value {
        self.occupied.swap_remove()
    }

    /// Removes the entry as [`Mapping::swap_remove`] does and returns it.
    pub fn remove_entry(self) -> (Value, Value) {
        self.occupied.swap_remove_entry()
    }
}

impl<'a> VacantEntry<'a> {
    /// The key that would be inserted.
    pub fn key(&self) -> &Value {
        self.vacant.key()
    }

    /// The key, given back.
    pub fn into_key(self) -> Value {
        self.vacant.into_key()
    }

    /// Inserts `value` under the key, last in the mapping.
    pub fn insert(self, value: Value) -> &'a mut Value {
        self.vacant.insert(value)
    }
}

/// `Mapping {"k": String("v")}`. A boolean, number or string key prints bare; any other
/// key prints as the value it is.
impl Debug for Mapping {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        struct Bare<'a, T>(&'a T);

        impl<T: Display> Debug for Bare<'_, T> {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                Display::fmt(self.0, formatter)
            }
        }

        formatter.write_str("Mapping ")?;
        let mut debug = formatter.debug_map();
        for (k, v) in self {
            match k {
                Value::Bool(boolean) => debug.entry(boolean, v),
                Value::Number(number) => debug.entry(&Bare(number), v),
                Value::String(string) => debug.entry(string, v),
                _ => debug.entry(k, v),
            };
        }
        debug.finish()
    }
}

impl Serialize for Mapping {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut map = serializer.serialize_map(Some(self.len()))?;
        for (k, v) in self {
            map.serialize_entry(k, v)?;
        }
        map.end()
    }
}

/// A key written twice is refused, and the message names it. Nothing after an absent value
/// (`links:` with no value) reads as an empty mapping rather than an error.
impl<'de> Deserialize<'de> for Mapping {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct MappingVisitor;

        impl<'de> Visitor<'de> for MappingVisitor {
            type Value = Mapping;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a YAML mapping")
            }

            fn visit_unit<E>(self) -> Result<Mapping, E> {
                Ok(Mapping::new())
            }

            fn visit_map<A>(self, mut data: A) -> Result<Mapping, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut mapping = Mapping::new();
                while let Some(key) = data.next_key()? {
                    match mapping.entry(key) {
                        Entry::Occupied(entry) => {
                            return Err(serde::de::Error::custom(DuplicateKey(entry.key())));
                        }
                        Entry::Vacant(entry) => {
                            let value = data.next_value()?;
                            entry.insert(value);
                        }
                    }
                }
                Ok(mapping)
            }
        }

        deserializer.deserialize_map(MappingVisitor)
    }
}

/// The text of the refusal for a key written twice.
struct DuplicateKey<'a>(&'a Value);

impl Display for DuplicateKey<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("duplicate entry ")?;
        match self.0 {
            Value::Null => formatter.write_str("with null key"),
            Value::Bool(boolean) => write!(formatter, "with key `{boolean}`"),
            Value::Number(number) => write!(formatter, "with key {number}"),
            Value::String(string) => write!(formatter, "with key {string:?}"),
            Value::Sequence(_) | Value::Mapping(_) | Value::Tagged(_) => {
                formatter.write_str("in YAML map")
            }
        }
    }
}
