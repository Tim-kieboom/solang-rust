# sol serde (draft v0)

A data-format-agnostic serialization framework, the sol counterpart of Rust's serde. A type implements `Serialize` / `Deserialize` once; a **format** (JSON, a binary format, a debug printer) implements
`Serializer` / `Deserializer` once; every type works with every format. The two meet at a fixed **data model**: nothing in a type knows about a format, nothing in a format knows about a type.
Names follow sol (camelCase, `name type` fields, no `->`). `G` = defined by GRAMMAR.md, `D` = drafted here. Nothing is implemented.

**Status (O183): the draft of the crate `serde`, outside `std`, as in Rust; parked until the compiler in sol has dependencies.** The crate owns the
traits and implements them for the `std` types itself (scalars, text, `[]T`, `Map`, `?T`, ..), so `std` knows nothing of it. Its open questions (section 7)
are decided then, with the `const` reflection of 5.13 that its generated impls rely on.

Both traits are **explicit** (GRAMMAR 5.14, O154): a type opts in with `import serde.{Serialize, Deserialize}` and an empty impl whose body the trait's
default methods generate with `const` reflection, `Person::impl(Serialize, Deserialize) {}`; nothing is serialisable by accident, since the impls write out
private fields and build values around the type's constructors. `#[skip(Serialize, Deserialize)]` on a field drops that field (`Type.()` on the way back).
Format attributes (`#[rename]`, `#[default]`, section 5) are read by the same default bodies.

## 1. The data model

The types a `Serializer` can be asked to write and a `Deserializer` can be asked to read. Everything else maps onto these.

| kind | sol types |
|---|---|
| scalars | `bool`, `i8 i16 i32 i64`, `u8 u16 u32 u64`, `f32 f64`, `char` |
| text and bytes | `str` / `&str` (UTF-8), `[]u8` / `[&]u8` |
| none | `none`; `?T` is `None` or `Some(T)` |
| sequence | `[]T`, `[dyn]T`, `[&]T`, `Set<T>`, `SortedSet<T>`: any length, one element type |
| tuple | `(A, B, C)`, `[N]T`: fixed length, no names, no length prefix needed |
| map | `Map<K, V>`, `SortedMap<K, V>`, `DenseMap<I, V>`: any length, entries `(key, value)` |
| struct | a `struct` (its fields are always named), and a named tuple `(a: 1)`; a fixed set of names |
| newtype | a `distinct T` or a limited type (`u8 limit 0..=100`, 2.10): serialises as its content; deserialising a limited type checks the range |
| unit struct | `struct Marker()`; same as none with a name |
| variant | an `enum` value: index, name, then a unit / newtype / tuple / struct payload (2.7) |

`uint` and `int` are the platform width and serialise as `u64` / `i64`. An enum serialises **by variant name**: the `as T` values never reach a format (O116), so renaming a variant changes the format and changing a value does not.
A `Flags<E>` (2.8) serialises as a sequence of the names of its known set bits. A `char` is one Unicode scalar; `str..` serialises as `str`. Pointers (`*T`, `Arc<T>`, `Rc<T>`) serialise their target.
Types that do not fit (`dyn` objects, closures, references with lifetimes that must survive) simply do not implement the traits.

## 2. Serialize and Serializer

```
pub trait Serialize {
    serialize<S: Serializer>(&this, serializer &mut S) Res<S.Ok, S.Error>
}

pub trait Serializer {
    type Ok                                     // what a finished value yields (a string, `none`, a byte count, ..)
    type Error: SerError
    type Seq: SerializeSeq<Ok = This.Ok, Error = This.Error>
    type Tuple: SerializeSeq<Ok = This.Ok, Error = This.Error>
    type Map: SerializeMap<Ok = This.Ok, Error = This.Error>
    type Struct: SerializeStruct<Ok = This.Ok, Error = This.Error>
    type TupleVariant: SerializeSeq<Ok = This.Ok, Error = This.Error>
    type StructVariant: SerializeStruct<Ok = This.Ok, Error = This.Error>

    serializeBool(&mut this, v bool) Res<This.Ok, This.Error>
    serializeI8(&mut this, v i8) Res<This.Ok, This.Error>        // ... I16 I32 I64, U8 U16 U32 U64, F32 F64 the same way
    serializeChar(&mut this, v char) Res<This.Ok, This.Error>
    serializeStr(&mut this, v &str) Res<This.Ok, This.Error>
    serializeBytes(&mut this, v [&]u8) Res<This.Ok, This.Error>
    serializeNone(&mut this) Res<This.Ok, This.Error>
    serializeSome<T: Serialize>(&mut this, v &T) Res<This.Ok, This.Error>
    serializeUnitStruct(&mut this, name &'static str) Res<This.Ok, This.Error>
    serializeNewtype<T: Serialize>(&mut this, name &'static str, v &T) Res<This.Ok, This.Error>
    serializeUnitVariant(&mut this, typeName &'static str, index uint, name &'static str) Res<This.Ok, This.Error>
    serializeNewtypeVariant<T: Serialize>(&mut this, typeName &'static str, index uint, name &'static str, v &T) Res<This.Ok, This.Error>
    beginSeq(&mut this, len ?uint) Res<This.Seq, This.Error>               // `None` when the length is not known up front (`sizeHint` not exact, 2.4)
    beginTuple(&mut this, len uint) Res<This.Tuple, This.Error>
    beginMap(&mut this, len ?uint) Res<This.Map, This.Error>
    beginStruct(&mut this, name &'static str, fields uint) Res<This.Struct, This.Error>
    beginTupleVariant(&mut this, typeName &'static str, index uint, name &'static str, len uint) Res<This.TupleVariant, This.Error>
    beginStructVariant(&mut this, typeName &'static str, index uint, name &'static str, fields uint) Res<This.StructVariant, This.Error>

    // defaults a format may override: whether the format is meant for people (JSON) or machines (binary);
    // a type can choose a different representation, e.g. a timestamp as text vs integer
    isHumanReadable(&this) bool => true
}

pub trait SerializeSeq {
    type Ok
    type Error: SerError
    element<T: Serialize>(&mut this, v &T) Res<none, This.Error>
    end(this) Res<This.Ok, This.Error>
}
pub trait SerializeMap {
    type Ok
    type Error: SerError
    entry<K: Serialize, V: Serialize>(&mut this, key &K, value &V) Res<none, This.Error>
    end(this) Res<This.Ok, This.Error>
}
pub trait SerializeStruct {
    type Ok
    type Error: SerError
    field<T: Serialize>(&mut this, name &'static str, v &T) Res<none, This.Error>
    skipField(&mut this, name &'static str) Res<none, This.Error> => Ok      // a `#[skip]`ped field, for formats that care
    end(this) Res<This.Ok, This.Error>
}

pub trait SerError: Error {
    custom(msg impl Display) This               // a free-form error from a `Serialize` impl
}
```

The compound serializers consume themselves in `end(this)` (`this` by value, 2.3), so a value cannot be written twice or left open.

## 3. Deserialize, Deserializer and Visitor

A **visitor** is how a type tells a format what it expects without knowing the format. The type calls a `deserializeXxx(visitor)` *hint* on the `Deserializer`; the format reads its input and calls
the matching `visitXxx` on the visitor with what it found. A self-describing format (JSON) can ignore the hint and call `visitXxx` for whatever it sees (`deserializeAny`); a binary format
needs the hint to know what to read.

```
pub trait Deserialize&['de] {
    deserialize<D: Deserializer&'de>(deserializer &mut D) Res<This, D.Error>
}

// a value that can be deserialised without borrowing from the input: `T: DeserializeOwned` (Rust's `for<'de> Deserialize<'de>`)
pub trait DeserializeOwned: Deserialize&'static {}
<T: Deserialize&'static> T::impl DeserializeOwned {}          // blanket impl: every such `T` (2.3, generics in front of a bare-parameter head)

pub trait Deserializer&['de] {
    type Error: DeError

    deserializeAny<V: Visitor&'de>(&mut this, visitor V) Res<V.Value, This.Error>          // only for self-describing formats
    deserializeBool<V: Visitor&'de>(&mut this, visitor V) Res<V.Value, This.Error>
    deserializeI8<V: Visitor&'de>(&mut this, visitor V) Res<V.Value, This.Error>           // ... I16 I32 I64, U8 U16 U32 U64, F32 F64
    deserializeChar<V: Visitor&'de>(&mut this, visitor V) Res<V.Value, This.Error>
    deserializeStr<V: Visitor&'de>(&mut this, visitor V) Res<V.Value, This.Error>          // may call visitBorrowedStr / visitStr / visitOwnedStr
    deserializeBytes<V: Visitor&'de>(&mut this, visitor V) Res<V.Value, This.Error>
    deserializeOption<V: Visitor&'de>(&mut this, visitor V) Res<V.Value, This.Error>       // visitNone / visitSome
    deserializeUnitStruct<V: Visitor&'de>(&mut this, name &'static str, visitor V) Res<V.Value, This.Error>
    deserializeNewtype<V: Visitor&'de>(&mut this, name &'static str, visitor V) Res<V.Value, This.Error>
    deserializeSeq<V: Visitor&'de>(&mut this, visitor V) Res<V.Value, This.Error>
    deserializeTuple<V: Visitor&'de>(&mut this, len uint, visitor V) Res<V.Value, This.Error>
    deserializeMap<V: Visitor&'de>(&mut this, visitor V) Res<V.Value, This.Error>
    deserializeStruct<V: Visitor&'de>(&mut this, name &'static str, fields [&]&'static str, visitor V) Res<V.Value, This.Error>
    deserializeEnum<V: Visitor&'de>(&mut this, name &'static str, variants [&]&'static str, visitor V) Res<V.Value, This.Error>
    deserializeIdentifier<V: Visitor&'de>(&mut this, visitor V) Res<V.Value, This.Error>   // a field or variant name (or index, in binary formats)
    deserializeIgnored<V: Visitor&'de>(&mut this, visitor V) Res<V.Value, This.Error>      // read and discard a value of unknown type

    isHumanReadable(&this) bool => true
}

// every method has a default that reports "unexpected <kind>, expected <this visitor's expecting()>"
pub trait Visitor&['de] {
    type Value
    expecting(&this, f &mut Formatter) none                                         // "a string", "a map with fields a and b"

    visitBool<E: DeError>(this, v bool) Res<This.Value, E> => Err(E.invalidType(.Bool(v), &this))
    visitI64<E: DeError>(this, v i64) Res<This.Value, E> => Err(E.invalidType(.Int(v), &this))     // I8..I32 default to visitI64, as do the U and F widths
    visitU64<E: DeError>(this, v u64) Res<This.Value, E> => Err(E.invalidType(.Uint(v), &this))
    visitF64<E: DeError>(this, v f64) Res<This.Value, E> => Err(E.invalidType(.Float(v), &this))
    visitChar<E: DeError>(this, v char) Res<This.Value, E> => Err(E.invalidType(.Char(v), &this))
    visitStr<E: DeError>(this, v &str) Res<This.Value, E> => Err(E.invalidType(.Str(v), &this))
    visitBorrowedStr<E: DeError>(this, v &'de str) Res<This.Value, E> => this.visitStr(v)         // zero-copy when the input lives long enough
    visitOwnedStr<E: DeError>(this, v str) Res<This.Value, E> => this.visitStr(&v)
    visitBytes<E: DeError>(this, v [&]u8) Res<This.Value, E> => Err(E.invalidType(.Bytes, &this))
    visitNone<E: DeError>(this) Res<This.Value, E> => Err(E.invalidType(.None, &this))
    visitSome<D: Deserializer&'de>(this, d &mut D) Res<This.Value, D.Error> => Err(D.Error.invalidType(.Some, &this))
    visitSeq<A: SeqAccess&'de>(this, seq A) Res<This.Value, A.Error> => Err(A.Error.invalidType(.Seq, &this))
    visitMap<A: MapAccess&'de>(this, map A) Res<This.Value, A.Error> => Err(A.Error.invalidType(.Map, &this))
    visitEnum<A: EnumAccess&'de>(this, data A) Res<This.Value, A.Error> => Err(A.Error.invalidType(.Enum, &this))
}

pub trait SeqAccess&['de] {
    type Error: DeError
    nextElement<T: Deserialize&'de>(&mut this) Res<?T, This.Error>                // `None` at the end
    sizeHint(&this) ?uint => None
}
pub trait MapAccess&['de] {
    type Error: DeError
    nextKey<K: Deserialize&'de>(&mut this) Res<?K, This.Error>
    nextValue<V: Deserialize&'de>(&mut this) Res<V, This.Error>                    // only after `nextKey`
    nextEntry<K: Deserialize&'de, V: Deserialize&'de>(&mut this) Res<?(K, V), This.Error>
    sizeHint(&this) ?uint => None
}
pub trait EnumAccess&['de] {
    type Error: DeError
    type Variant: VariantAccess<Error = This.Error>&'de
    variant<V: Deserialize&'de>(this) Res<(V, This.Variant), This.Error>           // identifies the variant (name or index), then gives access to its payload
}
pub trait VariantAccess&['de] {
    type Error: DeError
    unitVariant(this) Res<none, This.Error>
    newtypeVariant<T: Deserialize&'de>(this) Res<T, This.Error>
    tupleVariant<V: Visitor&'de>(this, len uint, visitor V) Res<V.Value, This.Error>
    structVariant<V: Visitor&'de>(this, fields [&]&'static str, visitor V) Res<V.Value, This.Error>
}

pub trait DeError: Error {
    custom(msg impl Display) This
    invalidType(unexpected Unexpected, expected &impl Visitor) This                   // "invalid type: string \"a\", expected an integer"
    invalidValue(unexpected Unexpected, expected &impl Visitor) This
    invalidLength(len uint, expected &impl Visitor) This
    unknownVariant(name &str, expected [&]&'static str) This
    unknownField(name &str, expected [&]&'static str) This
    missingField(name &'static str) This
    duplicateField(name &'static str) This
}

// what a format found, used only for messages
pub enum Unexpected(Bool(bool), Int(i64), Uint(u64), Float(f64), Char(char), Str(&str), Bytes, None, Some, Seq, Map, Enum)
```

## 4. How the implicit impls are generated

The default bodies are written with `const` reflection (5.13) in the library, once per shape, so no format and no user type contains any derive code.

- **Struct.** `serialize` calls `beginStruct(name, n)`, then `field(name, &this.f)` for every field that is not `#[skip(Serialize)]`, then `end()`.
  `deserialize` calls `deserializeStruct(name, fieldNames, visitor)` with a library visitor `StructVisitor<T>`. Its `visitMap` reads keys (`nextKey` as an identifier), matches each against the field names with a `const match`,
  stores the value in a slot, rejects duplicates (`duplicateField`), and at the end builds `T`, filling a missing field from its `#[default]` or `Type.()` for a skipped one, else `missingField(name)`.
  Its `visitSeq` reads the fields in declaration order (binary formats).
- **Enums** (one kind since O111). An enum where no variant has a payload is written as unit variants; one with any payload uses the same calls per variant. `serialize` picks `serializeUnitVariant` / `serializeNewtypeVariant` / `beginTupleVariant` / `beginStructVariant` from the variant's payload shape; `deserialize` calls `deserializeEnum(name, variantNames, visitor)`
  and the library `EnumVisitor<T>` uses `EnumAccess.variant` to find the variant, then the matching `VariantAccess` method for its payload.
- **`distinct` and newtypes** go through `serializeNewtype` / `deserializeNewtype`.
- **Sequences, maps, options, tuples, scalars and text** are ordinary hand-written library impls (`<T: Serialize> []T::impl Serialize { .. }`, etc.), as in serde.

### What the library relies on (5.13)

`StructVisitor<T>` needs a **state per field** (`?F1, ?F2, ..`) while it reads a map in any order. `const` code cannot declare items or name generated locals, so it **computes an anonymous tuple type** (5.13, "Computing types"):

```
const Slots := tupleOf(for f in T.type.fields() => optionOf(f.ty))     // (?A, ?B, ..)
mut slots Slots := Slots.()                                            // all None
// in the unrolled `const match` for field name `names[i]`:  slots[i] = Some(nextValue<f.ty>()?)
// at the end `T.type.construct(slots)` builds the value: a `None` slot takes `#[default]` or, for `#[skip]`, `Type.()`; otherwise `Err(fieldName)` becomes `missingField(fieldName)` (5.13)
```

No runtime allocation and no type erasure: the slot tuple is as large as the fields need.

## 5. Attributes read by the default bodies

| attribute | where | effect |
|---|---|---|
| `#[skip(Serialize, Deserialize)]` | field, variant payload | left out; `Type.()` (or `#[default]`) on the way back (5.14) |
| `#[rename("x")]` | field, variant | the name a format sees; `#[rename(serialize: "x", deserialize: "y")]` for different ones |
| `#[default]` / `#[default(expr)]` | field | used when the input has no such field (missing field is otherwise an error) |
| `#[flatten]` | struct field of struct type | the inner fields appear at the outer level (needs `deserializeMap`) |
| `#[tag("kind")]`, `#[untagged]` | enum with payloads | internally tagged / untagged representation (later) |

`#[rename]`, `#[default]`, `#[flatten]`, `#[tag]` are ordinary attributes (5.11): token trees the library's `const` code reads with `field.attrs.attr("rename")`.

## 6. Writing a format

A format is one crate with a `Serializer` and a `Deserializer` (usually two small structs) plus two entry points. It never mentions a user type.

```
// package json
pub toString<T: Serialize>(value &T) Res<str, JsonError> {
    mut out := Writer.make()
    value.serialize(&mut out)?
    Ok(out.finish())
}

pub fromStr<T: Deserialize&'a>(text &'a str) Res<T, JsonError> {
    mut reader := Reader.make(text)
    value := T.deserialize(&mut reader)?
    reader.expectEnd()?
    Ok(value)
}
```

`Writer` implements `Serializer` with `Ok = none`, appends to a `StringBuilder`, and uses `SeqWriter`/`MapWriter`/`StructWriter` helpers for the `begin*` calls.
`Reader` implements `Deserializer&'a` and is self-describing, so most `deserializeXxx` hints forward to `deserializeAny`.

## 7. Open questions

Parked until the compiler in sol has dependencies (O183).


1. ~~Type-computing `const` code~~: decided, allowed (5.13 "Computing types").
2. **Integer widths in the visitor.** `visitI64`, `visitU64`, `visitF64` with defaults for the narrower widths keeps visitors short; full `visitI8`..`visitF32` would match serde exactly. Recommended: the short form.
3. **`Unexpected` in messages** builds a string; whether faults carry a source position is the format's `Error` type's business.
4. **Borrowing.** `Visitor.visitBorrowedStr(&'de str)` gives zero-copy; `DeserializeOwned` is the escape hatch for `fromStr` into an owned type from a temporary buffer.
5. ~~Where it lives~~: decided, the crate `serde`, outside `std` and the prelude (O183).
6. **`#[tag]` / `#[untagged]` / `#[flatten]`** are later; the first version can ship with `skip`, `rename`, `default`.
