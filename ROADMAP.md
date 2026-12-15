# MNEMOSYNE roadmap

| Milestone | Scope | Acceptance |
| --- | --- | --- |
| v0.1.0 · MCP foundation (released) | Java/Python research, maintenance, archives and recovery | Passing Java and Python suites, live disposable-group evidence and recovery checks, versioned release |
| v0.1.1 · Native desktop foundation ([released preview](https://github.com/Voryalis/mnemosyne/releases/tag/v0.1.1)) | Rust/Iced workspace, three complete themes, adaptive layouts, reviewed setup, Secret Service key management, and read-only collection, search and duplicate tools | Build and launch a Linux binary, switch and persist Nivoryth, Aqua Graphite and Obsidian Graphite with shared layout, exercise MCP readiness and bounded shutdown, capture all three themes, record performance and pass all three language suites |
| [v0.1.2 · Desktop setup and browsing](docs/release-notes-v0.1.2.md) | Guided backend approval, visible library IDs and search navigation | Test a fresh bundle and existing profiles, verify theme persistence and compare idle performance with v0.1.1 |
| v0.2.0 · Functional desktop | Packaged first-launch onboarding, UI/UX redesign, richer research navigation, and reviewed maintenance | Verify a fresh native Linux install can configure and connect without a terminal, validate redesigned workflows with the owner, retrieve and cite synthetic records, and exercise preview through verification for duplicate, evidence and recovery workflows in a disposable group |
| v0.3.0 · Research intelligence | Library audit, metadata quality, evidence organization and citation relationships | Validate every audit finding type against a labeled fixture and verify report navigation to its source |
| v0.4.0 · Research automation and Rust migration | Reviewed automation and component-by-component Rust parity | Record cross-implementation parity for each migrated component and profile combined memory, startup and interaction before switching a default |
| v0.5.0 · Cross-platform distribution | Linux, Windows and macOS packages, signatures and updates | Install, launch, upgrade and uninstall signed artifacts on each supported platform with native credential storage |
| v1.0.0 · Stable native research platform | Mature desktop and MCP workflows with verified Rust components | Complete documented research and guarded maintenance acceptance scenarios on every supported platform and publish reproducible distribution checks |

## v0.2.0 implementation order

1. Review the v0.1.1 interface and establish an owner-approved UI/UX direction before expanding desktop functionality. Evaluate navigation, information hierarchy, layout density, accessibility and routine research workflows; prototype and test changes with representative tasks. Preserve rendering correctness, keyboard operation, themes and backend safety.
2. Package the [graphical onboarding workflow](docs/desktop-architecture.md#environment-discovery-and-onboarding) with bundled backend resources, validated proxy guidance, installation testing, and a first-run path into the workspace.
3. Extend the collection and reference browser with attachment text reading and richer citation exports.
4. Add read-only maintenance inspection, evidence verification and backup previews.
5. Build reviewed planning and confirmation flows, followed by disposable-group write verification.
6. Package and test Linux installation, migration and updates.

## UI/UX quality gates

The [v0.1.2 follow-up](docs/release-notes-v0.1.2.md) starts the usability review for the functional desktop milestone. The owner accepted v0.1.1 functionally but found its interface uncomfortable. Identify concrete problems before approving a replacement design. Review first-run setup, library selection, browsing, search, reference details and later maintenance workflows; compare task completion, unnecessary steps, clarity, keyboard accessibility and narrow-window behavior against the existing interface. Require owner acceptance of the revised interaction design before calling the functional desktop complete. Continue usability checks as later research intelligence, automation and cross-platform features are introduced. A separate version number for the redesign is not required.

## Installation direction

Package signed, verified backend components and runtime resources with the distributed Linux desktop. Prefer bundled components for new profiles and offer existing installations only through explicit review. Keep manual configuration available for advanced users. As Rust replaces Java and Python capabilities with verified parity, retire their runtime checks from onboarding. The installed application should eventually support setup and research without Maven, Cargo, Python, Java or terminal knowledge.
