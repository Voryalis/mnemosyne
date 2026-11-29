package io.mnemosyne;

import java.net.InetSocketAddress;
import java.net.Proxy;
import java.net.URI;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.Set;
import java.util.HashSet;
import java.nio.file.Path;

final class Config {
    final Map<String, String> libraries;
    final boolean autoUser;
    final boolean autoGroups;
    final boolean autoWrite;
    final String zoteroKey;
    final Proxy proxy;
    final String httpToken;
    final int port;
    final boolean readWrite;
    final Set<String> writableLibraries;
    final Path maintenanceDir;
    final Path maintenanceScript;
    final String proxySetting;

    Config(Map<String, String> env) {
        zoteroKey = env.getOrDefault("ZOTERO_API_KEY", "");
        httpToken = env.getOrDefault("MNEMOSYNE_HTTP_TOKEN", "");
        if (!httpToken.isEmpty() && !httpToken.matches("[A-Za-z0-9._~-]{32,256}")) {
            throw new IllegalArgumentException("Configure an HTTP token with 32–256 URL-safe characters");
        }
        port = Integer.parseInt(env.getOrDefault("MNEMOSYNE_PORT", "8080"));
        if (port < 1 || port > 65535) {
            throw new IllegalArgumentException("Invalid MCP port");
        }
        proxySetting = env.getOrDefault("MNEMOSYNE_PROXY", "");
        proxy = proxy(proxySetting);
        var configured = new LinkedHashMap<String, String>();
        String user = env.getOrDefault("ZOTERO_USER_ID", "").strip();
        autoUser = user.equals("auto");
        if (!user.isEmpty() && !autoUser) {
            configured.put("personal", "/users/" + numericId(user));
        }
        String groups = env.getOrDefault("ZOTERO_GROUP_IDS", "").strip();
        autoGroups = groups.equals("auto");
        if (!groups.isBlank() && !autoGroups) {
            for (String entry : groups.split(",", -1)) {
                String group = numericId(entry.strip());
                configured.put("group:" + group, "/groups/" + group);
            }
        }
        if (configured.isEmpty() && !autoUser && !autoGroups) {
            throw new IllegalArgumentException("Configure ZOTERO_USER_ID or ZOTERO_GROUP_IDS");
        }
        libraries = Map.copyOf(configured);
        readWrite = switch (env.getOrDefault("MNEMOSYNE_ACCESS_MODE", "read-only")) {
            case "read-only" -> false;
            case "read-write" -> true;
            default -> throw new IllegalArgumentException("Invalid MNEMOSYNE_ACCESS_MODE");
        };
        var writable = new HashSet<String>();
        String allowlist = env.getOrDefault("MNEMOSYNE_WRITE_LIBRARIES", "").strip();
        autoWrite = allowlist.equals("auto");
        if (!allowlist.isBlank() && !autoWrite) {
            for (String entry : allowlist.split(",", -1)) {
                String alias = entry.strip();
                boolean eligible = libraries.containsKey(alias) || (autoUser && alias.equals("personal"))
                        || (autoGroups && alias.matches("group:[1-9][0-9]{0,19}"));
                if (!eligible || !writable.add(alias)) {
                    throw new IllegalArgumentException("Write libraries must be distinct configured library aliases");
                }
            }
        }
        writableLibraries = Set.copyOf(writable);
        if ((autoUser || autoGroups || readWrite) && zoteroKey.isBlank()) {
            throw new IllegalArgumentException("Automatic discovery and read-write mode require a Zotero key");
        }
        if (readWrite && !autoWrite && writableLibraries.isEmpty()) {
            throw new IllegalArgumentException("Read-write mode requires an explicit write allowlist or auto");
        }
        maintenanceDir = settingPath(env.get("MNEMOSYNE_MAINTENANCE_DIR"));
        maintenanceScript = settingPath(env.get("MNEMOSYNE_MAINTENANCE_SCRIPT"));
        if (readWrite && (maintenanceDir == null || maintenanceScript == null)) {
            throw new IllegalArgumentException("Read-write mode requires maintenance directory and script settings");
        }
    }

    boolean allowsWrite(String alias) {
        return readWrite && (autoWrite || writableLibraries.contains(alias));
    }

    private static Path settingPath(String value) {
        if (value == null || value.isBlank()) return null;
        Path path = Path.of(value);
        if (!path.isAbsolute()) throw new IllegalArgumentException("Use absolute maintenance paths");
        return path.normalize();
    }

    private static String numericId(String value) {
        if (!value.matches("[1-9][0-9]{0,19}")) {
            throw new IllegalArgumentException("Zotero library IDs must be positive decimal integers");
        }
        return value;
    }

    private static Proxy proxy(String value) {
        if (value.isBlank()) {
            return Proxy.NO_PROXY;
        }
        URI address = URI.create(value);
        if (address.getHost() == null || address.getPort() < 1 || address.getPort() > 65535
                || address.getRawUserInfo() != null || !address.getRawPath().isEmpty()
                || address.getRawQuery() != null || address.getRawFragment() != null) {
            throw new IllegalArgumentException("Proxy must be a scheme, host and port");
        }
        var type = switch (address.getScheme()) {
            case "http" -> Proxy.Type.HTTP;
            case "socks5", "socks5h" -> Proxy.Type.SOCKS;
            default -> throw new IllegalArgumentException("Unsupported proxy scheme");
        };
        return new Proxy(type, InetSocketAddress.createUnresolved(address.getHost(), address.getPort()));
    }
}
