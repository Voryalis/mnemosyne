pub mod archive;
mod attachment;
mod maintenance;
pub use attachment::AttachmentChunk;
pub use maintenance::{Verification, valid_digest};
use serde::Deserialize;
use serde_json::{Value, json};

const LIMIT: usize = 20;
const TEXT_CHUNK: usize = 2048;
const MAX_TEXT_OFFSET: usize = 5_000_000;

// Position ordering follows the backend: physical page first, then UTF-16 offset.
// Non-document result sets use page zero and store their ordinary start offset.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Position {
    pub page: u32,
    pub offset: usize,
}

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
    Attachment {
        key: String,
        parent: String,
        page: u32,
        offset: usize,
    },
    BibTeX {
        key: String,
    },
    Standalone {
        start: usize,
    },
    Verify {
        key: String,
        expected: String,
    },
    Backups {
        start: usize,
    },
    Inspect {
        id: String,
    },
    Manifest {
        id: String,
        root: String,
        preview: Option<Box<archive::Expected>>,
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
                json!({"library": library, "key": key, "offset": offset, "chars": TEXT_CHUNK}),
            ),
            Self::Attachment {
                key, page, offset, ..
            } => (
                "read_attachment",
                json!({"library": library, "key": key, "page": page, "offset": offset, "chars": TEXT_CHUNK}),
            ),
            Self::BibTeX { key } => ("export_bibtex", json!({"library": library, "key": key})),
            Self::Standalone { start } => (
                "list_attachments",
                json!({"library": library, "start": start, "limit": LIMIT}),
            ),
            Self::Verify { key, expected } => (
                "verify_attachment",
                json!({"library": library, "key": key, "expectedSha256": expected}),
            ),
            Self::Backups { start } => (
                "list_backups",
                json!({"library": library, "start": start, "limit": LIMIT}),
            ),
            Self::Inspect { id } => (
                "inspect_backup",
                json!({"library": library, "backupId": id}),
            ),
            Self::Manifest { id, root, preview } => (
                if preview.is_some() {
                    "verify_evidence_archive"
                } else {
                    "plan_evidence_archive"
                },
                json!({"library": library, "manifestId": id, "root": root}),
            ),
            Self::Duplicates => (
                "detect_duplicates",
                json!({"library": library, "limit": 100}),
            ),
        }
    }

    pub fn at(&self, position: Position) -> Option<Self> {
        if let Self::Attachment { key, parent, .. } = self {
            return (position.page > 0
                && position.page <= i32::MAX as u32
                && position.offset <= MAX_TEXT_OFFSET)
                .then(|| Self::Attachment {
                    key: key.clone(),
                    parent: parent.clone(),
                    page: position.page,
                    offset: position.offset,
                });
        }
        if position.page != 0 {
            return None;
        }
        self.page(position.offset)
    }

    fn page(&self, start: usize) -> Option<Self> {
        match self {
            Self::Backups { .. } => Some(Self::Backups { start }),
            Self::Standalone { .. } => Some(Self::Standalone { start }),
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
            Self::Note { key, .. } if start <= MAX_TEXT_OFFSET => Some(Self::Note {
                key: key.clone(),
                offset: start,
            }),
            Self::Detail { .. }
            | Self::Note { .. }
            | Self::BibTeX { .. }
            | Self::Attachment { .. }
            | Self::Verify { .. }
            | Self::Inspect { .. }
            | Self::Manifest { .. }
            | Self::Duplicates => None,
        }
    }

    pub fn position(&self) -> Position {
        Position {
            page: match self {
                Self::Attachment { page, .. } => *page,
                _ => 0,
            },
            offset: self.start(),
        }
    }

    pub fn is_text(&self) -> bool {
        matches!(
            self,
            Self::Note { .. } | Self::Attachment { .. } | Self::BibTeX { .. }
        )
    }

    pub fn start(&self) -> usize {
        match self {
            Self::Collections { start }
            | Self::Backups { start }
            | Self::Standalone { start }
            | Self::References { start, .. }
            | Self::Search { start, .. }
            | Self::Children { start, .. } => *start,
            Self::Note { offset, .. } | Self::Attachment { offset, .. } => *offset,
            _ => 0,
        }
    }

    pub fn drills_from(&self, previous: &Self) -> bool {
        if let (
            Self::Attachment { parent, .. },
            Self::Children {
                key,
                kind: ChildKind::Attachments,
                ..
            },
        ) = (self, previous)
        {
            return parent == key;
        }
        if let (Self::BibTeX { key }, Self::Detail { key: reference }) = (self, previous) {
            return key == reference;
        }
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
            ) | (Self::Verify { .. }, Self::Standalone { .. })
                | (Self::Inspect { .. }, Self::Backups { .. })
                | (Self::Children { .. }, Self::Detail { .. })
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

pub fn update_offsets<T: Ord>(offsets: &mut Vec<T>, previous: T, current: T) {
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
    pub creator_type: String,
    pub name: String,
    pub first_name: String,
    pub last_name: String,
}

impl Reference {
    pub fn byline(&self) -> String {
        [self.authors(), self.date.trim().to_owned()]
            .into_iter()
            .filter(|value| !value.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }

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
    pub link_mode: String,
    pub parent_item: String,
}

// A single BibTeX entry can include a long abstract. Keep shaping work bounded
// without changing the original bytes copied on explicit request.
pub fn bibtex_preview(entry: &str) -> (&str, bool) {
    match entry.char_indices().nth(4096) {
        Some((end, _)) => (&entry[..end], true),
        None => (entry, false),
    }
}

pub enum Reply {
    Collections(Page<Item<Collection>>),
    References(Page<Item<Reference>>),
    Search(SearchPage),
    Detail(Item<Reference>),
    Children(ChildKind, Page<Child>),
    Note(TextChunk),
    Attachment(AttachmentChunk),
    BibTeX(String),
    Standalone(Page<Child>),
    Verification(Verification),
    Backups(archive::Backups),
    Inspection(archive::Inspection),
    Preview(archive::Preview),
    Archive(archive::Verified),
    ChangedManifest,
    Duplicates(DuplicateScan),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextChunk {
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
            Query::Detail { key } => {
                let item: Item<Reference> = serde_json::from_value(data)?;
                if item.key != *key || !valid_item_key(key) {
                    return Err(serde::de::Error::custom("Mismatched reference key"));
                }
                Ok(Self::Detail(item))
            }
            Query::Children { kind, .. } => {
                serde_json::from_value(data).map(|page| Self::Children(*kind, page))
            }
            Query::Note { offset, .. } => {
                let chunk: TextChunk = serde_json::from_value(data)?;
                if chunk.offset != *offset || chunk.text.encode_utf16().count() > TEXT_CHUNK {
                    return Err(serde::de::Error::custom("Invalid note response bounds"));
                }
                Ok(Self::Note(chunk))
            }
            Query::Attachment {
                key,
                parent,
                page,
                offset,
            } => {
                let result: AttachmentChunk = serde_json::from_value(data)?;
                if !result.valid_for(key, parent, *page, *offset) {
                    return Err(serde::de::Error::custom(
                        "Invalid attachment source or position",
                    ));
                }
                Ok(Self::Attachment(result))
            }
            Query::BibTeX { .. } => {
                #[derive(Deserialize)]
                struct Export {
                    bibtex: String,
                }
                serde_json::from_value(data).map(|result: Export| Self::BibTeX(result.bibtex))
            }
            Query::Standalone { .. } => serde_json::from_value(data).map(Self::Standalone),
            Query::Verify { key, expected } => {
                Verification::parse(key, expected, data).map(Self::Verification)
            }
            Query::Backups { .. } | Query::Inspect { .. } | Query::Manifest { .. } => {
                archive::parse(query, data)
            }
            Query::Duplicates => serde_json::from_value(data).map(Self::Duplicates),
        }
    }

    pub fn next(&self, query: &Query) -> Option<Query> {
        let start = match self {
            Self::Collections(page) => page.next_start,
            Self::References(page) => page.next_start,
            Self::Search(page) => page.next_start,
            Self::Children(_, page) | Self::Standalone(page) => page.next_start,
            Self::Note(chunk) => chunk.next_offset.filter(|next| {
                !chunk.truncated
                    && chunk.offset.checked_add(chunk.text.encode_utf16().count()) == Some(*next)
            }),
            Self::Attachment(document) => {
                let page = document.page.unwrap_or(1);
                return if let Some(offset) = document.chunk.next_offset {
                    query.at(Position { page, offset })
                } else {
                    document
                        .next_page
                        .and_then(|page| query.at(Position { page, offset: 0 }))
                };
            }
            Self::Backups(page) => page.next_start,
            Self::Detail(_)
            | Self::Duplicates(_)
            | Self::BibTeX(_)
            | Self::Inspection(_)
            | Self::Preview(_)
            | Self::Archive(_)
            | Self::ChangedManifest
            | Self::Verification(_) => None,
        }?;
        (start > query.start()).then(|| query.page(start)).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byline_omits_missing_fields_and_separators() {
        let mut item = Reference::default();
        assert_eq!(item.byline(), "");
        item.date = "2026".into();
        assert_eq!(item.byline(), "2026");
        item.creators.push(Creator {
            name: "研究组".into(),
            ..Creator::default()
        });
        assert_eq!(item.byline(), "研究组 · 2026");
        item.date = " ".into();
        assert_eq!(item.byline(), "研究组");
    }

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
    fn single_reference_bibtex_preserves_unicode_and_line_breaks() {
        let query = Query::BibTeX {
            key: "PARENT01".into(),
        };
        assert_eq!(
            query.call("group:42"),
            (
                "export_bibtex",
                json!({"key":"PARENT01","library":"group:42"})
            )
        );
        assert!(query.drills_from(&Query::Detail {
            key: "PARENT01".into()
        }));
        assert!(!query.drills_from(&Query::Detail {
            key: "PARENT02".into()
        }));
        let entry = "@book{abc,\n  title = {北京 · Bakı}\n}\n";
        let result = Reply::parse(&query, json!({"bibtex":entry})).unwrap();
        assert!(result.next(&query).is_none());
        assert!(matches!(result,Reply::BibTeX(value) if value == entry));
        assert!(Reply::parse(&query, json!({"bibtex": null})).is_err());
    }

    #[test]
    fn bibtex_preview_stops_on_a_unicode_boundary_without_changing_the_export() {
        let prefix = "学".repeat(4096);
        assert_eq!(bibtex_preview(&prefix), (prefix.as_str(), false));
        let full = format!("{prefix}📚");
        assert_eq!(bibtex_preview(&full), (prefix.as_str(), true));
        assert!(full.ends_with('📚'));
    }

    #[test]
    fn details_must_match_the_selected_reference_before_export() {
        let detail = Query::Detail {
            key: "PARENT01".into(),
        };
        assert!(Reply::parse(&detail, json!({"key":"PARENT02","data":{}})).is_err());
        assert!(Reply::parse(&detail, json!({"key":"PARENT01","data":{}})).is_ok());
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
        assert!(query.page(MAX_TEXT_OFFSET + 1).is_none());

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
