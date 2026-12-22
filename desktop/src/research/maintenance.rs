use super::{Child, Reference, valid_item_key};
use serde::Deserialize;
use serde_json::Value;

impl Reference {
    pub fn missing_fields(&self) -> Vec<&'static str> {
        let mut fields = Vec::new();
        if self.title.trim().is_empty() {
            fields.push("title");
        }
        if !self.creators.iter().any(|creator| {
            matches!(creator.creator_type.as_str(), "" | "author")
                && [&creator.name, &creator.first_name, &creator.last_name]
                    .iter()
                    .any(|part| !part.trim().is_empty())
        }) {
            fields.push("author");
        }
        if self.date.trim().is_empty() {
            fields.push("date");
        }
        fields
    }
}

impl Child {
    pub fn verifiable(&self) -> bool {
        valid_item_key(&self.key)
            && self.parent_item.is_empty()
            && matches!(self.link_mode.as_str(), "imported_file" | "imported_url")
    }
}

pub fn valid_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[derive(Deserialize)]
pub struct Verification {
    pub filename: String,
    pub size: u64,
    pub sha256: String,
    pub verified: bool,
}

impl Verification {
    pub fn parse(key: &str, expected: &str, data: Value) -> Result<Self, serde_json::Error> {
        let result: Self = serde_json::from_value(data)?;
        if !valid_item_key(key)
            || !valid_digest(expected)
            || !valid_digest(&result.sha256)
            || result.verified != result.sha256.eq_ignore_ascii_case(expected)
        {
            return Err(serde::de::Error::custom("Invalid attachment verification"));
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::research::{Query, Reply};
    use serde_json::json;

    #[test]
    fn audit_handles_blanks_organizations_and_non_author_roles() {
        for (creators, missing) in [
            (json!([{"name":"   "}]), true),
            (json!([{"name":"Library", "creatorType":"editor"}]), true),
            (
                json!([{"name":"City Library", "creatorType":"author"}]),
                false,
            ),
            (json!([{"firstName":"Li","lastName":"Li"}]), false),
        ] {
            let item: Reference = serde_json::from_value(json!({
                "title":"  ", "date":"\n", "creators":creators
            }))
            .unwrap();
            assert_eq!(item.missing_fields().contains(&"author"), missing);
            assert!(item.missing_fields().contains(&"title"));
            assert!(item.missing_fields().contains(&"date"));
        }
        let complete: Reference = serde_json::from_value(
            json!({"title":"Study","date":"2026","creators":[{"name":"Group"}]}),
        )
        .unwrap();
        assert!(complete.missing_fields().is_empty());
    }

    #[test]
    fn listing_is_paged_and_only_stored_standalone_files_are_eligible() {
        let query = Query::Standalone { start: 0 };
        assert_eq!(
            query.call("group:42"),
            (
                "list_attachments",
                json!({"library":"group:42","limit":20,"start":0})
            )
        );
        let reply = Reply::parse(
            &query,
            json!({"items":[
            {"key":"ATTACH01","linkMode":"imported_url"},
            {"key":"ATTACH02","linkMode":"linked_file"},
            {"key":"ATTACH03","linkMode":"imported_file","parentItem":"PARENT01"},
            {"key":"invalid","linkMode":"imported_file"}
        ],"nextStart":4}),
        )
        .unwrap();
        assert!(matches!(
            reply.next(&query),
            Some(Query::Standalone { start: 4 })
        ));
        let Reply::Standalone(page) = reply else {
            panic!()
        };
        assert_eq!(page.items.iter().filter(|f| f.verifiable()).count(), 1);
        assert!(page.items[0].verifiable());
    }

    #[test]
    fn comparison_rejects_malformed_or_contradictory_replies() {
        let expected = "AB".repeat(32);
        let query = Query::Verify {
            key: "ATTACH01".into(),
            expected: expected.clone(),
        };
        assert_eq!(
            query.call("group:42"),
            (
                "verify_attachment",
                json!({"library":"group:42","key":"ATTACH01","expectedSha256":expected})
            )
        );
        assert!(query.drills_from(&Query::Standalone { start: 20 }));
        for (hash, verified, ok) in [
            (expected.to_lowercase(), true, true),
            ("0".repeat(64), false, true),
            ("0".repeat(64), true, false),
            (expected.clone(), false, false),
            ("z".repeat(64), false, false),
            ("a".repeat(63), false, false),
        ] {
            let reply = Reply::parse(
                &query,
                json!({"filename":"report.pdf","sha256":hash,"verified":verified,"size":128}),
            );
            assert_eq!(reply.is_ok(), ok);
        }
        assert!(!valid_digest(&"a".repeat(65)));
    }
}
