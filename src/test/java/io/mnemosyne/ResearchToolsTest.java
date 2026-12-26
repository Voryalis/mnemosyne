package io.mnemosyne;

import io.modelcontextprotocol.spec.McpSchema.CallToolRequest;
import io.modelcontextprotocol.spec.McpSchema.TextContent;
import okhttp3.HttpUrl;
import okhttp3.OkHttpClient;
import org.junit.jupiter.api.Test;

import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.atomic.AtomicInteger;

import static org.junit.jupiter.api.Assertions.*;

class ResearchToolsTest {
    private static final Set<String> RESEARCH = Set.of(
            "list_libraries", "refresh_libraries", "search", "fetch", "list_references",
            "list_collections", "get_reference", "list_attachments", "list_standalone_notes", "list_items",
            "download_attachment", "verify_attachment", "read_attachment", "list_notes", "read_note",
            "search_full_text", "read_indexed_text", "detect_duplicates", "export_bibtex", "get_source");
    private static final Set<String> MAINTENANCE = Set.of(
            "plan_duplicate_consolidation", "plan_child_note_cleanup", "plan_evidence_archive",
            "verify_evidence_archive", "list_backups", "inspect_backup", "plan_backup_recovery",
            "apply_maintenance_plan");

    @Test
    void publicCatalogPreservesLibraryScopeAndMutationHints() {
        var config = new Config(Map.of("ZOTERO_USER_ID", "42"));
        var tools = new ResearchTools(new Zotero(config), config);
        var expected = new HashSet<>(RESEARCH);
        expected.addAll(MAINTENANCE);
        for (var spec : tools.specifications()) {
            String name = spec.tool().name();
            assertTrue(expected.remove(name), "Repeated or unexpected tool " + name);
            var tool = Zotero.JSON.readTree(Zotero.JSON.writeValueAsString(spec.tool()));
            var hints = tool.path("annotations");
            boolean write = name.equals("apply_maintenance_plan");
            assertEquals(write, hints.path("destructiveHint").booleanValue(), name);
            assertEquals(!write, hints.path("readOnlyHint").booleanValue(), name);
            assertEquals(!write, hints.path("idempotentHint").booleanValue(), name);
            assertTrue(hints.path("openWorldHint").booleanValue(), name);

            var schema = tool.path("inputSchema");
            boolean scoped = !Set.of("list_libraries", "refresh_libraries", "fetch").contains(name);
            assertEquals(scoped, schema.path("properties").has("library"), name);
            assertEquals("false", schema.path("additionalProperties").asText(), name);
            var required = new HashSet<String>();
            schema.path("required").forEach(field -> required.add(field.asText()));
            assertEquals(MAINTENANCE.contains(name), required.contains("library"), name);
            if (write) assertEquals(Set.of("library", "planId", "confirmation"), required);
        }
        assertTrue(expected.isEmpty(), "Missing tools " + expected);
    }

    @Test
    void rejectsAmbiguousLibraryAndMalformedRequestsBeforeNetworkAccess() {
        var calls = new AtomicInteger();
        var client = new OkHttpClient.Builder().addInterceptor(chain -> {
            calls.incrementAndGet();
            throw new AssertionError("Unexpected Zotero request");
        });
        var zotero = new Zotero(HttpUrl.get("https://zotero.example.test"), "mock-key", client);
        var tools = new ResearchTools(zotero, Map.of("group:42", "/groups/42", "group:43", "/groups/43"));
        List<CallToolRequest> rejected = List.of(
                new CallToolRequest("get_source", Map.of("key", "TESTBOOK")),
                new CallToolRequest("get_source", Map.of("key", "invalid", "library", "group:42")),
                new CallToolRequest("read_attachment", Map.of("key", "TESTFILE", "library", "group:43", "page", 0)),
                new CallToolRequest("verify_attachment", Map.of(
                        "key", "TESTFILE", "library", "group:43", "expectedSha256", "invalid")));
        for (var request : rejected) {
            var spec = tools.specifications().stream().filter(s -> s.tool().name().equals(request.name()))
                    .findFirst().orElseThrow();
            var result = spec.callHandler().apply(null, request);
            assertTrue(result.isError());
            assertFalse(((TextContent) result.content().getFirst()).text().contains("mock-key"));
        }
        assertEquals(0, calls.get());
    }
}
