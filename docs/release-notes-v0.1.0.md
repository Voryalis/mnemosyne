# MNEMOSYNE v0.1.0

Draft for review

MNEMOSYNE's first versioned release connects MCP clients to Zotero personal and group libraries for research and controlled maintenance.

- Discover libraries and collections, search reference metadata and indexed text, and export BibTeX.
- Retrieve notes and attachments with source metadata, physical PDF pages, spreadsheet cell locators and SHA-256 file verification.
- Preview bibliographic consolidation and exact duplicate child-note cleanup. Authorized writes require a reviewed plan and exact confirmation. Private backups support inspection and guarded recovery of supported changes.
- Archive approved evidence from a staged manifest. The archive verifies stored bytes before creating its index, and an independent MCP tool can verify the archive again.
- Connect via stdio or an authenticated HTTP deployment. Zotero connections support direct HTTPS, HTTP CONNECT and SOCKS5, with structured maintenance diagnostics.

Java 21 is required. The POSIX maintenance worker requires Python 3.10 or newer. SOCKS5 maintenance additionally requires PySocks. The service defaults to read-only access.

The deployed pre-release build passed library discovery, SOCKS5 maintenance previews and duplicate detection across five Zotero libraries. Evidence archiving and guarded restoration are covered by simulated integration tests. Complete the [live disposable-group verification](release-verification.md) before publishing.
