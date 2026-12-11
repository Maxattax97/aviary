# Decision detail and literal styling, 2026-12-11

On an isolated archive of `3caf5feca9179e32544afbeee627baa07f623e33`,
Linux 7.3.4 x86_64, rustc 1.90.0, Python 3.14.8 and tmux 3.8 with local
loopback, these passed:

- `python3 tests/detail_page_traversal.py`: Page Up/Down reaches all 24
  supplied decision-detail rows at 40×12 without answering the decision.
- `python3 tests/detail_layout_terminal.py`: decision and notice fields align
  at widths 40 and 100 with color and monochrome settings, at height 30.
- `python3 tests/decision_paragraphs_terminal.py`: literal marker and
  paragraphs remain visible, and a reading anchor remains visible on resize.
- `python3 tests/literal_style_terminal.py`: at 100×24 and 40×12, tmux SGR
  captures show the same foreground, background, bold, dim, italic, underline
  and reverse attributes for ordinary text, a `>` marker, visible escape-like
  text and the following line. The decision remains unanswered. The test blob
  was `318f118e8ca24cc52bda9fda054a545ad5b96c71`.
- The focused Rust tests `decision_paragraphs_preserve_lines_and_resize_anchor`,
  `decision_properties_remain_reachable_in_minimum_layout`,
  `page_keys_do_not_skip_detail_lines_in_narrow_or_wide_layouts`, and
  `page_keys_use_visible_detail_height_in_inbox_and_notices` passed using
  `CCACHE_DISABLE=1 cargo test --locked --offline --bin aviary <test> -- --test-threads=1`.

The SGR check tests this constructed input and tmux's reported attributes;
the original reported terminal and input remain unavailable. These checks do
not establish a physical-terminal or representative-operator result. P-09.2
and P-16.1 remain OPEN pending their full criteria and applicable acceptance.
