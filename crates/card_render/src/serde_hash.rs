//! A value's serde data as compact bytes to hash, for the render cache's
//! key ([`crate::cache_key`]): the fields TOML would write (the same
//! `skip_serializing_if`s, in the same order), each tagged with its kind
//! and its length, so two values give the same bytes only if their serde
//! data is the same, with none of TOML's formatting.

use std::fmt::Display;

use serde::Serialize;
use serde::ser::{self, SerializeMap as _};

/// `value`'s serde data, tagged ([`Bytes`]).
pub(crate) fn bytes<T: Serialize + ?Sized>(value: &T) -> Vec<u8> {
    let mut out = Bytes(Vec::with_capacity(4096));
    if value.serialize(&mut out).is_err() {
        // A value that can't be serialized (none of the app's) still gets
        // bytes of its own: what came before, marked as cut short.
        out.0.push(FAILED);
    }
    out.0
}

// Each item starts with its kind; a sequence or a map ends with `END`,
// which no item starts with, so no two items' bytes run into each other.
const BOOL: u8 = 1;
const INT: u8 = 2;
const INT128: u8 = 3;
const UINT: u8 = 4;
const UINT128: u8 = 5;
const F32: u8 = 6;
const F64: u8 = 7;
const CHAR: u8 = 8;
const STR: u8 = 9;
const BYTES: u8 = 10;
const NONE: u8 = 11;
const SOME: u8 = 12;
const UNIT: u8 = 13;
const UNIT_STRUCT: u8 = 14;
const UNIT_VARIANT: u8 = 15;
const NEWTYPE_STRUCT: u8 = 16;
const NEWTYPE_VARIANT: u8 = 17;
const SEQ: u8 = 18;
const TUPLE: u8 = 19;
const TUPLE_STRUCT: u8 = 20;
const TUPLE_VARIANT: u8 = 21;
const MAP: u8 = 22;
const STRUCT: u8 = 23;
const STRUCT_VARIANT: u8 = 24;
const END: u8 = 0xfe;
const FAILED: u8 = 0xff;

struct Bytes(Vec<u8>);

impl Bytes {
    fn tag(&mut self, tag: u8) {
        self.0.push(tag);
    }

    fn text(&mut self, text: &[u8]) {
        self.0.extend_from_slice(&(text.len() as u64).to_le_bytes());
        self.0.extend_from_slice(text);
    }

    fn named(&mut self, tag: u8, name: &str) {
        self.tag(tag);
        self.text(name.as_bytes());
    }

    fn variant(&mut self, tag: u8, name: &str, index: u32, variant: &str) {
        self.named(tag, name);
        self.0.extend_from_slice(&index.to_le_bytes());
        self.text(variant.as_bytes());
    }
}

#[derive(Debug)]
pub(crate) struct Error;

impl Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the value could not be serialized")
    }
}

impl std::error::Error for Error {}

impl ser::Error for Error {
    fn custom<T: Display>(_: T) -> Self {
        Error
    }
}

type Done = Result<(), Error>;

impl ser::Serializer for &mut Bytes {
    type Ok = ();
    type Error = Error;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    fn serialize_bool(self, v: bool) -> Done {
        self.tag(BOOL);
        self.0.push(v as u8);
        Ok(())
    }

    fn serialize_i8(self, v: i8) -> Done {
        self.serialize_i64(v.into())
    }

    fn serialize_i16(self, v: i16) -> Done {
        self.serialize_i64(v.into())
    }

    fn serialize_i32(self, v: i32) -> Done {
        self.serialize_i64(v.into())
    }

    fn serialize_i64(self, v: i64) -> Done {
        self.tag(INT);
        self.0.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_i128(self, v: i128) -> Done {
        self.tag(INT128);
        self.0.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_u8(self, v: u8) -> Done {
        self.serialize_u64(v.into())
    }

    fn serialize_u16(self, v: u16) -> Done {
        self.serialize_u64(v.into())
    }

    fn serialize_u32(self, v: u32) -> Done {
        self.serialize_u64(v.into())
    }

    fn serialize_u64(self, v: u64) -> Done {
        self.tag(UINT);
        self.0.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_u128(self, v: u128) -> Done {
        self.tag(UINT128);
        self.0.extend_from_slice(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_f32(self, v: f32) -> Done {
        self.tag(F32);
        self.0.extend_from_slice(&v.to_bits().to_le_bytes());
        Ok(())
    }

    fn serialize_f64(self, v: f64) -> Done {
        self.tag(F64);
        self.0.extend_from_slice(&v.to_bits().to_le_bytes());
        Ok(())
    }

    fn serialize_char(self, v: char) -> Done {
        self.tag(CHAR);
        self.0.extend_from_slice(&u32::from(v).to_le_bytes());
        Ok(())
    }

    fn serialize_str(self, v: &str) -> Done {
        self.tag(STR);
        self.text(v.as_bytes());
        Ok(())
    }

    fn serialize_bytes(self, v: &[u8]) -> Done {
        self.tag(BYTES);
        self.text(v);
        Ok(())
    }

    fn serialize_none(self) -> Done {
        self.tag(NONE);
        Ok(())
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Done {
        self.tag(SOME);
        value.serialize(self)
    }

    fn serialize_unit(self) -> Done {
        self.tag(UNIT);
        Ok(())
    }

    fn serialize_unit_struct(self, name: &'static str) -> Done {
        self.named(UNIT_STRUCT, name);
        Ok(())
    }

    fn serialize_unit_variant(self, name: &'static str, index: u32, variant: &'static str) -> Done {
        self.variant(UNIT_VARIANT, name, index, variant);
        Ok(())
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(self, name: &'static str, value: &T) -> Done {
        self.named(NEWTYPE_STRUCT, name);
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
        value: &T,
    ) -> Done {
        self.variant(NEWTYPE_VARIANT, name, index, variant);
        value.serialize(self)
    }

    fn serialize_seq(self, _len: Option<usize>) -> Result<Self, Error> {
        self.tag(SEQ);
        Ok(self)
    }

    fn serialize_tuple(self, _len: usize) -> Result<Self, Error> {
        self.tag(TUPLE);
        Ok(self)
    }

    fn serialize_tuple_struct(self, name: &'static str, _len: usize) -> Result<Self, Error> {
        self.named(TUPLE_STRUCT, name);
        Ok(self)
    }

    fn serialize_tuple_variant(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Self, Error> {
        self.variant(TUPLE_VARIANT, name, index, variant);
        Ok(self)
    }

    fn serialize_map(self, _len: Option<usize>) -> Result<Self, Error> {
        self.tag(MAP);
        Ok(self)
    }

    fn serialize_struct(self, name: &'static str, _len: usize) -> Result<Self, Error> {
        self.named(STRUCT, name);
        Ok(self)
    }

    fn serialize_struct_variant(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Self, Error> {
        self.variant(STRUCT_VARIANT, name, index, variant);
        Ok(self)
    }
}

impl ser::SerializeSeq for &mut Bytes {
    type Ok = ();
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Done {
        value.serialize(&mut **self)
    }

    fn end(self) -> Done {
        self.tag(END);
        Ok(())
    }
}

impl ser::SerializeTuple for &mut Bytes {
    type Ok = ();
    type Error = Error;

    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Done {
        value.serialize(&mut **self)
    }

    fn end(self) -> Done {
        self.tag(END);
        Ok(())
    }
}

impl ser::SerializeTupleStruct for &mut Bytes {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Done {
        value.serialize(&mut **self)
    }

    fn end(self) -> Done {
        self.tag(END);
        Ok(())
    }
}

impl ser::SerializeTupleVariant for &mut Bytes {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Done {
        value.serialize(&mut **self)
    }

    fn end(self) -> Done {
        self.tag(END);
        Ok(())
    }
}

impl ser::SerializeMap for &mut Bytes {
    type Ok = ();
    type Error = Error;

    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Done {
        key.serialize(&mut **self)
    }

    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Done {
        value.serialize(&mut **self)
    }

    fn end(self) -> Done {
        self.tag(END);
        Ok(())
    }
}

impl ser::SerializeStruct for &mut Bytes {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, value: &T) -> Done {
        self.serialize_entry(key, value)
    }

    fn end(self) -> Done {
        self.tag(END);
        Ok(())
    }
}

impl ser::SerializeStructVariant for &mut Bytes {
    type Ok = ();
    type Error = Error;

    fn serialize_field<T: Serialize + ?Sized>(&mut self, key: &'static str, value: &T) -> Done {
        self.serialize_entry(key, value)
    }

    fn end(self) -> Done {
        self.tag(END);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use card::Card;

    use super::bytes;

    #[test]
    fn equal_cards_give_the_same_bytes_and_any_change_other_ones() {
        let text = "name = \"Bolt\"\nrules_text = \"Deal 3.\"\nodd = [1, 2.5, \"x\"]\n\n[lang.sv]\nname = \
                    \"Blixt\"\n\n[extra_table]\nwhen = 1979-05-27\n";
        let card = Card::from_toml(text).unwrap();
        assert_eq!(bytes(&card), bytes(&Card::from_toml(text).unwrap()));
        let mut changes: Vec<Card> = Vec::new();
        let edit = |f: &dyn Fn(&mut Card)| {
            let mut changed = card.clone();
            f(&mut changed);
            changed
        };
        changes.push(edit(&|c| c.name = "Bolt ".into()));
        changes.push(edit(&|c| c.rules_text = None));
        changes.push(edit(&|c| c.rules_text = Some(String::new())));
        changes.push(edit(&|c| c.lang.get_mut("sv").unwrap().name = Some("Blixten".into())));
        changes.push(edit(&|c| c.lang.get_mut("sv").unwrap().rules_text = Some("Blixt".into())));
        changes.push(edit(&|c| {
            c.extra.insert("odd".into(), toml::Value::Array(vec![1.into(), 2.5.into()]));
        }));
        changes.push(edit(&|c| {
            c.extra.insert("odd".into(), toml::Value::Array(vec![1.into(), "2.5".into(), "x".into()]));
        }));
        let mut seen = vec![bytes(&card)];
        for changed in &changes {
            let b = bytes(changed);
            assert!(!seen.contains(&b), "{changed:?}");
            seen.push(b);
        }
    }

    /// Two strings split differently never give the same bytes.
    #[test]
    fn strings_are_kept_apart() {
        let a = bytes(&("ab", "c"));
        let b = bytes(&("a", "bc"));
        assert_ne!(a, b);
        assert_ne!(bytes(&vec!["a", "b"]), bytes(&vec!["ab"]));
        assert_ne!(bytes(&(Some(1u8), None::<u8>)), bytes(&(None::<u8>, Some(1u8))));
    }
}
