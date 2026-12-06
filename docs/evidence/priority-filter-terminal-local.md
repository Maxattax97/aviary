# Priority filter terminal prototype

On 2026-12-06, on a checkout based on
`bc2963c38bcea8ac57b8ecc04c6a60a74a6d2181`, the provisional terminal filter
was exercised using tmux and a local disposable service. A mixed-priority
duplicate group selected its eligible low-priority original under the filter;
clearing it restored the ordinary high-priority representative. The test
checked that the stored queue and answers were unchanged. A state test also
checks setting and clearing the filter and preserving a suspended answer draft.

`cargo test --locked -- --test-threads=1` passed 94 unit and 44 integration
tests, with the four opt-in tmux checks ignored in the standard run. The opt-in
paging-terminal command passed all four tests. The Python terminal and skill
smokes failed before service startup because socket creation returned EPERM.
This local scenario does not establish old-service behavior, in-flight refresh
races, empty or paged filtered terminal results, concurrent mutations, physical
terminals, remote use, or representative operator acceptance. L-05.2 / T-124
remains OPEN.
