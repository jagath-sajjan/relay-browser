use std::{fmt, marker::PhantomData};

use serde::{
    Deserialize, Deserializer, Serialize,
    de::{Error, IntoDeserializer, MapAccess, SeqAccess, Visitor, value::MapAccessDeserializer},
};

use crate::{address, privacy, viewport::Size};

pub const VERSION: u16 = 1;
pub const MAX_BYTES: usize = 1024 * 1024;
pub const MAX_EVENTS: usize = 1024;
pub const MAX_DURATION_MS: u32 = 24 * 60 * 60 * 1000;

// Derived struct deserializers accept positional arrays as well as JSON objects.
#[derive(Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
struct Object<T>(#[serde(deserialize_with = "object")] T);

fn variant<'de, T: Deserialize<'de>, D: Deserializer<'de>>(input: D) -> Result<T, D::Error> {
    T::deserialize(String::deserialize(input)?.into_deserializer())
}

fn object<'de, T: Deserialize<'de>, D: Deserializer<'de>>(input: D) -> Result<T, D::Error> {
    struct Fields<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Fields<T> {
        type Value = T;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a JSON object")
        }

        fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<T, M::Error> {
            T::deserialize(MapAccessDeserializer::new(map))
        }
    }
    input.deserialize_map(Fields(PhantomData))
}

fn optional_object<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    input: D,
) -> Result<Option<T>, D::Error> {
    Ok(Option::<Object<T>>::deserialize(input)?.map(|Object(value)| value))
}

fn events<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<Entry>, D::Error> {
    struct Events;
    impl<'de> Visitor<'de> for Events {
        type Value = Vec<Entry>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a bounded array of session events")
        }

        fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Self::Value, S::Error> {
            let mut events = Vec::new();
            while let Some(Object(entry)) = seq.next_element()? {
                if events.len() == MAX_EVENTS {
                    return Err(S::Error::custom("Too many session events"));
                }
                events.push(entry);
            }
            Ok(events)
        }
    }
    input.deserialize_seq(Events)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    Webkit,
    Webview2,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub version: u16,
    pub origin: String,
    pub initial_page: String,
    #[serde(deserialize_with = "object")]
    pub viewport: Size,
    #[serde(deserialize_with = "variant")]
    pub engine: Engine,
    #[serde(deserialize_with = "events")]
    pub events: Vec<Entry>,
}

impl Session {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.version != VERSION {
            return Err("Unsupported session version");
        }
        if self.origin.len() > 64 || address::origin(&address::parse(&self.origin)?) != self.origin
        {
            return Err("Expected a canonical local origin");
        }
        if !privacy::portable_path(&self.initial_page) {
            return Err("Invalid or private initial page");
        }
        self.viewport.validate()?;
        if self.events.len() > MAX_EVENTS {
            return Err("Too many session events");
        }
        let mut previous = 0;
        for (index, entry) in self.events.iter().enumerate() {
            if !(previous..=MAX_DURATION_MS).contains(&entry.at_ms) {
                return Err("Invalid event time or order");
            }
            previous = entry.at_ms;
            match &entry.event {
                Event::Click {
                    target: Some(target),
                } if !target.is_valid() => {
                    return Err("Invalid or private click target");
                }
                Event::Navigate { page, .. } if !privacy::portable_path(page) => {
                    return Err("Invalid or private navigation");
                }
                Event::Failure {
                    status, path, link, ..
                } => {
                    if !failure_status(*status) {
                        return Err("Invalid failure status");
                    }
                    if path.as_ref().is_some_and(|p| !privacy::portable_path(p)) {
                        return Err("Invalid or private request path");
                    }
                    if let Some(link) = link
                        && (link.click == 0
                            || link.click > index
                            || !matches!(self.events[link.click - 1].event, Event::Click { .. }))
                    {
                        return Err("Failure must reference a previous click");
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn from_bytes(data: &[u8]) -> Result<Self, &'static str> {
        if data.len() > MAX_BYTES {
            return Err("Session exceeds 1 MiB");
        }
        let Object(session): Object<Self> =
            serde_json::from_slice(data).map_err(|_| "Invalid session format")?;
        session.validate()?;
        Ok(session)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, &'static str> {
        self.validate()?;
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|_| "Cannot encode session")?;
        bytes.push(b'\n');
        if bytes.len() > MAX_BYTES {
            return Err("Session exceeds 1 MiB");
        }
        Ok(bytes)
    }
}

pub fn failure_status(status: u16) -> bool {
    status == 0 || (400..=599).contains(&status)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub at_ms: u32,
    #[serde(deserialize_with = "object")]
    pub event: Event,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    Click {
        #[serde(default, deserialize_with = "optional_object")]
        target: Option<Target>,
    },
    Navigate {
        page: String,
        #[serde(deserialize_with = "variant")]
        via: Navigation,
    },
    Failure {
        #[serde(deserialize_with = "variant")]
        source: Source,
        status: u16,
        path: Option<String>,
        #[serde(default, deserialize_with = "optional_object")]
        link: Option<Link>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Navigation {
    Open,
    Back,
    Forward,
    Reload,
    Observed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Fetch,
    Xhr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub click: usize,
    #[serde(deserialize_with = "variant")]
    pub evidence: Evidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    Dispatch,
    Recent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub tag: String,
    #[serde(deserialize_with = "variant")]
    pub by: Attribute,
    pub value: String,
}

impl Target {
    pub fn is_valid(&self) -> bool {
        self.tag
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_lowercase)
            && self.tag.len() <= 32
            && self
                .tag
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && privacy::portable_key(&self.value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Attribute {
    Id,
    DataTestid,
    DataTest,
    DataRelay,
}
