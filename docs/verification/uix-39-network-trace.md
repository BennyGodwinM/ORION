# UIX-39.2 network trace (24 December 2026)

**Check:** "Network requests from the application while it opens the wiki and 10 examples = 0,
a network trace of one full session."

## Examples: the real application

`crates/app/tests/real_uix_39_network_trace.rs` (Linux; needs `unshare`, `xvfb-run`, `strace`).
The real `orion` binary (debug build) runs with default settings (network access Open, not locked
mode) inside `unshare -n` (a network namespace with no interface) under
`strace -f -e trace=network`. For each of 10 pack examples (airfoil, icofoam-step,
simplefoam-channel, pimplefoam-step, rhocentralfoam-forward-step, interfoam-channel,
buoyantfoam-step, reactingfoam-channel, water-pipe, wedge-shock) it runs `orion import-case`
(the import that File > Import OpenFOAM Case and the example guides use) and then starts the GUI
on the imported project, waiting for the project open in the access log.

Result: 10 of 10 examples opened, 4,393 network-class system calls traced, **0 connects or sends
to any internet address**. The only internet-family socket is the single-instance listener
(`TcpListener::bind(("127.0.0.1", 0))`, one per launch), which a second launch uses to bring the
first window forward; it is bound to loopback and never leaves the machine.

```
CARGO_PROFILE_DEV_DEBUG=0 cargo test -p app --test real_uix_39_network_trace -- --nocapture
```

## Wiki: what the browser loads

A help button hands its page to the computer's browser as a `file://` address
(`crates/app/src/wiki_link.rs`), so the application itself opens no connection for the wiki. What
the browser then loads was traced once: the wiki built with `cargo run -p wiki -- build <dir>`
(304 HTML pages) was opened page by page in headless Chromium (Playwright) recording every
request. Result: 1,216 requests, all `file://`; **0 external requests**. The same rule is checked
on every build by `test_uix_19_nothing_is_loaded_from_outside_the_wiki` (crates/wiki/tests),
which refuses any script, style, image or font address outside the wiki.

## Limits

Linux under Xvfb with the stub backend, not Windows. The Windows network stack and a Windows
browser were not traced.
