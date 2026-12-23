//! A YAML value, its tags, and what it can be indexed by.

use super::{mapping, private, Mapping, Number};
use serde::de::value::{MapAccessDeserializer, SeqAccessDeserializer};
use serde::de::{DeserializeSeed, EnumAccess, MapAccess, SeqAccess, VariantAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt::{self, Debug, Display};
use std::hash::{Hash, Hasher};
use std::mem;

/// A YAML sequence.
pub type Sequence = Vec<Value>;

/// Any YAML value.
///
/// Every accessor (`as_str`, `as_mapping`, `get`, ...) looks through a tag: `!Thing {a: 1}`
/// answers `as_mapping` as `{a: 1}` does. Match on [`Value::Tagged`] to see the tag itself.
#[derive(Clone, PartialEq, PartialOrd)]
pub enum Value {
    /// `null`, `~`, or nothing at all after a key.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// An integer or a float.
    Number(Number),
    /// A string.
    String(String),
    /// A sequence of values.
    Sequence(Sequence),
    /// A mapping from values to values.
    Mapping(Mapping),
    /// A value carrying a `!Tag`.
    Tagged(Box<TaggedValue>),
}

/// `Value::Null`.
impl Default for Value {
    fn default() -> Self {
        Self::Null
    }
}

impl Value {
    /// The value under a key or at a position, through any tag.
    ///
    /// A `&str`, `String` or `&Value` looks up a mapping key. A `usize` is a position in a
    /// sequence, or the integer key `n` of a mapping. Anything else answers `None`.
    pub fn get<I: Index>(&self, index: I) -> Option<&Self> {
        index.index_into(self)
    }

    /// [`Value::get`], to change in place.
    pub fn get_mut<I: Index>(&mut self, index: I) -> Option<&mut Self> {
        index.index_into_mut(self)
    }

    /// Whether this is null.
    pub fn is_null(&self) -> bool {
        matches!(self.untag_ref(), Self::Null)
    }

    /// `Some(())` when this is null.
    pub fn as_null(&self) -> Option<()> {
        match self.untag_ref() {
            Self::Null => Some(()),
            _ => None,
        }
    }

    /// Whether this is a boolean.
    pub fn is_bool(&self) -> bool {
        self.as_bool().is_some()
    }

    /// The boolean, when it is one.
    pub fn as_bool(&self) -> Option<bool> {
        match self.untag_ref() {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// Whether this is a number of any kind.
    pub fn is_number(&self) -> bool {
        matches!(self.untag_ref(), Self::Number(_))
    }

    /// Whether this is an integer that fits an `i64`.
    pub fn is_i64(&self) -> bool {
        self.as_i64().is_some()
    }

    /// The integer, when it is one and fits an `i64`.
    pub fn as_i64(&self) -> Option<i64> {
        match self.untag_ref() {
            Self::Number(n) => n.as_i64(),
            _ => None,
        }
    }

    /// Whether this is an integer of zero or above.
    pub fn is_u64(&self) -> bool {
        self.as_u64().is_some()
    }

    /// The integer, when it is one of zero or above.
    pub fn as_u64(&self) -> Option<u64> {
        match self.untag_ref() {
            Self::Number(n) => n.as_u64(),
            _ => None,
        }
    }

    /// Whether this is a float. `1.0` is; `1` is not.
    pub fn is_f64(&self) -> bool {
        match self.untag_ref() {
            Self::Number(n) => n.is_f64(),
            _ => false,
        }
    }

    /// The number as a float. An integer converts.
    pub fn as_f64(&self) -> Option<f64> {
        match self.untag_ref() {
            Self::Number(n) => n.as_f64(),
            _ => None,
        }
    }

    /// Whether this is a string.
    pub fn is_string(&self) -> bool {
        self.as_str().is_some()
    }

    /// The string, when it is one. A number or a boolean is not.
    pub fn as_str(&self) -> Option<&str> {
        match self.untag_ref() {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    /// Whether this is a sequence.
    pub fn is_sequence(&self) -> bool {
        self.as_sequence().is_some()
    }

    /// The sequence, when it is one.
    pub fn as_sequence(&self) -> Option<&Sequence> {
        match self.untag_ref() {
            Self::Sequence(seq) => Some(seq),
            _ => None,
        }
    }

    /// The sequence, to change in place.
    pub fn as_sequence_mut(&mut self) -> Option<&mut Sequence> {
        match self.untag_mut() {
            Self::Sequence(seq) => Some(seq),
            _ => None,
        }
    }

    /// Whether this is a mapping.
    pub fn is_mapping(&self) -> bool {
        self.as_mapping().is_some()
    }

    /// The mapping, when it is one.
    pub fn as_mapping(&self) -> Option<&Mapping> {
        match self.untag_ref() {
            Self::Mapping(map) => Some(map),
            _ => None,
        }
    }

    /// The mapping, to change in place.
    pub fn as_mapping_mut(&mut self) -> Option<&mut Mapping> {
        match self.untag_mut() {
            Self::Mapping(map) => Some(map),
            _ => None,
        }
    }

    /// This value with every enclosing tag taken off.
    fn untag_ref(&self) -> &Self {
        let mut cur = self;
        while let Self::Tagged(tagged) = cur {
            cur = &tagged.value;
        }
        cur
    }

    fn untag_mut(&mut self) -> &mut Self {
        let mut cur = self;
        while let Self::Tagged(tagged) = cur {
            cur = &mut tagged.value;
        }
        cur
    }
}

impl Eq for Value {}

/// Must stay in step with the string-key lookup in `mapping.rs`, which hashes a `&str` as
/// the `Value::String` it would find: the variant's discriminant, then its content.
impl Hash for Value {
    fn hash<H: Hasher>(&self, state: &mut H) {
        mem::discriminant(self).hash(state);
        match self {
            Self::Null => {}
            Self::Bool(v) => v.hash(state),
            Self::Number(v) => v.hash(state),
            Self::String(v) => v.hash(state),
            Self::Sequence(v) => v.hash(state),
            Self::Mapping(v) => v.hash(state),
            Self::Tagged(v) => v.hash(state),
        }
    }
}

/// `Null`, `Bool(true)`, `Number(1)`, `String("x")`, `Sequence [..]`, `Mapping {..}`.
impl Debug for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => formatter.write_str("Null"),
            Self::Bool(boolean) => write!(formatter, "Bool({boolean})"),
            Self::Number(number) => write!(formatter, "Number({number})"),
            Self::String(string) => write!(formatter, "String({string:?})"),
            Self::Sequence(sequence) => {
                formatter.write_str("Sequence ")?;
                formatter.debug_list().entries(sequence).finish()
            }
            Self::Mapping(mapping) => Debug::fmt(mapping, formatter),
            Self::Tagged(tagged) => Debug::fmt(tagged, formatter),
        }
    }
}

// ── tags ─────────────────────────────────────────────────────────────────────

/// A YAML tag, such as `!Thing`.
///
/// The leading `!` does not count: `Tag::new("Thing")` and `Tag::new("!Thing")` are equal,
/// and both print as `!Thing`.
#[derive(Clone)]
pub struct Tag {
    string: String,
}

/// A value with its tag.
#[derive(Clone, PartialEq, PartialOrd, Hash, Debug)]
pub struct TaggedValue {
    /// The tag.
    pub tag: Tag,
    /// The value it is on.
    pub value: Value,
}

impl Tag {
    /// A tag by name, with or without its `!`.
    ///
    /// # Panics
    ///
    /// When the name is empty.
    pub fn new(string: impl Into<String>) -> Self {
        let tag: String = string.into();
        assert!(!tag.is_empty(), "empty YAML tag is not allowed");
        Self { string: tag }
    }

    /// The name without a leading `!`. A lone `!` stays as it is.
    fn nobang(&self) -> &str {
        nobang(&self.string)
    }
}

fn nobang(maybe_banged: &str) -> &str {
    match maybe_banged.strip_prefix('!') {
        Some("") | None => maybe_banged,
        Some(unbanged) => unbanged,
    }
}

impl Eq for Tag {}

impl PartialEq for Tag {
    fn eq(&self, other: &Self) -> bool {
        self.nobang() == other.nobang()
    }
}

impl<T> PartialEq<T> for Tag
where
    T: ?Sized + AsRef<str>,
{
    fn eq(&self, other: &T) -> bool {
        self.nobang() == nobang(other.as_ref())
    }
}

impl Ord for Tag {
    fn cmp(&self, other: &Self) -> Ordering {
        self.nobang().cmp(other.nobang())
    }
}

impl PartialOrd for Tag {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Hash for Tag {
    fn hash<H: Hasher>(&self, hasher: &mut H) {
        self.nobang().hash(hasher);
    }
}

impl Display for Tag {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "!{}", self.nobang())
    }
}

impl Debug for Tag {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        Display::fmt(self, formatter)
    }
}

/// A one-entry map whose key is the tag, written with `collect_str`. The YAML writer reads
/// that as a tag; any other format gets `{"!Tag": value}`.
impl Serialize for TaggedValue {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        struct SerializeTag<'a>(&'a Tag);

        impl Serialize for SerializeTag<'_> {
            fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                serializer.collect_str(self.0)
            }
        }

        let mut map = serializer.serialize_map(Some(1))?;
        map.serialize_entry(&SerializeTag(&self.tag), &self.value)?;
        map.end()
    }
}

/// Reads the name of an enum variant as a tag.
struct TagStringVisitor;

impl Visitor<'_> for TagStringVisitor {
    type Value = Tag;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a YAML tag string")
    }

    fn visit_str<E>(self, string: &str) -> Result<Tag, E>
    where
        E: serde::de::Error,
    {
        self.visit_string(string.to_owned())
    }

    fn visit_string<E>(self, string: String) -> Result<Tag, E>
    where
        E: serde::de::Error,
    {
        if string.is_empty() {
            return Err(E::custom("empty YAML tag is not allowed"));
        }
        Ok(Tag::new(string))
    }
}

impl<'de> DeserializeSeed<'de> for TagStringVisitor {
    type Value = Tag;

    fn deserialize<D>(self, deserializer: D) -> Result<Tag, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_string(self)
    }
}

/// The tag and the value of an enum-shaped input, which is how the YAML reader presents a
/// tagged node.
fn tagged<'de, A>(data: A) -> Result<TaggedValue, A::Error>
where
    A: EnumAccess<'de>,
{
    let (tag, contents) = data.variant_seed(TagStringVisitor)?;
    let value = contents.newtype_variant()?;
    Ok(TaggedValue { tag, value })
}

impl<'de> Deserialize<'de> for TaggedValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct TaggedValueVisitor;

        impl<'de> Visitor<'de> for TaggedValueVisitor {
            type Value = TaggedValue;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a YAML value with a !Tag")
            }

            fn visit_enum<A>(self, data: A) -> Result<TaggedValue, A::Error>
            where
                A: EnumAccess<'de>,
            {
                tagged(data)
            }
        }

        deserializer.deserialize_any(TaggedValueVisitor)
    }
}

// ── serde ────────────────────────────────────────────────────────────────────

impl Serialize for Value {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Null => serializer.serialize_unit(),
            Self::Bool(b) => serializer.serialize_bool(*b),
            Self::Number(n) => n.serialize(serializer),
            Self::String(s) => serializer.serialize_str(s),
            Self::Sequence(seq) => seq.serialize(serializer),
            Self::Mapping(mapping) => mapping.serialize(serializer),
            Self::Tagged(tagged) => tagged.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ValueVisitor;

        impl<'de> Visitor<'de> for ValueVisitor {
            type Value = Value;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("any YAML value")
            }

            fn visit_bool<E>(self, b: bool) -> Result<Value, E> {
                Ok(Value::Bool(b))
            }

            fn visit_i64<E>(self, i: i64) -> Result<Value, E> {
                Ok(Value::Number(i.into()))
            }

            fn visit_u64<E>(self, u: u64) -> Result<Value, E> {
                Ok(Value::Number(u.into()))
            }

            /// Past 64 bits a [`Number`] has no integer, so the nearest float.
            fn visit_i128<E>(self, i: i128) -> Result<Value, E> {
                Ok(Value::Number((i as f64).into()))
            }

            fn visit_u128<E>(self, u: u128) -> Result<Value, E> {
                Ok(Value::Number((u as f64).into()))
            }

            fn visit_f64<E>(self, f: f64) -> Result<Value, E> {
                Ok(Value::Number(f.into()))
            }

            fn visit_str<E>(self, s: &str) -> Result<Value, E> {
                Ok(Value::String(s.to_owned()))
            }

            fn visit_string<E>(self, s: String) -> Result<Value, E> {
                Ok(Value::String(s))
            }

            fn visit_unit<E>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }

            fn visit_none<E>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }

            fn visit_some<D>(self, deserializer: D) -> Result<Value, D::Error>
            where
                D: Deserializer<'de>,
            {
                Deserialize::deserialize(deserializer)
            }

            fn visit_seq<A>(self, data: A) -> Result<Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let sequence = Sequence::deserialize(SeqAccessDeserializer::new(data))?;
                Ok(Value::Sequence(sequence))
            }

            fn visit_map<A>(self, data: A) -> Result<Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mapping = Mapping::deserialize(MapAccessDeserializer::new(data))?;
                Ok(Value::Mapping(mapping))
            }

            fn visit_enum<A>(self, data: A) -> Result<Value, A::Error>
            where
                A: EnumAccess<'de>,
            {
                Ok(Value::Tagged(Box::new(tagged(data)?)))
            }
        }

        deserializer.deserialize_any(ValueVisitor)
    }
}

// ── indexing ─────────────────────────────────────────────────────────────────

/// What a [`Value`] can be indexed by: a `usize`, a `str`, a `String`, a [`Value`], or a
/// reference to any of them. Sealed; the set is closed.
pub trait Index: private::Sealed {
    /// The value there, if this is a container holding one.
    #[doc(hidden)]
    fn index_into<'v>(&self, v: &'v Value) -> Option<&'v Value>;

    /// [`Index::index_into`], to change in place.
    #[doc(hidden)]
    fn index_into_mut<'v>(&self, v: &'v mut Value) -> Option<&'v mut Value>;

    /// The value there, inserting a null if a mapping has none. Panics on anything that
    /// cannot hold one.
    #[doc(hidden)]
    fn index_or_insert<'v>(&self, v: &'v mut Value) -> &'v mut Value;
}

impl Index for usize {
    fn index_into<'v>(&self, v: &'v Value) -> Option<&'v Value> {
        match v.untag_ref() {
            Value::Sequence(vec) => vec.get(*self),
            Value::Mapping(map) => map.get(Value::Number((*self).into())),
            _ => None,
        }
    }

    fn index_into_mut<'v>(&self, v: &'v mut Value) -> Option<&'v mut Value> {
        match v.untag_mut() {
            Value::Sequence(vec) => vec.get_mut(*self),
            Value::Mapping(map) => map.get_mut(Value::Number((*self).into())),
            _ => None,
        }
    }

    fn index_or_insert<'v>(&self, v: &'v mut Value) -> &'v mut Value {
        match v.untag_mut() {
            Value::Sequence(vec) => {
                let len = vec.len();
                match vec.get_mut(*self) {
                    Some(value) => value,
                    None => panic!("cannot access index {self} of YAML sequence of length {len}"),
                }
            }
            Value::Mapping(map) => map
                .entry(Value::Number((*self).into()))
                .or_insert(Value::Null),
            other => panic!("cannot access index {self} of YAML {}", Kind(other)),
        }
    }
}

fn index_into_mapping<'v, I>(index: &I, v: &'v Value) -> Option<&'v Value>
where
    I: ?Sized + mapping::Index,
{
    match v.untag_ref() {
        Value::Mapping(map) => map.get(index),
        _ => None,
    }
}

fn index_into_mut_mapping<'v, I>(index: &I, v: &'v mut Value) -> Option<&'v mut Value>
where
    I: ?Sized + mapping::Index,
{
    match v.untag_mut() {
        Value::Mapping(map) => map.get_mut(index),
        _ => None,
    }
}

/// A null becomes an empty mapping first, so `value["a"]["b"] = x` builds its way down.
/// Only an untagged null does: a tagged one is not a place to put a key.
fn index_or_insert_mapping<'v, I>(index: &I, v: &'v mut Value) -> &'v mut Value
where
    I: ?Sized + mapping::Index + ToOwned + Debug,
    Value: From<I::Owned>,
{
    if matches!(v, Value::Null) {
        *v = Value::Mapping(Mapping::new());
    }
    match v.untag_mut() {
        Value::Mapping(map) => map.entry(index.to_owned().into()).or_insert(Value::Null),
        other => panic!("cannot access key {index:?} in YAML {}", Kind(other)),
    }
}

impl Index for Value {
    fn index_into<'v>(&self, v: &'v Value) -> Option<&'v Value> {
        index_into_mapping(self, v)
    }

    fn index_into_mut<'v>(&self, v: &'v mut Value) -> Option<&'v mut Value> {
        index_into_mut_mapping(self, v)
    }

    fn index_or_insert<'v>(&self, v: &'v mut Value) -> &'v mut Value {
        index_or_insert_mapping(self, v)
    }
}

impl Index for str {
    fn index_into<'v>(&self, v: &'v Value) -> Option<&'v Value> {
        index_into_mapping(self, v)
    }

    fn index_into_mut<'v>(&self, v: &'v mut Value) -> Option<&'v mut Value> {
        index_into_mut_mapping(self, v)
    }

    fn index_or_insert<'v>(&self, v: &'v mut Value) -> &'v mut Value {
        index_or_insert_mapping(self, v)
    }
}

impl Index for String {
    fn index_into<'v>(&self, v: &'v Value) -> Option<&'v Value> {
        self.as_str().index_into(v)
    }

    fn index_into_mut<'v>(&self, v: &'v mut Value) -> Option<&'v mut Value> {
        self.as_str().index_into_mut(v)
    }

    fn index_or_insert<'v>(&self, v: &'v mut Value) -> &'v mut Value {
        self.as_str().index_or_insert(v)
    }
}

impl<T> Index for &T
where
    T: ?Sized + Index,
{
    fn index_into<'v>(&self, v: &'v Value) -> Option<&'v Value> {
        (**self).index_into(v)
    }

    fn index_into_mut<'v>(&self, v: &'v mut Value) -> Option<&'v mut Value> {
        (**self).index_into_mut(v)
    }

    fn index_or_insert<'v>(&self, v: &'v mut Value) -> &'v mut Value {
        (**self).index_or_insert(v)
    }
}

/// The kind of a value, as a panic message names it.
struct Kind<'a>(&'a Value);

impl Display for Kind<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self.0 {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Sequence(_) => "sequence",
            Value::Mapping(_) => "mapping",
            Value::Tagged(_) => "tagged value",
        })
    }
}

/// `value["key"]` and `value[0]`. Never panics: what is not there reads as null, so a chain
/// such as `value["a"]["b"][0]` is safe on any input.
impl<I> std::ops::Index<I> for Value
where
    I: Index,
{
    type Output = Self;

    fn index(&self, index: I) -> &Self {
        static NULL: Value = Value::Null;
        index.index_into(self).unwrap_or(&NULL)
    }
}

/// `value["key"] = x`. A missing key is inserted and a null becomes a mapping.
///
/// # Panics
///
/// When the value cannot hold the index: a key on a string, or a position past the end of
/// a sequence.
impl<I> std::ops::IndexMut<I> for Value
where
    I: Index,
{
    fn index_mut(&mut self, index: I) -> &mut Self {
        index.index_or_insert(self)
    }
}

// ── conversions and comparisons ──────────────────────────────────────────────

macro_rules! from_number {
    ($($ty:ident)*) => {
        $(
            impl From<$ty> for Value {
                fn from(n: $ty) -> Self {
                    Self::Number(n.into())
                }
            }
        )*
    };
}

from_number!(i8 i16 i32 i64 isize u8 u16 u32 u64 usize f32 f64);

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Self::Bool(b)
    }
}

impl From<String> for Value {
    fn from(s: String) -> Self {
        Self::String(s)
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Self::String(s.to_owned())
    }
}

impl<'a> From<Cow<'a, str>> for Value {
    fn from(s: Cow<'a, str>) -> Self {
        Self::String(s.into_owned())
    }
}

impl From<Mapping> for Value {
    fn from(mapping: Mapping) -> Self {
        Self::Mapping(mapping)
    }
}

impl<T: Into<Self>> From<Vec<T>> for Value {
    fn from(items: Vec<T>) -> Self {
        Self::Sequence(items.into_iter().map(Into::into).collect())
    }
}

impl<T: Clone + Into<Self>> From<&[T]> for Value {
    fn from(items: &[T]) -> Self {
        Self::Sequence(items.iter().cloned().map(Into::into).collect())
    }
}

impl<T: Into<Self>> FromIterator<T> for Value {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self::Sequence(iter.into_iter().map(Into::into).collect())
    }
}

impl PartialEq<str> for Value {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == Some(other)
    }
}

impl PartialEq<&str> for Value {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == Some(*other)
    }
}

impl PartialEq<String> for Value {
    fn eq(&self, other: &String) -> bool {
        self.as_str() == Some(other.as_str())
    }
}

impl PartialEq<bool> for Value {
    fn eq(&self, other: &bool) -> bool {
        self.as_bool() == Some(*other)
    }
}

macro_rules! partialeq_numeric {
    ($([$($ty:ty)*], $conversion:ident, $base:ty)*) => {
        $($(
            impl PartialEq<$ty> for Value {
                fn eq(&self, other: &$ty) -> bool {
                    self.$conversion() == Some(*other as $base)
                }
            }

            impl PartialEq<$ty> for &Value {
                fn eq(&self, other: &$ty) -> bool {
                    self.$conversion() == Some(*other as $base)
                }
            }

            impl PartialEq<$ty> for &mut Value {
                fn eq(&self, other: &$ty) -> bool {
                    self.$conversion() == Some(*other as $base)
                }
            }
        )*)*
    };
}

partialeq_numeric! {
    [i8 i16 i32 i64 isize], as_i64, i64
    [u8 u16 u32 u64 usize], as_u64, u64
    [f32 f64], as_f64, f64
}
