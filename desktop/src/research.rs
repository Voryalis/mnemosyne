use serde::Deserialize;
use serde_json::{Value, json};

const LIMIT: usize = 20;
const NOTE_CHUNK: usize = 2048;
const MAX_NOTE_OFFSET: usize = 5_000_000;

#[derive(Clone, PartialEq, Eq)]
pub enum Query {
    Collections {
        start: usize,
    },
    References {
        collection: Option<String>,
        start: usize,
    },
    Search {
        query: String,
        start: usize,
    },
    Detail {
        key: String,
    },
    Children {
        key: String,
        kind: ChildKind,
        start: usize,
    },
    Note {
        key: String,
        offset: usize,
    },
    Duplicates,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChildKind {
    Attachments,
    Notes,
}

impl Query {
    pub fn call(&self, library: &str) -> (&'static str, Value) {
        match self {
            Self::Collections { start } => (
                "list_collections",
                json!({"library": library, "start": start, "limit": LIMIT}),
            ),
            Self::References { collection, start } => {
                let mut arguments = json!({"library": library, "start": start, "limit": LIMIT});
                if let Some(collection) = collection {
                    arguments["collection"] = json!(collection);
                }
                ("list_references", arguments)
            }
            Self::Search { query, start } => (
                "search",
                json!({"library": library, "query": query, "start": start, "limit": LIMIT}),
            ),
            Self::Detail { key } => ("get_reference", json!({"library": library, "key": key})),
            Self::Children {
                key,
                kind: ChildKind::Attachments,
                start,
            } => (
                "list_attachments",
                json!({"library": library, "key": key, "start": start, "limit": LIMIT}),
            ),
            Self::Children {
                key,
                kind: ChildKind::Notes,
                start,
            } => (
                "list_notes",
                json!({"library": library, "parent": key, "start": start, "limit": LIMIT}),
            ),
            Self::Note { key, offset } => (
                "read_note",
                json!({"library": library, "key": key, "offset": offset, "chars": NOTE_CHUNK}),
            ),
            Self::Duplicates => (
                "detect_duplicates",
                json!({"library": library, "limit": 100}),
            ),
        }
    }

    pub fn page(&self, start: usize) -> Option<Self> {
        match self {
            Self::Collections { .. } => Some(Self::Collections { start }),
            Self::References { collection, .. } => Some(Self::References {
                collection: collection.clone(),
                start,
            }),
            Self::Search { query, .. } => Some(Self::Search {
                query: query.clone(),
                start,
            }),
            Self::Children { key, kind, .. } => Some(Self::Children {
                key: key.clone(),
                kind: *kind,
                start,
            }),
            Self::Note { key, .. } if start <= MAX_NOTE_OFFSET => Some(Self::Note {
                key: key.clone(),
                offset: start,
            }),
            Self::Detail { .. } | Self::Note { .. } | Self::Duplicates => None,
        }
    }

    pub fn start(&self) -> usize {
        match self {
            Self::Collections { start }
            | Self::References { start, .. }
            | Self::Search { start, .. }
            | Self::Children { start, .. } => *start,
            Self::Note { offset, .. } => *offset,
            _ => 0,
        }
    }

    pub fn drills_from(&self, previous: &Self) -> bool {
        matches!(
            (self, previous),
            (
                Self::References {
                    collection: Some(_),
                    ..
                },
                Self::Collections { .. }
            ) | (
                Self::Detail { .. },
                Self::References { .. } | Self::Search { .. } | Self::Duplicates
            ) | (Self::Children { .. }, Self::Detail { .. })
                | (
                    Self::Note { .. },
                    Self::Children {
                        kind: ChildKind::Notes,
                        ..
                    }
                )
        )
    }
}

pub fn update_offsets(offsets: &mut Vec<usize>, previous: usize, current: usize) {
    if current > previous {
        if offsets.len() == 256 {
            offsets.remove(0);
        }
        offsets.push(previous);
    } else if current < previous {
        offsets.pop();
    }
}

#[derive(Deserialize)]
pub struct Item<T> {
    pub key: String,
    pub data: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub name: String,
    #[serde(default)]
    pub parent_collection: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_start: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub results: Vec<SearchHit>,
    pub next_start: Option<usize>,
}

#[derive(Deserialize)]
pub struct SearchHit {
    pub id: String,
    pub title: String,
}

impl SearchHit {
    pub fn key(&self, library: &str) -> Option<&str> {
        let (route, key) = self.id.split_once('/')?;
        (route == library && valid_item_key(key)).then_some(key)
    }
}

pub fn valid_item_key(key: &str) -> bool {
    key.len() == 8
        && key
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Reference {
    pub title: String,
    pub date: String,
    #[serde(rename = "DOI")]
    pub doi: String,
    pub url: String,
    pub creators: Vec<Creator>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Creator {
    pub name: String,
    pub first_name: String,
    pub last_name: String,
}

impl Reference {
    pub fn authors(&self) -> String {
        self.creators
            .iter()
            .map(|creator| {
                if creator.name.is_empty() {
                    format!("{} {}", creator.first_name, creator.last_name)
                        .trim()
                        .to_owned()
                } else {
                    creator.name.clone()
                }
            })
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn citation(&self) -> String {
        [
            self.authors(),
            self.date.clone(),
            self.title.clone(),
            self.doi.clone(),
            self.url.clone(),
        ]
        .into_iter()
        .filter(|field| !field.is_empty())
        .collect::<Vec<_>>()
        .join(". ")
    }
}

#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[derive(Default)]
pub struct Child {
    pub key: String,
    pub title: String,
    pub filename: String,
    pub content_type: String,
}

pub enum Reply {
    Collections(Page<Item<Collection>>),
    References(Page<Item<Reference>>),
    Search(SearchPage),
    Detail(Item<Reference>),
    Children(ChildKind, Page<Child>),
    Note(NoteChunk),
    Duplicates(DuplicateScan),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteChunk {
    pub text: String,
    pub offset: usize,
    pub next_offset: Option<usize>,
    pub truncated: bool,
}

#[derive(Deserialize)]
pub struct DuplicateScan {
    pub matches: Vec<DuplicateGroup>,
    pub scanned: usize,
}

#[derive(Deserialize)]
pub struct DuplicateGroup {
    pub field: String,
    pub value: String,
    pub keys: Vec<String>,
}

impl Reply {
    pub fn parse(query: &Query, data: Value) -> Result<Self, serde_json::Error> {
        match query {
            Query::Collections { .. } => serde_json::from_value(data).map(Self::Collections),
            Query::References { .. } => serde_json::from_value(data).map(Self::References),
            Query::Search { .. } => serde_json::from_value(data).map(Self::Search),
            Query::Detail { .. } => serde_json::from_value(data).map(Self::Detail),
            Query::Children { kind, .. } => {
                serde_json::from_value(data).map(|page| Self::Children(*kind, page))
            }
            Query::Note { offset, .. } => {
                let chunk: NoteChunk = serde_json::from_value(data)?;
                if chunk.offset != *offset || chunk.text.encode_utf16().count() > NOTE_CHUNK {
                    return Err(serde::de::Error::custom("Invalid note response bounds"));
                }
                Ok(Self::Note(chunk))
            }
            Query::Duplicates => serde_json::from_value(data).map(Self::Duplicates),
        }
    }

    pub fn next(&self, query: &Query) -> Option<Query> {
        let start = match self {
            Self::Collections(page) => page.next_start,
            Self::References(page) => page.next_start,
            Self::Search(page) => page.next_start,
            Self::Children(_, page) => page.next_start,
            Self::Note(chunk) => chunk.next_offset.filter(|next| {
                !chunk.truncated
                    && chunk.offset.checked_add(chunk.text.encode_utf16().count()) == Some(*next)
            }),
            Self::Detail(_) | Self::Duplicates(_) => None,
        }?;
        (start > query.start()).then(|| query.page(start)).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagination_and_authorized_search_ids_match_mcp_schema() {
        let query = Query::References {
            collection: Some("FIXTURE1".into()),
            start: 20,
        };
        let (tool, args) = query.call("group:42");
        assert_eq!(tool, "list_references");
        assert_eq!(
            args,
            json!({"library":"group:42","collection":"FIXTURE1","start":20,"limit":20})
        );
        assert_eq!(query.page(0).unwrap().start(), 0);
        let empty = Reply::parse(&query, json!({"items": [], "nextStart": 20})).unwrap();
        assert!(empty.next(&query).is_none());
        let next = Reply::parse(&query, json!({"items": [], "nextStart": 40})).unwrap();
        assert_eq!(next.next(&query).unwrap().start(), 40);
        let hit = SearchHit {
            id: "group:42/ABCDEFG2".into(),
            title: "Synthetic".into(),
        };
        assert!(hit.key("group:4").is_none());
        assert_eq!(hit.key("group:42"), Some("ABCDEFG2"));
        assert!(!valid_item_key("abcdefg2"));
    }

    #[test]
    fn previous_page_uses_visited_offsets_for_short_pages() {
        let mut offsets = Vec::new();
        update_offsets(&mut offsets, 0, 7);
        update_offsets(&mut offsets, 7, 27);
        assert_eq!(offsets, [0, 7]);
        update_offsets(&mut offsets, 27, 7);
        assert_eq!(offsets, [0]);
    }

    #[test]
    fn note_reads_use_bounded_utf16_offsets() {
        let query = Query::Note {
            key: "FIXTURE1".into(),
            offset: 7,
        };
        assert_eq!(
            query.call("group:42"),
            (
                "read_note",
                json!({"library":"group:42","key":"FIXTURE1","offset":7,"chars":2048}),
            )
        );
        let data = json!({"text":"📚x","offset":7,"nextOffset":10,"truncated":false});
        let chunk = Reply::parse(&query, data.clone()).unwrap();
        assert_eq!(chunk.next(&query).unwrap().start(), 10);
        assert!(query.page(MAX_NOTE_OFFSET + 1).is_none());

        let mut wrong_offset = data.clone();
        wrong_offset["offset"] = json!(0);
        assert!(Reply::parse(&query, wrong_offset).is_err());
        let mut wrong_next = data;
        wrong_next["nextOffset"] = json!(9);
        assert!(
            Reply::parse(&query, wrong_next)
                .unwrap()
                .next(&query)
                .is_none()
        );
    }

    #[test]
    fn decodes_collection_parents_and_metadata() {
        let reply = Reply::parse(&Query::Collections {start:0}, json!({
            "items": [{"key":"FIXTURE1", "data":{"name":"Root", "parentCollection":false}},
                      {"key":"FIXTURE2", "data":{"name":"Child", "parentCollection":"FIXTURE1"}}],
            "nextStart": null
        })).unwrap();
        let Reply::Collections(page) = reply else {
            panic!("expected collections")
        };
        assert!(page.items[0].data.parent_collection.as_str().is_none());
        assert_eq!(
            page.items[1].data.parent_collection.as_str(),
            Some("FIXTURE1")
        );
        let reference: Reference = serde_json::from_value(json!({
            "title":"Synthetic", "creators":[{"firstName":"A", "lastName":"Writer"}], "DOI":"10/fixture"
        })).unwrap();
        assert_eq!(reference.citation(), "A Writer. Synthetic. 10/fixture");
    }
}
