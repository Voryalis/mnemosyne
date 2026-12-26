package io.mnemosyne;

import io.modelcontextprotocol.server.McpServerFeatures.SyncToolSpecification;
import io.modelcontextprotocol.spec.McpSchema.CallToolResult;
import io.modelcontextprotocol.spec.McpSchema.TextContent;
import io.modelcontextprotocol.spec.McpSchema.Tool;
import io.modelcontextprotocol.spec.McpSchema.ToolAnnotations;

import java.io.IOException;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

final class ToolRegistry {
    @FunctionalInterface
    interface Operation<T> {
        Object run(T request) throws IOException, InterruptedException;
    }

    private static final Map<String, Object> LIBRARY = Map.of("library",
            Map.of("type", "string", "description", "Configured library from list_libraries"));

    private final List<SyncToolSpecification> tools = new ArrayList<>();
    private final Libraries libraries;
    private final String secret;

    ToolRegistry(Libraries libraries, String secret) {
        this.libraries = libraries;
        this.secret = secret;
    }

    List<SyncToolSpecification> specifications() {
        return List.copyOf(tools);
    }

    void unscoped(String name, String description, Map<String, Object> properties,
            List<String> required, Operation<Map<String, Object>> operation) {
        register(name, description, properties, required, false, operation);
    }

    void read(String name, String description, Map<String, Object> properties,
            List<String> required, Operation<ReadRequest> operation) {
        register(name, description, fields(properties, LIBRARY), required, false,
                args -> operation.run(ReadRequest.resolve(libraries, args)));
    }

    void maintenance(Maintenance worker, String name, String description,
            Map<String, Object> properties, List<String> required, boolean write) {
        var mandatory = new ArrayList<>(required);
        mandatory.add("library");
        register(name, description, fields(properties, LIBRARY), List.copyOf(mandatory), write,
                args -> runMaintenance(worker, name, args, write));
    }

    private Object runMaintenance(Maintenance worker, String name, Map<String, Object> args, boolean write)
            throws IOException, InterruptedException {
        String alias = ReadRequest.required(args, "library");
        var library = libraries.forMaintenance(alias, write);
        var normalized = new HashMap<>(args);
        normalized.put("library", alias);
        return worker.run(name, library.path(), normalized, library.write());
    }

    static Map<String, Object> fields(Map<String, Object> first, Map<String, Object> second) {
        var result = new HashMap<>(first);
        result.putAll(second);
        return Map.copyOf(result);
    }

    private void register(String name, String description, Map<String, Object> properties,
            List<String> required, boolean write, Operation<Map<String, Object>> operation) {
        var schema = Map.<String, Object>of("type", "object", "properties", properties,
                "required", required, "additionalProperties", false);
        var annotations = ToolAnnotations.builder().readOnlyHint(!write).destructiveHint(write)
                .idempotentHint(!write).openWorldHint(true).build();
        var tool = Tool.builder(name, schema).description(description).annotations(annotations).build();
        tools.add(SyncToolSpecification.builder().tool(tool)
                .callHandler((exchange, request) -> execute(operation, request.arguments())).build());
    }

    private CallToolResult execute(Operation<Map<String, Object>> operation, Map<String, Object> args) {
        try {
            Object value = operation.run(args == null ? Map.of() : args);
            return result(Zotero.JSON.writeValueAsString(value), false);
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
            return result("Request interrupted", true);
        } catch (IllegalArgumentException | Zotero.StatusException | Zotero.RateLimitException expected) {
            return result(expected.getMessage(), true);
        } catch (IOException | RuntimeException failure) {
            return result("Unable to read or process the requested Zotero content", true);
        }
    }

    private CallToolResult result(String text, boolean error) {
        if (text == null) {
            text = "Unable to read or process the requested Zotero content";
            error = true;
        } else if (!secret.isEmpty() && text.contains(secret)) {
            text = "Tool response blocked because it contains a configured credential";
            error = true;
        }
        return CallToolResult.builder().content(List.of(TextContent.builder(text).build())).isError(error).build();
    }
}
