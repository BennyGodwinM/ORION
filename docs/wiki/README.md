# Help wiki (UIX-19, UIX-20, UIX-22)

The offline wiki is generated; there are no HTML files in the repository.

```
cargo run -p wiki -- build target/help      # the installer and `cargo run` look for it here
node scripts/wiki_check.js target/help      # opening, search, crawl and hover times (needs Playwright)
```

`cargo run` finds the wiki only in a `help` folder beside the program: build it to
`target/debug/help` to try the "Open in wiki" buttons of a development build.

Sources: `glossary.csv` here (term pages and their summaries; keep it in step with
`docs/user-guide/src/17-glossary.md`, a test compares the number of terms),
`crates/app/help_topics.txt` (module pages), `crates/app/option_help.txt` (option pages), the
example pack manifests (guides) and `docs/user-guide/bibliography.bib` (citations).
`search-terms.txt` lists the 20 terms of the search test.
