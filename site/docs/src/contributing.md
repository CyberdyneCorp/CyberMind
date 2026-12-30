# Contributing

The source code is on [GitHub](https://github.com/CyberdyneCorp/CyberMind), under the MIT License. For a mistake or an idea, open an
[issue](https://github.com/CyberdyneCorp/CyberMind/issues). For a change, open a pull request.

## Before you send a change

```sh
cargo fmt --all
cargo test --workspace
cargo clippy --workspace --all-targets
```

Then try it, on the desktop and in a browser. Both use the same code, but fonts, clipboard and files behave differently.

- A corrected mistake comes with a test that fails without the correction.
- A change that users notice comes with a change in the README and in these pages.
- Keep functions short and names plain. The best change is often a smaller one.

## Tests

| Where | What |
|---|---|
| `crates/cybermind-core/tests/` | Model, layout, formats, diagrams, formulas, tools |
| `crates/cybermind-app/src/editor/tests.rs`, `diagram_tests.rs`, `sharing_tests.rs` | The editor, driven by simulated keys and clicks |
| `crates/cybermind-agent/tests/` | The assistant, against a simulated Claude |
| `crates/cybermind-mcp/tests/` | The MCP server |
| `crates/cybermind-sync/tests/` | Merging the changes of several people |
| `crates/cybermind-live/tests/` | A shared map in the app, with a simulated server |
| `crates/cybermind-server/tests/` | The server, also with the client of the app. Most need PostgreSQL and are ignored without it, see the README of the crate |
| `crates/cybermind-update/tests/` | Finding, checking and installing updates |
| `packaging/tests.py` | Collecting the licences |

To see how a diagram is drawn without starting the app:

```sh
cargo run -p cybermind-core --example diagram -- in.mmd out.png
```

## Larger changes

Larger changes begin as text. The folder `openspec/` holds what CyberMind has to do, in the form of
[OpenSpec](https://openspec.dev):

- `openspec/specs/` says what holds today.
- `openspec/changes/` has a folder for each planned change, with a proposal, the new requirements and a list of tasks.

Open an issue before you write a proposal of your own. One rule stands above the plans: CyberMind stays usable in full without an
account or a server (`openspec/specs/local-first`).

## Documentation

This book is in `site/docs/src/`, one Markdown file for each page. Lists such as the shortcuts, formats and tools are made from the source
code:

```sh
python3 site/docs/tools/generate.py           # after a change of commands, formats, themes, templates or tools
python3 site/docs/tools/generate.py --check   # only tells what is out of date
python3 site/docs/tools/check.py site/public  # checks links and pictures of the built site
```

The diagrams come from `site/docs/examples/`. The pages show these files as text, and `site/docs/tools/draw.py` draws them with
CyberMind's own exporter, so text and picture agree.
