//! Identifiers. Item ids are `"<source>:<id>"` strings on the wire so they are
//! stable in SQLite, URLs, sync messages and the Android Auto browse tree.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::Error;

/// A plugin's stable id, e.g. `ytmusic`, `local`, `downloads`.
/// Lowercase ASCII letters, digits and `-` only; never contains `:`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SourceId(String);

impl SourceId {
    pub fn new(id: impl Into<String>) -> crate::Result<Self> {
        let id = id.into();
        let ok = !id.is_empty()
            && id.len() <= 32
            && id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if ok {
            Ok(Self(id))
        } else {
            Err(Error::invalid(format!("bad source id {id:?}")))
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SourceId {
    type Error = Error;
    fn try_from(s: String) -> crate::Result<Self> {
        Self::new(s)
    }
}
impl From<SourceId> for String {
    fn from(s: SourceId) -> Self {
        s.0
    }
}
impl fmt::Display for SourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

macro_rules! item_id {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name {
            source: SourceId,
            local: String,
        }

        impl $name {
            pub fn new(source: SourceId, local: impl Into<String>) -> crate::Result<Self> {
                let local = local.into();
                if local.is_empty() {
                    return Err(Error::invalid(concat!(stringify!($name), " has empty local id")));
                }
                Ok(Self { source, local })
            }
            pub fn source(&self) -> &SourceId {
                &self.source
            }
            /// The id inside its source (may itself contain `:` or `/`).
            pub fn local(&self) -> &str {
                &self.local
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}:{}", self.source, self.local)
            }
        }

        impl FromStr for $name {
            type Err = Error;
            /// Splits on the first `:` only, so local ids may contain colons.
            fn from_str(s: &str) -> crate::Result<Self> {
                let (src, local) = s
                    .split_once(':')
                    .ok_or_else(|| Error::invalid(format!("{s:?} is not <source>:<id>")))?;
                Self::new(SourceId::new(src)?, local)
            }
        }

        impl TryFrom<String> for $name {
            type Error = Error;
            fn try_from(s: String) -> crate::Result<Self> {
                s.parse()
            }
        }
        impl From<$name> for String {
            fn from(id: $name) -> Self {
                id.to_string()
            }
        }
    };
}

item_id!(
    /// `ytmusic:Jb6gcoR266U`, `local:<path hash>`, `downloads:<row id>`.
    TrackId
);
item_id!(AlbumId);
item_id!(ArtistId);
item_id!(PlaylistId);

/// Unique per queue slot, so the same track can be queued twice and removing
/// or moving one copy never touches the other. Never reused within a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct QueueEntryId(pub u64);

/// A device taking part in Connect sync. Generated once per install, stored locally.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeviceId(pub String);

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_id_roundtrip_keeps_colons_in_local_part() {
        let id: TrackId = "local:C:/Music/a.flac".parse().unwrap();
        assert_eq!(id.source().as_str(), "local");
        assert_eq!(id.local(), "C:/Music/a.flac");
        assert_eq!(id.to_string(), "local:C:/Music/a.flac");
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, "\"local:C:/Music/a.flac\"");
        assert_eq!(serde_json::from_str::<TrackId>(&json).unwrap(), id);
    }

    #[test]
    fn rejects_bad_ids() {
        assert!("noseparator".parse::<TrackId>().is_err());
        assert!("ytmusic:".parse::<TrackId>().is_err());
        assert!("YT:abc".parse::<TrackId>().is_err());
        assert!(serde_json::from_str::<TrackId>("\"bad\"").is_err());
    }
}
