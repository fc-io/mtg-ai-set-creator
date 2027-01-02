//! A translation's unknown fields ([`super::Translation::extra`]), in a
//! box only when there are any. Nearly every translation has none, and a
//! pool holds ten translations of each of its tens of thousands of cards:
//! an empty table's room (80 bytes, inline) was most of a translation's
//! own. The same table to read and write ([`Deref`], [`DerefMut`]) and the
//! same fields in a file, byte for byte ([`Serialize`] as the table).

use std::ops::{Deref, DerefMut};
use std::sync::LazyLock;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A table of fields that is no room while it is empty.
#[derive(Clone, Default)]
pub struct Extra(Option<Box<toml::Table>>);

/// What an empty [`Extra`] reads as.
static EMPTY: LazyLock<toml::Table> = LazyLock::new(toml::Table::new);

impl Extra {
    /// Leaves it empty, its room let go of.
    pub fn clear(&mut self) {
        self.0 = None;
    }

    /// The fields as a table of their own.
    pub fn into_table(self) -> toml::Table {
        self.0.map(|table| *table).unwrap_or_default()
    }
}

impl Deref for Extra {
    type Target = toml::Table;

    fn deref(&self) -> &toml::Table {
        self.0.as_deref().unwrap_or(&EMPTY)
    }
}

impl DerefMut for Extra {
    fn deref_mut(&mut self) -> &mut toml::Table {
        self.0.get_or_insert_with(Default::default)
    }
}

impl From<toml::Table> for Extra {
    fn from(table: toml::Table) -> Extra {
        Extra((!table.is_empty()).then(|| Box::new(table)))
    }
}

/// Equal when their fields are, however they are kept.
impl PartialEq for Extra {
    fn eq(&self, other: &Extra) -> bool {
        **self == **other
    }
}

impl PartialEq<toml::Table> for Extra {
    fn eq(&self, other: &toml::Table) -> bool {
        **self == *other
    }
}

/// As the table.
impl std::fmt::Debug for Extra {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(f)
    }
}

impl Serialize for Extra {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (**self).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Extra {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Extra, D::Error> {
        toml::Table::deserialize(deserializer).map(Extra::from)
    }
}
