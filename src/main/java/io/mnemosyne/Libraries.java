package io.mnemosyne;

import tools.jackson.databind.JsonNode;

import java.io.IOException;
import java.time.Clock;
import java.time.Duration;
import java.time.Instant;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.TreeMap;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;

final class Libraries {
    private static final Duration REFRESH = Duration.ofMinutes(5);
    private static final Duration RETRY = Duration.ofSeconds(30);

    record Library(String alias, String id, String type, String name, boolean read, boolean write) {
        String path() { return "/" + (type.equals("group") ? "groups" : "users") + "/" + id; }
    }
    record Snapshot(Map<String, Library> libraries, String status) {}
    private record Identity(String id, String name, JsonNode access) {}

    private final Config config;
    private final Zotero zotero;
    private final Clock clock;
    private final Map<String, Library> explicit;
    private Snapshot latest;
    private Instant refreshAfter = Instant.MIN;

    Libraries(Config config, Zotero zotero, Clock clock) {
        this(config, zotero, clock, config.libraries);
    }

    Libraries(Config config, Zotero zotero, Clock clock, Map<String, String> configured) {
        this.config = config;
        this.zotero = zotero;
        this.clock = clock;
        var rows = new LinkedHashMap<String, Library>();
        configured.forEach((alias, path) -> {
            String id = path.substring(path.lastIndexOf('/') + 1);
            boolean group = path.startsWith("/groups/");
            rows.put(alias, new Library(alias, id, group ? "group" : "user",
                    group ? "Group " + id : "Personal library", config == null, false));
        });
        explicit = Map.copyOf(rows);
    }

    void startPeriodicRefresh() {
        var scheduler = Executors.newSingleThreadScheduledExecutor(
                Thread.ofPlatform().daemon().name("zotero-library-refresh").factory());
        scheduler.scheduleWithFixedDelay(() -> {
            try {
                snapshot(false);
            } catch (InterruptedException interrupted) {
                Thread.currentThread().interrupt();
            }
        }, 0, 30, TimeUnit.SECONDS);
    }

    synchronized Snapshot snapshot(boolean force) throws InterruptedException {
        if (!force && clock.instant().isBefore(refreshAfter)) return latest;
        try {
            latest = new Snapshot(discover(), "ok");
            refreshAfter = clock.instant().plus(REFRESH);
        } catch (IOException | RuntimeException failure) {
            latest = new Snapshot(explicit, "unavailable");
            refreshAfter = clock.instant().plus(RETRY);
        } catch (InterruptedException interrupted) {
            latest = new Snapshot(explicit, "unavailable");
            refreshAfter = clock.instant().plus(RETRY);
            throw interrupted;
        }
        return latest;
    }

    Map<String, Library> forRead() throws InterruptedException {
        if (config == null || (!config.autoUser && !config.autoGroups)) return explicit;
        var rows = new LinkedHashMap<>(snapshot(false).libraries());
        // Explicit routes retain legacy behavior. Zotero checks access on each request.
        rows.entrySet().removeIf(entry -> !entry.getValue().read() && !explicit.containsKey(entry.getKey()));
        return rows;
    }

    synchronized Library forMaintenance(String alias, boolean write) throws IOException, InterruptedException {
        if (write && !config.allowsWrite(alias)) {
            throw new IllegalArgumentException("Writes are disabled for this library");
        }
        var selected = explicit.get(alias);
        if (selected == null && !(config.autoUser && alias.equals("personal"))
                && !(config.autoGroups && alias.matches("group:[1-9][0-9]{0,19}"))) {
            throw new IllegalArgumentException("Unknown configured library");
        }
        // Protect local backup and manifest data as well as writes with current Zotero permissions.
        try {
            var identity = identity();
            Library library;
            if (alias.equals("personal")) {
                library = personal(selected == null ? identity.id() : selected.id(), identity, !write);
            } else {
                String id = alias.substring("group:".length());
                library = group(id, zotero.json("/groups/" + id), identity, selected == null);
            }
            if (write ? library.write() : library.read()) return library;
        } catch (IOException | RuntimeException failure) {
            latest = new Snapshot(explicit, "unavailable");
            refreshAfter = clock.instant();
            throw failure;
        }
        // Ensure the next listing also observes a changed permission.
        refreshAfter = clock.instant();
        throw new IllegalArgumentException(write ? "Zotero write permission is unavailable for this library"
                : "Zotero read permission is unavailable for this library");
    }

    private Map<String, Library> discover() throws IOException, InterruptedException {
        if (config == null) return explicit;
        Identity identity = zotero.secret().isBlank() ? null : identity();
        var rows = new TreeMap<String, Library>();
        if (config.autoUser || explicit.containsKey("personal")) {
            String id = config.autoUser ? identity.id() : explicit.get("personal").id();
            rows.put("personal", personal(id, identity, true));
        }
        if (config.autoGroups) discoverGroups(identity, rows);
        for (var library : explicit.values()) {
            if (!library.type().equals("group")) continue;
            try {
                var group = group(library.id(), zotero.json(library.path()), identity, false);
                rows.put(group.alias(), group);
            } catch (Zotero.StatusException failure) {
                if (failure.status != 403 && failure.status != 404) throw failure;
                rows.put(library.alias(), library);
            }
        }
        return Map.copyOf(rows);
    }

    private Identity identity() throws IOException, InterruptedException {
        JsonNode info = zotero.json("/keys/current");
        String id = id(info.path("userID"));
        String name = name(info.path("displayName"), name(info.path("username"), "Personal library"));
        JsonNode access = info.path("access");
        if (!access.isMissingNode() && !access.isObject()) {
            throw new IOException("Invalid Zotero access metadata");
        }
        return new Identity(id, name, access);
    }

    private Library personal(String id, Identity identity, boolean probe) throws IOException, InterruptedException {
        boolean owner = identity != null && identity.id().equals(id);
        JsonNode grant = owner ? identity.access().path("user") : null;
        boolean read = owner && granted(grant, "library");
        if (probe && !read) {
            try {
                zotero.page("/users/" + id + "/items", Map.of(), 0, 1);
                read = true;
            } catch (Zotero.StatusException failure) {
                if (failure.status != 403 && failure.status != 404) throw failure;
            }
        }
        return new Library("personal", id, "user", owner ? identity.name() : "Personal library",
                read, owner && read && granted(grant, "write") && config.allowsWrite("personal"));
    }

    private void discoverGroups(Identity identity, Map<String, Library> rows)
            throws IOException, InterruptedException {
        String path = "/users/" + identity.id() + "/groups";
        Integer start = 0;
        do {
            var page = zotero.page(path, Map.of(), start, 100);
            for (var entry : page.items()) {
                var group = group(id(entry.path("id")), entry, identity, true);
                if (rows.putIfAbsent(group.alias(), group) != null) {
                    throw new IOException("Group list changed during discovery");
                }
            }
            start = page.nextStart();
        } while (start != null);
    }

    private Library group(String id, JsonNode entry, Identity identity, boolean membershipRequired) throws IOException {
        if (!id(entry.path("id")).equals(id)) throw new IOException("Unexpected Zotero group ID");
        var data = entry.path("data");
        String alias = "group:" + id;
        String type = data.path("type").asText();
        boolean read = (type.equals("PublicOpen") || type.equals("PublicClosed"))
                && data.path("libraryReading").asText().equals("all");
        boolean keyWrite = false;
        if (identity != null) {
            boolean admin = hasId(data.path("owner"), identity.id()) || containsId(data.path("admins"), identity.id())
                    || granted(entry.path("meta"), "isAdmin");
            boolean member = admin || containsId(data.path("members"), identity.id());
            var grants = identity.access().path("groups");
            read = (!membershipRequired || member) && (read || granted(grants.path(id), "library")
                    || (member && granted(grants.path("all"), "library")));
            boolean editor = admin || (member && data.path("libraryEditing").asText().equals("members"));
            keyWrite = editor && (canWrite(grants.path(id)) || canWrite(grants.path("all")));
        }
        return new Library(alias, id, "group", name(data.path("name"), "Group " + id),
                read, read && keyWrite && config.allowsWrite(alias));
    }

    private static boolean canWrite(JsonNode grant) {
        return granted(grant, "library") && granted(grant, "write");
    }

    private static boolean granted(JsonNode node, String permission) {
        if (node == null) return false;
        var value = node.path(permission);
        return value.isBoolean() && value.booleanValue();
    }

    private static boolean containsId(JsonNode ids, String id) {
        if (!ids.isArray()) return false;
        for (var candidate : ids) {
            if (hasId(candidate, id)) return true;
        }
        return false;
    }

    private static boolean hasId(JsonNode node, String id) {
        return (node.isIntegralNumber() || node.isTextual()) && node.asText().equals(id);
    }

    private static String id(JsonNode node) throws IOException {
        String id = node.asText();
        if ((!node.isIntegralNumber() && !node.isTextual()) || !id.matches("[1-9][0-9]{0,19}")) {
            throw new IOException("Invalid Zotero library ID");
        }
        return id;
    }

    private static String name(JsonNode node, String fallback) {
        return node.isTextual() && !node.asText().isBlank() ? node.asText() : fallback;
    }
}
