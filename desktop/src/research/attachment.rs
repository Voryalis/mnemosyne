use super::{Child, MAX_TEXT_OFFSET, TEXT_CHUNK, TextChunk, valid_item_key};
use serde::Deserialize;

impl Child {
    pub fn unavailable_reason(&self, parent: &str) -> Option<&'static str> {
        if !valid_item_key(&self.key) || self.parent_item != parent || !valid_item_key(parent) {
            return Some("Missing or mismatched reference.");
        }
        if !matches!(self.link_mode.as_str(), "imported_file" | "imported_url") {
            return Some("Text reading requires a file stored in Zotero.");
        }
        // Keep the advertised formats aligned with Documents.type in the Java backend.
        let mime = self
            .content_type
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let extension = self
            .filename
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase());
        let supported = matches!(
            mime.as_str(),
            "application/pdf"
                | "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                | "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                | "text/plain"
                | "text/markdown"
                | "text/csv"
                | "application/json"
                | "application/x-bibtex"
                | "text/x-bibtex"
        ) || matches!(
            extension.as_deref(),
            Some(
                "pdf"
                    | "docx"
                    | "xlsx"
                    | "txt"
                    | "md"
                    | "markdown"
                    | "csv"
                    | "json"
                    | "bib"
                    | "bibtex"
            )
        );
        (!supported).then_some("Text extraction is unavailable for this format.")
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentChunk {
    #[serde(flatten)]
    pub chunk: TextChunk,
    pub source: Source,
    pub page: Option<u32>,
    pub total_pages: Option<u32>,
    pub next_page: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub item_key: String,
    pub reference_key: String,
    pub bibliography: SourceTitle,
}

#[derive(Deserialize)]
pub struct SourceTitle {
    #[serde(default)]
    pub title: String,
}

impl AttachmentChunk {
    pub fn valid_for(&self, key: &str, parent: &str, page: u32, offset: usize) -> bool {
        let c = &self.chunk;
        let length = c.text.encode_utf16().count();
        if self.source.item_key != key
            || self.source.reference_key != parent
            || !valid_item_key(key)
            || !valid_item_key(parent)
            || offset > MAX_TEXT_OFFSET
            || c.offset != offset
            || length > TEXT_CHUNK
        {
            return false;
        }
        if let Some(next) = c.next_offset
            && (c.truncated || next <= offset || next > MAX_TEXT_OFFSET || next != offset + length)
        {
            return false;
        }
        match (self.page, self.total_pages) {
            (None, None) => page == 1 && self.next_page.is_none(),
            (Some(current), Some(total))
                if page == current
                    && current > 0
                    && current <= total
                    && total <= i32::MAX as u32 =>
            {
                let more_pages = current < total && c.next_offset.is_none();
                self.next_page == more_pages.then(|| current + 1)
            }
            _ => false,
        }
    }

    pub fn location(&self) -> String {
        match (self.page, self.total_pages) {
            (Some(page), Some(total)) => format!(
                "PDF page {page} of {total}    Text offset {}",
                self.chunk.offset
            ),
            _ => format!("Text offset {}", self.chunk.offset),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::research::{ChildKind, Position, Query, Reply, update_offsets};
    use serde_json::{Value, json};

    fn document(page: u32, offset: usize) -> Query {
        Query::Attachment {
            key: "ATTACH01".into(),
            parent: "PARENT01".into(),
            page,
            offset,
        }
    }

    fn result() -> Value {
        json!({
            "source": {"itemKey":"ATTACH01","referenceKey":"PARENT01","bibliography":{"title":"Field work"}},
            "text":"📚x", "offset":0, "nextOffset":3, "truncated":false,
            "page":1,"totalPages":2,"nextPage":null,
        })
    }

    #[test]
    fn stored_attachments_need_a_supported_format_and_matching_parent() {
        let mut item: Child = serde_json::from_value(json!({
            "key":"ATTACH01","parentItem":"PARENT01","linkMode":"imported_file",
            "filename":"Field.work.PDF", "contentType":"application/octet-stream"
        }))
        .unwrap();
        assert_eq!(item.unavailable_reason("PARENT01"), None);
        assert!(item.unavailable_reason("PARENT02").is_some());
        item.link_mode = "linked_file".into();
        assert!(item.unavailable_reason("PARENT01").is_some());
        item.link_mode = "imported_url".into();
        item.filename = "missing.htm".into();
        item.content_type = "text/html".into();
        assert!(item.unavailable_reason("PARENT01").is_some());
        item.content_type = "text/markdown; charset=utf-8".into();
        assert_eq!(item.unavailable_reason("PARENT01"), None);
        item.key.clear();
        assert!(item.unavailable_reason("PARENT01").is_some());
    }

    #[test]
    fn pdf_reads_finish_the_current_page_and_return_to_the_last_visited_chunk() {
        let first = document(1, 0);
        let list = Query::Children {
            key: "PARENT01".into(),
            kind: ChildKind::Attachments,
            start: 20,
        };
        assert!(first.drills_from(&list));
        assert_eq!(
            first.call("group:42"),
            (
                "read_attachment",
                json!({
                    "key":"ATTACH01","library":"group:42","offset":0,"page":1,"chars":2048
                })
            )
        );
        let mut data = result();
        let second = Reply::parse(&first, data.clone())
            .unwrap()
            .next(&first)
            .unwrap();
        assert!(second == document(1, 3));
        data["offset"] = json!(3);
        data["nextOffset"] = Value::Null;
        data["nextPage"] = json!(2);
        let third = Reply::parse(&second, data.clone())
            .unwrap()
            .next(&second)
            .unwrap();
        assert!(third == document(2, 0));
        let mut history = vec![];
        update_offsets(&mut history, first.position(), second.position());
        update_offsets(&mut history, second.position(), third.position());
        assert!(third.at(*history.last().unwrap()).unwrap() == second);
        update_offsets(&mut history, third.position(), second.position());
        assert!(second.at(*history.last().unwrap()).unwrap() == first);
        data["text"] = json!("");
        data["offset"] = json!(0);
        data["page"] = json!(2);
        data["nextPage"] = Value::Null;
        assert!(Reply::parse(&third, data).unwrap().next(&third).is_none());
    }

    #[test]
    fn reject_skipped_pages_bad_offsets_and_unrelated_sources() {
        for (field, invalid) in [
            ("/source/itemKey", json!("ATTACH02")),
            ("/source/referenceKey", json!("PARENT02")),
            ("/page", json!(2)),
            ("/totalPages", json!(0)),
            ("/totalPages", Value::Null),
            ("/nextPage", json!(2)),
            ("/text", json!("a".repeat(TEXT_CHUNK + 1))),
            ("/offset", json!(3)),
            ("/nextOffset", json!(2)),
            ("/nextOffset", json!(0)),
            ("/truncated", json!(true)),
        ] {
            let mut data = result();
            *data.pointer_mut(field).unwrap() = invalid;
            assert!(Reply::parse(&document(1, 0), data).is_err(), "{field}");
        }
        let mut data = result();
        data["nextOffset"] = Value::Null;
        data["nextPage"] = json!(3);
        assert!(Reply::parse(&document(1, 0), data).is_err());
        assert!(
            document(1, 0)
                .at(Position {
                    page: 1,
                    offset: MAX_TEXT_OFFSET + 1
                })
                .is_none()
        );
        assert!(document(1, 0).at(Position { page: 0, offset: 0 }).is_none());
    }

    #[test]
    fn non_pdf_text_only_uses_offsets_and_handles_truncation() {
        let mut data = result();
        let obj = data.as_object_mut().unwrap();
        for field in ["page", "totalPages", "nextPage"] {
            obj.remove(field);
        }
        let start = document(1, 0);
        let next = Reply::parse(&start, data.clone())
            .unwrap()
            .next(&start)
            .unwrap();
        assert!(next == document(1, 3));
        assert!(Reply::parse(&document(2, 0), data.clone()).is_err());
        data["nextOffset"] = Value::Null;
        data["truncated"] = json!(true);
        assert!(Reply::parse(&start, data).unwrap().next(&start).is_none());
    }
}
