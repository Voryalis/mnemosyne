use super::{LIMIT, Query, Reply, valid_digest, valid_item_key};
use serde::Deserialize;
use serde_json::{Value, from_value};

pub fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

#[derive(Clone, PartialEq, Eq)]
pub struct Expected {
    pub plan: String,
    pub files: Vec<String>,
}

impl Query {
    pub fn needs_worker(&self) -> bool {
        matches!(
            self,
            Self::Backups { .. } | Self::Inspect { .. } | Self::Manifest { .. }
        )
    }

    pub fn valid_worker_request(&self) -> bool {
        match self {
            Self::Backups { start } => *start <= 100_000_000,
            Self::Inspect { id } => valid_id(id),
            Self::Manifest { id, root, preview } => {
                valid_id(id)
                    && valid_item_key(root)
                    && preview.as_ref().is_none_or(|expected| {
                        valid_digest(&expected.plan)
                            && (1..=20).contains(&expected.files.len())
                            && expected.files.iter().all(|hash| valid_digest(hash))
                    })
            }
            _ => false,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Backups {
    pub items: Vec<Backup>,
    pub total: usize,
    pub next_start: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    pub backup_id: String,
    pub kind: String,
    pub created_at_unix: u64,
}

impl Backup {
    fn valid(&self) -> bool {
        valid_id(&self.backup_id)
            && matches!(
                self.kind.as_str(),
                "merge" | "notes" | "evidence" | "recovery"
            )
    }
}

#[derive(Deserialize)]
pub struct Inspection {
    #[serde(flatten)]
    pub backup: Backup,
    pub summary: Value,
}

#[derive(Deserialize)]
pub struct Preview {
    pub parent: String,
    pub index: String,
    pub evidence: Vec<Entry>,
    pub plan_sha256: String,
}

impl Preview {
    pub fn expected(&self) -> Expected {
        Expected {
            plan: self.plan_sha256.clone(),
            files: self
                .evidence
                .iter()
                .map(|item| item.sha256.clone())
                .collect(),
        }
    }
}

#[derive(Deserialize)]
pub struct Entry {
    pub title: String,
    pub activity: String,
    pub collection: String,
    pub filename: String,
    pub bytes: usize,
    pub sha256: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Verified {
    pub items: Vec<Stored>,
    pub index: String,
    pub plan_sha256: String,
}

#[derive(Deserialize)]
pub struct Stored {
    pub key: String,
    pub sha256: String,
}

pub fn parse(query: &Query, data: Value) -> Result<Reply, serde_json::Error> {
    let invalid = || serde::de::Error::custom("Unexpected maintenance result");
    if !query.valid_worker_request()
        || data["diagnosticsVersion"] != 1
        || data.get("error").is_some()
    {
        return Err(invalid());
    }
    match query {
        Query::Backups { start } => {
            let page: Backups = from_value(data)?;
            let end = start + page.items.len();
            if page.items.len() != page.total.saturating_sub(*start).min(LIMIT)
                || page.next_start != (end < page.total).then_some(end)
                || !page.items.iter().all(Backup::valid)
            {
                return Err(invalid());
            }
            Ok(Reply::Backups(page))
        }
        Query::Inspect { id } => {
            let entry: Inspection = from_value(data)?;
            if entry.backup.backup_id != *id || !entry.backup.valid() || !entry.summary.is_object()
            {
                return Err(invalid());
            }
            Ok(Reply::Inspection(entry))
        }
        Query::Manifest {
            root,
            preview: None,
            ..
        } => {
            let plan: Preview = from_value(data)?;
            if plan.parent != *root
                || !valid_digest(&plan.plan_sha256)
                || !(1..=20).contains(&plan.evidence.len())
                || !plan.evidence.iter().all(|file| valid_digest(&file.sha256))
            {
                return Err(invalid());
            }
            Ok(Reply::Preview(plan))
        }
        Query::Manifest {
            preview: Some(expected),
            ..
        } => {
            let archive: Verified = from_value(data)?;
            if !valid_item_key(&archive.index)
                || archive.items.is_empty()
                || archive.items.len() > 20
                || archive
                    .items
                    .iter()
                    .any(|file| !valid_item_key(&file.key) || !valid_digest(&file.sha256))
            {
                return Err(invalid());
            }
            if archive.plan_sha256 != expected.plan
                || archive
                    .items
                    .iter()
                    .map(|file| &file.sha256)
                    .ne(&expected.files)
            {
                return Ok(Reply::ChangedManifest);
            }
            Ok(Reply::Archive(archive))
        }
        _ => Err(invalid()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn backup_pages_and_inspections_reject_wrong_scope_or_shape() {
        let listing = Query::Backups { start: 20 };
        let row = json!({
            "backupId": "a".repeat(32), "kind": "merge", "createdAtUnix": 123,
            "summary": {"retained":"TEST0001"}, "diagnosticsVersion": 1
        });
        let page = json!({"items":[row], "total":21, "nextStart":null, "diagnosticsVersion":1});
        assert!(parse(&listing, page.clone()).is_ok());
        assert!(parse(&Query::Backups { start: 0 }, page).is_err());
        let inspect = |id| Query::Inspect { id };
        assert!(parse(&inspect("a".repeat(32)), row.clone()).is_ok());
        assert!(parse(&inspect("b".repeat(32)), row).is_err());
        assert!(!inspect("../backup".into()).valid_worker_request());
        assert!(!valid_id(&"A".repeat(32)));
    }

    #[test]
    fn verification_must_cover_the_reviewed_plan_and_every_file() {
        let root = "ROOT0001";
        let request = |preview| Query::Manifest {
            id: "c".repeat(32),
            root: root.into(),
            preview,
        };
        let data = json!({
            "parent":root, "index":"Compliance", "plan_sha256":"a".repeat(64),
            "evidence":[{"title":"Test","activity":"Review","collection":"Notes",
                         "filename":"fixture.txt","bytes":42,"sha256":"b".repeat(64)}],
            "diagnosticsVersion":1
        });
        let Reply::Preview(plan) = parse(&request(None), data).unwrap() else {
            panic!()
        };
        let verify = request(Some(Box::new(plan.expected())));
        assert_eq!(verify.call("group:42").0, "verify_evidence_archive");
        let mut result = json!({
            "items":[{"key":"ATTACH01","sha256":"b".repeat(64)}],
            "index":"INDEX001","planSha256":"a".repeat(64),"diagnosticsVersion":1
        });
        assert!(matches!(
            parse(&verify, result.clone()),
            Ok(Reply::Archive(_))
        ));
        result["items"][0]["sha256"] = json!("d".repeat(64));
        assert!(matches!(
            parse(&verify, result.clone()),
            Ok(Reply::ChangedManifest)
        ));
        result["index"] = json!("");
        assert!(parse(&verify, result).is_err());
    }
}
