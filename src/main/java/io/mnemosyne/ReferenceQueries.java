package io.mnemosyne;

import tools.jackson.databind.JsonNode;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.Map;

final class ReferenceQueries {
    private static final Map<String, String> ORDERED_REFERENCES = Map.of(
            "itemType", "-attachment || note", "sort", "dateAdded", "direction", "asc");

    private final Zotero zotero;
    private final Libraries libraries;

    ReferenceQueries(Zotero zotero, Libraries libraries) {
        this.zotero = zotero;
        this.libraries = libraries;
    }

    Map<String, Object> collections(ReadRequest request) throws IOException, InterruptedException {
        return page(zotero.page(request.path() + "/collections", Map.of(), request.start(), request.limit()));
    }

    JsonNode reference(ReadRequest request) throws IOException, InterruptedException {
        return zotero.json(request.itemPath());
    }

    Map<String, Object> standaloneNotes(ReadRequest request) throws IOException, InterruptedException {
        return page(zotero.page(request.path() + "/items/top", Map.of("itemType", "note"),
                request.start(), request.limit()));
    }

    Map<String, Object> searchFullText(ReadRequest request) throws IOException, InterruptedException {
        return page(zotero.page(request.path() + "/items",
                Map.of("q", request.required("query"), "qmode", "everything"), request.start(), request.limit()));
    }

    Map<String, Object> items(ReadRequest request) throws IOException, InterruptedException {
        var query = new HashMap<String, String>();
        if (request.has("itemType")) {
            String value = request.required("itemType");
            if (!value.matches("[A-Za-z]+")) throw new IllegalArgumentException("Provide one Zotero item type");
            query.put("itemType", value);
        }
        return page(zotero.page(request.itemsPath(), query, request.start(), request.limit()));
    }

    Map<String, Object> search(ReadRequest request) throws IOException, InterruptedException {
        var library = request.library();
        var result = zotero.page(library.path() + "/items/top",
                Map.of("q", request.required("query"), "itemType", "-attachment || note"),
                request.start(), request.limit());
        var results = new ArrayList<Map<String, String>>();
        for (var item : result.items()) {
            results.add(Map.of("id", library.alias() + "/" + item.path("key").asText(),
                    "title", Citations.title(item), "url", Citations.sourceUrl(item)));
        }
        var output = new LinkedHashMap<String, Object>();
        output.put("results", results);
        output.put("nextStart", result.nextStart());
        return output;
    }

    Map<String, Object> fetch(Map<String, Object> args) throws IOException, InterruptedException {
        String id = ReadRequest.required(args, "id");
        String[] parts = id.split("/", -1);
        if (parts.length != 2) throw new IllegalArgumentException("Use an ID returned by search");
        String library = ReadRequest.select(libraries.forRead(), parts[0]).path();
        var item = zotero.json(library + "/items/" + ReadRequest.validateKey(parts[1]));
        String text = Zotero.JSON.writeValueAsString(item.path("data"));
        return Map.of("id", id, "title", Citations.title(item), "url", Citations.sourceUrl(item),
                "text", text, "metadata", Citations.source(zotero, library, item));
    }

    Map<String, Object> references(ReadRequest request) throws IOException, InterruptedException {
        return page(zotero.page(request.itemsPath() + "/top", Map.of("itemType", "-attachment || note"),
                request.start(), request.limit()));
    }

    Map<String, Object> children(ReadRequest request, String type) throws IOException, InterruptedException {
        String path = request.path() + "/items";
        if ("attachment".equals(type)) {
            path = request.has("key") ? request.itemPath() + "/children" : path + "/top";
        } else if (request.has("parent")) {
            path += "/" + request.key("parent") + "/children";
        }
        var result = zotero.page(path, Map.of("itemType", type), request.start(), request.limit());
        var summaries = new ArrayList<Map<String, String>>();
        for (var item : result.items()) {
            var data = item.path("data");
            summaries.add(Map.of("key", item.path("key").asText(), "title", Citations.title(item),
                    "parentItem", data.path("parentItem").asText(), "filename", data.path("filename").asText(),
                    "contentType", data.path("contentType").asText(), "linkMode", data.path("linkMode").asText()));
        }
        return page(new Zotero.Page(Zotero.JSON.valueToTree(summaries), result.nextStart(), result.total()));
    }

    Map<String, Object> duplicates(ReadRequest request) throws IOException, InterruptedException {
        int start = request.start();
        int scan = request.integer("limit", 200, 1, 500);
        int cursor = start;
        int scanned = 0;
        var duplicates = new Duplicates();
        Integer next;
        do {
            var page = zotero.page(request.path() + "/items/top", ORDERED_REFERENCES,
                    cursor, Math.min(100, scan - scanned));
            page.items().forEach(duplicates::add);
            scanned += page.items().size();
            next = page.nextStart();
            if (next != null) cursor = next;
        } while (next != null && scanned < scan);
        var result = new LinkedHashMap<String, Object>();
        result.put("matches", duplicates.findings());
        result.put("start", start);
        result.put("scanned", scanned);
        result.put("nextStart", next);
        return result;
    }

    Map<String, Object> bibtex(ReadRequest request) throws IOException, InterruptedException {
        var result = new LinkedHashMap<String, Object>();
        byte[] exported;
        if (request.has("key")) {
            exported = zotero.get(request.itemPath(), Map.of("format", "bibtex"));
        } else {
            var path = request.path() + "/items/top";
            var page = zotero.page(path, ORDERED_REFERENCES, request.start(),
                    request.integer("limit", 20, 1, 50));
            var keys = new ArrayList<String>();
            page.items().forEach(item -> keys.add(ReadRequest.validateKey(item.path("key").asText())));
            exported = keys.isEmpty() ? new byte[0] : zotero.get(request.path() + "/items", Map.of(
                    "format", "bibtex", "itemKey", String.join(",", keys), "limit", Integer.toString(keys.size())));
            result.put("nextStart", page.nextStart());
        }
        result.put("bibtex", new String(exported, StandardCharsets.UTF_8));
        return result;
    }

    private static Map<String, Object> page(Zotero.Page page) {
        var result = new LinkedHashMap<String, Object>();
        result.put("items", page.items());
        result.put("nextStart", page.nextStart());
        result.put("total", page.total());
        return result;
    }
}
