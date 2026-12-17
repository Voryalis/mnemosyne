package io.mnemosyne;

import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.time.Duration;
import java.util.List;
import java.util.Map;
import io.modelcontextprotocol.json.McpJsonDefaults;
import io.modelcontextprotocol.server.McpServer;
import io.modelcontextprotocol.server.transport.StdioServerTransportProvider;
import io.modelcontextprotocol.spec.McpSchema.ServerCapabilities;
import okhttp3.*;

// This separate test entry point uses the release JAR as a classpath dependency.
// It serves only synthetic responses in memory and rejects any unexpected route.
public final class Offline {
    private static Response answer(Request request) throws java.io.IOException {
        String path = request.url().encodedPath();
        if (!request.method().equals("GET") || !request.url().host().equals("fixture.invalid")) {
            throw new AssertionError("Unexpected network request");
        }
        Files.writeString(Path.of(System.getenv("HOME"), "requests"), request.url().toString()+"\n",
            StandardOpenOption.CREATE, StandardOpenOption.APPEND);
        Object result;
        if (path.equals("/groups/42")) {
            result=Map.of("id",42,"data",Map.of("name","Transit research","type","PublicOpen","libraryReading","all"));
        } else if (path.equals("/groups/42/items/top")) {
            if (!"transport".equalsIgnoreCase(request.url().queryParameter("q"))) {
                throw new AssertionError("Unexpected search");
            }
            result=List.of(Bridge.paper);
        } else {
            return Bridge.response(request);
        }
        return new Response.Builder().request(request).protocol(Protocol.HTTP_1_1).code(200).message("OK")
            .body(ResponseBody.create(Zotero.JSON.writeValueAsBytes(result),null)).build();
    }
    public static void main(String[] args) throws Exception {
        Config config = new Config(System.getenv());
        if (config.readWrite || !config.zoteroKey.isEmpty() || !List.of(args).equals(List.of("stdio")) ||
            !config.libraries.equals(Map.of("group:42","/groups/42"))) throw new AssertionError("Invalid fixture settings");
        Bridge.generate();
        var client = new OkHttpClient.Builder().addInterceptor(chain -> answer(chain.request()));
        var tools = new ResearchTools(new Zotero(HttpUrl.get("https://fixture.invalid"),"",client),config);
        var transport = new StdioServerTransportProvider(McpJsonDefaults.getMapper());
        McpServer.sync(transport).serverInfo("MNEMOSYNE","0.1.0")
            .capabilities(ServerCapabilities.builder().tools(false).build())
            .requestTimeout(Duration.ofMinutes(3)).tools(tools.specifications()).build();
        Files.writeString(Path.of(System.getenv("HOME"),"started"),Long.toString(ProcessHandle.current().pid()));
    }
}
