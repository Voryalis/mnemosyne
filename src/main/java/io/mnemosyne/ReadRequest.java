package io.mnemosyne;

import java.util.Map;

/** Resolve the selected library once so a refresh cannot redirect part of a read. */
record ReadRequest(Libraries.Library library, Map<String, Object> arguments) {
    static ReadRequest resolve(Libraries libraries, Map<String, Object> args) throws InterruptedException {
        var available = libraries.forRead();
        if (!args.containsKey("library")) {
            if (available.containsKey("personal")) return new ReadRequest(available.get("personal"), args);
            if (available.size() == 1) return new ReadRequest(available.values().iterator().next(), args);
        }
        return new ReadRequest(select(available, required(args, "library")), args);
    }

    static Libraries.Library select(Map<String, Libraries.Library> available, String alias) {
        var library = available.get(alias);
        if (library == null) throw new IllegalArgumentException("Unknown or unavailable Zotero library");
        return library;
    }

    String path() { return library.path(); }

    String itemPath() { return path() + "/items/" + key("key"); }

    String itemsPath() {
        String base = has("collection") ? path() + "/collections/" + key("collection") : path();
        return base + "/items";
    }

    boolean has(String name) { return arguments.containsKey(name); }

    String key(String name) { return validateKey(required(name)); }

    static String validateKey(String value) {
        if (!value.matches("[A-Z0-9]{8}")) throw new IllegalArgumentException("Invalid Zotero key");
        return value;
    }

    String required(String name) { return required(arguments, name); }

    static String required(Map<String, Object> args, String name) {
        if (!(args.get(name) instanceof String value) || value.isBlank() || value.length() > 512) {
            throw new IllegalArgumentException("Provide a nonempty " + name + " of at most 512 characters");
        }
        return value.strip();
    }

    int integer(String name, int fallback, int min, int max) {
        if (!arguments.containsKey(name)) return fallback;
        if (!(arguments.get(name) instanceof Number value) || value.doubleValue() != value.intValue()
                || value.intValue() < min || value.intValue() > max) {
            throw new IllegalArgumentException(name + " must be an integer between " + min + " and " + max);
        }
        return value.intValue();
    }

    int start() { return integer("start", 0, 0, 100_000_000); }
    int limit() { return integer("limit", 20, 1, 100); }
    int offset() { return integer("offset", 0, 0, 5_000_000); }
    int chars() { return integer("chars", 6000, 1, 16_000); }
}
