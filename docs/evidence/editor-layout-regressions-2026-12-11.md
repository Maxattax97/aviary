# Editor layout regression checks, 2026-12-11

An isolated archive of `f943121ff01e6f36d19eb0156e7f37705d5d1662` was
tested with the pre-existing editor test changes in `src/client.rs`. The
formatted candidate has Git blob ID
`c041a4862702d90e0fa2154ee2c56a938c20db6f`. Its only production-code
difference from the archive is formatting; it adds renderer and state tests
and retains the existing test functions and assertions.

On Linux 7.3.4 x86_64 with rustc 1.90.0,
`CCACHE_DISABLE=1 cargo test --locked --offline --bin aviary -- --test-threads=1`
passed all 124 binary tests. The added checks cover narrow long-recipient
visibility and review, reply and lookup drawing widths, refresh diagnostics,
and uncertain-discard controls. Other existing tests were strengthened to
check cursor movement and selection rendering.

This is test-backend and state-level evidence, not a new live PTY, physical
terminal, remote, OS-crash or representative-operator result. The previously
recorded live editor checks and their limitations remain separate; P-16.9 and
P-10.3 remain OPEN pending their complete criteria and applicable acceptance.
