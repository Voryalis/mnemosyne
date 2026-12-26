# Mnemosyne

Search your Zotero library, read papers and trace a passage back to its source. Use the Linux desktop or connect an AI assistant through the Model Context Protocol (MCP).

[Linux download](https://github.com/Voryalis/mnemosyne/releases/tag/v0.1.2) · [MCP setup](docs/mcp.md#quick-start) · [Tool reference](docs/mcp.md#research-interface) · [Roadmap](ROADMAP.md)

<p align="center">
  <img src="docs/screenshots/research-reader.png" width="720" alt="The development build showing a PDF passage, its page number and the source title in the Obsidian Graphite theme">
</p>

## Native desktop preview

The desktop runs a local read-only Java session. Browse collections, search references, read notes and inspect duplicate candidates. Choose Nivoryth, Aqua Graphite or Obsidian Graphite. Existing MCP deployments and the Java v0.1.0 backend stay unchanged.

### Try the Linux desktop preview

Download the Linux x86_64 archive and checksum from the [release page](https://github.com/Voryalis/mnemosyne/releases/tag/v0.1.2). The desktop requires glibc 2.39 or newer and native display libraries. The backend requires Java 21. Run these commands from the directory containing both files.

```sh
sha256sum -c mnemosyne-0.1.2-linux-x86_64.tar.gz.sha256 &&
tar -xzf mnemosyne-0.1.2-linux-x86_64.tar.gz &&
cd mnemosyne-0.1.2-linux-x86_64 &&
./launch.sh --display-backend wayland
```

For X11 or XWayland, use `./launch.sh --display-backend x11`. Approve the bundled JAR in Setup and configure a read-only Zotero key. See the [installation and upgrade guide](docs/release-notes-v0.1.2.md) for existing profiles.

## MCP server

The [Java server](https://github.com/Voryalis/mnemosyne/releases/tag/v0.1.0) connects to personal and group libraries. It can search metadata and indexed text, extract pages from attachments, export BibTeX and flag duplicate references.

Build with JDK 21 and Maven 3.9 or later.

```sh
git clone https://github.com/Voryalis/mnemosyne.git
cd mnemosyne
mvn clean verify
```

[Configure your client](docs/mcp.md#quick-start) to launch `target/mnemosyne.jar` over stdio, or [connect ChatGPT](docs/deployment.md). Start with `list_libraries` to check access.

## Library maintenance

The server defaults to read-only access. The optional [Python worker](docs/mcp.md#enable-the-worker) can preview duplicate consolidation, child-note cleanup, evidence archives and recovery. Applying a plan requires write permission, a current plan and its exact confirmation phrase. The worker saves a private backup before writing.

## Project guide

| Area | Documentation |
| --- | --- |
| Desktop | [Build](docs/desktop-development.md) · [Architecture](docs/desktop-architecture.md) · [Themes](docs/design-system.md) · [Performance](docs/performance.md) |
| Server | [Architecture](docs/architecture.md) · [Configuration](docs/mcp.md#connection-settings) · [Troubleshooting](docs/mcp.md#troubleshooting) |
| Maintenance | [Tool reference](docs/mcp.md#maintenance-tools) · [Command line](docs/zotero-maintenance.md) · [Evidence archives](docs/zotero-ai-evidence.md) |
| Testing | [Local checks](docs/mcp.md#development) · [Release verification](docs/release-verification.md) · [Desktop review](docs/desktop-ui-review.md) |

[![Backend CI](https://github.com/Voryalis/mnemosyne/actions/workflows/maven.yml/badge.svg)](https://github.com/Voryalis/mnemosyne/actions/workflows/maven.yml)
[![Desktop CI](https://github.com/Voryalis/mnemosyne/actions/workflows/desktop.yml/badge.svg)](https://github.com/Voryalis/mnemosyne/actions/workflows/desktop.yml)

[MIT license](LICENSE) · [Support the project](https://ko-fi.com/voryalis)
