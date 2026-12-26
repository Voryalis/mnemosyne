package io.mnemosyne;

import org.jsoup.Jsoup;
import tools.jackson.databind.JsonNode;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.Arrays;
import java.util.Base64;
import java.util.HexFormat;
import java.util.LinkedHashMap;
import java.util.Map;

final class DocumentQueries {
    private final Zotero zotero;

    DocumentQueries(Zotero zotero) {
        this.zotero = zotero;
    }

    Map<String, Object> source(ReadRequest request) throws IOException, InterruptedException {
        return Citations.source(zotero, request.path(), zotero.json(request.itemPath()));
    }

    Map<String, Object> attachment(ReadRequest request) throws IOException, InterruptedException {
        String path = request.itemPath();
        int page = request.integer("page", 1, 1, Integer.MAX_VALUE);
        int offset = request.offset();
        int chars = request.chars();
        var item = zotero.json(path);
        var data = storedAttachment(item);
        String type = Documents.type(data.path("contentType").asText(), data.path("filename").asText());
        var context = new LinkedHashMap<String, Object>();
        context.put("source", Citations.source(zotero, request.path(), item));
        byte[] bytes = zotero.attachment(path + "/file");
        checkAttachmentCredentials(bytes);
        context.putAll(Documents.extract(bytes, type, page, offset, chars));
        return context;
    }

    private static JsonNode storedAttachment(JsonNode item) {
        var data = item.path("data");
        requireType(data, "attachment");
        String mode = data.path("linkMode").asText();
        if (!mode.equals("imported_file") && !mode.equals("imported_url")) {
            throw new IllegalArgumentException("Attachment bytes are available only for Zotero-stored files");
        }
        return data;
    }

    Map<String, Object> download(ReadRequest request) throws IOException, InterruptedException {
        String expected = request.has("expectedSha256") ? request.required("expectedSha256") : "";
        return attachmentBytes(request, expected, true);
    }

    Map<String, Object> verify(ReadRequest request) throws IOException, InterruptedException {
        return attachmentBytes(request, request.required("expectedSha256"), false);
    }

    private Map<String, Object> attachmentBytes(ReadRequest request, String expected, boolean includeBytes)
            throws IOException, InterruptedException {
        if (!expected.isEmpty() && !expected.matches("(?i)[0-9a-f]{64}")) {
            throw new IllegalArgumentException("Provide a 64-digit SHA-256 hex digest");
        }
        String path = request.itemPath();
        var data = storedAttachment(zotero.json(path));
        byte[] bytes = zotero.attachment(path + "/file");
        if (includeBytes) checkAttachmentCredentials(bytes);
        String digest = sha256(bytes);
        var result = new LinkedHashMap<String, Object>();
        result.put("filename", data.path("filename").asText());
        result.put("size", bytes.length);
        result.put("sha256", digest);
        boolean matches = expected.equalsIgnoreCase(digest);
        if (!expected.isEmpty()) result.put("verified", matches);
        if (!includeBytes) return result;

        int offset = request.integer("offset", 0, 0, bytes.length);
        if (offset > 0 && expected.isEmpty()) {
            throw new IllegalArgumentException("Supply the first chunk's SHA-256 for continuation");
        }
        if (!expected.isEmpty() && !matches) return result;
        int end = Math.min(bytes.length, offset + request.chars());
        result.put("base64", Base64.getEncoder().encodeToString(Arrays.copyOfRange(bytes, offset, end)));
        result.put("offset", offset);
        result.put("nextOffset", end == bytes.length ? null : end);
        return result;
    }

    private static String sha256(byte[] bytes) {
        try {
            return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(bytes));
        } catch (NoSuchAlgorithmException impossible) {
            throw new IllegalStateException(impossible);
        }
    }

    private void checkAttachmentCredentials(byte[] bytes) {
        // Binary chunks cannot be redacted without corrupting the download.
        String secret = zotero.secret();
        if (!secret.isEmpty() && new String(bytes, StandardCharsets.UTF_8).contains(secret)) {
            throw new IllegalArgumentException("Attachment blocked because it contains a configured credential");
        }
    }

    Map<String, Object> note(ReadRequest request) throws IOException, InterruptedException {
        var item = zotero.json(request.itemPath());
        requireType(item.path("data"), "note");
        var result = Documents.chunk(Jsoup.parse(item.path("data").path("note").asText()).wholeText(),
                request.offset(), request.chars());
        result.put("source", Citations.source(zotero, request.path(), item));
        return result;
    }

    Map<String, Object> indexed(ReadRequest request) throws IOException, InterruptedException {
        String path = request.itemPath();
        var index = zotero.json(path + "/fulltext");
        var result = Documents.chunk(index.path("content").asText(), request.offset(), request.chars());
        result.put("indexCoverage", Map.of("indexedPages", index.path("indexedPages"), "totalPages",
                index.path("totalPages"), "indexedChars", index.path("indexedChars"), "totalChars",
                index.path("totalChars")));
        result.put("source", Citations.source(zotero, request.path(), zotero.json(path)));
        return result;
    }

    private static void requireType(JsonNode data, String type) {
        if (!type.equals(data.path("itemType").asText())) {
            throw new IllegalArgumentException("Expected a Zotero " + type + " key");
        }
    }
}
