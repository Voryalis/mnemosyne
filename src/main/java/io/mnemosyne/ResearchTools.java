package io.mnemosyne;

import io.modelcontextprotocol.server.McpServerFeatures.SyncToolSpecification;

import java.time.Clock;
import java.util.Comparator;
import java.util.List;
import java.util.Map;

import static io.mnemosyne.ToolRegistry.fields;

final class ResearchTools {
    private static final Map<String, Object> STRING = Map.of("type", "string");
    private static final Map<String, Object> INTEGER = Map.of("type", "integer");
    private static final Map<String, Object> PAGING = Map.of("start", INTEGER, "limit", INTEGER);
    private static final Map<String, Object> ITEM = Map.of("key", STRING);
    private static final Map<String, Object> CHUNKS = Map.of("offset", INTEGER, "chars", INTEGER);

    private final Libraries libraries;
    private final boolean readWrite;
    private final List<SyncToolSpecification> specifications;

    ResearchTools(Zotero zotero, Map<String, String> libraries) {
        this(zotero, libraries, null);
    }

    ResearchTools(Zotero zotero, Config config) {
        this(zotero, config.libraries, config);
    }

    private ResearchTools(Zotero zotero, Map<String, String> routes, Config config) {
        libraries = new Libraries(config, zotero, Clock.systemUTC(), routes);
        readWrite = config != null && config.readWrite;
        var tools = new ToolRegistry(libraries, zotero.secret());
        var references = new ReferenceQueries(zotero, libraries);
        addLibraryTools(tools);
        addReferenceTools(tools, references);
        addDocumentTools(tools, new DocumentQueries(zotero), references);
        if (config != null) addMaintenanceTools(tools, new Maintenance(config));
        specifications = tools.specifications();
    }

    void startLibraryRefresh() {
        libraries.startPeriodicRefresh();
    }

    List<SyncToolSpecification> specifications() {
        return specifications;
    }

    private void addLibraryTools(ToolRegistry tools) {
        tools.unscoped("list_libraries",
                "List Zotero library aliases, names, IDs and effective read and write permissions.",
                Map.of(), List.of(), args -> libraryListing(false));
        tools.unscoped("refresh_libraries", "Refresh Zotero library discovery and permission metadata.",
                Map.of(), List.of(), args -> libraryListing(true));
    }

    private Map<String, Object> libraryListing(boolean refresh) throws InterruptedException {
        var snapshot = libraries.snapshot(refresh);
        var details = snapshot.libraries().values().stream()
                .sorted(Comparator.comparing(Libraries.Library::alias)).toList();
        return Map.of("libraries", details.stream().map(Libraries.Library::alias).toList(),
                "libraryDetails", details,
                "accessMode", readWrite ? "read-write" : "read-only",
                "writeLibraries", details.stream().filter(Libraries.Library::write).map(Libraries.Library::alias).toList(),
                "discoveryStatus", snapshot.status());
    }

    private static void addReferenceTools(ToolRegistry tools, ReferenceQueries references) {
        var query = fields(PAGING, Map.of("query", STRING));
        tools.read("search", "Search Zotero titles, creators and years. Use returned IDs with fetch.",
                query, List.of("query"), references::search);
        tools.unscoped("fetch", "Fetch a Zotero search result with text and citation metadata.",
                Map.of("id", STRING), List.of("id"), references::fetch);
        tools.read("list_references", "List top-level bibliographic items. Optionally filter by collection.",
                fields(PAGING, Map.of("collection", STRING)), List.of(), references::references);
        tools.read("list_collections", "List Zotero collections. Use parent collection keys to reconstruct the tree.",
                PAGING, List.of(), references::collections);
        tools.read("get_reference", "Get the complete Zotero metadata for an item.",
                ITEM, List.of("key"), references::reference);
        tools.read("list_items", "List all item types or filter by Zotero item type and collection.",
                fields(PAGING, Map.of("collection", STRING, "itemType", STRING)), List.of(), references::items);
        tools.read("search_full_text", "Run Zotero's everything search, including available indexed text.",
                query, List.of("query"), references::searchFullText);
        tools.read("detect_duplicates", "Find candidate duplicates by DOI, URL and normalized title in a bounded scan.",
                PAGING, List.of(), references::duplicates);
        tools.read("export_bibtex", "Export a page of references or a single item as Zotero-generated BibTeX.",
                fields(PAGING, ITEM), List.of(), references::bibtex);
    }

    private static void addDocumentTools(ToolRegistry tools, DocumentQueries documents, ReferenceQueries references) {
        var text = fields(ITEM, CHUNKS);
        tools.read("list_attachments", "List standalone attachments, or child attachments when key is supplied.",
                fields(ITEM, PAGING), List.of(), request -> references.children(request, "attachment"));
        tools.read("list_standalone_notes", "List standalone Zotero notes.",
                PAGING, List.of(), references::standaloneNotes);
        tools.read("download_attachment",
                "Download Zotero-stored bytes as bounded Base64 chunks. Use verify_attachment to compare an independent SHA-256.",
                fields(text, Map.of("expectedSha256", STRING)), List.of("key"), documents::download);
        tools.read("verify_attachment",
                "Download the attachment independently and compare its SHA-256 against a trusted expected digest.",
                fields(ITEM, Map.of("expectedSha256", STRING)), List.of("key", "expectedSha256"), documents::verify);
        tools.read("read_attachment", "Read a text chunk from PDF, DOCX, XLSX, TXT, Markdown, JSON, CSV or BibTeX.",
                fields(text, Map.of("page", INTEGER)), List.of("key"), documents::attachment);
        tools.read("list_notes", "List research notes in a library or under a parent Zotero item.",
                fields(PAGING, Map.of("parent", STRING)), List.of(), request -> references.children(request, "note"));
        tools.read("read_note", "Read plain text from a Zotero note with optional offset and chunk size.",
                text, List.of("key"), documents::note);
        tools.read("read_indexed_text", "Read Zotero's synced text index for an attachment, if available.",
                text, List.of("key"), documents::indexed);
        tools.read("get_source", "Get citation metadata and the parent reference for a note or attachment.",
                ITEM, List.of("key"), documents::source);
    }

    private static void addMaintenanceTools(ToolRegistry tools, Maintenance worker) {
        var keys = Map.of("type", "array", "items", STRING, "maxItems", 50);
        Map<String, Object> backup = Map.of("backupId", STRING);
        Map<String, Object> manifest = Map.of("manifestId", STRING, "root", STRING);
        tools.maintenance(worker, "plan_duplicate_consolidation",
                "Preview consolidation of ordered bibliographic keys; the first key is retained.",
                Map.of("keys", keys, "trash", Map.of("type", "boolean")), List.of("keys"), false);
        tools.maintenance(worker, "plan_child_note_cleanup",
                "Detect exact duplicate child notes and preview safe, reversible cleanup.",
                fields(PAGING, Map.of("parents", keys, "limit", Map.of("type", "integer", "minimum", 1, "maximum", 50))),
                List.of(), false);
        tools.maintenance(worker, "plan_evidence_archive",
                "Preview an operator-staged reviewed evidence manifest for a Zotero AI-use logs collection.",
                manifest, List.of("manifestId", "root"), false);
        tools.maintenance(worker, "verify_evidence_archive",
                "Independently verify archived evidence files and their index against the reviewed manifest.",
                manifest, List.of("manifestId", "root"), false);
        tools.maintenance(worker, "list_backups",
                "List maintenance backup summaries for the explicitly selected library.",
                PAGING, List.of(), false);
        tools.maintenance(worker, "inspect_backup",
                "Inspect the affected keys and intended changes in a private maintenance backup.",
                backup, List.of("backupId"), false);
        tools.maintenance(worker, "plan_backup_recovery",
                "Preview recovery from a maintenance backup; verifies current records before restoring.",
                backup, List.of("backupId"), false);
        tools.maintenance(worker, "apply_maintenance_plan",
                "Apply a reviewed maintenance plan. Ask the user to explicitly confirm the exact preview phrase before calling.",
                Map.of("planId", STRING, "confirmation", STRING), List.of("planId", "confirmation"), true);
    }
}
