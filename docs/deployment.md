# Deploying for ChatGPT

Choose an [authorized tunnel](https://developers.openai.com/api/docs/guides/secure-mcp-tunnels) for a private stdio server or an [HTTPS gateway](#gateway-setup) for the HTTP transport. Start with a Zotero key limited to the libraries your users should see.

## Check a tunnel connection

Check each step from the machine that runs the client. The examples assume a profile named `mnemosyne` and a local listener on port 8081. Use the profile and address shown in your own startup summary.

1. Run `tunnel-client doctor --profile mnemosyne --explain` with the same environment as your launcher. A second shell may lack credentials that the launcher loads privately.
2. With the client running, check `curl --noproxy '*' -i --max-time 5 http://127.0.0.1:8081/readyz`. This checks local readiness at that moment. Look at subsequent polling messages for connection failures.
3. If the client reports a TLS handshake timeout contacting `api.openai.com`, check its outbound HTTPS route. The [tunnel client proxy settings](https://github.com/openai/tunnel-client/blob/master/docs/configuration.md#outbound-http-proxy) govern this connection. `MNEMOSYNE_PROXY` controls the Java and Python connections to Zotero.
4. From the connected client, call `list_libraries`, then `list_collections` with an accessible alias and `limit` set to 1. The first call can return cached discovery data. The second requests a page from Zotero.

Keep the tunnel launcher running during the checks. The desktop uses its own local session. Remove identifiers and secrets before sharing logs.

## Gateway setup

Run Mnemosyne under a dedicated account on the same host or network namespace as the gateway. Use HTTPS on the gateway with a certificate trusted by ChatGPT. Keep the JVM listener on its built-in loopback address.

Deploy an MCP-compatible OAuth 2.1 gateway and authorization server using the provider's documentation. The two services can be integrated in one gateway.

1. Route the public resource `https://your-host.example/mcp` to the localhost endpoint. Publish OAuth Protected Resource Metadata, and advertise it in the public endpoint's `WWW-Authenticate` challenge for missing or invalid tokens. Set the resource URI to the public MCP URL and publish the issuer's discovery metadata.
2. Configure the authorization server for Authorization Code with PKCE and a ChatGPT-compatible client registration method. Register the exact ChatGPT redirect URI shown by OpenAI or your workspace. Scope access to the approved users or groups, and validate issuer, audience/resource, expiry, and scope before proxying each MCP request.
3. Read the upstream service token from the gateway's private secret configuration. On authenticated traffic, replace `Authorization` with `Bearer <upstream-service-token>` and set upstream `Host` to `127.0.0.1:8080` (or your configured port). Apply the public origin policy at the gateway and omit `Origin` on the local hop. Keep Zotero credentials exclusively in the MNEMOSYNE environment.
4. Forward POST, GET and DELETE along with `Accept`, `Mcp-Session-Id`, `MCP-Protocol-Version`, and `Last-Event-ID` when present. Forward MCP session response headers. Disable proxy buffering for event streams and configure timeouts to allow streaming and document extraction. Use one instance or session affinity.
5. Verify that anonymous public requests receive a 401 and OAuth discovery challenge. Test with an authorized account, confirm users outside the policy cannot connect, and confirm that network clients cannot connect directly to the JVM listener. Avoid recording bearer headers, response bodies, signed storage URLs, or document contents in reverse-proxy logs.

Use ChatGPT's custom-app setup after confirming gateway behavior. The OAuth access token is distinct from the MNEMOSYNE service token and from the Zotero API key. OpenAI's guide describes supported discovery and registration options and the redirect URIs. [OpenAI authentication guide](https://developers.openai.com/apps-sdk/build/auth/) · [MCP authorization specification](https://modelcontextprotocol.io/specification/2025-11-25/basic/authorization)

## Local verification

The following request initializes a local MCP session with a bearer token already available in the shell environment. Run it from a trusted terminal.

```sh
curl -i http://127.0.0.1:8080/mcp \
  -H "Authorization: Bearer ${MNEMOSYNE_HTTP_TOKEN}" \
  -H 'Content-Type: application/json' \
  -H 'Accept: application/json, text/event-stream' \
  --data '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"local-check","version":"1"}}}'
```

An MCP client handles session headers and initialization notifications for subsequent calls. To rotate the service token, update both local service and gateway secret configuration, then restart the MNEMOSYNE process. Rotate the Zotero key independently.


## Rebuild and refresh ChatGPT tools

Build with `mvn clean verify` and deploy the new `target/mnemosyne.jar` together with the current `scripts/` directory if maintenance is enabled. Restart MNEMOSYNE and its tunnel or gateway. Keep the public MCP URL and OAuth settings stable where possible.

Connect with an authenticated MCP client and call `tools/list` after initialization. Check that the new research and maintenance tool names appear and that `apply_maintenance_plan` has the destructive annotation. Refresh the custom app's tools in ChatGPT and open a new conversation with the app enabled. If discovery is cached, reconnect the custom app against the current tunnel URL. Confirm discovery with `refresh_libraries`, inspect the returned effective permissions, and make a read-only list or verification call. Use synthetic fixtures for automated write-path validation. Use the [disposable-group procedure](release-verification.md) for live write-path validation.

For write deployments, grant access to the custom app only to users authorized to make changes to every library the deployment can write. The gateway controls access to the process. The process checks its configured write scope, the key’s current Zotero grants, and the selected group’s editing policy. Review and apply must use the same private maintenance storage. Retain backups according to your library's recovery policy and preserve the staged manifest for independent evidence verification.


## Deploying with automatic library discovery

Set `ZOTERO_USER_ID=auto` to identify the key owner and `ZOTERO_GROUP_IDS=auto` to discover that user’s accessible groups. Each option can be used independently or paired with explicit IDs. Keep the key in the server environment. Discovery uses the key in the Zotero authentication header and reports only library metadata and effective permissions.

The server refreshes discovery about every five minutes. An operator can request an immediate refresh through `refresh_libraries`. If Zotero rejects the credentials or a refresh fails, automatically discovered routes become unavailable until a successful refresh. Explicit routes remain configured and are subject to Zotero’s checks. Each apply checks fresh permissions even if the listing is cached.

Set `MNEMOSYNE_WRITE_LIBRARIES=auto` together with `MNEMOSYNE_ACCESS_MODE=read-write` only when the app’s authorized users can write to all exposed writable libraries, including future groups. To restrict the app to a fixed write scope, use an explicit alias allowlist with automatic read discovery. For deployment checks, use a read-only key or a mocked Zotero upstream and verify the flags returned by `refresh_libraries`.


## Deploying the maintenance worker with SOCKS5

1. As the service account, create a Python 3.10+ virtual environment and install the optional SOCKS dependency from the checkout.

   ```sh
   python3 -m venv /path/to/mnemosyne-venv
   /path/to/mnemosyne-venv/bin/python -m pip install -r requirements-socks.txt
   /path/to/mnemosyne-venv/bin/python3 -I -c 'import socks'
   ```

2. Put the virtual environment's `bin` directory first on the MNEMOSYNE service's `PATH`. The JVM launches `python3 -IB`, so packages must be installed in that interpreter's environment. Set `MNEMOSYNE_PROXY=socks5h://127.0.0.1:1080` or use the equivalent `socks5://` scheme. The proxy endpoint must be reachable from the service. Zotero API and storage hostnames are resolved by the proxy. For HTTP CONNECT or direct HTTPS, PySocks is optional.
3. Run `mvn clean verify` and deploy the new `target/mnemosyne.jar` and the matching `scripts/` directory together. Keep the existing maintenance directory, library and write settings. If your deployment uses a custom CA, provide it to the Java trust store and configure Python through `SSL_CERT_FILE` or `SSL_CERT_DIR` as appropriate. Both clients verify the destination certificate and hostname.
4. Restart MNEMOSYNE. If the tunnel launches or supervises the server, restart it as well. From ChatGPT, check `refresh_libraries` and run a read-only maintenance operation such as `plan_child_note_cleanup` for a known parent. Leave the resulting plan unapplied during verification.

## Troubleshooting maintenance

A successful `list_backups` call confirms the worker can read local backup storage. A child-note cleanup preview also makes Python HTTPS requests through the configured proxy, validates Zotero's item and collection pages, and scans the results for protected evidence before saving a plan.

Maintenance errors include a phase, a code, and a trace ID. Use the trace ID to find the matching `MNEMOSYNE maintenance` entry in the Java service log. The service discards raw Python stderr and logs only the generated trace ID and validated diagnostic fields. Zotero response bodies, request URLs, item data, and exception traces stay out of both diagnostics and service logs.

| Diagnostic | What to check |
| --- | --- |
| `validate_request/validation` | Supply the exact library alias from `list_libraries`, distinct parent keys, and a page limit from 1 through 50. |
| `scan_items/tls_certificate` or `scan_collections/tls_certificate` | Verify the Python interpreter and its trusted CA bundle. Use `SSL_CERT_FILE` or `SSL_CERT_DIR` as appropriate. |
| `socks`, `network`, or `network_timeout` | Check that the SOCKS endpoint is reachable from the worker and can establish the upstream TLS connection. |
| `upstream_http` | Use the reported HTTP status to check Zotero access, rate limits, or upstream availability. |
| `pagination_headers`, `page_shape`, or `record_shape` | The scan received missing headers or an invalid Zotero response. The phase identifies the endpoint family. |
| `library_changed` or `pagination_inconsistent` | Rerun the preview once the library is stable. The scan stops before creating a plan. |
| `worker_version`, `worker_protocol`, or `worker_exit` | Check that the deployed JAR and Python scripts are from the same revision. Verify the service interpreter and its dependencies. |

For a Fish shell, run these commands from the checkout after the fix lands on `main`. Substitute the existing worker virtual environment. If the service supervisor sets its own environment, use the same interpreter and `PATH` there.

```fish
git switch main; and git pull --ff-only
set -l mnemosyne_venv /path/to/mnemosyne-venv
"$mnemosyne_venv/bin/python" -m pip install -r requirements-socks.txt; and "$mnemosyne_venv/bin/python3" -I -c 'import socks'
set -gx PATH "$mnemosyne_venv/bin" $PATH
mvn clean verify
```

Deploy the rebuilt JAR together with the matching `scripts/` directory and restart the MCP server using the existing service configuration. Restart the tunnel if it launches the server. In ChatGPT, run `list_backups` and check for `"diagnosticsVersion": 1` in the tool response. Then retry `plan_child_note_cleanup` with a known parent key and leave the plan unapplied. If it fails, capture the phase, code, and trace ID.
