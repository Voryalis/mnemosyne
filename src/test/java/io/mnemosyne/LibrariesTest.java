package io.mnemosyne;

import io.modelcontextprotocol.spec.McpSchema.CallToolRequest;
import io.modelcontextprotocol.spec.McpSchema.TextContent;
import okhttp3.HttpUrl;
import okhttp3.OkHttpClient;
import okhttp3.Protocol;
import okhttp3.Request;
import okhttp3.Response;
import okhttp3.ResponseBody;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Clock;
import java.time.Duration;
import java.time.Instant;
import java.time.ZoneId;
import java.time.ZoneOffset;
import java.util.Map;
import java.util.function.Function;

import static org.junit.jupiter.api.Assertions.*;

class LibrariesTest {
    private static final String KEY = "synthetic-api-key";
    private static final String USER_GRANT = """
            "user":{"library":true,"write":true,"files":true,"notes":true}
            """;
    private static final String ALL_WRITE = """
            "groups":{"all":{"library":true,"write":true}}
            """;
    private static final String PUBLIC = """
            {"id":44,"data":{"name":"Public","type":"PublicOpen","libraryReading":"all",
            "libraryEditing":"members","owner":9,"members":[42]}}
            """;

    @TempDir Path temp;

    @Test
    void discoversUserAndPaginatedGroupsWithRoleAndKeyRestrictions() throws Exception {
        var config = configure("auto", "auto", "auto", "read-write");
        var zotero = mock(request -> switch (request.url().encodedPath()) {
            case "/keys/current" -> identity(USER_GRANT + "," + """
                    "groups":{"all":{"library":true,"write":false},"43":{"library":true,"write":true},
                    "46":{"library":true,"write":true}}
                    """);
            case "/users/42/groups" -> switch (request.url().queryParameter("start")) {
                case "0" -> page(4, "[" + group(43, "Project", "members", "members", "9", "[42]") + "," + PUBLIC + "]");
                case "2" -> page(4, "[" + group(45, "Read Only", "admins", "members", "9", "[42]") + ","
                        + group(46, "Locked to admins", "admins", "members", "9", "[42]") + "]");
                default -> throw new AssertionError(request.url().queryParameter("start"));
            };
            default -> throw new AssertionError(request.url().encodedPath());
        });
        var rows = new Libraries(config, zotero, Clock.systemUTC()).snapshot(false).libraries();
        assertEquals(5, rows.size());
        assertEquals("Ada Analyst", rows.get("personal").name());
        assertEquals("42", rows.get("personal").id());
        assertEquals("user", rows.get("personal").type());
        assertTrue(rows.get("personal").write());
        assertEquals("Project", rows.get("group:43").name());
        assertTrue(rows.get("group:43").write());
        assertTrue(rows.get("group:44").read());
        assertFalse(rows.get("group:44").write());
        assertTrue(rows.get("group:45").read());
        assertFalse(rows.get("group:46").write());
    }

    @Test
    void refreshesCachedLibrarySetAndDropsItAfterCredentialRejection() throws Exception {
        var config = configure("auto", "auto", "auto", "read-write");
        var clock = new MutableClock();
        class Upstream {
            int groups = 1;
            boolean expired;
            Reply respond(Request request) {
                if (request.url().encodedPath().equals("/keys/current")) {
                    return expired ? status(403) : identity(USER_GRANT + "," + ALL_WRITE);
                }
                assertEquals("/users/42/groups", request.url().encodedPath());
                return groups == 1 ? page(1, "[" + PUBLIC + "]")
                        : page(1, "[" + group(47, "New Group", "members", "members", "42", "[]") + "]");
            }
        }
        var api = new Upstream();
        var libraries = new Libraries(config, mock(api::respond), clock);
        assertTrue(libraries.forRead().containsKey("group:44"));
        api.groups = 2;
        assertFalse(libraries.snapshot(false).libraries().containsKey("group:47"));
        clock.advance(Duration.ofMinutes(5));
        assertTrue(libraries.snapshot(false).libraries().get("group:47").write());
        assertFalse(libraries.forRead().containsKey("group:44"));
        api.expired = true;
        assertEquals("unavailable", libraries.snapshot(true).status());
        assertTrue(libraries.forRead().isEmpty());
    }

    @Test
    void followsPaginationWithoutTotalAndDiscardsPartialResultsOnFailure() throws Exception {
        var config = configure("", "auto", "auto", "read-write");
        var zotero = mock(request -> {
            if (request.url().encodedPath().equals("/keys/current")) return identity(ALL_WRITE);
            assertEquals("/users/42/groups", request.url().encodedPath());
            if (request.url().queryParameter("start").equals("0")) {
                return new Reply(200, "[" + PUBLIC + "]",
                        Map.of("Link", "<https://zotero.example.test/users/42/groups?start=1>; rel=\"next\""));
            }
            assertEquals("1", request.url().queryParameter("start"));
            return status(401);
        });
        var libraries = new Libraries(config, zotero, Clock.systemUTC());
        assertEquals("unavailable", libraries.snapshot(false).status());
        assertTrue(libraries.forRead().isEmpty());
    }

    @Test
    void revalidatesWritesEvenWhenTheCachedListingStillShowsWriteAccess() throws Exception {
        var config = configure("auto", "auto", "auto", "read-write");
        class Upstream {
            boolean keyWrite = true;
            String owner = "42";
            int outcome = 200;
            Reply respond(Request request) {
                String group = group(43, "Team", "admins", "members", owner, "[42]");
                return switch (request.url().encodedPath()) {
                    case "/keys/current" -> identity(USER_GRANT + "," + ALL_WRITE.replace("true}}", keyWrite + "}}"));
                    case "/users/42/groups" -> page(1, "[" + group + "]");
                    case "/groups/43" -> outcome == 200 ? json(group) : status(outcome);
                    default -> throw new AssertionError(request.url().encodedPath());
                };
            }
        }
        var api = new Upstream();
        var libraries = new Libraries(config, mock(api::respond), Clock.systemUTC());
        assertTrue(libraries.snapshot(false).libraries().get("group:43").write());
        assertTrue(libraries.forMaintenance("group:43", true).write());
        api.keyWrite = false;
        assertThrows(IllegalArgumentException.class, () -> libraries.forMaintenance("group:43", true));
        api.keyWrite = true;
        api.owner = "9";
        assertThrows(IllegalArgumentException.class, () -> libraries.forMaintenance("group:43", true));
        assertTrue(libraries.forMaintenance("group:43", false).read());
        api.outcome = 404;
        assertThrows(Zotero.StatusException.class, () -> libraries.forMaintenance("group:43", true));
    }

    @Test
    void explicitConfigurationKeepsScopeAndRequiresAllowlistAndRemotePermission() throws Exception {
        var config = configure("77", "43", "group:43", "read-write");
        var zotero = mock(request -> switch (request.url().encodedPath()) {
            case "/keys/current" -> identity(USER_GRANT + "," + ALL_WRITE);
            case "/groups/43" -> json(group(43, "Team", "admins", "members", "42", "[]"));
            case "/users/77/items" -> status(403);
            default -> throw new AssertionError(request.url().encodedPath());
        });
        var libraries = new Libraries(config, zotero, Clock.systemUTC());
        assertEquals("/users/77", libraries.forRead().get("personal").path());
        assertEquals("Team", libraries.snapshot(false).libraries().get("group:43").name());
        assertFalse(libraries.snapshot(false).libraries().get("personal").read());
        assertTrue(libraries.forMaintenance("group:43", true).write());
        assertThrows(IllegalArgumentException.class, () -> libraries.forMaintenance("personal", true));
        assertThrows(IllegalArgumentException.class, () -> libraries.forMaintenance("group:44", true));

        var mixed = new Libraries(configure("auto", "auto", "group:43", "read-write"), zotero, Clock.systemUTC());
        assertThrows(IllegalArgumentException.class, () -> mixed.forMaintenance("personal", true));
        assertTrue(mixed.forMaintenance("group:43", true).write());
    }

    @Test
    void manualRefreshListsMetadataWithoutCredentialsAndReadonlyBlocksAuthorization() throws Exception {
        var config = configure("auto", "", "auto", "read-only");
        var tools = new ResearchTools(mock(request -> {
            assertEquals("/keys/current", request.url().encodedPath());
            return identity(USER_GRANT);
        }), config);
        String text = ((TextContent) call(tools, "refresh_libraries", Map.of()).content().getFirst()).text();
        assertFalse(text.contains(KEY));
        var result = Zotero.JSON.readTree(text);
        assertEquals("ok", result.path("discoveryStatus").asText());
        assertEquals("personal", result.path("libraries").get(0).asText());
        assertTrue(result.path("libraryDetails").get(0).path("read").asBoolean());
        assertFalse(result.path("libraryDetails").get(0).path("write").asBoolean());
        assertTrue(call(tools, "apply_maintenance_plan", Map.of("library", "personal")).isError());
    }

    @Test
    void confirmedToolDispatchPreservesAuthorizationAndPassesSocksProxy() throws Exception {
        try {
            org.junit.jupiter.api.Assumptions.assumeTrue(new ProcessBuilder("python3", "--version")
                    .redirectOutput(ProcessBuilder.Redirect.DISCARD).start().waitFor() == 0);
        } catch (java.io.IOException missingPython) {
            org.junit.jupiter.api.Assumptions.abort("Python 3 is unavailable");
        }
        String proxy = "socks5h://127.0.0.1:1080";
        var config = new Config(Map.of("ZOTERO_USER_ID", "auto", "ZOTERO_API_KEY", KEY,
                "MNEMOSYNE_ACCESS_MODE", "read-write", "MNEMOSYNE_WRITE_LIBRARIES", "auto",
                "MNEMOSYNE_PROXY", proxy, "MNEMOSYNE_MAINTENANCE_DIR", temp.toString(),
                "MNEMOSYNE_MAINTENANCE_SCRIPT", temp.resolve("worker.py").toString()));
        // Echo only the authorization fields to assert the worker contract without invoking any Zotero writes.
        Files.writeString(config.maintenanceScript, """
                import json, os, sys
                request = json.load(sys.stdin)
                output = {field: request[field] for field in ('allowWrite', 'library', 'args')}
                output['proxy'] = os.environ.get('MNEMOSYNE_PROXY')
                output['diagnosticsVersion'] = 1
                print(json.dumps(output))
                """);
        var tools = new ResearchTools(mock(request -> identity(USER_GRANT)), config);
        var result = call(tools, "apply_maintenance_plan",
                Map.of("library", "personal", "confirmation", "APPLY NOTE", "planId", "test"));
        assertFalse(result.isError());
        var body = Zotero.JSON.readTree(((TextContent) result.content().getFirst()).text());
        assertTrue(body.path("allowWrite").asBoolean());
        assertEquals("/users/42", body.path("library").asText());
        assertEquals(proxy, body.path("proxy").asText());
        assertEquals("APPLY NOTE", body.path("args").path("confirmation").asText());
    }

    @Test
    void refreshDuringIndexedReadCannotSwitchItsCitationToAnotherGroup() {
        class Upstream {
            int groupId = 43;
            ResearchTools tools;

            Reply respond(Request request) {
                return switch (request.url().encodedPath()) {
                    case "/keys/current" -> identity(ALL_WRITE);
                    case "/users/42/groups" -> page(1, "[" +
                            group(groupId, "Team", "members", "members", "9", "[42]") + "]");
                    case "/groups/43/items/TESTFILE/fulltext" -> {
                        groupId = 44;
                        assertFalse(call(tools, "refresh_libraries", Map.of()).isError());
                        yield json("{\"content\":\"original passage\"}");
                    }
                    case "/groups/43/items/TESTFILE" -> json("""
                            {"key":"TESTFILE","data":{"parentItem":"TESTBOOK"}}
                            """);
                    case "/groups/43/items/TESTBOOK" -> json("""
                            {"key":"TESTBOOK","data":{"title":"Original citation"}}
                            """);
                    case "/groups/44/items/TESTFILE" -> json("""
                            {"key":"TESTFILE","data":{"title":"New library"}}
                            """);
                    default -> throw new AssertionError(request.url().encodedPath());
                };
            }
        }
        var upstream = new Upstream();
        upstream.tools = new ResearchTools(mock(upstream::respond), configure("", "auto", "", "read-only"));
        var args = Map.<String, Object>of("key", "TESTFILE");
        var read = call(upstream.tools, "read_indexed_text", args);
        assertFalse(read.isError());
        var result = Zotero.JSON.readTree(((TextContent) read.content().getFirst()).text());
        assertEquals("original passage", result.path("text").asText());
        assertEquals("Original citation", result.path("source").path("bibliography").path("title").asText());

        var next = call(upstream.tools, "get_reference", args);
        assertFalse(next.isError());
        var reference = Zotero.JSON.readTree(((TextContent) next.content().getFirst()).text());
        assertEquals("New library", reference.path("data").path("title").asText());
    }

    @Test
    void rejectsUnsafeAutoConfiguration() {
        assertThrows(IllegalArgumentException.class, () -> new Config(Map.of("ZOTERO_GROUP_IDS", "auto")));
        assertThrows(IllegalArgumentException.class, () -> configure("42", "43,auto", "auto", "read-only"));
        assertThrows(IllegalArgumentException.class, () -> configure("42", "", "auto,personal", "read-only"));
        assertThrows(IllegalArgumentException.class, () -> configure("", "43", "", "read-write"));
    }

    private Config configure(String user, String groups, String writers, String mode) {
        return new Config(Map.of("ZOTERO_API_KEY", KEY, "ZOTERO_USER_ID", user, "ZOTERO_GROUP_IDS", groups,
                "MNEMOSYNE_ACCESS_MODE", mode, "MNEMOSYNE_WRITE_LIBRARIES", writers,
                "MNEMOSYNE_MAINTENANCE_DIR", temp.toString(),
                "MNEMOSYNE_MAINTENANCE_SCRIPT", temp.resolve("worker.py").toString()));
    }

    private static io.modelcontextprotocol.spec.McpSchema.CallToolResult call(
            ResearchTools tools, String name, Map<String, Object> args) {
        return tools.specifications().stream().filter(spec -> spec.tool().name().equals(name))
                .findFirst().orElseThrow().callHandler().apply(null, new CallToolRequest(name, args));
    }

    private record Reply(int status, String body, Map<String, String> headers) {}

    private static Reply json(String body) { return new Reply(200, body, Map.of()); }
    private static Reply status(int status) { return new Reply(status, "", Map.of()); }
    private static Reply page(int total, String body) {
        return new Reply(200, body, Map.of("Total-Results", Integer.toString(total)));
    }

    private static Reply identity(String access) {
        return json("""
                {"key":"synthetic-api-key","userID":42,"username":"ada","displayName":"Ada Analyst","access":{%s}}
                """.formatted(access));
    }

    private static String group(int id, String name, String editing, String reading, String owner, String members) {
        return """
                {"id":%d,"data":{"name":"%s","type":"Private","libraryEditing":"%s","libraryReading":"%s",
                "owner":%s,"members":%s}}
                """.formatted(id, name, editing, reading, owner, members);
    }

    private static Zotero mock(Function<Request, Reply> upstream) {
        var client = new OkHttpClient.Builder().addInterceptor(chain -> {
            Request request = chain.request();
            assertEquals("GET", request.method());
            assertEquals(KEY, request.header("Zotero-API-Key"));
            assertFalse(request.url().toString().contains(KEY));
            Reply reply = upstream.apply(request);
            var response = new Response.Builder().request(request).protocol(Protocol.HTTP_1_1)
                    .code(reply.status()).message("mock").body(ResponseBody.create(reply.body(), null));
            reply.headers().forEach(response::header);
            return response.build();
        });
        return new Zotero(HttpUrl.get("https://zotero.example.test"), KEY, client);
    }

    private static final class MutableClock extends Clock {
        private Instant now = Instant.parse("2026-11-29T00:00:00Z");
        void advance(Duration time) { now = now.plus(time); }
        @Override public ZoneId getZone() { return ZoneOffset.UTC; }
        @Override public Clock withZone(ZoneId zone) { return Clock.fixed(now, zone); }
        @Override public Instant instant() { return now; }
    }
}
