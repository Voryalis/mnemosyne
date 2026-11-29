package io.mnemosyne;

import tools.jackson.databind.JsonNode;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.Map;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.FutureTask;
import java.util.concurrent.TimeUnit;

final class Maintenance {
    private static final int MAX_OUTPUT = 1024 * 1024;
    private final Config config;

    Maintenance(Config config) {
        this.config = config;
    }

    JsonNode run(String operation, String library, Map<String, Object> args)
            throws IOException, InterruptedException {
        if (config.maintenanceDir == null || config.maintenanceScript == null) {
            throw new IllegalArgumentException("Configure the maintenance directory and script to use this tool");
        }
        if (config.proxySetting.startsWith("socks")) {
            throw new IllegalArgumentException("Maintenance tools require a direct connection or an HTTP proxy");
        }
        byte[] request = Zotero.JSON.writeValueAsBytes(Map.of("operation", operation,
                "library", library, "args", args, "state", config.maintenanceDir.toString(),
                "allowWrite", config.readWrite && config.writableLibraries.contains(args.get("library"))));
        if (request.length > 32_768) throw new IllegalArgumentException("Maintenance request is too large");
        var builder = new ProcessBuilder("python3", "-IB", config.maintenanceScript.toString())
                .redirectError(ProcessBuilder.Redirect.DISCARD);
        var env = builder.environment();
        env.keySet().retainAll(java.util.Set.of("PATH", "LANG", "LC_ALL", "TZ"));
        env.put("ZOTERO_API_KEY", config.zoteroKey);
        if (!config.proxySetting.isBlank()) env.put("https_proxy", config.proxySetting);
        var process = builder.start();
        var reader = new FutureTask<>(() -> process.getInputStream().readNBytes(MAX_OUTPUT + 1));
        Thread.ofVirtual().start(reader);
        try {
            try (var input = process.getOutputStream()) {
                input.write(request);
            }
            if (!process.waitFor(140, TimeUnit.SECONDS)) {
                throw new IllegalArgumentException("Maintenance timed out. Inspect its backup before retrying");
            }
            byte[] response = reader.get();
            if (process.exitValue() != 0 || response.length > MAX_OUTPUT) throw new IOException();
            // Also check decoded text before returning the worker response.
            JsonNode result = Zotero.JSON.readTree(new String(response, StandardCharsets.UTF_8));
            if (result.has("error")) throw new IllegalArgumentException(result.path("error").asText());
            return result;
        } catch (ExecutionException failure) {
            throw new IOException("Maintenance worker response could not be read", failure);
        } finally {
            process.destroyForcibly();
        }
    }
}
