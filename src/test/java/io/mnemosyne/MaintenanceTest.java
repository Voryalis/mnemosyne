package io.mnemosyne;

import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Map;

import static org.junit.jupiter.api.Assertions.*;
import static org.junit.jupiter.api.Assumptions.assumeTrue;

class MaintenanceTest {
    @TempDir Path temp;
    private Maintenance worker;
    private Path script;

    @BeforeEach
    void setup() throws InterruptedException {
        try {
            assumeTrue(new ProcessBuilder("python3", "--version").redirectOutput(ProcessBuilder.Redirect.DISCARD)
                    .start().waitFor() == 0);
        } catch (IOException missing) {
            assumeTrue(false, "Python 3 is unavailable");
        }
        script = temp.resolve("zotero_mcp.py");
        worker = new Maintenance(new Config(Map.of("ZOTERO_GROUP_IDS", "42", "ZOTERO_API_KEY", "synthetic-key",
                "MNEMOSYNE_MAINTENANCE_DIR", temp.toString(), "MNEMOSYNE_MAINTENANCE_SCRIPT", script.toString())));
    }

    @Test
    void reportsBoundedDiagnosticsWithoutForwardingWorkerStderr() throws IOException {
        Files.writeString(script, """
                import os, sys
                sys.stdin.read()
                print(os.environ['ZOTERO_API_KEY'] + ' private-url', file=sys.stderr)
                print('{"diagnosticsVersion":1,"error":"Python could not verify TLS.","diagnostic":{"phase":"scan_items","code":"tls_certificate"}}')
                """);
        var logs = new ByteArrayOutputStream();
        PrintStream original = System.err;
        try (var capture = new PrintStream(logs, true, StandardCharsets.UTF_8)) {
            System.setErr(capture);
            var error = assertThrows(IllegalArgumentException.class, () -> invoke());
            String message = error.getMessage();
            assertTrue(message.contains("scan_items/tls_certificate"));
            String id = message.substring(message.indexOf("trace ") + 6, message.length() - 1);
            assertTrue(logs.toString(StandardCharsets.UTF_8).contains("trace=" + id));
            assertFalse(message.contains("synthetic-key"));
            assertFalse(logs.toString(StandardCharsets.UTF_8).contains("synthetic-key"));
            assertFalse(logs.toString(StandardCharsets.UTF_8).contains("private-url"));
        } finally {
            System.setErr(original);
        }
    }

    @Test
    void rejectsUnstructuredWorkerErrorsAndExplainsAbnormalExits() throws IOException {
        Files.writeString(script, """
                import sys
                sys.stdin.read()
                print('{"diagnosticsVersion":1,"error":"https://private.example/?token=synthetic-key"}')
                """);
        var invalid = assertThrows(IllegalArgumentException.class, () -> invoke());
        assertTrue(invalid.getMessage().contains("worker_protocol"));
        assertFalse(invalid.getMessage().contains("private.example"));
        Files.writeString(script, """
                import sys
                sys.stdin.read()
                raise RuntimeError('private payload')
                """);
        var exited = assertThrows(IllegalArgumentException.class, () -> invoke());
        assertTrue(exited.getMessage().contains("worker_exit"));
        assertFalse(exited.getMessage().contains("private payload"));
    }

    @Test
    void rejectsLegacySuccessAndGarbageAfterVersionedJson() throws IOException {
        Files.writeString(script, """
                import sys
                sys.stdin.read()
                print('{"items":[]}')
                """);
        assertTrue(assertThrows(IllegalArgumentException.class, this::invoke).getMessage().contains("worker_version"));
        Files.writeString(script, """
                import sys
                sys.stdin.read()
                print('{"diagnosticsVersion":1,"items":[]} private payload')
                """);
        var error = assertThrows(IllegalArgumentException.class, this::invoke);
        assertTrue(error.getMessage().contains("worker_protocol"));
        assertFalse(error.getMessage().contains("private payload"));
    }

    private void invoke() throws IOException, InterruptedException {
        worker.run("plan_child_note_cleanup", "/groups/42", Map.of("library", "group:42"), false);
    }
}
