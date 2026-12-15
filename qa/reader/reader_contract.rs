#[cfg(test)]
mod document_bridge {
    use super::*;
    use crate::research::{ChildKind, Query, Reply, bibtex_preview};
    #[tokio::test]
    async fn documents_from_released_jar() {
        let jar = env::var("MNEMOSYNE_TEST_BACKEND_JAR").unwrap();
        let qa = env::var("QATEST").unwrap();
        let mut bridge = Command::new("java");
        bridge.args([
            "-Djava.awt.headless=true",
            "-cp",
            &format!("{qa}/classes:{jar}"),
            "io.mnemosyne.Bridge",
        ]);
        let mut client = Client::launch(bridge, Duration::from_secs(30))
            .await
            .unwrap();
        let lib = "group:42";
        let parent = "PARENT01".to_string();
        let list = Query::Children {
            key: parent.clone(),
            kind: ChildKind::Attachments,
            start: 0,
        };
        let Reply::Children(_, files) = client.read(lib, &list).await.unwrap() else {
            panic!()
        };
        assert_eq!(files.items.len(), 8);
        for f in files.items {
            assert_eq!(f.unavailable_reason(&parent), None, "{}", f.filename);
            let mut query = Query::Attachment {
                key: f.key.clone(),
                parent: parent.clone(),
                page: 1,
                offset: 0,
            };
            assert!(query.drills_from(&list));
            let mut chunks = vec![];
            let mut text = String::new();
            for _ in 0..12 {
                let reply = client.read(lib, &query).await.unwrap();
                let Reply::Attachment(ref doc) = reply else {
                    panic!()
                };
                assert_eq!(doc.source.bibliography.title, "Transport and choice");
                assert_eq!(doc.chunk.offset, query.start());
                assert_eq!(doc.source.item_key, f.key);
                assert_eq!(doc.source.reference_key, parent);
                chunks.push((doc.page.unwrap_or(0), doc.chunk.offset));
                if doc.page == Some(2) {
                    assert!(doc.chunk.text.trim().is_empty());
                }
                text.push_str(&doc.chunk.text);
                let Some(next) = reply.next(&query) else {
                    break;
                };
                let prior = next.at(query.position()).unwrap();
                assert!(query == prior);
                query = next;
            }
            match f.filename.as_str() {
                "record.pdf" => {
                    assert_eq!(chunks, vec![(1, 0), (1, 2048), (2, 0), (3, 0)]);
                    assert!(text.contains("Page 1 row 55") && text.contains("Page 3 row 1"));
                }
                "report.docx" => assert_eq!(text, "Transit findings\nEvidence\t\n"),
                "counts.xlsx" => assert_eq!(text, "Sheet: Demand\nRow 3\tD3=122\n"),
                "unicode.txt" => {
                    assert_eq!(chunks, vec![(0, 0), (0, 2047)]);
                    assert_eq!(text, "x".repeat(2047) + "📚北京 | Bakı");
                }
                "sample.md" => assert_eq!(text, "# Market"),
                "record.json" => assert_eq!(text, "{\"year\":2026}"),
                "budget.csv" => assert_eq!(text, "km,trips\n5,10"),
                "article.bib" => assert_eq!(text, "@book{sample}"),
                _ => panic!(),
            }
            println!(
                "{} validated through released JAR and PR client {:?}",
                f.filename, chunks
            );
        }
        let query = Query::BibTeX { key: parent };
        let Reply::BibTeX(value) = client.read(lib, &query).await.unwrap() else {
            panic!()
        };
        let (preview, cut) = bibtex_preview(&value);
        assert!(cut && preview.chars().count() == 4096);
        assert_eq!(
            value,
            format!(
                "@book{{test,\n title={{北京 | Bakı}},\n note={{{}}}\n}}\n",
                "M".repeat(5000)
            )
        );
        println!("BibTeX preserved all {} characters", value.chars().count());
        client.stop().await;
    }
}
