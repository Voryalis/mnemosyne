package io.mnemosyne;

import tools.jackson.databind.DeserializationFeature;
import tools.jackson.databind.JsonNode;

import java.io.IOException;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.FutureTask;
import java.util.concurrent.TimeUnit;

final class Maintenance {
    private static final int DIAGNOSTICS_VERSION = 1;
    private static final int MAX_OUTPUT = 1024 * 1024;
    private static final Set<String> WORKER_CODES = Set.of("pagination_headers", "library_changed",
            "page_shape", "record_shape", "pagination_inconsistent", "invalid_request", "validation",
            "proxy_config", "upstream_http", "invalid_json", "missing_file", "filesystem", "tls_certificate",
            "tls", "network_timeout", "dns", "socks", "network", "io", "internal");
    private static final Set<String> WORKER_PHASES = Set.of("validate_request", "initialize", "operation",
            "scan_items", "scan_collections", "match_notes", "save_plan", "apply");

    private final Config config;

    Maintenance(Config config) {
        this.config = config;
    }

    JsonNode run(String operation, String library, Map<String, Object> args, boolean allowWrite)
            throws IOException, InterruptedException {
        if (config.maintenanceDir == null || config.maintenanceScript == null) {
            throw new IllegalArgumentException("Configure the maintenance directory and script to use this tool");
        }
        byte[] request = Zotero.JSON.writeValueAsBytes(Map.of("operation", operation,
                "library", library, "args", args, "state", config.maintenanceDir.toString(),
                "allowWrite", allowWrite));
        if (request.length > 32_768) throw new IllegalArgumentException("Maintenance request is too large");
        var builder = new ProcessBuilder("python3", "-IB", config.maintenanceScript.toString())
                .redirectError(ProcessBuilder.Redirect.DISCARD);
        var env = builder.environment();
        env.keySet().retainAll(java.util.Set.of("PATH", "LANG", "LC_ALL", "TZ", "SSL_CERT_FILE", "SSL_CERT_DIR"));
        env.put("ZOTERO_API_KEY", config.zoteroKey);
        if (!config.proxySetting.isBlank()) env.put("MNEMOSYNE_PROXY", config.proxySetting);
        String trace = UUID.randomUUID().toString();
        Process process;
        try {
            process = builder.start();
        } catch (IOException failure) {
            throw failure(trace, "worker", "launch", "Could not launch the Python maintenance worker.");
        }
        var reader = new FutureTask<>(() -> {
            try (var output = process.getInputStream()) {
                return output.readNBytes(MAX_OUTPUT + 1);
            }
        });
        Thread.ofVirtual().start(reader);
        try {
            try (var input = process.getOutputStream()) {
                input.write(request);
            } catch (IOException failure) {
                throw failure(trace, "worker", "request_pipe", "Could not send the request to the Python worker.");
            }
            if (!process.waitFor(140, TimeUnit.SECONDS)) {
                String message = "The Python worker exceeded the 140-second limit.";
                if (operation.equals("apply_maintenance_plan")) message += " Inspect the backup before retrying.";
                throw failure(trace, "worker", "worker_timeout", message);
            }
            byte[] response = reader.get();
            if (response.length > MAX_OUTPUT) {
                throw failure(trace, "worker", "response_limit", "The Python worker response exceeded its size limit.");
            }
            if (process.exitValue() != 0) {
                throw failure(trace, "worker", "worker_exit",
                        "The Python worker exited before returning a result. Check the deployed scripts and interpreter.");
            }
            JsonNode result;
            try {
                result = Zotero.JSON.readerFor(JsonNode.class)
                        .with(DeserializationFeature.FAIL_ON_TRAILING_TOKENS).readValue(response);
            } catch (RuntimeException invalid) {
                throw protocolFailure(trace);
            }
            if (result == null || !result.isObject()) throw protocolFailure(trace);
            var version = result.path("diagnosticsVersion");
            if (!version.isInt() || version.intValue() != DIAGNOSTICS_VERSION) {
                throw failure(trace, "worker", "worker_version",
                        "The Python worker diagnostics version does not match the JAR. Deploy both from the same checkout.");
            }
            if (result.has("error")) {
                String code = result.path("diagnostic").path("code").asText();
                String phase = result.path("diagnostic").path("phase").asText();
                String message = result.path("error").asText();
                if (!WORKER_CODES.contains(code) || !WORKER_PHASES.contains(phase)
                        || !result.path("error").isTextual() || message.isBlank() || message.length() > 512) {
                    throw protocolFailure(trace);
                }
                throw failure(trace, phase, code, message);
            }
            return result;
        } catch (ExecutionException failure) {
            throw failure(trace, "worker", "response_pipe", "Could not read the response from the Python worker.");
        } finally {
            process.destroyForcibly();
        }
    }

    private static IllegalArgumentException protocolFailure(String trace) {
        return failure(trace, "worker", "worker_protocol",
                "The Python worker returned an invalid result. Check that the JAR and scripts match.");
    }

    private static IllegalArgumentException failure(String trace, String phase, String code, String message) {
        // Raw subprocess stderr, exception messages and payloads may contain private data.
        System.err.printf("MNEMOSYNE maintenance trace=%s phase=%s code=%s%n", trace, phase, code);
        return new IllegalArgumentException(message + " [" + phase + "/" + code + ", trace " + trace + "]");
    }
}
