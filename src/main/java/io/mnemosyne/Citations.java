package io.mnemosyne;

import tools.jackson.databind.JsonNode;

import java.io.IOException;
import java.util.Map;

final class Citations {
    private Citations() {}

    static Map<String, Object> source(Zotero zotero, String library, JsonNode item)
            throws IOException, InterruptedException {
        String parent = item.path("data").path("parentItem").asText();
        var reference = parent.isEmpty() ? item : zotero.json(library + "/items/" + ReadRequest.validateKey(parent));
        return Map.of("itemKey", item.path("key").asText(), "itemUrl", sourceUrl(item),
                "referenceKey", reference.path("key").asText(), "referenceUrl", sourceUrl(reference),
                "bibliography", reference.path("data"));
    }

    static String sourceUrl(JsonNode item) {
        String url = item.path("links").path("alternate").path("href").asText();
        if (url.startsWith("https://www.zotero.org/") || url.startsWith("https://zotero.org/")) {
            return url;
        }
        var library = item.path("library");
        String id = library.path("id").asText();
        String key = item.path("key").asText();
        if (id.matches("[0-9]+") && key.matches("[A-Z0-9]{8}")) {
            String kind = "group".equals(library.path("type").asText()) ? "groups" : "users";
            return "https://www.zotero.org/" + kind + "/" + id + "/items/" + key;
        }
        return "";
    }

    static String title(JsonNode item) {
        return item.path("data").path("title").asText(item.path("key").asText());
    }
}
